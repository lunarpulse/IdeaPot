// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application command handler integration tests using in-memory fakes.
//!
//! No Postgres required — these run in `cargo test --workspace`.

#![allow(clippy::unwrap_used)]

use ideapot_application::{
    ports::ledger::LedgerReaderPort,
    services::command_handler::{handle_command, CommandError, CommandInput},
    testkit::{
        conformance::ledger::ledger_conformance_suite,
        fakes::{make_in_memory_ledger, InjectSsiConflicts, InjectVersionConflicts},
    },
    CommentVisibility,
};
use ideapot_domain::substrate::AddComment;
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "integration-tester".to_owned(),
    }
}

fn make_cmd(stream_id: Uuid, comment_id: u64) -> AddComment {
    AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id,
        author_id: "integration-tester".to_owned(),
        body: format!("integration test comment {comment_id}"),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

// ── D32 conformance suite against in-memory fakes ────────────────────────────

#[tokio::test]
async fn in_memory_conformance_suite() {
    let (writer, reader) = make_in_memory_ledger();
    ledger_conformance_suite(&writer, &reader).await;
}

// ── Command handler happy path ────────────────────────────────────────────────

#[tokio::test]
async fn handler_happy_path() {
    let (writer, reader) = make_in_memory_ledger();
    let stream_id = Uuid::new_v4();
    let cmd = make_cmd(stream_id, 1);

    let result = handle_command(
        &writer,
        &reader,
        CommandInput {
            command: cmd,
            actor: test_actor(),
            event_id: Uuid::from_u128(1001),
            recorded_at: 1_719_400_000_000,
        },
    )
    .await
    .unwrap();

    assert_eq!(result.new_version, 1);
    assert_eq!(result.sequence_numbers.len(), 1);
}

// ── Idempotency ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn handler_idempotency_same_command_twice() {
    let (writer, reader) = make_in_memory_ledger();
    let stream_id = Uuid::new_v4();
    let fixed_cmd_id = Uuid::new_v4();

    let cmd1 = AddComment {
        stream_id,
        command_id: fixed_cmd_id,
        comment_id: 1,
        author_id: "tester".to_owned(),
        body: "first delivery".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    };

    let input1 = CommandInput {
        command: cmd1,
        actor: test_actor(),
        event_id: Uuid::from_u128(1001),
        recorded_at: 1_719_400_000_000,
    };
    let r1 = handle_command(&writer, &reader, input1).await.unwrap();
    assert_eq!(r1.new_version, 1);

    // Second delivery: same command_id, different content (proves dedup, not equality).
    let cmd2 = AddComment {
        stream_id,
        command_id: fixed_cmd_id,
        comment_id: 999, // different, but must be ignored
        author_id: "tester".to_owned(),
        body: "second delivery of same command".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    };
    let input2 = CommandInput {
        command: cmd2,
        actor: test_actor(),
        event_id: Uuid::from_u128(1002),
        recorded_at: 1_719_400_001_000,
    };
    let r2 = handle_command(&writer, &reader, input2).await.unwrap();
    // First outcome returned — version stays at 1, not 2.
    assert_eq!(
        r2.new_version, 1,
        "idempotent delivery must return first outcome"
    );
    assert_eq!(
        r2.sequence_numbers, r1.sequence_numbers,
        "idempotent delivery must return first sequence numbers"
    );

    // Only one event stored.
    let events = reader.load_events(stream_id).await.unwrap();
    assert_eq!(events.len(), 1, "dedup: only one event must be stored");
}

// ── SSI conflict retry ────────────────────────────────────────────────────────

#[tokio::test]
async fn handler_retries_on_ssi_conflict() {
    let (writer, reader) = make_in_memory_ledger();
    writer.inject_ssi_conflicts(2); // 2 conflicts then succeed on 3rd attempt

    let stream_id = Uuid::new_v4();
    let result = handle_command(
        &writer,
        &reader,
        CommandInput {
            command: make_cmd(stream_id, 1),
            actor: test_actor(),
            event_id: Uuid::from_u128(1001),
            recorded_at: 1_719_400_000_000,
        },
    )
    .await;

    assert!(result.is_ok(), "must succeed after SSI retries: {result:?}");
}

#[tokio::test]
async fn handler_exhausted_retries_returns_conflict() {
    let (writer, reader) = make_in_memory_ledger();
    writer.inject_ssi_conflicts(3); // all 3 attempts exhausted

    let stream_id = Uuid::new_v4();
    let result = handle_command(
        &writer,
        &reader,
        CommandInput {
            command: make_cmd(stream_id, 1),
            actor: test_actor(),
            event_id: Uuid::from_u128(1001),
            recorded_at: 1_719_400_000_000,
        },
    )
    .await;

    assert!(
        matches!(result, Err(CommandError::Conflict)),
        "exhausted retries must return Conflict, got {result:?}"
    );
}

// ── Version conflict recovery ─────────────────────────────────────────────────

#[tokio::test]
async fn handler_retries_on_version_conflict() {
    let (writer, reader) = make_in_memory_ledger();
    writer.inject_version_conflicts(1); // one conflict then succeed

    let stream_id = Uuid::new_v4();
    let result = handle_command(
        &writer,
        &reader,
        CommandInput {
            command: make_cmd(stream_id, 1),
            actor: test_actor(),
            event_id: Uuid::from_u128(1001),
            recorded_at: 1_719_400_000_000,
        },
    )
    .await;

    assert!(
        result.is_ok(),
        "must recover from version conflict: {result:?}"
    );
}

// ── Domain rejection propagates ────────────────────────────────────────────────

#[tokio::test]
async fn handler_propagates_domain_error_for_empty_body() {
    let (writer, reader) = make_in_memory_ledger();
    let stream_id = Uuid::new_v4();
    let bad_cmd = AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id: 1,
        author_id: "tester".to_owned(),
        body: "".to_owned(), // empty body — domain rejects
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    };

    let result = handle_command(
        &writer,
        &reader,
        CommandInput {
            command: bad_cmd,
            actor: test_actor(),
            event_id: Uuid::from_u128(1001),
            recorded_at: 1_719_400_000_000,
        },
    )
    .await;

    assert!(
        matches!(result, Err(CommandError::Domain(_))),
        "empty body must yield CommandError::Domain, got {result:?}"
    );
}
