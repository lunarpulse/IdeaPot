//! IdeaPot application — use-case services, ports (traits), process, projections.
//!
//! Dependencies: `domain`, `kernel`, `wire`.

pub mod ports;

// Re-export domain types that adapters need (adapters depend on application, not domain).
pub use ideapot_domain::{
    CommentAdded, CommentVisibility, DomainError, DomainEvent, RecordedDomainEvent,
};

use ideapot_domain::comment_added_record_from_body;
use ideapot_wire::CommentWire;

/// Reference comment service used only for the layer-compose smoke path.
pub struct CommentReferenceService;

impl CommentReferenceService {
    /// Convert a wire DTO into the Story 1.2 recorded reference event.
    pub fn record(wire: &CommentWire) -> Result<RecordedDomainEvent, DomainError> {
        comment_added_record_from_body(&wire.body)
    }
}
