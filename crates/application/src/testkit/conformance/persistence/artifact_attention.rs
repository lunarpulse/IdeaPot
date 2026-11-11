// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 11: the same artifact and handoff attention transcript on
//! every backend. A draft that needs review, an export whose delivery is not
//! recorded and a delivered version that changed are derived from one
//! snapshot, carry the same keys, sentences and links everywhere, write no
//! event, and name no title, purpose, reason or identifier.
use super::artifact_generated::{fixture, human, reference, write, NOW_MICROS, NOW_MILLIS, TOPIC};
use super::officialization::officialization_events;
use super::*;
use crate::testkit::{
    determinism_fakes::FakeClock, determinism_fakes::FakeId, inspection::contains_uuid,
};
use crate::{
    confirm_handoff_delivery, export_handoff, generate_artifact, ArtifactPorts, ArtifactService,
    AttentionReadPorts, AttentionService, ConfirmHandoffDeliveryRequest, ExportHandoffRequest,
    GenerateArtifactRequest, HandoffPorts, HandoffService, TopicListPort,
};
use ideapot_domain::notification::AttentionItemKey;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    AttentionItemWire, AttentionScreenWire, BundleArtifactKindV1, HandoffItemWire,
    HandoffPreviewRequestWire, HandoffSelectionWire,
};

const LABEL: &str = "artifact_attention";
const INVARIANT: Uuid = Uuid::from_u128(0x7B0A0);
const TARGET: &str = "SECRET implementation agent";
const PURPOSE: &str = "SECRET plan the first slice";
const REVISED: &str = "SECRET tested rollback path";

struct Topics {
    access: Arc<dyn AccessReadPort>,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(
        &self,
        _viewer: Uuid,
    ) -> Result<crate::ports::topic::TopicListSnapshot, PortError> {
        let snapshot = self
            .access
            .topic_access_snapshot(TOPIC)
            .await?
            .ok_or(PortError::NotFound)?;
        let position = snapshot.authorization_position;
        Ok((
            vec![(
                TopicListItem {
                    topic_id: TOPIC,
                    title: "Pilot".into(),
                    version: snapshot.facts.version,
                    cursor: String::new(),
                },
                snapshot,
            )],
            position,
        ))
    }
}

/// The independent item key oracle (`attention-item-v1`).
fn key(kind: &str, subject: Uuid, revision: Uuid) -> String {
    let mut hash = Sha256::new();
    hash.update(b"attention-item-v1");
    hash.update(kind.as_bytes());
    hash.update([0]);
    hash.update(TOPIC.as_bytes());
    hash.update(subject.as_bytes());
    hash.update(revision.as_bytes());
    AttentionItemKey(hash.finalize().into()).to_hex()
}

fn selection() -> Vec<HandoffSelectionWire> {
    [
        HandoffItemWire::OfficialRecord {
            official_version: 1,
        },
        HandoffItemWire::ArtifactDraft {
            artifact_kind: BundleArtifactKindV1::Prd,
            version: 1,
        },
    ]
    .into_iter()
    .map(|item| HandoffSelectionWire {
        item,
        confirmed: true,
    })
    .collect()
}

pub(super) async fn artifact_attention(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7B800, 0x7B800);
    let p = fixture(h, owner, member).await;
    let generated = crate::generated_artifact_stream_id(TOPIC);
    let delivery = crate::delivery_stream_id(TOPIC);

    // Topic v5: the invariant is proposed; the member generates draft 1,
    // which lists it.
    let mut before = batch(owner, 0x7B100, &[(TOPIC, 4, 1)]);
    before.content_writes = vec![
        write(70, "SECRET keep a rollback path"),
        write(71, "Safety review"),
        write(72, "Every pilot run"),
    ];
    officialization_events(
        &mut before,
        vec![DomainEvent::TopicInvariantProposed(
            crate::TopicInvariantProposed {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: INVARIANT,
                statement: reference(70),
                source: reference(71),
                applicability: reference(72),
                proposed_by: owner,
            },
        )],
    );
    p.commit
        .commit(before)
        .await
        .expect("artifact_attention: invariant");
    let read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(member, TOPIC)
    .await
    .expect("artifact_attention: artifact read")
    .0;
    generate_artifact(
        &ArtifactPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            content: p.content.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &human(member),
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7B110),
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("artifact_attention: draft 1");
    let draft = p.reader.load_events(generated).await.unwrap()[0]
        .header
        .event_id;

    let read_items = |viewer: Uuid, label: &'static str| {
        let access = p.access.clone();
        let reads = p.workbench.clone();
        let content = p.content.clone();
        let sessions = p.sessions.clone();
        let reader = p.reader.clone();
        let clock = clock.clone();
        async move {
            let events = reader.load_events(TOPIC).await.unwrap().len()
                + reader.load_events(generated).await.unwrap().len()
                + reader.load_events(delivery).await.unwrap().len();
            let (list, _) = AttentionService {
                ports: AttentionReadPorts {
                    topic_list: Arc::new(Topics {
                        access: access.clone(),
                    }),
                    access,
                    workbench: reads,
                    sessions: Some(sessions),
                    content,
                    ledger: reader.as_ref(),
                    clock,
                },
            }
            .read_reflected(&human(viewer), Some(TOPIC))
            .await
            .expect("artifact_attention: attention");
            let after = reader.load_events(TOPIC).await.unwrap().len()
                + reader.load_events(generated).await.unwrap().len()
                + reader.load_events(delivery).await.unwrap().len();
            assert_eq!(events, after, "{LABEL}: {label} a read writes nothing");
            let items: Vec<AttentionItemWire> = list
                .items
                .into_iter()
                .filter(|item| {
                    item.links.iter().any(|link| {
                        matches!(
                            link.screen,
                            AttentionScreenWire::Artifacts | AttentionScreenWire::Handoff
                        )
                    })
                })
                .collect();
            let json = serde_json::to_string(&items).unwrap();
            let private = json.replace(&TOPIC.to_string(), "TOPIC");
            assert!(!contains_uuid(&private), "{LABEL}: {label}: {private}");
            for secret in [TARGET, PURPOSE, REVISED, "SECRET"] {
                assert!(!private.contains(secret), "{LABEL}: {label}: {private}");
            }
            (items, json)
        }
    };
    let mut record = |label: &str, viewer_label: &str, json: &str| {
        transcript.push_str(&format!("{LABEL}: {label} {viewer_label} {json}\n"));
    };

    // The draft is current: no item for anyone.
    for (viewer, name) in [(owner, "owner"), (member, "member")] {
        let (items, json) = read_items(viewer, "draft").await;
        assert!(items.is_empty(), "{LABEL}: current draft {name}");
        record("draft", name, &json);
    }

    // The member exports the official record and the draft: only the
    // exporter is told that its delivery is not recorded.
    let service = HandoffService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let preview = service
        .preview(
            member,
            HandoffPreviewRequestWire {
                topic_id: TOPIC,
                target: TARGET.into(),
                purpose: PURPOSE.into(),
                items: selection(),
                redelivers: None,
            },
        )
        .await
        .expect("artifact_attention: preview");
    assert!(preview.exportable, "{LABEL}: exportable");
    let handoff_ports = HandoffPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        access: p.access.as_ref(),
        content: p.content.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    export_handoff(
        &handoff_ports,
        &human(member),
        ExportHandoffRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7B120),
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items: selection(),
            bundle_sha256: preview.bundle_sha256.expect("digest"),
            redelivers: None,
        },
    )
    .await
    .expect("artifact_attention: export");
    let export_event = p.reader.load_events(delivery).await.unwrap()[0].clone();
    let (items, json) = read_items(member, "exported").await;
    let [pending] = items.as_slice() else {
        panic!("{LABEL}: one pending item: {items:?}")
    };
    assert_eq!(
        pending.item_key,
        key(
            "delivery_confirmation_pending",
            export_event.header.event_id,
            export_event.header.event_id
        )
    );
    assert_eq!(
        pending.reason,
        "You exported Export 1 at Topic v5; its delivery is not recorded."
    );
    assert_eq!(pending.since_micros, export_event.header.recorded_at);
    assert_eq!(pending.links.len(), 1);
    assert_eq!(pending.links[0].label, "Record the delivery (S-10)");
    assert_eq!(pending.links[0].anchor, "handoff-record-1");
    assert_eq!(pending.links[0].screen, AttentionScreenWire::Handoff);
    record("exported", "member", &json);
    let (items, json) = read_items(owner, "exported").await;
    assert!(items.is_empty(), "{LABEL}: only the exporter");
    record("exported", "owner", &json);

    // The owner records the delivery: nothing is pending.
    confirm_handoff_delivery(
        &handoff_ports,
        &human(owner),
        ConfirmHandoffDeliveryRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7B121),
            export: 1,
            delivered_on_micros: ideapot_domain::delivery::day_start(NOW_MICROS),
            acknowledged: true,
        },
    )
    .await
    .expect("artifact_attention: delivery");
    for (viewer, name) in [(owner, "owner"), (member, "member")] {
        let (items, json) = read_items(viewer, "delivered").await;
        assert!(items.is_empty(), "{LABEL}: delivered {name}");
        record("delivered", name, &json);
    }

    // Topic v6: the invariant is revised after the draft and the delivery.
    let mut revision = batch(owner, 0x7B101, &[(TOPIC, 5, 1)]);
    revision.content_writes = vec![write(73, REVISED), write(74, "SECRET tests were added")];
    officialization_events(
        &mut revision,
        vec![DomainEvent::TopicInvariantRevised(
            crate::TopicInvariantRevised {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: INVARIANT,
                statement: reference(73),
                source: reference(71),
                applicability: reference(72),
                reason: reference(74),
                revised_by: owner,
            },
        )],
    );
    let revised_at = revision.events[0].header.recorded_at;
    p.commit
        .commit(revision)
        .await
        .expect("artifact_attention: revision");
    let revision_event = p
        .reader
        .load_events(TOPIC)
        .await
        .unwrap()
        .into_iter()
        .rev()
        .find(|recorded| matches!(recorded.event, DomainEvent::TopicInvariantRevised(_)))
        .expect("the revision");
    assert_eq!(revision_event.header.recorded_at, revised_at);
    for (viewer, name) in [(owner, "owner"), (member, "member")] {
        let (items, json) = read_items(viewer, "revised").await;
        assert_eq!(items.len(), 2, "{LABEL}: revised {name}: {items:?}");
        let review = items
            .iter()
            .find(|item| {
                item.item_key
                    == key(
                        "artifact_draft_review_needed",
                        draft,
                        revision_event.header.event_id,
                    )
            })
            .unwrap_or_else(|| panic!("{LABEL}: draft item {name}: {items:?}"));
        assert_eq!(
            review.reason,
            "PRD draft v1 needs review. Recorded changes since it was generated reach: Premises and evidence."
        );
        assert_eq!(review.since_micros, revision_event.header.recorded_at);
        assert_eq!(review.links[0].label, "Open the draft (S-10)");
        assert_eq!(review.links[0].anchor, "artifact-draft-1");
        assert_eq!(review.links[0].screen, AttentionScreenWire::Artifacts);
        let changed = items
            .iter()
            .find(|item| {
                item.item_key
                    == key(
                        "delivered_version_changed",
                        export_event.header.event_id,
                        revision_event.header.event_id,
                    )
            })
            .unwrap_or_else(|| panic!("{LABEL}: delivered item {name}: {items:?}"));
        assert_eq!(
            changed.reason,
            "Export 1, delivered on 2025-11-04, no longer matches the topic: PRD draft v1 changed since delivery."
        );
        assert_eq!(changed.since_micros, revision_event.header.recorded_at);
        assert_eq!(changed.links.len(), 1);
        assert_eq!(changed.links[0].label, "Open the delivery record (S-10)");
        assert_eq!(changed.links[0].anchor, "handoff-record-1");
        assert_eq!(changed.links[0].screen, AttentionScreenWire::Handoff);
        record("revised", name, &json);
    }
}
