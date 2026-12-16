// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Snapshot reads required for policy decisions.

use std::collections::BTreeMap;

use async_trait::async_trait;
use ideapot_domain::access::TopicAccessFacts;
use ideapot_domain::sharing::ShareState;

use crate::{
    DomainEvent, LedgerPosition, MaterialRegistered, PortError, RecordedDomainEvent, Uuid,
    WorkbenchSnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicAccessSnapshot {
    pub facts: TopicAccessFacts,
    /// Latest authorization-relevant ledger position observed with these facts.
    pub authorization_position: LedgerPosition,
}

#[async_trait]
pub trait AccessReadPort: Send + Sync {
    /// Reads the topic-fold membership facts and ledger head from one snapshot.
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError>;

    /// Reads candidate topics for a principal and their facts in one snapshot.
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError>;

    /// The persisted workspace sharing administrators with the version of the
    /// policy stream that named them. A store that does not hold the policy
    /// names no administrator, which only ever narrows what a person may do.
    async fn sharing_administrators(&self) -> Result<SharingAdministrators, PortError> {
        Ok(SharingAdministrators::default())
    }
}

/// The accounts the workspace policy stream currently designates as
/// administrators, at the stream version they were read at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharingAdministrators {
    pub accounts: std::collections::BTreeSet<Uuid>,
    pub version: u64,
}

impl SharingAdministrators {
    /// Folds the workspace policy stream's events in stream order.
    pub fn from_events(events: &[RecordedDomainEvent]) -> Self {
        let mut state = ideapot_domain::sharing_policy::SharingPolicyState::default();
        for recorded in events {
            state.apply(&recorded.event);
        }
        Self {
            accounts: state.admins,
            version: events.len() as u64,
        }
    }

    pub fn contains(&self, account: Uuid) -> bool {
        self.accounts.contains(&account)
    }
}

/// The only inputs `notification_decision` reads besides the viewer, the event
/// and session facts: membership facts, every `MaterialRegistered` in ledger
/// order, and the folded share states in `share_id` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPolicySnapshot {
    pub access: TopicAccessSnapshot,
    pub materials: Vec<MaterialRegistered>,
    pub shares: Vec<ShareState>,
}

impl NotificationPolicySnapshot {
    /// Builds the snapshot from ledger-ordered topic events; events other than
    /// registrations and share transitions are ignored.
    pub fn from_events<'a>(
        access: TopicAccessSnapshot,
        events: impl IntoIterator<Item = &'a RecordedDomainEvent> + Clone,
    ) -> Self {
        let materials = events
            .clone()
            .into_iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::MaterialRegistered(material) => Some(material.clone()),
                _ => None,
            })
            .collect();
        Self {
            access,
            materials,
            shares: share_states(events),
        }
    }

    /// The reference construction: the policy view of a full workbench snapshot.
    pub fn from_workbench(snapshot: &WorkbenchSnapshot) -> Self {
        Self::from_events(snapshot.access.clone(), &snapshot.events)
    }
}

/// Folds `ItemShared`/`ShareStopped` events per `share_id` in ledger order.
pub fn share_states<'a>(
    events: impl IntoIterator<Item = &'a RecordedDomainEvent>,
) -> Vec<ShareState> {
    let mut shares = BTreeMap::new();
    for recorded in events {
        let id = match &recorded.event {
            DomainEvent::ItemShared(event) => event.share_id,
            DomainEvent::ShareStopped(event) => event.share_id,
            _ => continue,
        };
        ideapot_domain::sharing::evolve(shares.entry(id).or_default(), &recorded.event);
    }
    shares.into_values().collect()
}

/// One consistent metadata-only read of the notification policy inputs of a
/// topic. It never exposes content and never reads the workbench history.
#[async_trait]
pub trait NotificationPolicyReadPort: Send + Sync {
    async fn notification_policy_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<NotificationPolicySnapshot>, PortError>;
}

/// Metadata-only reads used for per-recipient notification policy.
pub trait NotificationReadPort: NotificationPolicyReadPort + super::AiSessionReadPort {}

impl<T: NotificationPolicyReadPort + super::AiSessionReadPort + ?Sized> NotificationReadPort for T {}
