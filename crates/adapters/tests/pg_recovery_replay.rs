// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery replay (13.18) on PostgreSQL 18.6: the shared scenario of
//! `testkit::recovery_replay_scenario`, run against real throwaway databases.
//! The database comes from `DATABASE_URL` when set, otherwise from a
//! testcontainers PostgreSQL 18.6 container (the pattern of
//! `pg_persistence_conformance`).

#![allow(clippy::expect_used)]

use std::{str::FromStr, sync::Arc};

use ideapot_adapters::pg::{
    ledger::PgLedgerReader, migrate::migrate, projection_state::PgProjectionStateStore,
    topic_store::PgTopicStore,
};
use ideapot_application::{
    recovery_erasure::{erase_restored, RestoredErasurePorts},
    recovery_replay::{gate, replay, ReplayError, ReplayReport},
    testkit::{
        conformance::persistence::PersistencePorts,
        recovery_memory::MemoryRecoveryRecord,
        recovery_replay_scenario::{
            id, material_refs, recovery_deletion_scenario, recovery_replay_scenario,
            recovery_rerequest_scenario, recovery_unaccepted_scenario, scenario_principals,
            Replayer, Script, SHARED_MATERIAL, WITHDRAWN_MATERIAL,
        },
    },
    ContentEraserPort, RecordingCommitPort, RecoveryRecordPort, Uuid,
};
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    PgPool,
};
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{runners::AsyncRunner, ContainerAsync, ImageExt},
};
use tokio::sync::Mutex;

struct Pg {
    _container: Option<ContainerAsync<Postgres>>,
    admin_pool: PgPool,
    options: PgConnectOptions,
    /// Created database names, each with its pool until retired.
    created: Mutex<Vec<(String, Option<PgPool>)>>,
}

impl Pg {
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
        Self {
            _container: container,
            admin_pool,
            options,
            created: Mutex::new(Vec::new()),
        }
    }

    /// A new throwaway database with the migrations and the scenario's
    /// accounts. The previous database's pool is retired (the scenario is
    /// done with it) so connection slots are not exhausted.
    async fn fresh(&self) -> PersistencePorts {
        self.fresh_with_eraser().await.0
    }

    /// The same new database's ports and its content store's deleting role.
    async fn fresh_with_eraser(&self) -> (PersistencePorts, Arc<dyn ContentEraserPort>) {
        let (ports, eraser, _) = self.fresh_with_pool().await;
        (ports, eraser)
    }

    /// The same new database's ports, its content store's deleting role and
    /// its pool (for a test that changes the schema under the ports).
    async fn fresh_with_pool(&self) -> (PersistencePorts, Arc<dyn ContentEraserPort>, PgPool) {
        let previous = self
            .created
            .lock()
            .await
            .last_mut()
            .and_then(|(_, pool)| pool.take());
        if let Some(pool) = previous {
            pool.close().await;
        }
        let name = format!("ideapot_recovery_{}", Uuid::new_v4().simple());
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE \"{name}\"")))
            .execute(&self.admin_pool)
            .await
            .expect("create throwaway database");
        // Registered before connecting so a failure still reaches finish().
        let index = {
            let mut created = self.created.lock().await;
            created.push((name.clone(), None));
            created.len() - 1
        };
        let pool = PgPoolOptions::new()
            .max_connections(16)
            .connect_with(self.options.clone().database(&name))
            .await
            .expect("throwaway database pool");
        self.created.lock().await[index].1 = Some(pool.clone());
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("migrations");
        for (index, principal) in scenario_principals().into_iter().enumerate() {
            // Disabled, synthetic accounts only satisfy projection foreign keys.
            sqlx::query(
                "INSERT INTO accounts (account_id, handle, password_salt, password_hash) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(principal.to_string())
            .bind(format!("recovery-{index}"))
            .bind(b"recovery-only".as_slice())
            .bind(b"disabled-recovery-account".as_slice())
            .execute(&pool)
            .await
            .expect("seed scenario principal");
        }
        let store = Arc::new(PgTopicStore::new(pool.clone(), [7; 32]));
        let ports = PersistencePorts {
            commit: store.clone(),
            sessions: store.clone(),
            workbench: store.clone(),
            notification_policy: store.clone(),
            access: store.clone(),
            data_processing: store.clone(),
            content: store.clone(),
            reader: Arc::new(PgLedgerReader::new(pool.clone())),
            projections: Arc::new(PgProjectionStateStore::new(pool.clone())),
        };
        (ports, store as Arc<dyn ContentEraserPort>, pool)
    }

    async fn finish(&self) {
        let created = std::mem::take(&mut *self.created.lock().await);
        let mut failures = Vec::new();
        for (name, pool) in created {
            if let Some(pool) = pool {
                pool.close().await;
            }
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(format!(
                "DROP DATABASE \"{name}\" WITH (FORCE)"
            )))
            .execute(&self.admin_pool)
            .await
            {
                failures.push(format!("{name}: {error}"));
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

#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn recovery_replay_scenario_holds_on_postgres() {
    let pg = Arc::new(Pg::start().await);
    let suite = Arc::clone(&pg);
    // Join rather than awaiting inline so a scenario panic still drops every
    // throwaway database before its payload is rethrown.
    let result =
        tokio::spawn(async move { recovery_replay_scenario(|| suite.fresh()).await }).await;
    pg.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn recovery_rerequest_scenario_holds_on_postgres() {
    let pg = Arc::new(Pg::start().await);
    let suite = Arc::clone(&pg);
    let result =
        tokio::spawn(
            async move { recovery_rerequest_scenario(|| suite.fresh_with_eraser()).await },
        )
        .await;
    pg.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn recovery_unaccepted_scenario_holds_on_postgres() {
    let pg = Arc::new(Pg::start().await);
    let suite = Arc::clone(&pg);
    let result =
        tokio::spawn(
            async move { recovery_unaccepted_scenario(|| suite.fresh_with_eraser()).await },
        )
        .await;
    pg.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}

/// How many rows of `_sqlx_migrations` record the reservation-target migration.
async fn migration_22_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM _sqlx_migrations WHERE version = 22")
        .fetch_one(pool)
        .await
        .expect("read _sqlx_migrations")
}

/// How many columns the reservation-target migration (0022) added.
async fn reservation_target_columns(pool: &PgPool) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM information_schema.columns \
         WHERE table_name = 'attachment_reservation' AND column_name = 'target_material_id'",
    )
    .fetch_one(pool)
    .await
    .expect("read information_schema")
}

/// A restored migration-0021 dump (8.25): the full history holds the deletion
/// requests of both materials; the dump holds the first request only and lacks
/// `attachment_reservation.target_material_id`. The replay cannot run before
/// the restored database is migrated; after the migration it applies the
/// request the dump lacks, skips the one it holds, and the removal pass confirms
/// both.
async fn restore_migration_scenario(pg: Arc<Pg>) {
    let (full_ports, _, _) = pg.fresh_with_pool().await;
    let mut full = Script::new(full_ports);
    let record = Arc::new(MemoryRecoveryRecord::default());
    record.init(id(0x1318)).await.unwrap();
    let commit = RecordingCommitPort::new(full.ports.commit.clone(), record.clone());
    full.stage_a(&commit).await;
    full.request_deletion(&commit, SHARED_MATERIAL).await;
    full.request_deletion(&commit, WITHDRAWN_MATERIAL).await;
    let topic = full.topic;
    let effects = gate(record.as_ref(), None).await.unwrap().effects();
    assert_eq!(effects.len(), 4, "two requests, two receipts");

    // The dump: stage A and the first request, in a record of its own.
    let (dump_ports, eraser, pool) = pg.fresh_with_pool().await;
    let mut old = Script::new(dump_ports);
    let dump_record = Arc::new(MemoryRecoveryRecord::default());
    dump_record.init(id(0x1319)).await.unwrap();
    let dump_commit = RecordingCommitPort::new(old.ports.commit.clone(), dump_record.clone());
    old.stage_a(&dump_commit).await;
    old.request_deletion(&dump_commit, SHARED_MATERIAL).await;
    assert_eq!(old.topic, topic);
    let rows_before = migration_22_rows(&pool).await;
    assert_eq!(rows_before, 1);

    // Regress the throwaway database to what a 0021 backup holds.
    for statement in [
        "DROP INDEX attachment_reservation_target_idx",
        "ALTER TABLE attachment_reservation DROP COLUMN target_material_id",
        "DELETE FROM _sqlx_migrations WHERE version = 22",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .expect("regress the schema to migration 0021");
    }
    let rows_regressed = migration_22_rows(&pool).await;
    assert_eq!(rows_regressed, 0);
    let columns_regressed = reservation_target_columns(&pool).await;
    assert_eq!(columns_regressed, 0, "the schema is what 0021 left");

    let (shared_title, shared_body) = material_refs(SHARED_MATERIAL);
    let (deleted_title, deleted_body) = material_refs(WITHDRAWN_MATERIAL);
    let references = [&shared_title, &shared_body, &deleted_title, &deleted_body];
    let replayer = Replayer::default();
    let events_before = old.all_events().await.len();
    let record_before = record.segments();

    // Before the migration the replay cannot commit the request, and it leaves
    // the ledger and both texts as they were.
    let before_migration = replay(replayer.plain(&old.ports), &effects).await;
    assert!(
        matches!(before_migration, Err(ReplayError::Database(_))),
        "the 0021 schema lacks target_material_id: {before_migration:?}"
    );
    let events_after_failure = old.all_events().await.len();
    assert_eq!(events_after_failure, events_before);
    for reference in references {
        assert!(eraser.get(reference).await.unwrap().is_some());
    }

    migrate(&pool).await.expect("migrate the restored database");
    let rows_migrated = migration_22_rows(&pool).await;
    assert_eq!(rows_migrated, 1);
    let columns_migrated = reservation_target_columns(&pool).await;
    assert_eq!(columns_migrated, 1, "the migration restored the column");

    let report = replay(replayer.plain(&old.ports), &effects).await.unwrap();
    assert_eq!(
        report,
        ReplayReport {
            applied: 1,
            skipped: 1,
            noop: 0
        }
    );
    let events_after_replay = old.all_events().await.len();
    assert_eq!(events_after_replay, events_before + 1);
    let erasure = RestoredErasurePorts {
        replay: replayer.plain(&old.ports),
        workbench: old.ports.workbench.as_ref(),
        sessions: old.ports.sessions.as_ref(),
        text: eraser.as_ref(),
        blobs: None,
    };
    let erased = erase_restored(erasure, &effects).await.unwrap();
    assert_eq!(erased.len(), 2);
    assert!(erased.iter().all(|one| one.confirmed()));
    for reference in references {
        assert_eq!(eraser.get(reference).await.unwrap(), None);
    }
    // The restore may be retried: a second replay applies nothing.
    let again = replay(replayer.plain(&old.ports), &effects).await.unwrap();
    assert_eq!(
        again,
        ReplayReport {
            applied: 0,
            skipped: 2,
            noop: 0
        }
    );
    let events_after_retry = old.all_events().await.len();
    assert_eq!(events_after_retry, events_before + 1);
    assert_eq!(
        record.segments(),
        record_before,
        "the record is not appended to"
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn restore_migration_replays_a_0021_dump_after_migrating_it_holds_on_postgres() {
    let pg = Arc::new(Pg::start().await);
    let suite = Arc::clone(&pg);
    // A local task: the scenario borrows ports across awaits, which a `Send`
    // spawn cannot prove. Joining still drops every throwaway database before
    // a scenario panic is rethrown.
    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(async { tokio::task::spawn_local(restore_migration_scenario(suite)).await })
        .await;
    pg.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]
async fn recovery_deletion_scenario_holds_on_postgres() {
    let pg = Arc::new(Pg::start().await);
    let suite = Arc::clone(&pg);
    let result =
        tokio::spawn(async move { recovery_deletion_scenario(|| suite.fresh_with_eraser()).await })
            .await;
    pg.finish().await;
    if let Err(error) = result {
        std::panic::resume_unwind(error.into_panic());
    }
}
