// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Panic-adapters — dynamic replay-path enforcement (D29, NFR-4).
//!
//! Every port that the replay path must NOT touch gets a panic-adapter:
//!
//! - `PanicClock` — impl `ClockPort`
//! - `PanicRng`   — impl `RngPort`
//! - `PanicId`    — impl `IdPort`
//! - `PanicLedgerWriter` — impl `LedgerWriterPort` (writes corrupt replay)
//! - `PanicAnchoring` — impl `AnchoringPort` (external anchoring corrupts replay)
//!
//! `PanicLedgerReader` is intentionally absent: replay legitimately reads from
//! the ledger to load the event stream. The replay byte-identity test (Task 4)
//! implicitly proves the read path is permitted by using `InMemoryLedgerReader`
//! without panics.
//!
//! ## D29 contract
//!
//! A panic is dynamically enforced and pragmatically uncatchable in normal code
//! flow. An error-return could be silently swallowed; a panic cannot. Tests use
//! `std::panic::catch_unwind` or `#[should_panic]` to prove the boundary fires.
//! This is dynamic enforcement, not compile-time structural — legitimate code
//! paths never call `catch_unwind` to suppress a replay violation.
//!
//! ## async_trait note
//!
//! `LedgerWriterPort` and `AnchoringPort` are `#[async_trait]` traits, so their
//! panic-adapter impls MUST use `#[async_trait]` and `async fn` signatures. The
//! panic fires synchronously inside the async fn body before any `.await`. The
//! other panic-adapters implement SYNC traits — do NOT add `async_trait` to them.

use async_trait::async_trait;

use ideapot_kernel::{hashchain::EventId, Uuid};

use crate::{
    ports::{
        anchoring::{AnchorReceipt, AnchorRequest, AnchoringError, AnchoringPort},
        determinism::{ClockPort, IdPort, RngPort},
        ledger::{AppendResult, LedgerWriteError, LedgerWriterPort},
    },
    EventWithMeta,
};

// ── PanicClock ────────────────────────────────────────────────────────────────

/// Panic-adapter for `ClockPort`.
///
/// Any call to this adapter indicates a `ClockPort` call on the replay path,
/// which is a determinism violation (NFR-4). The panic is the D29 enforcement.
pub struct PanicClock;

impl ClockPort for PanicClock {
    fn now_millis(&self) -> i64 {
        panic!("ClockPort called on the replay path — this is a determinism violation (NFR-4/D29)")
    }

    fn freeze(&self) {
        panic!("ClockPort::freeze called on the replay path — determinism violation (NFR-4/D29)")
    }

    fn unfreeze(&self) {
        panic!("ClockPort::unfreeze called on the replay path — determinism violation (NFR-4/D29)")
    }

    fn is_frozen(&self) -> bool {
        panic!("ClockPort::is_frozen called on the replay path — determinism violation (NFR-4/D29)")
    }

    fn has_window_elapsed(&self, _start_millis: i64, _duration_ms: i64) -> bool {
        panic!("ClockPort::has_window_elapsed called on the replay path — determinism violation (NFR-4/D29)")
    }
}

// ── PanicRng ──────────────────────────────────────────────────────────────────

/// Panic-adapter for `RngPort`.
///
/// RNG on the replay path is a determinism violation: the replay must use the
/// recorded random values from the event stream, never generate new ones.
pub struct PanicRng;

impl RngPort for PanicRng {
    fn random_u64(&self) -> u64 {
        panic!("RngPort called on the replay path — determinism violation (NFR-4/D29)")
    }

    fn fill_bytes(&self, _dest: &mut [u8]) {
        panic!("RngPort::fill_bytes called on the replay path — determinism violation (NFR-4/D29)")
    }
}

// ── PanicId ───────────────────────────────────────────────────────────────────

/// Panic-adapter for `IdPort`.
///
/// ID generation on the replay path is a determinism violation: the replay must
/// use the recorded IDs from the event stream, never mint new ones.
pub struct PanicId;

impl IdPort for PanicId {
    fn next_event_id(&self) -> EventId {
        panic!("IdPort called on the replay path — determinism violation (NFR-4/D29)")
    }

    fn next_uuid(&self) -> Uuid {
        panic!("IdPort::next_uuid called on the replay path — determinism violation (NFR-4/D29)")
    }
}

// ── PanicLedgerWriter ─────────────────────────────────────────────────────────

/// Panic-adapter for `LedgerWriterPort`.
///
/// The replay path reads events from the ledger (via `LedgerReaderPort`) but must
/// NEVER write. A write on replay would corrupt the event log. This adapter
/// enforces that boundary dynamically (D29): any call to `append` or
/// `lookup_idempotent` on the replay path panics immediately.
///
/// Uses `#[async_trait]` because `LedgerWriterPort` is an async trait. The panic
/// fires synchronously in the body before any `.await`.
pub struct PanicLedgerWriter;

#[async_trait]
impl LedgerWriterPort for PanicLedgerWriter {
    async fn append(
        &self,
        _stream_id: Uuid,
        _command_id: Uuid,
        _expected_version: u64,
        _events: Vec<EventWithMeta>,
    ) -> Result<AppendResult, LedgerWriteError> {
        panic!("LedgerWriterPort called on the replay path — determinism violation (NFR-4/D29)")
    }

    async fn lookup_idempotent(
        &self,
        _stream_id: Uuid,
        _command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError> {
        panic!("LedgerWriterPort::lookup_idempotent called on the replay path — determinism violation (NFR-4/D29)")
    }
}

// ── PanicAnchoring ────────────────────────────────────────────────────────────

/// Panic-adapter for `AnchoringPort`.
///
/// Replay must consume recorded anchoring receipt facts and must never call the
/// external anchoring seam. Any call to this adapter indicates anchoring escaped
/// onto the replay path, which is a determinism violation (NFR-4/D29).
#[derive(Clone, Debug, Default)]
pub struct PanicAnchoring;

#[async_trait]
impl AnchoringPort for PanicAnchoring {
    async fn anchor(&self, _request: AnchorRequest) -> Result<AnchorReceipt, AnchoringError> {
        panic!("AnchoringPort called on the replay path — determinism violation (NFR-4/D29)")
    }
}
