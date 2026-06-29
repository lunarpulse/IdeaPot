// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdeaPot application — use-case services, ports (traits), process, projections.
//!
//! Dependencies: `domain`, `kernel`, `wire`.

pub mod ports;
pub mod services;
pub mod testkit;

// Re-export domain types that adapters need (adapters depend on application, not domain).
// Guard A: adapters NEVER import directly from ideapot-domain.
pub use ideapot_domain::{
    canonicalize,
    substrate::{AddComment, CommentThreadState},
    CommentAdded, CommentVisibility, DomainError, DomainEvent, RecordedDomainEvent,
};

// Re-export kernel types adapters need.
pub use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader, EventId};
pub use ideapot_kernel::Uuid;

// Re-export determinism port traits (adapters and composition root depend on application).
pub use ports::determinism::{ClockPort, IdPort, RngPort};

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
