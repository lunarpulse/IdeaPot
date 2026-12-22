// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Pure access decisions shared by every application read path.

use std::collections::BTreeSet;

use ideapot_kernel::Uuid;

/// The topic-fold facts relevant to current access. Relatedness is deliberately
/// represented separately from membership: it is participation metadata, not a grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicAccessFacts {
    pub topic_id: Uuid,
    pub members: BTreeSet<Uuid>,
    pub related: BTreeSet<Uuid>,
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessTarget<'a> {
    Topic(&'a TopicAccessFacts),
    Session {
        topic: &'a TopicAccessFacts,
        owner: Uuid,
    },
    /// Understanding checks are owner-only; stance visibility is explicit.
    PersonalRecord {
        topic: &'a TopicAccessFacts,
        owner: Uuid,
        members_can_read: bool,
    },
    /// Statement metadata is topic-visible; its reason has a separate audience.
    StatementReason {
        topic: &'a TopicAccessFacts,
        owner: Uuid,
        related_can_read: bool,
    },
    Evidence {
        topic: &'a TopicAccessFacts,
        private_owner: Option<Uuid>,
    },
    SharedEvidence {
        topic: &'a TopicAccessFacts,
        private_owner: Option<Uuid>,
        shared_recipients: &'a BTreeSet<Uuid>,
    },
    /// A clarification request: visible to the requester and to the one named
    /// recipient, who must still be a related member while the requester is
    /// still a member (the same rule as shared items).
    ExpertRequest {
        topic: &'a TopicAccessFacts,
        requester: Uuid,
        recipient: Uuid,
    },
    /// A recipient's response to a request: visible to the responder as their
    /// own contribution and to the requester while the responder is still a
    /// member (the S-04 sharer rule). Relatedness is not required: it is the
    /// eligibility to receive a request, not to keep an answer already given.
    ExpertResponse {
        topic: &'a TopicAccessFacts,
        requester: Uuid,
        responder: Uuid,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDenial {
    TopicMembership,
    PrivateOwner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDecision {
    Allow,
    Deny(AccessDenial),
}

/// Decide whether a principal can read the target without exposing why it was denied.
pub fn decide_access(principal: Uuid, target: AccessTarget<'_>) -> AccessDecision {
    let (member, private_owner) = match target {
        AccessTarget::Topic(topic) => (topic.members.contains(&principal), None),
        AccessTarget::Session { topic, owner } => (topic.members.contains(&principal), Some(owner)),
        AccessTarget::PersonalRecord {
            topic,
            owner,
            members_can_read,
        } => (
            topic.members.contains(&principal),
            if members_can_read { None } else { Some(owner) },
        ),
        AccessTarget::StatementReason {
            topic,
            owner,
            related_can_read,
        } => (
            topic.members.contains(&principal),
            if related_can_read && topic.related.contains(&principal) {
                None
            } else {
                Some(owner)
            },
        ),
        AccessTarget::Evidence {
            topic,
            private_owner,
        } => (topic.members.contains(&principal), private_owner),
        AccessTarget::SharedEvidence {
            topic,
            private_owner,
            shared_recipients,
        } => {
            let owner = private_owner.filter(|owner| {
                !topic.members.contains(owner) || !shared_recipients.contains(&principal)
            });
            (topic.members.contains(&principal), owner)
        }
        AccessTarget::ExpertRequest {
            topic,
            requester,
            recipient,
        } => {
            let member = topic.members.contains(&principal);
            let allowed = principal == requester
                || (principal == recipient
                    && topic.members.contains(&requester)
                    && crate::ai_session::expert_recipient_eligible(topic, requester, recipient));
            (member, if allowed { None } else { Some(requester) })
        }
        AccessTarget::ExpertResponse {
            topic,
            requester,
            responder,
        } => {
            let allowed = principal == responder
                || (principal == requester && topic.members.contains(&responder));
            // A denied principal is never the responder, so the responder is
            // a valid "other owner" that cannot equal the principal.
            (
                topic.members.contains(&principal),
                if allowed { None } else { Some(responder) },
            )
        }
    };
    if !member {
        AccessDecision::Deny(AccessDenial::TopicMembership)
    } else if private_owner.is_some_and(|owner| owner != principal) {
        AccessDecision::Deny(AccessDenial::PrivateOwner)
    } else {
        AccessDecision::Allow
    }
}

/// Whether `principal` may read a clarification request between `requester`
/// and `recipient` under the current topic facts.
pub fn expert_request_visible(
    principal: Uuid,
    topic: &TopicAccessFacts,
    requester: Uuid,
    recipient: Uuid,
) -> bool {
    decide_access(
        principal,
        AccessTarget::ExpertRequest {
            topic,
            requester,
            recipient,
        },
    ) == AccessDecision::Allow
}

/// Whether `principal` may read the response `responder` gave `requester`
/// under the current topic facts.
pub fn expert_response_visible(
    principal: Uuid,
    topic: &TopicAccessFacts,
    requester: Uuid,
    responder: Uuid,
) -> bool {
    decide_access(
        principal,
        AccessTarget::ExpertResponse {
            topic,
            requester,
            responder,
        },
    ) == AccessDecision::Allow
}

/// Current membership bounds even explicit private-material grants.
pub fn material_visible(
    principal: Uuid,
    topic: &TopicAccessFacts,
    material: &crate::source::MaterialRegistered,
    shares: &[crate::sharing::ShareState],
) -> bool {
    use crate::{sharing::SharedItem, source::MaterialAudience};
    material.topic_id == topic.topic_id
        && topic.members.contains(&principal)
        && (material.audience == MaterialAudience::TopicMembers
            || principal == material.registered_by
            || (topic.members.contains(&material.registered_by)
                && shares.iter().any(|state| {
                    !state.stopped
                        && state.share.as_ref().is_some_and(|share| {
                            share.topic_id == topic.topic_id
                                && share.sharer == material.registered_by
                                && share.recipients.contains(&principal)
                                && matches!(share.item, SharedItem::Material { material_id }
                                if material_id == material.material_id)
                        })
                })))
}

/// Intersect every input's visibility on every read. Ownership permits a sharer
/// to widen their own input, never another owner's input.
pub fn shared_visible(
    principal: Uuid,
    topic: &TopicAccessFacts,
    state: &crate::sharing::ShareState,
    materials: &[&crate::source::MaterialRegistered],
    shares: &[crate::sharing::ShareState],
) -> bool {
    use crate::sharing::SharedItem;
    let Some(share) = state.share.as_ref() else {
        return false;
    };
    if state.stopped
        || share.topic_id != topic.topic_id
        || !topic.members.contains(&principal)
        || !topic.members.contains(&share.sharer)
        || (principal != share.sharer && !share.recipients.contains(&principal))
    {
        return false;
    }
    match &share.item {
        SharedItem::Material { material_id } => materials.iter().any(|material| {
            material.material_id == *material_id
                && material.topic_id == topic.topic_id
                && material.registered_by == share.sharer
                && material.audience == crate::source::MaterialAudience::Registrant
        }),
        SharedItem::Insight { .. } | SharedItem::Turn { .. } => true,
        SharedItem::Summary { inputs, .. } => {
            derivative_inputs_visible(principal, topic, share.sharer, inputs, materials, shares)
        }
    }
}

/// Shared summaries and owner-side selection use the same lineage intersection.
pub fn derivative_inputs_visible(
    principal: Uuid,
    topic: &TopicAccessFacts,
    sharer: Uuid,
    lineage: &[crate::sharing::DerivativeInput],
    materials: &[&crate::source::MaterialRegistered],
    shares: &[crate::sharing::ShareState],
) -> bool {
    use crate::sharing::DerivativeInput;
    topic.members.contains(&principal)
        && topic.members.contains(&sharer)
        && lineage.iter().all(|input| match input {
            DerivativeInput::Turn { .. } => true,
            DerivativeInput::Material {
                material_id,
                version,
            } => materials.iter().any(|material| {
                material.material_id == *material_id
                    && material.topic_id == topic.topic_id
                    && *version > 0
                    && material_visible(sharer, topic, material, shares)
                    && (material.registered_by == sharer
                        || material_visible(principal, topic, material, shares))
            }),
        })
}

/// Whether a material is a common-visible input of the topic: of this topic,
/// written for every topic member (`TopicMembers`), neither withdrawn,
/// access-lost nor an unconfirmed extraction (`excluded`, which the
/// application folds from the ledger), and not fetched from a connector.
/// A connector material is the registrant's own stored copy: sharing it with
/// members never makes it a common-visible input, whatever its audience
/// says. Registrant, Only-me and partially shared materials are never
/// common-visible, even to a viewer who may read them. The same rule decides
/// which inputs a generated draft may use.
pub fn material_common_visible(
    topic: &TopicAccessFacts,
    material: &crate::source::MaterialRegistered,
    excluded: bool,
) -> bool {
    material.topic_id == topic.topic_id
        && material.audience == crate::source::MaterialAudience::TopicMembers
        && material.connector.is_none()
        && !excluded
}

/// What one request-scoped judgement of external sharing needs for one item.
/// External sharing is never a recorded fact: it is derived from these facts
/// for the item and the request that confirms it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalShareFacts {
    /// The requester is a current topic member.
    pub member: bool,
    /// The item (and every input of its lineage) is visible to every topic
    /// member: no Registrant, Only-me, private-session or partially shared
    /// input.
    pub common_visible: bool,
    /// No input is withdrawn or access-lost and every needed text is present.
    pub readable: bool,
    /// The item is not the current one the member chose, if so how.
    pub stale: Option<crate::delivery::StaleKind>,
    /// What the item needs in the same bundle and the bundle lacks, if any.
    pub lineage_missing: Option<crate::delivery::LineageNeed>,
    /// The requester explicitly confirmed this item and its lineage in this
    /// request.
    pub confirmed: bool,
}

/// The outcome of [`external_share_decision`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalShareDecision {
    /// A non-member learns nothing: the whole request is `not found`.
    NotFound,
    Excluded(crate::delivery::HandoffExclusion),
    Allow,
}

/// Visible to topic members is necessary, never sufficient. Priority: a
/// non-member (whole `not found`), not common-visible, unavailable, stale,
/// lineage missing, not confirmed, otherwise allowed.
pub fn external_share_decision(facts: ExternalShareFacts) -> ExternalShareDecision {
    use crate::delivery::HandoffExclusion;
    if !facts.member {
        return ExternalShareDecision::NotFound;
    }
    if !facts.common_visible {
        return ExternalShareDecision::Excluded(HandoffExclusion::PrivateSource);
    }
    if !facts.readable {
        return ExternalShareDecision::Excluded(HandoffExclusion::Unavailable);
    }
    if let Some(stale) = facts.stale {
        return ExternalShareDecision::Excluded(HandoffExclusion::Stale(stale));
    }
    if let Some(need) = facts.lineage_missing {
        return ExternalShareDecision::Excluded(HandoffExclusion::LineageMissing(need));
    }
    if !facts.confirmed {
        return ExternalShareDecision::Excluded(HandoffExclusion::NotConfirmed);
    }
    ExternalShareDecision::Allow
}

/// Session facts resolved by the application for a private-session event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionNotificationFacts {
    pub owner: Uuid,
    /// The recorded recipient when the event dispatches a request.
    pub expert_recipient: Option<Uuid>,
}

/// A notification decision contains no content and never grants read access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationDecision {
    None,
    AccessRecheck,
    Topic,
    Material,
    Claim,
    Share,
    AiSession,
    ExpertRequest,
    Understanding,
    Agreement,
    Execution,
    ParticipationScope,
    ClientRelay,
    Artifact,
    Concept,
    /// A delivery fact (export or delivery statement) of one topic; wakes the
    /// S-10 handoff records only.
    Delivery,
}

/// Topic metadata carried by the closed event vocabulary; private sessions are
/// resolved from their authoritative session facts by the application service.
pub fn notification_topic(event: &crate::DomainEvent) -> Option<Uuid> {
    use crate::DomainEvent::*;
    match event {
        TopicOpened(e) => Some(e.topic_id),
        TopicPurposeRevised(e) => Some(e.topic_id),
        TopicProfileRevised(e) => Some(e.topic_id),
        TopicInvariantProposed(e) => Some(e.topic_id),
        TopicInvariantRevised(e) => Some(e.topic_id),
        TopicKeyQuestionPosed(e) => Some(e.topic_id),
        TopicContextAdvanced(e) => Some(e.topic_id),
        AlignmentRecorded(e) => Some(e.topic_id),
        AlignmentInvalidated(e) => Some(e.topic_id),
        StanceRecorded(e) => Some(e.topic_id),
        DecisionProposed(e) => Some(e.topic_id),
        DecisionRevised(e) => Some(e.topic_id),
        DecisionStatementRecorded(e) => Some(e.topic_id),
        DecisionOfficialized(e) => Some(e.topic_id),
        TopicMemberAdmitted(e) => Some(e.topic_id),
        TopicMemberRemoved(e) => Some(e.topic_id),
        TopicMemberRelated(e) => Some(e.topic_id),
        MaterialRegistered(e) => Some(e.topic_id),
        MaterialRevised(e) => Some(e.topic_id),
        MaterialWithdrawn(e) => Some(e.topic_id),
        MaterialDeletionRequested(e) => Some(e.topic_id),
        MaterialAccessLost(e) => Some(e.topic_id),
        MaterialUpstreamChanged(e) => Some(e.topic_id),
        MaterialAccessRestored(e) => Some(e.topic_id),
        ClaimRecorded(e) => Some(e.topic_id),
        ClaimReviewed(e) => Some(e.topic_id),
        ClaimRelated(e) => Some(e.topic_id),
        ObjectionRaised(e) => Some(e.topic_id),
        ObjectionPositionMaintained(e) => Some(e.topic_id),
        ObjectionResolved(e) => Some(e.topic_id),
        ItemShared(e) => Some(e.topic_id),
        ShareStopped(e) => Some(e.topic_id),
        ArtifactLinkedToTopic(e) => Some(e.topic_id),
        ArtifactImpactRecorded(e) => Some(e.topic_id),
        ExpertExchange(e) => Some(e.topic_id()),
        Execution(e) => Some(e.topic_id()),
        Reconsideration(e) => Some(e.topic_id()),
        ScopeObjection(e) => Some(e.topic_id()),
        ClientRelay(e) => Some(e.topic_id()),
        GeneratedArtifact(e) => Some(e.topic_id()),
        Concept(e) => Some(e.topic_id()),
        Delivery(e) => Some(e.topic_id()),
        ConnectorScope(e) => Some(e.topic_id()),
        SharingDefaultSet(e) => match e.scope {
            crate::sharing_policy::SharingScope::Workspace => None,
            crate::sharing_policy::SharingScope::Topic { topic_id } => Some(topic_id),
        },
        AiSession(_)
        | Notification(_)
        | SharingAdminDesignated(_)
        | SharingAdminRevoked(_)
        | AnchorReceiptRecorded(_)
        | ArtifactImported(_)
        | ArtifactVersionCreated(_)
        | CommentAdded(_)
        | CommentAnchored(_)
        | ConstitutionAmended(_)
        | ConstitutionGenesis(_)
        | DataProcessingApproved(_)
        | DataProcessingApprovalSet(_)
        | DataProcessingApprovalRevoked(_)
        | RoundOpened(_) => None,
    }
}

/// AD-8 delivery-time policy. Revocation targets deliberately do not require
/// current membership and receive no topic identifier or record kind.
pub fn notification_decision(
    principal: Uuid,
    event: &crate::DomainEvent,
    topic: &TopicAccessFacts,
    materials: &[&crate::source::MaterialRegistered],
    shares: &[crate::sharing::ShareState],
    session: Option<SessionNotificationFacts>,
) -> NotificationDecision {
    use crate::DomainEvent::*;
    use NotificationDecision as N;
    let member = decide_access(principal, AccessTarget::Topic(topic)) == AccessDecision::Allow;
    match event {
        TopicMemberRemoved(e) => {
            let affected = principal == e.member_id
                || shares.iter().any(|state| {
                    !state.stopped
                        && state.share.as_ref().is_some_and(|share| {
                            share.topic_id == e.topic_id
                                && share.sharer == e.member_id
                                && share.recipients.contains(&principal)
                        })
                });
            if affected {
                N::AccessRecheck
            } else if member {
                N::Topic
            } else {
                N::None
            }
        }
        ShareStopped(e) => {
            let original = shares
                .iter()
                .filter_map(|state| state.share.as_ref())
                .find(|share| share.share_id == e.share_id);
            match original {
                Some(share) if share.recipients.contains(&principal) => N::AccessRecheck,
                Some(share) if member && share.sharer == principal => N::Share,
                _ => N::None,
            }
        }
        TopicOpened(_)
        | TopicPurposeRevised(_)
        | TopicProfileRevised(_)
        | TopicInvariantProposed(_)
        | TopicInvariantRevised(_)
        | TopicKeyQuestionPosed(_)
        | TopicContextAdvanced(_)
        | TopicMemberAdmitted(_)
        | TopicMemberRelated(_) => {
            if member {
                N::Topic
            } else {
                N::None
            }
        }
        ArtifactLinkedToTopic(_) | ArtifactImpactRecorded(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Topic
            } else {
                N::None
            }
        }
        ConnectorScope(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Topic
            } else {
                N::None
            }
        }
        SharingDefaultSet(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Topic
            } else {
                N::None
            }
        }
        DecisionProposed(_)
        | DecisionRevised(_)
        | DecisionStatementRecorded(_)
        | DecisionOfficialized(_)
        | Reconsideration(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Agreement
            } else {
                N::None
            }
        }
        Execution(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Execution
            } else {
                N::None
            }
        }
        ScopeObjection(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::ParticipationScope
            } else {
                N::None
            }
        }
        ClientRelay(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::ClientRelay
            } else {
                N::None
            }
        }
        GeneratedArtifact(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Artifact
            } else {
                N::None
            }
        }
        Concept(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Concept
            } else {
                N::None
            }
        }
        Delivery(_) => {
            if member && notification_topic(event) == Some(topic.topic_id) {
                N::Delivery
            } else {
                N::None
            }
        }
        AlignmentRecorded(e) => {
            if e.topic_id == topic.topic_id
                && decide_access(
                    principal,
                    AccessTarget::PersonalRecord {
                        topic,
                        owner: e.member,
                        members_can_read: false,
                    },
                ) == AccessDecision::Allow
            {
                N::Understanding
            } else {
                N::None
            }
        }
        AlignmentInvalidated(e) => {
            if e.topic_id == topic.topic_id && member && principal == e.member {
                N::Understanding
            } else {
                N::None
            }
        }
        StanceRecorded(e) => {
            if e.topic_id == topic.topic_id
                && decide_access(
                    principal,
                    AccessTarget::PersonalRecord {
                        topic,
                        owner: e.member,
                        members_can_read: e.audience == crate::stance::StanceAudience::TopicMembers,
                    },
                ) == AccessDecision::Allow
            {
                N::Understanding
            } else {
                N::None
            }
        }
        MaterialRegistered(material) => {
            if material_visible(principal, topic, material, shares) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialRevised(e) => {
            if materials.iter().any(|material| {
                material.material_id == e.material_id
                    && material.topic_id == e.topic_id
                    && (material.audience == crate::source::MaterialAudience::TopicMembers
                        || material.registered_by == principal)
                    && material_visible(principal, topic, material, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialWithdrawn(e) => {
            if materials.iter().any(|m| {
                m.material_id == e.material_id
                    && m.topic_id == e.topic_id
                    && material_visible(principal, topic, m, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialDeletionRequested(e) => {
            if materials.iter().any(|m| {
                m.material_id == e.material_id
                    && m.topic_id == e.topic_id
                    && material_visible(principal, topic, m, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialAccessLost(e) => {
            if materials.iter().any(|m| {
                m.material_id == e.material_id
                    && m.topic_id == e.topic_id
                    && material_visible(principal, topic, m, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialAccessRestored(e) => {
            if materials.iter().any(|m| {
                m.material_id == e.material_id
                    && m.topic_id == e.topic_id
                    && material_visible(principal, topic, m, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        MaterialUpstreamChanged(e) => {
            if materials.iter().any(|m| {
                m.material_id == e.material_id
                    && m.topic_id == e.topic_id
                    && m.registered_by == principal
                    && material_visible(principal, topic, m, shares)
            }) {
                N::Material
            } else {
                N::None
            }
        }
        ClaimRecorded(_)
        | ClaimReviewed(_)
        | ClaimRelated(_)
        | ObjectionRaised(_)
        | ObjectionPositionMaintained(_)
        | ObjectionResolved(_) => {
            if member {
                N::Claim
            } else {
                N::None
            }
        }
        ItemShared(e) => {
            let state = shares.iter().find(|state| {
                state
                    .share
                    .as_ref()
                    .is_some_and(|share| share.share_id == e.share_id)
            });
            if member
                && (e.sharer == principal
                    || state.is_some_and(|state| {
                        shared_visible(principal, topic, state, materials, shares)
                    }))
            {
                N::Share
            } else {
                N::None
            }
        }
        AiSession(event) => match session {
            Some(facts)
                if decide_access(
                    principal,
                    AccessTarget::Session {
                        topic,
                        owner: facts.owner,
                    },
                ) == AccessDecision::Allow =>
            {
                N::AiSession
            }
            Some(facts)
                if matches!(
                    event,
                    crate::ai_session::AiSessionEvent::ExpertRequestDispatched { .. }
                ) && facts.expert_recipient == Some(principal)
                    && expert_request_visible(principal, topic, facts.owner, principal) =>
            {
                N::ExpertRequest
            }
            _ => N::None,
        },
        ExpertExchange(event) => {
            use crate::expert_exchange::ExpertExchangeEvent as X;
            let (requester, other, response) = match event {
                X::ExpertAnswerRecorded {
                    requester_id,
                    responder_id,
                    ..
                }
                | X::ExpertRequestDeclined {
                    requester_id,
                    responder_id,
                    ..
                }
                | X::ExpertAnswerWithdrawn {
                    requester_id,
                    responder_id,
                    ..
                } => (*requester_id, *responder_id, true),
                X::ExpertRequestWithdrawn {
                    requester_id,
                    recipient_id,
                    ..
                } => (*requester_id, *recipient_id, false),
            };
            if event.topic_id() != topic.topic_id {
                N::None
            } else if response {
                if (principal == other && member)
                    || (principal == requester
                        && expert_response_visible(principal, topic, requester, other))
                {
                    N::ExpertRequest
                } else {
                    N::None
                }
            } else if (principal == requester && member)
                || (principal == other
                    && expert_request_visible(principal, topic, requester, other))
            {
                N::ExpertRequest
            } else {
                N::None
            }
        }
        AnchorReceiptRecorded(_)
        | Notification(_)
        | SharingAdminDesignated(_)
        | SharingAdminRevoked(_)
        | ArtifactImported(_)
        | ArtifactVersionCreated(_)
        | CommentAdded(_)
        | CommentAnchored(_)
        | ConstitutionAmended(_)
        | ConstitutionGenesis(_)
        | DataProcessingApproved(_)
        | DataProcessingApprovalSet(_)
        | DataProcessingApprovalRevoked(_)
        | RoundOpened(_) => N::None,
    }
}

/// Fold access-relevant topic ledger events into the authorization projection.
/// Callers supply stream version from the ledger envelope.
pub fn evolve_topic_access(facts: &mut TopicAccessFacts, event: &crate::DomainEvent, version: u64) {
    match event {
        crate::DomainEvent::TopicOpened(opened) if opened.topic_id == facts.topic_id => {
            facts.members.insert(opened.owner_id);
            facts.version = version;
        }
        crate::DomainEvent::TopicMemberAdmitted(admitted)
            if admitted.topic_id == facts.topic_id =>
        {
            facts.members.insert(admitted.member_id);
            facts.version = version;
        }
        crate::DomainEvent::TopicMemberRemoved(removed) if removed.topic_id == facts.topic_id => {
            facts.members.remove(&removed.member_id);
            facts.related.remove(&removed.member_id);
            facts.version = version;
        }
        crate::DomainEvent::TopicMemberRelated(related) if related.topic_id == facts.topic_id => {
            if facts.members.contains(&related.member_id) {
                facts.related.insert(related.member_id);
            }
            facts.version = version;
        }
        crate::DomainEvent::TopicPurposeRevised(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicProfileRevised(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicInvariantProposed(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicInvariantRevised(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicContextAdvanced(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicKeyQuestionPosed(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainEvent;

    #[test]
    fn relatedness_does_not_grant_access_and_private_session_requires_owner_membership() {
        let principal = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let mut facts = TopicAccessFacts {
            topic_id: Uuid::from_u128(3),
            members: BTreeSet::new(),
            related: BTreeSet::new(),
            version: 7,
        };
        facts.related.insert(principal);
        assert_eq!(
            decide_access(principal, AccessTarget::Topic(&facts)),
            AccessDecision::Deny(AccessDenial::TopicMembership)
        );
        facts.members.insert(principal);
        assert_eq!(
            decide_access(principal, AccessTarget::Topic(&facts)),
            AccessDecision::Allow
        );
        assert_eq!(
            decide_access(
                principal,
                AccessTarget::Session {
                    topic: &facts,
                    owner
                }
            ),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
        assert_eq!(
            decide_access(
                principal,
                AccessTarget::Session {
                    topic: &facts,
                    owner: principal
                }
            ),
            AccessDecision::Allow
        );
        facts.members.remove(&principal);
        assert_eq!(
            decide_access(
                principal,
                AccessTarget::Session {
                    topic: &facts,
                    owner: principal
                }
            ),
            AccessDecision::Deny(AccessDenial::TopicMembership)
        );
        for is_member in [false, true] {
            if is_member {
                facts.members.insert(principal);
            }
            let mut related_facts = facts.clone();
            related_facts.related.insert(principal);
            facts.related.clear();
            for target in [
                AccessTarget::Topic(&facts),
                AccessTarget::Session {
                    topic: &facts,
                    owner: principal,
                },
                AccessTarget::Evidence {
                    topic: &facts,
                    private_owner: None,
                },
                AccessTarget::PersonalRecord {
                    topic: &facts,
                    owner: principal,
                    members_can_read: false,
                },
            ] {
                let related_target = match target {
                    AccessTarget::Topic(_) => AccessTarget::Topic(&related_facts),
                    AccessTarget::Session { owner, .. } => AccessTarget::Session {
                        topic: &related_facts,
                        owner,
                    },
                    AccessTarget::Evidence { private_owner, .. } => AccessTarget::Evidence {
                        topic: &related_facts,
                        private_owner,
                    },
                    AccessTarget::SharedEvidence {
                        private_owner,
                        shared_recipients,
                        ..
                    } => AccessTarget::SharedEvidence {
                        topic: &related_facts,
                        private_owner,
                        shared_recipients,
                    },
                    AccessTarget::PersonalRecord {
                        owner,
                        members_can_read,
                        ..
                    } => AccessTarget::PersonalRecord {
                        topic: &related_facts,
                        owner,
                        members_can_read,
                    },
                    AccessTarget::StatementReason {
                        owner,
                        related_can_read,
                        ..
                    } => AccessTarget::StatementReason {
                        topic: &related_facts,
                        owner,
                        related_can_read,
                    },
                    // Not in the list above: relatedness decides the recipient's
                    // access to a request, so it is not invariant here.
                    AccessTarget::ExpertRequest {
                        requester,
                        recipient,
                        ..
                    } => AccessTarget::ExpertRequest {
                        topic: &related_facts,
                        requester,
                        recipient,
                    },
                    // Visibility of a given response never depends on relatedness.
                    AccessTarget::ExpertResponse {
                        requester,
                        responder,
                        ..
                    } => AccessTarget::ExpertResponse {
                        topic: &related_facts,
                        requester,
                        responder,
                    },
                };
                assert_eq!(
                    decide_access(principal, target),
                    decide_access(principal, related_target)
                );
            }
            if is_member {
                assert_eq!(
                    decide_access(principal, AccessTarget::Topic(&facts)),
                    AccessDecision::Allow
                );
            }
        }
        facts.members.insert(principal);
        assert_eq!(
            decide_access(
                principal,
                AccessTarget::Evidence {
                    topic: &facts,
                    private_owner: None,
                },
            ),
            AccessDecision::Allow
        );
        assert_eq!(
            decide_access(
                principal,
                AccessTarget::Evidence {
                    topic: &facts,
                    private_owner: Some(owner),
                },
            ),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
    }
    #[test]
    fn notification_visibility_uses_current_grants_and_revocations_target_former_recipients() {
        use crate::{
            sharing::{ItemShared, ShareState, ShareStopped, SharedItem},
            source::{MaterialAudience, MaterialRegistered},
            topic::ContentRef,
            DomainEvent,
        };
        use NotificationDecision as N;
        let owner = Uuid::from_u128(1);
        let recipient = Uuid::from_u128(2);
        let unrelated = Uuid::from_u128(3);
        let related = Uuid::from_u128(4);
        let former = Uuid::from_u128(5);
        let topic_id = Uuid::from_u128(100);
        let reference = ContentRef {
            content_id: Uuid::from_u128(200),
            version: 1,
        };
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, recipient, unrelated].into(),
            related: [related].into(),
            version: 9,
        };
        let material = MaterialRegistered {
            schema_version: 1,
            material_id: Uuid::from_u128(201),
            topic_id,
            title: reference.clone(),
            body: reference,
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        };
        let shared = ItemShared {
            schema_version: 1,
            share_id: Uuid::from_u128(300),
            topic_id,
            sharer: owner,
            recipients: vec![recipient, former],
            item: SharedItem::Material {
                material_id: material.material_id,
            },
        };
        let mut shares = [ShareState {
            share: Some(shared.clone()),
            stopped: false,
        }];
        for (principal, expected) in [
            (owner, N::Material),
            (recipient, N::Material),
            (unrelated, N::None),
            (related, N::None),
            (former, N::None),
        ] {
            assert_eq!(
                notification_decision(
                    principal,
                    &DomainEvent::MaterialRegistered(material.clone()),
                    &facts,
                    &[&material],
                    &shares,
                    None
                ),
                expected
            );
        }
        for (principal, expected) in [
            (owner, N::Share),
            (recipient, N::Share),
            (unrelated, N::None),
            (related, N::None),
            (former, N::None),
        ] {
            assert_eq!(
                notification_decision(
                    principal,
                    &DomainEvent::ItemShared(shared.clone()),
                    &facts,
                    &[&material],
                    &shares,
                    None
                ),
                expected
            );
        }
        shares[0].stopped = true;
        let stopped = DomainEvent::ShareStopped(ShareStopped {
            schema_version: 1,
            topic_id,
            share_id: shared.share_id,
            stopped_by: owner,
        });
        for (principal, expected) in [
            (owner, N::Share),
            (recipient, N::AccessRecheck),
            (former, N::AccessRecheck),
            (unrelated, N::None),
            (related, N::None),
        ] {
            assert_eq!(
                notification_decision(principal, &stopped, &facts, &[&material], &shares, None),
                expected
            );
        }
        assert_eq!(
            notification_decision(
                recipient,
                &DomainEvent::MaterialRegistered(material.clone()),
                &facts,
                &[&material],
                &shares,
                None
            ),
            N::None
        );
        shares[0].stopped = false;
        facts.members.remove(&owner);
        let removal = DomainEvent::TopicMemberRemoved(crate::topic::TopicMemberRemoved {
            schema_version: 1,
            topic_id,
            member_id: owner,
        });
        for (principal, expected) in [
            (owner, N::AccessRecheck),
            (recipient, N::AccessRecheck),
            (former, N::AccessRecheck),
            (unrelated, N::Topic),
            (related, N::None),
        ] {
            assert_eq!(
                notification_decision(principal, &removal, &facts, &[&material], &shares, None),
                expected
            );
        }
        assert_eq!(
            notification_decision(
                recipient,
                &DomainEvent::MaterialRegistered(material.clone()),
                &facts,
                &[&material],
                &shares,
                None
            ),
            N::None
        );
        let private_session =
            DomainEvent::AiSession(crate::ai_session::AiSessionEvent::QuestionBudgetExhausted {
                session_id: Uuid::from_u128(400),
            });
        let owner_facts = Some(SessionNotificationFacts {
            owner,
            expert_recipient: None,
        });
        assert_eq!(
            notification_decision(owner, &private_session, &facts, &[], &[], owner_facts),
            N::None
        );
        facts.members.insert(owner);
        assert_eq!(
            notification_decision(owner, &private_session, &facts, &[], &[], owner_facts),
            N::AiSession
        );
        assert_eq!(
            notification_decision(recipient, &private_session, &facts, &[], &[], owner_facts),
            N::None
        );
        assert_eq!(
            notification_decision(owner, &private_session, &facts, &[], &[], None),
            N::None
        );
    }

    fn expert_facts(members: &[u128], related: &[u128]) -> TopicAccessFacts {
        TopicAccessFacts {
            topic_id: Uuid::from_u128(900),
            members: members.iter().map(|id| Uuid::from_u128(*id)).collect(),
            related: related.iter().map(|id| Uuid::from_u128(*id)).collect(),
            version: 4,
        }
    }

    #[test]
    fn expert_request_is_visible_only_to_the_requester_and_a_current_related_recipient() {
        let (requester, recipient, other) =
            (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let decide = |principal: Uuid, facts: &TopicAccessFacts| {
            decide_access(
                principal,
                AccessTarget::ExpertRequest {
                    topic: facts,
                    requester,
                    recipient,
                },
            )
        };
        let current = expert_facts(&[1, 2, 3], &[2]);
        assert_eq!(decide(requester, &current), AccessDecision::Allow);
        assert_eq!(decide(recipient, &current), AccessDecision::Allow);
        assert_eq!(
            decide(other, &current),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
        // The recipient is no longer related: the request disappears for them.
        assert_eq!(
            decide(recipient, &expert_facts(&[1, 2, 3], &[])),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
        // The recipient left the topic.
        assert_eq!(
            decide(recipient, &expert_facts(&[1, 3], &[2])),
            AccessDecision::Deny(AccessDenial::TopicMembership)
        );
        // The requester left: the recipient no longer sees it; neither does the requester.
        assert_eq!(
            decide(recipient, &expert_facts(&[2, 3], &[2])),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
        assert_eq!(
            decide(requester, &expert_facts(&[2, 3], &[2])),
            AccessDecision::Deny(AccessDenial::TopicMembership)
        );
        // A request addressed to oneself is never eligible for the recipient role.
        let self_addressed =
            |principal: Uuid| expert_request_visible(principal, &current, requester, requester);
        assert!(self_addressed(requester));
        assert!(!self_addressed(other));
        assert!(expert_request_visible(
            recipient, &current, requester, recipient
        ));
        assert!(!expert_request_visible(
            other, &current, requester, recipient
        ));
    }

    #[test]
    fn expert_request_notifications_reach_only_the_owner_and_the_dispatched_recipient() {
        use crate::ai_session::AiSessionEvent as E;
        use NotificationDecision as N;
        let (owner, recipient, other) =
            (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let session_id = Uuid::from_u128(400);
        let request_id = Uuid::from_u128(500);
        let dispatched = DomainEvent::AiSession(E::ExpertRequestDispatched {
            session_id,
            request_id,
        });
        let recorded = DomainEvent::AiSession(E::ExpertRequestRecorded {
            session_id,
            owner_id: owner,
            request_id,
            topic_id: Uuid::from_u128(900),
            recipient_id: recipient,
            question: crate::topic::ContentRef {
                content_id: Uuid::from_u128(600),
                version: 1,
            },
            reason: crate::topic::ContentRef {
                content_id: Uuid::from_u128(601),
                version: 1,
            },
            scope: crate::ai_session::ExpertRequestScope::Recipient,
            context_topic_version: 4,
            source_turn_id: Uuid::from_u128(43),
        });
        let debited = DomainEvent::AiSession(E::QuestionBudgetExhausted { session_id });
        let facts = |expert_recipient| {
            Some(SessionNotificationFacts {
                owner,
                expert_recipient,
            })
        };
        let current = expert_facts(&[1, 2, 3], &[2]);
        let decide = |principal, event: &DomainEvent, topic: &TopicAccessFacts, recipient| {
            notification_decision(principal, event, topic, &[], &[], facts(recipient))
        };
        assert_eq!(
            decide(owner, &dispatched, &current, Some(recipient)),
            N::AiSession
        );
        assert_eq!(
            decide(recipient, &dispatched, &current, Some(recipient)),
            N::ExpertRequest
        );
        assert_eq!(
            decide(other, &dispatched, &current, Some(recipient)),
            N::None
        );
        assert_eq!(decide(recipient, &dispatched, &current, None), N::None);
        assert_eq!(
            decide(recipient, &dispatched, &current, Some(other)),
            N::None
        );
        assert_eq!(
            decide(recipient, &recorded, &current, Some(recipient)),
            N::None
        );
        assert_eq!(
            decide(recipient, &debited, &current, Some(recipient)),
            N::None
        );
        // Revocation: not related any more, removed, or the requester removed.
        assert_eq!(
            decide(
                recipient,
                &dispatched,
                &expert_facts(&[1, 2, 3], &[]),
                Some(recipient)
            ),
            N::None
        );
        assert_eq!(
            decide(
                recipient,
                &dispatched,
                &expert_facts(&[1, 3], &[2]),
                Some(recipient)
            ),
            N::None
        );
        assert_eq!(
            decide(
                recipient,
                &dispatched,
                &expert_facts(&[2, 3], &[2]),
                Some(recipient)
            ),
            N::None
        );
    }

    #[test]
    fn expert_exchange_notifications_reach_only_the_two_parties_by_current_facts() {
        use crate::expert_exchange::ExpertExchangeEvent as X;
        use NotificationDecision as N;
        let (requester, expert, other, outsider) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let (request_id, topic_id) = (Uuid::from_u128(500), Uuid::from_u128(900));
        let content = crate::topic::ContentRef {
            content_id: Uuid::from_u128(600),
            version: 1,
        };
        let answered = DomainEvent::ExpertExchange(X::ExpertAnswerRecorded {
            request_id,
            topic_id,
            requester_id: requester,
            responder_id: expert,
            answer: content.clone(),
            context_topic_version: 4,
        });
        let declined = DomainEvent::ExpertExchange(X::ExpertRequestDeclined {
            request_id,
            topic_id,
            requester_id: requester,
            responder_id: expert,
            note: None,
            context_topic_version: 4,
        });
        let answer_withdrawn = DomainEvent::ExpertExchange(X::ExpertAnswerWithdrawn {
            request_id,
            topic_id,
            requester_id: requester,
            responder_id: expert,
        });
        let request_withdrawn = DomainEvent::ExpertExchange(X::ExpertRequestWithdrawn {
            request_id,
            topic_id,
            requester_id: requester,
            recipient_id: expert,
        });
        let decide = |principal, event: &DomainEvent, topic: &TopicAccessFacts| {
            notification_decision(principal, event, topic, &[], &[], None)
        };
        let current = expert_facts(&[1, 2, 3], &[2]);
        for event in [&answered, &declined, &answer_withdrawn, &request_withdrawn] {
            assert_eq!(notification_topic(event), Some(topic_id));
            assert_eq!(decide(requester, event, &current), N::ExpertRequest);
            assert_eq!(decide(expert, event, &current), N::ExpertRequest);
            assert_eq!(decide(other, event, &current), N::None);
            assert_eq!(decide(outsider, event, &current), N::None);
            let mut elsewhere = current.clone();
            elsewhere.topic_id = Uuid::from_u128(901);
            assert_eq!(decide(requester, event, &elsewhere), N::None);
        }
        // The responder was removed: the requester no longer hears of a response.
        let removed = expert_facts(&[1, 3], &[]);
        for event in [&answered, &declined, &answer_withdrawn] {
            assert_eq!(decide(requester, event, &removed), N::None);
            assert_eq!(decide(expert, event, &removed), N::None);
        }
        // The responder lost relatedness: a given response still reaches the requester.
        let unrelated = expert_facts(&[1, 2, 3], &[]);
        assert_eq!(decide(requester, &answered, &unrelated), N::ExpertRequest);
        // A request withdrawal reaches only a recipient who can still read the request.
        assert_eq!(decide(expert, &request_withdrawn, &unrelated), N::None);
        assert_eq!(decide(expert, &request_withdrawn, &removed), N::None);
        assert_eq!(
            decide(requester, &request_withdrawn, &unrelated),
            N::ExpertRequest
        );
        // The requester was removed: nobody hears of the withdrawal.
        let requester_gone = expert_facts(&[2, 3], &[2]);
        assert_eq!(
            decide(requester, &request_withdrawn, &requester_gone),
            N::None
        );
        assert_eq!(decide(expert, &request_withdrawn, &requester_gone), N::None);
    }

    #[test]
    fn personal_notification_events_never_notify_or_attach_to_a_topic() {
        use crate::notification::{AttentionItemKey, NotificationDelivery, NotificationEvent};
        let owner = Uuid::from_u128(1);
        let topic_id = Uuid::from_u128(4);
        let facts = TopicAccessFacts {
            topic_id,
            members: [owner, Uuid::from_u128(2)].into_iter().collect(),
            related: [Uuid::from_u128(2)].into_iter().collect(),
            version: 1,
        };
        let events = [
            crate::DomainEvent::Notification(NotificationEvent::NotificationDeliverySet {
                person_id: owner,
                expert_requests: NotificationDelivery::DailySummary,
                changes_affecting_me: NotificationDelivery::Immediate,
            }),
            crate::DomainEvent::Notification(NotificationEvent::AttentionItemsMarkedRead {
                person_id: owner,
                item_keys: vec![AttentionItemKey([7; 32])],
            }),
        ];
        for event in &events {
            assert_eq!(notification_topic(event), None);
            for principal in [owner, Uuid::from_u128(2), Uuid::from_u128(99)] {
                assert_eq!(
                    notification_decision(principal, event, &facts, &[], &[], None),
                    NotificationDecision::None
                );
            }
        }
    }

    #[test]
    fn personal_records_and_notifications_use_current_membership_and_explicit_visibility() {
        use crate::alignment::{AlignmentOutcome, AlignmentRecorded};
        use crate::stance::{StanceAudience, StancePosition, StanceRecorded};
        use crate::topic::{ContentRef, TopicKeyQuestionPosed};
        use crate::DomainEvent;
        use NotificationDecision as N;

        let owner = Uuid::from_u128(1);
        let peer = Uuid::from_u128(2);
        let outsider = Uuid::from_u128(3);
        let topic_id = Uuid::from_u128(4);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, peer].into_iter().collect(),
            related: [outsider].into_iter().collect(),
            version: 5,
        };
        let reason = ContentRef {
            content_id: Uuid::from_u128(6),
            version: 1,
        };
        let question = DomainEvent::TopicKeyQuestionPosed(TopicKeyQuestionPosed {
            schema_version: 1,
            topic_id,
            question_id: Uuid::from_u128(7),
            question: reason.clone(),
            posed_by: owner,
        });
        let alignment = DomainEvent::AlignmentRecorded(AlignmentRecorded {
            schema_version: 1,
            alignment_id: Uuid::from_u128(8),
            topic_id,
            member: owner,
            topic_version: 5,
            answers: vec![],
            reason: reason.clone(),
            outcome: AlignmentOutcome::Held,
            personal: None,
        });
        for (principal, private, shared) in [
            (owner, AccessDecision::Allow, AccessDecision::Allow),
            (
                peer,
                AccessDecision::Deny(AccessDenial::PrivateOwner),
                AccessDecision::Allow,
            ),
            (
                outsider,
                AccessDecision::Deny(AccessDenial::TopicMembership),
                AccessDecision::Deny(AccessDenial::TopicMembership),
            ),
        ] {
            for (members_can_read, expected) in [(false, private), (true, shared)] {
                assert_eq!(
                    decide_access(
                        principal,
                        AccessTarget::PersonalRecord {
                            topic: &facts,
                            owner,
                            members_can_read,
                        },
                    ),
                    expected
                );
            }
            assert_eq!(
                notification_decision(principal, &alignment, &facts, &[], &[], None),
                if private == AccessDecision::Allow {
                    N::Understanding
                } else {
                    N::None
                }
            );
            assert_eq!(
                notification_decision(principal, &question, &facts, &[], &[], None),
                if shared == AccessDecision::Allow {
                    N::Topic
                } else {
                    N::None
                }
            );
            for audience in [StanceAudience::Holder, StanceAudience::TopicMembers] {
                let stance = DomainEvent::StanceRecorded(StanceRecorded {
                    schema_version: 1,
                    stance_id: Uuid::from_u128(9),
                    topic_id,
                    member: owner,
                    topic_version: 5,
                    position: StancePosition::Undecided,
                    reason: reason.clone(),
                    audience,
                });
                let expected = if audience == StanceAudience::Holder {
                    private
                } else {
                    shared
                };
                assert_eq!(notification_topic(&stance), Some(topic_id));
                assert_eq!(
                    notification_decision(principal, &stance, &facts, &[], &[], None),
                    if expected == AccessDecision::Allow {
                        N::Understanding
                    } else {
                        N::None
                    }
                );
            }
        }
        assert_eq!(notification_topic(&question), Some(topic_id));
        assert_eq!(notification_topic(&alignment), Some(topic_id));
        evolve_topic_access(&mut facts, &question, 6);
        assert_eq!(facts.version, 6);
        evolve_topic_access(&mut facts, &alignment, 1);
        assert_eq!(facts.version, 6);
        facts.members.remove(&owner);
        assert_eq!(
            notification_decision(owner, &alignment, &facts, &[], &[], None),
            N::None
        );
        assert_eq!(
            decide_access(
                owner,
                AccessTarget::PersonalRecord {
                    topic: &facts,
                    owner,
                    members_can_read: true,
                },
            ),
            AccessDecision::Deny(AccessDenial::TopicMembership)
        );
    }

    #[test]
    fn statement_reasons_require_current_membership_and_explicit_related_audience() {
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let ordinary_member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let mut facts = TopicAccessFacts {
            topic_id: Uuid::from_u128(5),
            members: [owner, related, ordinary_member].into(),
            related: [related, outsider].into(),
            version: 7,
        };
        for (principal, private, shared) in [
            (owner, true, true),
            (related, false, true),
            (ordinary_member, false, false),
            (outsider, false, false),
        ] {
            for (related_can_read, expected) in [(false, private), (true, shared)] {
                assert_eq!(
                    decide_access(
                        principal,
                        AccessTarget::StatementReason {
                            topic: &facts,
                            owner,
                            related_can_read
                        },
                    ) == AccessDecision::Allow,
                    expected
                );
            }
        }
        facts.related.remove(&related);
        assert_eq!(
            decide_access(
                related,
                AccessTarget::StatementReason {
                    topic: &facts,
                    owner,
                    related_can_read: true,
                }
            ),
            AccessDecision::Deny(AccessDenial::PrivateOwner)
        );
        facts.members.remove(&owner);
        for related_can_read in [false, true] {
            assert_eq!(
                decide_access(
                    owner,
                    AccessTarget::StatementReason {
                        topic: &facts,
                        owner,
                        related_can_read,
                    }
                ),
                AccessDecision::Deny(AccessDenial::TopicMembership)
            );
        }
    }

    #[test]
    fn agreement_notifications_include_members_not_private_reasons_or_topic_versions() {
        use crate::agreement::{
            decision_stream_id, DecisionOfficialized, DecisionPosition, DecisionProposed,
            DecisionRevised, DecisionStatementRecorded, OfficialAgreement, StatementAudience,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let ordinary_member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let decision_id = decision_stream_id(topic_id);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, ordinary_member].into(),
            related: [owner, related, outsider].into(),
            version: 7,
        };
        let reason = ContentRef {
            content_id: Uuid::from_u128(6),
            version: 1,
        };
        let events = [
            DomainEvent::DecisionProposed(DecisionProposed {
                schema_version: 1,
                decision_id,
                topic_id,
                topic_version: 7,
                wording: reason.clone(),
                conditions: None,
                uncertainty: None,
                proposed_by: owner,
                premises: None,
            }),
            DomainEvent::DecisionRevised(DecisionRevised {
                schema_version: 1,
                decision_id,
                topic_id,
                topic_version: 7,
                wording_version: 2,
                wording: reason.clone(),
                conditions: None,
                uncertainty: None,
                reason: reason.clone(),
                revised_by: owner,
                premises: None,
            }),
            DomainEvent::DecisionStatementRecorded(DecisionStatementRecorded {
                schema_version: 1,
                statement_id: Uuid::from_u128(8),
                decision_id,
                topic_id,
                member: owner,
                wording_version: 2,
                topic_version: 7,
                position: DecisionPosition::Hold,
                reason: reason.clone(),
                audience: StatementAudience::Holder,
            }),
            // Officialization reaches every current member, related or not.
            DomainEvent::DecisionOfficialized(DecisionOfficialized {
                schema_version: 1,
                official_version: 1,
                decision_id,
                topic_id,
                wording_version: 2,
                topic_version: 7,
                wording: reason,
                conditions: None,
                uncertainty: None,
                agreements: vec![OfficialAgreement {
                    member: related,
                    statement_id: Uuid::from_u128(9),
                }],
                officialized_by: related,
            }),
        ];
        for event in events {
            assert_eq!(notification_topic(&event), Some(topic_id));
            for principal in [owner, related, ordinary_member] {
                assert_eq!(
                    notification_decision(principal, &event, &facts, &[], &[], None),
                    NotificationDecision::Agreement
                );
            }
            assert_eq!(
                notification_decision(outsider, &event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            let mut unrelated_topic = facts.clone();
            unrelated_topic.topic_id = Uuid::from_u128(99);
            assert_eq!(
                notification_decision(owner, &event, &unrelated_topic, &[], &[], None),
                NotificationDecision::None
            );
            evolve_topic_access(&mut facts, &event, 100);
            assert_eq!(facts.version, 7);
            let mut revoked = facts.clone();
            revoked.members.remove(&owner);
            assert_eq!(
                notification_decision(owner, &event, &revoked, &[], &[], None),
                NotificationDecision::None
            );
        }
    }

    #[test]
    fn execution_notifications_reach_current_members_of_that_topic_only() {
        use crate::execution::{
            execution_stream_id, ExecutionCompleted, ExecutionEvent as X, ExecutionJudgment,
            ExecutionJudgmentHeld, ExecutionJudgmentStated, ExecutionProgressRecorded,
            ExecutionRegistered, HeldStatement, Reversibility,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let ordinary_member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let execution_id = Uuid::from_u128(6);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, ordinary_member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let note = ContentRef {
            content_id: Uuid::from_u128(8),
            version: 1,
        };
        let events = [
            X::ExecutionRegistered(ExecutionRegistered {
                execution_id,
                number: 1,
                topic_id,
                topic_version: 7,
                registered_by: related,
                name: note.clone(),
                description: note.clone(),
                assignee: related,
                official_version: 1,
                official_event_id: Uuid::from_u128(9),
                reversibility: Reversibility::Unclassified,
            }),
            X::ExecutionProgressRecorded(ExecutionProgressRecorded {
                execution_id,
                topic_id,
                recorded_by: related,
                note: note.clone(),
            }),
            X::ExecutionCompleted(ExecutionCompleted {
                execution_id,
                topic_id,
                completed_by: related,
                note: note.clone(),
            }),
            X::ExecutionJudgmentStated(ExecutionJudgmentStated {
                execution_id,
                topic_id,
                topic_version: 7,
                round: 1,
                judge: owner,
                judgment: ExecutionJudgment::Stop,
                reason: note.clone(),
                conditions: None,
                review_condition: note,
            }),
            X::ExecutionJudgmentHeld(ExecutionJudgmentHeld {
                execution_id,
                topic_id,
                topic_version: 7,
                round: 1,
                judgment: ExecutionJudgment::Stop,
                statements: vec![HeldStatement {
                    judge: owner,
                    statement_id: Uuid::from_u128(10),
                }],
            }),
        ];
        assert_ne!(execution_stream_id(topic_id), topic_id);
        for event in events {
            let event = DomainEvent::Execution(event);
            assert_eq!(notification_topic(&event), Some(topic_id));
            // Related or not, every current member receives the content-free kind.
            for principal in [owner, related, ordinary_member] {
                assert_eq!(
                    notification_decision(principal, &event, &facts, &[], &[], None),
                    NotificationDecision::Execution
                );
            }
            assert_eq!(
                notification_decision(outsider, &event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            let mut other_topic = facts.clone();
            other_topic.topic_id = Uuid::from_u128(99);
            assert_eq!(
                notification_decision(owner, &event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // Execution events never move the topic version.
            evolve_topic_access(&mut facts, &event, 100);
            assert_eq!(facts.version, 7);
            let mut removed = facts.clone();
            removed.members.remove(&ordinary_member);
            assert_eq!(
                notification_decision(ordinary_member, &event, &removed, &[], &[], None),
                NotificationDecision::None
            );
        }
    }

    #[test]
    fn reconsideration_notifications_reach_current_members_of_that_topic_only() {
        use crate::agreement::reconsideration::{
            NoChangeConfirmation, NoChangeConfirmed, ReconsiderationClosed,
            ReconsiderationEvent as R, ReconsiderationOpened,
        };
        use crate::agreement::{decision_stream_id, official_stream_id};
        use crate::cause::{ChangeCause, ChangeCauseKind, ChangeTarget};
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let ordinary_member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, ordinary_member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let events = [
            R::ReconsiderationOpened(ReconsiderationOpened {
                reconsideration: 1,
                topic_id,
                decision_id: decision_stream_id(topic_id),
                official_version: 1,
                official_event_id: Uuid::from_u128(6),
                agreed_topic_version: 6,
                topic_version: 7,
                causes: vec![ChangeCause {
                    kind: ChangeCauseKind::MaterialRevised,
                    target: ChangeTarget::Material {
                        id: Uuid::from_u128(8),
                    },
                    event_id: Uuid::from_u128(9),
                }],
            }),
            R::NoChangeConfirmed(NoChangeConfirmed {
                reconsideration: 1,
                topic_id,
                topic_version: 7,
                member: related,
                reason: ContentRef {
                    content_id: Uuid::from_u128(10),
                    version: 1,
                },
            }),
            R::ReconsiderationClosed(ReconsiderationClosed {
                reconsideration: 1,
                topic_id,
                topic_version: 7,
                confirmations: vec![NoChangeConfirmation {
                    member: related,
                    confirmation_id: Uuid::from_u128(11),
                }],
            }),
        ];
        assert_ne!(official_stream_id(topic_id), topic_id);
        for event in events {
            let event = DomainEvent::Reconsideration(event);
            assert_eq!(notification_topic(&event), Some(topic_id));
            // Related or not, every current member receives the content-free kind.
            for principal in [owner, related, ordinary_member] {
                assert_eq!(
                    notification_decision(principal, &event, &facts, &[], &[], None),
                    NotificationDecision::Agreement
                );
            }
            assert_eq!(
                notification_decision(outsider, &event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            let mut other_topic = facts.clone();
            other_topic.topic_id = Uuid::from_u128(99);
            assert_eq!(
                notification_decision(owner, &event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // Reconsideration events never move the topic version.
            evolve_topic_access(&mut facts, &event, 100);
            assert_eq!(facts.version, 7);
            let mut removed = facts.clone();
            removed.members.remove(&ordinary_member);
            assert_eq!(
                notification_decision(ordinary_member, &event, &removed, &[], &[], None),
                NotificationDecision::None
            );
        }
    }

    #[test]
    fn scope_objection_notifications_reach_current_members_of_that_topic_only() {
        use crate::topic::scope_objection::{
            scope_objection_stream_id, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionEvent as S,
            ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved, ScopeOutcome,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let objector = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, objector].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let note = ContentRef {
            content_id: Uuid::from_u128(8),
            version: 1,
        };
        let events = [
            S::ScopeObjectionRaised(ScopeObjectionRaised {
                objection: 1,
                objection_id: Uuid::from_u128(6),
                topic_id,
                topic_version: 7,
                objector,
                impact: note.clone(),
                reason: note.clone(),
            }),
            S::ScopeObjectionJudged(ScopeObjectionJudged {
                objection: 1,
                topic_id,
                topic_version: 7,
                party: related,
                judgment: ScopeJudgment::Reject,
                reason: note,
            }),
            S::ScopeObjectionResolved(ScopeObjectionResolved {
                objection: 1,
                topic_id,
                topic_version: 7,
                outcome: ScopeOutcome::Rejected,
                judgments: vec![ScopeJudgmentRef {
                    party: related,
                    judgment_id: Uuid::from_u128(9),
                }],
            }),
        ];
        assert_ne!(scope_objection_stream_id(topic_id), topic_id);
        for event in events {
            let event = DomainEvent::ScopeObjection(event);
            assert_eq!(notification_topic(&event), Some(topic_id));
            // Related or not, every current member receives the content-free kind.
            for principal in [owner, related, objector] {
                assert_eq!(
                    notification_decision(principal, &event, &facts, &[], &[], None),
                    NotificationDecision::ParticipationScope
                );
            }
            assert_eq!(
                notification_decision(outsider, &event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            let mut other_topic = facts.clone();
            other_topic.topic_id = Uuid::from_u128(99);
            assert_eq!(
                notification_decision(owner, &event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // Objection events never move the topic version or the related set.
            evolve_topic_access(&mut facts, &event, 100);
            assert_eq!(facts.version, 7);
            assert_eq!(facts.related, [owner, related].into());
            let mut removed = facts.clone();
            removed.members.remove(&objector);
            assert_eq!(
                notification_decision(objector, &event, &removed, &[], &[], None),
                NotificationDecision::None
            );
        }
    }

    #[test]
    fn client_relay_notifications_reach_current_members_of_that_topic_only() {
        use crate::claim::MaterialCitation;
        use crate::client_relay::{
            client_relay_stream_id, ClientChannel, ClientContextTarget, ClientNoResponseRecorded,
            ClientQuestionPosed, ClientQuestionRelayed, ClientRelayEvent as R, ClientReviewOutcome,
            ClientReviewRecorded, ClientReviewReplaces, ClientStatementCorrected,
            ClientStatementKind, ClientStatementRecorded, RelayedOfficialStanding,
            ResultReviewRelayed,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let text = ContentRef {
            content_id: Uuid::from_u128(8),
            version: 1,
        };
        let events = [
            R::ClientQuestionPosed(ClientQuestionPosed {
                question: 1,
                topic_id,
                topic_version: 7,
                author: member,
                body: text.clone(),
            }),
            R::ClientStatementRecorded(ClientStatementRecorded {
                statement: 1,
                statement_id: Uuid::from_u128(6),
                topic_id,
                topic_version: 7,
                kind: ClientStatementKind::Answer { question: 1 },
                quote: text.clone(),
                speaker: text.clone(),
                channel: ClientChannel::Email,
                source_time_micros: 0,
                recorder: owner,
                changes: None,
                supersedes: None,
            }),
            R::ClientStatementCorrected(ClientStatementCorrected {
                statement: 1,
                statement_id: Uuid::from_u128(6),
                topic_id,
                topic_version: 7,
                version: 2,
                quote: text.clone(),
                speaker: text.clone(),
                channel: ClientChannel::Call,
                source_time_micros: 0,
                reason: text.clone(),
                corrected_by: owner,
            }),
            R::ClientQuestionRelayed(ClientQuestionRelayed {
                relay: 1,
                question: 1,
                topic_id,
                topic_version: 7,
                channel: ClientChannel::Email,
                relayed_on_micros: 0,
                relayer: member,
            }),
            R::ClientNoResponseRecorded(ClientNoResponseRecorded {
                no_response: 1,
                question: 1,
                relay: 1,
                topic_id,
                topic_version: 7,
                checked_on_micros: 0,
                reason: text.clone(),
                recorder: related,
            }),
            R::ResultReviewRelayed(ResultReviewRelayed {
                result_relay: 1,
                topic_id,
                topic_version: 7,
                official_event_id: Uuid::from_u128(9),
                official_version: 1,
                wording_version: 1,
                official_topic_version: 6,
                standing: RelayedOfficialStanding::UnderReconsideration {
                    reconsideration: 1,
                    since_topic_version: 7,
                },
                channel: ClientChannel::Meeting,
                relayed_on_micros: 0,
                relayer: member,
            }),
            R::ClientReviewRecorded(ClientReviewRecorded {
                review: 1,
                review_id: Uuid::from_u128(10),
                topic_id,
                topic_version: 7,
                result_relay: 1,
                official_version: 1,
                outcome: ClientReviewOutcome::Accepted,
                quote: text.clone(),
                speaker: text.clone(),
                channel: ClientChannel::Email,
                source_time_micros: 0,
                evidence: Some(MaterialCitation {
                    material_id: Uuid::from_u128(11),
                    version: 1,
                }),
                replaces: None,
                changes: None,
                recorder: member,
            }),
            R::ClientReviewRecorded(ClientReviewRecorded {
                review: 2,
                review_id: Uuid::from_u128(12),
                topic_id,
                topic_version: 7,
                result_relay: 1,
                official_version: 1,
                outcome: ClientReviewOutcome::ChangeRequested,
                quote: text.clone(),
                speaker: text.clone(),
                channel: ClientChannel::Call,
                source_time_micros: 0,
                evidence: None,
                replaces: Some(ClientReviewReplaces::Correction {
                    review: 1,
                    reason: text,
                }),
                changes: Some(vec![ClientContextTarget::Decision {
                    id: Uuid::from_u128(13),
                    version: 1,
                }]),
                recorder: member,
            }),
        ];
        assert_ne!(client_relay_stream_id(topic_id), topic_id);
        for event in events {
            let event = DomainEvent::ClientRelay(event);
            assert_eq!(notification_topic(&event), Some(topic_id));
            // Related or not, every current member receives the content-free kind.
            for principal in [owner, related, member] {
                assert_eq!(
                    notification_decision(principal, &event, &facts, &[], &[], None),
                    NotificationDecision::ClientRelay
                );
            }
            assert_eq!(
                notification_decision(outsider, &event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            let mut other_topic = facts.clone();
            other_topic.topic_id = Uuid::from_u128(99);
            assert_eq!(
                notification_decision(owner, &event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // Client relay events never move the topic version or the related set.
            evolve_topic_access(&mut facts, &event, 100);
            assert_eq!(facts.version, 7);
            assert_eq!(facts.related, [owner, related].into());
            let mut removed = facts.clone();
            removed.members.remove(&member);
            assert_eq!(
                notification_decision(member, &event, &removed, &[], &[], None),
                NotificationDecision::None
            );
        }
    }
    #[test]
    fn generated_artifact_notifications_reach_current_members_of_that_topic_only() {
        use crate::artifact::generated::{
            generated_artifact_stream_id, DraftGenerated, DraftSection, GeneratedArtifactEvent,
            GeneratedArtifactKind, LineageEntry, LineageSource,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let reference = ContentRef {
            content_id: Uuid::from_u128(8),
            version: 1,
        };
        let event = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(
            DraftGenerated {
                topic_id,
                version: 1,
                kind: GeneratedArtifactKind::Prd,
                generated_by: member,
                generated_topic_version: 7,
                official_event_id: Uuid::from_u128(9),
                official_version: 1,
                wording_version: 1,
                official_topic_version: 6,
                body: reference.clone(),
                lineage: vec![LineageEntry {
                    section: DraftSection::OfficialDecision,
                    source: LineageSource::OfficialWording,
                    event_id: Uuid::from_u128(9),
                    content: Some(reference),
                    source_id: None,
                    related_id: None,
                    version: None,
                    state: None,
                    member: None,
                    statement: None,
                }],
            },
        ));
        assert_ne!(generated_artifact_stream_id(topic_id), topic_id);
        assert_eq!(notification_topic(&event), Some(topic_id));
        // Related or not, every current member gets the content-free kind.
        for principal in [owner, related, member] {
            assert_eq!(
                notification_decision(principal, &event, &facts, &[], &[], None),
                NotificationDecision::Artifact
            );
        }
        assert_eq!(
            notification_decision(outsider, &event, &facts, &[], &[], None),
            NotificationDecision::None
        );
        let mut other_topic = facts.clone();
        other_topic.topic_id = Uuid::from_u128(99);
        assert_eq!(
            notification_decision(owner, &event, &other_topic, &[], &[], None),
            NotificationDecision::None
        );
        // A removed member is no longer told.
        let mut removed = facts.clone();
        removed.members.remove(&member);
        assert_eq!(
            notification_decision(member, &event, &removed, &[], &[], None),
            NotificationDecision::None
        );
        // Generating never moves the topic version or the related set.
        evolve_topic_access(&mut facts, &event, 100);
        assert_eq!(facts.version, 7);
        assert_eq!(facts.related, [owner, related].into());
        // The update and the official mark use the same content-free kind,
        // for the same members only.
        let mark =
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::ArtifactVersionOfficialMarked(
                crate::artifact::generated::ArtifactVersionOfficialMarked {
                    topic_id,
                    kind: GeneratedArtifactKind::Prd,
                    version: 1,
                    marked_by: owner,
                    marked_topic_version: 7,
                },
            ));
        assert_eq!(notification_topic(&mark), Some(topic_id));
        for principal in [owner, related, member] {
            assert_eq!(
                notification_decision(principal, &mark, &facts, &[], &[], None),
                NotificationDecision::Artifact
            );
        }
        assert_eq!(
            notification_decision(outsider, &mark, &facts, &[], &[], None),
            NotificationDecision::None
        );
        assert_eq!(
            notification_decision(member, &mark, &removed, &[], &[], None),
            NotificationDecision::None
        );
        evolve_topic_access(&mut facts, &mark, 101);
        assert_eq!((facts.version, facts.related.len()), (7, 2));
    }

    #[test]
    fn concept_notifications_reach_current_members_of_that_topic_only() {
        use crate::concept::{
            concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource, MeaningAdded,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(n),
            version: 1,
        };
        let created = DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id,
            topic_version: 7,
            concept: 1,
            meaning: 1,
            version: 1,
            term: reference(8),
            text: reference(9),
            author: member,
            // A private source reference never changes who is told.
            sources: vec![ConceptSource::Material {
                material_id: Uuid::from_u128(10),
                version: 1,
            }],
        }));
        let added = DomainEvent::Concept(ConceptEvent::MeaningAdded(MeaningAdded {
            topic_id,
            topic_version: 7,
            concept: 1,
            meaning: 2,
            version: 1,
            text: reference(11),
            author: owner,
            sources: Vec::new(),
        }));
        assert_ne!(concept_stream_id(topic_id), topic_id);
        let mut removed = facts.clone();
        removed.members.remove(&member);
        let mut other_topic = facts.clone();
        other_topic.topic_id = Uuid::from_u128(99);
        for event in [&created, &added] {
            assert_eq!(notification_topic(event), Some(topic_id));
            // Related or not, every current member gets the content-free kind.
            for principal in [owner, related, member] {
                assert_eq!(
                    notification_decision(principal, event, &facts, &[], &[], None),
                    NotificationDecision::Concept
                );
            }
            assert_eq!(
                notification_decision(outsider, event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            assert_eq!(
                notification_decision(owner, event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // A removed member is no longer told, even about their own write.
            assert_eq!(
                notification_decision(member, event, &removed, &[], &[], None),
                NotificationDecision::None
            );
            // Recording a concept never moves the topic version or the related set.
            evolve_topic_access(&mut facts, event, 100);
            assert_eq!((facts.version, facts.related.len()), (7, 2));
        }
    }

    #[test]
    fn delivery_notifications_reach_current_members_of_that_topic_only() {
        use crate::delivery::{
            delivery_stream_id, DeliveryEvent, ExportedItem, HandoffDeliveryConfirmed,
            HandoffExported, HandoffRedeliveryLinked,
        };
        use crate::topic::ContentRef;
        use crate::DomainEvent;
        let owner = Uuid::from_u128(1);
        let related = Uuid::from_u128(2);
        let member = Uuid::from_u128(3);
        let outsider = Uuid::from_u128(4);
        let topic_id = Uuid::from_u128(5);
        let mut facts = TopicAccessFacts {
            topic_id,
            members: [owner, related, member].into(),
            related: [owner, related].into(),
            version: 7,
        };
        let reference = |n: u128| ContentRef {
            content_id: Uuid::from_u128(n),
            version: 1,
        };
        let sha = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
        let exported = DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
            export: 1,
            topic_id,
            exported_by: member,
            topic_version: 7,
            schema_version: 1,
            bundle_sha256: sha.to_owned(),
            bundle: reference(8),
            target: reference(9),
            purpose: reference(10),
            items: vec![ExportedItem::Relation {
                relation: 1,
                version: 1,
            }],
            inputs: Vec::new(),
        }));
        let delivered = DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(
            HandoffDeliveryConfirmed {
                delivery: 1,
                export: 1,
                export_event_id: Uuid::from_u128(11),
                topic_id,
                bundle_sha256: sha.to_owned(),
                confirmed_by: owner,
                delivered_on_micros: 1_719_360_000_000_000,
                topic_version: 7,
            },
        ));
        let linked = DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(
            HandoffRedeliveryLinked {
                topic_id,
                topic_version: 7,
                export: 2,
                previous_export: 1,
                previous_bundle_sha256: sha.to_owned(),
                linked_by: member,
            },
        ));
        assert_ne!(delivery_stream_id(topic_id), topic_id);
        let mut removed = facts.clone();
        removed.members.remove(&member);
        let mut other_topic = facts.clone();
        other_topic.topic_id = Uuid::from_u128(99);
        let before = facts.clone();
        for event in [&exported, &delivered, &linked] {
            assert_eq!(notification_topic(event), Some(topic_id));
            // Related or not, every current member gets the content-free kind.
            for principal in [owner, related, member] {
                assert_eq!(
                    notification_decision(principal, event, &facts, &[], &[], None),
                    NotificationDecision::Delivery
                );
            }
            assert_eq!(
                notification_decision(outsider, event, &facts, &[], &[], None),
                NotificationDecision::None
            );
            assert_eq!(
                notification_decision(owner, event, &other_topic, &[], &[], None),
                NotificationDecision::None
            );
            // A removed member is no longer told, even about their own export.
            assert_eq!(
                notification_decision(member, event, &removed, &[], &[], None),
                NotificationDecision::None
            );
            // Exporting or delivering never moves the topic version, the
            // members or the related set.
            evolve_topic_access(&mut facts, event, 100);
            assert_eq!(facts, before);
            assert_eq!((facts.version, facts.related.len()), (7, 2));
        }
    }

    fn allowed_facts() -> ExternalShareFacts {
        ExternalShareFacts {
            member: true,
            common_visible: true,
            readable: true,
            stale: None,
            lineage_missing: None,
            confirmed: true,
        }
    }

    #[test]
    fn external_share_priority_is_total_and_never_inferred_from_visibility() {
        use crate::delivery::{HandoffExclusion as X, LineageNeed, StaleKind};
        let allow = ExternalShareDecision::Allow;
        assert_eq!(external_share_decision(allowed_facts()), allow);
        let excluded = |facts| external_share_decision(facts);
        // A non-member learns nothing, whatever else is true.
        for confirmed in [false, true] {
            for common_visible in [false, true] {
                assert_eq!(
                    excluded(ExternalShareFacts {
                        member: false,
                        common_visible,
                        readable: false,
                        stale: Some(StaleKind::ReviewNeeded),
                        lineage_missing: Some(LineageNeed::BothConcepts),
                        confirmed,
                    }),
                    ExternalShareDecision::NotFound
                );
            }
        }
        // Every lower cause is outranked by the one above it.
        let worst = ExternalShareFacts {
            member: true,
            common_visible: false,
            readable: false,
            stale: Some(StaleKind::ChangedSinceChosen),
            lineage_missing: Some(LineageNeed::OfficialRecord),
            confirmed: false,
        };
        let ladder = [
            (worst, X::PrivateSource),
            (
                ExternalShareFacts {
                    common_visible: true,
                    ..worst
                },
                X::Unavailable,
            ),
            (
                ExternalShareFacts {
                    common_visible: true,
                    readable: true,
                    ..worst
                },
                X::Stale(StaleKind::ChangedSinceChosen),
            ),
            (
                ExternalShareFacts {
                    common_visible: true,
                    readable: true,
                    stale: None,
                    ..worst
                },
                X::LineageMissing(LineageNeed::OfficialRecord),
            ),
            (
                ExternalShareFacts {
                    common_visible: true,
                    readable: true,
                    stale: None,
                    lineage_missing: None,
                    ..worst
                },
                X::NotConfirmed,
            ),
        ];
        for (facts, exclusion) in ladder {
            assert_eq!(excluded(facts), ExternalShareDecision::Excluded(exclusion));
        }
        // Each single cause alone excludes, for the exact reason.
        for (facts, exclusion) in [
            (
                ExternalShareFacts {
                    common_visible: false,
                    ..allowed_facts()
                },
                X::PrivateSource,
            ),
            (
                ExternalShareFacts {
                    readable: false,
                    ..allowed_facts()
                },
                X::Unavailable,
            ),
            (
                ExternalShareFacts {
                    stale: Some(StaleKind::ReviewNeeded),
                    ..allowed_facts()
                },
                X::Stale(StaleKind::ReviewNeeded),
            ),
            (
                ExternalShareFacts {
                    lineage_missing: Some(LineageNeed::BothConcepts),
                    ..allowed_facts()
                },
                X::LineageMissing(LineageNeed::BothConcepts),
            ),
            (
                ExternalShareFacts {
                    confirmed: false,
                    ..allowed_facts()
                },
                X::NotConfirmed,
            ),
        ] {
            assert_eq!(excluded(facts), ExternalShareDecision::Excluded(exclusion));
        }
    }

    #[test]
    fn common_visible_materials_are_topic_members_materials_that_are_not_excluded() {
        use crate::source::{MaterialAudience, MaterialRegistered};
        let facts = TopicAccessFacts {
            topic_id: Uuid::from_u128(3),
            members: BTreeSet::from([Uuid::from_u128(1)]),
            related: BTreeSet::new(),
            version: 4,
        };
        let reference = crate::topic::ContentRef {
            content_id: Uuid::from_u128(200),
            version: 1,
        };
        let material = |topic: u128, audience| MaterialRegistered {
            schema_version: 1,
            material_id: Uuid::from_u128(50),
            topic_id: Uuid::from_u128(topic),
            title: reference.clone(),
            body: reference.clone(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: Uuid::from_u128(1),
            attachment: None,
            offline: None,
            connector: None,
        };
        assert!(material_common_visible(
            &facts,
            &material(3, MaterialAudience::TopicMembers),
            false
        ));
        assert!(!material_common_visible(
            &facts,
            &material(3, MaterialAudience::TopicMembers),
            true
        ));
        assert!(!material_common_visible(
            &facts,
            &material(3, MaterialAudience::Registrant),
            false
        ));
        assert!(!material_common_visible(
            &facts,
            &material(9, MaterialAudience::TopicMembers),
            false
        ));
        // A connector material is never common-visible, even when its
        // audience says `TopicMembers` (a state the validator keeps out).
        let mut connector = material(3, MaterialAudience::TopicMembers);
        connector.connector = Some(crate::source::ConnectorSource {
            kind: crate::source::ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference.clone(),
            boundary: crate::source::SourceBoundary::ConnectionInternal,
            collected_at_micros: 1,
            version: None,
            format: None,
            body_sha256: None,
            issue: None,
            revision: None,
            grant: None,
            git: None,
            conversation: None,
        });
        assert!(!material_common_visible(&facts, &connector, false));
        connector.audience = MaterialAudience::Registrant;
        assert!(!material_common_visible(&facts, &connector, false));
    }
}
