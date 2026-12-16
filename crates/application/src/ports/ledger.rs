// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ledger read/write port traits — Port-Signature Discipline (D31).
//!
//! Ports expose typed outcomes, not opaque errors. Adapters that implement
//! these traits map infra-specific errors (e.g. sqlx 40001) to the variants
//! defined here. The application shell reacts to variants explicitly — there
//! is no catch-and-ignore path.

use async_trait::async_trait;
use ideapot_kernel::{LedgerPosition, Uuid};

use super::{
    persistence::PortError,
    realtime::{EventScope, ReplayBatch},
};
use crate::{EventWithMeta, RecordedDomainEvent};

// ── Outcome types ─────────────────────────────────────────────────────────────

/// Result of a successful `append()` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppendResult {
    /// New per-stream version after the append (= old version + events.len()).
    pub new_version: u64,
    /// Postgres `sequence_number` values assigned to each appended event, in order.
    pub sequence_numbers: Vec<i64>,
}

/// Typed write-path outcomes (Port-Signature Discipline — architecture.md line 334).
///
/// Every variant is explicit; the application shell matches arms — no blind
/// re-raises or generic "infrastructure error" paths.
#[derive(Debug)]
pub enum LedgerWriteError {
    /// Postgres `SERIALIZABLE` 40001 serialization failure.
    ///
    /// The application shell MUST re-run `decide()` on freshly-loaded state
    /// (≤3 attempts) before returning `Conflict`. A blind retry on stale state
    /// is a data-corruption vector.
    SsiConflict,

    /// The `(stream_id, command_id)` pair was already processed.
    ///
    /// Enforced by `UNIQUE(stream_id, command_id)` on `processed_commands`
    /// (Pattern-4 belt-and-suspenders: DB constraint + in-transaction check).
    /// The caller returns the first outcome — no second event, no error.
    DuplicateCommand {
        stream_id: Uuid,
        command_id: Uuid,
        /// The outcome returned by the first successful append of this command.
        first_outcome: AppendResult,
    },

    /// Optimistic concurrency mismatch: expected_version ≠ actual stream version.
    ///
    /// The application shell reloads state and retries `decide()` — it does NOT
    /// retry the same stale-state decision.
    VersionConflict { expected: u64, actual: u64 },

    /// Unexpected Postgres error (logs, never retried blindly).
    StorageError(String),
}

impl core::fmt::Display for LedgerWriteError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SsiConflict => write!(f, "serialization conflict (SSI 40001)"),
            Self::DuplicateCommand {
                stream_id,
                command_id,
                first_outcome,
            } => {
                write!(f, "duplicate command {command_id} on stream {stream_id}; first outcome {first_outcome:?}")
            }
            Self::VersionConflict { expected, actual } => {
                write!(f, "version conflict: expected {expected}, actual {actual}")
            }
            Self::StorageError(msg) => write!(f, "storage error: {msg}"),
        }
    }
}

impl std::error::Error for LedgerWriteError {}

// ── Port traits ───────────────────────────────────────────────────────────────

/// Port for appending events to a stream (D31, Pattern-4).
///
/// Implementations must:
/// 1. Begin a `SERIALIZABLE` transaction.
/// 2. Check `processed_commands` for `(stream_id, command_id)` — return
///    `DuplicateCommand` if found (in-transaction dedup).
/// 3. Verify `stream_version` matches `expected_version` — return
///    `VersionConflict` if not.
/// 4. Insert events with hash-chain links and insert into `processed_commands`.
/// 5. Commit. On Postgres 40001 → return `SsiConflict`.
///
/// Currently enforces the single-event invariant: callers must pass exactly one
/// event. This constraint will be relaxed when multi-event decides land.
#[async_trait]
pub trait LedgerWriterPort: Send + Sync {
    async fn append(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
        expected_version: u64,
        events: Vec<EventWithMeta>,
    ) -> Result<AppendResult, LedgerWriteError>;

    /// Check if a command was already processed and return its first outcome.
    ///
    /// Implementations should query `processed_commands` for `(stream_id, command_id)`.
    /// Returns `None` if the command has not been processed.
    async fn lookup_idempotent(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError>;
}

/// Port for reading events from a stream (D31, Pattern-3).
///
/// Returns events ordered by `stream_version ASC` — NEVER by `recorded_at`.
/// Ordering by timestamp is a bug; per-stream sequence is the only valid order.
#[async_trait]
pub trait LedgerReaderPort: Send + Sync {
    /// Load all events for the stream, ordered by `stream_version ASC`.
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError>;

    /// Load events after a known version checkpoint (for incremental reload).
    /// Returns events with `stream_version > after_version`, ordered ASC.
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError>;

    /// Reads at most `realtime::REPLAY_PAGE_LIMIT` events in commit-safe order.
    /// A full page's watermark and stream heads end at its final event.
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError>;
}

// ── Stream checkpoint extraction ──────────────────────────────────────────────

/// Last stored row of every stream at one commit boundary of the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamCheckpointRead {
    /// The boundary the tails were read at: the requested cutoff, or the latest
    /// committed position (0 for an empty ledger).
    pub position: u64,
    /// One entry per stream that existed at `position`, ascending by stream id.
    pub tails: Vec<crate::checkpoint::StreamTail>,
}

#[derive(Debug)]
pub enum StreamCheckpointReadError {
    /// The requested cutoff is not 0 or the last event of a committed batch:
    /// in the future, skipped by a rollback, inside a batch, or not provably
    /// a batch end. No nearby position is substituted.
    NotACommitBoundary,
    Storage(PortError),
}

impl core::fmt::Display for StreamCheckpointReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotACommitBoundary => f.write_str("cutoff is not a commit boundary"),
            Self::Storage(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for StreamCheckpointReadError {}

/// Narrow read of per-stream tails for signed checkpoints. Reads stored
/// version and chain-end hash columns only; never event bodies, payloads or
/// metadata, and computes no hash.
#[async_trait]
pub trait StreamCheckpointReadPort: Send + Sync {
    /// Latest boundary when `cutoff` is `None`. Watermark, boundary check and
    /// rows all come from one consistent snapshot taken after in-flight
    /// writers have committed or not yet started.
    async fn read_stream_tails(
        &self,
        cutoff: Option<u64>,
    ) -> Result<StreamCheckpointRead, StreamCheckpointReadError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerVerifyError {
    Mismatch(crate::checkpoint::LedgerMismatch),
    /// The snapshot could not be read, or a malformed row could not be located.
    /// Deliberately carries no underlying error text.
    Unreadable,
}

impl core::fmt::Display for LedgerVerifyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Mismatch(mismatch) => {
                write!(f, "ledger disagrees with checkpoint: {:?}", mismatch.reason)
            }
            Self::Unreadable => f.write_str("ledger snapshot unreadable"),
        }
    }
}

impl std::error::Error for LedgerVerifyError {}

/// Read-only comparison of one ledger snapshot with an authenticated
/// checkpoint. Reads identity, link and hash columns plus what is needed to
/// re-derive each canonical payload; returns positions or a classified
/// mismatch, never row content.
#[async_trait]
pub trait LedgerVerificationReadPort: Send + Sync {
    async fn verify_against_checkpoint(
        &self,
        checkpoint: &crate::checkpoint::StreamCheckpoint,
    ) -> Result<crate::checkpoint::LedgerVerified, LedgerVerifyError>;
}
