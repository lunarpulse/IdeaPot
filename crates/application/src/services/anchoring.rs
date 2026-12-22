// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application service helpers for the anchoring seam.

use crate::ports::anchoring::{AnchorRequest, AnchoringError, AnchoringPort};
use crate::{AnchorReceiptRecorded, DomainEvent};

pub async fn record_anchor_receipt<A>(
    anchoring: &A,
    request: AnchorRequest,
) -> Result<DomainEvent, AnchoringError>
where
    A: AnchoringPort + ?Sized,
{
    let receipt = anchoring.anchor(request).await?;
    Ok(DomainEvent::AnchorReceiptRecorded(AnchorReceiptRecorded {
        target_hash: receipt.target_hash,
        anchor_kind: receipt.anchor_kind,
        receipt: receipt.receipt,
    }))
}

pub fn replay_anchor_receipts<A>(
    events: &[DomainEvent],
    _anchoring: &A,
) -> Result<Vec<AnchorReceiptRecorded>, AnchoringError>
where
    A: AnchoringPort + ?Sized,
{
    Ok(events
        .iter()
        // Kept EXHAUSTIVE (no `_` wildcard) so a newly added `DomainEvent` variant
        // (e.g. Epic 3 presence/delivery events) is a compile error here, forcing a
        // deliberate decision rather than being silently dropped from the replay.
        .filter_map(|event| match event {
            DomainEvent::AnchorReceiptRecorded(recorded) => Some(recorded.clone()),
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
            | DomainEvent::ArtifactImported(_)
            | DomainEvent::ArtifactVersionCreated(_)
            | DomainEvent::ArtifactLinkedToTopic(_)
            | DomainEvent::ArtifactImpactRecorded(_)
            | DomainEvent::CommentAdded(_)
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
            | DomainEvent::TopicOpened(_) => None,
        })
        .collect())
}
