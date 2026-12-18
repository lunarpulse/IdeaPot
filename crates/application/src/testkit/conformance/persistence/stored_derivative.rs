// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The stored copies of a material's text that are neither the original nor
//! an AI output: the bundle of an export that cites the material, and every
//! generated draft version whose lineage names the material as evidence. Both
//! hold the material's title in their stored body, so a deletion request
//! lists them as removal targets and the removal takes them out of every
//! stored column through the real commands over each backend's ports. The
//! export event, its digest, items and inputs, the draft events and the
//! outside-copy notice stay in the ledger; an unrelated export bundle and an
//! unrelated draft body are never touched.

use super::artifact_generated::{
    compete, fixture, human, reference, write, Competing, MATERIAL, MATERIAL_TITLE, NOW_MILLIS,
    TOPIC,
};
use super::material_deletion::{append, delete, request_event, Rig};
use super::*;
use crate::recovery_erasure::RestoredErasurePorts;
use crate::recovery_replay::ReplayPorts;
use crate::testkit::{
    determinism_fakes::{FakeClock, FakeId},
    panic_adapters::PanicId,
    recovery_memory::MemoryRecoveryRecord,
};
use crate::{
    assess, create_concept, delivery_stream_id, erase_requested, export_handoff, generate_artifact,
    generated_artifact_stream_id, update_artifact, ArtifactPorts, ArtifactService, Blocker,
    ConceptService, CreateConceptRequest, DeletionStatus, DeliveryEvent, DraftGenerated,
    ErasedContent, ErasureReport, ExportHandoffRequest, GenerateArtifactRequest,
    GeneratedArtifactEvent, HandoffExported, HandoffPorts, HandoffService, LineageSource,
    OutsideCopy, RemovalKind, RemovalTargets, TargetState, TopicCommandPorts, Unconfirmed,
    UpdateArtifactRequest,
};
use ideapot_wire::artifact::DraftStandingWire;
use ideapot_wire::{
    BundleArtifactKindV1, ConceptSourceChoiceWire, ConceptSourceKindWire, HandoffItemWire,
    HandoffMeaningWire, HandoffPreviewRequestWire, HandoffSelectionWire,
};

const GENERATE_FIRST: u128 = 0x8b301;
const GENERATE_SECOND: u128 = 0x8b302;
const CONCEPT_PLAIN: u128 = 0x8b303;
const CONCEPT_CITING: u128 = 0x8b304;
const EXPORT_CITING: u128 = 0x8b311;
const EXPORT_PLAIN: u128 = 0x8b312;
const EXPORT_DRAFT: u128 = 0x8b313;
const EXPORT_OFFICIAL: u128 = 0x8b314;
const UPDATE_COMMAND: u128 = 0x8b305;
const DELETE_COMMAND: u128 = 0x8b600;
const UNRELATED_DRAFT_COMMIT: u128 = 0x8b700;
/// The content slot of the unrelated draft body in the artifact fixture's
/// reference space.
const UNRELATED_DRAFT_SLOT: u128 = 90;
const UNRELATED_DRAFT_BODY: &str = "An unrelated draft body 5f3a9c1e";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice";
/// The names of the two removal kinds, as the rows of the removal list state
/// them.
const BUNDLE_KIND: &str = "ExportBundleCopy";
const DRAFT_KIND: &str = "GeneratedDraftBody";

fn kind_name(kind: RemovalKind) -> String {
    format!("{kind:?}")
}

fn is_stored_copy(kind: RemovalKind) -> bool {
    matches!(
        kind,
        RemovalKind::ExportBundleCopy | RemovalKind::GeneratedDraftBody
    )
}

fn selected(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn concept_item(concept: u64, meaning: u64) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept,
        meanings: vec![HandoffMeaningWire {
            meaning,
            version: 1,
        }],
    }
}

/// One generation of a PRD draft from the topic's current official record.
async fn generate(
    p: &PersistencePorts,
    ids: &FakeId,
    clock: &Arc<FakeClock>,
    who: Uuid,
    command: u128,
) {
    let read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(who, TOPIC)
    .await
    .expect("stored_derivative: artifact read")
    .0;
    generate_artifact(
        &ArtifactPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            content: p.content.as_ref(),
            ids,
            clock: clock.as_ref(),
        },
        &human(who),
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("stored_derivative: generate");
}

/// A real partial update of the newest PRD draft as `who`, written as a
/// `DraftPartsRegenerated`.
async fn update(
    p: &PersistencePorts,
    ids: &FakeId,
    clock: &Arc<FakeClock>,
    who: Uuid,
    command: u128,
) {
    let read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(who, TOPIC)
    .await
    .expect("stored_derivative: artifact read before the update")
    .0;
    update_artifact(
        &ArtifactPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            content: p.content.as_ref(),
            ids,
            clock: clock.as_ref(),
        },
        &human(who),
        UpdateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: "prd".into(),
            base_version: read.drafts.first().map_or(0, |draft| draft.version),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("stored_derivative: update");
}

/// Every draft version of the topic's generated stream, generated or
/// regenerated, with its event id and stored body.
async fn drafts_of(p: &PersistencePorts) -> Vec<(Uuid, ContentRef)> {
    p.reader
        .load_events(generated_artifact_stream_id(TOPIC))
        .await
        .expect("stored_derivative: generated stream")
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => {
                Some((recorded.header.event_id, draft.body))
            }
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(
                draft,
            )) => Some((recorded.header.event_id, draft.body)),
            _ => None,
        })
        .collect()
}

/// Every `DraftGenerated` of the topic's generated stream with its event id.
async fn generated_of(p: &PersistencePorts) -> Vec<(Uuid, DraftGenerated)> {
    p.reader
        .load_events(generated_artifact_stream_id(TOPIC))
        .await
        .expect("stored_derivative: generated stream")
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => {
                Some((recorded.header.event_id, draft))
            }
            _ => None,
        })
        .collect()
}

/// Every export of the topic's delivery stream with its event id.
async fn exports_of(p: &PersistencePorts) -> Vec<(Uuid, HandoffExported)> {
    p.reader
        .load_events(delivery_stream_id(TOPIC))
        .await
        .expect("stored_derivative: delivery stream")
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported)) => {
                Some((recorded.header.event_id, exported))
            }
            _ => None,
        })
        .collect()
}

/// Previews and exports `items` as `who`; returns the bundle bytes the
/// preview showed.
async fn export(
    p: &PersistencePorts,
    ids: &FakeId,
    clock: &Arc<FakeClock>,
    who: Uuid,
    command: u128,
    items: Vec<HandoffSelectionWire>,
) -> String {
    let preview = HandoffService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .preview(
        who,
        HandoffPreviewRequestWire {
            topic_id: TOPIC,
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items: items.clone(),
            redelivers: None,
        },
    )
    .await
    .expect("stored_derivative: preview");
    assert!(
        preview.exportable,
        "stored_derivative: exportable preview (command {command:#x}): {:?}",
        preview.excluded
    );
    let bytes = preview
        .bundle_json
        .expect("stored_derivative: bundle bytes");
    let sha = preview
        .bundle_sha256
        .expect("stored_derivative: bundle digest");
    export_handoff(
        &HandoffPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            access: p.access.as_ref(),
            content: p.content.as_ref(),
            ids,
            clock: clock.as_ref(),
        },
        &human(who),
        ExportHandoffRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items,
            bundle_sha256: sha,
            redelivers: None,
        },
    )
    .await
    .expect("stored_derivative: export");
    bytes
}

/// A content store whose removal or reads can be made to fail, over the
/// store the request ran against.
enum Fault {
    /// Erasing a list that holds this reference fails.
    EraseOf(ContentRef),
    /// Every read of a body fails.
    Reads,
}

struct Faulty {
    inner: Arc<dyn ContentEraserPort>,
    fault: Fault,
}

#[async_trait]
impl ContentStorePort for Faulty {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if matches!(self.fault, Fault::Reads) {
            return Err(PortError::Unavailable("injected read failure".into()));
        }
        self.inner.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

#[async_trait]
impl ContentEraserPort for Faulty {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        if matches!(&self.fault, Fault::EraseOf(failing) if references.contains(failing)) {
            return Err(PortError::Unavailable("injected erase failure".into()));
        }
        self.inner.erase(cause_event_id, references).await
    }
    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        self.inner.answer_receipt_bodies(references).await
    }
    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        self.inner.erased(references).await
    }
    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner.reserved_uploads(material_id).await
    }
}

/// The two new kinds of the removal list, as `(kind name, content id,
/// version)`, one row per listed reference.
fn stored_copies(trace: &RemovalTargets) -> BTreeSet<(String, Uuid, u64)> {
    trace
        .targets()
        .iter()
        .filter(|target| is_stored_copy(target.kind))
        .flat_map(|target| {
            target
                .content
                .iter()
                .map(move |content| (kind_name(target.kind), content.content_id, content.version))
        })
        .collect()
}

fn row(kind: &str, reference: &ContentRef) -> (String, Uuid, u64) {
    (kind.to_owned(), reference.content_id, reference.version)
}

/// One removal pass as a retry runs it: a fresh read of the snapshot and the
/// sessions, the trace of the request, then the removal.
async fn removal_pass(
    p: &PersistencePorts,
    store: &dyn ContentEraserPort,
    cause: Uuid,
) -> (ErasureReport, RemovalTargets) {
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("stored_derivative: snapshot")
        .expect("stored_derivative: topic");
    let trace = RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("stored_derivative: trace read")
        .expect("stored_derivative: the request is in the snapshot");
    (erase_requested(store, &trace).await, trace)
}

/// The derived completion of the request, with every port read only.
async fn status_of(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    store: &dyn ContentEraserPort,
    cause: Uuid,
) -> DeletionStatus {
    let tracker = h.retention_tracker().await;
    let clock = FakeClock::new(88);
    assess(
        RestoredErasurePorts {
            replay: ReplayPorts {
                commit: p.commit.as_ref(),
                ledger: p.reader.as_ref(),
                approvals: p.data_processing.as_ref(),
                ids: &PanicId,
                clock: &clock,
            },
            workbench: p.workbench.as_ref(),
            sessions: p.sessions.as_ref(),
            text: store,
            blobs: None,
        },
        tracker.as_ref(),
        None,
        TOPIC,
        cause,
    )
    .await
    .expect("stored_derivative: assess")
}

async fn body_of(p: &PersistencePorts, reference: &ContentRef) -> Option<String> {
    p.content
        .get(reference)
        .await
        .expect("stored_derivative: content read")
}

async fn stored_derivative(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let p = fixture(h, owner, member).await;
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x8B800, 0x8B800);
    let title = reference(7);

    // Fixture: two real versions of a PRD draft whose premise cites the
    // material, a concept of the topic with no source and one citing the
    // material, and the real exports of each, plus an export of the draft and
    // an export of the official record alone; then a real update that
    // regenerates a third version.
    generate(&p, &ids, &clock, owner, GENERATE_FIRST).await;
    generate(&p, &ids, &clock, owner, GENERATE_SECOND).await;
    let drafts = generated_of(&p).await;
    assert_eq!(drafts.len(), 2, "stored_derivative: two draft versions");
    for (_, draft) in &drafts {
        assert!(
            draft.lineage.iter().any(|entry| {
                entry.source == LineageSource::Evidence
                    && entry.source_id == Some(MATERIAL)
                    && entry.content.as_ref() == Some(&title)
            }),
            "stored_derivative: the draft names the material as evidence"
        );
        let body = body_of(&p, &draft.body)
            .await
            .expect("stored_derivative: the draft body is stored");
        assert!(
            body.contains(MATERIAL_TITLE),
            "stored_derivative: the stored draft body carries the material title"
        );
    }

    let ports = TopicCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    create_concept(
        &ports,
        &human(owner),
        CreateConceptRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(CONCEPT_PLAIN),
            term: "Account".into(),
            text: "A billing entity".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
    )
    .await
    .expect("stored_derivative: the concept without a source");
    let choices = ConceptService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(owner, TOPIC)
    .await
    .expect("stored_derivative: concept read")
    .0;
    let handle = choices
        .material_candidates
        .iter()
        .find(|candidate| candidate.title == MATERIAL_TITLE)
        .expect("stored_derivative: the material is a source candidate")
        .handle;
    create_concept(
        &ports,
        &human(owner),
        CreateConceptRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(CONCEPT_CITING),
            term: "Customer".into(),
            text: "A person who pays".into(),
            candidate_snapshot: choices.candidate_snapshot,
            sources: vec![ConceptSourceChoiceWire {
                kind: ConceptSourceKindWire::Material,
                handle,
                version: 1,
            }],
        },
    )
    .await
    .expect("stored_derivative: the concept citing the material");

    let citing_bytes = export(
        &p,
        &ids,
        &clock,
        member,
        EXPORT_CITING,
        vec![selected(concept_item(2, 2))],
    )
    .await;
    let plain_bytes = export(
        &p,
        &ids,
        &clock,
        member,
        EXPORT_PLAIN,
        vec![selected(concept_item(1, 1))],
    )
    .await;
    export(
        &p,
        &ids,
        &clock,
        owner,
        EXPORT_DRAFT,
        vec![
            selected(HandoffItemWire::OfficialRecord {
                official_version: 1,
            }),
            selected(HandoffItemWire::ArtifactDraft {
                artifact_kind: BundleArtifactKindV1::Prd,
                version: 2,
            }),
        ],
    )
    .await;
    let official_bytes = export(
        &p,
        &ids,
        &clock,
        owner,
        EXPORT_OFFICIAL,
        vec![selected(HandoffItemWire::OfficialRecord {
            official_version: 1,
        })],
    )
    .await;
    let exported = exports_of(&p).await;
    assert_eq!(
        exported
            .iter()
            .map(|(_, exported)| exported.export)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4],
        "stored_derivative: four exports"
    );
    let (citing, plain, with_draft, official) = (
        &exported[0].1,
        &exported[1].1,
        &exported[2].1,
        &exported[3].1,
    );
    assert!(
        official_bytes.contains(MATERIAL_TITLE),
        "stored_derivative: the bundle of the official record alone embeds the premise evidence title"
    );
    assert_eq!(
        official.items.len(),
        1,
        "stored_derivative: the fourth export carries the official record only"
    );
    assert_eq!(
        body_of(&p, &official.bundle).await.as_deref(),
        Some(official_bytes.as_str()),
        "stored_derivative: the official-only bundle is stored and holds the title"
    );
    assert!(
        citing_bytes.contains(MATERIAL_TITLE),
        "stored_derivative: the bundle of the concept citing the material holds its title"
    );
    assert!(
        !plain_bytes.contains(MATERIAL_TITLE),
        "stored_derivative: the bundle of the concept without a source holds no title"
    );
    assert_eq!(
        body_of(&p, &citing.bundle).await.as_deref(),
        Some(citing_bytes.as_str()),
        "stored_derivative: the export event's bundle reference reads the bundle"
    );
    assert_eq!(
        body_of(&p, &plain.bundle).await.as_deref(),
        Some(plain_bytes.as_str()),
        "stored_derivative: the unrelated bundle reads"
    );
    assert!(
        with_draft.items.iter().any(|item| matches!(
            item,
            crate::ExportedItem::ArtifactDraft { draft_event_id, .. } if *draft_event_id == drafts[1].0
        )),
        "stored_derivative: the third export carries the newest draft (only the newest can be exported)"
    );
    assert!(
        body_of(&p, &with_draft.bundle).await.is_some(),
        "stored_derivative: the bundle of the draft export is stored"
    );

    // A real update: a new public objection makes the open-points part need
    // review, and the update writes a third version as `DraftPartsRegenerated`
    // that copies the premises part (with the material's title) unchanged.
    compete(&p, owner, member, Competing::NewObjection).await;
    update(&p, &ids, &clock, owner, UPDATE_COMMAND).await;
    let all_drafts = drafts_of(&p).await;
    assert_eq!(
        all_drafts.len(),
        3,
        "stored_derivative: two generated versions and one regenerated"
    );
    assert!(
        p.reader
            .load_events(generated_artifact_stream_id(TOPIC))
            .await
            .expect("stored_derivative: generated stream")
            .last()
            .is_some_and(|recorded| matches!(
                recorded.event,
                DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(_))
            )),
        "stored_derivative: the third version is a regenerated draft"
    );
    assert!(
        body_of(&p, &all_drafts[2].1)
            .await
            .expect("stored_derivative: the regenerated body is stored")
            .contains(MATERIAL_TITLE),
        "stored_derivative: the regenerated draft body carries the material title"
    );

    // An unrelated draft: the first one with the evidence of the material
    // taken out of its lineage, committed as the next version.
    let mut unrelated = drafts[0].1.clone();
    unrelated.version = all_drafts.len() as u64 + 1;
    unrelated.body = reference(UNRELATED_DRAFT_SLOT);
    unrelated.lineage.retain(|entry| {
        !(entry.source == LineageSource::Evidence && entry.source_id == Some(MATERIAL))
    });
    assert!(
        unrelated
            .lineage
            .iter()
            .all(|entry| entry.content.as_ref() != Some(&title)),
        "stored_derivative: the unrelated draft names no text of the material"
    );
    let generated_stream = generated_artifact_stream_id(TOPIC);
    append(
        &p,
        owner,
        UNRELATED_DRAFT_COMMIT,
        generated_stream,
        all_drafts.len() as u64,
        vec![DomainEvent::GeneratedArtifact(
            GeneratedArtifactEvent::DraftGenerated(unrelated.clone()),
        )],
        vec![write(UNRELATED_DRAFT_SLOT, UNRELATED_DRAFT_BODY)],
    )
    .await;
    transcript.push_str(
        "stored_derivative_fixture: drafts=2+1regenerated+1 exports=citing,plain,draft,official\n",
    );

    // The request, and the removal list it makes.
    let recorder = Arc::new(MemoryRecoveryRecord::default());
    recorder
        .init(Uuid::from_u128(0x8b01))
        .await
        .expect("stored_derivative: record genesis");
    let rig = Rig {
        commit: p.commit.clone(),
        workbench: p.workbench.clone(),
        access: p.access.clone(),
        content: p.content.clone(),
        recorder,
        ids: Arc::new(FakeId::new(0x8B900, 0x8B900)),
    };
    rig.send_in(TOPIC, owner, DELETE_COMMAND, delete(MATERIAL))
        .await
        .expect("stored_derivative: the registrant asks for the deletion");
    let (cause, _) = request_event(&p, MATERIAL)
        .await
        .expect("stored_derivative: the request is in the stream");

    // (1) The removal list names the bundle of every export that carries the
    // material (the concept citing it, the export of an affected draft and
    // the export of the official record alone) and the body of every draft
    // version whose lineage names it (generated and regenerated), and nothing
    // of the unrelated export or draft.
    let eraser = h.content_eraser().await;
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .expect("stored_derivative: snapshot")
        .expect("stored_derivative: topic");
    let trace = RemovalTargets::trace(&snapshot, p.sessions.as_ref(), cause)
        .await
        .expect("stored_derivative: trace read")
        .expect("stored_derivative: the request is in the snapshot");
    let expected = BTreeSet::from([
        row(BUNDLE_KIND, &citing.bundle),
        row(BUNDLE_KIND, &with_draft.bundle),
        row(BUNDLE_KIND, &official.bundle),
        row(DRAFT_KIND, &all_drafts[0].1),
        row(DRAFT_KIND, &all_drafts[1].1),
        row(DRAFT_KIND, &all_drafts[2].1),
    ]);
    assert_eq!(
        stored_copies(&trace),
        expected,
        "stored_derivative: (1) the removal list of the stored copies"
    );
    let owners = BTreeMap::from([
        ((citing.bundle.content_id, citing.bundle.version), member),
        (
            (with_draft.bundle.content_id, with_draft.bundle.version),
            owner,
        ),
        ((official.bundle.content_id, official.bundle.version), owner),
        ((all_drafts[0].1.content_id, all_drafts[0].1.version), owner),
        ((all_drafts[1].1.content_id, all_drafts[1].1.version), owner),
        ((all_drafts[2].1.content_id, all_drafts[2].1.version), owner),
    ]);
    for target in trace
        .targets()
        .iter()
        .filter(|target| is_stored_copy(target.kind))
    {
        assert_eq!(
            target.content.len(),
            1,
            "stored_derivative: (1) one reference per stored copy"
        );
        let reference = &target.content[0];
        assert_eq!(
            (
                target.material_id,
                target.material_version,
                target.cause_event_id,
                owners
                    .get(&(reference.content_id, reference.version))
                    .copied()
            ),
            (
                MATERIAL,
                trace.requested_version(),
                cause,
                Some(target.owner)
            ),
            "stored_derivative: (1) the identity and holder of a stored copy"
        );
        assert!(
            target.blob.is_none(),
            "stored_derivative: (1) a stored copy holds no file"
        );
    }
    assert!(
        trace
            .visible_to(Uuid::from_u128(0x8bfff))
            .iter()
            .all(|target| !is_stored_copy(target.kind)),
        "stored_derivative: (1) a stranger is shown none of the stored copies"
    );
    transcript.push_str("stored_derivative_listed: bundle=3 draft_body=3 unrelated=none\n");

    // (2) A failed removal of one bundle leaves that target unconfirmed and
    // the request's texts not removed; the bundle is still stored.
    let ledger_before = replay(&p, "stored_derivative: before").await;
    let delivery_before = p
        .reader
        .load_events(delivery_stream_id(TOPIC))
        .await
        .expect("stored_derivative: delivery stream");
    let generated_before = p
        .reader
        .load_events(generated_stream)
        .await
        .expect("stored_derivative: generated stream");
    let failing = Faulty {
        inner: eraser.clone(),
        fault: Fault::EraseOf(citing.bundle.clone()),
    };
    let (failed, _) = removal_pass(&p, &failing, cause).await;
    let bundle_state = failed
        .targets
        .iter()
        .find(|target| {
            kind_name(target.kind) == BUNDLE_KIND && target.state != TargetState::Removed
        })
        .map(|target| target.state);
    assert_eq!(
        bundle_state,
        Some(TargetState::Unconfirmed(Unconfirmed::EraseFailed)),
        "stored_derivative: (2) the bundle that could not be removed is unconfirmed"
    );
    assert!(
        !failed.texts_removed(),
        "stored_derivative: (2) a failed removal is not a removal"
    );
    assert!(
        body_of(&p, &citing.bundle).await.is_some(),
        "stored_derivative: (2) the failed removal left the bundle stored"
    );
    let blocked = status_of(h, &p, &failing, cause).await;
    assert!(
        !blocked.texts_removed && blocked.blockers.contains(&Blocker::TextsNotRemoved),
        "stored_derivative: (2) the request is not complete: {:?}",
        blocked.blockers
    );
    transcript.push_str("stored_derivative_failed: erase_failed texts_not_removed\n");

    // (3) The retry converges: every stored copy is absent from the store
    // and recorded as erased, and no column holds the title.
    let (report, _) = removal_pass(&p, eraser.as_ref(), cause).await;
    assert!(
        report.texts_removed(),
        "stored_derivative: (3) the retried pass confirmed the texts: {:?}",
        report
            .unconfirmed()
            .map(|target| (kind_name(target.kind), target.state))
            .collect::<Vec<_>>()
    );
    let removed = [
        &citing.bundle,
        &with_draft.bundle,
        &official.bundle,
        &all_drafts[0].1,
        &all_drafts[1].1,
        &all_drafts[2].1,
    ];
    for reference in removed {
        assert_eq!(
            body_of(&p, reference).await,
            None,
            "stored_derivative: (3) a stored copy is still stored"
        );
    }
    let records = eraser
        .erased(&removed.map(Clone::clone))
        .await
        .expect("stored_derivative: erasure records read");
    assert_eq!(
        records
            .iter()
            .map(|record| (record.reference.content_id, record.cause_event_id))
            .collect::<BTreeSet<_>>(),
        removed
            .iter()
            .map(|reference| (reference.content_id, cause))
            .collect::<BTreeSet<_>>(),
        "stored_derivative: (3) each stored copy has an erasure record of the request"
    );
    assert_eq!(
        h.holders_of(MATERIAL_TITLE).await,
        Vec::<String>::new(),
        "stored_derivative: (3) the title is still stored"
    );
    // Nothing live breaks: the member still reads the topic's drafts, and no
    // draft shows the title; an erased body reads as an unavailable source.
    let after_read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(member, TOPIC)
    .await
    .expect("stored_derivative: (3) the artifact read after the removal fails")
    .0;
    assert!(
        !after_read.drafts.is_empty(),
        "stored_derivative: (3) the drafts are still listed after the removal"
    );
    for draft in &after_read.drafts {
        assert!(
            !draft
                .body
                .as_deref()
                .is_some_and(|body| body.contains(MATERIAL_TITLE)),
            "stored_derivative: (3) draft {} still shows the title",
            draft.version
        );
        assert!(
            draft.body.is_some() || draft.standing == DraftStandingWire::SourceUnavailable,
            "stored_derivative: (3) draft {} without text is not an unavailable source",
            draft.version
        );
    }
    transcript.push_str("stored_derivative_erased: bodies=none records=6 holders=none reads=ok\n");

    // (4) What stays: the unrelated bundle and draft bodies byte for byte,
    // every event of the delivery and generated streams, the digest and the
    // inputs of the exports, and the notice that two exports left the product.
    assert_eq!(
        body_of(&p, &plain.bundle).await.as_deref(),
        Some(plain_bytes.as_str()),
        "stored_derivative: (4) the unrelated bundle changed"
    );
    assert_eq!(
        body_of(&p, &unrelated.body).await.as_deref(),
        Some(UNRELATED_DRAFT_BODY),
        "stored_derivative: (4) the unrelated draft body changed"
    );
    assert_eq!(
        p.reader
            .load_events(delivery_stream_id(TOPIC))
            .await
            .expect("stored_derivative: delivery stream"),
        delivery_before,
        "stored_derivative: (4) a delivery event changed"
    );
    assert_eq!(
        p.reader
            .load_events(generated_stream)
            .await
            .expect("stored_derivative: generated stream"),
        generated_before,
        "stored_derivative: (4) a generated draft event changed"
    );
    assert_eq!(
        replay(&p, "stored_derivative: after").await.events.len(),
        ledger_before.events.len(),
        "stored_derivative: (4) the removal wrote or removed a ledger event"
    );
    let after = exports_of(&p).await;
    assert_eq!(
        after.iter().map(|(_, e)| e).collect::<Vec<_>>(),
        exported.iter().map(|(_, e)| e).collect::<Vec<_>>(),
        "stored_derivative: (4) an export record changed"
    );
    let status = status_of(h, &p, eraser.as_ref(), cause).await;
    assert!(
        status.texts_removed && !status.blockers.contains(&Blocker::TextsNotRemoved),
        "stored_derivative: (4) the texts are removed: {:?}",
        status.blockers
    );
    assert_eq!(
        status.outside_copies,
        vec![
            OutsideCopy {
                export: 1,
                delivery: None
            },
            OutsideCopy {
                export: 3,
                delivery: None
            },
            OutsideCopy {
                export: 4,
                delivery: None
            },
        ],
        "stored_derivative: (4) the exports that carried the material stay outside copies"
    );
    transcript
        .push_str("stored_derivative_kept: unrelated_unchanged events=same outside_copies=1,3,4\n");

    // (5) A read-back that cannot read the store is not a removal.
    let unreadable = Faulty {
        inner: eraser.clone(),
        fault: Fault::Reads,
    };
    let unread = status_of(h, &p, &unreadable, cause).await;
    assert!(
        !unread.texts_removed && unread.blockers.contains(&Blocker::TextsNotRemoved),
        "stored_derivative: (5) an unreadable store reads as removed: {:?}",
        unread.blockers
    );
    transcript.push_str("stored_derivative_unreadable: texts_not_removed\n");
}

/// Independently runnable contract of the stored copies a deletion request
/// lists besides the original: an export bundle that carries the material and
/// every generated draft version that names it. Run on its own like the
/// deletion contract, for the same stack-size reason.
pub async fn run_stored_derivative(h: &impl PersistenceHarness) -> String {
    let owner = h.fixture_principals()[0];
    let member = h
        .fixture_principals()
        .into_iter()
        .find(|principal| *principal != owner)
        // The memory harness knows one principal and checks none, as in
        // `run_material_deletion`; the SQL harnesses have a second one.
        .unwrap_or(Uuid::from_u128(0x8bf02));
    let mut transcript = String::new();
    Box::pin(stored_derivative(h, owner, member, &mut transcript)).await;
    transcript
}
