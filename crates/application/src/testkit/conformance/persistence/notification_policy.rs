// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ticket 13.12 persistence scenario: the notification policy read of every
//! backend equals the fold of that backend's own workbench snapshot after every
//! commit, including two hostile stream shapes.

use super::*;
use crate::{
    ConnectorIssue, ConnectorSource, ItemShared, MaterialAccessLost, MaterialAudience,
    MaterialRegistered, MaterialRevised, MaterialWithdrawn, NotificationPolicySnapshot,
    ShareStopped, SharedItem, TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved,
};

/// Commits one event per step and compares both topics' policy snapshots with
/// the workbench fold.
struct Steps<'a> {
    p: &'a PersistencePorts,
    owner: Uuid,
    topics: [Uuid; 2],
    versions: BTreeMap<Uuid, u64>,
    identity: u128,
    steps: usize,
}

impl Steps<'_> {
    async fn commit(&mut self, stream: Uuid, event: impl FnOnce(ContentRef) -> DomainEvent) {
        self.identity += 1;
        let version = self.versions.entry(stream).or_default();
        let mut candidate = batch(self.owner, self.identity, &[(stream, *version, 1)]);
        let reference = candidate.content_writes[0].reference.clone();
        let event = event(reference);
        candidate.events[0].header.payload = canonicalize(&event);
        candidate.events[0].event = event;
        self.p
            .commit
            .commit(candidate)
            .await
            .expect("notification_policy_snapshot: commit");
        *version += 1;
        self.steps += 1;
        for topic in self.topics {
            self.assert_equals_workbench_fold(topic).await;
        }
    }

    async fn assert_equals_workbench_fold(&self, topic: Uuid) {
        let policy = self
            .p
            .notification_policy
            .notification_policy_snapshot(topic)
            .await
            .expect("notification_policy_snapshot: policy read");
        let workbench = self
            .p
            .workbench
            .workbench_snapshot(topic)
            .await
            .expect("notification_policy_snapshot: workbench read");
        assert_eq!(
            policy,
            workbench
                .as_ref()
                .map(NotificationPolicySnapshot::from_workbench),
            "notification_policy_snapshot: step {} topic {topic}",
            self.steps
        );
    }
}

pub(super) async fn notification_policy_snapshot(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let p = h.fresh().await;
    let topic = Uuid::from_u128(0x13_1200);
    let other_topic = Uuid::from_u128(0x13_1201);
    let public = Uuid::from_u128(0x13_1210);
    let private = Uuid::from_u128(0x13_1211);
    let online = Uuid::from_u128(0x13_1212);
    let foreign_material = Uuid::from_u128(0x13_1213);
    let share_material = Uuid::from_u128(0x13_1220);
    let share_summary = Uuid::from_u128(0x13_1221);
    let share_insight = Uuid::from_u128(0x13_1222);
    let share_hostile = Uuid::from_u128(0x13_1223);
    let artifact = Uuid::from_u128(0x13_1230);
    let attributed = Uuid::from_u128(0x13_1231);
    let registered = |material_id: Uuid,
                      topic_id: Uuid,
                      audience: MaterialAudience,
                      connector: Option<ConnectorSource>,
                      reference: ContentRef| {
        DomainEvent::MaterialRegistered(MaterialRegistered {
            schema_version: 1,
            material_id,
            topic_id,
            title: reference.clone(),
            body: reference,
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector,
        })
    };
    let shared = |share_id: Uuid, item: SharedItem| {
        DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id,
            topic_id: topic,
            sharer: owner,
            recipients: vec![member],
            item,
        })
    };
    let mut steps = Steps {
        p: &p,
        owner,
        topics: [topic, other_topic],
        versions: BTreeMap::new(),
        identity: 0x1312_0000,
        steps: 0,
    };
    for topic_id in [topic, other_topic] {
        steps
            .commit(topic_id, |reference| {
                DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                    topic_id,
                    owner_id: owner,
                    title: reference.clone(),
                    purpose: reference,
                }))
            })
            .await;
    }
    steps
        .commit(topic, |_| {
            DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
            })
        })
        .await;
    steps
        .commit(topic, |reason| {
            DomainEvent::TopicMemberRelated(TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
                reason,
            })
        })
        .await;
    steps
        .commit(public, |reference| {
            registered(
                public,
                topic,
                MaterialAudience::TopicMembers,
                None,
                reference,
            )
        })
        .await;
    steps
        .commit(private, |reference| {
            registered(
                private,
                topic,
                MaterialAudience::Registrant,
                None,
                reference,
            )
        })
        .await;
    steps
        .commit(online, |reference| {
            // The shape of a failed online registration: a source location,
            // no revision marker and the recorded issue.
            let connector = ConnectorSource {
                kind: crate::ConnectorKind::Web,
                connection: "conformance-docs".into(),
                provider: reference.clone(),
                boundary: crate::SourceBoundary::ConnectionInternal,
                collected_at_micros: 111,
                version: None,
                format: None,
                body_sha256: None,
                issue: Some(ConnectorIssue::NotFound),
                revision: None,
                grant: None,
                git: None,
                conversation: None,
            };
            let mut event = registered(
                online,
                topic,
                MaterialAudience::Registrant,
                Some(connector),
                reference.clone(),
            );
            if let DomainEvent::MaterialRegistered(material) = &mut event {
                material.original_location = Some(reference);
            }
            event
        })
        .await;
    steps
        .commit(private, |body| {
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: private,
                topic_id: topic,
                version: 2,
                body: body.clone(),
                reason: body,
                revised_by: owner,
                attachment: None,
                connector: None,
            })
        })
        .await;
    steps
        .commit(share_material, |_| {
            shared(
                share_material,
                SharedItem::Material {
                    material_id: public,
                },
            )
        })
        .await;
    steps
        .commit(share_summary, |output| {
            shared(
                share_summary,
                SharedItem::Summary {
                    session_id: Uuid::from_u128(0x13_1240),
                    summary_id: Uuid::from_u128(0x13_1241),
                    output,
                    inputs: vec![crate::DerivativeInput::Material {
                        material_id: private,
                        version: 2,
                    }],
                },
            )
        })
        .await;
    steps
        .commit(share_insight, |body| {
            shared(
                share_insight,
                SharedItem::Insight {
                    session_id: Uuid::from_u128(0x13_1240),
                    insight_id: Uuid::from_u128(0x13_1242),
                    body,
                },
            )
        })
        .await;
    steps
        .commit(share_summary, |_| {
            DomainEvent::ShareStopped(ShareStopped {
                schema_version: 1,
                share_id: share_summary,
                topic_id: topic,
                stopped_by: owner,
            })
        })
        .await;
    steps
        .commit(topic, |_| {
            DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
            })
        })
        .await;
    steps
        .commit(private, |reason| {
            DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                schema_version: 1,
                material_id: private,
                topic_id: topic,
                withdrawn_by: owner,
                reason,
            })
        })
        .await;
    steps
        .commit(online, |reason| {
            DomainEvent::MaterialAccessLost(MaterialAccessLost {
                schema_version: 1,
                material_id: online,
                topic_id: topic,
                reported_by: owner,
                reason,
            })
        })
        .await;
    // A registration of another topic stays out of this topic's snapshot.
    steps
        .commit(foreign_material, |reference| {
            registered(
                foreign_material,
                other_topic,
                MaterialAudience::TopicMembers,
                None,
                reference,
            )
        })
        .await;
    // Hostile 1: a share recorded inside an artifact stream linked to this
    // topic is not a workbench fact, so it must not be a policy fact either.
    steps
        .commit(artifact, |_| {
            let hash = ideapot_kernel::canonical::Hash::from_bytes([13; 32]);
            DomainEvent::ArtifactImported(crate::ArtifactImported {
                artifact_id: artifact,
                content_hash: hash,
                markdown_body: "conformance".into(),
                metadata: BTreeMap::new(),
                source_ref: crate::SourceRef {
                    kind: crate::SourceKind::LocalFile,
                    uri: "conformance".into(),
                    content_hash: hash,
                },
                span_anchors: Vec::new(),
                title: None,
                version_number: 1,
            })
        })
        .await;
    steps
        .commit(artifact, |_| {
            DomainEvent::ArtifactLinkedToTopic(crate::ArtifactLinkedToTopic {
                artifact_id: artifact,
                artifact_version: 1,
                topic_id: topic,
                invariant_ids: Vec::new(),
                linked_by: owner,
            })
        })
        .await;
    steps
        .commit(artifact, |_| {
            shared(
                share_hostile,
                SharedItem::Material {
                    material_id: public,
                },
            )
        })
        .await;
    // Hostile 2: a stream first attributed to this topic that later carries a
    // registration naming another topic stays in this topic's snapshot.
    steps
        .commit(attributed, |reference| {
            registered(
                attributed,
                topic,
                MaterialAudience::TopicMembers,
                None,
                reference,
            )
        })
        .await;
    steps
        .commit(attributed, |reference| {
            registered(
                attributed,
                other_topic,
                MaterialAudience::TopicMembers,
                None,
                reference,
            )
        })
        .await;
    let last = p
        .notification_policy
        .notification_policy_snapshot(topic)
        .await
        .expect("notification_policy_snapshot: final read")
        .expect("notification_policy_snapshot: final topic");
    assert!(
        last.shares.iter().any(|state| state.stopped
            && state
                .share
                .as_ref()
                .is_some_and(|share| share.share_id == share_summary)),
        "notification_policy_snapshot: stopped share is kept"
    );
    assert_eq!(
        last.shares.len(),
        3,
        "notification_policy_snapshot: artifact-stream share is excluded"
    );
    // The memory backend judges each event's own topic id, the SQL backends
    // attribute a stream to the topic of its first event, so the second
    // registration of `attributed` (naming the other topic) is kept by exactly
    // the SQL backends. Both views of a backend agree either way.
    let registrations: Vec<(Uuid, Uuid)> = last
        .materials
        .iter()
        .map(|m| (m.material_id, m.topic_id))
        .collect();
    let mut expected = vec![
        (public, topic),
        (private, topic),
        (online, topic),
        (attributed, topic),
    ];
    if h.attributes_streams_to_first_topic() {
        expected.push((attributed, other_topic));
    }
    assert_eq!(
        registrations, expected,
        "notification_policy_snapshot: registrations in ledger order, by backend attribution"
    );
    assert!(
        !registrations.iter().any(|(id, _)| *id == foreign_material),
        "notification_policy_snapshot: another topic's own registration"
    );
    assert!(
        last.materials
            .iter()
            .any(|m| m.material_id == private && m.audience == MaterialAudience::Registrant),
        "notification_policy_snapshot: withdrawn material registration is kept"
    );
    assert!(
        !last.access.facts.members.contains(&member),
        "notification_policy_snapshot: removed member"
    );
    let missing = Uuid::from_u128(0x13_12ff);
    assert_eq!(
        p.notification_policy
            .notification_policy_snapshot(missing)
            .await
            .expect("notification_policy_snapshot: missing topic"),
        None
    );
    assert!(p
        .workbench
        .workbench_snapshot(missing)
        .await
        .expect("notification_policy_snapshot: missing topic workbench")
        .is_none());
    transcript.push_str(&format!(
        "notification_policy_snapshot: equals_workbench_fold steps={} hostile=2\n",
        steps.steps
    ));
}
