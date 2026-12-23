// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Runs the backend-neutral persistence contract against the Turso engine.
//!
//! Fault injection uses real database triggers, so every armed failure is a
//! genuine statement failure inside the real adapter's transaction (and the
//! adapter's rollback path runs). The engine has no mid-transaction blocking
//! hooks, so the commit hold pauses the writer before the adapter starts —
//! the same hold semantics as the memory reference implementation.

#![allow(clippy::expect_used)]

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use ideapot_adapters::turso::{connect, migrate, TursoCommit};
use ideapot_application::{
    ports::{
        CommandExecutionGuard, CommitPort, PortError, ProjectionStorePort, ProjectionVersion,
        ProjectionWrite, TopicSnapshotGuard,
    },
    testkit::conformance::persistence::{
        self, CommitHold, CommitStage, PersistenceHarness, PersistencePorts,
    },
    CommitBatch, CommitReceipt, ContentRef, DomainEvent, ExpectedStreamVersion, IdempotencyKey,
    IdempotencyRecord, LedgerPosition, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};
use std::sync::Mutex as StdMutex;

use tokio::sync::{Mutex, Notify};

/// The one fault trigger installed at a time; dropped after the attempt.
const FAULT_TRIGGER: &str = "ideapot_conformance_fault";

struct ActiveBackend {
    database: Arc<turso::Database>,
    commit: TursoCommit,
    armed: StdMutex<bool>,
    hold: Mutex<Option<PendingHold>>,
}

struct PendingHold {
    reached: Arc<Notify>,
    released: tokio::sync::oneshot::Receiver<()>,
}

struct TursoCommitHold {
    reached: Arc<Notify>,
    release: Option<tokio::sync::oneshot::Sender<()>>,
}

#[async_trait]
impl CommitHold for TursoCommitHold {
    async fn wait_held(&self) {
        self.reached.notified().await;
    }

    fn release(mut self: Box<Self>) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
    }
}

#[derive(Default)]
struct TursoHarness {
    files: StdMutex<Vec<PathBuf>>,
    active: Mutex<Option<Arc<ActiveBackend>>>,
}

impl Drop for TursoHarness {
    // The harness cleans up its real temporary database files after the run.
    #[allow(clippy::disallowed_methods)]
    fn drop(&mut self) {
        for path in self.files.get_mut().unwrap() {
            for suffix in ["", "-wal", "-shm", "-log"] {
                let path = PathBuf::from(format!("{}{suffix}", path.display()));
                match std::fs::remove_file(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => panic!("temporary database cleanup: {e}"),
                }
            }
        }
    }
}

#[async_trait]
impl PersistenceHarness for TursoHarness {
    async fn fresh(&self) -> PersistencePorts {
        let path =
            std::env::temp_dir().join(format!("ideapot-turso-conformance-{}.db", Uuid::new_v4()));
        self.files.lock().expect("file registry").push(path.clone());
        let database = Arc::new(
            turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
                .build()
                .await
                .expect("open turso conformance database"),
        );
        migrate(&database)
            .await
            .expect("turso conformance migrations");
        // The same handles every backend's fixture accounts carry (the second
        // principal of the scenarios is 999_999 where the harness has one).
        for (index, account) in [Uuid::from_u128(1), Uuid::from_u128(999_999)]
            .into_iter()
            .enumerate()
        {
            connect(&database)
                .expect("fixture account connection")
                .execute(
                    "INSERT INTO accounts (account_id, handle, password_salt, password_hash, created_at) \
                     VALUES (?, ?, ?, ?, 0)",
                    vec![
                        turso::Value::Text(account.to_string()),
                        turso::Value::Text(format!("conformance-{index}")),
                        turso::Value::Blob(b"conformance-only".to_vec()),
                        turso::Value::Blob(b"disabled-conformance-account".to_vec()),
                    ],
                )
                .await
                .expect("seed fixture account");
        }
        let commit = TursoCommit::new(database.clone());
        let backend = Arc::new(ActiveBackend {
            database,
            commit: commit.clone(),
            armed: StdMutex::new(false),
            hold: Mutex::new(None),
        });
        *self.active.lock().await = Some(Arc::clone(&backend));
        PersistencePorts {
            commit: Arc::new(HarnessCommitPort {
                backend,
                inner: commit.clone(),
            }),
            content: Arc::new(commit.clone())
                as Arc<dyn ideapot_application::ports::ContentStorePort>,
            reader: Arc::new(commit.ledger()),
            // The projection store is the real Turso adapter (story 2.8),
            // sharing the commit adapter's single-writer barrier so
            // publications and commits serialize on one engine ordering.
            projections: Arc::new(commit.projections()),
            workbench: Arc::new(legacy_store(commit.clone())),
            notification_policy: Arc::new(legacy_store(commit.clone())),
            access: Arc::new(legacy_store(commit.clone())),
            data_processing: Arc::new(legacy_store(commit.clone())),
            sessions: Arc::new(legacy_store(commit)),
        }
    }

    async fn content_eraser(&self) -> Arc<dyn ideapot_application::ports::ContentEraserPort> {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before erasing content");
        Arc::new(backend.commit.clone())
    }

    async fn retention_tracker(&self) -> Arc<dyn ideapot_application::ports::RetentionTrackerPort> {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before tracking retention");
        Arc::new(backend.commit.clone())
    }

    async fn fail_next_commit_at(&self, stage: CommitStage) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before arming a fault");
        {
            let mut armed = backend.armed.lock().expect("fault state");
            assert!(!*armed, "only one commit fault may be armed");
            *armed = true;
        }
        let trigger = match stage {
            CommitStage::ContentWrite => {
                format!(
                    "CREATE TRIGGER {FAULT_TRIGGER} BEFORE INSERT ON topic_content \
                     BEGIN SELECT RAISE(ABORT, 'conformance commit fault: content write'); END"
                )
            }
            CommitStage::AfterFirstEvent => {
                format!(
                    "CREATE TRIGGER {FAULT_TRIGGER} AFTER INSERT ON events \
                     BEGIN SELECT CASE WHEN (SELECT COUNT(*) FROM events) >= 2 \
                     THEN RAISE(ABORT, 'conformance commit fault: after first event') END; END"
                )
            }
            CommitStage::ProjectionUpdate => {
                // Turso writes no projection tables; the workbench stream
                // attribution is the projection-shaped write of a commit.
                format!(
                    "CREATE TRIGGER {FAULT_TRIGGER} BEFORE INSERT ON topic_workbench_stream_projection \
                     BEGIN SELECT RAISE(ABORT, 'conformance commit fault: projection update'); END"
                )
            }
            CommitStage::IdempotencyRecord => {
                format!(
                    "CREATE TRIGGER {FAULT_TRIGGER} BEFORE INSERT ON command_idempotency \
                     BEGIN SELECT RAISE(ABORT, 'conformance commit fault: idempotency record'); END"
                )
            }
            CommitStage::TransactionCommit => {
                // The engine has no deferred triggers; fail immediately after
                // the transaction's final write, the closest point to COMMIT.
                format!(
                    "CREATE TRIGGER {FAULT_TRIGGER} AFTER INSERT ON command_idempotency \
                     BEGIN SELECT RAISE(ABORT, 'conformance commit fault: transaction commit'); END"
                )
            }
        };
        connect(&backend.database)
            .expect("fault installation connection")
            .execute_batch(trigger)
            .await
            .expect("install turso commit fault trigger");
    }

    async fn hold_next_commit_at(&self, _stage: CommitStage) -> Box<dyn CommitHold> {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before arming a hold");
        let reached = Arc::new(Notify::new());
        let (release, released) = tokio::sync::oneshot::channel();
        let mut hold = backend.hold.lock().await;
        assert!(hold.is_none(), "only one commit hold may be armed");
        *hold = Some(PendingHold {
            reached: reached.clone(),
            released,
        });
        Box::new(TursoCommitHold {
            reached,
            release: Some(release),
        })
    }

    fn attributes_streams_to_first_topic(&self) -> bool {
        true
    }
    async fn stream_checkpoint_reader(
        &self,
    ) -> Option<Arc<dyn ideapot_application::ports::StreamCheckpointReadPort>> {
        let backend = self.active.lock().await.clone()?;
        // A second commit handle on the same database file keeps its own
        // in-process barrier, so the read relies on its transaction snapshot.
        let commit = TursoCommit::new(backend.database.clone());
        Some(Arc::new(ideapot_adapters::turso::TursoLedger::new(&commit)))
    }
    async fn ledger_verification_reader(
        &self,
    ) -> Option<Arc<dyn ideapot_application::ports::LedgerVerificationReadPort>> {
        let backend = self.active.lock().await.clone()?;
        let commit = TursoCommit::new(backend.database.clone());
        Some(Arc::new(ideapot_adapters::turso::TursoLedger::new(&commit)))
    }
    async fn change_stored_payload(&self, position: u64) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before changing a payload");
        connect(&backend.database)
            .expect("tamper connection")
            .execute_batch(&format!(
                "UPDATE events SET payload = X'00' WHERE sequence_number = {position};"
            ))
            .await
            .expect("change stored payload");
    }
    async fn nest_stored_metadata(&self, position: u64, depth: usize) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before changing metadata");
        let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        connect(&backend.database)
            .expect("tamper connection")
            .execute_batch(&format!(
                "UPDATE events SET metadata = '{nested}' WHERE sequence_number = {position};"
            ))
            .await
            .expect("nest stored metadata");
    }
    async fn rewrite_stored_link(&self, position: u64, prev_hash: [u8; 32], hash: [u8; 32]) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before rewriting a link");
        let hex = |bytes: [u8; 32]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        connect(&backend.database)
            .expect("tamper connection")
            .execute_batch(&format!(
                "UPDATE events SET prev_hash = X'{}', event_hash = X'{}' \
                 WHERE sequence_number = {position};",
                hex(prev_hash),
                hex(hash)
            ))
            .await
            .expect("rewrite stored link");
    }
    async fn answer_receipts(&self) -> Vec<(Uuid, String, Vec<u8>)> {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before reading receipts");
        let connection = connect(&backend.database).expect("receipt read connection");
        let mut rows = connection
            .query(
                "SELECT idempotency_key, command_type, result_bytes FROM command_idempotency \
                 WHERE command_type IN ('AskQuestion', 'ComposeSummary') \
                 ORDER BY idempotency_key, command_type",
                (),
            )
            .await
            .expect("read stored receipts");
        let mut found = Vec::new();
        while let Some(row) = rows.next().await.expect("receipt row") {
            found.push((
                Uuid::parse_str(&row.get::<String>(0).expect("receipt key"))
                    .expect("receipt key is a uuid"),
                row.get::<String>(1).expect("receipt command type"),
                row.get::<Vec<u8>>(2).expect("receipt result_bytes"),
            ));
        }
        found
    }
    async fn overwrite_receipt(&self, command: Uuid, bytes: Vec<u8>) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before overwriting a receipt");
        let changed = connect(&backend.database)
            .expect("receipt write connection")
            .execute(
                "UPDATE command_idempotency SET result_bytes = ? \
                 WHERE idempotency_key = ? AND command_type IN ('AskQuestion', 'ComposeSummary')",
                vec![
                    turso::Value::Blob(bytes),
                    turso::Value::Text(command.to_string()),
                ],
            )
            .await
            .expect("overwrite stored receipt");
        assert_eq!(changed, 1, "one stored receipt changes");
    }
    async fn holders_of(&self, needle: &str) -> Vec<String> {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before scanning columns");
        let connection = connect(&backend.database).expect("column scan connection");
        let mut tables = Vec::new();
        let mut rows = connection
            .query(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                (),
            )
            .await
            .expect("table names");
        while let Some(row) = rows.next().await.expect("table row") {
            tables.push(row.get::<String>(0).expect("table name"));
        }
        let mut found = Vec::new();
        for table in &tables {
            let mut columns = Vec::new();
            let mut rows = connection
                .query(&format!("PRAGMA table_info({table})"), ())
                .await
                .expect("column names");
            while let Some(row) = rows.next().await.expect("column row") {
                columns.push(row.get::<String>(1).expect("column name"));
            }
            for column in columns {
                let mut rows = connection
                    .query(
                        &format!(
                            "SELECT COUNT(*) FROM {table} \
                             WHERE instr(CAST({column} AS TEXT), ?) > 0"
                        ),
                        vec![turso::Value::Text(needle.to_owned())],
                    )
                    .await
                    .expect("column scan");
                let count = rows
                    .next()
                    .await
                    .expect("column scan row")
                    .expect("column scan count")
                    .get::<i64>(0)
                    .expect("column scan value");
                if count > 0 {
                    found.push(format!("{table}.{column}"));
                }
            }
        }
        found
    }
    async fn upgrade_stored_receipts(&self) {
        let backend = self
            .active
            .lock()
            .await
            .clone()
            .expect("fresh database before upgrading stored receipts");
        migrate(&backend.database)
            .await
            .expect("startup migration of the stored receipts");
    }
    fn fixture_principals(&self) -> Vec<Uuid> {
        vec![Uuid::from_u128(1)]
    }
}

/// Delegates every operation to the real adapter; only removes test-installed
/// database objects after an attempt and pauses writers on an armed hold.
struct HarnessCommitPort {
    backend: Arc<ActiveBackend>,
    inner: TursoCommit,
}

impl HarnessCommitPort {
    async fn clear_fault(&self) {
        let armed = *self.backend.armed.lock().expect("fault state");
        if armed {
            connect(&self.backend.database)
                .expect("fault removal connection")
                .execute_batch(&format!("DROP TRIGGER IF EXISTS {FAULT_TRIGGER};"))
                .await
                .expect("remove turso commit fault trigger");
            *self.backend.armed.lock().expect("fault state") = false;
        }
    }

    /// A failed transaction preserves both existing attributions and absent
    /// rows. Checking before retry prevents its upsert from masking a leak.
    async fn attribution(&self, streams: &[String]) -> Vec<Option<String>> {
        let connection = connect(&self.backend.database).expect("attribution check connection");
        let mut statement = connection
            .prepare("SELECT topic_id FROM topic_workbench_stream_projection WHERE stream_id = ?")
            .await
            .expect("prepare attribution check");
        let mut result = Vec::with_capacity(streams.len());
        for stream in streams {
            let mut rows = statement
                .query(vec![::turso::Value::Text(stream.clone())])
                .await
                .expect("query attribution check");
            result.push(
                rows.next()
                    .await
                    .expect("attribution check rows")
                    .map(|row| row.get::<String>(0).expect("attribution topic")),
            );
        }
        result
    }
}

#[async_trait]
impl CommitPort for HarnessCommitPort {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let hold = self.backend.hold.lock().await.take();
        if let Some(hold) = hold {
            hold.reached.notify_one();
            let _ = hold.released.await;
        }
        let streams: Vec<String> = batch
            .events
            .iter()
            .map(|event| event.header.stream_id.to_string())
            .collect();
        let before = if *self.backend.armed.lock().expect("fault state") {
            Some(self.attribution(&streams).await)
        } else {
            None
        };
        let result = self.inner.commit(batch).await;
        if result.is_err() && *self.backend.armed.lock().expect("fault state") {
            assert_eq!(
                self.attribution(&streams).await,
                before.expect("armed attribution snapshot"),
                "faulted commit changed stream attribution"
            );
        }
        self.clear_fault().await;
        result
    }
}

// The harness writes a transcript for cross-backend conformance comparison.
#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "about three minutes; `cargo xtask conformance` runs it and compares the transcripts"]
async fn turso_persistence_conformance() {
    let harness = TursoHarness::default();
    let transcript = persistence::run(&harness).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(path, &transcript).expect("write turso conformance transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn model_admission_conformance() {
    let transcript = persistence::run_model_admission(&TursoHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::model_admission_report(&path), &transcript)
            .expect("write turso model-admission transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn material_deletion_conformance() {
    let harness = TursoHarness::default();
    let transcript = persistence::run_material_deletion(&harness).await;
    turso_no_residual_copies(&harness).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::material_deletion_report(&path), &transcript)
            .expect("write turso material-deletion transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn ai_receipt_conformance() {
    let transcript = persistence::run_ai_receipt(&TursoHarness::default()).await;
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn stored_derivative_conformance() {
    let transcript = persistence::run_stored_derivative(&TursoHarness::default()).await;
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn retention_tracking_conformance() {
    let transcript = persistence::run_retention_tracking(&TursoHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::retention_tracking_report(&path), &transcript)
            .expect("write turso retention-tracking transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
async fn store_order_conformance() {
    let transcript = persistence::run_store_order(&TursoHarness::default()).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(persistence::store_order_report(&path), &transcript)
            .expect("write turso store-order transcript");
    }
    println!("{transcript}");
}

// Regression for the review 2.5 upgrade finding: a database populated under
// 0001 only must receive its historical stream → topic attribution when 0002
// runs, so a stale topic guard conflicts and a later reattributed event
// cannot steal a stream's first attribution.
struct UpgradeDb {
    path: PathBuf,
}
impl UpgradeDb {
    async fn open() -> (Self, Arc<turso::Database>) {
        let path =
            std::env::temp_dir().join(format!("ideapot-turso-upgrade-{}.db", Uuid::new_v4()));
        let database = Arc::new(
            turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
                .build()
                .await
                .expect("open turso upgrade database"),
        );
        (Self { path }, database)
    }
}
impl Drop for UpgradeDb {
    #[allow(clippy::disallowed_methods)]
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm", "-log"] {
            let path = PathBuf::from(format!("{}{suffix}", self.path.display()));
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => panic!("temporary upgrade database cleanup: {e}"),
            }
        }
    }
}

fn upgrade_event(stream: Uuid, identity: u128, event: DomainEvent) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(identity),
            causation_id: Uuid::from_u128(0xbeef),
            correlation_id: Uuid::from_u128(0xbeef),
            actor: Actor {
                kind: ActorKind::Human,
                id: "upgrade-regression".into(),
            },
            recorded_at: 1_792_800_000_123_456,
            stream_id: stream,
            payload: ideapot_application::canonicalize(&event),
        },
        event,
    }
}

fn upgrade_batch(identity: u128, stream: Uuid, version: u64, event: DomainEvent) -> CommitBatch {
    CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: stream,
            version,
        }],
        events: vec![upgrade_event(stream, identity, event)],
        content_writes: vec![],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: Uuid::from_u128(0x70),
                command_type: "UpgradeRegression".into(),
                scope_marker: stream.to_string(),
                key: Uuid::from_u128(identity + 0x100),
            },
            request_digest: [9; 32],
            result_bytes: vec![1, 2],
        },
    }
}

fn opened_topic(owner: Uuid, topic: Uuid) -> DomainEvent {
    DomainEvent::TopicOpened(ideapot_application::decide_open_topic(
        ideapot_application::OpenTopic {
            topic_id: topic,
            owner_id: owner,
            title: ContentRef {
                content_id: Uuid::from_u128(0x90),
                version: 1,
            },
            purpose: ContentRef {
                content_id: Uuid::from_u128(0x91),
                version: 1,
            },
        },
    ))
}

fn registered_material(owner: Uuid, topic: Uuid) -> DomainEvent {
    DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(0x92),
        topic_id: topic,
        title: ContentRef {
            content_id: Uuid::from_u128(0x93),
            version: 1,
        },
        body: ContentRef {
            content_id: Uuid::from_u128(0x94),
            version: 1,
        },
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: ideapot_application::MaterialAudience::TopicMembers,
        registered_by: owner,
        attachment: None,
        offline: None,
        connector: None,
    })
}

/// No table of the database still holds the text of what the last scenario
/// (the connector import) erased: every column of every table is searched
/// for it, so a projection, index, receipt or cache row that copied a body
/// would be found. The control text that stayed is found in the content table
/// alone.
async fn turso_no_residual_copies(harness: &TursoHarness) {
    let database = harness
        .active
        .lock()
        .await
        .clone()
        .expect("fresh database before the residual scan")
        .database
        .clone();
    let connection = connect(&database).expect("residual scan connection");
    let mut tables = Vec::new();
    let mut rows = connection
        .query(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            (),
        )
        .await
        .expect("table names");
    while let Some(row) = rows.next().await.expect("table row") {
        tables.push(row.get::<String>(0).expect("table name"));
    }
    let mut columns = Vec::new();
    for table in &tables {
        let mut rows = connection
            .query(&format!("PRAGMA table_info({table})"), ())
            .await
            .expect("column names");
        while let Some(row) = rows.next().await.expect("column row") {
            columns.push((table.clone(), row.get::<String>(1).expect("column name")));
        }
    }
    assert!(columns.len() > 30, "the schema was read");
    let holders = |needle: &'static str| {
        let (connection, columns) = (&connection, &columns);
        async move {
            let mut found = Vec::new();
            for (table, column) in columns {
                let count = upgrade_scalar(
                    connection,
                    &format!(
                        "SELECT COUNT(*) FROM {table} WHERE instr(CAST({column} AS TEXT), '{needle}') > 0"
                    ),
                )
                .await;
                if count > 0 {
                    found.push(format!("{table}.{column}"));
                }
            }
            found
        }
    };
    for erased in [
        "Online first text",
        "Online second text",
        "Online third text",
        "Online fourth text",
        "marker-2",
    ] {
        assert!(holders(erased).await.is_empty(), "{erased} is still stored");
    }
    assert_eq!(
        holders("Other online text").await,
        vec!["topic_content.body".to_owned()],
        "the control text is held by the content table alone"
    );
}

/// What the database itself holds after an erasure: the bodies are rows that
/// What the database itself holds after an erasure: the bodies are rows that
/// no longer exist, each erasure record names only the reference and its
/// request, an erasure that fails midway removes nothing and records nothing,
/// and the retry reaches the same rows as an uninterrupted one.
#[tokio::test]
async fn content_erasure_in_the_database() {
    use ideapot_application::ports::ContentEraserPort;

    let (_file, database) = UpgradeDb::open().await;
    migrate(&database).await.expect("erasure migrations");
    let commit = TursoCommit::new(database.clone());
    let stream = Uuid::from_u128(0x42501);
    let erased_id = Uuid::from_u128(0x42502);
    let kept_id = Uuid::from_u128(0x42504);
    let reference = |content_id: Uuid, version| ContentRef {
        content_id,
        version,
    };
    let write = |content_id: Uuid, version, body: &str| ideapot_application::ContentWrite {
        reference: reference(content_id, version),
        body: body.into(),
    };
    let event = DomainEvent::CommentAdded(ideapot_application::CommentAdded {
        comment_id: 1,
        author_id: "erasure".into(),
        body: "erasure fixture".into(),
        reputation_score: ideapot_kernel::Decimal::new(100, 0),
        parent_id: None,
        visibility: ideapot_application::CommentVisibility::Public,
    });
    let mut seed = upgrade_batch(0x1001, stream, 0, event);
    seed.content_writes = vec![
        write(erased_id, 1, "first"),
        write(erased_id, 2, "second"),
        write(kept_id, 1, "unrelated"),
    ];
    commit.commit(seed).await.expect("erasure fixture commit");
    let connection = connect(&database).expect("erasure inspection connection");
    let rows = |table: &'static str, content_id: Uuid| {
        let connection = &connection;
        async move {
            upgrade_scalar(
                connection,
                &format!("SELECT COUNT(*) FROM {table} WHERE content_id = '{content_id}'"),
            )
            .await
        }
    };
    let events_before = upgrade_scalar(&connection, "SELECT COUNT(*) FROM events").await;
    let doomed = vec![reference(erased_id, 1), reference(erased_id, 2)];
    let cause = Uuid::from_u128(0x42505);

    // The second delete fails: the first one is rolled back with it.
    connect(&database)
        .expect("erase fault installation connection")
        .execute_batch(&format!(
            "CREATE TRIGGER {FAULT_TRIGGER} BEFORE DELETE ON topic_content \
             WHEN OLD.version = 2 \
             BEGIN SELECT RAISE(ABORT, 'conformance erase failure'); END"
        ))
        .await
        .expect("install erase fault trigger");
    assert!(
        commit.erase(cause, &doomed).await.is_err(),
        "the failing delete"
    );
    assert_eq!(rows("topic_content", erased_id).await, 2);
    assert_eq!(rows("content_erasure", erased_id).await, 0);
    assert!(commit.erased(&doomed).await.expect("records").is_empty());
    connect(&database)
        .expect("erase fault removal connection")
        .execute_batch(&format!("DROP TRIGGER IF EXISTS {FAULT_TRIGGER};"))
        .await
        .expect("remove erase fault trigger");

    // The retry: no row is left for the erased content, a record names each
    // reference and the request, the unrelated row and the ledger are as
    // they were, and an erasure by a later request keeps the first cause.
    commit.erase(cause, &doomed).await.expect("retry");
    assert_eq!(rows("topic_content", erased_id).await, 0);
    assert_eq!(rows("content_erasure", erased_id).await, 2);
    assert_eq!(rows("topic_content", kept_id).await, 1);
    assert_eq!(rows("content_erasure", kept_id).await, 0);
    assert_eq!(
        upgrade_scalar(&connection, "SELECT COUNT(*) FROM events").await,
        events_before
    );
    commit
        .erase(Uuid::from_u128(0x42506), &doomed)
        .await
        .expect("a later request");
    let records = commit.erased(&doomed).await.expect("records");
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.cause_event_id == cause));
    assert_eq!(
        ideapot_application::ports::ContentStorePort::get(&commit, &doomed[0])
            .await
            .expect("read"),
        None
    );
}

async fn upgrade_scalar(connection: &turso::Connection, sql: &str) -> i64 {
    let mut rows = connection
        .query(sql, ())
        .await
        .expect("upgrade scalar query");
    rows.next()
        .await
        .expect("upgrade scalar rows")
        .expect("upgrade scalar row")
        .get::<i64>(0)
        .expect("upgrade scalar value")
}

#[tokio::test]
async fn populated_database_upgrade_backfills_topic_attribution() {
    let (_file, database) = UpgradeDb::open().await;
    migrate(&database).await.expect("initial migrations");
    let commit = TursoCommit::new(database.clone());
    let owner = Uuid::from_u128(0x50);
    let topic_a = Uuid::from_u128(0x51);
    let topic_b = Uuid::from_u128(0x52);
    let shared = Uuid::from_u128(0x53);
    // Populate a pre-0002 database: topic A opens on its own stream, then a
    // distinct material stream is attributed to topic A.
    let opened_position = commit
        .commit(upgrade_batch(1, topic_a, 0, opened_topic(owner, topic_a)))
        .await
        .expect("commit topic opened")
        .sequence_numbers[0];
    let material_position = commit
        .commit(upgrade_batch(
            2,
            shared,
            0,
            registered_material(owner, topic_a),
        ))
        .await
        .expect("commit material registered")
        .sequence_numbers[0];
    // Simulate upgrading a database whose data predates 0002: drop the
    // attribution table and re-run the migrations.
    connect(&database)
        .expect("pre-0002 connection")
        .execute_batch("DROP TABLE topic_workbench_stream_projection;")
        .await
        .expect("drop attribution table");
    migrate(&database).await.expect("upgrade migrations");
    let connection = connect(&database).expect("upgrade verification connection");
    assert_eq!(
        upgrade_scalar(
            &connection,
            &format!(
                "SELECT COUNT(*) FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{shared}' AND topic_id = '{topic_a}'"
            )
        )
        .await,
        1,
        "upgrade backfills the historical attribution"
    );
    assert_eq!(
        upgrade_scalar(
            &connection,
            &format!(
                "SELECT ledger_position FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{shared}'"
            )
        )
        .await,
        i64::try_from(material_position.0).unwrap(),
        "backfilled attribution keeps the attributed ledger position"
    );
    // The stale guard from before the material event must now conflict; on
    // an unbackfilled table it would wrongly succeed.
    let mut stale = upgrade_batch(
        3,
        Uuid::from_u128(0x54),
        0,
        registered_material(owner, topic_a),
    );
    stale.topic_guard = Some(TopicSnapshotGuard::for_topic(topic_a, opened_position));
    assert_eq!(
        commit.commit(stale).await,
        Err(PortError::Conflict),
        "backfilled attribution restores the stale topic guard"
    );
    // A foreign topic guard still ignores this history.
    let mut foreign = upgrade_batch(
        4,
        Uuid::from_u128(0x55),
        0,
        registered_material(owner, topic_a),
    );
    foreign.topic_guard = Some(TopicSnapshotGuard::for_topic(topic_b, opened_position));
    commit.commit(foreign).await.expect("foreign guard passes");
    // A stream whose first attribution predates 0002 keeps topic A even
    // after a later topic B event and a re-run of the backfill.
    commit
        .commit(upgrade_batch(
            5,
            shared,
            1,
            registered_material(owner, topic_b),
        ))
        .await
        .expect("reattributed event commits");
    migrate(&database)
        .await
        .expect("idempotent re-run of migrations");
    assert_eq!(
        upgrade_scalar(
            &connection,
            &format!(
                "SELECT COUNT(*) FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{shared}' AND topic_id = '{topic_b}'"
            )
        )
        .await,
        0,
        "re-running the backfill never reassigns the first topic"
    );
    assert_eq!(
        upgrade_scalar(
            &connection,
            &format!(
                "SELECT COUNT(*) FROM topic_workbench_stream_projection \
                 WHERE stream_id = '{shared}' AND topic_id = '{topic_a}'"
            )
        )
        .await,
        1,
        "the stream keeps its pre-0002 first attribution"
    );
}

// Story 3.5: a file whose 0005 `material_attachment` predates per-version
// originals keeps every row as version 1 after the 0007 rebuild, and a rerun
// of the migrations leaves the rebuilt table as it is.
#[tokio::test]
async fn pre_0007_attachment_rows_become_version_one() {
    use ideapot_application::{
        ports::ContentStorePort, BlobKey, BlobRef, ExtractionState, InputChannel,
        MaterialAttachment, PDF_MEDIA_TYPE,
    };
    let (_file, database) = UpgradeDb::open().await;
    let connection = connect(&database).expect("pre-0007 connection");
    connection
        .execute_batch(include_str!(
            "../../../migrations-turso/0005_material_attachment.sql"
        ))
        .await
        .expect("0005 schema");
    let material = Uuid::from_u128(0x3501);
    let blob = BlobRef::of(BlobKey(Uuid::from_u128(0x3502)), b"%PDF-1.7 pre-0007");
    connection
        .execute(
            "INSERT INTO material_attachment\
             (material_id,topic_id,blob_key,digest,size_bytes,media_type,channel,extraction) \
             VALUES (?,?,?,?,?,?,'Pdf','Unconfirmed')",
            vec![
                turso::Value::Text(material.to_string()),
                turso::Value::Text(Uuid::from_u128(0x3503).to_string()),
                turso::Value::Text(blob.key.0.to_string()),
                turso::Value::Text(blob.digest.to_string()),
                turso::Value::Integer(i64::try_from(blob.size_bytes).unwrap()),
                turso::Value::Text(PDF_MEDIA_TYPE.into()),
            ],
        )
        .await
        .expect("pre-0007 attachment row");
    migrate(&database).await.expect("0007 upgrade");
    migrate(&database)
        .await
        .expect("idempotent re-run of migrations");
    let commit = TursoCommit::new(database.clone());
    assert_eq!(
        commit.attachment(material, 1).await,
        Ok(Some(MaterialAttachment {
            channel: InputChannel::Pdf,
            blob,
            media_type: PDF_MEDIA_TYPE.into(),
            extraction: ExtractionState::Unconfirmed,
            extraction_issue: None,
        })),
        "the registration original becomes version 1"
    );
    assert_eq!(commit.attachment(material, 2).await, Ok(None));
    let connection = connect(&database).expect("post-0007 connection");
    assert_eq!(
        upgrade_scalar(
            &connection,
            "SELECT COUNT(*) FROM material_attachment WHERE version = 1"
        )
        .await,
        1,
        "the rebuild copies every row exactly once"
    );
}

// Regression for the review 2.8 finding: the shared suite only fails a
// publication before any entry mutation (transition guards and the version
// CAS), so a rollback regression that commits a partially applied
// publication would go undetected. These Turso-local tests abort the real
// adapter's SECOND entry statement — after the version advance and one entry
// write — and inspect the surviving state through a separate connection
// before any repairing retry.

async fn install_second_entry_fault(database: &Arc<turso::Database>, name: &str) {
    connect(database)
        .expect("projection fault installation connection")
        .execute_batch(&format!(
            "CREATE TRIGGER {FAULT_TRIGGER} BEFORE INSERT ON projection_state_entries \
             BEGIN SELECT CASE WHEN (SELECT COUNT(*) FROM projection_state_entries \
             WHERE projection_name = '{name}') >= 1 \
             THEN RAISE(ABORT, 'conformance fault: second projection entry') END; END"
        ))
        .await
        .expect("install projection publication fault trigger");
}

async fn drop_projection_fault(database: &Arc<turso::Database>) {
    connect(database)
        .expect("projection fault removal connection")
        .execute_batch(&format!("DROP TRIGGER IF EXISTS {FAULT_TRIGGER};"))
        .await
        .expect("remove projection publication fault trigger");
}

async fn projection_table_count(connection: &turso::Connection, table: &str, name: &str) -> i64 {
    upgrade_scalar(
        connection,
        &format!("SELECT COUNT(*) FROM {table} WHERE projection_name = '{name}'"),
    )
    .await
}

fn version(generation: u64, checkpoint: u64) -> ProjectionVersion {
    ProjectionVersion {
        generation,
        checkpoint: LedgerPosition(checkpoint),
    }
}

#[tokio::test]
async fn projection_publication_failure_rolls_back_version_and_entries() {
    let (_file, database) = UpgradeDb::open().await;
    migrate(&database)
        .await
        .expect("projection fault migrations");
    let store = TursoCommit::new(database.clone()).projections();
    let name = "rollback-regression";
    let keys = vec!["k1".to_string(), "k2".to_string()];
    let before = store.read(name, &keys).await.expect("pre-publication read");
    assert_eq!(before.version, version(0, 0));
    assert!(before.states.is_empty(), "the name starts unpublished");

    // Abort the second entry insert: the version row has advanced and the
    // first put has already mutated projection_state_entries.
    install_second_entry_fault(&database, name).await;
    let faulted = store.publish_incremental(
        name,
        version(0, 0),
        version(0, 5),
        vec![
            ProjectionWrite::Put {
                key: "k1".into(),
                state: vec![1, 1],
            },
            ProjectionWrite::Put {
                key: "k2".into(),
                state: vec![2, 2],
            },
        ],
    );
    assert!(
        matches!(faulted.await, Err(PortError::Unavailable(_))),
        "the armed trigger must fail the publication loudly"
    );

    // Inspect the surviving state BEFORE any retry: a partial publication
    // (advanced version row or first entry) must have been rolled back.
    let connection = connect(&database).expect("post-fault inspection connection");
    assert_eq!(
        projection_table_count(&connection, "projection_state_versions", name).await,
        0,
        "failed publication leaves no version row"
    );
    assert_eq!(
        projection_table_count(&connection, "projection_state_entries", name).await,
        0,
        "failed publication leaves no entries"
    );
    let after = store.read(name, &keys).await.expect("post-fault read");
    assert_eq!(after.version, version(0, 0));
    assert!(
        after.states.is_empty(),
        "the port still reports unpublished"
    );

    // The identical publication succeeds once the trigger is gone.
    drop_projection_fault(&database).await;
    store
        .publish_incremental(
            name,
            version(0, 0),
            version(0, 5),
            vec![
                ProjectionWrite::Put {
                    key: "k1".into(),
                    state: vec![1, 1],
                },
                ProjectionWrite::Put {
                    key: "k2".into(),
                    state: vec![2, 2],
                },
            ],
        )
        .await
        .expect("retry after fault removal publishes");
    let recovered = store.read(name, &keys).await.expect("recovered read");
    assert_eq!(recovered.version, version(0, 5));
    assert_eq!(
        recovered.states,
        std::collections::BTreeMap::from([
            ("k1".to_string(), vec![1, 1]),
            ("k2".to_string(), vec![2, 2]),
        ])
    );
}

#[tokio::test]
async fn projection_rebuild_failure_rolls_back_deletion_and_entries() {
    let (_file, database) = UpgradeDb::open().await;
    migrate(&database)
        .await
        .expect("projection fault migrations");
    let store = TursoCommit::new(database.clone()).projections();
    let name = "rebuild-rollback-regression";
    // A published baseline that a faulted rebuild must leave fully intact.
    store
        .publish_incremental(
            name,
            version(0, 0),
            version(0, 3),
            vec![
                ProjectionWrite::Put {
                    key: "k1".into(),
                    state: vec![1, 1],
                },
                ProjectionWrite::Put {
                    key: "k2".into(),
                    state: vec![2, 2],
                },
            ],
        )
        .await
        .expect("baseline publication");
    let baseline = store
        .read(name, &["k1".to_string(), "k2".to_string()])
        .await
        .expect("baseline read");
    assert_eq!(baseline.version, version(0, 3));

    // The rebuild deletes both baseline entries, inserts the first
    // replacement, then aborts on the second — proving the preceding DELETE
    // and partial replacement are undone too.
    install_second_entry_fault(&database, name).await;
    let faulted = store.publish_rebuild(
        name,
        baseline.version,
        version(1, 3),
        std::collections::BTreeMap::from([
            ("alpha".to_string(), vec![7, 7]),
            ("beta".to_string(), vec![8, 8]),
        ]),
    );
    assert!(
        matches!(faulted.await, Err(PortError::Unavailable(_))),
        "the armed trigger must fail the rebuild loudly"
    );

    // The exact original version and entries survive the faulted rebuild.
    let connection = connect(&database).expect("post-fault inspection connection");
    assert_eq!(
        projection_table_count(&connection, "projection_state_entries", name).await,
        2,
        "faulted rebuild leaves the prior entries intact"
    );
    let after = store
        .read(name, &["k1".to_string(), "k2".to_string()])
        .await
        .expect("post-fault read");
    assert_eq!(after.version, baseline.version);
    assert_eq!(after.states, baseline.states);

    // The identical rebuild succeeds once the trigger is gone.
    drop_projection_fault(&database).await;
    store
        .publish_rebuild(
            name,
            baseline.version,
            version(1, 3),
            std::collections::BTreeMap::from([
                ("alpha".to_string(), vec![7, 7]),
                ("beta".to_string(), vec![8, 8]),
            ]),
        )
        .await
        .expect("retry after fault removal rebuilds");
    let recovered = store
        .read(name, &["alpha".to_string(), "beta".to_string()])
        .await
        .expect("recovered read");
    assert_eq!(recovered.version, version(1, 3));
    assert_eq!(
        recovered.states,
        std::collections::BTreeMap::from([
            ("alpha".to_string(), vec![7, 7]),
            ("beta".to_string(), vec![8, 8]),
        ])
    );
}

// ── Epic 2 retro A3: in-place upgrade of first-adapter (f003219) files ──────

/// The f003219 canonical encoders: UUIDs were `u` + the ASCII decimal of the
/// u128, everything else matches the frozen codec format.
mod f003219_canonical {
    use ideapot_kernel::Uuid;

    fn tagged(tag: u8, ascii: &str) -> Vec<u8> {
        let mut out = vec![tag];
        out.extend_from_slice(&(ascii.len() as u64).to_be_bytes());
        out.extend_from_slice(ascii.as_bytes());
        out
    }
    pub fn u64(value: u64) -> Vec<u8> {
        tagged(b'u', &value.to_string())
    }
    pub fn i64(value: i64) -> Vec<u8> {
        tagged(b'i', &value.to_string())
    }
    pub fn string(value: &str) -> Vec<u8> {
        tagged(b's', value)
    }
    pub fn uuid(value: Uuid) -> Vec<u8> {
        tagged(b'u', &value.as_u128().to_string())
    }
    pub fn array(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![b'a'];
        out.extend_from_slice(&(items.len() as u64).to_be_bytes());
        for item in items {
            out.extend_from_slice(&(item.len() as u64).to_be_bytes());
            out.extend_from_slice(item);
        }
        out
    }
    pub fn map(mut fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
        fields.sort_by(|a, b| a.0.cmp(b.0));
        let mut out = vec![b'm'];
        out.extend_from_slice(&(fields.len() as u64).to_be_bytes());
        for (key, value) in fields {
            out.extend_from_slice(&(key.len() as u64).to_be_bytes());
            out.extend_from_slice(key.as_bytes());
            out.extend_from_slice(&(value.len() as u64).to_be_bytes());
            out.extend_from_slice(&value);
        }
        out
    }
    pub fn content_ref(content_id: Uuid, version: u64) -> Vec<u8> {
        map(vec![
            ("content_id", uuid(content_id)),
            ("version", u64(version)),
        ])
    }
    pub fn root(inner: Vec<u8>) -> Vec<u8> {
        let mut out = vec![ideapot_kernel::canonical::CANONICAL_VERSION];
        out.extend_from_slice(&inner);
        out
    }
}

struct LegacyFile {
    owner: Uuid,
    member: Uuid,
    topic: Uuid,
    open_command: Uuid,
    admit_command: Uuid,
    /// A second topic, owned by someone else, whose legacy ids overlap the
    /// first topic's (1) — its chain must restart at genesis on its own.
    other_topic: Uuid,
    /// An AI session stream whose `EvidenceUsed` (legacy id 0, the same as
    /// the first topic's `TopicOpened`) references legacy event 0.
    session: Uuid,
}

async fn legacy_execute(connection: &turso::Connection, sql: &str, params: Vec<turso::Value>) {
    connection
        .execute(sql, params)
        .await
        .expect("write f003219 fixture row");
}

/// Build a database exactly as the f003219 adapter left it: only 0001's
/// schema, numeric `metadata.event_id` (the process-local counter),
/// idempotency-key envelope ids, old-encoding payloads, and a chain the
/// current header encoding cannot verify; plus the seeded TopicMember
/// receipt with its numeric `event_id`.
#[allow(clippy::disallowed_types)] // legacy metadata JSON is genuine fixture input
async fn write_f003219_file(database: &turso::Database, receipt_event_id: u64) -> LegacyFile {
    use sha2::{Digest, Sha256};
    let connection = connect(database).expect("fixture connection");
    connection
        .execute_batch(include_str!(
            "../../../migrations-turso/0001_commit_ledger.sql"
        ))
        .await
        .expect("f003219 schema");
    let file = LegacyFile {
        owner: Uuid::new_v4(),
        member: Uuid::new_v4(),
        topic: Uuid::new_v4(),
        open_command: Uuid::new_v4(),
        admit_command: Uuid::new_v4(),
        other_topic: Uuid::new_v4(),
        session: Uuid::new_v4(),
    };
    let other_owner = Uuid::new_v4();
    let title = ContentRef {
        content_id: Uuid::new_v4(),
        version: 1,
    };
    let purpose = ContentRef {
        content_id: Uuid::new_v4(),
        version: 1,
    };
    for (reference, body) in [(&title, "Legacy topic"), (&purpose, "Legacy purpose")] {
        legacy_execute(
            &connection,
            "INSERT INTO topic_content(content_id,version,body) VALUES (?,?,?)",
            vec![
                turso::Value::Text(reference.content_id.to_string()),
                turso::Value::Integer(1),
                turso::Value::Text(body.into()),
            ],
        )
        .await;
    }
    let opened = |topic: Uuid, owner: Uuid| {
        let event = ideapot_application::TopicOpened {
            schema_version: 1,
            topic_id: topic,
            owner_id: owner,
            title: title.clone(),
            purpose: purpose.clone(),
        };
        let payload = f003219_canonical::root(f003219_canonical::map(vec![
            ("owner_id", f003219_canonical::uuid(owner)),
            (
                "purpose",
                f003219_canonical::content_ref(purpose.content_id, 1),
            ),
            ("schema_version", f003219_canonical::u64(1)),
            ("title", f003219_canonical::content_ref(title.content_id, 1)),
            ("topic_id", f003219_canonical::uuid(topic)),
        ]));
        (payload, serde_json::to_value(&event).unwrap())
    };
    let admitted = |topic: Uuid| {
        let event = ideapot_application::TopicMemberAdmitted {
            schema_version: 1,
            topic_id: topic,
            member_id: file.member,
        };
        let payload = f003219_canonical::root(f003219_canonical::map(vec![
            ("member_id", f003219_canonical::uuid(file.member)),
            ("schema_version", f003219_canonical::u64(1)),
            ("topic_id", f003219_canonical::uuid(topic)),
        ]));
        (payload, serde_json::to_value(&event).unwrap())
    };
    let evidence = {
        let output = ContentRef {
            content_id: Uuid::new_v4(),
            version: 1,
        };
        let recipient = file.owner;
        let event = ideapot_application::AiSessionEvent::EvidenceUsed {
            output_id: output.clone(),
            purpose: "answer-assembly".to_owned(),
            facilitation_mode: None,
            recipient_id: recipient,
            model_id: "test-model".to_owned(),
            assembly_version: "1".to_owned(),
            used_content: vec![],
            used_event_ids: vec![],
            authorization_position: 1,
            excluded_count: 0,
            excluded_reason: String::new(),
        };
        let payload = f003219_canonical::root(f003219_canonical::map(vec![
            ("assembly_version", f003219_canonical::string("1")),
            ("authorization_position", f003219_canonical::i64(1)),
            ("event_type", f003219_canonical::string("EvidenceUsed")),
            ("excluded_count", f003219_canonical::u64(0)),
            ("excluded_reason", f003219_canonical::string("")),
            ("model_id", f003219_canonical::string("test-model")),
            (
                "output_id",
                f003219_canonical::content_ref(output.content_id, 1),
            ),
            ("purpose", f003219_canonical::string("answer-assembly")),
            ("recipient_id", f003219_canonical::uuid(recipient)),
            ("used_content", f003219_canonical::array(&[])),
            (
                "used_event_ids",
                f003219_canonical::array(&[f003219_canonical::u64(0)]),
            ),
        ]));
        let mut json = serde_json::to_value(&event).unwrap();
        // f003219 wire form: numeric event ids (pre-patch `EventId = u64`).
        json["EvidenceUsed"]["used_event_ids"] = serde_json::json!([0u64]);
        (payload, json)
    };
    // (stream, version, type, command, actor, (payload, event JSON), legacy id)
    let rows = [
        (
            file.topic,
            1i64,
            "TopicOpened",
            file.open_command,
            file.owner,
            opened(file.topic, file.owner),
            0u64,
        ),
        (
            file.topic,
            2,
            "TopicMemberAdmitted",
            file.admit_command,
            file.owner,
            admitted(file.topic),
            1,
        ),
        (
            file.other_topic,
            1,
            "TopicOpened",
            Uuid::new_v4(),
            other_owner,
            opened(file.other_topic, other_owner),
            1,
        ),
        (
            file.other_topic,
            2,
            "TopicMemberAdmitted",
            Uuid::new_v4(),
            other_owner,
            admitted(file.other_topic),
            3,
        ),
        (
            file.session,
            1,
            "AiSession",
            Uuid::new_v4(),
            file.owner,
            evidence,
            0,
        ),
    ];
    for (index, (stream, version, event_type, command, actor, (payload, event), legacy_id)) in
        rows.into_iter().enumerate()
    {
        let metadata = serde_json::json!({
            "event": event,
            "event_id": legacy_id,
            "causation_id": command,
            "correlation_id": command,
            "recorded_at_micros": true,
        });
        legacy_execute(
            &connection,
            "INSERT INTO events(stream_id,stream_version,schema_version,event_type,command_id,\
             actor_kind,actor_id,payload,metadata,event_hash,prev_hash,recorded_at) \
             VALUES (?,?,1,?,?,'Human',?,?,?,?,?,?)",
            vec![
                turso::Value::Text(stream.to_string()),
                turso::Value::Integer(version),
                turso::Value::Text(event_type.into()),
                turso::Value::Text(command.to_string()),
                turso::Value::Text(actor.to_string()),
                turso::Value::Blob(payload),
                turso::Value::Text(metadata.to_string()),
                // The old header encoding is gone; these opaque links stand in
                // for the old chain, which the upgrade never trusts.
                turso::Value::Blob(vec![index as u8 + 1; 32]),
                turso::Value::Blob(vec![index as u8; 32]),
                turso::Value::Integer(1_792_800_000_000_000 + index as i64),
            ],
        )
        .await;
    }
    let request = ideapot_application::MembershipRequest {
        command_id: file.admit_command,
        topic_id: file.topic,
        member_id: file.member,
        action: ideapot_application::MembershipAction::Admit,
    };
    let digest: [u8; 32] = Sha256::digest(serde_json::to_vec(&request).unwrap()).into();
    let receipt = serde_json::json!({
        "topic_id": file.topic,
        "member_id": file.member,
        "event_id": receipt_event_id,
    });
    legacy_execute(
        &connection,
        "INSERT INTO command_idempotency(principal_id,command_type,scope_marker,idempotency_key,\
         request_digest,result_bytes,sequence_numbers,cursor_tokens) \
         VALUES (?,'TopicMember',?,?,?,?,'[2]','[\"turso:2\"]')",
        vec![
            turso::Value::Text(file.owner.to_string()),
            turso::Value::Text(file.topic.to_string()),
            turso::Value::Text(file.admit_command.to_string()),
            turso::Value::Blob(digest.to_vec()),
            turso::Value::Blob(serde_json::to_vec(&receipt).unwrap()),
        ],
    )
    .await;
    file
}

/// Every stored event and receipt byte, for rollback / rerun comparisons.
async fn legacy_file_bytes(database: &turso::Database) -> Vec<Vec<u8>> {
    let connection = connect(database).expect("snapshot connection");
    let mut out = Vec::new();
    let mut rows = connection
        .query(
            "SELECT payload, metadata, event_hash, prev_hash FROM events ORDER BY sequence_number",
            (),
        )
        .await
        .expect("event snapshot");
    while let Some(row) = rows.next().await.expect("event row") {
        out.push(row.get::<Vec<u8>>(0).expect("payload"));
        out.push(row.get::<String>(1).expect("metadata").into_bytes());
        out.push(row.get::<Vec<u8>>(2).expect("event_hash"));
        out.push(row.get::<Vec<u8>>(3).expect("prev_hash"));
    }
    let mut rows = connection
        .query(
            "SELECT result_bytes FROM command_idempotency ORDER BY idempotency_key",
            (),
        )
        .await
        .expect("receipt snapshot");
    while let Some(row) = rows.next().await.expect("receipt row") {
        out.push(row.get::<Vec<u8>>(0).expect("result_bytes"));
    }
    out
}

fn legacy_store(commit: TursoCommit) -> ideapot_adapters::turso::TursoTopicStore {
    // The topic store reads its cursor key from the runtime environment.
    std::env::set_var("CURSOR_KEY", hex::encode([9u8; 32]));
    ideapot_adapters::turso::TursoTopicStore::new(commit).expect("topic store")
}

#[tokio::test]
async fn f003219_file_upgrades_in_place_and_replays_membership() {
    use ideapot_adapters::{
        determinism::{SystemClock, UuidV7Id},
        legacy_identity::legacy_event_uuid,
    };
    use ideapot_application::{
        handle_membership,
        ports::{AccessReadPort, LedgerReaderPort, TopicListPort},
        MembershipAction, MembershipRequest, MembershipResult, Principal,
    };

    let (_file, database) = UpgradeDb::open().await;
    let legacy = write_f003219_file(&database, 1).await;
    migrate(&database).await.expect("upgrade f003219 file");

    // The current reader decodes the original events with durable ids.
    let commit = TursoCommit::new(database.clone());
    let events = commit
        .ledger()
        .load_events(legacy.topic)
        .await
        .expect("current reader decodes upgraded events");
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0].header.event_id,
        legacy_event_uuid(legacy.topic, 0)
    );
    assert_eq!(events[0].header.causation_id, legacy.open_command);
    assert_eq!(
        events[1].header.event_id,
        legacy_event_uuid(legacy.topic, 1)
    );
    assert_eq!(events[1].header.correlation_id, legacy.admit_command);
    let other = commit
        .ledger()
        .load_events(legacy.other_topic)
        .await
        .expect("second legacy stream decodes");
    assert_eq!(
        other
            .iter()
            .map(|event| event.header.event_id)
            .collect::<Vec<_>>(),
        vec![
            legacy_event_uuid(legacy.other_topic, 1),
            legacy_event_uuid(legacy.other_topic, 3)
        ]
    );
    // The cross-stream evidence reference resolves to the source row (the
    // first topic's TopicOpened), not to the session row sharing its id.
    let session = commit
        .ledger()
        .load_events(legacy.session)
        .await
        .expect("session stream decodes");
    let DomainEvent::AiSession(ideapot_application::AiSessionEvent::EvidenceUsed {
        used_event_ids,
        ..
    }) = &session[0].event
    else {
        panic!("expected EvidenceUsed");
    };
    assert_eq!(*used_event_ids, vec![events[0].header.event_id]);

    // Every upgraded stream's chain restarts at genesis and links row by
    // row, with each stored hash recomputed from the decoded header.
    let connection = connect(&database).expect("chain connection");
    for (stream, decoded) in [
        (legacy.topic, &events),
        (legacy.other_topic, &other),
        (legacy.session, &session),
    ] {
        let mut rows = connection
            .query(
                "SELECT event_hash, prev_hash FROM events WHERE stream_id = ? \
                 ORDER BY stream_version",
                vec![turso::Value::Text(stream.to_string())],
            )
            .await
            .expect("chain rows");
        let mut prev = ideapot_kernel::hashchain::genesis_prev_hash();
        let mut seen = 0;
        while let Some(row) = rows.next().await.expect("chain row") {
            let stored_hash = row.get::<Vec<u8>>(0).expect("event_hash");
            let stored_prev = row.get::<Vec<u8>>(1).expect("prev_hash");
            let expected = ideapot_kernel::hashchain::event_hash(&prev, &decoded[seen].header);
            assert_eq!(
                stored_prev.as_slice(),
                prev.as_bytes().as_slice(),
                "{stream}"
            );
            assert_eq!(
                stored_hash.as_slice(),
                expected.as_bytes().as_slice(),
                "{stream}"
            );
            prev = expected;
            seen += 1;
        }
        assert_eq!(seen, decoded.len(), "{stream}");
    }

    // The hash-verified topic projection replays and serves the topic.
    let store = Arc::new(legacy_store(commit.clone()));
    let access = store
        .topic_access_snapshot(legacy.topic)
        .await
        .expect("hash-verified catch-up")
        .expect("upgraded topic exists");
    assert!(access.facts.members.contains(&legacy.member));
    assert_eq!(access.facts.version, 2);
    let other_access = store
        .topic_access_snapshot(legacy.other_topic)
        .await
        .expect("hash-verified catch-up of the second stream")
        .expect("second upgraded topic exists");
    assert!(other_access.facts.members.contains(&legacy.member));
    let (topics, _) = store.list_topics(legacy.owner).await.expect("topic list");
    assert_eq!(topics.len(), 1);
    assert_eq!(topics[0].0.title, "Legacy topic");

    // The seeded TopicMember command replays its rewritten receipt.
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: legacy.owner.to_string(),
        },
    };
    let replayed = handle_membership(
        &commit,
        store.clone(),
        &UuidV7Id,
        &SystemClock::default(),
        &principal,
        MembershipRequest {
            command_id: legacy.admit_command,
            topic_id: legacy.topic,
            member_id: legacy.member,
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("seed replay succeeds");
    assert_eq!(
        replayed,
        MembershipResult {
            topic_id: legacy.topic,
            member_id: legacy.member,
            event_id: legacy_event_uuid(legacy.topic, 1),
        }
    );
    let connection = connect(&database).expect("count connection");
    assert_eq!(
        upgrade_scalar(&connection, "SELECT COUNT(*) FROM events").await,
        5,
        "replay must not append"
    );

    // A rerun on the now-current file changes no byte.
    let before = legacy_file_bytes(&database).await;
    migrate(&database).await.expect("rerun");
    assert_eq!(legacy_file_bytes(&database).await, before);
}

#[tokio::test]
async fn f003219_upgrade_failure_rolls_back_every_row() {
    let (_file, database) = UpgradeDb::open().await;
    // The receipt claims legacy id 7, but its committed event carried 1: the
    // receipt pass fails after the event rewrites ran in the same transaction.
    write_f003219_file(&database, 7).await;
    let before = legacy_file_bytes(&database).await;
    let error = migrate(&database)
        .await
        .expect_err("mismatching receipt must fail the upgrade");
    assert!(format!("{error:?}").contains("does not match"), "{error:?}");
    assert_eq!(
        legacy_file_bytes(&database).await,
        before,
        "a failed upgrade leaves the original file rows"
    );
}

// Cutover: a file that holds earlier list-shaped approvals gets keyed
// approvals from the LAST list only, each listed topic at version 1; the list
// rows stay, and a rerun of the migrations leaves the seeded keys as they are.
#[tokio::test]
async fn earlier_list_shaped_approvals_seed_keys_from_the_last_list_only() {
    let (_file, database) = UpgradeDb::open().await;
    migrate(&database).await.expect("current schema");
    let connection = connect(&database).expect("pre-seed connection");
    let (a, b, c) = (
        Uuid::from_u128(0x7F11),
        Uuid::from_u128(0x7F12),
        Uuid::from_u128(0x7F13),
    );
    let approver = Uuid::from_u128(0x7F01);
    for (position, model, topics) in [
        (5_i64, "model-early", vec![a, b]),
        (9, "model-last", vec![b, c]),
    ] {
        connection
            .execute(
                "INSERT INTO data_processing_approval \
                 (approval_id,provider,model_id,purpose,store_responses,hosted_tools,\
                  approver_id,approved_topic_ids,ledger_position) \
                 VALUES (?,'openai',?,'demo',0,'[]',?,?,?)",
                vec![
                    turso::Value::Text(Uuid::from_u128(0x7F20 + position as u128).to_string()),
                    turso::Value::Text(model.into()),
                    turso::Value::Text(approver.to_string()),
                    turso::Value::Text(
                        serde_json::to_string(
                            &topics.iter().map(Uuid::to_string).collect::<Vec<_>>(),
                        )
                        .expect("topic list"),
                    ),
                    turso::Value::Integer(position),
                ],
            )
            .await
            .expect("list-shaped approval row");
    }
    assert_eq!(
        upgrade_scalar(
            &connection,
            "SELECT COUNT(*) FROM data_processing_key_approval"
        )
        .await,
        0,
        "no key exists before the seed"
    );
    migrate(&database).await.expect("seeding migration");
    migrate(&database).await.expect("rerun leaves the seed");
    let connection = connect(&database).expect("post-seed connection");
    assert_eq!(
        upgrade_scalar(
            &connection,
            "SELECT COUNT(*) FROM data_processing_key_approval"
        )
        .await,
        2
    );
    for topic in [b, c] {
        assert_eq!(
            upgrade_scalar(
                &connection,
                &format!(
                    "SELECT COUNT(*) FROM data_processing_key_approval \
                     WHERE topic_id = '{topic}' AND model_id = 'model-last' \
                       AND version = 1 AND ledger_position = 9 AND revoked_by IS NULL"
                )
            )
            .await,
            1,
            "{topic}: seeded by the last list at version 1"
        );
    }
    assert_eq!(
        upgrade_scalar(
            &connection,
            &format!("SELECT COUNT(*) FROM data_processing_key_approval WHERE topic_id = '{a}'")
        )
        .await,
        0,
        "a topic of an earlier list only has no approval"
    );
    assert_eq!(
        upgrade_scalar(&connection, "SELECT COUNT(*) FROM data_processing_approval").await,
        2,
        "the list-shaped history stays"
    );
}

// Own runtime thread with a large stack: the boxed scenario futures are still
// deep when polled, and a Turso runner thread has little margin.
#[test]
fn turso_stream_checkpoint_conformance() {
    let runner = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(async {
                    ideapot_application::testkit::conformance::stream_checkpoint::run(
                        &TursoHarness::default(),
                    )
                    .await
                })
        })
        .expect("spawn runner");
    let scenarios = runner.join().expect("checkpoint conformance");
    assert!(scenarios > 0, "no checkpoint scenario ran");
}

// Own runtime thread with a large stack, as for the checkpoint scenario.
#[test]
fn turso_ledger_verification_conformance() {
    let runner = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(async {
                    ideapot_application::testkit::conformance::ledger_verification::run(
                        &TursoHarness::default(),
                    )
                    .await
                })
        })
        .expect("spawn runner");
    let scenarios = runner.join().expect("ledger verification conformance");
    assert!(scenarios > 0, "no ledger verification scenario ran");
}

// A stored stream id in any spelling but the canonical lowercase hyphenated
// one is row corruption: the checkpoint read must fail, not normalize it.
#[tokio::test]
async fn checkpoint_read_rejects_noncanonical_stream_id_text() {
    use ideapot_application::ports::{StreamCheckpointReadError, StreamCheckpointReadPort};
    let (guard, database) = UpgradeDb::open().await;
    migrate(&database).await.expect("migrate");
    let connection = connect(&database).expect("connection");
    connection
        .execute(
            "INSERT INTO events(stream_id,stream_version,schema_version,event_type,command_id,\
             actor_kind,actor_id,payload,metadata,event_hash,prev_hash,recorded_at) \
             VALUES (?,1,1,'t','c','Human','a',?,'{}',?,?,1)",
            vec![
                turso::Value::Text("00000000-0000-0000-0000-00000000000A".into()),
                turso::Value::Blob(vec![0]),
                turso::Value::Blob(vec![1; 32]),
                turso::Value::Blob(vec![0; 32]),
            ],
        )
        .await
        .expect("insert corrupt row");
    let commit = TursoCommit::new(database.clone());
    let outcome = ideapot_adapters::turso::TursoLedger::new(&commit)
        .read_stream_tails(None)
        .await;
    assert!(
        matches!(outcome, Err(StreamCheckpointReadError::Storage(_))),
        "uppercase stream id text must be refused"
    );
    drop(guard);
}

#[tokio::test]
async fn upgrade_marks_existing_revision_uploads_unsettled_once() {
    let (_file, database) = UpgradeDb::open().await;
    migrate(&database).await.expect("initial migrations");
    let connection = connect(&database).expect("upgrade connection");
    let (revision, committed, untargeted, material) = (
        Uuid::from_u128(0x61),
        Uuid::from_u128(0x62),
        Uuid::from_u128(0x63),
        Uuid::from_u128(0x64),
    );
    let (owner, topic) = (Uuid::from_u128(0x65), Uuid::from_u128(0x66));
    // Reservations an older writer left: it recorded no put marker.
    connection
        .execute_batch(&format!(
            "INSERT INTO attachment_reservation(blob_key,principal_id,topic_id,state,\
                 reserved_at_micros,expires_at_micros,material_id,target_material_id) VALUES \
             ('{revision}','{owner}','{topic}','reclaiming',1,2,NULL,'{material}'), \
             ('{committed}','{owner}','{topic}','committed',1,2,'{material}','{material}'), \
             ('{untargeted}','{owner}','{topic}','reserved',1,2,NULL,NULL); \
             DROP TABLE attachment_put_unsettled;"
        ))
        .await
        .expect("populate pre-0013 database");
    migrate(&database).await.expect("upgrade migrations");
    let count = |key: Uuid| {
        format!("SELECT COUNT(*) FROM attachment_put_unsettled WHERE blob_key = '{key}'")
    };
    let connection = connect(&database).expect("verification connection");
    assert_eq!(upgrade_scalar(&connection, &count(revision)).await, 1);
    assert_eq!(upgrade_scalar(&connection, &count(committed)).await, 0);
    assert_eq!(upgrade_scalar(&connection, &count(untargeted)).await, 0);
    // A writer settles it; a later start must not mark it again.
    connection
        .execute_batch("DELETE FROM attachment_put_unsettled;")
        .await
        .expect("settle");
    migrate(&database).await.expect("re-run migrations");
    assert_eq!(upgrade_scalar(&connection, &count(revision)).await, 0);
}
