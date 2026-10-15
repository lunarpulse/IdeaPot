// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Determinism port traits — ClockPort, RngPort, IdPort (D3, D31).
//!
//! These three ports form the D3 determinism substrate: every source of
//! non-determinism that domain logic might touch (time, randomness, identity)
//! is injected at the composition root via these traits.
//!
//! **Why synchronous?** These ports stamp a value at the edge, once, before
//! `decide()` is called. They perform no I/O. Making them async would add
//! complexity for zero benefit and tempt callers to `.await` inside the pure core.
//!
//! **Port naming:** `NounPort` shorthand per CONVENTIONS.md (Pattern-6, line 454).
//! File is named `determinism.rs` (not `clock.rs`) because it groups all three
//! D3 traits, matching the gate name `PortClockRngIdDeterminism`.
//!
//! **References:**
//! - architecture.md D3, D16, D29, D30, D31, D36
//! - CONVENTIONS.md Pattern-6
//! - Story 1.3b scoping note: handler signature unchanged; ports proven via integration tests.

use ideapot_kernel::{hashchain::EventId, Uuid};

// ── ClockPort ─────────────────────────────────────────────────────────────────

/// Port providing wall-clock time and consensus-window expiry at the edge (D31).
///
/// Implementors use interior mutability (`Mutex` or atomics) because methods take
/// `&self` — the trait is `Send + Sync` so it can be shared via `Arc<dyn ClockPort>`
/// across the composition root.
///
/// ## Freeze semantics (D16, D36)
///
/// `freeze()` is a boolean toggle that ONLY suppresses `has_window_elapsed()`.
/// It does NOT override `now_millis()` — these are orthogonal concerns:
///
/// - `has_window_elapsed()` drives lazy-consensus window expiry. During a freeze
///   it must return `false` unconditionally (D16: "silence during a freeze is
///   never approval"). This prevents lazy-consensus from auto-approving while
///   the system is paused.
///
/// - `now_millis()` drives event timestamping and auto-resume detection (Story 8.2).
///   The session_director calls `now_millis()` to detect when the freeze period
///   expires. If `freeze()` overrode `now_millis()`, auto-resume would deadlock.
///
/// ## Consumers
///
/// This is the SINGLE source of freeze semantics, consumed by:
/// - Story 7.3: `ClockPort=0` (forced-zero voting window)
/// - Story 8.2: clock-freeze kill-switch
/// - Story 11.2: frozen-window control surface
pub trait ClockPort: Send + Sync {
    /// Returns the current time as Unix epoch milliseconds (UTC).
    ///
    /// Called by the composition root BEFORE `decide()`, never inside it.
    /// UNAFFECTED by freeze — always returns the real (or test-controlled) time.
    /// This is critical: the session_director (Story 8.2) needs `now_millis()`
    /// to detect when a freeze period expires for auto-resume. If `freeze()`
    /// overrode `now_millis()`, auto-resume would deadlock.
    fn now_millis(&self) -> i64;

    /// Returns UTC Unix epoch microseconds for new event envelopes.
    ///
    /// The default preserves existing adapters while new production adapters
    /// override it with a microsecond source.
    fn now_micros(&self) -> i64 {
        self.now_millis().saturating_mul(1_000)
    }

    /// Toggle the clock into frozen mode. While frozen:
    /// - `now_millis()` is UNAFFECTED (continues returning current time).
    /// - `is_frozen()` returns `true`.
    /// - `has_window_elapsed()` unconditionally returns `false` (D16).
    ///
    /// Freeze is a boolean flag, NOT a timestamp override.
    fn freeze(&self);

    /// Resume normal clock operation. `has_window_elapsed()` resumes
    /// evaluating based on `now_millis()`.
    fn unfreeze(&self);

    /// Whether the clock is currently frozen.
    fn is_frozen(&self) -> bool;

    /// Check whether a time window `[start_millis, start_millis + duration_ms)` has elapsed.
    ///
    /// **While frozen:** unconditionally returns `false` regardless of arguments
    /// (D16: silence during freeze is never approval). This prevents lazy-consensus
    /// from auto-approving during a pause (D36).
    ///
    /// **While unfrozen:** returns `now_millis() >= start_millis + duration_ms`.
    ///
    /// ## Scope
    ///
    /// This method is for **consensus-window checks only**. For general time-elapsed
    /// checks (HTTP timeouts, health probe intervals), call `now_millis()` directly
    /// and do your own arithmetic — `has_window_elapsed()` would silently suppress
    /// those timers during freeze, which is wrong for non-consensus timers.
    ///
    /// This is the SINGLE source of window-expiry logic for:
    /// - Lazy-consensus opportunity exhaustion (D9/E8)
    /// - Clock-freeze suppression (D36/E8)
    /// - Frozen-window control surface (E11)
    fn has_window_elapsed(&self, start_millis: i64, duration_ms: i64) -> bool;
}

// ── RngPort ───────────────────────────────────────────────────────────────────

/// Port for deterministic randomness injection at the edge (D31, D3).
///
/// Values produced by this port are recorded as event attributes BEFORE the fold,
/// so replay can reproduce the same random values without touching a real PRNG.
pub trait RngPort: Send + Sync {
    /// Generate a random `u64`. Used for redaction salts and any randomness
    /// the domain needs. The value is recorded as an event attribute.
    fn random_u64(&self) -> u64;

    /// Fill a byte slice with random bytes from the same deterministic stream.
    fn fill_bytes(&self, dest: &mut [u8]);
}

// ── IdPort ────────────────────────────────────────────────────────────────────

/// Port for edge-minted identifier generation (D31, D3).
///
/// IDs are minted at the edge (composition root) before `decide()`, then passed
/// in as `CommandInput` fields. The domain never generates IDs internally.
pub trait IdPort: Send + Sync {
    /// Generate the next event ID (monotonically increasing within a session).
    ///
    /// The returned value is used as `event_id_start` in `CommandInput`.
    /// For multi-event batches, the handler assigns `event_id_start + offset`
    /// to each event — callers must ensure sufficient headroom.
    fn next_event_id(&self) -> EventId;

    /// Generate a new UUID for command IDs, stream IDs, or other edge-minted identifiers.
    fn next_uuid(&self) -> Uuid;
}
