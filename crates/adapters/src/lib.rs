//! IdeaPot adapters — ONE feature-gated crate.
//!
//! Dependencies: `application`(ports) + `kernel` + `wire` (NOT `domain`).
//! Each adapter family is a feature-gated module.

#[cfg(feature = "llm")]
pub mod llm;

#[cfg(feature = "sandbox")]
pub mod sandbox;

pub mod comment_reference_stub;
