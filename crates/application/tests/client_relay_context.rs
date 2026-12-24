// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client statements that change the existing context (epic 6 entry 3)
//! against the in-memory ledger. Any current member recording a client
//! answer may mark up to eight of the topic's claims, invariants and its
//! decision, at the versions shown. A marked answer writes, in one batch with
//! no topic-wide guard, the statement with its normalized targets, the topic
//! context advance with the `ClientStatementRecorded` cause and every
//! reconsideration reaction (opening and execution freeze); it declares the
//! topic and relay streams, each marked claim's stream, the decision stream
//! when marked and every stream the reaction declares. An unmarked answer
//! keeps the entry 1 batch, digest and receipt. Count, duplicate and
//! version-0 checks make no port call; unknown, foreign, private and
//! mismatched targets read alike and only after the membership check;
//! replays come only after it. The cause reads as one sentence on S-07, S-08
//! and the reconsideration, only for current members and only for the exact
//! relay-stream statement; S-09 quotes the statement and lists only the
//! marked claims; S-11 offers the same candidates to every member and shows
//! each marked record at its marked version; AI outputs never go stale.

use ideapot_wire::MessageCodeWire;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    approve_data_processing, ask_question, canonicalize, client_relay_stream_id, context_cause,
    execution_stream_id, handle_agreement, handle_membership, handle_open_topic,
    handle_understanding, handle_workbench, official_stream_id, officialize_decision,
    open_ai_session, pose_client_question, record_client_answer, register_execution,
    services::ai_impact::AiImpact,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::uuids,
    },
    AccessReadPort, Actor, ActorKind, AiSessionModelPorts, AiSessionReadPort,
    ApproveDataProcessing, AskQuestionRequest, ChangeCause, ChangeCauseKind, ChangeTarget,
    ClientChannel, ClientContextMark, ClientContextTarget, ClientRelayEvent, ClientRelayReceipt,
    ClientRelayService, ClientStatementKind, ClientStatementRecorded, ClockPort,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef, ContentStorePort,
    ContentWrite, DomainEvent, EventHeader, EventId, ExecutionEvent, ExecutionService,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, ImpactReviewService,
    JudgmentRequestEffect, MaterialAudience, MembershipAction, MembershipRequest, ModelAnswer,
    ModelError, ModelPort, ModelRequest, OfficialContentService, OfficializeDecisionRequest,
    OpenTopicRequest, PartialPerspective, PortError, PoseClientQuestionRequest, Principal,
    ReconsiderationEvent, RecordClientAnswerRequest, RecordedDomainEvent, RegisterExecutionRequest,
    Reversibility, TopicAccessSnapshot, TopicAgreementService, TopicCommandPorts,
    TopicContextAdvanced, TopicUnderstandingService, TopicWorkbenchService, UnderstandingReads,
    Uuid, WorkbenchCommandPorts, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ClientChannelWire, ClientClaimCandidateWire, ClientContextCandidatesWire,
    ClientContextChangeWire, ClientContextTargetKindWire, ClientContextTargetWire,
    ClientDecisionCandidateWire, ClientInvariantCandidateWire, ClientRelayWire,
    ClientStatementKindWire, ExecutionStateWire, ImpactCauseKindWire, ImpactClaimReviewWire,
    ImpactClaimRoleWire, ImpactClaimWire, ImpactClientStatementWire, ImpactReviewWire,
    MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire,
};
use parking_lot::Mutex;

/// Topic owner `owner`, related.
const OWNER: u128 = 1;
/// Related member `mina`.
const B: u128 = 2;
/// Member `yuna`, not related: records the client's answers.
const C: u128 = 3;
/// Member `dara`, not related.
const D: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, B, C, D];

const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const TOO_MANY: MessageCodeWire = MessageCodeWire::TooManyClientChanges;
const DUPLICATE: MessageCodeWire = MessageCodeWire::DuplicateClientChange;
const NO_SUCH_TARGET: MessageCodeWire = MessageCodeWire::UnknownClientChange;
const GENERIC: &str = "Topic context changed — review your understanding again.";
const FORMER: &str = "a former member";

const QUESTION: &str = "Does the pilot need the finance team's sign-off?";
const QUOTE: &str = "No. Finance only needs a summary after the rollout.";
const SPEAKER: &str = "Ms. Han, client PM";
const A_TEXT: &str = "The pilot needs the finance team's sign-off";
const A_CONDITION: &str = "Confirm with the finance lead";
const B_TEXT: &str = "Finance reviews every rollout";
const PRIVATE_TITLE: &str = "SECRET_OBSERVER_NOTES";
const I_TEXT: &str = "Every rollout keeps a manual fallback";
const I_TEXT_2: &str = "Every rollout keeps a manual fallback for one week";
const WORDING: &str = "Run the bounded pilot";
const WORDING_2: &str = "Run the bounded pilot with two teams";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAINTY: &str = "Uncertainty";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
/// 2023-11-13T00:00:00Z, the UTC midnight of the day before `NOW_MS`.
const YESTERDAY: i64 = 1_699_833_600_000_000;
/// `ClientChannel::Meeting` in the request digest.
const MEETING: u8 = 0;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn principal(id: String, kind: ActorKind) -> Principal {
    Principal {
        actor: Actor { kind, id },
    }
}

fn human(n: u128) -> Principal {
    principal(id(n).to_string(), ActorKind::Human)
}

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

fn handle_of(member: u128) -> &'static str {
    match member {
        OWNER => "owner",
        B => "mina",
        C => "yuna",
        D => "dara",
        _ => "ghost",
    }
}

fn expected(stream_id: Uuid, version: u64) -> ExpectedStreamVersion {
    ExpectedStreamVersion { stream_id, version }
}

/// The S-07, S-08 and reconsideration sentence of a marked statement.
fn context_sentence(statement: u64, recorder: &str, t: u64) -> String {
    format!(
        "Client statement {statement} recorded by {recorder} changed the existing context at Topic v{t}."
    )
}

/// The S-09 cause of a marked statement's row.
fn row_sentence(statement: u64, question: u64) -> String {
    format!(
        "Client statement {statement} (an answer to question {question}) changes the existing context."
    )
}

fn unverified(t: u64) -> String {
    format!("The topic context changed at Topic v{t}.")
}

fn target(kind: ClientContextTargetKindWire, version: u64, text: &str) -> ClientContextTargetWire {
    ClientContextTargetWire {
        kind,
        version,
        text: text.into(),
    }
}

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn answer_fields(hasher: &mut Sha256, topic: Uuid, question: u64) {
    hasher.update(topic.as_bytes());
    hasher.update(question.to_be_bytes());
    lp(hasher, QUOTE);
    lp(hasher, SPEAKER);
    hasher.update([MEETING]);
    hasher.update(YESTERDAY.to_be_bytes());
}

/// The entry 1 digest of an unmarked answer.
fn unmarked_digest(topic: Uuid, question: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-answer-v1");
    answer_fields(&mut hasher, topic, question);
    hasher.finalize().into()
}

/// The digest of a marked answer: the v1 fields, then the marks in request
/// order.
fn marked_digest(topic: Uuid, question: u64, marks: &[ClientContextMark]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-answer-v2");
    answer_fields(&mut hasher, topic, question);
    hasher.update((marks.len() as u64).to_be_bytes());
    for mark in marks {
        match *mark {
            ClientContextMark::Claim { id, version } => {
                hasher.update([0]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Invariant { id, version } => {
                hasher.update([1]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Decision { version } => {
                hasher.update([2]);
                hasher.update(version.to_be_bytes());
            }
        }
    }
    hasher.finalize().into()
}

fn key(who: u128, topic: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: "RecordClientAnswer".into(),
        scope_marker: topic.to_string(),
        key: command,
    }
}

fn stored_receipt(batch: &CommitBatch) -> BTreeMap<String, u64> {
    serde_json::from_slice(&batch.idempotency.result_bytes).expect("stored receipt")
}

fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
        other => panic!("not a client statement: {other:?}"),
    }
}

fn kind_of(recorded: &RecordedDomainEvent) -> &'static str {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(_)) => "statement",
        DomainEvent::TopicContextAdvanced(_) => "advanced",
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_)) => "opened",
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_)) => "judgment requested",
        other => panic!("unexpected event in an answer batch: {other:?}"),
    }
}

/// The S-11 read without its read time.
fn normalized(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read
}

/// The S-09 read without the read time, the viewer's own check and the
/// viewer's own reconsideration and participation-scope flags: what every
/// member must read alike.
fn shared(mut wire: ImpactReviewWire) -> String {
    wire.read_at_micros = 0;
    for change in &mut wire.changes {
        change.my_understanding = None;
    }
    for reconsideration in &mut wire.reconsiderations {
        reconsideration.viewer_may_confirm = false;
        reconsideration.viewer_confirmed = false;
    }
    wire.scope.viewer_may_raise = false;
    wire.scope.viewer_open_objection = None;
    for objection in &mut wire.scope.objections {
        objection.viewer_may_judge = false;
    }
    serde_json::to_string(&wire).expect("impact DTO")
}

fn register_material(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "notes.md".into(),
        title: title.into(),
        body: "Observer notes".into(),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}

/// The store-wide 5.8 invariant: a committed batch that records a cause for
/// a topic with an official record carries that topic's opening exactly when
/// none is open, and no other batch ever opens one.
fn assert_causes_open_reconsideration(store: &MemoryCommitPort) {
    let events = store.events();
    let mut official = BTreeSet::new();
    let mut open = BTreeSet::new();
    let mut start = 0;
    while start < events.len() {
        let correlation = events[start].header.correlation_id;
        let end = events[start..]
            .iter()
            .position(|recorded| recorded.header.correlation_id != correlation)
            .map_or(events.len(), |length| start + length);
        let batch = &events[start..end];
        let caused: BTreeSet<Uuid> = batch
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::TopicContextAdvanced(event) if event.cause.is_some() => {
                    Some(event.topic_id)
                }
                DomainEvent::TopicInvariantRevised(event) => Some(event.topic_id),
                _ => None,
            })
            .collect();
        let opened: Vec<Uuid> = batch
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    event,
                )) => Some(event.topic_id),
                _ => None,
            })
            .collect();
        assert!(
            opened.iter().all(|topic| caused.contains(topic)),
            "only a cause batch opens reconsideration: {batch:#?}"
        );
        for topic in &caused {
            if official.contains(topic) {
                assert_eq!(
                    opened.contains(topic),
                    !open.contains(topic),
                    "a cause batch opens exactly when none is open: {batch:#?}"
                );
            } else {
                assert!(
                    !opened.contains(topic),
                    "no opening without an official record"
                );
            }
        }
        for recorded in batch {
            match &recorded.event {
                DomainEvent::DecisionOfficialized(event) => {
                    official.insert(event.topic_id);
                    open.remove(&event.topic_id);
                }
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    event,
                )) => {
                    open.insert(event.topic_id);
                }
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
                    event,
                )) => {
                    open.remove(&event.topic_id);
                }
                _ => {}
            }
        }
        start = end;
    }
}

/// One id the command minted, in minting order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Minted {
    Uuid(Uuid),
    Event(Uuid),
}

/// Delegates to the fixture's ids, keeping every id minted.
struct IdSpy {
    inner: Arc<FakeId>,
    minted: Mutex<Vec<Minted>>,
}

impl IdPort for IdSpy {
    fn next_event_id(&self) -> EventId {
        let event_id = self.inner.next_event_id();
        self.minted.lock().push(Minted::Event(event_id));
        event_id
    }

    fn next_uuid(&self) -> Uuid {
        let uuid = self.inner.next_uuid();
        self.minted.lock().push(Minted::Uuid(uuid));
        uuid
    }
}

/// Delegates to the fixture's clock, counting every time read.
struct ClockSpy {
    inner: Arc<FakeClock>,
    reads: AtomicUsize,
}

impl ClockPort for ClockSpy {
    fn now_millis(&self) -> i64 {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.now_millis()
    }

    fn now_micros(&self) -> i64 {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.now_micros()
    }

    fn freeze(&self) {
        self.inner.freeze();
    }

    fn unfreeze(&self) {
        self.inner.unfreeze();
    }

    fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }

    fn has_window_elapsed(&self, start_millis: i64, duration_ms: i64) -> bool {
        self.inner.has_window_elapsed(start_millis, duration_ms)
    }
}

/// Delegates to the store, counting every port call (snapshots apart),
/// keeping each batch, every id minted and every clock read.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    snapshots: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
    ids: IdSpy,
    clock: ClockSpy,
}

impl Recording {
    fn new(f: &Fixture) -> Self {
        Self {
            store: f.store.clone(),
            calls: AtomicUsize::new(0),
            snapshots: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
            ids: IdSpy {
                inner: f.ids.clone(),
                minted: Mutex::new(Vec::new()),
            },
            clock: ClockSpy {
                inner: f.clock.clone(),
                reads: AtomicUsize::new(0),
            },
        }
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self,
            reads: self,
            ids: &self.ids,
            clock: &self.clock,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn snapshots(&self) -> usize {
        self.snapshots.load(Ordering::SeqCst)
    }

    fn clock_reads(&self) -> usize {
        self.clock.reads.load(Ordering::SeqCst)
    }

    fn minted(&self) -> Vec<Minted> {
        self.ids.minted.lock().clone()
    }

    fn batch(&self) -> CommitBatch {
        let batches = self.batches.lock();
        assert_eq!(batches.len(), 1, "exactly one commit");
        batches[0].clone()
    }

    fn committed(&self) -> usize {
        self.batches.lock().len()
    }
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Recording {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        self.store.workbench_snapshot(topic_id).await
    }
}

/// Counts every light access snapshot.
struct AccessCounter {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
}

#[async_trait]
impl AccessReadPort for AccessCounter {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
    }
}

/// Records every content reference read.
struct ContentSpy {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<(Uuid, u64)>>,
}

#[async_trait]
impl ContentStorePort for ContentSpy {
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
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<ideapot_application::AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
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
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.reads
            .lock()
            .push((reference.content_id, reference.version));
        self.store.get(reference).await
    }
}

/// A model that answers with one hypothesis and keeps every prompt.
#[derive(Default)]
struct Model {
    prompts: Mutex<Vec<String>>,
}

#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.prompts.lock().push(request.data);
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: Vec::new(),
            hypotheses: vec!["Recorded hypothesis".into()],
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

/// The owner opens the topic and admits B, C and D; the owner and B are
/// related; the owner poses the key question. Unless bare, the owner records
/// claim A (conditional), B registers the Only-me material M and records
/// claim B citing it, and the owner proposes invariant I. C keeps client
/// question 1.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<FakeId>,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    key_question: Uuid,
    claim_a: Uuid,
    claim_b: Uuid,
    material: Uuid,
    invariant: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        Self::in_store(Arc::new(MemoryCommitPort::default()), 0, true).await
    }

    /// As `new`, with decision wording v1 agreed by the owner and B.
    async fn decided() -> Self {
        let f = Self::new().await;
        f.decide(Vec::new()).await;
        f
    }

    /// As `decided`, officialized as version 1 by B with one irreversible
    /// execution registered.
    async fn official() -> Self {
        let f = Self::decided().await;
        assert_eq!(f.officialize(B).await.unwrap(), 1);
        f.register(Reversibility::Irreversible).await;
        f
    }

    async fn in_store(store: Arc<MemoryCommitPort>, lane: u64, records: bool) -> Self {
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let mut f = Self {
            store,
            ids: Arc::new(FakeId::new(
                1_000_000 + lane * 10_000_000,
                1_000 + lane * 10_000_000,
            )),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            base: 0xC7C0_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
            key_question: Uuid::nil(),
            claim_a: Uuid::nil(),
            claim_b: Uuid::nil(),
            material: Uuid::nil(),
            invariant: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = handle_open_topic(
            f.store.as_ref(),
            f.ids.as_ref(),
            f.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: f.command(),
                title: "Pilot".into(),
                purpose: "Decide the pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        for member in [B, C, D] {
            f.member(member, MembershipAction::Admit).await;
        }
        for member in [OWNER, B] {
            f.member(
                member,
                MembershipAction::Relate {
                    reason: format!("{} takes part in the pilot", handle_of(member)),
                },
            )
            .await;
        }
        f.key_question = f
            .understand(
                OWNER,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        if records {
            f.claim_a = f
                .workbench(
                    OWNER,
                    WorkbenchActionWire::RecordClaim {
                        body: A_TEXT.into(),
                        form: "Claim".into(),
                        state: CONDITIONAL.into(),
                        evidence: Vec::new(),
                        condition: Some(A_CONDITION.into()),
                        scope: None,
                        review_result: None,
                        interprets: Vec::new(),
                    },
                )
                .await;
            f.material = f
                .workbench(B, register_material(PRIVATE_TITLE, "Only me"))
                .await;
            f.claim_b = f
                .workbench(
                    B,
                    WorkbenchActionWire::RecordClaim {
                        body: B_TEXT.into(),
                        form: "Claim".into(),
                        state: UNCERTAINTY.into(),
                        evidence: vec![MaterialCitationWire {
                            material_id: f.material,
                            version: 1,
                        }],
                        condition: None,
                        scope: None,
                        review_result: None,
                        interprets: Vec::new(),
                    },
                )
                .await;
            f.invariant = f
                .workbench(
                    OWNER,
                    WorkbenchActionWire::ProposeInvariant {
                        statement: I_TEXT.into(),
                        source: "Audit policy".into(),
                        applicability: "Every release".into(),
                    },
                )
                .await;
        }
        f.pose(C, QUESTION).await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(self.base + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    fn ids_event(&self) -> Uuid {
        IdPort::next_event_id(self.ids.as_ref())
    }

    /// The CLI path: the owner manages membership.
    async fn member(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids.as_ref(),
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

    async fn remove(&self, member: u128) {
        self.member(member, MembershipAction::Remove).await;
    }

    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            self.ids.as_ref(),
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
                    question_id: self.key_question,
                    answer: "Alignment answer".into(),
                    meaning_unclear: false,
                }],
                reason: "Alignment reason".into(),
                personal: None,
            },
        )
        .await;
    }

    async fn workbench(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        handle_workbench(
            WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: self.ids.as_ref(),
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
        .target_id
    }

    /// `who` reviews `claim` at its current version into `state`.
    async fn review_claim(&self, who: u128, claim: Uuid, state: &str, condition: Option<&str>) {
        self.workbench(
            who,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version: self.claim_version(claim),
                condition: condition.map(Into::into),
                state: state.into(),
                evidence: Vec::new(),
                result: "Checked again".into(),
                interprets: None,
            },
        )
        .await;
    }

    /// The owner revises invariant I at its current version.
    async fn revise_invariant(&self, statement: &str) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseInvariant {
                invariant_id: self.invariant,
                version: self.invariant_version(),
                statement: statement.into(),
                source: "Audit policy".into(),
                applicability: "Every release".into(),
                reason: "The fallback window was agreed".into(),
            },
        )
        .await;
    }

    async fn agreement(&self, who: u128, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            self.ids.as_ref(),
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

    /// B proposes wording v1 linked to `premises`; the owner and B check
    /// their understanding and agree at the current topic version.
    async fn decide(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises,
        };
        self.agreement(B, action).await;
        for member in [OWNER, B] {
            self.align(member).await;
        }
        for member in [OWNER, B] {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version: 1,
                position: "Agree".into(),
                reason: "Agreement reason".into(),
                audience: "RelatedMembers".into(),
            };
            self.agreement(member, action).await;
        }
    }

    /// B revises the current wording.
    async fn revise_decision(&self) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version: self.wording_version(),
            wording: WORDING_2.into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            reason: "Two teams signed up".into(),
            premises: Vec::new(),
        };
        self.agreement(B, action).await;
    }

    async fn officialize(&self, who: u128) -> Result<u64, WorkbenchError> {
        officialize_decision(
            &self.ports(),
            &human(who),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: self.wording_version(),
            },
        )
        .await
        .map(|receipt| receipt.official_version)
    }

    /// B registers an execution of official version 1 assigned to B.
    async fn register(&self, reversibility: Reversibility) {
        register_execution(
            &self.ports(),
            &human(B),
            RegisterExecutionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                official_version: 1,
                name: "Pilot rollout".into(),
                description: "Roll out to two teams".into(),
                assignee: "mina".into(),
                reversibility,
            },
        )
        .await
        .expect("execution registered");
    }

    async fn pose(&self, who: u128, question: &str) {
        pose_client_question(
            &self.ports(),
            &human(who),
            PoseClientQuestionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                question: question.into(),
            },
        )
        .await
        .expect("question kept");
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: self.ids.as_ref(),
            clock: self.clock.as_ref(),
        }
    }

    /// An answer to question 1 said yesterday in a meeting, marking `marks`
    /// in request order.
    fn request(&self, marks: Vec<ClientContextMark>) -> RecordClientAnswerRequest {
        RecordClientAnswerRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question: 1,
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: marks,
        }
    }

    async fn record(
        &self,
        who: u128,
        request: RecordClientAnswerRequest,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        record_client_answer(&self.ports(), &human(who), request).await
    }

    async fn record_marked(&self, who: u128, marks: Vec<ClientContextMark>) -> ClientRelayReceipt {
        let request = self.request(marks);
        self.record(who, request).await.expect("answer recorded")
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

    fn relay_stream(&self) -> Uuid {
        client_relay_stream_id(self.topic)
    }

    fn events_on(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    fn stream_version(&self, stream: Uuid) -> u64 {
        self.events_on(stream).len() as u64
    }

    /// The claim's version as S-02 shows it: its recording and every review.
    fn claim_version(&self, claim: Uuid) -> u64 {
        self.events_on(claim)
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::ClaimRecorded(_) | DomainEvent::ClaimReviewed(_)
                )
            })
            .count() as u64
    }

    fn invariant_version(&self) -> u64 {
        1 + self
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(&recorded.event, DomainEvent::TopicInvariantRevised(event)
                    if event.invariant_id == self.invariant)
            })
            .count() as u64
    }

    fn wording_version(&self) -> u64 {
        self.events_on(decision_stream_id(self.topic))
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                )
            })
            .count() as u64
    }

    fn claim_mark(&self, claim: Uuid) -> ClientContextMark {
        ClientContextMark::Claim {
            id: claim,
            version: self.claim_version(claim),
        }
    }

    fn invariant_mark(&self) -> ClientContextMark {
        ClientContextMark::Invariant {
            id: self.invariant,
            version: self.invariant_version(),
        }
    }

    fn decision_mark(&self) -> ClientContextMark {
        ClientContextMark::Decision {
            version: self.wording_version(),
        }
    }

    /// Statement `number` on the relay stream with its header event id.
    fn statement(&self, number: u64) -> (Uuid, ClientStatementRecorded) {
        self.events_on(self.relay_stream())
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event))
                    if event.statement == number =>
                {
                    Some((recorded.header.event_id, event))
                }
                _ => None,
            })
            .expect("statement")
    }

    fn openings(&self) -> usize {
        self.events_on(official_stream_id(self.topic))
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_))
                )
            })
            .count()
    }

    /// Commits raw events with their given event ids and bodies at the
    /// current stream heads.
    async fn inject(&self, events: Vec<(Uuid, Uuid, DomainEvent)>, content: Vec<ContentWrite>) {
        let mut expected_versions: Vec<ExpectedStreamVersion> = Vec::new();
        for (stream, _, _) in &events {
            if expected_versions
                .iter()
                .all(|declared| declared.stream_id != *stream)
            {
                expected_versions.push(expected(*stream, self.stream_version(*stream)));
            }
        }
        let command = self.command();
        let recorded_at = self.clock.now_micros();
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions,
                events: events
                    .into_iter()
                    .map(|(stream_id, event_id, event)| RecordedDomainEvent {
                        header: EventHeader {
                            schema_version: 1,
                            event_id,
                            causation_id: command,
                            correlation_id: command,
                            actor: human(OWNER).actor,
                            recorded_at,
                            stream_id,
                            payload: canonicalize(&event),
                        },
                        event,
                    })
                    .collect(),
                content_writes: content,
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "RawFixture".into(),
                        scope_marker: self.topic.to_string(),
                        key: command,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("raw fixture");
    }

    fn relay_service(&self) -> ClientRelayService {
        ClientRelayService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn relay_result(&self, viewer: u128) -> Result<ClientRelayWire, WorkbenchError> {
        self.relay_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
    }

    async fn relay(&self, viewer: u128) -> ClientRelayWire {
        self.relay_result(viewer).await.expect("S-11 read")
    }

    fn impact_service(&self) -> ImpactReviewService {
        ImpactReviewService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn review(&self, viewer: u128) -> ImpactReviewWire {
        self.impact_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("S-09 read")
            .0
    }

    fn understanding_service(&self) -> TopicUnderstandingService {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
            None,
        )
    }

    /// The viewer's S-07 checks: whether each carries an invalidation record
    /// and its invalidation reasons.
    async fn checks(&self, viewer: u128) -> Vec<(bool, Vec<String>)> {
        self.understanding_service()
            .read(id(viewer), self.topic)
            .await
            .expect("S-07 read")
            .my_checks
            .into_iter()
            .map(|check| (check.invalidation.is_some(), check.invalidation_reasons))
            .collect()
    }

    fn agreement_service(&self) -> TopicAgreementService {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// The viewer's S-08 context-change reasons and material change count.
    async fn decision_reasons(&self, viewer: u128) -> (Vec<String>, usize) {
        let change = self
            .agreement_service()
            .read(id(viewer), self.topic)
            .await
            .expect("S-08 read")
            .context_change
            .expect("the statements are no longer current");
        (change.reasons, change.changes.len())
    }

    fn official_service(&self) -> OfficialContentService {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// The causes of the newest reconsideration: topic version, sentence and
    /// whether the cause opened it.
    async fn reconsideration_causes(&self, viewer: u128) -> Vec<(u64, String, bool)> {
        self.official_service()
            .official_content(id(viewer), self.topic)
            .await
            .expect("official content")
            .0
            .reconsiderations[0]
            .causes
            .iter()
            .map(|cause| (cause.topic_version, cause.text.clone(), cause.opened))
            .collect()
    }

    async fn execution_state(&self, viewer: u128) -> ExecutionStateWire {
        ExecutionService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(viewer), self.topic)
        .await
        .expect("executions")
        .0
        .executions[0]
            .state
    }

    /// Every read a member opens beside S-09 and S-11, as JSON.
    async fn other_reads(&self, viewer: u128) -> Vec<String> {
        let workbench = TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        );
        vec![
            serde_json::to_string(&workbench.read(id(viewer), self.topic).await.unwrap()).unwrap(),
            serde_json::to_string(
                &self
                    .understanding_service()
                    .read(id(viewer), self.topic)
                    .await
                    .unwrap(),
            )
            .unwrap(),
            serde_json::to_string(
                &self
                    .agreement_service()
                    .read(id(viewer), self.topic)
                    .await
                    .unwrap(),
            )
            .unwrap(),
            serde_json::to_string(
                &self
                    .official_service()
                    .read_reflected(id(viewer), self.topic)
                    .await
                    .unwrap()
                    .0,
            )
            .unwrap(),
        ]
    }

    /// The topic claims and the materials `viewer` may see: the only ids an
    /// S-09 read may carry.
    fn allowed_ids(&self, viewer: u128) -> BTreeSet<Uuid> {
        self.store
            .events()
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::ClaimRecorded(event) if event.topic_id == self.topic => {
                    Some(event.claim_id)
                }
                DomainEvent::MaterialRegistered(event)
                    if event.topic_id == self.topic
                        && (event.audience == MaterialAudience::TopicMembers
                            || event.registered_by == id(viewer)) =>
                {
                    Some(event.material_id)
                }
                _ => None,
            })
            .collect()
    }
}

#[tokio::test]
async fn a_marked_answer_advances_the_topic_and_takes_the_whole_reaction_in_one_batch() {
    let f = Fixture::official().await;
    let a = f.version().await;
    let relay = f.relay_stream();
    let decision = decision_stream_id(f.topic);
    let official = official_stream_id(f.topic);
    let execution = execution_stream_id(f.topic);
    let claim_stream = f.stream_version(f.claim_a);
    let decision_stream = f.stream_version(decision);
    let official_stream = f.stream_version(official);
    let execution_stream = f.stream_version(execution);
    let relay_version = f.stream_version(relay);
    assert_eq!(relay_version, 1, "question 1 only");
    // The request lists the decision before the claim.
    let marks = vec![f.decision_mark(), f.claim_mark(f.claim_a)];
    assert_eq!(
        marks,
        vec![
            ClientContextMark::Decision { version: 1 },
            ClientContextMark::Claim {
                id: f.claim_a,
                version: 1
            },
        ]
    );
    let request = f.request(marks.clone());
    let command = request.command_id;
    let recording = Recording::new(&f);
    let receipt = record_client_answer(&recording.ports(), &human(C), request)
        .await
        .unwrap();
    assert_eq!(
        (
            receipt.question,
            receipt.statement,
            receipt.context_topic_version
        ),
        (1, Some(1), Some(a + 1))
    );
    assert!(!receipt.cursor.is_empty());
    assert_eq!(
        recording.calls(),
        4,
        "one guard, one snapshot, one replay lookup, one commit"
    );
    assert_eq!(
        recording.snapshots(),
        1,
        "the reaction reads no second snapshot"
    );
    assert_eq!(recording.clock_reads(), 1, "one clock read");

    let batch = recording.batch();
    assert!(batch.topic_guard.is_none(), "no topic-wide guard");
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, a),
            expected(relay, relay_version),
            expected(f.claim_a, claim_stream),
            expected(decision, decision_stream),
            expected(official, official_stream),
            expected(execution, execution_stream),
        ],
        "topic, relay, the marked claim, the decision, then every reaction stream"
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    let events = &batch.events;
    let kinds: Vec<_> = events.iter().map(kind_of).collect();
    assert_eq!(
        kinds,
        vec!["statement", "advanced", "opened", "judgment requested"]
    );
    let statement_event = events[0].header.event_id;
    let recorded = recorded_statement(&events[0]).clone();
    assert_eq!(
        recorded,
        ClientStatementRecorded {
            statement: 1,
            statement_id: recorded.statement_id,
            topic_id: f.topic,
            topic_version: a,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: recorded.quote.clone(),
            speaker: recorded.speaker.clone(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            recorder: id(C),
            // Normalized: claims in record order, then the decision.
            changes: Some(vec![
                ClientContextTarget::Claim {
                    id: f.claim_a,
                    version: 1
                },
                ClientContextTarget::Decision {
                    id: decision,
                    version: 1
                },
            ]),
            supersedes: None,
        }
    );
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement {
            id: recorded.statement_id,
        },
        event_id: statement_event,
    };
    assert_eq!(
        context_cause(statement_event, &recorded),
        Some(cause.clone())
    );
    assert_eq!(
        events[1].event,
        DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
            schema_version: 1,
            topic_id: f.topic,
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: id(C),
        })
    );
    match &events[2].event {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            assert_eq!(opened.reconsideration, 1);
            assert_eq!(opened.causes, vec![cause.clone()]);
            assert_eq!(opened.topic_version, a + 1);
            assert_eq!(opened.official_version, 1);
        }
        other => panic!("the 5.8 opening comes third: {other:?}"),
    }
    match &events[3].event {
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) => {
            assert_eq!(requested.effect, JudgmentRequestEffect::Halted);
            assert_eq!(
                (
                    requested.topic_version,
                    requested.reconsideration,
                    requested.official_version
                ),
                (a + 1, 1, 1)
            );
        }
        other => panic!("the 5.9 freeze comes fourth: {other:?}"),
    }
    let streams: Vec<_> = events.iter().map(|event| event.header.stream_id).collect();
    assert_eq!(streams, vec![relay, f.topic, official, execution]);
    let causations: Vec<_> = events
        .iter()
        .map(|event| event.header.causation_id)
        .collect();
    assert_eq!(
        causations,
        vec![command, statement_event, statement_event, statement_event],
        "the command causes the statement; the statement causes every reaction"
    );
    for event in events {
        assert_eq!(event.header.correlation_id, command);
        assert_eq!(event.header.actor, human(C).actor);
        assert_eq!(event.header.recorded_at, f.clock.now_micros());
        assert_eq!(event.header.schema_version, 1);
    }
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (recorded.quote.clone(), QUOTE),
            (recorded.speaker.clone(), SPEAKER)
        ],
        "the targets are existing records, not new bodies"
    );
    // The statement id, the quote and speaker references, then one event id
    // per event in batch order.
    let mut minted = vec![
        Minted::Uuid(recorded.statement_id),
        Minted::Uuid(recorded.quote.content_id),
        Minted::Uuid(recorded.speaker.content_id),
    ];
    minted.extend(
        events
            .iter()
            .map(|event| Minted::Event(event.header.event_id)),
    );
    assert_eq!(recording.minted(), minted);
    assert_eq!(batch.idempotency.key, key(C, f.topic, command));
    assert_eq!(
        batch.idempotency.request_digest,
        marked_digest(f.topic, 1, &marks)
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([
            ("context_topic_version".to_string(), a + 1),
            ("question".to_string(), 1),
            ("statement".to_string(), 1),
        ])
    );

    // Topic +1, reconsideration 1 open, the execution halted; the claim and
    // the wording are not reviewed or revised by the mark.
    assert_eq!(f.version().await, a + 1);
    assert_eq!(f.openings(), 1);
    assert_eq!(f.execution_state(D).await, ExecutionStateWire::Halted);
    assert_eq!(f.stream_version(f.claim_a), claim_stream);
    assert_eq!(f.claim_version(f.claim_a), 1);
    assert_eq!(f.wording_version(), 1);
    assert_eq!(f.stream_version(decision), decision_stream);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_marked_answer_without_official_content_declares_the_official_stream_and_opens_nothing() {
    let f = Fixture::decided().await;
    let a = f.version().await;
    let marks = vec![f.claim_mark(f.claim_a)];
    let recording = Recording::new(&f);
    let receipt = record_client_answer(&recording.ports(), &human(C), f.request(marks))
        .await
        .unwrap();
    assert_eq!(receipt.context_topic_version, Some(a + 1));
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    // The 5.8 rule: the official stream is declared at 0 even without a
    // record, and no execution stream without an opening.
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, a),
            expected(f.relay_stream(), 1),
            expected(f.claim_a, f.stream_version(f.claim_a)),
            expected(official_stream_id(f.topic), 0),
        ]
    );
    let kinds: Vec<_> = batch.events.iter().map(kind_of).collect();
    assert_eq!(kinds, vec!["statement", "advanced"]);
    assert_eq!(f.version().await, a + 1);
    assert_eq!(f.openings(), 0);
    assert!(f.events_on(official_stream_id(f.topic)).is_empty());
    assert!(f.events_on(execution_stream_id(f.topic)).is_empty());
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn an_open_reconsideration_gathers_the_next_marked_answer_without_a_second_opening() {
    let f = Fixture::official().await;
    f.record_marked(C, vec![f.claim_mark(f.claim_a)]).await;
    let t1 = f.version().await;
    assert_eq!(f.openings(), 1);
    let execution_events = f.events_on(execution_stream_id(f.topic)).len();

    let recording = Recording::new(&f);
    let request = f.request(vec![f.invariant_mark()]);
    let receipt = record_client_answer(&recording.ports(), &human(D), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.statement, receipt.context_topic_version),
        (Some(2), Some(t1 + 1))
    );
    let batch = recording.batch();
    // An invariant lives on the topic stream; without an opening the
    // execution stream is not declared.
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, t1),
            expected(f.relay_stream(), 2),
            expected(
                official_stream_id(f.topic),
                f.stream_version(official_stream_id(f.topic))
            ),
        ]
    );
    let kinds: Vec<_> = batch.events.iter().map(kind_of).collect();
    assert_eq!(kinds, vec!["statement", "advanced"], "no second opening");
    assert_eq!(
        recorded_statement(&batch.events[0]).changes,
        Some(vec![ClientContextTarget::Invariant {
            id: f.invariant,
            version: 1
        }])
    );
    assert_eq!(f.openings(), 1);
    assert_eq!(
        f.events_on(execution_stream_id(f.topic)).len(),
        execution_events
    );
    // The new cause joins reconsideration 1's causes.
    let t2 = t1 + 1;
    for viewer in MEMBERS {
        assert_eq!(
            f.reconsideration_causes(viewer).await,
            vec![
                (t1, context_sentence(1, "yuna", t1), true),
                (t2, context_sentence(2, "dara", t2), false),
            ],
            "viewer {viewer}"
        );
    }
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn an_unmarked_answer_keeps_the_entry_one_batch_digest_receipt_and_reads() {
    let f = Fixture::official().await;
    let a = f.version().await;
    let official = f.stream_version(official_stream_id(f.topic));
    let rows = f.review(C).await.changes;
    let request = f.request(Vec::new());
    let command = request.command_id;
    let recording = Recording::new(&f);
    let receipt = record_client_answer(&recording.ports(), &human(C), request)
        .await
        .unwrap();
    assert_eq!(
        (
            receipt.question,
            receipt.statement,
            receipt.context_topic_version
        ),
        (1, Some(1), None)
    );
    assert_eq!(recording.calls(), 4);
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch.expected_versions,
        vec![expected(f.topic, a), expected(f.relay_stream(), 1)],
        "exactly the entry 1 streams"
    );
    assert_eq!(batch.events.len(), 1, "no advance, opening or freeze");
    assert_eq!(recorded_statement(&batch.events[0]).changes, None);
    assert_eq!(batch.events[0].header.causation_id, command);
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(
        batch.idempotency.request_digest,
        unmarked_digest(f.topic, 1),
        "the entry 1 digest"
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([("question".to_string(), 1), ("statement".to_string(), 1)])
    );
    assert_eq!(recording.minted().len(), 4, "the entry 1 ids only");

    assert_eq!(f.version().await, a, "the topic version is unchanged");
    assert_eq!(f.stream_version(official_stream_id(f.topic)), official);
    assert_eq!(f.openings(), 0);
    assert_eq!(f.execution_state(D).await, ExecutionStateWire::NotJudged);
    assert_eq!(f.review(C).await.changes, rows, "no S-09 row");
    let read = f.relay(D).await;
    let answer = &read.questions[0].answers[0];
    assert_eq!(answer.context_change, None);
    let json = serde_json::to_string(answer).unwrap();
    assert!(!json.contains("context_change"), "{json}");
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn marking_only_an_invariant_declares_no_claim_or_decision_stream() {
    let f = Fixture::new().await;
    f.revise_invariant(I_TEXT_2).await;
    assert_eq!(f.invariant_version(), 2);
    let a = f.version().await;
    let recording = Recording::new(&f);
    let receipt = record_client_answer(
        &recording.ports(),
        &human(C),
        f.request(vec![f.invariant_mark()]),
    )
    .await
    .unwrap();
    assert_eq!(receipt.context_topic_version, Some(a + 1));
    let batch = recording.batch();
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, a),
            expected(f.relay_stream(), 1),
            expected(official_stream_id(f.topic), 0),
        ]
    );
    assert_eq!(
        recorded_statement(&batch.events[0]).changes,
        Some(vec![ClientContextTarget::Invariant {
            id: f.invariant,
            version: 2
        }])
    );
    assert_eq!(f.invariant_version(), 2, "the mark revises nothing");
}

#[tokio::test]
async fn a_stale_marked_version_conflicts_and_writes_nothing() {
    // A claim reviewed after the screen was read.
    let f = Fixture::new().await;
    let stale = f.claim_mark(f.claim_a);
    f.review_claim(OWNER, f.claim_a, UNCERTAINTY, None).await;
    let count = f.store.event_count();
    assert_eq!(
        f.record(C, f.request(vec![stale])).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    // After a reload the current version records.
    let receipt = f.record_marked(C, vec![f.claim_mark(f.claim_a)]).await;
    assert_eq!(receipt.statement, Some(1));
    assert_eq!(
        f.statement(1).1.changes,
        Some(vec![ClientContextTarget::Claim {
            id: f.claim_a,
            version: 2
        }])
    );

    // An invariant revised after the screen was read.
    let f = Fixture::new().await;
    let stale = f.invariant_mark();
    f.revise_invariant(I_TEXT_2).await;
    let count = f.store.event_count();
    assert_eq!(
        f.record(C, f.request(vec![stale])).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);

    // A decision wording revised after the screen was read.
    let f = Fixture::decided().await;
    let stale = f.decision_mark();
    f.revise_decision().await;
    let count = f.store.event_count();
    assert_eq!(
        f.record(C, f.request(vec![f.claim_mark(f.claim_a), stale]))
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn unknown_foreign_private_and_mismatched_targets_read_alike_after_the_membership_check() {
    let store = Arc::new(MemoryCommitPort::default());
    let f = Fixture::in_store(store.clone(), 0, true).await;
    let other = Fixture::in_store(store, 1, true).await;
    let count = f.store.event_count();
    let random = id(0xDEAD_C0DE);
    let claim = |id: Uuid| ClientContextMark::Claim { id, version: 1 };
    let invariant = |id: Uuid| ClientContextMark::Invariant { id, version: 1 };
    let unknown = Err(invalid(NO_SUCH_TARGET));
    for marks in [
        vec![claim(random)],
        vec![invariant(random)],
        // Another topic's claim and invariant, known to C as a member there.
        vec![claim(other.claim_a)],
        vec![invariant(other.invariant)],
        // B's Only-me material is no target, whoever names it.
        vec![claim(f.material)],
        vec![invariant(f.material)],
        // A record of another kind.
        vec![claim(f.invariant)],
        vec![invariant(f.claim_a)],
        vec![claim(decision_stream_id(f.topic))],
        // No decision yet.
        vec![ClientContextMark::Decision { version: 1 }],
        // One unknown among known marks.
        vec![f.claim_mark(f.claim_a), claim(random)],
        // An unknown mark wins over a stale one.
        vec![
            ClientContextMark::Claim {
                id: f.claim_a,
                version: 9,
            },
            claim(random),
        ],
    ] {
        let recording = Recording::new(&f);
        let result =
            record_client_answer(&recording.ports(), &human(C), f.request(marks.clone())).await;
        assert_eq!(result, unknown, "{marks:?}");
        assert_eq!(
            recording.calls(),
            3,
            "judged after the guard, the snapshot and the replay lookup: {marks:?}"
        );
        assert_eq!(recording.committed(), 0);
        let text = format!("{result:?}");
        assert!(!text.contains(&f.material.to_string()), "{text}");
        assert!(!text.contains(&other.claim_a.to_string()), "{text}");
    }
    // B, who may see the material, gets the same answer.
    assert_eq!(
        f.record(B, f.request(vec![claim(f.material)])).await,
        unknown
    );
    assert_eq!(f.store.event_count(), count);

    // A non-member or a missing topic cannot tell real targets from unknown
    // ones.
    let outsider = f.record(OUTSIDER, f.request(vec![claim(random)])).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.record(OUTSIDER, f.request(vec![f.claim_mark(f.claim_a)]))
            .await,
        outsider
    );
    let mut missing = f.request(vec![f.claim_mark(f.claim_a)]);
    missing.topic_id = id(0xDEAD_BEEF);
    assert_eq!(f.record(C, missing).await, outsider);
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn count_duplicate_and_zero_version_checks_make_no_port_call() {
    let f = Fixture::decided().await;
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    let a = f.claim_mark(f.claim_a);
    let nine: Vec<_> = (0..9u128)
        .map(|n| ClientContextMark::Claim {
            id: id(0x900 + n),
            version: 1,
        })
        .collect();
    let zero_claim = ClientContextMark::Claim {
        id: f.claim_a,
        version: 0,
    };
    for (marks, message) in [
        (nine.clone(), TOO_MANY),
        // The count is judged before duplicates.
        (vec![a; 9], TOO_MANY),
        (vec![a, a], DUPLICATE),
        (
            vec![
                a,
                ClientContextMark::Claim {
                    id: f.claim_a,
                    version: 2,
                },
            ],
            DUPLICATE,
        ),
        (vec![f.invariant_mark(), f.invariant_mark()], DUPLICATE),
        (
            vec![
                ClientContextMark::Decision { version: 1 },
                ClientContextMark::Decision { version: 2 },
            ],
            DUPLICATE,
        ),
        // Duplicates are judged before version 0.
        (vec![zero_claim, zero_claim], DUPLICATE),
        (vec![zero_claim], NO_SUCH_TARGET),
        (
            vec![ClientContextMark::Invariant {
                id: f.invariant,
                version: 0,
            }],
            NO_SUCH_TARGET,
        ),
        (
            vec![ClientContextMark::Decision { version: 0 }],
            NO_SUCH_TARGET,
        ),
    ] {
        for who in [C, OUTSIDER] {
            assert_eq!(
                record_client_answer(&recording.ports(), &human(who), f.request(marks.clone()))
                    .await,
                Err(invalid(message)),
                "{who}: {marks:?}"
            );
        }
    }
    // The person check comes first.
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(C).to_string(), kind.clone());
        assert_eq!(
            record_client_answer(&recording.ports(), &ai, f.request(nine.clone())).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
    }
    assert_eq!(recording.calls(), 0, "no guard, read or write");
    assert_eq!(f.store.event_count(), count);

    // Eight distinct marks pass the input checks and are judged on the topic.
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_answer(&recording.ports(), &human(C), f.request(nine[..8].to_vec())).await,
        Err(invalid(NO_SUCH_TARGET))
    );
    assert_eq!(recording.calls(), 3, "guard, snapshot, replay lookup");
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn the_same_command_replays_its_receipt_and_a_different_mark_conflicts() {
    let f = Fixture::official().await;
    let a = f.version().await;
    let request = f.request(vec![f.claim_mark(f.claim_a), f.decision_mark()]);
    let first = f.record(C, request.clone()).await.unwrap();
    assert_eq!(first.context_topic_version, Some(a + 1));
    let count = f.store.event_count();

    // The response was lost: resubmitting the exact request gets the first
    // receipt and the topic advanced once.
    assert_eq!(f.record(C, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count, "the replay adds nothing");
    assert_eq!(f.version().await, a + 1);
    assert_eq!(f.relay(OWNER).await.questions[0].answers.len(), 1);

    // The same command id with other marks, another order or no marks.
    for changes in [
        vec![f.claim_mark(f.claim_a)],
        vec![f.decision_mark(), f.claim_mark(f.claim_a)],
        vec![
            f.claim_mark(f.claim_a),
            f.decision_mark(),
            f.invariant_mark(),
        ],
        Vec::new(),
    ] {
        let mut changed = request.clone();
        changed.changes = changes.clone();
        assert_eq!(
            f.record(C, changed).await,
            Err(WorkbenchError::Conflict),
            "{changes:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);

    // A later review of the marked claim does not undo the replay.
    f.review_claim(OWNER, f.claim_a, UNCERTAINTY, None).await;
    let count = f.store.event_count();
    assert_eq!(f.record(C, request.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count);

    // A person removed from the topic gets no replay.
    f.remove(C).await;
    let count = f.store.event_count();
    assert_eq!(f.record(C, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.openings(), 1);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_review_of_the_marked_claim_between_snapshot_and_commit_conflicts() {
    let f = Arc::new(Fixture::new().await);
    let a = f.version().await;
    let request = f.request(vec![f.claim_mark(f.claim_a)]);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.record(C, pending_request).await });
    hold.wait_held().await;
    f.review_claim(OWNER, f.claim_a, UNCERTAINTY, None).await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.events_on(f.relay_stream()).len(), 1, "question 1 only");
    // Judged again, the marked version is stale.
    assert_eq!(f.record(C, request).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.version().await, a);
}

#[tokio::test]
async fn an_officialization_between_snapshot_and_commit_conflicts_the_marked_answer() {
    let f = Arc::new(Fixture::decided().await);
    let request = f.request(vec![f.claim_mark(f.claim_a)]);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.record(C, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.officialize(B).await.unwrap(), 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.openings(), 0);
    // The same command, judged on a new snapshot, now opens reconsideration.
    let receipt = f.record(C, request).await.unwrap();
    assert_eq!(receipt.statement, Some(1));
    assert_eq!(f.openings(), 1);
    assert_causes_open_reconsideration(&f.store);
}

/// A write that lands between a marked answer's snapshot and its commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Between {
    /// The marked decision's wording is revised.
    DecisionRevision,
    /// Another execution is registered while the answer opens
    /// reconsideration.
    ExecutionRegistration,
    /// Another relay record is kept.
    RelayWrite,
}

#[tokio::test]
async fn a_wording_revision_execution_registration_or_relay_write_conflicts_the_marked_answer() {
    for between in [
        Between::DecisionRevision,
        Between::ExecutionRegistration,
        Between::RelayWrite,
    ] {
        let f = Arc::new(Fixture::official().await);
        let marks = match between {
            Between::DecisionRevision => vec![f.decision_mark()],
            _ => vec![f.claim_mark(f.claim_a)],
        };
        let request = f.request(marks);
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move { writer.record(C, request).await });
        hold.wait_held().await;
        match between {
            Between::DecisionRevision => f.revise_decision().await,
            Between::ExecutionRegistration => f.register(Reversibility::Reversible).await,
            Between::RelayWrite => f.pose(D, "Who signs off for legal?").await,
        }
        let count = f.store.event_count();
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "{between:?}"
        );
        assert_eq!(f.store.event_count(), count, "{between:?}");
        assert_eq!(f.openings(), 0, "{between:?}");
        assert_causes_open_reconsideration(&f.store);
    }
}

#[tokio::test]
async fn writes_to_unmarked_records_commit_beside_answers() {
    // An unmarked answer and a review of claim A.
    let f = Arc::new(Fixture::new().await);
    let request = f.request(Vec::new());
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.record(C, request).await });
    hold.wait_held().await;
    f.review_claim(OWNER, f.claim_a, UNCERTAINTY, None).await;
    hold.release();
    assert_eq!(pending.await.unwrap().unwrap().statement, Some(1));

    // An answer marking A and a review of claim B.
    let request = f.request(vec![f.claim_mark(f.claim_a)]);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.record(C, request).await });
    hold.wait_held().await;
    f.review_claim(B, f.claim_b, CONDITIONAL, Some("Ask the finance lead"))
        .await;
    hold.release();
    let receipt = pending.await.unwrap().unwrap();
    assert_eq!(receipt.statement, Some(2));
    assert!(receipt.context_topic_version.is_some());
    assert_eq!(f.claim_version(f.claim_b), 2);
}

#[tokio::test]
async fn every_failed_commit_stage_rolls_back_the_marked_answer_and_the_retry_commits_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::official().await;
        let count = f.store.event_count();
        let version = f.version().await;
        let marks = vec![f.claim_mark(f.claim_a), f.decision_mark()];
        let request = f.request(marks.clone());
        let recording = Recording::new(&f);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            record_client_answer(&recording.ports(), &human(C), request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        let failed = recording.batch();
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        for declared in &failed.expected_versions {
            assert_eq!(
                f.stream_version(declared.stream_id),
                declared.version,
                "{stage:?}: {declared:?}"
            );
        }
        for write in &failed.content_writes {
            assert!(
                !matches!(f.store.get(&write.reference).await, Ok(Some(_))),
                "{stage:?}: no body"
            );
        }
        assert_eq!(f.openings(), 0, "{stage:?}");
        assert_eq!(f.execution_state(D).await, ExecutionStateWire::NotJudged);
        let stored = f
            .store
            .lookup_idempotent(
                &key(C, f.topic, request.command_id),
                marked_digest(f.topic, 1, &marks),
            )
            .await
            .unwrap();
        assert!(stored.is_none(), "{stage:?}: no receipt");

        // The retry commits all of it once; replaying it adds nothing.
        let receipt = f.record(C, request.clone()).await.unwrap();
        assert_eq!(
            (receipt.statement, receipt.context_topic_version),
            (Some(1), Some(version + 1)),
            "{stage:?}"
        );
        let committed = f.store.event_count();
        assert_eq!(committed, count + 4, "{stage:?}");
        assert_eq!(f.record(C, request).await.unwrap(), receipt, "{stage:?}");
        assert_eq!(f.store.event_count(), committed, "{stage:?}: the replay");
        assert_eq!(f.openings(), 1);
        assert_eq!(f.execution_state(D).await, ExecutionStateWire::Halted);
        assert_causes_open_reconsideration(&f.store);
    }
}

#[tokio::test]
async fn the_marked_statement_reads_as_one_sentence_on_s07_s08_and_the_reconsideration() {
    let f = Fixture::official().await;
    f.record_marked(C, vec![f.claim_mark(f.claim_a), f.decision_mark()])
        .await;
    let t = f.version().await;
    let (statement_event, statement) = f.statement(1);
    let sentence = context_sentence(1, "yuna", t);

    // S-07: the owner's check is no longer current, with the sentence and
    // without an invalidation record.
    let checks = f.checks(OWNER).await;
    assert!(!checks.is_empty());
    assert!(
        checks.iter().all(|(invalidated, _)| !invalidated),
        "no alignment invalidation record: {checks:?}"
    );
    assert!(
        checks
            .iter()
            .any(|(_, reasons)| *reasons == [sentence.clone()]),
        "{checks:?}"
    );
    // S-08: the same sentence, no material context change.
    for viewer in [OWNER, B] {
        assert_eq!(
            f.decision_reasons(viewer).await,
            (vec![sentence.clone()], 0),
            "viewer {viewer}"
        );
    }
    // 5.8: the reconsideration opened with exactly this cause.
    for viewer in MEMBERS {
        assert_eq!(
            f.reconsideration_causes(viewer).await,
            vec![(t, sentence.clone(), true)],
            "viewer {viewer}"
        );
    }
    // No read carries the statement, its event, its words or the cause
    // vocabulary.
    for viewer in MEMBERS {
        for read in f.other_reads(viewer).await {
            for secret in [
                statement.statement_id.to_string(),
                statement_event.to_string(),
                QUOTE.to_string(),
                SPEAKER.to_string(),
                "ClientStatement".to_string(),
            ] {
                assert!(
                    !read.contains(&secret),
                    "viewer {viewer}: {secret} in {read}"
                );
            }
        }
    }
}

#[tokio::test]
async fn a_removed_recorder_reads_as_a_former_member_and_a_removed_member_reads_nothing() {
    let f = Fixture::decided().await;
    f.record_marked(C, vec![f.claim_mark(f.claim_a)]).await;
    let t = f.version().await;
    f.remove(C).await;
    let sentence = context_sentence(1, FORMER, t);
    assert!(
        f.checks(OWNER)
            .await
            .iter()
            .any(|(_, reasons)| reasons.contains(&sentence)),
        "the cause stays specific for current members"
    );
    assert!(f.decision_reasons(B).await.0.contains(&sentence));
    let row = f
        .review(D)
        .await
        .changes
        .into_iter()
        .find(|change| change.topic_version == t)
        .expect("the statement row");
    assert_eq!(
        row.client_statement.expect("client statement").recorder,
        FORMER
    );
    // The removed recorder reads no screen at all.
    assert_eq!(f.relay_result(C).await, Err(WorkbenchError::NotFound));
    assert!(matches!(
        f.impact_service().read_reflected(id(C), f.topic).await,
        Err(WorkbenchError::NotFound)
    ));
    assert!(matches!(
        f.understanding_service().read(id(C), f.topic).await,
        Err(WorkbenchError::NotFound)
    ));
    assert!(matches!(
        f.agreement_service().read(id(C), f.topic).await,
        Err(WorkbenchError::NotFound)
    ));
}

/// Which part of an injected client-statement carrier is forged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forgery {
    /// A marked relay-stream statement and its exact carrier: the control.
    None,
    /// The carrier names an event that is no statement.
    EventId,
    /// The marked statement is recorded off the relay stream.
    Stream,
    /// The carrier names another statement id.
    StatementId,
    /// The carrier names another topic's marked statement.
    OtherTopic,
    /// The carrier names an unmarked statement.
    Unmarked,
}

#[tokio::test]
async fn forged_client_statement_carriers_read_as_the_generic_sentence_and_unverified_rows() {
    for forgery in [
        Forgery::None,
        Forgery::EventId,
        Forgery::Stream,
        Forgery::StatementId,
        Forgery::OtherTopic,
        Forgery::Unmarked,
    ] {
        let store = Arc::new(MemoryCommitPort::default());
        let f = Fixture::in_store(store.clone(), 0, true).await;
        f.decide(Vec::new()).await;
        f.record_marked(C, Vec::new()).await;
        let (unmarked_event, unmarked) = f.statement(1);
        let (event_id, statement_id) = match forgery {
            Forgery::OtherTopic => {
                let other = Fixture::in_store(store.clone(), 1, true).await;
                other
                    .record_marked(C, vec![other.claim_mark(other.claim_a)])
                    .await;
                let (event_id, statement) = other.statement(1);
                (event_id, statement.statement_id)
            }
            Forgery::Unmarked => (unmarked_event, unmarked.statement_id),
            _ => {
                let statement_id = id(0x5A7E_0002);
                let event_id = f.ids_event();
                let quote = ContentRef {
                    content_id: id(0xC0_7E01),
                    version: 1,
                };
                let speaker = ContentRef {
                    content_id: id(0xC0_7E02),
                    version: 1,
                };
                let stream = if forgery == Forgery::Stream {
                    id(0x57AE_A111)
                } else {
                    f.relay_stream()
                };
                f.inject(
                    vec![(
                        stream,
                        event_id,
                        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(
                            ClientStatementRecorded {
                                statement: 2,
                                statement_id,
                                topic_id: f.topic,
                                topic_version: f.version().await,
                                kind: ClientStatementKind::Answer { question: 1 },
                                quote: quote.clone(),
                                speaker: speaker.clone(),
                                channel: ClientChannel::Call,
                                source_time_micros: YESTERDAY,
                                recorder: id(C),
                                changes: Some(vec![ClientContextTarget::Claim {
                                    id: f.claim_a,
                                    version: 1,
                                }]),
                                supersedes: None,
                            },
                        )),
                    )],
                    vec![
                        ContentWrite {
                            reference: quote,
                            body: QUOTE.into(),
                        },
                        ContentWrite {
                            reference: speaker,
                            body: SPEAKER.into(),
                        },
                    ],
                )
                .await;
                (
                    if forgery == Forgery::EventId {
                        id(0xE7E7)
                    } else {
                        event_id
                    },
                    if forgery == Forgery::StatementId {
                        id(0x5A7E_0099)
                    } else {
                        statement_id
                    },
                )
            }
        };
        let carrier = f.ids_event();
        f.inject(
            vec![(
                f.topic,
                carrier,
                DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                    schema_version: 1,
                    topic_id: f.topic,
                    material_id: None,
                    material_version: None,
                    cause: Some(ChangeCause {
                        kind: ChangeCauseKind::ClientStatementRecorded,
                        target: ChangeTarget::ClientStatement { id: statement_id },
                        event_id,
                    }),
                    advanced_by: id(C),
                }),
            )],
            Vec::new(),
        )
        .await;
        let t = f.version().await;
        let specific = forgery == Forgery::None;
        let reasons = if specific {
            vec![context_sentence(2, "yuna", t)]
        } else {
            vec![GENERIC.to_string()]
        };
        let checks = f.checks(OWNER).await;
        assert!(
            checks.iter().any(|(_, found)| *found == reasons),
            "{forgery:?}: {checks:?}"
        );
        assert!(checks.iter().all(|(invalidated, _)| !invalidated));
        assert_eq!(
            f.decision_reasons(B).await,
            (reasons.clone(), 0),
            "{forgery:?}"
        );
        for viewer in MEMBERS {
            let review = f.review(viewer).await;
            let row = &review.changes[0];
            assert_eq!(row.topic_version, t, "{forgery:?}");
            if specific {
                assert_eq!(
                    row.kinds,
                    vec![ImpactCauseKindWire::ClientStatementRecorded]
                );
                assert_eq!(row.causes, vec![row_sentence(2, 1)]);
                assert!(row.client_statement.is_some());
                let claims: Vec<_> = row.claims.iter().map(|claim| claim.claim_id).collect();
                assert_eq!(claims, vec![f.claim_a]);
            } else {
                assert_eq!(
                    row.kinds,
                    vec![ImpactCauseKindWire::Unverified],
                    "{forgery:?}"
                );
                assert_eq!(row.causes, vec![unverified(t)], "{forgery:?}");
                assert_eq!(row.client_statement, None, "{forgery:?}");
                assert!(row.claims.is_empty(), "{forgery:?}");
            }
            let json = serde_json::to_string(&review).unwrap();
            assert!(
                uuids(&json).is_subset(&f.allowed_ids(viewer)),
                "{forgery:?} viewer {viewer}: {json}"
            );
        }
    }
}

#[tokio::test]
async fn a_marked_premise_claim_records_no_premise_change_and_leaves_the_decision_undetermined() {
    let f = Fixture::new().await;
    f.decide(vec![f.claim_a]).await;
    let recording = Recording::new(&f);
    record_client_answer(
        &recording.ports(),
        &human(C),
        f.request(vec![f.claim_mark(f.claim_a)]),
    )
    .await
    .unwrap();
    let t = f.version().await;
    let kinds: Vec<_> = recording.batch().events.iter().map(kind_of).collect();
    assert_eq!(kinds, vec!["statement", "advanced"], "no premise advance");
    assert!(
        !f.store.events().iter().any(|recorded| matches!(
            &recorded.event,
            DomainEvent::TopicContextAdvanced(event)
                if event.cause.as_ref().is_some_and(|cause| cause.kind == ChangeCauseKind::PremiseChanged)
        ) || matches!(recorded.event, DomainEvent::AlignmentInvalidated(_))),
        "no premise change and no alignment invalidation"
    );
    let row = f
        .review(B)
        .await
        .changes
        .into_iter()
        .find(|change| change.topic_version == t)
        .expect("the statement row");
    assert_eq!(
        row.kinds,
        vec![ImpactCauseKindWire::ClientStatementRecorded]
    );
    let decision = row.decision.expect("the decision part");
    assert!(!decision.determined);
    assert!(decision.premise_changes.is_empty());
    assert_eq!(f.claim_version(f.claim_a), 1, "the premise is not reviewed");
}

#[tokio::test]
async fn ai_outputs_never_go_stale_from_a_client_statement() {
    let f = Fixture::new().await;
    approve_data_processing(
        f.store.as_ref(),
        f.ids.as_ref(),
        f.clock.as_ref(),
        &human(OWNER),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "gpt-6-luna".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id: id(OWNER),
            criteria: Default::default(),
            approved_topic_ids: vec![f.topic],
        },
        f.command(),
    )
    .await
    .expect("approval");
    let session = open_ai_session(
        f.store.as_ref(),
        f.store.as_ref(),
        f.ids.as_ref(),
        f.clock.as_ref(),
        &human(OWNER),
        f.topic,
        Some(10),
    )
    .await
    .expect("session")
    .session_id;
    let model = Model::default();
    ask_question(
        &AiSessionModelPorts {
            commit: f.store.as_ref(),
            reader: f.store.as_ref(),
            workbench: f.store.as_ref(),
            content: f.store.as_ref(),
            model: &model,
            ids: f.ids.as_ref(),
            clock: f.clock.as_ref(),
        },
        &human(OWNER),
        AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: session,
            command_id: f.command(),
            question: "Who signs off on the pilot?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12000),
        },
    )
    .await
    .expect("answer");
    assert!(
        model.prompts.lock()[0].contains(A_TEXT),
        "the answer drew on claim A"
    );
    let view = f
        .store
        .session_content(session)
        .await
        .unwrap()
        .expect("session view");
    let answer = view.turns[0].answer_ref.content_id;

    f.record_marked(C, vec![f.claim_mark(f.claim_a), f.invariant_mark()])
        .await;
    let statement_id = f.statement(1).1.statement_id;
    let impact = AiImpact::evaluate(id(OWNER), &f.snapshot().await, &view);
    assert!(impact.stale(answer).is_empty(), "the answer stays current");
    for target in [
        ChangeTarget::ClientStatement { id: statement_id },
        ChangeTarget::Claim { id: f.claim_a },
        ChangeTarget::Invariant { id: f.invariant },
    ] {
        assert!(
            impact.impacted_derivatives(&target).is_empty(),
            "{target:?}"
        );
    }
}

#[tokio::test]
async fn the_s09_row_quotes_the_statement_and_lists_only_the_marked_claims() {
    let f = Fixture::decided().await;
    let a = f.version().await;
    f.record_marked(
        C,
        vec![
            f.decision_mark(),
            f.invariant_mark(),
            f.claim_mark(f.claim_a),
        ],
    )
    .await;
    let t1 = a + 1;
    f.record_marked(D, vec![f.claim_mark(f.claim_b)]).await;
    let t2 = t1 + 1;
    // B reviews B after the second statement; A stays unreviewed.
    f.review_claim(B, f.claim_b, CONDITIONAL, Some("Ask the finance lead"))
        .await;
    let secrets: Vec<String> = [f.statement(1), f.statement(2)]
        .iter()
        .flat_map(|(event_id, statement)| {
            [
                event_id.to_string(),
                statement.statement_id.to_string(),
                statement.quote.content_id.to_string(),
                statement.speaker.content_id.to_string(),
            ]
        })
        .chain([f.material.to_string(), PRIVATE_TITLE.to_string()])
        .collect();

    let reference = shared(f.review(D).await);
    for viewer in MEMBERS {
        let review = f.review(viewer).await;
        let json = serde_json::to_string(&review).unwrap();
        assert!(
            uuids(&json).is_subset(&f.allowed_ids(viewer)),
            "viewer {viewer}: {json}"
        );
        for secret in &secrets {
            assert!(!json.contains(secret), "viewer {viewer}: {secret}");
        }
        assert_eq!(shared(review.clone()), reference, "viewer {viewer}");

        let rows: Vec<_> = review
            .changes
            .iter()
            .map(|change| change.topic_version)
            .collect();
        assert_eq!(rows, vec![t2, t1], "newest first, one row per statement");
        let first = &review.changes[1];
        assert_eq!(
            first.kinds,
            vec![ImpactCauseKindWire::ClientStatementRecorded]
        );
        assert_eq!(first.causes, vec![row_sentence(1, 1)]);
        assert_eq!(first.reason, None, "the client's words are no reason");
        assert_eq!(first.changed_by, None, "the recorder is no changer");
        assert_eq!(first.material_id, None);
        assert_eq!(first.scope_objection, None);
        assert_eq!(
            first.client_statement,
            Some(ImpactClientStatementWire {
                statement: 1,
                kind: ClientStatementKindWire::Answer,
                question: Some(1),
                quote: QUOTE.into(),
                speaker: SPEAKER.into(),
                channel: ClientChannelWire::Meeting,
                source_time_micros: YESTERDAY,
                recorder: "yuna".into(),
                topic_version: a,
                recorded_at_micros: f.clock.now_micros(),
                targets: vec![
                    target(ClientContextTargetKindWire::Claim, 1, A_TEXT),
                    target(ClientContextTargetKindWire::Invariant, 1, I_TEXT),
                    target(ClientContextTargetKindWire::Decision, 1, WORDING),
                ],
                revision: None,
            }),
            "viewer {viewer}"
        );
        // Only the marked claim, still to be reviewed.
        assert_eq!(
            first.claims,
            vec![ImpactClaimWire {
                claim_id: f.claim_a,
                claim: A_TEXT.into(),
                state: CONDITIONAL.into(),
                previous_state: None,
                role: ImpactClaimRoleWire::ChangedByClientStatement,
                review: ImpactClaimReviewWire::ReviewNeeded,
            }],
            "viewer {viewer}"
        );
        let decision = first.decision.as_ref().expect("the decision part");
        assert!(!decision.determined, "no premise hit decides the impact");

        let second = &review.changes[0];
        assert_eq!(second.causes, vec![row_sentence(2, 1)]);
        assert_eq!(
            second
                .client_statement
                .as_ref()
                .map(|statement| (statement.recorder.as_str(), statement.topic_version)),
            Some(("dara", t1))
        );
        assert_eq!(
            second.claims,
            vec![ImpactClaimWire {
                claim_id: f.claim_b,
                claim: B_TEXT.into(),
                state: CONDITIONAL.into(),
                previous_state: None,
                role: ImpactClaimRoleWire::ChangedByClientStatement,
                review: ImpactClaimReviewWire::ReviewedSince,
            }],
            "viewer {viewer}"
        );
    }
}

#[tokio::test]
async fn the_s09_row_joins_the_opened_reconsideration_and_the_halted_execution() {
    let f = Fixture::official().await;
    f.record_marked(C, vec![f.claim_mark(f.claim_a), f.decision_mark()])
        .await;
    let t = f.version().await;
    for viewer in MEMBERS {
        let review = f.review(viewer).await;
        let row = &review.changes[0];
        assert_eq!(row.topic_version, t);
        assert_eq!(
            row.kinds,
            vec![ImpactCauseKindWire::ClientStatementRecorded]
        );
        let official = row.official.as_ref().expect("official part");
        assert_eq!(official.official_version, 1);
        let reconsideration = official.reconsideration.as_ref().expect("reconsideration");
        assert_eq!(
            (
                reconsideration.reconsideration,
                reconsideration.opened_by_this_change
            ),
            (1, true),
            "viewer {viewer}"
        );
        assert_eq!(row.executions.len(), 1);
        assert_eq!(row.executions[0].state, ExecutionStateWire::Halted);
    }
}

#[tokio::test]
async fn the_s11_read_offers_every_member_the_same_candidates_and_shows_the_marked_versions() {
    let f = Fixture::decided().await;
    let candidates = ClientContextCandidatesWire {
        claims: vec![
            ClientClaimCandidateWire {
                claim_id: f.claim_a,
                version: 1,
                text: A_TEXT.into(),
                state: CONDITIONAL.into(),
            },
            ClientClaimCandidateWire {
                claim_id: f.claim_b,
                version: 1,
                text: B_TEXT.into(),
                state: UNCERTAINTY.into(),
            },
        ],
        invariants: vec![ClientInvariantCandidateWire {
            invariant_id: f.invariant,
            version: 1,
            text: I_TEXT.into(),
        }],
        decision: Some(ClientDecisionCandidateWire {
            wording_version: 1,
            text: WORDING.into(),
        }),
    };
    for viewer in MEMBERS {
        assert_eq!(
            f.relay(viewer).await.context_targets,
            candidates,
            "{viewer}"
        );
    }

    // Marked in mixed order, then the invariant and the wording move on.
    f.record_marked(
        C,
        vec![
            f.invariant_mark(),
            f.claim_mark(f.claim_a),
            f.decision_mark(),
        ],
    )
    .await;
    let t = f.version().await;
    f.revise_invariant(I_TEXT_2).await;
    f.revise_decision().await;
    f.record_marked(D, Vec::new()).await;

    let reference = normalized(f.relay(D).await);
    assert_eq!(
        reference.context_targets,
        ClientContextCandidatesWire {
            invariants: vec![ClientInvariantCandidateWire {
                invariant_id: f.invariant,
                version: 2,
                text: I_TEXT_2.into(),
            }],
            decision: Some(ClientDecisionCandidateWire {
                wording_version: 2,
                text: WORDING_2.into(),
            }),
            ..candidates.clone()
        },
        "the candidates are the current versions"
    );
    let answers = &reference.questions[0].answers;
    assert_eq!(answers.len(), 2);
    assert_eq!(
        answers[0].context_change,
        Some(ClientContextChangeWire {
            topic_version: t,
            targets: vec![
                target(ClientContextTargetKindWire::Claim, 1, A_TEXT),
                target(ClientContextTargetKindWire::Invariant, 1, I_TEXT),
                target(ClientContextTargetKindWire::Decision, 1, WORDING),
            ],
        }),
        "each marked record at the version it was marked"
    );
    assert_eq!(answers[1].context_change, None, "the unmarked answer");

    let allowed: BTreeSet<Uuid> = [f.claim_a, f.claim_b, f.invariant].into_iter().collect();
    for viewer in MEMBERS {
        let read = f.relay(viewer).await;
        let json = serde_json::to_string(&read).unwrap();
        assert!(uuids(&json).is_subset(&allowed), "viewer {viewer}: {json}");
        assert!(!json.contains(PRIVATE_TITLE), "viewer {viewer}");
        assert!(!json.contains(&f.material.to_string()), "viewer {viewer}");
        assert_eq!(normalized(read), reference, "viewer {viewer}");
    }
    assert_eq!(
        f.relay_result(OUTSIDER).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn the_s11_read_takes_one_snapshot_one_recheck_and_reads_each_body_once() {
    let f = Fixture::decided().await;
    f.record_marked(
        C,
        vec![
            f.claim_mark(f.claim_a),
            f.invariant_mark(),
            f.decision_mark(),
        ],
    )
    .await;
    let snapshot = f.snapshot().await;
    // Every body the read shows; the marked targets share the candidates'
    // references.
    let mut shown = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::ClaimRecorded(event) => {
                shown.insert((event.body.content_id, event.body.version));
            }
            DomainEvent::TopicInvariantProposed(event) => {
                shown.insert((event.statement.content_id, event.statement.version));
            }
            DomainEvent::DecisionProposed(event) => {
                shown.insert((event.wording.content_id, event.wording.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(event)) => {
                shown.insert((event.body.content_id, event.body.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => {
                shown.insert((event.quote.content_id, event.quote.version));
                shown.insert((event.speaker.content_id, event.speaker.version));
            }
            _ => {}
        }
    }
    assert_eq!(shown.len(), 7);

    let reads = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let service =
        ClientRelayService::new(reads.clone(), access.clone(), spy.clone(), f.clock.clone());
    let (read, _) = service.read_reflected(id(D), f.topic).await.unwrap();
    assert!(read.questions[0].answers[0].context_change.is_some());
    assert_eq!(reads.snapshots(), 1, "one snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    let seen = spy.reads.lock().clone();
    for reference in &shown {
        assert_eq!(
            seen.iter().filter(|read| *read == reference).count(),
            1,
            "{reference:?} read once"
        );
    }
    assert_eq!(
        seen.iter().collect::<BTreeSet<_>>().len(),
        seen.len(),
        "no body read twice: {seen:?}"
    );
}

#[tokio::test]
async fn long_candidates_are_excerpts_and_a_topic_without_records_omits_the_candidates() {
    let f = Fixture::new().await;
    let long = "a".repeat(170);
    let long_claim = f
        .workbench(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: long.clone(),
                form: "Claim".into(),
                state: UNCERTAINTY.into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await;
    let read = f.relay(C).await;
    let candidate = read
        .context_targets
        .claims
        .iter()
        .find(|candidate| candidate.claim_id == long_claim)
        .expect("the long claim");
    assert_eq!(candidate.text, format!("{}…", "a".repeat(160)));
    assert_eq!(read.context_targets.decision, None, "no decision yet");

    // Without claims, invariants or a decision the read keeps the entry 1
    // key set, and so does an unmarked answer.
    let bare = Fixture::in_store(Arc::new(MemoryCommitPort::default()), 0, false).await;
    bare.record_marked(C, Vec::new()).await;
    let read = bare.relay(D).await;
    assert_eq!(read.context_targets, ClientContextCandidatesWire::default());
    let json = serde_json::to_string(&read).unwrap();
    assert!(!json.contains("context_targets"), "{json}");
    assert!(!json.contains("context_change"), "{json}");
    // Any mark is unknown there.
    assert_eq!(
        bare.record(
            C,
            bare.request(vec![ClientContextMark::Decision { version: 1 }])
        )
        .await,
        Err(invalid(NO_SUCH_TARGET))
    );
}

#[tokio::test]
async fn another_topic_keeps_its_version_review_relay_and_official_state() {
    let store = Arc::new(MemoryCommitPort::default());
    let f = Fixture::in_store(store.clone(), 0, true).await;
    let other = Fixture::in_store(store, 1, true).await;
    for topic in [&f, &other] {
        topic.decide(Vec::new()).await;
        assert_eq!(topic.officialize(B).await.unwrap(), 1);
    }
    let version = other.version().await;
    let rows = other.review(C).await.changes;
    let relay = normalized(other.relay(C).await);
    let content = other
        .official_service()
        .official_content(id(C), other.topic)
        .await
        .unwrap()
        .0;

    f.record_marked(C, vec![f.claim_mark(f.claim_a), f.decision_mark()])
        .await;
    assert_eq!(f.openings(), 1);

    assert_eq!(other.version().await, version);
    assert_eq!(other.review(C).await.changes, rows);
    assert_eq!(normalized(other.relay(C).await), relay);
    assert_eq!(
        other
            .official_service()
            .official_content(id(C), other.topic)
            .await
            .unwrap()
            .0,
        content
    );
    assert_eq!(other.openings(), 0);
    assert_causes_open_reconsideration(&f.store);
}
