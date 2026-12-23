// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 external handoff preview (epic 7 entry 8) against the in-memory
//! ledger. A preview is a read: one full snapshot, one light access recheck,
//! no ledger event, content, receipt or notification. External sharing is a
//! request-scoped derived judgement: only confirmed, current, common-visible
//! items whose lineage is in the same bundle are included, every other item
//! has its exact reason, and nothing private (Only me, Registrant, partially
//! shared) or derived from it reaches the bundle bytes, an error or a count.
//! The bundle bytes are checked against an independent encoder, never the
//! service's own.

use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    correct_meaning, create_concept, generate_artifact, handle_agreement, handle_membership,
    handle_open_topic, handle_share_items, handle_understanding, handle_workbench,
    officialize_decision, record_client_review, record_relation, record_result_review_relay,
    retract_relation,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ArtifactPorts, ClientChannel, ClientReviewOutcomeKind,
    ConceptService, ContentRef, ContentStorePort, CorrectMeaningRequest, CreateConceptRequest,
    GenerateArtifactRequest, HandoffService, MembershipAction, MembershipRequest,
    OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal, RecordClientReviewRequest,
    RecordRelationRequest, RecordResultReviewRelayRequest, RelayedOfficialStanding,
    RetractRelationRequest, SharingService, TopicAccessSnapshot, TopicCommandPorts, Uuid,
    WorkbenchCommandPorts, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    BundleAgreementStateV1, BundleClaimStateV1, BundleClientReviewStateV1, BundleMarkingV1,
    BundlePointKindV1, BundlePointStateV1, ConceptSourceChoiceWire, ConceptSourceKindWire,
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
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, A, B, C];
const NOW_MS: i64 = 1_700_000_000_000;

const WORDING: &str = "Adopt a written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const MATERIAL_TITLE: &str = "Pilot log";
const PRIVATE_TITLE: &str = "SECRET_ONLY_ME_TITLE";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const U_TEXT: &str = "The office has two floors";

const NOT_CONFIRMED: &str = "Not included: external sharing was not confirmed for this item.";
const REVIEW_NEEDED: &str =
    "Not included: review needed — its sources changed since it was generated.";
const CHANGED: &str = "Not included: it changed after you chose it. Check it and confirm again.";
const UNAVAILABLE: &str = "Not included: a source was withdrawn or can no longer be read.";
const NEED_OFFICIAL: &str =
    "Not included: also select and confirm the official record it is based on.";
const NEED_CONCEPTS: &str = "Not included: also select and confirm both related concepts.";
const SELECTION_CHANGED: MessageCodeWire = MessageCodeWire::HandoffSelectionChanged;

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

// ── Items ───────────────────────────────────────────────────────────────

fn official(version: u64) -> HandoffItemWire {
    HandoffItemWire::OfficialRecord {
        official_version: version,
    }
}

fn prd(version: u64) -> HandoffItemWire {
    HandoffItemWire::ArtifactDraft {
        artifact_kind: ideapot_wire::BundleArtifactKindV1::Prd,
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

// ── Ports that count or gate ───────────────────────────────────────────

/// Counts every full snapshot and every light access snapshot.
struct Counting {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
    /// From this light access call on (1-based), the topic reads as advanced
    /// by one version; 0 = never.
    advance_from: AtomicUsize,
    /// From this light access call on, the viewer reads as removed; 0 = never.
    remove_from: AtomicUsize,
    removed: Mutex<Option<Uuid>>,
    /// Runs once right after the next full snapshot was taken: a write that
    /// lands between the snapshot and the final recheck.
    after_snapshot: Mutex<Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>>,
}

impl Counting {
    fn new(store: &Arc<MemoryCommitPort>) -> Arc<Self> {
        Arc::new(Self {
            store: store.clone(),
            snapshots: AtomicUsize::new(0),
            access: AtomicUsize::new(0),
            advance_from: AtomicUsize::new(0),
            remove_from: AtomicUsize::new(0),
            removed: Mutex::new(None),
            after_snapshot: Mutex::new(None),
        })
    }
}

#[async_trait]
impl WorkbenchReadPort for Counting {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        let snapshot = self.store.workbench_snapshot(topic_id).await;
        let hook = self.after_snapshot.lock().take();
        if let Some(hook) = hook {
            hook.await;
        }
        snapshot
    }
}

#[async_trait]
impl AccessReadPort for Counting {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        let call = self.access.fetch_add(1, Ordering::SeqCst) + 1;
        let mut snapshot = self.store.topic_access_snapshot(topic_id).await?;
        if let Some(snapshot) = snapshot.as_mut() {
            let from = self.advance_from.load(Ordering::SeqCst);
            if from != 0 && call >= from {
                snapshot.facts.version += 1;
            }
            let from = self.remove_from.load(Ordering::SeqCst);
            if from != 0 && call >= from {
                if let Some(who) = *self.removed.lock() {
                    snapshot.facts.members.remove(&who);
                }
            }
        }
        Ok(snapshot)
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.access.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

/// Reads through to the store, counts reads, never writes: any attachment
/// reservation call panics. A reference in `hidden` reads as missing, one in
/// `failing` makes the read fail.
struct ReadOnlyContent {
    store: Arc<MemoryCommitPort>,
    reads: AtomicUsize,
    hidden: Mutex<BTreeSet<(Uuid, u64)>>,
    failing: Mutex<BTreeSet<(Uuid, u64)>>,
}

#[async_trait]
impl ContentStorePort for ReadOnlyContent {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let key = (reference.content_id, reference.version);
        if self.failing.lock().contains(&key) {
            return Err(PortError::Unavailable("injected".into()));
        }
        if self.hidden.lock().contains(&key) {
            return Ok(None);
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
        _: &ideapot_application::AttachmentReservation,
    ) -> Result<(), PortError> {
        panic!("a preview must not write")
    }
    async fn claim_expired_reservations(
        &self,
        _: i64,
        _: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        panic!("a preview must not write")
    }
    async fn finish_reclaim(&self, _: &ideapot_application::BlobKey) -> Result<(), PortError> {
        panic!("a preview must not write")
    }
    async fn reservation(
        &self,
        key: &ideapot_application::BlobKey,
    ) -> Result<Option<ideapot_application::AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}

// ── The fixture ──────────────────────────────────────────────────────────

/// Owner, related members A and B, member C; the owner's Topic members
/// material "Pilot log"; claims P (a conditional assumption with a condition
/// citing the material), Q (an uncertainty) and U (an if premise), `P
/// DependsOn Q`, `U Disputes P`; wording 1 with premise P officialized; the
/// owner's concept 1 "Account" (meaning 1) and concept 2 "Customer" (meaning
/// 2) with relation 1 (1 depends on 2).
struct Fixture {
    store: Arc<MemoryCommitPort>,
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
    async fn bare() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let mut f = Self {
            store,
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
        f
    }

    /// The bare fixture with the official record, the PRD draft, two
    /// concepts and a relation.
    async fn new() -> Self {
        let f = Self::bare().await;
        f.propose(vec![f.p]).await;
        f.officialize(1).await;
        f.generate_prd(OWNER).await;
        f.create(OWNER, "Account", "A billing entity").await;
        f.create(OWNER, "Customer", "A person who pays").await;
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
                review_result: (state == "Verified fact").then(|| "Checked".into()),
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
        let read = ideapot_application::ArtifactService::new(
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

    fn concepts(&self) -> ConceptService {
        ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn create(&self, who: u128, term: &str, text: &str) {
        self.create_with(who, term, text, Vec::new(), 0).await;
    }

    async fn create_with(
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

    async fn relate_meanings_as(&self, who: u128, from: MeaningEndWire, to: MeaningEndWire) {
        record_relation(
            &self.ports(),
            &human(who),
            RecordRelationRequest {
                topic_id: self.topic,
                command_id: self.command(),
                from,
                to,
                relation_type: RelationTypeWire::RelatedTo,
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
        let read = self
            .concepts()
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

    fn read_only(&self) -> Arc<ReadOnlyContent> {
        Arc::new(ReadOnlyContent {
            store: self.store.clone(),
            reads: AtomicUsize::new(0),
            hidden: Mutex::new(BTreeSet::new()),
            failing: Mutex::new(BTreeSet::new()),
        })
    }

    fn handoff_over(
        &self,
        counting: &Arc<Counting>,
        content: &Arc<ReadOnlyContent>,
    ) -> HandoffService {
        HandoffService::new(
            counting.clone(),
            counting.clone(),
            content.clone(),
            self.clock.clone(),
        )
    }

    fn request(&self, items: Vec<HandoffSelectionWire>) -> HandoffPreviewRequestWire {
        HandoffPreviewRequestWire {
            topic_id: self.topic,
            target: "Implementation agent".into(),
            purpose: "Plan the first slice".into(),
            items,
            redelivers: None,
        }
    }

    async fn preview(
        &self,
        viewer: u128,
        items: Vec<HandoffSelectionWire>,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        self.handoff()
            .preview(id(viewer), self.request(items))
            .await
            .map(normalized)
    }

    async fn full(&self, viewer: u128) -> HandoffPreviewWire {
        self.preview(viewer, everything()).await.expect("preview")
    }

    /// Everything the fixture offers, confirmed.
    async fn candidates(&self, viewer: u128) -> ideapot_wire::HandoffCandidatesWire {
        let mut read = self
            .handoff()
            .candidates_reflected(id(viewer), self.topic)
            .await
            .expect("candidates")
            .0;
        read.read_at_micros = 0;
        read
    }

    fn event_count(&self) -> usize {
        self.store.event_count()
    }
}

trait Bundled {
    /// The bundle decoded from the JSON text the read carries.
    fn bundle(&self) -> Option<ideapot_wire::HandoffBundleV1>;
}

impl Bundled for HandoffPreviewWire {
    fn bundle(&self) -> Option<ideapot_wire::HandoffBundleV1> {
        self.bundle_json
            .as_deref()
            .map(|text| serde_json::from_str(text).expect("bundle json"))
    }
}

fn normalized(mut read: HandoffPreviewWire) -> HandoffPreviewWire {
    read.read_at_micros = 0;
    read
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

fn titles(rows: &[ideapot_wire::HandoffExcludedWire]) -> Vec<(&str, &str)> {
    rows.iter()
        .map(|row| (row.title.as_str(), row.reason.as_str()))
        .collect()
}

fn included(read: &HandoffPreviewWire) -> Vec<&str> {
    read.included.iter().map(|row| row.title.as_str()).collect()
}

// ── Tests ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn confirmed_current_common_visible_items_make_one_deterministic_bundle() {
    let f = Fixture::new().await;
    let before = f.event_count();
    let read = f.full(OWNER).await;
    assert_eq!(
        included(&read),
        [
            "Official record v1",
            "PRD draft v1",
            "Concept 1: Account",
            "Concept 2: Customer",
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
        ]
    );
    assert!(read.excluded.is_empty());
    let decoded = read.bundle();
    let bundle = decoded.as_ref().expect("bundle");
    let text = read.bundle_json.as_deref().expect("json");
    let sha = read.bundle_sha256.as_deref().expect("hash");
    // The hash names exactly the bytes shown, checked by an independent
    // encoder; the bytes are the bundle's own pretty JSON.
    assert_eq!(sha, sha_hex(text.as_bytes()));
    assert_eq!(text, serde_json::to_string_pretty(bundle).unwrap());
    assert_eq!(
        serde_json::from_str::<ideapot_wire::HandoffBundleV1>(text).unwrap(),
        *bundle
    );
    assert_eq!(
        bundle.allowed_scope.included,
        [
            "official-record-v1",
            "prd-draft-v1",
            "concept-1",
            "concept-2",
            "relation-1"
        ]
    );
    assert_eq!(
        (
            bundle.handoff.target.as_str(),
            bundle.handoff.purpose.as_str(),
            bundle.topic.title.as_str(),
            bundle.topic.purpose.as_str(),
            bundle.topic.context_version
        ),
        (
            "Implementation agent",
            "Plan the first slice",
            "Pilot",
            "Decide the pilot",
            f.version().await
        )
    );
    assert!(!bundle.allowed_scope.grants_write);
    assert!(!bundle.allowed_scope.grants_execution);
    assert!(!bundle.allowed_scope.recallable);
    // The official record keeps its states apart.
    let official = bundle.official_record.as_ref().unwrap();
    assert_eq!(
        (
            official.official_version,
            official.wording.as_str(),
            official.conditions.as_deref(),
            official.uncertainty.as_deref()
        ),
        (1, WORDING, Some(CONDITIONS), Some(UNCERTAINTY))
    );
    assert_eq!(official.agreement.state, BundleAgreementStateV1::Current);
    assert_eq!(official.agreement.agreed_members, 2);
    assert_eq!(official.agreement.since_topic_version, None);
    assert_eq!(
        official.client_review.state,
        BundleClientReviewStateV1::NotRelayed
    );
    assert_eq!(official.client_review.official_version, None);
    let premises: Vec<_> = official
        .premises
        .iter()
        .map(|premise| {
            (
                premise.text.as_str(),
                premise.state,
                premise.depth,
                premise.condition.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        premises,
        [
            (
                P_TEXT,
                BundleClaimStateV1::ConditionalAssumption,
                0,
                Some(P_CONDITION)
            ),
            (Q_TEXT, BundleClaimStateV1::Uncertainty, 1, None),
        ]
    );
    assert_eq!(
        official.premises[0]
            .evidence
            .iter()
            .map(|evidence| (evidence.title.as_str(), evidence.version))
            .collect::<Vec<_>>(),
        [(MATERIAL_TITLE, 1)]
    );
    let points: Vec<_> = official
        .open_points
        .iter()
        .map(|point| {
            (
                point.kind,
                point.text.as_str(),
                point.state,
                point.disputes.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        points,
        [
            (
                BundlePointKindV1::ConditionalClaim,
                P_TEXT,
                BundlePointStateV1::ConditionalAssumption,
                None
            ),
            (
                BundlePointKindV1::ConditionalClaim,
                Q_TEXT,
                BundlePointStateV1::Uncertainty,
                None
            ),
            (
                BundlePointKindV1::ConditionalClaim,
                U_TEXT,
                BundlePointStateV1::IfPremise,
                None
            ),
            (
                BundlePointKindV1::Dispute,
                U_TEXT,
                BundlePointStateV1::Unresolved,
                Some(P_TEXT)
            ),
        ]
    );
    let draft = &bundle.artifacts[0];
    assert_eq!((draft.version, draft.marking), (1, BundleMarkingV1::Draft));
    assert!(draft.body.contains(WORDING));
    assert!(draft
        .lineage
        .iter()
        .all(|entry| entry.source != "Impact lineage"));
    assert_eq!(bundle.concepts.len(), 2);
    assert_eq!(bundle.concepts[0].term, "Account");
    assert_eq!(bundle.relations.len(), 1);
    assert_eq!(
        (
            bundle.relations[0].from.recorded_meaning_version,
            bundle.relations[0].to.current_meaning_version
        ),
        (1, 1)
    );
    // No identifier, no time and no person leaves with the bundle or the read.
    for text in [json(&read), text.to_owned()] {
        assert!(!has_uuid(&text));
        for handle in ["owner", "zara", "mina", "yuna"] {
            assert!(!text.contains(&format!("\"{handle}\"")), "{handle}");
        }
    }
    // A preview records nothing.
    assert_eq!(f.event_count(), before);
}

#[tokio::test]
async fn one_preview_takes_one_snapshot_and_one_light_recheck_and_writes_nothing() {
    let f = Fixture::new().await;
    let counting = Counting::new(&f.store);
    let content = f.read_only();
    let service = f.handoff_over(&counting, &content);
    let before = f.event_count();
    let read = service
        .preview(id(A), f.request(everything()))
        .await
        .expect("preview");
    assert!(read.bundle().is_some());
    assert_eq!(counting.snapshots.load(Ordering::SeqCst), 1);
    assert_eq!(counting.access.load(Ordering::SeqCst), 1);
    assert!(content.reads.load(Ordering::SeqCst) > 0);
    assert_eq!(f.event_count(), before, "no ledger event");
    // The candidate read takes the same one and one.
    let (candidates, _) = service
        .candidates_reflected(id(A), f.topic)
        .await
        .expect("candidates");
    assert_eq!(candidates.items.len(), 5);
    assert_eq!(counting.snapshots.load(Ordering::SeqCst), 2);
    assert_eq!(counting.access.load(Ordering::SeqCst), 2);
    assert_eq!(f.event_count(), before);
    // Rejected input takes no snapshot at all.
    let mut bad = f.request(everything());
    bad.target = "  ".into();
    assert_eq!(
        service.preview(id(A), bad).await.unwrap_err(),
        invalid(MessageCodeWire::Required {
            field: RefusalFieldWire::HandoffTarget
        })
    );
    assert_eq!(counting.snapshots.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn the_bundle_bytes_do_not_depend_on_who_asks_or_the_order_of_the_request() {
    let f = Fixture::new().await;
    let owner = f.full(OWNER).await;
    for viewer in [A, B, C] {
        assert_eq!(f.full(viewer).await, owner, "viewer {viewer}");
    }
    let mut reversed = everything();
    reversed.reverse();
    let other_order = f.preview(A, reversed).await.unwrap();
    assert_eq!(other_order, owner);
    assert_eq!(other_order.bundle_json, owner.bundle_json);
    assert_eq!(other_order.bundle_sha256, owner.bundle_sha256);
    // The same snapshot and request give the same bytes every time.
    assert_eq!(f.full(OWNER).await.bundle_sha256, owner.bundle_sha256);
    // Everyone is offered exactly the same items.
    let candidates = f.candidates(OWNER).await;
    for viewer in [A, B, C] {
        assert_eq!(f.candidates(viewer).await, candidates);
    }
}

#[tokio::test]
async fn an_unconfirmed_item_and_what_needs_it_are_left_out_with_their_reasons() {
    let f = Fixture::new().await;
    let read = f
        .preview(
            A,
            vec![
                yes(official(1)),
                yes(prd(1)),
                yes(concept(1, &[(1, 1)])),
                no(concept(2, &[(2, 1)])),
                yes(relation(1, 1)),
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        included(&read),
        ["Official record v1", "PRD draft v1", "Concept 1: Account"]
    );
    assert_eq!(
        titles(&read.excluded),
        [
            ("Concept 2: Customer", NOT_CONFIRMED),
            (
                "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
                NEED_CONCEPTS
            ),
        ]
    );
    let bundle = read.bundle().unwrap();
    assert_eq!(
        bundle.allowed_scope.included,
        ["official-record-v1", "prd-draft-v1", "concept-1"]
    );
    assert!(bundle.relations.is_empty());
    assert!(!read.bundle_json.unwrap().contains("Customer"));
}

#[tokio::test]
async fn a_draft_without_its_official_record_and_nothing_included_have_no_bundle() {
    let f = Fixture::new().await;
    let read = f.preview(A, vec![yes(prd(1))]).await.unwrap();
    assert!(read.included.is_empty());
    assert_eq!(titles(&read.excluded), [("PRD draft v1", NEED_OFFICIAL)]);
    assert_eq!(
        (read.bundle(), read.bundle_json, read.bundle_sha256),
        (None, None, None)
    );
    // The official record chosen but not confirmed does not satisfy it.
    let read = f
        .preview(A, vec![no(official(1)), yes(prd(1))])
        .await
        .unwrap();
    assert!(read.included.is_empty());
    assert_eq!(
        titles(&read.excluded),
        [
            ("Official record v1", NOT_CONFIRMED),
            ("PRD draft v1", NEED_OFFICIAL)
        ]
    );
    assert!(read.bundle().is_none());
    // The official record alone is a complete bundle.
    let read = f.preview(A, vec![yes(official(1))]).await.unwrap();
    assert_eq!(included(&read), ["Official record v1"]);
    assert!(read.excluded.is_empty());
}

#[tokio::test]
async fn a_relation_needs_both_related_concepts_in_the_same_bundle() {
    let f = Fixture::new().await;
    for only in [1_u64, 2] {
        let item = if only == 1 {
            concept(1, &[(1, 1)])
        } else {
            concept(2, &[(2, 1)])
        };
        let read = f
            .preview(A, vec![yes(item), yes(relation(1, 1))])
            .await
            .unwrap();
        assert_eq!(read.included.len(), 1);
        assert_eq!(read.excluded.len(), 1);
        assert_eq!(read.excluded[0].reason, NEED_CONCEPTS);
    }
}

#[tokio::test]
async fn a_changed_item_is_stale_and_must_be_chosen_and_confirmed_again() {
    let f = Fixture::new().await;
    f.correct(B, (2, 2, 1), "A person or company that pays")
        .await;
    let read = f.full(A).await;
    assert_eq!(
        titles(&read.excluded),
        [
            ("Concept 2: Customer", CHANGED),
            (
                "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
                NEED_CONCEPTS
            )
        ]
    );
    assert_eq!(
        included(&read),
        ["Official record v1", "PRD draft v1", "Concept 1: Account"]
    );
    // Chosen again at the new version, the concept is included with the
    // current text; the relation keeps both ends and says what moved.
    let read = f
        .preview(
            A,
            vec![
                yes(official(1)),
                yes(concept(1, &[(1, 1)])),
                yes(concept(2, &[(2, 2)])),
                yes(relation(1, 1)),
            ],
        )
        .await
        .unwrap();
    assert!(read.excluded.is_empty());
    let bundle = read.bundle().unwrap();
    assert_eq!(
        bundle.concepts[1].meanings[0].text,
        "A person or company that pays"
    );
    assert_eq!(bundle.relations[0].to.recorded_meaning_version, 1);
    assert_eq!(bundle.relations[0].to.current_meaning_version, 2);
    // A meaning list that no longer equals the current one is stale too.
    f.create(OWNER, "Plan", "A subscription").await;
    let read = f
        .preview(A, vec![yes(official(1)), yes(concept(3, &[]))])
        .await
        .unwrap();
    assert_eq!(titles(&read.excluded), [("Concept 3: Plan", CHANGED)]);
}

#[tokio::test]
async fn a_draft_whose_sources_changed_needs_review_and_a_replaced_official_record_is_stale() {
    let f = Fixture::new().await;
    f.workbench(
        A,
        WorkbenchActionWire::RaiseObjection {
            claim_id: f.q,
            version: 1,
            cited_evidence: None,
            reason: "Secret objection reason".into(),
        },
    )
    .await;
    let read = f
        .preview(A, vec![yes(official(1)), yes(prd(1))])
        .await
        .unwrap();
    assert_eq!(titles(&read.excluded), [("PRD draft v1", REVIEW_NEEDED)]);
    assert_eq!(included(&read), ["Official record v1"]);
    let candidates = f.candidates(A).await;
    let note = candidates
        .items
        .iter()
        .find(|candidate| candidate.title == "PRD draft v1")
        .and_then(|candidate| candidate.note.as_deref());
    assert_eq!(note, Some("Review needed"));
    // The objection reason is never carried.
    assert!(!json(&read).contains("Secret objection reason"));

    let f = Fixture::new().await;
    f.reofficialize().await;
    let read = f
        .preview(A, vec![yes(official(1)), yes(prd(1))])
        .await
        .unwrap();
    assert_eq!(
        titles(&read.excluded),
        [
            ("Official record v1", CHANGED),
            ("PRD draft v1", REVIEW_NEEDED)
        ],
        "the old record is stale, and the draft built on it needs review"
    );
    // The current record is offered under its own version.
    let read = f.preview(A, vec![yes(official(2))]).await.unwrap();
    assert!(read.excluded.is_empty());
    assert_eq!(
        read.bundle().unwrap().official_record.unwrap().wording,
        format!("{WORDING} v2")
    );
}

#[tokio::test]
async fn a_withdrawn_source_or_retracted_relation_is_unavailable_not_empty() {
    let f = Fixture::new().await;
    f.withdraw_material(f.material).await;
    let read = f.full(A).await;
    // The draft's evidence is withdrawn; the official record itself reads
    // without it.
    assert_eq!(titles(&read.excluded), [("PRD draft v1", UNAVAILABLE)]);
    assert!(read.bundle().unwrap().official_record.unwrap().premises[0]
        .evidence
        .is_empty());
    let candidates = f.candidates(A).await;
    assert_eq!(
        candidates.items[1].note.as_deref(),
        Some("Source unavailable")
    );

    let f = Fixture::new().await;
    f.retract_relation(1, 1).await;
    let read = f.full(B).await;
    assert_eq!(
        titles(&read.excluded),
        [(
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
            UNAVAILABLE
        )]
    );
    assert!(f
        .candidates(B)
        .await
        .items
        .iter()
        .all(|item| !matches!(item.item, HandoffItemWire::Relation { .. })));
}

#[tokio::test]
async fn a_missing_text_excludes_its_item_and_a_failing_read_fails_the_preview() {
    let f = Fixture::new().await;
    let counting = Counting::new(&f.store);
    let content = f.read_only();
    let snapshot = f.snapshot().await;
    // Hide the second concept's term: the item is unavailable, the rest is
    // unaffected, the relation then lacks a concept.
    let term = snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            ideapot_application::DomainEvent::Concept(
                ideapot_application::ConceptEvent::ConceptCreated(created),
            ) if created.concept == 2 => Some(created.term.clone()),
            _ => None,
        })
        .expect("concept 2");
    content
        .hidden
        .lock()
        .insert((term.content_id, term.version));
    let service = f.handoff_over(&counting, &content);
    let read = service
        .preview(id(A), f.request(everything()))
        .await
        .unwrap();
    assert_eq!(
        titles(&read.excluded),
        [
            ("Concept 2", UNAVAILABLE),
            (
                "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
                NEED_CONCEPTS
            )
        ]
    );
    assert_eq!(read.included.len(), 3);
    // A read that fails is a failure, never a result without the item.
    content.hidden.lock().clear();
    content
        .failing
        .lock()
        .insert((term.content_id, term.version));
    assert_eq!(
        service
            .preview(id(A), f.request(everything()))
            .await
            .unwrap_err(),
        WorkbenchError::Unavailable
    );
    assert_eq!(
        service
            .candidates_reflected(id(A), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::Unavailable
    );
}

#[tokio::test]
async fn states_conditions_uncertainty_and_reconsideration_are_kept_not_inferred() {
    let f = Fixture::new().await;
    // A later topic change makes the agreement not current; nothing is
    // dropped and nothing is promoted.
    f.member(5, MembershipAction::Admit).await;
    let read = f.preview(A, vec![yes(official(1))]).await.unwrap();
    let record = read.bundle().unwrap().official_record.unwrap();
    assert_eq!(record.agreement.state, BundleAgreementStateV1::NotCurrent);
    assert_eq!(record.agreement.since_topic_version, None);
    assert_eq!(record.agreement.agreed_members, 2);
    assert_eq!(record.conditions.as_deref(), Some(CONDITIONS));
    assert_eq!(record.uncertainty.as_deref(), Some(UNCERTAINTY));
    assert_eq!(
        record.premises[0].state,
        BundleClaimStateV1::ConditionalAssumption
    );
    assert_eq!(record.open_points[2].state, BundlePointStateV1::IfPremise);
    assert!(!record
        .premises
        .iter()
        .any(|premise| premise.state == BundleClaimStateV1::VerifiedFact));

    // A reviewed premise opens a reconsideration of the official record:
    // the record stays in the bundle with that state, and the premise keeps
    // the state it has now.
    let f = Fixture::new().await;
    f.workbench(
        A,
        WorkbenchActionWire::ReviewClaim {
            claim_id: f.p,
            version: 1,
            condition: Some(P_CONDITION.into()),
            state: "Uncertainty".into(),
            evidence: vec![MaterialCitationWire {
                material_id: f.material,
                version: 1,
            }],
            result: "Checked again".into(),
            interprets: None,
        },
    )
    .await;
    let read = f.preview(B, vec![yes(official(1))]).await.unwrap();
    let record = read.bundle().unwrap().official_record.unwrap();
    assert_eq!(
        record.agreement.state,
        BundleAgreementStateV1::UnderReconsideration
    );
    assert_eq!(
        record.agreement.since_topic_version,
        Some(f.version().await)
    );
    assert_eq!(record.premises[0].state, BundleClaimStateV1::Uncertainty);
    assert_eq!(record.premises[0].condition.as_deref(), Some(P_CONDITION));
    assert_eq!(record.wording, WORDING);
}

/// The viewer's candidate choice of the material titled `title`.
fn cites(handle: u64) -> ConceptSourceChoiceWire {
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle,
        version: 1,
    }
}

const NOT_SHARED_ROW: &str =
    "Not included: SECRET_ONLY_ME_TITLE is not shared with every member so it is never shared externally.";

#[tokio::test]
async fn a_concept_citing_a_non_shared_source_is_never_offered_nor_included_and_only_its_owner_is_told(
) {
    let f = Fixture::new().await;
    let private = f.register(A, PRIVATE_TITLE, "Only me").await;
    let (snapshot, handle) = f.candidate(A, PRIVATE_TITLE).await;
    let (_, public) = f.candidate(A, MATERIAL_TITLE).await;
    f.create_with(
        A,
        "Tenant",
        "An organisation",
        vec![cites(handle), cites(public)],
        snapshot,
    )
    .await;
    // Provenance-closed: the concept is not a candidate for anyone and the
    // candidate list and counts are the same for every member, its owner
    // included; nothing names the private source there.
    let base = f.candidates(OWNER).await;
    assert_eq!(
        base.items
            .iter()
            .map(|item| item.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Official record v1",
            "PRD draft v1",
            "Concept 1: Account",
            "Concept 2: Customer",
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
        ]
    );
    for viewer in [A, B, C] {
        assert_eq!(f.candidates(viewer).await, base, "viewer {viewer}");
    }
    assert!(!json(&base).contains(PRIVATE_TITLE));
    // A request that names it is the one Invalid for every member, and for a
    // concept that does not exist: no partial inclusion, no oracle.
    for viewer in [OWNER, A, B] {
        for items in [
            vec![yes(official(1)), yes(concept(3, &[(3, 3)]))],
            vec![yes(official(1)), yes(concept(9, &[(9, 9)]))],
        ] {
            assert_eq!(
                f.preview(viewer, items).await.unwrap_err(),
                invalid(SELECTION_CHANGED),
                "viewer {viewer}"
            );
        }
    }
    // A valid request: the same bundle bytes for everyone; only the owner of
    // the notes reads one row, titled by the source and once.
    let selection = vec![yes(official(1)), yes(concept(1, &[(1, 1)]))];
    let mine = f.preview(A, selection.clone()).await.unwrap();
    let theirs = f.preview(B, selection.clone()).await.unwrap();
    let owner = f.preview(OWNER, selection.clone()).await.unwrap();
    assert_eq!(mine.bundle_json, theirs.bundle_json);
    assert_eq!(mine.bundle_sha256, theirs.bundle_sha256);
    assert_eq!(theirs.bundle_json, owner.bundle_json);
    assert!(!mine.bundle_json.clone().unwrap().contains(PRIVATE_TITLE));
    assert_eq!(titles(&mine.excluded), [(PRIVATE_TITLE, NOT_SHARED_ROW)]);
    for read in [&theirs, &owner] {
        assert!(read.excluded.is_empty());
        let text = json(read);
        assert!(!text.contains(PRIVATE_TITLE) && !text.contains("not shared with every"));
    }
    // Sharing the notes with B (S-04) does not make them common-visible: B is
    // told nothing and the concept stays out for everyone.
    let service = SharingService::new(
        f.store.clone(),
        f.store.clone() as Arc<dyn ideapot_application::AiSessionReadPort>,
        f.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: private,
    }];
    let preview = service
        .preview(
            id(A),
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: vec![id(B)],
            },
        )
        .await
        .expect("share preview");
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: f.store.as_ref(),
            reads: f.store.clone(),
            sessions: f.store.clone(),
            content: f.store.clone(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(A),
        ShareItemsWire {
            command_id: f.command(),
            topic_id: f.topic,
            items,
            recipients: vec![id(B)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("partial share");
    let shared = f.preview(B, selection.clone()).await.unwrap();
    assert!(shared.excluded.is_empty());
    assert!(!json(&shared).contains(PRIVATE_TITLE));
    assert_eq!(
        f.preview(B, vec![yes(concept(3, &[(3, 3)]))])
            .await
            .unwrap_err(),
        invalid(SELECTION_CHANGED)
    );
    // Withdrawing the notes does not make the concept eligible again, and
    // the owner is no longer told about a withdrawn source.
    f.workbench(
        A,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: private,
            reason: "Wrong file".into(),
        },
    )
    .await;
    assert_eq!(f.candidates(B).await.items.len(), 5);
    assert_eq!(
        f.preview(OWNER, vec![yes(concept(3, &[(3, 3)]))])
            .await
            .unwrap_err(),
        invalid(SELECTION_CHANGED)
    );
    assert!(f.preview(A, selection).await.unwrap().excluded.is_empty());
}

#[tokio::test]
async fn a_relation_citing_a_non_shared_source_or_ending_at_such_a_concept_is_never_offered() {
    let f = Fixture::new().await;
    f.register(A, PRIVATE_TITLE, "Only me").await;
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
    .expect("relation recorded");
    let base = f.candidates(OWNER).await;
    assert_eq!(base.items.len(), 5, "relation 2 is not offered");
    for viewer in [A, B] {
        assert_eq!(f.candidates(viewer).await, base);
    }
    let selection = vec![
        yes(official(1)),
        yes(concept(1, &[(1, 1)])),
        yes(concept(2, &[(2, 1)])),
    ];
    for viewer in [A, B] {
        let mut with = selection.clone();
        with.push(yes(relation(2, 1)));
        assert_eq!(
            f.preview(viewer, with).await.unwrap_err(),
            invalid(SELECTION_CHANGED)
        );
    }
    let mine = f.preview(A, selection.clone()).await.unwrap();
    let theirs = f.preview(B, selection).await.unwrap();
    assert_eq!(mine.bundle_json, theirs.bundle_json);
    assert_eq!(titles(&mine.excluded), [(PRIVATE_TITLE, NOT_SHARED_ROW)]);
    assert!(theirs.excluded.is_empty());

    // A relation whose end concept cites such a source is not offered either.
    let f = Fixture::new().await;
    f.register(A, PRIVATE_TITLE, "Only me").await;
    let (snapshot, handle) = f.candidate(A, PRIVATE_TITLE).await;
    f.create_with(
        A,
        "Tenant",
        "An organisation",
        vec![cites(handle)],
        snapshot,
    )
    .await;
    f.relate_meanings_as(A, end(3, 3, 1), end(1, 1, 1)).await;
    let titles_offered: Vec<_> = f
        .candidates(B)
        .await
        .items
        .iter()
        .map(|item| item.title.clone())
        .collect();
    assert!(titles_offered.iter().all(|title| !title.contains("Tenant")));
    assert_eq!(
        titles_offered
            .iter()
            .filter(|title| title.starts_with("Relation"))
            .count(),
        1
    );
    assert_eq!(
        f.preview(B, vec![yes(official(1)), yes(relation(2, 1))])
            .await
            .unwrap_err(),
        invalid(SELECTION_CHANGED)
    );
}

#[tokio::test]
async fn a_concept_citing_a_withdrawn_shared_source_is_unavailable_and_a_moved_source_needs_review()
{
    let f = Fixture::new().await;
    let (snapshot, handle) = f.candidate(OWNER, MATERIAL_TITLE).await;
    f.create_with(
        OWNER,
        "Plan",
        "A subscription",
        vec![cites(handle)],
        snapshot,
    )
    .await;
    let read = f
        .preview(A, vec![yes(official(1)), yes(concept(3, &[(3, 1)]))])
        .await
        .unwrap();
    assert!(read.excluded.is_empty(), "{:?}", read.excluded);
    assert!(read
        .bundle_json
        .as_deref()
        .unwrap()
        .contains("\"title\": \"Pilot log\""));
    assert_eq!(
        f.candidates(A).await.items[4].lineage,
        "Lineage: 1 sources every member can see"
    );
    // The cited material is revised: the meaning cites a version that is no
    // longer the current one.
    f.workbench(
        OWNER,
        WorkbenchActionWire::ReviseMaterial {
            material_id: f.material,
            version: 1,
            filename: "notes.md".into(),
            body: "A newer body".into(),
            reason: "Corrected".into(),
            attachment: None,
            interpretation: None,
            position: None,
        },
    )
    .await;
    let read = f
        .preview(A, vec![yes(official(1)), yes(concept(3, &[(3, 1)]))])
        .await
        .unwrap();
    assert_eq!(titles(&read.excluded), [("Concept 3: Plan", REVIEW_NEEDED)]);
    let note = |candidates: &ideapot_wire::HandoffCandidatesWire| {
        candidates
            .items
            .iter()
            .find(|item| item.title == "Concept 3: Plan")
            .and_then(|item| item.note.clone())
    };
    assert_eq!(
        note(&f.candidates(B).await).as_deref(),
        Some("Review needed")
    );
    // Then it is withdrawn: unavailable, for every member alike.
    f.withdraw_material(f.material).await;
    for viewer in [A, B] {
        let read = f
            .preview(viewer, vec![yes(official(1)), yes(concept(3, &[(3, 1)]))])
            .await
            .unwrap();
        assert_eq!(titles(&read.excluded), [("Concept 3: Plan", UNAVAILABLE)]);
    }
    assert_eq!(
        note(&f.candidates(A).await).as_deref(),
        Some("Source unavailable")
    );
}

#[tokio::test]
async fn a_selection_that_names_nothing_the_topic_holds_is_one_fixed_invalid() {
    let f = Fixture::new().await;
    for item in [
        official(0),
        official(2),
        prd(0),
        prd(2),
        concept(9, &[(1, 1)]),
        concept(1, &[(9, 1)]),
        concept(1, &[(2, 1)]),
        concept(1, &[(1, 0)]),
        concept(1, &[(1, 5)]),
        relation(9, 1),
        relation(1, 0),
        relation(1, 2),
    ] {
        assert_eq!(
            f.preview(A, vec![yes(item.clone())]).await.unwrap_err(),
            invalid(SELECTION_CHANGED),
            "{item:?}"
        );
    }
    // The same text whether the topic has an official record or not.
    let bare = Fixture::bare().await;
    assert_eq!(
        bare.preview(A, vec![yes(official(1))]).await.unwrap_err(),
        invalid(SELECTION_CHANGED)
    );
    assert_eq!(
        bare.preview(A, vec![yes(prd(1))]).await.unwrap_err(),
        invalid(SELECTION_CHANGED)
    );
}

#[tokio::test]
async fn raw_input_is_checked_before_anything_is_read() {
    let f = Fixture::new().await;
    let counting = Counting::new(&f.store);
    let content = f.read_only();
    let service = f.handoff_over(&counting, &content);
    let cases: Vec<(String, String, Vec<HandoffSelectionWire>, MessageCodeWire)> = vec![
        (
            "".into(),
            "p".into(),
            everything(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "  ".into(),
            "p".into(),
            everything(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "a\nb".into(),
            "p".into(),
            everything(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "a\u{7}b".into(),
            "p".into(),
            everything(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffTarget,
            },
        ),
        (
            "x".repeat(201),
            "p".into(),
            everything(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffTarget,
                limit: 200,
            },
        ),
        (
            "t".into(),
            "".into(),
            everything(),
            MessageCodeWire::Required {
                field: RefusalFieldWire::HandoffPurpose,
            },
        ),
        (
            "t".into(),
            "a\u{b}b".into(),
            everything(),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::HandoffPurpose,
            },
        ),
        (
            "t".into(),
            "x".repeat(2001),
            everything(),
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::HandoffPurpose,
                limit: 2000,
            },
        ),
        (
            "t".into(),
            "p".into(),
            Vec::new(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::HandoffItems,
            },
        ),
        (
            "t".into(),
            "p".into(),
            vec![yes(official(1)), yes(official(1))],
            MessageCodeWire::DuplicateHandoffItem,
        ),
        (
            "t".into(),
            "p".into(),
            vec![yes(concept(1, &[(1, 1), (1, 1)]))],
            MessageCodeWire::DuplicateHandoffItem,
        ),
        (
            "t".into(),
            "p".into(),
            vec![yes(concept(
                1,
                &(1..=65).map(|n| (n, 1)).collect::<Vec<_>>(),
            ))],
            SELECTION_CHANGED,
        ),
    ];
    for (target, purpose, items, message) in cases {
        let mut request = f.request(items);
        request.target = target;
        request.purpose = purpose;
        assert_eq!(
            service.preview(id(A), request).await.unwrap_err(),
            invalid(message)
        );
    }
    let many: Vec<_> = (1..=33).map(|n| yes(concept(n, &[(n, 1)]))).collect();
    assert_eq!(
        service.preview(id(A), f.request(many)).await.unwrap_err(),
        invalid(MessageCodeWire::TooManyHandoffItems)
    );
    assert_eq!(counting.snapshots.load(Ordering::SeqCst), 0);
    assert_eq!(counting.access.load(Ordering::SeqCst), 0);
    assert_eq!(content.reads.load(Ordering::SeqCst), 0);
    // The edges that are accepted: 200 characters, 2000 characters.
    let mut request = f.request(vec![yes(official(1))]);
    request.target = format!("  {}  ", "é".repeat(200));
    request.purpose = format!("{}\n{}", "a".repeat(999), "b".repeat(1000));
    let read = service.preview(id(A), request).await.unwrap();
    let bundle = read.bundle().unwrap();
    assert_eq!(bundle.handoff.target.chars().count(), 200);
    assert_eq!(bundle.handoff.purpose.chars().count(), 2000);
}

#[tokio::test]
async fn only_a_current_member_gets_an_answer_and_everyone_else_the_same_not_found() {
    let f = Fixture::new().await;
    let preview = |viewer: Uuid, topic: Uuid| {
        let mut request = f.request(everything());
        request.topic_id = topic;
        let service = f.handoff();
        async move { service.preview(viewer, request).await }
    };
    for who in [id(OUTSIDER), id(777)] {
        assert_eq!(
            preview(who, f.topic).await.unwrap_err(),
            WorkbenchError::NotFound
        );
        assert_eq!(
            f.handoff()
                .candidates_reflected(who, f.topic)
                .await
                .unwrap_err(),
            WorkbenchError::NotFound
        );
    }
    assert_eq!(
        preview(id(A), id(12345)).await.unwrap_err(),
        WorkbenchError::NotFound
    );
    // Even a malformed selection does not distinguish a topic: an outsider
    // with a bad selection learns nothing more than the input check says.
    f.member(C, MembershipAction::Remove).await;
    assert_eq!(
        preview(id(C), f.topic).await.unwrap_err(),
        WorkbenchError::NotFound
    );
    assert_eq!(
        f.handoff()
            .candidates_reflected(id(C), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::NotFound
    );
    assert!(preview(id(A), f.topic).await.is_ok());
}

#[tokio::test]
async fn a_topic_that_advanced_or_lost_the_viewer_before_the_end_is_not_a_partial_result() {
    let f = Fixture::new().await;
    let counting = Counting::new(&f.store);
    let content = f.read_only();
    let service = f.handoff_over(&counting, &content);
    counting.advance_from.store(1, Ordering::SeqCst);
    assert_eq!(
        service
            .preview(id(A), f.request(everything()))
            .await
            .unwrap_err(),
        WorkbenchError::Conflict
    );
    assert_eq!(
        service
            .candidates_reflected(id(A), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::Conflict
    );
    counting.advance_from.store(0, Ordering::SeqCst);
    *counting.removed.lock() = Some(id(A));
    counting.remove_from.store(1, Ordering::SeqCst);
    assert_eq!(
        service
            .preview(id(A), f.request(everything()))
            .await
            .unwrap_err(),
        WorkbenchError::NotFound
    );
    assert_eq!(
        service
            .candidates_reflected(id(A), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::NotFound
    );
    // Another member is unaffected.
    assert!(service
        .preview(id(B), f.request(everything()))
        .await
        .is_ok());
}

#[tokio::test]
async fn candidates_count_only_what_every_member_can_see_and_a_claim_on_private_evidence_closes_the_official_content(
) {
    let f = Fixture::new().await;
    let read = f.candidates(A).await;
    let rows: Vec<_> = read
        .items
        .iter()
        .map(|item| {
            (
                item.title.as_str(),
                item.lineage.as_str(),
                item.note.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Official record v1",
                "Lineage: 2 premise claims, 1 evidence materials, 4 open points",
                None
            ),
            (
                "PRD draft v1",
                "Lineage: official record v1, 15 recorded inputs",
                None
            ),
            (
                "Concept 1: Account",
                "Lineage: 0 sources every member can see",
                None
            ),
            (
                "Concept 2: Customer",
                "Lineage: 0 sources every member can see",
                None
            ),
            (
                "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
                "Lineage: concepts 1 and 2",
                None
            ),
        ]
    );
    assert!(!has_uuid(&json(&read)));
    assert_eq!(
        read.items[2].item,
        concept(1, &[(1, 1)]),
        "a concept is offered with its current meaning list"
    );
    // A claim backed by an Only-me material is a topic claim, but its
    // provenance is not common-visible: the official content and the drafts
    // built on it are not offered, counted or named for anyone, and a request
    // that names them is the one Invalid. The concepts stay.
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
    let closed = f.candidates(A).await;
    assert_eq!(
        closed
            .items
            .iter()
            .map(|item| item.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Concept 1: Account",
            "Concept 2: Customer",
            "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2"
        ]
    );
    for viewer in [OWNER, B, C] {
        assert_eq!(f.candidates(viewer).await, closed);
    }
    let text = json(&closed);
    assert!(!text.contains(PRIVATE_TITLE) && !text.contains("private notes"));
    for item in [official(1), prd(1)] {
        for viewer in [A, B] {
            assert_eq!(
                f.preview(viewer, vec![yes(item.clone())])
                    .await
                    .unwrap_err(),
                invalid(SELECTION_CHANGED)
            );
        }
    }
    let read = f
        .preview(A, vec![yes(concept(1, &[(1, 1)]))])
        .await
        .unwrap();
    assert_eq!(included(&read), ["Concept 1: Account"]);
}

#[tokio::test]
async fn a_draft_marked_official_keeps_its_marking_and_limits_leave_only_counts() {
    let f = Fixture::new().await;
    let read = ideapot_application::ArtifactService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    )
    .read_reflected(id(A), f.topic)
    .await
    .unwrap()
    .0;
    ideapot_application::mark_artifact_official(
        &ArtifactPorts {
            commit: f.store.as_ref(),
            reads: f.store.as_ref(),
            content: f.store.as_ref(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(A),
        ideapot_application::MarkArtifactRequest {
            topic_id: f.topic,
            command_id: f.command(),
            kind: "prd".into(),
            version: 1,
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        },
    )
    .await
    .expect("marked official");
    let read = f
        .preview(B, vec![yes(official(1)), yes(prd(1))])
        .await
        .unwrap();
    assert!(read.excluded.is_empty(), "{:?}", read.excluded);
    assert_eq!(
        read.bundle().unwrap().artifacts[0].marking,
        BundleMarkingV1::OfficialMarked
    );
    assert!(read
        .bundle_json
        .as_deref()
        .unwrap()
        .contains("\"marking\": \"official_marked\""));
    assert!(read.bundle().unwrap().omissions.is_empty());

    // Past the invariant limit (16) of a draft the bundle carries the kind and
    // the count of what was left out, nothing else about it.
    let f = Fixture::bare().await;
    for n in 1..=17 {
        f.workbench(
            OWNER,
            WorkbenchActionWire::ProposeInvariant {
                statement: format!("Invariant number {n}"),
                source: "Safety review".into(),
                applicability: "Every pilot run".into(),
            },
        )
        .await;
    }
    f.propose(vec![f.p]).await;
    f.officialize(1).await;
    let read = f.preview(A, vec![yes(official(1))]).await.unwrap();
    let bundle = read.bundle().unwrap();
    assert_eq!(
        bundle.official_record.as_ref().unwrap().invariants.len(),
        16
    );
    assert_eq!(
        bundle
            .omissions
            .iter()
            .map(|omission| (omission.kind, omission.count))
            .collect::<Vec<_>>(),
        [(ideapot_wire::BundleOmissionKindV1::Invariants, 1)]
    );
    assert!(read
        .bundle_json
        .as_deref()
        .unwrap()
        .contains("\"kind\": \"invariants\""));
}

#[tokio::test]
async fn the_same_work_is_done_whoever_asks_so_content_reads_do_not_show_whose_source_it_is() {
    let f = Fixture::new().await;
    f.register(A, PRIVATE_TITLE, "Only me").await;
    let (snapshot, handle) = f.candidate(A, PRIVATE_TITLE).await;
    f.create_with(
        A,
        "Tenant",
        "An organisation",
        vec![cites(handle)],
        snapshot,
    )
    .await;
    let mut reads = Vec::new();
    for viewer in [A, B, OWNER] {
        let counting = Counting::new(&f.store);
        let content = f.read_only();
        let service = f.handoff_over(&counting, &content);
        service
            .preview(id(viewer), f.request(vec![yes(official(1))]))
            .await
            .unwrap();
        service
            .candidates_reflected(id(viewer), f.topic)
            .await
            .unwrap();
        reads.push(content.reads.load(Ordering::SeqCst));
    }
    assert!(reads[0] > 0);
    assert_eq!(reads[0], reads[1], "the owner of the source does more work");
    assert_eq!(reads[1], reads[2]);
}

#[tokio::test]
async fn a_failing_draft_body_read_fails_the_request_and_never_reads_as_unavailable() {
    let f = Fixture::new().await;
    let counting = Counting::new(&f.store);
    let content = f.read_only();
    let snapshot = f.snapshot().await;
    let body = snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            ideapot_application::DomainEvent::GeneratedArtifact(
                ideapot_application::GeneratedArtifactEvent::DraftGenerated(draft),
            ) => Some(draft.body.clone()),
            _ => None,
        })
        .expect("draft");
    content
        .failing
        .lock()
        .insert((body.content_id, body.version));
    let service = f.handoff_over(&counting, &content);
    assert_eq!(
        service
            .preview(id(A), f.request(vec![yes(official(1)), yes(prd(1))]))
            .await
            .unwrap_err(),
        WorkbenchError::Unavailable
    );
    assert_eq!(
        service
            .candidates_reflected(id(A), f.topic)
            .await
            .unwrap_err(),
        WorkbenchError::Unavailable
    );
    // A missing body, by contrast, is the draft's own unavailable standing.
    content.failing.lock().clear();
    content
        .hidden
        .lock()
        .insert((body.content_id, body.version));
    let read = service
        .preview(id(A), f.request(vec![yes(official(1)), yes(prd(1))]))
        .await
        .unwrap();
    assert_eq!(titles(&read.excluded), [("PRD draft v1", UNAVAILABLE)]);
}

#[tokio::test]
async fn a_concept_correction_or_a_relation_retraction_between_snapshot_and_recheck_is_a_conflict()
{
    for retract in [false, true] {
        let f = Fixture::new().await;
        let counting = Counting::new(&f.store);
        let content = f.read_only();
        let service = f.handoff_over(&counting, &content);
        let store = f.store.clone();
        let clock = f.clock.clone();
        let topic = f.topic;
        *counting.after_snapshot.lock() = Some(Box::pin(async move {
            let ids = FakeId::new(9_000_000, 9_000);
            let ports = TopicCommandPorts {
                commit: store.as_ref(),
                reads: store.as_ref(),
                ids: &ids,
                clock: clock.as_ref(),
            };
            if retract {
                retract_relation(
                    &ports,
                    &human(OWNER),
                    RetractRelationRequest {
                        topic_id: topic,
                        command_id: Uuid::from_u128(0xFACE_0001),
                        relation: 1,
                        version: 1,
                        reason: "No longer true".into(),
                    },
                )
                .await
                .expect("retracted");
            } else {
                correct_meaning(
                    &ports,
                    &human(B),
                    CorrectMeaningRequest {
                        topic_id: topic,
                        command_id: Uuid::from_u128(0xFACE_0002),
                        concept: 2,
                        meaning: 2,
                        version: 1,
                        text: "A person or company that pays".into(),
                        reason: "Clearer".into(),
                        candidate_snapshot: 0,
                        sources: Vec::new(),
                    },
                )
                .await
                .expect("corrected");
            }
        }));
        assert_eq!(
            service
                .preview(id(A), f.request(everything()))
                .await
                .unwrap_err(),
            WorkbenchError::Conflict,
            "retract: {retract}"
        );
        // Preview again, now judged on the settled topic.
        let read = service
            .preview(id(A), f.request(everything()))
            .await
            .unwrap();
        assert!(read
            .excluded
            .iter()
            .any(|row| row.reason == CHANGED || row.reason == UNAVAILABLE));
    }
}

/// UTC midnight of 2023-11-14, the day of the fixture's clock.
const TODAY: i64 = 1_699_920_000_000_000;

#[tokio::test]
async fn the_clients_review_is_kept_apart_from_the_teams_agreement() {
    let f = Fixture::new().await;
    let review = |read: HandoffPreviewWire| {
        read.bundle()
            .unwrap()
            .official_record
            .unwrap()
            .client_review
    };
    let read = f.preview(A, vec![yes(official(1))]).await.unwrap();
    assert_eq!(
        review(read).state,
        BundleClientReviewStateV1::NotRelayed,
        "agreement and officialization are not a relay"
    );
    let relay = record_result_review_relay(
        &f.ports(),
        &human(OWNER),
        RecordResultReviewRelayRequest {
            topic_id: f.topic,
            command_id: f.command(),
            official_version: 1,
            standing: RelayedOfficialStanding::Current,
            channel: ClientChannel::Email,
            relayed_on_micros: TODAY,
        },
    )
    .await
    .expect("relay recorded");
    let read = f.preview(A, vec![yes(official(1))]).await.unwrap();
    let state = review(read);
    assert_eq!(
        (state.state, state.official_version),
        (BundleClientReviewStateV1::AwaitingResponse, None),
        "a relay with no response is not an acceptance"
    );
    for (outcome, expected) in [
        (
            ClientReviewOutcomeKind::ConditionallyAccepted,
            BundleClientReviewStateV1::ConditionallyAccepted,
        ),
        (
            ClientReviewOutcomeKind::NotAccepted,
            BundleClientReviewStateV1::NotAccepted,
        ),
    ] {
        let replaces = if outcome == ClientReviewOutcomeKind::NotAccepted {
            Some(ideapot_application::ClientReviewReplacesRequest::LaterResponse { review: 1 })
        } else {
            None
        };
        record_client_review(
            &f.ports(),
            &human(OWNER),
            RecordClientReviewRequest {
                topic_id: f.topic,
                command_id: f.command(),
                result_relay: relay.result_relay,
                outcome,
                conditions: (outcome == ClientReviewOutcomeKind::ConditionallyAccepted)
                    .then(|| "Only after the pilot".into()),
                quote: "As discussed".into(),
                speaker: "Ms. Han".into(),
                channel: ClientChannel::Meeting,
                source_time_micros: TODAY,
                evidence: None,
                replaces,
                changes: Vec::new(),
            },
        )
        .await
        .expect("review recorded");
        let read = f.preview(B, vec![yes(official(1))]).await.unwrap();
        let state = review(read);
        assert_eq!((state.state, state.official_version), (expected, None));
    }
    // The team's agreement stays its own field whatever the client said.
    let read = f.preview(B, vec![yes(official(1))]).await.unwrap();
    let record = read.bundle().unwrap().official_record.unwrap();
    assert_eq!(record.agreement.state, BundleAgreementStateV1::Current);
    // A reconsideration after the response: the response is kept with the
    // version it is about, because it no longer stands for the record now.
    f.workbench(
        A,
        WorkbenchActionWire::ReviewClaim {
            claim_id: f.p,
            version: 1,
            condition: Some(P_CONDITION.into()),
            state: "Uncertainty".into(),
            evidence: vec![MaterialCitationWire {
                material_id: f.material,
                version: 1,
            }],
            result: "Checked again".into(),
            interprets: None,
        },
    )
    .await;
    let read = f.preview(B, vec![yes(official(1))]).await.unwrap();
    let state = review(read);
    assert_eq!(state.state, BundleClientReviewStateV1::NotAccepted);
    assert_eq!(state.official_version, Some(1));
}

#[tokio::test]
async fn a_topic_without_official_content_offers_and_previews_concepts_only() {
    let f = Fixture::bare().await;
    f.create(OWNER, "Account", "A billing entity").await;
    let candidates = f.candidates(A).await;
    assert_eq!(
        candidates
            .items
            .iter()
            .map(|item| item.title.as_str())
            .collect::<Vec<_>>(),
        ["Concept 1: Account"],
        "no official record and no draft is offered"
    );
    let read = f
        .preview(A, vec![yes(concept(1, &[(1, 1)]))])
        .await
        .unwrap();
    assert_eq!(included(&read), ["Concept 1: Account"]);
    let bundle = read.bundle().unwrap();
    assert!(bundle.official_record.is_none() && bundle.artifacts.is_empty());
    assert!(bundle.omissions.is_empty());
    assert!(read
        .bundle_json
        .unwrap()
        .contains("\"official_record\": null"));
}

/// Commits one raw `event` on `stream` at `version` through the in-memory
/// store, writing `writes` (`title`, body, …) in the same batch.
async fn commit_raw(
    f: &Fixture,
    event: ideapot_application::DomainEvent,
    stream: Uuid,
    version: u64,
    writes: Vec<(u128, &str)>,
) {
    use ideapot_application::{
        canonicalize, CommitBatch, CommitPort, ContentWrite, EventHeader, ExpectedStreamVersion,
        IdPort, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
    };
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
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: human(A).actor,
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: writes
                .into_iter()
                .map(|(n, body)| ContentWrite {
                    reference: raw_ref(n),
                    body: body.into(),
                })
                .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "Fixture".into(),
                    scope_marker: stream.to_string(),
                    key: f.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("raw fixture commit");
}

fn raw_ref(n: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(0xFEED_0000 + n),
        version: 1,
    }
}

/// A's online material titled `title` (registrant-only), fetched or, with
/// `failed`, unconfirmed: its fetch found nothing, so no version, format,
/// digest or source revision and an empty body.
async fn register_online(f: &Fixture, material: Uuid, base: u128, title: &str, failed: bool) {
    use ideapot_application::{
        ConnectorIssue, ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest,
        DomainEvent, MaterialAudience, MaterialRegistered, OnlineFormat, SourceBoundary,
    };
    let grant = ideapot_application::testkit::connector_stub::seed_connector_scope(
        f.store.as_ref(),
        f.store.as_ref(),
        f.topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: raw_ref(base),
        body: raw_ref(base + 1),
        original_location: Some(raw_ref(base + 2)),
        source_revision: (!failed).then(|| raw_ref(base + 3)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(A),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: raw_ref(base + 4),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: (!failed).then_some(ConnectorVersion::ETag),
            format: (!failed).then_some(OnlineFormat::Markdown),
            body_sha256: (!failed).then(|| ContentDigest::of(b"Online text")),
            issue: failed.then_some(ConnectorIssue::NotFound),
            revision: None,
            grant: Some(grant),
            git: None,
            conversation: None,
        }),
    });
    commit_raw(
        f,
        event,
        material,
        0,
        vec![
            (base, title),
            (base + 1, if failed { "" } else { "Online text" }),
            (base + 2, "http://connector-fake:8090/docs/tracer.md"),
            (base + 3, "\"v1\""),
            (base + 4, "Fake team docs"),
        ],
    )
    .await;
}

const ONLINE_OK: &str = "ONLINE_FETCHED_TITLE";
const ONLINE_FAILED: &str = "ONLINE_UNCONFIRMED_TITLE";

#[tokio::test]
async fn unconfirmed_online_material_is_not_a_handoff_candidate() {
    use ideapot_application::{concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource};
    let f = Fixture::new().await;
    let fetched = Uuid::from_u128(0x0A11_0001);
    let failed = Uuid::from_u128(0x0A11_0002);
    register_online(&f, fetched, 0x100, ONLINE_OK, false).await;
    register_online(&f, failed, 0x200, ONLINE_FAILED, true).await;
    // The unconfirmed one is not even a concept source for its registrant;
    // the fetched one is.
    let sources = f
        .concepts()
        .read_reflected(id(A), f.topic)
        .await
        .expect("concept read")
        .0
        .material_candidates
        .into_iter()
        .map(|candidate| candidate.title)
        .collect::<Vec<_>>();
    assert!(
        sources.iter().any(|title| title == ONLINE_OK),
        "{sources:?}"
    );
    assert!(!sources.iter().any(|title| title == ONLINE_FAILED));
    // Concept 3 cites the normal confirmed material, concept 4 A's fetched
    // online material; concept 5 (written directly, as no command offers it)
    // cites the unconfirmed one.
    let (snapshot, pilot) = f.candidate(OWNER, MATERIAL_TITLE).await;
    f.create_with(
        OWNER,
        "Plan",
        "A subscription",
        vec![cites(pilot)],
        snapshot,
    )
    .await;
    let (snapshot, online) = f.candidate(A, ONLINE_OK).await;
    f.create_with(
        A,
        "Tenant",
        "An organisation",
        vec![cites(online)],
        snapshot,
    )
    .await;
    let stream = concept_stream_id(f.topic);
    let concept_version = f
        .snapshot()
        .await
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == stream)
        .count() as u64;
    commit_raw(
        &f,
        ideapot_application::DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: f.topic,
            topic_version: f.version().await,
            concept: 5,
            meaning: 5,
            version: 1,
            term: raw_ref(0x300),
            text: raw_ref(0x301),
            author: id(A),
            sources: vec![ConceptSource::Material {
                material_id: failed,
                version: 1,
            }],
        })),
        stream,
        concept_version,
        vec![(0x300, "Lease"), (0x301, "A rented space")],
    )
    .await;
    // Only the concept citing the confirmed shared material is offered; the
    // list is the same for the registrant and every other member.
    let base = f.candidates(A).await;
    let offered: Vec<&str> = base.items.iter().map(|item| item.title.as_str()).collect();
    assert!(offered.contains(&"Concept 3: Plan"), "{offered:?}");
    assert!(offered
        .iter()
        .all(|title| !title.contains("Tenant") && !title.contains("Lease")));
    for viewer in [OWNER, B, C] {
        assert_eq!(f.candidates(viewer).await, base, "viewer {viewer}");
    }
    for viewer in [A, B] {
        assert_eq!(
            f.preview(viewer, vec![yes(official(1)), yes(concept(5, &[(5, 1)]))])
                .await
                .unwrap_err(),
            invalid(SELECTION_CHANGED),
            "viewer {viewer}"
        );
    }
    // The confirmed material contributes its title; the registrant is told
    // about the fetched online source it keeps private, never about the
    // unconfirmed one, whose title and empty body reach nothing.
    let selection = vec![yes(official(1)), yes(concept(3, &[(3, 1)]))];
    let mine = f.preview(A, selection.clone()).await.unwrap();
    assert_eq!(included(&mine), ["Official record v1", "Concept 3: Plan"]);
    assert!(mine
        .bundle_json
        .as_deref()
        .unwrap()
        .contains("\"title\": \"Pilot log\""));
    let fetched_row = format!(
        "Not included: {ONLINE_OK} is a stored copy of online material, so it is never shared externally."
    );
    assert_eq!(titles(&mine.excluded), [(ONLINE_OK, fetched_row.as_str())]);
    assert!(!json(&mine).contains(ONLINE_FAILED));
    // Sharing the copy with every other member inside the topic changes
    // neither the exclusion nor its reason: the row never says the copy
    // lacks an audience it was given.
    let service = SharingService::new(
        f.store.clone(),
        f.store.clone() as Arc<dyn ideapot_application::AiSessionReadPort>,
        f.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: fetched,
    }];
    let recipients = vec![id(OWNER), id(B), id(C)];
    let preview = service
        .preview(
            id(A),
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: recipients.clone(),
            },
        )
        .await
        .expect("share preview");
    handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: f.store.as_ref(),
            reads: f.store.clone(),
            sessions: f.store.clone(),
            content: f.store.clone(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(A),
        ShareItemsWire {
            command_id: f.command(),
            topic_id: f.topic,
            items,
            recipients,
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share with every member");
    let shared = f.preview(A, selection.clone()).await.unwrap();
    assert_eq!(
        titles(&shared.excluded),
        [(ONLINE_OK, fetched_row.as_str())]
    );
    assert!(!json(&shared).contains("not shared with every member"));
    for viewer in [OWNER, B, C] {
        let theirs = f.preview(viewer, selection.clone()).await.unwrap();
        assert_eq!(theirs.bundle_json, mine.bundle_json, "viewer {viewer}");
        assert_eq!(included(&theirs), included(&mine), "viewer {viewer}");
        assert!(theirs.excluded.is_empty(), "viewer {viewer}");
        let text = json(&theirs) + &json(&f.candidates(viewer).await);
        assert!(
            !text.contains(ONLINE_OK) && !text.contains(ONLINE_FAILED),
            "viewer {viewer}"
        );
    }
}

/// The owner's Topic members PDF titled `title`, registered with
/// `extraction`: an unconfirmed one carries the page-without-text issue and
/// an empty body. Nothing else tells the two apart.
async fn register_pdf(
    f: &Fixture,
    material: Uuid,
    base: u128,
    title: &str,
    extraction: ideapot_application::ExtractionState,
) {
    use ideapot_application::{
        BlobKey, BlobRef, DomainEvent, ExtractionIssue, ExtractionState, InputChannel,
        MaterialAttachment, MaterialAudience, MaterialRegistered, PDF_MEDIA_TYPE,
    };
    let unconfirmed = extraction == ExtractionState::Unconfirmed;
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: raw_ref(base),
        body: raw_ref(base + 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(OWNER),
        attachment: Some(MaterialAttachment {
            channel: InputChannel::Pdf,
            blob: BlobRef::of(
                BlobKey(Uuid::from_u128(0xB10B_0000 + base)),
                b"%PDF-1.4\n%%EOF\n",
            ),
            media_type: PDF_MEDIA_TYPE.into(),
            extraction,
            extraction_issue: unconfirmed.then_some(ExtractionIssue::PageWithoutText),
        }),
        offline: None,
        connector: None,
    });
    commit_raw(
        f,
        event,
        material,
        0,
        vec![
            (base, title),
            (
                base + 1,
                if unconfirmed {
                    ""
                } else {
                    "[page 1]\nExtracted"
                },
            ),
        ],
    )
    .await;
}

/// Concept `concept` (meaning `concept`, version 1) `term`, written directly
/// with one source: version 1 of `material`.
async fn create_raw_concept(f: &Fixture, concept: u64, base: u128, term: &str, material: Uuid) {
    use ideapot_application::{concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource};
    let stream = concept_stream_id(f.topic);
    let concept_version = f
        .snapshot()
        .await
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == stream)
        .count() as u64;
    commit_raw(
        f,
        ideapot_application::DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: f.topic,
            topic_version: f.version().await,
            concept,
            meaning: concept,
            version: 1,
            term: raw_ref(base),
            text: raw_ref(base + 1),
            author: id(OWNER),
            sources: vec![ConceptSource::Material {
                material_id: material,
                version: 1,
            }],
        })),
        stream,
        concept_version,
        vec![(base, term), (base + 1, "A meaning")],
    )
    .await;
}

const PDF_EXTRACTED: &str = "PDF_EXTRACTED_TITLE";
const PDF_UNCONFIRMED: &str = "PDF_UNCONFIRMED_TITLE";

/// Two otherwise identical Topic members PDFs, common-visible by audience:
/// only the extraction state differs. The concept citing the extracted one
/// carries its title; the concept citing the one whose extraction is
/// unconfirmed is reported unavailable, for every member alike, and its
/// title reaches nothing.
#[tokio::test]
async fn unconfirmed_pdf_material_cited_by_a_concept_is_unavailable_to_the_handoff() {
    use ideapot_application::ExtractionState;
    let f = Fixture::new().await;
    let extracted = Uuid::from_u128(0x0BDF_0001);
    let unconfirmed = Uuid::from_u128(0x0BDF_0002);
    register_pdf(
        &f,
        extracted,
        0x400,
        PDF_EXTRACTED,
        ExtractionState::Extracted,
    )
    .await;
    register_pdf(
        &f,
        unconfirmed,
        0x500,
        PDF_UNCONFIRMED,
        ExtractionState::Unconfirmed,
    )
    .await;
    create_raw_concept(&f, 3, 0x600, "Plan", extracted).await;
    create_raw_concept(&f, 4, 0x700, "Lease", unconfirmed).await;
    let selection = vec![
        yes(official(1)),
        yes(concept(3, &[(3, 1)])),
        yes(concept(4, &[(4, 1)])),
    ];
    let note = |candidates: &ideapot_wire::HandoffCandidatesWire, title: &str| {
        candidates
            .items
            .iter()
            .find(|item| item.title == title)
            .unwrap_or_else(|| panic!("{title} is offered"))
            .note
            .clone()
    };
    let first = f.preview(OWNER, selection.clone()).await.unwrap();
    for viewer in [OWNER, A, B, C] {
        let read = f.preview(viewer, selection.clone()).await.unwrap();
        // Control: the extracted PDF is a shared source with its title.
        assert_eq!(
            included(&read),
            ["Official record v1", "Concept 3: Plan"],
            "viewer {viewer}"
        );
        let bundle = read.bundle_json.as_deref().unwrap();
        assert!(
            bundle.contains(&format!("\"title\": \"{PDF_EXTRACTED}\"")),
            "viewer {viewer}"
        );
        // The unconfirmed one is unavailable, never an empty source.
        assert_eq!(
            titles(&read.excluded),
            [("Concept 4: Lease", UNAVAILABLE)],
            "viewer {viewer}"
        );
        assert_eq!(read.bundle_json, first.bundle_json, "viewer {viewer}");
        let candidates = f.candidates(viewer).await;
        assert_eq!(
            note(&candidates, "Concept 4: Lease").as_deref(),
            Some("Source unavailable"),
            "viewer {viewer}"
        );
        assert_ne!(
            note(&candidates, "Concept 3: Plan").as_deref(),
            Some("Source unavailable"),
            "viewer {viewer}"
        );
        let text = json(&read) + &json(&candidates);
        assert!(!text.contains(PDF_UNCONFIRMED), "viewer {viewer}");
    }
}

const CONNECTOR_CLAIM: &str = "CONNECTOR_CLAIM_BODY";

/// A fetched connector material (registrant-only, as every registration is):
/// every concept and relation resting on it stays out of the candidates and
/// out of a chosen selection, for every member; a Topic members file stays
/// offered.
#[tokio::test]
async fn a_concept_or_relation_resting_on_a_connector_material_is_never_a_handoff_item() {
    let f = Fixture::new().await;
    let doc = Uuid::from_u128(0x0A11_0010);
    register_online(&f, doc, 0x400, ONLINE_OK, false).await;
    // Concept 3 cites the Topic members file, concept 4 the connector
    // material; relation 2 ends at concept 4, relation 3 joins concepts 3
    // and 1.
    let (snapshot, pilot) = f.candidate(OWNER, MATERIAL_TITLE).await;
    f.create_with(
        OWNER,
        "Plan",
        "A subscription",
        vec![cites(pilot)],
        snapshot,
    )
    .await;
    create_raw_concept(&f, 4, 0x500, "Tenant", doc).await;
    f.relate_meanings(end(4, 4, 1), end(1, 1, 1)).await;
    f.relate_meanings(end(3, 3, 1), end(1, 1, 1)).await;

    let base = f.candidates(A).await;
    let offers = |read: &ideapot_wire::HandoffCandidatesWire, item: HandoffItemWire| {
        read.items.iter().any(|candidate| candidate.item == item)
    };
    assert!(offers(&base, concept(3, &[(3, 1)])));
    assert!(offers(&base, relation(3, 1)));
    assert!(!offers(&base, concept(4, &[(4, 1)])));
    assert!(!offers(&base, relation(2, 1)));
    for viewer in [OWNER, B, C] {
        assert_eq!(f.candidates(viewer).await, base, "viewer {viewer}");
    }
    let text = json(&base);
    assert!(!text.contains("Tenant") && !text.contains(ONLINE_OK));

    let written = f.event_count();
    for viewer in [A, B] {
        for selection in [
            vec![yes(official(1)), yes(concept(4, &[(4, 1)]))],
            vec![yes(concept(1, &[(1, 1)])), yes(relation(2, 1))],
        ] {
            assert_eq!(
                f.preview(viewer, selection).await.unwrap_err(),
                invalid(SELECTION_CHANGED),
                "viewer {viewer}"
            );
        }
    }
    assert_eq!(f.event_count(), written);
    // The file-based concepts and their relation are unchanged.
    let read = f
        .preview(
            B,
            vec![
                yes(concept(1, &[(1, 1)])),
                yes(concept(3, &[(3, 1)])),
                yes(relation(3, 1)),
            ],
        )
        .await
        .unwrap();
    assert!(
        read.exportable && read.excluded.is_empty(),
        "{:?}",
        read.excluded
    );
    let bundle = read.bundle_json.as_deref().unwrap();
    assert!(bundle.contains("\"title\": \"Pilot log\""));
    assert!(!bundle.contains("Tenant") && !bundle.contains(ONLINE_OK));
}

/// A relation recorded against the connector-sourced version of a meaning
/// stays out of every handoff after that meaning is corrected to a version
/// with no connector source: the relation pinned what it rested on. A preview
/// of the chosen item is the same judgement an export takes.
#[tokio::test]
async fn a_relation_pinned_to_a_connector_meaning_version_stays_out_after_a_correction() {
    let f = Fixture::new().await;
    let doc = Uuid::from_u128(0x0A11_0011);
    register_online(&f, doc, 0x400, ONLINE_OK, false).await;
    create_raw_concept(&f, 3, 0x500, "Tenant", doc).await;
    f.relate_meanings(end(3, 3, 1), end(1, 1, 1)).await;
    f.correct(OWNER, (3, 3, 1), "A meaning without the page")
        .await;

    let offers = |read: &ideapot_wire::HandoffCandidatesWire| {
        read.items.iter().any(|candidate| {
            matches!(
                candidate.item,
                HandoffItemWire::Relation { relation: 2, .. }
            )
        })
    };
    for viewer in [A, OWNER, B, C] {
        assert!(!offers(&f.candidates(viewer).await), "viewer {viewer}");
        assert_eq!(
            f.preview(
                viewer,
                vec![yes(concept(1, &[(1, 1)])), yes(relation(2, 1))]
            )
            .await
            .unwrap_err(),
            invalid(SELECTION_CHANGED),
            "viewer {viewer}"
        );
    }
}

/// An official record whose wording rests on a claim citing a connector
/// material, or that discloses a dispute by one, and every draft built on it
/// are not offered, are refused when chosen and leave no connector text in a
/// generated draft; the same flows over a Topic members file are unchanged.
/// The material is the registrant's own fetched copy (the only audience the
/// registration check accepts, so the claim can be recorded).
#[tokio::test]
async fn official_wording_and_drafts_resting_on_a_connector_material_are_never_handed_off() {
    for connector in [false, true] {
        for dispute in [false, true] {
            let f = Fixture::bare().await;
            let doc = if connector {
                let doc = Uuid::from_u128(0x0A11_0020);
                register_online(&f, doc, 0x600, ONLINE_OK, false).await;
                doc
            } else {
                f.register(A, ONLINE_OK, "Topic members").await
            };
            let k = f
                .record_claim(
                    A,
                    CONNECTOR_CLAIM,
                    "Uncertainty",
                    None,
                    vec![MaterialCitationWire {
                        material_id: doc,
                        version: 1,
                    }],
                )
                .await;
            if dispute {
                f.propose(vec![f.p]).await;
                f.relate(k, f.p, "Disputes").await;
            } else {
                f.propose(vec![f.p, k]).await;
            }
            f.officialize(1).await;
            f.generate_prd(OWNER).await;
            let label = format!("connector {connector}, dispute {dispute}");
            let draft = f
                .snapshot()
                .await
                .events
                .iter()
                .find_map(|recorded| match &recorded.event {
                    ideapot_application::DomainEvent::GeneratedArtifact(
                        ideapot_application::GeneratedArtifactEvent::DraftGenerated(draft),
                    ) => Some(draft.body.clone()),
                    _ => None,
                })
                .expect("a generated draft");
            let body = f.store.content(&draft).expect("draft text");

            if connector {
                // Neither the claim's text nor the material's title is in the
                // draft, and no handoff names the official record or a draft.
                assert!(!body.contains(CONNECTOR_CLAIM), "{label}");
                assert!(!body.contains(ONLINE_OK), "{label}");
                let written = f.event_count();
                for viewer in [OWNER, A, B, C] {
                    let read = f.candidates(viewer).await;
                    assert!(
                        read.items.iter().all(|candidate| !matches!(
                            candidate.item,
                            HandoffItemWire::OfficialRecord { .. }
                                | HandoffItemWire::ArtifactDraft { .. }
                        )),
                        "{label}, viewer {viewer}"
                    );
                    let text = json(&read);
                    assert!(
                        !text.contains(CONNECTOR_CLAIM) && !text.contains(ONLINE_OK),
                        "{label}, viewer {viewer}"
                    );
                    for item in [official(1), prd(1)] {
                        assert_eq!(
                            f.preview(viewer, vec![yes(item)]).await.unwrap_err(),
                            invalid(SELECTION_CHANGED),
                            "{label}, viewer {viewer}"
                        );
                    }
                }
                assert_eq!(f.event_count(), written);
            } else {
                assert!(body.contains(CONNECTOR_CLAIM), "{label}");
                for viewer in [OWNER, A, B, C] {
                    let read = f.candidates(viewer).await;
                    for item in [official(1), prd(1)] {
                        assert!(
                            read.items.iter().any(|candidate| candidate.item == item),
                            "{label}, viewer {viewer}"
                        );
                    }
                }
                let read = f
                    .preview(B, vec![yes(official(1)), yes(prd(1))])
                    .await
                    .unwrap();
                assert!(read.exportable && read.excluded.is_empty(), "{label}");
                assert!(
                    read.bundle_json
                        .as_deref()
                        .unwrap()
                        .contains(CONNECTOR_CLAIM),
                    "{label}"
                );
            }
        }
    }
}
