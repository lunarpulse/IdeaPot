// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! `comment_thread_summary` projection fold.

use std::collections::BTreeSet;

use crate::{DomainEvent, RecordedDomainEvent};
use ideapot_kernel::Uuid;

use super::{ProjectionFold, REDUCER_VERSION};

/// Per-stream projection: summary view of a comment thread.
///
/// Folded from `CommentAdded` events. Disposable — drop and rebuild from the
/// event ledger produces a byte-identical result (D1/D20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentThreadSummary {
    pub stream_id: Uuid,
    pub comment_count: u64,
    pub last_recorded_at: Option<i64>,
    pub author_ids: BTreeSet<String>,
    pub reducer_version: u32,
}

impl ProjectionFold for CommentThreadSummary {
    type View = Self;

    fn fold(stream_id: Uuid, events: &[RecordedDomainEvent]) -> Self::View {
        let mut summary = Self {
            stream_id,
            comment_count: 0,
            last_recorded_at: None,
            author_ids: BTreeSet::new(),
            reducer_version: Self::reducer_version(),
        };

        for recorded in events {
            if recorded.header.stream_id != stream_id {
                continue;
            }

            // Catch-all: skip event variants this projection doesn't track. Projections are
            // partial views — they must gracefully ignore unrelated event types and never
            // panic (disaster-prevention flag 13). On today's single-variant enum the
            // wildcard is unreachable (`unreachable_patterns`) and a one-arm-plus-empty
            // default match trips `clippy::single_match`; both are allowed here (CI runs
            // clippy `-D warnings`). The catch-all becomes reachable — and load-bearing —
            // the moment a second `DomainEvent` variant is added.
            #[allow(unreachable_patterns, clippy::single_match)]
            match &recorded.event {
                DomainEvent::CommentAdded(comment) => {
                    let _schema_version = recorded.header.schema_version;
                    summary.comment_count += 1;
                    summary.last_recorded_at = Some(recorded.header.recorded_at);
                    summary.author_ids.insert(comment.author_id.clone());
                }
                _ => {}
            }
        }

        summary
    }

    fn reducer_version() -> u32 {
        REDUCER_VERSION
    }
}
