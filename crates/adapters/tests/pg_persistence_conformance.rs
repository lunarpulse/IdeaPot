// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Runs the backend-neutral persistence contract against PostgreSQL 18.6.

#![allow(clippy::expect_used)]

use std::{str::FromStr, sync::Arc};

use async_trait::async_trait;
use ideapot_adapters::pg::{
    ledger::PgLedgerReader, projection_state::PgProjectionStateStore, topic_store::PgTopicStore,
};
use ideapot_application::{
    canonicalize,
    ports::{
        realtime::EventScope, CommandExecutionGuard, CommitPort, ContentWrite,
        ExpectedStreamVersion, IdempotencyRecord, PortError, ProjectionVersion, ProjectionWrite,
    },
    testkit::conformance::persistence::{
        material_deletion_report, model_admission_report, retention_tracking_report, run,
        run_ai_receipt, run_material_deletion, run_model_admission, run_retention_tracking,
        run_store_order, run_stored_derivative, store_order_report, CommitHold, CommitStage,
        PersistenceHarness, PersistencePorts,
    },
    CommentAdded, CommentVisibility, CommitBatch, CommitReceipt, ContentEraserPort, ContentRef,
    DomainEvent, IdempotencyKey, RecordedDomainEvent, RetentionTrackerPort,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Decimal, LedgerPosition, Uuid,
};
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    PgConnection, PgPool,
};
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{runners::AsyncRunner, ContainerAsync, ImageExt},
};
use tokio::sync::Mutex;

struct TemporaryDatabase {
    name: String,
    pool: Option<PgPool>,
}

#[derive(Default)]
struct Databases {
    created: Vec<TemporaryDatabase>,
    active: Option<Arc<FaultDatabase>>,
}

struct PgHarness {
    _container: Option<ContainerAsync<Postgres>>,
    admin_pool: PgPool,
    options: PgConnectOptions,
    databases: Mutex<Databases>,
}

impl PgHarness {
    async fn start() -> Self {
        let mut container = None;
        let database_url = if let Ok(url) = std::env::var("DATABASE_URL") {
            url
        } else {
            let started = Postgres::default()
                .with_tag("18.6-alpine")
                .start()
                .await
                .expect("start PostgreSQL 18.6 container");
            let host = started.get_host().await.expect("PostgreSQL container host");
            let port = started
                .get_host_port_ipv4(5432)
                .await
                .expect("PostgreSQL container port");
            let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
            container = Some(started);
            url
        };
        let options = PgConnectOptions::from_str(&database_url).expect("valid DATABASE_URL");
        let admin_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("PostgreSQL admin connection");
        let server_version: String = sqlx::query_scalar("SHOW server_version")
            .fetch_one(&admin_pool)
            .await
            .expect("read PostgreSQL server_version");
        let server_version_num: String = sqlx::query_scalar("SHOW server_version_num")
            .fetch_one(&admin_pool)
            .await
            .expect("read PostgreSQL server_version_num");
        assert_eq!(
            server_version_num, "180006",
            "persistence conformance requires PostgreSQL 18.6; server_version={server_version}"
        );
        Self {
            _container: container,
            admin_pool,
            options,
            databases: Mutex::new(Databases::default()),
        }
    }

    async fn finish(&self) {
        let databases = {
            let mut state = self.databases.lock().await;
            state.active = None;
            std::mem::take(&mut state.created)
        };
        let mut failures = Vec::new();
        for database in databases {
            if let Some(pool) = database.pool {
                pool.close().await;
            }
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(format!(
                "DROP DATABASE \"{}\" WITH (FORCE)",
                database.name
            )))
            .execute(&self.admin_pool)
            .await
            {
                failures.push(format!("{}: {error}", database.name));
            }
        }
        self.admin_pool.close().await;
        assert!(
            failures.is_empty(),
            "throwaway database cleanup failed: {}",
            failures.join("; ")
        );
    }
}

/// The pool of the database of the latest `fresh()`.
async fn active_pool(harness: &PgHarness, what: &str) -> PgPool {
    harness
        .databases
        .lock()
        .await
        .active
        .as_ref()
        .unwrap_or_else(|| panic!("fresh database before {what}"))
        .pool
        .clone()
}

#[async_trait]
impl PersistenceHarness for PgHarness {
    async fn fresh(&self) -> PersistencePorts {
        // Scenarios finish all reads and join their racers before requesting
        // fresh ports. Retire the previous pool even if old port clones remain
        // in scope; retaining every pool exhausts PostgreSQL connection slots.
        // Keep its registered database name for panic-safe finish() cleanup.
        let previous_pool = {
            let mut state = self.databases.lock().await;
            state.active = None;
            state
                .created
                .last_mut()
                .and_then(|database| database.pool.take())
        };
        if let Some(pool) = previous_pool {
            pool.close().await;
        }
        let database_name = format!("ideapot_conformance_{}", Uuid::new_v4().simple());
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE \"{database_name}\""
        )))
        .execute(&self.admin_pool)
        .await
        .expect("create throwaway conformance database");
        // Register the database before connecting or migrating so those failures
        // still pass through finish() and cannot leave a DATABASE_URL database.
        let database_index = {
            let mut state = self.databases.lock().await;
            let index = state.created.len();
            state.created.push(TemporaryDatabase {
                name: database_name.clone(),
                pool: None,
            });
            index
        };
        let pool = PgPoolOptions::new()
            .max_connections(16)
            .connect_with(self.options.clone().database(&database_name))
            .await
            .expect("throwaway conformance database pool");
        self.databases.lock().await.created[database_index].pool = Some(pool.clone());
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("conformance migrations");
        for (index, principal_id) in self.fixture_principals().into_iter().enumerate() {
            // These disabled, synthetic accounts only satisfy projection FKs;
            // no authentication path is exercised by the persistence contract.
            sqlx::query(
                "INSERT INTO accounts (account_id, handle, password_salt, password_hash) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(principal_id.to_string())
            .bind(format!("conformance-{index}"))
            .bind(b"conformance-only".as_slice())
            .bind(b"disabled-conformance-account".as_slice())
            .execute(&pool)
            .await
            .expect("seed fixture principal");
        }
        let database = Arc::new(FaultDatabase {
            pool: pool.clone(),
            fault_table: Mutex::new(None),
        });
        self.databases.lock().await.active = Some(Arc::clone(&database));
        let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
        PersistencePorts {
            commit: Arc::new(HarnessCommitPort {
                store: Arc::clone(&store),
                database,
            }),
            sessions: store.clone(),
            workbench: store.clone(),
            notification_policy: store.clone(),
            access: store.clone(),
            data_processing: store.clone(),
            content: store,
            reader: Arc::new(PgLedgerReader::new(pool.clone())),
            projections: Arc::new(PgProjectionStateStore::new(pool)),
        }
    }

    async fn content_eraser(&self) -> Arc<dyn ContentEraserPort> {
        let database = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before erasing content");
        Arc::new(PgTopicStore::new(database.pool.clone(), [7; 32]))
    }

    async fn retention_tracker(&self) -> Arc<dyn RetentionTrackerPort> {
        let database = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before tracking retention");
        Arc::new(PgTopicStore::new(database.pool.clone(), [7; 32]))
    }

    async fn fail_next_commit_at(&self, stage: CommitStage) {
        let database = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before arming a fault");
        database.arm(stage).await;
    }

    async fn hold_next_commit_at(&self, stage: CommitStage) -> Box<dyn CommitHold> {
        let database = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before arming a hold");
        database.hold(stage).await
    }

    fn attributes_streams_to_first_topic(&self) -> bool {
        true
    }
    async fn stream_checkpoint_reader(
        &self,
    ) -> Option<Arc<dyn ideapot_application::ports::StreamCheckpointReadPort>> {
        let active = self.databases.lock().await.active.clone()?;
        Some(Arc::new(PgLedgerReader::new(active.pool.clone())))
    }
    async fn ledger_verification_reader(
        &self,
    ) -> Option<Arc<dyn ideapot_application::ports::LedgerVerificationReadPort>> {
        let active = self.databases.lock().await.active.clone()?;
        Some(Arc::new(PgLedgerReader::new(active.pool.clone())))
    }
    async fn change_stored_payload(&self, position: u64) {
        let active = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before changing a payload");
        let changed =
            sqlx::query("UPDATE events SET payload = '\\x00'::bytea WHERE sequence_number = $1")
                .bind(i64::try_from(position).expect("position"))
                .execute(&active.pool)
                .await
                .expect("change stored payload")
                .rows_affected();
        assert_eq!(changed, 1, "one stored event changes");
    }
    async fn nest_stored_metadata(&self, position: u64, depth: usize) {
        let active = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before changing metadata");
        let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let changed =
            sqlx::query("UPDATE events SET metadata = $1::jsonb WHERE sequence_number = $2")
                .bind(nested)
                .bind(i64::try_from(position).expect("position"))
                .execute(&active.pool)
                .await
                .expect("nest stored metadata")
                .rows_affected();
        assert_eq!(changed, 1, "one stored event changes");
    }
    async fn rewrite_stored_link(&self, position: u64, prev_hash: [u8; 32], hash: [u8; 32]) {
        let active = self
            .databases
            .lock()
            .await
            .active
            .clone()
            .expect("fresh database before rewriting a link");
        let changed = sqlx::query(
            "UPDATE events SET prev_hash = $1, event_hash = $2 WHERE sequence_number = $3",
        )
        .bind(prev_hash.to_vec())
        .bind(hash.to_vec())
        .bind(i64::try_from(position).expect("position"))
        .execute(&active.pool)
        .await
        .expect("rewrite stored link")
        .rows_affected();
        assert_eq!(changed, 1, "one stored event changes");
    }
    async fn answer_receipts(&self) -> Vec<(Uuid, String, Vec<u8>)> {
        let pool = active_pool(self, "reading receipts").await;
        let rows: Vec<(String, String, Vec<u8>)> = sqlx::query_as(
            "SELECT idempotency_key, command_type, result_bytes FROM command_idempotency \
             WHERE command_type IN ('AskQuestion', 'ComposeSummary') \
             ORDER BY idempotency_key, command_type",
        )
        .fetch_all(&pool)
        .await
        .expect("read stored receipts");
        rows.into_iter()
            .map(|(key, command_type, bytes)| {
                (
                    Uuid::parse_str(&key).expect("receipt key is a uuid"),
                    command_type,
                    bytes,
                )
            })
            .collect()
    }
    async fn overwrite_receipt(&self, command: Uuid, bytes: Vec<u8>) {
        let pool = active_pool(self, "overwriting a receipt").await;
        let changed = sqlx::query(
            "UPDATE command_idempotency SET result_bytes = $1 \
             WHERE idempotency_key = $2 AND command_type IN ('AskQuestion', 'ComposeSummary')",
        )
        .bind(bytes)
        .bind(command.to_string())
        .execute(&pool)
        .await
        .expect("overwrite stored receipt")
        .rows_affected();
        assert_eq!(changed, 1, "one stored receipt changes");
    }
    async fn holders_of(&self, needle: &str) -> Vec<String> {
        let scenario = "pg holders_of";
        let pool = active_pool(self, "scanning columns").await;
        let columns: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT table_name::text, column_name::text, data_type::text \
             FROM information_schema.columns WHERE table_schema = 'public' \
               AND data_type IN ('text', 'character varying', 'json', 'jsonb', 'bytea') \
             ORDER BY table_name, column_name",
        )
        .fetch_all(&pool)
        .await
        .expect(scenario);
        assert!(columns.len() > 30, "{scenario}: the schema was read");
        let mut found = Vec::new();
        for (table, column, data_type) in &columns {
            let sql = if data_type == "bytea" {
                format!(
                    "SELECT COUNT(*) FROM \"{table}\" \
                     WHERE position(convert_to($1, 'UTF8') in \"{column}\") > 0"
                )
            } else {
                format!("SELECT COUNT(*) FROM \"{table}\" WHERE strpos(\"{column}\"::text, $1) > 0")
            };
            let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .bind(needle)
                .fetch_one(&pool)
                .await
                .expect(scenario);
            if count > 0 {
                found.push(format!("{table}.{column}"));
            }
        }
        found
    }
    async fn upgrade_stored_receipts(&self) {
        let name = {
            let state = self.databases.lock().await;
            assert!(state.active.is_some(), "fresh database before upgrading");
            state.created.last().expect("a database").name.clone()
        };
        let options = self.options.clone().database(&name);
        // `migrate`'s future is not provably `Send` across an `async_trait`
        // boundary, so it runs to completion on a thread of its own, with a
        // pool of its own (a pool belongs to the runtime that opened it).
        let (done, finished) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let outcome = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("migration runtime")
                .block_on(async {
                    let pool = PgPoolOptions::new()
                        .max_connections(2)
                        .connect_with(options)
                        .await
                        .expect("migration pool");
                    let outcome = ideapot_adapters::pg::migrate::migrate(&pool).await;
                    pool.close().await;
                    outcome
                });
            let _ = done.send(outcome);
        });
        finished
            .await
            .expect("migration thread")
            .expect("startup migration of the stored receipts");
    }
    fn fixture_principals(&self) -> Vec<Uuid> {
        vec![
            Uuid::from_u128(0x100),
            Uuid::from_u128(0x101),
            Uuid::from_u128(0x102),
        ]
    }
}

struct FaultDatabase {
    pool: PgPool,
    fault_table: Mutex<Option<&'static str>>,
}

// Separate session owns the lock until release; no adapter hooks are involved.
struct PgCommitHold {
    pool: PgPool,
    connection: Option<PgConnection>,
}

#[async_trait]
impl CommitHold for PgCommitHold {
    async fn wait_held(&self) {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' \
                     AND classid = 1440001 AND objid = 1 AND NOT granted \
                     AND database = (SELECT oid FROM pg_database WHERE datname = current_database()))",
                )
                .fetch_one(&self.pool)
                .await
                .expect("observe held commit lock waiter");
                if waiting {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("commit must reach database hold trigger");
    }

    fn release(mut self: Box<Self>) {
        // A detached connection closes its session on drop, releasing the lock.
        drop(self.connection.take());
    }
}
impl FaultDatabase {
    async fn hold(&self, stage: CommitStage) -> Box<dyn CommitHold> {
        let (table, hold_insert) = match stage {
            CommitStage::ContentWrite => ("topic_content", 1),
            CommitStage::AfterFirstEvent => ("events", 1),
            CommitStage::ProjectionUpdate => ("topic_workbench_stream_projection", 1),
            CommitStage::IdempotencyRecord | CommitStage::TransactionCommit => {
                ("command_idempotency", 1)
            }
        };
        let mut connection = self.pool.acquire().await.expect("hold session").detach();
        sqlx::query("SELECT pg_advisory_lock(1440001, 1)")
            .execute(&mut connection)
            .await
            .expect("acquire harness hold lock");
        let trigger = if matches!(stage, CommitStage::TransactionCommit) {
            format!(
                "CREATE CONSTRAINT TRIGGER ideapot_conformance_hold \
                 AFTER INSERT ON {table} DEFERRABLE INITIALLY DEFERRED \
                 FOR EACH ROW EXECUTE FUNCTION ideapot_conformance_hold()"
            )
        } else {
            let timing = if stage == CommitStage::AfterFirstEvent {
                "AFTER"
            } else {
                "BEFORE"
            };
            format!(
                "CREATE TRIGGER ideapot_conformance_hold {timing} INSERT ON {table} \
                 FOR EACH ROW EXECUTE FUNCTION ideapot_conformance_hold()"
            )
        };
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE SEQUENCE ideapot_conformance_hold_counter; \
             CREATE FUNCTION ideapot_conformance_hold() RETURNS trigger \
             LANGUAGE plpgsql AS $hold$ \
             BEGIN \
                 IF nextval('ideapot_conformance_hold_counter') = {hold_insert} THEN \
                     PERFORM pg_advisory_xact_lock(1440001, 1); \
                 END IF; \
                 RETURN NEW; \
             END; $hold$; {trigger};"
        )))
        .execute(&self.pool)
        .await
        .expect("install database-only commit hold");
        Box::new(PgCommitHold {
            pool: self.pool.clone(),
            connection: Some(connection),
        })
    }

    async fn arm(&self, stage: CommitStage) {
        let (table, failure_insert) = match stage {
            CommitStage::ContentWrite => ("topic_content", 1),
            CommitStage::AfterFirstEvent => ("events", 1),
            CommitStage::ProjectionUpdate => ("topic_workbench_stream_projection", 1),
            CommitStage::IdempotencyRecord | CommitStage::TransactionCommit => {
                ("command_idempotency", 1)
            }
        };
        {
            let mut fault_table = self.fault_table.lock().await;
            assert!(fault_table.is_none(), "only one commit fault may be armed");
            *fault_table = Some(table);
        }
        let trigger = if matches!(stage, CommitStage::TransactionCommit) {
            format!(
                "CREATE CONSTRAINT TRIGGER ideapot_conformance_fail_commit \
                 AFTER INSERT ON {table} DEFERRABLE INITIALLY DEFERRED \
                 FOR EACH ROW EXECUTE FUNCTION ideapot_conformance_fail_commit()"
            )
        } else {
            let timing = if stage == CommitStage::AfterFirstEvent {
                "AFTER"
            } else {
                "BEFORE"
            };
            format!(
                "CREATE TRIGGER ideapot_conformance_fail_commit {timing} INSERT ON {table} \
                 FOR EACH ROW EXECUTE FUNCTION ideapot_conformance_fail_commit()"
            )
        };
        // Fail after the first event INSERT, including single-event batches.
        // The sequence keeps later rows from firing the fault again.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE SEQUENCE ideapot_conformance_fault_counter; \
             CREATE FUNCTION ideapot_conformance_fail_commit() RETURNS trigger \
             LANGUAGE plpgsql AS $fault$ \
             BEGIN \
                 IF nextval('ideapot_conformance_fault_counter') = {failure_insert} THEN \
                     RAISE EXCEPTION 'conformance commit fault: {stage:?}' \
                         USING ERRCODE = 'P0001'; \
                 END IF; \
                 RETURN NEW; \
             END; \
             $fault$; \
             {trigger};"
        )))
        .execute(&self.pool)
        .await
        .expect("install database-only commit fault");
    }

    async fn clear_fault(&self) {
        let table = self.fault_table.lock().await.take();
        if let Some(table) = table {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "DROP TRIGGER ideapot_conformance_fail_commit ON {table}; \
                 DROP FUNCTION ideapot_conformance_fail_commit(); \
                 DROP SEQUENCE ideapot_conformance_fault_counter;"
            )))
            .execute(&self.pool)
            .await
            .expect("remove database-only commit fault");
        }
    }
}

// The wrapper only removes test-installed database objects after an attempt;
// every write and every injected failure still occurs inside the real adapter.
struct HarnessCommitPort {
    store: Arc<PgTopicStore>,
    database: Arc<FaultDatabase>,
}

#[async_trait]
impl CommitPort for HarnessCommitPort {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let result = self.store.commit(batch).await;
        self.database.clear_fault().await;
        result
    }
}

// PostgreSQL-only classification checks deliberately do not contribute to the
// shared transcript. All injected objects live in registered throwaway databases.
fn denied_commit_batch(owner: Uuid) -> CommitBatch {
    let stream_id = Uuid::from_u128(0x42501);
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: 1,
        author_id: owner.to_string(),
        body: "permission-denial conformance".into(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id,
            version: 0,
        }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(1),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
                recorded_at: 1,
                stream_id,
                payload: canonicalize(&event),
            },
            event,
        }],
        content_writes: [1, 2]
            .into_iter()
            .map(|version| ContentWrite {
                reference: ContentRef {
                    content_id: Uuid::from_u128(0x42502),
                    version,
                },
                body: format!("denial fixture version {version}"),
            })
            .collect(),
        attachment_writes: Vec::new(),
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: owner,
                command_type: "PgPermissionDenial".into(),
                scope_marker: "pg-only".into(),
                key: Uuid::from_u128(0x42503),
            },
            request_digest: [1; 32],
            result_bytes: vec![4, 2, 5],
        },
    }
}

/// No table of the database still holds the text of what the last scenario
/// (the connector import) erased: every text, JSON and byte column of every
/// table is searched for it, so a projection, index, receipt or cache row
/// that copied a body would be found. The control text that stayed is found
/// in the content table alone.
async fn pg_no_residual_copies(harness: &PgHarness) {
    let scenario = "pg_no_residual_copies";
    let pool = harness
        .databases
        .lock()
        .await
        .active
        .as_ref()
        .expect(scenario)
        .pool
        .clone();
    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text, data_type::text \
         FROM information_schema.columns WHERE table_schema = 'public' \
           AND data_type IN ('text', 'character varying', 'json', 'jsonb', 'bytea')",
    )
    .fetch_all(&pool)
    .await
    .expect(scenario);
    assert!(columns.len() > 30, "{scenario}: the schema was read");
    let holders = |needle: &'static str| {
        let (pool, columns) = (pool.clone(), columns.clone());
        async move {
            let mut found = Vec::new();
            for (table, column, data_type) in &columns {
                let sql = if data_type == "bytea" {
                    format!(
                        "SELECT COUNT(*) FROM \"{table}\" \
                         WHERE position(convert_to($1, 'UTF8') in \"{column}\") > 0"
                    )
                } else {
                    format!(
                        "SELECT COUNT(*) FROM \"{table}\" WHERE strpos(\"{column}\"::text, $1) > 0"
                    )
                };
                let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                    .bind(needle)
                    .fetch_one(&pool)
                    .await
                    .expect(scenario);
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
        assert!(
            holders(erased).await.is_empty(),
            "{scenario}: {erased} is still stored"
        );
    }
    assert_eq!(
        holders("Other online text").await,
        vec!["topic_content.body".to_owned()],
        "{scenario}: the control text is held by the content table alone"
    );
}

/// What the database itself holds after an erasure: the bodies are rows that
/// What the database itself holds after an erasure: the bodies are rows that
/// no longer exist, each erasure record names only the reference and its
/// request, an erasure that fails midway removes nothing and records nothing,
/// and the retry reaches the same rows as an uninterrupted one.
async fn pg_content_erasure(harness: &PgHarness) {
    let scenario = "pg_content_erasure";
    let ports = harness.fresh().await;
    let pool = harness
        .databases
        .lock()
        .await
        .active
        .as_ref()
        .expect(scenario)
        .pool
        .clone();
    let owner = harness.fixture_principals()[0];
    let erased_id = Uuid::from_u128(0x42502);
    let kept_id = Uuid::from_u128(0x42504);
    let reference = |content_id: Uuid, version| ContentRef {
        content_id,
        version,
    };
    let mut seed = denied_commit_batch(owner);
    seed.content_writes.push(ContentWrite {
        reference: reference(kept_id, 1),
        body: "unrelated".into(),
    });
    ports.commit.commit(seed).await.expect(scenario);
    let doomed = vec![reference(erased_id, 1), reference(erased_id, 2)];
    let eraser = harness.content_eraser().await;
    let cause = Uuid::from_u128(0x42505);
    let rows = |table: &'static str, content_id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
                "SELECT COUNT(*) FROM {table} WHERE content_id = $1"
            )))
            .bind(content_id.to_string())
            .fetch_one(&pool)
            .await
            .expect(scenario)
        }
    };
    let events = || {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events")
                .fetch_one(&pool)
                .await
                .expect(scenario)
        }
    };
    let events_before = events().await;

    // The second delete fails: the first one is rolled back with it.
    sqlx::raw_sql(
        "CREATE FUNCTION conformance_deny_delete() RETURNS trigger LANGUAGE plpgsql AS $deny$ \
         BEGIN RAISE EXCEPTION 'conformance erase failure'; END; $deny$; \
         CREATE TRIGGER conformance_deny_delete BEFORE DELETE ON topic_content \
         FOR EACH ROW WHEN (OLD.version = 2) EXECUTE FUNCTION conformance_deny_delete();",
    )
    .execute(&pool)
    .await
    .expect(scenario);
    assert!(
        eraser.erase(cause, &doomed).await.is_err(),
        "{scenario}: the failing delete"
    );
    assert_eq!(rows("topic_content", erased_id).await, 2, "{scenario}");
    assert_eq!(rows("content_erasure", erased_id).await, 0, "{scenario}");
    assert!(eraser.erased(&doomed).await.expect(scenario).is_empty());
    sqlx::raw_sql(
        "DROP TRIGGER conformance_deny_delete ON topic_content; \
         DROP FUNCTION conformance_deny_delete();",
    )
    .execute(&pool)
    .await
    .expect(scenario);

    // The retry: no row is left for the erased content, a record names each
    // reference and the request, the unrelated row and the ledger are as
    // they were, and an erasure by a later request keeps the first cause.
    eraser.erase(cause, &doomed).await.expect(scenario);
    assert_eq!(rows("topic_content", erased_id).await, 0, "{scenario}");
    assert_eq!(rows("content_erasure", erased_id).await, 2, "{scenario}");
    let causes: Vec<String> = sqlx::query_scalar(
        "SELECT cause_event_id FROM content_erasure WHERE content_id = $1 ORDER BY version",
    )
    .bind(erased_id.to_string())
    .fetch_all(&pool)
    .await
    .expect(scenario);
    assert_eq!(causes, vec![cause.to_string(); 2], "{scenario}");
    assert_eq!(rows("topic_content", kept_id).await, 1, "{scenario}");
    assert_eq!(rows("content_erasure", kept_id).await, 0, "{scenario}");
    assert_eq!(events().await, events_before, "{scenario}: ledger");
    eraser
        .erase(Uuid::from_u128(0x42506), &doomed)
        .await
        .expect(scenario);
    let first_cause = eraser.erased(&doomed).await.expect(scenario);
    assert!(
        first_cause
            .iter()
            .all(|record| record.cause_event_id == cause),
        "{scenario}: a second request keeps the first record"
    );
    assert_eq!(
        ports.content.get(&doomed[0]).await.expect(scenario),
        None,
        "{scenario}: read"
    );
}

/// The literal order of an erase and a commit of one reference: the erase has
/// deleted the body and waits for its tombstone insert (another transaction
/// holds an uncommitted record of the same reference), and a commit rewriting
/// the reference is held behind it. Once the record commits, the commit is a
/// conflict and the body is absent.
async fn store_order_uncommitted_erase_blocks_rewrite(harness: &PgHarness) {
    let scenario = "pg_store_order_uncommitted_erase_blocks_rewrite";
    let ports = harness.fresh().await;
    let pool = active_pool(harness, scenario).await;
    let eraser = harness.content_eraser().await;
    let owner = harness.fixture_principals()[0];
    let reference = ContentRef {
        content_id: Uuid::from_u128(0x32d001),
        version: 1,
    };
    let first_cause = Uuid::from_u128(0x32d002);
    let eraser_cause = Uuid::from_u128(0x32d003);

    let mut seed = denied_commit_batch(owner);
    seed.content_writes = vec![ContentWrite {
        reference: reference.clone(),
        body: "first".into(),
    }];
    ports.commit.commit(seed).await.expect(scenario);
    assert_eq!(
        ports.content.get(&reference).await.expect(scenario),
        Some("first".to_owned()),
        "{scenario}: the first body is stored"
    );

    // A second session inserts the erasure record and leaves it uncommitted.
    let mut raw = pool.acquire().await.expect(scenario).detach();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "BEGIN; INSERT INTO content_erasure(content_id, version, cause_event_id) \
         VALUES ('{}', {}, '{}');",
        reference.content_id, reference.version, first_cause
    )))
    .execute(&mut raw)
    .await
    .expect(scenario);

    let lock_waiters = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE wait_event_type = 'Lock' AND datname = current_database()",
        )
        .fetch_one(&pool)
        .await
        .expect("observe lock waiters")
    };
    let wait_for_waiters = |count: i64| {
        let pool = pool.clone();
        async move {
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while lock_waiters(pool.clone()).await < count {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{scenario}: {count} backend(s) must wait on a lock"));
        }
    };

    let erasing = Arc::clone(&eraser);
    let erase_ref = reference.clone();
    let erase = tokio::spawn(async move {
        erasing
            .erase(eraser_cause, std::slice::from_ref(&erase_ref))
            .await
    });
    wait_for_waiters(1).await;

    let mut rewrite = denied_commit_batch(owner);
    rewrite.content_writes = vec![ContentWrite {
        reference: reference.clone(),
        body: "second".into(),
    }];
    rewrite.expected_versions[0].version = 1;
    rewrite.events[0].header.event_id = Uuid::from_u128(2);
    rewrite.idempotency.key.key = Uuid::from_u128(0x32d004);
    let commit = Arc::clone(&ports.commit);
    let rewriting = tokio::spawn(async move { commit.commit(rewrite).await });
    wait_for_waiters(2).await;
    assert!(
        !erase.is_finished() && !rewriting.is_finished(),
        "{scenario}: both must still wait on the open record"
    );

    sqlx::raw_sql("COMMIT")
        .execute(&mut raw)
        .await
        .expect(scenario);
    let erased = erase.await.expect(scenario);
    let rewritten = rewriting.await.expect(scenario);
    erased.expect(scenario);

    assert!(
        matches!(rewritten, Err(PortError::Conflict)),
        "{scenario}: the rewrite of an erased reference is a conflict, got {rewritten:?}"
    );
    assert_eq!(
        ports.content.get(&reference).await.expect(scenario),
        None,
        "{scenario}: the body is absent"
    );
    let records = eraser
        .erased(std::slice::from_ref(&reference))
        .await
        .expect(scenario);
    assert_eq!(records.len(), 1, "{scenario}: one erasure record");
    assert_eq!(records[0].reference, reference, "{scenario}");
}

/// A registration that has inserted its copy and removed the statement but not
/// yet committed, and an attestation of the same kind started meanwhile: the
/// attestation waits for the registration, so its row is written after the
/// copy and survives, instead of being written into the gap and outliving a
/// copy it never covered.
async fn store_order_registration_blocks_attestation(harness: &PgHarness) {
    let scenario = "pg_store_order_registration_blocks_attestation";
    let _ports = harness.fresh().await;
    let pool = active_pool(harness, scenario).await;
    let tracker = harness.retention_tracker().await;
    let request = Uuid::from_u128(0x32e001);
    let kind = ideapot_application::CopyKind::Backup;

    // A second session holds the lock a statement trigger of the removal asks
    // for, which keeps the registration's transaction open after its delete.
    let mut hold = pool.acquire().await.expect(scenario).detach();
    sqlx::query("SELECT pg_advisory_lock(1440002, 1)")
        .execute(&mut hold)
        .await
        .expect(scenario);
    sqlx::raw_sql(
        "CREATE FUNCTION store_order_pause() RETURNS trigger LANGUAGE plpgsql AS $pause$ \
         BEGIN PERFORM pg_advisory_xact_lock(1440002, 1); RETURN NULL; END; $pause$; \
         CREATE TRIGGER store_order_pause AFTER DELETE ON deletion_inventory_attestation \
         FOR EACH STATEMENT EXECUTE FUNCTION store_order_pause();",
    )
    .execute(&pool)
    .await
    .expect(scenario);

    let lock_waiters = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE wait_event_type = 'Lock' AND datname = current_database()",
        )
        .fetch_one(&pool)
        .await
        .expect("observe lock waiters")
    };
    let wait_for_waiters = |count: i64| {
        let pool = pool.clone();
        async move {
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while lock_waiters(pool.clone()).await < count {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{scenario}: {count} backend(s) must wait on a lock"));
        }
    };

    let registering = Arc::clone(&tracker);
    let register = tokio::spawn(async move {
        registering
            .register(&ideapot_application::RetainedCopy {
                request_event_id: request,
                kind,
                label: "late-1".to_owned(),
                registered_at_micros: 10,
                retain_until_micros: None,
                gone: None,
            })
            .await
    });
    wait_for_waiters(1).await;
    let attesting = Arc::clone(&tracker);
    let attest = tokio::spawn(async move { attesting.attest(request, kind, 20).await });
    wait_for_waiters(2).await;
    assert!(
        !register.is_finished() && !attest.is_finished(),
        "{scenario}: the attestation must wait behind the open registration"
    );

    sqlx::query("SELECT pg_advisory_unlock(1440002, 1)")
        .execute(&mut hold)
        .await
        .expect(scenario);
    register.await.expect(scenario).expect(scenario);
    attest.await.expect(scenario).expect(scenario);

    let records = tracker.load(request).await.expect(scenario);
    assert_eq!(records.copies.len(), 1, "{scenario}: the copy is stored");
    assert_eq!(
        records.attestations.len(),
        1,
        "{scenario}: the statement made after the registration stands"
    );
    assert!(records.attested(kind), "{scenario}: the kind is attested");
}

async fn pg_permission_denials(harness: &PgHarness) {
    // The content trigger fails on the second write; the idempotency trigger
    // fails after all content and events. Both must roll back the whole batch.
    for (scenario, table, condition) in [
        (
            "pg_denied_content",
            "topic_content",
            "WHEN (NEW.version = 2)",
        ),
        ("pg_denied_commit", "command_idempotency", ""),
    ] {
        let ports = harness.fresh().await;
        let pool = harness
            .databases
            .lock()
            .await
            .active
            .as_ref()
            .expect(scenario)
            .pool
            .clone();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE FUNCTION conformance_deny() RETURNS trigger LANGUAGE plpgsql AS $deny$ \
             BEGIN RAISE EXCEPTION 'conformance permission denied' USING ERRCODE = '42501'; \
             END; $deny$; \
             CREATE TRIGGER conformance_deny BEFORE INSERT ON {table} \
             FOR EACH ROW {condition} EXECUTE FUNCTION conformance_deny();"
        )))
        .execute(&pool)
        .await
        .expect(scenario);
        let batch = denied_commit_batch(harness.fixture_principals()[0]);
        let error = ports
            .commit
            .commit(batch.clone())
            .await
            .expect_err(scenario);
        assert!(matches!(error, PortError::Denied), "{scenario}: {error:?}");
        for table in ["topic_content", "events", "command_idempotency"] {
            let count: i64 =
                sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                    .fetch_one(&pool)
                    .await
                    .expect(scenario);
            assert_eq!(count, 0, "{scenario}: rollback left rows in {table}");
        }
        assert!(
            ports
                .commit
                .lookup_idempotent(&batch.idempotency.key, batch.idempotency.request_digest)
                .await
                .expect(scenario)
                .is_none(),
            "{scenario}: rollback left an idempotency receipt"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DROP TRIGGER conformance_deny ON {table}; DROP FUNCTION conformance_deny();"
        )))
        .execute(&pool)
        .await
        .expect(scenario);
        let receipt = ports.commit.commit(batch.clone()).await.expect(scenario);
        assert_eq!(receipt.sequence_numbers.len(), 1, "{scenario}: recovery");
        assert_eq!(
            ports
                .commit
                .lookup_idempotent(&batch.idempotency.key, batch.idempotency.request_digest)
                .await
                .expect(scenario),
            Some(receipt),
            "{scenario}: recovery receipt"
        );
        let content_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM topic_content")
            .fetch_one(&pool)
            .await
            .expect(scenario);
        assert_eq!(content_count, 2, "{scenario}: recovery content");

        if table == "command_idempotency" {
            // A volatile predicate on a populated view raises during the real
            // global reader's watermark SELECT, including for a superuser.
            // Renaming preserves dependencies; no cluster-wide role is needed.
            let scenario = "pg_denied_global_read";
            sqlx::raw_sql(
                "ALTER TABLE events RENAME TO conformance_events; \
                 CREATE FUNCTION conformance_deny_read() RETURNS boolean \
                 LANGUAGE plpgsql VOLATILE AS $deny$ \
                 BEGIN RAISE EXCEPTION 'conformance read denied' USING ERRCODE = '42501'; \
                 END; $deny$; \
                 CREATE VIEW events AS SELECT * FROM conformance_events \
                 WHERE conformance_deny_read();",
            )
            .execute(&pool)
            .await
            .expect(scenario);
            let error = ports
                .reader
                .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
                .await
                .expect_err(scenario);
            assert!(matches!(error, PortError::Denied), "{scenario}: {error:?}");
            sqlx::raw_sql(
                "DROP VIEW events; DROP FUNCTION conformance_deny_read(); \
                 ALTER TABLE conformance_events RENAME TO events;",
            )
            .execute(&pool)
            .await
            .expect(scenario);
            let recovered = ports
                .reader
                .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
                .await
                .expect(scenario);
            assert_eq!(recovered.events.len(), 1, "{scenario}: recovery");
        }
    }

    let scenario = "pg_denied_projection";
    let ports = harness.fresh().await;
    let pool = harness
        .databases
        .lock()
        .await
        .active
        .as_ref()
        .expect(scenario)
        .pool
        .clone();
    sqlx::raw_sql(
        "CREATE FUNCTION conformance_deny() RETURNS trigger LANGUAGE plpgsql AS $deny$ \
         BEGIN RAISE EXCEPTION 'conformance projection denied' USING ERRCODE = '42501'; \
         END; $deny$; \
         CREATE TRIGGER conformance_deny BEFORE INSERT ON projection_state_entries \
         FOR EACH ROW WHEN (NEW.state_key = 'denied') EXECUTE FUNCTION conformance_deny();",
    )
    .execute(&pool)
    .await
    .expect(scenario);
    let expected = ProjectionVersion {
        generation: 0,
        checkpoint: LedgerPosition::ZERO,
    };
    let next = ProjectionVersion {
        generation: 0,
        checkpoint: LedgerPosition(1),
    };
    let writes = vec![
        ProjectionWrite::Put {
            key: "allowed".into(),
            state: vec![1],
        },
        ProjectionWrite::Put {
            key: "denied".into(),
            state: vec![2],
        },
    ];
    let error = ports
        .projections
        .publish_incremental("denial", expected, next, writes.clone())
        .await
        .expect_err(scenario);
    assert!(matches!(error, PortError::Denied), "{scenario}: {error:?}");
    for table in ["projection_state_versions", "projection_state_entries"] {
        let count: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                .fetch_one(&pool)
                .await
                .expect(scenario);
        assert_eq!(count, 0, "{scenario}: rollback left rows in {table}");
    }
    let keys = vec!["allowed".into(), "denied".into()];
    let rolled_back = ports
        .projections
        .read("denial", &keys)
        .await
        .expect(scenario);
    assert_eq!(
        rolled_back.version, expected,
        "{scenario}: rollback version"
    );
    assert!(rolled_back.states.is_empty(), "{scenario}: rollback state");
    sqlx::raw_sql(
        "DROP TRIGGER conformance_deny ON projection_state_entries; \
         DROP FUNCTION conformance_deny();",
    )
    .execute(&pool)
    .await
    .expect(scenario);
    ports
        .projections
        .publish_incremental("denial", expected, next, writes)
        .await
        .expect(scenario);
    let recovered = ports
        .projections
        .read("denial", &keys)
        .await
        .expect(scenario);
    assert_eq!(recovered.version, next, "{scenario}: recovery version");
    assert_eq!(
        recovered.states,
        [("allowed".into(), vec![1]), ("denied".into(), vec![2])].into(),
        "{scenario}: recovery state"
    );
}

// The harness writes a transcript for cross-backend conformance comparison.
#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn pg_persistence_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    // Join rather than awaiting inline so scenario panics also clean up every
    // temporary database before their original labeled payload is rethrown.
    let result = tokio::spawn(async move {
        let transcript = run(suite_harness.as_ref()).await;
        pg_permission_denials(suite_harness.as_ref()).await;
        transcript
    })
    .await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(path, transcript).expect("write PostgreSQL conformance transcript");
    }
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn model_admission_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result =
        tokio::spawn(async move { run_model_admission(suite_harness.as_ref()).await }).await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(model_admission_report(&path), &transcript)
            .expect("write PostgreSQL model-admission transcript");
    }
    println!("{transcript}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn pg_stream_checkpoint_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    // Joined so a scenario panic still drops every throwaway database first.
    let result = tokio::spawn(async move {
        ideapot_application::testkit::conformance::stream_checkpoint::run(suite_harness.as_ref())
            .await
    })
    .await;
    harness.finish().await;
    let scenarios = match result {
        Ok(scenarios) => scenarios,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    assert!(scenarios > 0, "no checkpoint scenario ran");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn pg_ledger_verification_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    // Joined so a scenario panic still drops every throwaway database first.
    let result = tokio::spawn(async move {
        ideapot_application::testkit::conformance::ledger_verification::run(suite_harness.as_ref())
            .await
    })
    .await;
    harness.finish().await;
    let scenarios = match result {
        Ok(scenarios) => scenarios,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    assert!(scenarios > 0, "no ledger verification scenario ran");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn material_deletion_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result = tokio::spawn(async move {
        let transcript = run_material_deletion(suite_harness.as_ref()).await;
        pg_no_residual_copies(suite_harness.as_ref()).await;
        pg_content_erasure(suite_harness.as_ref()).await;
        transcript
    })
    .await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(material_deletion_report(&path), &transcript)
            .expect("write PostgreSQL material-deletion transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn ai_receipt_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result = tokio::spawn(async move { run_ai_receipt(suite_harness.as_ref()).await }).await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn stored_derivative_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result =
        tokio::spawn(async move { run_stored_derivative(suite_harness.as_ref()).await }).await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn retention_tracking_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result =
        tokio::spawn(async move { run_retention_tracking(suite_harness.as_ref()).await }).await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(retention_tracking_report(&path), &transcript)
            .expect("write PostgreSQL retention-tracking transcript");
    }
    println!("{transcript}");
}

#[allow(clippy::disallowed_methods)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn store_order_conformance() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result = tokio::spawn(async move { run_store_order(suite_harness.as_ref()).await }).await;
    harness.finish().await;
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    };
    if let Some(path) = std::env::var_os("IDEAPOT_CONFORMANCE_REPORT") {
        std::fs::write(store_order_report(&path), &transcript)
            .expect("write PostgreSQL store-order transcript");
    }
    println!("{transcript}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn pg_store_order_registration_blocks_attestation() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result = tokio::spawn(async move {
        store_order_registration_blocks_attestation(suite_harness.as_ref()).await;
    })
    .await;
    harness.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn pg_store_order_uncommitted_erase_blocks_rewrite() {
    let harness = Arc::new(PgHarness::start().await);
    let suite_harness = Arc::clone(&harness);
    let result = tokio::spawn(async move {
        store_order_uncommitted_erase_blocks_rewrite(suite_harness.as_ref()).await;
    })
    .await;
    harness.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}
