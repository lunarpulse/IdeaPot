// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay against the in-memory ledger: any current topic member, related
//! or not, keeps a question for the client and records the client's answer
//! (verbatim words, who said it as display text, channel and the day it was
//! said) on the topic's one relay stream without moving the topic version.
//! Batches declare exactly the topic and relay streams with no topic-wide
//! guard and write one event; the person check and input validation make no
//! port call; replays are served only after the membership check; commands
//! read the clock once and mint ids in a fixed order; and the S-11 read takes
//! one snapshot and one access recheck, names current members by handle only
//! and is the same for every current member.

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
    client_relay_stream_id, fold_client_relay, handle_membership, handle_open_topic,
    handle_understanding, pose_client_question, record_client_answer,
    testkit::{
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ClientChannel, ClientQuestionPosed, ClientRelayEvent,
    ClientRelayReceipt, ClientRelayService, ClientStatementKind, ClientStatementRecorded,
    ClockPort, CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef,
    ContentStorePort, DomainEvent, EventId, ExpectedStreamVersion, IdPort, IdempotencyKey,
    MembershipAction, MembershipRequest, OpenTopicRequest, PortError, PoseClientQuestionRequest,
    Principal, RecordClientAnswerRequest, RecordedDomainEvent, TopicAccessSnapshot,
    TopicCommandPorts, UnderstandingReads, Uuid, WorkbenchError, WorkbenchReadPort,
    WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    understanding::{UnderstandingActionWire, UnderstandingCommandWire},
    ClientAnswerWire, ClientChannelWire, ClientQuestionStatusWire, ClientQuestionWire,
    ClientRelayWire,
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
const NO_SUCH: MessageCodeWire = MessageCodeWire::NoSuchClientQuestion;
const SAID_AFTER: MessageCodeWire = MessageCodeWire::ClientSaidInFuture;
const QUESTION_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientQuestion,
};
const QUESTION_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientQuestion,
};
const QUESTION_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ClientQuestion,
    limit: 1000,
};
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
const FORMER: &str = "a former member";

const QUESTION: &str = "Does the pilot need the finance team's sign-off?";
const QUOTE: &str = "Yes. Finance signs off before any rollout.";
const SPEAKER: &str = "Ms. Han, client PM";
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

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn pose_digest(topic: Uuid, question: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-v1");
    hasher.update(topic.as_bytes());
    lp(&mut hasher, question);
    hasher.finalize().into()
}

fn answer_digest(
    topic: Uuid,
    question: u64,
    quote: &str,
    speaker: &str,
    channel: u8,
    source_time_micros: i64,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-answer-v1");
    hasher.update(topic.as_bytes());
    hasher.update(question.to_be_bytes());
    lp(&mut hasher, quote);
    lp(&mut hasher, speaker);
    hasher.update([channel]);
    hasher.update(source_time_micros.to_be_bytes());
    hasher.finalize().into()
}

fn key(who: u128, command_type: &str, topic: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: command_type.into(),
        scope_marker: topic.to_string(),
        key: command,
    }
}

fn relay_event(recorded: &RecordedDomainEvent) -> &ClientRelayEvent {
    match &recorded.event {
        DomainEvent::ClientRelay(event) => event,
        other => panic!("not a client relay event: {other:?}"),
    }
}

/// The read without its read time, the only field that may differ between
/// two reads of the same records.
fn normalized(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read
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

/// What lands when the S-11 read rechecks access, after its snapshot.
enum Change {
    Remove(u128),
    Advance,
    Relay,
}

/// Commits `change` when the read rechecks access.
struct DuringRecheck {
    fixture: Arc<Fixture>,
    change: Change,
}

#[async_trait]
impl AccessReadPort for DuringRecheck {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        match self.change {
            Change::Remove(member) => self.fixture.remove(member).await,
            Change::Advance => self.fixture.advance().await,
            Change::Relay => {
                self.fixture
                    .pose_now(B, "Who signs off for legal?")
                    .await
                    .expect("a relay write during the recheck");
            }
        }
        self.fixture.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.fixture.store.topic_access_snapshots(principal).await
    }
}

/// The owner opens the topic and admits B, C and D; the owner and B are
/// related, C and D are not.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<FakeId>,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        Self::in_store(Arc::new(MemoryCommitPort::default()), 0).await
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
            base: 0xC11E_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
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

    /// The owner poses a key question: the topic stream advances.
    async fn advance(&self) {
        let before = self.version().await;
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            self.ids.as_ref(),
            self.clock.as_ref(),
            &human(OWNER),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action: UnderstandingActionWire::PoseKeyQuestion {
                    question: format!("Who reviews the pilot after Topic v{before}?"),
                },
            },
        )
        .await
        .expect("key question");
        assert_eq!(self.version().await, before + 1, "the topic advanced");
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

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: self.ids.as_ref(),
            clock: self.clock.as_ref(),
        }
    }

    fn pose_request(&self, question: &str) -> PoseClientQuestionRequest {
        PoseClientQuestionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question: question.into(),
        }
    }

    async fn pose_as(
        &self,
        who: &Principal,
        request: PoseClientQuestionRequest,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        pose_client_question(&self.ports(), who, request).await
    }

    async fn pose(
        &self,
        who: u128,
        request: PoseClientQuestionRequest,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        self.pose_as(&human(who), request).await
    }

    async fn pose_now(
        &self,
        who: u128,
        question: &str,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        let request = self.pose_request(question);
        self.pose(who, request).await
    }

    /// An answer to `question` said yesterday by email.
    fn answer_request(&self, question: u64, quote: &str) -> RecordClientAnswerRequest {
        RecordClientAnswerRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question,
            quote: quote.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        }
    }

    async fn record_as(
        &self,
        who: &Principal,
        request: RecordClientAnswerRequest,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        record_client_answer(&self.ports(), who, request).await
    }

    async fn record(
        &self,
        who: u128,
        request: RecordClientAnswerRequest,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        self.record_as(&human(who), request).await
    }

    async fn record_now(
        &self,
        who: u128,
        question: u64,
        quote: &str,
    ) -> Result<ClientRelayReceipt, WorkbenchError> {
        let request = self.answer_request(question, quote);
        self.record(who, request).await
    }

    fn service(&self) -> ClientRelayService {
        ClientRelayService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn read_result(&self, viewer: u128) -> Result<ClientRelayWire, WorkbenchError> {
        self.service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
    }

    async fn read(&self, viewer: u128) -> ClientRelayWire {
        self.read_result(viewer).await.expect("client relay read")
    }

    async fn question(&self, viewer: u128, question: u64) -> ClientQuestionWire {
        self.read(viewer)
            .await
            .questions
            .into_iter()
            .find(|read| read.question == question)
            .expect("question read")
    }
}

#[tokio::test]
async fn correction_history_and_supersession_preserve_every_word_for_all_members() {
    use ideapot_application::{
        correct_client_statement, supersede_client_statement, CorrectClientStatementRequest,
        SupersedeClientStatementRequest,
    };

    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    f.record_now(C, 1, QUOTE).await.unwrap();
    let topic_version = f.version().await;
    for (version, quote, speaker, channel, date, reason) in [
        (
            1,
            "The finance team reviews the rollout.",
            "Client PM",
            ClientChannel::Email,
            YESTERDAY,
            "The original transcription was inaccurate.",
        ),
        (
            2,
            "The finance team approves the rollout.",
            SPEAKER,
            ClientChannel::Email,
            YESTERDAY - DAY_MICROS,
            "Corrected the verb and the date.",
        ),
    ] {
        let receipt = correct_client_statement(
            &f.ports(),
            &human(C),
            CorrectClientStatementRequest {
                topic_id: f.topic,
                command_id: f.command(),
                statement: 1,
                version,
                quote: quote.into(),
                speaker: speaker.into(),
                channel,
                source_time_micros: date,
                reason: reason.into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(receipt.version, version + 1);
        assert_eq!(receipt.context_topic_version, None);
    }
    let receipt = supersede_client_statement(
        &f.ports(),
        &human(B),
        SupersedeClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            supersedes: 1,
            quote: "Finance no longer needs to approve the rollout.".into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        },
    )
    .await
    .unwrap();
    assert_eq!((receipt.statement, receipt.supersedes), (2, 1));
    assert_eq!(receipt.context_topic_version, None);
    assert_eq!(f.version().await, topic_version);
    let baseline = f.read(OWNER).await;
    for member in MEMBERS {
        let mut read = f.read(member).await;
        read.read_at_micros = baseline.read_at_micros;
        assert_eq!(read, baseline);
    }
    let answers = &baseline.questions[0].answers;
    assert_eq!(answers.len(), 2);
    let corrected = &answers[0];
    assert_eq!(corrected.quote, "The finance team approves the rollout.");
    assert_eq!(corrected.source_time_micros, YESTERDAY - DAY_MICROS);
    assert_eq!(corrected.superseded_by, Some(2));
    assert!(corrected.supersedes.is_none());
    let history = &corrected.corrections;
    assert_eq!(
        history
            .iter()
            .map(|entry| entry.version)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(history[0].previous.version, 1);
    assert_eq!(history[0].previous.quote, QUOTE);
    assert_eq!(history[0].previous.speaker, SPEAKER);
    assert_eq!(history[0].previous.source_time_micros, YESTERDAY);
    assert_eq!(history[1].previous.version, 2);
    assert_eq!(
        history[1].previous.quote,
        "The finance team reviews the rollout."
    );
    assert_eq!(history[1].previous.speaker, "Client PM");
    assert_eq!(history[1].reason, "Corrected the verb and the date.");
    for entry in history {
        assert_eq!(entry.corrected_by, handle_of(C));
        assert!(entry.context_topic_version.is_none());
    }
    assert_eq!(answers[1].supersedes.as_ref().unwrap().statement, 1);
    assert_eq!(
        answers[1]
            .supersedes
            .as_ref()
            .unwrap()
            .context_topic_version,
        None
    );
    assert!(answers[1].corrections.is_empty());
    assert_eq!(answers[1].superseded_by, None);
}

#[tokio::test]
async fn opinion_revision_uses_current_words_and_keeps_history_after_recorder_removal() {
    use ideapot_application::{
        correct_client_statement, record_client_opinion, supersede_client_statement,
        CorrectClientStatementRequest, RecordClientOpinionRequest, SupersedeClientStatementRequest,
    };
    let f = Fixture::new().await;
    record_client_opinion(
        &f.ports(),
        &human(C),
        RecordClientOpinionRequest {
            topic_id: f.topic,
            command_id: f.command(),
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        },
    )
    .await
    .unwrap();
    correct_client_statement(
        &f.ports(),
        &human(C),
        CorrectClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            statement: 1,
            version: 1,
            quote: "The client prefers a staged rollout.".into(),
            speaker: "Client lead".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            reason: "This was an opinion, not a requirement.".into(),
        },
    )
    .await
    .unwrap();
    supersede_client_statement(
        &f.ports(),
        &human(B),
        SupersedeClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            supersedes: 1,
            quote: "The client now prefers a single rollout.".into(),
            speaker: "Client lead".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        },
    )
    .await
    .unwrap();
    f.remove(C).await;
    let read = f.read(OWNER).await;
    assert!(read.questions.is_empty());
    assert_eq!(read.opinions.len(), 2);
    assert_eq!(read.opinions[0].statement, 2);
    assert_eq!(read.opinions[0].supersedes.as_ref().unwrap().statement, 1);
    let original = &read.opinions[1];
    assert_eq!(original.quote, "The client prefers a staged rollout.");
    assert_eq!(original.speaker, "Client lead");
    assert_eq!(original.recorder, FORMER);
    assert_eq!(original.superseded_by, Some(2));
    assert_eq!(original.corrections.len(), 1);
    let correction = &original.corrections[0];
    assert_eq!(correction.version, 2);
    assert_eq!(correction.corrected_by, FORMER);
    assert_eq!(correction.reason, "This was an opinion, not a requirement.");
    assert_eq!(correction.previous.quote, QUOTE);
    assert_eq!(correction.previous.speaker, SPEAKER);
}

#[tokio::test]
async fn a_member_who_is_not_related_keeps_a_question_on_the_relay_stream() {
    let f = Fixture::new().await;
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    let recording = Recording::new(&f);
    let command = f.command();
    let receipt = pose_client_question(
        &recording.ports(),
        &human(C),
        PoseClientQuestionRequest {
            topic_id: f.topic,
            command_id: command,
            question: format!("  {QUESTION}\n"),
        },
    )
    .await
    .unwrap();
    assert_eq!((receipt.question, receipt.statement), (1, None));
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
            ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            },
            ExpectedStreamVersion {
                stream_id: f.relay_stream(),
                version: 0,
            },
        ],
        "exactly the topic and relay streams"
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(batch.events.len(), 1, "one event");
    let ClientRelayEvent::ClientQuestionPosed(posed) = relay_event(&batch.events[0]).clone() else {
        panic!("a posed question");
    };
    assert_eq!(
        posed,
        ClientQuestionPosed {
            question: 1,
            topic_id: f.topic,
            topic_version: version,
            author: id(C),
            body: posed.body.clone(),
        }
    );
    assert_eq!(posed.body.version, 1);
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![(posed.body.clone(), QUESTION)],
        "one trimmed body"
    );
    // The body reference, then the event id.
    let header = &batch.events[0].header;
    assert_eq!(
        recording.minted(),
        vec![
            Minted::Uuid(posed.body.content_id),
            Minted::Event(header.event_id)
        ]
    );
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, command);
    assert_eq!(header.correlation_id, command);
    assert_eq!(header.actor, human(C).actor);
    assert_eq!(header.recorded_at, f.clock.now_micros());
    assert_eq!(header.schema_version, 1);
    assert_eq!(
        batch.idempotency.key,
        key(C, "PoseClientQuestion", f.topic, command)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        pose_digest(f.topic, QUESTION)
    );

    // The topic stream and version are untouched.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    assert_eq!(f.events_on(f.relay_stream()).len(), 1);
    assert_eq!(
        f.question(D, 1).await,
        ClientQuestionWire {
            question: 1,
            text: QUESTION.into(),
            author: "yuna".into(),
            topic_version: version,
            posed_at_micros: f.clock.now_micros(),
            status: ClientQuestionStatusWire::NoAnswerRecorded,
            answers: Vec::new(),
            relays: Vec::new(),
            no_responses: Vec::new(),
        }
    );
}

#[tokio::test]
async fn the_owner_records_an_answer_with_two_bodies_and_the_question_shows_it() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    let command = f.command();
    let receipt = record_client_answer(
        &recording.ports(),
        &human(OWNER),
        RecordClientAnswerRequest {
            topic_id: f.topic,
            command_id: command,
            question: 1,
            quote: format!("\n {QUOTE} \n"),
            speaker: format!("  {SPEAKER} "),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        },
    )
    .await
    .unwrap();
    assert_eq!((receipt.question, receipt.statement), (1, Some(1)));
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
            ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            },
            ExpectedStreamVersion {
                stream_id: f.relay_stream(),
                version: 1,
            },
        ],
        "exactly the topic and relay streams"
    );
    assert_eq!(batch.events.len(), 1, "one event");
    let ClientRelayEvent::ClientStatementRecorded(recorded) = relay_event(&batch.events[0]).clone()
    else {
        panic!("a recorded statement");
    };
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
            kind: ClientStatementKind::Answer { question: 1 },
            quote: recorded.quote.clone(),
            speaker: recorded.speaker.clone(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            recorder: id(OWNER),
            changes: None,
            supersedes: None,
        }
    );
    assert_eq!((recorded.quote.version, recorded.speaker.version), (1, 1));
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
        "two trimmed bodies"
    );
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, command);
    assert_eq!(header.correlation_id, command);
    assert_eq!(header.actor, human(OWNER).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 5_000) * 1_000);
    assert_eq!(
        batch.idempotency.key,
        key(OWNER, "RecordClientAnswer", f.topic, command)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        answer_digest(f.topic, 1, QUOTE, SPEAKER, 2, YESTERDAY)
    );

    assert_eq!(f.version().await, version, "the topic version is unchanged");
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    let read = f.question(C, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::AnswerRecorded);
    assert_eq!(
        read.answers,
        vec![ClientAnswerWire {
            statement: 1,
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannelWire::Email,
            source_time_micros: YESTERDAY,
            recorder: "owner".into(),
            topic_version: version,
            recorded_at_micros: (NOW_MS + 5_000) * 1_000,
            context_change: None,
            interpretations: Vec::new(),
            corrections: Vec::new(),
            superseded_by: None,
            supersedes: None,
        }]
    );
    assert_eq!(read.posed_at_micros, NOW_MS * 1_000);
}

#[tokio::test]
async fn every_channel_is_recorded_and_digested_with_its_own_code() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    for (statement, (channel, code, wire)) in [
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
        let mut request = f.answer_request(1, QUOTE);
        request.channel = channel;
        let receipt = record_client_answer(&recording.ports(), &human(D), request)
            .await
            .unwrap();
        let statement = statement as u64 + 1;
        assert_eq!(receipt.statement, Some(statement));
        assert_eq!(
            recording.batch().idempotency.request_digest,
            answer_digest(f.topic, 1, QUOTE, SPEAKER, code, YESTERDAY),
            "{channel:?}"
        );
        let read = f.question(B, 1).await;
        assert_eq!(
            read.answers
                .last()
                .map(|answer| (answer.statement, answer.channel)),
            Some((statement, wire))
        );
    }
}

#[tokio::test]
async fn answers_number_statements_apart_from_questions_and_list_in_statement_order() {
    let f = Fixture::new().await;
    assert_eq!(f.pose_now(C, "First").await.unwrap().question, 1);
    let first = f.record_now(OWNER, 1, "One").await.unwrap();
    let second = f.record_now(D, 1, "Two").await.unwrap();
    assert_eq!(
        (
            first.question,
            first.statement,
            second.question,
            second.statement
        ),
        (1, Some(1), 1, Some(2))
    );
    // Question and statement numbers each count from 1.
    assert_eq!(f.pose_now(B, "Second").await.unwrap().question, 2);
    let third = f.record_now(C, 2, "Three").await.unwrap();
    assert_eq!((third.question, third.statement), (2, Some(3)));

    let read = f.question(OWNER, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::AnswerRecorded);
    let answers: Vec<_> = read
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
    assert_eq!(answers, vec![(1, "One", "owner"), (2, "Two", "dara")]);
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert_eq!(state.version, 5);
    assert_eq!((state.questions.len(), state.statements.len()), (2, 3));
    let to_first: Vec<u64> = state
        .answers_to(1)
        .map(|record| record.recorded.statement)
        .collect();
    assert_eq!(to_first, vec![1, 2]);
}

#[tokio::test]
async fn a_missing_question_and_a_date_after_recording_write_nothing() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.record_now(OWNER, 9, QUOTE).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.record_now(OWNER, 0, QUOTE).await, Err(invalid(NO_SUCH)));
    f.clock.set_time((YESTERDAY + 2 * DAY_MICROS) / 1_000);
    let now = f.clock.now_micros();
    let mut not_a_date = f.answer_request(1, QUOTE);
    not_a_date.source_time_micros = now + DAY_MICROS + 1;
    assert_eq!(f.record(OWNER, not_a_date).await, Err(invalid(DATE_FORMAT)));
    let mut late = f.answer_request(1, QUOTE);
    late.source_time_micros = now + 2 * DAY_MICROS;
    assert_eq!(f.record(OWNER, late).await, Err(invalid(SAID_AFTER)));
    assert_eq!(f.store.event_count(), count, "nothing written");
    assert_eq!(
        f.question(OWNER, 1).await.status,
        ClientQuestionStatusWire::NoAnswerRecorded
    );

    // A day of leeway is allowed: one day after the recording time records.
    let mut tomorrow = f.answer_request(1, QUOTE);
    tomorrow.source_time_micros = now + DAY_MICROS;
    assert_eq!(f.record(OWNER, tomorrow).await.unwrap().statement, Some(1));
    assert_eq!(f.store.event_count(), count + 1);
}

#[tokio::test]
async fn people_only_and_invalid_input_make_no_port_call() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(OWNER).to_string(), kind.clone());
        assert_eq!(
            pose_client_question(&recording.ports(), &ai, f.pose_request(QUESTION)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        assert_eq!(
            record_client_answer(&recording.ports(), &ai, f.answer_request(1, QUOTE)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
    }
    let long_question = "q".repeat(1001);
    for (question, message) in [
        ("", QUESTION_EMPTY),
        (" \n  ", QUESTION_EMPTY),
        ("Ring the \u{7}bell?", QUESTION_CONTROL),
        ("Tab\tseparated?", QUESTION_CONTROL),
        (long_question.as_str(), QUESTION_LONG),
    ] {
        assert_eq!(
            pose_client_question(&recording.ports(), &human(C), f.pose_request(question)).await,
            Err(invalid(message)),
            "{question:?}"
        );
    }
    let long_quote = "w".repeat(4001);
    let long_speaker = "s".repeat(121);
    for (quote, speaker, message) in [
        ("", SPEAKER, QUOTE_EMPTY),
        ("   ", SPEAKER, QUOTE_EMPTY),
        ("a\u{7}b", SPEAKER, QUOTE_CONTROL),
        (long_quote.as_str(), SPEAKER, QUOTE_LONG),
        (QUOTE, "", SPEAKER_EMPTY),
        (QUOTE, " \t ", SPEAKER_CONTROL),
        (QUOTE, "Ms.\nHan", SPEAKER_CONTROL),
        (QUOTE, "Ms.\u{1b}Han", SPEAKER_CONTROL),
        (QUOTE, long_speaker.as_str(), SPEAKER_LONG),
        // The client's words are judged first.
        ("", "", QUOTE_EMPTY),
    ] {
        let mut request = f.answer_request(1, quote);
        request.speaker = speaker.into();
        assert_eq!(
            record_client_answer(&recording.ports(), &human(OWNER), request).await,
            Err(invalid(message)),
            "{quote:?} / {speaker:?}"
        );
    }
    assert_eq!(recording.calls(), 0, "no guard, read or write");
    assert!(recording.minted().is_empty(), "no id minted");
    assert_eq!(recording.clock_reads(), 0, "no clock read");
    assert_eq!(f.store.event_count(), count);

    // The limits count characters after trimming, and are inclusive.
    let question = format!("  {}\n{}  ", "가".repeat(499), "나".repeat(500));
    assert_eq!(f.pose_now(D, &question).await.unwrap().question, 2);
    assert_eq!(f.question(D, 2).await.text, question.trim());
    let quote = format!("\n{}\n{}\n", "말".repeat(2000), "w".repeat(1999));
    let speaker = "한".repeat(120);
    let mut request = f.answer_request(2, &quote);
    request.speaker = format!(" {speaker} ");
    assert_eq!(f.record(D, request).await.unwrap().statement, Some(1));
    let answer = &f.question(D, 2).await.answers[0];
    assert_eq!(
        (answer.quote.as_str(), answer.speaker.as_str()),
        (quote.trim(), speaker.as_str())
    );
}

#[tokio::test]
async fn boundary_controls_are_refused_before_any_port_call() {
    let f = Fixture::new().await;
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}'] {
        for value in [format!("{control}Text"), format!("Text{control}")] {
            assert_eq!(
                pose_client_question(&recording.ports(), &human(C), f.pose_request(&value)).await,
                Err(invalid(QUESTION_CONTROL)),
                "question {value:?}"
            );
            assert_eq!(recording.calls(), 0, "question {value:?}");
            assert_eq!(
                record_client_answer(
                    &recording.ports(),
                    &human(OWNER),
                    f.answer_request(1, &value),
                )
                .await,
                Err(invalid(QUOTE_CONTROL)),
                "quote {value:?}"
            );
            assert_eq!(recording.calls(), 0, "quote {value:?}");
            let mut request = f.answer_request(1, QUOTE);
            request.speaker = value.clone();
            assert_eq!(
                record_client_answer(&recording.ports(), &human(OWNER), request).await,
                Err(invalid(SPEAKER_CONTROL)),
                "speaker {value:?}"
            );
            assert_eq!(recording.calls(), 0, "speaker {value:?}");
        }
    }
    for speaker in ["\nMs. Han", "Ms. Han\n"] {
        let mut request = f.answer_request(1, QUOTE);
        request.speaker = speaker.into();
        assert_eq!(
            record_client_answer(&recording.ports(), &human(OWNER), request).await,
            Err(invalid(SPEAKER_CONTROL)),
            "{speaker:?}"
        );
    }
    assert_eq!(recording.calls(), 0, "no guard, read, replay or commit");
    assert!(recording.minted().is_empty(), "no id minted");
    assert_eq!(recording.clock_reads(), 0, "no clock read");
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn only_utc_midnight_dates_reach_ports_even_when_the_command_has_a_receipt() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    let request = f.answer_request(1, QUOTE);
    let receipt = f.record(OWNER, request.clone()).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    for source_time_micros in [1, -1, YESTERDAY - 1, YESTERDAY + 1, i64::MIN, i64::MAX] {
        let mut invalid_date = request.clone();
        invalid_date.source_time_micros = source_time_micros;
        assert_eq!(
            record_client_answer(&recording.ports(), &human(OWNER), invalid_date).await,
            Err(invalid(DATE_FORMAT)),
            "{source_time_micros}"
        );
        assert_eq!(recording.calls(), 0, "before replay: {source_time_micros}");
    }
    assert!(recording.minted().is_empty());
    assert_eq!(recording.clock_reads(), 0);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.record(OWNER, request).await.unwrap(), receipt);
    for (source_time_micros, statement) in [(-DAY_MICROS, 2), (0, 3)] {
        let mut valid_date = f.answer_request(1, QUOTE);
        valid_date.source_time_micros = source_time_micros;
        assert_eq!(
            f.record(OWNER, valid_date).await.unwrap().statement,
            Some(statement)
        );
    }
}

#[tokio::test]
async fn a_non_member_and_a_missing_topic_get_the_same_not_found() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    let count = f.store.event_count();
    let outsider = f.pose_now(OUTSIDER, QUESTION).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    let mut missing = f.pose_request(QUESTION);
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.pose(C, missing).await, outsider);
    let unparsable = principal("not-a-uuid".into(), ActorKind::Human);
    assert_eq!(
        f.pose_as(&unparsable, f.pose_request(QUESTION)).await,
        outsider
    );

    assert_eq!(f.record_now(OUTSIDER, 1, QUOTE).await, outsider);
    // A non-member cannot learn that a question number does not exist.
    assert_eq!(f.record_now(OUTSIDER, 9, QUOTE).await, outsider);
    let mut missing = f.answer_request(1, QUOTE);
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.record(OWNER, missing).await, outsider);
    assert_eq!(
        f.record_as(&unparsable, f.answer_request(1, QUOTE)).await,
        outsider
    );
    assert_eq!(f.store.event_count(), count, "nothing written");

    // The read: a non-member reads exactly like a missing topic.
    let outsider_read = f.read_result(OUTSIDER).await;
    assert_eq!(outsider_read, Err(WorkbenchError::NotFound));
    let missing_read = f
        .service()
        .read_reflected(id(C), Uuid::from_u128(0xDEAD_BEEF))
        .await
        .map(|(read, _)| read);
    assert_eq!(missing_read, outsider_read);
}

#[tokio::test]
async fn retries_replay_the_first_receipt_and_different_input_conflicts() {
    let f = Fixture::new().await;
    let pose = f.pose_request(QUESTION);
    let posed = f.pose(C, pose.clone()).await.unwrap();
    let answer = f.answer_request(1, QUOTE);
    let recorded = f.record(OWNER, answer.clone()).await.unwrap();
    let count = f.store.event_count();

    // A lost response: the exact retry gets the first receipt, nothing new.
    let recording = Recording::new(&f);
    assert_eq!(
        pose_client_question(&recording.ports(), &human(C), pose.clone()).await,
        Ok(posed.clone())
    );
    assert_eq!(
        record_client_answer(&recording.ports(), &human(OWNER), answer.clone()).await,
        Ok(recorded.clone())
    );
    assert_eq!(
        recording.calls(),
        6,
        "guard, snapshot and replay lookup each; no commit"
    );
    assert!(recording.minted().is_empty(), "a replay mints no id");
    assert_eq!(recording.clock_reads(), 0, "a replay reads no clock");
    assert_eq!(f.store.event_count(), count, "the replay adds nothing");
    assert_eq!(f.question(B, 1).await.answers.len(), 1, "one statement");

    // The same command with different input conflicts and commits nothing.
    let mut changed = pose.clone();
    changed.question = "A different question".into();
    assert_eq!(f.pose(C, changed).await, Err(WorkbenchError::Conflict));
    let mut quote = answer.clone();
    quote.quote = "Different words".into();
    let mut speaker = answer.clone();
    speaker.speaker = "Mr. Kim".into();
    let mut channel = answer.clone();
    channel.channel = ClientChannel::Call;
    let mut said = answer.clone();
    said.source_time_micros = YESTERDAY - DAY_MICROS;
    f.pose_now(D, "Second question").await.unwrap();
    let count = f.store.event_count();
    let mut question = answer.clone();
    question.question = 2;
    for changed in [quote, speaker, channel, said, question] {
        assert_eq!(
            f.record(OWNER, changed.clone()).await,
            Err(WorkbenchError::Conflict),
            "{changed:?}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    // The unchanged retry is still the first receipt.
    assert_eq!(f.record(OWNER, answer).await, Ok(recorded));
}

#[tokio::test]
async fn a_member_removed_after_recording_gets_no_replay() {
    let f = Fixture::new().await;
    let pose = f.pose_request(QUESTION);
    f.pose(C, pose.clone()).await.unwrap();
    let answer = f.answer_request(1, QUOTE);
    f.record(C, answer.clone()).await.unwrap();
    f.remove(C).await;
    let count = f.store.event_count();
    assert_eq!(f.pose(C, pose).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.record(C, answer).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.read_result(C).await, Err(WorkbenchError::NotFound));
    // The records stay; the remover reads them under a former member.
    let read = f.question(OWNER, 1).await;
    assert_eq!(read.author, FORMER);
    assert_eq!(read.answers[0].recorder, FORMER);
}

#[tokio::test]
async fn two_members_posing_at_once_commit_one_and_the_retry_numbers_the_next() {
    let f = Arc::new(Fixture::new().await);
    let first = f.pose_request("From yuna");
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = first.clone();
    let pending = tokio::spawn(async move { writer.pose(C, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.pose_now(B, "From mina").await.unwrap().question, 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only one committed");
    // The same command, judged on a new snapshot, is question 2.
    assert_eq!(f.pose(C, first).await.unwrap().question, 2);
    let texts: Vec<_> = f
        .read(D)
        .await
        .questions
        .into_iter()
        .map(|question| (question.question, question.text))
        .collect();
    assert_eq!(
        texts,
        vec![(2, "From yuna".to_string()), (1, "From mina".to_string())]
    );
}

#[tokio::test]
async fn a_concurrent_answer_conflicts_the_held_one() {
    let f = Arc::new(Fixture::new().await);
    f.pose_now(C, QUESTION).await.unwrap();
    let request = f.answer_request(1, "Held");
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.record(OWNER, pending_request).await });
    hold.wait_held().await;
    assert_eq!(
        f.record_now(D, 1, "First").await.unwrap().statement,
        Some(1)
    );
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.record(OWNER, request).await.unwrap().statement, Some(2));
}

#[tokio::test]
async fn a_removal_or_topic_write_between_snapshot_and_commit_conflicts() {
    // The poser is removed after the snapshot.
    let f = Arc::new(Fixture::new().await);
    let request = f.pose_request(QUESTION);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.pose(C, request).await });
    hold.wait_held().await;
    f.remove(C).await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert!(f.events_on(f.relay_stream()).is_empty());

    // Any topic stream write after the snapshot conflicts an answer too; the
    // retry is judged on the new topic version.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(C, QUESTION).await.unwrap();
    let request = f.answer_request(1, QUOTE);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.record(D, pending_request).await });
    hold.wait_held().await;
    f.advance().await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.record(D, request).await.unwrap().statement, Some(1));
    let version = f.version().await;
    assert_eq!(f.question(D, 1).await.answers[0].topic_version, version);
}

#[tokio::test]
async fn every_failed_commit_stage_leaves_no_record_and_the_retry_commits_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        f.pose_now(C, QUESTION).await.unwrap();
        let count = f.store.event_count();
        let version = f.version().await;
        let request = f.answer_request(1, QUOTE);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.record(OWNER, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        assert!(
            f.question(B, 1).await.answers.is_empty(),
            "{stage:?}: no answer"
        );
        let receipt = f
            .store
            .lookup_idempotent(
                &key(OWNER, "RecordClientAnswer", f.topic, request.command_id),
                answer_digest(f.topic, 1, QUOTE, SPEAKER, 2, YESTERDAY),
            )
            .await
            .unwrap();
        assert!(receipt.is_none(), "{stage:?}: no receipt");

        let committed = f.record(OWNER, request.clone()).await.unwrap();
        assert_eq!(committed.statement, Some(1), "{stage:?}");
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(
            f.record(OWNER, request).await.unwrap(),
            committed,
            "{stage:?}: the replay"
        );
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(f.question(B, 1).await.answers[0].quote, QUOTE);
    }
}

#[tokio::test]
async fn the_read_lists_questions_newest_first_with_answers_in_statement_order() {
    let f = Fixture::new().await;
    let version = f.version().await;
    f.pose_now(C, "First").await.unwrap();
    f.clock.set_time(NOW_MS + 1_000);
    f.pose_now(OWNER, "Second").await.unwrap();
    f.clock.set_time(NOW_MS + 2_000);
    f.pose_now(D, "Third").await.unwrap();
    f.clock.set_time(NOW_MS + 3_000);
    f.record_now(B, 1, "Answer one").await.unwrap();
    f.clock.set_time(NOW_MS + 4_000);
    let mut meeting = f.answer_request(3, "Answer two");
    meeting.channel = ClientChannel::Meeting;
    meeting.speaker = "CFO".into();
    f.record(C, meeting).await.unwrap();
    f.clock.set_time(NOW_MS + 5_000);
    f.record_now(OWNER, 1, "Answer three").await.unwrap();
    f.clock.set_time(NOW_MS + 6_000);

    let read = f.read(D).await;
    let answer = |statement: u64,
                  quote: &str,
                  speaker: &str,
                  channel: ClientChannelWire,
                  recorder: &str,
                  at_ms: i64| ClientAnswerWire {
        statement,
        quote: quote.into(),
        speaker: speaker.into(),
        channel,
        source_time_micros: YESTERDAY,
        recorder: recorder.into(),
        topic_version: version,
        recorded_at_micros: at_ms * 1_000,
        context_change: None,
        interpretations: Vec::new(),
        corrections: Vec::new(),
        superseded_by: None,
        supersedes: None,
    };
    assert_eq!(
        read,
        ClientRelayWire {
            schema_version: 1,
            topic_version: version,
            read_at_micros: (NOW_MS + 6_000) * 1_000,
            context_targets: Default::default(),
            questions: vec![
                ClientQuestionWire {
                    question: 3,
                    text: "Third".into(),
                    author: "dara".into(),
                    topic_version: version,
                    posed_at_micros: (NOW_MS + 2_000) * 1_000,
                    status: ClientQuestionStatusWire::AnswerRecorded,
                    answers: vec![answer(
                        2,
                        "Answer two",
                        "CFO",
                        ClientChannelWire::Meeting,
                        "yuna",
                        NOW_MS + 4_000
                    )],
                    relays: Vec::new(),
                    no_responses: Vec::new(),
                },
                ClientQuestionWire {
                    question: 2,
                    text: "Second".into(),
                    author: "owner".into(),
                    topic_version: version,
                    posed_at_micros: (NOW_MS + 1_000) * 1_000,
                    status: ClientQuestionStatusWire::NoAnswerRecorded,
                    answers: Vec::new(),
                    relays: Vec::new(),
                    no_responses: Vec::new(),
                },
                ClientQuestionWire {
                    question: 1,
                    text: "First".into(),
                    author: "yuna".into(),
                    topic_version: version,
                    posed_at_micros: NOW_MS * 1_000,
                    status: ClientQuestionStatusWire::AnswerRecorded,
                    answers: vec![
                        answer(
                            1,
                            "Answer one",
                            SPEAKER,
                            ClientChannelWire::Email,
                            "mina",
                            NOW_MS + 3_000
                        ),
                        answer(
                            3,
                            "Answer three",
                            SPEAKER,
                            ClientChannelWire::Email,
                            "owner",
                            NOW_MS + 5_000
                        ),
                    ],
                    relays: Vec::new(),
                    no_responses: Vec::new(),
                },
            ],
            opinions: Vec::new(),
            official: None,
            result_relays: Vec::new(),
            latest_client_review: None,
            review_evidence_candidates: Vec::new(),
        }
    );
}

#[tokio::test]
async fn every_member_reads_the_same_by_handle_without_identifiers() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    f.pose_now(B, "Second").await.unwrap();
    f.record_now(D, 1, QUOTE).await.unwrap();
    let reference = normalized(f.read(OWNER).await);
    for (step, viewer) in MEMBERS.into_iter().enumerate() {
        f.clock.set_time(NOW_MS + 10_000 + step as i64);
        let read = f.read(viewer).await;
        assert_eq!(
            read.read_at_micros,
            (NOW_MS + 10_000 + step as i64) * 1_000,
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&read).unwrap();
        assert!(!has_uuid(&json), "viewer {viewer}: {json}");
        assert_eq!(normalized(read), reference, "viewer {viewer}");
    }
    // A removed author and recorder read as a former member, never by id.
    f.remove(C).await;
    f.remove(D).await;
    let read = f.read(B).await;
    let first = read
        .questions
        .iter()
        .find(|question| question.question == 1)
        .unwrap();
    assert_eq!(first.author, FORMER);
    assert_eq!(first.answers[0].recorder, FORMER);
    let second = read
        .questions
        .iter()
        .find(|question| question.question == 2)
        .unwrap();
    assert_eq!(second.author, "mina");
    assert!(!has_uuid(&serde_json::to_string(&read).unwrap()));
}

#[tokio::test]
async fn the_read_takes_one_snapshot_one_access_recheck_and_reads_each_body_once() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await.unwrap();
    f.pose_now(D, "Second").await.unwrap();
    f.record_now(OWNER, 1, QUOTE).await.unwrap();
    f.record_now(B, 1, "Another answer").await.unwrap();
    ideapot_application::correct_client_statement(
        &f.ports(),
        &human(OWNER),
        ideapot_application::CorrectClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            statement: 1,
            version: 1,
            quote: "Finance approves before rollout.".into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            reason: "Corrected the wording.".into(),
        },
    )
    .await
    .unwrap();
    let snapshot = f.snapshot().await;
    let mut expected = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(posed)) => {
                expected.insert((posed.body.content_id, posed.body.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)) => {
                expected.insert((recorded.quote.content_id, recorded.quote.version));
                expected.insert((recorded.speaker.content_id, recorded.speaker.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(corrected)) => {
                for reference in [&corrected.quote, &corrected.speaker, &corrected.reason] {
                    expected.insert((reference.content_id, reference.version));
                }
            }
            _ => {}
        }
    }
    // Two question bodies, the original quotes and speakers, and the
    // correction's quote, speaker and reason; history reuses the cached originals.
    assert_eq!(expected.len(), 9);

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
    let (read, position) = service.read_reflected(id(D), f.topic).await.unwrap();
    assert_eq!(reads.snapshots(), 1, "one workbench snapshot");
    assert_eq!(reads.calls(), 1, "nothing but the snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    assert_eq!(position, snapshot.access.authorization_position);
    let seen = spy.reads.lock().clone();
    assert_eq!(seen.len(), expected.len(), "each body once");
    assert_eq!(seen.into_iter().collect::<BTreeSet<_>>(), expected);
    assert_eq!(normalized(read), normalized(f.read(D).await));
}

#[tokio::test]
async fn the_final_access_recheck_refuses_a_removed_viewer_and_a_moved_topic() {
    let base = Arc::new(Fixture::new().await);
    base.pose_now(C, QUESTION).await.unwrap();
    let service = |change: Change| {
        ClientRelayService::new(
            base.store.clone(),
            Arc::new(DuringRecheck {
                fixture: base.clone(),
                change,
            }),
            base.store.clone(),
            base.clock.clone(),
        )
    };
    // A relay write lands after the snapshot: the read is the snapshot's.
    let (read, _) = service(Change::Relay)
        .read_reflected(id(D), base.topic)
        .await
        .unwrap();
    assert_eq!(read.questions.len(), 1);
    assert_eq!(base.read(D).await.questions.len(), 2);
    // The topic moved on: reload.
    assert_eq!(
        service(Change::Advance)
            .read_reflected(id(D), base.topic)
            .await
            .map(|(read, _)| read),
        Err(WorkbenchError::Conflict)
    );
    // The viewer was removed: not found.
    assert_eq!(
        service(Change::Remove(D))
            .read_reflected(id(D), base.topic)
            .await
            .map(|(read, _)| read),
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn another_topics_relay_is_neither_read_nor_numbered_here() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    let version = second.version().await;
    first.pose_now(C, QUESTION).await.unwrap();
    first.record_now(OWNER, 1, QUOTE).await.unwrap();
    assert_eq!(second.version().await, version);
    assert!(second.read(C).await.questions.is_empty());
    assert!(second.events_on(second.relay_stream()).is_empty());
    let snapshot = second.snapshot().await;
    assert!(
        !snapshot
            .events
            .iter()
            .any(|recorded| matches!(recorded.event, DomainEvent::ClientRelay(_))),
        "the other topic's relay is not in this snapshot"
    );
    // The second topic's numbering is its own, and the first is untouched.
    assert_eq!(
        second.record_now(OWNER, 1, QUOTE).await,
        Err(invalid(NO_SUCH))
    );
    assert_eq!(second.pose_now(C, QUESTION).await.unwrap().question, 1);
    assert_eq!(first.read(C).await.questions.len(), 1);
    assert_ne!(first.relay_stream(), second.relay_stream());
}

#[tokio::test]
async fn a_topic_without_relay_records_reads_no_questions() {
    let f = Fixture::new().await;
    let read = f.read(D).await;
    assert!(read.questions.is_empty());
    assert_eq!(
        (read.schema_version, read.topic_version),
        (1, f.version().await)
    );
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert_eq!(state.version, 0);
    assert!(state.questions.is_empty() && state.statements.is_empty());
    assert!(f.events_on(f.relay_stream()).is_empty());
}
