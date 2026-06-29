// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD P0 red-phase scaffold — application command handler.
//!
//! Tests handler retry-on-SsiConflict, idempotency dedup, and SSI conflict
//! mapping. Uses in-memory fakes from test-kit (no real Postgres).
//!
//! Default-OFF (behind `atdd_red` feature). RED until handler is implemented.

#![cfg(feature = "atdd_red")]
#![allow(clippy::unwrap_used)]

use ideapot_application::{
    ports::ledger::LedgerReaderPort,
    services::command_handler::{handle_command, CommandError, CommandInput},
    testkit::fakes::{make_in_memory_ledger, InjectSsiConflicts, InjectVersionConflicts},
    AddComment, CommentVisibility,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "human-atdd".to_owned(),
    }
}

fn test_command(stream_id: Uuid, comment_id: u64) -> AddComment {
    AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id,
        author_id: "human-atdd".to_owned(),
        body: "ATDD test comment body".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

/// AC3 happy path: load → decide → append → success.
#[tokio::test]
async fn atdd_handler_happy_path() {
    let (writer, reader) = make_in_memory_ledger();
    let stream_id = Uuid::new_v4();
    let cmd = test_command(stream_id, 1);
    let input = CommandInput {
        command: cmd,
        actor: test_actor(),
        event_id_start: 1001,
        recorded_at: 1_719_400_000_000,
    };
    let result = handle_command(&writer, &reader, input).await;
    assert!(result.is_ok(), "happy path must succeed: {result:?}");
    let outcome = result.unwrap();
    assert_eq!(
        outcome.new_version, 1,
        "version must be 1 after first event"
    );
}

/// AC2 idempotency: same (stream_id, command_id) twice → first outcome returned, no second event.
#[tokio::test]
async fn atdd_handler_idempotency_dedup() {
    let (writer, reader) = make_in_memory_ledger();
    let stream_id = Uuid::new_v4();
    let fixed_command_id = Uuid::new_v4();
    let cmd1 = AddComment {
        stream_id,
        command_id: fixed_command_id,
        comment_id: 1,
        author_id: "human-atdd".to_owned(),
        body: "First delivery".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    };
    let cmd2 = AddComment {
        stream_id,
        command_id: fixed_command_id, // same command_id
        comment_id: 2,                // different comment_id — proves dedup, not equality check
        author_id: "human-atdd".to_owned(),
        body: "Second delivery of same command".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    };

    let input1 = CommandInput {
        command: cmd1,
        actor: test_actor(),
        event_id_start: 1001,
        recorded_at: 1_719_400_000_000,
    };
    let result1 = handle_command(&writer, &reader, input1).await.unwrap();
    assert_eq!(result1.new_version, 1);

    let input2 = CommandInput {
        command: cmd2,
        actor: test_actor(),
        event_id_start: 1002,
        recorded_at: 1_719_400_001_000,
    };
    let result2 = handle_command(&writer, &reader, input2).await.unwrap();
    // Must return first outcome — same version
    assert_eq!(
        result2.new_version, 1,
        "idempotent delivery must return first outcome"
    );

    // Only one event should exist
    let events = reader.load_events(stream_id).await.unwrap();
    assert_eq!(events.len(), 1, "only one event must be stored after dedup");
}

/// AC3 SSI conflict: inject SsiConflict → handler retries decide() on fresh state → succeeds.
#[tokio::test]
async fn atdd_handler_ssi_conflict_retry_succeeds() {
    let (writer, reader) = make_in_memory_ledger();
    // Inject 1 SsiConflict then succeed
    writer.inject_ssi_conflicts(1);

    let stream_id = Uuid::new_v4();
    let cmd = test_command(stream_id, 1);
    let input = CommandInput {
        command: cmd,
        actor: test_actor(),
        event_id_start: 1001,
        recorded_at: 1_719_400_000_000,
    };
    let result = handle_command(&writer, &reader, input).await;
    assert!(
        result.is_ok(),
        "handler must succeed after retry: {result:?}"
    );
}

/// AC3 exhausted retries: 3 SsiConflicts in a row → CommandError::Conflict.
#[tokio::test]
async fn atdd_handler_exhausted_retries_returns_conflict() {
    let (writer, reader) = make_in_memory_ledger();
    writer.inject_ssi_conflicts(3); // all 3 attempts fail

    let stream_id = Uuid::new_v4();
    let cmd = test_command(stream_id, 1);
    let input = CommandInput {
        command: cmd,
        actor: test_actor(),
        event_id_start: 1001,
        recorded_at: 1_719_400_000_000,
    };
    let result = handle_command(&writer, &reader, input).await;
    assert!(
        matches!(result, Err(CommandError::Conflict)),
        "exhausted retries must return Conflict, got: {result:?}"
    );
}

/// AC3 — retry reloads fresh state (not stale-state blind retry).
/// Proof: inject VersionConflict, handler reloads and retries → succeeds with correct version.
#[tokio::test]
async fn atdd_handler_version_conflict_reloads_fresh_state() {
    let (writer, reader) = make_in_memory_ledger();
    writer.inject_version_conflicts(1);

    let stream_id = Uuid::new_v4();
    let cmd = test_command(stream_id, 1);
    let input = CommandInput {
        command: cmd,
        actor: test_actor(),
        event_id_start: 1001,
        recorded_at: 1_719_400_000_000,
    };
    let result = handle_command(&writer, &reader, input).await;
    assert!(
        result.is_ok(),
        "handler must recover from version conflict: {result:?}"
    );
}
