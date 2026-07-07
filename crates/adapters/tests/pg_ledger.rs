// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real-Postgres integration tests for the ledger adapter.
//!
//! Tests require Docker (for testcontainers). In environments without Docker,
//! each test is marked `#[ignore]` — they remain visible in test output
//! (indicating a known prerequisite gap) but do not break the CI build.
//!
//! Run with:
//!   cargo test -p ideapot-adapters --features pg
//!
//! To actually execute the ignored tests:
//!   cargo test -p ideapot-adapters --features pg -- --ignored
//!
//! Guard A: this file depends on `ideapot_adapters::pg::ledger` (not domain).
//! Domain types reach here through `ideapot_application` re-exports.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use sqlx::{postgres::PgPoolOptions, Row};
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

use ideapot_adapters::pg::ledger::make_pg_ledger;
use ideapot_application::{
    canonicalize,
    ports::ledger::{LedgerWriteError, LedgerWriterPort},
    testkit::conformance::ledger::ledger_conformance_suite,
    CommentAdded, CommentVisibility, DomainEvent, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Decimal, Uuid,
};

// ── Test helpers ──────────────────────────────────────────────────────────────

async fn start_pg_and_migrate() -> (
    testcontainers_modules::testcontainers::ContainerAsync<Postgres>,
    sqlx::PgPool,
) {
    let container = Postgres::default()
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

    // Run migrations.
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");

    (container, pool)
}

fn make_test_event(
    stream_id: Uuid,
    comment_id: u64,
    event_id: u64,
    _command_id: Uuid,
) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id,
        author_id: "test-user".to_owned(),
        body: format!("pg integration test comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id,
            actor: Actor {
                kind: ActorKind::Human,
                id: "test-user".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id,
            payload,
        },
        event,
    }
}

// ── D32 conformance suite via real Pg ─────────────────────────────────────────

/// Run the D32 conformance suite against the real Postgres adapter.
/// Prerequisite: Docker available.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_conformance_suite() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool);
    ledger_conformance_suite(&writer, &reader).await;
}

// ── Real UNIQUE constraint idempotency ────────────────────────────────────────

/// Real `(stream_id, command_id)` dedup via UNIQUE constraint on processed_commands.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_real_unique_constraint_dedup() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool);

    let stream_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let event = make_test_event(stream_id, 1, 1001, command_id);

    // First append succeeds.
    writer
        .append(stream_id, command_id, 0, vec![event.clone().into()])
        .await
        .expect("first append must succeed");

    // Second append with same command_id — DB UNIQUE constraint fires.
    let event2 = make_test_event(stream_id, 2, 1002, command_id);
    let result = writer
        .append(stream_id, command_id, 1, vec![event2.into()])
        .await;
    assert!(
        matches!(result, Err(LedgerWriteError::DuplicateCommand { .. })),
        "expected DuplicateCommand, got {result:?}"
    );
}

// ── Hash-chain verification ────────────────────────────────────────────────────

/// Hash-chain columns are populated correctly and verifiable.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_hash_chain_columns_correct() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();
    let cmd1 = Uuid::new_v4();
    let event1 = make_test_event(stream_id, 1, 1001, cmd1);
    let expected_hash1 = event_hash(&genesis_prev_hash(), &event1.header);

    writer
        .append(stream_id, cmd1, 0, vec![event1.clone().into()])
        .await
        .expect("append must succeed");

    // Read back the stored hashes via raw SQL.
    let row = sqlx::query(
        "SELECT event_hash, prev_hash FROM events WHERE stream_id = $1 ORDER BY stream_version",
    )
    .bind(stream_id)
    .fetch_one(&pool)
    .await
    .expect("fetch hash row");

    let stored_event_hash: Vec<u8> = row.try_get("event_hash").expect("event_hash column");
    let stored_prev_hash: Vec<u8> = row.try_get("prev_hash").expect("prev_hash column");

    assert_eq!(
        stored_event_hash,
        expected_hash1.as_bytes().as_slice(),
        "event_hash must match kernel::event_hash(genesis, header)"
    );
    assert_eq!(
        stored_prev_hash,
        genesis_prev_hash().as_bytes().as_slice(),
        "prev_hash for genesis event must be 32 zero bytes"
    );
}

/// Second event in a stream: prev_hash = first event's event_hash.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_hash_chain_links_second_event() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, _reader) = make_pg_ledger(pool.clone());

    let stream_id = Uuid::new_v4();

    let cmd1 = Uuid::new_v4();
    let event1 = make_test_event(stream_id, 1, 1001, cmd1);
    let hash1 = event_hash(&genesis_prev_hash(), &event1.header);
    writer
        .append(stream_id, cmd1, 0, vec![event1.into()])
        .await
        .unwrap();

    let cmd2 = Uuid::new_v4();
    let event2 = make_test_event(stream_id, 2, 1002, cmd2);
    writer
        .append(stream_id, cmd2, 1, vec![event2.into()])
        .await
        .unwrap();

    // Second row: prev_hash must equal first event's event_hash.
    let row = sqlx::query(
        "SELECT prev_hash FROM events WHERE stream_id = $1 ORDER BY stream_version DESC LIMIT 1",
    )
    .bind(stream_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let stored_prev: Vec<u8> = row.try_get("prev_hash").unwrap();
    assert_eq!(
        stored_prev,
        hash1.as_bytes().as_slice(),
        "second event's prev_hash must equal first event's event_hash"
    );
}
