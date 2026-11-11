// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 8: the external handoff preview. A preview is a read over
//! the backend's workbench, access and content ports: it commits nothing, so
//! the ledger, the streams and the content stay exactly as they were, and the
//! same fixture gives the same candidates and the same bundle bytes (hence
//! the same SHA-256) on every backend. The owner of an Only-me material that
//! a meaning cites alone is told it was left out; the bundle never holds it.
use super::artifact_generated::{fixture, human, reference, write, NOW_MICROS, NOW_MILLIS, TOPIC};
use super::officialization::officialization_events;
use super::*;
use crate::services::workbench::WorkbenchError;
use crate::testkit::{
    determinism_fakes::FakeClock, determinism_fakes::FakeId, inspection::contains_uuid,
};
use crate::{
    create_concept, generate_artifact, record_relation, ArtifactPorts, ArtifactService,
    ConceptService, CreateConceptRequest, GenerateArtifactRequest, HandoffService,
    RecordRelationRequest, TopicCommandPorts,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    ConceptSourceChoiceWire, ConceptSourceKindWire, HandoffItemWire, HandoffMeaningWire,
    HandoffPreviewRequestWire, HandoffPreviewWire, HandoffSelectionWire, MeaningEndWire,
    RelationTypeWire,
};

const LABEL: &str = "delivery";
const PRIVATE: Uuid = Uuid::from_u128(0x7B010);
const PRIVATE_TITLE: &str = "Owner private notes";
const OUTSIDER: Uuid = Uuid::from_u128(0x7B0FF);
/// The SHA-256 of the one bundle the fixture makes, the same bytes on every
/// backend.
const EXPECTED_SHA256: &str = "b28f5d304fec1c283c3958d4aa8ff7285ac46aa04121768c4a708557a081e1d6";

/// Reads through; any write the content port offers is a failure.
struct ReadOnlyContent(Arc<dyn ContentStorePort>);

#[async_trait]
impl ContentStorePort for ReadOnlyContent {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.0.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.0.attachment(material_id, version).await
    }
    async fn reserve_attachment(&self, _: &AttachmentReservation) -> Result<(), PortError> {
        panic!("{LABEL}: a preview must not write")
    }
    async fn claim_expired_reservations(
        &self,
        _: i64,
        _: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        panic!("{LABEL}: a preview must not write")
    }
    async fn finish_reclaim(&self, _: &BlobKey) -> Result<(), PortError> {
        panic!("{LABEL}: a preview must not write")
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.0.reservation(key).await
    }
}

fn item(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn concept(concept: u64, meaning: u64) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept,
        meanings: vec![HandoffMeaningWire {
            meaning,
            version: 1,
        }],
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) async fn delivery(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7B800, 0x7B800);
    let p = fixture(h, owner, member).await;
    let ports = TopicCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };

    // The PRD draft of the seeded official record.
    let read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(owner, TOPIC)
    .await
    .expect("delivery: artifact read")
    .0;
    generate_artifact(
        &ArtifactPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            content: p.content.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        },
        &human(owner),
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7B901),
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("delivery: generate");

    // The owner's Only-me material, a topic-members one is the seed's.
    let mut private = batch(owner, 0x7B050, &[(PRIVATE, 0, 1)]);
    private.content_writes = vec![write(40, PRIVATE_TITLE), write(41, "Private body")];
    officialization_events(
        &mut private,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: PRIVATE,
            topic_id: TOPIC,
            title: reference(40),
            body: reference(41),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::Registrant,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
    );
    private.events[0].header.recorded_at = NOW_MICROS - 400_000;
    p.commit.commit(private).await.expect("delivery: private");

    // Two concepts and a relation, the second concept citing the private
    // material next to the shared one.
    let concepts = ConceptService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let create = |who: Uuid, command: u128, term: &str, text: &str, sources, snapshot| {
        let request = CreateConceptRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            term: term.into(),
            text: text.into(),
            candidate_snapshot: snapshot,
            sources,
        };
        let ports = &ports;
        async move {
            create_concept(ports, &human(who), request)
                .await
                .expect("delivery: concept")
        }
    };
    create(owner, 0x7B902, "Account", "A billing entity", Vec::new(), 0).await;
    let choices = concepts
        .read_reflected(owner, TOPIC)
        .await
        .expect("delivery: concept read")
        .0;
    let handle_of = |title: &str| {
        choices
            .material_candidates
            .iter()
            .find(|candidate| candidate.title == title)
            .unwrap_or_else(|| panic!("{LABEL}: {title} is a candidate"))
            .handle
    };
    let choice = |title: &str| ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle: handle_of(title),
        version: 1,
    };
    create(
        owner,
        0x7B903,
        "Customer",
        "A person who pays",
        vec![choice("Pilot log")],
        choices.candidate_snapshot,
    )
    .await;
    // Tenant cites the owner's Only-me notes: never a candidate for anyone.
    create(
        owner,
        0x7B905,
        "Tenant",
        "An organisation",
        vec![choice(PRIVATE_TITLE), choice("Pilot log")],
        choices.candidate_snapshot,
    )
    .await;
    record_relation(
        &ports,
        &human(member),
        RecordRelationRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7B904),
            from: MeaningEndWire {
                concept: 1,
                meaning: 1,
                version: 1,
            },
            to: MeaningEndWire {
                concept: 2,
                meaning: 2,
                version: 1,
            },
            relation_type: RelationTypeWire::DependsOn,
            condition: String::new(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
    )
    .await
    .expect("delivery: relation");

    let service = HandoffService::new(
        p.workbench.clone(),
        p.access.clone(),
        Arc::new(ReadOnlyContent(p.content.clone())),
        clock.clone(),
    );
    let request = |items: Vec<HandoffSelectionWire>| HandoffPreviewRequestWire {
        topic_id: TOPIC,
        target: "Implementation agent".into(),
        purpose: "Plan the first slice".into(),
        items,
        redelivers: None,
    };
    let everything = || {
        vec![
            item(HandoffItemWire::OfficialRecord {
                official_version: 1,
            }),
            item(HandoffItemWire::ArtifactDraft {
                artifact_kind: ideapot_wire::BundleArtifactKindV1::Prd,
                version: 1,
            }),
            item(concept(1, 1)),
            item(concept(2, 2)),
            item(HandoffItemWire::Relation {
                relation: 1,
                version: 1,
            }),
        ]
    };
    let preview = |viewer: Uuid, items: Vec<HandoffSelectionWire>| {
        let service = &service;
        let request = request(items);
        async move {
            service.preview(viewer, request).await.map(|mut read| {
                read.read_at_micros = 0;
                read
            })
        }
    };

    // Nothing below writes: the whole ledger and every stream stay put.
    let before = replay(&p, LABEL).await;
    let before_topic = p.reader.load_events(TOPIC).await.expect(LABEL);

    let mut candidates = Vec::new();
    for viewer in [owner, member] {
        let mut read = service
            .candidates_reflected(viewer, TOPIC)
            .await
            .expect("delivery: candidates")
            .0;
        read.read_at_micros = 0;
        candidates.push(read);
    }
    assert_eq!(candidates[0], candidates[1], "{LABEL}: same candidates");
    let candidate_json = serde_json::to_string(&candidates[0]).unwrap();
    assert!(!candidate_json.contains(PRIVATE_TITLE), "{LABEL}");
    assert!(!contains_uuid(&candidate_json), "{LABEL}");
    assert_eq!(
        candidates[0]
            .items
            .iter()
            .map(|candidate| candidate.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Official record v1",
            "PRD draft v1",
            "Concept 1: Account",
            "Concept 2: Customer",
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
        ],
        "{LABEL}"
    );
    transcript.push_str(&format!("{LABEL}: candidates {candidate_json}\n"));

    let owner_read: HandoffPreviewWire = preview(owner, everything()).await.expect(LABEL);
    let member_read = preview(member, everything()).await.expect(LABEL);
    let text = owner_read.bundle_json.clone().expect("bundle");
    let sha = owner_read.bundle_sha256.clone().expect("hash");
    // The bytes are the viewer-independent bundle and its independently
    // hashed digest; they never hold the private material.
    assert_eq!(sha, sha_hex(text.as_bytes()), "{LABEL}: hash of the bytes");
    assert_eq!(member_read.bundle_json.as_deref(), Some(text.as_str()));
    assert_eq!(member_read.bundle_sha256.as_deref(), Some(sha.as_str()));
    assert!(!text.contains(PRIVATE_TITLE), "{LABEL}: private in bundle");
    assert!(text.contains("Pilot log"), "{LABEL}: shared source");
    assert!(!contains_uuid(&text), "{LABEL}: identifier in bundle");
    assert_eq!(owner_read.included.len(), 5, "{LABEL}");
    assert_eq!(
        owner_read
            .excluded
            .iter()
            .map(|row| (row.title.as_str(), row.reason.as_str()))
            .collect::<Vec<_>>(),
        [(
            PRIVATE_TITLE,
            "Not included: Owner private notes is not shared with every member so it is never shared externally."
        )],
        "{LABEL}: only the owner is told, titled by the source"
    );
    // The concept resting on it cannot be named by anyone: the one Invalid.
    for viewer in [owner, member] {
        assert_eq!(
            preview(viewer, vec![item(concept(3, 3))])
                .await
                .unwrap_err(),
            WorkbenchError::Invalid(
                "The selection changed. Reload the handoff and choose again.".into()
            ),
            "{LABEL}"
        );
    }
    assert!(
        member_read.excluded.is_empty(),
        "{LABEL}: nothing for others"
    );
    assert_eq!(member_read.included, owner_read.included, "{LABEL}");
    assert!(
        !serde_json::to_string(&member_read)
            .unwrap()
            .contains(PRIVATE_TITLE),
        "{LABEL}"
    );
    assert_eq!(
        sha, EXPECTED_SHA256,
        "{LABEL}: the same bundle on every backend"
    );
    // The chosen order of the request does not change the bytes.
    let mut reversed = everything();
    reversed.reverse();
    assert_eq!(
        preview(member, reversed).await.expect(LABEL).bundle_sha256,
        Some(sha.clone())
    );
    // A selection that stops short leaves the dependants out, with reasons.
    let partial = preview(
        member,
        vec![
            item(HandoffItemWire::ArtifactDraft {
                artifact_kind: ideapot_wire::BundleArtifactKindV1::Prd,
                version: 1,
            }),
            item(HandoffItemWire::Relation {
                relation: 1,
                version: 1,
            }),
        ],
    )
    .await
    .expect(LABEL);
    assert!(
        partial.included.is_empty() && partial.bundle_json.is_none(),
        "{LABEL}"
    );
    assert_eq!(
        partial
            .excluded
            .iter()
            .map(|row| row.reason.as_str())
            .collect::<Vec<_>>(),
        [
            "Not included: also select and confirm the official record it is based on.",
            "Not included: also select and confirm both related concepts."
        ],
        "{LABEL}"
    );
    // A non-member and an unknown topic are the same `not found`.
    let mut unknown = request(everything());
    unknown.topic_id = OTHER_UNKNOWN_TOPIC;
    for (viewer, request) in [(OUTSIDER, request(everything())), (member, unknown)] {
        assert_eq!(
            service.preview(viewer, request).await.unwrap_err(),
            WorkbenchError::NotFound,
            "{LABEL}"
        );
    }

    let after = replay(&p, LABEL).await;
    assert_eq!(
        before.events.len(),
        after.events.len(),
        "{LABEL}: a preview wrote nothing"
    );
    assert_eq!(before.watermark, after.watermark, "{LABEL}");
    assert_eq!(
        before.stream_versions_at_watermark, after.stream_versions_at_watermark,
        "{LABEL}: every stream version is unchanged"
    );
    assert_eq!(
        p.reader.load_events(TOPIC).await.expect(LABEL).len(),
        before_topic.len(),
        "{LABEL}"
    );
    transcript.push_str(&format!(
        "{LABEL}: owner included {} excluded {} sha {sha}\n",
        owner_read.included.len(),
        owner_read.excluded.len()
    ));
    transcript.push_str(&format!(
        "{LABEL}: member included {} excluded {} sha {}\n",
        member_read.included.len(),
        member_read.excluded.len(),
        member_read.bundle_sha256.as_deref().unwrap_or("none")
    ));
    transcript.push_str(&format!("{LABEL}: bundle {text}\n"));
}

const OTHER_UNKNOWN_TOPIC: Uuid = Uuid::from_u128(0x7B0EE);
