// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 handoff export and delivery statement (epic 7 entry 9) against the
//! in-memory ledger. An export judges the previewed request again on the
//! command's one member snapshot and records, in one atomic batch, one
//! `HandoffExported` on the topic's delivery stream, the target, purpose and
//! bundle texts and the receipt; any refusal records nothing. A delivery
//! statement is one `HandoffDeliveryConfirmed`, never judged again. The
//! request digests are checked against an independent oracle, the bundle
//! digest against an independent hasher, and nothing private or any UUID
//! reaches a receipt, an error or the records list.
//!
//! The 7.8 preview tests stay in `tests/delivery.rs`; the fixture below is a
//! copy of its helpers so the two targets stay independent.

use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    canonicalize, client_relay_stream_id, concept_stream_id, confirm_handoff_delivery,
    correct_meaning, create_concept, delivery_stream_id, export_handoff, generate_artifact,
    generated_artifact_stream_id, handle_agreement, handle_membership, handle_open_topic,
    handle_understanding, handle_workbench, official_stream_id, officialize_decision,
    ports::topic::TopicListSnapshot,
    record_relation, retract_relation,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, AiSessionReadPort, ArtifactPorts, ArtifactService,
    AttentionReadPorts, AttentionService, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConceptService, ConfirmHandoffDeliveryRequest, ContentRef, ContentStorePort,
    CorrectMeaningRequest, CreateConceptRequest, DeliveryEvent, DomainEvent, EventHeader,
    ExpectedStreamVersion, ExportHandoffRequest, ExportInput, ExportedItem, ExportedMeaning,
    GenerateArtifactRequest, GeneratedArtifactEvent, GeneratedArtifactKind,
    HandoffDeliveryConfirmed, HandoffDeliveryReceipt, HandoffExportReceipt, HandoffExported,
    HandoffPorts, HandoffService, IdempotencyKey, IdempotencyRecord, ImpactReviewService,
    LedgerPosition, MembershipAction, MembershipRequest, OfficializeDecisionRequest,
    OpenTopicRequest, PortError, Principal, RecordRelationRequest, RecordedDomainEvent,
    RetractRelationRequest, TopicAccessSnapshot, TopicCommandPorts, TopicListItem, TopicListPort,
    TopicMemberAdmitted, TopicSnapshotGuard, Uuid, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot, MAX_EXPORT_INPUTS,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    BundleArtifactKindV1, ConceptSourceChoiceWire, ConceptSourceKindWire, HandoffCandidatesWire,
    HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire, HandoffPreviewWire,
    HandoffSelectionWire, MaterialCitationWire, MeaningEndWire, RelationTypeWire,
    WorkbenchActionWire, WorkbenchCommandWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Related member `zara`.
const A: u128 = 2;
/// Related member `mina`.
const B: u128 = 3;
/// Member `yuna`.
const C: u128 = 4;
/// Admitted during a test; no handle.
const LATE: u128 = 5;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, A, B, C];
const NOW_MS: i64 = 1_700_000_000_000;
const NOW_MICROS: i64 = NOW_MS * 1_000;
const DAY: i64 = 86_400_000_000;
/// The UTC midnight starting the day of `NOW_MICROS`.
const TODAY: i64 = 1_699_920_000_000_000;

const WORDING: &str = "Adopt a written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const MATERIAL_TITLE: &str = "Pilot log";
const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const U_TEXT: &str = "The office has two floors";
const TARGET: &str = "Implementation agent";
const PURPOSE: &str = "Plan the first slice\nKeep it small";

const PREVIEW_AGAIN: MessageCodeWire = MessageCodeWire::HandoffPreviewAgain;
const CONFIRM_EVERY_ITEM: MessageCodeWire = MessageCodeWire::HandoffConfirmItems;
const NOT_ALL_INCLUDED: MessageCodeWire = MessageCodeWire::HandoffNotAllIncluded;
const BUNDLE_CHANGED: MessageCodeWire = MessageCodeWire::HandoffBundleChanged;
const ENTER_DELIVERY_DATE: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::DeliveryDate,
};
const DELIVERED_IN_FUTURE: MessageCodeWire = MessageCodeWire::DeliveryInFuture;
const DELIVERED_BEFORE_EXPORT: MessageCodeWire = MessageCodeWire::DeliveryBeforeExport;
const CONFIRM_FILE: MessageCodeWire = MessageCodeWire::ConfirmDelivery;
const ALREADY_DELIVERED: MessageCodeWire = MessageCodeWire::AlreadyDelivered;
const EXPORT_CHANGED: MessageCodeWire = MessageCodeWire::HandoffExportChanged;
const NOT_HUMAN_EXPORT: MessageCodeWire = MessageCodeWire::PersonRequired;
const NOT_HUMAN_DELIVERY: MessageCodeWire = MessageCodeWire::PersonRequired;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn human(n: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(n).to_string(),
        },
    }
}

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn handle_of(member: u128) -> &'static str {
    match member {
        OWNER => "owner",
        A => "zara",
        B => "mina",
        C => "yuna",
        _ => "ghost",
    }
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

/// The lower-case hex SHA-256 of `bytes`, written independently of the
/// service's encoder.
fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── Independent request digest oracles ─────────────────────────────────

fn put_text(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(&(text.len() as u64).to_be_bytes());
    bytes.extend_from_slice(text.as_bytes());
}

fn put_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

/// `handoff-export-v1`, the topic, the trimmed target and purpose, the item
/// count, each item (tag, numbers) with its confirmation byte in the order
/// sent, then the submitted digest.
fn export_oracle(
    topic: Uuid,
    target: &str,
    purpose: &str,
    items: &[HandoffSelectionWire],
    sha: &str,
    redelivers: Option<u64>,
) -> [u8; 32] {
    let mut bytes = Vec::new();
    put_text(&mut bytes, "handoff-export-v1");
    bytes.extend_from_slice(topic.as_bytes());
    put_text(&mut bytes, target);
    put_text(&mut bytes, purpose);
    put_u64(&mut bytes, items.len() as u64);
    for selection in items {
        match &selection.item {
            HandoffItemWire::OfficialRecord { official_version } => {
                bytes.push(0);
                put_u64(&mut bytes, *official_version);
            }
            HandoffItemWire::ArtifactDraft {
                artifact_kind,
                version,
            } => {
                bytes.push(1);
                bytes.push(match artifact_kind {
                    BundleArtifactKindV1::Prd => 0,
                    BundleArtifactKindV1::Ux => 1,
                    BundleArtifactKindV1::Architecture => 2,
                    BundleArtifactKindV1::Epic => 3,
                    BundleArtifactKindV1::Story => 4,
                });
                put_u64(&mut bytes, *version);
            }
            HandoffItemWire::Concept { concept, meanings } => {
                bytes.push(2);
                put_u64(&mut bytes, *concept);
                put_u64(&mut bytes, meanings.len() as u64);
                for meaning in meanings {
                    put_u64(&mut bytes, meaning.meaning);
                    put_u64(&mut bytes, meaning.version);
                }
            }
            HandoffItemWire::Relation { relation, version } => {
                bytes.push(3);
                put_u64(&mut bytes, *relation);
                put_u64(&mut bytes, *version);
            }
        }
        bytes.push(u8::from(selection.confirmed));
    }
    put_text(&mut bytes, sha);
    // A re-delivery appends its field name and the earlier export number; an
    // export without one hashes exactly what it always did.
    if let Some(previous) = redelivers {
        put_text(&mut bytes, "redelivers");
        put_u64(&mut bytes, previous);
    }
    Sha256::digest(&bytes).into()
}

fn delivery_oracle(topic: Uuid, export: u64, day: i64, acknowledged: bool) -> [u8; 32] {
    let mut bytes = Vec::new();
    put_text(&mut bytes, "handoff-delivery-v1");
    bytes.extend_from_slice(topic.as_bytes());
    put_u64(&mut bytes, export);
    bytes.extend_from_slice(&day.to_be_bytes());
    bytes.push(u8::from(acknowledged));
    Sha256::digest(&bytes).into()
}

// ── Items ───────────────────────────────────────────────────────────────

fn official(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

fn prd(version: u64) -> HandoffItemWire {
    HandoffItemWire::ArtifactDraft {
        artifact_kind: BundleArtifactKindV1::Prd,
        version,
    }
}

fn concept(concept: u64, meanings: &[(u64, u64)]) -> HandoffItemWire {
    HandoffItemWire::Concept {
        concept,
        meanings: meanings
            .iter()
            .map(|(meaning, version)| HandoffMeaningWire {
                meaning: *meaning,
                version: *version,
            })
            .collect(),
    }
}

fn relation(relation: u64, version: u64) -> HandoffItemWire {
    HandoffItemWire::Relation { relation, version }
}

fn yes(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: true,
    }
}

fn no(item: HandoffItemWire) -> HandoffSelectionWire {
    HandoffSelectionWire {
        item,
        confirmed: false,
    }
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn everything() -> Vec<HandoffSelectionWire> {
    vec![
        yes(official(1)),
        yes(prd(1)),
        yes(concept(1, &[(1, 1)])),
        yes(concept(2, &[(2, 1)])),
        yes(relation(1, 1)),
    ]
}

fn cites(handle: u64) -> ConceptSourceChoiceWire {
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle,
        version: 1,
    }
}

/// A well-formed digest no bundle of the fixture has.
fn other_sha() -> String {
    "0123456789abcdef".repeat(4)
}

// ── Ports that count or record ─────────────────────────────────────────

/// Counts every full snapshot and every light access snapshot.
struct Counting {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
}

impl Counting {
    fn new(store: &Arc<MemoryCommitPort>) -> Arc<Self> {
        Arc::new(Self {
            store: store.clone(),
            snapshots: AtomicUsize::new(0),
            access: AtomicUsize::new(0),
        })
    }

    fn snapshots(&self) -> usize {
        self.snapshots.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl WorkbenchReadPort for Counting {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Counting {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

/// Commits through the store and keeps every batch a command offered and
/// every batch the store accepted.
struct Recorder {
    inner: Arc<MemoryCommitPort>,
    attempted: Mutex<Vec<CommitBatch>>,
    committed: Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for Recorder {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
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

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.attempted.lock().push(batch.clone());
        let receipt = self.inner.commit(batch.clone()).await?;
        self.committed.lock().push(batch);
        Ok(receipt)
    }
}

/// What a refusal must leave as it was: every event, every accepted batch
/// (the only way content and receipts are written) and the delivery stream.
#[derive(Debug, PartialEq, Eq)]
struct Mark {
    events: usize,
    committed: usize,
    content_writes: usize,
    deliveries: usize,
}

// ── The fixture ──────────────────────────────────────────────────────────

/// Owner, related members A and B, member C; the owner's Topic members
/// material "Pilot log"; claims P (a conditional assumption with a condition
/// citing the material), Q (an uncertainty) and U (an if premise), `P
/// DependsOn Q`, `U Disputes P`; wording 1 with premise P officialized; the
/// PRD draft; the owner's concept 1 "Account" (meaning 1) and concept 2
/// "Customer" (meaning 2) with relation 1 (1 depends on 2).
struct Fixture {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<Recorder>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    question: Uuid,
    p: Uuid,
    q: Uuid,
    u: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let recorder = Arc::new(Recorder {
            inner: store.clone(),
            attempted: Mutex::new(Vec::new()),
            committed: Mutex::new(Vec::new()),
        });
        let mut f = Self {
            store,
            recorder,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            topic: Uuid::nil(),
            material: Uuid::nil(),
            question: Uuid::nil(),
            p: Uuid::nil(),
            q: Uuid::nil(),
            u: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = f.open().await;
        for member in [A, B, C] {
            f.member(member, MembershipAction::Admit).await;
        }
        for (member, reason) in [(A, "Runs the pilot"), (B, "Reviews the pilot")] {
            f.member(
                member,
                MembershipAction::Relate {
                    reason: reason.into(),
                },
            )
            .await;
        }
        f.material = f.register(OWNER, MATERIAL_TITLE, "Topic members").await;
        f.question = f
            .understand(
                A,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        f.p = f
            .record_claim(
                OWNER,
                P_TEXT,
                "Conditional assumption",
                Some(P_CONDITION),
                vec![MaterialCitationWire {
                    material_id: f.material,
                    version: 1,
                }],
            )
            .await;
        f.q = f
            .record_claim(OWNER, Q_TEXT, "Uncertainty", None, Vec::new())
            .await;
        f.u = f
            .record_claim(OWNER, U_TEXT, "If premise", None, Vec::new())
            .await;
        f.relate(f.p, f.q, "Depends on").await;
        f.relate(f.u, f.p, "Disputes").await;
        f.propose(vec![f.p]).await;
        f.officialize(1).await;
        f.generate_prd(OWNER).await;
        f.create(OWNER, "Account", "A billing entity", Vec::new(), 0)
            .await;
        f.create(OWNER, "Customer", "A person who pays", Vec::new(), 0)
            .await;
        f.relate_meanings(end(1, 1, 1), end(2, 2, 1)).await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn open(&self) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: self.command(),
                title: "Pilot".into(),
                purpose: "Decide the pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
    }

    async fn member(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> ideapot_wire::WorkbenchResultWire {
        handle_workbench(
            WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("workbench command")
    }

    async fn register(&self, who: u128, title: &str, audience: &str) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "notes.md".into(),
                title: title.into(),
                body: format!("Body of {title}"),
                audience: audience.into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await
        .target_id
    }

    async fn record_claim(
        &self,
        who: u128,
        body: &str,
        state: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: state.into(),
                evidence,
                condition: condition.map(Into::into),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
        .target_id
    }

    async fn relate(&self, claim_id: Uuid, related_claim_id: Uuid, kind: &str) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id,
                related_claim_id,
                kind: kind.into(),
            },
        )
        .await;
    }

    async fn withdraw_material(&self, material: Uuid) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: "Wrong file".into(),
            },
        )
        .await;
    }

    async fn raise_objection_on_q(&self) {
        self.workbench(
            A,
            WorkbenchActionWire::RaiseObjection {
                claim_id: self.q,
                version: 1,
                cited_evidence: None,
                reason: "Secret objection reason".into(),
            },
        )
        .await;
    }

    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            ideapot_application::UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("understanding record")
        .target_id
    }

    async fn align(&self, who: u128) {
        self.understand(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: self.question,
                    answer: "A shared decision log".into(),
                    meaning_unclear: false,
                }],
                reason: "Understood the pilot".into(),
                personal: None,
            },
        )
        .await;
    }

    async fn agreement(&self, who: u128, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .expect("agreement command");
    }

    async fn propose(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises,
        };
        self.agreement(A, action).await;
    }

    /// Both related members align and agree on wording `wording_version`; B
    /// officializes it.
    async fn officialize(&self, wording_version: u64) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version,
                position: "Agree".into(),
                reason: "Stated on the pilot".into(),
                audience: "RelatedMembers".into(),
            };
            self.agreement(member, action).await;
        }
        officialize_decision(
            &self.ports(),
            &human(B),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version,
            },
        )
        .await
        .expect("officialize");
    }

    /// A revised wording 2 of the same decision, officialized again.
    async fn reofficialize(&self) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version: 1,
            wording: format!("{WORDING} v2"),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            reason: "Scope changed".into(),
            premises: vec![self.p],
        };
        self.agreement(A, action).await;
        self.officialize(2).await;
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }

    async fn version(&self) -> u64 {
        self.snapshot().await.access.facts.version
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn generate_prd(&self, who: u128) {
        let read = ArtifactService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(who), self.topic)
        .await
        .expect("artifact read")
        .0;
        generate_artifact(
            &ArtifactPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            GenerateArtifactRequest {
                topic_id: self.topic,
                command_id: self.command(),
                kind: "prd".into(),
                topic_version: read.topic_version,
                official_version: read.official_stream_version,
                generated_version: read.generated_version,
            },
        )
        .await
        .expect("generated");
    }

    async fn create(
        &self,
        who: u128,
        term: &str,
        text: &str,
        sources: Vec<ConceptSourceChoiceWire>,
        candidate_snapshot: u64,
    ) {
        create_concept(
            &self.ports(),
            &human(who),
            CreateConceptRequest {
                topic_id: self.topic,
                command_id: self.command(),
                term: term.into(),
                text: text.into(),
                candidate_snapshot,
                sources,
            },
        )
        .await
        .expect("concept created");
    }

    async fn correct(&self, who: u128, target: (u64, u64, u64), text: &str) {
        correct_meaning(
            &self.ports(),
            &human(who),
            CorrectMeaningRequest {
                topic_id: self.topic,
                command_id: self.command(),
                concept: target.0,
                meaning: target.1,
                version: target.2,
                text: text.into(),
                reason: "Clearer".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("meaning corrected");
    }

    async fn relate_meanings(&self, from: MeaningEndWire, to: MeaningEndWire) {
        record_relation(
            &self.ports(),
            &human(OWNER),
            RecordRelationRequest {
                topic_id: self.topic,
                command_id: self.command(),
                from,
                to,
                relation_type: RelationTypeWire::DependsOn,
                condition: String::new(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("relation recorded");
    }

    async fn retract_relation(&self, relation: u64, version: u64) {
        retract_relation(
            &self.ports(),
            &human(OWNER),
            RetractRelationRequest {
                topic_id: self.topic,
                command_id: self.command(),
                relation,
                version,
                reason: "No longer true".into(),
            },
        )
        .await
        .expect("relation retracted");
    }

    /// The viewer's S-06 candidate snapshot and the handle of the material
    /// titled `title`.
    async fn candidate(&self, viewer: u128, title: &str) -> (u64, u64) {
        let read = ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(viewer), self.topic)
        .await
        .expect("concept read")
        .0;
        let handle = read
            .material_candidates
            .iter()
            .find(|candidate| candidate.title == title)
            .unwrap_or_else(|| panic!("{title} is a candidate"))
            .handle;
        (read.candidate_snapshot, handle)
    }

    fn handoff(&self) -> HandoffService {
        HandoffService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn preview(
        &self,
        viewer: u128,
        items: Vec<HandoffSelectionWire>,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        self.handoff()
            .preview(
                id(viewer),
                HandoffPreviewRequestWire {
                    topic_id: self.topic,
                    target: TARGET.into(),
                    purpose: PURPOSE.into(),
                    items,
                    redelivers: None,
                },
            )
            .await
    }

    /// The bytes and digest the preview of `items` shows `viewer`.
    async fn previewed(&self, viewer: u128, items: Vec<HandoffSelectionWire>) -> (String, String) {
        let read = self.preview(viewer, items).await.expect("preview");
        assert!(read.exportable, "the previewed selection is exportable");
        (
            read.bundle_json.expect("bundle"),
            read.bundle_sha256.expect("digest"),
        )
    }

    /// The records and candidates every member reads.
    async fn records(&self, viewer: u128) -> Result<HandoffCandidatesWire, WorkbenchError> {
        self.handoff()
            .candidates_reflected(id(viewer), self.topic)
            .await
            .map(|(mut read, _)| {
                read.read_at_micros = 0;
                read
            })
    }

    fn export_request(&self, items: Vec<HandoffSelectionWire>, sha: &str) -> ExportHandoffRequest {
        ExportHandoffRequest {
            topic_id: self.topic,
            command_id: self.command(),
            target: TARGET.into(),
            purpose: PURPOSE.into(),
            items,
            bundle_sha256: sha.into(),
            redelivers: None,
        }
    }

    fn handoff_ports<'a>(&'a self, reads: &'a dyn WorkbenchReadPort) -> HandoffPorts<'a> {
        HandoffPorts {
            commit: self.recorder.as_ref(),
            reads,
            access: self.store.as_ref(),
            content: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// An export over a given read and access port pair.
    async fn export_over(
        &self,
        reads: &dyn WorkbenchReadPort,
        access: &dyn AccessReadPort,
        who: u128,
        request: ExportHandoffRequest,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        let mut ports = self.handoff_ports(reads);
        ports.access = access;
        export_handoff(&ports, &human(who), request).await
    }

    async fn export_as(
        &self,
        reads: &dyn WorkbenchReadPort,
        principal: &Principal,
        request: ExportHandoffRequest,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        export_handoff(&self.handoff_ports(reads), principal, request).await
    }

    async fn export(
        &self,
        who: u128,
        request: ExportHandoffRequest,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        self.export_as(self.store.as_ref(), &human(who), request)
            .await
    }

    /// Previews everything as `who` and exports it.
    async fn export_everything(
        &self,
        who: u128,
    ) -> (ExportHandoffRequest, HandoffExportReceipt, String) {
        let (bytes, sha) = self.previewed(who, everything()).await;
        let request = self.export_request(everything(), &sha);
        let receipt = self.export(who, request.clone()).await.expect("export");
        (request, receipt, bytes)
    }

    fn confirm_request(&self, export: u64, day: i64) -> ConfirmHandoffDeliveryRequest {
        ConfirmHandoffDeliveryRequest {
            topic_id: self.topic,
            command_id: self.command(),
            export,
            delivered_on_micros: day,
            acknowledged: true,
        }
    }

    async fn confirm_as(
        &self,
        reads: &dyn WorkbenchReadPort,
        principal: &Principal,
        request: ConfirmHandoffDeliveryRequest,
    ) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
        confirm_handoff_delivery(&self.handoff_ports(reads), principal, request).await
    }

    async fn confirm(
        &self,
        who: u128,
        request: ConfirmHandoffDeliveryRequest,
    ) -> Result<HandoffDeliveryReceipt, WorkbenchError> {
        self.confirm_as(self.store.as_ref(), &human(who), request)
            .await
    }

    fn deliveries(&self) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::Delivery(_)))
            .collect()
    }

    fn exports(&self) -> Vec<(RecordedDomainEvent, HandoffExported)> {
        self.deliveries()
            .into_iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported)) => {
                    let exported = exported.clone();
                    Some((recorded, exported))
                }
                _ => None,
            })
            .collect()
    }

    fn confirmations(&self) -> Vec<(RecordedDomainEvent, HandoffDeliveryConfirmed)> {
        self.deliveries()
            .into_iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(confirmed)) => {
                    let confirmed = confirmed.clone();
                    Some((recorded, confirmed))
                }
                _ => None,
            })
            .collect()
    }

    fn mark(&self) -> Mark {
        let committed = self.recorder.committed.lock();
        Mark {
            events: self.store.event_count(),
            committed: committed.len(),
            content_writes: committed
                .iter()
                .map(|batch| batch.content_writes.len())
                .sum(),
            deliveries: self.deliveries().len(),
        }
    }

    fn last_attempt(&self) -> CommitBatch {
        self.recorder
            .attempted
            .lock()
            .last()
            .expect("a batch was offered")
            .clone()
    }

    fn last_commit(&self) -> CommitBatch {
        self.recorder
            .committed
            .lock()
            .last()
            .expect("a batch was committed")
            .clone()
    }

    fn key(&self, who: u128, command_type: &str, command_id: Uuid) -> IdempotencyKey {
        IdempotencyKey {
            principal_id: id(who),
            command_type: command_type.into(),
            scope_marker: self.topic.to_string(),
            key: command_id,
        }
    }

    /// Whether no receipt exists under the key, whatever its digest.
    async fn no_receipt(&self, who: u128, command_type: &str, command_id: Uuid) -> bool {
        matches!(
            self.store
                .lookup_idempotent(&self.key(who, command_type, command_id), [0; 32])
                .await,
            Ok(None)
        )
    }

    /// The header id of the official record v1 and of the PRD draft v1 with
    /// the draft's body.
    fn official_and_draft(&self) -> (Uuid, Uuid, ContentRef) {
        let events = self.store.events();
        let official = events
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::DecisionOfficialized(event)
                    if event.topic_id == self.topic && event.official_version == 1 =>
                {
                    Some(recorded.header.event_id)
                }
                _ => None,
            })
            .expect("official record v1");
        let (draft, body) = events
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => {
                    Some((recorded.header.event_id, draft.body.clone()))
                }
                _ => None,
            })
            .expect("draft v1");
        (official, draft, body)
    }

    /// Commits one stored delivery event directly, as a corrupt ledger would.
    async fn store_delivery(&self, stream: Uuid, version: u64, event: DeliveryEvent, n: u128) {
        self.store_delivery_with(stream, version, event, n, true)
            .await;
    }

    /// Commits the stored export `exported` (texts in slots of `n`) on the
    /// topic's delivery stream without its target, purpose and bundle texts.
    async fn store_delivery_without_texts(&self, exported: HandoffExported, n: u128) {
        self.store_delivery_with(
            delivery_stream_id(self.topic),
            0,
            DeliveryEvent::HandoffExported(exported),
            n,
            false,
        )
        .await;
    }

    async fn store_delivery_with(
        &self,
        stream: Uuid,
        version: u64,
        event: DeliveryEvent,
        n: u128,
        texts: bool,
    ) {
        let event = DomainEvent::Delivery(event);
        let event_id = Uuid::from_u128(0xBAD0_0000 + n);
        let content_writes = if texts {
            vec![
                ideapot_application::ContentWrite {
                    reference: stored_ref(n, 1),
                    body: "Stored target".into(),
                },
                ideapot_application::ContentWrite {
                    reference: stored_ref(n, 2),
                    body: "Stored purpose".into(),
                },
                ideapot_application::ContentWrite {
                    reference: stored_ref(n, 3),
                    body: "{}".into(),
                },
            ]
        } else {
            Vec::new()
        };
        self.store
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                topic_guard: None,
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: event_id,
                        correlation_id: event_id,
                        actor: human(OWNER).actor,
                        recorded_at: NOW_MICROS,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes,
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "StoredDelivery".into(),
                        scope_marker: "test".into(),
                        key: event_id,
                    },
                    request_digest: [7; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("stored delivery event");
    }
}

fn stored_ref(n: u128, slot: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(0xBAD1_0000 + n * 16 + slot),
        version: 1,
    }
}

/// A well-formed stored export numbered `export`, its texts in slots of `n`.
fn stored_export(topic: Uuid, export: u64, topic_version: u64, n: u128) -> HandoffExported {
    HandoffExported {
        export,
        topic_id: topic,
        exported_by: id(A),
        topic_version,
        schema_version: 1,
        bundle_sha256: "a".repeat(64),
        target: stored_ref(n, 1),
        purpose: stored_ref(n, 2),
        bundle: stored_ref(n, 3),
        items: vec![ExportedItem::Concept {
            concept: 1,
            meanings: vec![ExportedMeaning {
                meaning: 1,
                version: 1,
            }],
        }],
        inputs: Vec::new(),
    }
}

/// Runs the export `request` by `who` with its commit held, runs `other`
/// and releases it, returning the export's outcome.
async fn export_held_across<F, Fut>(
    f: &Fixture,
    who: u128,
    request: ExportHandoffRequest,
    other: F,
) -> Result<HandoffExportReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let racer = async move {
        hold.wait_held().await;
        other().await;
        hold.release();
    };
    let (outcome, ()) = tokio::join!(f.export(who, request), racer);
    outcome
}

// ── Export ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn an_export_records_exactly_the_previewed_bytes_in_one_atomic_batch() {
    let f = Fixture::new().await;
    let (bytes, sha) = f.previewed(A, everything()).await;
    assert_eq!(sha, sha_hex(bytes.as_bytes()));
    let version = f.version().await;
    let judged = f.snapshot().await;
    let before = f.mark();
    let empty = f.records(OWNER).await.unwrap();
    assert!(empty.records.is_empty());
    assert_eq!(empty.records_total, 0);

    let counting = Counting::new(&f.store);
    let request = f.export_request(everything(), &sha);
    let receipt = f
        .export_as(counting.as_ref(), &human(A), request.clone())
        .await
        .expect("export");
    assert_eq!(counting.snapshots(), 1, "one member snapshot per command");

    // The receipt: number 1, the previewed digest and exactly its bytes.
    assert_eq!(receipt.export, 1);
    assert_eq!(receipt.bundle_sha256, sha);
    assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
    assert_eq!(receipt.cursor, format!("memory:{}", f.store.event_count()));
    assert!(!has_uuid(&format!("{receipt:?}")));

    // One batch: one event, three texts, one receipt.
    let after = f.mark();
    assert_eq!(after.events, before.events + 1);
    assert_eq!(after.committed, before.committed + 1);
    assert_eq!(after.content_writes, before.content_writes + 3);
    assert_eq!(after.deliveries, 1);
    let batch = f.last_commit();
    assert_eq!(batch.events.len(), 1);
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(
        batch.topic_guard,
        Some(TopicSnapshotGuard::for_topic(
            f.topic,
            judged.access.authorization_position
        ))
    );
    let bodies: Vec<&str> = batch
        .content_writes
        .iter()
        .map(|write| write.body.as_str())
        .collect();
    assert_eq!(bodies, [TARGET, PURPOSE, bytes.as_str()]);

    // The envelope.
    let recorded = &batch.events[0];
    let stream = delivery_stream_id(f.topic);
    assert_eq!(recorded.header.stream_id, stream);
    assert_eq!(recorded.header.causation_id, request.command_id);
    assert_eq!(recorded.header.correlation_id, request.command_id);
    assert_eq!(recorded.header.actor, human(A).actor);
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    assert_eq!(recorded.header.schema_version, 1);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));

    // The event.
    let exported = match &recorded.event {
        DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported)) => exported.clone(),
        other => panic!("not an export: {other:?}"),
    };
    assert_eq!(exported.export, 1);
    assert_eq!(exported.topic_id, f.topic);
    assert_eq!(exported.exported_by, id(A));
    assert_eq!(exported.topic_version, version);
    assert_eq!(exported.schema_version, 1);
    assert_eq!(exported.bundle_sha256, sha);
    assert_eq!(
        [&exported.target, &exported.purpose, &exported.bundle],
        [
            &batch.content_writes[0].reference,
            &batch.content_writes[1].reference,
            &batch.content_writes[2].reference
        ]
    );
    let references: BTreeSet<Uuid> = [&exported.target, &exported.purpose, &exported.bundle]
        .iter()
        .map(|reference| {
            assert_eq!(reference.version, 1);
            reference.content_id
        })
        .collect();
    assert_eq!(references.len(), 3, "three distinct texts");
    assert_eq!(f.store.content(&exported.target).as_deref(), Some(TARGET));
    assert_eq!(f.store.content(&exported.purpose).as_deref(), Some(PURPOSE));
    assert_eq!(
        f.store.content(&exported.bundle).as_deref(),
        Some(bytes.as_str())
    );
    let (official_event_id, draft_event_id, draft_body) = f.official_and_draft();
    assert_eq!(
        exported.items,
        vec![
            ExportedItem::OfficialRecord {
                official_version: 1,
                official_event_id,
            },
            ExportedItem::ArtifactDraft {
                kind: GeneratedArtifactKind::Prd,
                version: 1,
                draft_event_id,
            },
            ExportedItem::Concept {
                concept: 1,
                meanings: vec![ExportedMeaning {
                    meaning: 1,
                    version: 1
                }],
            },
            ExportedItem::Concept {
                concept: 2,
                meanings: vec![ExportedMeaning {
                    meaning: 2,
                    version: 1
                }],
            },
            ExportedItem::Relation {
                relation: 1,
                version: 1
            },
        ]
    );
    // The inputs: ordered, each once, within the limit, every one a stored
    // event and a readable text; the draft and its official record among them.
    assert!(!exported.inputs.is_empty());
    assert!(exported.inputs.len() <= MAX_EXPORT_INPUTS);
    assert!(exported
        .inputs
        .windows(2)
        .all(|pair| pair[0].sort_key() < pair[1].sort_key()));
    let stored: BTreeSet<Uuid> = f
        .store
        .events()
        .iter()
        .map(|recorded| recorded.header.event_id)
        .collect();
    for input in &exported.inputs {
        assert!(stored.contains(&input.event_id), "{input:?}");
        if let Some(content) = &input.content {
            assert!(f.store.content(content).is_some(), "{input:?}");
        }
    }
    assert!(exported.inputs.contains(&ExportInput {
        event_id: draft_event_id,
        content: Some(draft_body),
    }));
    assert!(exported.inputs.contains(&ExportInput {
        event_id: official_event_id,
        content: None,
    }));

    // The receipt record, its key and its digest from the oracle.
    assert_eq!(
        batch.idempotency.key,
        f.key(A, "ExportHandoff", request.command_id)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        export_oracle(f.topic, TARGET, PURPOSE, &everything(), &sha, None)
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        format!(r#"{{"export":1,"bundle_sha256":"{sha}"}}"#).into_bytes()
    );
    // The declared streams: the topic, the delivery stream and every stream
    // the judgement read, each once.
    let declared: BTreeMap<Uuid, u64> = batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(declared.len(), batch.expected_versions.len());
    assert_eq!(declared.get(&f.topic), Some(&version));
    assert_eq!(declared.get(&stream), Some(&0));
    assert_eq!(declared.get(&official_stream_id(f.topic)), Some(&1));
    assert_eq!(
        declared.get(&generated_artifact_stream_id(f.topic)),
        Some(&1)
    );
    assert!(declared.contains_key(&concept_stream_id(f.topic)));
    assert!(declared.contains_key(&client_relay_stream_id(f.topic)));
    assert!(declared.contains_key(&f.material));

    // The topic did not move and nothing private or any id left.
    assert_eq!(f.version().await, version);
    assert!(!has_uuid(&bytes));
}

#[tokio::test]
async fn exports_are_numbered_in_order_and_a_racing_export_conflicts_without_a_duplicate() {
    let f = Fixture::new().await;
    let (_, first, _) = f.export_everything(A).await;
    let (_, second, _) = f.export_everything(B).await;
    assert_eq!((first.export, second.export), (1, 2));
    assert_eq!(first.bundle_sha256, second.bundle_sha256);
    let exports = f.exports();
    assert_eq!(
        exports
            .iter()
            .map(|(_, exported)| (exported.export, exported.exported_by))
            .collect::<Vec<_>>(),
        [(1, id(A)), (2, id(B))]
    );

    // Two exports judged on the same snapshot: the one that commits first
    // is export 1, the other conflicts and records nothing.
    let f = Fixture::new().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let held = f.export_request(everything(), &sha);
    let racing = f.export_request(everything(), &sha);
    let racing_id = racing.command_id;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let fixture = &f;
    let racer = async move {
        hold.wait_held().await;
        let outcome = fixture.export(B, racing).await;
        hold.release();
        outcome
    };
    let (held_outcome, racing_outcome) = tokio::join!(f.export(A, held.clone()), racer);
    assert_eq!(held_outcome, Err(WorkbenchError::Conflict));
    assert_eq!(racing_outcome.expect("racing export").export, 1);
    let exports = f.exports();
    assert_eq!(exports.len(), 1);
    assert_eq!(exports[0].1.exported_by, id(B));
    assert!(f.no_receipt(A, "ExportHandoff", held.command_id).await);
    assert!(!f.no_receipt(B, "ExportHandoff", racing_id).await);
    let attempted = f
        .recorder
        .attempted
        .lock()
        .iter()
        .find(|batch| batch.idempotency.key.key == held.command_id)
        .cloned()
        .expect("the held export offered its batch");
    assert_eq!(attempted.content_writes.len(), 3);
    for write in &attempted.content_writes {
        assert_eq!(f.store.content(&write.reference), None);
    }
}

#[tokio::test]
async fn raw_input_is_refused_before_any_read_and_records_nothing() {
    let f = Fixture::new().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let counting = Counting::new(&f.store);
    let before = f.mark();
    let request = || f.export_request(everything(), &sha);
    let with = |change: &dyn Fn(&mut ExportHandoffRequest)| {
        let mut request = request();
        change(&mut request);
        request
    };
    let many: Vec<_> = (1..=33).map(|n| yes(concept(n, &[(n, 1)]))).collect();
    let mut cases: Vec<(Principal, ExportHandoffRequest, WorkbenchError)> = vec![
        (
            Principal {
                actor: Actor {
                    kind: ActorKind::Agent,
                    id: id(A).to_string(),
                },
            },
            request(),
            invalid(NOT_HUMAN_EXPORT),
        ),
        (
            Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "not-a-uuid".into(),
                },
            },
            request(),
            WorkbenchError::NotFound,
        ),
        (
            human(A),
            with(&|r| r.target = "  ".into()),
            invalid(MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            }),
        ),
        (
            human(A),
            with(&|r| r.target = "agent\nsecond line".into()),
            invalid(MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            }),
        ),
        (
            human(A),
            with(&|r| r.target = "\u{85}agent".into()),
            invalid(MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            }),
        ),
        (
            human(A),
            with(&|r| r.target = "x".repeat(201)),
            invalid(MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffTarget,
                limit: 200,
            }),
        ),
        (
            human(A),
            with(&|r| r.purpose = "a\u{b}b".into()),
            invalid(MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffPurpose,
            }),
        ),
        (
            human(A),
            with(&|r| r.purpose = "x".repeat(2001)),
            invalid(MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffPurpose,
                limit: 2000,
            }),
        ),
        (
            human(A),
            with(&|r| r.items = Vec::new()),
            invalid(MessageCodeWire::Choose {
                field: RefusalFieldWire::HandoffItems,
            }),
        ),
        (
            human(A),
            with(&|r| r.items = many.clone()),
            invalid(MessageCodeWire::TooManyHandoffItems),
        ),
        (
            human(A),
            with(&|r| r.items = vec![yes(official(1)), yes(official(1))]),
            invalid(MessageCodeWire::DuplicateHandoffItem),
        ),
    ];
    // Every malformed digest, with valid items.
    for bad in [
        format!("{}F", &sha[..63]),
        sha.to_uppercase().replace(char::is_numeric, "A"),
        sha[..63].to_owned(),
        format!("{sha}0"),
        format!("{}g", &sha[..63]),
        String::new(),
        format!(" {}", &sha[..63]),
    ] {
        cases.push((
            human(A),
            with(&|r| r.bundle_sha256 = bad.clone()),
            invalid(PREVIEW_AGAIN),
        ));
    }
    // An unconfirmed item, alone and next to a bad digest (the digest first).
    cases.push((
        human(A),
        with(&|r| r.items[2].confirmed = false),
        invalid(CONFIRM_EVERY_ITEM),
    ));
    cases.push((
        human(A),
        with(&|r| {
            r.items = vec![no(official(1))];
            r.bundle_sha256 = "short".into();
        }),
        invalid(PREVIEW_AGAIN),
    ));
    for (principal, request, expected) in cases {
        let command_id = request.command_id;
        let error = f
            .export_as(counting.as_ref(), &principal, request)
            .await
            .unwrap_err();
        assert_eq!(error, expected);
        assert!(!has_uuid(&format!("{error:?}")));
        assert!(f.no_receipt(A, "ExportHandoff", command_id).await);
    }
    assert_eq!(
        counting.snapshots(),
        0,
        "no read before the raw checks pass"
    );
    assert_eq!(f.mark(), before);
    assert!(f.recorder.attempted.lock().is_empty());
}

#[tokio::test]
async fn a_change_after_the_preview_refuses_the_export_and_records_nothing() {
    #[derive(Debug, Clone, Copy)]
    enum Change {
        MeaningCorrected,
        DraftNeedsReview,
        SourceWithdrawn,
        RelationRetracted,
        Reofficialized,
        TopicAdvanced,
        WrongDigest,
    }
    for (change, expected) in [
        (Change::MeaningCorrected, NOT_ALL_INCLUDED),
        (Change::DraftNeedsReview, NOT_ALL_INCLUDED),
        (Change::SourceWithdrawn, NOT_ALL_INCLUDED),
        (Change::RelationRetracted, NOT_ALL_INCLUDED),
        (Change::Reofficialized, NOT_ALL_INCLUDED),
        (Change::TopicAdvanced, BUNDLE_CHANGED),
        (Change::WrongDigest, BUNDLE_CHANGED),
    ] {
        let f = Fixture::new().await;
        let (_, mut sha) = f.previewed(A, everything()).await;
        match change {
            Change::MeaningCorrected => {
                f.correct(B, (2, 2, 1), "A person or company that pays")
                    .await;
            }
            Change::DraftNeedsReview => f.raise_objection_on_q().await,
            Change::SourceWithdrawn => f.withdraw_material(f.material).await,
            Change::RelationRetracted => f.retract_relation(1, 1).await,
            Change::Reofficialized => f.reofficialize().await,
            Change::TopicAdvanced => f.member(LATE, MembershipAction::Admit).await,
            Change::WrongDigest => sha = other_sha(),
        }
        let before = f.mark();
        // The same refusal for every member, the exporter or not.
        for who in MEMBERS {
            let request = f.export_request(everything(), &sha);
            let command_id = request.command_id;
            let error = f.export(who, request).await.unwrap_err();
            assert_eq!(error, invalid(expected), "{change:?} by {who}");
            assert!(f.no_receipt(who, "ExportHandoff", command_id).await);
        }
        assert_eq!(f.mark(), before, "{change:?}: nothing recorded");
        assert!(f.recorder.attempted.lock().is_empty(), "{change:?}");
        assert!(f.exports().is_empty());
    }
}

#[tokio::test]
async fn a_privately_sourced_item_is_refused_alike_for_everyone_and_never_leaves() {
    let f = Fixture::new().await;
    let private = f.register(A, PRIVATE_TITLE, "Only me").await;
    let (snapshot, handle) = f.candidate(A, PRIVATE_TITLE).await;
    let (_, public) = f.candidate(A, MATERIAL_TITLE).await;
    // Concept 3 cites A's Only-me notes; relation 2 cites them too.
    f.create(
        A,
        "Tenant",
        "An organisation",
        vec![cites(handle), cites(public)],
        snapshot,
    )
    .await;
    let (snapshot, handle) = f.candidate(A, PRIVATE_TITLE).await;
    record_relation(
        &f.ports(),
        &human(A),
        RecordRelationRequest {
            topic_id: f.topic,
            command_id: f.command(),
            from: end(2, 2, 1),
            to: end(1, 1, 1),
            relation_type: RelationTypeWire::RelatedTo,
            condition: String::new(),
            candidate_snapshot: snapshot,
            sources: vec![cites(handle)],
        },
    )
    .await
    .expect("relation 2 recorded");
    let before = f.mark();
    let refused = [
        vec![yes(concept(3, &[(3, 3)]))],
        vec![yes(concept(1, &[(1, 1)])), yes(concept(3, &[(3, 3)]))],
        vec![
            yes(concept(1, &[(1, 1)])),
            yes(concept(2, &[(2, 1)])),
            yes(relation(2, 1)),
        ],
        // A concept the topic does not hold reads the same.
        vec![yes(concept(9, &[(9, 9)]))],
    ];
    for items in &refused {
        let mut errors = Vec::new();
        for who in MEMBERS {
            let request = f.export_request(items.clone(), &other_sha());
            errors.push(f.export(who, request).await.unwrap_err());
        }
        for error in &errors {
            assert_eq!(*error, invalid(NOT_ALL_INCLUDED), "{items:?}");
            let text = format!("{error:?}");
            assert!(!text.contains(PRIVATE_TITLE) && !has_uuid(&text));
        }
    }
    assert_eq!(f.mark(), before);

    // What every member can see exports, and none of the private material
    // reaches the bytes, the texts, the event or the records.
    let (_, receipt, bytes) = f.export_everything(A).await;
    assert_eq!(receipt.export, 1);
    let batch = f.last_commit();
    let (_, exported) = f.exports().pop().unwrap();
    let private_event = f
        .store
        .events()
        .into_iter()
        .find(|recorded| {
            matches!(&recorded.event, DomainEvent::MaterialRegistered(event)
                if event.material_id == private)
        })
        .expect("private material");
    let DomainEvent::MaterialRegistered(registered) = &private_event.event else {
        unreachable!()
    };
    for input in &exported.inputs {
        assert_ne!(input.event_id, private_event.header.event_id);
        assert_ne!(input.content.as_ref(), Some(&registered.title));
        assert_ne!(input.content.as_ref(), Some(&registered.body));
    }
    for text in batch
        .content_writes
        .iter()
        .map(|write| write.body.clone())
        .chain([bytes.clone(), json(&f.records(B).await.unwrap())])
    {
        for secret in [PRIVATE_TITLE, "Tenant", "An organisation"] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
    assert!(!exported.items.iter().any(|item| matches!(
        item,
        ExportedItem::Concept { concept: 3, .. }
    ) || matches!(
        item,
        ExportedItem::Relation { relation: 2, .. }
    )));

    // A claim on private evidence closes the official record and the draft
    // built on it for everyone; concepts stay exportable.
    let f = Fixture::new().await;
    let private = f.register(B, PRIVATE_TITLE, "Only me").await;
    f.record_claim(
        B,
        "Backed by private notes",
        "Conditional assumption",
        Some("Needs a check"),
        vec![MaterialCitationWire {
            material_id: private,
            version: 1,
        }],
    )
    .await;
    let before = f.mark();
    for items in [
        vec![yes(official(1))],
        vec![yes(prd(1))],
        vec![yes(official(1)), yes(prd(1))],
    ] {
        for who in MEMBERS {
            let request = f.export_request(items.clone(), &other_sha());
            assert_eq!(
                f.export(who, request).await.unwrap_err(),
                invalid(NOT_ALL_INCLUDED),
                "{items:?} by {who}"
            );
        }
    }
    assert_eq!(f.mark(), before);
    let (bytes, sha) = f.previewed(B, vec![yes(concept(1, &[(1, 1)]))]).await;
    let receipt = f
        .export(B, f.export_request(vec![yes(concept(1, &[(1, 1)]))], &sha))
        .await
        .expect("concept export");
    assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
    for secret in [PRIVATE_TITLE, "Backed by private notes", "Needs a check"] {
        assert!(!bytes.contains(secret));
    }
}

#[tokio::test]
async fn a_write_between_the_judgement_and_the_commit_conflicts_and_records_nothing() {
    #[derive(Debug, Clone, Copy)]
    enum Race {
        Withdrawal,
        NewMaterial,
        MemberAdmitted,
        MemberRemoved,
        MeaningCorrected,
    }
    for race in [
        Race::Withdrawal,
        Race::NewMaterial,
        Race::MemberAdmitted,
        Race::MemberRemoved,
        Race::MeaningCorrected,
    ] {
        let f = Fixture::new().await;
        let (_, sha) = f.previewed(A, everything()).await;
        let request = f.export_request(everything(), &sha);
        let command_id = request.command_id;
        let outcome = export_held_across(&f, A, request, || async {
            match race {
                Race::Withdrawal => f.withdraw_material(f.material).await,
                Race::NewMaterial => {
                    f.register(C, "Late notes", "Topic members").await;
                }
                Race::MemberAdmitted => f.member(LATE, MembershipAction::Admit).await,
                Race::MemberRemoved => f.member(C, MembershipAction::Remove).await,
                Race::MeaningCorrected => {
                    f.correct(B, (2, 2, 1), "A person or company that pays")
                        .await;
                }
            }
        })
        .await;
        assert_eq!(outcome, Err(WorkbenchError::Conflict), "{race:?}");
        assert_eq!(
            WorkbenchError::Conflict.to_string(),
            ideapot_wire::refusal_token(MessageCodeWire::ContextChanged)
        );
        assert!(f.exports().is_empty(), "{race:?}");
        assert!(f.recorder.committed.lock().is_empty(), "{race:?}");
        let attempted = f.last_attempt();
        assert_eq!(attempted.content_writes.len(), 3);
        for write in &attempted.content_writes {
            assert_eq!(f.store.content(&write.reference), None, "{race:?}");
        }
        assert!(
            f.no_receipt(A, "ExportHandoff", command_id).await,
            "{race:?}"
        );
    }
}

#[tokio::test]
async fn a_commit_fault_at_any_stage_records_nothing_and_the_same_request_then_exports() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let (bytes, sha) = f.previewed(A, everything()).await;
        let request = f.export_request(everything(), &sha);
        let before = f.mark();
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.export(A, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.mark(), before, "{stage:?}");
        for write in &f.last_attempt().content_writes {
            assert_eq!(f.store.content(&write.reference), None, "{stage:?}");
        }
        assert!(f.no_receipt(A, "ExportHandoff", request.command_id).await);
        // The outcome was unknown to the member; the retry records it once.
        let receipt = f.export(A, request.clone()).await.expect("retry");
        assert_eq!(receipt.export, 1);
        assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
        assert_eq!(f.exports().len(), 1, "{stage:?}");
    }
}

#[tokio::test]
async fn a_retry_returns_the_recorded_export_with_bytes_only_while_they_still_build() {
    let f = Fixture::new().await;
    let (request, receipt, bytes) = f.export_everything(A).await;
    let recorded = f.mark();
    let attempts = f.recorder.attempted.lock().len();

    // The response was lost: the same request returns the same receipt and
    // the same bytes, from one snapshot, with nothing new.
    let counting = Counting::new(&f.store);
    let again = f
        .export_as(counting.as_ref(), &human(A), request.clone())
        .await
        .expect("replay");
    assert_eq!(again, receipt);
    assert_eq!(again.bundle_json.as_deref(), Some(bytes.as_str()));
    assert_eq!(counting.snapshots(), 1);
    // Untrimmed text is the same request.
    let mut padded = request.clone();
    padded.target = format!("  {TARGET}  ");
    assert_eq!(f.export(A, padded).await.unwrap(), receipt);
    assert_eq!(f.mark(), recorded);
    assert_eq!(f.recorder.attempted.lock().len(), attempts);

    // After a source changed the number and digest come back, the bytes not.
    f.withdraw_material(f.material).await;
    let changed = f.export(A, request.clone()).await.expect("replay");
    assert_eq!(
        changed,
        HandoffExportReceipt {
            bundle_json: None,
            ..receipt.clone()
        }
    );
    assert_eq!(f.exports().len(), 1);
    assert_eq!(f.recorder.attempted.lock().len(), attempts);
    // A fresh request now is refused.
    assert_eq!(
        f.export(A, f.export_request(everything(), &receipt.bundle_sha256))
            .await
            .unwrap_err(),
        invalid(NOT_ALL_INCLUDED)
    );

    // A removed member's retry and fresh call are the same `not found` as a
    // non-member's and a missing topic's.
    f.member(A, MembershipAction::Remove).await;
    let mut missing = f.export_request(everything(), &receipt.bundle_sha256);
    missing.topic_id = Uuid::from_u128(0xDEAD);
    for (who, request) in [
        (A, request.clone()),
        (A, f.export_request(everything(), &receipt.bundle_sha256)),
        (
            OUTSIDER,
            f.export_request(everything(), &receipt.bundle_sha256),
        ),
        (B, missing),
    ] {
        assert_eq!(f.export(who, request).await, Err(WorkbenchError::NotFound));
    }
    assert_eq!(f.exports().len(), 1);
}

#[tokio::test]
async fn the_same_command_id_with_another_request_conflicts() {
    let f = Fixture::new().await;
    let (request, receipt, _) = f.export_everything(A).await;
    let recorded = f.mark();
    let variants: Vec<(&str, ExportHandoffRequest)> = vec![
        ("target", {
            let mut r = request.clone();
            r.target = "Another agent".into();
            r
        }),
        ("purpose", {
            let mut r = request.clone();
            r.purpose = "Another purpose".into();
            r
        }),
        ("fewer items", {
            let mut r = request.clone();
            r.items.pop();
            r
        }),
        ("item order", {
            let mut r = request.clone();
            r.items.reverse();
            r
        }),
        ("meaning version", {
            let mut r = request.clone();
            r.items[2] = yes(concept(1, &[(1, 2)]));
            r
        }),
        ("digest", {
            let mut r = request.clone();
            r.bundle_sha256 = other_sha();
            r
        }),
    ];
    for (what, variant) in variants {
        assert_eq!(
            f.export(A, variant).await,
            Err(WorkbenchError::Conflict),
            "{what}"
        );
    }
    // An unconfirmed item is refused before the key is looked up.
    let mut unconfirmed = request.clone();
    unconfirmed.items[0].confirmed = false;
    assert_eq!(
        f.export(A, unconfirmed).await,
        Err(invalid(CONFIRM_EVERY_ITEM))
    );
    // The topic is part of the key's scope: the same command id on a topic
    // the member does not hold is that topic's `not found`.
    let mut elsewhere = request.clone();
    elsewhere.topic_id = Uuid::from_u128(0xDEAD);
    assert_eq!(f.export(A, elsewhere).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.mark(), recorded);
    // The command id is scoped to its member: B's identical request is B's
    // own export.
    let theirs = f.export(B, request.clone()).await.expect("B's export");
    assert_eq!(theirs.export, 2);
    assert_eq!(theirs.bundle_sha256, receipt.bundle_sha256);
    // The command id is not part of the digest: A's identical request under
    // a new command id is a new export with the same request digest.
    let mut fresh = request.clone();
    fresh.command_id = f.command();
    assert_eq!(f.export(A, fresh).await.unwrap().export, 3);
    let digest = export_oracle(
        f.topic,
        TARGET,
        PURPOSE,
        &everything(),
        &receipt.bundle_sha256,
        None,
    );
    assert_eq!(f.last_commit().idempotency.request_digest, digest);
    assert_eq!(
        f.recorder.committed.lock()[0].idempotency.request_digest,
        digest
    );
    // And A's original still replays.
    assert_eq!(f.export(A, request).await.unwrap(), receipt);
}

// ── Delivery statement ─────────────────────────────────────────────────

#[tokio::test]
async fn a_delivery_statement_records_one_fact_that_converges_on_retry() {
    let f = Fixture::new().await;
    let (_, exported_receipt, _) = f.export_everything(A).await;
    let (export_event, exported) = f.exports().pop().unwrap();
    let version = f.version().await;
    let counting = Counting::new(&f.store);
    let request = f.confirm_request(1, TODAY);
    let receipt = f
        .confirm_as(counting.as_ref(), &human(B), request.clone())
        .await
        .expect("delivery");
    assert_eq!(counting.snapshots(), 1);
    assert_eq!(receipt.delivery, 1);
    assert_eq!(receipt.cursor, format!("memory:{}", f.store.event_count()));
    assert_ne!(receipt.cursor, exported_receipt.cursor);

    let batch = f.last_commit();
    assert_eq!(batch.events.len(), 1);
    assert!(batch.content_writes.is_empty());
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.topic_guard, None, "no topic-wide guard");
    let declared: BTreeMap<Uuid, u64> = batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(
        declared,
        BTreeMap::from([(f.topic, version), (delivery_stream_id(f.topic), 1)])
    );
    assert_eq!(batch.expected_versions.len(), 2);
    let recorded = &batch.events[0];
    assert_eq!(recorded.header.stream_id, delivery_stream_id(f.topic));
    assert_eq!(recorded.header.causation_id, request.command_id);
    assert_eq!(recorded.header.correlation_id, request.command_id);
    assert_eq!(recorded.header.actor, human(B).actor);
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(
        recorded.event,
        DomainEvent::Delivery(DeliveryEvent::HandoffDeliveryConfirmed(
            HandoffDeliveryConfirmed {
                delivery: 1,
                export: 1,
                export_event_id: export_event.header.event_id,
                topic_id: f.topic,
                bundle_sha256: exported.bundle_sha256.clone(),
                confirmed_by: id(B),
                delivered_on_micros: TODAY,
                topic_version: version,
            }
        ))
    );
    assert_eq!(
        batch.idempotency.key,
        f.key(B, "ConfirmHandoffDelivery", request.command_id)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        delivery_oracle(f.topic, 1, TODAY, true)
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"delivery":1}"#.to_vec()
    );
    assert_eq!(f.version().await, version, "the topic did not move");

    // The response was lost: the same request is the same fact.
    let recorded = f.mark();
    assert_eq!(f.confirm(B, request.clone()).await.unwrap(), receipt);
    assert_eq!(f.mark(), recorded);
    // A second statement under another command id is refused.
    for who in [B, C] {
        assert_eq!(
            f.confirm(who, f.confirm_request(1, TODAY)).await,
            Err(invalid(ALREADY_DELIVERED))
        );
    }
    // The same command id with another day or export conflicts.
    for (export, day) in [(1, TODAY - DAY), (2, TODAY)] {
        let mut other = request.clone();
        other.export = export;
        other.delivered_on_micros = day;
        assert_eq!(f.confirm(B, other).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.mark(), recorded);
    assert_eq!(f.confirmations().len(), 1);
    let read = f.records(OWNER).await.unwrap();
    let delivery = read.records[0].delivery.as_ref().expect("delivered");
    assert_eq!(
        (
            delivery.delivery,
            delivery.confirmed_by.as_str(),
            delivery.delivered_on_micros
        ),
        (1, handle_of(B), TODAY)
    );
}

#[tokio::test]
async fn delivery_dates_and_export_numbers_are_checked_with_fixed_sentences() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    let counting = Counting::new(&f.store);
    let recorded = f.mark();
    // Raw checks, before any read.
    let with = |export: u64, day: i64, acknowledged: bool| {
        let mut request = f.confirm_request(export, day);
        request.acknowledged = acknowledged;
        request
    };
    for (principal, request, expected) in [
        (human(A), with(0, TODAY, true), invalid(EXPORT_CHANGED)),
        (
            human(A),
            with(1, TODAY + 1, true),
            invalid(ENTER_DELIVERY_DATE),
        ),
        (
            human(A),
            with(1, TODAY - 1, true),
            invalid(ENTER_DELIVERY_DATE),
        ),
        (human(A), with(1, 0, true), invalid(ENTER_DELIVERY_DATE)),
        (human(A), with(1, -DAY, true), invalid(ENTER_DELIVERY_DATE)),
        (human(A), with(1, TODAY, false), invalid(CONFIRM_FILE)),
        (
            Principal {
                actor: Actor {
                    kind: ActorKind::System,
                    id: id(A).to_string(),
                },
            },
            with(1, TODAY, true),
            invalid(NOT_HUMAN_DELIVERY),
        ),
        (
            Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "someone".into(),
                },
            },
            with(1, TODAY, true),
            WorkbenchError::NotFound,
        ),
    ] {
        assert_eq!(
            f.confirm_as(counting.as_ref(), &principal, request).await,
            Err(expected)
        );
    }
    assert_eq!(counting.snapshots(), 0);
    // Judged on the snapshot.
    for (who, export, day, expected) in [
        (A, 2, TODAY, invalid(EXPORT_CHANGED)),
        (A, 99, TODAY, invalid(EXPORT_CHANGED)),
        (A, 1, TODAY + 2 * DAY, invalid(DELIVERED_IN_FUTURE)),
        (A, 1, TODAY - DAY, invalid(DELIVERED_BEFORE_EXPORT)),
        (OUTSIDER, 1, TODAY, WorkbenchError::NotFound),
    ] {
        let request = f.confirm_request(export, day);
        let command_id = request.command_id;
        assert_eq!(f.confirm(who, request).await, Err(expected));
        assert!(
            f.no_receipt(who, "ConfirmHandoffDelivery", command_id)
                .await
        );
    }
    let mut missing = f.confirm_request(1, TODAY);
    missing.topic_id = Uuid::from_u128(0xDEAD);
    assert_eq!(f.confirm(A, missing).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.mark(), recorded);
    // Tomorrow is within the leeway of today.
    let receipt = f
        .confirm(A, f.confirm_request(1, TODAY + DAY))
        .await
        .expect("tomorrow within the leeway");
    assert_eq!(receipt.delivery, 1);
    assert_eq!(f.confirmations()[0].1.delivered_on_micros, TODAY + DAY);
}

#[tokio::test]
async fn a_removed_member_cannot_replay_a_delivery_and_the_record_stays() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    let request = f.confirm_request(1, TODAY);
    let receipt = f.confirm(A, request.clone()).await.expect("delivery");
    f.member(A, MembershipAction::Remove).await;
    let recorded = f.mark();
    assert_eq!(f.confirm(A, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.confirm(A, f.confirm_request(1, TODAY)).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.mark(), recorded);
    assert_eq!(f.confirmations().len(), 1);
    assert_eq!(receipt.delivery, 1);
    let read = f.records(OWNER).await.unwrap();
    assert_eq!(read.records_total, 1);
    // A person no longer in the topic is a former member, whatever handle
    // the store still holds for them.
    assert_eq!(read.records[0].exported_by, "a former member");
    let delivery = read.records[0].delivery.as_ref().expect("delivered");
    assert_eq!(
        (delivery.delivery, delivery.confirmed_by.as_str()),
        (1, "a former member")
    );
    assert!(!json(&read).contains(handle_of(A)));
    assert_eq!(f.records(A).await, Err(WorkbenchError::NotFound));
}

#[tokio::test]
async fn a_delivery_after_a_later_withdrawal_is_still_recorded_without_judging_again() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    f.withdraw_material(f.material).await;
    f.raise_objection_on_q().await;
    // The export itself would now be refused; its delivery is not.
    let receipt = f
        .confirm(C, f.confirm_request(1, TODAY))
        .await
        .expect("delivery after withdrawal");
    assert_eq!(receipt.delivery, 1);
    let (_, confirmed) = f.confirmations().pop().unwrap();
    assert_eq!(confirmed.confirmed_by, id(C));
    let read = f.records(B).await.unwrap();
    assert_eq!(
        read.records[0]
            .delivery
            .as_ref()
            .map(|d| d.confirmed_by.as_str()),
        Some(handle_of(C))
    );
}

// ── Records ────────────────────────────────────────────────────────────

#[tokio::test]
async fn every_member_reads_the_same_records_newest_first_with_handles_only() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    let (_, concept_sha) = f.previewed(B, vec![yes(concept(1, &[(1, 1)]))]).await;
    let receipt = f
        .export(
            B,
            f.export_request(vec![yes(concept(1, &[(1, 1)]))], &concept_sha),
        )
        .await
        .unwrap();
    assert_eq!(receipt.export, 2);
    f.confirm(A, f.confirm_request(2, TODAY)).await.unwrap();
    for _ in 3..=21 {
        f.export_everything(C).await;
    }
    let version = f.version().await;
    let (_, everything_sha) = f.previewed(A, everything()).await;

    let counting = Counting::new(&f.store);
    let service = HandoffService::new(
        counting.clone(),
        counting.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let (mut read, _) = service
        .candidates_reflected(id(OWNER), f.topic)
        .await
        .unwrap();
    read.read_at_micros = 0;
    assert_eq!(
        counting.snapshots(),
        1,
        "the records share the one snapshot"
    );
    assert_eq!(counting.access.load(Ordering::SeqCst), 1);
    for viewer in [A, B, C] {
        assert_eq!(f.records(viewer).await.unwrap(), read, "viewer {viewer}");
    }
    assert_eq!(read.items.len(), 5, "the candidates are unchanged");
    assert_eq!(read.records_total, 21);
    assert_eq!(read.records.len(), 20);
    assert_eq!(
        read.records
            .iter()
            .map(|record| record.export)
            .collect::<Vec<_>>(),
        (2..=21).rev().collect::<Vec<u64>>()
    );
    let newest = &read.records[0];
    assert_eq!(newest.exported_by, handle_of(C));
    assert_eq!(newest.context_version, version);
    assert_eq!(newest.item_count, 5);
    assert_eq!(newest.exported_at_micros, NOW_MICROS);
    assert_eq!(
        (newest.target.as_str(), newest.purpose.as_str()),
        (TARGET, PURPOSE)
    );
    assert_eq!(
        newest.items,
        [
            "Official record v1",
            "PRD draft v1",
            "Concept 1 (1 meanings)",
            "Concept 2 (1 meanings)",
            "Relation 1 v1"
        ]
    );
    assert_eq!(newest.bundle_sha256, everything_sha);
    assert_eq!(newest.delivery, None);
    let oldest = &read.records[19];
    assert_eq!(oldest.export, 2);
    assert_eq!(oldest.exported_by, handle_of(B));
    assert_eq!(oldest.item_count, 1);
    assert_eq!(oldest.items, ["Concept 1 (1 meanings)"]);
    assert_eq!(oldest.bundle_sha256, concept_sha);
    let delivered = oldest.delivery.as_ref().expect("export 2 delivered");
    assert_eq!(
        (
            delivered.delivery,
            delivered.confirmed_by.as_str(),
            delivered.delivered_on_micros
        ),
        (1, handle_of(A), TODAY)
    );
    // Handles only: no member, event or content id, no bundle text.
    let text = json(&read);
    assert!(!has_uuid(&text));
    for member in MEMBERS {
        assert!(!text.contains(&id(member).to_string()));
    }
    assert!(!text.contains(WORDING) && !text.contains("A billing entity"));
    // A current member the snapshot holds no handle for reads as a member;
    // once removed, as a former member.
    f.member(LATE, MembershipAction::Admit).await;
    let (_, sha) = f.previewed(LATE, everything()).await;
    f.export(LATE, f.export_request(everything(), &sha))
        .await
        .unwrap();
    let read = f.records(A).await.unwrap();
    assert_eq!(read.records_total, 22);
    assert_eq!(read.records[0].exported_by, "a member");
    f.member(LATE, MembershipAction::Remove).await;
    let read = f.records(A).await.unwrap();
    assert_eq!(read.records[0].exported_by, "a former member");
    assert_eq!(read.records[1].exported_by, handle_of(C));
}

#[tokio::test]
async fn a_malformed_delivery_stream_is_unavailable_never_skipped() {
    let stream_of = |f: &Fixture| delivery_stream_id(f.topic);
    // The control: a well-formed stored export reads as a record.
    let f = Fixture::new().await;
    let version = f.version().await;
    f.store_delivery(
        stream_of(&f),
        0,
        DeliveryEvent::HandoffExported(stored_export(f.topic, 1, version, 1)),
        1,
    )
    .await;
    let read = f.records(A).await.unwrap();
    assert_eq!(read.records_total, 1);
    assert_eq!(read.records[0].target, "Stored target");

    #[derive(Debug, Clone, Copy)]
    enum Corrupt {
        NumberSkipped,
        DeliveryBeforeExport,
        OtherStream,
        NumberRepeated,
        NoTopicVersion,
        TooManyMeanings,
    }
    for corrupt in [
        Corrupt::NumberSkipped,
        Corrupt::DeliveryBeforeExport,
        Corrupt::OtherStream,
        Corrupt::NumberRepeated,
        Corrupt::NoTopicVersion,
        Corrupt::TooManyMeanings,
    ] {
        let f = Fixture::new().await;
        let version = f.version().await;
        let stream = stream_of(&f);
        match corrupt {
            Corrupt::NumberSkipped => {
                f.store_delivery(
                    stream,
                    0,
                    DeliveryEvent::HandoffExported(stored_export(f.topic, 2, version, 2)),
                    2,
                )
                .await;
            }
            Corrupt::DeliveryBeforeExport => {
                f.store_delivery(
                    stream,
                    0,
                    DeliveryEvent::HandoffDeliveryConfirmed(HandoffDeliveryConfirmed {
                        delivery: 1,
                        export: 1,
                        export_event_id: Uuid::from_u128(0xBAD),
                        topic_id: f.topic,
                        bundle_sha256: "a".repeat(64),
                        confirmed_by: id(A),
                        delivered_on_micros: TODAY,
                        topic_version: version,
                    }),
                    3,
                )
                .await;
            }
            Corrupt::OtherStream => {
                f.store_delivery(
                    Uuid::from_u128(0x000B_AD57),
                    0,
                    DeliveryEvent::HandoffExported(stored_export(f.topic, 1, version, 4)),
                    4,
                )
                .await;
            }
            Corrupt::NumberRepeated => {
                f.export_everything(A).await;
                f.store_delivery(
                    stream,
                    1,
                    DeliveryEvent::HandoffExported(stored_export(f.topic, 1, version, 5)),
                    5,
                )
                .await;
            }
            Corrupt::NoTopicVersion => {
                f.store_delivery(
                    stream,
                    0,
                    DeliveryEvent::HandoffExported(stored_export(f.topic, 1, 0, 6)),
                    6,
                )
                .await;
            }
            Corrupt::TooManyMeanings => {
                let mut wide = stored_export(f.topic, 1, version, 8);
                wide.items = vec![ExportedItem::Concept {
                    concept: 1,
                    meanings: (1..=65)
                        .map(|meaning| ExportedMeaning {
                            meaning,
                            version: 1,
                        })
                        .collect(),
                }];
                f.store_delivery(stream, 0, DeliveryEvent::HandoffExported(wide), 8)
                    .await;
            }
        }
        let before = f.mark();
        for viewer in [OWNER, A] {
            assert_eq!(
                f.records(viewer).await,
                Err(WorkbenchError::Unavailable),
                "{corrupt:?}"
            );
        }
        assert_eq!(
            f.export(B, f.export_request(everything(), &other_sha()))
                .await,
            Err(WorkbenchError::Unavailable),
            "{corrupt:?}"
        );
        assert_eq!(
            f.confirm(B, f.confirm_request(1, TODAY)).await,
            Err(WorkbenchError::Unavailable),
            "{corrupt:?}"
        );
        assert_eq!(f.mark(), before, "{corrupt:?}");
    }
}

#[tokio::test]
async fn an_export_and_its_delivery_are_no_cause_for_impact_or_draft_review() {
    let f = Fixture::new().await;
    let artifacts = || async {
        ArtifactService::new(
            f.store.clone(),
            f.store.clone(),
            f.store.clone(),
            f.clock.clone(),
        )
        .read_reflected(id(A), f.topic)
        .await
        .map(|(mut read, _)| {
            read.read_at_micros = 0;
            read
        })
        .unwrap()
    };
    let impact = || async {
        ImpactReviewService::new(
            f.store.clone(),
            f.store.clone(),
            f.store.clone(),
            f.clock.clone(),
        )
        .read_reflected(id(A), f.topic)
        .await
        .map(|(mut read, _)| {
            read.read_at_micros = 0;
            read
        })
        .unwrap()
    };
    let f = &f;
    let attention = |who: u128| async move {
        AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    store: f.store.clone(),
                    topic: f.topic,
                }),
                access: f.store.clone(),
                workbench: f.store.clone(),
                sessions: Some(f.store.clone() as Arc<dyn AiSessionReadPort>),
                content: f.store.clone(),
                ledger: f.store.as_ref(),
                clock: f.clock.clone(),
            },
        }
        .read_reflected(&human(who), None)
        .await
        .expect("attention")
        .0
    };
    let candidates = || async { f.records(A).await.unwrap().items };
    let (artifacts_before, impact_before, candidates_before) =
        (artifacts().await, impact().await, candidates().await);
    let mut attention_before = Vec::new();
    for who in MEMBERS {
        attention_before.push(attention(who).await);
    }
    let version = f.version().await;
    f.export_everything(A).await;
    f.confirm(B, f.confirm_request(1, TODAY)).await.unwrap();
    assert_eq!(artifacts().await, artifacts_before);
    assert_eq!(impact().await, impact_before);
    assert_eq!(candidates().await, candidates_before);
    assert!(candidates_before.iter().all(|item| item.note.is_none()));
    for (who, before) in MEMBERS.into_iter().zip(attention_before) {
        assert_eq!(attention(who).await, before, "attention of {who}");
    }
    assert_eq!(f.version().await, version);
}

/// The topic list of the one fixture topic, for the attention read.
struct Topics {
    store: Arc<MemoryCommitPort>,
    topic: Uuid,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _principal: Uuid) -> Result<TopicListSnapshot, PortError> {
        let mut listed = Vec::new();
        if let Some(snapshot) = self.store.topic_access_snapshot(self.topic).await? {
            listed.push((
                TopicListItem {
                    topic_id: self.topic,
                    title: "Pilot".into(),
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// A read port that commits one prepared batch right after the next
/// snapshot it serves: a write between the judgement and what follows it.
struct AfterSnapshot {
    store: Arc<MemoryCommitPort>,
    then: Mutex<Option<CommitBatch>>,
}

#[async_trait]
impl WorkbenchReadPort for AfterSnapshot {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = self.store.workbench_snapshot(topic_id).await;
        let then = self.then.lock().take();
        if let Some(batch) = then {
            self.store
                .commit(batch)
                .await
                .expect("the write after the snapshot");
        }
        snapshot
    }
}

/// A light access port that reports the viewer removed, or fails.
struct Recheck {
    store: Arc<MemoryCommitPort>,
    removed: Option<Uuid>,
    fail: bool,
}

#[async_trait]
impl AccessReadPort for Recheck {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        if self.fail {
            return Err(PortError::Unavailable("injected".into()));
        }
        let mut snapshot = self.store.topic_access_snapshot(topic_id).await?;
        if let (Some(snapshot), Some(who)) = (snapshot.as_mut(), self.removed) {
            snapshot.facts.members.remove(&who);
        }
        Ok(snapshot)
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

impl Fixture {
    /// A batch admitting `member` to the topic at its current version.
    async fn admission(&self, member: u128) -> CommitBatch {
        let event = DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
            schema_version: 1,
            topic_id: self.topic,
            member_id: id(member),
        });
        let event_id = Uuid::from_u128(0xAD00_0000 + member);
        CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: self.topic,
                version: self.version().await,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    causation_id: event_id,
                    correlation_id: event_id,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MICROS,
                    stream_id: self.topic,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "LateAdmission".into(),
                    scope_marker: "test".into(),
                    key: event_id,
                },
                request_digest: [9; 32],
                result_bytes: Vec::new(),
            },
        }
    }
}

#[tokio::test]
async fn a_retry_hands_back_bytes_only_after_a_final_access_recheck() {
    let f = Fixture::new().await;
    let (request, receipt, bytes) = f.export_everything(A).await;
    assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
    let without_bytes = HandoffExportReceipt {
        bundle_json: None,
        ..receipt.clone()
    };
    let recorded = f.mark();
    // Nothing changed since the export: the retry hands back the bytes.
    assert_eq!(f.export(A, request.clone()).await.unwrap(), receipt);

    // The member is removed by the time of the recheck: not found, no bytes.
    let removed = Recheck {
        store: f.store.clone(),
        removed: Some(id(A)),
        fail: false,
    };
    let error = f
        .export_over(f.store.as_ref(), &removed, A, request.clone())
        .await
        .unwrap_err();
    assert_eq!(error, WorkbenchError::NotFound);
    // A recheck that cannot be read withholds the bytes, never the receipt.
    let failing = Recheck {
        store: f.store.clone(),
        removed: None,
        fail: true,
    };
    assert_eq!(
        f.export_over(f.store.as_ref(), &failing, A, request.clone())
            .await
            .unwrap(),
        without_bytes
    );
    assert_eq!(f.mark(), recorded, "a retry records nothing");

    // A topic write between the retry's snapshot and its recheck: the bytes
    // the snapshot rebuilt no longer describe the topic, so only the receipt
    // comes back.
    let hooked = AfterSnapshot {
        store: f.store.clone(),
        then: Mutex::new(Some(f.admission(LATE).await)),
    };
    assert_eq!(
        f.export_over(&hooked, f.store.as_ref(), A, request.clone())
            .await
            .unwrap(),
        without_bytes
    );
    assert!(hooked.then.lock().is_none(), "the write landed");
    assert_eq!(f.mark().events, recorded.events + 1, "only the admission");
    // On the moved topic the bytes no longer rebuild at all.
    assert_eq!(f.export(A, request).await.unwrap(), without_bytes);
    assert_eq!(f.exports().len(), 1);
}

#[tokio::test]
async fn a_retry_whose_judgement_cannot_read_a_text_still_returns_its_receipt() {
    let f = Fixture::new().await;
    let (request, receipt, _) = f.export_everything(A).await;
    let (_, draft, body) = f.official_and_draft();
    let content = Unreadable {
        store: f.store.clone(),
        failing: body,
    };
    let ports = HandoffPorts {
        commit: f.recorder.as_ref(),
        reads: f.store.as_ref(),
        access: f.store.as_ref(),
        content: &content,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let replayed = export_handoff(&ports, &human(A), request.clone())
        .await
        .expect("the recorded receipt");
    assert_eq!(
        replayed,
        HandoffExportReceipt {
            bundle_json: None,
            ..receipt
        }
    );
    assert_ne!(draft, Uuid::nil());
    // A fresh export whose judgement cannot read a text fails as a failed
    // read, never as a refusal of the member's selection.
    let mut fresh = request;
    fresh.command_id = f.command();
    assert_eq!(
        export_handoff(&ports, &human(A), fresh).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(f.exports().len(), 1);
}

/// Reads through, except one reference whose read fails.
struct Unreadable {
    store: Arc<MemoryCommitPort>,
    failing: ContentRef,
}

#[async_trait]
impl ContentStorePort for Unreadable {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        if *reference == self.failing {
            return Err(PortError::Unavailable("injected".into()));
        }
        self.store.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<ideapot_application::MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store.claim_expired_reservations(now, limit).await
    }
    async fn finish_reclaim(&self, key: &ideapot_application::BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}

#[tokio::test]
async fn two_exports_by_one_member_on_one_snapshot_get_one_number() {
    let f = Fixture::new().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let held = f.export_request(everything(), &sha);
    let racing = f.export_request(everything(), &sha);
    assert_ne!(held.command_id, racing.command_id);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let fixture = &f;
    let racer = async move {
        hold.wait_held().await;
        let outcome = fixture.export(A, racing).await;
        hold.release();
        outcome
    };
    let (held_outcome, racing_outcome) = tokio::join!(f.export(A, held.clone()), racer);
    assert_eq!(held_outcome, Err(WorkbenchError::Conflict));
    assert_eq!(racing_outcome.expect("one export").export, 1);
    let exports = f.exports();
    assert_eq!(exports.len(), 1);
    assert_eq!(exports[0].1.exported_by, id(A));
    assert!(f.no_receipt(A, "ExportHandoff", held.command_id).await);
    // The member's retry of the refused request is a fresh export now.
    assert_eq!(f.export(A, held).await.unwrap().export, 2);
}

#[tokio::test]
async fn missing_record_texts_leave_only_the_records_unavailable() {
    let f = Fixture::new().await;
    let before = f.records(A).await.unwrap();
    assert!(!before.records_unavailable);
    assert!(!json(&before).contains("records_unavailable"));
    let version = f.version().await;
    // A stored export whose texts the store does not hold.
    f.store_delivery_without_texts(stored_export(f.topic, 1, version, 7), 7)
        .await;
    for viewer in MEMBERS {
        let read = f.records(viewer).await.expect("the candidates still load");
        assert!(read.records_unavailable, "viewer {viewer}");
        assert!(read.records.is_empty());
        assert_eq!(read.records_total, 1);
        assert_eq!(read.items, before.items, "the candidates are unchanged");
        assert!(json(&read).contains("\"records_unavailable\":true"));
    }
    // A failing content read fails the read, never reads as unavailable.
    let failing = Unreadable {
        store: f.store.clone(),
        failing: stored_ref(7, 1),
    };
    let service = HandoffService::new(
        f.store.clone(),
        f.store.clone(),
        Arc::new(failing),
        f.clock.clone(),
    );
    assert_eq!(
        service
            .candidates_reflected(id(A), f.topic)
            .await
            .map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

#[tokio::test]
async fn every_text_of_the_bundle_has_an_input_naming_the_event_that_wrote_it() {
    // The fixture's official record carries a dispute (U disputes P), so its
    // bundle holds both claims' texts.
    let f = Fixture::new().await;
    let private_free = f.register(A, "Shared notes", "Topic members").await;
    let (snapshot, handle) = f.candidate(A, "Shared notes").await;
    // Concept 3 cites a shared material, so its title is a bundle text.
    f.create(A, "Plan", "A subscription", vec![cites(handle)], snapshot)
        .await;
    let mut items = everything();
    items.push(yes(concept(3, &[(3, 1)])));
    let (bytes, sha) = f.previewed(A, items.clone()).await;
    f.export(A, f.export_request(items, &sha))
        .await
        .expect("export");
    let (_, exported) = f.exports().pop().unwrap();
    let events = f.store.events();
    let by_id: BTreeMap<Uuid, &RecordedDomainEvent> = events
        .iter()
        .map(|recorded| (recorded.header.event_id, recorded))
        .collect();
    // Every input with a text names an event that wrote that exact text.
    let mut texts = BTreeSet::new();
    for input in &exported.inputs {
        let event = by_id
            .get(&input.event_id)
            .unwrap_or_else(|| panic!("{input:?} names a stored event"));
        if let Some(content) = &input.content {
            assert!(
                format!("{:?}", event.event).contains(&format!("{content:?}")),
                "{input:?} is not written by {:?}",
                event.event
            );
            texts.insert(f.store.content(content).expect("a stored text"));
        }
    }
    // The shared material's title is attributed to its registration.
    let registered = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(event) if event.material_id == private_free => {
                Some((recorded.header.event_id, event.title.clone()))
            }
            _ => None,
        })
        .expect("registration");
    assert!(exported.inputs.contains(&ExportInput {
        event_id: registered.0,
        content: Some(registered.1),
    }));
    // Every text the bundle carries from the topic has a covering input.
    let bundle: ideapot_wire::HandoffBundleV1 = serde_json::from_str(&bytes).unwrap();
    let mut carried = vec![bundle.topic.title.clone(), bundle.topic.purpose.clone()];
    let official = bundle.official_record.as_ref().expect("official record");
    carried.push(official.wording.clone());
    carried.extend(official.conditions.clone());
    carried.extend(official.uncertainty.clone());
    carried.extend(official.invariants.iter().map(|i| i.statement.clone()));
    for premise in &official.premises {
        carried.push(premise.text.clone());
        carried.extend(premise.condition.clone());
        carried.extend(premise.evidence.iter().map(|e| e.title.clone()));
    }
    let mut disputes = 0;
    for point in &official.open_points {
        carried.push(point.text.clone());
        if let Some(disputed) = &point.disputes {
            disputes += 1;
            carried.push(disputed.clone());
        }
    }
    assert!(disputes > 0, "the fixture's bundle carries a dispute");
    carried.extend(bundle.artifacts.iter().map(|a| a.body.clone()));
    for concept in &bundle.concepts {
        carried.push(concept.term.clone());
        for meaning in &concept.meanings {
            carried.push(meaning.text.clone());
            for source in &meaning.sources {
                if let ideapot_wire::BundleSourceV1::Material { title, .. } = source {
                    carried.push(title.clone());
                }
            }
        }
    }
    carried.extend(bundle.relations.iter().filter_map(|r| r.condition.clone()));
    assert!(carried.contains(&"Shared notes".to_owned()));
    for text in &carried {
        assert!(texts.contains(text), "no input covers {text:?}");
    }
}

// ── Re-delivery (7.10) ─────────────────────────────────────────────────

const REDELIVERY_NOT_DELIVERED: MessageCodeWire =
    MessageCodeWire::RedeliveryNotDelivered { export: 1 };
const REDELIVERY_LATEST: MessageCodeWire = MessageCodeWire::RedeliveredAs { export: 1, by: 2 };
const REDELIVERY_TARGET: MessageCodeWire = MessageCodeWire::RedeliveryTargetDiffers { export: 1 };
const REDELIVERY_BRANCH: MessageCodeWire = MessageCodeWire::RedeliveryBranch { export: 1 };
const SELECTION_CHANGED: MessageCodeWire = MessageCodeWire::HandoffSelectionChanged;
const COMPARED_SCOPE_OK: &str = "";

impl Fixture {
    async fn preview_redelivering(
        &self,
        viewer: u128,
        target: &str,
        items: Vec<HandoffSelectionWire>,
        previous: Option<u64>,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        self.handoff()
            .preview(
                id(viewer),
                HandoffPreviewRequestWire {
                    topic_id: self.topic,
                    target: target.into(),
                    purpose: PURPOSE.into(),
                    items,
                    redelivers: previous,
                },
            )
            .await
    }

    /// Export 1 of everything by A, delivered by B on `TODAY`.
    async fn delivered_first(&self) -> (ExportHandoffRequest, HandoffExportReceipt) {
        let (request, receipt, _) = self.export_everything(A).await;
        self.confirm(B, self.confirm_request(receipt.export, TODAY))
            .await
            .expect("delivered");
        (request, receipt)
    }

    /// A re-delivery of `previous` of `items`: its preview, then the export.
    async fn redeliver(
        &self,
        who: u128,
        items: Vec<HandoffSelectionWire>,
        previous: u64,
    ) -> Result<HandoffExportReceipt, WorkbenchError> {
        let read = self
            .preview_redelivering(who, TARGET, items.clone(), Some(previous))
            .await?;
        let sha = read.bundle_sha256.expect("a bundle");
        let mut request = self.export_request(items, &sha);
        request.redelivers = Some(previous);
        self.export(who, request).await
    }

    fn links(
        &self,
    ) -> Vec<(
        RecordedDomainEvent,
        ideapot_application::HandoffRedeliveryLinked,
    )> {
        self.deliveries()
            .into_iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(linked)) => {
                    let linked = linked.clone();
                    Some((recorded, linked))
                }
                _ => None,
            })
            .collect()
    }

    async fn add_meaning(&self, concept: u64, text: &str) {
        ideapot_application::add_meaning(
            &self.ports(),
            &human(OWNER),
            ideapot_application::AddMeaningRequest {
                topic_id: self.topic,
                command_id: self.command(),
                concept,
                text: text.into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("meaning added");
    }

    async fn revise_official(&self) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version: 1,
            wording: format!("{WORDING} v2"),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            reason: "Scope changed".into(),
            premises: vec![self.p],
        };
        self.agreement(A, action).await;
    }

    /// The comparison of record `export` of the read `viewer` gets.
    async fn comparison(&self, viewer: u128, export: u64) -> ideapot_wire::HandoffComparisonWire {
        self.records(viewer)
            .await
            .expect("records")
            .records
            .into_iter()
            .find(|record| record.export == export)
            .unwrap_or_else(|| panic!("export {export} is listed"))
            .comparison
            .unwrap_or_else(|| panic!("export {export} has a comparison"))
    }
}

/// The record of `export` as a read lists it, without its chain fields.
fn core_of(read: &HandoffCandidatesWire, export: u64) -> ideapot_wire::HandoffExportRecordWire {
    let record = read
        .records
        .iter()
        .find(|record| record.export == export)
        .unwrap_or_else(|| panic!("export {export} is listed"));
    ideapot_wire::HandoffExportRecordWire {
        item_refs: Vec::new(),
        redelivers: None,
        redelivered_as: Vec::new(),
        comparison: None,
        ..record.clone()
    }
}

fn texts(comparison: &ideapot_wire::HandoffComparisonWire) -> Vec<&str> {
    comparison
        .changes
        .iter()
        .map(|change| change.text.as_str())
        .collect()
}

#[tokio::test]
async fn a_redelivery_records_its_export_and_one_link_in_one_batch_and_changes_no_earlier_record() {
    let f = Fixture::new().await;
    let (_, first) = f.delivered_first().await;
    let before = f.records(OWNER).await.unwrap();
    assert_eq!(before.records[0].redelivered_as, Vec::new());

    // The preview records nothing and compares with the earlier export; the
    // delivery stream does not move the topic, so the bytes are the same.
    let mark = f.mark();
    let preview = f
        .preview_redelivering(A, TARGET, everything(), Some(1))
        .await
        .expect("preview");
    assert_eq!(f.mark(), mark, "a preview records nothing");
    let compared = preview.redelivery.expect("a re-delivery preview");
    assert_eq!(compared.previous_export, 1);
    assert_eq!(
        compared.rows,
        [
            "Unchanged: Official record v1",
            "Unchanged: PRD draft v1",
            "Unchanged: Concept 1 (1 meanings)",
            "Unchanged: Concept 2 (1 meanings)",
            "Unchanged: Relation 1 v1",
        ]
    );
    assert!(compared.identical);
    assert_eq!(
        preview.bundle_sha256.as_deref(),
        Some(first.bundle_sha256.as_str())
    );
    // A plain preview has no comparison and is byte-identical to it.
    let plain = f.preview(A, everything()).await.unwrap();
    assert_eq!(plain.redelivery, None);
    assert_eq!(plain.bundle_json, preview.bundle_json);

    // The export: one batch of the export and its link, the three texts and
    // one receipt whose digest is the oracle's, extended by the earlier number.
    let events = f.deliveries().len();
    let receipt = f.redeliver(A, everything(), 1).await.expect("re-delivery");
    assert_eq!(receipt.export, 2);
    let batch = f.last_commit();
    assert_eq!(batch.events.len(), 2);
    let kinds: Vec<_> = batch
        .events
        .iter()
        .map(|recorded| match &recorded.event {
            DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported)) => {
                format!("exported {}", exported.export)
            }
            DomainEvent::Delivery(DeliveryEvent::HandoffRedeliveryLinked(linked)) => {
                format!("linked {} -> {}", linked.export, linked.previous_export)
            }
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(kinds, ["exported 2", "linked 2 -> 1"]);
    assert_eq!(batch.content_writes.len(), 3);
    for recorded in &batch.events {
        assert_eq!(recorded.header.stream_id, delivery_stream_id(f.topic));
        assert_eq!(recorded.header.actor, human(A).actor);
    }
    assert_eq!(
        batch.events[0].header.recorded_at,
        batch.events[1].header.recorded_at
    );
    assert_ne!(
        batch.events[0].header.event_id,
        batch.events[1].header.event_id
    );
    assert!(
        batch
            .expected_versions
            .iter()
            .any(|expected| expected.stream_id == delivery_stream_id(f.topic)
                && expected.version == 2)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        export_oracle(
            f.topic,
            TARGET,
            PURPOSE,
            &everything(),
            &receipt.bundle_sha256,
            Some(1)
        )
    );
    assert_eq!(f.deliveries().len(), events + 2);
    let (link_event, linked) = f.links().pop().expect("one link");
    assert_eq!(f.links().len(), 1);
    assert_eq!(
        linked,
        ideapot_application::HandoffRedeliveryLinked {
            topic_id: f.topic,
            topic_version: f.version().await,
            export: 2,
            previous_export: 1,
            previous_bundle_sha256: first.bundle_sha256.clone(),
            linked_by: id(A),
        }
    );
    assert_eq!(link_event.header.stream_id, delivery_stream_id(f.topic));
    assert!(!has_uuid(&format!("{receipt:?}")));

    // The earlier record's own fields are byte-identical; only the chain
    // sentences are added, to both records.
    let after = f.records(OWNER).await.unwrap();
    assert_eq!(core_of(&after, 1), core_of(&before, 1));
    assert_eq!(
        after.records[1].redelivered_as,
        vec![ideapot_wire::HandoffSuccessorWire {
            export: 2,
            delivered: false,
        }]
    );
    assert_eq!(after.records[0].redelivers, Some(1));
    assert_eq!(after.records[0].delivery, None);
    assert_eq!(
        after.records[0].comparison, None,
        "not delivered: not compared"
    );
    assert_eq!(after.records[1].delivery, before.records[0].delivery);
    // Export 1 stays the head until export 2 is delivered.
    assert!(!after.records[1].item_refs.is_empty());
    assert!(after.records[0].item_refs.is_empty());
    f.confirm(B, f.confirm_request(2, TODAY))
        .await
        .expect("delivered");
    let delivered = f.records(OWNER).await.unwrap();
    assert_eq!(core_of(&delivered, 1), core_of(&before, 1));
    assert_eq!(
        delivered.records[1].redelivered_as,
        vec![ideapot_wire::HandoffSuccessorWire {
            export: 2,
            delivered: true,
        }]
    );
    assert!(
        delivered.records[1].item_refs.is_empty(),
        "no longer the head"
    );
    assert!(!delivered.records[0].item_refs.is_empty());
    // The bundle schema is still version 1 and names no earlier export.
    assert!(!batch
        .content_writes
        .iter()
        .any(|write| write.body.contains("redeliver") || write.body.contains("previous")));
    let _ = COMPARED_SCOPE_OK;
}

#[tokio::test]
async fn a_redelivery_is_refused_with_its_own_sentence_and_records_nothing() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    let mark = f.mark();
    // Export 1 has no recorded delivery.
    assert_eq!(
        f.preview_redelivering(A, TARGET, everything(), Some(1))
            .await,
        Err(invalid(REDELIVERY_NOT_DELIVERED))
    );
    assert_eq!(
        f.redeliver(A, everything(), 1).await,
        Err(invalid(REDELIVERY_NOT_DELIVERED))
    );
    assert_eq!(f.mark(), mark);

    f.confirm(B, f.confirm_request(1, TODAY)).await.unwrap();
    let mark = f.mark();
    // An export that does not exist, and number zero.
    for missing in [0, 7] {
        assert_eq!(
            f.preview_redelivering(A, TARGET, everything(), Some(missing))
                .await,
            Err(invalid(SELECTION_CHANGED)),
            "export {missing}"
        );
        let (_, sha) = f.previewed(A, everything()).await;
        let mut request = f.export_request(everything(), &sha);
        request.redelivers = Some(missing);
        assert_eq!(
            f.export(A, request).await,
            Err(invalid(SELECTION_CHANGED)),
            "export {missing}"
        );
    }
    // Another target.
    assert_eq!(
        f.preview_redelivering(A, "Another agent", everything(), Some(1))
            .await,
        Err(invalid(REDELIVERY_TARGET))
    );
    // The export's own check: the target is part of the bundle, so the digest
    // of a plain preview to the other target is the one it is submitted with.
    let other_preview = f
        .preview_redelivering(A, "Another agent", everything(), None)
        .await
        .expect("a plain preview");
    let mut other = f.export_request(
        everything(),
        other_preview.bundle_sha256.as_deref().unwrap(),
    );
    other.target = "Another agent".into();
    other.redelivers = Some(1);
    assert_eq!(f.export(A, other).await, Err(invalid(REDELIVERY_TARGET)));
    // The text is compared byte for byte as the exporter wrote it, after
    // trimming; a different case or an inner space is another target.
    for target in ["implementation agent", "Implementation  agent"] {
        assert_eq!(
            f.preview_redelivering(A, target, everything(), Some(1))
                .await,
            Err(invalid(REDELIVERY_TARGET)),
            "{target}"
        );
    }
    // The request's own text is compared, not its trimmed form.
    assert_eq!(
        f.preview_redelivering(A, "  Implementation agent  ", everything(), Some(1))
            .await,
        Err(invalid(REDELIVERY_TARGET))
    );
    let (_, sha) = f.previewed(A, everything()).await;
    let mut padded = f.export_request(everything(), &sha);
    padded.target = "  Implementation agent  ".into();
    padded.redelivers = Some(1);
    assert_eq!(f.export(A, padded).await, Err(invalid(REDELIVERY_TARGET)));
    // Not a member.
    assert_eq!(
        f.preview_redelivering(OUTSIDER, TARGET, everything(), Some(1))
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.mark(), mark, "every refusal recorded nothing");

    // The chain is linear: once export 2 is delivered, only it can be
    // re-delivered.
    f.redeliver(A, everything(), 1).await.expect("export 2");
    f.confirm(B, f.confirm_request(2, TODAY))
        .await
        .expect("delivered");
    assert_eq!(
        f.preview_redelivering(A, TARGET, everything(), Some(1))
            .await,
        Err(invalid(REDELIVERY_LATEST))
    );
    assert_eq!(
        f.redeliver(A, everything(), 1).await,
        Err(invalid(REDELIVERY_LATEST))
    );
    assert!(f
        .preview_redelivering(A, TARGET, everything(), Some(2))
        .await
        .is_ok());
    assert_eq!(f.exports().len(), 2);
    assert_eq!(f.links().len(), 1);
}

#[tokio::test]
async fn the_same_command_with_or_without_a_redelivery_is_another_request() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let mut plain = f.export_request(everything(), &sha);
    let mut linked = plain.clone();
    linked.redelivers = Some(1);
    let receipt = f.export(A, linked.clone()).await.expect("re-delivery");
    assert_eq!(receipt.export, 2);
    // The same command id for a plain export (and the reverse) is a conflict,
    // never the earlier receipt.
    plain.command_id = linked.command_id;
    assert_eq!(
        f.export(A, plain.clone()).await,
        Err(WorkbenchError::Conflict)
    );
    let events = f.deliveries().len();
    // The exact request replays: one receipt, one link.
    assert_eq!(f.export(A, linked.clone()).await.unwrap().export, 2);
    assert_eq!(f.deliveries().len(), events);
    assert_eq!(f.links().len(), 1);
    // A plain export first, then the same command id re-delivering.
    let mut fresh = plain.clone();
    fresh.command_id = f.command();
    let second = f.export(A, fresh.clone()).await.expect("plain export");
    assert_eq!(second.export, 3);
    let digest = f.last_commit().idempotency.request_digest;
    assert_eq!(
        digest,
        export_oracle(f.topic, TARGET, PURPOSE, &everything(), &sha, None)
    );
    assert_eq!(f.links().len(), 1, "a plain export links nothing");
    let mut flipped = fresh;
    flipped.redelivers = Some(1);
    assert_eq!(f.export(A, flipped).await, Err(WorkbenchError::Conflict));
}

#[tokio::test]
async fn a_removed_member_cannot_replay_a_redelivery_and_nothing_is_added() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let mut request = f.export_request(everything(), &sha);
    request.redelivers = Some(1);
    f.export(C, request.clone()).await.expect("re-delivery");
    f.member(C, MembershipAction::Remove).await;
    let mark = f.mark();
    assert_eq!(
        f.export(C, request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.records(C).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.preview_redelivering(C, TARGET, everything(), Some(1))
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.mark(), mark);
    assert_eq!(f.links().len(), 1);
    // A current member reads the chain; the former member is a handle-less
    // name, never an account id.
    let read = f.records(A).await.unwrap();
    assert_eq!(read.records[0].exported_by, "a former member");
    assert_eq!(read.records[0].redelivers, Some(1));
    assert!(!has_uuid(&json(&read)));
}

#[tokio::test]
async fn a_commit_fault_leaves_neither_the_export_nor_its_link_nor_its_texts() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        f.delivered_first().await;
        let (bytes, sha) = f.previewed(A, everything()).await;
        let mut request = f.export_request(everything(), &sha);
        request.redelivers = Some(1);
        let before = f.mark();
        let before_read = f.records(OWNER).await.unwrap();
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.export(A, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.mark(), before, "{stage:?}");
        assert_eq!(f.links().len(), 0, "{stage:?}");
        assert_eq!(f.exports().len(), 1, "{stage:?}");
        for write in &f.last_attempt().content_writes {
            assert_eq!(f.store.content(&write.reference), None, "{stage:?}");
        }
        assert!(f.no_receipt(A, "ExportHandoff", request.command_id).await);
        assert_eq!(f.records(OWNER).await.unwrap(), before_read, "{stage:?}");
        // The lost response: the retry of the same request records it once.
        let receipt = f.export(A, request.clone()).await.expect("retry");
        assert_eq!(receipt.export, 2);
        assert_eq!(receipt.bundle_json.as_deref(), Some(bytes.as_str()));
        assert_eq!(f.links().len(), 1, "{stage:?}");
        assert_eq!(f.exports().len(), 2, "{stage:?}");
        // And once more: the receipt replays and adds nothing.
        assert_eq!(f.export(A, request).await.unwrap().export, 2);
        assert_eq!(f.links().len(), 1, "{stage:?}");
    }
}

#[tokio::test]
async fn only_the_first_delivery_of_exports_linked_to_one_export_is_recorded() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    // Two re-deliveries of export 1 are exported before either is delivered.
    f.redeliver(A, everything(), 1).await.expect("export 2");
    f.redeliver(B, everything(), 1).await.expect("export 3");
    let read = f.records(OWNER).await.unwrap();
    assert_eq!(
        read.records[2].redelivered_as,
        vec![
            ideapot_wire::HandoffSuccessorWire {
                export: 2,
                delivered: false
            },
            ideapot_wire::HandoffSuccessorWire {
                export: 3,
                delivered: false
            },
        ]
    );
    assert!(!read.records[2].item_refs.is_empty(), "still the head");
    f.confirm(B, f.confirm_request(2, TODAY))
        .await
        .expect("export 2 delivered");
    let mark = f.mark();
    assert_eq!(
        f.confirm(A, f.confirm_request(3, TODAY)).await,
        Err(invalid(REDELIVERY_BRANCH))
    );
    assert_eq!(f.mark(), mark);
    assert_eq!(
        f.confirmations().len(),
        2,
        "one delivery of the chain after export 1"
    );
    // Export 3 is an export like any other: no delivery of it, and an export
    // that links nothing is delivered whatever the chain holds.
    let after = f.records(OWNER).await.unwrap();
    assert_eq!(after.records[0].delivery, None);
    assert!(after.records[0].comparison.is_none());
    f.export_everything(A).await;
    f.confirm(A, f.confirm_request(4, TODAY))
        .await
        .expect("a new cycle");
}

#[tokio::test]
async fn a_race_between_two_deliveries_of_one_chain_is_a_conflict_and_records_one() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.redeliver(A, everything(), 1).await.expect("export 2");
    f.redeliver(B, everything(), 1).await.expect("export 3");
    let held = f.confirm_request(2, TODAY);
    let racing = f.confirm_request(3, TODAY);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let fixture = &f;
    let racer = async move {
        hold.wait_held().await;
        let outcome = fixture.confirm(B, racing).await;
        hold.release();
        outcome
    };
    let (held_outcome, racing_outcome) = tokio::join!(f.confirm(A, held), racer);
    // The racer commits first on the same delivery stream version; the held
    // statement then loses by the expected version.
    assert_eq!(racing_outcome.expect("recorded").delivery, 2);
    assert_eq!(held_outcome, Err(WorkbenchError::Conflict));
    assert_eq!(f.confirmations().len(), 2);
    // Retried after reloading, it is refused as a branch of the chain.
    assert_eq!(
        f.confirm(A, f.confirm_request(2, TODAY)).await,
        Err(invalid(REDELIVERY_BRANCH))
    );
}

#[tokio::test]
async fn a_malformed_redelivery_link_is_unavailable_never_skipped() {
    #[derive(Debug, Clone, Copy)]
    enum Corrupt {
        LinkWithoutItsExport,
        LinkToAnUndeliveredExport,
        LinkWithAnotherDigest,
        LinkByAnotherPerson,
        TwoDeliveredBranches,
        LinkAfterADelivery,
    }
    let sha = "a".repeat(64);
    for corrupt in [
        Corrupt::LinkWithoutItsExport,
        Corrupt::LinkToAnUndeliveredExport,
        Corrupt::LinkWithAnotherDigest,
        Corrupt::LinkByAnotherPerson,
        Corrupt::TwoDeliveredBranches,
        Corrupt::LinkAfterADelivery,
    ] {
        let f = Fixture::new().await;
        let version = f.version().await;
        let stream = delivery_stream_id(f.topic);
        let exported = |export: u64, n: u128| {
            DeliveryEvent::HandoffExported(stored_export(f.topic, export, version, n))
        };
        let confirmed = |delivery: u64, export: u64, n: u128| {
            DeliveryEvent::HandoffDeliveryConfirmed(HandoffDeliveryConfirmed {
                delivery,
                export,
                export_event_id: Uuid::from_u128(0xBAD0_0000 + n),
                topic_id: f.topic,
                bundle_sha256: sha.clone(),
                confirmed_by: id(A),
                delivered_on_micros: TODAY,
                topic_version: version,
            })
        };
        let linked = |export: u64, previous: u64, digest: &str, by: u128| {
            DeliveryEvent::HandoffRedeliveryLinked(ideapot_application::HandoffRedeliveryLinked {
                topic_id: f.topic,
                topic_version: version,
                export,
                previous_export: previous,
                previous_bundle_sha256: digest.into(),
                linked_by: id(by),
            })
        };
        // The control: export 1 delivered, export 2 linked to it.
        let mut stored = 0_u64;
        let mut next = |event: DeliveryEvent, n: u128| {
            let version_now = stored;
            stored += 1;
            (version_now, event, n)
        };
        let mut script = Vec::new();
        match corrupt {
            Corrupt::LinkWithoutItsExport => {
                script.push(next(exported(1, 1), 1));
                script.push(next(confirmed(1, 1, 1), 2));
                script.push(next(linked(2, 1, &sha, A), 3));
            }
            Corrupt::LinkToAnUndeliveredExport => {
                script.push(next(exported(1, 1), 1));
                script.push(next(exported(2, 2), 2));
                script.push(next(linked(2, 1, &sha, A), 3));
            }
            Corrupt::LinkWithAnotherDigest => {
                script.push(next(exported(1, 1), 1));
                script.push(next(confirmed(1, 1, 1), 2));
                script.push(next(exported(2, 3), 3));
                script.push(next(linked(2, 1, &"b".repeat(64), A), 4));
            }
            Corrupt::LinkByAnotherPerson => {
                script.push(next(exported(1, 1), 1));
                script.push(next(confirmed(1, 1, 1), 2));
                script.push(next(exported(2, 3), 3));
                script.push(next(linked(2, 1, &sha, B), 4));
            }
            Corrupt::TwoDeliveredBranches => {
                script.push(next(exported(1, 1), 1));
                script.push(next(confirmed(1, 1, 1), 2));
                script.push(next(exported(2, 3), 3));
                script.push(next(linked(2, 1, &sha, A), 4));
                script.push(next(exported(3, 5), 5));
                script.push(next(linked(3, 1, &sha, A), 6));
                script.push(next(confirmed(2, 2, 3), 7));
                script.push(next(confirmed(3, 3, 5), 8));
            }
            Corrupt::LinkAfterADelivery => {
                script.push(next(exported(1, 1), 1));
                script.push(next(confirmed(1, 1, 1), 2));
                script.push(next(exported(2, 3), 3));
                script.push(next(confirmed(2, 2, 3), 4));
                script.push(next(linked(2, 1, &sha, A), 5));
            }
        }
        // The first event of every script is well-formed; the control reads.
        let (first_version, first, first_n) = script.remove(0);
        f.store_delivery(stream, first_version, first, first_n)
            .await;
        assert_eq!(f.records(A).await.unwrap().records_total, 1, "{corrupt:?}");
        let mut failed_at = None;
        for (index, (event_version, event, n)) in script.into_iter().enumerate() {
            f.store_delivery(stream, event_version, event, n).await;
            if f.records(A).await == Err(WorkbenchError::Unavailable) {
                failed_at = Some(index);
                break;
            }
        }
        assert!(failed_at.is_some(), "{corrupt:?} never became unavailable");
        let before = f.mark();
        for viewer in [OWNER, A] {
            assert_eq!(
                f.records(viewer).await,
                Err(WorkbenchError::Unavailable),
                "{corrupt:?}"
            );
        }
        assert_eq!(
            f.export(B, f.export_request(everything(), &other_sha()))
                .await,
            Err(WorkbenchError::Unavailable),
            "{corrupt:?}"
        );
        assert_eq!(
            f.confirm(B, f.confirm_request(1, TODAY)).await,
            Err(WorkbenchError::Unavailable),
            "{corrupt:?}"
        );
        assert_eq!(f.mark(), before, "{corrupt:?}");
    }
}

// ── The comparison ─────────────────────────────────────────────────────

#[tokio::test]
async fn an_unrelated_change_and_a_change_before_the_export_are_no_change() {
    let f = Fixture::new().await;
    // A correction recorded before the export is part of what was exported.
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    // (The relation rests on meaning 1 at version 1, so it is not exportable
    // until it is corrected: it is left out of this export.)
    let items = vec![
        yes(official(1)),
        yes(prd(1)),
        yes(concept(1, &[(1, 2)])),
        yes(concept(2, &[(2, 1)])),
    ];
    let (_, sha) = f.previewed(A, items.clone()).await;
    let receipt = f
        .export(A, f.export_request(items.clone(), &sha))
        .await
        .expect("export");
    f.confirm(B, f.confirm_request(receipt.export, TODAY))
        .await
        .expect("delivered");
    let read = f.records(A).await.unwrap();
    assert_eq!(
        read.records[0].comparison,
        Some(ideapot_wire::HandoffComparisonWire {
            changes: Vec::new(),
            withdrawn_sources: false,
            unavailable: false,
        })
    );
    // A claim that no carried item rests on (it moves the topic and leaves the
    // PRD draft "review needed" on S-10, which is a standing and not one of the
    // recorded changes compared) changes nothing in the comparison.
    f.record_claim(
        OWNER,
        "An unrelated remark",
        "Uncertainty",
        None,
        Vec::new(),
    )
    .await;
    let comparison = f.comparison(A, 1).await;
    assert!(comparison.changes.is_empty());
    assert!(!comparison.unavailable);
    assert!(!comparison.withdrawn_sources);
}

#[tokio::test]
async fn an_export_without_a_recorded_delivery_is_not_compared() {
    let f = Fixture::new().await;
    f.export_everything(A).await;
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    let read = f.records(B).await.unwrap();
    assert_eq!(read.records[0].comparison, None);
    assert!(!json(&read).contains("comparison"));
}

#[tokio::test]
async fn corrected_added_and_retracted_concepts_and_relations_are_closed_rows() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    f.add_meaning(2, "A paying person").await;
    f.retract_relation(1, 1).await;
    let comparison = f.comparison(A, 1).await;
    assert_eq!(
        texts(&comparison),
        [
            "Concept 1 meaning 1 was corrected from v1 to v2.",
            "Concept 2 has a new meaning 3.",
            "Relation 1 was retracted.",
        ]
    );
    assert!(comparison
        .changes
        .iter()
        .all(|change| change.part.is_none()));
    assert_eq!(
        comparison
            .changes
            .iter()
            .map(|change| change.item_title.as_str())
            .collect::<Vec<_>>(),
        [
            "Concept 1 (1 meanings)",
            "Concept 2 (1 meanings)",
            "Relation 1 v1"
        ]
    );
    assert!(!comparison.withdrawn_sources);
    // Corrected twice reads one row from the carried version to the current.
    f.correct(OWNER, (1, 1, 2), "A named account").await;
    assert_eq!(
        texts(&f.comparison(A, 1).await)[0],
        "Concept 1 meaning 1 was corrected from v1 to v3."
    );
    // Nothing was exported, delivered or linked by any of it.
    assert_eq!(f.exports().len(), 1);
    assert_eq!(f.confirmations().len(), 1);
    assert_eq!(f.links().len(), 0);
}

#[tokio::test]
async fn a_corrected_relation_is_a_row() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    ideapot_application::correct_relation(
        &f.ports(),
        &human(OWNER),
        ideapot_application::CorrectRelationRequest {
            topic_id: f.topic,
            command_id: f.command(),
            relation: 1,
            version: 1,
            from: end(1, 1, 1),
            to: end(2, 2, 1),
            relation_type: RelationTypeWire::RelatedTo,
            condition: "Only for invoices".into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
            reason: "More exact".into(),
        },
    )
    .await
    .expect("relation corrected");
    assert_eq!(
        texts(&f.comparison(A, 1).await),
        ["Relation 1 was corrected from v1 to v2."]
    );
}

#[tokio::test]
async fn a_reconsideration_then_a_new_official_record_are_official_rows() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    // A withdrawn material the premises cite opens a reconsideration.
    f.withdraw_material(f.material).await;
    let comparison = f.comparison(B, 1).await;
    let official: Vec<_> = comparison
        .changes
        .iter()
        .filter(|change| change.text.starts_with("Official record v1 "))
        .map(|change| change.text.as_str())
        .collect();
    assert_eq!(official, ["Official record v1 is under reconsideration."]);
    assert_eq!(comparison.changes[0].item_title, "Official record v1");
    assert!(!comparison.unavailable);
}

#[tokio::test]
async fn a_new_official_record_replaces_the_delivered_one_in_a_row() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.reofficialize().await;
    let comparison = f.comparison(B, 1).await;
    let official: Vec<_> = comparison
        .changes
        .iter()
        .filter(|change| change.text.starts_with("Official record v1 "))
        .map(|change| change.text.as_str())
        .collect();
    assert_eq!(
        official,
        ["Official record v1 was replaced by official record v2."]
    );
    assert_eq!(comparison.changes[0].item_title, "Official record v1");
    assert!(!comparison.unavailable);
}

#[tokio::test]
async fn a_newer_draft_and_a_marked_draft_are_rows_after_the_official_record() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.generate_prd(OWNER).await;
    let comparison = f.comparison(A, 1).await;
    assert_eq!(
        texts(&comparison),
        ["PRD draft v1 was followed by draft v2."]
    );
    assert_eq!(comparison.changes[0].item_title, "PRD draft v1");
}

#[tokio::test]
async fn a_withdrawn_source_is_counted_once_per_item_and_names_no_title() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.withdraw_material(f.material).await;
    let comparison = f.comparison(A, 1).await;
    assert!(comparison.withdrawn_sources);
    let rows = texts(&comparison);
    assert!(
        rows.contains(&"PRD draft v1 can no longer be read here."),
        "{rows:?}"
    );
    assert!(
        rows.contains(
            &"Sources used by Official record v1 were withdrawn or can no longer be read here: 1."
        ),
        "{rows:?}"
    );
    assert!(
        rows.contains(
            &"Sources used by PRD draft v1 were withdrawn or can no longer be read here: 1."
        ),
        "{rows:?}"
    );
    assert!(rows
        .last()
        .is_some_and(|row| row.starts_with("Sources used by ")));
    // Never the title, the body or any id.
    let read = f.records(A).await.unwrap();
    let text = json(&read);
    for private in [MATERIAL_TITLE, P_TEXT, Q_TEXT, U_TEXT] {
        // The claim texts are in no record or comparison either.
        assert!(!text.contains(private), "{private}");
    }
    assert!(!has_uuid(&text));
}

#[tokio::test]
async fn every_current_member_reads_the_same_comparison_and_a_removed_member_none() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    f.withdraw_material(f.material).await;
    f.revise_official().await;
    let reference = f.records(OWNER).await.unwrap();
    assert!(reference.records[0]
        .comparison
        .as_ref()
        .is_some_and(|c| !c.changes.is_empty()));
    for viewer in [A, B, C] {
        assert_eq!(
            f.records(viewer).await.unwrap(),
            reference,
            "viewer {viewer}"
        );
    }
    assert_eq!(f.records(OUTSIDER).await, Err(WorkbenchError::NotFound));
    f.member(C, MembershipAction::Remove).await;
    assert_eq!(f.records(C).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.records(A).await.unwrap().records[0].comparison,
        reference.records[0].comparison
    );
}

#[tokio::test]
async fn a_comparison_that_cannot_be_assessed_says_so_and_the_rest_still_loads() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    // A claim text a recorded input names: only the comparison reads it.
    let claim_body = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::ClaimRecorded(claim) if claim.claim_id == f.p => Some(claim.body),
            _ => None,
        })
        .expect("claim p");
    let service = HandoffService::new(
        f.store.clone(),
        f.store.clone(),
        Arc::new(Unreadable {
            store: f.store.clone(),
            failing: claim_body,
        }),
        f.clock.clone(),
    );
    let read = service
        .candidates_reflected(id(A), f.topic)
        .await
        .expect("the read still loads")
        .0;
    assert!(!read.records_unavailable);
    assert_eq!(read.records.len(), 1);
    assert_eq!(
        read.records[0].comparison,
        Some(ideapot_wire::HandoffComparisonWire {
            changes: Vec::new(),
            withdrawn_sources: false,
            unavailable: true,
        })
    );
    assert!(read.records[0].delivery.is_some());
    assert!(!read.items.is_empty());
}

#[tokio::test]
async fn the_records_read_takes_one_snapshot_and_one_recheck_with_comparisons() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.redeliver(A, everything(), 1).await.expect("export 2");
    f.confirm(B, f.confirm_request(2, TODAY))
        .await
        .expect("delivered");
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    f.generate_prd(OWNER).await;
    let counting = Counting::new(&f.store);
    let service = HandoffService::new(
        counting.clone(),
        counting.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let read = service
        .candidates_reflected(id(A), f.topic)
        .await
        .unwrap()
        .0;
    assert_eq!(read.records.len(), 2);
    assert!(read
        .records
        .iter()
        .all(|record| record.comparison.is_some()));
    assert_eq!(counting.snapshots(), 1, "one full snapshot");
    assert_eq!(
        counting.access.load(Ordering::SeqCst),
        1,
        "one access recheck"
    );
}

#[tokio::test]
async fn a_comparison_is_the_same_before_and_after_a_restart_of_the_service() {
    // Derived on every read: two services over the same ledger agree, and the
    // ledger holds no fact of any change.
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    let events = f.store.event_count();
    let first = f.records(A).await.unwrap();
    let second = f.records(A).await.unwrap();
    assert_eq!(first, second);
    assert_eq!(f.store.event_count(), events, "a read records nothing");
}

#[tokio::test]
async fn a_recorded_cause_after_the_export_is_a_needs_review_row_with_its_part() {
    let f = Fixture::new().await;
    let invariant = f
        .workbench(
            OWNER,
            WorkbenchActionWire::ProposeInvariant {
                statement: "Keep a tested rollback path".into(),
                source: "Safety review".into(),
                applicability: "Every pilot run".into(),
            },
        )
        .await
        .target_id;
    f.generate_prd(OWNER).await;
    let items = vec![yes(official(1)), yes(prd(2))];
    let (_, sha) = f.previewed(A, items.clone()).await;
    let receipt = f
        .export(A, f.export_request(items, &sha))
        .await
        .expect("export");
    f.confirm(B, f.confirm_request(receipt.export, TODAY))
        .await
        .expect("delivered");
    assert!(f.comparison(A, 1).await.changes.is_empty());
    f.workbench(
        OWNER,
        WorkbenchActionWire::ReviseInvariant {
            invariant_id: invariant,
            version: 1,
            statement: "Keep a tested, documented rollback path".into(),
            source: "Safety review".into(),
            applicability: "Every pilot run".into(),
            reason: "The review changed".into(),
        },
    )
    .await;
    let comparison = f.comparison(A, 1).await;
    let review: Vec<_> = comparison
        .changes
        .iter()
        .filter(|change| change.text.starts_with("PRD draft v2 needs review: "))
        .collect();
    assert!(!review.is_empty(), "{comparison:?}");
    assert!(review.iter().any(|change| change
        .text
        .contains("Invariant 1 was revised: version 1 → 2.")));
    for change in &review {
        assert_eq!(change.item_title, "PRD draft v2");
        let part = change.part.as_deref().expect("a part or `undetermined`");
        assert!(!part.is_empty());
        assert!(!part.contains("Affected part"), "the screen adds the label");
    }
    // The same rows for every member, and no event was recorded by it.
    for viewer in [OWNER, B, C] {
        assert_eq!(f.comparison(viewer, 1).await, comparison, "viewer {viewer}");
    }
    assert_eq!(f.exports().len(), 1);
    assert_eq!(f.links().len(), 0);
}

impl Fixture {
    /// Marks the newest PRD draft as an official-marked artifact (A is a
    /// related member who may).
    async fn mark_prd(&self, version: u64) {
        let read = ArtifactService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(A), self.topic)
        .await
        .expect("artifact read")
        .0;
        ideapot_application::mark_artifact_official(
            &ArtifactPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(A),
            ideapot_application::MarkArtifactRequest {
                topic_id: self.topic,
                command_id: self.command(),
                kind: "prd".into(),
                version,
                topic_version: read.topic_version,
                official_version: read.official_stream_version,
                generated_version: read.generated_version,
            },
        )
        .await
        .expect("marked");
    }
}

#[tokio::test]
async fn a_mark_after_the_export_is_a_row_and_a_mark_before_it_is_not() {
    let f = Fixture::new().await;
    f.mark_prd(1).await;
    let (_, receipt, _) = f.export_everything(A).await;
    f.confirm(B, f.confirm_request(receipt.export, TODAY))
        .await
        .expect("delivered");
    assert!(
        f.comparison(A, 1).await.changes.is_empty(),
        "the mark was there when the bundle was judged"
    );
    f.generate_prd(OWNER).await;
    f.mark_prd(2).await;
    assert_eq!(
        texts(&f.comparison(A, 1).await),
        ["PRD draft v1 was followed by draft v2."],
        "the mark of draft 2 is not about the delivered draft 1"
    );
    // A mark of the delivered draft itself, after its delivery.
    let g = Fixture::new().await;
    g.delivered_first().await;
    g.mark_prd(1).await;
    assert_eq!(
        texts(&g.comparison(A, 1).await),
        ["PRD draft v1 was marked as an official-marked artifact after delivery."]
    );
}

impl Fixture {
    /// Meaning 1 of concept 1 linked to the target `kind` (the claim whose
    /// text is `text`, or the official record).
    async fn link_meaning(&self, kind: ideapot_wire::LinkTargetKindWire, text: Option<&str>) {
        let read = ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(OWNER), self.topic)
        .await
        .expect("concept read")
        .0;
        let target = read
            .target_candidates
            .iter()
            .find(|candidate| {
                candidate.kind == kind && (text.is_none() || candidate.text.as_deref() == text)
            })
            .expect("a link target")
            .clone();
        ideapot_application::record_link(
            &self.ports(),
            &human(OWNER),
            ideapot_application::RecordLinkRequest {
                topic_id: self.topic,
                command_id: self.command(),
                meaning: end(1, 1, 1),
                target: ideapot_wire::LinkTargetChoiceWire {
                    kind: target.kind,
                    handle: target.handle,
                    version: target.version,
                },
                target_snapshot: read.target_snapshot,
                condition: String::new(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("link recorded");
    }
}

#[tokio::test]
async fn a_linked_meaning_correction_reaches_the_official_record_and_the_draft() {
    let f = Fixture::new().await;
    f.link_meaning(ideapot_wire::LinkTargetKindWire::Claim, Some(P_TEXT))
        .await;
    f.link_meaning(ideapot_wire::LinkTargetKindWire::Official, None)
        .await;
    f.delivered_first().await;
    f.correct(OWNER, (1, 1, 1), "A customer account").await;
    f.generate_prd(OWNER).await;
    f.retract_relation(1, 1).await;
    let comparison = f.comparison(A, 1).await;
    let rows: Vec<_> = comparison
        .changes
        .iter()
        .map(|change| (change.text.as_str(), change.part.as_deref()))
        .collect();
    // The fixed order: the official record, the draft (a cause per part in
    // template order, undetermined last, then the newer draft), the concept,
    // the relation. The cause sentence is the 7.7 sentence of the same numbers.
    let cause = "PRD draft v1 needs review: Concept 1, meaning 1 corrected (v1 → v2).";
    assert_eq!(
        rows,
        [
            ("Official record v1 is under reconsideration.", None),
            (cause, Some("Conditions and uncertainty")),
            (cause, Some("Premises and evidence")),
            (cause, Some("Open dissent and unresolved points")),
            (cause, Some("undetermined")),
            ("PRD draft v1 was followed by draft v2.", None),
            ("Concept 1 meaning 1 was corrected from v1 to v2.", None),
            ("Relation 1 was retracted.", None),
        ]
    );
    for viewer in [OWNER, B, C] {
        assert_eq!(f.comparison(viewer, 1).await, comparison, "viewer {viewer}");
    }
}

impl Fixture {
    async fn withdraw_with(&self, material: Uuid, reason: &str) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: reason.into(),
            },
        )
        .await;
    }

    /// A concept 3 citing a new shared material `title`, delivered alone.
    async fn delivered_concept_citing(&self, title: &str) -> Uuid {
        let material = self.register(OWNER, title, "Topic members").await;
        let (snapshot, handle) = self.candidate(OWNER, title).await;
        self.create(
            OWNER,
            "Plan",
            "A subscription",
            vec![cites(handle)],
            snapshot,
        )
        .await;
        let items = vec![yes(concept(3, &[(3, 1)]))];
        let (_, sha) = self.previewed(A, items.clone()).await;
        let receipt = self
            .export(A, self.export_request(items, &sha))
            .await
            .expect("export");
        self.confirm(B, self.confirm_request(receipt.export, TODAY))
            .await
            .expect("delivered");
        material
    }
}

#[tokio::test]
async fn a_withdrawn_material_a_delivered_concept_cites_is_a_lost_source_row() {
    let f = Fixture::new().await;
    let material = f.delivered_concept_citing("Concept notes").await;
    assert!(f.comparison(A, 1).await.changes.is_empty());
    f.withdraw_with(material, "WITHDRAWMARK").await;
    for viewer in [OWNER, A, B, C] {
        let comparison = f.comparison(viewer, 1).await;
        assert_eq!(
            texts(&comparison),
            ["Sources used by Concept 3 (1 meanings) were withdrawn or can no longer be read here: 1."],
            "viewer {viewer}"
        );
        assert!(comparison.withdrawn_sources, "the retention notice shows");
    }
    let text = json(&f.records(A).await.unwrap());
    for private in ["Concept notes", "WITHDRAWMARK"] {
        assert!(!text.contains(private), "{private}");
    }
}

#[tokio::test]
async fn a_withdrawn_material_a_delivered_relation_cites_is_a_lost_source_row() {
    let f = Fixture::new().await;
    let material = f.register(OWNER, "Relation notes", "Topic members").await;
    let (snapshot, handle) = f.candidate(OWNER, "Relation notes").await;
    record_relation(
        &f.ports(),
        &human(OWNER),
        RecordRelationRequest {
            topic_id: f.topic,
            command_id: f.command(),
            from: end(1, 1, 1),
            to: end(2, 2, 1),
            relation_type: RelationTypeWire::RelatedTo,
            condition: String::new(),
            candidate_snapshot: snapshot,
            sources: vec![cites(handle)],
        },
    )
    .await
    .expect("relation with a source");
    let items = vec![
        yes(concept(1, &[(1, 1)])),
        yes(concept(2, &[(2, 1)])),
        yes(relation(2, 1)),
    ];
    let (_, sha) = f.previewed(A, items.clone()).await;
    let receipt = f
        .export(A, f.export_request(items, &sha))
        .await
        .expect("export");
    f.confirm(B, f.confirm_request(receipt.export, TODAY))
        .await
        .expect("delivered");
    assert!(f.comparison(A, 1).await.changes.is_empty());
    f.withdraw_with(material, "WITHDRAWMARK").await;
    let comparison = f.comparison(B, 1).await;
    assert_eq!(
        texts(&comparison),
        ["Sources used by Relation 2 v1 were withdrawn or can no longer be read here: 1."]
    );
    assert!(comparison.withdrawn_sources);
    assert_eq!(f.comparison(OWNER, 1).await, comparison);
}

#[tokio::test]
async fn a_cause_is_numbers_only_even_when_the_draft_stays_readable_or_is_lost() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    // The premise evidence is withdrawn with a reason carrying a marker: the
    // reconsideration window opens and the PRD draft's source is lost.
    f.withdraw_with(f.material, "WITHDRAWMARK").await;
    let comparison = f.comparison(A, 1).await;
    let rows = texts(&comparison);
    assert!(
        rows.iter()
            .any(|row| row.starts_with("PRD draft v1 needs review: ")),
        "the cause rows are kept next to the unreadable row: {rows:?}"
    );
    assert!(
        rows.contains(&"PRD draft v1 can no longer be read here."),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row.contains("A recorded change reached this part during reconsideration")),
        "{rows:?}"
    );
    let text = json(&f.records(A).await.unwrap());
    for private in [
        MATERIAL_TITLE,
        "WITHDRAWMARK",
        P_TEXT,
        Q_TEXT,
        U_TEXT,
        "Wrong file",
    ] {
        assert!(!text.contains(private), "{private}: {text}");
    }
    for viewer in [OWNER, B, C] {
        assert_eq!(f.comparison(viewer, 1).await, comparison);
    }
}

#[tokio::test]
async fn a_private_material_changing_after_delivery_changes_no_row_for_anyone() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    let before = f.comparison(OWNER, 1).await;
    let private = f.register(OWNER, "Only me notes", "Only me").await;
    f.withdraw_with(private, "PRIVATEMARK").await;
    for viewer in [OWNER, A, B, C] {
        assert_eq!(f.comparison(viewer, 1).await, before, "viewer {viewer}");
    }
    assert!(!json(&f.records(A).await.unwrap()).contains("PRIVATEMARK"));
}

#[tokio::test]
async fn the_standing_of_the_official_record_follows_the_closed_list() {
    // A reconsideration already open when the bundle was exported is not a
    // change since the delivery.
    let f = Fixture::new().await;
    f.withdraw_with(f.material, "Wrong file").await;
    let (_, sha) = f.previewed(A, vec![yes(official(1))]).await;
    // The official record is under reconsideration: its own export may still
    // be refused; export what is allowed.
    let allowed = f.preview(A, vec![yes(official(1))]).await.unwrap();
    if allowed.exportable {
        let items = vec![yes(official(1))];
        let receipt = f
            .export(A, f.export_request(items, &sha))
            .await
            .expect("export");
        f.confirm(B, f.confirm_request(receipt.export, TODAY))
            .await
            .unwrap();
        let comparison = f.comparison(A, 1).await;
        assert!(
            !texts(&comparison)
                .iter()
                .any(|row| row.contains("is under reconsideration")),
            "{comparison:?}"
        );
    }
    // A topic change that records no cause (a member admitted) does not make a
    // row: the closed list names replacement, reconsideration and a record
    // that is no longer the current one, and an unrelated change is none of
    // them (the plan's first edge case).
    let g = Fixture::new().await;
    g.delivered_first().await;
    g.member(LATE, MembershipAction::Admit).await;
    assert_eq!(texts(&g.comparison(A, 1).await), Vec::<&str>::new());
}

#[tokio::test]
async fn a_target_read_failure_is_a_failed_read_never_a_different_target() {
    let f = Fixture::new().await;
    let (_, receipt) = f.delivered_first().await;
    assert_eq!(receipt.export, 1);
    let target_ref = f.exports()[0].1.target.clone();
    let service = HandoffService::new(
        f.store.clone(),
        f.store.clone(),
        Arc::new(Unreadable {
            store: f.store.clone(),
            failing: target_ref.clone(),
        }),
        f.clock.clone(),
    );
    assert_eq!(
        service
            .preview(
                id(A),
                HandoffPreviewRequestWire {
                    topic_id: f.topic,
                    target: TARGET.into(),
                    purpose: PURPOSE.into(),
                    items: everything(),
                    redelivers: Some(1),
                },
            )
            .await,
        Err(WorkbenchError::Unavailable)
    );
    let (_, sha) = f.previewed(A, everything()).await;
    let mut request = f.export_request(everything(), &sha);
    request.redelivers = Some(1);
    let ports = HandoffPorts {
        commit: f.recorder.as_ref(),
        reads: f.store.as_ref(),
        access: f.store.as_ref(),
        content: &Unreadable {
            store: f.store.clone(),
            failing: target_ref,
        },
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let mark = f.mark();
    assert_eq!(
        export_handoff(&ports, &human(A), request).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(f.mark(), mark);
}

#[tokio::test]
async fn two_re_deliveries_racing_on_one_snapshot_record_one_link() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    let (_, sha) = f.previewed(A, everything()).await;
    let mut held = f.export_request(everything(), &sha);
    held.redelivers = Some(1);
    let mut racing = f.export_request(everything(), &sha);
    racing.redelivers = Some(1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let fixture = &f;
    let racer = async move {
        hold.wait_held().await;
        let outcome = fixture.export(B, racing).await;
        hold.release();
        outcome
    };
    let (held_outcome, racing_outcome) = tokio::join!(f.export(A, held), racer);
    assert_eq!(racing_outcome.expect("one export").export, 2);
    assert_eq!(held_outcome, Err(WorkbenchError::Conflict));
    assert_eq!(f.links().len(), 1);
    assert_eq!(f.exports().len(), 2);
}

#[tokio::test]
async fn a_re_delivery_export_racing_a_branch_delivery_is_a_conflict() {
    let f = Fixture::new().await;
    f.delivered_first().await;
    f.redeliver(A, everything(), 1).await.expect("export 2");
    let (_, sha) = f.previewed(A, everything()).await;
    let mut held = f.export_request(everything(), &sha);
    held.redelivers = Some(1);
    let confirm = f.confirm_request(2, TODAY);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let fixture = &f;
    let racer = async move {
        hold.wait_held().await;
        let outcome = fixture.confirm(B, confirm).await;
        hold.release();
        outcome
    };
    let (held_outcome, racing_outcome) = tokio::join!(f.export(A, held), racer);
    assert_eq!(racing_outcome.expect("delivered").delivery, 2);
    assert_eq!(held_outcome, Err(WorkbenchError::Conflict));
    assert_eq!(f.links().len(), 1, "the loser left no link");
    assert_eq!(f.exports().len(), 2);
}

const CONNECTOR_TITLE: &str = "CONNECTOR_DOC_TITLE";

/// Commits, directly, PRD draft 2: draft 1's text and lineage plus an evidence
/// entry naming `material`, the way a draft generated before connector
/// materials were excluded could have recorded one.
async fn commit_draft_naming_material(f: &Fixture, material: Uuid) {
    use ideapot_application::{DraftSection, IdPort, LineageEntry, LineageSource};
    let mut draft = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => {
                Some(draft)
            }
            _ => None,
        })
        .expect("draft v1");
    let text = f.store.content(&draft.body).expect("draft text");
    draft.version += 1;
    draft.body = ContentRef {
        content_id: f.ids.next_uuid(),
        version: 1,
    };
    let event_id = draft.lineage[0].event_id;
    let at = draft
        .lineage
        .partition_point(|entry| entry.section <= DraftSection::PremisesAndEvidence);
    draft.lineage.insert(
        at,
        LineageEntry {
            section: DraftSection::PremisesAndEvidence,
            source: LineageSource::Evidence,
            event_id,
            content: None,
            source_id: Some(material),
            related_id: None,
            version: Some(1),
            state: None,
            member: None,
            statement: None,
        },
    );
    let stream = generated_artifact_stream_id(f.topic);
    let version = f
        .store
        .events()
        .iter()
        .filter(|recorded| recorded.header.stream_id == stream)
        .count() as u64;
    let reference = draft.body.clone();
    let event = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft));
    let key = f.command();
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: key,
                    correlation_id: key,
                    actor: human(A).actor,
                    recorded_at: NOW_MICROS,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ideapot_application::ContentWrite {
                reference,
                body: text,
            }],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "SeedRawDraft".into(),
                    scope_marker: f.topic.to_string(),
                    key,
                },
                request_digest: [7; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("the historical draft commits");
}

#[tokio::test]
async fn a_draft_recorded_with_connector_evidence_is_never_listed_previewed_or_exported() {
    let f = Fixture::new().await;
    let before = f.records(A).await.expect("candidates");
    assert!(before.items.iter().any(|item| item.item == prd(1)));
    let doc = Uuid::from_u128(0xC011_0001);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        f.store.as_ref(),
        f.store.as_ref(),
        f.topic,
        doc,
        id(A),
        CONNECTOR_TITLE,
        "Connector body",
    )
    .await;
    commit_draft_naming_material(&f, doc).await;
    let written = f.store.event_count();
    // The official record is untouched and still offered; the newest PRD
    // draft reaches the connector material, so no draft is offered at all.
    for viewer in [OWNER, A, B, C] {
        let read = f.records(viewer).await.expect("candidates");
        assert!(read.items.iter().any(|item| item.item == official(1)));
        assert!(
            read.items
                .iter()
                .all(|item| !matches!(item.item, HandoffItemWire::ArtifactDraft { .. })),
            "viewer {viewer}"
        );
        assert!(!serde_json::to_string(&read)
            .unwrap()
            .contains(CONNECTOR_TITLE));
    }
    // Choosing it anyway is the refusal of any other private source, for the
    // preview and for the export, which writes nothing.
    for viewer in [OWNER, A] {
        assert_eq!(
            f.preview(viewer, vec![yes(official(1)), yes(prd(2))])
                .await
                .unwrap_err(),
            invalid(SELECTION_CHANGED),
            "viewer {viewer}"
        );
    }
    let request = f.export_request(vec![yes(official(1)), yes(prd(2))], &"0".repeat(64));
    assert_eq!(
        f.export(A, request).await.unwrap_err(),
        invalid(NOT_ALL_INCLUDED)
    );
    assert_eq!(f.store.event_count(), written);
    assert!(f.exports().is_empty());
}
