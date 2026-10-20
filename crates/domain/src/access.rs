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
    Evidence {
        topic: &'a TopicAccessFacts,
        private_owner: Option<Uuid>,
    },
    SharedEvidence {
        topic: &'a TopicAccessFacts,
        private_owner: Option<Uuid>,
        shared_recipients: &'a BTreeSet<Uuid>,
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
    };
    if !member {
        AccessDecision::Deny(AccessDenial::TopicMembership)
    } else if private_owner.is_some_and(|owner| owner != principal) {
        AccessDecision::Deny(AccessDenial::PrivateOwner)
    } else {
        AccessDecision::Allow
    }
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
                    && material.body.version == *version
                    && material_visible(sharer, topic, material, shares)
                    && (material.registered_by == sharer
                        || material_visible(principal, topic, material, shares))
            }),
        })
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
        crate::DomainEvent::TopicInvariantProposed(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        crate::DomainEvent::TopicInvariantRevised(e) if e.topic_id == facts.topic_id => {
            facts.version = version;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
