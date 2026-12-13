// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real-Postgres test for the read-only database state report behind
//! `cli db-state` (13.11). Needs `DATABASE_URL` or Docker; `#[ignore]` like the
//! other PostgreSQL tests.
//!
//! Run with:
//!   cargo test -p ideapot-adapters --features pg --test pg_db_state -- --ignored

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

mod support;

use ideapot_adapters::pg::migrate::{
    embedded_migrations_count, embedded_migrations_max, read_db_state,
};
use support::start_pg_and_migrate;

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn db_state_reports_applied_migrations_and_highest_event_schema() {
    let (_guard, pool) = start_pg_and_migrate().await;

    let empty = read_db_state(&pool)
        .await
        .expect("state of a migrated database");
    assert_eq!(empty.migrations_applied_max, embedded_migrations_max());
    assert_eq!(
        empty.migrations_applied_count,
        i64::try_from(embedded_migrations_count()).unwrap()
    );
    assert_eq!(empty.ledger_event_schema_max, 0, "no events yet");

    sqlx::query(
        "INSERT INTO events (stream_id, stream_version, schema_version, event_type, command_id, \
         actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
         VALUES ('s', 1, 7, 'T', 'c', 'System', 'a', ''::bytea, '{}'::jsonb, \
                 decode(repeat('00', 32), 'hex'), decode(repeat('00', 32), 'hex'), now())",
    )
    .execute(&pool)
    .await
    .expect("insert a future-schema event row");

    let with_event = read_db_state(&pool).await.expect("state with an event");
    assert_eq!(with_event.ledger_event_schema_max, 7);
    assert_eq!(
        with_event.migrations_applied_max,
        empty.migrations_applied_max
    );
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn db_state_of_an_unmigrated_database_fails_instead_of_migrating() {
    let (_guard, pool) = start_pg_and_migrate().await;
    sqlx::query("DROP TABLE _sqlx_migrations")
        .execute(&pool)
        .await
        .expect("drop the migration ledger");
    assert!(read_db_state(&pool).await.is_err());
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!exists, "db-state must not recreate the migration table");
}
