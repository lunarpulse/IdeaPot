// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD P0 red-phase scaffold — disposable projections (Story 1.4).
//!
//! Default-OFF (behind `atdd_red`). RED until projection infrastructure exists.

#![cfg(feature = "atdd_red")]
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)]

use ideapot_application::{
    ports::{
        ledger::LedgerReaderPort,
        projection::{ProjectionReaderPort, ProjectionWriterPort},
    },
    projections::{comment_thread::CommentThreadSummary, ProjectionFold, REDUCER_VERSION},
    services::command_handler::{handle_command, CommandInput},
    testkit::{
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        projection_fakes::make_in_memory_projection,
    },
    ClockPort, CommentVisibility, IdPort,
};
use ideapot_domain::substrate::AddComment;
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "projection-atdd".to_owned(),
    }
}

fn command(stream_id: Uuid, command_id: Uuid, comment_id: u64, author_id: &str) -> AddComment {
    AddComment {
        stream_id,
        command_id,
        comment_id,
        author_id: author_id.to_owned(),
        body: format!("projection ATDD comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

async fn append_event(
    writer: &dyn ideapot_application::ports::ledger::LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    stream_id: Uuid,
    command_id: Uuid,
    comment_id: u64,
    author_id: &str,
    recorded_at: i64,
    ids: &FakeId,
    clock: &FakeClock,
) {
    clock.set_time(recorded_at);
    handle_command(
        writer,
        reader,
        CommandInput {
            command: command(stream_id, command_id, comment_id, author_id),
            actor: actor(),
            event_id_start: ids.next_event_id(),
            recorded_at: clock.now_millis(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn atdd_drop_rebuild_projection_is_byte_identical() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let (projection_writer, projection_reader) = make_in_memory_projection();
    let ids = FakeId::new(1_000, 2_000);
    let clock = FakeClock::new(1_719_400_000_000);
    let stream_id = Uuid::from_u128(14);

    append_event(
        &ledger_writer,
        &ledger_reader,
        stream_id,
        ids.next_uuid(),
        1,
        "alice",
        1_719_400_000_001,
        &ids,
        &clock,
    )
    .await;
    append_event(
        &ledger_writer,
        &ledger_reader,
        stream_id,
        ids.next_uuid(),
        2,
        "bob",
        1_719_400_000_002,
        &ids,
        &clock,
    )
    .await;

    let events = ledger_reader.load_events(stream_id).await.unwrap();
    let original_summary = CommentThreadSummary::fold(stream_id, &events);
    projection_writer
        .upsert_comment_thread_summary(&original_summary)
        .await
        .unwrap();
    let original = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    projection_writer.drop_all_projections().await.unwrap();
    let rebuilt_summary = CommentThreadSummary::fold(stream_id, &events);
    projection_writer
        .upsert_comment_thread_summary(&rebuilt_summary)
        .await
        .unwrap();
    let rebuilt = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    assert_eq!(original, rebuilt);
}

#[test]
fn atdd_reducer_version_is_recorded_on_projection() {
    let summary = CommentThreadSummary::fold(Uuid::from_u128(15), &[]);

    assert_eq!(summary.reducer_version, REDUCER_VERSION);
    assert!(REDUCER_VERSION > 0);
}

#[tokio::test]
async fn atdd_projection_fold_is_deterministic_and_nonempty_after_events() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let ids = FakeId::new(3_000, 4_000);
    let clock = FakeClock::new(1_719_400_100_000);
    let stream_id = Uuid::from_u128(16);

    append_event(
        &ledger_writer,
        &ledger_reader,
        stream_id,
        ids.next_uuid(),
        1,
        "carol",
        1_719_400_100_001,
        &ids,
        &clock,
    )
    .await;

    let events = ledger_reader.load_events(stream_id).await.unwrap();
    let first = CommentThreadSummary::fold(stream_id, &events);
    let second = CommentThreadSummary::fold(stream_id, &events);

    assert_eq!(first, second);
    assert!(first.comment_count > 0);
    assert!(!first.author_ids.is_empty());
}
