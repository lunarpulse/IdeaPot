// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client opinions and team interpretations (epic 6 entry 4) against the
//! in-memory ledger. Any current member records what the client said on
//! their own as a client opinion: the same `ClientStatementRecorded` event,
//! source fields and statement numbers as an answer, with kind `Opinion`, its
//! own `client-opinion-v1/v2` digest and `RecordClientOpinion` command type.
//! An unmarked opinion declares exactly the topic and relay streams with no
//! topic-wide guard and writes one event and two bodies; a marked one takes
//! the entry 3 batch and reads as the same cause sentence, and as a client
//! opinion on S-09. The person check and input validation make no port call;
//! replays come only after the membership check. A claim interprets client
//! statements by the numbers members see: they resolve on the claim's own
//! snapshot to this topic's statements in statement order, unknown, foreign
//! and version-0 numbers read alike and only after authorization, the relay
//! stream is declared at the judged version (entry 5) but never written, and
//! a citation is never evidence.
//! Reviews keep (`None`), replace or clear the citations. S-11 lists opinions
//! newest first and, under every statement, the claims currently citing it in
//! record order by handle; S-02 lists the statements to cite by number and
//! each claim's citations by number, with no more snapshots or body reads.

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
    agreement::decision_stream_id,
    client_relay_stream_id, context_cause, execution_stream_id, fold_client_relay,
    handle_agreement, handle_membership, handle_open_topic, handle_understanding, handle_workbench,
    official_stream_id, officialize_decision, pose_client_question, record_client_answer,
    record_client_opinion, register_execution,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::uuids,
    },
    AccessReadPort, Actor, ActorKind, ChangeCause, ChangeCauseKind, ChangeTarget, ClaimRecorded,
    ClaimReviewed, ClientChannel, ClientContextMark, ClientContextTarget, ClientOpinionReceipt,
    ClientRelayEvent, ClientRelayService, ClientStatementCitation, ClientStatementKind,
    ClientStatementRecorded, ClockPort, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ContentRef, ContentStorePort, ContributionForm, DomainEvent, EpistemicState,
    EventId, ExecutionEvent, ExpectedStreamVersion, IdPort, IdempotencyKey, ImpactReviewService,
    MaterialCitation, MembershipAction, MembershipRequest, OfficialContentService,
    OfficializeDecisionRequest, OpenTopicRequest, PortError, PoseClientQuestionRequest, Principal,
    ReconsiderationEvent, RecordClientAnswerRequest, RecordClientOpinionRequest,
    RecordedDomainEvent, RegisterExecutionRequest, Reversibility, TopicAccessSnapshot,
    TopicAgreementService, TopicCommandPorts, TopicContextAdvanced, TopicUnderstandingService,
    TopicWorkbenchService, UnderstandingReads, Uuid, WorkbenchCommandPorts, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ClaimWire, ClientAnswerWire, ClientChannelWire, ClientContextChangeWire,
    ClientContextTargetKindWire, ClientContextTargetWire, ClientInterpretationWire,
    ClientOpinionWire, ClientQuestionStatusWire, ClientRelayWire, ClientStatementCandidateWire,
    ClientStatementCitationWire, ClientStatementKindWire, ImpactCauseKindWire,
    ImpactClientStatementWire, ImpactReviewWire, MaterialCitationWire, TopicWorkbenchWire,
    WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
};
use parking_lot::Mutex;

/// Topic owner `owner`, related.
const OWNER: u128 = 1;
/// Related member `mina`.
const B: u128 = 2;
/// Member `yuna`, not related.
const C: u128 = 3;
/// Member `dara`, not related.
const D: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, B, C, D];

const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const SAID_AFTER: MessageCodeWire = MessageCodeWire::ClientSaidInFuture;
const QUOTE_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientQuote,
};
const QUOTE_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientQuote,
};
const QUOTE_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ClientQuote,
    limit: 4000,
};
const SPEAKER_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientSpeaker,
};
const SPEAKER_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientSpeaker,
};
const SPEAKER_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ClientSpeaker,
    limit: 120,
};
const DATE_FORMAT: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientSaidOn,
};
const TOO_MANY_MARKS: MessageCodeWire = MessageCodeWire::TooManyClientChanges;
const DUPLICATE_MARK: MessageCodeWire = MessageCodeWire::DuplicateClientChange;
const NO_SUCH_TARGET: MessageCodeWire = MessageCodeWire::UnknownClientChange;
const TOO_MANY_CITED: MessageCodeWire = MessageCodeWire::TooManyClientStatements;
const DUPLICATE_CITED: MessageCodeWire = MessageCodeWire::DuplicateClientStatement;
const NO_SUCH_STATEMENT: MessageCodeWire = MessageCodeWire::UnknownClientStatement;
const NO_EVIDENCE_RECORD: MessageCodeWire = MessageCodeWire::ReadableEvidenceRequired;
const NO_EVIDENCE_REVIEW: MessageCodeWire = MessageCodeWire::ReadableEvidenceRequired;
const FORMER: &str = "a former member";

const QUESTION: &str = "Does the pilot need the finance team's sign-off?";
const ANSWER: &str = "Yes. Finance signs off before any rollout.";
const OPINION: &str = "Honestly, we would rather start with the call centre.";
const SPEAKER: &str = "Ms. Han, client PM";
const A_TEXT: &str = "The pilot needs the finance team's sign-off";
const A_CONDITION: &str = "Confirm with the finance lead";
const B_TEXT: &str = "Finance reviews every rollout";
const PRIVATE_TITLE: &str = "SECRET_OBSERVER_NOTES";
const PUBLIC_TITLE: &str = "Meeting minutes";
const I_TEXT: &str = "Every rollout keeps a manual fallback";
const WORDING: &str = "Run the bounded pilot";
const P_TEXT: &str = "The client wants finance in the loop";
const Q_TEXT: &str = "The client prefers to start small";
const R_TEXT: &str = "The call centre is the client's first choice";
const S_TEXT: &str = "The client has no deadline";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAINTY: &str = "Uncertainty";
const VERIFIED: &str = "Verified fact";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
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

/// The S-07, S-08 and reconsideration sentence of a marked statement, of
/// whichever kind.
fn context_sentence(statement: u64, recorder: &str, t: u64) -> String {
    format!(
        "Client statement {statement} recorded by {recorder} changed the existing context at Topic v{t}."
    )
}

/// The S-09 cause of a marked opinion's row.
fn opinion_sentence(statement: u64) -> String {
    format!("Client statement {statement} (a client opinion) changes the existing context.")
}

fn target(kind: ClientContextTargetKindWire, version: u64, text: &str) -> ClientContextTargetWire {
    ClientContextTargetWire {
        kind,
        version,
        text: text.into(),
    }
}

fn cite(statement: u64, version: u64) -> ClientStatementCitationWire {
    ClientStatementCitationWire { statement, version }
}

fn interpretation(
    claim_id: Uuid,
    version: u64,
    text: &str,
    state: &str,
    author: &str,
) -> ClientInterpretationWire {
    ClientInterpretationWire {
        claim_id,
        version,
        text: text.into(),
        state: state.into(),
        author: author.into(),
        cited_version: None,
    }
}

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

/// The fields both opinion digests share, in order: the topic, the trimmed
/// words and speaker, the channel code and the day it was said.
fn opinion_fields(hasher: &mut Sha256, topic: Uuid, quote: &str, speaker: &str, channel: u8) {
    hasher.update(topic.as_bytes());
    lp(hasher, quote);
    lp(hasher, speaker);
    hasher.update([channel]);
    hasher.update(YESTERDAY.to_be_bytes());
}

/// The digest of an unmarked opinion said yesterday.
fn unmarked_digest(topic: Uuid, quote: &str, speaker: &str, channel: u8) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-opinion-v1");
    opinion_fields(&mut hasher, topic, quote, speaker, channel);
    hasher.finalize().into()
}

/// The digest of a marked opinion: the v1 fields, then the marks in request
/// order, encoded as a marked answer's.
fn marked_digest(topic: Uuid, marks: &[ClientContextMark]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-opinion-v2");
    opinion_fields(&mut hasher, topic, OPINION, SPEAKER, MEETING);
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

/// The digest of an entry 1 answer to question 1 with the opinion's fields:
/// the opinion digest is never an answer's.
fn answer_digest(topic: Uuid) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-answer-v1");
    hasher.update(topic.as_bytes());
    hasher.update(1u64.to_be_bytes());
    lp(&mut hasher, OPINION);
    lp(&mut hasher, SPEAKER);
    hasher.update([MEETING]);
    hasher.update(YESTERDAY.to_be_bytes());
    hasher.finalize().into()
}

fn opinion_key(who: u128, topic: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: "RecordClientOpinion".into(),
        scope_marker: topic.to_string(),
        key: command,
    }
}

fn stored_receipt(batch: &CommitBatch) -> BTreeMap<String, u64> {
    serde_json::from_slice(&batch.idempotency.result_bytes).expect("stored receipt")
}

fn workbench_digest(request: &WorkbenchCommandWire) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(request).expect("request JSON")).into()
}

fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
        other => panic!("not a client statement: {other:?}"),
    }
}

fn recorded_claim(recorded: &RecordedDomainEvent) -> &ClaimRecorded {
    match &recorded.event {
        DomainEvent::ClaimRecorded(event) => event,
        other => panic!("not a claim record: {other:?}"),
    }
}

fn reviewed_claim(recorded: &RecordedDomainEvent) -> &ClaimReviewed {
    match &recorded.event {
        DomainEvent::ClaimReviewed(event) => event,
        other => panic!("not a claim review: {other:?}"),
    }
}

fn payload_text(recorded: &RecordedDomainEvent) -> String {
    String::from_utf8_lossy(recorded.header.payload.as_bytes()).into_owned()
}

fn kind_of(recorded: &RecordedDomainEvent) -> &'static str {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(_)) => "statement",
        DomainEvent::TopicContextAdvanced(_) => "advanced",
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_)) => "opened",
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_)) => "judgment requested",
        other => panic!("unexpected event in an opinion batch: {other:?}"),
    }
}

/// The S-11 read without its read time.
fn normalized(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read
}

/// The S-11 read of the statements alone: no read time, candidates or
/// interpretations, which claims may change.
fn statements_only(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read.context_targets = Default::default();
    for question in &mut read.questions {
        for answer in &mut question.answers {
            answer.interpretations.clear();
        }
    }
    for opinion in &mut read.opinions {
        opinion.interpretations.clear();
    }
    read
}

/// The S-02 read without its read time.
fn workbench_normalized(mut read: TopicWorkbenchWire) -> TopicWorkbenchWire {
    read.read_at_micros = 0;
    read
}

/// The claims currently interpreting `statement` on S-11, in order.
fn interpretations(read: &ClientRelayWire, statement: u64) -> Vec<ClientInterpretationWire> {
    read.questions
        .iter()
        .flat_map(|question| &question.answers)
        .filter(|answer| answer.statement == statement)
        .map(|answer| answer.interpretations.clone())
        .chain(
            read.opinions
                .iter()
                .filter(|opinion| opinion.statement == statement)
                .map(|opinion| opinion.interpretations.clone()),
        )
        .next()
        .expect("statement on S-11")
}

fn cited_by(read: &ClientRelayWire, statement: u64) -> Vec<Uuid> {
    interpretations(read, statement)
        .into_iter()
        .map(|interpretation| interpretation.claim_id)
        .collect()
}

fn claim_of(read: &TopicWorkbenchWire, claim: Uuid) -> &ClaimWire {
    read.claims
        .iter()
        .find(|wire| wire.claim_id == claim)
        .expect("claim on S-02")
}

/// A claim of `state` interpreting `interprets`; a conditional assumption
/// states its condition and a verified fact its review result, without
/// evidence.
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
        review_result: (state == VERIFIED).then(|| "Checked with the client".into()),
        interprets,
    }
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

/// Delegates to the store, counting every port call (the guard, replay
/// lookups, snapshots, access checks and commits), keeping each batch, every
/// id minted and every clock read.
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

    fn accesses(&self) -> usize {
        self.accesses.load(Ordering::SeqCst)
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

/// What one S-02 read cost and returned.
struct CountedRead {
    snapshots: usize,
    accesses: usize,
    bodies: Vec<(Uuid, u64)>,
    read: TopicWorkbenchWire,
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
            base: 0xC14E_0000 + u128::from(lane) * 0x100_0000,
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
                .workbench(OWNER, record_claim(A_TEXT, CONDITIONAL, Vec::new()))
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

    /// The workbench command through `recording`'s commit, read, access, id
    /// and clock ports.
    async fn via(
        &self,
        recording: &Arc<Recording>,
        who: u128,
        request: WorkbenchCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            WorkbenchCommandPorts {
                commit: recording.as_ref(),
                reads: recording.clone(),
                access: recording.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &recording.ids,
                clock: &recording.clock,
            },
            &human(who),
            request,
        )
        .await
    }

    async fn execute(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let request = self.request(action);
        self.send(who, request).await
    }

    async fn workbench(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        self.execute(who, action)
            .await
            .expect("workbench command")
            .target_id
    }

    /// A review of `claim` at its current version into `state`, without
    /// evidence.
    fn review_action(
        &self,
        claim: Uuid,
        state: &str,
        interprets: Option<Vec<ClientStatementCitationWire>>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: self.claim_version(claim),
            condition: (state == CONDITIONAL).then(|| A_CONDITION.into()),
            state: state.into(),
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
                wording_version: self.wording_version(),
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

    /// An answer to question 1 said yesterday by email.
    fn answer_request(&self, quote: &str) -> RecordClientAnswerRequest {
        RecordClientAnswerRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question: 1,
            quote: quote.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        }
    }

    /// Records an answer to question 1 and returns its statement number.
    async fn answer(&self, who: u128, quote: &str) -> u64 {
        record_client_answer(&self.ports(), &human(who), self.answer_request(quote))
            .await
            .expect("answer recorded")
            .statement
            .expect("a statement")
    }

    /// An opinion said yesterday in a meeting, marking `marks` in request
    /// order.
    fn opinion_request(&self, marks: Vec<ClientContextMark>) -> RecordClientOpinionRequest {
        RecordClientOpinionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            quote: OPINION.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: marks,
        }
    }

    async fn opinion(
        &self,
        who: u128,
        request: RecordClientOpinionRequest,
    ) -> Result<ClientOpinionReceipt, WorkbenchError> {
        record_client_opinion(&self.ports(), &human(who), request).await
    }

    async fn record_opinion(
        &self,
        who: u128,
        marks: Vec<ClientContextMark>,
    ) -> ClientOpinionReceipt {
        let request = self.opinion_request(marks);
        self.opinion(who, request).await.expect("opinion recorded")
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

    /// Every relay-stream event id with its stored bytes.
    fn relay_payloads(&self) -> Vec<(Uuid, Vec<u8>)> {
        self.events_on(self.relay_stream())
            .into_iter()
            .map(|recorded| {
                (
                    recorded.header.event_id,
                    recorded.header.payload.as_bytes().to_vec(),
                )
            })
            .collect()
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

    /// The claim's newest recording or review event.
    fn last_claim_event(&self, claim: Uuid) -> RecordedDomainEvent {
        self.events_on(claim)
            .into_iter()
            .rev()
            .find(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::ClaimRecorded(_) | DomainEvent::ClaimReviewed(_)
                )
            })
            .expect("claim event")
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

    fn decision_mark(&self) -> ClientContextMark {
        ClientContextMark::Decision {
            version: self.wording_version(),
        }
    }

    /// Statement `number` on the relay stream with its header event id.
    fn statement_event(&self, number: u64) -> (Uuid, ClientStatementRecorded) {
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

    /// The citation of statement `number` at version 1 as a claim stores it.
    fn citation(&self, number: u64) -> ClientStatementCitation {
        ClientStatementCitation {
            statement_id: self.statement_event(number).1.statement_id,
            version: 1,
        }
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

    async fn relay_result(&self, viewer: u128) -> Result<ClientRelayWire, WorkbenchError> {
        self.relay_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
    }

    async fn relay(&self, viewer: u128) -> ClientRelayWire {
        self.relay_result(viewer).await.expect("S-11 read")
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

    /// One S-02 read through counting snapshot, access and content ports.
    async fn counted_s02(&self, viewer: u128) -> CountedRead {
        let reads = Recording::new(self);
        let access = Arc::new(AccessCounter {
            store: self.store.clone(),
            calls: AtomicUsize::new(0),
        });
        let spy = Arc::new(ContentSpy {
            store: self.store.clone(),
            reads: Mutex::new(Vec::new()),
        });
        let read = TopicWorkbenchService::new(
            reads.clone(),
            access.clone(),
            spy.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-02 read");
        assert_eq!(reads.calls(), reads.snapshots(), "nothing but snapshots");
        let bodies = spy.reads.lock().clone();
        CountedRead {
            snapshots: reads.snapshots(),
            accesses: access.calls.load(Ordering::SeqCst),
            bodies,
            read,
        }
    }

    async fn review(&self, viewer: u128) -> ImpactReviewWire {
        ImpactReviewService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(viewer), self.topic)
        .await
        .expect("S-09 read")
        .0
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

    /// The viewer's S-08 context-change reasons and material change count.
    async fn decision_reasons(&self, viewer: u128) -> (Vec<String>, usize) {
        let change = TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read(id(viewer), self.topic)
        .await
        .expect("S-08 read")
        .context_change
        .expect("the statements are no longer current");
        (change.reasons, change.changes.len())
    }

    /// The causes of the newest reconsideration: topic version, sentence and
    /// whether the cause opened it.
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
async fn an_unrelated_member_records_an_opinion_on_the_relay_stream_with_two_bodies() {
    let f = Fixture::new().await;
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    let relay_version = f.stream_version(f.relay_stream());
    assert_eq!(relay_version, 1, "question 1 only");
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    let command = f.command();
    let receipt = record_client_opinion(
        &recording.ports(),
        &human(C),
        RecordClientOpinionRequest {
            topic_id: f.topic,
            command_id: command,
            quote: format!("\n {OPINION} \n"),
            speaker: format!("  {SPEAKER} "),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (receipt.statement, receipt.context_topic_version),
        (1, None)
    );
    assert!(!receipt.cursor.is_empty());
    assert_eq!(
        recording.calls(),
        4,
        "one guard, one snapshot, one replay lookup, one commit"
    );
    assert_eq!(recording.snapshots(), 1, "no second snapshot");
    assert_eq!(recording.clock_reads(), 1, "one clock read");

    let batch = recording.batch();
    assert!(batch.topic_guard.is_none(), "no topic-wide guard");
    assert_eq!(
        batch.expected_versions,
        vec![
            expected(f.topic, version),
            expected(f.relay_stream(), relay_version)
        ],
        "exactly the topic and relay streams"
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(batch.events.len(), 1, "one event");
    let recorded = recorded_statement(&batch.events[0]).clone();
    let header = &batch.events[0].header;
    // The statement id, the quote and speaker references, then the event id.
    assert_eq!(
        recording.minted(),
        vec![
            Minted::Uuid(recorded.statement_id),
            Minted::Uuid(recorded.quote.content_id),
            Minted::Uuid(recorded.speaker.content_id),
            Minted::Event(header.event_id),
        ]
    );
    assert_eq!(
        recorded,
        ClientStatementRecorded {
            statement: 1,
            statement_id: recorded.statement_id,
            topic_id: f.topic,
            topic_version: version,
            kind: ClientStatementKind::Opinion,
            quote: recorded.quote.clone(),
            speaker: recorded.speaker.clone(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            recorder: id(C),
            changes: None,
            supersedes: None,
        }
    );
    assert_eq!((recorded.quote.version, recorded.speaker.version), (1, 1));
    assert_eq!(context_cause(header.event_id, &recorded), None);
    let payload = payload_text(&batch.events[0]);
    assert!(payload.contains("Opinion"), "{payload}");
    assert!(!payload.contains("question"), "no question key: {payload}");
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (recorded.quote.clone(), OPINION),
            (recorded.speaker.clone(), SPEAKER)
        ],
        "two trimmed bodies"
    );
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, command);
    assert_eq!(header.correlation_id, command);
    assert_eq!(header.actor, human(C).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 5_000) * 1_000);
    assert_eq!(header.schema_version, 1);
    assert_eq!(batch.idempotency.key, opinion_key(C, f.topic, command));
    assert_eq!(
        batch.idempotency.request_digest,
        unmarked_digest(f.topic, OPINION, SPEAKER, MEETING)
    );
    assert_ne!(
        batch.idempotency.request_digest,
        answer_digest(f.topic),
        "an opinion never digests as an answer"
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([("statement".to_string(), 1)])
    );

    // The topic stream and version are untouched.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    assert_eq!(f.stream_version(f.relay_stream()), 2);
    let read = f.relay(D).await;
    assert_eq!(
        read.opinions,
        vec![ClientOpinionWire {
            statement: 1,
            quote: OPINION.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: YESTERDAY,
            recorder: "yuna".into(),
            topic_version: version,
            recorded_at_micros: (NOW_MS + 5_000) * 1_000,
            context_change: None,
            interpretations: Vec::new(),
            corrections: Vec::new(),
            superseded_by: None,
            supersedes: None,
        }]
    );
    // An opinion answers no question.
    assert!(read.questions[0].answers.is_empty());
    assert_eq!(
        read.questions[0].status,
        ClientQuestionStatusWire::NoAnswerRecorded
    );
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert_eq!(state.answers_to(1).count(), 0);
    let opinions: Vec<u64> = state
        .opinions()
        .map(|record| record.recorded.statement)
        .collect();
    assert_eq!(opinions, vec![1]);
}

#[tokio::test]
async fn answers_and_opinions_share_statement_numbers_and_opinions_list_newest_first() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(OWNER, "One").await, 1);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    assert_eq!(f.answer(B, "Three").await, 3);
    let mut fourth = f.opinion_request(Vec::new());
    fourth.quote = "Four".into();
    assert_eq!(f.opinion(C, fourth).await.unwrap().statement, 4);

    let read = f.relay(OWNER).await;
    let opinions: Vec<_> = read
        .opinions
        .iter()
        .map(|opinion| {
            (
                opinion.statement,
                opinion.quote.as_str(),
                opinion.recorder.as_str(),
            )
        })
        .collect();
    assert_eq!(opinions, vec![(4, "Four", "yuna"), (2, OPINION, "dara")]);
    let answers: Vec<_> = read.questions[0]
        .answers
        .iter()
        .map(|answer| {
            (
                answer.statement,
                answer.quote.as_str(),
                answer.recorder.as_str(),
            )
        })
        .collect();
    assert_eq!(answers, vec![(1, "One", "owner"), (3, "Three", "mina")]);

    let state = fold_client_relay(&f.snapshot().await).unwrap();
    let opinions: Vec<u64> = state
        .opinions()
        .map(|record| record.recorded.statement)
        .collect();
    assert_eq!(opinions, vec![2, 4], "statement order");
    let answers: Vec<u64> = state
        .answers_to(1)
        .map(|record| record.recorded.statement)
        .collect();
    assert_eq!(answers, vec![1, 3], "opinions are never answers");
    assert_eq!(
        state.statement(2).map(|record| record.recorded.kind),
        Some(ClientStatementKind::Opinion)
    );
    let fourth_id = f.statement_event(4).1.statement_id;
    assert_eq!(
        state
            .statement_by_id(fourth_id)
            .map(|record| record.recorded.statement),
        Some(4)
    );
    assert_eq!(state.statement(5), None);
}

#[tokio::test]
async fn every_channel_is_digested_with_its_own_code_under_the_opinion_prefix() {
    let f = Fixture::new().await;
    for (index, (channel, code, wire)) in [
        (ClientChannel::Meeting, 0, ClientChannelWire::Meeting),
        (ClientChannel::Call, 1, ClientChannelWire::Call),
        (ClientChannel::Email, 2, ClientChannelWire::Email),
        (ClientChannel::Message, 3, ClientChannelWire::Message),
        (ClientChannel::Other, 4, ClientChannelWire::Other),
    ]
    .into_iter()
    .enumerate()
    {
        let recording = Recording::new(&f);
        let mut request = f.opinion_request(Vec::new());
        request.channel = channel;
        let receipt = record_client_opinion(&recording.ports(), &human(D), request)
            .await
            .unwrap();
        let statement = index as u64 + 1;
        assert_eq!(receipt.statement, statement);
        assert_eq!(
            recording.batch().idempotency.request_digest,
            unmarked_digest(f.topic, OPINION, SPEAKER, code),
            "{channel:?}"
        );
        let read = f.relay(B).await;
        assert_eq!(
            read.opinions
                .first()
                .map(|opinion| (opinion.statement, opinion.channel)),
            Some((statement, wire))
        );
    }
}

#[tokio::test]
async fn a_marked_opinion_advances_the_topic_and_takes_the_whole_reaction_in_one_batch() {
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
    let request = f.opinion_request(marks.clone());
    let command = request.command_id;
    let recording = Recording::new(&f);
    let receipt = record_client_opinion(&recording.ports(), &human(C), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.statement, receipt.context_topic_version),
        (1, Some(a + 1))
    );
    assert!(!receipt.cursor.is_empty());
    assert_eq!(
        recording.calls(),
        4,
        "one guard, one snapshot, one replay lookup, one commit"
    );
    assert_eq!(recording.snapshots(), 1, "the reaction reads no snapshot");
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
            kind: ClientStatementKind::Opinion,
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
        Some(cause.clone()),
        "an opinion's cause is an answer's"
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
            assert_eq!(opened.causes, vec![cause.clone()]);
            assert_eq!(opened.topic_version, a + 1);
            assert_eq!(opened.official_version, 1);
        }
        other => panic!("the 5.8 opening comes third: {other:?}"),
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
    }
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (recorded.quote.clone(), OPINION),
            (recorded.speaker.clone(), SPEAKER)
        ]
    );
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
    assert_eq!(batch.idempotency.key, opinion_key(C, f.topic, command));
    assert_eq!(
        batch.idempotency.request_digest,
        marked_digest(f.topic, &marks)
    );
    assert_ne!(
        marked_digest(f.topic, &marks),
        marked_digest(f.topic, &[marks[1], marks[0]]),
        "the marks are digested in request order"
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([
            ("context_topic_version".to_string(), a + 1),
            ("statement".to_string(), 1),
        ])
    );

    // Topic +1 and reconsideration 1 open; the claim and the wording are not
    // reviewed or revised by the mark.
    assert_eq!(f.version().await, a + 1);
    assert_eq!(f.openings(), 1);
    assert_eq!(f.stream_version(f.claim_a), claim_stream);
    assert_eq!(f.claim_version(f.claim_a), 1);
    assert_eq!(f.wording_version(), 1);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_marked_opinion_reads_as_the_cause_sentence_and_as_a_client_opinion_on_s09() {
    let f = Fixture::official().await;
    let a = f.version().await;
    f.record_opinion(C, vec![f.claim_mark(f.claim_a), f.decision_mark()])
        .await;
    let t = f.version().await;
    assert_eq!(t, a + 1);
    let sentence = context_sentence(1, "yuna", t);

    // S-07: the owner's check is no longer current, with the sentence.
    let checks = f.checks(OWNER).await;
    assert!(
        checks
            .iter()
            .any(|(_, reasons)| *reasons == [sentence.clone()]),
        "{checks:?}"
    );
    assert!(checks.iter().all(|(invalidated, _)| !invalidated));
    // S-08: the same sentence, no material change.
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
    // S-09: the row names the opinion and quotes it without a question.
    for viewer in MEMBERS {
        let review = f.review(viewer).await;
        let row = review
            .changes
            .iter()
            .find(|change| change.topic_version == t)
            .expect("the opinion row");
        assert_eq!(
            row.kinds,
            vec![ImpactCauseKindWire::ClientStatementRecorded]
        );
        assert_eq!(row.causes, vec![opinion_sentence(1)], "viewer {viewer}");
        assert_eq!(
            row.client_statement,
            Some(ImpactClientStatementWire {
                statement: 1,
                kind: ClientStatementKindWire::Opinion,
                question: None,
                quote: OPINION.into(),
                speaker: SPEAKER.into(),
                channel: ClientChannelWire::Meeting,
                source_time_micros: YESTERDAY,
                recorder: "yuna".into(),
                topic_version: a,
                recorded_at_micros: f.clock.now_micros(),
                targets: vec![
                    target(ClientContextTargetKindWire::Claim, 1, A_TEXT),
                    target(ClientContextTargetKindWire::Decision, 1, WORDING),
                ],
                revision: None,
            }),
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&row.client_statement).unwrap();
        assert!(json.contains("\"kind\":\"opinion\""), "{json}");
        assert!(json.contains("\"question\":null"), "{json}");
    }
    // S-11: the opinion shows what it changed, at the marked versions.
    let read = f.relay(D).await;
    assert_eq!(
        read.opinions[0].context_change,
        Some(ClientContextChangeWire {
            topic_version: t,
            targets: vec![
                target(ClientContextTargetKindWire::Claim, 1, A_TEXT),
                target(ClientContextTargetKindWire::Decision, 1, WORDING),
            ],
        })
    );
    assert!(read.questions[0].answers.is_empty());
}

#[tokio::test]
async fn an_unmarked_opinion_in_an_official_topic_keeps_the_version_and_opens_nothing() {
    let f = Fixture::official().await;
    let a = f.version().await;
    let official = f.stream_version(official_stream_id(f.topic));
    let rows = f.review(C).await.changes;
    let recording = Recording::new(&f);
    let receipt =
        record_client_opinion(&recording.ports(), &human(C), f.opinion_request(Vec::new()))
            .await
            .unwrap();
    assert_eq!(
        (receipt.statement, receipt.context_topic_version),
        (1, None)
    );
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch.expected_versions,
        vec![expected(f.topic, a), expected(f.relay_stream(), 1)],
        "exactly the topic and relay streams"
    );
    assert_eq!(batch.events.len(), 1, "no advance, opening or freeze");
    assert_eq!(recorded_statement(&batch.events[0]).changes, None);
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(
        batch.idempotency.request_digest,
        unmarked_digest(f.topic, OPINION, SPEAKER, MEETING)
    );
    assert_eq!(
        stored_receipt(&batch),
        BTreeMap::from([("statement".to_string(), 1)])
    );
    assert_eq!(recording.minted().len(), 4);

    assert_eq!(f.version().await, a, "the topic version is unchanged");
    assert_eq!(f.stream_version(official_stream_id(f.topic)), official);
    assert_eq!(f.openings(), 0);
    assert_eq!(f.review(C).await.changes, rows, "no S-09 row");
    let read = f.relay(D).await;
    assert_eq!(read.opinions[0].context_change, None);
    let json = serde_json::to_string(&read.opinions[0]).unwrap();
    assert!(!json.contains("context_change"), "{json}");
    assert!(!json.contains("interpretations"), "{json}");
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn people_only_and_invalid_input_make_no_port_call() {
    let f = Fixture::decided().await;
    let recorded = f.opinion_request(Vec::new());
    f.opinion(C, recorded.clone()).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    let opinion = |who: Principal, request: RecordClientOpinionRequest| {
        let recording = recording.clone();
        async move { record_client_opinion(&recording.ports(), &who, request).await }
    };
    let a = f.claim_mark(f.claim_a);
    let nine: Vec<_> = (0..9u128)
        .map(|n| ClientContextMark::Claim {
            id: id(0x900 + n),
            version: 1,
        })
        .collect();
    // The person check comes first.
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(C).to_string(), kind.clone());
        assert_eq!(
            opinion(ai, f.opinion_request(nine.clone())).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
    }
    let long_quote = "w".repeat(4001);
    let long_speaker = "s".repeat(121);
    for (quote, speaker, message) in [
        ("", SPEAKER, QUOTE_EMPTY),
        ("   ", SPEAKER, QUOTE_EMPTY),
        ("a\u{7}b", SPEAKER, QUOTE_CONTROL),
        (long_quote.as_str(), SPEAKER, QUOTE_LONG),
        (OPINION, "", SPEAKER_EMPTY),
        (OPINION, "Ms.\nHan", SPEAKER_CONTROL),
        (OPINION, "Ms.\u{1b}Han", SPEAKER_CONTROL),
        (OPINION, long_speaker.as_str(), SPEAKER_LONG),
        // The client's words are judged first.
        ("", "", QUOTE_EMPTY),
    ] {
        let mut request = f.opinion_request(Vec::new());
        request.quote = quote.into();
        request.speaker = speaker.into();
        assert_eq!(
            opinion(human(C), request).await,
            Err(invalid(message)),
            "{quote:?} / {speaker:?}"
        );
    }
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}'] {
        for value in [format!("{control}Text"), format!("Text{control}")] {
            let mut quote = f.opinion_request(Vec::new());
            quote.quote = value.clone();
            assert_eq!(
                opinion(human(C), quote).await,
                Err(invalid(QUOTE_CONTROL)),
                "quote {value:?}"
            );
            let mut speaker = f.opinion_request(Vec::new());
            speaker.speaker = value.clone();
            assert_eq!(
                opinion(human(C), speaker).await,
                Err(invalid(SPEAKER_CONTROL)),
                "speaker {value:?}"
            );
        }
    }
    // Only UTC midnights reach ports, even for a command with a receipt.
    for source_time_micros in [1, -1, YESTERDAY - 1, YESTERDAY + 1, i64::MIN, i64::MAX] {
        let mut request = recorded.clone();
        request.source_time_micros = source_time_micros;
        assert_eq!(
            opinion(human(C), request).await,
            Err(invalid(DATE_FORMAT)),
            "{source_time_micros}"
        );
    }
    let zero_claim = ClientContextMark::Claim {
        id: f.claim_a,
        version: 0,
    };
    for (marks, message) in [
        (nine.clone(), TOO_MANY_MARKS),
        // The count is judged before duplicates.
        (vec![a; 9], TOO_MANY_MARKS),
        (vec![a, a], DUPLICATE_MARK),
        // Duplicates are judged before version 0.
        (vec![zero_claim, zero_claim], DUPLICATE_MARK),
        (vec![zero_claim], NO_SUCH_TARGET),
        (
            vec![ClientContextMark::Decision { version: 0 }],
            NO_SUCH_TARGET,
        ),
    ] {
        for who in [C, OUTSIDER] {
            assert_eq!(
                opinion(human(who), f.opinion_request(marks.clone())).await,
                Err(invalid(message)),
                "{who}: {marks:?}"
            );
        }
    }
    assert_eq!(recording.calls(), 0, "no guard, read, replay or commit");
    assert!(recording.minted().is_empty(), "no id minted");
    assert_eq!(recording.clock_reads(), 0, "no clock read");
    assert_eq!(f.store.event_count(), count);

    // Eight distinct marks pass the input checks and are judged on the topic.
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_opinion(
            &recording.ports(),
            &human(C),
            f.opinion_request(nine[..8].to_vec())
        )
        .await,
        Err(invalid(NO_SUCH_TARGET))
    );
    assert_eq!(recording.calls(), 3, "guard, snapshot, replay lookup");
    assert_eq!(f.store.event_count(), count);

    // The limits count characters after trimming, and are inclusive.
    let quote = format!("\n{}\n{}\n", "말".repeat(2000), "w".repeat(1999));
    let speaker = "한".repeat(120);
    let mut request = f.opinion_request(Vec::new());
    request.quote = quote.clone();
    request.speaker = format!(" {speaker} ");
    assert_eq!(f.opinion(D, request).await.unwrap().statement, 2);
    let read = f.relay(D).await;
    assert_eq!(
        (
            read.opinions[0].quote.as_str(),
            read.opinions[0].speaker.as_str()
        ),
        (quote.trim(), speaker.as_str())
    );
}

#[tokio::test]
async fn a_late_date_and_unknown_or_stale_marks_are_judged_after_the_membership_check() {
    let f = Fixture::new().await;
    let count = f.store.event_count();
    f.clock.set_time((YESTERDAY + 2 * DAY_MICROS) / 1_000);
    let now = f.clock.now_micros();
    let recording = Recording::new(&f);
    let mut late = f.opinion_request(Vec::new());
    late.source_time_micros = now + 2 * DAY_MICROS;
    assert_eq!(
        record_client_opinion(&recording.ports(), &human(C), late.clone()).await,
        Err(invalid(SAID_AFTER))
    );
    assert_eq!(
        recording.calls(),
        3,
        "judged after the guard, the snapshot and the replay lookup"
    );
    assert_eq!(recording.committed(), 0);
    // A non-member learns nothing about the date or the marks.
    assert_eq!(
        f.opinion(OUTSIDER, late).await,
        Err(WorkbenchError::NotFound)
    );
    let mut not_a_date = f.opinion_request(Vec::new());
    not_a_date.source_time_micros = now + DAY_MICROS + 1;
    assert_eq!(f.opinion(C, not_a_date).await, Err(invalid(DATE_FORMAT)));

    // Unknown, private and mismatched targets read alike.
    let random = id(0xDEAD_C0DE);
    for marks in [
        vec![ClientContextMark::Claim {
            id: random,
            version: 1,
        }],
        vec![ClientContextMark::Claim {
            id: f.material,
            version: 1,
        }],
        vec![ClientContextMark::Invariant {
            id: f.claim_a,
            version: 1,
        }],
        // No decision yet.
        vec![ClientContextMark::Decision { version: 1 }],
    ] {
        assert_eq!(
            f.opinion(C, f.opinion_request(marks.clone())).await,
            Err(invalid(NO_SUCH_TARGET)),
            "{marks:?}"
        );
    }
    // A claim reviewed after the screen was read is a stale mark.
    let stale = f.claim_mark(f.claim_a);
    f.workbench(OWNER, f.review_action(f.claim_a, UNCERTAINTY, None))
        .await;
    let count_after_review = f.store.event_count();
    assert_eq!(
        f.opinion(C, f.opinion_request(vec![stale])).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count_after_review);
    assert_eq!(count_after_review, count + 1, "only the review was written");

    // A day of leeway is allowed.
    let mut tomorrow = f.opinion_request(Vec::new());
    tomorrow.source_time_micros = now + DAY_MICROS;
    assert_eq!(f.opinion(C, tomorrow).await.unwrap().statement, 1);
    assert_eq!(f.store.event_count(), count_after_review + 1);
}

#[tokio::test]
async fn a_non_member_and_a_missing_topic_get_the_same_not_found() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let count = f.store.event_count();
    let outsider = f.opinion(OUTSIDER, f.opinion_request(Vec::new())).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.opinion(OUTSIDER, f.opinion_request(vec![f.claim_mark(f.claim_a)]))
            .await,
        outsider
    );
    assert_eq!(
        f.opinion(
            OUTSIDER,
            f.opinion_request(vec![ClientContextMark::Claim {
                id: id(0xDEAD_C0DE),
                version: 1,
            }])
        )
        .await,
        outsider
    );
    let mut missing = f.opinion_request(Vec::new());
    missing.topic_id = id(0xDEAD_BEEF);
    assert_eq!(f.opinion(C, missing).await, outsider);
    let unparsable = principal("not-a-uuid".into(), ActorKind::Human);
    assert_eq!(
        record_client_opinion(&f.ports(), &unparsable, f.opinion_request(Vec::new())).await,
        outsider
    );

    // A non-member cannot learn which statement numbers exist.
    let not_found = Err(WorkbenchError::NotFound);
    for interprets in [vec![cite(1, 1)], vec![cite(999, 1)], vec![cite(1, 0)]] {
        assert_eq!(
            f.execute(
                OUTSIDER,
                record_claim(P_TEXT, UNCERTAINTY, interprets.clone())
            )
            .await,
            not_found,
            "{interprets:?}"
        );
        assert_eq!(
            f.execute(
                OUTSIDER,
                f.review_action(f.claim_a, UNCERTAINTY, Some(interprets.clone()))
            )
            .await,
            not_found,
            "{interprets:?}"
        );
    }
    let mut missing = f.request(record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]));
    missing.topic_id = id(0xDEAD_BEEF);
    assert_eq!(f.send(C, missing).await, not_found);
    assert_eq!(f.store.event_count(), count, "nothing written");

    // The read: a non-member reads exactly like a missing topic.
    let outsider_read = f.relay_result(OUTSIDER).await;
    assert_eq!(outsider_read, Err(WorkbenchError::NotFound));
    let missing_read = f
        .relay_service()
        .read_reflected(id(C), id(0xDEAD_BEEF))
        .await
        .map(|(read, _)| read);
    assert_eq!(missing_read, outsider_read);
}

#[tokio::test]
async fn opinion_retries_replay_the_first_receipt_and_different_input_conflicts() {
    let f = Fixture::official().await;
    let a = f.version().await;
    let unmarked = f.opinion_request(Vec::new());
    let first = f.opinion(C, unmarked.clone()).await.unwrap();
    let marks = vec![f.claim_mark(f.claim_a), f.decision_mark()];
    let marked = f.opinion_request(marks.clone());
    let second = f.opinion(C, marked.clone()).await.unwrap();
    assert_eq!(
        (
            first.statement,
            first.context_topic_version,
            second.statement,
            second.context_topic_version
        ),
        (1, None, 2, Some(a + 1))
    );
    let count = f.store.event_count();

    // A lost response: the exact retry gets the first receipt, nothing new.
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_opinion(&recording.ports(), &human(C), unmarked.clone()).await,
        Ok(first.clone())
    );
    assert_eq!(
        record_client_opinion(&recording.ports(), &human(C), marked.clone()).await,
        Ok(second.clone())
    );
    assert_eq!(
        recording.calls(),
        6,
        "guard, snapshot and replay lookup each; no commit"
    );
    assert!(recording.minted().is_empty(), "a replay mints no id");
    assert_eq!(recording.clock_reads(), 0, "a replay reads no clock");
    assert_eq!(f.store.event_count(), count, "the replay adds nothing");
    assert_eq!(f.version().await, a + 1, "the topic advanced once");
    assert_eq!(f.relay(B).await.opinions.len(), 2, "two statements");
    assert_eq!(f.openings(), 1);

    // The same command id with other input conflicts and commits nothing.
    let mut quote = unmarked.clone();
    quote.quote = "Different words".into();
    let mut speaker = unmarked.clone();
    speaker.speaker = "Mr. Kim".into();
    let mut channel = unmarked.clone();
    channel.channel = ClientChannel::Call;
    let mut said = unmarked.clone();
    said.source_time_micros = YESTERDAY - DAY_MICROS;
    let mut now_marked = unmarked.clone();
    now_marked.changes = vec![f.claim_mark(f.claim_a)];
    let mut reordered = marked.clone();
    reordered.changes = vec![marks[1], marks[0]];
    let mut fewer = marked.clone();
    fewer.changes = vec![marks[0]];
    let mut unmarked_again = marked.clone();
    unmarked_again.changes = Vec::new();
    for changed in [
        quote,
        speaker,
        channel,
        said,
        now_marked,
        reordered,
        fewer,
        unmarked_again,
    ] {
        assert_eq!(
            f.opinion(C, changed.clone()).await,
            Err(WorkbenchError::Conflict),
            "{changed:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    // The unchanged retries are still the first receipts.
    assert_eq!(f.opinion(C, unmarked.clone()).await, Ok(first));
    assert_eq!(f.opinion(C, marked).await, Ok(second));

    // An answer under the same command id is another command.
    let mut answer = f.answer_request(OPINION);
    answer.command_id = unmarked.command_id;
    assert_eq!(
        record_client_answer(&f.ports(), &human(C), answer)
            .await
            .unwrap()
            .statement,
        Some(3)
    );
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_member_removed_after_recording_an_opinion_gets_no_replay() {
    let f = Fixture::new().await;
    let request = f.opinion_request(Vec::new());
    f.opinion(C, request.clone()).await.unwrap();
    f.remove(C).await;
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_opinion(&recording.ports(), &human(C), request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        recording.lookups(),
        0,
        "no replay before the membership check"
    );
    assert_eq!(recording.calls(), 2, "the guard and the snapshot");
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.relay_result(C).await, Err(WorkbenchError::NotFound));
    // The record stays; the remover reads it under a former member.
    assert_eq!(f.relay(OWNER).await.opinions[0].recorder, FORMER);
}

#[tokio::test]
async fn another_relay_write_between_snapshot_and_commit_conflicts_the_opinion() {
    let f = Arc::new(Fixture::new().await);
    // Another question kept after the opinion's snapshot.
    let request = f.opinion_request(Vec::new());
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.opinion(C, pending_request).await });
    hold.wait_held().await;
    f.pose(D, "Who signs off for legal?").await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only the question committed");
    // The same command, judged on a new snapshot.
    assert_eq!(f.opinion(C, request).await.unwrap().statement, 1);

    // Another statement recorded after the snapshot takes the number; the
    // retry numbers the next.
    let request = f.opinion_request(Vec::new());
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.opinion(D, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.answer(B, ANSWER).await, 2);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.opinion(D, request).await.unwrap().statement, 3);
}

#[tokio::test]
async fn every_failed_commit_stage_rolls_back_the_opinion_and_the_retry_commits_once() {
    for marked in [false, true] {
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
            let marks = if marked {
                vec![f.claim_mark(f.claim_a), f.decision_mark()]
            } else {
                Vec::new()
            };
            let request = f.opinion_request(marks.clone());
            let recording = Recording::new(&f);
            f.store.fail_next_commit_at(stage);
            assert_eq!(
                record_client_opinion(&recording.ports(), &human(C), request.clone()).await,
                Err(WorkbenchError::Unavailable),
                "{marked} {stage:?}"
            );
            let failed = recording.batch();
            assert_eq!(f.store.event_count(), count, "{marked} {stage:?}");
            assert_eq!(f.version().await, version, "{marked} {stage:?}");
            for declared in &failed.expected_versions {
                assert_eq!(
                    f.stream_version(declared.stream_id),
                    declared.version,
                    "{marked} {stage:?}: {declared:?}"
                );
            }
            for write in &failed.content_writes {
                assert!(
                    !matches!(f.store.get(&write.reference).await, Ok(Some(_))),
                    "{marked} {stage:?}: no body"
                );
            }
            assert_eq!(f.openings(), 0, "{marked} {stage:?}");
            let digest = if marked {
                marked_digest(f.topic, &marks)
            } else {
                unmarked_digest(f.topic, OPINION, SPEAKER, MEETING)
            };
            let stored = f
                .store
                .lookup_idempotent(&opinion_key(C, f.topic, request.command_id), digest)
                .await
                .unwrap();
            assert!(stored.is_none(), "{marked} {stage:?}: no receipt");
            assert!(f.relay(D).await.opinions.is_empty(), "{marked} {stage:?}");

            // The retry commits all of it once; replaying it adds nothing.
            let receipt = f.opinion(C, request.clone()).await.unwrap();
            assert_eq!(
                (receipt.statement, receipt.context_topic_version),
                (1, marked.then_some(version + 1)),
                "{marked} {stage:?}"
            );
            let committed = f.store.event_count();
            assert_eq!(
                committed,
                count + if marked { 4 } else { 1 },
                "{marked} {stage:?}"
            );
            assert_eq!(
                f.opinion(C, request).await.unwrap(),
                receipt,
                "{marked} {stage:?}"
            );
            assert_eq!(f.store.event_count(), committed, "{marked} {stage:?}");
            assert_eq!(f.relay(D).await.opinions.len(), 1);
            assert_eq!(f.openings(), usize::from(marked));
            assert_causes_open_reconsideration(&f.store);
        }
    }
}

#[tokio::test]
async fn a_claim_cites_statements_by_number_in_statement_order_declaring_the_relay_stream() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    let version = f.version().await;
    let relay_version = f.stream_version(f.relay_stream());
    let relay_before = f.relay_payloads();
    let recording = Recording::new(&f);
    let request = f.request(record_claim(
        P_TEXT,
        UNCERTAINTY,
        vec![cite(2, 1), cite(1, 1)],
    ));
    let claim = f
        .via(&recording, OWNER, request.clone())
        .await
        .unwrap()
        .target_id;
    assert_eq!(
        recording.calls(),
        5,
        "guard, access check, replay lookup, one snapshot, commit"
    );
    assert_eq!(
        (
            recording.snapshots(),
            recording.accesses(),
            recording.lookups()
        ),
        (1, 1, 1)
    );

    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    // A citing claim declares the relay stream at the judged version (entry
    // 5), so a correction or a later statement committed after the citation
    // judgment conflicts it; it never writes the relay stream.
    let declared: Vec<_> = BTreeMap::from([
        (f.topic, version),
        (claim, 0),
        (f.relay_stream(), relay_version),
    ])
    .into_iter()
    .map(|(stream, version)| expected(stream, version))
    .collect();
    assert_eq!(
        batch.expected_versions, declared,
        "the claim command's own streams and the relay stream it judged"
    );
    assert_eq!(batch.events.len(), 1, "one claim event");
    assert_eq!(batch.events[0].header.stream_id, claim);
    let recorded = recorded_claim(&batch.events[0]);
    assert_eq!(
        recorded.interprets,
        Some(vec![f.citation(1), f.citation(2)]),
        "statement order"
    );
    assert!(recorded.evidence.is_empty(), "a citation is no evidence");
    assert_eq!(
        (recorded.form, recorded.state, recorded.contributor),
        (
            ContributionForm::Claim,
            EpistemicState::Uncertainty,
            id(OWNER)
        )
    );
    let payload = payload_text(&batch.events[0]);
    assert!(payload.contains("interprets"), "{payload}");
    for words in [ANSWER, OPINION, SPEAKER] {
        assert!(!payload.contains(words), "{payload}");
    }
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| write.body.as_str())
        .collect();
    assert_eq!(writes, vec![P_TEXT], "the claim body only");
    assert_eq!(batch.idempotency.request_digest, workbench_digest(&request));

    // The client's statements and the topic version are untouched.
    assert_eq!(f.relay_payloads(), relay_before);
    assert_eq!(f.version().await, version);
    let read = f.relay(B).await;
    let interpreted = vec![interpretation(claim, 1, P_TEXT, UNCERTAINTY, "owner")];
    assert_eq!(interpretations(&read, 1), interpreted);
    assert_eq!(interpretations(&read, 2), interpreted);
    let s02 = f.s02(C).await;
    assert_eq!(
        claim_of(&s02, claim).interprets,
        vec![cite(1, 1), cite(2, 1)]
    );
}

#[tokio::test]
async fn claims_and_reviews_without_citations_keep_their_request_json_digest_and_bytes() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let recording = Recording::new(&f);
    let request = f.request(record_claim(P_TEXT, UNCERTAINTY, Vec::new()));
    let json = serde_json::to_string(&request).unwrap();
    assert!(!json.contains("interprets"), "{json}");
    // A request sent without the key reads as no citation.
    assert_eq!(
        serde_json::from_str::<WorkbenchCommandWire>(&json).unwrap(),
        request
    );
    let claim = f
        .via(&recording, OWNER, request.clone())
        .await
        .unwrap()
        .target_id;
    let batch = recording.batch();
    let digest: [u8; 32] = Sha256::digest(json.as_bytes()).into();
    assert_eq!(batch.idempotency.request_digest, digest);
    assert_eq!(recorded_claim(&batch.events[0]).interprets, None);
    let payload = payload_text(&batch.events[0]);
    assert!(!payload.contains("interprets"), "{payload}");

    let recording = Recording::new(&f);
    let review = f.request(f.review_action(claim, CONDITIONAL, None));
    let json = serde_json::to_string(&review).unwrap();
    assert!(!json.contains("interprets"), "{json}");
    assert_eq!(
        serde_json::from_str::<WorkbenchCommandWire>(&json).unwrap(),
        review
    );
    f.via(&recording, OWNER, review).await.unwrap();
    let batch = recording.batch();
    let digest: [u8; 32] = Sha256::digest(json.as_bytes()).into();
    assert_eq!(batch.idempotency.request_digest, digest);
    assert_eq!(reviewed_claim(&batch.events[0]).interprets, None);
    let payload = payload_text(&batch.events[0]);
    assert!(!payload.contains("interprets"), "{payload}");

    // Neither read grows a key for an uncited claim.
    let s02 = serde_json::to_string(claim_of(&f.s02(D).await, claim)).unwrap();
    assert!(!s02.contains("interprets"), "{s02}");
    let read = f.relay(D).await;
    assert!(interpretations(&read, 1).is_empty());
    let answer = serde_json::to_string(&read.questions[0].answers[0]).unwrap();
    assert!(!answer.contains("interpretations"), "{answer}");
}

#[tokio::test]
async fn a_review_keeps_replaces_or_clears_the_citations_and_never_touches_the_statements() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    let p = f
        .workbench(
            OWNER,
            record_claim(P_TEXT, CONDITIONAL, vec![cite(1, 1), cite(2, 1)]),
        )
        .await;
    let relay_before = f.relay_payloads();
    let statements_before = statements_only(f.relay(D).await);
    let version = f.version().await;

    // No citations in the review: they stay.
    let recording = Recording::new(&f);
    let keep = f.request(f.review_action(p, UNCERTAINTY, None));
    f.via(&recording, OWNER, keep).await.unwrap();
    let batch = recording.batch();
    assert!(
        batch
            .expected_versions
            .iter()
            .all(|declared| declared.stream_id != f.relay_stream()),
        "a review without citations never declares the relay stream"
    );
    assert_eq!(batch.events.len(), 1);
    assert_eq!(reviewed_claim(&batch.events[0]).interprets, None);
    assert!(!payload_text(&batch.events[0]).contains("interprets"));
    assert_eq!(f.claim_version(p), 2);
    let read = f.relay(D).await;
    let kept = vec![interpretation(p, 2, P_TEXT, UNCERTAINTY, "owner")];
    assert_eq!(interpretations(&read, 1), kept);
    assert_eq!(interpretations(&read, 2), kept);
    assert_eq!(
        claim_of(&f.s02(D).await, p).interprets,
        vec![cite(1, 1), cite(2, 1)]
    );

    // Another member replaces them; the author stays the contributor.
    f.workbench(B, f.review_action(p, CONDITIONAL, Some(vec![cite(1, 1)])))
        .await;
    let event = f.last_claim_event(p);
    assert_eq!(reviewed_claim(&event).interprets, Some(vec![f.citation(1)]));
    let read = f.relay(D).await;
    assert_eq!(
        interpretations(&read, 1),
        vec![interpretation(p, 3, P_TEXT, CONDITIONAL, "owner")]
    );
    assert!(interpretations(&read, 2).is_empty());
    assert_eq!(claim_of(&f.s02(D).await, p).interprets, vec![cite(1, 1)]);

    // An empty list clears them, stored as a present empty list.
    f.workbench(OWNER, f.review_action(p, UNCERTAINTY, Some(Vec::new())))
        .await;
    let event = f.last_claim_event(p);
    assert_eq!(reviewed_claim(&event).interprets, Some(Vec::new()));
    assert!(payload_text(&event).contains("interprets"));
    let read = f.relay(D).await;
    assert!(interpretations(&read, 1).is_empty());
    assert!(interpretations(&read, 2).is_empty());
    let s02 = f.s02(D).await;
    assert!(claim_of(&s02, p).interprets.is_empty());
    let json = serde_json::to_string(claim_of(&s02, p)).unwrap();
    assert!(!json.contains("interprets"), "{json}");

    // A later review without citations keeps them cleared.
    f.workbench(OWNER, f.review_action(p, CONDITIONAL, None))
        .await;
    assert!(interpretations(&f.relay(D).await, 1).is_empty());

    // The client's statements never changed.
    assert_eq!(f.relay_payloads(), relay_before);
    assert_eq!(statements_only(f.relay(D).await), statements_before);
    assert_eq!(f.version().await, version);
}

#[tokio::test]
async fn an_accepted_objection_review_keeps_the_citations() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let public = f
        .workbench(OWNER, register_material(PUBLIC_TITLE, "Topic members"))
        .await;
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    let objection = f
        .workbench(
            C,
            WorkbenchActionWire::RaiseObjection {
                claim_id: p,
                version: 1,
                cited_evidence: None,
                reason: "Check what the client meant".into(),
            },
        )
        .await;
    let relay_before = f.relay_payloads();
    f.workbench(
        B,
        WorkbenchActionWire::ResolveObjection {
            objection_id: objection,
            version: 1,
            claim_version: 1,
            status: "Accepted".into(),
            known_reason: None,
            state: VERIFIED.into(),
            evidence: vec![MaterialCitationWire {
                material_id: public,
                version: 1,
            }],
            condition: None,
            result: "Confirmed with the minutes".into(),
        },
    )
    .await;
    let event = f.last_claim_event(p);
    let review = reviewed_claim(&event);
    assert_eq!(review.state, EpistemicState::VerifiedFact);
    assert_eq!(review.interprets, None, "the objection review keeps them");
    assert!(!payload_text(&event).contains("interprets"));
    assert_eq!(
        interpretations(&f.relay(D).await, 1),
        vec![interpretation(p, 2, P_TEXT, VERIFIED, "owner")]
    );
    assert_eq!(claim_of(&f.s02(D).await, p).interprets, vec![cite(1, 1)]);
    assert_eq!(f.relay_payloads(), relay_before);
}

#[tokio::test]
async fn citations_alone_never_make_a_verified_fact() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let count = f.store.event_count();
    let claims = f.s02(OWNER).await.claims.len();
    assert_eq!(
        f.execute(OWNER, record_claim(P_TEXT, VERIFIED, vec![cite(1, 1)]))
            .await,
        Err(invalid(NO_EVIDENCE_RECORD))
    );
    assert_eq!(
        f.execute(
            OWNER,
            WorkbenchActionWire::ReviewClaim {
                claim_id: f.claim_a,
                version: 1,
                condition: None,
                state: VERIFIED.into(),
                evidence: Vec::new(),
                result: "Confirmed by the client".into(),
                interprets: Some(vec![cite(1, 1)]),
            },
        )
        .await,
        Err(invalid(NO_EVIDENCE_REVIEW))
    );
    assert_eq!(f.store.event_count(), count, "nothing written");
    assert_eq!(f.s02(OWNER).await.claims.len(), claims);
    assert_eq!(f.claim_version(f.claim_a), 1);
    assert!(interpretations(&f.relay(D).await, 1).is_empty());

    // With readable evidence the same citation records a verified fact: the
    // evidence is the material alone.
    let verified = f
        .workbench(
            B,
            WorkbenchActionWire::RecordClaim {
                body: Q_TEXT.into(),
                form: "Claim".into(),
                state: VERIFIED.into(),
                evidence: vec![MaterialCitationWire {
                    material_id: f.material,
                    version: 1,
                }],
                condition: None,
                scope: None,
                review_result: Some("Checked the notes".into()),
                interprets: vec![cite(1, 1)],
            },
        )
        .await;
    let event = f.last_claim_event(verified);
    let recorded = recorded_claim(&event);
    assert_eq!(
        recorded.evidence,
        vec![MaterialCitation {
            material_id: f.material,
            version: 1,
        }]
    );
    assert_eq!(recorded.interprets, Some(vec![f.citation(1)]));
    assert_eq!(
        interpretations(&f.relay(D).await, 1),
        vec![interpretation(verified, 1, Q_TEXT, VERIFIED, "mina")]
    );
}

#[tokio::test]
async fn unknown_foreign_and_zero_version_numbers_read_alike_after_authorization() {
    let store = Arc::new(MemoryCommitPort::default());
    let f = Fixture::in_store(store.clone(), 0, true).await;
    let other = Fixture::in_store(store, 1, true).await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    // Statement 3 exists only in the other topic, where C is a member too.
    for statement in 1..=3 {
        assert_eq!(
            other.record_opinion(C, Vec::new()).await.statement,
            statement
        );
    }
    let count = f.store.event_count();
    let unknown = Err(invalid(NO_SUCH_STATEMENT));
    for interprets in [
        vec![cite(3, 1)],
        vec![cite(999, 1)],
        vec![cite(1, 0)],
        vec![cite(0, 1)],
        // One unknown among known numbers.
        vec![cite(1, 1), cite(999, 1)],
        // An unknown number wins over a stale version.
        vec![cite(1, 2), cite(3, 1)],
    ] {
        for action in [
            record_claim(P_TEXT, UNCERTAINTY, interprets.clone()),
            f.review_action(f.claim_a, UNCERTAINTY, Some(interprets.clone())),
        ] {
            let recording = Recording::new(&f);
            let result = f.via(&recording, C, f.request(action)).await;
            assert_eq!(result, unknown, "{interprets:?}");
            assert_eq!(
                (recording.accesses(), recording.lookups()),
                (1, 1),
                "judged after the access check and the replay lookup: {interprets:?}"
            );
            assert_eq!(recording.committed(), 0);
            let text = format!("{result:?}");
            assert!(uuids(&text).is_empty(), "{text}");
        }
    }
    assert_eq!(f.store.event_count(), count);
    assert!(interpretations(&f.relay(C).await, 1).is_empty());
}

#[tokio::test]
async fn stale_versions_conflict_and_count_and_repeats_are_refused_in_order() {
    let f = Fixture::new().await;
    for n in 1..=8u64 {
        let statement = if n % 2 == 1 {
            f.answer(C, &format!("Answer {n}")).await
        } else {
            f.record_opinion(D, Vec::new()).await.statement
        };
        assert_eq!(statement, n);
    }
    let count = f.store.event_count();
    for (interprets, refusal) in [
        (vec![cite(1, 2)], WorkbenchError::Conflict),
        (
            (1..=9).map(|statement| cite(statement, 1)).collect(),
            invalid(TOO_MANY_CITED),
        ),
        // The count is judged before repeats.
        (vec![cite(1, 1); 9], invalid(TOO_MANY_CITED)),
        (vec![cite(1, 1), cite(1, 1)], invalid(DUPLICATE_CITED)),
        // A repeat is by number, whatever the version.
        (vec![cite(1, 1), cite(1, 2)], invalid(DUPLICATE_CITED)),
        // Repeats are judged before unknown numbers and version 0.
        (vec![cite(999, 1), cite(999, 1)], invalid(DUPLICATE_CITED)),
        (vec![cite(1, 0), cite(1, 0)], invalid(DUPLICATE_CITED)),
    ] {
        assert_eq!(
            f.execute(OWNER, record_claim(P_TEXT, UNCERTAINTY, interprets.clone()))
                .await,
            Err(refusal.clone()),
            "record {interprets:?}"
        );
        assert_eq!(
            f.execute(
                OWNER,
                f.review_action(f.claim_a, UNCERTAINTY, Some(interprets.clone()))
            )
            .await,
            Err(refusal),
            "review {interprets:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);

    // Eight statements, cited in any order, are stored in statement order.
    let claim = f
        .workbench(
            OWNER,
            record_claim(
                P_TEXT,
                UNCERTAINTY,
                (1..=8).rev().map(|statement| cite(statement, 1)).collect(),
            ),
        )
        .await;
    let event = f.last_claim_event(claim);
    assert_eq!(
        recorded_claim(&event).interprets,
        Some((1..=8).map(|statement| f.citation(statement)).collect())
    );
    assert_eq!(
        claim_of(&f.s02(B).await, claim).interprets,
        (1..=8)
            .map(|statement| cite(statement, 1))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_member_removed_after_recording_a_citing_claim_gets_no_replay() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let request = f.request(record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]));
    let first = f.send(C, request.clone()).await.unwrap();
    let count = f.store.event_count();
    // A current member's lost response replays the first result.
    assert_eq!(f.send(C, request.clone()).await, Ok(first.clone()));
    assert_eq!(f.store.event_count(), count);

    f.remove(C).await;
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    assert_eq!(
        f.via(&recording, C, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        recording.lookups(),
        0,
        "authorization comes before the replay"
    );
    assert_eq!(recording.calls(), 2, "the guard and the access check");
    assert_eq!(f.store.event_count(), count);
    // The interpretation stays, written by a former member.
    assert_eq!(
        interpretations(&f.relay(OWNER).await, 1),
        vec![interpretation(
            first.target_id,
            1,
            P_TEXT,
            UNCERTAINTY,
            FORMER
        )]
    );
}

#[tokio::test]
async fn claim_retries_replay_the_first_result_and_other_citations_conflict() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    let request = f.request(record_claim(
        P_TEXT,
        UNCERTAINTY,
        vec![cite(1, 1), cite(2, 1)],
    ));
    let first = f.send(OWNER, request.clone()).await.unwrap();
    let count = f.store.event_count();
    // A lost response: the same request gets the same claim, recorded once.
    assert_eq!(f.send(OWNER, request.clone()).await, Ok(first.clone()));
    assert_eq!(f.store.event_count(), count);
    let bodies = f
        .s02(OWNER)
        .await
        .claims
        .iter()
        .filter(|claim| claim.body == P_TEXT)
        .count();
    assert_eq!(bodies, 1);
    for interprets in [vec![cite(1, 1)], vec![cite(2, 1), cite(1, 1)], Vec::new()] {
        let mut changed = request.clone();
        if let WorkbenchActionWire::RecordClaim {
            interprets: cited, ..
        } = &mut changed.action
        {
            *cited = interprets.clone();
        }
        assert_eq!(
            f.send(OWNER, changed).await,
            Err(WorkbenchError::Conflict),
            "{interprets:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);

    let review = f.request(f.review_action(first.target_id, UNCERTAINTY, Some(vec![cite(2, 1)])));
    let reviewed = f.send(OWNER, review.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.send(OWNER, review.clone()).await, Ok(reviewed));
    assert_eq!(f.store.event_count(), count);
    for interprets in [None, Some(Vec::new()), Some(vec![cite(1, 1)])] {
        let mut changed = review.clone();
        if let WorkbenchActionWire::ReviewClaim {
            interprets: cited, ..
        } = &mut changed.action
        {
            *cited = interprets.clone();
        }
        assert_eq!(
            f.send(OWNER, changed).await,
            Err(WorkbenchError::Conflict),
            "{interprets:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        cited_by(&f.relay(D).await, 2),
        vec![first.target_id],
        "the replayed review"
    );
}

#[tokio::test]
async fn citing_claims_conflict_with_later_relay_writes_and_uncited_records_commit_side_by_side() {
    let f = Arc::new(Fixture::new().await);
    assert_eq!(f.answer(C, ANSWER).await, 1);
    // Relay records kept after the citing claim's snapshot: the citing claim
    // declares the relay stream (entry 5), so a correction or a later
    // statement can never slip between its citation judgment and its commit.
    // The claim conflicts and the same command, judged again, commits.
    let request = f.request(record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]));
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.send(OWNER, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.answer(D, "A later answer").await, 2);
    assert_eq!(f.record_opinion(C, Vec::new()).await.statement, 3);
    f.pose(B, "Who signs off for legal?").await;
    hold.release();
    assert!(matches!(
        pending.await.unwrap(),
        Err(WorkbenchError::Conflict)
    ));
    assert!(cited_by(&f.relay(D).await, 1).is_empty(), "nothing cites 1");
    let p = f
        .send(OWNER, request)
        .await
        .expect("the citing claim commits on a new snapshot")
        .target_id;
    assert_eq!(cited_by(&f.relay(D).await, 1), vec![p]);

    // A citing claim recorded after an opinion's snapshot.
    let request = f.opinion_request(Vec::new());
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.opinion(D, request).await });
    hold.wait_held().await;
    let q = f
        .workbench(B, record_claim(Q_TEXT, UNCERTAINTY, vec![cite(3, 1)]))
        .await;
    hold.release();
    assert_eq!(
        pending
            .await
            .unwrap()
            .expect("the opinion commits")
            .statement,
        4
    );
    let read = f.relay(OWNER).await;
    assert_eq!(cited_by(&read, 3), vec![q]);
    assert!(cited_by(&read, 4).is_empty());
}

#[tokio::test]
async fn another_topics_opinion_and_interpretation_leave_this_topic_unchanged() {
    let store = Arc::new(MemoryCommitPort::default());
    let f = Fixture::in_store(store.clone(), 0, true).await;
    let other = Fixture::in_store(store, 1, true).await;
    let version = other.version().await;
    let relay = normalized(other.relay(C).await);
    let s02 = workbench_normalized(other.s02(C).await);
    let relay_events = other.relay_payloads();

    assert_eq!(f.answer(C, ANSWER).await, 1);
    f.record_opinion(C, vec![f.claim_mark(f.claim_a)]).await;
    f.workbench(
        OWNER,
        record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1), cite(2, 1)]),
    )
    .await;

    assert_eq!(other.version().await, version);
    assert_eq!(normalized(other.relay(C).await), relay);
    assert_eq!(workbench_normalized(other.s02(C).await), s02);
    assert_eq!(other.relay_payloads(), relay_events);
    // The other topic's numbers are its own.
    assert_eq!(
        other
            .execute(OWNER, record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
            .await,
        Err(invalid(NO_SUCH_STATEMENT))
    );
}

#[tokio::test]
async fn topics_without_opinions_or_citations_keep_their_read_keys() {
    // No statements: neither S-02 key is written.
    let bare = Fixture::in_store(Arc::new(MemoryCommitPort::default()), 0, false).await;
    let read = bare.s02(D).await;
    assert!(read.client_statements.is_empty());
    let json = serde_json::to_string(&read).unwrap();
    assert!(!json.contains("client_statements"), "{json}");
    let f = Fixture::new().await;
    let json = serde_json::to_string(&f.s02(D).await).unwrap();
    assert!(!json.contains("client_statements"), "{json}");
    assert!(!json.contains("interprets"), "{json}");
    let json = serde_json::to_string(&f.relay(D).await).unwrap();
    assert!(!json.contains("opinions"), "{json}");

    // An answer without interpretations keeps the entry 1 and 3 keys.
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let read = f.relay(D).await;
    assert!(read.opinions.is_empty());
    assert!(interpretations(&read, 1).is_empty());
    let json = serde_json::to_string(&read).unwrap();
    assert!(!json.contains("opinions"), "{json}");
    assert!(!json.contains("interpretations"), "{json}");
    let json = serde_json::to_string(&f.s02(D).await).unwrap();
    assert!(json.contains("client_statements"), "{json}");
    assert!(!json.contains("interprets"), "{json}");

    // Claim events stored before this entry carry no key and decode as no
    // citation.
    let review = ClaimReviewed {
        schema_version: 1,
        claim_id: f.claim_a,
        topic_id: f.topic,
        state: EpistemicState::Uncertainty,
        evidence: Vec::new(),
        condition: None,
        result: ContentRef {
            content_id: id(0xC0_7E01),
            version: 1,
        },
        reviewer: id(OWNER),
        interprets: None,
    };
    let json = serde_json::to_string(&review).unwrap();
    assert!(!json.contains("interprets"), "{json}");
    assert_eq!(
        serde_json::from_str::<ClaimReviewed>(&json).unwrap(),
        review
    );
}

#[tokio::test]
async fn the_s11_read_shows_current_interpretations_in_claim_order_by_handle() {
    let f = Fixture::new().await;
    let version = f.version().await;
    f.clock.set_time(NOW_MS + 1_000);
    assert_eq!(f.answer(C, ANSWER).await, 1);
    f.clock.set_time(NOW_MS + 2_000);
    assert_eq!(f.record_opinion(D, Vec::new()).await.statement, 2);
    f.clock.set_time(NOW_MS + 3_000);
    let mut third = f.opinion_request(Vec::new());
    third.quote = "We can wait a month.".into();
    third.channel = ClientChannel::Call;
    assert_eq!(f.opinion(C, third).await.unwrap().statement, 3);
    // Claims in record order: P cites 1, Q cites 2 and 1, R cites 2 and S
    // cites 1 until it is cleared.
    let p = f
        .workbench(OWNER, record_claim(P_TEXT, CONDITIONAL, vec![cite(1, 1)]))
        .await;
    let q = f
        .workbench(
            B,
            record_claim(Q_TEXT, CONDITIONAL, vec![cite(2, 1), cite(1, 1)]),
        )
        .await;
    let r = f
        .workbench(D, record_claim(R_TEXT, UNCERTAINTY, vec![cite(2, 1)]))
        .await;
    let s = f
        .workbench(OWNER, record_claim(S_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
        .await;
    f.workbench(OWNER, f.review_action(s, UNCERTAINTY, Some(Vec::new())))
        .await;
    // B reviews P: the citation stays and the author is the contributor.
    f.workbench(B, f.review_action(p, UNCERTAINTY, None)).await;
    f.remove(D).await;
    f.clock.set_time(NOW_MS + 9_000);

    let read = f.relay(OWNER).await;
    assert_eq!(read.read_at_micros, (NOW_MS + 9_000) * 1_000);
    assert_eq!(
        read.opinions,
        vec![
            ClientOpinionWire {
                statement: 3,
                quote: "We can wait a month.".into(),
                speaker: SPEAKER.into(),
                channel: ClientChannelWire::Call,
                source_time_micros: YESTERDAY,
                recorder: "yuna".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 3_000) * 1_000,
                context_change: None,
                interpretations: Vec::new(),
                corrections: Vec::new(),
                superseded_by: None,
                supersedes: None,
            },
            ClientOpinionWire {
                statement: 2,
                quote: OPINION.into(),
                speaker: SPEAKER.into(),
                channel: ClientChannelWire::Meeting,
                source_time_micros: YESTERDAY,
                recorder: FORMER.into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 2_000) * 1_000,
                context_change: None,
                interpretations: vec![
                    interpretation(q, 1, Q_TEXT, CONDITIONAL, "mina"),
                    interpretation(r, 1, R_TEXT, UNCERTAINTY, FORMER),
                ],
                corrections: Vec::new(),
                superseded_by: None,
                supersedes: None,
            },
        ],
        "newest first"
    );
    assert_eq!(
        read.questions[0].answers,
        vec![ClientAnswerWire {
            statement: 1,
            quote: ANSWER.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Email,
            source_time_micros: YESTERDAY,
            recorder: "yuna".into(),
            topic_version: version,
            recorded_at_micros: (NOW_MS + 1_000) * 1_000,
            context_change: None,
            interpretations: vec![
                interpretation(p, 2, P_TEXT, UNCERTAINTY, "owner"),
                interpretation(q, 1, Q_TEXT, CONDITIONAL, "mina"),
            ],
            corrections: Vec::new(),
            superseded_by: None,
            supersedes: None,
        }],
        "only the claims citing it now, in claim record order"
    );
    let json = serde_json::to_string(&read.opinions[0]).unwrap();
    assert!(!json.contains("interpretations"), "{json}");
}

#[tokio::test]
async fn every_member_reads_the_same_s11_with_only_claim_and_invariant_ids() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    f.record_opinion(D, vec![f.claim_mark(f.claim_b)]).await;
    let p = f
        .workbench(
            B,
            record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1), cite(2, 1)]),
        )
        .await;
    f.workbench(
        OWNER,
        f.review_action(f.claim_a, CONDITIONAL, Some(vec![cite(2, 1)])),
    )
    .await;
    let mut secrets = vec![f.material.to_string(), PRIVATE_TITLE.to_string()];
    for number in [1, 2] {
        let (event_id, statement) = f.statement_event(number);
        secrets.extend([
            event_id.to_string(),
            statement.statement_id.to_string(),
            statement.quote.content_id.to_string(),
            statement.speaker.content_id.to_string(),
        ]);
    }
    let allowed: BTreeSet<Uuid> = [f.claim_a, f.claim_b, f.invariant, p].into_iter().collect();
    let reference = normalized(f.relay(OWNER).await);
    assert_eq!(cited_by(&reference, 1), vec![p]);
    assert_eq!(
        cited_by(&reference, 2),
        vec![f.claim_a, p],
        "claim record order"
    );
    assert!(uuids(&serde_json::to_string(&reference).unwrap()).contains(&p));
    for (step, viewer) in MEMBERS.into_iter().enumerate() {
        f.clock.set_time(NOW_MS + 10_000 + step as i64);
        let read = f.relay(viewer).await;
        assert_eq!(
            read.read_at_micros,
            (NOW_MS + 10_000 + step as i64) * 1_000,
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&read).unwrap();
        assert!(uuids(&json).is_subset(&allowed), "viewer {viewer}: {json}");
        for secret in &secrets {
            assert!(!json.contains(secret), "viewer {viewer}: {secret}");
        }
        assert_eq!(normalized(read), reference, "viewer {viewer}");
    }
    assert_eq!(
        f.relay_result(OUTSIDER).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn the_s11_read_takes_one_snapshot_one_recheck_and_reads_each_body_once() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    f.record_opinion(D, vec![f.claim_mark(f.claim_a)]).await;
    // Claim A is a candidate, a marked target and both statements'
    // interpretation; P interprets both too.
    f.workbench(
        OWNER,
        f.review_action(f.claim_a, CONDITIONAL, Some(vec![cite(1, 1), cite(2, 1)])),
    )
    .await;
    f.workbench(
        B,
        record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1), cite(2, 1)]),
    )
    .await;
    let snapshot = f.snapshot().await;
    let mut shown = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::ClaimRecorded(event) => {
                shown.insert((event.body.content_id, event.body.version));
            }
            DomainEvent::TopicInvariantProposed(event) => {
                shown.insert((event.statement.content_id, event.statement.version));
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
    // Three claim bodies, the invariant, the question and two statements.
    assert_eq!(shown.len(), 9);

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
    let (read, position) = service.read_reflected(id(D), f.topic).await.unwrap();
    assert_eq!(cited_by(&read, 1).len(), 2);
    assert_eq!(cited_by(&read, 2).len(), 2);
    assert_eq!(reads.snapshots(), 1, "one snapshot");
    assert_eq!(reads.calls(), 1, "nothing but the snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    assert_eq!(position, snapshot.access.authorization_position);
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
    assert_eq!(normalized(read), normalized(f.relay(D).await));
}

#[tokio::test]
async fn the_s02_read_lists_statements_and_claim_citations_by_number() {
    let f = Fixture::new().await;
    assert_eq!(f.answer(C, ANSWER).await, 1);
    let mut earlier = f.opinion_request(Vec::new());
    earlier.source_time_micros = YESTERDAY - DAY_MICROS;
    assert_eq!(f.opinion(D, earlier).await.unwrap().statement, 2);
    let p = f
        .workbench(
            OWNER,
            record_claim(P_TEXT, UNCERTAINTY, vec![cite(2, 1), cite(1, 1)]),
        )
        .await;
    let candidates = |opinion_recorder: &str| {
        vec![
            ClientStatementCandidateWire {
                statement: 1,
                version: 1,
                kind: ClientStatementKindWire::Answer,
                question: Some(1),
                recorder: "yuna".into(),
                source_time_micros: YESTERDAY,
                superseded_by: None,
            },
            ClientStatementCandidateWire {
                statement: 2,
                version: 1,
                kind: ClientStatementKindWire::Opinion,
                question: None,
                recorder: opinion_recorder.into(),
                source_time_micros: YESTERDAY - DAY_MICROS,
                superseded_by: None,
            },
        ]
    };
    let mut secrets = vec![ANSWER.to_string(), OPINION.to_string(), SPEAKER.to_string()];
    for number in [1, 2] {
        let (event_id, statement) = f.statement_event(number);
        secrets.extend([
            event_id.to_string(),
            statement.statement_id.to_string(),
            statement.quote.content_id.to_string(),
            statement.speaker.content_id.to_string(),
        ]);
    }
    for viewer in MEMBERS {
        let read = f.s02(viewer).await;
        assert_eq!(
            read.client_statements,
            candidates("dara"),
            "viewer {viewer}"
        );
        assert_eq!(
            claim_of(&read, p).interprets,
            vec![cite(1, 1), cite(2, 1)],
            "viewer {viewer}"
        );
        for claim in [f.claim_a, f.claim_b] {
            assert!(claim_of(&read, claim).interprets.is_empty());
        }
        let json = serde_json::to_string(&read).unwrap();
        for secret in &secrets {
            assert!(!json.contains(secret), "viewer {viewer}: {secret}");
        }
        let candidate = serde_json::to_string(&read.client_statements[1]).unwrap();
        assert!(candidate.contains("\"kind\":\"opinion\""), "{candidate}");
        assert!(candidate.contains("\"question\":null"), "{candidate}");
    }
    // A removed recorder is a former member, never an id.
    f.remove(D).await;
    let read = f.s02(OWNER).await;
    assert_eq!(read.client_statements, candidates(FORMER));
    let json = serde_json::to_string(&read).unwrap();
    assert!(!json.contains(&id(D).to_string()), "{json}");
    assert_eq!(
        f.execute(D, record_claim(Q_TEXT, UNCERTAINTY, vec![cite(1, 1)]))
            .await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn statements_and_citations_add_no_s02_snapshot_or_body_read() {
    let with = Fixture::new().await;
    let without = Fixture::new().await;
    let before = without.counted_s02(OWNER).await;
    assert_eq!(with.answer(C, ANSWER).await, 1);
    assert_eq!(with.record_opinion(D, Vec::new()).await.statement, 2);
    with.workbench(
        OWNER,
        record_claim(P_TEXT, UNCERTAINTY, vec![cite(1, 1), cite(2, 1)]),
    )
    .await;
    without
        .workbench(OWNER, record_claim(P_TEXT, UNCERTAINTY, Vec::new()))
        .await;
    let cited = with.counted_s02(OWNER).await;
    let plain = without.counted_s02(OWNER).await;
    assert_eq!(cited.read.client_statements.len(), 2);
    assert!(plain.read.client_statements.is_empty());
    assert_eq!(
        (cited.snapshots, cited.accesses),
        (before.snapshots, before.accesses),
        "the snapshots and the access recheck of a read before this entry"
    );
    assert_eq!(
        (cited.snapshots, cited.accesses, cited.bodies.len()),
        (plain.snapshots, plain.accesses, plain.bodies.len()),
        "statements and citations read no body"
    );
    let mut statement_bodies = BTreeSet::new();
    for number in [1, 2] {
        let statement = with.statement_event(number).1;
        statement_bodies.insert((statement.quote.content_id, statement.quote.version));
        statement_bodies.insert((statement.speaker.content_id, statement.speaker.version));
    }
    assert!(
        cited
            .bodies
            .iter()
            .all(|body| !statement_bodies.contains(body)),
        "{:?}",
        cited.bodies
    );
}
