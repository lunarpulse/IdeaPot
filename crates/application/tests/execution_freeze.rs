// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 5.9 against the in-memory ledger: the batch that opens a
//! reconsideration of official version `v` (a recorded cause of any kind)
//! also records one `ExecutionJudgmentRequested` per incomplete execution
//! linked to `v`, in number order after the opening, and declares the
//! execution stream at its judged version even when nothing is affected. A
//! request closes the execution's round; one treated as irreversible is
//! halted (progress and completion refused, only Stop or Resume), a
//! reversible one keeps its state and needs a judgment. Only a joint judgment
//! in a later round lifts it: closing the reconsideration either way never
//! does. A registration while the reconsideration is open is halted in its
//! own batch. Reads, attention items and notifications show it by number
//! only, to current members, with no extra snapshot.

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
    canonicalize, confirm_no_change_needed, execution_stream_id, fold_executions, handle_agreement,
    handle_membership, handle_open_topic, handle_understanding, handle_workbench,
    official_stream_id, officialize_decision,
    ports::topic::TopicListSnapshot,
    record_execution_progress, register_execution, state_execution_judgment,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, AttentionReadPorts, AttentionService, ChangeCause,
    ChangeCauseKind, ChangeTarget, ClockPort, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ConfirmNoChangeRequest, DomainEvent, EventHeader, ExecutionEvent,
    ExecutionJudgment, ExecutionJudgmentRequested, ExecutionPorts, ExecutionReceipt,
    ExecutionService, ExecutionState, ExecutionView, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, JudgmentRequestEffect, JudgmentRequestView, LedgerPosition,
    MembershipAction, MembershipRequest, NoChangeReceipt, OfficializationPorts,
    OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal, ReconsiderationEvent,
    ReconsiderationOpened, ReconsiderationPorts, RecordExecutionProgressRequest,
    RecordedDomainEvent, RegisterExecutionRequest, Reversibility, StateExecutionJudgmentRequest,
    TopicAccessSnapshot, TopicContextAdvanced, TopicListItem, TopicListPort, TopicSnapshotGuard,
    UnderstandingReads, Uuid, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    },
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionLinkWire,
    AttentionScreenWire, ExecutionJudgmentRequestWire, ExecutionJudgmentWire, ExecutionStateWire,
    ExecutionWire, ExecutionsWire, JudgmentRequestEffectWire, PendingReasonWire, RoundStatusWire,
};
use parking_lot::Mutex;

use ideapot_application::ExecutionJudgment::{Maintain, Restrict, Resume, Stop};
use JudgmentRequestEffect::{Halted, JudgmentNeeded};
use Reversibility::{Irreversible, Reversible, Unclassified};

/// Topic owner `owner`, related: a required judge.
const OWNER: u128 = 1;
/// Related member `zara`: a required judge.
const A: u128 = 2;
/// Member `mina`, related only where a test relates her.
const B: u128 = 3;
/// Member `yuna`, never related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 4] = [OWNER, A, B, C];

const HALTED: &str = "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.";
const HALTED_NEEDS_JUDGMENT: &str = "A halted execution can only be stopped or resumed.";
const STOPPED: &str = "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.";
const STOPPED_NEEDS_RESUME: &str = "A stopped execution can only be kept stopped or resumed.";
const NOT_RECORDER: &str = "Only related members and the assignee can record progress.";
const NOT_JUDGE: &str =
    "Only the topic owner and related members can state a judgment on an execution.";
const HALTED_IMPACT: &str = "It is treated as irreversible, so its progress and completion are refused until every required judge states the same judgment. Silence is not a judgment.";
const NEEDED_IMPACT: &str = "It is reversible and may continue, but it needs a judgment with its risk and conditions from every required judge. Silence is not a judgment.";

const NAME: &str = "Pilot rollout";
const DESCRIPTION: &str = "Roll out\nto two teams";
const NOTE: &str = "First team onboarded";
const REASON: &str = "Vendor contract unsigned";
const CONDITIONS: &str = "Two teams only";
const REVIEW: &str = "When the contract is signed";
/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;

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

fn invalid(reason: &str) -> WorkbenchError {
    WorkbenchError::Invalid(reason.into())
}

fn cite(material_id: Uuid, version: u64) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version,
    }
}

/// Whether `text` holds anything shaped like a hyphenated UUID.
fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

fn declares(batch: &CommitBatch, stream: Uuid) -> Option<u64> {
    batch
        .expected_versions
        .iter()
        .find(|expected| expected.stream_id == stream)
        .map(|expected| expected.version)
}

fn declarations(batch: &CommitBatch) -> BTreeMap<Uuid, u64> {
    batch
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect()
}

fn is_execution(recorded: &RecordedDomainEvent) -> bool {
    matches!(recorded.event, DomainEvent::Execution(_))
}

fn opening_of(recorded: &RecordedDomainEvent) -> Option<&ReconsiderationOpened> {
    match &recorded.event {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            Some(opened)
        }
        _ => None,
    }
}

fn request_of(recorded: &RecordedDomainEvent) -> ExecutionJudgmentRequested {
    match &recorded.event {
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) => requested.clone(),
        other => panic!("a judgment request: {other:?}"),
    }
}

fn effect_of(reversibility: Reversibility) -> JudgmentRequestEffect {
    match reversibility {
        Reversible => JudgmentNeeded,
        Irreversible | Unclassified => Halted,
    }
}

/// The read with every viewer-specific flag cleared.
fn without_flags(mut wire: ExecutionsWire) -> ExecutionsWire {
    wire.viewer_may_register = false;
    wire.assignable.clear();
    for execution in &mut wire.executions {
        execution.viewer_may_record_progress = false;
        execution.allowed_judgments.clear();
    }
    wire
}

/// The two links of a request item: the execution, then its S-09 row.
fn request_links(number: u64, changed_at: u64) -> Vec<AttentionLinkWire> {
    vec![
        AttentionLinkWire {
            label: "Open execution".into(),
            anchor: format!("execution-{number}"),
            screen: AttentionScreenWire::Topic,
        },
        AttentionLinkWire {
            label: "Review the impact (S-09)".into(),
            anchor: format!("impact-change-v{changed_at}"),
            screen: AttentionScreenWire::Impact,
        },
    ]
}

/// One execution as the freeze invariant tracks it.
struct Tracked {
    number: u64,
    official_version: u64,
    reversibility: Reversibility,
    complete: bool,
    /// Rounds closed by held judgments and judgment requests.
    closed: u64,
}

#[derive(Default)]
struct TopicModel {
    executions: BTreeMap<Uuid, Tracked>,
    /// `(reconsideration, official version)` while one is open.
    open: Option<(u64, u64)>,
}

/// The store-wide freeze invariant, beside 5.8's opening invariant: a batch
/// that opens a reconsideration of official version `v` requests a judgment,
/// after the opening and in number order, for exactly the incomplete
/// executions of that topic linked to `v`, each closing its current round
/// with the effect its reversibility fixes; a registration linked to the open
/// reconsideration's version is requested right after it in its own batch
/// (round 1); no other batch ever requests, and no closing batch (a
/// confirmation or an officialization) writes an execution event.
fn assert_openings_request_judgments(store: &MemoryCommitPort) {
    let events = store.events();
    let mut topics: BTreeMap<Uuid, TopicModel> = BTreeMap::new();
    let mut start = 0;
    while start < events.len() {
        let correlation = events[start].header.correlation_id;
        let end = events[start..]
            .iter()
            .position(|recorded| recorded.header.correlation_id != correlation)
            .map_or(events.len(), |length| start + length);
        let batch = &events[start..end];

        // What the batch must request, judged on the state before it.
        let mut wanted = Vec::new();
        let mut opened_at = BTreeMap::new();
        for (index, recorded) in batch.iter().enumerate() {
            match &recorded.event {
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    opened,
                )) => {
                    opened_at.insert(opened.topic_id, index);
                    let model = topics.entry(opened.topic_id).or_default();
                    let mut linked: Vec<(&Uuid, &Tracked)> = model
                        .executions
                        .iter()
                        .filter(|(_, tracked)| {
                            tracked.official_version == opened.official_version && !tracked.complete
                        })
                        .collect();
                    linked.sort_by_key(|(_, tracked)| tracked.number);
                    wanted.extend(linked.into_iter().map(|(execution_id, tracked)| {
                        ExecutionJudgmentRequested {
                            execution_id: *execution_id,
                            topic_id: opened.topic_id,
                            topic_version: opened.topic_version,
                            round: tracked.closed + 1,
                            reconsideration: opened.reconsideration,
                            official_version: opened.official_version,
                            effect: effect_of(tracked.reversibility),
                        }
                    }));
                }
                DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) => {
                    let model = topics.entry(registered.topic_id).or_default();
                    if let Some((reconsideration, official_version)) = model
                        .open
                        .filter(|(_, version)| *version == registered.official_version)
                    {
                        wanted.push(ExecutionJudgmentRequested {
                            execution_id: registered.execution_id,
                            topic_id: registered.topic_id,
                            topic_version: registered.topic_version,
                            round: 1,
                            reconsideration,
                            official_version,
                            effect: effect_of(registered.reversibility),
                        });
                    }
                }
                _ => {}
            }
        }
        let actual: Vec<ExecutionJudgmentRequested> = batch
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_))
                )
            })
            .map(request_of)
            .collect();
        assert_eq!(actual, wanted, "the batch requests exactly: {batch:#?}");
        for (index, recorded) in batch.iter().enumerate() {
            let DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) =
                &recorded.event
            else {
                continue;
            };
            assert_eq!(
                recorded.header.stream_id,
                execution_stream_id(requested.topic_id)
            );
            // After the opening, or right after its own registration.
            let anchor = match opened_at.get(&requested.topic_id) {
                Some(&opening) => {
                    assert!(index > opening, "requests follow the opening: {batch:#?}");
                    &batch[opening]
                }
                None => {
                    let previous =
                        &batch[index.checked_sub(1).expect("a registration precedes it")];
                    assert!(
                        matches!(&previous.event,
                            DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered))
                                if registered.execution_id == requested.execution_id),
                        "a registration's request follows it: {batch:#?}"
                    );
                    previous
                }
            };
            assert_eq!(recorded.header.causation_id, anchor.header.causation_id);
            assert_eq!(recorded.header.actor, anchor.header.actor);
            assert_eq!(recorded.header.recorded_at, anchor.header.recorded_at);
            assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        }
        let closes = batch.iter().any(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::DecisionOfficialized(_)
                    | DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(_))
            )
        });
        if closes {
            assert!(
                !batch.iter().any(is_execution),
                "closing never releases or changes an execution: {batch:#?}"
            );
        }

        for recorded in batch {
            match &recorded.event {
                DomainEvent::Execution(event) => {
                    let model = topics.entry(event.topic_id()).or_default();
                    match event {
                        ExecutionEvent::ExecutionRegistered(registered) => {
                            model.executions.insert(
                                registered.execution_id,
                                Tracked {
                                    number: registered.number,
                                    official_version: registered.official_version,
                                    reversibility: registered.reversibility,
                                    complete: false,
                                    closed: 0,
                                },
                            );
                        }
                        ExecutionEvent::ExecutionCompleted(completed) => {
                            if let Some(tracked) = model.executions.get_mut(&completed.execution_id)
                            {
                                tracked.complete = true;
                            }
                        }
                        ExecutionEvent::ExecutionJudgmentHeld(_)
                        | ExecutionEvent::JudgmentRequested(_) => {
                            if let Some(tracked) = model.executions.get_mut(&event.execution_id()) {
                                tracked.closed += 1;
                            }
                        }
                        ExecutionEvent::ExecutionProgressRecorded(_)
                        | ExecutionEvent::ExecutionJudgmentStated(_) => {}
                    }
                }
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                    opened,
                )) => {
                    topics.entry(opened.topic_id).or_default().open =
                        Some((opened.reconsideration, opened.official_version));
                }
                DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
                    closed,
                )) => {
                    topics.entry(closed.topic_id).or_default().open = None;
                }
                DomainEvent::DecisionOfficialized(officialized) => {
                    topics.entry(officialized.topic_id).or_default().open = None;
                }
                _ => {}
            }
        }
        start = end;
    }
}

/// Delegates to the store, counting snapshot and access reads and keeping
/// every batch.
struct Recording {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    accesses: AtomicUsize,
    batches: Mutex<Vec<CommitBatch>>,
}

impl Recording {
    fn new(store: Arc<MemoryCommitPort>) -> Arc<Self> {
        Arc::new(Self {
            store,
            snapshots: AtomicUsize::new(0),
            accesses: AtomicUsize::new(0),
            batches: Mutex::new(Vec::new()),
        })
    }

    fn ports<'a>(&'a self, f: &'a Fixture) -> ExecutionPorts<'a> {
        ExecutionPorts {
            commit: self,
            reads: self,
            ids: &f.ids,
            clock: f.clock.as_ref(),
        }
    }

    fn last(&self) -> CommitBatch {
        self.batches.lock().last().expect("a batch").clone()
    }

    fn committed(&self) -> usize {
        self.batches.lock().len()
    }

    fn snapshots(&self) -> usize {
        self.snapshots.load(Ordering::SeqCst)
    }

    fn accesses(&self) -> usize {
        self.accesses.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.store.acquire_command_guard(key).await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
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
        self.accesses.fetch_add(1, Ordering::SeqCst);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// Lists the given topic with its current access facts.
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
                    version: snapshot.facts.version,
                    cursor: String::new(),
                },
                snapshot,
            ));
        }
        Ok((listed, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// The owner and `zara` (A) related, `mina` (B) and `yuna` (C) members; a
/// Topic-members material for recorded causes and A's key question for
/// understanding checks.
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
    /// A topic with official version 1.
    async fn new() -> Self {
        let f = Self::bare().await;
        f.officialize(Vec::new()).await;
        f
    }

    /// A topic without official content.
    async fn bare() -> Self {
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
        f.relate(OWNER).await;
        f.relate(A).await;
        f.material = f
            .workbench(
                OWNER,
                WorkbenchActionWire::RegisterMaterial {
                    filename: "memo.md".into(),
                    title: "Pilot memo".into(),
                    body: "Original".into(),
                    audience: "Topic members".into(),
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
                reason: "Runs the pilot".into(),
            },
        )
        .await;
    }

    /// Removed and admitted again: a member who is no longer related.
    async fn unrelate(&self, member: u128) {
        self.member(member, MembershipAction::Remove).await;
        self.member(member, MembershipAction::Admit).await;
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

    fn wording_version(&self) -> u64 {
        let decision = decision_stream_id(self.topic);
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == decision
                    && matches!(
                        recorded.event,
                        DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                    )
            })
            .count() as u64
    }

    /// `who` agrees to the current wording at the current topic version.
    async fn state_agree(&self, who: u128) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version: self.wording_version(),
            position: "Agree".into(),
            reason: "Agreement reason".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await;
    }

    /// A officializes the current wording at the current topic version.
    async fn officialize_now(&self) -> u64 {
        officialize_decision(
            &OfficializationPorts {
                commit: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(A),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: self.wording_version(),
            },
        )
        .await
        .expect("officialized")
        .official_version
    }

    /// Official version 1 of a wording linking `premises`: A proposes, the
    /// owner and A check their understanding and agree, and A officializes.
    async fn officialize(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: "Run the bounded pilot".into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises,
        };
        self.agreement(A, action).await;
        assert_eq!(self.reofficialize().await, 1);
    }

    /// Both judges check their understanding and agree again at the current
    /// version, and the current wording is officialized again.
    async fn reofficialize(&self) -> u64 {
        for member in [OWNER, A] {
            self.align(member).await;
        }
        for member in [OWNER, A] {
            self.state_agree(member).await;
        }
        self.officialize_now().await
    }

    /// The next official version of a revised wording, with no cause since
    /// the last one.
    async fn officialize_again(&self) -> u64 {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version: self.wording_version(),
            wording: "Run the two-team pilot".into(),
            conditions: String::new(),
            uncertainty: "Demand is unknown".into(),
            reason: "Scope grew".into(),
            premises: Vec::new(),
        };
        self.agreement(A, action).await;
        for member in [OWNER, A] {
            self.state_agree(member).await;
        }
        self.officialize_now().await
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

    /// The owner revises the Topic-members material: a recorded cause.
    async fn revise_material(&self) {
        let before = self.version().await;
        self.workbench(OWNER, self.revision())
            .await
            .expect("material revision");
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

    fn official_stream(&self) -> Vec<RecordedDomainEvent> {
        let official = official_stream_id(self.topic);
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == official)
            .collect()
    }

    fn official_version(&self) -> u64 {
        self.official_stream()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
            .count() as u64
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
            .iter()
            .filter_map(opening_of)
            .cloned()
            .collect()
    }

    /// This topic's execution stream, in order.
    fn execution_events(&self) -> Vec<RecordedDomainEvent> {
        let stream = execution_stream_id(self.topic);
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .collect()
    }

    fn execution_id(&self, number: u64) -> Uuid {
        self.execution_events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered))
                    if registered.number == number =>
                {
                    Some(registered.execution_id)
                }
                _ => None,
            })
            .expect("registered execution")
    }

    /// Every judgment request of this topic with its header, in ledger order.
    fn requests(&self) -> Vec<(EventHeader, ExecutionJudgmentRequested)> {
        self.execution_events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::Execution(ExecutionEvent::JudgmentRequested(requested)) => {
                    Some((recorded.header, requested))
                }
                _ => None,
            })
            .collect()
    }

    /// `(number, round, reconsideration, effect)` of every request.
    fn requested(&self) -> Vec<(u64, u64, u64, JudgmentRequestEffect)> {
        let numbers: BTreeMap<Uuid, u64> = self
            .execution_events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) => {
                    Some((registered.execution_id, registered.number))
                }
                _ => None,
            })
            .collect();
        self.requests()
            .into_iter()
            .map(|(_, requested)| {
                (
                    numbers[&requested.execution_id],
                    requested.round,
                    requested.reconsideration,
                    requested.effect,
                )
            })
            .collect()
    }

    /// The current version of execution `number` (0 when there is none).
    async fn execution_version(&self, number: u64) -> u64 {
        fold_executions(&self.snapshot().await)
            .unwrap()
            .get(number)
            .map_or(0, |record| record.version)
    }

    fn ports(&self) -> ExecutionPorts<'_> {
        ExecutionPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    fn registration(
        &self,
        assignee: &str,
        reversibility: Reversibility,
    ) -> RegisterExecutionRequest {
        RegisterExecutionRequest {
            topic_id: self.topic,
            command_id: self.command(),
            official_version: self.official_version(),
            name: NAME.into(),
            description: DESCRIPTION.into(),
            assignee: assignee.into(),
            reversibility,
        }
    }

    async fn register(
        &self,
        who: u128,
        request: RegisterExecutionRequest,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        register_execution(&self.ports(), &human(who), request).await
    }

    async fn register_now(
        &self,
        who: u128,
        assignee: &str,
        reversibility: Reversibility,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        let request = self.registration(assignee, reversibility);
        self.register(who, request).await
    }

    async fn progress_request(
        &self,
        number: u64,
        completes: bool,
    ) -> RecordExecutionProgressRequest {
        RecordExecutionProgressRequest {
            topic_id: self.topic,
            command_id: self.command(),
            number,
            version: self.execution_version(number).await,
            note: NOTE.into(),
            completes,
        }
    }

    async fn progress(
        &self,
        who: u128,
        request: RecordExecutionProgressRequest,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        record_execution_progress(&self.ports(), &human(who), request).await
    }

    async fn progress_now(
        &self,
        who: u128,
        number: u64,
        completes: bool,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        let request = self.progress_request(number, completes).await;
        self.progress(who, request).await
    }

    /// A judgment request at the execution's current version; every judgment
    /// but Stop states its risk and conditions.
    async fn judgment(
        &self,
        number: u64,
        judgment: ExecutionJudgment,
    ) -> StateExecutionJudgmentRequest {
        StateExecutionJudgmentRequest {
            topic_id: self.topic,
            command_id: self.command(),
            number,
            version: self.execution_version(number).await,
            judgment,
            reason: REASON.into(),
            conditions: (judgment != Stop).then(|| CONDITIONS.into()),
            review_condition: REVIEW.into(),
        }
    }

    async fn judge(
        &self,
        who: u128,
        request: StateExecutionJudgmentRequest,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        state_execution_judgment(&self.ports(), &human(who), request).await
    }

    async fn judge_now(
        &self,
        who: u128,
        number: u64,
        judgment: ExecutionJudgment,
    ) -> Result<ExecutionReceipt, WorkbenchError> {
        let request = self.judgment(number, judgment).await;
        self.judge(who, request).await
    }

    fn service(&self) -> ExecutionService {
        ExecutionService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    async fn read(&self, viewer: u128) -> ExecutionsWire {
        self.service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("executions")
            .0
    }

    async fn execution(&self, viewer: u128, number: u64) -> ExecutionWire {
        self.read(viewer)
            .await
            .executions
            .into_iter()
            .find(|execution| execution.number == number)
            .expect("execution")
    }

    async fn view(&self, viewer: u128, number: u64) -> ExecutionView {
        self.service()
            .executions(id(viewer), self.topic)
            .await
            .expect("executions")
            .0
            .executions
            .into_iter()
            .find(|execution| execution.record.registered.number == number)
            .expect("execution")
    }

    async fn confirm_now(&self, who: u128) -> Result<NoChangeReceipt, WorkbenchError> {
        let request = ConfirmNoChangeRequest {
            topic_id: self.topic,
            command_id: self.command(),
            reconsideration: self.openings().len() as u64,
            topic_version: self.version().await,
            reason: "Nothing the pilot relies on moved".into(),
        };
        confirm_no_change_needed(
            &ReconsiderationPorts {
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

    /// Both related members confirm that no change is needed: it closes.
    async fn close_without_change(&self) {
        assert!(!self.confirm_now(OWNER).await.unwrap().closed);
        assert!(self.confirm_now(A).await.unwrap().closed);
    }

    /// The viewer's whole attention list, read through `workbench`.
    async fn attention_with(
        &self,
        viewer: u128,
        workbench: Arc<dyn WorkbenchReadPort>,
    ) -> Vec<AttentionItemWire> {
        AttentionService {
            ports: AttentionReadPorts {
                topic_list: Arc::new(Topics {
                    store: self.store.clone(),
                    topic: self.topic,
                }),
                access: self.store.clone(),
                workbench,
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
    }

    async fn attention(&self, viewer: u128) -> Vec<AttentionItemWire> {
        self.attention_with(viewer, self.store.clone()).await
    }

    /// The viewer's execution request items, by reason.
    async fn request_items(&self, viewer: u128) -> Vec<AttentionItemWire> {
        let mut items: Vec<_> = self
            .attention(viewer)
            .await
            .into_iter()
            .filter(|item| item.reason.starts_with("Execution "))
            .collect();
        items.sort_by(|left, right| left.reason.as_str().cmp(right.reason.as_str()));
        items
    }

    async fn request_reasons(&self, viewer: u128) -> Vec<String> {
        self.request_items(viewer)
            .await
            .into_iter()
            .map(|item| item.reason)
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

fn record_claim(
    body: &str,
    state: &str,
    evidence: Vec<MaterialCitationWire>,
) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: state.into(),
        evidence,
        condition: (state == "Conditional assumption").then(|| "Confirm with the memo".into()),
        scope: None,
        review_result: None,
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
    snapshots: usize,
    command: Uuid,
}

/// Prepares `cause`, reaches official version 1, registers (when
/// `executions`) an irreversible, a reversible, an unclassified and a
/// completed reversible execution, and commits the cause; every id before the
/// registrations is the same with or without them, so the two batches compare
/// stream by stream.
async fn caused(cause: Cause, executions: bool) -> Caused {
    let f = Fixture::bare().await;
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
                    record_claim("Teams keep meeting notes", "Uncertainty", vec![]),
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
                    ),
                )
                .await
                .unwrap();
            premises.push(target);
        }
        Cause::Revised | Cause::Withdrawn | Cause::AccessLost => {}
    }
    f.officialize(premises).await;
    if executions {
        for (assignee, reversibility) in [
            ("zara", Irreversible),
            ("owner", Reversible),
            ("zara", Unclassified),
            ("owner", Reversible),
        ] {
            f.register_now(A, assignee, reversibility).await.unwrap();
        }
        f.progress_now(A, 4, true).await.unwrap();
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
        },
    };
    let s1 = f.snapshot().await;
    let recording = Recording::new(f.store.clone());
    let command = f.command();
    f.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        command,
        action,
    )
    .await
    .unwrap_or_else(|error| panic!("{cause:?}: {error:?}"));
    let batch = recording.last();
    let snapshots = recording.snapshots();
    Caused {
        f,
        s1,
        batch,
        snapshots,
        command,
    }
}

#[tokio::test]
async fn every_recorded_cause_requests_judgments_in_its_own_batch() {
    for cause in CAUSES {
        let with = caused(cause, true).await;
        let without = caused(cause, false).await;
        let f = &with.f;
        assert_eq!(f.topic, without.f.topic, "the twins share their ids");
        let stream = execution_stream_id(f.topic);

        // The existing declarations and guard are unchanged; the execution
        // stream is declared at its s1 version, even when it is empty.
        let s1_executions = fold_executions(&with.s1).unwrap();
        assert_eq!(
            s1_executions.version, 5,
            "four registrations, one completion"
        );
        let mut declared = declarations(&with.batch);
        let mut baseline = declarations(&without.batch);
        assert_eq!(declared.remove(&stream), Some(5), "{cause:?}");
        assert_eq!(baseline.remove(&stream), Some(0), "{cause:?}");
        assert_eq!(declared, baseline, "{cause:?}: existing declarations");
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
        // One snapshot either way: the executions fold from it.
        assert_eq!((with.snapshots, without.snapshots), (1, 1), "{cause:?}");

        // The same reaction and opening, then one request per affected
        // execution in number order; the completed one gets none.
        let (reaction, requests) = with.batch.events.split_at(without.batch.events.len());
        for (left, right) in reaction.iter().zip(&without.batch.events) {
            assert_eq!(left.header.stream_id, right.header.stream_id, "{cause:?}");
            assert_eq!(
                std::mem::discriminant(&left.event),
                std::mem::discriminant(&right.event),
                "{cause:?}"
            );
        }
        assert!(!reaction.iter().any(is_execution), "{cause:?}");
        let opened = opening_of(reaction.last().expect("events")).expect("the opening last");
        assert_eq!(
            (opened.reconsideration, opened.official_version),
            (1, 1),
            "{cause:?}"
        );
        let source = &reaction[0].header;
        let expected: Vec<ExecutionJudgmentRequested> =
            [(1, Halted), (2, JudgmentNeeded), (3, Halted)]
                .into_iter()
                .map(|(number, effect)| ExecutionJudgmentRequested {
                    execution_id: f.execution_id(number),
                    topic_id: f.topic,
                    topic_version: opened.topic_version,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect,
                })
                .collect();
        assert_eq!(
            requests.iter().map(request_of).collect::<Vec<_>>(),
            expected,
            "{cause:?}"
        );
        for recorded in requests {
            assert_eq!(recorded.header.stream_id, stream, "{cause:?}");
            assert_eq!(recorded.header.causation_id, source.event_id, "{cause:?}");
            assert_eq!(recorded.header.correlation_id, with.command, "{cause:?}");
            assert_eq!(recorded.header.actor, human(OWNER).actor);
            assert_eq!(recorded.header.recorded_at, source.recorded_at);
            assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        }
        assert!(!without.batch.events.iter().any(is_execution), "{cause:?}");

        // Committed with the opening, and read back in the same states.
        assert_eq!(f.requests().len(), 3, "{cause:?}");
        let read = f.read(C).await;
        let states: Vec<_> = read
            .executions
            .iter()
            .map(|execution| {
                (
                    execution.state,
                    execution.judgment_request.map(|request| request.effect),
                )
            })
            .collect();
        assert_eq!(
            states,
            [
                (
                    ExecutionStateWire::Halted,
                    Some(JudgmentRequestEffectWire::Halted)
                ),
                (
                    ExecutionStateWire::NotJudged,
                    Some(JudgmentRequestEffectWire::JudgmentNeeded)
                ),
                (
                    ExecutionStateWire::Halted,
                    Some(JudgmentRequestEffectWire::Halted)
                ),
                (ExecutionStateWire::NotJudged, None),
            ],
            "{cause:?}"
        );
        assert_openings_request_judgments(&f.store);
        assert_openings_request_judgments(&without.f.store);
    }
}

#[tokio::test]
async fn an_opening_halts_irreversible_executions_and_asks_reversible_ones_in_its_own_batch() {
    let f = Fixture::new().await;
    // Execution 1 stays linked to official version 1.
    f.register_now(A, "zara", Irreversible).await.unwrap();
    assert_eq!(f.officialize_again().await, 2);
    for (assignee, reversibility) in [
        ("zara", Irreversible),
        ("owner", Unclassified),
        ("zara", Reversible),
        ("owner", Irreversible),
    ] {
        f.register_now(A, assignee, reversibility).await.unwrap();
    }
    // Execution 4 holds Maintain; execution 5 is complete; the owner alone
    // stated Maintain on execution 2 before the change.
    for judge in [OWNER, A] {
        f.judge_now(judge, 4, Maintain).await.unwrap();
    }
    f.progress_now(A, 5, true).await.unwrap();
    f.judge_now(OWNER, 2, Maintain).await.unwrap();
    assert_eq!(
        f.execution(C, 4).await.state,
        ExecutionStateWire::Maintained
    );

    f.clock.set_time(NOW_MS + 60_000);
    let at = (NOW_MS + 60_000) * 1000;
    let s1 = f.snapshot().await;
    let s1_executions = fold_executions(&s1).unwrap();
    let t = s1.access.facts.version + 1;
    let official_version = f.official_stream().len() as u64;
    let recording = Recording::new(f.store.clone());
    let command = f.command();
    f.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        command,
        f.revision(),
    )
    .await
    .unwrap();
    assert_eq!(
        recording.snapshots(),
        1,
        "no read beyond the command's snapshot"
    );
    let batch = recording.last();
    assert_eq!(
        batch.topic_guard, None,
        "a Topic-members revision keeps no guard"
    );
    assert_eq!(
        declares(&batch, official_stream_id(f.topic)),
        Some(official_version)
    );
    assert_eq!(
        declares(&batch, execution_stream_id(f.topic)),
        Some(s1_executions.version)
    );

    // Source, topic advance and alignment invalidations, then the opening,
    // then the requests in number order.
    let opening = batch
        .events
        .iter()
        .position(|recorded| opening_of(recorded).is_some())
        .expect("the opening");
    assert!(!batch.events[..opening].iter().any(is_execution));
    let opened = opening_of(&batch.events[opening]).unwrap();
    assert_eq!(
        (
            opened.reconsideration,
            opened.official_version,
            opened.topic_version
        ),
        (1, 2, t)
    );
    let expected: Vec<ExecutionJudgmentRequested> =
        [(2, 1, Halted), (3, 1, Halted), (4, 2, JudgmentNeeded)]
            .into_iter()
            .map(|(number, round, effect)| ExecutionJudgmentRequested {
                execution_id: f.execution_id(number),
                topic_id: f.topic,
                topic_version: t,
                round,
                reconsideration: 1,
                official_version: 2,
                effect,
            })
            .collect();
    assert_eq!(
        batch.events[opening + 1..]
            .iter()
            .map(request_of)
            .collect::<Vec<_>>(),
        expected
    );
    for recorded in &batch.events[opening + 1..] {
        assert_eq!(recorded.header.stream_id, execution_stream_id(f.topic));
        assert_eq!(
            recorded.header.causation_id,
            batch.events[0].header.event_id
        );
        assert_eq!(recorded.header.correlation_id, command);
        assert_eq!(recorded.header.recorded_at, at);
    }

    // Irreversible and unclassified: halted, the earlier statement no longer
    // counts, and only Stop or Resume are offered to judges.
    let view = |effect| JudgmentRequestView {
        reconsideration: 1,
        official_version: 2,
        effect,
        topic_version: t,
        requested_at_micros: at,
        reconsideration_open: true,
    };
    for number in [2, 3] {
        let model = f.view(OWNER, number).await;
        assert_eq!(model.state, ExecutionState::Halted, "execution {number}");
        assert_eq!(model.request, Some(view(Halted)), "execution {number}");
        let wire = f.execution(OWNER, number).await;
        assert_eq!(wire.state, ExecutionStateWire::Halted);
        assert_eq!(
            (wire.round, wire.round_status),
            (2, RoundStatusWire::NotStated)
        );
        assert!(wire.judges.iter().all(|judge| judge.statement.is_none()));
        assert_eq!(
            wire.allowed_judgments,
            [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
        );
        assert!(f.execution(C, number).await.allowed_judgments.is_empty());
    }
    // Reversible: still maintained, a judgment is needed, progress continues.
    let reversible = f.view(OWNER, 4).await;
    assert_eq!(reversible.state, ExecutionState::Maintained);
    assert_eq!(reversible.request, Some(view(JudgmentNeeded)));
    let wire = f.execution(A, 4).await;
    assert_eq!(wire.round, 3);
    assert_eq!(
        wire.allowed_judgments,
        [
            ExecutionJudgmentWire::Maintain,
            ExecutionJudgmentWire::Restrict,
            ExecutionJudgmentWire::Stop
        ]
    );
    // Another official version and a completed execution are untouched.
    for number in [1, 5] {
        assert_eq!(
            f.view(OWNER, number).await.request,
            None,
            "execution {number}"
        );
    }
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::NotJudged);
    assert!(f.execution(C, 5).await.completed);

    // Halted: progress and completion are refused without a write.
    let before = f.store.event_count();
    assert_eq!(f.progress_now(A, 2, false).await, Err(invalid(HALTED)));
    assert_eq!(f.progress_now(A, 3, true).await, Err(invalid(HALTED)));
    assert_eq!(f.store.event_count(), before);
    f.progress_now(A, 4, false)
        .await
        .expect("reversible continues");
    f.progress_now(A, 1, false)
        .await
        .expect("another official version continues");

    // A further cause while open records no request and declares no
    // execution stream.
    let recording = Recording::new(f.store.clone());
    f.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        f.command(),
        f.revision(),
    )
    .await
    .unwrap();
    let further = recording.last();
    assert_eq!(declares(&further, execution_stream_id(f.topic)), None);
    assert!(!further.events.iter().any(is_execution));
    assert!(!further
        .events
        .iter()
        .any(|recorded| opening_of(recorded).is_some()));
    assert_eq!(f.requests().len(), 3);
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn an_opening_declares_the_execution_stream_even_when_nothing_is_affected() {
    // No official record: a cause opens nothing and declares no execution stream.
    let f = Fixture::bare().await;
    let recording = Recording::new(f.store.clone());
    f.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        f.command(),
        f.revision(),
    )
    .await
    .unwrap();
    assert_eq!(
        declares(&recording.last(), execution_stream_id(f.topic)),
        None
    );
    assert!(f.openings().is_empty());

    // Official, no execution yet: the stream is declared at 0, nothing written.
    f.officialize(Vec::new()).await;
    let recording = Recording::new(f.store.clone());
    f.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        f.command(),
        f.revision(),
    )
    .await
    .unwrap();
    let batch = recording.last();
    assert_eq!(f.openings().len(), 1);
    assert_eq!(declares(&batch, execution_stream_id(f.topic)), Some(0));
    assert!(!batch.events.iter().any(is_execution));
    assert!(f.execution_events().is_empty());
    assert_openings_request_judgments(&f.store);

    // Only executions of a past official version and a completed one: the
    // stream is declared at its version and nothing is requested.
    let g = Fixture::new().await;
    g.register_now(A, "zara", Irreversible).await.unwrap();
    assert_eq!(g.officialize_again().await, 2);
    g.register_now(A, "zara", Irreversible).await.unwrap();
    g.progress_now(A, 2, true).await.unwrap();
    let recording = Recording::new(g.store.clone());
    g.workbench_with(
        recording.as_ref(),
        recording.clone(),
        OWNER,
        g.command(),
        g.revision(),
    )
    .await
    .unwrap();
    let batch = recording.last();
    assert_eq!(g.openings()[0].official_version, 2);
    assert_eq!(declares(&batch, execution_stream_id(g.topic)), Some(3));
    assert!(!batch.events.iter().any(is_execution));
    assert!(g.requests().is_empty());
    for number in [1, 2] {
        assert_eq!(g.execution(C, number).await.judgment_request, None);
    }
    assert_eq!(g.execution(C, 1).await.state, ExecutionStateWire::NotJudged);
    assert_openings_request_judgments(&g.store);
}

#[tokio::test]
async fn a_halt_lifts_only_when_every_judge_states_resume_in_a_later_round() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Irreversible).await.unwrap();
    f.revise_material().await;
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::Halted);

    // Maintain and Restrict, progress and completion: refused before any commit.
    let recording = Recording::new(f.store.clone());
    for judgment in [Maintain, Restrict] {
        let request = f.judgment(1, judgment).await;
        assert_eq!(
            state_execution_judgment(&recording.ports(&f), &human(OWNER), request).await,
            Err(invalid(HALTED_NEEDS_JUDGMENT))
        );
    }
    for completes in [false, true] {
        let request = f.progress_request(1, completes).await;
        assert_eq!(
            record_execution_progress(&recording.ports(&f), &human(A), request).await,
            Err(invalid(HALTED))
        );
    }
    assert_eq!(recording.committed(), 0);

    // The owner alone: pending, still halted, in a 5.3-shaped batch.
    let topic_version = f.version().await;
    let stream_version = f.execution_events().len() as u64;
    let request = f.judgment(1, Resume).await;
    let receipt = state_execution_judgment(&recording.ports(&f), &human(OWNER), request)
        .await
        .unwrap();
    assert_eq!(receipt.held, None);
    let batch = recording.last();
    assert_eq!(
        declarations(&batch),
        BTreeMap::from([
            (f.topic, topic_version),
            (execution_stream_id(f.topic), stream_version),
        ]),
        "the topic and execution streams only, as in 5.3"
    );
    assert_eq!(batch.topic_guard, None);
    assert_eq!(batch.events.len(), 1);
    let wire = f.execution(C, 1).await;
    assert_eq!(wire.state, ExecutionStateWire::Halted);
    assert_eq!(
        (wire.round, wire.round_status, wire.pending_reason),
        (
            2,
            RoundStatusWire::Pending,
            Some(PendingReasonWire::Missing)
        )
    );
    assert!(wire.judgment_request.is_some());
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));

    // Every judge states Resume: it holds in the same batch and resumes.
    let request = f.judgment(1, Resume).await;
    let receipt = state_execution_judgment(&recording.ports(&f), &human(A), request)
        .await
        .unwrap();
    assert_eq!(receipt.held, Some(Resume));
    let batch = recording.last();
    assert_eq!(declares(&batch, official_stream_id(f.topic)), None);
    let held: Vec<_> = batch
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(held)) => {
                Some((held.round, held.judgment, held.statements.len()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(held, [(2, Resume, 2)]);
    assert_eq!(
        f.view(C, 1).await.request,
        None,
        "the hold closes the request"
    );
    let wire = f.execution(OWNER, 1).await;
    assert_eq!(wire.state, ExecutionStateWire::Resumed);
    assert_eq!(wire.judgment_request, None);
    assert_eq!(
        wire.allowed_judgments,
        [
            ExecutionJudgmentWire::Maintain,
            ExecutionJudgmentWire::Restrict,
            ExecutionJudgmentWire::Stop
        ]
    );
    f.progress_now(A, 1, false).await.expect("resumed");
    for viewer in [OWNER, A] {
        assert!(f.request_items(viewer).await.is_empty());
    }
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn a_joint_stop_keeps_refusing_and_differing_judgments_keep_the_halt() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Unclassified).await.unwrap();
    f.revise_material().await;
    assert_eq!(f.view(C, 1).await.state, ExecutionState::Halted);

    // Stop against Resume: they differ, and it stays halted.
    f.judge_now(OWNER, 1, Stop).await.unwrap();
    assert_eq!(f.judge_now(A, 1, Resume).await.unwrap().held, None);
    let wire = f.execution(C, 1).await;
    assert_eq!(
        (wire.state, wire.pending_reason),
        (ExecutionStateWire::Halted, Some(PendingReasonWire::Differ))
    );
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));

    // Every judge states Stop: the team judged it stopped.
    assert_eq!(f.judge_now(A, 1, Stop).await.unwrap().held, Some(Stop));
    let wire = f.execution(OWNER, 1).await;
    assert_eq!(wire.state, ExecutionStateWire::Stopped);
    assert_eq!(wire.judgment_request, None);
    assert_eq!(
        wire.allowed_judgments,
        [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
    );
    let before = f.store.event_count();
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(STOPPED)));
    assert_eq!(
        f.judge_now(OWNER, 1, Maintain).await,
        Err(invalid(STOPPED_NEEDS_RESUME))
    );
    assert_eq!(f.store.event_count(), before);

    // Only a joint Resume after that lets progress be recorded again.
    f.judge_now(OWNER, 1, Resume).await.unwrap();
    assert_eq!(f.judge_now(A, 1, Resume).await.unwrap().held, Some(Resume));
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::Resumed);
    f.progress_now(A, 1, false).await.expect("resumed");
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn statements_from_before_the_opening_never_count_in_the_new_round() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversible).await.unwrap();
    f.register_now(A, "zara", Irreversible).await.unwrap();
    // Half of a Maintain collected on both before the change.
    for number in [1, 2] {
        assert_eq!(
            f.judge_now(OWNER, number, Maintain).await.unwrap().held,
            None
        );
    }
    f.revise_material().await;
    for number in [1, 2] {
        let wire = f.execution(A, number).await;
        assert_eq!(wire.round, 2, "execution {number}");
        assert_eq!(wire.round_status, RoundStatusWire::NotStated);
        assert!(wire.judges.iter().all(|judge| judge.statement.is_none()));
    }
    // A's Maintain does not complete the earlier half on the reversible one.
    assert_eq!(f.judge_now(A, 1, Maintain).await.unwrap().held, None);
    let wire = f.execution(C, 1).await;
    assert_eq!(
        (wire.state, wire.pending_reason),
        (
            ExecutionStateWire::NotJudged,
            Some(PendingReasonWire::Missing)
        )
    );
    assert!(wire.judgment_request.is_some());
    // The owner states again in this round: it holds and closes the request.
    assert_eq!(
        f.judge_now(OWNER, 1, Maintain).await.unwrap().held,
        Some(Maintain)
    );
    let wire = f.execution(C, 1).await;
    assert_eq!(wire.state, ExecutionStateWire::Maintained);
    assert_eq!(wire.judgment_request, None);
    // The halted one takes no Maintain at all.
    assert_eq!(
        f.judge_now(A, 2, Maintain).await,
        Err(invalid(HALTED_NEEDS_JUDGMENT))
    );
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn a_view_from_before_the_opening_conflicts_and_writes_nothing() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Irreversible).await.unwrap();
    f.register_now(A, "zara", Reversible).await.unwrap();
    let judgment = f.judgment(1, Stop).await;
    let halted = f.progress_request(1, false).await;
    let reversible = f.progress_request(2, false).await;
    f.revise_material().await;
    let before = f.store.event_count();
    assert_eq!(
        f.judge(OWNER, judgment).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.progress(A, halted).await, Err(WorkbenchError::Conflict));
    assert_eq!(
        f.progress(A, reversible).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);
    // Read again: the halted one refuses, the reversible one continues.
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));
    f.progress_now(A, 2, false)
        .await
        .expect("reversible continues");
    assert_openings_request_judgments(&f.store);
}

/// What lands between a cause's snapshot and its commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Write {
    Progress,
    /// A registration on an execution stream that was empty at s1.
    Registration,
    Statement,
    /// Progress on an execution of a past official version.
    OtherExecution,
}

#[tokio::test]
async fn a_cause_judged_before_an_execution_write_conflicts_and_its_retry_requests() {
    for write in [
        Write::Progress,
        Write::Registration,
        Write::Statement,
        Write::OtherExecution,
    ] {
        let f = Arc::new(Fixture::new().await);
        match write {
            Write::Registration => {}
            Write::OtherExecution => {
                f.register_now(A, "zara", Reversible).await.unwrap();
                assert_eq!(f.officialize_again().await, 2);
                f.register_now(A, "zara", Irreversible).await.unwrap();
            }
            Write::Progress | Write::Statement => {
                f.register_now(A, "zara", Irreversible).await.unwrap();
            }
        }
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
                .map(|_| ())
        });
        hold.wait_held().await;
        match write {
            Write::Progress | Write::OtherExecution => {
                f.progress_now(A, 1, false).await.unwrap();
            }
            Write::Registration => {
                f.register_now(A, "zara", Irreversible).await.unwrap();
            }
            Write::Statement => {
                f.judge_now(OWNER, 1, Stop).await.unwrap();
            }
        }
        let count = f.store.event_count();
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "{write:?}"
        );
        assert_eq!(
            f.store.event_count(),
            count,
            "{write:?}: the cause is not committed"
        );
        assert!(f.openings().is_empty(), "{write:?}");

        // Judged again on a new snapshot, it requests in its own batch.
        f.workbench_with(f.store.as_ref(), f.store.clone(), OWNER, command, action)
            .await
            .unwrap();
        assert_eq!(f.openings().len(), 1, "{write:?}");
        let expected = if write == Write::OtherExecution {
            // Execution 1 is linked to official version 1: untouched.
            vec![(2, 1, 1, Halted)]
        } else {
            vec![(1, 1, 1, Halted)]
        };
        assert_eq!(f.requested(), expected, "{write:?}");
        if write == Write::Statement {
            let wire = f.execution(C, 1).await;
            assert_eq!(
                (wire.round, wire.round_status),
                (2, RoundStatusWire::NotStated)
            );
        }
        assert_openings_request_judgments(&f.store);
    }
}

#[tokio::test]
async fn progress_judged_before_an_opening_conflicts_and_its_retry_is_refused_as_halted() {
    let f = Arc::new(Fixture::new().await);
    f.register_now(A, "zara", Irreversible).await.unwrap();
    let request = f.progress_request(1, false).await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let first = request.clone();
    let pending = tokio::spawn(async move { writer.progress(A, first).await });
    hold.wait_held().await;
    f.revise_material().await;
    assert_eq!(f.requested(), [(1, 1, 1, Halted)]);
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(
        f.store.event_count(),
        count,
        "the progress is not committed"
    );
    // The same view again conflicts; a fresh one is refused as halted.
    assert_eq!(f.progress(A, request).await, Err(WorkbenchError::Conflict));
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));
    assert_eq!(f.store.event_count(), count);
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn a_registration_judged_before_an_opening_conflicts_and_its_retry_registers_halted() {
    let f = Arc::new(Fixture::new().await);
    let request = f.registration("zara", Irreversible);
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let first = request.clone();
    let pending = tokio::spawn(async move { writer.register(A, first).await });
    hold.wait_held().await;
    f.revise_material().await;
    let count = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(
        f.store.event_count(),
        count,
        "the registration is not committed"
    );
    assert!(f.execution_events().is_empty());
    // The retry sees the open reconsideration: registered and halted at once.
    let receipt = f.register(A, request).await.unwrap();
    assert_eq!(
        (receipt.number, receipt.version, receipt.held),
        (1, 2, None)
    );
    assert_eq!(receipt.version, f.execution_version(1).await);
    assert_eq!(f.requested(), [(1, 1, 1, Halted)]);
    assert_eq!(f.requests()[0].1.topic_version, f.version().await);
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::Halted);
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn registering_while_reconsideration_is_open_halts_in_the_same_batch() {
    let f = Fixture::new().await;
    f.revise_material().await;
    let t = f.version().await;
    let recording = Recording::new(f.store.clone());
    let request = f.registration("zara", Irreversible);
    let command = request.command_id;
    let receipt = register_execution(&recording.ports(&f), &human(A), request)
        .await
        .unwrap();
    assert_eq!(recording.snapshots(), 1, "one snapshot, folded twice");
    assert_eq!(
        (receipt.number, receipt.version, receipt.held),
        (1, 2, None)
    );
    let batch = recording.last();
    // The 5.3 declarations and no topic guard.
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version: t,
            },
            ExpectedStreamVersion {
                stream_id: official_stream_id(f.topic),
                version: 2,
            },
            ExpectedStreamVersion {
                stream_id: execution_stream_id(f.topic),
                version: 0,
            },
        ]
    );
    assert_eq!(batch.topic_guard, None);
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"number":1,"version":2,"held":null}"#
    );
    let [registered, requested] = batch.events.as_slice() else {
        panic!("a registration and its request: {:?}", batch.events);
    };
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(record)) = &registered.event
    else {
        panic!("a registration first");
    };
    assert_eq!(
        request_of(requested),
        ExecutionJudgmentRequested {
            execution_id: record.execution_id,
            topic_id: f.topic,
            topic_version: t,
            round: 1,
            reconsideration: 1,
            official_version: 1,
            effect: Halted,
        }
    );
    for recorded in [registered, requested] {
        assert_eq!(recorded.header.stream_id, execution_stream_id(f.topic));
        assert_eq!(recorded.header.causation_id, command);
        assert_eq!(recorded.header.correlation_id, command);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    }
    for viewer in MEMBERS {
        assert_eq!(
            f.execution(viewer, 1).await.state,
            ExecutionStateWire::Halted,
            "viewer {viewer}"
        );
    }
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));

    // A reversible registration needs a judgment and continues.
    let receipt = f.register_now(A, "owner", Reversible).await.unwrap();
    assert_eq!((receipt.number, receipt.version), (2, 2));
    assert_eq!(
        f.view(C, 2).await.request.map(|request| request.effect),
        Some(JudgmentNeeded)
    );
    f.progress_now(A, 2, false)
        .await
        .expect("reversible continues");

    // Once closed, a registration is only a registration.
    f.close_without_change().await;
    let receipt = f.register_now(A, "zara", Irreversible).await.unwrap();
    assert_eq!((receipt.number, receipt.version), (3, 1));
    assert_eq!(f.execution(C, 3).await.state, ExecutionStateWire::NotJudged);
    assert_eq!(f.requests().len(), 2);
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn closing_either_way_keeps_the_halt_and_a_new_reconsideration_asks_again() {
    for reofficialize in [false, true] {
        let f = Fixture::new().await;
        f.register_now(A, "zara", Irreversible).await.unwrap();
        f.register_now(A, "owner", Reversible).await.unwrap();
        f.revise_material().await;
        let opened_at = f.version().await;
        let mark = f.store.event_count();
        if reofficialize {
            assert_eq!(f.reofficialize().await, 2);
        } else {
            f.close_without_change().await;
        }
        // Nothing in the closing batch touches an execution.
        assert!(
            !f.store.events()[mark..].iter().any(is_execution),
            "reofficialize {reofficialize}"
        );
        let closed = |effect| ExecutionJudgmentRequestWire {
            reconsideration: 1,
            official_version: 1,
            effect,
            topic_version: opened_at,
            requested_at_micros: NOW_MS * 1000,
            reconsideration_open: false,
        };
        let halted = f.execution(C, 1).await;
        assert_eq!(halted.state, ExecutionStateWire::Halted);
        assert_eq!(
            halted.judgment_request,
            Some(closed(JudgmentRequestEffectWire::Halted))
        );
        let reversible = f.execution(C, 2).await;
        assert_eq!(reversible.state, ExecutionStateWire::NotJudged);
        assert_eq!(
            reversible.judgment_request,
            Some(closed(JudgmentRequestEffectWire::JudgmentNeeded))
        );
        assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));
        for viewer in [OWNER, A] {
            assert_eq!(f.request_items(viewer).await.len(), 2, "viewer {viewer}");
        }

        // A new cause opens reconsideration 2.
        f.revise_material().await;
        let openings = f.openings();
        assert_eq!(openings.len(), 2);
        if reofficialize {
            // Official version 2 is reconsidered: version-1 executions keep
            // their earlier, closed request.
            assert_eq!(openings[1].official_version, 2);
            assert_eq!(f.requests().len(), 2);
            assert_eq!(
                f.execution(C, 1).await.judgment_request,
                Some(closed(JudgmentRequestEffectWire::Halted))
            );
            // A registration on version 2 while it is open is halted.
            f.register_now(A, "zara", Irreversible).await.unwrap();
            assert_eq!(f.requested().last(), Some(&(3, 1, 2, Halted)));
        } else {
            // Official version 1 again: each incomplete execution is asked
            // again, closing its round once more.
            assert_eq!(openings[1].official_version, 1);
            assert_eq!(
                f.requested(),
                [
                    (1, 1, 1, Halted),
                    (2, 1, 1, JudgmentNeeded),
                    (1, 2, 2, Halted),
                    (2, 2, 2, JudgmentNeeded),
                ]
            );
            let wire = f.execution(C, 1).await;
            assert_eq!(wire.round, 3);
            assert_eq!(
                wire.judgment_request
                    .map(|request| (request.reconsideration, request.reconsideration_open)),
                Some((2, true))
            );
        }
        assert_openings_request_judgments(&f.store);
    }
}

#[tokio::test]
async fn every_member_reads_the_request_by_number_without_identifiers() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Irreversible).await.unwrap();
    f.register_now(A, "owner", Reversible).await.unwrap();
    f.register_now(A, "owner", Reversible).await.unwrap();
    f.progress_now(A, 3, true).await.unwrap();
    // Before any request: the 5.3 key set.
    let json = serde_json::to_string(&f.read(C).await).unwrap();
    assert!(!json.contains("judgment_request"));

    f.clock.set_time(NOW_MS + 60_000);
    let at = (NOW_MS + 60_000) * 1000;
    f.revise_material().await;
    let t = f.version().await;
    let view = |effect, open| JudgmentRequestView {
        reconsideration: 1,
        official_version: 1,
        effect,
        topic_version: t,
        requested_at_micros: at,
        reconsideration_open: open,
    };

    for open in [true, false] {
        if !open {
            f.close_without_change().await;
        }
        // One snapshot and one access re-check per read, as in 5.3.
        let counting = Recording::new(f.store.clone());
        let service = ExecutionService::new(
            counting.clone(),
            counting.clone(),
            f.store.clone(),
            f.clock.clone(),
        );
        let (read, _) = service.executions(id(C), f.topic).await.unwrap();
        assert_eq!((counting.snapshots(), counting.accesses()), (1, 1));
        assert_eq!(
            read.executions
                .iter()
                .map(|execution| execution.request.clone())
                .collect::<Vec<_>>(),
            [
                Some(view(Halted, open)),
                Some(view(JudgmentNeeded, open)),
                None,
            ],
            "open {open}"
        );

        let mut shared = Vec::new();
        for viewer in MEMBERS {
            let wire = f.read(viewer).await;
            let json = serde_json::to_string(&wire).unwrap();
            assert!(!has_uuid(&json), "viewer {viewer}: {json}");
            let records: Vec<String> = wire
                .executions
                .iter()
                .map(|execution| serde_json::to_string(execution).unwrap())
                .collect();
            assert!(records[0].contains(&format!(
                r#""judgment_request":{{"reconsideration":1,"official_version":1,"effect":"halted","topic_version":{t},"requested_at_micros":{at},"reconsideration_open":{open}}}"#
            )));
            assert!(records[1].contains(&format!(
                r#""judgment_request":{{"reconsideration":1,"official_version":1,"effect":"judgment_needed","topic_version":{t},"requested_at_micros":{at},"reconsideration_open":{open}}}"#
            )));
            // A completed execution keeps the 5.3 key set.
            assert!(!records[2].contains("judgment_request"));
            for word in ["Agree", "Consensus", "Official"] {
                assert!(!json.contains(word), "viewer {viewer}: {word}");
            }
            let judge = matches!(viewer, OWNER | A);
            assert_eq!(
                wire.executions[0].allowed_judgments,
                if judge {
                    vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
                } else {
                    Vec::new()
                },
                "viewer {viewer}"
            );
            shared.push(without_flags(wire));
        }
        for (index, read) in shared.iter().enumerate() {
            assert_eq!(read, &shared[0], "viewer {}", MEMBERS[index]);
        }
    }
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn only_required_judges_who_have_not_stated_get_a_request_item() {
    // Twins: `g` takes the same steps without executions.
    let f = Fixture::new().await;
    let g = Fixture::new().await;
    // `mina` is related while she becomes an assignee, then no longer.
    f.relate(B).await;
    f.register_now(A, "mina", Irreversible).await.unwrap();
    f.unrelate(B).await;
    g.relate(B).await;
    g.unrelate(B).await;
    f.register_now(A, "zara", Reversible).await.unwrap();
    f.register_now(A, "zara", Reversible).await.unwrap();
    for viewer in MEMBERS {
        assert!(f.request_items(viewer).await.is_empty(), "viewer {viewer}");
    }
    let counting = Recording::new(f.store.clone());
    f.attention_with(OWNER, counting.clone()).await;
    let snapshots_before = counting.snapshots();

    f.clock.set_time(NOW_MS + 60_000);
    g.clock.set_time(NOW_MS + 60_000);
    f.revise_material().await;
    g.revise_material().await;
    let t = f.version().await;
    let since = f.requests()[0].0.recorded_at;

    for viewer in [OWNER, A] {
        let items = f.request_items(viewer).await;
        assert_eq!(items.len(), 3, "viewer {viewer}");
        let mut keys = BTreeSet::new();
        for (index, item) in items.iter().enumerate() {
            let number = index as u64 + 1;
            let (reason, impact) = if number == 1 {
                (
                    "Execution 1 is halted pending a joint judgment after reconsideration 1 of official version 1 opened.".to_string(),
                    HALTED_IMPACT,
                )
            } else {
                (
                    format!("Execution {number} needs a joint judgment after reconsideration 1 of official version 1 opened."),
                    NEEDED_IMPACT,
                )
            };
            assert_eq!(item.reason, reason, "viewer {viewer}");
            assert_eq!(item.impact, impact);
            assert_eq!(
                item.action,
                format!("State your judgment on Execution {number}.")
            );
            assert_eq!(item.category, AttentionCategoryWire::ChangesAffectingMe);
            assert_eq!(item.importance, AttentionImportanceWire::Normal);
            assert_eq!(item.links, request_links(number, t), "viewer {viewer}");
            assert_eq!(item.topic_id, f.topic);
            assert_eq!(item.since_micros, since);
            assert_eq!(item.premise, None);
            assert_eq!(item.conditions, None);
            let json = serde_json::to_string(item).unwrap();
            assert_eq!(
                json.matches(&f.topic.to_string()).count(),
                1,
                "only the topic id: {json}"
            );
            assert!(!has_uuid(&item.item_key));
            keys.insert(item.item_key.clone());
        }
        assert_eq!(keys.len(), 3);
    }
    // Neither the unrelated member nor the assignee who is not a judge.
    for viewer in [B, C] {
        assert!(f.request_items(viewer).await.is_empty(), "viewer {viewer}");
    }
    // The list reads no more snapshots than before the requests.
    let counting = Recording::new(f.store.clone());
    f.attention_with(OWNER, counting.clone()).await;
    assert_eq!(counting.snapshots(), snapshots_before);
    // Every other item is what the twin without executions lists.
    for viewer in MEMBERS {
        let normalize = |items: Vec<AttentionItemWire>| {
            let mut items: Vec<_> = items
                .into_iter()
                .filter(|item| !item.reason.starts_with("Execution "))
                .map(|mut item| {
                    item.item_key.clear();
                    item
                })
                .collect();
            items.sort_by(|left, right| {
                (&left.reason, &left.impact).cmp(&(&right.reason, &right.impact))
            });
            items
        };
        assert_eq!(
            normalize(f.attention(viewer).await),
            normalize(g.attention(viewer).await),
            "viewer {viewer}"
        );
    }

    // A stated on execution 1: A's item goes, the owner's stays.
    f.judge_now(A, 1, Stop).await.unwrap();
    assert_eq!(f.request_reasons(A).await.len(), 2);
    assert_eq!(f.request_items(OWNER).await.len(), 3);
    // The owner too: Stop holds and nobody is asked about it any more.
    assert_eq!(f.judge_now(OWNER, 1, Stop).await.unwrap().held, Some(Stop));
    for viewer in [OWNER, A] {
        assert_eq!(f.request_items(viewer).await.len(), 2, "viewer {viewer}");
    }
    // A completed execution asks nobody.
    f.progress_now(A, 2, true).await.unwrap();
    for viewer in [OWNER, A] {
        let reasons = f.request_reasons(viewer).await;
        assert_eq!(reasons.len(), 1, "viewer {viewer}");
        assert!(reasons[0].starts_with("Execution 3 "));
    }
    // A judgment that holds ends the last request.
    for judge in [OWNER, A] {
        f.judge_now(judge, 3, Maintain).await.unwrap();
    }
    for viewer in MEMBERS {
        assert!(f.request_items(viewer).await.is_empty(), "viewer {viewer}");
    }
    assert_openings_request_judgments(&f.store);
    assert_openings_request_judgments(&g.store);
}

#[tokio::test]
async fn a_judge_added_or_removed_while_requested_recomputes_the_round_and_keeps_the_request() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Irreversible).await.unwrap();
    f.revise_material().await;
    // mina becomes related: a required judge, asked too.
    f.relate(B).await;
    assert_eq!(f.request_items(B).await.len(), 1);
    for judge in [OWNER, A] {
        assert_eq!(f.judge_now(judge, 1, Resume).await.unwrap().held, None);
    }
    let wire = f.execution(C, 1).await;
    assert_eq!(
        (wire.state, wire.pending_reason),
        (ExecutionStateWire::Halted, Some(PendingReasonWire::Missing))
    );
    // mina is no longer related: everyone left stated Resume, nothing held.
    f.unrelate(B).await;
    assert!(f.request_items(B).await.is_empty());
    let wire = f.execution(C, 1).await;
    assert_eq!(
        (wire.state, wire.pending_reason),
        (
            ExecutionStateWire::Halted,
            Some(PendingReasonWire::JudgesChanged)
        )
    );
    assert!(wire.judgment_request.is_some(), "the request stays");
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(HALTED)));
    // A judge states again: it holds.
    assert_eq!(f.judge_now(A, 1, Resume).await.unwrap().held, Some(Resume));
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::Resumed);
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn permissions_and_not_found_stay_as_in_5_3_while_halted() {
    let f = Fixture::new().await;
    f.relate(B).await;
    f.register_now(A, "mina", Irreversible).await.unwrap();
    f.unrelate(B).await;
    f.revise_material().await;
    let before = f.store.event_count();
    // Neither related nor the assignee: the permission refusal comes first.
    assert_eq!(
        f.progress_now(C, 1, false).await,
        Err(invalid(NOT_RECORDER))
    );
    assert_eq!(f.judge_now(C, 1, Resume).await, Err(invalid(NOT_JUDGE)));
    // The assignee while a member records progress only once resumed.
    assert_eq!(f.progress_now(B, 1, false).await, Err(invalid(HALTED)));
    assert_eq!(f.judge_now(B, 1, Resume).await, Err(invalid(NOT_JUDGE)));
    // Outsiders and missing topics look alike.
    assert_eq!(
        f.progress_now(OUTSIDER, 1, false).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        f.judge_now(OUTSIDER, 1, Resume).await,
        Err(WorkbenchError::NotFound)
    );
    for (viewer, topic) in [(OUTSIDER, f.topic), (A, id(0x5707_0404))] {
        assert_eq!(
            f.service()
                .read_reflected(id(viewer), topic)
                .await
                .map(|_| ()),
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), before);
    let assignee = f.execution(B, 1).await;
    assert!(assignee.viewer_may_record_progress);
    assert!(assignee.allowed_judgments.is_empty());
    assert_openings_request_judgments(&f.store);
}

#[tokio::test]
async fn another_topic_keeps_its_executions_and_attention() {
    let store = Arc::new(MemoryCommitPort::default());
    let first = Fixture::in_store(store.clone(), 0).await;
    let second = Fixture::in_store(store.clone(), 1).await;
    assert_ne!(first.topic, second.topic);
    for f in [&first, &second] {
        f.officialize(Vec::new()).await;
        f.register_now(A, "zara", Irreversible).await.unwrap();
    }
    let stream = second.execution_events();
    let read = second.read(C).await;
    first.revise_material().await;
    assert_eq!(first.requested(), [(1, 1, 1, Halted)]);
    assert_eq!(second.execution_events(), stream);
    assert_eq!(second.read(C).await, read);
    assert_eq!(read.executions[0].state, ExecutionStateWire::NotJudged);
    for viewer in MEMBERS {
        assert!(
            second.request_items(viewer).await.is_empty(),
            "viewer {viewer}"
        );
    }
    second.progress_now(A, 1, false).await.expect("untouched");
    assert_openings_request_judgments(&store);
}

#[tokio::test]
async fn a_ledger_from_before_the_freeze_requests_nothing_retroactively() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Irreversible).await.unwrap();
    let agreed = f.version().await;
    let cause = ChangeCause {
        kind: ChangeCauseKind::MaterialRevised,
        target: ChangeTarget::Material { id: f.material },
        event_id: Uuid::from_u128(0xF1F1),
    };
    // A cause batch recorded before story 5.9: the opening without requests.
    // (This is exactly what the freeze invariant excludes for new batches.)
    f.raw(vec![
        (
            f.topic,
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: f.topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: id(OWNER),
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
    assert_eq!(f.openings().len(), 1);
    // Decoded as it is: no request, no halt, the 5.3 key set.
    let wire = f.execution(C, 1).await;
    assert_eq!(wire.state, ExecutionStateWire::NotJudged);
    assert_eq!(wire.judgment_request, None);
    assert!(!serde_json::to_string(&wire)
        .unwrap()
        .contains("judgment_request"));
    for viewer in [OWNER, A] {
        assert!(f.request_items(viewer).await.is_empty());
    }
    f.progress_now(A, 1, false).await.expect("not halted");
    // A further cause while it is open requests nothing either.
    f.revise_material().await;
    assert!(f.requests().is_empty());
    // Closed and opened again by a new cause: requested from now on.
    f.close_without_change().await;
    f.revise_material().await;
    assert_eq!(f.requested(), [(1, 1, 2, Halted)]);
    assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::Halted);
}

#[tokio::test]
async fn a_failed_opening_commit_leaves_no_request_and_its_replay_adds_nothing() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        f.register_now(A, "zara", Irreversible).await.unwrap();
        let count = f.store.event_count();
        let command = f.command();
        let action = f.revision();
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.workbench_with(
                f.store.as_ref(),
                f.store.clone(),
                OWNER,
                command,
                action.clone()
            )
            .await
            .map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{stage:?}"
        );
        // Neither the source, the opening nor the request.
        assert_eq!(f.store.event_count(), count, "{stage:?}");
        assert!(f.openings().is_empty() && f.requests().is_empty());
        assert_eq!(f.execution(C, 1).await.state, ExecutionStateWire::NotJudged);
        // The retry commits all of it once; replaying it adds nothing.
        f.workbench_with(
            f.store.as_ref(),
            f.store.clone(),
            OWNER,
            command,
            action.clone(),
        )
        .await
        .unwrap();
        assert_eq!(f.requested(), [(1, 1, 1, Halted)], "{stage:?}");
        let committed = f.store.event_count();
        f.workbench_with(f.store.as_ref(), f.store.clone(), OWNER, command, action)
            .await
            .unwrap();
        assert_eq!(f.store.event_count(), committed, "{stage:?}: the replay");
        assert_eq!(f.requests().len(), 1);
        assert_openings_request_judgments(&f.store);
    }
}
