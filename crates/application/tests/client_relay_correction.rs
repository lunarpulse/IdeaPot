// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client statement corrections and later statements (epic 6 entry 5)
//! against the in-memory ledger. Only the member who recorded a client
//! statement corrects a transcription error, with a reason, as the
//! statement's next wording version; any current member records what the
//! client said later as a new statement of the same kind that supersedes an
//! earlier one. A statement related to the context (the topic advanced for
//! it, or a current interpretation cites it) advances the topic in the same
//! batch with the correction or the later statement as the cause and takes
//! the reconsideration reaction unchanged, declaring the citing claims'
//! streams; anything else declares the topic and relay streams only. The
//! person check and input validation make no port call; the recorder check
//! comes before the replay, the version and supersession checks after it.
//! A citing claim declares the relay stream, so neither side of a correction
//! and a citation slips past the other. S-11 shows current and earlier
//! wordings to every member alike; S-02 marks the claims whose cited
//! statement changed.

use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    approve_data_processing, ask_question, client_relay_stream_id, context_cause,
    correct_client_statement, execution_stream_id, handle_agreement, handle_membership,
    handle_open_topic, handle_understanding, handle_workbench, official_stream_id,
    officialize_decision, open_ai_session, pose_client_question, record_client_answer,
    record_client_opinion, register_execution, revision_cause,
    services::ai_impact::AiImpact,
    supersede_client_statement,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, AiSessionModelPorts, AiSessionReadPort,
    ApproveDataProcessing, AskQuestionRequest, ChangeTarget, ClientChannel, ClientContextMark,
    ClientCorrectionReceipt, ClientRelayEvent, ClientRelayService, ClientStatementCorrected,
    ClientStatementKind, ClientStatementRecorded, ClientSupersessionReceipt, ClockPort,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef, ContentStorePort,
    CorrectClientStatementRequest, DomainEvent, EventId, ExecutionEvent, ExpectedStreamVersion,
    IdPort, IdempotencyKey, MembershipAction, MembershipRequest, ModelAnswer, ModelError,
    ModelPort, ModelRequest, OfficialContentService, OfficializeDecisionRequest, OpenTopicRequest,
    PartialPerspective, PortError, PoseClientQuestionRequest, Principal, ReconsiderationEvent,
    RecordClientAnswerRequest, RecordClientOpinionRequest, RecordedDomainEvent,
    RegisterExecutionRequest, Reversibility, SupersedeClientStatementRequest, TopicAccessSnapshot,
    TopicAgreementService, TopicCommandPorts, TopicSnapshotGuard, TopicUnderstandingService,
    TopicWorkbenchService, UnderstandingReads, Uuid, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ClaimReviewNeedWire, ClaimWire, ClientAnswerWire, ClientChannelWire, ClientRelayWire,
    ClientStatementCitationWire, ClientSupersedesWire, ClientWordingWire, TopicWorkbenchWire,
    WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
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
const QUOTE_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientQuote,
};
const QUOTE_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientQuote,
};
const SPEAKER_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientSpeaker,
};
const REASON_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientCorrectionReason,
};
const REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientCorrectionReason,
};
const REASON_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ClientCorrectionReason,
    limit: 1000,
};
const DATE_FORMAT: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientSaidOn,
};
const SAID_AFTER: MessageCodeWire = MessageCodeWire::ClientSaidInFuture;
const TOO_MANY_MARKS: MessageCodeWire = MessageCodeWire::TooManyClientChanges;
const DUPLICATE_MARK: MessageCodeWire = MessageCodeWire::DuplicateClientChange;
const NO_SUCH_STATEMENT: MessageCodeWire = MessageCodeWire::NoSuchClientStatement;
const NOT_RECORDER: MessageCodeWire = MessageCodeWire::NotStatementRecorder;
const ALREADY_SUPERSEDED: MessageCodeWire = MessageCodeWire::StatementSuperseded;

const QUESTION: &str = "Does the pilot need the finance team's sign-off?";
const ANSWER: &str = "Yes. Finance signs off before any rollout.";
const ANSWER_FIXED: &str = "Yes. Finance signs off before every rollout.";
const ANSWER_LATER: &str = "No. Finance only needs to be told.";
const OPINION: &str = "Honestly, we would rather start with the call centre.";
const SPEAKER: &str = "Ms. Han, client PM";
const SPEAKER_FIXED: &str = "Ms. Hahn, client PM";
const REASON: &str = "The call recording says every rollout.";
const A_TEXT: &str = "The pilot needs the finance team's sign-off";
const A_CONDITION: &str = "Confirm with the finance lead";
const WORDING: &str = "Run the bounded pilot";
const P_TEXT: &str = "The client wants finance in the loop";
const Q_TEXT: &str = "Finance has a veto on the pilot";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAINTY: &str = "Uncertainty";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
/// 2023-11-13T00:00:00Z, the UTC midnight of the day before `NOW_MS`.
const YESTERDAY: i64 = 1_699_833_600_000_000;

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

fn cite(statement: u64, version: u64) -> ClientStatementCitationWire {
    ClientStatementCitationWire { statement, version }
}

fn correction_sentence(statement: u64, corrector: &str, version: u64, t: u64) -> String {
    format!(
        "Client statement {statement} corrected by {corrector} to wording v{version} changed the existing context at Topic v{t}."
    )
}

fn supersede_sentence(statement: u64, recorder: &str, supersedes: u64, t: u64) -> String {
    format!(
        "Client statement {statement} recorded by {recorder}, which supersedes client statement {supersedes}, changed the existing context at Topic v{t}."
    )
}

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn channel_code(channel: ClientChannel) -> u8 {
    match channel {
        ClientChannel::Meeting => 0,
        ClientChannel::Call => 1,
        ClientChannel::Email => 2,
        ClientChannel::Message => 3,
        ClientChannel::Other => 4,
    }
}

/// `client-correction-v1` over the trimmed request fields.
fn correction_digest(request: &CorrectClientStatementRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-correction-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.statement.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    lp(&mut hasher, request.quote.trim());
    lp(&mut hasher, request.speaker.trim());
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    lp(&mut hasher, request.reason.trim());
    hasher.finalize().into()
}

/// `client-supersede-v1` over the trimmed request fields, the mark count
/// always present.
fn supersede_digest(request: &SupersedeClientStatementRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-supersede-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.supersedes.to_be_bytes());
    lp(&mut hasher, request.quote.trim());
    lp(&mut hasher, request.speaker.trim());
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    hasher.update((request.changes.len() as u64).to_be_bytes());
    for mark in &request.changes {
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

fn stored_receipt(batch: &CommitBatch) -> BTreeMap<String, u64> {
    serde_json::from_slice(&batch.idempotency.result_bytes).expect("stored receipt")
}

fn corrected_event(recorded: &RecordedDomainEvent) -> &ClientStatementCorrected {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(event)) => event,
        other => panic!("not a correction: {other:?}"),
    }
}

fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
        other => panic!("not a client statement: {other:?}"),
    }
}

fn kind_of(recorded: &RecordedDomainEvent) -> &'static str {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(_)) => "corrected",
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(_)) => "statement",
        DomainEvent::TopicContextAdvanced(_) => "advanced",
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_)) => "opened",
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_)) => "judgment requested",
        other => panic!("unexpected event in a relay batch: {other:?}"),
    }
}

/// The S-11 read without its read time.
fn normalized(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read
}

/// Answer `statement` to question 1 on S-11.
fn answer_of(read: &ClientRelayWire, statement: u64) -> &ClientAnswerWire {
    read.questions
        .iter()
        .flat_map(|question| &question.answers)
        .find(|answer| answer.statement == statement)
        .expect("answer on S-11")
}

fn claim_of(read: &TopicWorkbenchWire, claim: Uuid) -> &ClaimWire {
    read.claims
        .iter()
        .find(|wire| wire.claim_id == claim)
        .expect("claim on S-02")
}

fn review_need(read: &TopicWorkbenchWire, claim: Uuid) -> Option<ClaimReviewNeedWire> {
    read.claim_review_need(claim_of(read, claim))
}

/// A claim of `state` interpreting `interprets`; a conditional assumption
/// states its condition.
fn record_claim(
    body: &str,
    state: &str,
    interprets: Vec<ClientStatementCitationWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: state.into(),
        evidence: Vec::new(),
        condition: (state == CONDITIONAL).then(|| A_CONDITION.into()),
        scope: None,
        review_result: None,
        interprets,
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
    Uuid,
    Event,
}

/// Delegates to the fixture's ids, keeping the kind of every id minted.
struct IdSpy {
    inner: Arc<FakeId>,
    minted: Mutex<Vec<Minted>>,
}

impl IdPort for IdSpy {
    fn next_event_id(&self) -> EventId {
        self.minted.lock().push(Minted::Event);
        self.inner.next_event_id()
    }

    fn next_uuid(&self) -> Uuid {
        self.minted.lock().push(Minted::Uuid);
        self.inner.next_uuid()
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

/// Delegates to the store, counting every port call (the guard, replay
/// lookups, snapshots, access checks and commits), keeping each batch, the
/// kind of every id minted and every clock read.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    snapshots: AtomicUsize,
    accesses: AtomicUsize,
    lookups: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
    ids: IdSpy,
    clock: ClockSpy,
}

impl Recording {
    fn new(f: &Fixture) -> Arc<Self> {
        Arc::new(Self {
            store: f.store.clone(),
            calls: AtomicUsize::new(0),
            snapshots: AtomicUsize::new(0),
            accesses: AtomicUsize::new(0),
            lookups: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
            ids: IdSpy {
                inner: f.ids.clone(),
                minted: Mutex::new(Vec::new()),
            },
            clock: ClockSpy {
                inner: f.clock.clone(),
                reads: AtomicUsize::new(0),
            },
        })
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

    fn lookups(&self) -> usize {
        self.lookups.load(Ordering::SeqCst)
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
        self.lookups.fetch_add(1, Ordering::SeqCst);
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

#[async_trait]
impl AccessReadPort for Recording {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.accesses.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.accesses.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshots(principal).await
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
/// related; the owner poses the key question and records claim A
/// (conditional). C keeps client question 1.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<FakeId>,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    key_question: Uuid,
    claim_a: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        Self::in_store(Arc::new(MemoryCommitPort::default()), 0).await
    }

    /// As `new`, with decision wording v1 agreed by the owner and B.
    async fn decided() -> Self {
        let f = Self::new().await;
        f.decide().await;
        f
    }

    /// As `decided`, officialized as version 1 by B with one irreversible
    /// execution registered.
    async fn official() -> Self {
        let f = Self::decided().await;
        f.officialize(B).await;
        f.register().await;
        f
    }

    async fn in_store(store: Arc<MemoryCommitPort>, lane: u64) -> Self {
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
            base: 0xC0FE_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
            key_question: Uuid::nil(),
            claim_a: Uuid::nil(),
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
        f.claim_a = f
            .workbench(OWNER, record_claim(A_TEXT, CONDITIONAL, Vec::new()))
            .await;
        f.pose(C, QUESTION).await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(self.base + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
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

    fn request(&self, action: WorkbenchActionWire) -> WorkbenchCommandWire {
        WorkbenchCommandWire {
            command_id: self.command(),
            topic_id: self.topic,
            action,
        }
    }

    async fn send(
        &self,
        who: u128,
        request: WorkbenchCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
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
            request,
        )
        .await
    }

    async fn workbench(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        let request = self.request(action);
        self.send(who, request)
            .await
            .expect("workbench command")
            .target_id
    }

    /// A review of `claim` at its current version, uncertain, with
    /// `interprets` as given.
    fn review_action(
        &self,
        claim: Uuid,
        interprets: Option<Vec<ClientStatementCitationWire>>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: self.claim_version(claim),
            condition: None,
            state: UNCERTAINTY.into(),
            evidence: Vec::new(),
            result: "Checked again".into(),
            interprets,
        }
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

    /// B proposes wording v1; the owner and B check their understanding and
    /// agree at the current topic version.
    async fn decide(&self) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises: Vec::new(),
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

    async fn officialize(&self, who: u128) {
        let official = officialize_decision(
            &self.ports(),
            &human(who),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: 1,
            },
        )
        .await
        .expect("officialized")
        .official_version;
        assert_eq!(official, 1);
    }

    /// B registers an irreversible execution of official version 1.
    async fn register(&self) {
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
                reversibility: Reversibility::Irreversible,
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

    /// An answer to question 1 said yesterday by email, marking `marks`.
    fn answer_request(
        &self,
        quote: &str,
        marks: Vec<ClientContextMark>,
    ) -> RecordClientAnswerRequest {
        RecordClientAnswerRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question: 1,
            quote: quote.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: marks,
        }
    }

    /// `who` records an answer to question 1 marking `marks` and returns its
    /// statement number.
    async fn answer(&self, who: u128, quote: &str, marks: Vec<ClientContextMark>) -> u64 {
        record_client_answer(
            &self.ports(),
            &human(who),
            self.answer_request(quote, marks),
        )
        .await
        .expect("answer recorded")
        .statement
        .expect("a statement")
    }

    /// A correction of `statement` seen at wording `version`: the fixed
    /// words and speaker, by call, with the reason.
    fn correct_request(&self, statement: u64, version: u64) -> CorrectClientStatementRequest {
        CorrectClientStatementRequest {
            topic_id: self.topic,
            command_id: self.command(),
            statement,
            version,
            quote: ANSWER_FIXED.into(),
            speaker: SPEAKER_FIXED.into(),
            channel: ClientChannel::Call,
            source_time_micros: YESTERDAY,
            reason: REASON.into(),
        }
    }

    async fn correct(
        &self,
        who: u128,
        request: CorrectClientStatementRequest,
    ) -> Result<ClientCorrectionReceipt, WorkbenchError> {
        correct_client_statement(&self.ports(), &human(who), request).await
    }

    /// What the client said later instead of `supersedes`, in a meeting
    /// yesterday, marking `marks`.
    fn supersede_request(
        &self,
        supersedes: u64,
        marks: Vec<ClientContextMark>,
    ) -> SupersedeClientStatementRequest {
        SupersedeClientStatementRequest {
            topic_id: self.topic,
            command_id: self.command(),
            supersedes,
            quote: ANSWER_LATER.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: marks,
        }
    }

    async fn supersede(
        &self,
        who: u128,
        request: SupersedeClientStatementRequest,
    ) -> Result<ClientSupersessionReceipt, WorkbenchError> {
        supersede_client_statement(&self.ports(), &human(who), request).await
    }

    /// The only guard a command on statement `number` may submit: the
    /// citation watch of that statement from the current ledger head, with no
    /// topic-wide, approval or deletion effect.
    async fn fence(&self, number: u64) -> TopicSnapshotGuard {
        TopicSnapshotGuard::statement_citations(
            self.topic,
            self.snapshot().await.access.authorization_position,
            BTreeSet::from([self.statement(number).1.statement_id]),
        )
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

    fn claim_mark(&self, claim: Uuid) -> ClientContextMark {
        ClientContextMark::Claim {
            id: claim,
            version: self.claim_version(claim),
        }
    }

    /// Statement `number`'s recording on the relay stream with its header
    /// event id.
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

    fn relay_service(&self) -> ClientRelayService {
        ClientRelayService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn relay(&self, viewer: u128) -> ClientRelayWire {
        self.relay_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("S-11 read")
            .0
    }

    /// The S-11 read of every member, which must be identical but for the
    /// read time.
    async fn relay_alike(&self) -> ClientRelayWire {
        let mut reads = Vec::new();
        for viewer in MEMBERS {
            reads.push(normalized(self.relay(viewer).await));
        }
        for read in &reads[1..] {
            assert_eq!(read, &reads[0], "every member reads S-11 alike");
        }
        reads.remove(0)
    }

    async fn s02(&self, viewer: u128) -> TopicWorkbenchWire {
        TopicWorkbenchService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-02 read")
    }

    /// The viewer's S-07 checks: whether each carries an invalidation record
    /// and its invalidation reasons.
    async fn checks(&self, viewer: u128) -> Vec<(bool, Vec<String>)> {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
            None,
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-07 read")
        .my_checks
        .into_iter()
        .map(|check| (check.invalidation.is_some(), check.invalidation_reasons))
        .collect()
    }

    /// The viewer's S-08 context-change reasons.
    async fn decision_reasons(&self, viewer: u128) -> Vec<String> {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-08 read")
        .context_change
        .expect("the statements are no longer current")
        .reasons
    }

    /// The causes of reconsideration 1: topic version, sentence and whether
    /// the cause opened it.
    async fn reconsideration_causes(&self, viewer: u128) -> Vec<(u64, String, bool)> {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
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
}

#[tokio::test]
async fn a_cited_answer_corrected_by_its_recorder_advances_opens_and_halts_in_one_batch() {
    let f = Fixture::official().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, CONDITIONAL, vec![cite(1, 1)]))
        .await;
    let q = f
        .workbench(B, record_claim(Q_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let a = f.version().await;
    let relay = f.relay_stream();
    let official = official_stream_id(f.topic);
    let execution = execution_stream_id(f.topic);
    let declared_before = vec![
        expected(f.topic, a),
        expected(relay, f.stream_version(relay)),
        expected(p, f.stream_version(p)),
        expected(q, f.stream_version(q)),
        expected(official, f.stream_version(official)),
        expected(execution, f.stream_version(execution)),
    ];
    let (recorded_event, recorded) = f.statement(1);
    let request = f.correct_request(1, 1);
    let command = request.command_id;
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    let receipt = correct_client_statement(&recording.ports(), &human(C), request.clone())
        .await
        .unwrap();
    assert_eq!(
        (
            receipt.statement,
            receipt.version,
            receipt.context_topic_version
        ),
        (1, 2, Some(a + 1))
    );
    assert!(!receipt.cursor.is_empty());
    assert_eq!(
        recording.calls(),
        4,
        "one guard, one snapshot, one replay lookup, one commit"
    );
    assert_eq!(recording.snapshots(), 1, "the reaction reads no snapshot");
    assert_eq!(recording.clock_reads(), 1, "one clock read");
    assert_eq!(
        recording.minted(),
        [
            Minted::Uuid,
            Minted::Uuid,
            Minted::Uuid,
            Minted::Event,
            Minted::Event,
            Minted::Event,
            Minted::Event
        ],
        "quote, speaker and reason references, then the event ids"
    );

    let batch = recording.batch();
    assert_eq!(
        batch.topic_guard,
        Some(fence),
        "only the corrected statement's citations are fenced"
    );
    assert_eq!(
        batch.expected_versions, declared_before,
        "topic, relay, each citing claim in record order, then the reaction streams"
    );
    let kinds: Vec<_> = batch.events.iter().map(kind_of).collect();
    assert_eq!(
        kinds,
        vec!["corrected", "advanced", "opened", "judgment requested"]
    );
    let first = batch.events[0].header.event_id;
    for (index, event) in batch.events.iter().enumerate() {
        let causation = if index == 0 { command } else { first };
        assert_eq!(event.header.causation_id, causation);
        assert_eq!(event.header.correlation_id, command);
        assert_eq!(event.header.actor, human(C).actor);
        assert_eq!(event.header.recorded_at, NOW_MS * 1_000);
    }
    let stream_of: Vec<_> = batch
        .events
        .iter()
        .map(|event| event.header.stream_id)
        .collect();
    assert_eq!(stream_of, vec![relay, f.topic, official, execution]);
    let corrected = corrected_event(&batch.events[0]).clone();
    assert_eq!(
        corrected,
        ClientStatementCorrected {
            statement: 1,
            statement_id: recorded.statement_id,
            topic_id: f.topic,
            topic_version: a,
            version: 2,
            quote: corrected.quote.clone(),
            speaker: corrected.speaker.clone(),
            channel: ClientChannel::Call,
            source_time_micros: YESTERDAY,
            reason: corrected.reason.clone(),
            corrected_by: id(C),
        }
    );
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (corrected.quote.clone(), ANSWER_FIXED),
            (corrected.speaker.clone(), SPEAKER_FIXED),
            (corrected.reason.clone(), REASON),
        ]
    );
    let cause = revision_cause(first, recorded.statement_id);
    assert_eq!(
        cause.target,
        ChangeTarget::ClientStatement {
            id: recorded.statement_id
        }
    );
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("an advance");
    };
    assert_eq!(advanced.cause, Some(cause.clone()));
    assert_eq!(
        (advanced.material_id, advanced.material_version),
        (None, None)
    );
    let DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) =
        &batch.events[2].event
    else {
        panic!("an opening");
    };
    assert_eq!(
        (opened.topic_version, opened.causes.clone()),
        (a + 1, vec![cause])
    );
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(C),
            command_type: "CorrectClientStatement".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        correction_digest(&request)
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([
            ("statement".to_string(), 1),
            ("version".to_string(), 2),
            ("context_topic_version".to_string(), a + 1),
        ])
    );
    // The recording event is never rewritten.
    assert_eq!(f.statement(1), (recorded_event, recorded.clone()));
    assert_eq!(f.version().await, a + 1);
    assert_eq!(f.openings(), 1);
    assert_causes_open_reconsideration(&f.store);

    // The same sentence on S-07, S-08 and reconsideration 1; no words of the
    // client or reason in it.
    let sentence = correction_sentence(1, "yuna", 2, a + 1);
    let checks = f.checks(OWNER).await;
    assert!(
        checks
            .iter()
            .any(|(_, reasons)| *reasons == [sentence.clone()]),
        "{checks:?}"
    );
    for viewer in [OWNER, B] {
        assert_eq!(f.decision_reasons(viewer).await, vec![sentence.clone()]);
    }
    for viewer in MEMBERS {
        assert_eq!(
            f.reconsideration_causes(viewer).await,
            vec![(a + 1, sentence.clone(), true)]
        );
    }

    // S-02: both citing claims need review; the candidate is at wording v2.
    for viewer in MEMBERS {
        let s02 = f.s02(viewer).await;
        for claim in [p, q] {
            assert_eq!(
                review_need(&s02, claim),
                Some(ClaimReviewNeedWire::CitedClientStatementChanged),
                "viewer {viewer}"
            );
        }
        assert_eq!(
            s02.client_statements
                .iter()
                .map(|candidate| (
                    candidate.statement,
                    candidate.version,
                    candidate.superseded_by
                ))
                .collect::<Vec<_>>(),
            vec![(1, 2, None)]
        );
    }

    // S-11: the current wording, the earlier one with the reason and the
    // corrector, and both interpretations citing wording v1.
    let read = f.relay_alike().await;
    let answer = answer_of(&read, 1);
    assert_eq!(
        (
            answer.version(),
            answer.quote.as_str(),
            answer.speaker.as_str(),
            answer.channel,
            answer.recorder.as_str()
        ),
        (
            2,
            ANSWER_FIXED,
            SPEAKER_FIXED,
            ClientChannelWire::Call,
            "yuna"
        )
    );
    assert_eq!(answer.corrections.len(), 1);
    let correction = &answer.corrections[0];
    assert_eq!(
        (
            correction.version,
            correction.reason.as_str(),
            correction.corrected_by.as_str(),
            correction.corrected_at_micros,
            correction.context_topic_version
        ),
        (2, REASON, "yuna", NOW_MS * 1_000, Some(a + 1))
    );
    assert_eq!(
        correction.previous,
        ClientWordingWire {
            version: 1,
            quote: ANSWER.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Email,
            source_time_micros: YESTERDAY,
        }
    );
    assert_eq!(
        answer
            .interpretations
            .iter()
            .map(|interpretation| (interpretation.claim_id, interpretation.cited_version))
            .collect::<Vec<_>>(),
        vec![(p, Some(1)), (q, Some(1))]
    );
}

#[tokio::test]
async fn an_unrelated_correction_writes_only_the_relay_stream() {
    let f = Fixture::official().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let a = f.version().await;
    let relay = f.relay_stream();
    let relay_version = f.stream_version(relay);
    let official = f.stream_version(official_stream_id(f.topic));
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    let receipt = correct_client_statement(&recording.ports(), &human(C), f.correct_request(1, 1))
        .await
        .unwrap();
    assert_eq!(
        (
            receipt.statement,
            receipt.version,
            receipt.context_topic_version
        ),
        (1, 2, None)
    );
    let json = serde_json::to_string(&receipt).unwrap();
    assert!(!json.contains("context_topic_version"), "{json}");
    let batch = recording.batch();
    assert_eq!(batch.topic_guard, Some(fence));
    assert_eq!(
        batch.expected_versions,
        vec![expected(f.topic, a), expected(relay, relay_version)],
        "exactly the topic and relay streams"
    );
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.events[0].header.stream_id, relay);
    assert_eq!(batch.content_writes.len(), 3);
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([("statement".to_string(), 1), ("version".to_string(), 2)])
    );
    assert_eq!(f.version().await, a, "the topic version is unchanged");
    assert_eq!(f.stream_version(official_stream_id(f.topic)), official);
    assert_eq!(f.openings(), 0);
    let read = f.relay_alike().await;
    assert_eq!(
        answer_of(&read, 1).corrections[0].context_topic_version,
        None
    );
}

#[tokio::test]
async fn a_marked_statement_correction_advances_without_declaring_its_marked_streams() {
    let f = Fixture::decided().await;
    let marks = vec![f.claim_mark(f.claim_a)];
    assert_eq!(f.answer(C, ANSWER, marks).await, 1);
    let a = f.version().await;
    let relay_version = f.stream_version(f.relay_stream());
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    let receipt = correct_client_statement(&recording.ports(), &human(C), f.correct_request(1, 1))
        .await
        .unwrap();
    assert_eq!(receipt.context_topic_version, Some(a + 1));
    let batch = recording.batch();
    assert_eq!(batch.topic_guard, Some(fence));
    assert_eq!(
        batch.expected_versions[..2],
        [
            expected(f.topic, a),
            expected(f.relay_stream(), relay_version)
        ]
    );
    assert!(
        batch
            .expected_versions
            .iter()
            .all(|declared| declared.stream_id != f.claim_a),
        "the marked claim is not judged again"
    );
    let kinds: Vec<_> = batch.events.iter().map(kind_of).collect();
    assert_eq!(kinds, vec!["corrected", "advanced"]);
    let (_, recorded) = f.statement(1);
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("an advance");
    };
    assert_eq!(
        advanced.cause,
        Some(revision_cause(
            batch.events[0].header.event_id,
            recorded.statement_id
        ))
    );
    // The marks stay as recorded.
    assert_eq!(f.statement(1).1.changes, recorded.changes);
}

#[tokio::test]
async fn only_the_recorder_corrects_and_permission_precedes_the_replay() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let count = f.store.event_count();
    for who in [OWNER, B, D] {
        let recording = Recording::new(&f);
        assert_eq!(
            correct_client_statement(&recording.ports(), &human(who), f.correct_request(1, 1))
                .await,
            Err(invalid(NOT_RECORDER)),
            "member {who}"
        );
        assert_eq!(
            (
                recording.calls(),
                recording.lookups(),
                recording.committed()
            ),
            (2, 0, 0),
            "the guard and one snapshot; no replay lookup, no commit"
        );
    }
    assert_eq!(f.store.event_count(), count);

    // The recorder corrects; removed, the same request gets no replay and a
    // new one is not found; admitted again, the recorder corrects again.
    let request = f.correct_request(1, 1);
    let first = f.correct(C, request.clone()).await.unwrap();
    assert_eq!(first.version, 2);
    f.member(C, MembershipAction::Remove).await;
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    assert_eq!(
        correct_client_statement(&recording.ports(), &human(C), request.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(recording.lookups(), 0, "no replay for a removed recorder");
    assert_eq!(
        f.correct(C, f.correct_request(1, 2)).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), count);
    f.member(C, MembershipAction::Admit).await;
    assert_eq!(f.correct(C, request).await, Ok(first));
    assert_eq!(
        f.correct(C, f.correct_request(1, 2)).await.unwrap().version,
        3
    );
}

#[tokio::test]
async fn unknown_zero_and_foreign_numbers_read_alike_after_membership() {
    let store = Arc::new(MemoryCommitPort::default());
    let f = Fixture::in_store(store.clone(), 0).await;
    let other = Fixture::in_store(store, 1).await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    for _ in 0..3 {
        other.answer(C, ANSWER, Vec::new()).await;
    }
    let count = f.store.event_count();
    let refusal = invalid(NO_SUCH_STATEMENT);
    for (statement, version) in [(3, 1), (999, 1), (0, 1), (1, 0)] {
        assert_eq!(
            f.correct(C, f.correct_request(statement, version)).await,
            Err(refusal.clone()),
            "statement {statement} version {version}"
        );
    }
    for statement in [3, 999, 0] {
        assert_eq!(
            f.supersede(D, f.supersede_request(statement, Vec::new()))
                .await
                .map(|receipt| receipt.statement),
            Err(refusal.clone()),
            "statement {statement}"
        );
    }
    assert_eq!(f.store.event_count(), count);

    // A non-member reads as a missing topic.
    let missing = || {
        let mut request = f.correct_request(1, 1);
        request.topic_id = id(0xDEAD);
        request
    };
    assert_eq!(
        f.correct(OUTSIDER, f.correct_request(1, 1)).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.correct(C, missing()).await, Err(WorkbenchError::NotFound));
    let mut later = f.supersede_request(1, Vec::new());
    assert_eq!(
        f.supersede(OUTSIDER, later.clone()).await,
        Err(WorkbenchError::NotFound)
    );
    later.topic_id = id(0xDEAD);
    assert_eq!(f.supersede(C, later).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn input_validation_makes_no_port_call() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    // A trailing NEL is whitespace to `trim`; the words are checked as sent.
    assert_eq!("Typo\u{85}".trim(), "Typo");
    let corrections: Vec<(CorrectClientStatementRequest, MessageCodeWire)> = vec![
        (
            CorrectClientStatementRequest {
                quote: " ".into(),
                ..f.correct_request(1, 1)
            },
            QUOTE_EMPTY,
        ),
        (
            CorrectClientStatementRequest {
                quote: format!("{ANSWER_FIXED}\u{85}"),
                ..f.correct_request(1, 1)
            },
            QUOTE_CONTROL,
        ),
        (
            CorrectClientStatementRequest {
                speaker: "Ms. Hahn\u{7}".into(),
                ..f.correct_request(1, 1)
            },
            SPEAKER_CONTROL,
        ),
        (
            CorrectClientStatementRequest {
                reason: " \n ".into(),
                ..f.correct_request(1, 1)
            },
            REASON_EMPTY,
        ),
        (
            CorrectClientStatementRequest {
                reason: "Typo\u{85}".into(),
                ..f.correct_request(1, 1)
            },
            REASON_CONTROL,
        ),
        (
            CorrectClientStatementRequest {
                reason: "r".repeat(1001),
                ..f.correct_request(1, 1)
            },
            REASON_LONG,
        ),
        (
            CorrectClientStatementRequest {
                source_time_micros: YESTERDAY + 1,
                ..f.correct_request(1, 1)
            },
            DATE_FORMAT,
        ),
        (f.correct_request(0, 1), NO_SUCH_STATEMENT),
        (f.correct_request(1, 0), NO_SUCH_STATEMENT),
    ];
    for (request, message) in corrections {
        let recording = Recording::new(&f);
        assert_eq!(
            correct_client_statement(&recording.ports(), &human(C), request).await,
            Err(invalid(message))
        );
        assert_eq!(recording.calls(), 0, "{message:?}");
    }
    // A reason of exactly 1000 characters and line breaks is accepted.
    let long = CorrectClientStatementRequest {
        reason: format!("{}\n{}", "r".repeat(500), "s".repeat(499)),
        ..f.correct_request(1, 1)
    };
    assert_eq!(f.correct(C, long).await.unwrap().version, 2);

    let nine = (0..9)
        .map(|n| ClientContextMark::Claim {
            id: id(0xA000 + n),
            version: 1,
        })
        .collect::<Vec<_>>();
    let twice = vec![f.claim_mark(f.claim_a), f.claim_mark(f.claim_a)];
    let later: Vec<(SupersedeClientStatementRequest, MessageCodeWire)> = vec![
        (
            SupersedeClientStatementRequest {
                quote: "\u{85}Later".into(),
                ..f.supersede_request(1, Vec::new())
            },
            QUOTE_CONTROL,
        ),
        (
            SupersedeClientStatementRequest {
                source_time_micros: YESTERDAY - 1,
                ..f.supersede_request(1, Vec::new())
            },
            DATE_FORMAT,
        ),
        (f.supersede_request(0, Vec::new()), NO_SUCH_STATEMENT),
        (f.supersede_request(1, nine), TOO_MANY_MARKS),
        (f.supersede_request(1, twice), DUPLICATE_MARK),
    ];
    for (request, message) in later {
        let recording = Recording::new(&f);
        assert_eq!(
            supersede_client_statement(&recording.ports(), &human(D), request).await,
            Err(invalid(message))
        );
        assert_eq!(recording.calls(), 0, "{message:?}");
    }
    // The person check comes first.
    for kind in [ActorKind::Agent, ActorKind::System] {
        let recording = Recording::new(&f);
        let ai = principal(id(C).to_string(), kind.clone());
        assert_eq!(
            correct_client_statement(&recording.ports(), &ai, f.correct_request(0, 0)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        assert_eq!(
            supersede_client_statement(&recording.ports(), &ai, f.supersede_request(0, Vec::new()))
                .await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        assert_eq!(recording.calls(), 0);
    }
    // Said more than a day after recording: judged after the snapshot.
    let tomorrow = CorrectClientStatementRequest {
        source_time_micros: YESTERDAY + 3 * DAY_MICROS,
        ..f.correct_request(1, 2)
    };
    assert_eq!(f.correct(C, tomorrow).await, Err(invalid(SAID_AFTER)));
}

#[tokio::test]
async fn a_stale_version_conflicts_and_a_retry_replays_before_the_version_is_judged() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let request = f.correct_request(1, 1);
    let first = f.correct(C, request.clone()).await.unwrap();
    assert_eq!((first.statement, first.version), (1, 2));
    let count = f.store.event_count();
    // Its own wording v2 does not refuse the retry.
    assert_eq!(f.correct(C, request.clone()).await, Ok(first.clone()));
    // The same command with another reason conflicts.
    let other = CorrectClientStatementRequest {
        reason: "Another reason".into(),
        ..request.clone()
    };
    assert_eq!(f.correct(C, other).await, Err(WorkbenchError::Conflict));
    // A new command at the old wording version conflicts.
    assert_eq!(
        f.correct(C, f.correct_request(1, 1)).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    // At the current version it commits wording v3.
    assert_eq!(
        f.correct(C, f.correct_request(1, 2)).await.unwrap().version,
        3
    );
}

#[tokio::test]
async fn a_later_statement_supersedes_a_marked_answer_in_the_same_batch() {
    let f = Fixture::official().await;
    let marks = vec![f.claim_mark(f.claim_a)];
    assert_eq!(f.answer(C, ANSWER, marks).await, 1);
    let t1 = f.version().await;
    assert_eq!(f.openings(), 1);
    let relay = f.relay_stream();
    let relay_version = f.stream_version(relay);
    let request = f.supersede_request(1, Vec::new());
    let command = request.command_id;
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    // Any member may record what the client said later.
    let receipt = supersede_client_statement(&recording.ports(), &human(D), request.clone())
        .await
        .unwrap();
    assert_eq!(
        (
            receipt.statement,
            receipt.supersedes,
            receipt.context_topic_version
        ),
        (2, 1, Some(t1 + 1))
    );
    assert_eq!(recording.calls(), 4);
    assert_eq!(
        recording.minted()[..4],
        [Minted::Uuid, Minted::Uuid, Minted::Uuid, Minted::Event],
        "the statement id, the quote and speaker references, then the event id"
    );
    let batch = recording.batch();
    assert_eq!(
        batch.topic_guard,
        Some(fence),
        "only the superseded statement's citations are fenced"
    );
    assert_eq!(
        batch.expected_versions[..2],
        [expected(f.topic, t1), expected(relay, relay_version)]
    );
    assert!(batch.expected_versions[2..].iter().all(|declared| {
        [official_stream_id(f.topic), execution_stream_id(f.topic)].contains(&declared.stream_id)
    }));
    let kinds: Vec<_> = batch.events.iter().map(kind_of).collect();
    assert_eq!(kinds[..2], ["statement", "advanced"]);
    let event_id = batch.events[0].header.event_id;
    let later = recorded_statement(&batch.events[0]).clone();
    assert_eq!(
        later,
        ClientStatementRecorded {
            statement: 2,
            statement_id: later.statement_id,
            topic_id: f.topic,
            topic_version: t1,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: later.quote.clone(),
            speaker: later.speaker.clone(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            recorder: id(D),
            changes: None,
            supersedes: Some(1),
        }
    );
    assert_eq!(context_cause(event_id, &later), None, "unmarked itself");
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("an advance");
    };
    assert_eq!(
        advanced.cause,
        Some(revision_cause(event_id, later.statement_id))
    );
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(D),
            command_type: "SupersedeClientStatement".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(batch.idempotency.request_digest, supersede_digest(&request));
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([
            ("statement".to_string(), 2),
            ("supersedes".to_string(), 1),
            ("context_topic_version".to_string(), t1 + 1),
        ])
    );
    assert_eq!(f.openings(), 1, "the cause joins reconsideration 1");
    assert_causes_open_reconsideration(&f.store);
    let sentence = supersede_sentence(2, "dara", 1, t1 + 1);
    for viewer in MEMBERS {
        assert_eq!(
            f.reconsideration_causes(viewer).await.last(),
            Some(&(t1 + 1, sentence.clone(), false))
        );
    }

    // Statement 1 stays as what the client said earlier, linked both ways.
    let read = f.relay_alike().await;
    let (earlier, latest) = (answer_of(&read, 1), answer_of(&read, 2));
    assert_eq!(
        (
            earlier.quote.as_str(),
            earlier.superseded_by,
            earlier.supersedes
        ),
        (ANSWER, Some(2), None)
    );
    assert_eq!(
        (
            latest.quote.as_str(),
            latest.superseded_by,
            latest.supersedes
        ),
        (
            ANSWER_LATER,
            None,
            Some(ClientSupersedesWire {
                statement: 1,
                context_topic_version: Some(t1 + 1),
            })
        )
    );
    let s02 = f.s02(OWNER).await;
    assert_eq!(
        s02.client_statements
            .iter()
            .map(|candidate| (candidate.statement, candidate.superseded_by))
            .collect::<Vec<_>>(),
        vec![(1, Some(2)), (2, None)]
    );

    // Statement 1 is superseded once: a second later statement is refused,
    // after the replay of the first, which still returns its receipt.
    let count = f.store.event_count();
    assert_eq!(f.supersede(D, request).await, Ok(receipt));
    assert_eq!(
        f.supersede(B, f.supersede_request(1, Vec::new())).await,
        Err(invalid(ALREADY_SUPERSEDED))
    );
    assert_eq!(f.store.event_count(), count);
    // A superseded statement can still be corrected by its recorder.
    let fixed = f.correct(C, f.correct_request(1, 1)).await.unwrap();
    assert_eq!((fixed.statement, fixed.version), (1, 2));
}

#[tokio::test]
async fn an_unrelated_later_statement_is_one_relay_event() {
    let f = Fixture::official().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let a = f.version().await;
    let relay_version = f.stream_version(f.relay_stream());
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    let receipt = supersede_client_statement(
        &recording.ports(),
        &human(B),
        f.supersede_request(1, Vec::new()),
    )
    .await
    .unwrap();
    assert_eq!(
        (
            receipt.statement,
            receipt.supersedes,
            receipt.context_topic_version
        ),
        (2, 1, None)
    );
    let json = serde_json::to_string(&receipt).unwrap();
    assert!(!json.contains("context_topic_version"), "{json}");
    let batch = recording.batch();
    assert_eq!(batch.topic_guard, Some(fence));
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, a),
            expected(f.relay_stream(), relay_version)
        ]
    );
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(f.version().await, a);
    assert_eq!(f.openings(), 0);
}

#[tokio::test]
async fn a_later_statement_marking_a_claim_takes_the_marked_batch() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let a = f.version().await;
    let claim_version = f.stream_version(f.claim_a);
    let request = f.supersede_request(1, vec![f.claim_mark(f.claim_a)]);
    let fence = f.fence(1).await;
    let recording = Recording::new(&f);
    let receipt = supersede_client_statement(&recording.ports(), &human(C), request.clone())
        .await
        .unwrap();
    assert_eq!(receipt.context_topic_version, Some(a + 1));
    let batch = recording.batch();
    assert_eq!(batch.topic_guard, Some(fence));
    assert_eq!(
        batch.expected_versions[..3],
        [
            expected(f.topic, a),
            expected(f.relay_stream(), 2),
            expected(f.claim_a, claim_version)
        ]
    );
    assert_eq!(batch.idempotency.request_digest, supersede_digest(&request));
    let event_id = batch.events[0].header.event_id;
    let later = recorded_statement(&batch.events[0]).clone();
    assert!(later.changes.is_some());
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("an advance");
    };
    // One carrier: the statement's own cause is the revision cause.
    assert_eq!(advanced.cause, context_cause(event_id, &later));
    assert_eq!(
        advanced.cause,
        Some(revision_cause(event_id, later.statement_id))
    );
}

#[tokio::test]
async fn an_opinion_is_superseded_by_an_opinion() {
    let f = Fixture::new().await;
    let opinion = record_client_opinion(
        &f.ports(),
        &human(C),
        RecordClientOpinionRequest {
            topic_id: f.topic,
            command_id: f.command(),
            quote: OPINION.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(opinion.statement, 1);
    let receipt = f
        .supersede(B, f.supersede_request(1, Vec::new()))
        .await
        .unwrap();
    assert_eq!((receipt.statement, receipt.supersedes), (2, 1));
    let (_, later) = f.statement(2);
    assert_eq!(later.kind, ClientStatementKind::Opinion);
    let read = f.relay_alike().await;
    assert!(
        read.questions[0].answers.is_empty(),
        "no answer to question 1"
    );
    assert_eq!(
        read.opinions
            .iter()
            .map(|opinion| (opinion.statement, opinion.superseded_by))
            .collect::<Vec<_>>(),
        vec![(2, None), (1, Some(2))]
    );
}

#[tokio::test]
async fn a_correction_conflicts_with_a_citing_claim_review_committed_after_its_snapshot() {
    let f = Arc::new(Fixture::new().await);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let request = f.correct_request(1, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.correct(C, pending_request).await });
    hold.wait_held().await;
    // The citing claim's author reviews it, keeping the citation.
    f.workbench(OWNER, f.review_action(p, None)).await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only the review committed");
    // Judged again, it reacts on the claim's new stream version.
    let receipt = f.correct(C, request).await.unwrap();
    assert!(receipt.context_topic_version.is_some());
}

#[tokio::test]
async fn a_correction_conflicts_with_the_first_citation_of_its_statement_committed_after_its_snapshot(
) {
    let f = Arc::new(Fixture::official().await);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let request = f.correct_request(1, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.correct(C, pending_request).await });
    hold.wait_held().await;
    // Nothing cited the answer when the correction took its snapshot.
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only the citation committed");
    // Judged again, the cited claim is part of the reaction.
    let receipt = f.correct(C, request).await.unwrap();
    assert!(receipt.context_topic_version.is_some());
    assert_eq!(f.openings(), 1);
    assert_eq!(
        review_need(&f.s02(OWNER).await, p),
        Some(ClaimReviewNeedWire::CitedClientStatementChanged)
    );
}

#[tokio::test]
async fn a_citation_of_another_statement_does_not_conflict_with_a_correction() {
    let f = Arc::new(Fixture::official().await);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 2);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let request = f.correct_request(1, 1);
    let pending = tokio::spawn(async move { writer.correct(C, request).await });
    hold.wait_held().await;
    f.workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(2, 1)]))
        .await;
    hold.release();
    let receipt = pending.await.unwrap().unwrap();
    assert_eq!(
        receipt.context_topic_version, None,
        "answer 1 stays unrelated"
    );
}

#[tokio::test]
async fn a_citing_claim_conflicts_with_a_correction_committed_after_its_snapshot() {
    let f = Arc::new(Fixture::new().await);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let request = f.request(record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]));
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.send(OWNER, pending_request).await });
    hold.wait_held().await;
    // The correction sees no citation yet: one relay event.
    let receipt = f.correct(C, f.correct_request(1, 1)).await.unwrap();
    assert_eq!(receipt.context_topic_version, None);
    let count = f.store.event_count();
    hold.release();
    assert!(matches!(
        pending.await.unwrap(),
        Err(WorkbenchError::Conflict)
    ));
    assert_eq!(f.store.event_count(), count);
    // Judged again, the claim's v1 citation is stale; at v2 it commits.
    assert_eq!(
        f.send(OWNER, request).await.map(|result| result.target_id),
        Err(WorkbenchError::Conflict)
    );
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 2)]))
        .await;
    assert_eq!(review_need(&f.s02(OWNER).await, p), None);
}

#[tokio::test]
async fn an_unrelated_correction_and_an_uncited_claim_review_commit_side_by_side() {
    let f = Arc::new(Fixture::new().await);
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    // A review of claim A committed after the correction's snapshot.
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let request = f.correct_request(1, 1);
    let pending = tokio::spawn(async move { writer.correct(C, request).await });
    hold.wait_held().await;
    f.workbench(OWNER, f.review_action(f.claim_a, None)).await;
    hold.release();
    assert_eq!(pending.await.unwrap().unwrap().version, 2);
    // A correction committed after the review's snapshot.
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let review = f.request(f.review_action(f.claim_a, None));
    let pending = tokio::spawn(async move { writer.send(OWNER, review).await });
    hold.wait_held().await;
    assert_eq!(
        f.correct(C, f.correct_request(1, 2)).await.unwrap().version,
        3
    );
    hold.release();
    assert!(pending.await.unwrap().is_ok(), "the uncited review commits");
}

#[tokio::test]
async fn every_failed_commit_stage_rolls_back_the_correction_and_the_retry_commits_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::official().await;
        assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
        f.workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
            .await;
        let a = f.version().await;
        let count = f.store.event_count();
        let request = f.correct_request(1, 1);
        let recording = Recording::new(&f);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            correct_client_statement(&recording.ports(), &human(C), request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        let failed = recording.batch();
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, a, "{stage:?}");
        for declared in &failed.expected_versions {
            assert_eq!(
                f.stream_version(declared.stream_id),
                declared.version,
                "{stage:?}"
            );
        }
        for write in &failed.content_writes {
            assert_eq!(
                f.store.get(&write.reference).await.unwrap(),
                None,
                "{stage:?}"
            );
        }
        let receipt = f.correct(C, request.clone()).await.unwrap();
        assert_eq!(
            (receipt.version, receipt.context_topic_version),
            (2, Some(a + 1)),
            "{stage:?}"
        );
        let committed = f.store.event_count();
        assert_eq!(f.correct(C, request).await, Ok(receipt), "{stage:?}");
        assert_eq!(f.store.event_count(), committed, "{stage:?}: replayed");
        assert_eq!(f.openings(), 1, "{stage:?}");
    }
}

#[tokio::test]
async fn the_s11_read_shows_every_wording_from_one_snapshot_reading_each_body_once() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    f.correct(C, f.correct_request(1, 1)).await.unwrap();
    f.correct(C, f.correct_request(1, 2)).await.unwrap();
    f.supersede(D, f.supersede_request(1, Vec::new()))
        .await
        .unwrap();
    let reads = Recording::new(&f);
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
    let (read, _) = service.read_reflected(id(B), f.topic).await.unwrap();
    assert_eq!(reads.snapshots(), 1, "one snapshot");
    assert_eq!(reads.calls(), 1, "nothing but the snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    let bodies = spy.reads.lock().clone();
    let unique: BTreeSet<_> = bodies.iter().copied().collect();
    assert_eq!(
        unique.len(),
        bodies.len(),
        "each body read once: {bodies:?}"
    );
    // Every wording's words and speaker and every reason were read.
    let mut shown = BTreeSet::new();
    for recorded in f.events_on(f.relay_stream()) {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => {
                shown.insert((event.quote.content_id, event.quote.version));
                shown.insert((event.speaker.content_id, event.speaker.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(event)) => {
                shown.insert((event.quote.content_id, event.quote.version));
                shown.insert((event.speaker.content_id, event.speaker.version));
                shown.insert((event.reason.content_id, event.reason.version));
            }
            _ => {}
        }
    }
    assert!(shown.is_subset(&unique), "{shown:?} ⊄ {unique:?}");
    assert_eq!(normalized(read), f.relay_alike().await);

    let read = f.relay(OWNER).await;
    let earlier = answer_of(&read, 1);
    assert_eq!(earlier.version(), 3);
    assert_eq!(
        earlier
            .corrections
            .iter()
            .map(|correction| (correction.version, correction.previous.version))
            .collect::<Vec<_>>(),
        vec![(2, 1), (3, 2)]
    );
    assert_eq!(
        earlier
            .interpretations
            .iter()
            .map(|interpretation| (interpretation.claim_id, interpretation.cited_version))
            .collect::<Vec<_>>(),
        vec![(p, Some(1))]
    );
    // The whole read carries no statement, event or content id.
    let json = serde_json::to_string(&read).unwrap();
    for recorded in f.events_on(f.relay_stream()) {
        assert!(!json.contains(&recorded.header.event_id.to_string()));
    }
    for (statement_id, quote) in [1, 2].map(|number| {
        let (_, recorded) = f.statement(number);
        (recorded.statement_id, recorded.quote.content_id)
    }) {
        assert!(!json.contains(&statement_id.to_string()));
        assert!(!json.contains(&quote.to_string()));
    }
}

#[tokio::test]
async fn the_review_need_follows_corrections_reviews_and_the_supersession_chain() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let q = f
        .workbench(B, record_claim(Q_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let s02 = f.s02(OWNER).await;
    assert_eq!((review_need(&s02, p), review_need(&s02, q)), (None, None));
    f.correct(C, f.correct_request(1, 1)).await.unwrap();
    let changed = Some(ClaimReviewNeedWire::CitedClientStatementChanged);
    let s02 = f.s02(D).await;
    assert_eq!(
        (review_need(&s02, p), review_need(&s02, q)),
        (changed, changed)
    );

    // P's author cites the current wording again: only P is current.
    f.workbench(OWNER, f.review_action(p, Some(vec![cite(1, 2)])))
        .await;
    let s02 = f.s02(D).await;
    assert_eq!(
        (review_need(&s02, p), review_need(&s02, q)),
        (None, changed)
    );
    assert_eq!(claim_of(&s02, p).interprets, vec![cite(1, 2)]);

    // A chain 2 -> 3 -> 4: citing the head (with or without the earlier
    // statement) is current; citing only an earlier link is not.
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 2);
    for (supersedes, number) in [(2, 3), (3, 4)] {
        let receipt = f
            .supersede(D, f.supersede_request(supersedes, Vec::new()))
            .await
            .unwrap();
        assert_eq!(receipt.statement, number);
    }
    let both = f
        .workbench(
            OWNER,
            record_claim(P_TEXT, UNCERTAINTY, vec![cite(2, 1), cite(4, 1)]),
        )
        .await;
    let earlier = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(2, 1)]))
        .await;
    let head = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(4, 1)]))
        .await;
    let s02 = f.s02(C).await;
    assert_eq!(
        [both, earlier, head].map(|claim| review_need(&s02, claim)),
        [None, changed, None]
    );
    assert_eq!(s02.client_statement_head(2), 4);
}

#[tokio::test]
async fn ai_outputs_never_go_stale_and_never_read_the_correction() {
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
    assert_eq!(f.answer(C, ANSWER, Vec::new()).await, 1);
    f.workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    f.correct(C, f.correct_request(1, 1)).await.unwrap();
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
    let prompt = model.prompts.lock()[0].clone();
    assert!(prompt.contains(A_TEXT), "the answer drew on claim A");
    for words in [ANSWER, ANSWER_FIXED, SPEAKER_FIXED, REASON] {
        assert!(!prompt.contains(words), "{words} stays out of the prompt");
    }
    let view = f
        .store
        .session_content(session)
        .await
        .unwrap()
        .expect("session view");
    let answer = view.turns[0].answer_ref.content_id;

    // Corrected again (related: the topic advances) and superseded.
    f.correct(C, f.correct_request(1, 2)).await.unwrap();
    f.supersede(D, f.supersede_request(1, Vec::new()))
        .await
        .unwrap();
    let statement_id = f.statement(1).1.statement_id;
    let later_id = f.statement(2).1.statement_id;
    let impact = AiImpact::evaluate(id(OWNER), &f.snapshot().await, &view);
    assert!(impact.stale(answer).is_empty(), "the answer stays current");
    for target in [
        ChangeTarget::ClientStatement { id: statement_id },
        ChangeTarget::ClientStatement { id: later_id },
    ] {
        assert!(
            impact.impacted_derivatives(&target).is_empty(),
            "{target:?}"
        );
    }
}
