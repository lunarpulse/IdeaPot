//! IdeaPot wire — contracts: DTOs, envelope, SSE tagged union (types only).
//!
//! Dependencies: `kernel` only (adapter-free, domain-free).

pub use ideapot_kernel;

// TRACER — replaced by real reference aggregate in Story 1.2

/// Wire-level Ping command DTO.
#[derive(Debug, Clone)]
pub struct PingWire {
    pub tag: String,
}

/// Envelope kind for wire-level routing.
#[derive(Debug, Clone)]
pub enum EnvelopeKind {
    Ping(PingWire),
}
