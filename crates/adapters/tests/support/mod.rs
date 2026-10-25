// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared PostgreSQL harness for the `#[ignore]`d adapter integration tests.
//!
//! With `DATABASE_URL` set (credentials may come from PGUSER, PGPASSWORD and
//! PGDATABASE; the role needs CREATEDB), each test gets its own throwaway database
//! on that server. Without it, each test starts a PostgreSQL 18 testcontainer,
//! which needs Docker.

use std::str::FromStr;

use sqlx::{
    postgres::{PgConnectOptions, PgConnection, PgPoolOptions},
    Connection,
};
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::{runners::AsyncRunner, ContainerAsync, ImageExt};

use ideapot_kernel::Uuid;

/// Keeps one test's database alive. A throwaway database is dropped
/// `WITH (FORCE)` when the guard goes out of scope.
pub struct PgGuard {
    _container: Option<ContainerAsync<Postgres>>,
    throwaway: Option<(PgConnectOptions, String)>,
}

impl Drop for PgGuard {
    fn drop(&mut self) {
        let Some((options, name)) = self.throwaway.take() else {
            return;
        };
        let report_name = name.clone();
        // Drop cannot await and may run on a Tokio worker, so the cleanup gets its
        // own thread and runtime. A failure is reported, never a panic: this can
        // run while a failed test unwinds.
        let outcome = std::thread::spawn(move || -> Result<(), String> {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?
                .block_on(async {
                    let mut admin = PgConnection::connect_with(&options.database("postgres"))
                        .await
                        .map_err(|error| error.to_string())?;
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        "DROP DATABASE \"{name}\" WITH (FORCE)"
                    )))
                    .execute(&mut admin)
                    .await
                    .map(|_| ())
                    .map_err(|error| error.to_string())
                })
        })
        .join();
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                eprintln!("could not drop throwaway database {report_name}: {error}");
            }
            Err(_) => eprintln!("cleanup of throwaway database {report_name} panicked"),
        }
    }
}

/// A migrated, isolated database for one test, plus the guard that keeps it alive.
pub async fn start_pg_and_migrate() -> (PgGuard, sqlx::PgPool) {
    if let Ok(database_url) = std::env::var("DATABASE_URL") {
        return start_throwaway_database(&database_url).await;
    }

    let container = Postgres::default()
        .with_tag("18-alpine")
        .start()
        .await
        .expect("postgres container failed to start");

    let port = container
        .get_host_port_ipv4(5432)
        .await
        .expect("postgres port not exposed");

    let url = format!("postgres://postgres:postgres@localhost:{port}/postgres");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("pool connect failed");

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");

    (
        PgGuard {
            _container: Some(container),
            throwaway: None,
        },
        pool,
    )
}

async fn start_throwaway_database(database_url: &str) -> (PgGuard, sqlx::PgPool) {
    let options = PgConnectOptions::from_str(database_url).expect("valid DATABASE_URL");
    let admin_pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("PostgreSQL admin connection");
    // The identifier is generated exclusively from ASCII hex, never from DATABASE_URL or input.
    let name = format!("ideapot_test_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE \"{name}\"")))
        .execute(&admin_pool)
        .await
        .expect("create throwaway database");
    admin_pool.close().await;
    // The guard exists before the first connection, so a later failure still drops the database.
    let guard = PgGuard {
        _container: None,
        throwaway: Some((options.clone(), name.clone())),
    };
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.database(&name))
        .await
        .expect("throwaway database pool");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");
    (guard, pool)
}
