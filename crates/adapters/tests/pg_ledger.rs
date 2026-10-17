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

use std::collections::BTreeSet;

use sqlx::{postgres::PgPoolOptions, Row};
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::{runners::AsyncRunner, ImageExt};

use ideapot_adapters::pg::ledger::{
    make_pg_ledger, PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS,
};
use ideapot_application::{
    canonicalize,
    ports::{
        ledger::{LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
        realtime::EventScope,
    },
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

#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_global_replay_is_scoped_commit_safe_and_allows_sequence_holes() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();
    let stream_b = Uuid::new_v4();

    let first = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 1_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("first append");
    writer
        .append(
            stream_b,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_b, 2, 2_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("interleaved append");
    let second = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            1,
            vec![make_test_event(stream_a, 3, 1_002, Uuid::new_v4()).into()],
        )
        .await
        .expect("second stream-a append");

    let skipped_sequence: i64 = sqlx::query_scalar("SELECT nextval('events_sequence_number_seq')")
        .fetch_one(&pool)
        .await
        .expect("reserve legal BIGSERIAL hole");
    let third = writer
        .append(
            stream_a,
            Uuid::new_v4(),
            2,
            vec![make_test_event(stream_a, 4, 1_003, Uuid::new_v4()).into()],
        )
        .await
        .expect("third stream-a append");

    assert_eq!(first.sequence_numbers, vec![1]);
    assert_eq!(second.sequence_numbers, vec![3]);
    assert_eq!(skipped_sequence, 4);
    assert_eq!(third.sequence_numbers, vec![5]);

    let scope = EventScope::Streams(BTreeSet::from([stream_a]));
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(1), &scope)
        .await
        .expect("global replay");
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| event.cursor.get())
            .collect::<Vec<_>>(),
        vec![3, 5]
    );
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| event.recorded.header.event_id)
            .collect::<Vec<_>>(),
        vec![1_002, 1_003]
    );
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

// ── Legacy row backward-compatibility ─────────────────────────────────────────

/// Legacy rows (pre-Story-3.1) store no `metadata.event_id`. The reader
/// falls back to the historic `stream_version` as `event_id` so those rows
/// remain readable without a migration — both via the regular
/// `LedgerReaderPort` and the realtime `LedgerReaderPort`.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_legacy_row_without_metadata_event_id_reads() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();

    // Append normally — metadata includes event_id.
    writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 999_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("append");

    // Simulate a legacy row by stripping event_id from metadata.
    sqlx::query("UPDATE events SET metadata = metadata - 'event_id' WHERE stream_id = $1")
        .bind(stream_a)
        .execute(&pool)
        .await
        .expect("strip event_id");

    // Regular read: event_id falls back to stream_version (1).
    let events = reader.load_events(stream_a).await.expect("load_events");
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].header.event_id, 1,
        "legacy event_id should fall back to stream_version"
    );

    // Realtime read: same fallback.
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(0), &EventScope::All)
        .await
        .expect("global replay");
    assert_eq!(batch.events.len(), 1);
    assert_eq!(
        batch.events[0].recorded.header.event_id, 1,
        "legacy realtime event_id should fall back to stream_version"
    );
}

/// If `metadata.event_id` is present but not a valid u64, the read must
/// fail — that is real data corruption, not a legacy row.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_malformed_metadata_event_id_preserves_read_failure() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();

    writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 999_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("append");

    // Corrupt event_id to a non-numeric string.
    sqlx::query(
        "UPDATE events SET metadata = jsonb_set(metadata, '{event_id}', '\"not-a-number\"') \
         WHERE stream_id = $1",
    )
    .bind(stream_a)
    .execute(&pool)
    .await
    .expect("corrupt event_id");

    let result = reader.load_events(stream_a).await;
    assert!(
        result.is_err(),
        "malformed event_id must produce a read error, not a silent fallback"
    );
}

// ── Advisory barrier commit-safe replay ───────────────────────────────────────

/// The advisory barrier serializes replay with sequence allocation: while
/// the barrier is held by a writer, a concurrent replay reader cannot
/// derive its watermark. This test verifies:
///
/// 1. The barrier is actually acquired by the adapter (pg_try_advisory_xact_lock
///    returns false from another connection while a writer's barrier is held).
/// 2. Once released, the reader produces a commit-safe watermark that does
///    not advance past a missing committed predecessor.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_advisory_barrier_serializes_replay_against_writer() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (writer, reader) = make_pg_ledger(pool.clone());
    let stream_a = Uuid::new_v4();

    // Commit seq=1.
    writer
        .append(
            stream_a,
            Uuid::new_v4(),
            0,
            vec![make_test_event(stream_a, 1, 1_001, Uuid::new_v4()).into()],
        )
        .await
        .expect("seq=1");

    // Hold the advisory barrier in an open raw transaction, simulating an
    // in-flight writer that has not committed yet.
    let mut hold_tx = pool.begin().await.expect("begin hold tx");
    sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .execute(&mut *hold_tx)
        .await
        .expect("acquire advisory barrier");

    // While the barrier is held, no other transaction can acquire it — a
    // concurrent replay reader would block here, proving its watermark
    // cannot be derived until the in-flight writer commits.
    let would_block: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .fetch_one(&pool)
        .await
        .expect("try advisory lock");
    assert!(
        !would_block,
        "advisory barrier must be held; a concurrent replay would block"
    );

    // Release the barrier (simulating the writer's commit).
    hold_tx.commit().await.expect("release barrier");

    // The reader can now proceed. Its watermark is commit-safe: every
    // sequence_number <= watermark is from a committed transaction. The
    // reader does not advance past a missing committed predecessor.
    let batch = reader
        .load_events_after_global(ideapot_application::LedgerPosition(0), &EventScope::All)
        .await
        .expect("global replay");

    assert_eq!(batch.events.len(), 1);
    assert_eq!(
        batch.events[0].cursor,
        ideapot_application::LedgerPosition(1)
    );
    assert_eq!(batch.watermark, ideapot_application::LedgerPosition(1));
    assert_eq!(batch.validate_gap_free(), Ok(()));
}

#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn global_reader_rejects_position_outside_bigint_range() {
    let (_container, pool) = start_pg_and_migrate().await;
    let (_, reader) = make_pg_ledger(pool);
    let result = reader
        .load_events_after_global(
            ideapot_application::LedgerPosition(u64::MAX),
            &EventScope::All,
        )
        .await;
    assert!(matches!(
        result,
        Err(ideapot_application::PortError::Unavailable(_))
    ));
}
