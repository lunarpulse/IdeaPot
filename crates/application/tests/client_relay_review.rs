// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client review responses (epic 6 entry 8) against the in-memory ledger: any
//! current topic member, related or not, records the client's explicit
//! review response to one result relay: accepted, accepted with conditions,
//! not accepted or changes requested, in the client's words, optionally
//! citing a material every topic member can see. An unmarked response writes
//! one event on the relay stream, declares exactly the topic, relay (and
//! cited material) streams, never the official stream, and changes no topic,
//! agreement, official or reconsideration state. A later response replaces
//! the relay's current one as the client's later response or its recorder's
//! correction. A marked non-acceptance or change request advances the topic
//! and opens reconsideration in the same batch. Only a recorded response is
//! the client's review: relays, agreement, officialization and silence are
//! never acceptance.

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
    fold_client_relay, handle_agreement, handle_membership, handle_open_topic,
    handle_understanding, handle_workbench, official_stream_id, officialize_decision,
    record_client_opinion, record_client_review, record_result_review_relay,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ChangeCause, ChangeCauseKind, ChangeTarget, ClientChannel,
    ClientContextMark, ClientRelayEvent, ClientRelayService, ClientReviewOutcome,
    ClientReviewOutcomeKind, ClientReviewReceipt, ClientReviewRecorded, ClientReviewReplaces,
    ClientReviewReplacesRequest, ClockPort, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConfirmNoChangeRequest, ContentRef, ContentStorePort, DomainEvent, EventHeader,
    EventId, ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, ImpactReviewService,
    MaterialCitation, MembershipAction, MembershipRequest, OfficialAgreementState,
    OfficialContentService, OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal,
    ReconsiderationEvent, RecordClientOpinionRequest, RecordClientReviewRequest,
    RecordResultReviewRelayRequest, RecordedDomainEvent, RelayedOfficialStanding,
    TopicAccessSnapshot, TopicCommandPorts, TopicContextAdvanced, UnderstandingReads, Uuid,
    WorkbenchCommandPorts, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    ClientRelayWire, ClientReviewEvidenceWire, ClientReviewOutcomeWire, ClientReviewReplacedByWire,
    ClientReviewReplacementKindWire, ClientReviewReplacesWire, ImpactCauseKindWire,
    ImpactClaimRoleWire, ImpactReviewWire, LatestClientReviewWire, OfficialContentWire,
    ResultRelayCurrencyWire,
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
const NO_SUCH_RELAY: MessageCodeWire = MessageCodeWire::NoSuchResultRelay;
const NO_SUCH_REVIEW: MessageCodeWire = MessageCodeWire::NoSuchClientResponse;
const NOT_THE_RECORDER: MessageCodeWire = MessageCodeWire::NotResponseRecorder;
const BEFORE_RELAY: MessageCodeWire = MessageCodeWire::ClientReviewBeforeRelay;
const AFTER_TODAY: MessageCodeWire = MessageCodeWire::ClientSaidInFuture;
const MARKS_NOT_ALLOWED: MessageCodeWire = MessageCodeWire::ClientMarksNotAllowed;
const NO_SUCH_EVIDENCE: MessageCodeWire = MessageCodeWire::UnknownClientEvidence;
const DATE_FORMAT: MessageCodeWire = MessageCodeWire::DateFormat {
    field: RefusalFieldWire::ClientSaidOn,
};
const CONDITIONS_REQUIRED: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ClientConditions,
};
const CONDITIONS_ONLY: MessageCodeWire = MessageCodeWire::ConditionsOnlyWithAcceptance;
const FORMER: &str = "a former member";

const WORDING: &str = "Run the bounded pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const OPINION: &str = "The client wants a phased start.";
const QUOTE: &str = "We accept the pilot as written.";
const SPEAKER: &str = "Ms. Han, client PM";
const CLIENT_CONDITIONS: &str = "Only after the security audit.";
const REASON: &str = "I misheard the outcome.";
const EVIDENCE_TITLE: &str = "Client mail";
const PRIVATE_TITLE: &str = "Mina's private notes";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
/// 2023-11-14T00:00:00Z, the UTC midnight of `NOW_MS`'s day: the day every
/// officialization and relay here happens.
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

fn key(who: u128, topic: Uuid, command: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: id(who),
        command_type: "RecordClientReview".into(),
        scope_marker: topic.to_string(),
        key: command,
    }
}

fn reviewed(recorded: &RecordedDomainEvent) -> &ClientReviewRecorded {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(reviewed)) => reviewed,
        other => panic!("not a client review: {other:?}"),
    }
}

fn numbers(receipt: &ClientReviewReceipt) -> (u64, u64, u64) {
    (
        receipt.review,
        receipt.result_relay,
        receipt.official_version,
    )
}

fn citation(material_id: Uuid, version: u64) -> Option<MaterialCitation> {
    Some(MaterialCitation {
        material_id,
        version,
    })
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

/// What a `client-review-v1` digest covers, beside the topic.
struct DigestInput<'a> {
    topic: Uuid,
    result_relay: u64,
    outcome: u8,
    conditions: Option<&'a str>,
    channel: u8,
    date: i64,
    evidence: Option<(Uuid, u64)>,
    /// `(kind, review, reason)`: 1 a later response, 2 a correction.
    replaces: Option<(u8, u64, Option<&'a str>)>,
}

fn length_prefixed(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

/// The digest of a request with the fixed words, speaker and no marks.
fn review_digest(input: &DigestInput<'_>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-review-v1");
    hasher.update(input.topic.as_bytes());
    hasher.update(input.result_relay.to_be_bytes());
    hasher.update([input.outcome]);
    match input.conditions {
        Some(conditions) => {
            hasher.update([1u8]);
            length_prefixed(&mut hasher, conditions);
        }
        None => hasher.update([0u8]),
    }
    length_prefixed(&mut hasher, QUOTE);
    length_prefixed(&mut hasher, SPEAKER);
    hasher.update([input.channel]);
    hasher.update(input.date.to_be_bytes());
    match input.evidence {
        Some((material_id, version)) => {
            hasher.update([1u8]);
            hasher.update(material_id.as_bytes());
            hasher.update(version.to_be_bytes());
        }
        None => hasher.update([0u8]),
    }
    match input.replaces {
        None => hasher.update([0u8]),
        Some((kind, review, reason)) => {
            hasher.update([kind]);
            hasher.update(review.to_be_bytes());
            if let Some(reason) = reason {
                length_prefixed(&mut hasher, reason);
            }
        }
    }
    hasher.update(0u64.to_be_bytes());
    hasher.finalize().into()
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

/// The 5.8 invariant over the whole store: a committed batch that records a
/// cause for a topic with an official record carries that topic's opening
/// exactly when none is open, and no other batch ever opens one.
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

/// The owner opens the topic and admits B, C and D; the owner and B are
/// related, C and D are not. The owner registers a topic-members material
/// (the evidence) and B an only-me one.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<FakeId>,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    commands: AtomicU64,
    evidence: Uuid,
    private: Uuid,
}

impl Fixture {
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
            base: 0x6A80_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
            commands: AtomicU64::new(0),
            evidence: Uuid::nil(),
            private: Uuid::nil(),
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
        f.evidence = f.material(OWNER, "Topic members", EVIDENCE_TITLE).await;
        f.private = f.material(B, "Only me", PRIVATE_TITLE).await;
        f
    }

    /// Official version 1 and result relay 1 of it, by C today. Returns the
    /// fixture and the key question.
    async fn relayed() -> (Self, Uuid) {
        let f = Self::in_store(Arc::new(MemoryCommitPort::default()), 0).await;
        let question = f.officialize_first().await;
        assert_eq!(f.relay_now(C).await, 1);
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

    async fn material(&self, who: u128, audience: &str, title: &str) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "mail.md".into(),
                title: title.into(),
                body: "The client wrote back.".into(),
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
    }

    async fn revise_evidence(&self) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseMaterial {
                material_id: self.evidence,
                version: 1,
                filename: "mail.md".into(),
                body: "The client wrote back again.".into(),
                reason: "The client sent a second mail".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    }

    async fn withdraw_evidence(&self) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: self.evidence,
                reason: "The mail was retracted".into(),
            },
        )
        .await;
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

    /// `who` checks every current key question at the current topic version.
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

    async fn officialization(&self) -> OfficializeDecisionRequest {
        OfficializeDecisionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            topic_version: self.version().await,
            wording_version: 1,
        }
    }

    /// Both agree again at the current version and B officializes: the next
    /// official version.
    async fn reofficialize(&self, key_question: Uuid) -> u64 {
        for member in [OWNER, B] {
            self.align(member, key_question).await;
        }
        for member in [OWNER, B] {
            self.state_agree(member).await;
        }
        let request = self.officialization().await;
        officialize_decision(&self.ports(), &human(B), request)
            .await
            .expect("officialized")
            .official_version
    }

    /// Official version 1: the owner poses a key question, B proposes, the
    /// owner and B check their understanding and agree, B officializes.
    async fn officialize_first(&self) -> Uuid {
        let question = self.advance().await;
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: CONDITIONS.into(),
            uncertainty: UNCERTAINTY.into(),
            premises: Vec::new(),
        };
        self.agreement(B, action).await;
        assert_eq!(self.reofficialize(question).await, 1);
        question
    }

    /// C records an opinion that marks the decision as changed: the topic
    /// advances and, with none open, reconsideration opens. Returns the
    /// topic version it advanced to.
    async fn open_reconsideration(&self) -> u64 {
        record_client_opinion(
            &self.ports(),
            &human(C),
            RecordClientOpinionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                quote: OPINION.into(),
                speaker: SPEAKER.into(),
                channel: ClientChannel::Meeting,
                source_time_micros: YESTERDAY,
                changes: vec![ClientContextMark::Decision { version: 1 }],
            },
        )
        .await
        .expect("marked opinion")
        .context_topic_version
        .expect("the topic advanced")
    }

    /// A relay of the current official version as previewed, by `who` today.
    async fn relay_now(&self, who: u128) -> u64 {
        let official = self.read(C).await.official.expect("an official version");
        let standing = match official.agreement {
            None => RelayedOfficialStanding::Current,
            Some(ideapot_wire::OfficialAgreementStateWire::UnderReconsideration {
                reconsideration,
                since_topic_version,
            }) => RelayedOfficialStanding::UnderReconsideration {
                reconsideration,
                since_topic_version,
            },
            Some(ideapot_wire::OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version,
            }) => RelayedOfficialStanding::NotCurrent {
                agreed_topic_version,
            },
        };
        record_result_review_relay(
            &self.ports(),
            &human(who),
            RecordResultReviewRelayRequest {
                topic_id: self.topic,
                command_id: self.command(),
                official_version: official.official_version,
                standing,
                channel: ClientChannel::Email,
                relayed_on_micros: TODAY,
            },
        )
        .await
        .expect("result relay")
        .result_relay
    }

    /// A response to `result_relay` with the fixed words, today, by meeting.
    fn request(
        &self,
        result_relay: u64,
        outcome: ClientReviewOutcomeKind,
    ) -> RecordClientReviewRequest {
        RecordClientReviewRequest {
            topic_id: self.topic,
            command_id: self.command(),
            result_relay,
            outcome,
            conditions: None,
            quote: QUOTE.into(),
            speaker: SPEAKER.into(),
            channel: ClientChannel::Meeting,
            source_time_micros: TODAY,
            evidence: None,
            replaces: None,
            changes: Vec::new(),
        }
    }

    /// A response to `result_relay` replacing its current response `review`.
    fn later(
        &self,
        result_relay: u64,
        review: u64,
        outcome: ClientReviewOutcomeKind,
    ) -> RecordClientReviewRequest {
        RecordClientReviewRequest {
            replaces: Some(ClientReviewReplacesRequest::LaterResponse { review }),
            ..self.request(result_relay, outcome)
        }
    }

    async fn review(
        &self,
        who: u128,
        request: RecordClientReviewRequest,
    ) -> Result<ClientReviewReceipt, WorkbenchError> {
        record_client_review(&self.ports(), &human(who), request).await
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

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: self.ids.as_ref(),
            clock: self.clock.as_ref(),
        }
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

    async fn official(&self, viewer: u128) -> OfficialContentWire {
        self.official_service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(read, _)| read)
            .expect("official content read")
    }

    async fn impact(&self, viewer: u128) -> ImpactReviewWire {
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

    /// The S-11 client review status of the current official version.
    async fn latest(&self) -> Option<LatestClientReviewWire> {
        self.read(D).await.latest_client_review
    }

    /// `who` confirms that the open reconsideration needs no change; whether
    /// it closed.
    async fn confirm(&self, who: u128) -> bool {
        let reconsideration = match self.agreement_state().await {
            OfficialAgreementState::UnderReconsideration {
                reconsideration, ..
            } => reconsideration,
            other => panic!("no reconsideration is open: {other:?}"),
        };
        confirm_no_change_needed(
            &self.ports(),
            &human(who),
            ConfirmNoChangeRequest {
                topic_id: self.topic,
                command_id: self.command(),
                reconsideration,
                topic_version: self.version().await,
                reason: "Nothing the pilot relies on moved".into(),
            },
        )
        .await
        .expect("no change confirmed")
        .closed
    }

    /// The official agreement state, the S-08 status every response leaves.
    async fn agreement_state(&self) -> OfficialAgreementState {
        self.official_service()
            .official_content(id(D), self.topic)
            .await
            .unwrap()
            .0
            .agreement
    }
}

/// Starts `request` by `who` with its commit held, runs `other`, releases
/// it and returns the response's outcome.
async fn review_held_across<F, Fut>(
    f: &Arc<Fixture>,
    who: u128,
    request: RecordClientReviewRequest,
    other: F,
) -> Result<ClientReviewReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.review(who, request).await });
    hold.wait_held().await;
    other().await;
    hold.release();
    pending.await.unwrap()
}

#[tokio::test]
async fn an_unrelated_member_records_the_clients_acceptance_on_the_relay_stream_only() {
    let (f, _) = Fixture::relayed().await;
    let version = f.version().await;
    let topic_events = f.events_on(f.topic);
    let official_events = f.events_on(f.official_stream());
    let decision_events = f.events_on(ideapot_application::agreement::decision_stream_id(f.topic));
    let official_before = normalized_official(f.official(C).await);
    let state_before = f.agreement_state().await;
    let evidence_version = f.events_on(f.evidence).len() as u64;
    let request = RecordClientReviewRequest {
        evidence: citation(f.evidence, 1),
        ..f.request(1, ClientReviewOutcomeKind::Accepted)
    };
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    let receipt = record_client_review(&recording.ports(), &human(C), request.clone())
        .await
        .unwrap();
    assert_eq!(numbers(&receipt), (1, 1, 1));
    assert_eq!(receipt.context_topic_version, None);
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
            ExpectedStreamVersion {
                stream_id: f.evidence,
                version: evidence_version,
            },
        ],
        "exactly the topic, relay and cited material streams; never the official stream"
    );
    assert_eq!(
        batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        [QUOTE, SPEAKER]
    );
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.events.len(), 1, "one event");
    let header = &batch.events[0].header;
    let minted = recording.minted();
    assert_eq!(minted.len(), 4);
    let (Minted::Uuid(review_id), Minted::Uuid(quote), Minted::Uuid(speaker)) =
        (minted[0], minted[1], minted[2])
    else {
        panic!("the review id, then the words and the speaker: {minted:?}");
    };
    assert_eq!(minted[3], Minted::Event(header.event_id));
    assert_eq!(batch.content_writes[0].reference.content_id, quote);
    assert_eq!(batch.content_writes[1].reference.content_id, speaker);
    assert_eq!(
        reviewed(&batch.events[0]),
        &ClientReviewRecorded {
            review: 1,
            review_id,
            topic_id: f.topic,
            topic_version: version,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcome::Accepted,
            quote: batch.content_writes[0].reference.clone(),
            speaker: batch.content_writes[1].reference.clone(),
            channel: ClientChannel::Meeting,
            source_time_micros: TODAY,
            evidence: citation(f.evidence, 1),
            replaces: None,
            changes: None,
            recorder: id(C),
        }
    );
    assert_eq!(header.stream_id, f.relay_stream());
    assert_eq!(header.causation_id, request.command_id);
    assert_eq!(header.correlation_id, request.command_id);
    assert_eq!(header.actor, human(C).actor);
    assert_eq!(header.recorded_at, (NOW_MS + 5_000) * 1_000);
    assert_eq!(header.payload, canonicalize(&batch.events[0].event));
    assert_eq!(batch.idempotency.key, key(C, f.topic, request.command_id));
    assert_eq!(
        batch.idempotency.request_digest,
        review_digest(&DigestInput {
            topic: f.topic,
            result_relay: 1,
            outcome: 0,
            conditions: None,
            channel: 0,
            date: TODAY,
            evidence: Some((f.evidence, 1)),
            replaces: None,
        })
    );
    let stored: BTreeMap<String, u64> =
        serde_json::from_slice(&batch.idempotency.result_bytes).unwrap();
    assert_eq!(
        stored,
        [
            ("official_version".to_string(), 1),
            ("result_relay".to_string(), 1),
            ("review".to_string(), 1)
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
    assert_eq!(f.agreement_state().await, state_before);
    let mut official_after = normalized_official(f.official(C).await);
    let latest = official_after.latest_client_review.take();
    assert_eq!(official_after, official_before);

    // Every member reads the acceptance of official version 1, current.
    let expected = LatestClientReviewWire {
        review: 1,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::Accepted,
        source_time_micros: TODAY,
        currency: ResultRelayCurrencyWire::Current,
    };
    assert_eq!(latest, Some(expected));
    let first = normalized(f.read(OWNER).await);
    assert_eq!(first.latest_client_review, Some(expected));
    let review = &first.result_relays[0].reviews[0];
    assert_eq!(review.outcome, ClientReviewOutcomeWire::Accepted);
    assert_eq!(review.quote, QUOTE);
    assert_eq!(review.speaker, SPEAKER);
    assert_eq!(review.recorder, handle_of(C));
    assert_eq!(review.topic_version, version);
    assert_eq!(review.recorded_at_micros, (NOW_MS + 5_000) * 1_000);
    assert_eq!(
        review.evidence,
        Some(ClientReviewEvidenceWire {
            title: EVIDENCE_TITLE.into(),
            version: 1,
            current_version: 1,
            available: true,
        })
    );
    assert_eq!(
        (
            &review.conditions,
            &review.replaces,
            &review.replaced_by,
            &review.context_change
        ),
        (&None, &None, &None, &None)
    );
    for viewer in [B, C, D] {
        assert_eq!(normalized(f.read(viewer).await), first, "{viewer}");
        assert_eq!(
            f.official(viewer).await.latest_client_review,
            Some(expected)
        );
    }
    // No identifier but the evidence candidate's material id and the mark
    // candidates' ids; no response, member, account, event or content id.
    let mut json = serde_json::to_string(&first).unwrap();
    for candidate in &first.review_evidence_candidates {
        json = json.replace(&candidate.material_id.to_string(), "");
    }
    for claim in &first.context_targets.claims {
        json = json.replace(&claim.claim_id.to_string(), "");
    }
    for invariant in &first.context_targets.invariants {
        json = json.replace(&invariant.invariant_id.to_string(), "");
    }
    assert!(!has_uuid(&json), "{json}");
    assert!(!json.contains(PRIVATE_TITLE), "{json}");
}

#[tokio::test]
async fn a_review_citing_text_asked_to_be_deleted_shows_no_evidence_or_title() {
    let (f, _) = Fixture::relayed().await;
    let request = RecordClientReviewRequest {
        evidence: citation(f.evidence, 1),
        ..f.request(1, ClientReviewOutcomeKind::Accepted)
    };
    f.clock.set_time(NOW_MS + 5_000);
    let recording = Recording::new(&f);
    record_client_review(&recording.ports(), &human(C), request)
        .await
        .unwrap();
    let before = f.read(OWNER).await;
    assert!(before.result_relays[0].reviews[0].evidence.is_some());

    let event =
        DomainEvent::MaterialDeletionRequested(ideapot_domain::source::MaterialDeletionRequested {
            schema_version: 1,
            topic_id: f.topic,
            material_id: f.evidence,
            material_version: 1,
            requested_by: id(OWNER),
        });
    let command = f.command();
    let version = f.events_on(f.evidence).len() as u64;
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: f.evidence,
                version,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: f.evidence,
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
                    command_type: "RawDeletion".into(),
                    scope_marker: f.topic.to_string(),
                    key: command,
                },
                request_digest: [8; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .unwrap();

    let after = f.read(OWNER).await;
    assert_eq!(after.result_relays[0].reviews[0].evidence, None);
    assert!(
        !serde_json::to_string(&after)
            .unwrap()
            .contains(EVIDENCE_TITLE),
        "the cited text's title is resolved for nobody"
    );
}

#[tokio::test]
async fn an_acceptance_with_conditions_keeps_them_and_every_outcome_reads_its_own_value() {
    let (f, _) = Fixture::relayed().await;
    let version = f.version().await;
    let receipt = f
        .review(
            B,
            RecordClientReviewRequest {
                conditions: Some(format!("  {CLIENT_CONDITIONS}\n")),
                ..f.request(1, ClientReviewOutcomeKind::ConditionallyAccepted)
            },
        )
        .await
        .unwrap();
    assert_eq!(numbers(&receipt), (1, 1, 1));
    let events = f.events_on(f.relay_stream());
    let recorded = reviewed(events.last().unwrap());
    let ClientReviewOutcome::ConditionallyAccepted { conditions } = &recorded.outcome else {
        panic!("conditions recorded: {recorded:?}");
    };
    assert_eq!(
        f.store.get(conditions).await.unwrap().as_deref(),
        Some(CLIENT_CONDITIONS)
    );
    let read = f.read(D).await;
    assert_eq!(
        read.result_relays[0].reviews[0].conditions.as_deref(),
        Some(CLIENT_CONDITIONS)
    );
    for (number, outcome, wire) in [
        (
            2,
            ClientReviewOutcomeKind::NotAccepted,
            ClientReviewOutcomeWire::NotAccepted,
        ),
        (
            3,
            ClientReviewOutcomeKind::ChangeRequested,
            ClientReviewOutcomeWire::ChangeRequested,
        ),
        (
            4,
            ClientReviewOutcomeKind::Accepted,
            ClientReviewOutcomeWire::Accepted,
        ),
    ] {
        let receipt = f.review(D, f.later(1, number - 1, outcome)).await.unwrap();
        assert_eq!(receipt.review, number);
        assert_eq!(f.latest().await.map(|latest| latest.outcome), Some(wire));
    }
    // No outcome, accepted or not, moves the topic version.
    assert_eq!(f.version().await, version);
}

#[tokio::test]
async fn invalid_input_is_refused_before_any_port_call() {
    let (f, _) = Fixture::relayed().await;
    // A request that committed: its command id has a stored receipt.
    let committed = f.request(1, ClientReviewOutcomeKind::Accepted);
    f.review(C, committed.clone()).await.unwrap();
    let base = f.later(1, 1, ClientReviewOutcomeKind::NotAccepted);
    let correction = |reason: &str| RecordClientReviewRequest {
        replaces: Some(ClientReviewReplacesRequest::Correction {
            review: 1,
            reason: reason.into(),
        }),
        ..base.clone()
    };
    let cases = [
        (
            RecordClientReviewRequest {
                quote: "Accepted\u{7}".into(),
                ..base.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ClientQuote,
            },
        ),
        (
            RecordClientReviewRequest {
                speaker: "Ms. Han\nPM".into(),
                ..base.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ClientSpeaker,
            },
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::ConditionallyAccepted,
                conditions: Some("After\u{0}".into()),
                ..base.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ClientConditions,
            },
        ),
        (
            correction("Misheard\u{7}"),
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ClientReviewReason,
            },
        ),
        (
            correction("  "),
            MessageCodeWire::Required {
                field: RefusalFieldWire::ClientReviewReason,
            },
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::ConditionallyAccepted,
                ..base.clone()
            },
            CONDITIONS_REQUIRED,
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::ConditionallyAccepted,
                conditions: Some(" ".into()),
                ..base.clone()
            },
            CONDITIONS_REQUIRED,
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::Accepted,
                conditions: Some("x".into()),
                ..base.clone()
            },
            CONDITIONS_ONLY,
        ),
        (
            RecordClientReviewRequest {
                source_time_micros: TODAY + 1,
                ..base.clone()
            },
            DATE_FORMAT,
        ),
        (
            RecordClientReviewRequest {
                result_relay: 0,
                ..base.clone()
            },
            NO_SUCH_RELAY,
        ),
        (
            f.later(1, 0, ClientReviewOutcomeKind::NotAccepted),
            NO_SUCH_REVIEW,
        ),
        (
            RecordClientReviewRequest {
                evidence: citation(f.evidence, 0),
                ..base.clone()
            },
            NO_SUCH_EVIDENCE,
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::Accepted,
                changes: vec![ClientContextMark::Decision { version: 1 }],
                ..base.clone()
            },
            MARKS_NOT_ALLOWED,
        ),
        (
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::ConditionallyAccepted,
                conditions: Some("x".into()),
                changes: vec![ClientContextMark::Decision { version: 1 }],
                ..base.clone()
            },
            MARKS_NOT_ALLOWED,
        ),
        (
            RecordClientReviewRequest {
                changes: vec![ClientContextMark::Decision { version: 1 }; 9],
                ..base.clone()
            },
            MessageCodeWire::TooManyClientChanges,
        ),
        (
            RecordClientReviewRequest {
                changes: vec![ClientContextMark::Decision { version: 1 }; 2],
                ..base.clone()
            },
            MessageCodeWire::DuplicateClientChange,
        ),
    ];
    for (request, reason) in cases {
        for command_id in [request.command_id, committed.command_id] {
            let recording = Recording::new(&f);
            let attempt = RecordClientReviewRequest {
                command_id,
                ..request.clone()
            };
            assert_eq!(
                record_client_review(&recording.ports(), &human(C), attempt).await,
                Err(invalid(reason)),
                "{reason:?}"
            );
            assert_eq!(recording.calls(), 0, "{reason:?}: no port call");
            assert_eq!(recording.clock_reads(), 0, "{reason:?}: no clock read");
            assert!(recording.minted().is_empty(), "{reason:?}: no id");
        }
    }
    // A non-person is refused before anything else.
    let recording = Recording::new(&f);
    assert_eq!(
        record_client_review(
            &recording.ports(),
            &principal(id(C).to_string(), ActorKind::Agent),
            f.request(1, ClientReviewOutcomeKind::Accepted),
        )
        .await,
        Err(invalid(NOT_HUMAN))
    );
    assert_eq!(recording.calls(), 0);
}

#[tokio::test]
async fn an_outsider_and_a_missing_topic_read_alike_and_write_nothing() {
    let (f, _) = Fixture::relayed().await;
    let count = f.store.event_count();
    let request = f.request(1, ClientReviewOutcomeKind::Accepted);
    let outsider = f.review(OUTSIDER, request.clone()).await;
    let missing = f
        .review(
            C,
            RecordClientReviewRequest {
                topic_id: id(0xDEAD),
                ..request
            },
        )
        .await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    assert_eq!(missing, outsider);
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.read_result(OUTSIDER).await, Err(WorkbenchError::NotFound));
}

#[tokio::test]
async fn evidence_every_member_cannot_see_is_refused_alike_and_a_stale_version_conflicts() {
    let (f, _) = Fixture::relayed().await;
    // Another topic's topic-members material.
    let other = Fixture::in_store(f.store.clone(), 1).await;
    let count = f.store.event_count();
    let attempts = [
        // B's only-me material, cited by C and by B itself.
        (C, citation(f.private, 1)),
        (B, citation(f.private, 1)),
        (C, citation(other.evidence, 1)),
        (C, citation(id(0x5EED), 1)),
    ];
    let mut refusals = Vec::new();
    for (who, evidence) in attempts {
        refusals.push(
            f.review(
                who,
                RecordClientReviewRequest {
                    evidence,
                    ..f.request(1, ClientReviewOutcomeKind::Accepted)
                },
            )
            .await,
        );
    }
    for refusal in &refusals {
        assert_eq!(refusal, &Err(invalid(NO_SUCH_EVIDENCE)));
    }
    // A withdrawn material is refused alike.
    let (g, _) = Fixture::relayed().await;
    g.withdraw_evidence().await;
    assert_eq!(
        g.review(
            C,
            RecordClientReviewRequest {
                evidence: citation(g.evidence, 1),
                ..g.request(1, ClientReviewOutcomeKind::Accepted)
            },
        )
        .await,
        Err(invalid(NO_SUCH_EVIDENCE))
    );
    assert!(g.read(C).await.review_evidence_candidates.is_empty());
    // A version that is not the current one conflicts.
    let (h, _) = Fixture::relayed().await;
    h.revise_evidence().await;
    assert_eq!(
        h.review(
            C,
            RecordClientReviewRequest {
                evidence: citation(h.evidence, 1),
                ..h.request(1, ClientReviewOutcomeKind::Accepted)
            },
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    // The only-me title never reaches any member's read.
    for viewer in MEMBERS {
        let json = serde_json::to_string(&f.read(viewer).await).unwrap();
        assert!(!json.contains(PRIVATE_TITLE), "{viewer}: {json}");
    }
}

#[tokio::test]
async fn a_relay_keeps_every_response_and_one_current_through_later_responses_and_corrections() {
    let (f, _) = Fixture::relayed().await;
    assert_eq!(f.relay_now(D).await, 2);
    f.review(C, f.request(1, ClientReviewOutcomeKind::Accepted))
        .await
        .unwrap();
    let count = f.store.event_count();
    // Without naming the current response, naming a stale one, an unknown
    // one or another relay's: refused, nothing written.
    for (request, error) in [
        (
            f.request(1, ClientReviewOutcomeKind::NotAccepted),
            WorkbenchError::Conflict,
        ),
        (
            f.later(1, 9, ClientReviewOutcomeKind::NotAccepted),
            invalid(NO_SUCH_REVIEW),
        ),
        (
            f.later(2, 1, ClientReviewOutcomeKind::NotAccepted),
            invalid(NO_SUCH_REVIEW),
        ),
        (
            f.request(9, ClientReviewOutcomeKind::NotAccepted),
            invalid(NO_SUCH_RELAY),
        ),
    ] {
        assert_eq!(f.review(B, request).await, Err(error));
    }
    // Someone else's correction is refused; the client's later response is
    // anyone's to record.
    let correction = |reason: &str| RecordClientReviewRequest {
        replaces: Some(ClientReviewReplacesRequest::Correction {
            review: 1,
            reason: reason.into(),
        }),
        ..f.request(1, ClientReviewOutcomeKind::NotAccepted)
    };
    assert_eq!(
        f.review(B, correction(REASON)).await,
        Err(invalid(NOT_THE_RECORDER))
    );
    assert_eq!(f.store.event_count(), count);
    let corrected = f.review(C, correction(REASON)).await.unwrap();
    assert_eq!(numbers(&corrected), (2, 1, 1));
    // The stale screen still naming response 1 now conflicts.
    assert_eq!(
        f.review(B, f.later(1, 1, ClientReviewOutcomeKind::Accepted))
            .await,
        Err(WorkbenchError::Conflict)
    );
    let later = f
        .review(B, f.later(1, 2, ClientReviewOutcomeKind::Accepted))
        .await
        .unwrap();
    assert_eq!(numbers(&later), (3, 1, 1));
    // Relay 2 has no response yet: its first response names none.
    assert_eq!(
        numbers(
            &f.review(D, f.request(2, ClientReviewOutcomeKind::NotAccepted))
                .await
                .unwrap()
        ),
        (4, 2, 1)
    );
    let reviews: Vec<_> = f
        .read(OWNER)
        .await
        .result_relays
        .into_iter()
        .find(|relay| relay.result_relay == 1)
        .unwrap()
        .reviews;
    assert_eq!(
        reviews
            .iter()
            .map(|review| (
                review.review,
                review.replaces.clone(),
                review.replaced_by,
                review.recorder.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                1,
                None,
                Some(ClientReviewReplacedByWire {
                    review: 2,
                    kind: ClientReviewReplacementKindWire::Correction,
                }),
                handle_of(C)
            ),
            (
                2,
                Some(ClientReviewReplacesWire {
                    review: 1,
                    kind: ClientReviewReplacementKindWire::Correction,
                    reason: Some(REASON.into()),
                }),
                Some(ClientReviewReplacedByWire {
                    review: 3,
                    kind: ClientReviewReplacementKindWire::LaterResponse,
                }),
                handle_of(C)
            ),
            (
                3,
                Some(ClientReviewReplacesWire {
                    review: 2,
                    kind: ClientReviewReplacementKindWire::LaterResponse,
                    reason: None,
                }),
                None,
                handle_of(B)
            ),
        ]
    );
    // The correction's reason is a body of its own.
    let events = f.events_on(f.relay_stream());
    let correction_event = events
        .iter()
        .map(reviewed_or_none)
        .find_map(|review| review.filter(|review| review.review == 2))
        .unwrap();
    let Some(ClientReviewReplaces::Correction { reason, .. }) = &correction_event.replaces else {
        panic!("a correction");
    };
    assert_eq!(f.store.get(reason).await.unwrap().as_deref(), Some(REASON));
    // A removed recorder reads as a former member; no one else may correct.
    f.remove(C).await;
    let read = f.read(OWNER).await;
    let relay = read
        .result_relays
        .iter()
        .find(|relay| relay.result_relay == 1)
        .unwrap();
    assert_eq!(relay.reviews[0].recorder, FORMER);
}

fn reviewed_or_none(recorded: &RecordedDomainEvent) -> Option<&ClientReviewRecorded> {
    match &recorded.event {
        DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(reviewed)) => {
            Some(reviewed)
        }
        _ => None,
    }
}

#[tokio::test]
async fn the_response_date_lies_between_the_relay_day_and_tomorrow() {
    let (f, _) = Fixture::relayed().await;
    for (date, error) in [
        (YESTERDAY, invalid(BEFORE_RELAY)),
        (TODAY + 2 * DAY_MICROS, invalid(AFTER_TODAY)),
    ] {
        assert_eq!(
            f.review(
                C,
                RecordClientReviewRequest {
                    source_time_micros: date,
                    ..f.request(1, ClientReviewOutcomeKind::Accepted)
                }
            )
            .await,
            Err(error)
        );
    }
    assert!(f
        .review(
            C,
            RecordClientReviewRequest {
                source_time_micros: TODAY + DAY_MICROS,
                ..f.request(1, ClientReviewOutcomeKind::Accepted)
            }
        )
        .await
        .is_ok());
}

#[tokio::test]
async fn an_unmarked_non_acceptance_changes_nothing_and_an_acceptance_closes_nothing() {
    let (f, _) = Fixture::relayed().await;
    let version = f.version().await;
    let official = f.events_on(f.official_stream());
    f.review(D, f.request(1, ClientReviewOutcomeKind::NotAccepted))
        .await
        .unwrap();
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.official_stream()), official);
    assert_eq!(f.agreement_state().await, OfficialAgreementState::Current);
    assert!(f.official(D).await.reconsiderations.is_empty());
    // An open reconsideration stays open after an acceptance.
    let opened_at = f.open_reconsideration().await;
    let open = OfficialAgreementState::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: opened_at,
    };
    assert_eq!(f.agreement_state().await, open);
    f.review(B, f.later(1, 1, ClientReviewOutcomeKind::Accepted))
        .await
        .unwrap();
    assert_eq!(f.agreement_state().await, open);
    assert_eq!(f.version().await, opened_at);
    assert_eq!(
        f.latest().await,
        Some(LatestClientReviewWire {
            review: 2,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcomeWire::Accepted,
            source_time_micros: TODAY,
            currency: ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: opened_at,
            },
        })
    );
}

#[tokio::test]
async fn a_marked_change_request_advances_the_context_and_opens_reconsideration_in_one_batch() {
    let (f, _) = Fixture::relayed().await;
    f.review(D, f.request(1, ClientReviewOutcomeKind::NotAccepted))
        .await
        .unwrap();
    let version = f.version().await;
    let official = f.events_on(f.official_stream());
    let request = RecordClientReviewRequest {
        changes: vec![ClientContextMark::Decision { version: 1 }],
        ..f.later(1, 1, ClientReviewOutcomeKind::ChangeRequested)
    };
    let recording = Recording::new(&f);
    let receipt = record_client_review(&recording.ports(), &human(C), request.clone())
        .await
        .unwrap();
    assert_eq!(numbers(&receipt), (2, 1, 1));
    assert_eq!(receipt.context_topic_version, Some(version + 1));
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect::<Vec<_>>(),
        [
            (f.topic, version),
            (f.relay_stream(), 2),
            (
                ideapot_application::agreement::decision_stream_id(f.topic),
                1
            ),
            (f.official_stream(), official.len() as u64),
            (execution_stream_id(f.topic), 0),
        ]
    );
    let review_event = batch.events[0].header.event_id;
    assert_eq!(
        batch
            .events
            .iter()
            .map(|event| (event.header.stream_id, event.header.causation_id))
            .collect::<Vec<_>>(),
        [
            (f.relay_stream(), request.command_id),
            (f.topic, review_event),
            (f.official_stream(), review_event),
        ]
    );
    let recorded = reviewed(&batch.events[0]).clone();
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview {
            id: recorded.review_id,
        },
        event_id: review_event,
    };
    assert_eq!(
        batch.events[1].event,
        DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
            schema_version: 1,
            topic_id: f.topic,
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: id(C),
        })
    );
    match &batch.events[2].event {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            assert_eq!(opened.causes, [cause]);
            assert_eq!(opened.topic_version, version + 1);
        }
        other => panic!("an opening: {other:?}"),
    }
    assert_causes_open_reconsideration(&f.store);

    // S-11, S-08 and S-09 tell the same story with one sentence and no
    // words of the client.
    let sentence = format!(
        "Client review response 2 recorded by {} changed the existing context at Topic v{}.",
        handle_of(C),
        version + 1
    );
    for viewer in MEMBERS {
        let read = f.read(viewer).await;
        let change = read.result_relays[0].reviews[1]
            .context_change
            .clone()
            .expect("marked");
        assert_eq!(change.topic_version, version + 1);
        assert_eq!(change.targets.len(), 1);
        let official = f.official(viewer).await;
        let causes = &official.reconsiderations[0].causes;
        assert_eq!(causes.len(), 1);
        assert_eq!(causes[0].text, sentence);
        assert!(!causes[0].text.contains(QUOTE));
        let impact = f.impact(viewer).await;
        let row = impact
            .changes
            .iter()
            .find(|row| row.topic_version == version + 1)
            .expect("the S-09 row");
        assert_eq!(row.kinds, [ImpactCauseKindWire::ClientReviewRecorded]);
        assert_eq!(
            row.causes,
            ["Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context."]
        );
        assert_eq!((&row.reason, &row.changed_by), (&None, &None));
        let block = row.client_review.as_ref().expect("the response block");
        assert_eq!(
            (block.review, block.result_relay, block.official_version),
            (2, 1, 1)
        );
        assert_eq!(block.outcome, ClientReviewOutcomeWire::ChangeRequested);
        assert_eq!(block.quote, QUOTE);
        assert_eq!(block.recorder, handle_of(C));
        assert_eq!(block.targets.len(), 1);
        assert!(row.client_statement.is_none());
    }
    // A correction of the marked response neither advances again nor
    // closes the reconsideration.
    let after = f.version().await;
    f.review(
        C,
        RecordClientReviewRequest {
            replaces: Some(ClientReviewReplacesRequest::Correction {
                review: 2,
                reason: REASON.into(),
            }),
            ..f.request(1, ClientReviewOutcomeKind::ChangeRequested)
        },
    )
    .await
    .unwrap();
    assert_eq!(f.version().await, after);
    assert!(matches!(
        f.agreement_state().await,
        OfficialAgreementState::UnderReconsideration { .. }
    ));
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_marked_claim_takes_the_changed_by_client_review_role_on_s09() {
    let (f, _) = Fixture::relayed().await;
    let claim = f
        .workbench(
            B,
            WorkbenchActionWire::RecordClaim {
                body: "Two teams can start next week".into(),
                form: "Claim".into(),
                state: "Uncertainty".into(),
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await;
    let receipt = f
        .review(
            D,
            RecordClientReviewRequest {
                changes: vec![ClientContextMark::Claim {
                    id: claim,
                    version: 1,
                }],
                ..f.request(1, ClientReviewOutcomeKind::NotAccepted)
            },
        )
        .await
        .unwrap();
    let t = receipt.context_topic_version.expect("advanced");
    let impact = f.impact(C).await;
    let row = impact
        .changes
        .iter()
        .find(|row| row.topic_version == t)
        .unwrap();
    assert_eq!(
        row.causes,
        ["Client review response 1 (the client did not accept official version 1, relay 1) changes the existing context."]
    );
    assert_eq!(
        row.claims
            .iter()
            .map(|entry| (entry.claim_id, entry.role))
            .collect::<Vec<_>>(),
        [(claim, ImpactClaimRoleWire::ChangedByClientReview)]
    );
}

#[tokio::test]
async fn forged_review_carriers_read_as_the_generic_reason() {
    let (f, _) = Fixture::relayed().await;
    let receipt = f
        .review(
            C,
            RecordClientReviewRequest {
                changes: vec![ClientContextMark::Decision { version: 1 }],
                ..f.request(1, ClientReviewOutcomeKind::ChangeRequested)
            },
        )
        .await
        .unwrap();
    let genuine_at = receipt.context_topic_version.unwrap();
    let relay_events = f.events_on(f.relay_stream());
    let genuine = relay_events.last().unwrap();
    let review_id = reviewed(genuine).review_id;
    let unmarked = f
        .review(D, f.later(1, 1, ClientReviewOutcomeKind::NotAccepted))
        .await
        .unwrap();
    assert_eq!(unmarked.context_topic_version, None);
    let unmarked_event = f.events_on(f.relay_stream()).last().unwrap().clone();
    let topic_event = f.events_on(f.topic)[0].header.event_id;
    let relay_event = relay_events[0].header.event_id;
    // Each forged carrier names its own source event, so no row joins the
    // genuine one.
    let forged = [
        // Another stream's event; an event that does not exist; the relay
        // stream's result relay, not a response; an unmarked response.
        (ChangeTarget::ClientReview { id: review_id }, topic_event),
        (ChangeTarget::ClientReview { id: review_id }, id(0xF0)),
        (ChangeTarget::ClientReview { id: review_id }, relay_event),
        (
            ChangeTarget::ClientReview {
                id: reviewed(&unmarked_event).review_id,
            },
            unmarked_event.header.event_id,
        ),
    ];
    for (target, event_id) in forged {
        commit_raw_advance(
            &f,
            ChangeCause {
                kind: ChangeCauseKind::ClientReviewRecorded,
                target,
                event_id,
            },
        )
        .await;
    }
    let impact = f.impact(C).await;
    for row in &impact.changes {
        if row.topic_version == genuine_at {
            assert_eq!(row.kinds, [ImpactCauseKindWire::ClientReviewRecorded]);
        } else if row.topic_version > genuine_at {
            assert_eq!(row.kinds, [ImpactCauseKindWire::Unverified], "{row:?}");
            assert!(row.client_review.is_none());
        }
    }
    assert_eq!(
        impact
            .changes
            .iter()
            .filter(|row| row.topic_version > genuine_at)
            .count(),
        4
    );
    // A removed member reads nothing at all.
    f.remove(D).await;
    assert!(f.read_result(D).await.is_err());
}

/// Commits a raw caused context advance on the topic stream.
async fn commit_raw_advance(f: &Fixture, cause: ChangeCause) {
    let event = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: f.topic,
        material_id: None,
        material_version: None,
        cause: Some(cause),
        advanced_by: id(OWNER),
    });
    let command = f.command();
    let version = f.version().await;
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: f.topic,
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
                    command_type: "RawAdvance".into(),
                    scope_marker: f.topic.to_string(),
                    key: command,
                },
                request_digest: [7; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .expect("raw advance");
}

#[tokio::test]
async fn a_reofficialization_shows_the_past_acceptance_and_a_past_relay_still_takes_responses() {
    let (f, question) = Fixture::relayed().await;
    let accepted = f.request(1, ClientReviewOutcomeKind::Accepted);
    let first = f.review(C, accepted.clone()).await.unwrap();
    f.open_reconsideration().await;
    assert_eq!(f.reofficialize(question).await, 2);
    // The acceptance stays bound to official version 1.
    let latest = f.latest().await.expect("a past response");
    assert_eq!(
        (latest.review, latest.official_version, latest.currency),
        (
            1,
            1,
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2
            }
        )
    );
    assert_eq!(f.official(B).await.latest_client_review, Some(latest));
    // The committed request still replays its receipt.
    let count = f.store.event_count();
    assert_eq!(f.review(C, accepted).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count);
    // The past relay still takes a response, bound to version 1.
    let later = f
        .review(D, f.later(1, 1, ClientReviewOutcomeKind::ChangeRequested))
        .await
        .unwrap();
    assert_eq!(numbers(&later), (2, 1, 1));
    assert_eq!(
        f.latest().await.map(|latest| latest.official_version),
        Some(1)
    );
    // A relay and a response of version 2 take over.
    assert_eq!(f.relay_now(B).await, 2);
    let current = f
        .review(B, f.request(2, ClientReviewOutcomeKind::Accepted))
        .await
        .unwrap();
    assert_eq!(numbers(&current), (3, 2, 2));
    assert_eq!(
        f.latest().await,
        Some(LatestClientReviewWire {
            review: 3,
            result_relay: 2,
            official_version: 2,
            outcome: ClientReviewOutcomeWire::Accepted,
            source_time_micros: TODAY,
            currency: ResultRelayCurrencyWire::Current,
        })
    );
}

#[tokio::test]
async fn a_retry_replays_once_a_mismatch_conflicts_and_a_removed_member_gets_no_replay() {
    let (f, _) = Fixture::relayed().await;
    let request = f.request(1, ClientReviewOutcomeKind::Accepted);
    let receipt = f.review(C, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.review(C, request.clone()).await.unwrap(), receipt);
    assert_eq!(
        f.review(
            C,
            RecordClientReviewRequest {
                outcome: ClientReviewOutcomeKind::NotAccepted,
                ..request.clone()
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        f.review(
            C,
            RecordClientReviewRequest {
                source_time_micros: TODAY + DAY_MICROS,
                ..request.clone()
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), count);
    f.remove(C).await;
    let count = f.store.event_count();
    assert_eq!(f.review(C, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn unrelated_writes_commit_alongside_and_shared_inputs_conflict() {
    // An unmarked response and a no-change confirmation or an
    // officialization both commit: the response never declares the official
    // stream.
    let (f, question) = Fixture::relayed().await;
    let f = Arc::new(f);
    f.open_reconsideration().await;
    let request = f.request(1, ClientReviewOutcomeKind::NotAccepted);
    let outcome = review_held_across(&f, C, request, || async {
        assert!(!f.confirm(OWNER).await);
    })
    .await;
    assert_eq!(outcome.map(|receipt| receipt.review), Ok(1));
    let request = f.later(1, 1, ClientReviewOutcomeKind::Accepted);
    let outcome = review_held_across(&f, D, request, || async {
        assert_eq!(f.reofficialize(question).await, 2);
    })
    .await;
    assert_eq!(outcome.map(|receipt| receipt.review), Ok(2));

    // Opening reconsideration advances the declared topic stream, unlike a
    // no-change confirmation. An unmarked response must reject that stale
    // snapshot rather than bypass its membership/context expected version.
    let (r, _) = Fixture::relayed().await;
    let r = Arc::new(r);
    let request = r.request(1, ClientReviewOutcomeKind::Accepted);
    let other = r.clone();
    let outcome = review_held_across(&r, C, request, || async move {
        other.open_reconsideration().await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));

    // Another response to the same topic: one commits.
    let (g, _) = Fixture::relayed().await;
    let g = Arc::new(g);
    let request = g.request(1, ClientReviewOutcomeKind::Accepted);
    let other = g.clone();
    let outcome = review_held_across(&g, C, request, || async move {
        other
            .review(B, other.request(1, ClientReviewOutcomeKind::NotAccepted))
            .await
            .unwrap();
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));

    // A revision of the cited material: one commits.
    let (h, _) = Fixture::relayed().await;
    let h = Arc::new(h);
    let request = RecordClientReviewRequest {
        evidence: citation(h.evidence, 1),
        ..h.request(1, ClientReviewOutcomeKind::Accepted)
    };
    let other = h.clone();
    let outcome = review_held_across(&h, C, request, || async move {
        other.revise_evidence().await;
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));

    // A marked response and an officialization: one commits.
    let (k, question) = Fixture::relayed().await;
    let k = Arc::new(k);
    k.open_reconsideration().await;
    let request = RecordClientReviewRequest {
        changes: vec![ClientContextMark::Decision { version: 1 }],
        ..k.request(1, ClientReviewOutcomeKind::ChangeRequested)
    };
    let other = k.clone();
    let outcome = review_held_across(&k, C, request, || async move {
        assert_eq!(other.reofficialize(question).await, 2);
    })
    .await;
    assert_eq!(outcome, Err(WorkbenchError::Conflict));
}

#[tokio::test]
async fn every_failed_commit_stage_leaves_no_response_and_the_retry_commits_once() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let (f, _) = Fixture::relayed().await;
        let count = f.store.event_count();
        let request = f.request(1, ClientReviewOutcomeKind::Accepted);
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.review(C, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert!(f.read(B).await.result_relays[0].reviews.is_empty());
        let committed = f.review(C, request.clone()).await.unwrap();
        assert_eq!(committed.review, 1, "{stage:?}");
        assert_eq!(f.review(C, request).await.unwrap(), committed);
        assert_eq!(f.store.event_count(), count + 1, "{stage:?}");
    }
}

#[tokio::test]
async fn silence_agreement_relays_and_officialization_are_never_a_client_review() {
    let f = Fixture::in_store(Arc::new(MemoryCommitPort::default()), 0).await;
    // Without a result relay: no response keys and no evidence candidates.
    assert_eq!(
        keys_of(&f.read(C).await),
        sorted(&[
            "questions",
            "read_at_micros",
            "schema_version",
            "topic_version"
        ])
    );
    let question = f.officialize_first().await;
    let read = f.read(C).await;
    assert!(read.review_evidence_candidates.is_empty());
    assert!(!keys_of(&read).contains(&"review_evidence_candidates".to_string()));
    let official = normalized_official(f.official(C).await);
    assert!(!keys_of(&official).contains(&"latest_client_review".to_string()));
    // A relay, time passing and a re-officialization add no response.
    assert_eq!(f.relay_now(C).await, 1);
    f.clock.set_time(NOW_MS + 30 * 86_400_000);
    let read = f.read(D).await;
    assert_eq!(read.latest_client_review, None);
    assert!(!keys_of(&read).contains(&"latest_client_review".to_string()));
    assert!(!keys_of(&read.result_relays[0]).contains(&"reviews".to_string()));
    assert_eq!(read.review_evidence_candidates.len(), 1);
    f.open_reconsideration().await;
    assert_eq!(f.reofficialize(question).await, 2);
    let official = f.official(D).await;
    assert_eq!(official.latest_client_review, None);
    let text = serde_json::to_string(&official).unwrap().to_lowercase();
    assert!(!text.contains("accepted"), "{text}");
}

#[tokio::test]
async fn the_reads_take_one_snapshot_and_read_each_body_once() {
    let (f, _) = Fixture::relayed().await;
    // The S-02 bodies before any response.
    let official_before = {
        let spy = Arc::new(ContentSpy {
            store: f.store.clone(),
            reads: Mutex::new(Vec::new()),
        });
        OfficialContentService::new(
            f.store.clone(),
            f.store.clone(),
            spy.clone(),
            f.clock.clone(),
        )
        .read_reflected(id(D), f.topic)
        .await
        .unwrap();
        let mut seen = spy.reads.lock().clone();
        seen.sort();
        seen
    };
    f.review(
        C,
        RecordClientReviewRequest {
            evidence: citation(f.evidence, 1),
            ..f.request(1, ClientReviewOutcomeKind::Accepted)
        },
    )
    .await
    .unwrap();
    f.review(
        C,
        RecordClientReviewRequest {
            conditions: Some(CLIENT_CONDITIONS.into()),
            replaces: Some(ClientReviewReplacesRequest::Correction {
                review: 1,
                reason: REASON.into(),
            }),
            ..f.request(1, ClientReviewOutcomeKind::ConditionallyAccepted)
        },
    )
    .await
    .unwrap();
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
    assert_eq!(read.result_relays[0].reviews.len(), 2);
    assert_eq!(reads.snapshots(), 1, "one workbench snapshot");
    assert_eq!(reads.calls(), 1, "nothing but the snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one access recheck");
    let seen = spy.reads.lock().clone();
    let unique: BTreeSet<_> = seen.iter().copied().collect();
    assert_eq!(seen.len(), unique.len(), "each body once");
    // The S-02 status reads no body and takes one snapshot.
    let reads = Arc::new(Recording::new(&f));
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let (official, _) =
        OfficialContentService::new(reads.clone(), access.clone(), spy.clone(), f.clock.clone())
            .read_reflected(id(D), f.topic)
            .await
            .unwrap();
    assert!(official.latest_client_review.is_some());
    assert_eq!(reads.snapshots(), 1);
    let mut seen = spy.reads.lock().clone();
    seen.sort();
    assert_eq!(
        seen, official_before,
        "no body read for the client review line"
    );
}

#[tokio::test]
async fn another_topics_response_changes_nothing_here() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    first.officialize_first().await;
    second.officialize_first().await;
    first.relay_now(C).await;
    second.relay_now(C).await;
    let s11 = normalized(second.read(C).await);
    let s02 = normalized_official(second.official(C).await);
    first
        .review(C, first.request(1, ClientReviewOutcomeKind::Accepted))
        .await
        .unwrap();
    assert_eq!(normalized(second.read(C).await), s11);
    assert_eq!(normalized_official(second.official(C).await), s02);
    // Numbers count per topic.
    assert_eq!(
        second
            .review(D, second.request(1, ClientReviewOutcomeKind::NotAccepted))
            .await
            .unwrap()
            .review,
        1
    );
    assert_eq!(
        fold_client_relay(&first.snapshot().await)
            .unwrap()
            .reviews
            .len(),
        1
    );
}

/// The owner's online material whose fetch failed, committed raw on its own
/// stream as the connector records it: registrant-only, empty body, no
/// version marker and the fetch issue. Returns its id.
async fn commit_unconfirmed_online(f: &Fixture, title: &str) -> Uuid {
    use ideapot_application::{
        ConnectorIssue, ConnectorKind, ConnectorSource, ContentWrite, MaterialAudience,
        MaterialRegistered, SourceBoundary,
    };
    let material = id(0x0FF1_0000);
    let text = |n: u128| ContentRef {
        content_id: id(0x0FF1_0000 + n),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: text(1),
        body: text(2),
        original_location: Some(text(3)),
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(OWNER),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: text(4),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: None,
            format: None,
            body_sha256: None,
            issue: Some(ConnectorIssue::NotFound),
            revision: None,
            grant: None,
            git: None,
            conversation: None,
        }),
    });
    let command = f.command();
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: [
                (1, title),
                (2, ""),
                (3, "http://connector-fake:8090/docs/missing.md"),
                (4, "Fake team docs"),
            ]
            .into_iter()
            .map(|(n, body)| ContentWrite {
                reference: text(n),
                body: body.into(),
            })
            .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "RawMaterial".into(),
                    scope_marker: material.to_string(),
                    key: command,
                },
                request_digest: [9; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .expect("raw unconfirmed online material");
    material
}

#[tokio::test]
async fn unconfirmed_online_material_is_not_a_client_relay_candidate() {
    const UNCONFIRMED_TITLE: &str = "Owner's unfetched spec";
    let (f, _) = Fixture::relayed().await;
    let unconfirmed = commit_unconfirmed_online(&f, UNCONFIRMED_TITLE).await;
    assert!(f.snapshot().await.events.iter().any(|recorded| matches!(
        &recorded.event,
        DomainEvent::MaterialRegistered(material)
            if material.material_id == unconfirmed && material.is_unconfirmed()
    )));
    // The registrant and a member who is not the registrant are offered the
    // owner's confirmed topic-members material, and only it: the list is not
    // empty and never names the unconfirmed one.
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        let candidates: Vec<_> = read
            .review_evidence_candidates
            .iter()
            .map(|candidate| {
                (
                    candidate.material_id,
                    candidate.version,
                    candidate.title.as_str(),
                )
            })
            .collect();
        assert_eq!(
            candidates,
            vec![(f.evidence, 1, EVIDENCE_TITLE)],
            "{viewer}"
        );
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains(UNCONFIRMED_TITLE), "{viewer}: {json}");
        assert!(!json.contains(&unconfirmed.to_string()), "{viewer}: {json}");
    }
    // Citing it is refused alike for its registrant and another member, and
    // writes nothing.
    let count = f.store.event_count();
    for who in [OWNER, C] {
        assert_eq!(
            f.review(
                who,
                RecordClientReviewRequest {
                    evidence: citation(unconfirmed, 1),
                    ..f.request(1, ClientReviewOutcomeKind::Accepted)
                },
            )
            .await,
            Err(invalid(NO_SUCH_EVIDENCE)),
            "{who}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    // The registrant's confirmed material is citable.
    f.review(
        OWNER,
        RecordClientReviewRequest {
            evidence: citation(f.evidence, 1),
            ..f.request(1, ClientReviewOutcomeKind::Accepted)
        },
    )
    .await
    .expect("the confirmed material is citable");
}

/// The owner's topic-members PDF, committed raw on its own stream as the
/// workbench records an upload: with `extraction` and, when unconfirmed, the
/// page-without-text issue. Returns its id.
async fn commit_topic_members_pdf(
    f: &Fixture,
    material: Uuid,
    title: &str,
    extraction: ideapot_application::ExtractionState,
) -> Uuid {
    use ideapot_application::{
        BlobKey, BlobRef, ContentWrite, ExtractionIssue, ExtractionState, InputChannel,
        MaterialAttachment, MaterialAudience, MaterialRegistered, PDF_MEDIA_TYPE,
    };
    let text = |n: u128| ContentRef {
        content_id: Uuid::from_u128(material.as_u128() + n),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: text(1),
        body: text(2),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(OWNER),
        attachment: Some(MaterialAttachment {
            channel: InputChannel::Pdf,
            blob: BlobRef::of(
                BlobKey(Uuid::from_u128(material.as_u128() + 3)),
                b"%PDF-1.4\n%%EOF\n",
            ),
            media_type: PDF_MEDIA_TYPE.into(),
            extraction,
            extraction_issue: (extraction == ExtractionState::Unconfirmed)
                .then_some(ExtractionIssue::PageWithoutText),
        }),
        offline: None,
        connector: None,
    });
    let command = f.command();
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: [(1, title), (2, "[page 1]\nThe client's signed scan")]
                .into_iter()
                .map(|(n, body)| ContentWrite {
                    reference: text(n),
                    body: body.into(),
                })
                .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "RawMaterial".into(),
                    scope_marker: material.to_string(),
                    key: command,
                },
                request_digest: [9; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .expect("raw topic-members PDF");
    material
}

/// An otherwise citable topic-members PDF whose extraction is unconfirmed is
/// left out only by its unconfirmed version: the same PDF extracted is a
/// candidate and citable, so the audience rule cannot mask the exclusion.
#[tokio::test]
async fn unconfirmed_pdf_material_is_not_a_client_relay_candidate() {
    use ideapot_application::ExtractionState;
    const CONFIRMED_TITLE: &str = "Client's extracted scan";
    const UNCONFIRMED_TITLE: &str = "Client's unreadable scan";
    let (f, _) = Fixture::relayed().await;
    let confirmed = commit_topic_members_pdf(
        &f,
        id(0x0FF2_0000),
        CONFIRMED_TITLE,
        ExtractionState::Extracted,
    )
    .await;
    let unconfirmed = commit_topic_members_pdf(
        &f,
        id(0x0FF3_0000),
        UNCONFIRMED_TITLE,
        ExtractionState::Unconfirmed,
    )
    .await;
    let events = f.snapshot().await.events;
    for (material_id, expected) in [(confirmed, false), (unconfirmed, true)] {
        assert!(events.iter().any(|recorded| matches!(
            &recorded.event,
            DomainEvent::MaterialRegistered(material)
                if material.material_id == material_id
                    && material.audience == ideapot_application::MaterialAudience::TopicMembers
                    && material.is_unconfirmed() == expected
        )));
    }
    // Every member is offered both confirmed topic-members materials, the
    // extracted PDF among them, and never the unconfirmed PDF.
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        let candidates: BTreeSet<_> = read
            .review_evidence_candidates
            .iter()
            .map(|candidate| {
                (
                    candidate.material_id,
                    candidate.version,
                    candidate.title.clone(),
                )
            })
            .collect();
        assert_eq!(
            candidates,
            BTreeSet::from([
                (f.evidence, 1, EVIDENCE_TITLE.to_string()),
                (confirmed, 1, CONFIRMED_TITLE.to_string()),
            ]),
            "{viewer}"
        );
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains(UNCONFIRMED_TITLE), "{viewer}: {json}");
        assert!(!json.contains(&unconfirmed.to_string()), "{viewer}: {json}");
    }
    // Citing the unconfirmed PDF is refused alike for its registrant and
    // another member, and writes nothing.
    let count = f.store.event_count();
    for who in [OWNER, C] {
        assert_eq!(
            f.review(
                who,
                RecordClientReviewRequest {
                    evidence: citation(unconfirmed, 1),
                    ..f.request(1, ClientReviewOutcomeKind::Accepted)
                },
            )
            .await,
            Err(invalid(NO_SUCH_EVIDENCE)),
            "{who}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    // The extracted PDF is citable by a member who did not register it.
    let receipt = f
        .review(
            C,
            RecordClientReviewRequest {
                evidence: citation(confirmed, 1),
                ..f.request(1, ClientReviewOutcomeKind::Accepted)
            },
        )
        .await
        .expect("the extracted PDF is citable");
    let relay_events = f.events_on(f.relay_stream());
    let recorded = relay_events
        .iter()
        .rev()
        .find_map(reviewed_or_none)
        .expect("the response was recorded");
    assert_eq!(recorded.review, receipt.review);
    assert_eq!(recorded.evidence, citation(confirmed, 1));
}

/// The owner's fetched web material, committed raw under an active scope grant
/// with the registration's `audience` as given: a Topic members connector
/// material is a state no registration produces.
async fn commit_fetched_online(
    f: &Fixture,
    title: &str,
    audience: ideapot_application::MaterialAudience,
) -> Uuid {
    use ideapot_application::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, ContentWrite,
        MaterialRegistered, OnlineFormat, SourceBoundary,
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
    let material = id(0x0FF3_0000);
    let text = |n: u128| ContentRef {
        content_id: id(0x0FF3_0000 + n),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: material,
        topic_id: f.topic,
        title: text(1),
        body: text(2),
        original_location: Some(text(3)),
        source_revision: Some(text(5)),
        authored_at_micros: None,
        audience,
        registered_by: id(OWNER),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: text(4),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::ETag),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(ContentDigest::of(b"Online text")),
            issue: None,
            revision: None,
            grant: Some(grant),
            git: None,
            conversation: None,
        }),
    });
    let command = f.command();
    f.store
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.command(),
                    causation_id: command,
                    correlation_id: command,
                    actor: human(OWNER).actor,
                    recorded_at: NOW_MS * 1_000,
                    stream_id: material,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: [
                (1, title),
                (2, "Online text"),
                (3, "http://connector-fake:8090/docs/spec.md"),
                (4, "Fake team docs"),
                (5, "\"v1\""),
            ]
            .into_iter()
            .map(|(n, body)| ContentWrite {
                reference: text(n),
                body: body.into(),
            })
            .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "RawMaterial".into(),
                    scope_marker: material.to_string(),
                    key: command,
                },
                request_digest: [9; 32],
                result_bytes: b"{}".to_vec(),
            },
        })
        .await
        .expect("raw fetched online material");
    material
}

/// A fetched connector material is never a client-review evidence candidate
/// and never citable, even when its registration says Topic members; the
/// owner's ordinary Topic members material stays citable.
#[tokio::test]
async fn a_connector_material_is_not_a_client_relay_candidate_whatever_its_audience() {
    use ideapot_application::MaterialAudience;
    const CONNECTOR_TITLE: &str = "Owner's fetched spec";
    let (f, _) = Fixture::relayed().await;
    let online = commit_fetched_online(&f, CONNECTOR_TITLE, MaterialAudience::TopicMembers).await;
    for viewer in [OWNER, C] {
        let read = f.read(viewer).await;
        let candidates: Vec<_> = read
            .review_evidence_candidates
            .iter()
            .map(|candidate| (candidate.material_id, candidate.title.as_str()))
            .collect();
        assert_eq!(candidates, vec![(f.evidence, EVIDENCE_TITLE)], "{viewer}");
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains(CONNECTOR_TITLE), "{viewer}: {json}");
    }
    let count = f.store.event_count();
    for who in [OWNER, C] {
        assert_eq!(
            f.review(
                who,
                RecordClientReviewRequest {
                    evidence: citation(online, 1),
                    ..f.request(1, ClientReviewOutcomeKind::Accepted)
                },
            )
            .await,
            Err(invalid(NO_SUCH_EVIDENCE)),
            "{who}"
        );
    }
    assert_eq!(f.store.event_count(), count);
    f.review(
        OWNER,
        RecordClientReviewRequest {
            evidence: citation(f.evidence, 1),
            ..f.request(1, ClientReviewOutcomeKind::Accepted)
        },
    )
    .await
    .expect("the ordinary material is citable");
}
