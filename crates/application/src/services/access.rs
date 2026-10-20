// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The sole application entry point for topic, session, and evidence access.

use std::sync::Arc;

use ideapot_domain::access::{decide_access, AccessDecision, AccessDenial, AccessTarget};

use crate::{ports::AccessReadPort, ContentRef, EventId, PortError, TopicAccessSnapshot, Uuid};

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
            event_id: Some(id as EventId),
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
    async fn authorization_scope_contains_only_member_topics_not_related_topics() {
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
        let principal = crate::Principal {
            actor: ideapot_kernel::hashchain::Actor {
                id: principal_id.to_string(),
                kind: ideapot_kernel::hashchain::ActorKind::Human,
            },
        };
        let scope = crate::ports::authorization_filter::AuthorizationFilterPort::resolve_scope(
            &AccessAuthorizationFilter::new(reads),
            &principal,
        )
        .await
        .expect("scope resolves");
        assert_eq!(
            scope,
            crate::ports::realtime::EventScope::Streams(BTreeSet::from([member_topic]))
        );
    }
}

pub struct AccessAuthorizationFilter {
    access: AccessService<dyn AccessReadPort>,
}

impl AccessAuthorizationFilter {
    pub fn new(reads: Arc<dyn AccessReadPort>) -> Self {
        Self {
            access: AccessService::new(reads),
        }
    }
}

#[async_trait::async_trait]
impl crate::ports::authorization_filter::AuthorizationFilterPort for AccessAuthorizationFilter {
    async fn resolve_scope(
        &self,
        principal: &crate::Principal,
    ) -> Result<
        crate::ports::realtime::EventScope,
        crate::ports::authorization_filter::AuthorizationFilterError,
    > {
        let principal_id = principal.actor.id.parse::<Uuid>().map_err(|_| {
            crate::ports::authorization_filter::AuthorizationFilterError::Resolution(
                "topic scope unavailable".to_owned(),
            )
        })?;
        let topics = self
            .access
            .visible_topic_ids(principal_id)
            .await
            .map_err(|_| {
                crate::ports::authorization_filter::AuthorizationFilterError::Resolution(
                    "topic scope unavailable".to_owned(),
                )
            })?;
        Ok(crate::ports::realtime::EventScope::Streams(
            topics
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
        ))
    }
}
