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
        let commit = TursoCommit::new(database.clone());
        let backend = Arc::new(ActiveBackend {
            database,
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
        }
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

    /// Closing the masked-partial-persistence gap: a faulted commit must not
    /// leave stream → topic attribution behind, or the shared retry would
    /// upsert over a surviving row and mask the atomicity break.
    async fn assert_attribution_rolled_back(&self, streams: &[String]) {
        let connection = connect(&self.backend.database).expect("attribution check connection");
        let mut statement = connection
            .prepare("SELECT COUNT(*) FROM topic_workbench_stream_projection WHERE stream_id = ?")
            .await
            .expect("prepare attribution check");
        for stream in streams {
            let mut rows = statement
                .query(vec![::turso::Value::Text(stream.clone())])
                .await
                .expect("query attribution check");
            let row = rows
                .next()
                .await
                .expect("attribution check rows")
                .expect("attribution count row");
            assert_eq!(
                row.get::<i64>(0).expect("attribution count"),
                0,
                "faulted commit left attribution for stream {stream}"
            );
        }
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
        let result = self.inner.commit(batch).await;
        if result.is_err() && *self.backend.armed.lock().expect("fault state") {
            self.assert_attribution_rolled_back(&streams).await;
        }
        self.clear_fault().await;
        result
    }
}

// The harness writes a transcript for cross-backend conformance comparison.
#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn turso_persistence_conformance() {
    let harness = TursoHarness::default();
    let transcript = persistence::run(&harness).await;
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(path, &transcript).expect("write turso conformance transcript");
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
    })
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
    stale.topic_guard = Some(TopicSnapshotGuard {
        topic_id: topic_a,
        snapshot_position: opened_position,
    });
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
    foreign.topic_guard = Some(TopicSnapshotGuard {
        topic_id: topic_b,
        snapshot_position: opened_position,
    });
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
