// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery replay (13.18) on PostgreSQL 18.6: the shared scenario of
//! `testkit::recovery_replay_scenario`, run against real throwaway databases.
//! The database comes from `DATABASE_URL` when set, otherwise from a
//! testcontainers PostgreSQL 18.6 container (the pattern of
//! `pg_persistence_conformance`).

#![allow(clippy::expect_used)]

use std::{str::FromStr, sync::Arc};

use ideapot_adapters::pg::{
    ledger::PgLedgerReader, projection_state::PgProjectionStateStore, topic_store::PgTopicStore,
};
use ideapot_application::{
    testkit::{
        conformance::persistence::PersistencePorts,
        recovery_replay_scenario::{
            recovery_deletion_scenario, recovery_replay_scenario, recovery_rerequest_scenario,
            recovery_unaccepted_scenario, scenario_principals,
        },
    },
    ContentEraserPort, Uuid,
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
            projections: Arc::new(PgProjectionStateStore::new(pool)),
        };
        (ports, store as Arc<dyn ContentEraserPort>)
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
