// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Participation-scope objections against the in-memory ledger: a current
//! member who is not a related member objects on the topic's one objection
//! stream (counting as their own Accept) without moving the topic version;
//! the topic owner, the objector and every current related member judge it;
//! only the commit after which every current required party's latest
//! judgment is the same records the outcome. An acceptance relates the
//! objector, advances the topic context with the `ParticipationScopeAccepted`
//! cause and takes the reconsideration reaction (opening and execution
//! freeze) in the same batch. Batches declare exactly the topic and objection
//! streams (plus every reaction stream) with no topic-wide guard; the person
//! check and input validation make no port call; replays are served only
//! after the membership and permission checks; and every read names current
//! members only and carries no identifiers.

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
    canonicalize, execution_stream_id, handle_agreement, handle_membership, handle_open_topic,
    handle_understanding, official_stream_id, officialize_decision,
    ports::topic::TopicListSnapshot,
    register_execution,
    services::scope_objection::{
        fold_scope_objections, judge_scope_objection, participation_scope_view,
        raise_scope_objection, JudgeScopeObjectionRequest, RaiseScopeObjectionRequest,
        ScopeObjectionReceipt,
    },
    testkit::{
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, AttentionReadPorts, AttentionService, ChangeCause,
    ChangeCauseKind, ChangeTarget, ClockPort, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ContentRef, ContentStorePort, DomainEvent, EventHeader, ExecutionEvent,
    ExecutionService, ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord,
    ImpactReviewService, LedgerPosition, MembershipAction, MembershipRequest,
    OfficialContentService, OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal,
    ReconsiderationEvent, RecordedDomainEvent, RegisterExecutionRequest, Reversibility,
    TopicAgreementService, TopicCommandPorts, TopicContextAdvanced, TopicListItem, TopicListPort,
    TopicMemberRemoved, TopicUnderstandingService, TopicWorkbenchService, UnderstandingReads, Uuid,
    WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::topic::scope_objection::{
    scope_objection_stream_id, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionEvent,
    ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved, ScopeOutcome,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AttentionCategoryWire, AttentionItemWire, AttentionScreenWire, ExecutionStateWire,
    ImpactCauseKindWire, ImpactReviewWire, ParticipationScopeWire, RelatedMemberWire,
    ScopeJudgmentWire, ScopeObjectionStatusWire, ScopeObjectionWire, ScopeOutcomeWire,
    ScopePendingWire,
};
use parking_lot::Mutex;

use ScopeJudgment::{Accept, Reject};

/// Topic owner `owner`, related unless a test says otherwise.
const OWNER: u128 = 1;
/// Related member `mina`.
const B: u128 = 2;
/// Member `yuna`, not related: the objector.
const C: u128 = 3;
/// Member `dara`, not related.
const D: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, B, C, D];

const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const ALREADY_RELATED: MessageCodeWire = MessageCodeWire::ScopeAlreadyRelated;
const ALREADY_OPEN: MessageCodeWire = MessageCodeWire::ScopeObjectionOpen;
const NO_SUCH: MessageCodeWire = MessageCodeWire::NotFound;
const NOT_PARTY: MessageCodeWire = MessageCodeWire::ScopeNotParty;
const RESOLVED: MessageCodeWire = MessageCodeWire::ScopeObjectionDecided;
const SUPERSEDED: MessageCodeWire = MessageCodeWire::ScopeObjectionSuperseded;
const IMPACT_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ObjectionImpact,
};
const IMPACT_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ObjectionImpact,
};
const IMPACT_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ObjectionImpact,
    limit: 1000,
};
const REASON_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ObjectionParticipationReason,
};
const REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ObjectionParticipationReason,
};
const REASON_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ObjectionParticipationReason,
    limit: 1000,
};
const JUDGE_REASON_CONTROL: MessageCodeWire = MessageCodeWire::ControlCharacters {
    field: RefusalFieldWire::ObjectionJudgeReason,
};
const JUDGE_REASON_LONG: MessageCodeWire = MessageCodeWire::TooLong {
    field: RefusalFieldWire::ObjectionJudgeReason,
    limit: 1000,
};
const JUDGMENT_EMPTY: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ObjectionJudgeReason,
};
const FORMER: &str = "a former member";

const IMPACT: &str = "My team runs the pilot rollout";
const REASON: &str = "I operate the rollout scripts";
const JUDGMENT_REASON: &str = "Pilot needs operators";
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

fn handle_of(member: u128) -> &'static str {
    match member {
        OWNER => "owner",
        B => "mina",
        C => "yuna",
        D => "dara",
        _ => "ghost",
    }
}

fn related_reason(member: u128) -> String {
    format!("{} takes part in the pilot", handle_of(member))
}

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn raise_digest(topic: Uuid, impact: &str, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"scope-objection-raise-v1");
    hasher.update(topic.as_bytes());
    lp(&mut hasher, impact);
    lp(&mut hasher, reason);
    hasher.finalize().into()
}

fn judge_digest(topic: Uuid, objection: u64, version: u64, judgment: u8, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"scope-objection-judgment-v1");
    hasher.update(topic.as_bytes());
    hasher.update(objection.to_be_bytes());
    hasher.update(version.to_be_bytes());
    hasher.update([judgment]);
    lp(&mut hasher, reason);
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

fn declarations(batch: &CommitBatch) -> BTreeMap<Uuid, u64> {
    batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect()
}

fn scope_event(recorded: &RecordedDomainEvent) -> &ScopeObjectionEvent {
    match &recorded.event {
        DomainEvent::ScopeObjection(event) => event,
        other => panic!("not a participation objection event: {other:?}"),
    }
}

/// The read with every viewer-specific flag cleared.
fn without_flags(mut scope: ParticipationScopeWire) -> ParticipationScopeWire {
    scope.viewer_may_raise = false;
    scope.viewer_open_objection = None;
    for objection in &mut scope.objections {
        objection.viewer_may_judge = false;
    }
    scope
}

fn party_handles(objection: &ScopeObjectionWire) -> Vec<&str> {
    objection
        .parties
        .iter()
        .map(|party| party.handle.as_str())
        .collect()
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

/// Delegates to the store, counting every port call (snapshots apart) and
/// keeping each batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    calls: AtomicUsize,
    snapshots: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

impl Recording {
    fn new(store: Arc<MemoryCommitPort>) -> Self {
        Self {
            store,
            calls: AtomicUsize::new(0),
            snapshots: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
        }
    }

    fn ports<'a>(&'a self, f: &'a Fixture) -> TopicCommandPorts<'a> {
        TopicCommandPorts {
            commit: self,
            reads: self,
            ids: &f.ids,
            clock: f.clock.as_ref(),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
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

/// The owner opens the topic and admits B, C and D; the members in
/// `related` are related with their own reason; the first related member
/// poses a key question for understanding checks.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    base: u128,
    topic: Uuid,
    question: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    /// The owner and B related, C and D not.
    async fn new() -> Self {
        Self::in_store(Arc::new(MemoryCommitPort::default()), 0, &[OWNER, B]).await
    }

    /// As `new`, with official version 1 agreed by the owner and B.
    async fn official() -> Self {
        let f = Self::new().await;
        f.propose().await;
        f.agree(&[OWNER, B]).await;
        assert_eq!(f.officialize(B).await.unwrap(), 1);
        f
    }

    async fn in_store(store: Arc<MemoryCommitPort>, lane: u64, related: &[u128]) -> Self {
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000 + lane * 10_000_000, 1_000 + lane * 10_000_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            base: 0xC0DE_0000 + u128::from(lane) * 0x100_0000,
            topic: Uuid::nil(),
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
        for member in [B, C, D] {
            f.member(member, MembershipAction::Admit).await;
        }
        for member in related {
            f.relate(*member).await;
        }
        if let Some(first) = related.first() {
            f.question = f
                .understand(
                    *first,
                    UnderstandingActionWire::PoseKeyQuestion {
                        question: "What does the pilot change?".into(),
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

    async fn relate(&self, member: u128) {
        self.member(
            member,
            MembershipAction::Relate {
                reason: related_reason(member),
            },
        )
        .await;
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
                    answer: "Alignment answer".into(),
                    meaning_unclear: false,
                }],
                reason: "Alignment reason".into(),
                personal: None,
            },
        )
        .await;
    }

    /// The owner poses another key question: a causeless topic advance.
    async fn advance(&self) {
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

    /// B proposes wording v1.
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

    /// Each member checks their understanding and agrees to wording v1 at
    /// the current topic version.
    async fn agree(&self, members: &[u128]) {
        for member in members {
            self.align(*member).await;
        }
        for member in members {
            let action = AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version: 1,
                position: "Agree".into(),
                reason: "Agreement reason".into(),
                audience: "RelatedMembers".into(),
            };
            self.agreement(*member, action).await;
        }
    }

    async fn officialize(&self, who: u128) -> Result<u64, WorkbenchError> {
        officialize_decision(
            &TopicCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: 1,
            },
        )
        .await
        .map(|receipt| receipt.official_version)
    }

    /// B registers an irreversible execution of official version 1.
    async fn register_irreversible(&self) {
        register_execution(
            &TopicCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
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

    async fn related(&self) -> BTreeSet<Uuid> {
        self.snapshot().await.access.facts.related
    }

    fn scope_stream(&self) -> Uuid {
        scope_objection_stream_id(self.topic)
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

    fn resolutions(&self) -> Vec<ScopeObjectionResolved> {
        self.events_on(self.scope_stream())
            .iter()
            .filter_map(|recorded| match scope_event(recorded) {
                ScopeObjectionEvent::ScopeObjectionResolved(resolved) => Some(resolved.clone()),
                _ => None,
            })
            .collect()
    }

    fn raised(&self, objection: u64) -> ScopeObjectionRaised {
        self.events_on(self.scope_stream())
            .iter()
            .find_map(|recorded| match scope_event(recorded) {
                ScopeObjectionEvent::ScopeObjectionRaised(raised)
                    if raised.objection == objection =>
                {
                    Some(raised.clone())
                }
                _ => None,
            })
            .expect("raised objection")
    }

    /// The header id of `who`'s latest judgment on `objection`.
    fn latest_judgment(&self, who: u128, objection: u64) -> Uuid {
        self.events_on(self.scope_stream())
            .iter()
            .rev()
            .find_map(|recorded| match scope_event(recorded) {
                ScopeObjectionEvent::ScopeObjectionJudged(judged)
                    if judged.party == id(who) && judged.objection == objection =>
                {
                    Some(recorded.header.event_id)
                }
                _ => None,
            })
            .expect("judgment")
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

    fn official_records(&self) -> usize {
        self.events_on(official_stream_id(self.topic))
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
            .count()
    }

    async fn objection_version(&self, objection: u64) -> u64 {
        fold_scope_objections(&self.snapshot().await)
            .unwrap()
            .record(objection)
            .map_or(0, |record| record.version)
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    fn raise_request(&self, impact: &str, reason: &str) -> RaiseScopeObjectionRequest {
        RaiseScopeObjectionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            impact: impact.into(),
            reason: reason.into(),
        }
    }

    async fn raise_as(
        &self,
        who: &Principal,
        request: RaiseScopeObjectionRequest,
    ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        raise_scope_objection(&self.ports(), who, request).await
    }

    async fn raise(
        &self,
        who: u128,
        request: RaiseScopeObjectionRequest,
    ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        self.raise_as(&human(who), request).await
    }

    async fn raise_now(&self, who: u128) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        let request = self.raise_request(IMPACT, REASON);
        self.raise(who, request).await
    }

    /// A judgment at the objection's current version.
    async fn judge_request(
        &self,
        objection: u64,
        judgment: ScopeJudgment,
        reason: &str,
    ) -> JudgeScopeObjectionRequest {
        JudgeScopeObjectionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            objection,
            version: self.objection_version(objection).await,
            judgment,
            reason: reason.into(),
        }
    }

    async fn judge_as(
        &self,
        who: &Principal,
        request: JudgeScopeObjectionRequest,
    ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        judge_scope_objection(&self.ports(), who, request).await
    }

    async fn judge(
        &self,
        who: u128,
        request: JudgeScopeObjectionRequest,
    ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        self.judge_as(&human(who), request).await
    }

    async fn judge_now(
        &self,
        who: u128,
        objection: u64,
        judgment: ScopeJudgment,
    ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
        let request = self
            .judge_request(objection, judgment, JUDGMENT_REASON)
            .await;
        self.judge(who, request).await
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
            .expect("impact review")
            .0
    }

    async fn scope(&self, viewer: u128) -> ParticipationScopeWire {
        self.review(viewer).await.scope
    }

    async fn objection(&self, viewer: u128, objection: u64) -> ScopeObjectionWire {
        self.scope(viewer)
            .await
            .objections
            .into_iter()
            .find(|read| read.objection == objection)
            .expect("objection read")
    }

    /// The viewer's participation-objection attention items.
    async fn scope_items(&self, viewer: u128) -> Vec<AttentionItemWire> {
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
        .filter(|item| {
            item.reason
                .to_lowercase()
                .contains("participation objection")
        })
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

    /// Commits `entries` as one raw batch at the current stream heads.
    async fn raw(&self, entries: Vec<(Uuid, DomainEvent)>) {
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
                        version: self.stream_version(*stream),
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

    /// C raises objection 1, the owner accepts, B rejects and then accepts:
    /// the acceptance. Returns the topic version it was judged at.
    async fn accept_all(&self) -> u64 {
        self.raise_now(C).await.unwrap();
        self.judge_now(OWNER, 1, Accept).await.unwrap();
        self.judge_now(B, 1, Reject).await.unwrap();
        let judged_at = self.version().await;
        let receipt = self.judge_now(B, 1, Accept).await.unwrap();
        assert_eq!(receipt.outcome, Some(ScopeOutcome::Accepted));
        judged_at
    }
}

#[tokio::test]
async fn raising_records_the_objection_and_the_objectors_accept_on_the_objection_stream() {
    let f = Fixture::new().await;
    let version = f.version().await;
    let topic_events = f.events_on(f.topic).len();
    let recording = Recording::new(f.store.clone());
    let command = f.command();
    let receipt = raise_scope_objection(
        &recording.ports(&f),
        &human(C),
        RaiseScopeObjectionRequest {
            topic_id: f.topic,
            command_id: command,
            impact: format!("  {IMPACT}\n"),
            reason: format!("\n{REASON}  "),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (receipt.objection, receipt.version, receipt.outcome),
        (1, 2, None)
    );
    assert!(!receipt.cursor.is_empty());
    assert_eq!(
        recording.calls(),
        4,
        "one guard, one snapshot, one replay lookup, one commit"
    );
    assert_eq!(recording.snapshots.load(Ordering::SeqCst), 1);

    let batch = recording.batch();
    assert!(batch.topic_guard.is_none(), "no topic-wide guard");
    let stream = f.scope_stream();
    assert_eq!(
        declarations(&batch),
        BTreeMap::from([(f.topic, version), (stream, 0)])
    );
    assert_eq!(batch.events.len(), 2);
    let ScopeObjectionEvent::ScopeObjectionRaised(raised) = scope_event(&batch.events[0]).clone()
    else {
        panic!("the raise comes first");
    };
    assert_eq!(
        raised,
        ScopeObjectionRaised {
            objection: 1,
            objection_id: raised.objection_id,
            topic_id: f.topic,
            topic_version: version,
            objector: id(C),
            impact: raised.impact.clone(),
            reason: raised.reason.clone(),
        }
    );
    assert_ne!(raised.impact, raised.reason);
    assert_eq!((raised.impact.version, raised.reason.version), (1, 1));
    // Raising is the objector's own Accept with the participation reason.
    assert_eq!(
        scope_event(&batch.events[1]),
        &ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
            objection: 1,
            topic_id: f.topic,
            topic_version: version,
            party: id(C),
            judgment: Accept,
            reason: raised.reason.clone(),
        })
    );
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.as_str()))
        .collect();
    assert_eq!(
        writes,
        vec![
            (raised.impact.clone(), IMPACT),
            (raised.reason.clone(), REASON)
        ],
        "trimmed bodies, one per new reference"
    );
    let raised_header = &batch.events[0].header;
    let judged_header = &batch.events[1].header;
    assert_eq!(raised_header.causation_id, command);
    assert_eq!(judged_header.causation_id, raised_header.event_id);
    for header in [raised_header, judged_header] {
        assert_eq!(header.stream_id, stream);
        assert_eq!(header.correlation_id, command);
        assert_eq!(header.actor, human(C).actor);
        assert_eq!(header.recorded_at, f.clock.now_micros());
        assert_eq!(header.schema_version, 1);
    }
    assert_eq!(
        batch.idempotency.key,
        key(C, "RaiseScopeObjection", f.topic, command)
    );
    assert_eq!(
        batch.idempotency.request_digest,
        raise_digest(f.topic, IMPACT, REASON)
    );

    // The topic stream and version are untouched.
    assert_eq!(f.version().await, version);
    assert_eq!(f.events_on(f.topic).len(), topic_events);
    let read = f.objection(D, 1).await;
    assert_eq!(
        (read.status, read.pending, read.stated, read.required),
        (ScopeObjectionStatusWire::Reviewing, None, 1, 3)
    );
    assert_eq!(
        (
            read.version,
            read.objector.as_str(),
            read.raised_topic_version
        ),
        (2, "yuna", version)
    );
    assert_eq!(
        (read.impact.as_str(), read.reason.as_str()),
        (IMPACT, REASON)
    );
    assert_eq!(read.raised_at_micros, f.clock.now_micros());
    assert!(read.resolution.is_none());
}

#[tokio::test]
async fn refused_raises_write_nothing_and_a_non_member_reads_like_a_missing_topic() {
    let f = Fixture::new().await;
    let count = f.store.event_count();
    for related in [OWNER, B] {
        assert_eq!(
            f.raise_now(related).await,
            Err(invalid(ALREADY_RELATED)),
            "{related}"
        );
    }
    let outsider = f.raise_now(OUTSIDER).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    let mut missing = f.raise_request(IMPACT, REASON);
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.raise(C, missing).await, outsider);
    let unparsable = principal("not-a-uuid".into(), ActorKind::Human);
    let request = f.raise_request(IMPACT, REASON);
    assert_eq!(f.raise_as(&unparsable, request).await, outsider);
    assert_eq!(f.store.event_count(), count);

    f.raise_now(C).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.raise_now(C).await, Err(invalid(ALREADY_OPEN)));
    assert_eq!(f.store.event_count(), count);

    // Judgments: a non-member, a missing topic and an unparsable id alike.
    let outsider = f.judge_now(OUTSIDER, 1, Accept).await;
    assert_eq!(outsider, Err(WorkbenchError::NotFound));
    let mut missing = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    missing.topic_id = Uuid::from_u128(0xDEAD_BEEF);
    assert_eq!(f.judge(OWNER, missing).await, outsider);
    let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    assert_eq!(f.judge_as(&unparsable, request).await, outsider);
    // A non-member cannot even learn an objection number does not exist.
    assert_eq!(f.judge_now(OUTSIDER, 9, Accept).await, outsider);
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn people_only_and_invalid_input_make_no_port_call() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    let count = f.store.event_count();
    let recording = Recording::new(f.store.clone());
    for kind in [ActorKind::Agent, ActorKind::System] {
        let ai = principal(id(D).to_string(), kind.clone());
        assert_eq!(
            raise_scope_objection(&recording.ports(&f), &ai, f.raise_request(IMPACT, REASON)).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
        let ai = principal(id(OWNER).to_string(), kind.clone());
        let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
        assert_eq!(
            judge_scope_objection(&recording.ports(&f), &ai, request).await,
            Err(invalid(NOT_HUMAN)),
            "{kind:?}"
        );
    }
    let long = "x".repeat(1001);
    for (impact, reason, message) in [
        ("", REASON, IMPACT_EMPTY),
        (" \n\t ", REASON, IMPACT_EMPTY),
        ("a\u{7}b", REASON, IMPACT_CONTROL),
        (long.as_str(), REASON, IMPACT_LONG),
        (IMPACT, "", REASON_EMPTY),
        (IMPACT, "r\u{1b}[0m", REASON_CONTROL),
        (IMPACT, long.as_str(), REASON_LONG),
        // The impact is judged first.
        ("", "", IMPACT_EMPTY),
    ] {
        assert_eq!(
            raise_scope_objection(
                &recording.ports(&f),
                &human(D),
                f.raise_request(impact, reason)
            )
            .await,
            Err(invalid(message)),
            "{impact:?} / {reason:?}"
        );
    }
    for (reason, message) in [
        ("", JUDGMENT_EMPTY),
        ("   ", JUDGMENT_EMPTY),
        ("bad\u{0}", JUDGE_REASON_CONTROL),
        (long.as_str(), JUDGE_REASON_LONG),
    ] {
        let request = f.judge_request(1, Accept, reason).await;
        assert_eq!(
            judge_scope_objection(&recording.ports(&f), &human(OWNER), request).await,
            Err(invalid(message)),
            "{reason:?}"
        );
    }
    assert_eq!(recording.calls(), 0, "no guard, read or write");
    assert_eq!(f.store.event_count(), count);

    // 1000 characters with line breaks are accepted, stored trimmed.
    let impact = format!("  {}\n{}  ", "i".repeat(499), "j".repeat(500));
    let receipt = f
        .raise(D, f.raise_request(&impact, "Line one\nLine two"))
        .await
        .unwrap();
    assert_eq!(receipt.objection, 2);
    let read = f.objection(D, 2).await;
    assert_eq!(read.impact, impact.trim());
    assert_eq!(read.reason, "Line one\nLine two");
}

#[tokio::test]
async fn missing_and_differing_judgments_leave_the_scope_unchanged() {
    let f = Fixture::official().await;
    let version = f.version().await;
    let related = f.related().await;
    f.raise_now(C).await.unwrap();

    let receipt = f.judge_now(OWNER, 1, Accept).await.unwrap();
    assert_eq!(
        (receipt.objection, receipt.version, receipt.outcome),
        (1, 3, None)
    );
    let read = f.objection(D, 1).await;
    assert_eq!(
        (read.status, read.pending, read.stated, read.required),
        (
            ScopeObjectionStatusWire::Unresolved,
            Some(ScopePendingWire::Missing),
            2,
            3
        )
    );

    let receipt = f.judge_now(B, 1, Reject).await.unwrap();
    assert_eq!((receipt.version, receipt.outcome), (4, None));
    let read = f.objection(D, 1).await;
    assert_eq!(
        (read.status, read.pending, read.stated, read.required),
        (
            ScopeObjectionStatusWire::Unresolved,
            Some(ScopePendingWire::Differ),
            3,
            3
        )
    );

    // Nothing but the objection stream moved.
    assert_eq!(f.version().await, version);
    assert_eq!(f.related().await, related);
    assert!(f.resolutions().is_empty());
    assert_eq!(f.openings(), 0);
    assert_eq!(f.official_records(), 1);
}

#[tokio::test]
async fn every_party_accepting_relates_the_objector_and_reacts_in_the_same_batch() {
    let f = Fixture::official().await;
    f.register_irreversible().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    f.judge_now(B, 1, Reject).await.unwrap();
    let version = f.version().await;
    let scope = f.scope_stream();
    let official = official_stream_id(f.topic);
    let execution = execution_stream_id(f.topic);
    let official_version = f.stream_version(official);
    let execution_version = f.stream_version(execution);
    let raised = f.raised(1);
    let owner_judgment = f.latest_judgment(OWNER, 1);
    let objector_judgment = f.latest_judgment(C, 1);

    let recording = Recording::new(f.store.clone());
    // B changes their judgment: every required party now accepts.
    let request = f.judge_request(1, Accept, "Operators are affected").await;
    let command = request.command_id;
    assert_eq!(request.version, 4);
    let receipt = judge_scope_objection(&recording.ports(&f), &human(B), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.objection, receipt.version, receipt.outcome),
        (1, 6, Some(ScopeOutcome::Accepted))
    );
    assert_eq!(
        recording.snapshots.load(Ordering::SeqCst),
        1,
        "one snapshot"
    );

    let batch = recording.batch();
    assert!(batch.topic_guard.is_none(), "no topic-wide guard");
    assert_eq!(
        declarations(&batch),
        BTreeMap::from([
            (f.topic, version),
            (scope, 4),
            (official, official_version),
            (execution, execution_version),
        ])
    );
    let events = &batch.events;
    assert_eq!(events.len(), 6, "{events:#?}");
    let judged_id = events[0].header.event_id;
    let resolved_id = events[1].header.event_id;
    assert_eq!(
        scope_event(&events[0]),
        &ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
            objection: 1,
            topic_id: f.topic,
            topic_version: version,
            party: id(B),
            judgment: Accept,
            reason: match scope_event(&events[0]) {
                ScopeObjectionEvent::ScopeObjectionJudged(judged) => judged.reason.clone(),
                other => panic!("the judgment comes first: {other:?}"),
            },
        })
    );
    // Every current required party in party order, with their latest judgment.
    assert_eq!(
        scope_event(&events[1]),
        &ScopeObjectionEvent::ScopeObjectionResolved(ScopeObjectionResolved {
            objection: 1,
            topic_id: f.topic,
            topic_version: version,
            outcome: ScopeOutcome::Accepted,
            judgments: vec![
                ScopeJudgmentRef {
                    party: id(OWNER),
                    judgment_id: owner_judgment,
                },
                ScopeJudgmentRef {
                    party: id(B),
                    judgment_id: judged_id,
                },
                ScopeJudgmentRef {
                    party: id(C),
                    judgment_id: objector_judgment,
                },
            ],
        })
    );
    // The objector becomes related with the objection's participation reason.
    match &events[2].event {
        DomainEvent::TopicMemberRelated(related) => {
            assert_eq!(
                (related.topic_id, related.member_id, &related.reason),
                (f.topic, id(C), &raised.reason)
            );
        }
        other => panic!("the relation comes third: {other:?}"),
    }
    let cause = ChangeCause {
        kind: ChangeCauseKind::ParticipationScopeAccepted,
        target: ChangeTarget::ScopeObjection {
            id: raised.objection_id,
        },
        event_id: resolved_id,
    };
    assert_eq!(
        events[3].event,
        DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
            schema_version: 1,
            topic_id: f.topic,
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: id(B),
        })
    );
    match &events[4].event {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            assert_eq!(opened.causes, vec![cause.clone()]);
            assert_eq!(opened.topic_version, version + 2);
            assert_eq!(opened.official_version, 1);
        }
        other => panic!("the 5.8 opening comes fifth: {other:?}"),
    }
    assert!(matches!(
        events[5].event,
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_))
    ));
    let streams: Vec<_> = events.iter().map(|event| event.header.stream_id).collect();
    assert_eq!(
        streams,
        vec![scope, scope, f.topic, f.topic, official, execution]
    );
    let causations: Vec<_> = events
        .iter()
        .map(|event| event.header.causation_id)
        .collect();
    assert_eq!(
        causations,
        vec![
            command,
            judged_id,
            resolved_id,
            resolved_id,
            resolved_id,
            resolved_id
        ]
    );
    for event in events {
        assert_eq!(event.header.correlation_id, command);
        assert_eq!(event.header.actor, human(B).actor);
    }
    let writes: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| write.body.as_str())
        .collect();
    assert_eq!(
        writes,
        vec!["Operators are affected"],
        "no new relation body"
    );
    assert_eq!(
        batch.idempotency.request_digest,
        judge_digest(f.topic, 1, 4, 0, "Operators are affected")
    );

    // Topic +2, C related, execution halted, everyone reads the outcome.
    assert_eq!(f.version().await, version + 2);
    assert!(f.related().await.contains(&id(C)));
    assert_eq!(f.execution_state(D).await, ExecutionStateWire::Halted);
    let read = f.objection(D, 1).await;
    assert_eq!(read.status, ScopeObjectionStatusWire::Accepted);
    assert_eq!((read.pending, read.stated, read.required), (None, 0, 0));
    assert!(!read.viewer_may_judge);
    let resolution = read.resolution.expect("resolution");
    assert_eq!(resolution.outcome, ScopeOutcomeWire::Accepted);
    assert_eq!(
        (
            resolution.topic_version,
            resolution.related_from_topic_version
        ),
        (version, Some(version + 2))
    );
    let decided: Vec<_> = resolution
        .judgments
        .iter()
        .map(|judgment| {
            (
                judgment.party.as_str(),
                judgment.judgment,
                judgment.reason.as_str(),
            )
        })
        .collect();
    assert_eq!(
        decided,
        vec![
            ("owner", ScopeJudgmentWire::Accept, JUDGMENT_REASON),
            ("mina", ScopeJudgmentWire::Accept, "Operators are affected"),
            ("yuna", ScopeJudgmentWire::Accept, REASON),
        ]
    );
    let scope_read = f.scope(D).await;
    assert!(scope_read.related.contains(&RelatedMemberWire {
        handle: "yuna".into(),
        reason: REASON.into(),
    }));
    assert_eq!(f.openings(), 1);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn an_acceptance_without_official_content_opens_nothing_but_still_declares_the_official_stream(
) {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    let version = f.version().await;
    let recording = Recording::new(f.store.clone());
    let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    let receipt = judge_scope_objection(&recording.ports(&f), &human(B), request)
        .await
        .unwrap();
    assert_eq!(receipt.outcome, Some(ScopeOutcome::Accepted));
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    // The 5.8 rule: the official stream is declared at 0 even without a
    // record, and nothing else is declared without an opening.
    assert_eq!(
        declarations(&batch),
        BTreeMap::from([
            (f.topic, version),
            (f.scope_stream(), 3),
            (official_stream_id(f.topic), 0),
        ])
    );
    let kinds: Vec<_> = batch
        .events
        .iter()
        .map(|event| match &event.event {
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(_)) => "judged",
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(_)) => {
                "resolved"
            }
            DomainEvent::TopicMemberRelated(_) => "related",
            DomainEvent::TopicContextAdvanced(_) => "advanced",
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(kinds, vec!["judged", "resolved", "related", "advanced"]);
    assert_eq!(f.version().await, version + 2);
    assert!(f.related().await.contains(&id(C)));
    assert_eq!(f.openings(), 0);
    assert!(f.events_on(official_stream_id(f.topic)).is_empty());
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn every_party_rejecting_decides_it_without_changing_the_scope_and_a_new_objection_may_follow(
) {
    let f = Fixture::official().await;
    let version = f.version().await;
    let related = f.related().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Reject).await.unwrap();
    f.judge_now(B, 1, Reject).await.unwrap();
    // C's own Accept still differs.
    assert_eq!(
        f.objection(D, 1).await.pending,
        Some(ScopePendingWire::Differ)
    );
    let changes = f.review(D).await.changes;

    let recording = Recording::new(f.store.clone());
    let request = f
        .judge_request(1, Reject, "I can follow the decision without joining")
        .await;
    let command = request.command_id;
    let receipt = judge_scope_objection(&recording.ports(&f), &human(C), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.objection, receipt.version, receipt.outcome),
        (1, 6, Some(ScopeOutcome::Rejected))
    );
    let batch = recording.batch();
    assert!(batch.topic_guard.is_none());
    assert_eq!(
        declarations(&batch),
        BTreeMap::from([(f.topic, version), (f.scope_stream(), 4)])
    );
    assert_eq!(batch.events.len(), 2);
    let judged_id = batch.events[0].header.event_id;
    assert_eq!(batch.events[0].header.causation_id, command);
    assert_eq!(batch.events[1].header.causation_id, judged_id);
    match scope_event(&batch.events[1]) {
        ScopeObjectionEvent::ScopeObjectionResolved(resolved) => {
            assert_eq!(resolved.outcome, ScopeOutcome::Rejected);
            assert_eq!(resolved.topic_version, version);
            let parties: Vec<_> = resolved
                .judgments
                .iter()
                .map(|judgment| judgment.party)
                .collect();
            assert_eq!(parties, vec![id(OWNER), id(B), id(C)]);
            assert_eq!(resolved.judgments[2].judgment_id, judged_id);
        }
        other => panic!("a resolution follows: {other:?}"),
    }

    assert_eq!(
        f.version().await,
        version,
        "a rejection never moves the topic"
    );
    assert_eq!(f.related().await, related);
    assert_eq!(f.review(D).await.changes, changes, "no change row");
    assert_eq!(f.openings(), 0);
    let read = f.objection(D, 1).await;
    assert_eq!(read.status, ScopeObjectionStatusWire::Rejected);
    let resolution = read.resolution.expect("resolution");
    assert_eq!(
        (
            resolution.outcome,
            resolution.topic_version,
            resolution.related_from_topic_version
        ),
        (ScopeOutcomeWire::Rejected, version, None)
    );
    assert_eq!(f.judge_now(B, 1, Accept).await, Err(invalid(RESOLVED)));

    // C may object again: a new number, reviewing.
    let receipt = f.raise_now(C).await.unwrap();
    assert_eq!((receipt.objection, receipt.version), (2, 2));
    let scope = f.scope(C).await;
    assert_eq!(scope.viewer_open_objection, Some(2));
    assert!(!scope.viewer_may_raise);
    let numbers: Vec<_> = scope.objections.iter().map(|read| read.objection).collect();
    assert_eq!(numbers, vec![2, 1], "newest first");
    assert_eq!(
        scope.objections[0].status,
        ScopeObjectionStatusWire::Reviewing
    );
}

#[tokio::test]
async fn a_related_member_added_while_open_must_judge_too() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    f.relate(D).await;
    let read = f.objection(OWNER, 1).await;
    assert_eq!(party_handles(&read), vec!["owner", "yuna", "dara", "mina"]);
    assert_eq!(
        (read.pending, read.stated, read.required),
        (Some(ScopePendingWire::Missing), 2, 4)
    );
    assert!(f.objection(D, 1).await.viewer_may_judge);
    assert_eq!(f.judge_now(B, 1, Accept).await.unwrap().outcome, None);
    assert_eq!(
        f.objection(D, 1).await.pending,
        Some(ScopePendingWire::Missing)
    );
    let receipt = f.judge_now(D, 1, Accept).await.unwrap();
    assert_eq!(receipt.outcome, Some(ScopeOutcome::Accepted));
    let resolved = &f.resolutions()[0];
    let parties: Vec<_> = resolved
        .judgments
        .iter()
        .map(|judgment| judgment.party)
        .collect();
    assert_eq!(parties, vec![id(OWNER), id(B), id(C), id(D)]);
}

#[tokio::test]
async fn removing_a_party_never_decides_it_until_someone_states_again() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    f.judge_now(B, 1, Reject).await.unwrap();
    let version = f.version().await;
    f.remove(B).await;
    assert_eq!(f.version().await, version + 1);

    let read = f.objection(OWNER, 1).await;
    assert_eq!(read.status, ScopeObjectionStatusWire::Unresolved);
    assert_eq!(
        (read.pending, read.stated, read.required),
        (Some(ScopePendingWire::PartiesChanged), 2, 2)
    );
    assert_eq!(party_handles(&read), vec!["owner", "yuna"]);
    assert!(f.resolutions().is_empty(), "removal decides nothing");
    assert!(
        f.scope_items(OWNER).await.is_empty(),
        "the owner already judged and nothing differs"
    );

    // The owner states again: the current parties all accept.
    let receipt = f.judge_now(OWNER, 1, Accept).await.unwrap();
    assert_eq!(receipt.outcome, Some(ScopeOutcome::Accepted));
    let resolution = f.objection(C, 1).await.resolution.expect("resolution");
    let decided: Vec<_> = resolution
        .judgments
        .iter()
        .map(|judgment| judgment.party.as_str())
        .collect();
    assert_eq!(decided, vec!["owner", "yuna"]);
}

#[tokio::test]
async fn an_objector_related_another_way_supersedes_the_objection() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    f.relate(C).await;
    for viewer in [OWNER, B, C, D] {
        let read = f.objection(viewer, 1).await;
        assert_eq!(read.status, ScopeObjectionStatusWire::Superseded);
        assert_eq!((read.pending, read.stated, read.required), (None, 0, 0));
        assert!(!read.viewer_may_judge, "viewer {viewer}");
    }
    let count = f.store.event_count();
    assert_eq!(f.judge_now(B, 1, Accept).await, Err(invalid(SUPERSEDED)));
    assert_eq!(f.raise_now(C).await, Err(invalid(ALREADY_RELATED)));
    assert_eq!(f.store.event_count(), count);
    let scope = f.scope(C).await;
    assert!(!scope.viewer_may_raise);
    assert_eq!(scope.viewer_open_objection, None);
    assert!(f.resolutions().is_empty());
}

#[tokio::test]
async fn an_absent_owner_or_objector_or_too_few_parties_cannot_decide() {
    // The objector leaves the topic.
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.remove(C).await;
    for member in [OWNER, B] {
        assert_eq!(f.judge_now(member, 1, Accept).await.unwrap().outcome, None);
    }
    let read = f.objection(D, 1).await;
    assert_eq!(
        (read.status, read.pending),
        (
            ScopeObjectionStatusWire::Unresolved,
            Some(ScopePendingWire::ObjectorNotMember)
        )
    );
    assert_eq!(read.objector, FORMER);
    assert_eq!(party_handles(&read), vec!["owner", "mina"]);
    assert!(f.resolutions().is_empty());

    // The owner is no longer a member.
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.raw(vec![(
        f.topic,
        DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id: f.topic,
            member_id: id(OWNER),
        }),
    )])
    .await;
    assert_eq!(f.judge_now(B, 1, Accept).await.unwrap().outcome, None);
    let read = f.objection(D, 1).await;
    assert_eq!(read.pending, Some(ScopePendingWire::OwnerNotMember));
    assert_eq!(party_handles(&read), vec!["yuna", "mina"]);
    assert_eq!(
        f.judge_now(OWNER, 1, Accept).await,
        Err(WorkbenchError::NotFound)
    );
    assert!(f.resolutions().is_empty());

    // Nobody is related and the owner objects: one party is too few.
    let f = Fixture::in_store(Arc::new(MemoryCommitPort::default()), 0, &[]).await;
    let receipt = f.raise_now(OWNER).await.unwrap();
    assert_eq!(receipt.outcome, None);
    let read = f.objection(D, 1).await;
    assert_eq!(
        (read.status, read.pending, read.stated, read.required),
        (
            ScopeObjectionStatusWire::Unresolved,
            Some(ScopePendingWire::TooFewParties),
            1,
            1
        )
    );
    assert_eq!(f.judge_now(OWNER, 1, Accept).await.unwrap().outcome, None);
    assert!(f.resolutions().is_empty());
}

#[tokio::test]
async fn non_party_missing_stale_and_decided_judgments_write_nothing() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.judge_now(D, 1, Accept).await, Err(invalid(NOT_PARTY)));
    assert_eq!(f.judge_now(OWNER, 9, Accept).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.store.event_count(), count);

    let stale = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    f.judge_now(B, 1, Accept).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.judge(OWNER, stale).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);

    assert_eq!(
        f.judge_now(OWNER, 1, Accept).await.unwrap().outcome,
        Some(ScopeOutcome::Accepted)
    );
    let count = f.store.event_count();
    for party in [OWNER, B, C] {
        assert_eq!(
            f.judge_now(party, 1, Reject).await,
            Err(invalid(RESOLVED)),
            "{party}"
        );
    }
    assert_eq!(f.store.event_count(), count);
}

#[tokio::test]
async fn replays_are_served_only_after_membership_and_permission_checks() {
    let f = Fixture::new().await;
    let raise = f.raise_request(IMPACT, REASON);
    f.raise(C, raise.clone()).await.unwrap();
    let judgment = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    let first = f.judge(B, judgment.clone()).await.unwrap();
    let count = f.store.event_count();
    assert_eq!(f.judge(B, judgment.clone()).await.unwrap(), first);
    assert_eq!(f.store.event_count(), count, "the replay adds nothing");
    let mut changed = judgment.clone();
    changed.reason = "A different reason".into();
    assert_eq!(f.judge(B, changed).await, Err(WorkbenchError::Conflict));
    let mut changed = raise.clone();
    changed.impact = "A different impact".into();
    // C still may raise (open objection aside), so the digest decides.
    assert_eq!(f.raise(C, changed).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);

    // Decided later, a still-authorized party gets the original receipt.
    assert_eq!(
        f.judge_now(OWNER, 1, Accept).await.unwrap().outcome,
        Some(ScopeOutcome::Accepted)
    );
    let count = f.store.event_count();
    assert_eq!(f.judge(B, judgment.clone()).await.unwrap(), first);
    // The objector is now related: their raise is not replayed.
    assert_eq!(f.raise(C, raise).await, Err(invalid(ALREADY_RELATED)));
    // A removed party gets nothing.
    f.remove(B).await;
    let count_after = f.store.event_count();
    assert_eq!(count_after, count + 1);
    assert_eq!(f.judge(B, judgment).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.store.event_count(), count_after);
}

#[tokio::test]
async fn two_last_judgments_at_once_commit_one_and_conflict_the_other() {
    let f = Arc::new(Fixture::new().await);
    f.raise_now(C).await.unwrap();
    let first = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    let second = f.judge_request(1, Accept, "Second").await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.judge(OWNER, first).await });
    hold.wait_held().await;
    assert_eq!(f.judge(B, second).await.unwrap().outcome, None);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert!(f.resolutions().is_empty());
    // Judged again on a new snapshot, the owner's judgment decides it once.
    assert_eq!(
        f.judge_now(OWNER, 1, Accept).await.unwrap().outcome,
        Some(ScopeOutcome::Accepted)
    );
    assert_eq!(f.resolutions().len(), 1);
}

#[tokio::test]
async fn a_relation_between_snapshot_and_commit_conflicts_the_judgment() {
    let f = Arc::new(Fixture::new().await);
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move { writer.judge(B, request).await });
    hold.wait_held().await;
    f.relate(D).await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert!(f.resolutions().is_empty());
    assert!(!f.related().await.contains(&id(C)));
    assert_eq!(
        f.objection(D, 1).await.pending,
        Some(ScopePendingWire::Missing),
        "D is a party now"
    );
}

#[tokio::test]
async fn an_officialization_between_snapshot_and_commit_conflicts_the_acceptance() {
    let f = Arc::new(Fixture::new().await);
    f.propose().await;
    f.agree(&[OWNER, B]).await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending_request = request.clone();
    let pending = tokio::spawn(async move { writer.judge(B, pending_request).await });
    hold.wait_held().await;
    assert_eq!(f.officialize(B).await.unwrap(), 1);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), count);
    assert!(!f.related().await.contains(&id(C)));
    // The same command, judged on a new snapshot, now opens reconsideration.
    assert_eq!(
        f.judge(B, request).await.unwrap().outcome,
        Some(ScopeOutcome::Accepted)
    );
    assert_eq!(f.openings(), 1);
    assert_causes_open_reconsideration(&f.store);
}

#[tokio::test]
async fn every_failed_commit_stage_rolls_back_the_whole_acceptance() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::official().await;
        f.register_irreversible().await;
        f.raise_now(C).await.unwrap();
        f.judge_now(OWNER, 1, Accept).await.unwrap();
        let count = f.store.event_count();
        let version = f.version().await;
        let request = f.judge_request(1, Accept, JUDGMENT_REASON).await;
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.judge(B, request.clone()).await,
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert_eq!(f.version().await, version, "{stage:?}");
        assert!(!f.related().await.contains(&id(C)), "{stage:?}");
        assert_eq!(f.openings(), 0, "{stage:?}");
        assert_eq!(f.execution_state(D).await, ExecutionStateWire::NotJudged);
        let receipt = f
            .store
            .lookup_idempotent(
                &key(B, "JudgeScopeObjection", f.topic, request.command_id),
                judge_digest(f.topic, 1, request.version, 0, JUDGMENT_REASON),
            )
            .await
            .unwrap();
        assert!(receipt.is_none(), "{stage:?}: no receipt");

        // The retry commits all of it once; replaying it adds nothing.
        assert_eq!(
            f.judge(B, request.clone()).await.unwrap().outcome,
            Some(ScopeOutcome::Accepted),
            "{stage:?}"
        );
        let committed = f.store.event_count();
        assert_eq!(committed, count + 6, "{stage:?}");
        f.judge(B, request).await.unwrap();
        assert_eq!(f.store.event_count(), committed, "{stage:?}: the replay");
        assert_eq!(f.openings(), 1);
        assert_causes_open_reconsideration(&f.store);
    }
}

#[tokio::test]
async fn a_failed_raise_leaves_no_objection_and_its_retry_commits_once() {
    let f = Fixture::new().await;
    let count = f.store.event_count();
    let request = f.raise_request(IMPACT, REASON);
    f.store.fail_next_commit_at(CommitStage::ContentWrite);
    assert_eq!(
        f.raise(C, request.clone()).await,
        Err(WorkbenchError::Unavailable)
    );
    assert_eq!(f.store.event_count(), count);
    assert!(f.scope(C).await.objections.is_empty());
    assert_eq!(f.raise(C, request).await.unwrap().objection, 1);
    assert_eq!(f.store.event_count(), count + 2);
}

#[tokio::test]
async fn the_acceptance_cause_reads_as_one_sentence_everywhere_without_identifiers() {
    let f = Fixture::official().await;
    let judged_at = f.accept_all().await;
    let t = judged_at + 2;
    let objection_id = f.raised(1).objection_id.to_string();
    let sentence = format!(
        "Participation scope changed: yuna became a related member at Topic v{t} after participation objection 1 was accepted."
    );

    // S-07: the owner's earlier understanding check is no longer current,
    // with the sentence and without an invalidation record.
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
        None,
    );
    let s07 = understanding.read(id(OWNER), f.topic).await.unwrap();
    assert!(!s07.my_checks.is_empty());
    assert!(s07
        .my_checks
        .iter()
        .all(|check| check.invalidation.is_none()));
    assert!(
        s07.my_checks
            .iter()
            .any(|check| check.invalidation_reasons.contains(&sentence)),
        "{:?}",
        s07.my_checks
    );
    // S-08: the same sentence among the context-change reasons.
    let agreement = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let s08 = agreement.read(id(B), f.topic).await.unwrap();
    let reasons = s08.context_change.clone().expect("context change").reasons;
    assert!(reasons.contains(&sentence), "{reasons:?}");
    // 5.8: the reconsideration opened with exactly this cause.
    let official = OfficialContentService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let content = official.official_content(id(D), f.topic).await.unwrap().0;
    let causes: Vec<_> = content.reconsiderations[0]
        .causes
        .iter()
        .map(|cause| (cause.topic_version, cause.text.clone(), cause.opened))
        .collect();
    // The opening cause is exactly the acceptance, with the same sentence.
    let opened: Vec<_> = causes.iter().filter(|cause| cause.2).collect();
    assert_eq!(opened, vec![&(t, sentence.clone(), true)], "{causes:?}");

    // S-09: one change row for the acceptance.
    for viewer in MEMBERS {
        let review = f.review(viewer).await;
        let rows: Vec<_> = review
            .changes
            .iter()
            .filter(|change| change.scope_objection.is_some())
            .collect();
        assert_eq!(rows.len(), 1, "viewer {viewer}");
        let row = rows[0];
        assert_eq!(row.topic_version, t);
        assert_eq!(row.scope_objection, Some(1));
        assert_eq!(
            row.kinds,
            vec![ImpactCauseKindWire::ParticipationScopeAccepted]
        );
        assert_eq!(
            row.causes,
            vec!["yuna became a related member after participation objection 1 was accepted by every required party.".to_string()]
        );
        assert_eq!(row.reason.as_deref(), Some(REASON));
        assert_eq!(row.changed_by, None, "the last judge is no changer");
        assert_eq!(row.material_id, None);
        let json = serde_json::to_string(&review).unwrap();
        assert!(!json.contains(&objection_id), "viewer {viewer}");
        let scope = serde_json::to_string(&review.scope).unwrap();
        assert!(!has_uuid(&scope), "viewer {viewer}: {scope}");
    }

    // The target id reaches no other read either.
    let workbench = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    for viewer in MEMBERS {
        let reads = [
            serde_json::to_string(&workbench.read(id(viewer), f.topic).await.unwrap()).unwrap(),
            serde_json::to_string(&understanding.read(id(viewer), f.topic).await.unwrap()).unwrap(),
            serde_json::to_string(&agreement.read(id(viewer), f.topic).await.unwrap()).unwrap(),
            serde_json::to_string(
                &official
                    .read_reflected(id(viewer), f.topic)
                    .await
                    .unwrap()
                    .0,
            )
            .unwrap(),
        ];
        for read in reads {
            assert!(!read.contains(&objection_id), "viewer {viewer}: {read}");
        }
    }
}

#[tokio::test]
async fn after_acceptance_consensus_needs_the_new_related_member() {
    let f = Fixture::official().await;
    f.accept_all().await;
    f.agree(&[OWNER, B]).await;
    assert!(matches!(
        f.officialize(B).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(f.official_records(), 1);
    f.agree(&[C]).await;
    assert_eq!(f.officialize(B).await.unwrap(), 2);
    assert_eq!(f.official_records(), 2);
}

#[tokio::test]
async fn reads_show_current_parties_and_judgments_by_handle_only() {
    let f = Fixture::new().await;
    let version = f.version().await;
    for viewer in MEMBERS {
        let scope = f.scope(viewer).await;
        assert_eq!(
            scope.related,
            vec![
                RelatedMemberWire {
                    handle: "mina".into(),
                    reason: related_reason(B),
                },
                RelatedMemberWire {
                    handle: "owner".into(),
                    reason: related_reason(OWNER),
                },
            ],
            "viewer {viewer}"
        );
        assert!(scope.objections.is_empty());
        assert_eq!(scope.viewer_open_objection, None);
        assert_eq!(
            scope.viewer_may_raise,
            matches!(viewer, C | D),
            "viewer {viewer}"
        );
    }
    assert!(matches!(
        f.impact_service()
            .read_reflected(id(OUTSIDER), f.topic)
            .await,
        Err(WorkbenchError::NotFound)
    ));

    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    let read = f.objection(D, 1).await;
    assert_eq!(party_handles(&read), vec!["owner", "yuna", "mina"]);
    let roles: Vec<_> = read
        .parties
        .iter()
        .map(|party| (party.owner, party.objector, party.related))
        .collect();
    assert_eq!(
        roles,
        vec![
            (true, false, true),
            (false, true, false),
            (false, false, true)
        ]
    );
    let owner = read.parties[0].judgment.as_ref().expect("owner judged");
    assert_eq!(
        (
            owner.party.as_str(),
            owner.judgment,
            owner.reason.as_str(),
            owner.topic_version,
            owner.stated_at_micros
        ),
        (
            "owner",
            ScopeJudgmentWire::Accept,
            JUDGMENT_REASON,
            version,
            f.clock.now_micros()
        )
    );
    let objector = read.parties[1].judgment.as_ref().expect("objector judged");
    assert_eq!(
        (objector.judgment, objector.reason.as_str()),
        (ScopeJudgmentWire::Accept, REASON)
    );
    assert!(read.parties[2].judgment.is_none());

    // Every member reads the same; only the viewer flags differ.
    let reference = without_flags(f.scope(D).await);
    for (viewer, may_raise, open, may_judge) in [
        (OWNER, false, None, true),
        (B, false, None, true),
        (C, false, Some(1), true),
        (D, true, None, false),
    ] {
        let scope = f.scope(viewer).await;
        assert_eq!(
            (
                scope.viewer_may_raise,
                scope.viewer_open_objection,
                scope.objections[0].viewer_may_judge
            ),
            (may_raise, open, may_judge),
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&scope).unwrap();
        assert!(!has_uuid(&json), "viewer {viewer}: {json}");
        assert_eq!(without_flags(scope), reference, "viewer {viewer}");
    }

    // A removed party drops out; the objector reads as a former member.
    f.remove(C).await;
    let read = f.objection(D, 1).await;
    assert_eq!(read.objector, FORMER);
    assert_eq!(party_handles(&read), vec!["owner", "mina"]);
    assert_eq!(read.pending, Some(ScopePendingWire::ObjectorNotMember));
}

#[tokio::test]
async fn the_s09_read_takes_one_snapshot_and_reads_each_body_once() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    f.judge_now(B, 1, Reject).await.unwrap();
    let snapshot = f.snapshot().await;
    // Every body the scope section shows.
    let mut expected = BTreeSet::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::TopicMemberRelated(related) => {
                expected.insert((related.reason.content_id, related.reason.version));
            }
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionRaised(raised)) => {
                expected.insert((raised.impact.content_id, raised.impact.version));
                expected.insert((raised.reason.content_id, raised.reason.version));
            }
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(judged)) => {
                expected.insert((judged.reason.content_id, judged.reason.version));
            }
            _ => {}
        }
    }
    // Two relation reasons, impact, reason (shared by C's judgment) and two
    // judgment reasons.
    assert_eq!(expected.len(), 6);

    let reads = Arc::new(Recording::new(f.store.clone()));
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(Vec::new()),
    });
    let service =
        ImpactReviewService::new(reads.clone(), f.store.clone(), spy.clone(), f.clock.clone());
    let (wire, _) = service.read_reflected(id(D), f.topic).await.unwrap();
    assert_eq!(
        reads.snapshots.load(Ordering::SeqCst),
        1,
        "the scope shares the review's snapshot"
    );
    let read = spy.reads.lock().clone();
    for reference in &expected {
        assert_eq!(
            read.iter().filter(|seen| *seen == reference).count(),
            1,
            "{reference:?} read once"
        );
    }
    // The builder over the same snapshot reads the same section.
    let direct = participation_scope_view(id(D), &snapshot, f.store.as_ref())
        .await
        .unwrap();
    assert_eq!(direct, wire.scope);
}

#[tokio::test]
async fn attention_asks_the_parties_to_judge_flags_differences_and_tells_the_objector_the_result() {
    let f = Fixture::official().await;
    f.raise_now(C).await.unwrap();
    for viewer in [OWNER, B] {
        let items = f.scope_items(viewer).await;
        assert_eq!(items.len(), 1, "viewer {viewer}");
        let item = &items[0];
        assert_eq!(
            item.reason,
            "yuna objects to being left out of the related members (participation objection 1)."
        );
        assert_eq!(item.category, AttentionCategoryWire::DissentAndPremises);
        assert_eq!(item.links[0].anchor, "impact-scope-objection-1");
        assert_eq!(item.links[0].screen, AttentionScreenWire::Impact);
        assert!(!has_uuid(&item.item_key));
    }
    for viewer in [C, D] {
        assert!(f.scope_items(viewer).await.is_empty(), "viewer {viewer}");
    }
    // Judging removes the request for that party only.
    f.judge_now(OWNER, 1, Accept).await.unwrap();
    assert!(f.scope_items(OWNER).await.is_empty());
    assert_eq!(f.scope_items(B).await.len(), 1);
    // Differing judgments: every party who judged is told.
    f.judge_now(B, 1, Reject).await.unwrap();
    for viewer in [OWNER, B, C] {
        let reasons: Vec<_> = f
            .scope_items(viewer)
            .await
            .into_iter()
            .map(|item| item.reason)
            .collect();
        assert_eq!(
            reasons,
            vec!["Participation objection 1 by yuna is unresolved: the required parties stated different judgments.".to_string()],
            "viewer {viewer}"
        );
    }
    assert!(f.scope_items(D).await.is_empty());
    // Accepted: the objector is told until the topic changes again.
    let judged_at = f.version().await;
    f.judge_now(B, 1, Accept).await.unwrap();
    let items = f.scope_items(C).await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].reason,
        "Your participation objection 1 was accepted."
    );
    assert_eq!(
        items[0].impact,
        format!("You are a related member from Topic v{}. The decision now needs your agreement, and earlier statements no longer count.", judged_at + 2)
    );
    assert_eq!(items[0].category, AttentionCategoryWire::ChangesAffectingMe);
    for viewer in [OWNER, B, D] {
        assert!(f.scope_items(viewer).await.is_empty(), "viewer {viewer}");
    }
    f.advance().await;
    assert!(
        f.scope_items(C).await.is_empty(),
        "gone once the topic moves on"
    );
    assert_eq!(
        f.objection(C, 1).await.status,
        ScopeObjectionStatusWire::Accepted,
        "the record stays on S-09"
    );
}

#[tokio::test]
async fn a_rejection_is_told_to_the_objector() {
    let f = Fixture::new().await;
    f.raise_now(C).await.unwrap();
    for party in [OWNER, B, C] {
        f.judge_now(party, 1, Reject).await.unwrap();
    }
    let items = f.scope_items(C).await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].reason,
        "Your participation objection 1 was rejected."
    );
    assert_eq!(
        items[0].impact,
        "Every required party rejected it; the participation scope is unchanged."
    );
}

#[tokio::test]
async fn another_topic_keeps_its_scope_version_and_official_state() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0, &[OWNER, B]).await;
    let second = Fixture::in_store(store.clone(), 1, &[OWNER, B]).await;
    let version = second.version().await;
    let related = second.related().await;
    first.accept_all().await;
    assert!(first.related().await.contains(&id(C)));
    assert_eq!(second.version().await, version);
    assert_eq!(second.related().await, related);
    assert!(second.scope(C).await.objections.is_empty());
    assert!(second.events_on(second.scope_stream()).is_empty());
    assert!(second.scope_items(C).await.is_empty());
    // The second topic's numbering is its own.
    assert_eq!(second.raise_now(C).await.unwrap().objection, 1);
}

#[tokio::test]
async fn a_topic_without_objections_reads_an_empty_scope_section() {
    let f = Fixture::official().await;
    let scope = f.scope(D).await;
    assert!(scope.objections.is_empty());
    assert!(scope.viewer_may_raise);
    assert!(fold_scope_objections(&f.snapshot().await)
        .unwrap()
        .objections
        .is_empty());
}
