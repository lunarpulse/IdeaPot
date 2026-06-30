// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Port traits — the inward-facing contracts adapters implement.

use crate::{DomainError, RecordedDomainEvent};

pub mod determinism;
pub mod ledger;
pub mod projection;

pub use determinism::{ClockPort, IdPort, RngPort};
pub use ledger::{
    AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
};
pub use projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};

/// Port for the reference comment smoke path.
///
/// Adapters implement this trait; the application service calls it.
/// The trait lives in `application/ports/` so adapters depend on
/// `application` (legal) rather than `domain` (illegal).
pub trait CommentReferencePort {
    /// Record a reference comment and return the canonical event envelope.
    fn record_comment(&self, body: &str) -> Result<RecordedDomainEvent, DomainError>;
}
