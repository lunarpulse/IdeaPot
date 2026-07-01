// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdeaPot application — use-case services, ports (traits), process, projections.
//!
//! Dependencies: `domain`, `kernel`, `wire`.

pub mod ports;
pub mod projections;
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
pub use ideapot_kernel::EpistemicTier;

// Re-export determinism port traits (adapters and composition root depend on application).
pub use ports::determinism::{ClockPort, IdPort, RngPort};
pub use ports::identity::{IdentityPort, Principal};
pub use ports::projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};
pub use ports::notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
    NotificationPayload, NotificationPort,
};
pub use ports::render::{
    ContentProvenance, ContentRenderPort, DiagramError,
    RenderError, RenderInput, RenderedOutput,
};
pub use projections::{CommentThreadSummary, ProjectionFold, REDUCER_VERSION};
