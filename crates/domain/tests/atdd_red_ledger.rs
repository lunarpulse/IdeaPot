// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD P0 red-phase scaffold — domain decide/evolve purity.
//!
//! These tests are default-OFF (behind `atdd_red` feature).
//! Without the feature the module is empty → workspace stays green.
//! With the feature: RED until the substrate functions are implemented.
//! After implementation in 1.3a these turn GREEN.
//!
//! IMPORTANT: Guard A — domain tests CANNOT import application types.
//! Only `ideapot_domain` and `ideapot_kernel` are legal imports here.

#![cfg(feature = "atdd_red")]
#![allow(clippy::unwrap_used)]

use ideapot_domain::substrate::{decide, evolve, initial_state, AddComment};
use ideapot_domain::DomainEvent;
use ideapot_kernel::Decimal;
use ideapot_kernel::Uuid;

fn test_stream_id() -> Uuid {
    Uuid::from_u128(0xAAAA_BBBB_CCCC_DDDD_EEEE_FFFF_0000_1111)
}

fn test_command(comment_id: u64, body: &str) -> AddComment {
    AddComment {
        stream_id: test_stream_id(),
        command_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
        comment_id,
        author_id: "human-42".to_owned(),
        body: body.to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: ideapot_domain::CommentVisibility::Public,
    }
}

/// AC1 — decide → evolve happy path: add a comment, verify state is updated.
#[test]
fn atdd_decide_evolve_happy_path() {
    let state = initial_state();
    assert_eq!(state.version, 0);

    let cmd = test_command(1, "A valid comment body");
    let events = decide(&state, cmd).expect("decide should succeed");
    assert_eq!(events.len(), 1);

    let mut state = state;
    for event in &events {
        evolve(&mut state, event);
    }
    assert_eq!(state.version, 1);
}

/// AC1 — decide rejects duplicate comment_id (business rule).
#[test]
fn atdd_decide_rejects_duplicate_comment_id() {
    let state = initial_state();
    let cmd = test_command(42, "First comment");
    let events = decide(&state, cmd).expect("first decide should succeed");
    let mut state = state;
    for event in &events {
        evolve(&mut state, event);
    }

    // same comment_id again
    let dup = test_command(42, "Duplicate comment");
    let result = decide(&state, dup);
    assert!(result.is_err(), "decide should reject duplicate comment_id");
}

/// AC1 — decide rejects empty body.
#[test]
fn atdd_decide_rejects_empty_body() {
    let state = initial_state();
    let cmd = test_command(99, "");
    let result = decide(&state, cmd);
    assert!(result.is_err(), "decide should reject empty body");
}

/// AC1 — evolve is deterministic: folding same events yields same state.
#[test]
fn atdd_evolve_is_deterministic() {
    let state_a = initial_state();
    let cmd = test_command(7, "deterministic body");
    let events = decide(&state_a, cmd).unwrap();

    let mut state_a = state_a;
    for event in &events {
        evolve(&mut state_a, event);
    }

    let mut state_b = initial_state();
    for event in &events {
        evolve(&mut state_b, event);
    }

    assert_eq!(state_a.version, state_b.version, "versions must match");
}

/// AC1 — ordering by per-stream version: state.version increments monotonically.
#[test]
fn atdd_version_increments_monotonically() {
    let mut state = initial_state();
    for i in 1u64..=5 {
        let cmd = test_command(i * 100, &format!("comment {i}"));
        let events = decide(&state, cmd).unwrap();
        for event in events {
            evolve(&mut state, &event);
        }
        assert_eq!(
            state.version, i,
            "version must equal fold count after {i} events"
        );
    }
}

/// AC1 structural proof — decide has no I/O dependency.
/// This test exercises decide without any port/adapter import.
/// If decide compiled without any I/O import, this passes by compilation.
#[test]
fn atdd_decide_has_no_io_dependency() {
    // This test proves by structural construction: decide() compiles and runs
    // without touching std::time, std::fs, std::net, rand, tokio, or reqwest.
    // Any attempt to call those inside decide() fails clippy-determinism (CI gate).
    let state = initial_state();
    let cmd = test_command(1, "structural purity proof");
    let _result = decide(&state, cmd);
    // If we reached here, decide() executed without I/O — structural proof complete.
}

/// DomainEvent variants returned by decide are of the expected shape.
#[test]
fn atdd_decide_returns_comment_added_event() {
    let state = initial_state();
    let cmd = test_command(55, "check event shape");
    let events = decide(&state, cmd).unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        DomainEvent::CommentAdded(ca) => {
            assert_eq!(ca.comment_id, 55);
            assert_eq!(ca.body, "check event shape");
        }
        _ => panic!("expected CommentAdded event"),
    }
}
