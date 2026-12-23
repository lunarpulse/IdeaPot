// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Relays and recorded no responses (epic 6 entry 6) against the in-memory
//! ledger: any current topic member, related or not, records that a kept
//! question was relayed to the client (channel and day) and, for the latest
//! relay of an unanswered question, that the client did not respond (the
//! day checked and why). Each command writes one event on the topic's relay
//! stream, declares exactly the topic and relay streams with no topic-wide
//! guard, and never moves the topic version; the person check and input
//! validation (raw control characters before trimming) make no port call;
//! replays come only after the membership check. A question's status is
//! judged from the relay records alone: no clock, deadline, team agreement
//! or officialization changes it, and nothing here adds an attention item.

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
    client_relay_stream_id, fold_client_relay, handle_agreement, handle_membership,
    handle_open_topic, handle_understanding, official_stream_id, officialize_decision,
    ports::topic::TopicListSnapshot,
    pose_client_question, record_client_answer, record_client_no_response,
    record_client_question_relayed,
    testkit::{
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, AttentionReadPorts, AttentionService, ClientChannel,
    ClientNoResponseReceipt, ClientNoResponseRecorded, ClientQuestionRelayed,
    ClientQuestionRelayedReceipt, ClientQuestionStatus, ClientRelayEvent, ClientRelayService,
    ClockPort, CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef,
    ContentStorePort, DomainEvent, EventId, ExpectedStreamVersion, IdPort, IdempotencyKey,
    LedgerPosition, MembershipAction, MembershipRequest, OfficializeDecisionRequest,
    OpenTopicRequest, PortError, PoseClientQuestionRequest, Principal, RecordClientAnswerRequest,
    RecordClientNoResponseRequest, RecordClientQuestionRelayedRequest, RecordedDomainEvent,
    TopicAccessSnapshot, TopicCommandPorts, TopicListItem, TopicListPort, UnderstandingReads, Uuid,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AttentionListWire, ClientChannelWire, ClientNoResponseWire, ClientQuestionRelayWire,
    ClientQuestionStatusWire, ClientQuestionWire, ClientRelayWire,
};
use parking_lot::Mutex;
use serde::de::IgnoredAny;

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
const RELAY_DATE: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientRelayedOn,
};
const CHECKED_DATE: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientCheckedOn,
};
const RELAYED_AFTER: MessageCodeWire = MessageCodeWire::ClientRelayedInFuture;
const CHECKED_AFTER: MessageCodeWire = MessageCodeWire::ClientCheckedInFuture;
const ALREADY_ANSWERED: MessageCodeWire = MessageCodeWire::QuestionAnswered;
const NOT_RELAYED: MessageCodeWire = MessageCodeWire::QuestionNotRelayed;
const NO_SUCH_RELAY: MessageCodeWire = MessageCodeWire::NoSuchRelay;
const NO_RESPONSE_TWICE: MessageCodeWire = MessageCodeWire::NoResponseRecorded;
const CHECKED_BEFORE: MessageCodeWire = MessageCodeWire::ClientCheckedBeforeRelay;
const REASON_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientNoResponseReason,
};
const REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ClientNoResponseReason,
};
const REASON_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ClientNoResponseReason,
    limit: 1000,
};
const FORMER: &str = "a former member";

const QUESTION: &str = "Does the pilot need the finance team's sign-off?";
const REASON: &str = "Asked twice by email; no reply from the client PM.";
const QUOTE: &str = "Yes. Finance signs off before any rollout.";
const SPEAKER: &str = "Ms. Han, client PM";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
/// 2023-11-13T00:00:00Z, the UTC midnight of the day before `NOW_MS`.
const YESTERDAY: i64 = 1_699_833_600_000_000;
/// 2023-11-14T00:00:00Z, the UTC midnight of `NOW_MS`'s day.
const TODAY: i64 = YESTERDAY + DAY_MICROS;

/// The keys of an entry 1 question, which a question without relays or no
/// responses keeps.
const QUESTION_KEYS: [&str; 7] = [
    "answers",
    "author",
    "posed_at_micros",
    "question",
    "status",
    "text",
    "topic_version",
];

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

fn relay_digest(topic: Uuid, question: u64, channel: u8, relayed_on_micros: i64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-relayed-v1");
    hasher.update(topic.as_bytes());
    hasher.update(question.to_be_bytes());
    hasher.update([channel]);
    hasher.update(relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

fn no_response_digest(
    topic: Uuid,
    question: u64,
    relay: u64,
    checked_on_micros: i64,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-no-response-v1");
    hasher.update(topic.as_bytes());
    hasher.update(question.to_be_bytes());
    hasher.update(relay.to_be_bytes());
    hasher.update(checked_on_micros.to_be_bytes());
    hasher.update((reason.len() as u64).to_be_bytes());
    hasher.update(reason.as_bytes());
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

/// The top-level keys `value` serializes with.
fn keys_of<T: serde::Serialize>(value: &T) -> Vec<String> {
    let json = serde_json::to_string(value).unwrap();
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(&json)
        .unwrap()
        .into_keys()
        .collect()
}

fn sorted(keys: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = keys.iter().map(|key| (*key).to_string()).collect();
    keys.sort();
    keys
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

/// Returns each of `micros` in turn (the last one from then on), counting
/// every time read.
struct SteppingClock {
    micros: Vec<i64>,
    reads: AtomicUsize,
}

impl SteppingClock {
    fn next(&self) -> i64 {
        let read = self.reads.fetch_add(1, Ordering::SeqCst);
        self.micros[read.min(self.micros.len() - 1)]
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl ClockPort for SteppingClock {
    fn now_millis(&self) -> i64 {
        self.next() / 1_000
    }

    fn now_micros(&self) -> i64 {
        self.next()
    }

    fn freeze(&self) {}

    fn unfreeze(&self) {}

    fn is_frozen(&self) -> bool {
        false
    }

    fn has_window_elapsed(&self, _start_millis: i64, _duration_ms: i64) -> bool {
        false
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

/// Lists the given topic with its current access facts (S-01).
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
            base: 0x6A60_0000 + u128::from(lane) * 0x100_0000,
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

    /// The owner poses a key question: the topic stream advances. Returns
    /// the key question's id.
    async fn advance(&self) -> Uuid {
        let before = self.version().await;
        let question = self
            .understand(
                OWNER,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: format!("Who reviews the pilot after Topic v{before}?"),
                },
            )
            .await;
        assert_eq!(self.version().await, before + 1, "the topic advanced");
        question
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

    /// B proposes a decision at the current topic version.
    async fn propose(&self) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: "Run the bounded pilot".into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        };
        self.agreement(B, action).await;
    }

    /// Both related members check their understanding of `key_question` and
    /// agree to wording 1, and B officializes it: the official version.
    async fn agree_and_officialize(&self, key_question: Uuid) -> u64 {
        for member in [OWNER, B] {
            self.understand(
                member,
                UnderstandingActionWire::RecordAlignment {
                    topic_version: self.version().await,
                    answers: vec![KeyQuestionAnswerInputWire {
                        question_id: key_question,
                        answer: "Alignment answer".into(),
                        meaning_unclear: false,
                    }],
                    reason: "Alignment reason".into(),
                    personal: None,
                },
            )
            .await;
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
        officialize_decision(
            &self.ports(),
            &human(B),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: 1,
            },
        )
        .await
        .expect("officialized")
        .official_version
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

    /// The question's status from the relay records, judged by the domain.
    async fn status(&self, question: u64) -> Option<ClientQuestionStatus> {
        fold_client_relay(&self.snapshot().await)
            .unwrap()
            .question_status(question)
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: self.ids.as_ref(),
            clock: self.clock.as_ref(),
        }
    }

    /// Keeps a question; its number.
    async fn pose_now(&self, who: u128, question: &str) -> u64 {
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
        .expect("kept question")
        .question
    }

    /// A relay of `question` by email yesterday.
    fn relay_request(&self, question: u64) -> RecordClientQuestionRelayedRequest {
        RecordClientQuestionRelayedRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question,
            channel: ClientChannel::Email,
            relayed_on_micros: YESTERDAY,
        }
    }

    async fn relay_as(
        &self,
        who: &Principal,
        request: RecordClientQuestionRelayedRequest,
    ) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
        record_client_question_relayed(&self.ports(), who, request).await
    }

    async fn relay(
        &self,
        who: u128,
        request: RecordClientQuestionRelayedRequest,
    ) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
        self.relay_as(&human(who), request).await
    }

    async fn relay_now(
        &self,
        who: u128,
        question: u64,
    ) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
        let request = self.relay_request(question);
        self.relay(who, request).await
    }

    /// No response to `relay` of `question`, checked today.
    fn no_response_request(&self, question: u64, relay: u64) -> RecordClientNoResponseRequest {
        RecordClientNoResponseRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question,
            relay,
            checked_on_micros: TODAY,
            reason: REASON.into(),
        }
    }

    async fn no_response_as(
        &self,
        who: &Principal,
        request: RecordClientNoResponseRequest,
    ) -> Result<ClientNoResponseReceipt, WorkbenchError> {
        record_client_no_response(&self.ports(), who, request).await
    }

    async fn no_response(
        &self,
        who: u128,
        request: RecordClientNoResponseRequest,
    ) -> Result<ClientNoResponseReceipt, WorkbenchError> {
        self.no_response_as(&human(who), request).await
    }

    async fn no_response_now(
        &self,
        who: u128,
        question: u64,
        relay: u64,
    ) -> Result<ClientNoResponseReceipt, WorkbenchError> {
        let request = self.no_response_request(question, relay);
        self.no_response(who, request).await
    }

    /// An answer to `question` said yesterday by email.
    fn answer_request(&self, question: u64) -> RecordClientAnswerRequest {
        RecordClientAnswerRequest {
            topic_id: self.topic,
            command_id: self.command(),
            question,
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: vec![],
        }
    }

    async fn answer(
        &self,
        who: u128,
        request: RecordClientAnswerRequest,
    ) -> Result<u64, WorkbenchError> {
        record_client_answer(&self.ports(), &human(who), request)
            .await
            .map(|receipt| receipt.statement.expect("an answer's statement"))
    }

    async fn answer_now(&self, who: u128, question: u64) -> Result<u64, WorkbenchError> {
        let request = self.answer_request(question);
        self.answer(who, request).await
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

    /// The viewer's attention list for `scope` (S-01 when `None`).
    async fn attention(&self, viewer: u128, scope: Option<Uuid>) -> AttentionListWire {
        AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    store: self.store.clone(),
                    topic: self.topic,
                }),
                access: self.store.clone(),
                workbench: self.store.clone(),
                sessions: None,
                content: self.store.clone(),
                ledger: self.store.as_ref(),
                clock: self.clock.clone(),
            },
        }
        .read_reflected(&human(viewer), scope)
        .await
        .expect("attention list")
        .0
    }

    /// Every viewer's attention list in the topic and on S-01.
    async fn attention_lists(&self) -> Vec<AttentionListWire> {
        let mut lists = Vec::new();
        for viewer in [OWNER, B, C] {
            for scope in [Some(self.topic), None] {
                lists.push(self.attention(viewer, scope).await);
            }
        }
        lists
    }
}

#[tokio::test]
async fn a_member_who_is_not_related_records_a_relay_on_the_relay_stream_only() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    let command = f.command();
    let receipt = record_client_question_relayed(
        &recording.ports(),
        &human(C),
        RecordClientQuestionRelayedRequest {
            topic_id: f.topic,
            command_id: command,
            question: 1,
            channel: ClientChannel::Email,
            relayed_on_micros: YESTERDAY,
        },
    )
    .await
    .unwrap();
    assert_eq!((receipt.question, receipt.relay), (1, 1));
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
    assert!(batch.content_writes.is_empty(), "a relay writes no body");
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(batch.events.len(), 1, "one event");
    assert_eq!(
        relay_event(&batch.events[0]),
        &ClientRelayEvent::ClientQuestionRelayed(ClientQuestionRelayed {
            relay: 1,
            question: 1,
            topic_id: f.topic,
            topic_version: version,
            channel: ClientChannel::Email,
            relayed_on_micros: YESTERDAY,
            relayer: id(C),
        })
    );
    let header = &batch.events[0].header;
    assert_eq!(recording.minted(), vec![Minted::Event(header.event_id)]);
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, command);
    assert_eq!(header.correlation_id, command);
    assert_eq!(header.actor, human(C).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 5_000) * 1_000);
    assert_eq!(header.schema_version, 1);
    assert_eq!(
        batch.idempotency.key,
        key(C, "RecordClientQuestionRelayed", f.topic, command)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        relay_digest(f.topic, 1, 2, YESTERDAY)
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"question":1,"relay":1}"#.to_vec(),
        "the stored receipt"
    );

    // The topic stream and version are untouched; the question is relayed
    // and still unconfirmed by client.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    assert_eq!(f.events_on(f.relay_stream()).len(), 2);
    let status = f.status(1).await.unwrap();
    assert_eq!(status, ClientQuestionStatus::Relayed);
    assert!(status.client_unconfirmed());
    assert_eq!(
        f.question(B, 1).await,
        ClientQuestionWire {
            question: 1,
            text: QUESTION.into(),
            author: "dara".into(),
            topic_version: version,
            posed_at_micros: NOW_MS * 1_000,
            status: ClientQuestionStatusWire::Relayed,
            answers: Vec::new(),
            relays: vec![ClientQuestionRelayWire {
                relay: 1,
                channel: ClientChannelWire::Email,
                relayed_on_micros: YESTERDAY,
                relayer: "yuna".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 5_000) * 1_000,
            }],
            no_responses: Vec::new(),
        }
    );
}

#[tokio::test]
async fn every_channel_is_relayed_and_digested_with_its_own_code() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    for (number, (channel, code, wire)) in [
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
        let mut request = f.relay_request(1);
        request.channel = channel;
        let receipt = record_client_question_relayed(&recording.ports(), &human(OWNER), request)
            .await
            .unwrap();
        assert_eq!(receipt.relay, number as u64 + 1, "{channel:?}");
        assert_eq!(
            recording.batch().idempotency.request_digest,
            relay_digest(f.topic, 1, code, YESTERDAY),
            "{channel:?}"
        );
        let read = f.question(C, 1).await;
        assert_eq!(read.relays[number].channel, wire, "{channel:?}");
    }
    // Relaying the same question again and again keeps it relayed.
    assert_eq!(f.status(1).await, Some(ClientQuestionStatus::Relayed));
}

#[tokio::test]
async fn a_no_response_writes_one_trimmed_reason_and_keeps_the_question_unconfirmed() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    f.clock.set_time(NOW_MS + 7_000);
    let recording = Recording::new(&f);
    let command = f.command();
    let receipt = record_client_no_response(
        &recording.ports(),
        &human(OWNER),
        RecordClientNoResponseRequest {
            topic_id: f.topic,
            command_id: command,
            question: 1,
            relay: 1,
            checked_on_micros: TODAY,
            reason: format!("  {REASON}\n"),
        },
    )
    .await
    .unwrap();
    assert_eq!((receipt.question, receipt.no_response), (1, 1));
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
                version: 2,
            },
        ],
        "exactly the topic and relay streams"
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.events.len(), 1, "one event");
    let ClientRelayEvent::ClientNoResponseRecorded(recorded) =
        relay_event(&batch.events[0]).clone()
    else {
        panic!("a recorded no response");
    };
    assert_eq!(
        recorded,
        ClientNoResponseRecorded {
            no_response: 1,
            question: 1,
            relay: 1,
            topic_id: f.topic,
            topic_version: version,
            checked_on_micros: TODAY,
            reason: recorded.reason.clone(),
            recorder: id(OWNER),
        }
    );
    assert_eq!(recorded.reason.version, 1);
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![(recorded.reason.clone(), REASON)],
        "one trimmed reason"
    );
    // The reason reference, then the event id.
    let header = &batch.events[0].header;
    assert_eq!(
        recording.minted(),
        vec![
            Minted::Uuid(recorded.reason.content_id),
            Minted::Event(header.event_id)
        ]
    );
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, command);
    assert_eq!(header.correlation_id, command);
    assert_eq!(header.actor, human(OWNER).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 7_000) * 1_000);
    assert_eq!(
        batch.idempotency.key,
        key(OWNER, "RecordClientNoResponse", f.topic, command)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        no_response_digest(f.topic, 1, 1, TODAY, REASON)
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"question":1,"no_response":1}"#.to_vec(),
        "the stored receipt"
    );

    // Not a statement, an answer or an acceptance: no statement number, no
    // topic version, and the question stays unconfirmed by client.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert!(state.statements.is_empty(), "no statement recorded");
    assert_eq!(state.answers_to(1).count(), 0);
    let status = state.question_status(1).unwrap();
    assert_eq!(status, ClientQuestionStatus::NoResponseRecorded);
    assert!(status.client_unconfirmed());
    let read = f.question(D, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::NoResponseRecorded);
    assert!(read.answers.is_empty());
    assert_eq!(read.relays.len(), 1);
    assert_eq!(
        read.no_responses,
        vec![ClientNoResponseWire {
            no_response: 1,
            relay: 1,
            checked_on_micros: TODAY,
            reason: REASON.into(),
            recorder: "owner".into(),
            topic_version: version,
            recorded_at_micros: (NOW_MS + 7_000) * 1_000,
        }]
    );
}

#[tokio::test]
async fn later_answers_and_new_relays_follow_the_records_and_keep_every_history() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    f.pose_now(C, "Who signs off for legal?").await;
    assert_eq!(f.status(1).await, Some(ClientQuestionStatus::Kept));
    assert_eq!(f.relay_now(C, 1).await.unwrap().relay, 1);
    assert_eq!(f.no_response_now(B, 1, 1).await.unwrap().no_response, 1);
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::NoResponseRecorded)
    );

    // Relayed again after a no response: relayed, the no response stays as
    // relay 1's history, and relay 2 may get its own.
    assert_eq!(f.relay_now(OWNER, 1).await.unwrap().relay, 2);
    assert_eq!(f.status(1).await, Some(ClientQuestionStatus::Relayed));
    let read = f.question(D, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::Relayed);
    let relays: Vec<_> = read.relays.iter().map(|relay| relay.relay).collect();
    assert_eq!(relays, vec![1, 2]);
    let no_responses: Vec<_> = read
        .no_responses
        .iter()
        .map(|record| (record.no_response, record.relay))
        .collect();
    assert_eq!(no_responses, vec![(1, 1)]);
    assert_eq!(f.no_response_now(D, 1, 2).await.unwrap().no_response, 2);
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::NoResponseRecorded)
    );

    // A later client answer is always allowed; the question is answered and
    // every relay and no response stays.
    assert_eq!(f.answer_now(C, 1).await.unwrap(), 1);
    let status = f.status(1).await.unwrap();
    assert_eq!(status, ClientQuestionStatus::AnswerRecorded);
    assert!(!status.client_unconfirmed());
    let read = f.question(OWNER, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::AnswerRecorded);
    assert_eq!(read.answers.len(), 1);
    assert_eq!(read.relays.len(), 2);
    let no_responses: Vec<_> = read
        .no_responses
        .iter()
        .map(|record| (record.no_response, record.relay, record.recorder.as_str()))
        .collect();
    assert_eq!(no_responses, vec![(1, 1, "mina"), (2, 2, "dara")]);

    // Relaying an answered question records the relay; it stays answered.
    assert_eq!(f.relay_now(B, 1).await.unwrap().relay, 3);
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    assert_eq!(f.answer_now(OWNER, 2).await.unwrap(), 2);
    assert_eq!(f.relay_now(D, 2).await.unwrap().relay, 4);
    assert_eq!(
        f.status(2).await,
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    assert_eq!(
        f.question(B, 2).await.status,
        ClientQuestionStatusWire::AnswerRecorded
    );

    // Questions, statements, relays and no responses number apart.
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.relays.len(),
            state.no_responses.len()
        ),
        (2, 2, 4, 2)
    );
    assert_eq!(state.version, 10);
    let of_first: Vec<_> = state
        .relays_of(1)
        .map(|record| record.relayed.relay)
        .collect();
    assert_eq!(of_first, vec![1, 2, 3]);
    let of_second: Vec<_> = state
        .relays_of(2)
        .map(|record| record.relayed.relay)
        .collect();
    assert_eq!(of_second, vec![4]);
    let no_responses: Vec<_> = state
        .no_responses_of(1)
        .map(|record| record.recorded.no_response)
        .collect();
    assert_eq!(no_responses, vec![1, 2]);
    assert!(state.no_responses_of(2).next().is_none());
}

#[tokio::test]
async fn refusals_after_the_membership_check_write_nothing() {
    let f = Fixture::new().await;
    // Today's records are judged against a UTC midnight recording time.
    let now = TODAY + DAY_MICROS;
    f.clock.set_time(now / 1_000);
    for question in ["First", "Second", "Third"] {
        f.pose_now(D, question).await;
    }
    let count = f.store.event_count();

    // A question that does not exist, for both commands.
    assert_eq!(f.relay_now(OWNER, 9).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.relay_now(OWNER, 0).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.no_response_now(OWNER, 9, 1).await, Err(invalid(NO_SUCH)));
    // Never relayed.
    assert_eq!(f.no_response_now(C, 1, 1).await, Err(invalid(NOT_RELAYED)));
    // Relayed later than the recording day plus one day.
    let mut late = f.relay_request(1);
    late.relayed_on_micros = now + 2 * DAY_MICROS;
    assert_eq!(f.relay(C, late).await, Err(invalid(RELAYED_AFTER)));
    assert_eq!(f.store.event_count(), count, "nothing written");

    // One day of leeway, and no lower bound for an old relay.
    let mut tomorrow = f.relay_request(1);
    tomorrow.relayed_on_micros = now + DAY_MICROS;
    assert_eq!(f.relay(C, tomorrow).await.unwrap().relay, 1);
    let mut old = f.relay_request(2);
    old.relayed_on_micros = now - 3 * DAY_MICROS;
    assert_eq!(f.relay(C, old).await.unwrap().relay, 2);
    let count = f.store.event_count();

    // A relay that does not exist or is another question's.
    assert_eq!(
        f.no_response_now(B, 1, 9).await,
        Err(invalid(NO_SUCH_RELAY))
    );
    assert_eq!(
        f.no_response_now(B, 1, 2).await,
        Err(invalid(NO_SUCH_RELAY))
    );
    assert_eq!(f.no_response_now(B, 3, 1).await, Err(invalid(NOT_RELAYED)));
    // Checked later than today plus one day, or before the relay.
    let mut late = f.no_response_request(2, 2);
    late.checked_on_micros = now + 2 * DAY_MICROS;
    assert_eq!(f.no_response(B, late).await, Err(invalid(CHECKED_AFTER)));
    let mut early = f.no_response_request(2, 2);
    early.checked_on_micros = now - 4 * DAY_MICROS;
    assert_eq!(f.no_response(B, early).await, Err(invalid(CHECKED_BEFORE)));
    let mut before_relay = f.no_response_request(1, 1);
    before_relay.checked_on_micros = now;
    assert_eq!(
        f.no_response(B, before_relay).await,
        Err(invalid(CHECKED_BEFORE))
    );
    assert_eq!(f.store.event_count(), count, "nothing written");

    // Checked on the relay's own day, and on the day after the recording.
    let mut same_day = f.no_response_request(2, 2);
    same_day.checked_on_micros = now - 3 * DAY_MICROS;
    assert_eq!(f.no_response(B, same_day).await.unwrap().no_response, 1);
    let mut next_day = f.no_response_request(1, 1);
    next_day.checked_on_micros = now + DAY_MICROS;
    assert_eq!(f.no_response(C, next_day).await.unwrap().no_response, 2);
    let count = f.store.event_count();

    // A second no response for the same relay, with a new command.
    let mut twice = f.no_response_request(2, 2);
    twice.checked_on_micros = now;
    assert_eq!(
        f.no_response(D, twice).await,
        Err(invalid(NO_RESPONSE_TWICE))
    );
    // A stale relay number: relay 3 is now question 2's latest.
    assert_eq!(f.relay_now(OWNER, 2).await.unwrap().relay, 3);
    let count_after_relay = f.store.event_count();
    assert_eq!(count_after_relay, count + 1);
    let mut stale = f.no_response_request(2, 2);
    stale.checked_on_micros = now;
    assert_eq!(f.no_response(D, stale).await, Err(WorkbenchError::Conflict));
    // Answered: no response is refused, whatever the relay.
    assert_eq!(f.answer_now(OWNER, 1).await.unwrap(), 1);
    let count = f.store.event_count();
    let mut answered = f.no_response_request(1, 1);
    answered.checked_on_micros = now;
    assert_eq!(
        f.no_response(D, answered).await,
        Err(invalid(ALREADY_ANSWERED))
    );
    assert_eq!(f.store.event_count(), count, "nothing written");
    let state = fold_client_relay(&f.snapshot().await).unwrap();
    assert_eq!((state.relays.len(), state.no_responses.len()), (3, 2));
}

#[tokio::test]
async fn people_only_and_invalid_input_make_no_port_call() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    let relay = f.relay_request(1);
    f.relay(C, relay.clone()).await.unwrap();
    let no_response = f.no_response_request(1, 1);
    f.no_response(OWNER, no_response.clone()).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(OWNER).to_string(), kind.clone());
        assert_eq!(
            record_client_question_relayed(&recording.ports(), &ai, f.relay_request(1)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        assert_eq!(
            record_client_no_response(&recording.ports(), &ai, f.no_response_request(1, 1)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        let mut empty = f.no_response_request(1, 0);
        empty.reason = String::new();
        assert_eq!(
            record_client_no_response(&recording.ports(), &ai, empty).await,
            Err(invalid(NOT_HUMAN)),
            "the person check comes first: {kind:?}"
        );
    }
    // Dates that are not a UTC midnight, even for command ids that already
    // have a receipt.
    for micros in [1, -1, TODAY - 1, TODAY + 1, i64::MIN, i64::MAX] {
        let mut relayed = relay.clone();
        relayed.relayed_on_micros = micros;
        assert_eq!(
            record_client_question_relayed(&recording.ports(), &human(C), relayed).await,
            Err(invalid(RELAY_DATE)),
            "{micros}"
        );
        let mut checked = no_response.clone();
        checked.checked_on_micros = micros;
        assert_eq!(
            record_client_no_response(&recording.ports(), &human(OWNER), checked).await,
            Err(invalid(CHECKED_DATE)),
            "{micros}"
        );
        assert_eq!(recording.calls(), 0, "before any port: {micros}");
    }
    // Relay 0 is no relay.
    let mut zero = no_response.clone();
    zero.relay = 0;
    assert_eq!(
        record_client_no_response(&recording.ports(), &human(OWNER), zero).await,
        Err(invalid(NO_SUCH_RELAY))
    );
    assert_eq!(
        record_client_no_response(&recording.ports(), &human(B), f.no_response_request(1, 0)).await,
        Err(invalid(NO_SUCH_RELAY))
    );
    // The reason: empty, too long, or with any control character but a line
    // break anywhere, judged on the raw text before trimming.
    let long = "r".repeat(1001);
    for (reason, message) in [
        ("", REASON_EMPTY),
        ("   ", REASON_EMPTY),
        (" \n \n ", REASON_EMPTY),
        (long.as_str(), REASON_LONG),
        ("No\u{7}reply", REASON_CONTROL),
        ("No\u{1b}reply", REASON_CONTROL),
    ] {
        let mut request = f.no_response_request(1, 1);
        request.reason = reason.into();
        assert_eq!(
            record_client_no_response(&recording.ports(), &human(B), request).await,
            Err(invalid(message)),
            "{reason:?}"
        );
    }
    for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{7}'] {
        for reason in [format!("{control}No reply"), format!("No reply{control}")] {
            // The command id that already has a receipt: refused before any
            // replay lookup.
            let mut request = no_response.clone();
            request.reason = reason.clone();
            assert_eq!(
                record_client_no_response(&recording.ports(), &human(B), request).await,
                Err(invalid(REASON_CONTROL)),
                "{reason:?}"
            );
            assert_eq!(recording.calls(), 0, "{reason:?}");
        }
    }
    // The reason is judged first, then the date, then the relay number.
    let mut all_wrong = f.no_response_request(1, 0);
    all_wrong.reason = "\t".into();
    all_wrong.checked_on_micros = 1;
    assert_eq!(
        record_client_no_response(&recording.ports(), &human(B), all_wrong).await,
        Err(invalid(REASON_CONTROL))
    );
    let mut date_and_relay = f.no_response_request(1, 0);
    date_and_relay.checked_on_micros = 1;
    assert_eq!(
        record_client_no_response(&recording.ports(), &human(B), date_and_relay).await,
        Err(invalid(CHECKED_DATE))
    );
    assert_eq!(recording.calls(), 0, "no guard, read, replay or commit");
    assert!(recording.minted().is_empty(), "no id minted");
    assert_eq!(recording.clock_reads(), 0, "no clock read");
    assert_eq!(f.store.event_count(), count);

    // The stored receipts still replay.
    assert_eq!(f.relay(C, relay).await.unwrap().relay, 1);
    assert_eq!(
        f.no_response(OWNER, no_response).await.unwrap().no_response,
        1
    );
    // The limit counts characters after trimming, and is inclusive; line
    // breaks inside are kept.
    let reason = format!("\n  {}\n{}  \n", "가".repeat(500), "나".repeat(499));
    assert_eq!(f.relay_now(C, 1).await.unwrap().relay, 2);
    let mut request = f.no_response_request(1, 2);
    request.reason = reason.clone();
    assert_eq!(f.no_response(B, request).await.unwrap().no_response, 2);
    assert_eq!(f.question(D, 1).await.no_responses[1].reason, reason.trim());
}

#[tokio::test]
async fn a_non_member_and_a_missing_topic_get_the_same_not_found() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let count = f.store.event_count();
    let outsider = f.relay_now(OUTSIDER, 1).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    // A non-member cannot learn that a question or a relay does not exist.
    assert_eq!(f.relay_now(OUTSIDER, 9).await, outsider);
    let mut missing = f.relay_request(1);
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.relay(C, missing).await, outsider);
    let unparsable = principal("not-a-uuid".into(), ActorKind::Human);
    assert_eq!(f.relay_as(&unparsable, f.relay_request(1)).await, outsider);

    let no_outsider = f.no_response_now(OUTSIDER, 1, 1).await;
    assert_eq!(no_outsider, Err(WorkbenchError::NotFound));
    assert_eq!(f.no_response_now(OUTSIDER, 9, 9).await, no_outsider);
    assert_eq!(f.no_response_now(OUTSIDER, 1, 9).await, no_outsider);
    let mut missing = f.no_response_request(1, 1);
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.no_response(C, missing).await, no_outsider);
    assert_eq!(
        f.no_response_as(&unparsable, f.no_response_request(1, 1))
            .await,
        no_outsider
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
    f.pose_now(D, QUESTION).await;
    f.pose_now(D, "Second question").await;
    let relay = f.relay_request(1);
    let relayed = f.relay(C, relay.clone()).await.unwrap();
    let no_response = f.no_response_request(1, 1);
    let recorded = f.no_response(B, no_response.clone()).await.unwrap();
    let count = f.store.event_count();

    // A lost response: the exact retry gets the first receipt, nothing new.
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_question_relayed(&recording.ports(), &human(C), relay.clone()).await,
        Ok(relayed.clone())
    );
    assert_eq!(
        record_client_no_response(&recording.ports(), &human(B), no_response.clone()).await,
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

    // The same command with different input conflicts and commits nothing.
    let mut question = relay.clone();
    question.question = 2;
    let mut channel = relay.clone();
    channel.channel = ClientChannel::Call;
    let mut relayed_on = relay.clone();
    relayed_on.relayed_on_micros = YESTERDAY - DAY_MICROS;
    for changed in [question, channel, relayed_on] {
        assert_eq!(
            f.relay(C, changed.clone()).await,
            Err(WorkbenchError::Conflict),
            "{changed:?}"
        );
    }
    let mut question = no_response.clone();
    question.question = 2;
    let mut relay_number = no_response.clone();
    relay_number.relay = 2;
    let mut checked_on = no_response.clone();
    checked_on.checked_on_micros = YESTERDAY;
    let mut reason = no_response.clone();
    reason.reason = "A different reason".into();
    for changed in [question, relay_number, checked_on, reason] {
        assert_eq!(
            f.no_response(B, changed.clone()).await,
            Err(WorkbenchError::Conflict),
            "{changed:?}"
        );
    }
    // The trimmed reason is what is digested.
    let mut padded = no_response.clone();
    padded.reason = format!("\n {REASON} \n");
    assert_eq!(f.no_response(B, padded).await, Ok(recorded.clone()));
    assert_eq!(f.store.event_count(), count);

    // Later records never refuse a retry of a request that succeeded: after
    // a new relay and an answer, both retries still get the first receipts.
    assert_eq!(f.relay_now(OWNER, 1).await.unwrap().relay, 2);
    assert_eq!(f.answer_now(OWNER, 1).await.unwrap(), 1);
    let count = f.store.event_count();
    assert_eq!(f.relay(C, relay).await, Ok(relayed));
    assert_eq!(f.no_response(B, no_response).await, Ok(recorded));
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn a_member_removed_after_recording_gets_no_replay() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    let relay = f.relay_request(1);
    f.relay(C, relay.clone()).await.unwrap();
    let no_response = f.no_response_request(1, 1);
    f.no_response(C, no_response.clone()).await.unwrap();
    f.remove(C).await;
    let count = f.store.event_count();
    assert_eq!(f.relay(C, relay).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.no_response(C, no_response).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.read_result(C).await, Err(WorkbenchError::NotFound));
    // The records stay; members read them under a former member.
    let read = f.question(OWNER, 1).await;
    assert_eq!(read.relays[0].relayer, FORMER);
    assert_eq!(read.no_responses[0].recorder, FORMER);
    assert!(!has_uuid(&serde_json::to_string(&read).unwrap()));
}

#[tokio::test]
async fn a_relay_landing_first_conflicts_a_held_no_response_whose_retry_is_stale() {
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let request = f.no_response_request(1, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.no_response(OWNER, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.relay_now(B, 1).await.unwrap().relay, 2);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only one committed");
    // Judged on a new snapshot, relay 1 is no longer the latest: the retry
    // never attaches the no response to a relay its recorder did not see.
    assert_eq!(
        f.no_response(OWNER, request).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.no_response_now(OWNER, 1, 2).await.unwrap().no_response, 1);
    let no_responses: Vec<_> = f
        .question(D, 1)
        .await
        .no_responses
        .iter()
        .map(|record| record.relay)
        .collect();
    assert_eq!(no_responses, vec![2]);

    // A no response landing first conflicts a held relay; its retry is the
    // next relay.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let request = f.relay_request(1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.relay(B, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.no_response_now(OWNER, 1, 1).await.unwrap().no_response, 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.relay(B, request).await.unwrap().relay, 2);
    assert_eq!(f.status(1).await, Some(ClientQuestionStatus::Relayed));
}

#[tokio::test]
async fn a_no_response_and_an_answer_at_once_commit_one() {
    // The answer lands first: the held no response conflicts, and its retry
    // finds the question answered.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let request = f.no_response_request(1, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.no_response(OWNER, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.answer_now(B, 1).await.unwrap(), 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only one committed");
    assert_eq!(
        f.no_response(OWNER, request).await,
        Err(invalid(ALREADY_ANSWERED))
    );
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::AnswerRecorded)
    );

    // The no response lands first: the held answer conflicts, and its retry
    // records the answer anyway.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let request = f.answer_request(1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.answer(B, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.no_response_now(OWNER, 1, 1).await.unwrap().no_response, 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.answer(B, request).await.unwrap(), 1);
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    assert_eq!(f.question(C, 1).await.no_responses.len(), 1);
}

#[tokio::test]
async fn a_removal_a_topic_write_or_a_relay_write_after_the_snapshot_conflicts() {
    // The relayer is removed after the snapshot.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    let request = f.relay_request(1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.relay(C, request).await });
    hold.wait_held().await;
    f.remove(C).await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert!(f.question(OWNER, 1).await.relays.is_empty());

    // Any topic stream write after the snapshot conflicts a no response; the
    // retry is judged on the new topic version.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    f.relay_now(C, 1).await.unwrap();
    let request = f.no_response_request(1, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.no_response(D, pending_request).await });
    hold.wait_held().await;
    f.advance().await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.no_response(D, request).await.unwrap().no_response, 1);
    let version = f.version().await;
    assert_eq!(
        f.question(D, 1).await.no_responses[0].topic_version,
        version
    );

    // Another relay write (a new question) after the snapshot conflicts a
    // held relay; its retry commits.
    let f = Arc::new(Fixture::new().await);
    f.pose_now(D, QUESTION).await;
    let request = f.relay_request(1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.relay(C, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.pose_now(B, "Who signs off for legal?").await, 2);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.relay(C, request).await.unwrap().relay, 1);
}

#[tokio::test]
async fn every_failed_commit_stage_leaves_no_record_and_the_retry_commits_once() {
    // A relay writes no body, so it has no content write stage.
    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        f.pose_now(D, QUESTION).await;
        let count = f.store.event_count();
        let version = f.version().await;
        let request = f.relay_request(1);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.relay(C, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        assert!(f.question(B, 1).await.relays.is_empty(), "{stage:?}");
        let receipt = f
            .store
            .lookup_idempotent(
                &key(
                    C,
                    "RecordClientQuestionRelayed",
                    f.topic,
                    request.command_id,
                ),
                relay_digest(f.topic, 1, 2, YESTERDAY),
            )
            .await
            .unwrap();
        assert!(receipt.is_none(), "{stage:?}: no receipt");
        let committed = f.relay(C, request.clone()).await.unwrap();
        assert_eq!(committed.relay, 1, "{stage:?}");
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(
            f.relay(C, request).await.unwrap(),
            committed,
            "{stage:?}: the replay"
        );
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
    }
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        f.pose_now(D, QUESTION).await;
        f.relay_now(C, 1).await.unwrap();
        let count = f.store.event_count();
        let version = f.version().await;
        let request = f.no_response_request(1, 1);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.no_response(OWNER, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        assert!(f.question(B, 1).await.no_responses.is_empty(), "{stage:?}");
        let receipt = f
            .store
            .lookup_idempotent(
                &key(OWNER, "RecordClientNoResponse", f.topic, request.command_id),
                no_response_digest(f.topic, 1, 1, TODAY, REASON),
            )
            .await
            .unwrap();
        assert!(receipt.is_none(), "{stage:?}: no receipt");
        let committed = f.no_response(OWNER, request.clone()).await.unwrap();
        assert_eq!(committed.no_response, 1, "{stage:?}");
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(
            f.no_response(OWNER, request).await.unwrap(),
            committed,
            "{stage:?}: the replay"
        );
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(f.question(B, 1).await.no_responses[0].reason, REASON);
    }
}

#[tokio::test]
async fn every_member_reads_relays_and_no_responses_in_number_order_alike() {
    let f = Fixture::new().await;
    let version = f.version().await;
    f.pose_now(D, QUESTION).await;
    f.pose_now(C, "Second").await;
    f.pose_now(B, "Kept only").await;
    f.clock.set_time(NOW_MS + 1_000);
    f.relay_now(C, 1).await.unwrap();
    f.clock.set_time(NOW_MS + 2_000);
    let mut call = f.relay_request(2);
    call.channel = ClientChannel::Call;
    f.relay(OWNER, call).await.unwrap();
    f.clock.set_time(NOW_MS + 3_000);
    f.no_response_now(B, 1, 1).await.unwrap();
    f.clock.set_time(NOW_MS + 4_000);
    let mut meeting = f.relay_request(1);
    meeting.channel = ClientChannel::Meeting;
    meeting.relayed_on_micros = TODAY;
    f.relay(D, meeting).await.unwrap();
    f.clock.set_time(NOW_MS + 5_000);
    let mut later = f.no_response_request(1, 3);
    later.reason = "Still nothing after the meeting.".into();
    f.no_response(OWNER, later).await.unwrap();
    f.clock.set_time(NOW_MS + 6_000);

    let reference = normalized(f.read(OWNER).await);
    let first = reference
        .questions
        .iter()
        .find(|question| question.question == 1)
        .unwrap();
    assert_eq!(first.status, ClientQuestionStatusWire::NoResponseRecorded);
    assert_eq!(
        first.relays,
        vec![
            ClientQuestionRelayWire {
                relay: 1,
                channel: ClientChannelWire::Email,
                relayed_on_micros: YESTERDAY,
                relayer: "yuna".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 1_000) * 1_000,
            },
            ClientQuestionRelayWire {
                relay: 3,
                channel: ClientChannelWire::Meeting,
                relayed_on_micros: TODAY,
                relayer: "dara".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 4_000) * 1_000,
            },
        ]
    );
    assert_eq!(
        first.no_responses,
        vec![
            ClientNoResponseWire {
                no_response: 1,
                relay: 1,
                checked_on_micros: TODAY,
                reason: REASON.into(),
                recorder: "mina".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 3_000) * 1_000,
            },
            ClientNoResponseWire {
                no_response: 2,
                relay: 3,
                checked_on_micros: TODAY,
                reason: "Still nothing after the meeting.".into(),
                recorder: "owner".into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 5_000) * 1_000,
            },
        ]
    );
    let second = reference
        .questions
        .iter()
        .find(|question| question.question == 2)
        .unwrap();
    assert_eq!(second.status, ClientQuestionStatusWire::Relayed);
    assert_eq!(second.relays.len(), 1);
    assert_eq!(second.relays[0].relay, 2);
    assert_eq!(second.relays[0].channel, ClientChannelWire::Call);
    assert!(second.no_responses.is_empty());
    let third = reference
        .questions
        .iter()
        .find(|question| question.question == 3)
        .unwrap();
    assert_eq!(third.status, ClientQuestionStatusWire::NoAnswerRecorded);

    // The same for every current member but the read time, with no ids.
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

    // The wire keys: a question without relays or no responses keeps entry
    // 1's keys exactly; the new lists appear only when not empty.
    assert_eq!(keys_of(third), sorted(&QUESTION_KEYS));
    let mut relayed_keys = QUESTION_KEYS.to_vec();
    relayed_keys.push("relays");
    assert_eq!(keys_of(second), sorted(&relayed_keys));
    relayed_keys.push("no_responses");
    assert_eq!(keys_of(first), sorted(&relayed_keys));
    assert_eq!(
        keys_of(&first.relays[0]),
        sorted(&[
            "channel",
            "recorded_at_micros",
            "relay",
            "relayed_on_micros",
            "relayer",
            "topic_version",
        ])
    );
    assert_eq!(
        keys_of(&first.no_responses[0]),
        sorted(&[
            "checked_on_micros",
            "no_response",
            "reason",
            "recorded_at_micros",
            "recorder",
            "relay",
            "topic_version",
        ])
    );
    for (status, value) in [
        (
            ClientQuestionStatusWire::NoAnswerRecorded,
            "no_answer_recorded",
        ),
        (ClientQuestionStatusWire::Relayed, "relayed"),
        (
            ClientQuestionStatusWire::NoResponseRecorded,
            "no_response_recorded",
        ),
        (ClientQuestionStatusWire::AnswerRecorded, "answer_recorded"),
    ] {
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            format!("\"{value}\"")
        );
    }

    // A removed relayer and recorder read as a former member, never by id.
    f.remove(B).await;
    f.remove(D).await;
    let read = f.question(C, 1).await;
    assert_eq!(read.relays[0].relayer, "yuna");
    assert_eq!(read.relays[1].relayer, FORMER);
    assert_eq!(read.no_responses[0].recorder, FORMER);
    assert_eq!(read.no_responses[1].recorder, "owner");
    assert!(!has_uuid(&serde_json::to_string(&read).unwrap()));
}

#[tokio::test]
async fn the_read_takes_one_snapshot_one_access_recheck_and_reads_each_reason_once() {
    let f = Fixture::new().await;
    f.pose_now(D, QUESTION).await;
    f.pose_now(C, "Second").await;
    f.relay_now(C, 1).await.unwrap();
    f.no_response_now(OWNER, 1, 1).await.unwrap();
    f.relay_now(B, 1).await.unwrap();
    let mut later = f.no_response_request(1, 2);
    later.reason = "Still nothing.".into();
    f.no_response(D, later).await.unwrap();
    f.relay_now(B, 2).await.unwrap();
    let snapshot = f.snapshot().await;
    let mut expected = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(posed)) => {
                expected.insert((posed.body.content_id, posed.body.version));
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientNoResponseRecorded(recorded)) => {
                expected.insert((recorded.reason.content_id, recorded.reason.version));
            }
            _ => {}
        }
    }
    // Two question bodies and two reasons; relays carry no body.
    assert_eq!(expected.len(), 4);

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
async fn the_status_is_the_same_at_any_time_and_each_read_reads_the_clock_once() {
    let f = Fixture::new().await;
    // A question relayed 400 days ago, one with a no response, one kept.
    f.pose_now(D, "Relayed long ago").await;
    f.pose_now(D, "No response").await;
    f.pose_now(D, "Kept only").await;
    let mut old = f.relay_request(1);
    old.relayed_on_micros = TODAY - 400 * DAY_MICROS;
    f.relay(C, old).await.unwrap();
    f.relay_now(C, 2).await.unwrap();
    f.no_response_now(OWNER, 2, 2).await.unwrap();
    let count = f.store.event_count();

    let t0 = f.clock.now_micros();
    let times = [t0, t0 + 400 * DAY_MICROS, t0 + 3_652 * DAY_MICROS];
    let clock = Arc::new(SteppingClock {
        micros: times.to_vec(),
        reads: AtomicUsize::new(0),
    });
    let service = ClientRelayService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        clock.clone(),
    );
    let mut reads = Vec::new();
    for (step, at) in times.into_iter().enumerate() {
        let (read, _) = service.read_reflected(id(B), f.topic).await.unwrap();
        assert_eq!(clock.reads(), step + 1, "one clock read per read");
        assert_eq!(read.read_at_micros, at, "the read time is the clock's");
        reads.push(read);
    }
    let statuses: Vec<_> = reads[0]
        .questions
        .iter()
        .map(|question| (question.question, question.status))
        .collect();
    assert_eq!(
        statuses,
        vec![
            (3, ClientQuestionStatusWire::NoAnswerRecorded),
            (2, ClientQuestionStatusWire::NoResponseRecorded),
            (1, ClientQuestionStatusWire::Relayed),
        ]
    );
    for read in &reads[1..] {
        assert_eq!(
            read.questions, reads[0].questions,
            "only the read time differs"
        );
        assert_eq!(normalized(read.clone()), normalized(reads[0].clone()));
    }
    assert_eq!(f.store.event_count(), count, "time writes nothing");
    for question in 1..=3 {
        assert!(f.status(question).await.unwrap().client_unconfirmed());
    }
}

#[tokio::test]
async fn agreement_officialization_and_topic_writes_change_no_question_status() {
    let f = Fixture::new().await;
    let key_question = f.advance().await;
    f.propose().await;
    f.pose_now(C, "Relayed long ago").await;
    f.pose_now(C, "No response").await;
    f.pose_now(C, "Kept only").await;
    let mut old = f.relay_request(1);
    old.relayed_on_micros = TODAY - 400 * DAY_MICROS;
    f.relay(OWNER, old).await.unwrap();
    f.relay_now(C, 2).await.unwrap();
    f.no_response_now(B, 2, 2).await.unwrap();
    let version = f.version().await;
    let before = f.read(OWNER).await;
    assert_eq!(
        before.topic_version, version,
        "the records moved no version"
    );

    // Every related member agrees and the decision is officialized; then the
    // topic advances again.
    assert_eq!(f.agree_and_officialize(key_question).await, 1);
    assert_eq!(f.events_on(official_stream_id(f.topic)).len(), 1);
    f.advance().await;
    assert!(f.version().await > version);
    for viewer in MEMBERS {
        let read = f.read(viewer).await;
        assert_eq!(read.questions, before.questions, "viewer {viewer}");
    }
    assert_eq!(f.status(1).await, Some(ClientQuestionStatus::Relayed));
    assert_eq!(
        f.status(2).await,
        Some(ClientQuestionStatus::NoResponseRecorded)
    );
    assert_eq!(f.status(3).await, Some(ClientQuestionStatus::Kept));
    for question in 1..=3 {
        assert!(f.status(question).await.unwrap().client_unconfirmed());
    }
}

#[tokio::test]
async fn relays_and_no_responses_add_no_attention_item_now_or_400_days_later() {
    // Two identical topics in their own stores; only `with` gets relay
    // records.
    let with = Fixture::new().await;
    let without = Fixture::new().await;
    for f in [&with, &without] {
        f.advance().await;
        f.propose().await;
        f.pose_now(C, QUESTION).await;
        f.pose_now(D, "Kept only").await;
    }
    assert_eq!(with.topic, without.topic);
    let before = with.attention_lists().await;
    assert_eq!(before, without.attention_lists().await);
    with.relay_now(C, 1).await.unwrap();
    with.no_response_now(OWNER, 1, 1).await.unwrap();
    with.relay_now(B, 2).await.unwrap();
    // The same clock: the same lists for the owner, a related member and a
    // member who is not related, in the topic and on S-01.
    assert_eq!(with.attention_lists().await, before);

    // 400 days later nothing comes due: the lists match the topic without
    // relay records, and reading writes nothing.
    for f in [&with, &without] {
        f.clock.set_time(NOW_MS + 400 * DAY_MICROS / 1_000);
    }
    let count = with.store.event_count();
    let later = with.attention_lists().await;
    assert_eq!(later, without.attention_lists().await);
    assert_eq!(with.store.event_count(), count);
    for list in before.iter().chain(&later) {
        let json = serde_json::to_string(list).unwrap();
        for leaked in [QUESTION, REASON, "client-question", "Relayed", "relay"] {
            assert!(!json.contains(leaked), "{leaked}: {json}");
        }
    }
    assert_eq!(
        with.status(1).await,
        Some(ClientQuestionStatus::NoResponseRecorded)
    );
    assert_eq!(with.status(2).await, Some(ClientQuestionStatus::Relayed));
}

#[tokio::test]
async fn another_topics_relay_records_are_neither_read_nor_numbered_here() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    second.pose_now(C, QUESTION).await;
    let version = second.version().await;
    let before = second.read(C).await;
    first.pose_now(C, QUESTION).await;
    first.relay_now(C, 1).await.unwrap();
    first.no_response_now(OWNER, 1, 1).await.unwrap();
    assert_eq!(second.version().await, version);
    assert_eq!(normalized(second.read(C).await), normalized(before));
    let snapshot = second.snapshot().await;
    assert!(
        !snapshot.events.iter().any(|recorded| matches!(
            &recorded.event,
            DomainEvent::ClientRelay(
                ClientRelayEvent::ClientQuestionRelayed(_)
                    | ClientRelayEvent::ClientNoResponseRecorded(_)
            )
        )),
        "the other topic's relay records are not in this snapshot"
    );
    // The second topic's numbering is its own: relay 1 does not exist here
    // until its own first relay.
    assert_eq!(
        second.no_response_now(OWNER, 1, 1).await,
        Err(invalid(NOT_RELAYED))
    );
    assert_eq!(second.relay_now(C, 1).await.unwrap().relay, 1);
    assert_eq!(
        second
            .no_response_now(OWNER, 1, 1)
            .await
            .unwrap()
            .no_response,
        1
    );
    assert_eq!(first.question(C, 1).await.relays.len(), 1);
    assert_ne!(first.relay_stream(), second.relay_stream());
}

#[tokio::test]
async fn a_kept_question_reads_no_answer_recorded_with_the_entry_one_keys() {
    let f = Fixture::new().await;
    f.pose_now(C, QUESTION).await;
    let status = f.status(1).await.unwrap();
    assert_eq!(status, ClientQuestionStatus::Kept);
    assert!(status.client_unconfirmed());
    let read = f.question(D, 1).await;
    assert_eq!(read.status, ClientQuestionStatusWire::NoAnswerRecorded);
    assert!(read.relays.is_empty() && read.no_responses.is_empty());
    let json = serde_json::to_string(&read).unwrap();
    assert!(
        !json.contains("relays") && !json.contains("no_responses"),
        "{json}"
    );
    assert_eq!(keys_of(&read), sorted(&QUESTION_KEYS));
    // An answer without any relay is answer_recorded, as in entry 1.
    f.answer_now(OWNER, 1).await.unwrap();
    assert_eq!(
        f.status(1).await,
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    assert_eq!(keys_of(&f.question(D, 1).await), sorted(&QUESTION_KEYS));
}
