//! IdeaPot kernel — deterministic primitives, zero internal deps.
//!
//! Re-exports foundational types used across every layer and hosts the frozen
//! canonical codec plus per-stream event hash-chain primitives.

pub mod canonical;
pub mod hashchain;
pub mod epistemic;

pub use epistemic::EpistemicTier;

pub use rust_decimal::Decimal;
pub use sha2;
pub use uuid::Uuid;
