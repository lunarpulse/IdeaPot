// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD P0 red-phase scaffold — determinism ports (Story 1.3b).
//!
//! Covers: port injection into handler flow, freeze invariants (D16/D36),
//! replay byte-identity (AC3), and panic-adapter enforcement (NFR-4/D29).
//!
//! Default-OFF (behind `atdd_red` feature). RED until determinism ports are
//! implemented. Enable with `--features atdd_red` to run the acceptance suite.

#![cfg(feature = "atdd_red")]
#![allow(clippy::unwrap_used)]

use ideapot_application::{
    ports::{
        determinism::{ClockPort, IdPort, RngPort},
        LedgerReaderPort, LedgerWriterPort,
    },
    services::command_handler::{handle_command, CommandInput},
    testkit::{
        determinism_fakes::{FakeClock, FakeId, FakeRng},
        fakes::make_in_memory_ledger,
        panic_adapters::{PanicClock, PanicLedgerWriter},
    },
    AddComment, CommentVisibility,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "atdd-human".to_owned(),
    }
}

fn test_command(stream_id: Uuid) -> AddComment {
    AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id: 1,
        author_id: "atdd-human".to_owned(),
        body: "ATDD P0 determinism port scaffold".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

// ─── AC1: Port injection flows into EventHeader ───────────────────────────────

/// AC1 GREEN: clock-injected `recorded_at` appears verbatim in the stored EventHeader.
///
/// Pattern: call `ClockPort::now_millis()` at the edge (before `decide()`), pass
/// the value as `CommandInput::recorded_at`, verify the stored header equals it.
/// If the handler used `SystemTime::now()` internally, the test would be flaky.
/// If it hardcoded a value, it would disagree with a distinct `FakeClock` value.
#[tokio::test]
async fn atdd_port_injection_clock_recorded_at_in_event_header() {
    let clock = FakeClock::new(9_000_000_000_000); // distinctive millis
    let id_port = FakeId::new(100, 0);
    let (writer, reader) = make_in_memory_ledger();

    let stream_id = Uuid::new_v4();
    let event_id_start = id_port.next_event_id();
    let recorded_at = clock.now_millis();

    let cmd = test_command(stream_id);
    let input = CommandInput {
        command: cmd,
        actor: test_actor(),
        event_id_start,
        recorded_at,
    };
    let result = handle_command(&writer, &reader, input).await;
    assert!(
        result.is_ok(),
        "port-injected command must succeed: {result:?}"
    );

    let events = reader.load_events(stream_id).await.unwrap();
    assert_eq!(events.len(), 1, "exactly one event must be stored");
    let header = &events[0].header;
    assert_eq!(
        header.recorded_at, 9_000_000_000_000,
        "EventHeader.recorded_at must equal the clock-injected value, not a system timestamp"
    );
    assert_eq!(
        header.event_id, 100,
        "EventHeader.event_id must equal the id-port-injected value"
    );
}

// ─── AC2: Freeze invariants ───────────────────────────────────────────────────

/// AC2 GREEN: `has_window_elapsed` returns `false` while clock is frozen (D16).
///
/// D16 invariant: "silence during a freeze is never approval." A frozen clock
/// must NEVER allow a consensus window to appear elapsed, regardless of arguments.
#[test]
fn atdd_freeze_suppresses_window_elapsed() {
    let clock = FakeClock::new(10_000); // T = 10_000 ms
                                        // Unfrozen: window [9_000, 9_000+500) has elapsed (10_000 >= 9_500).
    assert!(
        clock.has_window_elapsed(9_000, 500),
        "unfrozen clock: elapsed window must return true"
    );
    clock.freeze();
    assert!(
        !clock.has_window_elapsed(9_000, 500),
        "frozen clock: has_window_elapsed must return false (D16 — silence during freeze is never approval)"
    );
    clock.unfreeze();
    assert!(
        clock.has_window_elapsed(9_000, 500),
        "after unfreeze: elapsed window must return true again"
    );
}

/// AC2 GREEN: `freeze()` does NOT affect `now_millis()` — they are orthogonal.
///
/// Story 8.2's auto-resume detector calls `now_millis()` to determine when the
/// freeze period expires. If `freeze()` overrode `now_millis()`, auto-resume
/// would deadlock. Freeze only suppresses consensus-window checks (D16/D36).
#[test]
fn atdd_freeze_does_not_affect_now_millis() {
    let clock = FakeClock::new(1_000);
    clock.freeze();
    assert_eq!(
        clock.now_millis(),
        1_000,
        "now_millis must be unaffected by freeze"
    );
    clock.set_time(5_000);
    assert_eq!(
        clock.now_millis(),
        5_000,
        "now_millis tracks set_time even while frozen"
    );
}

// ─── AC1: RNG determinism ─────────────────────────────────────────────────────

/// AC1 GREEN: two `FakeRng` instances with the same seed produce identical sequences.
///
/// This is the core contract for replay: the same seed → the same byte stream,
/// every time. A counter-based PRNG would produce degenerate fill_bytes patterns;
/// xorshift64 ensures non-trivial, reproducible bit patterns.
#[test]
fn atdd_fake_rng_deterministic_same_seed() {
    let rng1 = FakeRng::new(0xDEAD_BEEF_CAFE_BABE);
    let rng2 = FakeRng::new(0xDEAD_BEEF_CAFE_BABE);
    for _ in 0..20 {
        assert_eq!(
            rng1.random_u64(),
            rng2.random_u64(),
            "same-seed RNGs must produce identical sequences"
        );
    }
}

// ─── AC3: Panic-adapter positive control ──────────────────────────────────────

/// AC3 GREEN: `PanicClock::now_millis()` panics — replay-path enforcement (D29/NFR-4).
///
/// A panic is stronger than returning an error: it cannot be silently swallowed
/// in normal code flow. `catch_unwind` is the test-only mechanism to prove it.
#[test]
fn atdd_panic_clock_panics_on_now_millis() {
    let clock = PanicClock;
    let result = std::panic::catch_unwind(|| clock.now_millis());
    assert!(
        result.is_err(),
        "PanicClock::now_millis() must panic (replay-path violation, D29)"
    );
}

/// AC3 GREEN: `PanicLedgerWriter::append()` panics — no writes on the replay path.
///
/// The replay path reads events from the ledger (legitimately) but must NEVER
/// write. A write on replay is a corruption vector. `PanicLedgerWriter` enforces
/// this dynamically at the boundary (D29).
#[test]
fn atdd_panic_ledger_writer_panics_on_append() {
    let writer = PanicLedgerWriter;
    let stream_id = Uuid::from_u128(0xAAAA_BBBB_CCCC_DDDD_EEEE_FFFF_0000_1111);
    let command_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(writer.append(stream_id, command_id, 0, vec![]))
    }));
    assert!(
        result.is_err(),
        "PanicLedgerWriter::append() must panic (no writes on replay path, D29)"
    );
}

// ─── AC3: Replay byte-identity ────────────────────────────────────────────────

/// AC3 GREEN: deterministic fakes produce byte-identical events when replayed.
///
/// The same seed + same command → same `EventHeader` (including `payload`).
/// This proves the system is deterministic: `recorded_at` and `event_id` from
/// ports, not from `SystemTime::now()` or `Uuid::new_v4()`.
#[tokio::test]
async fn atdd_deterministic_fakes_produce_byte_identical_replay() {
    async fn run_with_fakes(
        recorded_at: i64,
        event_id_start: u64,
    ) -> Vec<ideapot_application::RecordedDomainEvent> {
        let (writer, reader) = make_in_memory_ledger();
        let stream_id = Uuid::from_u128(0x1234_5678_0000_0000_0000_0000_0000_0001);
        let cmd = AddComment {
            stream_id,
            command_id: Uuid::from_u128(0x1234_5678_0000_0000_0000_0000_0000_0002),
            comment_id: 42,
            author_id: "replay-test-author".to_owned(),
            body: "deterministic replay test".to_owned(),
            reputation_score: Decimal::new(100, 0),
            parent_id: None,
            visibility: CommentVisibility::Public,
        };
        let input = CommandInput {
            command: cmd,
            actor: Actor {
                kind: ActorKind::Human,
                id: "replay-human".to_owned(),
            },
            event_id_start,
            recorded_at,
        };
        handle_command(&writer, &reader, input)
            .await
            .expect("command must succeed");
        reader
            .load_events(stream_id)
            .await
            .expect("read must succeed")
    }

    let clock = FakeClock::new(1_719_400_000_000);
    let id_port = FakeId::new(500, 0);
    let recorded_at = clock.now_millis();
    let event_id_start = id_port.next_event_id();

    let run1 = run_with_fakes(recorded_at, event_id_start).await;
    let run2 = run_with_fakes(recorded_at, event_id_start).await;

    assert_eq!(
        run1.len(),
        run2.len(),
        "replay must produce same number of events"
    );
    for (e1, e2) in run1.iter().zip(run2.iter()) {
        assert_eq!(
            e1.header.recorded_at, e2.header.recorded_at,
            "replay: recorded_at must be byte-identical"
        );
        assert_eq!(
            e1.header.event_id, e2.header.event_id,
            "replay: event_id must be byte-identical"
        );
        assert_eq!(
            e1.header.payload, e2.header.payload,
            "replay: payload (CanonicalBytes) must be byte-identical"
        );
    }
}
