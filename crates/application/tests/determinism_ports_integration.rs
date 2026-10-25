// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Integration tests — determinism port composition + replay (Story 1.3b).
//!
//! Covers AC1 (port injection), AC2 (freeze semantics), AC3 (panic-adapter +
//! replay byte-identity). No feature gate — always-on in the green tree.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use ideapot_application::{
    ports::{
        determinism::{ClockPort, IdPort, RngPort},
        LedgerReaderPort, LedgerWriterPort,
    },
    services::command_handler::{handle_command, CommandInput},
    testkit::{
        determinism_fakes::{FakeClock, FakeId, FakeRng},
        fakes::make_in_memory_ledger,
        panic_adapters::{PanicClock, PanicId, PanicLedgerWriter, PanicRng},
    },
    AddComment, CommentVisibility, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

// ── Helpers ───────────────────────────────────────────────────────────────────

fn human_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "integration-test-human".to_owned(),
    }
}

fn add_comment_cmd(stream_id: Uuid, body: &str) -> AddComment {
    AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id: 1,
        author_id: "integration-test-human".to_owned(),
        body: body.to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

// ── AC1: Port injection into handler flow ─────────────────────────────────────

/// Ports inject time/id into command handler flow.
///
/// FakeClock and FakeId are called first (at the edge), their values are passed
/// to CommandInput, and the stored event must reflect exactly those values.
/// Proves ports are wired through, not bypassed by the handler.
#[tokio::test]
async fn it_ports_inject_values_into_event_header() {
    let clock = FakeClock::new(7_777_000_000_000); // distinctive time
    let id_port = FakeId::new(9999, 0);
    let (writer, reader) = make_in_memory_ledger();

    let stream_id = Uuid::new_v4();
    let event_id = id_port.next_event_id(); // = 9999
    let recorded_at = clock.now_millis(); // = 7_777_000_000_000

    let input = CommandInput {
        command: add_comment_cmd(stream_id, "port injection test"),
        actor: human_actor(),
        event_id,
        recorded_at,
    };
    handle_command(&writer, &reader, input)
        .await
        .expect("handler must succeed");

    let events = reader.load_events(stream_id).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].header.event_id, event_id,
        "event_id must equal IdPort-injected value"
    );
    assert_eq!(
        events[0].header.recorded_at, 7_777_000_000_000,
        "recorded_at must equal ClockPort-injected value"
    );
}

// ── AC1: RNG determinism ──────────────────────────────────────────────────────

/// Two `FakeRng` instances with the same seed produce identical sequences.
#[test]
fn it_fake_rng_same_seed_produces_identical_sequence() {
    let rng1 = FakeRng::new(0xC0FFEE_DEADBEEF);
    let rng2 = FakeRng::new(0xC0FFEE_DEADBEEF);
    for i in 0..32 {
        assert_eq!(
            rng1.random_u64(),
            rng2.random_u64(),
            "same-seed RNGs must produce identical values at step {i}"
        );
    }
}

/// Two `FakeRng` instances with different seeds produce different sequences.
#[test]
fn it_fake_rng_different_seeds_produce_different_sequences() {
    let rng1 = FakeRng::new(1);
    let rng2 = FakeRng::new(2);
    let seq1: Vec<u64> = (0..8).map(|_| rng1.random_u64()).collect();
    let seq2: Vec<u64> = (0..8).map(|_| rng2.random_u64()).collect();
    assert_ne!(
        seq1, seq2,
        "different seeds must produce different sequences"
    );
}

/// `fill_bytes` fills from the same xorshift stream — verifiable by reproducing
/// the same call sequence from two instances with identical seeds.
#[test]
fn it_fake_rng_fill_bytes_deterministic() {
    let rng1 = FakeRng::new(0xABCD_EF01_2345_6789);
    let rng2 = FakeRng::new(0xABCD_EF01_2345_6789);
    let mut buf1 = vec![0u8; 37]; // non-multiple-of-8 to test boundary
    let mut buf2 = vec![0u8; 37];
    rng1.fill_bytes(&mut buf1);
    rng2.fill_bytes(&mut buf2);
    assert_eq!(
        buf1, buf2,
        "fill_bytes must produce identical output from same seed"
    );
    // All bytes in output of a healthy xorshift must not all be zero.
    assert!(
        buf1.iter().any(|&b| b != 0),
        "xorshift output must not be all-zero"
    );
}

// ── AC2: Freeze semantics ─────────────────────────────────────────────────────

/// `freeze()` makes `has_window_elapsed` return false (D16).
#[test]
fn it_freeze_suppresses_has_window_elapsed() {
    let clock = FakeClock::new(10_000);
    // Unfrozen — window [8_000, 8_000 + 1_000) = [8_000, 9_000). now=10_000 >= 9_000.
    assert!(
        clock.has_window_elapsed(8_000, 1_000),
        "unfrozen: elapsed window must return true"
    );

    clock.freeze();
    assert!(
        !clock.has_window_elapsed(8_000, 1_000),
        "frozen: must return false (D16)"
    );
    assert!(clock.is_frozen(), "is_frozen must return true");

    clock.unfreeze();
    assert!(
        clock.has_window_elapsed(8_000, 1_000),
        "after unfreeze: elapsed window returns true"
    );
    assert!(
        !clock.is_frozen(),
        "is_frozen must return false after unfreeze"
    );
}

/// Frozen `now_millis` is UNAFFECTED by freeze (critical for Story 8.2 auto-resume).
#[test]
fn it_freeze_does_not_affect_now_millis() {
    let clock = FakeClock::new(1_000);
    clock.freeze();
    assert_eq!(clock.now_millis(), 1_000, "now_millis unaffected by freeze");
    clock.set_time(5_000);
    assert_eq!(
        clock.now_millis(),
        5_000,
        "now_millis tracks set_time even while frozen"
    );
    assert!(clock.is_frozen(), "still frozen after set_time");
}

/// Freeze edge cases: zero-duration window, re-freeze cycling, time advance while frozen.
#[test]
fn it_freeze_edge_cases() {
    let clock = FakeClock::new(100_000);
    clock.freeze();

    // (a) Zero-duration window while frozen: D16 overrides all.
    assert!(
        !clock.has_window_elapsed(0, 0),
        "frozen: zero-duration window must still return false (D16 overrides all)"
    );

    // (b) Re-freeze cycling.
    clock.unfreeze();
    assert!(
        clock.has_window_elapsed(0, 0),
        "unfrozen: zero-duration window returns true"
    );
    clock.freeze();
    assert!(
        !clock.has_window_elapsed(0, 0),
        "re-frozen: zero-duration window must return false again"
    );

    // (c) Multiple set_time calls while frozen: now_millis tracks each one.
    clock.set_time(200_000);
    assert_eq!(
        clock.now_millis(),
        200_000,
        "now_millis tracks set_time[1] while frozen"
    );
    clock.set_time(300_000);
    assert_eq!(
        clock.now_millis(),
        300_000,
        "now_millis tracks set_time[2] while frozen"
    );
    // But has_window_elapsed still returns false (frozen).
    assert!(
        !clock.has_window_elapsed(0, 1),
        "has_window_elapsed still false while frozen despite time advance"
    );
}

/// Overflowing window-end arithmetic must fail closed instead of wrapping elapsed.
#[test]
fn it_window_elapsed_overflow_fails_closed() {
    let clock = FakeClock::new(i64::MAX);
    assert!(
        !clock.has_window_elapsed(i64::MAX, 1),
        "overflowing start+duration must not report elapsed"
    );
}

// ── AC1: IdPort monotonicity ──────────────────────────────────────────────────

/// `FakeId::next_event_id()` returns strictly increasing values.
#[test]
fn it_fake_id_event_id_is_strictly_monotonic() {
    let id_port = FakeId::new(1_000, 0);
    let mut prev = id_port.next_event_id();
    for _ in 0..9 {
        let next = id_port.next_event_id();
        assert!(
            next > prev,
            "next_event_id must be strictly greater than previous: {next} > {prev}"
        );
        prev = next;
    }
}

/// `FakeId::next_uuid()` returns distinct values across calls.
#[test]
fn it_fake_id_next_uuid_is_distinct() {
    let id_port = FakeId::new(0, 0);
    let u1 = id_port.next_uuid();
    let u2 = id_port.next_uuid();
    assert_ne!(
        u1, u2,
        "consecutive next_uuid calls must return distinct UUIDs"
    );
}

// ── AC3: Panic-adapter positive control ──────────────────────────────────────

/// PanicClock panics on every method — proves the replay-path boundary (D29).
#[test]
fn it_panic_clock_panics_on_all_methods() {
    let clock = PanicClock;

    let r = std::panic::catch_unwind(|| clock.now_millis());
    assert!(r.is_err(), "PanicClock::now_millis must panic");

    let r = std::panic::catch_unwind(|| clock.freeze());
    assert!(r.is_err(), "PanicClock::freeze must panic");

    let r = std::panic::catch_unwind(|| clock.unfreeze());
    assert!(r.is_err(), "PanicClock::unfreeze must panic");

    let r = std::panic::catch_unwind(|| clock.is_frozen());
    assert!(r.is_err(), "PanicClock::is_frozen must panic");

    let r = std::panic::catch_unwind(|| clock.has_window_elapsed(0, 0));
    assert!(r.is_err(), "PanicClock::has_window_elapsed must panic");
}

/// PanicRng panics on all methods.
#[test]
fn it_panic_rng_panics_on_all_methods() {
    let rng = PanicRng;

    let r = std::panic::catch_unwind(|| rng.random_u64());
    assert!(r.is_err(), "PanicRng::random_u64 must panic");

    let mut buf = [0u8; 8];
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rng.fill_bytes(&mut buf)));
    assert!(r.is_err(), "PanicRng::fill_bytes must panic");
}

/// PanicId panics on all methods.
#[test]
fn it_panic_id_panics_on_all_methods() {
    let id_port = PanicId;

    let r = std::panic::catch_unwind(|| id_port.next_event_id());
    assert!(r.is_err(), "PanicId::next_event_id must panic");

    let r = std::panic::catch_unwind(|| id_port.next_uuid());
    assert!(r.is_err(), "PanicId::next_uuid must panic");
}

/// PanicLedgerWriter panics on append — no writes on the replay path.
#[test]
fn it_panic_ledger_writer_panics_on_append() {
    let writer = PanicLedgerWriter;
    let stream_id = Uuid::from_u128(0xAAAA_BBBB_CCCC_DDDD_EEEE_FFFF_0000_1111);
    let command_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(writer.append(stream_id, command_id, 0, vec![]))
    }));
    assert!(r.is_err(), "PanicLedgerWriter::append must panic");
}

/// PanicLedgerWriter panics on lookup_idempotent.
#[test]
fn it_panic_ledger_writer_panics_on_lookup_idempotent() {
    let writer = PanicLedgerWriter;
    let stream_id = Uuid::from_u128(0xAAAA_BBBB_CCCC_DDDD_EEEE_FFFF_0000_1111);
    let command_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(writer.lookup_idempotent(stream_id, command_id))
    }));
    assert!(
        r.is_err(),
        "PanicLedgerWriter::lookup_idempotent must panic"
    );
}

// ── AC3: Replay byte-identity ─────────────────────────────────────────────────

/// Multi-command replay is byte-identical when using deterministic fakes (AC3).
///
/// Same port-stamped sequence `(recorded_at, event_id_start)` → same
/// `RecordedDomainEvent` sequence on every run. Proves the handler is downstream
/// of the ports, not generating its own time/id values internally.
#[tokio::test]
async fn it_deterministic_fakes_replay_byte_identical() {
    async fn run_sequence(
        recorded_at_values: &[i64],
        event_id_values: &[ideapot_kernel::hashchain::EventId],
    ) -> Vec<RecordedDomainEvent> {
        assert_eq!(recorded_at_values.len(), event_id_values.len());
        let (writer, reader) = make_in_memory_ledger();
        let stream_id = Uuid::from_u128(0xB1B2_B3B4_0000_0000_0000_0000_0000_0001);

        for (idx, (&recorded_at, &event_id)) in recorded_at_values
            .iter()
            .zip(event_id_values.iter())
            .enumerate()
        {
            let cmd = AddComment {
                stream_id,
                command_id: Uuid::from_u128(
                    0xB1B2_B3B4_0000_0000_0000_0000_0000_0100 + idx as u128,
                ),
                comment_id: 7 + idx as u64,
                author_id: "replay-human".to_owned(),
                body: format!("replay byte-identity test body {idx}"),
                reputation_score: Decimal::new(50 + idx as i64, 0),
                parent_id: None,
                visibility: CommentVisibility::Public,
            };
            let input = CommandInput {
                command: cmd,
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "replay-human".to_owned(),
                },
                event_id,
                recorded_at,
            };
            handle_command(&writer, &reader, input)
                .await
                .expect("command must succeed on replay");
        }

        reader
            .load_events(stream_id)
            .await
            .expect("read must succeed")
    }

    // Simulate the edge calling ports once per command before passing values to the handler.
    let clock = FakeClock::new(1_719_400_000_000);
    let id_port = FakeId::new(42, 0);
    let mut recorded_at_values = Vec::new();
    let mut event_id_values = Vec::new();
    for idx in 0..3 {
        clock.set_time(1_719_400_000_000 + idx * 1_000);
        recorded_at_values.push(clock.now_millis());
        event_id_values.push(id_port.next_event_id());
    }

    // Run 1: original command sequence.
    let run1 = run_sequence(&recorded_at_values, &event_id_values).await;
    // Run 2: replay — same command sequence and port-stamped values, fresh storage.
    let run2 = run_sequence(&recorded_at_values, &event_id_values).await;

    assert_eq!(run1.len(), 3, "fixture must be a non-toy command sequence");
    assert_eq!(
        run1.len(),
        run2.len(),
        "replay must produce same event count"
    );
    for (i, (e1, e2)) in run1.iter().zip(run2.iter()).enumerate() {
        assert_eq!(e1, e2, "replay[{i}]: recorded event must be byte-identical");
    }
}

/// FakeClock, FakeRng, FakeId are Send + Sync (sharable via Arc across threads).
///
/// This is a compile-time check — if the trait bounds were missing, this test
/// would fail with a type error. We verify by constructing an Arc.
#[test]
fn it_port_fakes_are_send_sync() {
    fn assert_send_sync<T: Send + Sync>(_: &T) {}
    let clock = FakeClock::new(0);
    let rng = FakeRng::new(1);
    let id_port = FakeId::new(0, 0);
    assert_send_sync(&clock);
    assert_send_sync(&rng);
    assert_send_sync(&id_port);

    // Also verify they work behind Arc (composition-root usage pattern).
    let _: Arc<dyn ideapot_application::ports::determinism::ClockPort> =
        Arc::new(FakeClock::new(0));
    let _: Arc<dyn ideapot_application::ports::determinism::RngPort> = Arc::new(FakeRng::new(1));
    let _: Arc<dyn ideapot_application::ports::determinism::IdPort> = Arc::new(FakeId::new(0, 0));
}
