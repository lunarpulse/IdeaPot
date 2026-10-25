// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Test-kit fakes for ClockPort, RngPort, and IdPort (Story 1.3b).
//!
//! These fakes are deterministic and test-controllable. They never call real
//! system APIs (`SystemTime::now()`, `Uuid::new_v4()`). A future composition-root
//! story (1.7a) will provide real-time and real-UUID adapters; this story's scope
//! is proving the port seams compose correctly.
//!
//! ## FakeClock
//!
//! Uses a single `parking_lot::Mutex<ClockState>` (not two separate atomics) to
//! guarantee atomic reads of `frozen` + `current_millis` inside `has_window_elapsed`.
//! Two separate atomics can tear: the lock serializes the critical section.
//!
//! ## FakeRng
//!
//! Uses xorshift64 (a 4-operation LFSR, non-zero seed required). Rationale:
//! a plain counter produces degenerate byte patterns in `fill_bytes` that could
//! mask edge cases. Xorshift gives deterministic, seed-reproducible, non-trivial
//! bit patterns with zero external dependencies.
//!
//! ## FakeId
//!
//! Monotonic atomics: event IDs increment by 1 per call; UUIDs are derived from
//! a counter. No randomness — the output is deterministic given the same starting seed.

use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

use ideapot_kernel::{hashchain::EventId, Uuid};

use crate::ports::determinism::{ClockPort, IdPort, RngPort};

// ── FakeClock ─────────────────────────────────────────────────────────────────

struct ClockState {
    current_millis: i64,
    frozen: bool,
}

/// Deterministic fake `ClockPort` for tests.
///
/// `set_time()` is a test-only method (not on the trait) for advancing the clock.
/// `freeze()` / `unfreeze()` follow the D16 contract exactly.
pub struct FakeClock {
    state: Mutex<ClockState>,
}

impl FakeClock {
    /// Construct a `FakeClock` starting at `initial_millis` (Unix epoch milliseconds).
    pub fn new(initial_millis: i64) -> Self {
        Self {
            state: Mutex::new(ClockState {
                current_millis: initial_millis,
                frozen: false,
            }),
        }
    }

    /// Advance the clock to `millis`. Test-only; NOT on the `ClockPort` trait.
    ///
    /// This works regardless of freeze state: freeze only suppresses window expiry,
    /// not time advancement. `now_millis()` will return the new value even while frozen.
    pub fn set_time(&self, millis: i64) {
        self.state.lock().current_millis = millis;
    }
}

impl ClockPort for FakeClock {
    fn now_millis(&self) -> i64 {
        // UNAFFECTED by freeze — always returns the current time.
        self.state.lock().current_millis
    }

    fn freeze(&self) {
        self.state.lock().frozen = true;
    }

    fn unfreeze(&self) {
        self.state.lock().frozen = false;
    }

    fn is_frozen(&self) -> bool {
        self.state.lock().frozen
    }

    fn has_window_elapsed(&self, start_millis: i64, duration_ms: i64) -> bool {
        let state = self.state.lock();
        if state.frozen {
            // D16: silence during a freeze is NEVER approval.
            // This holds for all inputs, including zero-duration windows.
            return false;
        }
        start_millis
            .checked_add(duration_ms)
            .is_some_and(|end| state.current_millis >= end)
    }
}

// ── FakeRng ───────────────────────────────────────────────────────────────────

/// xorshift64 step — the minimal LFSR that satisfies "non-trivial, reproducible,
/// no external deps". Seed must be non-zero (invariant: state is always non-zero
/// after construction because xorshift64 never produces 0 from a non-zero seed).
#[inline]
fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// Deterministic fake `RngPort` for tests.
///
/// Seeded xorshift64: same seed → same sequence, every time.
/// Thread-safe via `parking_lot::Mutex`.
pub struct FakeRng {
    state: Mutex<u64>,
}

impl FakeRng {
    /// Construct a `FakeRng` with the given seed. Seed must be non-zero
    /// (xorshift64 requires a non-zero initial state).
    ///
    /// # Panics
    ///
    /// Panics if `seed == 0`.
    pub fn new(seed: u64) -> Self {
        assert!(seed != 0, "FakeRng: xorshift64 seed must be non-zero");
        Self {
            state: Mutex::new(seed),
        }
    }
}

impl RngPort for FakeRng {
    fn random_u64(&self) -> u64 {
        xorshift64(&mut self.state.lock())
    }

    fn fill_bytes(&self, dest: &mut [u8]) {
        let mut lock = self.state.lock();
        let mut i = 0;
        while i < dest.len() {
            let val = xorshift64(&mut lock);
            let bytes = val.to_le_bytes();
            let n = (dest.len() - i).min(8);
            dest[i..i + n].copy_from_slice(&bytes[..n]);
            i += n;
        }
    }
}

// ── FakeId ────────────────────────────────────────────────────────────────────

/// Deterministic fake `IdPort` for tests.
///
/// `next_event_id()` returns deterministic v7-shaped UUIDs: a fixed 48-bit
/// millisecond timestamp with a big-endian counter in the remaining 74 bits,
/// so lexicographic order follows counter order (strict monotonicity) and the
/// same start/seed always yields the same sequence. Production uses
/// `Uuid::now_v7()`; only uniqueness is required there.
/// `next_uuid()` returns UUIDs derived from a separate counter (starting from
/// `uuid_seed`), for example `Uuid::from_u128(counter)`.
pub struct FakeId {
    next_event: AtomicU64,
    uuid_counter: AtomicU64,
}

impl FakeId {
    /// Construct a `FakeId` with the given starting values.
    ///
    /// - `event_id_start`: the legacy counter value embedded in the first
    ///   `next_event_id()` UUID (the counter increments by 1 per call).
    /// - `uuid_seed`: the first counter value used for `next_uuid()`.
    pub fn new(event_id_start: u64, uuid_seed: u64) -> Self {
        Self {
            next_event: AtomicU64::new(event_id_start),
            uuid_counter: AtomicU64::new(uuid_seed),
        }
    }
}

/// Fixed 48-bit timestamp plus v7 version/variant bits for fake event ids.
const FAKE_EVENT_ID_BASE: u128 = 0x018f_1cd1_5f65_7000_8000_0000_0000_0000;

fn fake_event_uuid(counter: u64) -> Uuid {
    Uuid::from_u128(FAKE_EVENT_ID_BASE | u128::from(counter))
}

impl IdPort for FakeId {
    fn next_event_id(&self) -> EventId {
        // fetch_add returns the OLD value then increments, giving start, start+1, ...
        fake_event_uuid(self.next_event.fetch_add(1, Ordering::SeqCst))
    }

    fn next_uuid(&self) -> Uuid {
        let counter = self.uuid_counter.fetch_add(1, Ordering::SeqCst);
        Uuid::from_u128(counter as u128)
    }
}
