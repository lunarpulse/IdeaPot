// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Drop → rebuild projection gate tests using in-memory fakes.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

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
    CommentVisibility,
};
use ideapot_application::{ClockPort, IdPort};
use ideapot_domain::substrate::AddComment;
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "projection-tester".to_owned(),
    }
}

fn make_cmd(stream_id: Uuid, command_id: Uuid, comment_id: u64, author_id: &str) -> AddComment {
    AddComment {
        stream_id,
        command_id,
        comment_id,
        author_id: author_id.to_owned(),
        body: format!("projection test comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

#[derive(Clone, Copy)]
struct AppendCommentPorts<'a> {
    writer: &'a dyn ideapot_application::ports::ledger::LedgerWriterPort,
    reader: &'a dyn LedgerReaderPort,
    clock: &'a FakeClock,
    ids: &'a FakeId,
}

struct AppendCommentRequest<'a> {
    stream_id: Uuid,
    command_id: Uuid,
    comment_id: u64,
    author_id: &'a str,
    recorded_at: i64,
}

async fn append_comment(ports: AppendCommentPorts<'_>, request: AppendCommentRequest<'_>) {
    ports.clock.set_time(request.recorded_at);
    handle_command(
        ports.writer,
        ports.reader,
        CommandInput {
            command: make_cmd(
                request.stream_id,
                request.command_id,
                request.comment_id,
                request.author_id,
            ),
            actor: test_actor(),
            event_id: ports.ids.next_event_id(),
            recorded_at: ports.clock.now_millis(),
        },
    )
    .await
    .unwrap();
}

async fn rebuild_stream(
    ledger_reader: &dyn LedgerReaderPort,
    projection_writer: &dyn ProjectionWriterPort,
    stream_id: Uuid,
) {
    let events = ledger_reader.load_events(stream_id).await.unwrap();
    let summary = CommentThreadSummary::fold(stream_id, &events);
    projection_writer
        .upsert_comment_thread_summary(&summary)
        .await
        .unwrap();
}

#[tokio::test]
async fn drop_rebuild_produces_identical_projection() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let (projection_writer, projection_reader) = make_in_memory_projection();
    let clock = FakeClock::new(1_719_400_000_000);
    let ids = FakeId::new(10_000, 20_000);
    let stream_id = Uuid::from_u128(1);
    let ports = AppendCommentPorts {
        writer: &ledger_writer,
        reader: &ledger_reader,
        clock: &clock,
        ids: &ids,
    };

    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "alice",
            recorded_at: 1_719_400_000_001,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 2,
            author_id: "bob",
            recorded_at: 1_719_400_000_002,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 3,
            author_id: "alice",
            recorded_at: 1_719_400_000_003,
        },
    )
    .await;

    rebuild_stream(&ledger_reader, &projection_writer, stream_id).await;
    let original = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    projection_writer.drop_all_projections().await.unwrap();
    rebuild_stream(&ledger_reader, &projection_writer, stream_id).await;
    let rebuilt = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    assert_eq!(original, rebuilt);
}

#[test]
fn empty_stream_produces_empty_projection() {
    let stream_id = Uuid::from_u128(42);
    let summary = CommentThreadSummary::fold(stream_id, &[]);

    assert_eq!(summary.stream_id, stream_id);
    assert_eq!(summary.comment_count, 0);
    assert_eq!(summary.last_recorded_at, None);
    assert!(summary.author_ids.is_empty());
    assert_eq!(summary.reducer_version, REDUCER_VERSION);
}

#[test]
fn reducer_version_propagates_to_projection() {
    let summary = CommentThreadSummary::fold(Uuid::from_u128(7), &[]);

    assert_eq!(summary.reducer_version, REDUCER_VERSION);
}

#[tokio::test]
async fn schema_version_propagated_through_fold() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let clock = FakeClock::new(1_719_400_000_100);
    let ids = FakeId::new(30_000, 40_000);
    let stream_id = Uuid::from_u128(2);
    let ports = AppendCommentPorts {
        writer: &ledger_writer,
        reader: &ledger_reader,
        clock: &clock,
        ids: &ids,
    };

    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "carol",
            recorded_at: 1_719_400_000_101,
        },
    )
    .await;

    let events = ledger_reader.load_events(stream_id).await.unwrap();
    assert!(events.iter().all(|event| event.header.schema_version == 1));

    let summary = CommentThreadSummary::fold(stream_id, &events);
    assert_eq!(summary.comment_count, 1);
}

#[tokio::test]
async fn multiple_streams_rebuild_independently() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let (projection_writer, projection_reader) = make_in_memory_projection();
    let clock = FakeClock::new(1_719_400_000_200);
    let ids = FakeId::new(50_000, 60_000);
    let first_stream = Uuid::from_u128(3);
    let second_stream = Uuid::from_u128(4);
    let ports = AppendCommentPorts {
        writer: &ledger_writer,
        reader: &ledger_reader,
        clock: &clock,
        ids: &ids,
    };

    append_comment(
        ports,
        AppendCommentRequest {
            stream_id: first_stream,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "alice",
            recorded_at: 1_719_400_000_201,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id: second_stream,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "carol",
            recorded_at: 1_719_400_000_202,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id: first_stream,
            command_id: ids.next_uuid(),
            comment_id: 2,
            author_id: "bob",
            recorded_at: 1_719_400_000_203,
        },
    )
    .await;

    rebuild_stream(&ledger_reader, &projection_writer, first_stream).await;
    rebuild_stream(&ledger_reader, &projection_writer, second_stream).await;
    let original = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    projection_writer.drop_all_projections().await.unwrap();
    rebuild_stream(&ledger_reader, &projection_writer, second_stream).await;
    rebuild_stream(&ledger_reader, &projection_writer, first_stream).await;
    let rebuilt = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    assert_eq!(original, rebuilt);
    assert_eq!(rebuilt[0].stream_id, first_stream);
    assert_eq!(rebuilt[0].comment_count, 2);
    assert_eq!(rebuilt[1].stream_id, second_stream);
    assert_eq!(rebuilt[1].comment_count, 1);
}

#[tokio::test]
async fn fold_correctness_last_recorded_at() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let clock = FakeClock::new(1_719_400_000_300);
    let ids = FakeId::new(70_000, 80_000);
    let stream_id = Uuid::from_u128(5);
    let ports = AppendCommentPorts {
        writer: &ledger_writer,
        reader: &ledger_reader,
        clock: &clock,
        ids: &ids,
    };

    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "alice",
            recorded_at: 1_719_400_000_301,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 2,
            author_id: "bob",
            recorded_at: 1_719_400_000_302,
        },
    )
    .await;
    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 3,
            author_id: "dora",
            recorded_at: 1_719_400_000_303,
        },
    )
    .await;

    let events = ledger_reader.load_events(stream_id).await.unwrap();
    let summary = CommentThreadSummary::fold(stream_id, &events);

    assert_eq!(
        summary.last_recorded_at,
        events.last().map(|event| event.header.recorded_at)
    );
    assert_eq!(summary.comment_count, 3);
    assert_eq!(
        summary.author_ids,
        BTreeSet::from(["alice".to_owned(), "bob".to_owned(), "dora".to_owned()])
    );
}

#[tokio::test]
async fn double_rebuild_idempotency() {
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let (projection_writer, projection_reader) = make_in_memory_projection();
    let clock = FakeClock::new(1_719_400_000_400);
    let ids = FakeId::new(90_000, 100_000);
    let stream_id = Uuid::from_u128(6);
    let ports = AppendCommentPorts {
        writer: &ledger_writer,
        reader: &ledger_reader,
        clock: &clock,
        ids: &ids,
    };

    append_comment(
        ports,
        AppendCommentRequest {
            stream_id,
            command_id: ids.next_uuid(),
            comment_id: 1,
            author_id: "eve",
            recorded_at: 1_719_400_000_401,
        },
    )
    .await;

    rebuild_stream(&ledger_reader, &projection_writer, stream_id).await;
    let first = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    rebuild_stream(&ledger_reader, &projection_writer, stream_id).await;
    let second = projection_reader
        .load_all_comment_thread_summaries()
        .await
        .unwrap();

    assert_eq!(first, second);
}
