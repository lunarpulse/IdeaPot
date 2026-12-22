// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Artifact projections — disposable read models folded from artifact event streams.

use ideapot_kernel::canonical::Hash;
use ideapot_kernel::Uuid;

use crate::{DomainEvent, RecordedDomainEvent};

use super::{ProjectionFold, REDUCER_VERSION};

/// Per-stream projection: summary view of an imported artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactSummary {
    pub stream_id: Uuid,
    pub artifact_id: Uuid,
    pub title: Option<String>,
    pub current_version: u32,
    pub source_uri: String,
    pub last_imported_at: i64,
    pub content_hash: Hash,
    pub reducer_version: u32,
}

/// List-friendly view of an artifact, used on the session-list home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactListSummary {
    pub artifact_id: Uuid,
    pub title: Option<String>,
    pub subtitle: String,
    pub last_active: i64,
}

impl ProjectionFold for ArtifactSummary {
    type View = Self;

    fn fold(stream_id: Uuid, events: &[RecordedDomainEvent]) -> Self::View {
        let mut summary = Self {
            stream_id,
            artifact_id: Uuid::nil(),
            title: None,
            current_version: 0,
            source_uri: String::new(),
            last_imported_at: 0,
            content_hash: Hash::from_bytes([0u8; 32]),
            reducer_version: Self::reducer_version(),
        };

        for recorded in events {
            if recorded.header.stream_id != stream_id {
                continue;
            }
            match &recorded.event {
                DomainEvent::ArtifactImported(evt) => {
                    summary.artifact_id = evt.artifact_id;
                    summary.title = evt.title.clone();
                    summary.current_version = evt.version_number;
                    summary.source_uri = evt.source_ref.uri.clone();
                    summary.last_imported_at = recorded.header.recorded_at;
                    summary.content_hash = evt.content_hash;
                }
                DomainEvent::ArtifactVersionCreated(evt) => {
                    summary.artifact_id = evt.artifact_id;
                    summary.title = evt.title.clone();
                    summary.current_version = evt.version_number;
                    summary.source_uri = evt.source_ref.uri.clone();
                    summary.last_imported_at = recorded.header.recorded_at;
                    summary.content_hash = evt.content_hash;
                }
                // Intentionally ignored by this projection. Kept EXHAUSTIVE (no `_`
                // wildcard) so a newly added `DomainEvent` variant (e.g. Epic 3 presence/
                // delivery events) is a compile error here, forcing a deliberate
                // track-or-ignore decision rather than being silently swallowed.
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
                | DomainEvent::TopicOpened(_) => {}
            }
        }

        summary
    }

    fn reducer_version() -> u32 {
        REDUCER_VERSION
    }
}

impl From<ArtifactSummary> for ArtifactListSummary {
    fn from(summary: ArtifactSummary) -> Self {
        Self {
            artifact_id: summary.artifact_id,
            title: summary.title.clone(),
            subtitle: summary.source_uri.clone(),
            last_active: summary.last_imported_at,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use ideapot_kernel::canonical::Hash;
    use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};

    fn recorded_event(event: DomainEvent, recorded_at: i64) -> RecordedDomainEvent {
        let payload = crate::canonicalize(&event);
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(1),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "tester".to_owned(),
                },
                recorded_at,
                stream_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
                payload,
            },
            event,
        }
    }

    fn imported_event(version: u32) -> DomainEvent {
        DomainEvent::ArtifactImported(ideapot_domain::artifact::ArtifactImported {
            artifact_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
            content_hash: Hash::from_bytes([version as u8; 32]),
            markdown_body: "body".to_owned(),
            metadata: std::collections::BTreeMap::new(),
            source_ref: ideapot_domain::artifact::SourceRef {
                kind: ideapot_domain::artifact::SourceKind::LocalFile,
                uri: "/tmp/doc.md".to_owned(),
                content_hash: Hash::from_bytes([version as u8; 32]),
            },
            span_anchors: Vec::new(),
            title: Some(format!("Title {version}")),
            version_number: version,
        })
    }

    #[test]
    fn fold_import_sets_summary() {
        let stream_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        let events = vec![recorded_event(imported_event(1), 1000)];
        let summary = ArtifactSummary::fold(stream_id, &events);
        assert_eq!(summary.current_version, 1);
        assert_eq!(summary.title, Some("Title 1".to_owned()));
        assert_eq!(summary.last_imported_at, 1000);
    }

    #[test]
    fn fold_version_overrides_summary() {
        let stream_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        let events = vec![
            recorded_event(imported_event(1), 1000),
            recorded_event(imported_event(2), 2000),
        ];
        let summary = ArtifactSummary::fold(stream_id, &events);
        assert_eq!(summary.current_version, 2);
        assert_eq!(summary.last_imported_at, 2000);
    }

    #[test]
    fn list_summary_from_summary() {
        let stream_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        let summary = ArtifactSummary::fold(stream_id, &[recorded_event(imported_event(3), 3000)]);
        let list: ArtifactListSummary = summary.into();
        assert_eq!(list.title, Some("Title 3".to_owned()));
        assert_eq!(list.last_active, 3000);
    }
}
