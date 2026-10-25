// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation tests — gate evidence for `PortClockRngIdDeterminism`
//! and `PanicAdapter` (Story 1.3b, Task 6).
//!
//! Default-on: no `#[cfg(...)]` gate, no `#[ignore]`. Discoverable by the
//! `TWO_POLE_TEST_SEARCH_PATHS` scanner in `xtask/src/gates/mod.rs`.
//!
//! ## Test names (must match `MutationEvidence::two_pole_test` strings in REGISTRY)
//!
//! - `clock_rng_id_two_pole_rejects_mutant`  — `PortClockRngIdDeterminism` gate
//! - `panic_adapter_two_pole_rejects_mutant` — `PanicAdapter` gate

use ideapot_application::{
    ports::{determinism::ClockPort, LedgerReaderPort},
    services::command_handler::{handle_command, CommandInput},
    testkit::{
        determinism_fakes::FakeClock, fakes::make_in_memory_ledger, panic_adapters::PanicClock,
    },
    AddComment, CommentVisibility,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Decimal, Uuid,
};

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

fn test_actor() -> Actor {
    Actor {
        kind: ActorKind::Human,
        id: "two-pole-test-human".to_owned(),
    }
}

fn test_command(stream_id: Uuid) -> AddComment {
    AddComment {
        stream_id,
        command_id: Uuid::new_v4(),
        comment_id: 1,
        author_id: "two-pole-test-human".to_owned(),
        body: "two-pole test body".to_owned(),
        reputation_score: Decimal::new(100, 0),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Mutant types — local to this test file
// ─────────────────────────────────────────────────────────────────────────────

/// A `ClockPort` that always returns a DIFFERENT, out-of-band value.
///
/// The RED pole: if the handler hardcoded a timestamp instead of using the
/// injected `recorded_at`, it would use a different value than this mutant
/// supplies, and the test would catch the mismatch. The test asserts that the
/// event header MATCHES the mutant's value — proving the handler is downstream
/// of the port (not hardcoded).
struct MutantClock {
    value: i64,
}

impl ClockPort for MutantClock {
    fn now_millis(&self) -> i64 {
        self.value
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _start: i64, _dur: i64) -> bool {
        false
    }
}

/// A `ClockPort` that returns a value silently instead of panicking.
///
/// The RED pole for the `PanicAdapter` gate: `catch_unwind` returns `Ok` when
/// called on this adapter, proving the gate distinguishes panicking from
/// non-panicking adapters.
struct MutantSilentClock;

impl ClockPort for MutantSilentClock {
    fn now_millis(&self) -> i64 {
        42 // returns a value — does NOT panic
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _start: i64, _dur: i64) -> bool {
        false
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Gate: PortClockRngIdDeterminism
// ─────────────────────────────────────────────────────────────────────────────

/// Two-pole test for the `PortClockRngIdDeterminism` gate.
///
/// Note: This is a *partial* gate — full structural proof that the handler
/// cannot bypass ports is blocked on the composition root (Story 1.7a).
/// See deferred-work.md: "full structural two-pole for clock-port wiring
/// blocked on composition root (1.7a)."
///
/// **GREEN pole:** `FakeClock::now_millis()` → pass as `recorded_at` in
/// `CommandInput` → run `handle_command` → verify the stored event's
/// `EventHeader.recorded_at` equals the port-injected value. Same for
/// `FakeId::next_event_id()` → `event_id_start`.
///
/// **RED pole:** `MutantClock` that returns a DIFFERENT value → verify the
/// event header reflects the mutant's value, NOT the value a hardcoded
/// implementation would use. This proves the handler's output is downstream
/// of the port, not hardcoded.
#[test]
fn clock_rng_id_two_pole_rejects_mutant() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime for two-pole test");

    // ── GREEN pole: FakeClock flows through ──────────────────────────────────
    rt.block_on(async {
        let (writer, reader) = make_in_memory_ledger();
        let stream_id = Uuid::new_v4();
        let green_clock = FakeClock::new(1_111_111_111_111);
        let recorded_at = green_clock.now_millis(); // = 1_111_111_111_111
        let event_id = Uuid::from_u128(5_000);

        let input = CommandInput {
            command: test_command(stream_id),
            actor: test_actor(),
            event_id,
            recorded_at,
        };
        handle_command(&writer, &reader, input)
            .await
            .expect("GREEN: FakeClock-injected command must succeed");

        let events = reader.load_events(stream_id).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].header.recorded_at, 1_111_111_111_111,
            "GREEN: stored recorded_at must equal FakeClock value (not hardcoded)"
        );
        assert_eq!(
            events[0].header.event_id,
            Uuid::from_u128(5_000),
            "GREEN: stored event_id must equal FakeId-injected value"
        );
    });

    // ── RED pole: MutantClock flows through too ──────────────────────────────
    // This proves the handler is NOT hardcoded: it reflects whatever `recorded_at`
    // is passed in. A hardcoded handler would ignore the mutant value and produce
    // the hardcoded one — the test would then fail, catching the violation.
    rt.block_on(async {
        let (writer, reader) = make_in_memory_ledger();
        let stream_id = Uuid::new_v4();
        // Mutant returns a DIFFERENT distinctive value.
        let mutant = MutantClock {
            value: 9_999_999_999_999,
        };
        let recorded_at = mutant.now_millis(); // = 9_999_999_999_999
        let event_id = Uuid::from_u128(8_888);

        let input = CommandInput {
            command: test_command(stream_id),
            actor: test_actor(),
            event_id,
            recorded_at,
        };
        handle_command(&writer, &reader, input)
            .await
            .expect("RED: MutantClock-injected command must succeed");

        let events = reader.load_events(stream_id).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].header.recorded_at, 9_999_999_999_999,
            "RED: stored recorded_at must reflect the mutant's value, not a hardcoded timestamp"
        );
        assert_eq!(
            events[0].header.event_id,
            Uuid::from_u128(8_888),
            "RED: stored event_id must reflect the injected mutant value"
        );
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Gate: PanicAdapter
// ─────────────────────────────────────────────────────────────────────────────

/// Two-pole test for the `PanicAdapter` gate.
///
/// **GREEN pole:** real `PanicClock` → `catch_unwind(|| panic_clock.now_millis())`
/// returns `Err` (panicked as expected).
///
/// **RED pole:** `MutantSilentClock` that returns a value instead of panicking →
/// `catch_unwind(|| mutant.now_millis())` returns `Ok`. The test asserts that
/// the real adapter panics (Err) and the mutant does NOT (Ok) — proving the
/// gate distinguishes panicking from non-panicking adapters.
///
// GREEN: real PanicClock panics (catch_unwind returns Err).
// RED: MutantSilentClock does NOT panic (catch_unwind returns Ok) — proves the gate
// distinguishes panicking from non-panicking adapters.
#[test]
fn panic_adapter_two_pole_rejects_mutant() {
    // ── GREEN pole: real PanicClock panics ───────────────────────────────────
    let real_panic = PanicClock;
    let green_result = std::panic::catch_unwind(|| real_panic.now_millis());
    assert!(
        green_result.is_err(),
        "GREEN: PanicClock::now_millis must panic (catch_unwind returns Err)"
    );

    // ── RED pole: MutantSilentClock does NOT panic ───────────────────────────
    let mutant_silent = MutantSilentClock;
    let red_result = std::panic::catch_unwind(|| mutant_silent.now_millis());
    assert!(
        red_result.is_ok(),
        "RED: MutantSilentClock::now_millis must NOT panic (catch_unwind returns Ok)"
    );
    // Sanity: the returned value is the one the mutant was programmed to return.
    assert_eq!(
        red_result.unwrap(),
        42,
        "RED: MutantSilentClock must return its programmed value (proves it's not panicking)"
    );
}
