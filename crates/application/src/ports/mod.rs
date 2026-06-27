//! Port traits — the inward-facing contracts adapters implement.

use crate::{DomainError, RecordedDomainEvent};

/// Port for the reference comment smoke path.
///
/// Adapters implement this trait; the application service calls it.
/// The trait lives in `application/ports/` so adapters depend on
/// `application` (legal) rather than `domain` (illegal).
pub trait CommentReferencePort {
    /// Record a reference comment and return the canonical event envelope.
    fn record_comment(&self, body: &str) -> Result<RecordedDomainEvent, DomainError>;
}
