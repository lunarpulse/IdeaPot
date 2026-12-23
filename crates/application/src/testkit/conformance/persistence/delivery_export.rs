// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 9: the handoff export and the delivery statement. An export
//! is one atomic batch on every backend: the target, purpose and bundle texts
//! (`ContentWrite`), one `HandoffExported` on the topic's delivery stream and
//! the receipt, under the topic-wide snapshot guard; a delivery statement is
//! one `HandoffDeliveryConfirmed` with no guard and no text. Every backend
//! gives the same numbers, digests, receipts and records, rolls back every
//! commit fault completely, refuses a commit after the judged snapshot,
//! replays without a second fact, keeps two topics' exports apart, and reads
//! back through its ledger codec and projections exactly what was committed.
use super::artifact_generated::{fixture, human, reference, write, NOW_MICROS, NOW_MILLIS, TOPIC};
use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;
use crate::agreement::official_stream_id;
use crate::services::workbench::WorkbenchError;
use crate::testkit::{
    determinism_fakes::FakeClock, determinism_fakes::FakeId, inspection::contains_uuid,
};
use crate::{
    confirm_handoff_delivery, correct_meaning, create_concept, delivery_stream_id, export_handoff,
    generate_artifact, generated_artifact_stream_id, ArtifactPorts, ArtifactService,
    ConfirmHandoffDeliveryRequest, CorrectMeaningRequest, CreateConceptRequest, DeliveryEvent,
    ExportHandoffRequest, GenerateArtifactRequest, HandoffDeliveryConfirmed,
    HandoffDeliveryReceipt, HandoffExportReceipt, HandoffExported, HandoffPorts, HandoffService,
    TopicCommandPorts, TopicSnapshotGuard,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    BundleArtifactKindV1, HandoffCandidatesWire, HandoffItemWire, HandoffMeaningWire,
    HandoffPreviewRequestWire, HandoffSelectionWire,
};

const LABEL: &str = "delivery_export";
/// A second topic the member owns and the owner is not in.
const OTHER_TOPIC: Uuid = Uuid::from_u128(0x7C001);
/// A topic-members material registered after a judged snapshot.
const LATE: Uuid = Uuid::from_u128(0x7C010);
const OUTSIDER: Uuid = Uuid::from_u128(0x7C0FF);
const OWNER_HANDLE: &str = "delivery_owner";
const MEMBER_HANDLE: &str = "delivery_member";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice";
const OTHER_TARGET: &str = "Other agent";
const EXPORT_COMMAND: u128 = 0x7C901;
const CONFIRM_COMMAND: u128 = 0x7C902;

/// The UTC midnight starting the day of the fixture clock.
fn today() -> i64 {
    ideapot_domain::delivery::day_start(NOW_MICROS)
}

fn item(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn concept_one() -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept: 1,
        meanings: vec![HandoffMeaningWire {
            meaning: 1,
            version: 1,
        }],
    }
}

/// The official record, the PRD draft and concept 1, confirmed.
fn selection() -> Vec<HandoffSelectionWire> {
    vec![
        item(HandoffItemWire::OfficialRecord {
            official_version: 1,
        }),
        item(HandoffItemWire::ArtifactDraft {
            artifact_kind: BundleArtifactKindV1::Prd,
            version: 1,
        }),
        item(concept_one()),
    ]
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Independent oracle of the export request digest bytes (only the item
/// kinds this scenario sends).
fn export_digest(
    topic: Uuid,
    target: &str,
    items: &[HandoffSelectionWire],
    sha: &str,
    redelivers: Option<u64>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    lp(&mut hasher, "handoff-export-v1");
    hasher.update(topic.as_bytes());
    lp(&mut hasher, target);
    lp(&mut hasher, PURPOSE);
    hasher.update((items.len() as u64).to_be_bytes());
    for selection in items {
        match &selection.item {
            HandoffItemWire::OfficialRecord { official_version } => {
                hasher.update([0u8]);
                hasher.update(official_version.to_be_bytes());
            }
            HandoffItemWire::ArtifactDraft { version, .. } => {
                // PRD is kind code 0.
                hasher.update([1u8, 0u8]);
                hasher.update(version.to_be_bytes());
            }
            HandoffItemWire::Concept { concept, meanings } => {
                hasher.update([2u8]);
                hasher.update(concept.to_be_bytes());
                hasher.update((meanings.len() as u64).to_be_bytes());
                for meaning in meanings {
                    hasher.update(meaning.meaning.to_be_bytes());
                    hasher.update(meaning.version.to_be_bytes());
                }
            }
            HandoffItemWire::Relation { relation, version } => {
                hasher.update([3u8]);
                hasher.update(relation.to_be_bytes());
                hasher.update(version.to_be_bytes());
            }
        }
        hasher.update([u8::from(selection.confirmed)]);
    }
    lp(&mut hasher, sha);
    // A re-delivery appends its field name and the earlier export number.
    if let Some(previous) = redelivers {
        lp(&mut hasher, "redelivers");
        hasher.update(previous.to_be_bytes());
    }
    hasher.finalize().into()
}

/// Independent oracle of the delivery statement digest bytes.
fn delivery_digest(topic: Uuid, export: u64, day: i64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    lp(&mut hasher, "handoff-delivery-v1");
    hasher.update(topic.as_bytes());
    hasher.update(export.to_be_bytes());
    hasher.update(day.to_be_bytes());
    hasher.update([1u8]);
    hasher.finalize().into()
}

fn key(who: Uuid, command_type: &str, topic: Uuid, command: u128) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: who,
        command_type: command_type.into(),
        scope_marker: topic.to_string(),
        key: fixture_uuid(command),
    }
}

fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
    let declared: BTreeMap<Uuid, u64> = candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(declared.len(), candidate.expected_versions.len(), "{LABEL}");
    declared
}

fn exported_of(recorded: &RecordedDomainEvent) -> &HandoffExported {
    match &recorded.event {
        DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported)) => exported,
        other => panic!("{LABEL}: not an export: {other:?}"),
    }
}

/// Synthetic handles keep names independent of the backend's account rows;
/// `pinned` hands a command the snapshot taken before a competing commit.
struct NamedWorkbench {
    inner: Arc<dyn WorkbenchReadPort>,
    pinned: Option<WorkbenchSnapshot>,
    owner: Uuid,
    member: Uuid,
}

#[async_trait]
impl WorkbenchReadPort for NamedWorkbench {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = match &self.pinned {
            Some(snapshot) => {
                (snapshot.access.facts.topic_id == topic_id).then(|| snapshot.clone())
            }
            None => self.inner.workbench_snapshot(topic_id).await?,
        };
        Ok(snapshot.map(|mut snapshot| {
            snapshot.handles.insert(self.owner, OWNER_HANDLE.into());
            snapshot.handles.insert(self.member, MEMBER_HANDLE.into());
            snapshot
        }))
    }
}

/// Records every candidate batch; with `capture` it commits nothing and
/// reports the backend unavailable so a fault can be injected on exactly the
/// batch the real command assembled.
struct ObservedCommit {
    inner: Arc<dyn CommitPort>,
    capture: bool,
    batches: std::sync::Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for ObservedCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&crate::TopicSnapshotGuard>,
        expected_versions: &[crate::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, crate::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, digest).await
    }
    async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.batches.lock().unwrap().push(candidate.clone());
        if self.capture {
            return Err(PortError::Unavailable("captured".into()));
        }
        self.inner.commit(candidate).await
    }
}

impl ObservedCommit {
    fn new(inner: Arc<dyn CommitPort>, capture: bool) -> Self {
        Self {
            inner,
            capture,
            batches: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn last(&self) -> CommitBatch {
        self.batches.lock().unwrap().last().unwrap().clone()
    }
    fn count(&self) -> usize {
        self.batches.lock().unwrap().len()
    }
}

/// The real export and delivery commands and the S-10 reads over the named
/// workbench.
struct Commands<'a> {
    p: &'a PersistencePorts,
    commit: &'a ObservedCommit,
    ids: &'a FakeId,
    clock: &'a Arc<FakeClock>,
    owner: Uuid,
    member: Uuid,
}

impl Commands<'_> {
    fn named(&self, pinned: Option<WorkbenchSnapshot>) -> NamedWorkbench {
        NamedWorkbench {
            inner: self.p.workbench.clone(),
            pinned,
            owner: self.owner,
            member: self.member,
        }
    }

    fn service(&self) -> HandoffService {
        HandoffService::new(
            Arc::new(self.named(None)),
            self.p.access.clone(),
            self.p.content.clone(),
            self.clock.clone(),
        )
    }

    /// The bytes and digest `viewer` previews for `items` on `topic`.
    async fn preview(
        &self,
        viewer: Uuid,
        topic: Uuid,
        target: &str,
        items: Vec<HandoffSelectionWire>,
    ) -> (String, String) {
        let read = self
            .service()
            .preview(
                viewer,
                HandoffPreviewRequestWire {
                    topic_id: topic,
                    target: target.into(),
                    purpose: PURPOSE.into(),
                    items,
                    redelivers: None,
                },
            )
            .await
            .expect("delivery_export: preview");
        assert!(read.exportable, "{LABEL}: exportable preview");
        (
            read.bundle_json.expect("delivery_export: bytes"),
            read.bundle_sha256.expect("delivery_export: digest"),
        )
    }

    async fn records(
        &self,
        viewer: Uuid,
        topic: Uuid,
    ) -> Result<HandoffCandidatesWire, WorkbenchError> {
        self.service()
            .candidates_reflected(viewer, topic)
            .await
            .map(|(mut read, _)| {
                read.read_at_micros = 0;
                read
            })
    }

    async fn export(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        request: ExportHandoffRequest,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        export_handoff(
            &HandoffPorts {
                commit: self.commit,
                reads: &reads,
                access: self.p.access.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    async fn confirm(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        request: ConfirmHandoffDeliveryRequest,
    ) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        confirm_handoff_delivery(
            &HandoffPorts {
                commit: self.commit,
                reads: &reads,
                access: self.p.access.as_ref(),
                content: self.p.content.as_ref(),
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    async fn snapshot(&self, topic: Uuid) -> WorkbenchSnapshot {
        self.p
            .workbench
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap()
    }
}

fn export_request(
    topic: Uuid,
    command: u128,
    target: &str,
    items: Vec<HandoffSelectionWire>,
    sha: &str,
) -> ExportHandoffRequest {
    ExportHandoffRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        target: target.into(),
        purpose: PURPOSE.into(),
        items,
        bundle_sha256: sha.into(),
        redelivers: None,
    }
}

fn confirm_request(topic: Uuid, command: u128, export: u64) -> ConfirmHandoffDeliveryRequest {
    ConfirmHandoffDeliveryRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        export,
        delivered_on_micros: today(),
        acknowledged: true,
    }
}

/// The artifact seed plus the PRD draft and the owner's concept 1 on
/// `TOPIC`, and `OTHER_TOPIC`, which the member owns, with the member's
/// concept 1.
async fn prepared(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    ids: &FakeId,
    clock: &Arc<FakeClock>,
) -> PersistencePorts {
    let p = fixture(h, owner, member).await;
    let ports = TopicCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids,
        clock: clock.as_ref(),
    };
    let read = ArtifactService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    )
    .read_reflected(owner, TOPIC)
    .await
    .expect("delivery_export: artifact read")
    .0;
    generate_artifact(
        &ArtifactPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            content: p.content.as_ref(),
            ids,
            clock: clock.as_ref(),
        },
        &human(owner),
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7C900),
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("delivery_export: generate");

    let mut other = batch(member, 0x7C051, &[(OTHER_TOPIC, 0, 1)]);
    other.content_writes = vec![write(50, "Other topic"), write(51, "Other purpose")];
    officialization_events(
        &mut other,
        vec![DomainEvent::TopicOpened(crate::decide_open_topic(
            crate::OpenTopic {
                topic_id: OTHER_TOPIC,
                owner_id: member,
                title: reference(50),
                purpose: reference(51),
            },
        ))],
    );
    other.events[0].header.recorded_at = NOW_MICROS - 1_000_000;
    p.commit
        .commit(other)
        .await
        .expect("delivery_export: other topic");

    for (who, topic, command, term) in [
        (owner, TOPIC, 0x7C903, "Account"),
        (member, OTHER_TOPIC, 0x7C904, "Ledger"),
    ] {
        create_concept(
            &ports,
            &human(who),
            CreateConceptRequest {
                topic_id: topic,
                command_id: fixture_uuid(command),
                term: term.into(),
                text: "A billing entity".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("delivery_export: concept");
    }
    p
}

/// A competing registration of a topic-members material after a judged
/// snapshot: topic-attributed, on a stream no delivery command declares.
async fn compete_with_material(p: &PersistencePorts, owner: Uuid) {
    let mut late = batch(owner, 0x7C060, &[(LATE, 0, 1)]);
    late.content_writes = vec![write(52, "Late notes"), write(53, "Late body")];
    officialization_events(
        &mut late,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: LATE,
            topic_id: TOPIC,
            title: reference(52),
            body: reference(53),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
    );
    late.events[0].header.recorded_at = NOW_MICROS - 500_000;
    p.commit
        .commit(late)
        .await
        .expect("delivery_export: competing material");
}

/// A fault at `stage` leaves nothing of `candidate`: every declared stream
/// stays at its declared version, with no content or receipt; the same batch
/// then commits once and its retry returns the same receipt.
async fn rolled_back(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    candidate: &CommitBatch,
    stage: CommitStage,
    what: &str,
) {
    let before = replay(p, LABEL).await;
    h.fail_next_commit_at(stage).await;
    assert!(
        matches!(
            p.commit.commit(candidate.clone()).await,
            Err(PortError::Unavailable(_))
        ),
        "{LABEL} {what} fault_{stage:?}"
    );
    assert_eq!(
        replay(p, LABEL).await.events,
        before.events,
        "{LABEL} {what} fault_{stage:?}: ledger rolls back"
    );
    for expected in &candidate.expected_versions {
        assert_eq!(
            p.reader
                .load_events(expected.stream_id)
                .await
                .unwrap()
                .len() as u64,
            expected.version,
            "{LABEL} {what} fault_{stage:?}: no partial stream"
        );
    }
    for write in &candidate.content_writes {
        assert!(
            p.content.get(&write.reference).await.unwrap().is_none(),
            "{LABEL} {what} fault_{stage:?}: no text"
        );
    }
    assert!(
        p.commit
            .lookup_idempotent(
                &candidate.idempotency.key,
                candidate.idempotency.request_digest
            )
            .await
            .unwrap()
            .is_none(),
        "{LABEL} {what} fault_{stage:?}: no receipt"
    );
    let receipt = p
        .commit
        .commit(candidate.clone())
        .await
        .expect("delivery_export: recover");
    assert_eq!(
        p.commit
            .commit(candidate.clone())
            .await
            .expect("delivery_export: retry"),
        receipt
    );
}

pub(super) async fn delivery_export(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7C800, 0x7C800);
    let delivery = delivery_stream_id(TOPIC);
    let p = prepared(h, owner, member, &ids, &clock).await;
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // Before any export the records are empty for both members.
    for viewer in [owner, member] {
        let read = commands.records(viewer, TOPIC).await.unwrap();
        assert!(
            read.records.is_empty() && read.records_total == 0,
            "{LABEL}"
        );
    }

    // The member exports what the owner previewed: the same bytes.
    let (bytes, sha) = commands.preview(owner, TOPIC, TARGET, selection()).await;
    assert_eq!(
        sha,
        sha_hex(bytes.as_bytes()),
        "{LABEL}: digest of the bytes"
    );
    let judged = commands.snapshot(TOPIC).await;
    let topic_version = judged.access.facts.version;
    let ledger_before = replay(&p, LABEL).await;
    let request = export_request(TOPIC, EXPORT_COMMAND, TARGET, selection(), &sha);
    let receipt = commands
        .export(None, member, request.clone())
        .await
        .expect("delivery_export: export");
    assert_eq!(receipt.export, 1);
    assert_eq!(receipt.bundle_sha256, sha);
    assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
    let candidate = observed.last();
    assert_eq!(candidate.events.len(), 1);
    assert!(candidate.attachment_writes.is_empty());
    assert_eq!(candidate.reservation_judged_at_micros, None);
    assert_eq!(
        candidate.topic_guard,
        Some(TopicSnapshotGuard::for_topic(
            TOPIC,
            judged.access.authorization_position
        ))
    );
    assert_eq!(
        candidate
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        [TARGET, PURPOSE, bytes.as_str()]
    );
    let recorded = &candidate.events[0];
    assert_eq!(recorded.header.stream_id, delivery);
    assert_eq!(recorded.header.causation_id, fixture_uuid(EXPORT_COMMAND));
    assert_eq!(recorded.header.correlation_id, fixture_uuid(EXPORT_COMMAND));
    assert_eq!(recorded.header.actor, human(member).actor);
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    assert_eq!(recorded.header.schema_version, 1);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    let exported = exported_of(recorded);
    assert_eq!(
        (
            exported.export,
            exported.topic_id,
            exported.exported_by,
            exported.topic_version,
            exported.schema_version
        ),
        (1, TOPIC, member, topic_version, 1)
    );
    assert_eq!(exported.bundle_sha256, sha);
    assert_eq!(
        [&exported.target, &exported.purpose, &exported.bundle],
        [
            &candidate.content_writes[0].reference,
            &candidate.content_writes[1].reference,
            &candidate.content_writes[2].reference
        ]
    );
    assert_eq!(exported.items.len(), 3);
    assert!(exported
        .inputs
        .windows(2)
        .all(|pair| pair[0].sort_key() < pair[1].sort_key()));
    assert_eq!(
        candidate.idempotency.key,
        key(member, "ExportHandoff", TOPIC, EXPORT_COMMAND)
    );
    assert_eq!(
        candidate.idempotency.request_digest,
        export_digest(TOPIC, TARGET, &selection(), &sha, None)
    );
    assert_eq!(
        candidate.idempotency.result_bytes,
        format!(r#"{{"export":1,"bundle_sha256":"{sha}"}}"#).into_bytes()
    );
    let declared = declarations(&candidate);
    assert_eq!(declared.get(&TOPIC), Some(&topic_version));
    assert_eq!(declared.get(&delivery), Some(&0));
    assert_eq!(declared.get(&official_stream_id(TOPIC)), Some(&1));
    assert_eq!(declared.get(&generated_artifact_stream_id(TOPIC)), Some(&1));

    // The one event is the whole ledger delta; the codec gives back exactly
    // the committed event, and the texts are stored under their references.
    let ledger_after = replay(&p, LABEL).await;
    assert_eq!(ledger_after.events.len(), ledger_before.events.len() + 1);
    assert_eq!(
        ledger_after.events[..ledger_before.events.len()],
        ledger_before.events[..]
    );
    let stored = p.reader.load_events(delivery).await.unwrap();
    assert_eq!(stored, candidate.events, "{LABEL}: codec reconstruction");
    for write in &candidate.content_writes {
        assert_eq!(
            p.content.get(&write.reference).await.unwrap().as_deref(),
            Some(write.body.as_str()),
            "{LABEL}: stored text"
        );
    }
    assert_eq!(
        commands.snapshot(TOPIC).await.access.facts.version,
        topic_version,
        "{LABEL}: an export never moves the topic"
    );

    // Both members read the same record through the backend's projections.
    let owner_read = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(commands.records(member, TOPIC).await.unwrap(), owner_read);
    assert_eq!(owner_read.records_total, 1);
    let row = &owner_read.records[0];
    assert_eq!(
        (
            row.export,
            row.context_version,
            row.item_count,
            row.exported_by.as_str(),
            row.exported_at_micros
        ),
        (1, topic_version, 3, MEMBER_HANDLE, NOW_MICROS)
    );
    assert_eq!(
        (row.target.as_str(), row.purpose.as_str()),
        (TARGET, PURPOSE)
    );
    assert_eq!(
        row.items,
        [
            "Official record v1",
            "PRD draft v1",
            "Concept 1 (1 meanings)"
        ]
    );
    assert_eq!(row.delivery, None);
    let records_json = serde_json::to_string(&owner_read.records).unwrap();
    assert!(
        !contains_uuid(&records_json),
        "{LABEL}: an id in the records"
    );
    transcript.push_str(&format!(
        "{LABEL}: export {} sha {sha} items {:?} inputs {} declared {:?}\n",
        receipt.export,
        row.items,
        exported.inputs.len(),
        declared.values().collect::<Vec<_>>()
    ));
    transcript.push_str(&format!("{LABEL}: records {records_json}\n"));

    // A replay returns the same receipt and adds nothing; another request
    // under the same command id conflicts.
    let batches = observed.count();
    assert_eq!(
        commands
            .export(None, member, request.clone())
            .await
            .unwrap(),
        receipt
    );
    let mut different = request.clone();
    different.target = "Another agent".into();
    assert_eq!(
        commands.export(None, member, different).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        observed.count(),
        batches,
        "{LABEL}: a replay commits nothing"
    );
    assert_eq!(replay(&p, LABEL).await.events, ledger_after.events);

    // The owner states the delivery: one fact, no text, no topic guard.
    let confirm = confirm_request(TOPIC, CONFIRM_COMMAND, 1);
    let delivered = commands
        .confirm(None, owner, confirm.clone())
        .await
        .expect("delivery_export: confirm");
    assert_eq!(delivered.delivery, 1);
    let statement = observed.last();
    assert_eq!(statement.events.len(), 1);
    assert!(statement.content_writes.is_empty());
    assert_eq!(statement.topic_guard, None);
    assert_eq!(
        declarations(&statement),
        BTreeMap::from([(TOPIC, topic_version), (delivery, 1)])
    );
    assert_eq!(
        statement.events[0].event,
        DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(
            HandoffDeliveryConfirmed {
                delivery: 1,
                export: 1,
                export_event_id: recorded.header.event_id,
                topic_id: TOPIC,
                bundle_sha256: sha.clone(),
                confirmed_by: owner,
                delivered_on_micros: today(),
                topic_version,
            }
        ))
    );
    assert_eq!(statement.events[0].header.stream_id, delivery);
    assert_eq!(
        statement.events[0].header.causation_id,
        fixture_uuid(CONFIRM_COMMAND)
    );
    assert_eq!(
        statement.idempotency.key,
        key(owner, "ConfirmHandoffDelivery", TOPIC, CONFIRM_COMMAND)
    );
    assert_eq!(
        statement.idempotency.request_digest,
        delivery_digest(TOPIC, 1, today())
    );
    assert_eq!(
        statement.idempotency.result_bytes,
        br#"{"delivery":1}"#.to_vec()
    );
    let stored = p.reader.load_events(delivery).await.unwrap();
    assert_eq!(
        stored,
        [candidate.events[0].clone(), statement.events[0].clone()],
        "{LABEL}: codec reconstruction of both facts"
    );
    // Its replay is the same fact; another statement is refused.
    let batches = observed.count();
    assert_eq!(
        commands.confirm(None, owner, confirm).await.unwrap(),
        delivered
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        commands
            .confirm(None, member, confirm_request(TOPIC, CONFIRM_COMMAND + 1, 1))
            .await,
        Err(WorkbenchError::Invalid(MessageCodeWire::AlreadyDelivered))
    );
    assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 2);
    let read = commands.records(member, TOPIC).await.unwrap();
    assert_eq!(commands.records(owner, TOPIC).await.unwrap(), read);
    let delivered_row = read.records[0].delivery.as_ref().expect("delivered");
    assert_eq!(
        (
            delivered_row.delivery,
            delivered_row.confirmed_by.as_str(),
            delivered_row.delivered_on_micros
        ),
        (1, OWNER_HANDLE, today())
    );
    transcript.push_str(&format!(
        "{LABEL}: delivery {} records {}\n",
        delivered.delivery,
        serde_json::to_string(&read.records).unwrap()
    ));

    // Isolation: the other topic numbers its own exports, its records and
    // texts never show in this topic, and the owner is not in it.
    let (other_bytes, other_sha) = commands
        .preview(member, OTHER_TOPIC, OTHER_TARGET, vec![item(concept_one())])
        .await;
    let other_receipt = commands
        .export(
            None,
            member,
            export_request(
                OTHER_TOPIC,
                0x7C905,
                OTHER_TARGET,
                vec![item(concept_one())],
                &other_sha,
            ),
        )
        .await
        .expect("delivery_export: other export");
    assert_eq!(other_receipt.export, 1, "{LABEL}: numbered per topic");
    assert_eq!(
        observed.last().idempotency.request_digest,
        export_digest(
            OTHER_TOPIC,
            OTHER_TARGET,
            &[item(concept_one())],
            &other_sha,
            None
        )
    );
    let other_stream = p
        .reader
        .load_events(delivery_stream_id(OTHER_TOPIC))
        .await
        .unwrap();
    assert_eq!(other_stream.len(), 1);
    assert_eq!(exported_of(&other_stream[0]).topic_id, OTHER_TOPIC);
    assert_eq!(
        workbench_topic_of(&other_stream[0].event),
        Some(OTHER_TOPIC)
    );
    assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 2);
    assert!(!other_bytes.contains(TARGET) && !bytes.contains(OTHER_TARGET));
    let here = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(here.records_total, 1);
    assert!(!serde_json::to_string(&here).unwrap().contains(OTHER_TARGET));
    let there = commands.records(member, OTHER_TOPIC).await.unwrap();
    assert_eq!(there.records_total, 1);
    assert_eq!(there.records[0].target, OTHER_TARGET);
    assert!(!serde_json::to_string(&there).unwrap().contains(TARGET));
    assert_eq!(
        commands.records(owner, OTHER_TOPIC).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands.records(OUTSIDER, TOPIC).await,
        Err(WorkbenchError::NotFound)
    );
    // Export 2 does not exist in this topic, whatever the other topic holds.
    assert_eq!(
        commands
            .confirm(None, owner, confirm_request(TOPIC, 0x7C906, 2))
            .await,
        Err(WorkbenchError::Invalid(
            MessageCodeWire::HandoffExportChanged
        ))
    );
    transcript.push_str(&format!(
        "{LABEL}: other topic export {} sha {other_sha}\n",
        other_receipt.export
    ));

    // A real removal on the backend, read without any injected handle: the
    // exporter is named a former member on every backend, and the recorded
    // export and statement stay.
    let mut removal = batch(owner, 0x7C062, &[(TOPIC, topic_version, 1)]);
    removal.content_writes = Vec::new();
    officialization_events(
        &mut removal,
        vec![DomainEvent::TopicMemberRemoved(crate::TopicMemberRemoved {
            schema_version: 1,
            topic_id: TOPIC,
            member_id: member,
        })],
    );
    removal.events[0].header.recorded_at = NOW_MICROS - 100_000;
    p.commit
        .commit(removal)
        .await
        .expect("delivery_export: member removal");
    let plain = HandoffService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let after_removal = plain
        .candidates_reflected(owner, TOPIC)
        .await
        .expect("delivery_export: records after removal")
        .0;
    assert_eq!(after_removal.records_total, 1);
    assert!(!after_removal.records_unavailable);
    let row = &after_removal.records[0];
    assert_eq!(
        row.exported_by, "a former member",
        "{LABEL}: removed exporter"
    );
    let statement_row = row.delivery.as_ref().expect("delivery_export: delivered");
    assert_ne!(statement_row.confirmed_by, "a former member");
    assert!(!contains_uuid(
        &serde_json::to_string(&after_removal.records).unwrap()
    ));
    assert_eq!(
        plain.candidates_reflected(member, TOPIC).await.map(|_| ()),
        Err(WorkbenchError::NotFound)
    );
    transcript.push_str(&format!(
        "{LABEL}: after removal exported_by {} total {}\n",
        row.exported_by, after_removal.records_total
    ));

    // A record of the topic after the judged snapshot: the export conflicts
    // through the topic-wide guard alone and leaves nothing; the delivery
    // statement, which declares no guard, is still recorded.
    let p = prepared(h, owner, member, &ids, &clock).await;
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    let (_, sha) = commands.preview(owner, TOPIC, TARGET, selection()).await;
    let pinned = commands.snapshot(TOPIC).await;
    compete_with_material(&p, owner).await;
    let ledger = replay(&p, LABEL).await;
    assert_eq!(
        commands
            .export(
                Some(pinned),
                member,
                export_request(TOPIC, 0x7C910, TARGET, selection(), &sha),
            )
            .await,
        Err(WorkbenchError::Conflict),
        "{LABEL}: guard"
    );
    let attempted = observed.last();
    assert!(!declarations(&attempted).contains_key(&LATE));
    assert_eq!(replay(&p, LABEL).await.events, ledger.events);
    assert!(p.reader.load_events(delivery).await.unwrap().is_empty());
    for write in &attempted.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(
            &attempted.idempotency.key,
            attempted.idempotency.request_digest
        )
        .await
        .unwrap()
        .is_none());
    // A fresh judgement exports; a statement judged before another record
    // of the topic is still recorded.
    let (_, sha) = commands.preview(owner, TOPIC, TARGET, selection()).await;
    commands
        .export(
            None,
            member,
            export_request(TOPIC, 0x7C911, TARGET, selection(), &sha),
        )
        .await
        .expect("delivery_export: export after the race");
    let pinned = commands.snapshot(TOPIC).await;
    let mut unrelated = batch(owner, 0x7C061, &[(Uuid::from_u128(0x7C011), 0, 1)]);
    unrelated.content_writes = vec![write(54, "Unrelated notes"), write(55, "Unrelated body")];
    officialization_events(
        &mut unrelated,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: Uuid::from_u128(0x7C011),
            topic_id: TOPIC,
            title: reference(54),
            body: reference(55),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
    );
    p.commit
        .commit(unrelated)
        .await
        .expect("delivery_export: unrelated material");
    assert_eq!(
        commands
            .confirm(Some(pinned), member, confirm_request(TOPIC, 0x7C912, 1))
            .await
            .expect("delivery_export: unguarded statement")
            .delivery,
        1
    );
    assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 2);
    transcript.push_str(&format!(
        "{LABEL}: after_judgement export conflict, statement recorded\n"
    ));

    // A fault at every stage leaves no text, event or receipt of the export
    // or of the statement; the same batch then commits once.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = prepared(h, owner, member, &ids, &clock).await;
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let commands = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let (_, sha) = commands.preview(owner, TOPIC, TARGET, selection()).await;
        assert_eq!(
            commands
                .export(
                    None,
                    member,
                    export_request(TOPIC, 0x7C920, TARGET, selection(), &sha),
                )
                .await,
            Err(WorkbenchError::Unavailable)
        );
        let candidate = capture.last();
        assert_eq!(candidate.content_writes.len(), 3);
        rolled_back(h, &p, &candidate, stage, "export").await;
        assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 1);
        if stage != CommitStage::ContentWrite {
            // A statement writes no text, so it has no content stage.
            assert_eq!(
                commands
                    .confirm(None, owner, confirm_request(TOPIC, 0x7C921, 1))
                    .await,
                Err(WorkbenchError::Unavailable)
            );
            let statement = capture.last();
            assert!(statement.content_writes.is_empty());
            rolled_back(h, &p, &statement, stage, "statement").await;
            assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 2);
        }
        transcript.push_str(&format!("{LABEL}: fault_{stage:?} rolled_back recovered\n"));
    }
}

const REDELIVERY_BRANCH: MessageCodeWire = MessageCodeWire::RedeliveryBranch { export: 1 };

/// A re-delivery of export 1: the preview with its comparison, then the
/// export request carrying the digest.
async fn redelivery_request(
    commands: &Commands<'_>,
    viewer: Uuid,
    command: u128,
) -> (ExportHandoffRequest, ideapot_wire::HandoffPreviewWire) {
    let preview = commands
        .service()
        .preview(
            viewer,
            HandoffPreviewRequestWire {
                topic_id: TOPIC,
                target: TARGET.into(),
                purpose: PURPOSE.into(),
                items: selection(),
                redelivers: Some(1),
            },
        )
        .await
        .expect("delivery_redelivery: preview");
    let sha = preview.bundle_sha256.clone().expect("a bundle");
    let mut request = export_request(TOPIC, command, TARGET, selection(), &sha);
    request.redelivers = Some(1);
    (request, preview)
}

/// Epic 7 entry 10: a re-delivery. The export and its `HandoffRedeliveryLinked`
/// are one atomic batch on every backend; a retry records one link; only the
/// first delivery of the exports linked to one export is recorded; the earlier
/// record is read back unchanged next to the chain; and the comparison of a
/// delivered export is derived on each read, the same on every backend.
pub(super) async fn delivery_redelivery(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let label = "delivery_redelivery";
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7C900, 0x7C900);
    let delivery = delivery_stream_id(TOPIC);
    let p = prepared(h, owner, member, &ids, &clock).await;
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // Export 1, stated delivered.
    let (_, sha) = commands.preview(owner, TOPIC, TARGET, selection()).await;
    commands
        .export(
            None,
            member,
            export_request(TOPIC, 0x7C930, TARGET, selection(), &sha),
        )
        .await
        .expect("delivery_redelivery: export 1");
    commands
        .confirm(None, owner, confirm_request(TOPIC, 0x7C931, 1))
        .await
        .expect("delivery_redelivery: delivery of export 1");
    let before = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(before.records.len(), 1, "{label}");
    let comparison = before.records[0].comparison.clone().expect("compared");
    assert!(
        comparison.changes.is_empty() && !comparison.unavailable,
        "{label}: nothing changed yet"
    );
    assert_eq!(commands.records(member, TOPIC).await.unwrap(), before);

    // The re-delivery preview compares and records nothing.
    let events_before = replay(&p, label).await;
    let (request, preview) = redelivery_request(&commands, owner, 0x7C932).await;
    assert_eq!(replay(&p, label).await.events, events_before.events);
    let compared = preview.redelivery.expect("a re-delivery preview");
    assert_eq!(compared.previous_export, 1);
    assert!(compared.identical, "{label}: the topic has not moved");
    assert_eq!(
        compared.rows,
        [
            "Unchanged: Official record v1",
            "Unchanged: PRD draft v1",
            "Unchanged: Concept 1 (1 meanings)",
        ]
    );

    // One batch: the export, then its link, on the delivery stream.
    let receipt = commands
        .export(None, member, request.clone())
        .await
        .expect("delivery_redelivery: export 2");
    assert_eq!(receipt.export, 2);
    let candidate = observed.last();
    assert_eq!(candidate.events.len(), 2, "{label}");
    assert_eq!(candidate.content_writes.len(), 3);
    assert_eq!(
        declarations(&candidate).get(&delivery),
        Some(&2),
        "{label}: declared version of the delivery stream"
    );
    assert_eq!(
        candidate.idempotency.request_digest,
        export_digest(TOPIC, TARGET, &selection(), &sha, Some(1)),
        "{label}: digest extended by the earlier export"
    );
    let exported = exported_of(&candidate.events[0]);
    assert_eq!(exported.export, 2);
    let linked = match &candidate.events[1].event {
        DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(linked)) => linked.clone(),
        other => panic!("{label}: not a link: {other:?}"),
    };
    assert_eq!(
        (
            linked.topic_id,
            linked.export,
            linked.previous_export,
            linked.linked_by,
            linked.previous_bundle_sha256.as_str()
        ),
        (TOPIC, 2, 1, member, sha.as_str())
    );
    for recorded in &candidate.events {
        assert_eq!(recorded.header.stream_id, delivery);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    let stored = p.reader.load_events(delivery).await.unwrap();
    assert_eq!(stored.len(), 4, "{label}");
    assert_eq!(
        stored[2..],
        candidate.events[..],
        "{label}: codec reconstruction of the export and its link"
    );
    // A retry (lost response) adds no second link; another body conflicts.
    let batches = observed.count();
    assert_eq!(
        commands
            .export(None, member, request.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(
        observed.count(),
        batches,
        "{label}: a replay commits nothing"
    );
    let mut plain = request.clone();
    plain.redelivers = None;
    assert_eq!(
        commands.export(None, member, plain).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 4);

    // The earlier record is unchanged next to the chain, for both members.
    let after = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(commands.records(member, TOPIC).await.unwrap(), after);
    let mut first = after.records[1].clone();
    assert_eq!(first.redelivered_as.len(), 1);
    assert!(!first.redelivered_as[0].delivered);
    assert_eq!(after.records[0].redelivers, Some(1));
    first.redelivered_as = Vec::new();
    assert_eq!(first, before.records[0], "{label}: export 1 is unchanged");
    transcript.push_str(&format!(
        "{label}: linked {} -> {} sha {} records {}\n",
        linked.export,
        linked.previous_export,
        linked.previous_bundle_sha256,
        serde_json::to_string(&after.records).unwrap()
    ));

    // A second re-delivery of export 1 and the race of their deliveries: only
    // the first delivery of the chain is recorded.
    let (second_request, _) = redelivery_request(&commands, owner, 0x7C933).await;
    assert_eq!(
        commands
            .export(None, owner, second_request)
            .await
            .expect("delivery_redelivery: export 3")
            .export,
        3
    );
    commands
        .confirm(None, owner, confirm_request(TOPIC, 0x7C934, 2))
        .await
        .expect("delivery_redelivery: delivery of export 2");
    assert_eq!(
        commands
            .confirm(None, member, confirm_request(TOPIC, 0x7C935, 3))
            .await,
        Err(WorkbenchError::Invalid(REDELIVERY_BRANCH))
    );
    assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 7);
    let chain = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(chain.records[2].redelivered_as.len(), 2);
    assert!(chain.records[2].item_refs.is_empty(), "export 1 is no head");
    assert!(
        chain.records[0].comparison.is_none(),
        "export 3 is undelivered"
    );
    transcript.push_str(&format!(
        "{label}: chain {}\n",
        serde_json::to_string(
            &chain
                .records
                .iter()
                .map(|row| (row.export, &row.redelivers, &row.redelivered_as))
                .collect::<Vec<_>>()
        )
        .unwrap()
    ));

    // A comparison is derived on every read: a corrected meaning shows after
    // the delivery and records nothing.
    let ports = TopicCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    correct_meaning(
        &ports,
        &human(owner),
        CorrectMeaningRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(0x7C936),
            concept: 1,
            meaning: 1,
            version: 1,
            text: "A named billing entity".into(),
            reason: "Clearer".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        },
    )
    .await
    .expect("delivery_redelivery: correction");
    let ledger = replay(&p, label).await;
    let changed = commands.records(owner, TOPIC).await.unwrap();
    assert_eq!(commands.records(member, TOPIC).await.unwrap(), changed);
    for number in [1, 2] {
        let row = changed
            .records
            .iter()
            .find(|row| row.export == number)
            .unwrap();
        let comparison = row.comparison.as_ref().expect("a delivered export");
        assert_eq!(
            comparison
                .changes
                .iter()
                .map(|change| change.text.as_str())
                .collect::<Vec<_>>(),
            ["Concept 1 meaning 1 was corrected from v1 to v2."],
            "{label}: export {number}"
        );
    }
    assert_eq!(
        replay(&p, label).await.events,
        ledger.events,
        "{label}: a read records nothing"
    );
    transcript.push_str(&format!(
        "{label}: comparison {}\n",
        serde_json::to_string(
            &changed
                .records
                .iter()
                .map(|row| (row.export, &row.comparison))
                .collect::<Vec<_>>()
        )
        .unwrap()
    ));

    // A fault at every stage leaves neither the export, nor its link, nor its
    // texts, nor its receipt; the same batch then commits once.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = prepared(h, owner, member, &ids, &clock).await;
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let first = Commands {
            p: &p,
            commit: &observed,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let (_, sha) = first.preview(owner, TOPIC, TARGET, selection()).await;
        first
            .export(
                None,
                member,
                export_request(TOPIC, 0x7C940, TARGET, selection(), &sha),
            )
            .await
            .expect("delivery_redelivery: export 1 again");
        first
            .confirm(None, owner, confirm_request(TOPIC, 0x7C941, 1))
            .await
            .expect("delivery_redelivery: delivery again");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let commands = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let (request, _) = redelivery_request(&commands, owner, 0x7C942).await;
        assert_eq!(
            commands.export(None, member, request).await,
            Err(WorkbenchError::Unavailable)
        );
        let candidate = capture.last();
        assert_eq!(candidate.events.len(), 2);
        assert_eq!(candidate.content_writes.len(), 3);
        rolled_back(h, &p, &candidate, stage, "redelivery").await;
        assert_eq!(p.reader.load_events(delivery).await.unwrap().len(), 4);
        transcript.push_str(&format!("{label}: fault_{stage:?} rolled_back recovered\n"));
    }
}
