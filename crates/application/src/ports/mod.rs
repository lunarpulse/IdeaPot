//! Port traits — the inward-facing contracts adapters implement.

use crate::{DomainError, DomainEvent};

// TRACER — replaced by real reference aggregate in Story 1.2

/// Port for the Ping tracer.
///
/// Adapters implement this trait; the application service calls it.
/// The trait lives in `application/ports/` so adapters depend on
/// `application` (legal) rather than `domain` (illegal).
pub trait PingPort {
    /// Execute a ping round-trip and return the resulting events.
    fn execute_ping(&self, tag: &str) -> Result<Vec<DomainEvent>, DomainError>;
}
