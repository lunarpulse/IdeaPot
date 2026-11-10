// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The sole application entry point for topic, session, and evidence access.

use std::sync::Arc;

use ideapot_domain::access::{decide_access, AccessDecision, AccessDenial, AccessTarget};

use crate::{ports::AccessReadPort, ContentRef, EventId, PortError, TopicAccessSnapshot, Uuid};
pub use ideapot_domain::access::NotificationDecision;

/// A turn is readable through its own session or an active, identity-matching
/// S-04 grant. A copied answer never grants access to its private session.
pub struct AnswerAccess;

impl AnswerAccess {
    pub fn readable_by(
        viewer: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        session: &crate::AiSessionView,
        turn: &crate::SessionTurn,
    ) -> bool {
        if session.state.topic_id != snapshot.access.facts.topic_id {
            return false;
        }
        if AccessService::<dyn AccessReadPort>::session_decision(
            viewer,
            &snapshot.access,
            session.state.owner_id,
        )
        .allowed
        {
            return true;
        }
        AccessService::<dyn AccessReadPort>::sharing_states(snapshot)
            .iter()
            .any(|state| {
                state.share.as_ref().is_some_and(|share| {
                    share.topic_id == session.state.topic_id
                        && share.sharer == session.state.owner_id
                        && matches!(&share.item, crate::SharedItem::Turn {
                            session_id, question, answer,
                        } if *session_id == session.state.session_id
                            && *question == turn.question_ref
                            && *answer == turn.answer_ref)
                }) && AccessService::<dyn AccessReadPort>::shared_item_visible(
                    viewer, snapshot, state,
                )
            })
    }
}

impl<P: crate::ports::WorkbenchReadPort + crate::ports::AiSessionReadPort + ?Sized>
    AccessService<P>
{
    /// One authoritative workbench snapshot per topic in the bounded page.
    pub async fn notifications(
        &self,
        principal: Uuid,
        events: &[crate::ports::realtime::SequencedEvent],
    ) -> Result<Vec<Option<(NotificationDecision, Uuid)>>, PortError> {
        let mut topics = std::collections::BTreeMap::new();
        let mut sessions = std::collections::BTreeMap::new();
        let mut recipients = std::collections::BTreeMap::new();
        let mut metadata = Vec::with_capacity(events.len());
        for sequenced in events {
            let recorded = &sequenced.recorded;
            let (topic_id, session_facts) = if let crate::DomainEvent::AiSession(event) =
                &recorded.event
            {
                let session = recorded.header.stream_id;
                if let std::collections::btree_map::Entry::Vacant(entry) = sessions.entry(session) {
                    entry.insert(self.reads.session_facts(session).await?);
                }
                let Some((state, _)) = &sessions[&session] else {
                    metadata.push(None);
                    continue;
                };
                // Only a dispatch can reach a recipient; the lookup reads the
                // recorded recipient id, never the request text.
                let expert_recipient = if let crate::AiSessionEvent::ExpertRequestDispatched {
                    request_id,
                    ..
                } = event
                {
                    let key = (session, *request_id);
                    if let std::collections::btree_map::Entry::Vacant(entry) = recipients.entry(key)
                    {
                        entry.insert(
                            self.reads
                                .expert_request_recipient(session, *request_id)
                                .await?,
                        );
                    }
                    recipients[&key]
                } else {
                    None
                };
                (
                    state.topic_id,
                    Some(ideapot_domain::access::SessionNotificationFacts {
                        owner: state.owner_id,
                        expert_recipient,
                    }),
                )
            } else {
                let Some(topic_id) = ideapot_domain::access::notification_topic(&recorded.event)
                else {
                    metadata.push(None);
                    continue;
                };
                (topic_id, None)
            };
            if let std::collections::btree_map::Entry::Vacant(entry) = topics.entry(topic_id) {
                entry.insert(self.reads.workbench_snapshot(topic_id).await?);
            }
            metadata.push(Some((topic_id, session_facts)));
        }
        let mut decisions = vec![None; events.len()];
        for (topic_id, snapshot) in topics {
            let Some(snapshot) = snapshot else {
                continue;
            };
            let shares = Self::sharing_states(&snapshot);
            let materials: Vec<_> = snapshot
                .events
                .iter()
                .filter_map(|recorded| match &recorded.event {
                    crate::DomainEvent::MaterialRegistered(material) => Some(material),
                    _ => None,
                })
                .collect();
            for (index, (sequenced, metadata)) in events.iter().zip(&metadata).enumerate() {
                let Some((event_topic, session)) = metadata else {
                    continue;
                };
                if *event_topic != topic_id {
                    continue;
                }
                let decision = ideapot_domain::access::notification_decision(
                    principal,
                    &sequenced.recorded.event,
                    &snapshot.access.facts,
                    &materials,
                    &shares,
                    *session,
                );
                decisions[index] =
                    (decision != NotificationDecision::None).then_some((decision, topic_id));
            }
        }
        Ok(decisions)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessResult {
    pub allowed: bool,
    pub authorization_position: crate::LedgerPosition,
    pub topic_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceCandidate {
    pub reference: ContentRef,
    pub topic_id: Uuid,
    pub private_owner: Option<Uuid>,
    pub shared_recipients: std::collections::BTreeSet<Uuid>,
    pub event_id: Option<EventId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceFilterResult {
    pub allowed: Vec<EvidenceCandidate>,
    pub excluded_count: u32,
    pub excluded_reason: String,
    pub authorization_position: crate::LedgerPosition,
}

pub struct AccessService<P: ?Sized> {
    reads: Arc<P>,
}
impl<P: AccessReadPort + ?Sized> AccessService<P> {
    pub fn new(reads: Arc<P>) -> Self {
        Self { reads }
    }

    /// Returns topic identifiers only after evaluating each candidate with the domain policy.
    pub async fn visible_topic_ids(&self, principal: Uuid) -> Result<Vec<Uuid>, PortError> {
        let snapshots = self.reads.topic_access_snapshots(principal).await?;
        Ok(snapshots
            .into_iter()
            .filter(|snapshot| {
                decide_access(principal, AccessTarget::Topic(&snapshot.facts))
                    == AccessDecision::Allow
            })
            .map(|snapshot| snapshot.facts.topic_id)
            .collect())
    }

    /// Missing and denied topic IDs intentionally produce the same result.
    pub async fn topic_access(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<Option<AccessResult>, PortError> {
        let Some(snapshot) = self.reads.topic_access_snapshot(topic_id).await? else {
            return Ok(None);
        };
        Ok(Some(Self::topic_decision(principal, &snapshot)))
    }

    /// Personal records share the central policy and current membership boundary.
    pub fn personal_record_visible(
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        owner: Uuid,
        members_can_read: bool,
    ) -> bool {
        decide_access(
            principal,
            AccessTarget::PersonalRecord {
                topic: &snapshot.access.facts,
                owner,
                members_can_read,
            },
        ) == AccessDecision::Allow
    }

    /// Statement reasons are private unless the central policy grants current related readers.
    pub fn statement_reason_visible(
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        owner: Uuid,
        related_can_read: bool,
    ) -> bool {
        decide_access(
            principal,
            AccessTarget::StatementReason {
                topic: &snapshot.access.facts,
                owner,
                related_can_read,
            },
        ) == AccessDecision::Allow
    }

    /// Session reads require both current topic membership and session ownership.
    pub async fn session_access(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        owner: Uuid,
    ) -> Result<Option<AccessResult>, PortError> {
        let Some(snapshot) = self.reads.topic_access_snapshot(topic_id).await? else {
            return Ok(None);
        };
        let allowed = decide_access(
            principal,
            AccessTarget::Session {
                topic: &snapshot.facts,
                owner,
            },
        ) == AccessDecision::Allow;
        Ok(Some(AccessResult {
            allowed,
            authorization_position: snapshot.authorization_position,
            topic_version: snapshot.facts.version,
        }))
    }

    /// Candidate evidence is accepted only when its entire declared scope is readable.
    pub async fn evidence_access(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        private_owner: Option<Uuid>,
    ) -> Result<Option<AccessResult>, PortError> {
        let Some(snapshot) = self.reads.topic_access_snapshot(topic_id).await? else {
            return Ok(None);
        };
        Ok(Some(Self::decide_evidence(
            principal,
            snapshot,
            private_owner,
        )))
    }
    /// Filters each evidence candidate against the same topic-facts snapshot.
    pub async fn filter_evidence(
        &self,
        principal: Uuid,
        candidates: Vec<EvidenceCandidate>,
    ) -> Result<EvidenceFilterResult, PortError> {
        let snapshots = self.reads.topic_access_snapshots(principal).await?;
        Ok(Self::filter_evidence_snapshot(
            principal, candidates, &snapshots,
        ))
    }

    pub fn filter_evidence_snapshot(
        principal: Uuid,
        candidates: Vec<EvidenceCandidate>,
        snapshots: &[TopicAccessSnapshot],
    ) -> EvidenceFilterResult {
        let authorization_position = snapshots
            .first()
            .map(|snapshot| snapshot.authorization_position)
            .unwrap_or_default();
        let mut allowed = Vec::with_capacity(candidates.len());
        let mut excluded_count = 0_u32;
        let mut topic_scope_excluded = false;
        let mut private_owner_excluded = false;
        for candidate in candidates {
            let snapshot = snapshots
                .iter()
                .find(|snapshot| snapshot.facts.topic_id == candidate.topic_id);
            let Some(snapshot) = snapshot else {
                excluded_count = excluded_count.saturating_add(1);
                topic_scope_excluded = true;
                continue;
            };
            match decide_access(
                principal,
                AccessTarget::SharedEvidence {
                    topic: &snapshot.facts,
                    private_owner: candidate.private_owner,
                    shared_recipients: &candidate.shared_recipients,
                },
            ) {
                AccessDecision::Allow => allowed.push(candidate),
                AccessDecision::Deny(AccessDenial::TopicMembership) => {
                    excluded_count = excluded_count.saturating_add(1);
                    topic_scope_excluded = true;
                }
                AccessDecision::Deny(AccessDenial::PrivateOwner) => {
                    excluded_count = excluded_count.saturating_add(1);
                    private_owner_excluded = true;
                }
            }
        }
        let excluded_reason = match (topic_scope_excluded, private_owner_excluded) {
            (false, false) => "none",
            (true, false) => "topic_access",
            (false, true) => "private_owner",
            (true, true) => "topic_access_and_private_owner",
        }
        .to_owned();
        EvidenceFilterResult {
            allowed,
            excluded_count,
            excluded_reason,
            authorization_position,
        }
    }

    pub fn topic_decision(principal: Uuid, snapshot: &TopicAccessSnapshot) -> AccessResult {
        let allowed =
            decide_access(principal, AccessTarget::Topic(&snapshot.facts)) == AccessDecision::Allow;
        AccessResult {
            allowed,
            authorization_position: snapshot.authorization_position,
            topic_version: snapshot.facts.version,
        }
    }
    pub fn session_decision(
        principal: Uuid,
        topic: &TopicAccessSnapshot,
        owner: Uuid,
    ) -> AccessResult {
        let allowed = decide_access(
            principal,
            AccessTarget::Session {
                topic: &topic.facts,
                owner,
            },
        ) == AccessDecision::Allow;
        AccessResult {
            allowed,
            authorization_position: topic.authorization_position,
            topic_version: topic.facts.version,
        }
    }

    /// Fold grants only from the authoritative workbench ledger snapshot.
    pub fn sharing_states(
        snapshot: &crate::WorkbenchSnapshot,
    ) -> Vec<ideapot_domain::sharing::ShareState> {
        let mut shares = std::collections::BTreeMap::new();
        for recorded in &snapshot.events {
            let id = match &recorded.event {
                crate::DomainEvent::ItemShared(event) => event.share_id,
                crate::DomainEvent::ShareStopped(event) => event.share_id,
                _ => continue,
            };
            ideapot_domain::sharing::evolve(shares.entry(id).or_default(), &recorded.event);
        }
        shares.into_values().collect()
    }

    pub fn material_visible(
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        material: &crate::MaterialRegistered,
    ) -> bool {
        ideapot_domain::access::material_visible(
            principal,
            &snapshot.access.facts,
            material,
            &Self::sharing_states(snapshot),
        )
    }

    /// Whether a material is a common-visible input (see
    /// `ideapot_domain::access::material_common_visible`); `excluded` is the
    /// application fold's withdrawn, access-lost or unconfirmed verdict.
    pub fn material_common_visible(
        snapshot: &crate::WorkbenchSnapshot,
        material: &crate::MaterialRegistered,
        excluded: bool,
    ) -> bool {
        ideapot_domain::access::material_common_visible(&snapshot.access.facts, material, excluded)
    }

    /// The request-scoped external sharing judgement of one item. Membership
    /// is decided here from the topic access facts; `facts.member` as given
    /// by the caller is ignored.
    pub fn external_share(
        principal: Uuid,
        topic: &TopicAccessSnapshot,
        facts: ideapot_domain::access::ExternalShareFacts,
    ) -> ideapot_domain::access::ExternalShareDecision {
        ideapot_domain::access::external_share_decision(
            ideapot_domain::access::ExternalShareFacts {
                member: Self::topic_decision(principal, topic).allowed,
                ..facts
            },
        )
    }

    /// The single policy for who may read a clarification request; every read,
    /// notification and requester-facing flag calls this with current facts.
    pub fn expert_request_visible(
        principal: Uuid,
        facts: &ideapot_domain::access::TopicAccessFacts,
        requester: Uuid,
        recipient: Uuid,
    ) -> bool {
        ideapot_domain::access::expert_request_visible(principal, facts, requester, recipient)
    }

    /// The single policy for who may read a recipient's response; every read,
    /// notification and requester-facing flag calls this with current facts.
    pub fn expert_response_visible(
        principal: Uuid,
        facts: &ideapot_domain::access::TopicAccessFacts,
        requester: Uuid,
        responder: Uuid,
    ) -> bool {
        ideapot_domain::access::expert_response_visible(principal, facts, requester, responder)
    }

    pub fn summary_inputs_visible(
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        sharer: Uuid,
        materials: &[crate::MaterialCitation],
    ) -> bool {
        let lineage: Vec<_> = materials
            .iter()
            .map(
                |citation| ideapot_domain::sharing::DerivativeInput::Material {
                    material_id: citation.material_id,
                    version: citation.version,
                },
            )
            .collect();
        let sources: Vec<_> = snapshot
            .events
            .iter()
            .filter_map(|recorded| match &recorded.event {
                crate::DomainEvent::MaterialRegistered(material) => Some(material),
                _ => None,
            })
            .collect();
        ideapot_domain::access::derivative_inputs_visible(
            principal,
            &snapshot.access.facts,
            sharer,
            &lineage,
            &sources,
            &Self::sharing_states(snapshot),
        )
    }

    pub fn shared_item_visible(
        principal: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
        state: &ideapot_domain::sharing::ShareState,
    ) -> bool {
        let materials: Vec<_> = snapshot
            .events
            .iter()
            .filter_map(|recorded| match &recorded.event {
                crate::DomainEvent::MaterialRegistered(material) => Some(material),
                _ => None,
            })
            .collect();
        ideapot_domain::access::shared_visible(
            principal,
            &snapshot.access.facts,
            state,
            &materials,
            &Self::sharing_states(snapshot),
        )
    }

    fn decide_evidence(
        principal: Uuid,
        snapshot: TopicAccessSnapshot,
        private_owner: Option<Uuid>,
    ) -> AccessResult {
        let allowed = decide_access(
            principal,
            AccessTarget::Evidence {
                topic: &snapshot.facts,
                private_owner,
            },
        ) == AccessDecision::Allow;
        AccessResult {
            allowed,
            authorization_position: snapshot.authorization_position,
            topic_version: snapshot.facts.version,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn filters_private_evidence_and_counts_without_exposing_candidate_identity() {
        let principal = Uuid::from_u128(1);
        let topic_id = Uuid::from_u128(2);
        let snapshot = TopicAccessSnapshot {
            facts: ideapot_domain::access::TopicAccessFacts {
                topic_id,
                members: BTreeSet::from([principal]),
                related: BTreeSet::new(),
                version: 7,
            },
            authorization_position: ideapot_kernel::LedgerPosition(19),
        };
        let candidate = |id, private_owner| EvidenceCandidate {
            reference: ContentRef {
                content_id: Uuid::from_u128(id),
                version: 1,
            },
            topic_id,
            private_owner,
            shared_recipients: Default::default(),
            event_id: Some(Uuid::from_u128(id)),
        };
        let result = AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
            principal,
            vec![candidate(3, None), candidate(4, Some(Uuid::from_u128(9)))],
            &[snapshot],
        );
        assert_eq!(result.allowed.len(), 1);
        assert_eq!(result.allowed[0].reference.content_id, Uuid::from_u128(3));
        assert_eq!(result.excluded_count, 1);
        assert_eq!(result.excluded_reason, "private_owner");
        assert_eq!(result.authorization_position, crate::LedgerPosition(19));
    }
    #[test]
    fn external_share_takes_membership_from_the_topic_facts_never_from_the_caller() {
        use ideapot_domain::access::{ExternalShareDecision, ExternalShareFacts};
        use ideapot_domain::delivery::HandoffExclusion;
        let member = Uuid::from_u128(1);
        let outsider = Uuid::from_u128(2);
        let snapshot = TopicAccessSnapshot {
            facts: ideapot_domain::access::TopicAccessFacts {
                topic_id: Uuid::from_u128(3),
                members: BTreeSet::from([member]),
                related: BTreeSet::from([outsider]),
                version: 4,
            },
            authorization_position: crate::LedgerPosition(5),
        };
        let facts = ExternalShareFacts {
            // A caller's claim of membership is ignored.
            member: true,
            common_visible: true,
            readable: true,
            stale: None,
            lineage_missing: None,
            confirmed: true,
        };
        let judge =
            |who| AccessService::<dyn AccessReadPort>::external_share(who, &snapshot, facts);
        assert_eq!(judge(member), ExternalShareDecision::Allow);
        // Relatedness is not membership; a non-member learns nothing.
        assert_eq!(judge(outsider), ExternalShareDecision::NotFound);
        assert_eq!(judge(Uuid::from_u128(9)), ExternalShareDecision::NotFound);
        let unconfirmed = ExternalShareFacts {
            confirmed: false,
            ..facts
        };
        assert_eq!(
            AccessService::<dyn AccessReadPort>::external_share(member, &snapshot, unconfirmed),
            ExternalShareDecision::Excluded(HandoffExclusion::NotConfirmed)
        );
    }

    #[test]
    fn shared_evidence_requires_current_membership_for_recipient_and_owner() {
        let recipient = Uuid::from_u128(1);
        let owner = Uuid::from_u128(2);
        let topic_id = Uuid::from_u128(3);
        let mut snapshot = TopicAccessSnapshot {
            facts: ideapot_domain::access::TopicAccessFacts {
                topic_id,
                members: BTreeSet::from([recipient, owner]),
                related: BTreeSet::new(),
                version: 1,
            },
            authorization_position: crate::LedgerPosition(1),
        };
        let candidate = EvidenceCandidate {
            reference: ContentRef {
                content_id: Uuid::from_u128(4),
                version: 1,
            },
            topic_id,
            private_owner: Some(owner),
            shared_recipients: BTreeSet::from([recipient]),
            event_id: None,
        };
        assert_eq!(
            AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
                recipient,
                vec![candidate.clone()],
                &[snapshot.clone()],
            )
            .allowed
            .len(),
            1
        );
        snapshot.facts.members.remove(&owner);
        assert!(
            AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
                recipient,
                vec![candidate.clone()],
                &[snapshot.clone()],
            )
            .allowed
            .is_empty()
        );
        snapshot.facts.members.insert(owner);
        snapshot.facts.members.remove(&recipient);
        assert!(
            AccessService::<dyn AccessReadPort>::filter_evidence_snapshot(
                recipient,
                vec![candidate],
                &[snapshot],
            )
            .allowed
            .is_empty()
        );
    }

    struct AccessFixture(Vec<TopicAccessSnapshot>);

    #[async_trait::async_trait]
    impl AccessReadPort for AccessFixture {
        async fn topic_access_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<TopicAccessSnapshot>, PortError> {
            Ok(self
                .0
                .iter()
                .find(|snapshot| snapshot.facts.topic_id == topic_id)
                .cloned())
        }

        async fn topic_access_snapshots(
            &self,
            principal: Uuid,
        ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
            Ok(self
                .0
                .iter()
                .filter(|snapshot| {
                    decide_access(principal, AccessTarget::Topic(&snapshot.facts))
                        == AccessDecision::Allow
                })
                .cloned()
                .collect())
        }
    }

    #[tokio::test]
    async fn visible_topics_exclude_related_nonmember_topics() {
        let principal_id = Uuid::from_u128(1);
        let member_topic = Uuid::from_u128(2);
        let related_only_topic = Uuid::from_u128(3);
        let snapshot = |topic_id, members, related| TopicAccessSnapshot {
            facts: ideapot_domain::access::TopicAccessFacts {
                topic_id,
                members,
                related,
                version: 1,
            },
            authorization_position: ideapot_kernel::LedgerPosition(7),
        };
        let reads = Arc::new(AccessFixture(vec![
            snapshot(
                member_topic,
                BTreeSet::from([principal_id]),
                BTreeSet::new(),
            ),
            snapshot(
                related_only_topic,
                BTreeSet::from([Uuid::from_u128(4)]),
                BTreeSet::from([principal_id]),
            ),
        ]));
        let topics = AccessService::new(reads)
            .visible_topic_ids(principal_id)
            .await
            .unwrap();
        assert_eq!(topics, vec![member_topic]);
    }
}
