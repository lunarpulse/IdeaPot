#[cfg(not(feature = "server"))]
use ideapot_web::app::App;
#[cfg(feature = "server")]
use ideapot_web::app_state::{init_app_state, init_deletion_runtime, AppState, DeletionRuntime};

#[cfg(feature = "server")]
use async_trait::async_trait;
#[cfg(feature = "server")]
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
#[cfg(feature = "server")]
use ideapot_adapters::render::SharedRenderer;
#[cfg(feature = "server")]
use ideapot_application::ports::access::NotificationReadPort;
#[cfg(feature = "server")]
use ideapot_application::ports::acquisition::{
    AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest,
};
#[cfg(feature = "server")]
use ideapot_application::ports::ledger::{LedgerReaderPort, LedgerWriterPort};
#[cfg(feature = "server")]
use ideapot_application::ports::workbench::WorkbenchReadPort;
#[cfg(feature = "server")]
use ideapot_application::ports::ModelPort;
#[cfg(feature = "server")]
use ideapot_application::ports::{ClockPort, IdentityPort};
#[cfg(feature = "server")]
use ideapot_application::RequestIdentity;
#[cfg(feature = "server")]
use sqlx::postgres::PgPoolOptions;
#[cfg(feature = "server")]
use std::sync::Arc;
#[cfg(feature = "test-kit")]
mod test_model;
// Legacy imports accept caller-supplied paths; keep source access disabled until scoped.
#[cfg(feature = "server")]
struct DisabledAcquisition;

#[cfg(feature = "server")]
#[async_trait]
impl AcquisitionPort for DisabledAcquisition {
    async fn acquire(
        &self,
        _source: AcquisitionRequest,
    ) -> Result<AcquiredContent, AcquisitionError> {
        Err(AcquisitionError::InvalidFormat(
            "source acquisition is disabled in this build".into(),
        ))
    }
}

/// The backend-specific pieces of the server composition. Everything else
/// (renderer, identity, AI wiring, SSE hub, cursor codec) is backend-neutral.
#[cfg(feature = "server")]
struct Composition {
    ledger_writer: Box<dyn LedgerWriterPort>,
    app_ledger_reader: Box<dyn LedgerReaderPort>,
    sse_ledger_reader: Arc<dyn LedgerReaderPort>,
    topic_commit: Arc<dyn ideapot_application::CommitPort>,
    topic_content: Arc<dyn ideapot_application::ContentStorePort>,
    topic_access: Arc<dyn ideapot_application::AccessReadPort>,
    topic_list: Arc<dyn ideapot_application::TopicListPort>,
    workbench_read: Arc<dyn WorkbenchReadPort>,
    ai_session_read: Arc<dyn ideapot_application::ports::AiSessionReadPort>,
    data_processing_read: Arc<dyn ideapot_application::DataProcessingReadPort>,
    /// The store that removes stored texts of a requested deletion (8.5).
    content_eraser: Arc<dyn ideapot_application::ContentEraserPort>,
    /// The operator's backup and provider copy statements of a deletion (8.8).
    retention: Arc<dyn ideapot_application::RetentionTrackerPort>,
    /// The configured recovery record, read again by every deletion progress
    /// read; `None` until `with_recovery_record` finds one.
    recovery_record: Option<Arc<dyn ideapot_application::RecoveryRecordPort>>,
    notification_reads: Arc<dyn NotificationReadPort>,
    auth_state: ideapot_server::auth::AuthState,
    /// The pg LISTEN/NOTIFY forwarder's pool; `None` on the turso backend,
    /// whose SSE delivery relies on the reconcile poll and the in-process
    /// doorbell (AD-14: DB-native notifications are an optimization only).
    changefeed_pool: Option<sqlx::PgPool>,
}

#[cfg(feature = "server")]
fn compose_pg(pool: sqlx::PgPool) -> Composition {
    use ideapot_adapters::auth::{AccountStore, SessionStore};
    let (ledger_writer, ledger_reader) = ideapot_adapters::pg::ledger::make_pg_ledger(pool.clone());
    let topic_store = Arc::new(
        ideapot_adapters::pg::topic_store::PgTopicStore::from_env(pool.clone())
            .unwrap_or_else(|error| panic!("{error}")),
    );
    let accounts: Arc<dyn AccountStore> = Arc::new(
        ideapot_adapters::pg::accounts::PgAccounts::new(pool.clone()),
    );
    let sessions: Arc<dyn SessionStore> = Arc::new(
        ideapot_adapters::pg::sessions::PgSessions::new(pool.clone()),
    );
    Composition {
        ledger_writer: Box::new(ledger_writer),
        app_ledger_reader: Box::new(ledger_reader.clone()),
        sse_ledger_reader: Arc::new(ledger_reader),
        topic_commit: topic_store.clone(),
        topic_content: topic_store.clone(),
        topic_access: topic_store.clone(),
        topic_list: topic_store.clone(),
        workbench_read: topic_store.clone(),
        ai_session_read: topic_store.clone(),
        data_processing_read: topic_store.clone(),
        content_eraser: topic_store.clone(),
        retention: topic_store.clone(),
        recovery_record: None,
        notification_reads: topic_store.clone(),
        auth_state: ideapot_server::auth::AuthState::new(
            accounts,
            sessions,
            Arc::new(SystemClock::default()),
            std::env::var("COOKIE_SECURE").is_ok_and(|value| value == "true"),
        ),
        changefeed_pool: Some(pool),
    }
}

#[cfg(feature = "server")]
fn compose_turso(runtime: &tokio::runtime::Runtime) -> Composition {
    use ideapot_adapters::auth::{AccountStore, SessionStore};
    use ideapot_adapters::turso::{
        migrate, open_dev_database, Offloaded, TursoAccounts, TursoCommit, TursoLedgerWriter,
        TursoSessions, TursoTopicStore,
    };
    let database_path = std::env::var("IDEAPOT_TURSO_DB_PATH")
        .expect("IDEAPOT_TURSO_DB_PATH must be set to a Turso database file path");
    let database = runtime
        .block_on(open_dev_database(&database_path))
        .expect("IDEAPOT_TURSO_DB_PATH must be a usable Turso database file");
    runtime
        .block_on(migrate(&database))
        .expect("turso migrations must succeed before server startup");
    let commit = TursoCommit::new_dev(database.clone(), &database_path)
        .expect("the Turso dev database lock directory must be usable")
        .with_cursor_codec(Arc::new(
            ideapot_adapters::cursor::ChaChaCursorToken::from_env()
                .expect("CURSOR_KEY must be a 32-byte hexadecimal secret"),
        ));
    // Ticket 12.41: every port call runs as one job of the bounded blocking
    // pool, off the serve-pool threads (the accounts and sessions stores stay
    // as they are).
    let ledger_writer = Offloaded::new(Arc::new(TursoLedgerWriter::new(&commit)));
    let topic_store = Arc::new(Offloaded::new(Arc::new(
        TursoTopicStore::new(commit.clone())
            .expect("CURSOR_KEY must be a 32-byte hexadecimal secret"),
    )));
    let commit_port = Arc::new(Offloaded::new(Arc::new(commit.clone())));
    let accounts: Arc<dyn AccountStore> = Arc::new(TursoAccounts::new(database.clone()));
    let sessions: Arc<dyn SessionStore> = Arc::new(TursoSessions::new(database.clone()));
    Composition {
        ledger_writer: Box::new(ledger_writer),
        app_ledger_reader: Box::new(Offloaded::new(Arc::new(commit.ledger()))),
        sse_ledger_reader: Arc::new(Offloaded::new(Arc::new(commit.ledger()))),
        topic_commit: commit_port.clone(),
        topic_content: commit_port.clone(),
        topic_access: topic_store.clone(),
        topic_list: topic_store.clone(),
        workbench_read: topic_store.clone(),
        ai_session_read: topic_store.clone(),
        data_processing_read: topic_store.clone(),
        content_eraser: commit_port.clone(),
        retention: commit_port,
        recovery_record: None,
        notification_reads: topic_store.clone(),
        auth_state: ideapot_server::auth::AuthState::new(
            accounts,
            sessions,
            Arc::new(SystemClock::default()),
            std::env::var("COOKIE_SECURE").is_ok_and(|value| value == "true"),
        ),
        changefeed_pool: None,
    }
}

/// Ticket 13.18: when `IDEAPOT_RECOVERY_S3_ENDPOINT` configures the recovery
/// record, every restricting commit is also appended to it. Startup fails when
/// the record is not initialised or cannot be read and verified; with the
/// endpoint unset nothing changes.
#[cfg(feature = "server")]
fn with_recovery_record(
    mut composition: Composition,
    runtime: &tokio::runtime::Runtime,
) -> Composition {
    let record =
        ideapot_adapters::recovery_s3::record_from_env().unwrap_or_else(|error| panic!("{error}"));
    if let Some(record) = record {
        composition.topic_commit = runtime
            .block_on(ideapot_adapters::recovery_s3::recording_commit_over(
                composition.topic_commit,
                record.clone(),
            ))
            .unwrap_or_else(|error| panic!("{error}"));
        composition.recovery_record = Some(record);
    }
    composition
}

fn main() {
    #[cfg(feature = "server")]
    {
        // Keep the startup runtime alive for the lifetime of the server so
        // SQLx's pool-maintenance and connection-cleanup tasks keep running.
        // Process-wide tracing subscriber + meter provider, installed before
        // any runtime (and before dioxus' default logger, which then yields).
        #[cfg(feature = "otel")]
        let observability = ideapot_server::otel::init_observability();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("server startup runtime must be available");
        // `dioxus::serve` never returns, so SIGTERM/SIGINT is the real exit
        // path; flush pending telemetry there.
        #[cfg(feature = "otel")]
        observability.flush_on_termination(&runtime);
        // AD-12: development runs on the Turso backend, operations on
        // PostgreSQL. The env-driven selection keeps `pg` the default so no
        // existing deployment changes behavior.
        let backend = std::env::var("IDEAPOT_BACKEND").unwrap_or_default();
        let composition = match backend.as_str() {
            "turso" => compose_turso(&runtime),
            _ => {
                let database_url = std::env::var("DATABASE_URL")
                    .expect("DATABASE_URL must be set to a PostgreSQL connection string");
                let pool = runtime.block_on(async {
                    PgPoolOptions::new()
                        .max_connections(5)
                        .connect_lazy(&database_url)
                        .expect("DATABASE_URL must be a valid PostgreSQL connection string")
                });
                runtime
                    .block_on(ideapot_adapters::pg::migrate::migrate(&pool))
                    .expect("database migrations must succeed before server startup");
                compose_pg(pool)
            }
        };
        let composition = with_recovery_record(composition, &runtime);
        // Binary originals (PDF attachments) live outside the database on
        // both backends; the commit only carries their digest-bound reference.
        // `IDEAPOT_BLOB_BACKEND` selects local files or an S3 bucket, which
        // must pass the AD-12 versioning/object-lock check before startup.
        let blob_identity = runtime
            .block_on(ideapot_adapters::blob_backend::blob_identity_store_from_env())
            .unwrap_or_else(|error| panic!("blob store must be available: {error}"));
        // Attachment reads, writes and removals use the plain store; only the
        // deletion pass's proof of absence is gated by the ledger's binding,
        // read live so an operator's later bind counts without a restart (8.37).
        let blob_store: Arc<dyn ideapot_application::BlobStorePort> = blob_identity.clone();
        let blob_eraser =
            ideapot_server::deletion_blob_eraser(blob_identity, composition.retention.clone());
        // Epic 11: the operator's online sources; a bad config file stops startup.
        let connector = runtime
            .block_on(ideapot_server::connectors::connector_from_env())
            .unwrap_or_else(|error| panic!("{error}"));
        // AD-12: upload reservations expire per the versioned lifecycle;
        // a bad override must stop startup, not the first upload.
        ideapot_application::attachment_lifecycle::attachment_lifecycle()
            .expect("the attachment lifecycle config must be valid");
        // The input budget may be replaced by `IDEAPOT_INPUT_BUDGET_PATH`;
        // a bad file stops startup here, never falls back to the embedded one.
        ideapot_adapters::input_budget_file::install_from_env()
            .unwrap_or_else(|error| panic!("{error}"));

        let renderer = SharedRenderer::new();
        let acquisition = DisabledAcquisition;
        let id_port = UuidV7Id;
        let clock_port: Arc<dyn ClockPort> = Arc::new(SystemClock::default());
        #[cfg(not(feature = "test-kit"))]
        let ai_model: Option<Arc<dyn ModelPort>> = ideapot_adapters::llm::OpenAiModel::from_env()
            .ok()
            .map(|model| Arc::new(model) as Arc<dyn ModelPort>);
        #[cfg(feature = "test-kit")]
        let ai_model: Option<Arc<dyn ModelPort>> = test_model::from_env();
        // 14.1: only the test kit paces a question's stages; production has none.
        #[cfg(not(feature = "test-kit"))]
        let ai_stage_hook: Option<Arc<dyn ideapot_application::StageHook>> = None;
        #[cfg(feature = "test-kit")]
        let ai_stage_hook: Option<Arc<dyn ideapot_application::StageHook>> =
            Some(test_model::stage_hook());
        let ai_model_id = std::env::var("OPENAI_MODEL")
            .ok()
            .filter(|model| !model.trim().is_empty());
        let ai_question_limit = std::env::var("IDEAPOT_QUESTION_LIMIT")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|limit| *limit > 0);
        let ai_context_input_budget = std::env::var("IDEAPOT_CONTEXT_INPUT_BUDGET")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|budget| *budget > 0);
        let sse_identity: Arc<dyn IdentityPort> = Arc::new(RequestIdentity);

        let hub = Arc::new(ideapot_server::sse::SseHub::default());
        let cursor: Arc<dyn ideapot_application::ports::CursorTokenPort> = Arc::new(
            ideapot_adapters::cursor::ChaChaCursorToken::from_env()
                .expect("CURSOR_KEY must be a 32-byte hexadecimal secret"),
        );
        let sse_state = ideapot_server::sse::SseState::new(
            Arc::clone(&hub),
            composition.sse_ledger_reader.clone(),
            sse_identity,
            composition.notification_reads.clone(),
            Arc::clone(&cursor),
        )
        // SSE delivery tasks re-validate the cookie session on every
        // loop turn; expiry or revocation closes the open connection.
        .with_session_lifetime(Arc::new(composition.auth_state.clone()));
        // The turso backend (no changefeed pool) delivers SSE through the
        // default reconcile poll plus the in-process durable doorbell (AD-14:
        // DB-native notifications are an optimization only), so no interval
        // override is needed here.
        let sse_state = Arc::new(sse_state);
        let durable_doorbell = {
            let hub = Arc::clone(&hub);
            Arc::new(move |cursor| {
                let _ = hub.ring(cursor);
            })
        };
        // S-05: one PDF/DOCX extractor serves both PG and Turso compositions.
        let extraction: Arc<dyn ideapot_application::ExtractionPort> =
            Arc::new(ideapot_adapters::extraction::DocumentExtractor::new(
                ideapot_application::input_budget::input_budget(),
            ));
        // 8.9: the ports that read and repeat a requested deletion's removal.
        // A separate slot, so `AppState` and its many constructions stay as
        // they are.
        init_deletion_runtime(DeletionRuntime {
            eraser: composition.content_eraser,
            blobs: Some(blob_eraser),
            retention: composition.retention,
            record: composition.recovery_record,
            ledger: composition.sse_ledger_reader,
            approvals: composition.data_processing_read.clone(),
        });
        init_app_state(AppState {
            ledger_writer: composition.ledger_writer,
            ledger_reader: composition.app_ledger_reader,
            renderer: Box::new(renderer),
            acquisition: Box::new(acquisition),
            id_port: Box::new(id_port),
            clock_port: Arc::clone(&clock_port),
            identity: Box::new(RequestIdentity),
            cursor,
            topic_commit: Some(composition.topic_commit),
            topic_content: Some(composition.topic_content),
            blob_store: Some(blob_store),
            topic_access: Some(composition.topic_access),
            topic_list: Some(composition.topic_list),
            workbench_read: Some(composition.workbench_read),
            ai_session_read: Some(composition.ai_session_read),
            data_processing_read: Some(composition.data_processing_read),
            ai_model,
            ai_model_id,
            ai_question_limit,
            ai_context_input_budget,
            ai_stage_hook,
            durable_doorbell,
            extraction: Some(extraction),
            connector: Some(connector),
        });

        let auth_state = composition.auth_state.clone();
        let changefeed_pool = composition.changefeed_pool.clone();
        dioxus::serve(move || {
            let sse_state = Arc::clone(&sse_state);
            let hub = Arc::clone(&hub);
            let auth_state = auth_state.clone();
            let changefeed_pool = changefeed_pool.clone();
            async move {
                // Supervised, reconnecting LISTEN/NOTIFY forwarder — started
                // exactly once per process inside the serving runtime. Transient
                // feed errors back off and reconnect forever; no single error
                // can permanently stop future reconnect attempts. The turso
                // backend has no DB-native feed; its SSE loop polls the ledger.
                if let Some(pool) = changefeed_pool {
                    ideapot_server::changefeed::spawn_reconnecting_forwarder(pool, hub);
                }
                Ok(ideapot_server::app_router_with_auth_state(
                    sse_state, auth_state,
                ))
            }
        });
    }

    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}
