//! IdeaPot wire — contracts: DTOs, envelope, SSE tagged union (types only).
//!
//! Dependencies: `kernel` only (adapter-free, domain-free).

pub use ideapot_kernel;

/// Wire-level reference comment DTO.
#[derive(Debug, Clone)]
pub struct CommentWire {
    pub body: String,
}

/// Envelope kind for wire-level routing.
#[derive(Debug, Clone)]
pub enum EnvelopeKind {
    Comment(CommentWire),
}
