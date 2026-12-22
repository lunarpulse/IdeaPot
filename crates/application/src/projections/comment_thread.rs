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

            // Partial view: this projection tracks only `CommentAdded`. Projections are
            // partial views — they must gracefully ignore unrelated event types and never
            // panic (disaster-prevention flag 13). The match is kept EXHAUSTIVE (no `_`
            // wildcard) on purpose: a newly added `DomainEvent` variant — e.g. Epic 3
            // presence/delivery events — is a compile error here, forcing a deliberate
            // track-or-ignore decision instead of being silently swallowed.
            match &recorded.event {
                DomainEvent::CommentAdded(comment) => {
                    let _schema_version = recorded.header.schema_version;
                    summary.comment_count += 1;
                    summary.last_recorded_at = Some(recorded.header.recorded_at);
                    summary.author_ids.insert(comment.author_id.clone());
                }
                // Intentionally ignored by this projection.
                DomainEvent::AiSession(_)
                | DomainEvent::ExpertExchange(_)
                | DomainEvent::Notification(_)
                | DomainEvent::Execution(_)
                | DomainEvent::Reconsideration(_)
                | DomainEvent::ScopeObjection(_)
                | DomainEvent::ClientRelay(_)
                | DomainEvent::GeneratedArtifact(_)
                | DomainEvent::Concept(_)
                | DomainEvent::Delivery(_)
                | DomainEvent::ConnectorScope(_)
                | DomainEvent::DataProcessingApproved(_)
                | DomainEvent::DataProcessingApprovalSet(_)
                | DomainEvent::DataProcessingApprovalRevoked(_)
                | DomainEvent::SharingAdminDesignated(_)
                | DomainEvent::SharingAdminRevoked(_)
                | DomainEvent::SharingDefaultSet(_)
                | DomainEvent::AnchorReceiptRecorded(_)
                | DomainEvent::ArtifactImported(_)
                | DomainEvent::ArtifactVersionCreated(_)
                | DomainEvent::ArtifactLinkedToTopic(_)
                | DomainEvent::ArtifactImpactRecorded(_)
                | DomainEvent::CommentAnchored(_)
                | DomainEvent::ConstitutionAmended(_)
                | DomainEvent::ConstitutionGenesis(_)
                | DomainEvent::RoundOpened(_)
                | DomainEvent::TopicMemberAdmitted(_)
                | DomainEvent::TopicMemberRemoved(_)
                | DomainEvent::TopicMemberRelated(_)
                | DomainEvent::TopicPurposeRevised(_)
                | DomainEvent::TopicProfileRevised(_)
                | DomainEvent::TopicInvariantProposed(_)
                | DomainEvent::TopicInvariantRevised(_)
                | DomainEvent::MaterialRegistered(_)
                | DomainEvent::MaterialRevised(_)
                | DomainEvent::MaterialWithdrawn(_)
                | DomainEvent::MaterialDeletionRequested(_)
                | DomainEvent::MaterialAccessLost(_)
                | DomainEvent::MaterialUpstreamChanged(_)
                | DomainEvent::MaterialAccessRestored(_)
                | DomainEvent::TopicContextAdvanced(_)
                | DomainEvent::AlignmentInvalidated(_)
                | DomainEvent::ClaimRecorded(_)
                | DomainEvent::ClaimReviewed(_)
                | DomainEvent::ClaimRelated(_)
                | DomainEvent::ObjectionRaised(_)
                | DomainEvent::ObjectionPositionMaintained(_)
                | DomainEvent::ObjectionResolved(_)
                | DomainEvent::TopicKeyQuestionPosed(_)
                | DomainEvent::AlignmentRecorded(_)
                | DomainEvent::StanceRecorded(_)
                | DomainEvent::DecisionProposed(_)
                | DomainEvent::DecisionRevised(_)
                | DomainEvent::DecisionStatementRecorded(_)
                | DomainEvent::DecisionOfficialized(_)
                | DomainEvent::ItemShared(_)
                | DomainEvent::ShareStopped(_)
                | DomainEvent::TopicOpened(_) => {}
            }
        }

        summary
    }

    fn reducer_version() -> u32 {
        REDUCER_VERSION
    }
}
