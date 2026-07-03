// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Disposable projection folds — application-layer read models rebuilt from ledger events.
//!
//! Projection state is cache. The append-only ledger remains the source of truth.
//! On any fold logic change, bump `REDUCER_VERSION`, drop projection tables, and rebuild.

use crate::RecordedDomainEvent;
use ideapot_kernel::Uuid;

pub mod artifact;
pub mod comment;
pub mod comment_thread;

pub use artifact::{ArtifactListSummary, ArtifactSummary};
pub use comment::{ArtifactComments, CommentProjection, CommentSummary};
pub use comment_thread::CommentThreadSummary;

/// Current version of projection fold code. Bump on ANY change to fold logic.
/// When bumped: drop all projection tables, rebuild from events.
/// Orthogonal to event `schema_version` (D13/architecture.md line 266).
pub const REDUCER_VERSION: u32 = 1;

/// Pure fold from a single stream's ledger events into a projection view.
///
/// Contract: `events` MUST all belong to `stream_id`. Callers partition events by
/// stream before folding. Cross-stream projections will use a separate abstraction.
pub trait ProjectionFold {
    type View: PartialEq + Eq + core::fmt::Debug + Clone;

    /// Fold a sequence of events for one stream into a projection view.
    /// Must be deterministic: same events → same view.
    fn fold(stream_id: Uuid, events: &[RecordedDomainEvent]) -> Self::View;

    /// Projection reducer version used for drop→rebuild decisions.
    fn reducer_version() -> u32 {
        REDUCER_VERSION
    }
}
