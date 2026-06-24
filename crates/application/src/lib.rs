//! IdeaPot application — use-case services, ports (traits), process, projections.
//!
//! Dependencies: `domain`, `kernel`, `wire`.

pub mod ports;

// Re-export domain types that adapters need (adapters depend on application, not domain).
pub use ideapot_domain::{DomainError, DomainEvent, PingCommand, PingState};

// TRACER — replaced by real reference aggregate in Story 1.2

use ideapot_domain::{decide_ping, evolve_ping};
use ideapot_wire::PingWire;

// TRACER — replaced by real reference aggregate in Story 1.2
/// Ping use-case service.
///
/// Orchestrates the full round-trip:
/// `wire DTO → domain command → decide → events → evolve`.
pub struct PingService;

impl PingService {
    /// Execute a ping: convert wire DTO, run pure domain logic, fold events.
    pub fn ping(wire: &PingWire) -> Result<(Vec<DomainEvent>, PingState), DomainError> {
        let cmd = PingCommand {
            tag: wire.tag.clone(),
        };
        let events = decide_ping(&cmd)?;
        let mut state = PingState::default();
        for event in &events {
            evolve_ping(&mut state, event);
        }
        Ok((events, state))
    }
}
