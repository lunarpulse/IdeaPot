// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation evidence for DropRebuildIdentical.

#![allow(clippy::unwrap_used)]

use ideapot_application::{
    ports::{ledger::LedgerReaderPort, ProjectionReaderPort, ProjectionWriterPort},
    projections::{CommentThreadSummary, ProjectionFold},
    services::command_handler::{handle_command, CommandInput},
    testkit::{
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        projection_fakes::make_in_memory_projection,
    },
    ClockPort, CommentVisibility, IdPort, RecordedDomainEvent,
};
use ideapot_domain::substrate::AddComment;
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "projection-two-pole".to_owned(),
    }
}

fn command(stream_id: Uuid, command_id: Uuid, comment_id: u64, author_id: &str) -> AddComment {
    AddComment {
        stream_id,
        command_id,
        comment_id,
        author_id: author_id.to_owned(),
        body: format!("projection two-pole comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

#[derive(Clone, Copy)]
struct AppendEventPorts<'a> {
    writer: &'a dyn ideapot_application::ports::ledger::LedgerWriterPort,
    reader: &'a dyn LedgerReaderPort,
    ids: &'a FakeId,
    clock: &'a FakeClock,
}

struct AppendEventRequest<'a> {
    stream_id: Uuid,
    command_id: Uuid,
    comment_id: u64,
    author_id: &'a str,
    recorded_at: i64,
}

async fn append_event(ports: AppendEventPorts<'_>, request: AppendEventRequest<'_>) {
    ports.clock.set_time(request.recorded_at);
    handle_command(
        ports.writer,
        ports.reader,
        CommandInput {
            command: command(
                request.stream_id,
                request.command_id,
                request.comment_id,
                request.author_id,
            ),
            actor: actor(),
            event_id: ports.ids.next_event_id(),
            recorded_at: ports.clock.now_millis(),
        },
    )
    .await
    .unwrap();
}

fn reversed_order_mutant(stream_id: Uuid, events: &[RecordedDomainEvent]) -> CommentThreadSummary {
    let mut reversed = events.to_vec();
    reversed.reverse();
    CommentThreadSummary::fold(stream_id, &reversed)
}

fn first_recorded_at_mutant(
    stream_id: Uuid,
    events: &[RecordedDomainEvent],
) -> CommentThreadSummary {
    // CODE mutant (not an input mutation): stands in for a fold whose only defect is a
    // wrong aggregation key — it records the FIRST event's recorded_at instead of the
    // last. Deterministic AND order-independent, so it stays divergent even if the real
    // fold ever switches to `max()` for timestamps — complementing the reversed-order
    // mutant, which silently stops catching anything under a `max()` fold. Proves the
    // byte-identity gate rejects wrong-but-deterministic folds, not only order-dependent
    // ones. Built by patching the correct fold's output so the mutant exercises a
    // realistic wrong projection without re-duplicating the fold body or needing event
    // internals beyond the recorded header.
    let mut summary = CommentThreadSummary::fold(stream_id, events);
    if let Some(first) = events.iter().find(|e| e.header.stream_id == stream_id) {
        summary.last_recorded_at = Some(first.header.recorded_at);
    }
    summary
}

#[test]
fn drop_rebuild_two_pole_rejects_mutant() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();

    rt.block_on(async {
        let (ledger_writer, ledger_reader) = make_in_memory_ledger();
        let (projection_writer, projection_reader) = make_in_memory_projection();
        let clock = FakeClock::new(1_719_400_000_000);
        let ids = FakeId::new(1_400, 2_400);
        let stream_id = Uuid::from_u128(140);
        let ports = AppendEventPorts {
            writer: &ledger_writer,
            reader: &ledger_reader,
            ids: &ids,
            clock: &clock,
        };

        append_event(
            ports,
            AppendEventRequest {
                stream_id,
                command_id: ids.next_uuid(),
                comment_id: 1,
                author_id: "alice",
                recorded_at: 1_719_400_000_001,
            },
        )
        .await;
        append_event(
            ports,
            AppendEventRequest {
                stream_id,
                command_id: ids.next_uuid(),
                comment_id: 2,
                author_id: "bob",
                recorded_at: 1_719_400_000_002,
            },
        )
        .await;
        append_event(
            ports,
            AppendEventRequest {
                stream_id,
                command_id: ids.next_uuid(),
                comment_id: 3,
                author_id: "carol",
                recorded_at: 1_719_400_000_003,
            },
        )
        .await;

        let events = ledger_reader.load_events(stream_id).await.unwrap();

        // GREEN: real fold produces identical results on rebuild. RED: reversed-order mutant produces different last_recorded_at — proves the gate catches order-dependent folds.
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

        let mutant = reversed_order_mutant(stream_id, &events);
        assert_ne!(original_summary, mutant);
        // Strengthened RED pole: a code-level fold mutant (wrong aggregation — first
        // recorded_at instead of last) must also diverge from the real fold. Robust
        // against a `max()`-timestamp regression, which the reversed-order mutant alone
        // would silently miss.
        let code_mutant = first_recorded_at_mutant(stream_id, &events);
        assert_ne!(original_summary, code_mutant);
    });
}
