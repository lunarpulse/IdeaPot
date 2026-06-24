//! IdeaPot adapters — ONE feature-gated crate.
//!
//! Dependencies: `application`(ports) + `kernel` + `wire` (NOT `domain`).
//! Each adapter family is a feature-gated module.

#[cfg(feature = "llm")]
pub mod llm;

#[cfg(feature = "sandbox")]
pub mod sandbox;

// TRACER — replaced by real reference aggregate in Story 1.2
pub mod ping_stub;
