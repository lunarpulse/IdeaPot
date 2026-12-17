// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A single consistent metadata-only snapshot for the topic workbench.
use crate::{PortError, RecordedDomainEvent, SharingAdministrators, TopicAccessSnapshot, Uuid};
use async_trait::async_trait;
use std::collections::BTreeMap;

/// Safe artifact metadata: no imported bodies, source paths or other-topic facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedArtifactStream {
    pub artifact_id: Uuid,
    pub current_version: u32,
    pub stream_version: u64,
}

#[derive(Debug, Clone)]
pub struct WorkbenchSnapshot {
    pub access: TopicAccessSnapshot,
    /// Topic-associated facts in ledger order. Linked artifact streams expose
    /// only this topic's link/impact events, never imported content.
    pub events: Vec<RecordedDomainEvent>,
    pub handles: BTreeMap<Uuid, String>,
    pub artifact_streams: BTreeMap<Uuid, LinkedArtifactStream>,
}

/// Split a backend's full candidate streams at the topic read boundary.
/// Stream heads count all facts, including hidden facts on a multi-topic artifact.
pub fn topic_artifact_snapshot(
    topic_id: Uuid,
    events: &mut Vec<RecordedDomainEvent>,
) -> BTreeMap<Uuid, LinkedArtifactStream> {
    use crate::DomainEvent;
    let mut artifacts = BTreeMap::new();
    for recorded in events.iter() {
        if let DomainEvent::ArtifactLinkedToTopic(link) = &recorded.event {
            if link.topic_id == topic_id {
                artifacts
                    .entry(recorded.header.stream_id)
                    .or_insert(LinkedArtifactStream {
                        artifact_id: link.artifact_id,
                        current_version: 0,
                        stream_version: 0,
                    });
            }
        }
    }
    for recorded in events.iter() {
        if let Some(head) = artifacts.get_mut(&recorded.header.stream_id) {
            head.stream_version += 1;
            match &recorded.event {
                DomainEvent::ArtifactImported(event) => head.current_version = event.version_number,
                DomainEvent::ArtifactVersionCreated(event) => {
                    head.current_version = event.version_number
                }
                _ => {}
            }
        }
    }
    events.retain(|recorded| match &recorded.event {
        DomainEvent::ArtifactImported(_) | DomainEvent::ArtifactVersionCreated(_) => false,
        DomainEvent::ArtifactLinkedToTopic(event) => event.topic_id == topic_id,
        DomainEvent::ArtifactImpactRecorded(event) => event.topic_id == topic_id,
        _ => !artifacts.contains_key(&recorded.header.stream_id),
    });
    artifacts
}

#[async_trait]
pub trait WorkbenchReadPort: Send + Sync {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError>;

    /// The persisted workspace sharing administrators, read when an AI
    /// output is presented to a reader. A store that does not hold the policy
    /// names none, which only ever narrows who is told that a deletion was
    /// requested.
    async fn sharing_policy_administrators(&self) -> Result<SharingAdministrators, PortError> {
        Ok(SharingAdministrators::default())
    }
}
