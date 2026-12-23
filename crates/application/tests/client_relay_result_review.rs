// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Result review relays (epic 6 entry 7) against the in-memory ledger: any
//! current topic member, related or not, records that they relayed the
//! current official result to the client as previewed (the official version
//! and its standing), how and on which day. The command writes one event on
//! the topic's relay stream, declares exactly the topic, relay and official
//! streams with no topic-wide guard and no body; the person check and input
//! validation make no port call; replays come only after the membership
//! check. A stale preview conflicts; each relay's currency against the
//! current official version is judged from the records alone. The S-11 read
//! previews the current official version by the 5.1 definition and lists the
//! relays newest first; the S-02 official read adds the latest relay. Neither
//! carries an execution fact, an identifier or a viewer-specific field.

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
    canonicalize, client_relay_stream_id, confirm_no_change_needed, execution_stream_id,
    fold_client_relay, fold_executions, handle_agreement, handle_membership, handle_open_topic,
    handle_understanding, handle_workbench, official_stream_id, officialize_decision,
    pose_client_question, record_client_opinion, record_client_question_relayed,
    record_execution_progress, record_result_review_relay, register_execution,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ClientChannel, ClientContextMark, ClientRelayEvent,
    ClientRelayService, ClockPort, CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt,
    ConfirmNoChangeRequest, ContentRef, ContentStorePort, DomainEvent, EventHeader, EventId,
    ExecutionService, ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord,
    MembershipAction, MembershipRequest, OfficialAgreementState, OfficialContentService,
    OfficializeDecisionRequest, OpenTopicRequest, PortError, PoseClientQuestionRequest, Principal,
    RecordClientOpinionRequest, RecordClientQuestionRelayedRequest, RecordExecutionProgressRequest,
    RecordResultReviewRelayRequest, RecordedDomainEvent, RegisterExecutionRequest,
    RelayedOfficialStanding, ResultReviewRelayReceipt, ResultReviewRelayed, Reversibility,
    TopicAccessSnapshot, TopicCommandPorts, UnderstandingReads, Uuid, WorkbenchCommandPorts,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    ClientChannelWire, ClientRelayOfficialWire, ClientRelayWire, ExecutionStateWire,
    OfficialAgreementStateWire, OfficialClientRelayWire, OfficialContentWire,
    ResultRelayCurrencyWire, ResultRelayWire,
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
const RESULT_DATE: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientRelayedOn,
};
const PREVIEW_FIRST: MessageCodeWire = MessageCodeWire::PreviewFirst;
const NO_OFFICIAL: MessageCodeWire = MessageCodeWire::RelayNeedsOfficial;
const AFTER_TODAY: MessageCodeWire = MessageCodeWire::ResultRelayedInFuture;
const BEFORE_OFFICIAL: MessageCodeWire = MessageCodeWire::ResultRelayedBeforeOfficial;
const FORMER: &str = "a former member";

const WORDING: &str = "Run the bounded pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const OPINION: &str = "The client wants a phased start.";
const SPEAKER: &str = "Ms. Han, client PM";
const EXECUTION_NAME: &str = "Pilot rollout";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
/// 2023-11-14T00:00:00Z, the UTC midnight of `NOW_MS`'s day: the day every
/// officialization here happens.
const TODAY: i64 = 1_699_920_000_000_000;
const YESTERDAY: i64 = TODAY - DAY_MICROS;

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

fn result_digest(
    topic: Uuid,
    official_version: u64,
    standing: RelayedOfficialStanding,
    channel: u8,
    relayed_on_micros: i64,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-result-relay-v1");
    hasher.update(topic.as_bytes());
    hasher.update(official_version.to_be_bytes());
    match standing {
        RelayedOfficialStanding::Current => hasher.update([0u8]),
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => {
            hasher.update([1u8]);
            hasher.update(reconsideration.to_be_bytes());
            hasher.update(since_topic_version.to_be_bytes());
        }
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        } => {
            hasher.update([2u8]);
            hasher.update(agreed_topic_version.to_be_bytes());
        }
    }
    hasher.update([channel]);
    hasher.update(relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

fn key(who: u128, topic: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: "RecordResultReviewRelay".into(),
        scope_marker: topic.to_string(),
        key: command,
    }
}

fn result_relayed(recorded: &RecordedDomainEvent) -> &ResultReviewRelayed {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ResultReviewRelayed(relayed)) => relayed,
        other => panic!("not a result relay: {other:?}"),
    }
}

/// What a preview's standing is on the wire, the way S-11 shows it.
fn standing_of(agreement: Option<OfficialAgreementStateWire>) -> RelayedOfficialStanding {
    match agreement {
        None => RelayedOfficialStanding::Current,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        },
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        },
    }
}

/// The official read's agreement state on the wire.
fn agreement_wire(state: &OfficialAgreementState) -> Option<OfficialAgreementStateWire> {
    match *state {
        OfficialAgreementState::Current => None,
        OfficialAgreementState::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }),
        OfficialAgreementState::NotCurrent {
            agreed_topic_version,
        } => Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }),
    }
}

/// The S-11 read without its read time.
fn normalized(mut read: ClientRelayWire) -> ClientRelayWire {
    read.read_at_micros = 0;
    read
}

/// The S-02 official read without its read time.
fn normalized_official(mut read: OfficialContentWire) -> OfficialContentWire {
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
            base: 0x6A70_0000 + u128::from(lane) * 0x100_0000,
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

    /// A topic whose decision wording v1 is officialized: official version
    /// 1, current. Returns the fixture and the key question.
    async fn officialized() -> (Self, Uuid) {
        let f = Self::new().await;
        let question = f.officialize_first().await;
        (f, question)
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

    /// The owner poses a key question: the topic stream advances without a
    /// cause. Returns the key question's id.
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

    /// B proposes the decision at the current topic version.
    async fn propose(&self) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises: Vec::new(),
        };
        self.agreement(B, action).await;
    }

    /// `who` checks every current key question at the current topic version,
    /// including `key_question` and questions added by a context advance.
    async fn align(&self, who: u128, key_question: Uuid) {
        let answers: Vec<_> = self
            .snapshot()
            .await
            .events
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::TopicKeyQuestionPosed(question) => Some(KeyQuestionAnswerInputWire {
                    question_id: question.question_id,
                    answer: "Alignment answer".into(),
                    meaning_unclear: false,
                }),
                _ => None,
            })
            .collect();
        assert!(answers
            .iter()
            .any(|answer| answer.question_id == key_question));
        self.understand(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers,
                reason: "Alignment reason".into(),
                personal: None,
            },
        )
        .await;
    }

    /// `who` agrees to wording 1 at the current topic version.
    async fn state_agree(&self, who: u128) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version: 1,
            position: "Agree".into(),
            reason: "Agreement reason".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await;
    }

    /// The officialization request for wording 1 at the current version.
    async fn officialization(&self) -> OfficializeDecisionRequest {
        OfficializeDecisionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            topic_version: self.version().await,
            wording_version: 1,
        }
    }

    async fn officialize(
        &self,
        request: OfficializeDecisionRequest,
    ) -> Result<u64, WorkbenchError> {
        officialize_decision(&self.ports(), &human(B), request)
            .await
            .map(|receipt| receipt.official_version)
    }

    /// Both related members check their understanding of `key_question` and
    /// agree to wording 1 at the current version.
    async fn agree_again(&self, key_question: Uuid) {
        for member in [OWNER, B] {
            self.align(member, key_question).await;
        }
        for member in [OWNER, B] {
            self.state_agree(member).await;
        }
    }

    /// Both agree again at the current version and B officializes: the next
    /// official version.
    async fn reofficialize(&self, key_question: Uuid) -> u64 {
        self.agree_again(key_question).await;
        let request = self.officialization().await;
        self.officialize(request).await.expect("officialized")
    }

    /// Official version 1: the owner poses a key question, B proposes, the
    /// owner and B check their understanding and agree, B officializes.
    /// Returns the key question.
    async fn officialize_first(&self) -> Uuid {
        let question = self.advance().await;
        self.propose().await;
        assert_eq!(self.reofficialize(question).await, 1);
        question
    }

    /// C records an opinion that marks the decision as changed: the topic
    /// advances with the client statement as its cause and, with an official
    /// record and none open, the reconsideration opens. Returns the topic
    /// version it advanced to.
    async fn open_reconsideration(&self) -> u64 {
        let request = self.marked_opinion().await;
        record_client_opinion(&self.ports(), &human(C), request)
            .await
            .expect("marked opinion")
            .context_topic_version
            .expect("the topic advanced")
    }

    async fn marked_opinion(&self) -> RecordClientOpinionRequest {
        RecordClientOpinionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            quote: OPINION.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: YESTERDAY,
            changes: vec![ClientContextMark::Decision { version: 1 }],
        }
    }

    /// The open reconsideration's number.
    async fn open_number(&self) -> u64 {
        match self.preview().await.1 {
            RelayedOfficialStanding::UnderReconsideration {
                reconsideration, ..
            } => reconsideration,
            other => panic!("no reconsideration is open: {other:?}"),
        }
    }

    async fn confirmation(&self) -> ConfirmNoChangeRequest {
        ConfirmNoChangeRequest {
            topic_id: self.topic,
            command_id: self.command(),
            reconsideration: self.open_number().await,
            topic_version: self.version().await,
            reason: "Nothing the pilot relies on moved".into(),
        }
    }

    async fn confirm(&self, who: u128) -> bool {
        let request = self.confirmation().await;
        confirm_no_change_needed(&self.ports(), &human(who), request)
            .await
            .expect("no change confirmed")
            .closed
    }

    /// Both related members confirm that no change is needed: it closes.
    async fn close_without_change(&self) {
        assert!(!self.confirm(OWNER).await);
        assert!(self.confirm(B).await);
    }

    /// B records a claim through the workbench.
    async fn record_claim(&self) -> Result<Uuid, WorkbenchError> {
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
            &human(B),
            WorkbenchCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action: WorkbenchActionWire::RecordClaim {
                    body: "Two teams can start next week".into(),
                    form: "Claim".into(),
                    state: "Uncertainty".into(),
                    evidence: Vec::new(),
                    condition: None,
                    scope: None,
                    review_result: None,
                    interprets: Vec::new(),
                },
            },
        )
        .await
        .map(|result| result.target_id)
    }

    /// B registers an irreversible execution of official version 1,
    /// assigned to B.
    async fn register_irreversible(&self) {
        register_execution(
            &self.ports(),
            &human(B),
            RegisterExecutionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                official_version: 1,
                name: EXECUTION_NAME.into(),
                description: "Roll out to two teams".into(),
                assignee: handle_of(B).into(),
                reversibility: Reversibility::Irreversible,
            },
        )
        .await
        .expect("execution registered");
    }

    async fn progress_request(&self) -> RecordExecutionProgressRequest {
        RecordExecutionProgressRequest {
            topic_id: self.topic,
            command_id: self.command(),
            number: 1,
            version: fold_executions(&self.snapshot().await)
                .unwrap()
                .get(1)
                .map_or(0, |record| record.version),
            note: "First team onboarded".into(),
            completes: false,
        }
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

    fn official_stream(&self) -> Uuid {
        official_stream_id(self.topic)
    }

    fn events_on(&self, stream: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    /// The header event id and time of official version `official_version`.
    fn official_header(&self, official_version: u64) -> (Uuid, i64) {
        self.events_on(self.official_stream())
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::DecisionOfficialized(event)
                    if event.official_version == official_version =>
                {
                    Some((recorded.header.event_id, recorded.header.recorded_at))
                }
                _ => None,
            })
            .expect("official record")
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: self.ids.as_ref(),
            clock: self.clock.as_ref(),
        }
    }

    /// What the S-11 preview shows now: the current official version and its
    /// standing.
    async fn preview(&self) -> (u64, RelayedOfficialStanding) {
        let official = self
            .read(C)
            .await
            .official
            .expect("an official version to preview");
        (official.official_version, standing_of(official.agreement))
    }

    /// A relay of exactly what the preview shows now, by email today.
    async fn relay_request(&self) -> RecordResultReviewRelayRequest {
        let (official_version, standing) = self.preview().await;
        RecordResultReviewRelayRequest {
            topic_id: self.topic,
            command_id: self.command(),
            official_version,
            standing,
            channel: ClientChannel::Email,
            relayed_on_micros: TODAY,
        }
    }

    async fn relay_as(
        &self,
        who: &Principal,
        request: RecordResultReviewRelayRequest,
    ) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
        record_result_review_relay(&self.ports(), who, request).await
    }

    async fn relay(
        &self,
        who: u128,
        request: RecordResultReviewRelayRequest,
    ) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
        self.relay_as(&human(who), request).await
    }

    async fn relay_now(&self, who: u128) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
        let request = self.relay_request().await;
        self.relay(who, request).await
    }

    fn service(&self) -> ClientRelayService {
        ClientRelayService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    fn official_service(&self) -> OfficialContentService {
        OfficialContentService::new(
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

    async fn official_result(&self, viewer: u128) -> Result<OfficialContentWire, WorkbenchError> {
        self.official_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
    }

    async fn official(&self, viewer: u128) -> OfficialContentWire {
        self.official_result(viewer)
            .await
            .expect("official content read")
    }

    /// `(number, currency)` of every result relay as S-11 shows it.
    async fn currencies(&self) -> Vec<(u64, ResultRelayCurrencyWire)> {
        self.read(D)
            .await
            .result_relays
            .iter()
            .map(|relay| (relay.result_relay, relay.currency))
            .collect()
    }

    /// The S-02 latest client relay.
    async fn latest(&self) -> Option<OfficialClientRelayWire> {
        self.official(D).await.latest_client_relay
    }
}

/// Starts `request` by `who` with its commit held, runs `other`, releases
/// it and returns the relay's outcome with the event count after `other`.
async fn relay_held_across<F, Fut>(
    f: &Arc<Fixture>,
    who: u128,
    request: RecordResultReviewRelayRequest,
    other: F,
) -> (Result<ResultReviewRelayReceipt, WorkbenchError>, usize)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.relay(who, request).await });
    hold.wait_held().await;
    other().await;
    let count = f.store.event_count();
    hold.release();
    (pending.await.unwrap(), count)
}

#[tokio::test]
async fn a_member_who_is_not_related_records_the_current_official_result_on_the_relay_stream_only()
{
    let (f, _) = Fixture::officialized().await;
    let version = f.version().await;
    let (official_event_id, officialized_at) = f.official_header(1);
    let topic_events = f.events_on(f.topic);
    let official_events = f.events_on(f.official_stream());
    let decision_events = f.events_on(ideapot_application::agreement::decision_stream_id(f.topic));
    let official_before = normalized_official(f.official(C).await);
    let request = f.relay_request().await;
    assert_eq!(
        (request.official_version, request.standing),
        (1, RelayedOfficialStanding::Current)
    );
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    let receipt = record_result_review_relay(&recording.ports(), &human(C), request.clone())
        .await
        .unwrap();
    assert_eq!((receipt.result_relay, receipt.official_version), (1, 1));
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
            ExpectedStreamVersion {
                stream_id: f.official_stream(),
                version: official_events.len() as u64,
            },
        ],
        "exactly the topic, relay and official streams"
    );
    assert!(
        batch.content_writes.is_empty(),
        "a result relay writes no body"
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(batch.events.len(), 1, "one event");
    assert_eq!(
        result_relayed(&batch.events[0]),
        &ResultReviewRelayed {
            result_relay: 1,
            topic_id: f.topic,
            topic_version: version,
            official_event_id,
            official_version: 1,
            wording_version: 1,
            official_topic_version: version,
            standing: RelayedOfficialStanding::Current,
            channel: ClientChannel::Email,
            relayed_on_micros: TODAY,
            relayer: id(C),
        }
    );
    let header = &batch.events[0].header;
    assert_eq!(recording.minted(), vec![Minted::Event(header.event_id)]);
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, request.command_id);
    assert_eq!(header.correlation_id, request.command_id);
    assert_eq!(header.actor, human(C).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 5_000) * 1_000);
    assert_eq!(header.schema_version, 1);
    assert_eq!(header.payload, canonicalize(&batch.events[0].event));
    assert_eq!(batch.idempotency.key, key(C, f.topic, request.command_id));
    assert_eq!(
        batch.idempotency.request_digest,
        result_digest(f.topic, 1, RelayedOfficialStanding::Current, 2, TODAY)
    );
    let stored: BTreeMap<String, u64> =
        serde_json::from_slice(&batch.idempotency.result_bytes).unwrap();
    assert_eq!(
        stored,
        [
            ("official_version".to_string(), 1),
            ("result_relay".to_string(), 1)
        ]
        .into()
    );

    // Nothing but the relay stream moved: no topic version, alignment,
    // decision, official, reconsideration or execution change.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic), topic_events);
    assert_eq!(f.events_on(f.official_stream()), official_events);
    assert_eq!(
        f.events_on(ideapot_application::agreement::decision_stream_id(f.topic)),
        decision_events
    );
    assert!(f.events_on(execution_stream_id(f.topic)).is_empty());
    assert_eq!(f.events_on(f.relay_stream()), batch.events);
    let official_after = normalized_official(f.official(C).await);
    assert_eq!(official_after.current, official_before.current);
    assert_eq!(official_after.agreement, None);
    assert!(official_after.reconsiderations.is_empty());

    // S-11 lists the relay as current; S-02 shows it as the latest relay of
    // the current official version, for every member alike.
    for viewer in MEMBERS {
        let read = f.read(viewer).await;
        let official = read.official.clone().expect("the preview");
        assert_eq!(
            official,
            ClientRelayOfficialWire {
                official_version: 1,
                wording_version: 1,
                topic_version: version,
                wording: WORDING.into(),
                conditions: Some(CONDITIONS.into()),
                uncertainty: Some(UNCERTAINTY.into()),
                agreement: None,
                officialized_at_micros: officialized_at,
            }
        );
        assert_eq!(
            read.result_relays,
            vec![ResultRelayWire {
                result_relay: 1,
                official_version: 1,
                wording_version: 1,
                official_topic_version: version,
                agreement: None,
                currency: ResultRelayCurrencyWire::Current,
                wording: WORDING.into(),
                conditions: Some(CONDITIONS.into()),
                uncertainty: Some(UNCERTAINTY.into()),
                channel: ClientChannelWire::Email,
                relayed_on_micros: TODAY,
                relayer: handle_of(C).into(),
                topic_version: version,
                recorded_at_micros: (NOW_MS + 5_000) * 1_000,
                reviews: Vec::new(),
            }]
        );
        assert_eq!(
            f.official(viewer).await.latest_client_relay,
            Some(OfficialClientRelayWire {
                result_relay: 1,
                official_version: 1,
                relayed_on_micros: TODAY,
                agreement: None,
                currency: ResultRelayCurrencyWire::Current,
            })
        );
    }
}

#[tokio::test]
async fn every_channel_is_relayed_and_digested_with_its_own_code() {
    let (f, _) = Fixture::officialized().await;
    for (number, (channel, code, wire)) in [
        (ClientChannel::Meeting, 0u8, ClientChannelWire::Meeting),
        (ClientChannel::Call, 1, ClientChannelWire::Call),
        (ClientChannel::Email, 2, ClientChannelWire::Email),
        (ClientChannel::Message, 3, ClientChannelWire::Message),
        (ClientChannel::Other, 4, ClientChannelWire::Other),
    ]
    .into_iter()
    .enumerate()
    {
        let mut request = f.relay_request().await;
        request.channel = channel;
        let recording = Recording::new(&f);
        let receipt = record_result_review_relay(&recording.ports(), &human(D), request)
            .await
            .unwrap();
        // The same official version may be relayed again and again.
        assert_eq!(receipt.result_relay, number as u64 + 1);
        assert_eq!(
            recording.batch().idempotency.request_digest,
            result_digest(f.topic, 1, RelayedOfficialStanding::Current, code, TODAY)
        );
        let read = f.read(D).await;
        assert_eq!(read.result_relays[0].channel, wire);
    }
}

#[tokio::test]
async fn a_relay_under_reconsideration_records_that_standing_and_stays_current() {
    let (f, _) = Fixture::officialized().await;
    let opened_at = f.open_reconsideration().await;
    let standing = RelayedOfficialStanding::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: opened_at,
    };
    let request = f.relay_request().await;
    assert_eq!((request.official_version, request.standing), (1, standing));
    let receipt = f.relay(D, request.clone()).await.unwrap();
    assert_eq!((receipt.result_relay, receipt.official_version), (1, 1));
    let recorded = f.events_on(f.relay_stream());
    let relayed = result_relayed(recorded.last().unwrap());
    assert_eq!(relayed.standing, standing);
    assert_eq!(relayed.topic_version, opened_at);
    assert_eq!(
        f.store
            .lookup_idempotent(
                &key(D, f.topic, request.command_id),
                result_digest(f.topic, 1, standing, 2, TODAY)
            )
            .await
            .unwrap()
            .map(|stored| stored.result_bytes.is_empty()),
        Some(false)
    );
    let marker = Some(OfficialAgreementStateWire::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: opened_at,
    });
    let read = f.read(C).await;
    assert_eq!(read.official.unwrap().agreement, marker);
    assert_eq!(read.result_relays[0].agreement, marker);
    assert_eq!(
        read.result_relays[0].currency,
        ResultRelayCurrencyWire::Current
    );
    assert_eq!(
        f.latest().await,
        Some(OfficialClientRelayWire {
            result_relay: 1,
            official_version: 1,
            relayed_on_micros: TODAY,
            agreement: marker,
            currency: ResultRelayCurrencyWire::Current,
        })
    );
}

#[tokio::test]
async fn a_reconsideration_after_a_relay_marks_it_until_it_closes_without_change() {
    let (f, _) = Fixture::officialized().await;
    f.relay_now(C).await.unwrap();
    assert_eq!(
        f.currencies().await,
        [(1, ResultRelayCurrencyWire::Current)]
    );
    let opened_at = f.open_reconsideration().await;
    let since = ResultRelayCurrencyWire::ReconsideredSince {
        reconsideration: 1,
        since_topic_version: opened_at,
    };
    assert_eq!(f.currencies().await, [(1, since)]);
    assert_eq!(
        f.latest()
            .await
            .map(|latest| (latest.agreement, latest.currency)),
        Some((None, since))
    );
    // The same official version is current again once the reconsideration
    // closes without change.
    f.close_without_change().await;
    assert_eq!(f.preview().await, (1, RelayedOfficialStanding::Current));
    assert_eq!(
        f.currencies().await,
        [(1, ResultRelayCurrencyWire::Current)]
    );
    assert_eq!(
        f.latest().await.map(|latest| latest.currency),
        Some(ResultRelayCurrencyWire::Current)
    );
    // A relay recorded under reconsideration 1 stays current while that
    // reconsideration is open, and is reconsidered since a later one.
    let (g, _) = Fixture::officialized().await;
    let first_opened = g.open_reconsideration().await;
    g.relay_now(D).await.unwrap();
    assert_eq!(
        g.currencies().await,
        [(1, ResultRelayCurrencyWire::Current)]
    );
    g.close_without_change().await;
    assert_eq!(
        g.currencies().await,
        [(1, ResultRelayCurrencyWire::Current)]
    );
    let second_opened = g.open_reconsideration().await;
    assert!(second_opened > first_opened);
    assert_eq!(
        g.currencies().await,
        [(
            1,
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 2,
                since_topic_version: second_opened,
            }
        )]
    );
}

#[tokio::test]
async fn a_reofficialization_replaces_every_earlier_relay_and_refuses_the_stale_preview() {
    let (f, question) = Fixture::officialized().await;
    let first = f.relay_request().await;
    let first_receipt = f.relay(C, first.clone()).await.unwrap();
    f.open_reconsideration().await;
    let second = f.relay_request().await;
    let second_receipt = f.relay(D, second.clone()).await.unwrap();
    assert_eq!(
        (second_receipt.result_relay, second_receipt.official_version),
        (2, 1)
    );
    assert_eq!(f.reofficialize(question).await, 2);
    let replaced = ResultRelayCurrencyWire::Replaced {
        current_official_version: 2,
    };
    assert_eq!(f.currencies().await, [(2, replaced), (1, replaced)]);
    assert_eq!(
        f.latest().await,
        Some(OfficialClientRelayWire {
            result_relay: 2,
            official_version: 1,
            relayed_on_micros: TODAY,
            agreement: Some(standing_wire_of(second.standing)),
            currency: replaced,
        })
    );
    assert_eq!(f.preview().await, (2, RelayedOfficialStanding::Current));
    // A new request from the old preview is stale and writes nothing.
    let count = f.store.event_count();
    for stale in [first.clone(), second.clone()] {
        let mut stale = stale;
        stale.command_id = f.command();
        assert_eq!(f.relay(B, stale).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.store.event_count(), count);
    // The requests that committed still replay their receipts.
    assert_eq!(f.relay(C, first).await.unwrap(), first_receipt);
    assert_eq!(f.relay(D, second).await.unwrap(), second_receipt);
    assert_eq!(f.store.event_count(), count);
    // Official version 2 is relayed as current; the earlier ones stay
    // replaced.
    assert_eq!(f.relay_now(B).await.unwrap().official_version, 2);
    assert_eq!(
        f.currencies().await,
        [
            (3, ResultRelayCurrencyWire::Current),
            (2, replaced),
            (1, replaced)
        ]
    );
}

fn standing_wire_of(standing: RelayedOfficialStanding) -> OfficialAgreementStateWire {
    match standing {
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        },
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        } => OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        },
        RelayedOfficialStanding::Current => panic!("a current standing has no marker"),
    }
}

#[tokio::test]
async fn a_topic_change_without_a_cause_is_previewed_and_recorded_as_not_current() {
    let (f, _) = Fixture::officialized().await;
    let agreed = f.version().await;
    f.advance().await;
    let not_current = RelayedOfficialStanding::NotCurrent {
        agreed_topic_version: agreed,
    };
    assert_eq!(f.preview().await, (1, not_current));
    let request = f.relay_request().await;
    f.relay(C, request).await.unwrap();
    let relayed = f.events_on(f.relay_stream());
    assert_eq!(result_relayed(&relayed[0]).standing, not_current);
    assert_eq!(result_relayed(&relayed[0]).topic_version, agreed + 1);
    let read = f.read(D).await;
    let marker = Some(OfficialAgreementStateWire::NotCurrent {
        agreed_topic_version: agreed,
    });
    assert_eq!(read.official.unwrap().agreement, marker);
    assert_eq!(read.result_relays[0].agreement, marker);
    // A topic that is no longer the current agreement does not make the
    // relay stale.
    assert_eq!(
        read.result_relays[0].currency,
        ResultRelayCurrencyWire::Current
    );
}

#[tokio::test]
async fn without_official_content_there_is_no_preview_and_a_relay_writes_nothing() {
    let f = Fixture::new().await;
    let request = |f: &Fixture| RecordResultReviewRelayRequest {
        topic_id: f.topic,
        command_id: f.command(),
        official_version: 1,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: TODAY,
    };
    // No decision, then a decision that is not officialized.
    for stage in ["no decision", "decision only"] {
        if stage == "decision only" {
            f.advance().await;
            f.propose().await;
        }
        let read = f.read(C).await;
        assert!(read.official.is_none(), "{stage}");
        assert!(read.result_relays.is_empty(), "{stage}");
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains("\"official\""), "{stage}: {json}");
        assert!(!json.contains("result_relays"), "{stage}: {json}");
        let count = f.store.event_count();
        let recording = Recording::new(&f);
        assert_eq!(
            record_result_review_relay(&recording.ports(), &human(C), request(&f)).await,
            Err(invalid(NO_OFFICIAL)),
            "{stage}"
        );
        assert!(recording.batches.lock().is_empty(), "{stage}: no commit");
        assert_eq!(f.store.event_count(), count, "{stage}");
        assert!(f.events_on(f.relay_stream()).is_empty(), "{stage}");
        assert_eq!(
            f.official(C).await.latest_client_relay,
            None,
            "{stage}: no S-02 line source"
        );
    }
}

#[tokio::test]
async fn a_stale_standing_preview_conflicts_without_a_write() {
    // The preview showed the current official content; a reconsideration
    // opened since.
    let (f, _) = Fixture::officialized().await;
    let request = f.relay_request().await;
    f.open_reconsideration().await;
    let count = f.store.event_count();
    assert_eq!(f.relay(C, request).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    // The preview showed reconsideration 1; it closed without change since.
    let request = f.relay_request().await;
    assert!(matches!(
        request.standing,
        RelayedOfficialStanding::UnderReconsideration { .. }
    ));
    f.close_without_change().await;
    let count = f.store.event_count();
    assert_eq!(f.relay(C, request).await, Err(WorkbenchError::Conflict));
    // The preview showed another reconsideration or another agreed version.
    for standing in [
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration: 2,
            since_topic_version: f.version().await,
        },
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version: 1,
        },
    ] {
        let mut request = f.relay_request().await;
        request.standing = standing;
        assert_eq!(f.relay(C, request).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.store.event_count(), count);
    assert!(fold_client_relay(&f.snapshot().await)
        .unwrap()
        .result_relays
        .is_empty());
}

#[tokio::test]
async fn the_relay_date_lies_between_the_officialization_day_and_the_recording() {
    let (f, _) = Fixture::officialized().await;
    let count = f.store.event_count();
    for (relayed_on, message) in [
        (YESTERDAY, BEFORE_OFFICIAL),
        (TODAY - 400 * DAY_MICROS, BEFORE_OFFICIAL),
        (TODAY + 2 * DAY_MICROS, AFTER_TODAY),
    ] {
        let mut request = f.relay_request().await;
        request.relayed_on_micros = relayed_on;
        assert_eq!(f.relay(C, request).await, Err(invalid(message)));
    }
    assert_eq!(f.store.event_count(), count, "nothing written");
    // The officialization day and the next day (the recording's leeway)
    // are accepted.
    for (number, relayed_on) in [TODAY, TODAY + DAY_MICROS].into_iter().enumerate() {
        let mut request = f.relay_request().await;
        request.relayed_on_micros = relayed_on;
        assert_eq!(
            f.relay(C, request).await.unwrap().result_relay,
            number as u64 + 1
        );
    }
    // Recorded exactly at a UTC midnight: one day later is the limit.
    f.clock.set_time((TODAY + DAY_MICROS) / 1_000);
    let mut request = f.relay_request().await;
    request.relayed_on_micros = TODAY + 2 * DAY_MICROS;
    assert_eq!(f.relay(D, request).await.unwrap().result_relay, 3);
    let mut request = f.relay_request().await;
    request.relayed_on_micros = TODAY + 3 * DAY_MICROS;
    assert_eq!(f.relay(D, request).await, Err(invalid(AFTER_TODAY)));
}

#[tokio::test]
async fn people_only_and_unpreviewed_or_malformed_input_make_no_port_call() {
    let (f, _) = Fixture::officialized().await;
    let relayed = f.relay_request().await;
    let receipt = f.relay(C, relayed.clone()).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(&f);
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(OWNER).to_string(), kind.clone());
        assert_eq!(
            record_result_review_relay(&recording.ports(), &ai, f.relay_request().await).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        let mut malformed = relayed.clone();
        malformed.relayed_on_micros = 1;
        malformed.official_version = 0;
        assert_eq!(
            record_result_review_relay(&recording.ports(), &ai, malformed).await,
            Err(invalid(NOT_HUMAN)),
            "the person check comes first: {kind:?}"
        );
    }
    // Dates that are not a UTC midnight, even for the command id that
    // already has a receipt.
    for micros in [1, -1, TODAY - 1, TODAY + 1, i64::MIN, i64::MAX] {
        let mut request = relayed.clone();
        request.relayed_on_micros = micros;
        assert_eq!(
            record_result_review_relay(&recording.ports(), &human(C), request).await,
            Err(invalid(RESULT_DATE)),
            "{micros}"
        );
        assert_eq!(recording.calls(), 0, "before any port: {micros}");
    }
    // A request that did not come from a preview: official version 0 or
    // reconsideration 0, again for the command id with a receipt.
    let mut zero_version = relayed.clone();
    zero_version.official_version = 0;
    let mut zero_reconsideration = relayed.clone();
    zero_reconsideration.standing = RelayedOfficialStanding::UnderReconsideration {
        reconsideration: 0,
        since_topic_version: 5,
    };
    for request in [zero_version, zero_reconsideration] {
        assert_eq!(
            record_result_review_relay(&recording.ports(), &human(C), request).await,
            Err(invalid(PREVIEW_FIRST))
        );
    }
    // The date is judged before the preview.
    let mut both = relayed.clone();
    both.official_version = 0;
    both.relayed_on_micros = TODAY + 1;
    assert_eq!(
        record_result_review_relay(&recording.ports(), &human(B), both).await,
        Err(invalid(RESULT_DATE))
    );
    assert_eq!(recording.calls(), 0, "no guard, read, replay or commit");
    assert_eq!(recording.snapshots(), 0);
    assert!(recording.batches.lock().is_empty());
    assert!(recording.minted().is_empty(), "no id minted");
    assert_eq!(recording.clock_reads(), 0, "no clock read");
    assert_eq!(f.store.event_count(), count);
    // The stored receipt still replays.
    assert_eq!(f.relay(C, relayed).await.unwrap(), receipt);
}

#[tokio::test]
async fn a_non_member_and_a_missing_topic_get_the_same_not_found() {
    let (f, _) = Fixture::officialized().await;
    f.relay_now(C).await.unwrap();
    let count = f.store.event_count();
    let outsider = f.relay(OUTSIDER, f.relay_request().await).await;
    let mut missing = f.relay_request().await;
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    let missing = f.relay(C, missing).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    assert_eq!(outsider, missing);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(
        f.read_result(OUTSIDER).await.map(|read| read.topic_version),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.official_result(OUTSIDER)
            .await
            .map(|read| read.topic_version),
        Err(WorkbenchError::NotFound)
    );
    let elsewhere = f
        .service()
        .read_reflected(id(C), Uuid::from_u128(0xDEAD_BEEF))
        .await
        .map(|(read, _)| read.topic_version);
    assert_eq!(elsewhere, Err(WorkbenchError::NotFound));
}

#[tokio::test]
async fn retries_replay_the_first_receipt_and_different_input_conflicts() {
    let (f, question) = Fixture::officialized().await;
    let request = f.relay_request().await;
    let receipt = f.relay(C, request.clone()).await.unwrap();
    let count = f.store.event_count();
    // The response was lost: the same request gets the same receipt, even
    // after the official version moved on.
    assert_eq!(f.relay(C, request.clone()).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), count);
    let mut later_date = request.clone();
    later_date.relayed_on_micros = TODAY + DAY_MICROS;
    let mut other_standing = request.clone();
    other_standing.standing = RelayedOfficialStanding::NotCurrent {
        agreed_topic_version: 1,
    };
    let mut other_channel = request.clone();
    other_channel.channel = ClientChannel::Call;
    for changed in [later_date, other_standing, other_channel] {
        assert_eq!(f.relay(C, changed).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.store.event_count(), count);
    // Official version 2 at the next topic version.
    f.advance().await;
    assert_eq!(f.reofficialize(question).await, 2);
    let count = f.store.event_count();
    assert_eq!(f.relay(C, request).await.unwrap(), receipt);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.read(C).await.result_relays.len(), 1);
}

#[tokio::test]
async fn a_member_removed_after_relaying_gets_no_replay() {
    let (f, _) = Fixture::officialized().await;
    let request = f.relay_request().await;
    f.relay(D, request.clone()).await.unwrap();
    f.remove(D).await;
    let count = f.store.event_count();
    assert_eq!(f.relay(D, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count);
    // The relay stays, by a former member.
    let read = f.read(C).await;
    assert_eq!(read.result_relays.len(), 1);
    assert_eq!(read.result_relays[0].relayer, FORMER);
}

#[tokio::test]
async fn a_relay_and_an_officialization_at_once_commit_one() {
    // The officialization lands first: the held relay conflicts on the
    // official stream, and its retry is stale.
    let (f, question) = Fixture::officialized().await;
    let f = Arc::new(f);
    f.advance().await;
    f.agree_again(question).await;
    let request = f.relay_request().await;
    let officialization = f.officialization().await;
    let (relayed, count) = relay_held_across(&f, C, request.clone(), || async {
        assert_eq!(f.officialize(officialization).await, Ok(2));
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only one committed");
    assert_eq!(f.relay(C, request).await, Err(WorkbenchError::Conflict));
    assert!(f.events_on(f.relay_stream()).is_empty());

    // The relay lands first: the held officialization conflicts on its
    // topic-wide guard; its retry then commits.
    let (g, question) = Fixture::officialized().await;
    let g = Arc::new(g);
    g.advance().await;
    g.agree_again(question).await;
    let officialization = g.officialization().await;
    let hold = g.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = g.clone();
    let pending_request = officialization.clone();
    let pending = tokio::spawn(async move { writer.officialize(pending_request).await });
    hold.wait_held().await;
    assert_eq!(g.relay_now(C).await.unwrap().result_relay, 1);
    let count = g.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(g.store.event_count(), count, "only one committed");
    assert_eq!(g.officialize(officialization).await, Ok(2));
    assert_eq!(
        g.currencies().await,
        [(
            1,
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2
            }
        )]
    );
}

#[tokio::test]
async fn a_relay_and_a_reconsideration_opening_at_once_commit_one() {
    // The opening lands first: the held relay conflicts.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    let request = f.relay_request().await;
    let (relayed, count) = relay_held_across(&f, D, request.clone(), || async {
        f.open_reconsideration().await;
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "only one committed");
    // Judged anew, the current preview is stale.
    assert_eq!(f.relay(D, request).await, Err(WorkbenchError::Conflict));

    // The relay lands first: the held opening conflicts on the relay stream
    // it declares; its retry then opens the reconsideration.
    let (g, _) = Fixture::officialized().await;
    let g = Arc::new(g);
    let opinion = g.marked_opinion().await;
    let hold = g.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = g.clone();
    let pending_request = opinion.clone();
    let pending = tokio::spawn(async move {
        record_client_opinion(&writer.ports(), &human(C), pending_request)
            .await
            .map(|receipt| receipt.statement)
    });
    hold.wait_held().await;
    assert_eq!(g.relay_now(D).await.unwrap().result_relay, 1);
    let count = g.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(g.store.event_count(), count, "only one committed");
    record_client_opinion(&g.ports(), &human(C), opinion)
        .await
        .unwrap();
    let currencies = g.currencies().await;
    assert!(matches!(
        currencies.as_slice(),
        [(1, ResultRelayCurrencyWire::ReconsideredSince { .. })]
    ));
}

#[tokio::test]
async fn a_confirmation_a_topic_write_a_removal_or_another_relay_after_the_snapshot_conflicts() {
    // A no-change confirmation writes the official stream.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    f.open_reconsideration().await;
    let request = f.relay_request().await;
    let (relayed, count) = relay_held_across(&f, C, request.clone(), || async {
        assert!(!f.confirm(OWNER).await);
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    // Still open, so the same preview is recorded when retried.
    assert_eq!(f.relay(C, request).await.unwrap().result_relay, 1);

    // A topic stream write.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    let request = f.relay_request().await;
    let (relayed, count) = relay_held_across(&f, C, request.clone(), || async {
        f.advance().await;
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    // The topic is no longer the agreed one: the current preview is stale.
    assert_eq!(f.relay(C, request).await, Err(WorkbenchError::Conflict));

    // The relayer's removal.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    let request = f.relay_request().await;
    let (relayed, count) = relay_held_across(&f, C, request.clone(), || async {
        f.remove(C).await;
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.relay(C, request).await, Err(WorkbenchError::NotFound));
    assert!(f.read(OWNER).await.result_relays.is_empty());

    // Another member's relay takes the number first.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    let request = f.relay_request().await;
    let (relayed, count) = relay_held_across(&f, C, request.clone(), || async {
        assert_eq!(f.relay_now(B).await.unwrap().result_relay, 1);
    })
    .await;
    assert_eq!(relayed, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.relay(C, request).await.unwrap().result_relay, 2);
}

#[tokio::test]
async fn a_claim_a_decision_statement_or_execution_progress_after_the_snapshot_both_commit() {
    // A claim record, held either way.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    let request = f.relay_request().await;
    let (relayed, _) = relay_held_across(&f, C, request, || async {
        f.record_claim().await.unwrap();
    })
    .await;
    assert_eq!(relayed.unwrap().result_relay, 1);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.record_claim().await });
    hold.wait_held().await;
    assert_eq!(f.relay_now(D).await.unwrap().result_relay, 2);
    hold.release();
    assert!(pending.await.unwrap().is_ok());

    // A decision statement on a new statement stream.
    let (f, question) = Fixture::officialized().await;
    let f = Arc::new(f);
    f.advance().await;
    f.align(B, question).await;
    let request = f.relay_request().await;
    assert!(matches!(
        request.standing,
        RelayedOfficialStanding::NotCurrent { .. }
    ));
    let (relayed, _) = relay_held_across(&f, C, request, || async {
        f.state_agree(B).await;
    })
    .await;
    assert_eq!(relayed.unwrap().result_relay, 1);

    // Execution progress.
    let (f, _) = Fixture::officialized().await;
    let f = Arc::new(f);
    f.register_irreversible().await;
    let progress = f.progress_request().await;
    let request = f.relay_request().await;
    let (relayed, _) = relay_held_across(&f, C, request, || async {
        record_execution_progress(&f.ports(), &human(B), progress)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(relayed.unwrap().result_relay, 1);
}

#[tokio::test]
async fn every_failed_commit_stage_leaves_no_relay_and_the_retry_commits_once() {
    // A result relay writes no body, so it has no content write stage.
    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let (f, _) = Fixture::officialized().await;
        let count = f.store.event_count();
        let version = f.version().await;
        let request = f.relay_request().await;
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.relay(C, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        assert!(f.read(B).await.result_relays.is_empty(), "{stage:?}");
        assert!(
            f.store
                .lookup_idempotent(
                    &key(C, f.topic, request.command_id),
                    result_digest(f.topic, 1, RelayedOfficialStanding::Current, 2, TODAY),
                )
                .await
                .unwrap()
                .is_none(),
            "{stage:?}: no receipt"
        );
        let committed = f.relay(C, request.clone()).await.unwrap();
        assert_eq!(committed.result_relay, 1, "{stage:?}");
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
        assert_eq!(
            f.relay(C, request).await.unwrap(),
            committed,
            "{stage:?}: the replay"
        );
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
    }
}

/// The S-11 preview of the current official version equals the 5.1
/// official read's current record and agreement state.
async fn assert_parity(f: &Fixture) -> Option<OfficialAgreementStateWire> {
    let (content, _) = f
        .official_service()
        .official_content(id(D), f.topic)
        .await
        .unwrap();
    let record = &content.records[0];
    let official = f.read(D).await.official.expect("the preview");
    assert_eq!(
        official,
        ClientRelayOfficialWire {
            official_version: record.official_version,
            wording_version: record.wording_version,
            topic_version: record.topic_version,
            wording: record.wording.clone(),
            conditions: record.conditions.clone(),
            uncertainty: record.uncertainty.clone(),
            agreement: agreement_wire(&content.agreement),
            officialized_at_micros: record.officialized_at_micros,
        }
    );
    official.agreement
}

#[tokio::test]
async fn the_s11_preview_matches_the_official_read_in_every_standing() {
    let (f, question) = Fixture::officialized().await;
    assert_eq!(assert_parity(&f).await, None);
    let opened_at = f.open_reconsideration().await;
    assert_eq!(
        assert_parity(&f).await,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: opened_at,
        })
    );
    f.clock.set_time(NOW_MS + 9_000);
    assert_eq!(f.reofficialize(question).await, 2);
    assert_eq!(assert_parity(&f).await, None);
    let agreed = f.version().await;
    f.advance().await;
    assert_eq!(
        assert_parity(&f).await,
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version: agreed,
        })
    );
    assert_eq!(
        f.read(D).await.official.unwrap().officialized_at_micros,
        f.official_header(2).1
    );
}

#[tokio::test]
async fn a_halted_execution_appears_nowhere_in_the_relay_or_its_reads() {
    let (f, _) = Fixture::officialized().await;
    f.register_irreversible().await;
    let opened_at = f.open_reconsideration().await;
    let (executions, _) = ExecutionService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    )
    .read_reflected(id(C), f.topic)
    .await
    .unwrap();
    assert_eq!(executions.executions[0].state, ExecutionStateWire::Halted);
    let request = f.relay_request().await;
    let recording = Recording::new(&f);
    record_result_review_relay(&recording.ports(), &human(D), request)
        .await
        .unwrap();
    let batch = recording.batch();
    let declared: Vec<Uuid> = batch
        .expected_versions
        .iter()
        .map(|expected| expected.stream_id)
        .collect();
    assert_eq!(declared, [f.topic, f.relay_stream(), f.official_stream()]);
    assert!(!declared.contains(&execution_stream_id(f.topic)));
    assert_eq!(
        result_relayed(&batch.events[0]).standing,
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: opened_at,
        }
    );
    for json in [
        serde_json::to_string(&f.read(D).await).unwrap(),
        serde_json::to_string(&f.official(D).await).unwrap(),
    ] {
        let lower = json.to_lowercase();
        for absent in [
            "execution",
            "halted",
            "pilot rollout",
            "roll out to two teams",
        ] {
            assert!(!lower.contains(absent), "{absent}: {json}");
        }
    }
}

#[tokio::test]
async fn every_member_reads_the_result_relays_newest_first_alike_without_identifiers() {
    let (f, _) = Fixture::officialized().await;
    f.relay_now(C).await.unwrap();
    f.clock.set_time(NOW_MS + 1_000);
    f.relay_now(D).await.unwrap();
    f.clock.set_time(NOW_MS + 2_000);
    f.relay_now(OWNER).await.unwrap();
    f.remove(D).await;
    let first = normalized(f.read(OWNER).await);
    assert_eq!(
        first
            .result_relays
            .iter()
            .map(|relay| (relay.result_relay, relay.relayer.as_str()))
            .collect::<Vec<_>>(),
        [(3, "owner"), (2, FORMER), (1, "yuna")]
    );
    assert_eq!(
        first
            .result_relays
            .iter()
            .map(|relay| relay.recorded_at_micros)
            .collect::<Vec<_>>(),
        [
            (NOW_MS + 2_000) * 1_000,
            (NOW_MS + 1_000) * 1_000,
            NOW_MS * 1_000
        ]
    );
    let official = normalized_official(f.official(OWNER).await);
    for viewer in [B, C] {
        assert_eq!(normalized(f.read(viewer).await), first, "{viewer}");
        assert_eq!(
            normalized_official(f.official(viewer).await),
            official,
            "{viewer}"
        );
    }
    let s11 = serde_json::to_string(&first).unwrap();
    let s02 = serde_json::to_string(&official).unwrap();
    for json in [&s11, &s02] {
        assert!(!has_uuid(json), "{json}");
    }
    assert!(!s11.contains(&id(C).to_string()));
    assert_eq!(
        official
            .latest_client_relay
            .map(|latest| latest.result_relay),
        Some(3)
    );
}

#[tokio::test]
async fn the_reads_take_one_snapshot_one_access_recheck_and_read_each_body_once() {
    let (f, _) = Fixture::officialized().await;
    let s02_before = {
        let reads = Arc::new(Recording::new(&f));
        let spy = Arc::new(ContentSpy {
            store: f.store.clone(),
            reads: Mutex::new(Vec::new()),
        });
        OfficialContentService::new(reads, f.store.clone(), spy.clone(), f.clock.clone())
            .read_reflected(id(D), f.topic)
            .await
            .unwrap();
        let mut seen = spy.reads.lock().clone();
        seen.sort();
        seen
    };
    // Two relays of the same official version and the current preview.
    f.relay_now(C).await.unwrap();
    f.relay_now(D).await.unwrap();
    let snapshot = f.snapshot().await;
    let mut expected = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::DecisionOfficialized(event) => {
                for reference in [
                    Some(&event.wording),
                    event.conditions.as_ref(),
                    event.uncertainty.as_ref(),
                ]
                .into_iter()
                .flatten()
                {
                    expected.insert((reference.content_id, reference.version));
                }
            }
            DomainEvent::DecisionProposed(event) => {
                // The current wording is a mark candidate.
                expected.insert((event.wording.content_id, event.wording.version));
            }
            _ => {}
        }
    }

    let reads = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let clock = Arc::new(ClockSpy {
        inner: f.clock.clone(),
        reads: AtomicUsize::new(0),
    });
    let service =
        ClientRelayService::new(reads.clone(), access.clone(), spy.clone(), clock.clone());
    let (read, position) = service.read_reflected(id(D), f.topic).await.unwrap();
    assert_eq!(read.result_relays.len(), 2);
    assert_eq!(reads.snapshots(), 1, "one workbench snapshot");
    assert_eq!(reads.calls(), 1, "nothing but the snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    assert_eq!(clock.reads.load(Ordering::SeqCst), 1, "one clock read");
    assert_eq!(position, snapshot.access.authorization_position);
    let seen = spy.reads.lock().clone();
    assert_eq!(seen.len(), expected.len(), "each body once");
    assert_eq!(seen.into_iter().collect::<BTreeSet<_>>(), expected);
    assert_eq!(normalized(read), normalized(f.read(D).await));

    // S-02: still one snapshot and one recheck, and the same bodies as
    // before any relay.
    let reads = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let clock = Arc::new(ClockSpy {
        inner: f.clock.clone(),
        reads: AtomicUsize::new(0),
    });
    let (official, _) =
        OfficialContentService::new(reads.clone(), access.clone(), spy.clone(), clock.clone())
            .read_reflected(id(D), f.topic)
            .await
            .unwrap();
    assert!(official.latest_client_relay.is_some());
    assert_eq!(reads.snapshots(), 1);
    assert_eq!(reads.calls(), 1);
    assert_eq!(access.calls.load(Ordering::SeqCst), 1);
    assert_eq!(clock.reads.load(Ordering::SeqCst), 1);
    let mut seen = spy.reads.lock().clone();
    seen.sort();
    assert_eq!(seen, s02_before, "no body read for the relay line");
}

#[tokio::test]
async fn without_result_relays_the_reads_keep_their_earlier_keys_and_bytes() {
    let f = Fixture::new().await;
    assert_eq!(
        keys_of(&f.read(C).await),
        sorted(&[
            "questions",
            "read_at_micros",
            "schema_version",
            "topic_version"
        ])
    );
    f.officialize_first().await;
    let official = normalized_official(f.official(C).await);
    assert_eq!(
        keys_of(&official),
        sorted(&[
            "current",
            "current_wording_version",
            "past",
            "read_at_micros",
            "schema_version",
            "topic_version",
        ])
    );
    let before = serde_json::to_string(&official).unwrap();
    // A question and its relay are not result relays: the official read's
    // bytes stay the same.
    pose_client_question(
        &f.ports(),
        &human(C),
        PoseClientQuestionRequest {
            topic_id: f.topic,
            command_id: f.command(),
            question: "Did the client see the pilot plan?".into(),
        },
    )
    .await
    .unwrap();
    record_client_question_relayed(
        &f.ports(),
        &human(C),
        RecordClientQuestionRelayedRequest {
            topic_id: f.topic,
            command_id: f.command(),
            question: 1,
            channel: ClientChannel::Email,
            relayed_on_micros: TODAY,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        serde_json::to_string(&normalized_official(f.official(C).await)).unwrap(),
        before
    );
    let read = f.read(C).await;
    assert_eq!(
        keys_of(&read),
        sorted(&[
            "context_targets",
            "official",
            "questions",
            "read_at_micros",
            "schema_version",
            "topic_version",
        ])
    );
    assert_eq!(
        keys_of(read.official.as_ref().unwrap()),
        sorted(&[
            "agreement",
            "conditions",
            "official_version",
            "officialized_at_micros",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ])
    );

    // After a result relay: the new keys, and nothing else changed.
    f.relay_now(D).await.unwrap();
    let read = f.read(C).await;
    assert!(keys_of(&read).contains(&"result_relays".to_string()));
    assert_eq!(
        keys_of(&read.result_relays[0]),
        sorted(&[
            "agreement",
            "channel",
            "conditions",
            "currency",
            "official_topic_version",
            "official_version",
            "recorded_at_micros",
            "relayed_on_micros",
            "relayer",
            "result_relay",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ])
    );
    let mut official = normalized_official(f.official(C).await);
    assert_eq!(
        keys_of(official.latest_client_relay.as_ref().unwrap()),
        sorted(&[
            "agreement",
            "currency",
            "official_version",
            "relayed_on_micros",
            "result_relay",
        ])
    );
    official.latest_client_relay = None;
    assert_eq!(serde_json::to_string(&official).unwrap(), before);
}

/// Commits `relayed` on the topic's relay stream as a raw event at
/// `version`.
async fn commit_raw_relay(f: &Fixture, relayed: ResultReviewRelayed, version: u64) {
    let event = DomainEvent::ClientRelay(ClientRelayEvent::ResultReviewRelayed(relayed));
    let command = f.command();
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: f.relay_stream(),
                version,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(C).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: f.relay_stream(),
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(C),
                    command_type: "RawResultRelay".into(),
                    scope_marker: f.topic.to_string(),
                    key: command,
                },
                request_digest: [7; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .expect("raw relay");
}

#[tokio::test]
async fn a_relay_naming_another_official_record_is_a_storage_fault() {
    // An event id that is not an official record.
    let (f, _) = Fixture::officialized().await;
    let version = f.version().await;
    let (official_event_id, _) = f.official_header(1);
    let genuine = ResultReviewRelayed {
        result_relay: 1,
        topic_id: f.topic,
        topic_version: version,
        official_event_id,
        official_version: 1,
        wording_version: 1,
        official_topic_version: version,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: TODAY,
        relayer: id(C),
    };
    let topic_event = f.events_on(f.topic)[0].header.event_id;
    commit_raw_relay(
        &f,
        ResultReviewRelayed {
            official_event_id: topic_event,
            ..genuine.clone()
        },
        0,
    )
    .await;
    assert_eq!(
        f.read_result(C).await.map(|read| read.topic_version),
        Err(WorkbenchError::Unavailable)
    );
    // The official record with other versions than the relay names.
    for forged in [
        ResultReviewRelayed {
            wording_version: 2,
            ..genuine.clone()
        },
        ResultReviewRelayed {
            official_topic_version: version - 1,
            ..genuine.clone()
        },
    ] {
        let (g, _) = Fixture::officialized().await;
        let forged = ResultReviewRelayed {
            topic_id: g.topic,
            official_event_id: g.official_header(1).0,
            ..forged
        };
        commit_raw_relay(&g, forged, 0).await;
        assert_eq!(
            g.read_result(C).await.map(|read| read.topic_version),
            Err(WorkbenchError::Unavailable)
        );
    }
    // The genuine relay reads.
    let (g, _) = Fixture::officialized().await;
    commit_raw_relay(
        &g,
        ResultReviewRelayed {
            topic_id: g.topic,
            official_event_id: g.official_header(1).0,
            ..genuine
        },
        0,
    )
    .await;
    assert_eq!(g.read(C).await.result_relays.len(), 1);
    assert_eq!(
        fold_client_relay(&g.snapshot().await)
            .unwrap()
            .result_relays
            .len(),
        1
    );
}

#[tokio::test]
async fn another_topics_relay_changes_nothing_here() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    first.officialize_first().await;
    second.officialize_first().await;
    let s11 = normalized(second.read(C).await);
    let s02 = normalized_official(second.official(C).await);
    assert_eq!(first.relay_now(C).await.unwrap().result_relay, 1);
    assert_eq!(normalized(second.read(C).await), s11);
    assert_eq!(normalized_official(second.official(C).await), s02);
    assert!(second.events_on(second.relay_stream()).is_empty());
    // Numbers count per topic.
    assert_eq!(second.relay_now(D).await.unwrap().result_relay, 1);
    assert_eq!(first.read(C).await.result_relays.len(), 1);
}
