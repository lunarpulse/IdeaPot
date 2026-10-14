// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real-Postgres integration tests for the disposable-projection adapter.
//!
//! Tests require Docker (for testcontainers). In environments without Docker,
//! each test is marked `#[ignore]` — they remain visible in test output
//! (indicating a known prerequisite gap) but do not break the CI build.
//!
//! Run with:
//!   cargo test -p ideapot-adapters --features pg
//!
//! To actually execute the ignored tests:
//!   cargo test -p ideapot-adapters --features pg --test pg_projection -- --ignored
//!
//! Guard A: this file depends on `ideapot_adapters::pg::projection` (not domain).
//! Domain types reach here through `ideapot_application` re-exports.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

use ideapot_adapters::pg::projection::make_pg_projection_store;
use ideapot_application::{
    canonicalize,
    ports::projection::{ProjectionReaderPort, ProjectionWriterPort},
    projections::{comment_thread::CommentThreadSummary, ProjectionFold, REDUCER_VERSION},
    CommentAdded, CommentVisibility, DomainEvent, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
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

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");

    (container, pool)
}

fn comment_event(
    stream_id: Uuid,
    comment_id: u64,
    event_id: u64,
    author_id: &str,
) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id,
        author_id: author_id.to_owned(),
        body: format!("pg projection test comment {comment_id}"),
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
                id: author_id.to_owned(),
            },
            recorded_at: 1_719_400_000_000 + event_id as i64,
            stream_id,
            payload,
        },
        event,
    }
}

// ── Round-trip losslessness ───────────────────────────────────────────────────

/// The Postgres projection store must round-trip a `CommentThreadSummary`
/// losslessly across the tricky columns: a multi-author `TEXT[]`, a nullable
/// `last_recorded_at`, and the `u64`/`i64` count boundary.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_projection_round_trip_is_lossless() {
    let (_container, pool) = start_pg_and_migrate().await;
    let store = make_pg_projection_store(pool);

    let stream_id = Uuid::new_v4();
    // Fold two authors' comments into a real summary.
    let events = vec![
        comment_event(stream_id, 1, 1001, "carol"),
        comment_event(stream_id, 2, 1002, "alice"),
        comment_event(stream_id, 3, 1003, "carol"),
    ];
    let summary = CommentThreadSummary::fold(stream_id, &events);
    assert_eq!(summary.comment_count, 3);

    store
        .upsert_comment_thread_summary(&summary)
        .await
        .expect("upsert must succeed");

    let loaded = store
        .load_comment_thread_summary(stream_id)
        .await
        .expect("load must succeed")
        .expect("summary must be present");
    assert_eq!(loaded, summary, "round-trip must be lossless");

    // Empty-stream summary: comment_count 0, last_recorded_at NULL, empty author set.
    let empty_stream = Uuid::new_v4();
    let empty = CommentThreadSummary::fold(empty_stream, &[]);
    assert_eq!(empty.last_recorded_at, None);
    store
        .upsert_comment_thread_summary(&empty)
        .await
        .expect("upsert empty must succeed");
    let loaded_empty = store
        .load_comment_thread_summary(empty_stream)
        .await
        .expect("load must succeed")
        .expect("empty summary must be present");
    assert_eq!(
        loaded_empty, empty,
        "nullable/empty round-trip must be lossless"
    );
}

// ── Drop → rebuild byte-identity through real Postgres ─────────────────────────

/// Drop → rebuild from the same ledger events produces a byte-identical
/// projection set through the real Postgres adapter (D1/D20). This is the
/// Postgres counterpart of the in-memory `projection_drop_rebuild` gate.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_projection_drop_rebuild_is_byte_identical() {
    let (_container, pool) = start_pg_and_migrate().await;
    let store = make_pg_projection_store(pool);

    // Two independent streams so ordering/aggregation is exercised.
    let stream_a = Uuid::new_v4();
    let stream_b = Uuid::new_v4();
    let events_a = vec![
        comment_event(stream_a, 1, 2001, "alice"),
        comment_event(stream_a, 2, 2002, "bob"),
    ];
    let events_b = vec![comment_event(stream_b, 1, 2003, "carol")];

    async fn rebuild(
        store: &ideapot_adapters::pg::projection::PgProjectionStore,
        stream_id: Uuid,
        events: &[RecordedDomainEvent],
    ) {
        let summary = CommentThreadSummary::fold(stream_id, events);
        store
            .upsert_comment_thread_summary(&summary)
            .await
            .expect("rebuild upsert must succeed");
    }

    // First build.
    rebuild(&store, stream_a, &events_a).await;
    rebuild(&store, stream_b, &events_b).await;
    let first = store
        .load_all_comment_thread_summaries()
        .await
        .expect("load_all must succeed");
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|s| s.reducer_version == REDUCER_VERSION));

    // Drop the cache and rebuild from the same events — order of rebuild reversed
    // to prove the result is independent of write order.
    store
        .drop_all_projections()
        .await
        .expect("drop must succeed");
    let after_drop = store
        .load_all_comment_thread_summaries()
        .await
        .expect("load_all after drop must succeed");
    assert!(
        after_drop.is_empty(),
        "drop must clear the projection cache"
    );

    rebuild(&store, stream_b, &events_b).await;
    rebuild(&store, stream_a, &events_a).await;
    let rebuilt = store
        .load_all_comment_thread_summaries()
        .await
        .expect("load_all after rebuild must succeed");

    assert_eq!(first, rebuilt, "drop → rebuild must be byte-identical");
}
