#[cfg(not(feature = "server"))]
use ideapot_web::app::App;
#[cfg(feature = "server")]
use ideapot_web::app_state::{init_app_state, AppState};

#[cfg(feature = "server")]
use async_trait::async_trait;
#[cfg(feature = "server")]
use ideapot_adapters::determinism::{SystemClock, UuidV7Id};
#[cfg(feature = "server")]
use ideapot_adapters::pg::ledger::make_pg_ledger;
#[cfg(feature = "server")]
use ideapot_adapters::presence::PgPresence;
#[cfg(feature = "server")]
use ideapot_adapters::render::SharedRenderer;
#[cfg(feature = "server")]
use ideapot_application::ports::acquisition::{
    AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest,
};
#[cfg(feature = "server")]
use ideapot_application::ports::ModelPort;
#[cfg(feature = "server")]
use ideapot_application::ports::{ClockPort, IdentityPort, PresenceBusPort, PresencePort};
#[cfg(feature = "server")]
use ideapot_application::services::presence::LocalPresenceBus;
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
            "legacy artifact import is disabled in this server composition".to_owned(),
        ))
    }
}

fn main() {
    #[cfg(feature = "server")]
    {
        // Keep the startup runtime alive for the lifetime of the server so
        // SQLx's pool-maintenance and connection-cleanup tasks keep running.
        let database_url = std::env::var("DATABASE_URL")
            .expect("DATABASE_URL must be set to a PostgreSQL connection string");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("server startup runtime must be available");
        let pool = runtime.block_on(async {
            PgPoolOptions::new()
                .max_connections(5)
                .connect_lazy(&database_url)
                .expect("DATABASE_URL must be a valid PostgreSQL connection string")
        });
        runtime
            .block_on(ideapot_adapters::pg::migrate::migrate(&pool))
            .expect("database migrations must succeed before server startup");

        let (ledger_writer, ledger_reader) = make_pg_ledger(pool.clone());
        let renderer = SharedRenderer::new();
        let acquisition = DisabledAcquisition;
        let id_port = UuidV7Id::default();
        let clock_port: Arc<dyn ClockPort> = Arc::new(SystemClock::default());
        let topic_store = Arc::new(
            ideapot_adapters::pg::topic_store::PgTopicStore::from_env(pool.clone())
                .expect("CURSOR_KEY must be a 32-byte hexadecimal secret"),
        );
        let topic_commit: Arc<dyn ideapot_application::CommitPort> = topic_store.clone();
        let topic_content: Arc<dyn ideapot_application::ContentStorePort> = topic_store.clone();
        let topic_access: Arc<dyn ideapot_application::AccessReadPort> = topic_store.clone();
        let topic_list: Arc<dyn ideapot_application::TopicListPort> = topic_store.clone();
        let ai_session_read: Arc<dyn ideapot_application::ports::AiSessionReadPort> =
            topic_store.clone();
        #[cfg(not(feature = "test-kit"))]
        let ai_model: Option<Arc<dyn ModelPort>> = ideapot_adapters::llm::OpenAiModel::from_env()
            .ok()
            .map(|model| Arc::new(model) as Arc<dyn ModelPort>);
        #[cfg(feature = "test-kit")]
        let ai_model: Option<Arc<dyn ModelPort>> = test_model::from_env();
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
        let authorization_filter = Arc::new(ideapot_application::AccessAuthorizationFilter::new(
            topic_access.clone(),
        ));

        let hub = Arc::new(ideapot_server::sse::SseHub::default());
        let presence: Arc<dyn PresencePort> = Arc::new(PgPresence::new(pool.clone()));
        let bus_hub = Arc::clone(&hub);
        let presence_bus: Arc<dyn PresenceBusPort> =
            Arc::new(LocalPresenceBus::new(move |presence| {
                bus_hub.publish(ideapot_wire::SseFrame::Ephemeral(
                    ideapot_wire::EphemeralFrame::Presence(presence),
                ))
            }));
        let sse_state = Arc::new(ideapot_server::sse::SseState::new_with_presence(
            Arc::clone(&hub),
            Arc::new(ledger_reader.clone()),
            sse_identity,
            authorization_filter,
            Arc::clone(&presence),
            Arc::clone(&presence_bus),
            Arc::clone(&clock_port),
        ));
        let durable_doorbell = {
            let hub = Arc::clone(&hub);
            Arc::new(move |cursor| {
                let _ = hub.ring(cursor);
            })
        };
        init_app_state(AppState {
            ledger_writer: Box::new(ledger_writer),
            ledger_reader: Box::new(ledger_reader),
            renderer: Box::new(renderer),
            acquisition: Box::new(acquisition),
            id_port: Box::new(id_port),
            clock_port: Arc::clone(&clock_port),
            identity: Box::new(RequestIdentity),
            presence,
            presence_bus,
            topic_commit: Some(topic_commit),
            topic_content: Some(topic_content),
            topic_access: Some(topic_access),
            topic_list: Some(topic_list),
            workbench_read: Some(topic_store.clone()),
            ai_session_read: Some(ai_session_read),
            ai_model,
            ai_model_id,
            ai_question_limit,
            ai_context_input_budget,
            durable_doorbell,
        });

        dioxus::serve(move || {
            let sse_state = Arc::clone(&sse_state);
            let pool = pool.clone();
            let hub = Arc::clone(&hub);
            let auth_state = ideapot_server::auth::AuthState::new(
                pool.clone(),
                Arc::clone(&clock_port),
                std::env::var("COOKIE_SECURE").is_ok_and(|value| value == "true"),
            );
            async move {
                // Supervised, reconnecting LISTEN/NOTIFY forwarder — started
                // exactly once per process inside the serving runtime. Transient
                // feed errors back off and reconnect forever; no single error
                // can permanently stop future reconnect attempts.
                ideapot_server::changefeed::spawn_reconnecting_forwarder(pool, hub);
                Ok(ideapot_server::app_router_with_auth_state(
                    sse_state, auth_state,
                ))
            }
        });
    }

    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}
