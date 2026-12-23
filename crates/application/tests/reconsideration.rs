// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reconsideration against the in-memory ledger: a recorded cause that
//! reaches a topic with an official record opens reconsideration in the
//! cause's own batch, on the topic's official stream, and declares that stream
//! whenever it records a cause; causeless topic changes only make the official
//! record "not current"; reconsideration closes only when the decision is
//! officialized again or every current related member (two or more) confirms
//! at the current topic version that no change is needed; and every read,
//! attention item and notification shows it without identifiers or text the
//! viewer may not read.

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
    agreement::decision_stream_id,
    canonicalize, confirm_no_change_needed, execution_stream_id, handle_agreement,
    handle_membership, handle_open_topic, handle_understanding, handle_workbench,
    official_stream_id, officialize_decision,
    ports::{realtime::SequencedEvent, topic::TopicListSnapshot},
    register_execution,
    services::access::NotificationDecision as N,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
        notification_reads::NotificationReads,
    },
    AccessReadPort, AccessService, Actor, ActorKind, AttentionReadPorts, AttentionService,
    ChangeCause, ChangeCauseKind, ChangeTarget, ClockPort, CommandExecutionGuard, CommitBatch,
    CommitPort, CommitReceipt, ConfirmNoChangeRequest, ContentRef, DomainEvent, EventHeader,
    ExecutionEvent, ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord,
    JudgmentRequestEffect, LedgerPosition, MembershipAction, MembershipRequest,
    NoChangeConfirmation, NoChangeConfirmed, NoChangeReceipt, OfficialAgreementState,
    OfficialContent, OfficialContentService, OfficializationReceipt, OfficializeDecisionRequest,
    OpenTopicRequest, PortError, Principal, ReconsiderationClosed, ReconsiderationEvent,
    ReconsiderationOpened, ReconsiderationStatus, RecordedDomainEvent, RegisterExecutionRequest,
    Reversibility, TopicAccessFacts, TopicAccessSnapshot, TopicAgreementService, TopicCommandPorts,
    TopicListItem, TopicListPort, TopicSnapshotGuard, UnderstandingReads, Uuid, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, OfficialAgreementStateWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    },
    AttentionItemWire,
};
use parking_lot::Mutex;

/// Owner, not related.
const OWNER: u128 = 1;
/// Related member `zara`.
const A: u128 = 2;
/// Related member `mina`.
const B: u128 = 3;
/// Member `yuna`, not related.
const C: u128 = 4;
/// Admitted, related and removed again by the causeless changes.
const D: u128 = 5;
const OUTSIDER: u128 = 99;

const NOT_RELATED: MessageCodeWire = MessageCodeWire::ReconsiderationNotRelated;
const NOT_OPEN: MessageCodeWire = MessageCodeWire::NoOpenReconsideration;
const ALREADY: MessageCodeWire = MessageCodeWire::ReconsiderationConfirmed;
const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const EMPTY_REASON: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ReconsiderationReason,
};
const CONTROL_REASON: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ReconsiderationReason,
};
const LONG_REASON: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ReconsiderationReason,
    limit: 1000,
};
const GENERIC: &str = "Topic context changed — review your understanding again.";
const FORMER: &str = "a former member";
const MEMO: &str = "Pilot memo";
const PRIVATE_TITLE: &str = "SECRET-ONLY-ME-TITLE";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;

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

fn cite(material_id: Uuid, version: u64) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version,
    }
}

fn digest(topic: Uuid, reconsideration: u64, topic_version: u64, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"reconsideration-no-change-v1");
    hasher.update(topic.as_bytes());
    hasher.update(reconsideration.to_be_bytes());
    hasher.update(topic_version.to_be_bytes());
    hasher.update((reason.len() as u64).to_be_bytes());
    hasher.update(reason.as_bytes());
    hasher.finalize().into()
}

fn is_reconsideration(recorded: &RecordedDomainEvent) -> bool {
    matches!(recorded.event, DomainEvent::Reconsideration(_))
}

fn declares(batch: &CommitBatch, stream: Uuid) -> Option<u64> {
    batch
        .expected_versions
        .iter()
        .find(|expected| expected.stream_id == stream)
        .map(|expected| expected.version)
}

fn declarations(batch: &CommitBatch) -> std::collections::BTreeMap<Uuid, u64> {
    batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect()
}

/// The recorded causes a batch carries, in batch order: the invariant
/// revision itself, then every topic advance's cause.
fn batch_causes(events: &[RecordedDomainEvent]) -> Vec<ChangeCause> {
    events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::TopicInvariantRevised(event) => Some(ChangeCause {
                kind: ChangeCauseKind::InvariantRevised,
                target: ChangeTarget::Invariant {
                    id: event.invariant_id,
                },
                event_id: recorded.header.event_id,
            }),
            DomainEvent::TopicContextAdvanced(event) => event.cause.clone(),
            _ => None,
        })
        .collect()
}

/// The store-wide invariant: a committed batch that records a cause for a
/// topic with an official record carries that topic's opening exactly when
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
        assert_eq!(
            opened.len(),
            opened.iter().collect::<BTreeSet<_>>().len(),
            "one opening per topic and batch"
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

/// Delegates to the store, counting every port call and keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

impl Recording {
    fn new(store: Arc<MemoryCommitPort>) -> Self {
        Self {
            store,
            calls: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
        }
    }

    fn last(&self) -> CommitBatch {
        self.batches.lock().last().expect("a batch").clone()
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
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
        self.store.workbench_snapshot(topic_id).await
    }
}

/// Lists the given topics with their current access facts.
struct Topics {
    store: Arc<MemoryCommitPort>,
    topics: Vec<Uuid>,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _principal: Uuid) -> Result<TopicListSnapshot, PortError> {
        let mut listed = Vec::new();
        for topic_id in &self.topics {
            if let Some(snapshot) = self.store.topic_access_snapshot(*topic_id).await? {
                listed.push((
                    TopicListItem {
                        topic_id: *topic_id,
                        title: "Pilot".into(),
                        cursor: String::new(),
                    },
                    snapshot,
                ));
            }
        }
        Ok((listed, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// The owner opens the topic and admits A, B and C; A and B are related; the
/// owner registers a Topic members material and A poses a key question.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    material: Uuid,
    material_version: AtomicU64,
    question: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        Self::in_store(Arc::new(MemoryCommitPort::default()), 0).await
    }

    /// A topic of its own in `store`; `lane` keeps ids and commands apart.
    async fn in_store(store: Arc<MemoryCommitPort>, lane: u64) -> Self {
        for (member, handle) in [(OWNER, "owner"), (A, "zara"), (B, "mina"), (C, "yuna")] {
            store.set_handle(id(member), handle);
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000 + lane * 10_000_000, 1_000 + lane * 10_000_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            base: 0xC0DE_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
            material: Uuid::nil(),
            material_version: AtomicU64::new(1),
            question: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = handle_open_topic(
            f.store.as_ref(),
            &f.ids,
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
        f.material = f
            .workbench(OWNER, register_material(MEMO, "Topic members"))
            .await
            .expect("material");
        f.question = f
            .understand(
                A,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What does the pilot change?".into(),
                },
            )
            .await;
        f
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(self.base + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn member_with(&self, commit: &dyn CommitPort, member: u128, action: MembershipAction) {
        handle_membership(
            commit,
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

    async fn member(&self, member: u128, action: MembershipAction) {
        self.member_with(self.store.as_ref(), member, action).await;
    }

    async fn workbench_with(
        &self,
        commit: &dyn CommitPort,
        reads: Arc<dyn WorkbenchReadPort>,
        who: u128,
        command_id: Uuid,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit,
                reads,
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            WorkbenchCommandWire {
                command_id,
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<Uuid, WorkbenchError> {
        self.workbench_with(
            self.store.as_ref(),
            self.store.clone(),
            who,
            self.command(),
            action,
        )
        .await
        .map(|result| result.target_id)
    }

    async fn understand_with(
        &self,
        commit: &dyn CommitPort,
        who: u128,
        action: UnderstandingActionWire,
    ) -> Uuid {
        handle_understanding(
            commit,
            UnderstandingReads {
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

    async fn understand(&self, who: u128, action: UnderstandingActionWire) -> Uuid {
        self.understand_with(self.store.as_ref(), who, action).await
    }

    /// An aligned understanding check at the current topic version.
    async fn align(&self, who: u128) {
        self.understand(
            who,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: self.question,
                    answer: "SECRET-ALIGNMENT-ANSWER".into(),
                    meaning_unclear: false,
                }],
                reason: "SECRET-ALIGNMENT-REASON".into(),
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

    /// A proposes wording v1 linking `premises`.
    async fn propose(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: "Run the bounded pilot".into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises,
        };
        self.agreement(A, action).await;
    }

    /// A statement on wording v1 at the current topic version.
    async fn state(&self, who: u128, position: &str) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version: 1,
            position: position.into(),
            reason: "SECRET-STATEMENT-REASON".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await;
    }

    /// Both related members check their understanding and agree again.
    async fn agree_all(&self) {
        for member in [A, B] {
            self.align(member).await;
        }
        for member in [A, B] {
            self.state(member, "Agree").await;
        }
    }

    async fn officialize(&self, who: u128) -> Result<OfficializationReceipt, WorkbenchError> {
        let request = OfficializeDecisionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            topic_version: self.version().await,
            wording_version: 1,
        };
        officialize_decision(
            &TopicCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    /// Consensus on wording v1 and official version 1 at the current version.
    async fn officialized(&self) {
        self.propose(Vec::new()).await;
        self.agree_all().await;
        assert_eq!(self.officialize(A).await.unwrap().official_version, 1);
    }

    fn revision(&self) -> WorkbenchActionWire {
        let version = self.material_version.fetch_add(1, Ordering::SeqCst);
        WorkbenchActionWire::ReviseMaterial {
            material_id: self.material,
            version,
            filename: "memo.md".into(),
            body: format!("Revised {version}"),
            reason: format!("Corrected the memo {version}"),
            attachment: None,
            interpretation: None,
            position: None,
        }
    }

    /// The sentence a material revision from `version` at `topic_version`
    /// reads with.
    fn revision_text(version: u64, topic_version: u64) -> String {
        format!(
            "No longer current: “{MEMO}” changed from v{version} to v{} at Topic v{topic_version}. Reason: Corrected the memo {version}.",
            version + 1
        )
    }

    /// The owner revises the Topic members material: a recorded cause.
    async fn revise_material(&self) {
        let before = self.version().await;
        self.workbench(OWNER, self.revision())
            .await
            .expect("material revision");
        assert_eq!(self.version().await, before + 1, "the topic advanced");
    }

    /// The owner poses another key question: a causeless topic change.
    async fn causeless(&self) {
        let before = self.version().await;
        self.understand(
            OWNER,
            UnderstandingActionWire::PoseKeyQuestion {
                question: format!("Who reviews the pilot after Topic v{before}?"),
            },
        )
        .await;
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

    /// This topic's official stream, in order.
    fn official_stream(&self) -> Vec<RecordedDomainEvent> {
        let official = official_stream_id(self.topic);
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == official)
            .collect()
    }

    fn official_event_id(&self, official_version: u64) -> Uuid {
        self.official_stream()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::DecisionOfficialized(event)
                    if event.official_version == official_version =>
                {
                    Some(recorded.header.event_id)
                }
                _ => None,
            })
            .expect("official record")
    }

    fn openings(&self) -> Vec<ReconsiderationOpened> {
        self.official_stream()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    event,
                )) => Some(event),
                _ => None,
            })
            .collect()
    }

    fn confirm_ports<'a>(
        &'a self,
        commit: &'a dyn CommitPort,
        reads: &'a dyn WorkbenchReadPort,
    ) -> TopicCommandPorts<'a> {
        TopicCommandPorts {
            commit,
            reads,
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// A new confirmation of the latest reconsideration at the current version.
    async fn request(&self, reason: &str) -> ConfirmNoChangeRequest {
        ConfirmNoChangeRequest {
            topic_id: self.topic,
            command_id: self.command(),
            reconsideration: self.openings().len() as u64,
            topic_version: self.version().await,
            reason: reason.into(),
        }
    }

    async fn confirm(
        &self,
        who: u128,
        request: ConfirmNoChangeRequest,
    ) -> Result<NoChangeReceipt, WorkbenchError> {
        confirm_no_change_needed(
            &self.confirm_ports(self.store.as_ref(), self.store.as_ref()),
            &human(who),
            request,
        )
        .await
    }

    async fn confirm_now(
        &self,
        who: u128,
        reason: &str,
    ) -> Result<NoChangeReceipt, WorkbenchError> {
        let request = self.request(reason).await;
        self.confirm(who, request).await
    }

    fn service(&self) -> OfficialContentService {
        OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn content(&self, viewer: u128) -> OfficialContent {
        self.service()
            .official_content(id(viewer), self.topic)
            .await
            .expect("official content")
            .0
    }

    fn agreement_service(&self) -> TopicAgreementService {
        TopicAgreementService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// The viewer's reconsideration attention items.
    async fn reconsideration_items(&self, viewer: u128) -> Vec<AttentionItemWire> {
        AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    store: self.store.clone(),
                    topics: vec![self.topic],
                }),
                access: self.store.clone(),
                workbench: self.store.clone(),
                sessions: None,
                content: self.store.clone(),
                ledger: self.store.as_ref(),
                clock: self.clock.clone(),
            },
        }
        .read_reflected(&human(viewer), None)
        .await
        .expect("attention list")
        .0
        .items
        .into_iter()
        .filter(|item| item.reason.contains("is under reconsideration"))
        .collect()
    }

    /// Commits `entries` as one raw batch at the current stream heads.
    async fn raw(&self, entries: Vec<(Uuid, DomainEvent)>) {
        let events = self.store.events();
        let mut streams: Vec<Uuid> = Vec::new();
        for (stream, _) in &entries {
            if !streams.contains(stream) {
                streams.push(*stream);
            }
        }
        let command = self.command();
        let recorded_at = self.clock.now_micros();
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: streams
                    .iter()
                    .map(|stream| ExpectedStreamVersion {
                        stream_id: *stream,
                        version: events
                            .iter()
                            .filter(|recorded| recorded.header.stream_id == *stream)
                            .count() as u64,
                    })
                    .collect(),
                events: entries
                    .into_iter()
                    .map(|(stream_id, event)| RecordedDomainEvent {
                        header: EventHeader {
                            schema_version: 1,
                            event_id: self.ids.next_event_id(),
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
                content_writes: vec![],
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
}

fn register_material(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: "Original".into(),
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

fn record_claim(
    body: &str,
    state: &str,
    evidence: Vec<MaterialCitationWire>,
    condition: Option<&str>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: state.into(),
        evidence,
        condition: condition.map(Into::into),
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    }
}

/// Every kind of recorded cause a workbench command can commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cause {
    Revised,
    Withdrawn,
    AccessLost,
    Corrected,
    Invariant,
    Premise,
    /// A material revision cited by a decision premise: two causes, +2.
    Overlap,
}

impl Cause {
    fn kinds(self) -> Vec<ChangeCauseKind> {
        match self {
            Self::Revised => vec![ChangeCauseKind::MaterialRevised],
            Self::Withdrawn => vec![ChangeCauseKind::MaterialWithdrawn],
            Self::AccessLost => vec![ChangeCauseKind::MaterialAccessLost],
            Self::Corrected => vec![ChangeCauseKind::ClaimCorrected],
            Self::Invariant => vec![ChangeCauseKind::InvariantRevised],
            Self::Premise => vec![ChangeCauseKind::PremiseChanged],
            Self::Overlap => vec![
                ChangeCauseKind::MaterialRevised,
                ChangeCauseKind::PremiseChanged,
            ],
        }
    }
}

const CAUSES: [Cause; 7] = [
    Cause::Revised,
    Cause::Withdrawn,
    Cause::AccessLost,
    Cause::Corrected,
    Cause::Invariant,
    Cause::Premise,
    Cause::Overlap,
];

/// One cause command committed through a recording port.
struct Caused {
    f: Fixture,
    s1: WorkbenchSnapshot,
    batch: CommitBatch,
}

/// Prepares `cause`, reaches consensus (and official version 1 when
/// `official`) and commits the cause; every id before the officialization is
/// the same with or without it, so the two batches compare stream by stream.
async fn caused(cause: Cause, official: bool) -> Caused {
    let f = Fixture::new().await;
    let mut premises = Vec::new();
    let mut target = Uuid::nil();
    match cause {
        Cause::Corrected => {
            let claim = f
                .workbench(
                    OWNER,
                    record_claim(
                        "An uncertain judgment",
                        "Uncertainty",
                        vec![cite(f.material, 1)],
                        None,
                    ),
                )
                .await
                .unwrap();
            target = f
                .workbench(
                    OWNER,
                    WorkbenchActionWire::RaiseObjection {
                        claim_id: claim,
                        version: 1,
                        cited_evidence: None,
                        reason: "The judgment needs correction".into(),
                    },
                )
                .await
                .unwrap();
        }
        Cause::Invariant => {
            target = f
                .workbench(
                    OWNER,
                    WorkbenchActionWire::ProposeInvariant {
                        statement: "Keep a human review".into(),
                        source: "Review policy".into(),
                        applicability: "Every release".into(),
                    },
                )
                .await
                .unwrap();
        }
        Cause::Premise => {
            target = f
                .workbench(
                    OWNER,
                    record_claim("Teams keep meeting notes", "Uncertainty", vec![], None),
                )
                .await
                .unwrap();
            premises.push(target);
        }
        Cause::Overlap => {
            target = f
                .workbench(
                    OWNER,
                    record_claim(
                        "Most decisions are written down",
                        "Conditional assumption",
                        vec![cite(f.material, 1)],
                        Some("Confirm with the memo"),
                    ),
                )
                .await
                .unwrap();
            premises.push(target);
        }
        Cause::Revised | Cause::Withdrawn | Cause::AccessLost => {}
    }
    f.propose(premises).await;
    f.agree_all().await;
    if official {
        assert_eq!(f.officialize(A).await.unwrap().official_version, 1);
    }
    let action = match cause {
        Cause::Revised | Cause::Overlap => f.revision(),
        Cause::Withdrawn => WorkbenchActionWire::WithdrawMaterial {
            material_id: f.material,
            reason: "The memo was retracted".into(),
        },
        Cause::AccessLost => WorkbenchActionWire::ReportMaterialAccessLost {
            material_id: f.material,
            reason: "The memo moved to a closed drive".into(),
        },
        Cause::Corrected => WorkbenchActionWire::ResolveObjection {
            objection_id: target,
            version: 1,
            claim_version: 1,
            status: "Accepted".into(),
            known_reason: None,
            state: "Verified fact".into(),
            evidence: vec![cite(f.material, 1)],
            condition: None,
            result: "Confirmed against the memo".into(),
        },
        Cause::Invariant => WorkbenchActionWire::ReviseInvariant {
            invariant_id: target,
            version: 1,
            statement: "Keep two human reviews".into(),
            source: "Review policy".into(),
            applicability: "Every release".into(),
            reason: "The policy tightened".into(),
        },
        Cause::Premise => WorkbenchActionWire::ReviewClaim {
            claim_id: target,
            version: 1,
            condition: None,
            state: "If premise".into(),
            evidence: vec![],
            result: "Notes are kept only sometimes".into(),
            interprets: None,
        },
    };
    let s1 = f.snapshot().await;
    let recording = Recording::new(f.store.clone());
    f.workbench_with(&recording, f.store.clone(), OWNER, f.command(), action)
        .await
        .unwrap_or_else(|error| panic!("{cause:?}: {error:?}"));
    let batch = recording.last();
    Caused { f, s1, batch }
}

#[tokio::test]
async fn every_recorded_cause_opens_reconsideration_in_its_own_batch() {
    for cause in CAUSES {
        let with = caused(cause, true).await;
        let without = caused(cause, false).await;
        let f = &with.f;
        assert_eq!(f.topic, without.f.topic, "the twins share their ids");
        let official = official_stream_id(f.topic);
        let s1_version = with.s1.access.facts.version;

        // The existing declarations and topic guard are unchanged; the
        // official stream is declared at its s1 version either way, and the
        // opening also declares the (empty) execution stream at its s1
        // version so a registration racing it conflicts (story 5.9).
        let mut existing = declarations(&with.batch);
        let mut baseline = declarations(&without.batch);
        assert_eq!(existing.remove(&official), Some(1), "{cause:?}");
        assert_eq!(baseline.remove(&official), Some(0), "{cause:?}");
        assert_eq!(
            existing.remove(&execution_stream_id(f.topic)),
            Some(0),
            "{cause:?}"
        );
        assert_eq!(
            declares(&without.batch, execution_stream_id(f.topic)),
            None,
            "{cause:?}: nothing opens, so no execution stream"
        );
        assert_eq!(existing, baseline, "{cause:?}: existing declarations");
        assert_eq!(
            with.batch.topic_guard.is_some(),
            without.batch.topic_guard.is_some(),
            "{cause:?}: guard"
        );
        if let Some(guard) = &with.batch.topic_guard {
            assert_eq!(
                guard,
                &TopicSnapshotGuard::for_topic(f.topic, with.s1.access.authorization_position),
                "{cause:?}"
            );
        }

        // The same reaction events in the same order, then the opening.
        let (opening, reaction) = with.batch.events.split_last().expect("events");
        assert_eq!(reaction.len(), without.batch.events.len(), "{cause:?}");
        for (left, right) in reaction.iter().zip(&without.batch.events) {
            assert_eq!(left.header.stream_id, right.header.stream_id, "{cause:?}");
            assert_eq!(
                std::mem::discriminant(&left.event),
                std::mem::discriminant(&right.event),
                "{cause:?}"
            );
        }
        assert!(!reaction.iter().any(is_reconsideration), "{cause:?}");
        assert!(
            !without.batch.events.iter().any(is_reconsideration),
            "{cause:?}: no official record, nothing opens"
        );
        assert!(without.f.official_stream().is_empty(), "{cause:?}");

        let causes = batch_causes(reaction);
        assert_eq!(
            causes.iter().map(|cause| cause.kind).collect::<Vec<_>>(),
            cause.kinds(),
            "{cause:?}"
        );
        let source = reaction[0].header.event_id;
        assert!(
            causes.iter().all(|cause| cause.event_id == source),
            "{cause:?}"
        );
        let topic_events = reaction
            .iter()
            .filter(|recorded| recorded.header.stream_id == f.topic)
            .count() as u64;
        assert_eq!(
            topic_events,
            if cause == Cause::Overlap { 2 } else { 1 },
            "{cause:?}"
        );
        assert_eq!(
            opening.event,
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: f.topic,
                    decision_id: decision_stream_id(f.topic),
                    official_version: 1,
                    official_event_id: f.official_event_id(1),
                    agreed_topic_version: s1_version,
                    topic_version: s1_version + topic_events,
                    causes,
                }
            )),
            "{cause:?}"
        );
        assert_eq!(opening.header.stream_id, official);
        assert_eq!(opening.header.causation_id, source, "{cause:?}");
        assert_eq!(
            opening.header.correlation_id,
            reaction[0].header.correlation_id
        );
        assert_eq!(opening.header.actor, human(OWNER).actor);
        assert_eq!(opening.header.recorded_at, reaction[0].header.recorded_at);
        assert_eq!(opening.header.payload, canonicalize(&opening.event));
        assert_eq!(f.official_stream().last(), Some(opening));
        assert_eq!(f.version().await, s1_version + topic_events);
        assert_causes_open_reconsideration(&f.store);
        assert_causes_open_reconsideration(&without.f.store);
    }
}

#[tokio::test]
async fn changes_without_a_recorded_cause_never_declare_or_write_the_official_stream() {
    let f = Fixture::new().await;
    let private = f
        .workbench(B, register_material(PRIVATE_TITLE, "Only me"))
        .await
        .unwrap();
    let first = f
        .workbench(
            OWNER,
            record_claim("Pilot covers two teams", "Uncertainty", vec![], None),
        )
        .await
        .unwrap();
    let second = f
        .workbench(
            OWNER,
            record_claim("Lunch moved to noon", "Uncertainty", vec![], None),
        )
        .await
        .unwrap();
    f.officialized().await;
    let agreed = f.version().await;
    let official = official_stream_id(f.topic);
    let recording = Recording::new(f.store.clone());

    f.understand_with(
        &recording,
        OWNER,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Who reviews the pilot?".into(),
        },
    )
    .await;
    f.member_with(&recording, D, MembershipAction::Admit).await;
    f.member_with(
        &recording,
        D,
        MembershipAction::Relate {
            reason: "Joins the pilot".into(),
        },
    )
    .await;
    f.member_with(&recording, D, MembershipAction::Remove).await;
    for (who, action) in [
        (
            OWNER,
            WorkbenchActionWire::RevisePurpose {
                purpose_version: 1,
                purpose: "Decide the two-team pilot".into(),
                reason: "Scope grew".into(),
            },
        ),
        (
            OWNER,
            WorkbenchActionWire::ProposeInvariant {
                statement: "Keep a human review".into(),
                source: "Review policy".into(),
                applicability: "Every release".into(),
            },
        ),
    ] {
        f.workbench_with(&recording, f.store.clone(), who, f.command(), action)
            .await
            .expect("causeless change");
    }
    let advanced = f.version().await;
    assert_eq!(advanced, agreed + 6, "every causeless change advanced");
    for (who, action) in [
        (
            B,
            WorkbenchActionWire::ReviseMaterial {
                material_id: private,
                version: 1,
                filename: "memo.md".into(),
                body: "Private revision".into(),
                reason: "SECRET-PRIVATE-REASON".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        ),
        (
            OWNER,
            record_claim("Pilot needs a sponsor", "Uncertainty", vec![], None),
        ),
        (
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id: first,
                related_claim_id: second,
                kind: "Depends on".into(),
            },
        ),
    ] {
        f.workbench_with(&recording, f.store.clone(), who, f.command(), action)
            .await
            .expect("activity without a topic cause");
    }
    assert_eq!(f.version().await, advanced, "Only-me and claim activity");

    let batches = recording.batches.lock().clone();
    assert_eq!(batches.len(), 9);
    for batch in &batches {
        assert_eq!(declares(batch, official), None, "{batch:#?}");
        assert!(!batch.events.iter().any(is_reconsideration));
        assert!(batch_causes(&batch.events).is_empty());
    }
    assert_eq!(f.official_stream().len(), 1);

    // Every member sees "not current", no reconsideration, and nobody gets
    // an attention item for it.
    for viewer in [OWNER, A, B, C] {
        let content = f.content(viewer).await;
        assert_eq!(
            content.agreement,
            OfficialAgreementState::NotCurrent {
                agreed_topic_version: agreed
            },
            "viewer {viewer}"
        );
        assert!(content.reconsiderations.is_empty());
        assert_eq!(content.records.len(), 1, "the official record stays");
        let s08 = f
            .agreement_service()
            .read(id(viewer), f.topic)
            .await
            .unwrap();
        assert_eq!(
            s08.official.and_then(|status| status.agreement),
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: agreed
            })
        );
        assert!(f.reconsideration_items(viewer).await.is_empty());
    }
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn an_open_reconsideration_takes_further_causes_without_another_event() {
    let f = Fixture::new().await;
    f.officialized().await;
    let agreed = f.version().await;
    f.revise_material().await;
    assert_eq!(f.official_stream().len(), 2);
    let recording = Recording::new(f.store.clone());
    f.workbench_with(
        &recording,
        f.store.clone(),
        OWNER,
        f.command(),
        f.revision(),
    )
    .await
    .unwrap();
    let batch = recording.last();
    assert_eq!(
        declares(&batch, official_stream_id(f.topic)),
        Some(2),
        "the official stream is declared at its version"
    );
    assert!(!batch.events.iter().any(is_reconsideration));
    assert_eq!(batch.events.len(), 2, "the revision and its advance only");
    assert_eq!(f.official_stream().len(), 2);
    assert_eq!(f.openings().len(), 1);

    let content = f.content(C).await;
    assert_eq!(
        content.agreement,
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: agreed + 1,
        }
    );
    let causes: Vec<_> = content.reconsiderations[0]
        .causes
        .iter()
        .map(|cause| (cause.topic_version, cause.text.clone(), cause.opened))
        .collect();
    assert_eq!(
        causes,
        vec![
            (agreed + 1, Fixture::revision_text(1, agreed + 1), true),
            (agreed + 2, Fixture::revision_text(2, agreed + 2), false),
        ]
    );
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn another_topic_keeps_its_official_content_and_state() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    assert_ne!(first.topic, second.topic);
    first.officialized().await;
    second.officialized().await;
    let before = second.content(C).await;
    let stream = second.official_stream();
    let items = second.reconsideration_items(A).await;
    first.revise_material().await;
    assert_eq!(first.openings().len(), 1, "the changed topic opens");
    assert_eq!(second.official_stream(), stream);
    assert!(second.openings().is_empty());
    assert_eq!(second.content(C).await, before);
    assert_eq!(before.agreement, OfficialAgreementState::Current);
    assert!(before.reconsiderations.is_empty());
    assert_eq!(second.reconsideration_items(A).await, items);
    assert!(items.is_empty());
    assert_eq!(
        second
            .agreement_service()
            .read(id(A), second.topic)
            .await
            .unwrap()
            .official
            .and_then(|status| status.agreement),
        None
    );
    assert_causes_open_reconsideration(&store);
}

#[tokio::test]
async fn officializing_again_closes_it_and_keeps_the_past_official_version() {
    let f = Fixture::new().await;
    f.officialized().await;
    let agreed = f.version().await;
    f.revise_material().await;
    f.agree_all().await;
    let now = f.version().await;
    let receipt = f.officialize(B).await.unwrap();
    assert_eq!(receipt.official_version, 2);
    let stream = f.official_stream();
    assert_eq!(
        stream.len(),
        3,
        "one officialization event, no closure event"
    );
    let DomainEvent::DecisionOfficialized(record) = &stream[2].event else {
        panic!("the new official record")
    };
    assert_eq!((record.official_version, record.topic_version), (2, now));

    let content = f.content(C).await;
    assert_eq!(content.agreement, OfficialAgreementState::Current);
    assert_eq!(
        content
            .records
            .iter()
            .map(|record| (
                record.official_version,
                record.topic_version,
                record.closed_reconsideration
            ))
            .collect::<Vec<_>>(),
        vec![(2, now, Some(1)), (1, agreed, None)],
        "the past official version stays"
    );
    assert_eq!(content.reconsiderations.len(), 1);
    let view = &content.reconsiderations[0];
    assert_eq!(
        view.status,
        ReconsiderationStatus::Reofficialized {
            official_version: 2,
            topic_version: now,
            at_micros: stream[2].header.recorded_at,
        }
    );
    assert!(!view.viewer_may_confirm);
    assert!(f.reconsideration_items(A).await.is_empty());

    // A cause after it opens reconsideration 2 of official version 2.
    f.revise_material().await;
    let openings = f.openings();
    assert_eq!(openings.len(), 2);
    assert_eq!(
        (
            openings[1].reconsideration,
            openings[1].official_version,
            openings[1].official_event_id,
            openings[1].agreed_topic_version
        ),
        (2, 2, stream[2].header.event_id, now)
    );
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn every_related_members_confirmation_closes_it_in_the_last_batch() {
    let f = Fixture::new().await;
    f.officialized().await;
    f.revise_material().await;
    let now = f.version().await;
    let official = official_stream_id(f.topic);

    // A confirms: recorded, still open, one of two.
    let recording = Recording::new(f.store.clone());
    let request = f.request("  The memo change is cosmetic  ").await;
    let first = confirm_no_change_needed(
        &f.confirm_ports(&recording, f.store.as_ref()),
        &human(A),
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!((first.reconsideration, first.closed), (1, false));
    assert!(!first.cursor.is_empty());
    let batch = recording.last();
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version: now,
            },
            ExpectedStreamVersion {
                stream_id: official,
                version: 2,
            },
        ]
    );
    assert_eq!(batch.content_writes.len(), 1);
    assert_eq!(batch.content_writes[0].body, "The memo change is cosmetic");
    assert_eq!(batch.content_writes[0].reference.version, 1);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(A),
            command_type: "ConfirmNoChangeNeeded".into(),
            scope_marker: f.topic.to_string(),
            key: request.command_id,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        digest(f.topic, 1, now, "The memo change is cosmetic")
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":false}"#
    );
    assert_eq!(batch.events.len(), 1);
    let a_confirmation = &batch.events[0];
    assert_eq!(
        a_confirmation.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
            reconsideration: 1,
            topic_id: f.topic,
            topic_version: now,
            member: id(A),
            reason: batch.content_writes[0].reference.clone(),
        }))
    );
    assert_eq!(a_confirmation.header.stream_id, official);
    assert_eq!(a_confirmation.header.causation_id, request.command_id);
    assert_eq!(a_confirmation.header.correlation_id, request.command_id);
    assert_eq!(a_confirmation.header.actor, human(A).actor);
    let open = &f.content(C).await.reconsiderations[0];
    assert_eq!(open.status, ReconsiderationStatus::Open);
    assert_eq!(
        (
            open.tally.confirmed,
            open.tally.required,
            open.tally.too_few
        ),
        (1, 2, false)
    );
    assert_eq!(f.version().await, now, "a confirmation does not advance");

    // B confirms: the confirmation and the closure, in one batch.
    let request = f.request("Nothing in the decision moved").await;
    let second = confirm_no_change_needed(
        &f.confirm_ports(&recording, f.store.as_ref()),
        &human(B),
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!((second.reconsideration, second.closed), (1, true));
    let batch = recording.last();
    assert_eq!(declares(&batch, official), Some(3));
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":true}"#
    );
    assert_eq!(batch.events.len(), 2);
    let b_confirmation = &batch.events[0];
    assert_eq!(
        batch.events[1].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
            ReconsiderationClosed {
                reconsideration: 1,
                topic_id: f.topic,
                topic_version: now,
                confirmations: vec![
                    NoChangeConfirmation {
                        member: id(A),
                        confirmation_id: a_confirmation.header.event_id,
                    },
                    NoChangeConfirmation {
                        member: id(B),
                        confirmation_id: b_confirmation.header.event_id,
                    },
                ],
            }
        ))
    );
    for recorded in &batch.events {
        assert_eq!(recorded.header.stream_id, official);
        assert_eq!(recorded.header.causation_id, request.command_id);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    }

    // Official version 1 is current again, agreed at this topic version.
    let content = f.content(C).await;
    assert_eq!(content.agreement, OfficialAgreementState::Current);
    assert_eq!(content.records[0].closed_reconsideration, None);
    let closed = &content.reconsiderations[0];
    assert_eq!(
        closed.status,
        ReconsiderationStatus::NoChangeNeeded {
            topic_version: now,
            at_micros: batch.events[1].header.recorded_at,
        }
    );
    assert_eq!(
        closed
            .confirmations
            .iter()
            .map(|confirmation| (
                confirmation.name.as_str(),
                confirmation.reason.as_str(),
                confirmation.topic_version,
                confirmation.counts
            ))
            .collect::<BTreeSet<_>>(),
        [
            ("mina", "Nothing in the decision moved", now, true),
            ("zara", "The memo change is cosmetic", now, true),
        ]
        .into()
    );
    f.causeless().await;
    assert_eq!(
        f.content(C).await.agreement,
        OfficialAgreementState::NotCurrent {
            agreed_topic_version: now
        }
    );
    // A new cause opens reconsideration 2 from the closed topic version.
    f.revise_material().await;
    let openings = f.openings();
    assert_eq!(openings.len(), 2);
    assert_eq!(
        (
            openings[1].reconsideration,
            openings[1].agreed_topic_version
        ),
        (2, now)
    );
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_later_change_stops_earlier_confirmations_counting() {
    for recorded_cause in [true, false] {
        let f = Fixture::new().await;
        f.officialized().await;
        f.revise_material().await;
        let confirmed_at = f.version().await;
        assert!(!f.confirm_now(A, "Cosmetic change").await.unwrap().closed);
        if recorded_cause {
            f.revise_material().await;
        } else {
            f.causeless().await;
        }
        let now = f.version().await;
        let open = &f.content(C).await.reconsiderations[0];
        assert_eq!(open.status, ReconsiderationStatus::Open);
        assert_eq!((open.tally.confirmed, open.tally.required), (0, 2));
        assert_eq!(open.confirmations.len(), 1);
        assert_eq!(open.confirmations[0].topic_version, confirmed_at);
        assert!(!open.confirmations[0].counts);
        // B's confirmation at the new version alone does not close it.
        assert!(!f.confirm_now(B, "Still fine").await.unwrap().closed);
        // A confirms again at the new version: now it closes.
        assert!(f.confirm_now(A, "Still cosmetic").await.unwrap().closed);
        assert_eq!(
            f.content(C).await.reconsiderations[0].status,
            ReconsiderationStatus::NoChangeNeeded {
                topic_version: now,
                at_micros: f.official_stream().last().unwrap().header.recorded_at,
            },
            "recorded cause {recorded_cause}"
        );
        assert_causes_open_reconsideration(&f.store);
    }
}

#[tokio::test]
async fn a_single_related_member_records_a_confirmation_that_cannot_close() {
    let f = Fixture::new().await;
    f.officialized().await;
    f.revise_material().await;
    f.member(B, MembershipAction::Remove).await;
    let receipt = f.confirm_now(A, "Cosmetic change").await.unwrap();
    assert!(!receipt.closed);
    let open = &f.content(C).await.reconsiderations[0];
    assert_eq!(open.status, ReconsiderationStatus::Open);
    assert_eq!(
        (
            open.tally.confirmed,
            open.tally.required,
            open.tally.too_few
        ),
        (1, 1, true)
    );
    assert_eq!(
        f.content(C).await.agreement,
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: f.openings()[0].topic_version,
        }
    );
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn refused_confirmations_write_nothing() {
    let f = Fixture::new().await;
    f.officialized().await;

    // Nothing open yet.
    let before = f.store.event_count();
    assert_eq!(f.confirm_now(A, "No change").await, Err(invalid(NOT_OPEN)));
    assert_eq!(f.store.event_count(), before);
    f.revise_material().await;
    let now = f.version().await;
    let before = f.store.event_count();

    // A member who is not related, or not a member at all, or a topic that
    // does not exist.
    assert_eq!(
        f.confirm_now(C, "No change").await,
        Err(invalid(NOT_RELATED))
    );
    assert_eq!(
        f.confirm_now(OWNER, "No change").await,
        Err(invalid(NOT_RELATED))
    );
    let missing = ConfirmNoChangeRequest {
        topic_id: Uuid::from_u128(0xDEAD),
        ..f.request("No change").await
    };
    let outsider = f.confirm(OUTSIDER, f.request("No change").await).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    assert_eq!(f.confirm(A, missing).await, outsider);
    assert_eq!(
        confirm_no_change_needed(
            &f.confirm_ports(f.store.as_ref(), f.store.as_ref()),
            &principal("not-a-uuid".into(), ActorKind::Human),
            f.request("No change").await,
        )
        .await,
        outsider
    );

    // Stale versions and another reconsideration number.
    let stale = ConfirmNoChangeRequest {
        topic_version: now - 1,
        ..f.request("No change").await
    };
    assert_eq!(f.confirm(A, stale).await, Err(WorkbenchError::Conflict));
    let other = ConfirmNoChangeRequest {
        reconsideration: 2,
        ..f.request("No change").await
    };
    assert_eq!(f.confirm(A, other).await, Err(WorkbenchError::Conflict));

    // Reasons: empty, control characters and too long.
    for (reason, message) in [
        ("   ".to_string(), EMPTY_REASON),
        ("No\u{7}change".to_string(), CONTROL_REASON),
        ("x".repeat(1001), LONG_REASON),
    ] {
        assert_eq!(f.confirm_now(A, &reason).await, Err(invalid(message)));
    }
    assert_eq!(f.store.event_count(), before, "nothing written");

    // A multi-line reason is fine; the same person again at the same version
    // with another command is refused.
    assert!(
        !f.confirm_now(A, "Cosmetic change\nNothing else")
            .await
            .unwrap()
            .closed
    );
    let count = f.store.event_count();
    assert_eq!(f.confirm_now(A, "Again").await, Err(invalid(ALREADY)));
    assert_eq!(f.store.event_count(), count);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_non_human_principal_is_refused_before_any_port_call() {
    let f = Fixture::new().await;
    f.officialized().await;
    f.revise_material().await;
    let recording = Recording::new(f.store.clone());
    for kind in [ActorKind::Agent, ActorKind::System] {
        assert_eq!(
            confirm_no_change_needed(
                &f.confirm_ports(&recording, &recording),
                &principal(id(A).to_string(), kind),
                f.request("No change").await,
            )
            .await,
            Err(invalid(NOT_HUMAN))
        );
    }
    // Input validation also precedes every read and guard.
    assert_eq!(
        confirm_no_change_needed(
            &f.confirm_ports(&recording, &recording),
            &human(A),
            f.request("").await,
        )
        .await,
        Err(invalid(EMPTY_REASON))
    );
    assert_eq!(recording.calls(), 0);
    assert!(f.official_stream().iter().all(|recorded| !matches!(
        recorded.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(_))
    )));
}

#[tokio::test]
async fn a_replay_is_served_only_after_membership_and_relatedness_checks() {
    let f = Fixture::new().await;
    f.officialized().await;
    f.revise_material().await;
    let request = f.request("Cosmetic change").await;
    let first = f.confirm(A, request.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.confirm(A, request.clone()).await, Ok(first.clone()));
    assert_eq!(
        f.confirm(
            A,
            ConfirmNoChangeRequest {
                reason: "Another reason".into(),
                ..request.clone()
            }
        )
        .await,
        Err(WorkbenchError::Conflict),
        "the same command id with another request"
    );
    assert_eq!(f.store.event_count(), count);
    // Removed and admitted again: a member, no longer related.
    f.member(A, MembershipAction::Remove).await;
    f.member(A, MembershipAction::Admit).await;
    let count = f.store.event_count();
    assert_eq!(
        f.confirm(A, request.clone()).await,
        Err(invalid(NOT_RELATED))
    );
    f.member(A, MembershipAction::Remove).await;
    assert_eq!(f.confirm(A, request).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count + 1, "only the removal");
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_cause_judged_before_an_officialization_conflicts_then_opens() {
    let f = Arc::new(Fixture::new().await);
    f.propose(Vec::new()).await;
    f.agree_all().await;
    let command = f.command();
    let action = f.revision();
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_action = action.clone();
    let pending = tokio::spawn(async move {
        writer
            .workbench_with(
                writer.store.as_ref(),
                writer.store.clone(),
                OWNER,
                command,
                pending_action,
            )
            .await
    });
    hold.wait_held().await;
    assert_eq!(f.officialize(A).await.unwrap().official_version, 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count, "the cause is not committed");
    assert!(f.openings().is_empty());
    // The retry is judged again and opens in the cause's own batch.
    f.workbench_with(f.store.as_ref(), f.store.clone(), OWNER, command, action)
        .await
        .unwrap();
    let openings = f.openings();
    assert_eq!(openings.len(), 1);
    assert_eq!(openings[0].official_version, 1);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_confirmation_judged_before_another_one_conflicts_then_closes() {
    let f = Arc::new(Fixture::new().await);
    f.officialized().await;
    f.revise_material().await;
    let request = f.request("Cosmetic change").await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let first = request.clone();
    let pending = tokio::spawn(async move { writer.confirm(A, first).await });
    hold.wait_held().await;
    assert!(!f.confirm_now(B, "Nothing moved").await.unwrap().closed);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    // The same command judged again is the closing confirmation.
    assert!(f.confirm(A, request).await.unwrap().closed);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_confirmation_judged_before_a_cause_conflicts_and_stays_stale() {
    let f = Arc::new(Fixture::new().await);
    f.officialized().await;
    f.revise_material().await;
    let request = f.request("Cosmetic change").await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let first = request.clone();
    let pending = tokio::spawn(async move { writer.confirm(A, first).await });
    hold.wait_held().await;
    f.revise_material().await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert_eq!(f.confirm(A, request).await, Err(WorkbenchError::Conflict));
    assert!(!f.confirm_now(A, "Cosmetic change").await.unwrap().closed);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn reads_show_authorized_causes_and_confirmations_without_identifiers() {
    let f = Fixture::new().await;
    f.officialized().await;
    let agreed = f.version().await;
    f.revise_material().await;
    f.revise_material().await;
    let now = f.version().await;
    assert!(!f.confirm_now(A, "Cosmetic change").await.unwrap().closed);

    // Every current member reads the same reconsideration; only a related
    // member who has not confirmed may confirm.
    let content = f.content(C).await;
    assert_eq!(
        content.agreement,
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: agreed + 1,
        }
    );
    let view = &content.reconsiderations[0];
    assert_eq!(
        (
            view.number,
            view.official_version,
            view.official_event_id,
            view.agreed_topic_version,
            view.opened_topic_version
        ),
        (1, 1, f.official_event_id(1), agreed, agreed + 1)
    );
    assert_eq!(view.status, ReconsiderationStatus::Open);
    let texts: Vec<_> = view
        .causes
        .iter()
        .map(|cause| (cause.topic_version, cause.text.clone(), cause.opened))
        .collect();
    assert_eq!(
        texts,
        vec![
            (agreed + 1, Fixture::revision_text(1, agreed + 1), true),
            (agreed + 2, Fixture::revision_text(2, agreed + 2), false),
        ]
    );
    // The same authorized sentences the S-08 context change shows.
    let s08 = f.agreement_service().read(id(A), f.topic).await.unwrap();
    let reasons = s08.context_change.expect("context change").reasons;
    for (_, text, _) in &texts {
        assert!(reasons.contains(text), "{text} in {reasons:?}");
    }
    assert_eq!(view.confirmations.len(), 1);
    assert_eq!(view.confirmations[0].name, "zara");
    assert_eq!(view.confirmations[0].reason, "Cosmetic change");
    assert_eq!(view.confirmations[0].topic_version, now);
    assert!(view.confirmations[0].counts);
    for (viewer, may_confirm, confirmed) in [
        (OWNER, false, false),
        (A, false, true),
        (B, true, false),
        (C, false, false),
    ] {
        let mine = &f.content(viewer).await.reconsiderations[0];
        assert_eq!(
            (mine.viewer_may_confirm, mine.viewer_confirmed),
            (may_confirm, confirmed),
            "viewer {viewer}"
        );
        let (wire, _) = f
            .service()
            .read_reflected(id(viewer), f.topic)
            .await
            .unwrap();
        let json = serde_json::to_string(&wire).unwrap();
        assert!(!has_uuid(&json), "viewer {viewer}: {json}");
        assert!(!json.contains("SECRET-"), "viewer {viewer}");
        assert_eq!(wire.reconsiderations.len(), 1);
        assert_eq!(
            wire.agreement,
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: agreed + 1,
            })
        );
        // The S-08 detail read carries the open reconsideration; the plain
        // agreement read (attention's) does not.
        let (detail, _) = f
            .agreement_service()
            .read_reflected_with_premise_candidates(id(viewer), f.topic)
            .await
            .unwrap();
        assert_eq!(
            detail.reconsideration.map(|panel| panel.viewer_may_confirm),
            Some(may_confirm)
        );
        assert!(f
            .agreement_service()
            .read(id(viewer), f.topic)
            .await
            .unwrap()
            .reconsideration
            .is_none());
    }

    // A removed confirmer reads as a former member and no longer counts.
    f.member(A, MembershipAction::Remove).await;
    let view = &f.content(C).await.reconsiderations[0];
    assert_eq!(view.confirmations[0].name, FORMER);
    assert!(!view.confirmations[0].counts);
    assert_eq!((view.tally.confirmed, view.tally.required), (0, 1));
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn a_cause_hidden_from_the_viewer_reads_as_the_generic_reason() {
    let f = Fixture::new().await;
    let private = f
        .workbench(B, register_material(PRIVATE_TITLE, "Only me"))
        .await
        .unwrap();
    f.officialized().await;
    let agreed = f.version().await;
    // Injected: a topic advance whose carrier names B's Only-me material, in
    // a batch that also opens reconsideration.
    let cause = ChangeCause {
        kind: ChangeCauseKind::MaterialRevised,
        target: ChangeTarget::Material { id: private },
        event_id: Uuid::from_u128(0xF0F0),
    };
    f.raw(vec![
        (
            f.topic,
            DomainEvent::TopicContextAdvanced(ideapot_application::TopicContextAdvanced {
                schema_version: 1,
                topic_id: f.topic,
                material_id: Some(private),
                material_version: Some(2),
                cause: Some(cause.clone()),
                advanced_by: id(B),
            }),
        ),
        (
            official_stream_id(f.topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: f.topic,
                    decision_id: decision_stream_id(f.topic),
                    official_version: 1,
                    official_event_id: f.official_event_id(1),
                    agreed_topic_version: agreed,
                    topic_version: agreed + 1,
                    causes: vec![cause],
                },
            )),
        ),
    ])
    .await;
    for viewer in [OWNER, A, C] {
        let content = f.content(viewer).await;
        let causes = &content.reconsiderations[0].causes;
        assert_eq!(causes.len(), 1);
        assert_eq!(causes[0].text, GENERIC, "viewer {viewer}");
        assert!(causes[0].opened);
        let (wire, _) = f
            .service()
            .read_reflected(id(viewer), f.topic)
            .await
            .unwrap();
        let json = serde_json::to_string(&wire).unwrap();
        assert!(!json.contains(PRIVATE_TITLE), "viewer {viewer}");
        assert!(!has_uuid(&json), "viewer {viewer}");
    }
}

#[tokio::test]
async fn ledgers_from_before_reconsideration_open_nothing_retroactively() {
    let f = Fixture::new().await;
    f.officialized().await;
    let agreed = f.version().await;
    // A cause recorded before story 5.8: no opening beside it.
    f.raw(vec![(
        f.topic,
        DomainEvent::TopicContextAdvanced(ideapot_application::TopicContextAdvanced {
            schema_version: 1,
            topic_id: f.topic,
            material_id: Some(f.material),
            material_version: Some(2),
            cause: Some(ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material { id: f.material },
                event_id: Uuid::from_u128(0xF1F1),
            }),
            advanced_by: id(OWNER),
        }),
    )])
    .await;
    assert!(f.openings().is_empty());
    let content = f.content(C).await;
    assert_eq!(
        content.agreement,
        OfficialAgreementState::NotCurrent {
            agreed_topic_version: agreed
        }
    );
    assert!(content.reconsiderations.is_empty());
    assert!(f.reconsideration_items(A).await.is_empty());
    assert_eq!(f.confirm_now(A, "No change").await, Err(invalid(NOT_OPEN)));
    // A plain official read keeps its earlier wire keys without an opening.
    let (wire, _) = f.service().read_reflected(id(C), f.topic).await.unwrap();
    assert!(wire.reconsiderations.is_empty());
    assert!(!serde_json::to_string(&wire)
        .unwrap()
        .contains("\"reconsiderations\""));
}

#[tokio::test]
async fn officializing_and_registering_executions_still_succeed_while_open() {
    let f = Fixture::new().await;
    f.officialized().await;
    f.revise_material().await;
    assert_eq!(f.official_stream().len(), 2);
    let request = RegisterExecutionRequest {
        topic_id: f.topic,
        command_id: f.command(),
        official_version: 1,
        name: "Pilot rollout".into(),
        description: "Roll the pilot out to two teams".into(),
        assignee: "zara".into(),
        reversibility: Reversibility::Unclassified,
    };
    let recording = Recording::new(f.store.clone());
    register_execution(
        &TopicCommandPorts {
            commit: &recording,
            reads: f.store.as_ref(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(A),
        request,
    )
    .await
    .expect("registration declares the official stream at its version");
    let batch = recording.last();
    assert_eq!(declares(&batch, official_stream_id(f.topic)), Some(2));
    // Registered while reconsideration 1 of official version 1 is open: the
    // same batch halts it pending a joint judgment (story 5.9).
    let kinds: Vec<_> = batch
        .events
        .iter()
        .map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(_)) => "registered",
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) => {
                assert_eq!(
                    (
                        requested.round,
                        requested.reconsideration,
                        requested.official_version,
                        requested.effect
                    ),
                    (1, 1, 1, JudgmentRequestEffect::Halted)
                );
                "requested"
            }
            other => panic!("only execution events: {other:?}"),
        })
        .collect();
    assert_eq!(kinds, ["registered", "requested"]);
    f.agree_all().await;
    let mark = f.store.event_count();
    assert_eq!(f.officialize(A).await.unwrap().official_version, 2);
    assert_eq!(
        f.content(C).await.agreement,
        OfficialAgreementState::Current
    );
    // Officializing again closes the reconsideration but writes no execution
    // event: the halt stays until a joint judgment.
    assert!(!f.store.events()[mark..]
        .iter()
        .any(|recorded| matches!(recorded.event, DomainEvent::Execution(_))));
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn related_members_get_an_attention_item_until_they_confirm_or_state_again() {
    let f = Fixture::new().await;
    f.officialized().await;
    let agreed = f.version().await;
    f.revise_material().await;
    let now = f.version().await;
    for viewer in [OWNER, C] {
        assert!(
            f.reconsideration_items(viewer).await.is_empty(),
            "viewer {viewer}"
        );
    }
    let mut keys = Vec::new();
    for viewer in [A, B] {
        let items = f.reconsideration_items(viewer).await;
        assert_eq!(items.len(), 1, "viewer {viewer}");
        let item = &items[0];
        assert_eq!(
            item.reason,
            "Official version 1 is under reconsideration after a recorded change."
        );
        assert_eq!(
            item.impact,
            format!("It was agreed at Topic v{agreed}; the topic is now at Topic v{now}. It stays the official content until the decision is officialized again or every related member confirms that no change is needed.")
        );
        assert_eq!(
            item.action,
            "Review the causes, then confirm that no change is needed or state your position on the decision again."
        );
        assert_eq!(item.topic_id, f.topic);
        assert!(!has_uuid(&item.item_key));
        keys.push(item.item_key.clone());
    }

    // A confirms: A's item ends, B's stays.
    assert!(!f.confirm_now(A, "Cosmetic change").await.unwrap().closed);
    assert!(f.reconsideration_items(A).await.is_empty());
    assert_eq!(f.reconsideration_items(B).await.len(), 1);
    // B states a position again on the current wording at this version.
    f.align(B).await;
    f.state(B, "Hold").await;
    assert!(f.reconsideration_items(B).await.is_empty());

    // A new cause: both have the item again, under a new key.
    f.revise_material().await;
    for (viewer, key) in [A, B].into_iter().zip(&keys) {
        let items = f.reconsideration_items(viewer).await;
        assert_eq!(items.len(), 1, "viewer {viewer}");
        assert_ne!(&items[0].item_key, key, "viewer {viewer}");
    }
    // Closed: nobody has it.
    assert!(!f.confirm_now(A, "Cosmetic change").await.unwrap().closed);
    assert!(f.confirm_now(B, "Still fine").await.unwrap().closed);
    for viewer in [OWNER, A, B, C] {
        assert!(f.reconsideration_items(viewer).await.is_empty());
    }
    assert_causes_open_reconsideration(&f.store);
}

fn sequenced(position: u64, stream: Uuid, event: DomainEvent) -> SequencedEvent {
    SequencedEvent {
        cursor: LedgerPosition(position),
        stream_version: position,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(u128::from(position)),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                recorded_at: 0,
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(1).to_string(),
                },
                stream_id: stream,
                payload: canonicalize(&event),
            },
            event,
        },
    }
}

#[tokio::test]
async fn reconsideration_events_notify_current_members_only_with_agreement() {
    let owner = Uuid::from_u128(1);
    let related = Uuid::from_u128(2);
    let consultant = Uuid::from_u128(3);
    let outsider = Uuid::from_u128(4);
    let topic = Uuid::from_u128(100);
    let other_topic = Uuid::from_u128(101);
    let reason = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let opened = |topic_id: Uuid| {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
            ReconsiderationOpened {
                reconsideration: 1,
                topic_id,
                decision_id: decision_stream_id(topic_id),
                official_version: 1,
                official_event_id: Uuid::from_u128(800),
                agreed_topic_version: 4,
                topic_version: 5,
                causes: vec![ChangeCause {
                    kind: ChangeCauseKind::MaterialRevised,
                    target: ChangeTarget::Material {
                        id: Uuid::from_u128(801),
                    },
                    event_id: Uuid::from_u128(802),
                }],
            },
        ))
    };
    let page = vec![
        sequenced(1, official_stream_id(topic), opened(topic)),
        sequenced(
            2,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(
                NoChangeConfirmed {
                    reconsideration: 1,
                    topic_id: topic,
                    topic_version: 5,
                    member: owner,
                    reason: reason.clone(),
                },
            )),
        ),
        sequenced(
            3,
            official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
                ReconsiderationClosed {
                    reconsideration: 1,
                    topic_id: topic,
                    topic_version: 5,
                    confirmations: vec![
                        NoChangeConfirmation {
                            member: owner,
                            confirmation_id: Uuid::from_u128(2),
                        },
                        NoChangeConfirmation {
                            member: related,
                            confirmation_id: Uuid::from_u128(803),
                        },
                    ],
                },
            )),
        ),
        // A topic nobody here belongs to.
        sequenced(4, official_stream_id(other_topic), opened(other_topic)),
    ];
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        topic,
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: topic,
                    members: [owner, related, consultant].into(),
                    related: [owner, related].into(),
                    version: 5,
                },
                authorization_position: LedgerPosition(4),
            },
            events: page[..3]
                .iter()
                .map(|event| event.recorded.clone())
                .collect(),
            handles: Default::default(),
            artifact_streams: Default::default(),
        },
    );
    let access = AccessService::new(reads.clone());
    let told = vec![
        Some((N::Agreement, topic)),
        Some((N::Agreement, topic)),
        Some((N::Agreement, topic)),
        None,
    ];
    // Related or not, every current member is told only that S-08 changed.
    for member in [owner, related, consultant] {
        assert_eq!(
            access.notifications(member, &page).await.unwrap(),
            told,
            "{member}"
        );
    }
    assert_eq!(
        access.notifications(outsider, &page).await.unwrap(),
        vec![None, None, None, None]
    );
    // Judged on the facts at delivery: a removed member gets nothing.
    reads
        .topics
        .lock()
        .get_mut(&topic)
        .unwrap()
        .access
        .facts
        .members
        .remove(&related);
    assert_eq!(
        access.notifications(related, &page).await.unwrap(),
        vec![None, None, None, None]
    );
    assert_eq!(access.notifications(consultant, &page).await.unwrap(), told);
}

impl Fixture {
    /// `who` judges participation objection 1 at `version` through `commit`;
    /// the objection's version after the commit.
    async fn judge_scope(&self, commit: &dyn CommitPort, who: u128, version: u64) -> u64 {
        ideapot_application::judge_scope_objection(
            &ideapot_application::TopicCommandPorts {
                commit,
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            ideapot_application::JudgeScopeObjectionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                objection: 1,
                version,
                judgment: ideapot_application::ScopeJudgment::Accept,
                reason: "Yuna runs the pilot scripts".into(),
            },
        )
        .await
        .expect("participation judgment")
        .version
    }
}

/// Story 5.10 as the second caller of the reaction: the last Accept that
/// accepts a participation objection relates the objector and records the
/// participation cause, and in that batch opens reconsideration exactly when
/// there is an official record; the new related member is then required for
/// "no change needed".
#[tokio::test]
async fn a_participation_acceptance_opens_reconsideration_in_its_own_batch() {
    use ideapot_application::{ScopeObjectionEvent as S, ScopeOutcome};
    for official in [true, false] {
        let f = Fixture::new().await;
        f.propose(Vec::new()).await;
        f.agree_all().await;
        if official {
            assert_eq!(f.officialize(A).await.unwrap().official_version, 1);
        }
        let objections = ideapot_application::scope_objection_stream_id(f.topic);
        ideapot_application::raise_scope_objection(
            &ideapot_application::TopicCommandPorts {
                commit: f.store.as_ref(),
                reads: f.store.as_ref(),
                ids: &f.ids,
                clock: f.clock.as_ref(),
            },
            &human(C),
            ideapot_application::RaiseScopeObjectionRequest {
                topic_id: f.topic,
                command_id: f.command(),
                impact: "My team runs the pilot".into(),
                reason: "I operate the pilot scripts".into(),
            },
        )
        .await
        .expect("participation objection");
        let mut version = 2;
        for judge in [OWNER, A] {
            version = f.judge_scope(f.store.as_ref(), judge, version).await;
        }
        // Raising and judging never advance the topic or open anything.
        assert!(f.openings().is_empty());
        let s1 = f.snapshot().await;
        let s1_version = s1.access.facts.version;
        let recording = Recording::new(f.store.clone());
        f.judge_scope(&recording, B, version).await;
        let batch = recording.last();
        assert!(batch.topic_guard.is_none(), "official {official}");
        let mut expected = std::collections::BTreeMap::from([
            (f.topic, s1_version),
            (objections, version),
            (official_stream_id(f.topic), u64::from(official)),
        ]);
        if official {
            expected.insert(execution_stream_id(f.topic), 0);
        }
        assert_eq!(declarations(&batch), expected, "official {official}");
        let resolved = &batch.events[1];
        assert!(matches!(
            &resolved.event,
            DomainEvent::ScopeObjection(S::ScopeObjectionResolved(event))
                if event.outcome == ScopeOutcome::Accepted
        ));
        let reaction = &batch.events[2..4];
        assert!(matches!(
            &reaction[0].event,
            DomainEvent::TopicMemberRelated(event) if event.member_id == id(C)
        ));
        let causes = batch_causes(reaction);
        assert_eq!(
            causes
                .iter()
                .map(|cause| (cause.kind, cause.event_id))
                .collect::<Vec<_>>(),
            [(
                ChangeCauseKind::ParticipationScopeAccepted,
                resolved.header.event_id
            )],
            "official {official}"
        );
        assert_eq!(f.version().await, s1_version + 2);
        assert_causes_open_reconsideration(&f.store);
        if !official {
            assert_eq!(batch.events.len(), 4);
            assert!(!batch.events.iter().any(is_reconsideration));
            assert!(f.official_stream().is_empty());
            continue;
        }
        assert_eq!(batch.events.len(), 5);
        let opening = &batch.events[4];
        assert_eq!(
            opening.event,
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: f.topic,
                    decision_id: decision_stream_id(f.topic),
                    official_version: 1,
                    official_event_id: f.official_event_id(1),
                    agreed_topic_version: s1_version,
                    topic_version: s1_version + 2,
                    causes,
                }
            ))
        );
        assert_eq!(opening.header.stream_id, official_stream_id(f.topic));
        assert_eq!(opening.header.causation_id, resolved.header.event_id);
        assert_eq!(f.official_stream().last(), Some(opening));

        // Every member reads the participation sentence as the opening cause.
        let sentence = format!(
            "Participation scope changed: yuna became a related member at Topic v{} after participation objection 1 was accepted.",
            s1_version + 2
        );
        for viewer in [OWNER, A, B, C] {
            let content = f.content(viewer).await;
            assert_eq!(
                content.reconsiderations[0]
                    .causes
                    .iter()
                    .map(|cause| (cause.topic_version, cause.text.as_str(), cause.opened))
                    .collect::<Vec<_>>(),
                [(s1_version + 2, sentence.as_str(), true)],
                "viewer {viewer}"
            );
        }

        // The earlier related members alone no longer close it: the new
        // related member must confirm too.
        for member in [A, B] {
            assert!(
                !f.confirm_now(member, "Nothing changed")
                    .await
                    .unwrap()
                    .closed
            );
        }
        assert!(
            f.confirm_now(C, "Nothing changed for me")
                .await
                .unwrap()
                .closed
        );
        assert_causes_open_reconsideration(&f.store);
    }
}
