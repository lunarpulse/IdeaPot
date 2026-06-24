//! Stub adapter implementing PingPort — no real I/O.
// TRACER — replaced by real reference aggregate in Story 1.2

use ideapot_application::ports::PingPort;
use ideapot_application::{DomainError, DomainEvent, PingService};
use ideapot_wire::PingWire;

/// Trivial stub adapter that delegates to the application PingService.
pub struct StubPingAdapter;

impl PingPort for StubPingAdapter {
    fn execute_ping(&self, tag: &str) -> Result<Vec<DomainEvent>, DomainError> {
        let wire = PingWire {
            tag: tag.to_owned(),
        };
        let (events, _state) = PingService::ping(&wire)?;
        Ok(events)
    }
}
