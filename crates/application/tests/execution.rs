// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Execution records against the in-memory ledger: related members register
//! executions linked to the current official version on the topic's one
//! execution stream, related members and the assignee record progress, and a
//! judgment holds only when the topic owner and every current related member
//! state the same judgment in one round. Batches declare exactly the topic,
//! (official) and execution streams with no topic-wide guard; the person
//! check and input validation make no port call; replays are served only
//! after the membership and permission checks; reads name current members
//! only and carry no identifiers; and nothing outside the execution stream
//! changes.

use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::{
    canonicalize, execution_stream_id, fold_executions, handle_agreement, handle_membership,
    handle_open_topic, handle_understanding, handle_workbench, official_stream_id,
    officialize_decision, record_execution_progress, register_execution, state_execution_judgment,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, ClockPort, CommandExecutionGuard, CommentAdded,
    CommentVisibility, CommitBatch, CommitPort, CommitReceipt, DomainEvent, EventHeader,
    ExecutionEvent, ExecutionJudgment, ExecutionReceipt, ExecutionRegistered, ExecutionService,
    ExpectedStreamVersion, HeldStatement, IdPort, IdempotencyKey, IdempotencyRecord,
    LedgerPosition, MembershipAction, MembershipRequest, OfficialContentService,
    OfficializeDecisionRequest, OpenTopicRequest, PortError, Principal,
    RecordExecutionProgressRequest, RecordedDomainEvent, RegisterExecutionRequest, Reversibility,
    StateExecutionJudgmentRequest, TopicAccessSnapshot, TopicAgreementService, TopicCommandPorts,
    TopicUnderstandingService, TopicWorkbenchService, UnderstandingReads, Uuid, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    execution::{
        ExecutionJudgmentWire, ExecutionStateWire, ExecutionWire, ExecutionsWire,
        PendingReasonWire, ReversibilityWire, RoundStatusWire,
    },
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
};
use parking_lot::Mutex;

use ideapot_application::ExecutionJudgment::{Maintain, Restrict, Resume, Stop};

/// Topic owner `owner`, related.
const OWNER: u128 = 1;
/// Related member `zara`.
const A: u128 = 2;
/// Member `mina`, related only where a test relates her.
const B: u128 = 3;
/// Member `yuna`, never related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;

const NOT_HUMAN: MessageCodeWire = MessageCodeWire::PersonRequired;
const NOT_RELATED: MessageCodeWire = MessageCodeWire::ExecutionNotRelated;
const NO_OFFICIAL: MessageCodeWire = MessageCodeWire::ExecutionNeedsOfficial;
const INVALID_ASSIGNEE: MessageCodeWire = MessageCodeWire::Choose {
    field: RefusalFieldWire::ExecutionAssignee,
};
const NO_SUCH: MessageCodeWire = MessageCodeWire::NotFound;
const NOT_RECORDER: MessageCodeWire = MessageCodeWire::ExecutionNotRecorder;
const NOT_JUDGE: MessageCodeWire = MessageCodeWire::ExecutionNotJudge;
const COMPLETED: MessageCodeWire = MessageCodeWire::ExecutionCompleted;
const STOPPED: MessageCodeWire = MessageCodeWire::ExecutionStopped;
const RESUME_NOT_STOPPED: MessageCodeWire = MessageCodeWire::ExecutionJudgmentResume;
const STOPPED_NEEDS_RESUME: MessageCodeWire = MessageCodeWire::ExecutionJudgmentStopped;
const CONDITIONS_REQUIRED: MessageCodeWire = MessageCodeWire::Required {
    field: RefusalFieldWire::ExecutionConditions,
};
const FORMER: &str = "a former member";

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

fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn register_digest(
    topic: Uuid,
    official_version: u64,
    reversibility: u8,
    assignee: &str,
    name: &str,
    description: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-register-v1");
    hasher.update(topic.as_bytes());
    hasher.update(official_version.to_be_bytes());
    hasher.update([reversibility]);
    lp(&mut hasher, assignee);
    lp(&mut hasher, name);
    lp(&mut hasher, description);
    hasher.finalize().into()
}

fn progress_digest(
    topic: Uuid,
    number: u64,
    version: u64,
    completes: bool,
    note: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-progress-v1");
    hasher.update(topic.as_bytes());
    hasher.update(number.to_be_bytes());
    hasher.update(version.to_be_bytes());
    hasher.update([u8::from(completes)]);
    lp(&mut hasher, note);
    hasher.finalize().into()
}

fn judgment_digest(
    topic: Uuid,
    number: u64,
    version: u64,
    judgment: u8,
    conditions: Option<&str>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-judgment-v1");
    hasher.update(topic.as_bytes());
    hasher.update(number.to_be_bytes());
    hasher.update(version.to_be_bytes());
    hasher.update([judgment]);
    lp(&mut hasher, REASON);
    hasher.update([u8::from(conditions.is_some())]);
    if let Some(conditions) = conditions {
        lp(&mut hasher, conditions);
    }
    lp(&mut hasher, REVIEW);
    hasher.finalize().into()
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

fn handles(execution: &ExecutionWire) -> Vec<&str> {
    execution
        .judges
        .iter()
        .map(|judge| judge.handle.as_str())
        .collect()
}

/// Owner `owner` and `zara` (A) related, `mina` (B) and `yuna` (C) members;
/// a Topic-members material for context changes and A's key question for
/// understanding checks.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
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
        f.officialize().await;
        f
    }

    /// A topic without official content.
    async fn bare() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [(OWNER, "owner"), (A, "zara"), (B, "mina"), (C, "yuna")] {
            store.set_handle(id(member), handle);
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            topic: Uuid::nil(),
            material: Uuid::nil(),
            material_version: AtomicU64::new(1),
            question: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = f.open_topic().await;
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
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn open_topic(&self) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: self.command(),
                title: "Pilot".into(),
                purpose: "Decide the pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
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

    async fn workbench(
        &self,
        who: u128,
        action: WorkbenchActionWire,
    ) -> Result<Uuid, WorkbenchError> {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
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

    async fn state_agree(&self, who: u128, wording_version: u64) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version,
            position: "Agree".into(),
            reason: "Agreement reason".into(),
            audience: "RelatedMembers".into(),
        };
        self.agreement(who, action).await;
    }

    async fn officialize_now(&self) {
        officialize_decision(
            &TopicCommandPorts {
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
        .expect("officialized");
    }

    /// Official version 1: A proposes, the owner and A check their
    /// understanding and agree, and A officializes.
    async fn officialize(&self) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: "Run the bounded pilot".into(),
            conditions: "Only reversible steps".into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        };
        self.agreement(A, action).await;
        for member in [OWNER, A] {
            self.align(member).await;
        }
        for member in [OWNER, A] {
            self.state_agree(member, 1).await;
        }
        self.officialize_now().await;
    }

    /// The next official version: a revised wording both related members agree to.
    async fn officialize_again(&self) {
        let wording_version = self.wording_version();
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version,
            wording: "Run the two-team pilot".into(),
            conditions: String::new(),
            uncertainty: "Demand is unknown".into(),
            reason: "Scope grew".into(),
            premises: Vec::new(),
        };
        self.agreement(A, action).await;
        for member in [OWNER, A] {
            self.state_agree(member, wording_version + 1).await;
        }
        self.officialize_now().await;
    }

    /// The owner revises the Topic-members material: the topic advances.
    async fn advance(&self) {
        let version = self.material_version.fetch_add(1, Ordering::SeqCst);
        let before = self.version().await;
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseMaterial {
                material_id: self.material,
                version,
                filename: "memo.md".into(),
                body: format!("Revised {version}"),
                reason: "Revision reason".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("material revision");
        assert_eq!(self.version().await, before + 1, "the topic advanced");
    }

    /// A ledger commit attributed to no topic.
    async fn unrelated(&self) {
        let stream = self.command();
        let event = DomainEvent::CommentAdded(CommentAdded {
            comment_id: 1,
            author_id: id(OWNER).to_string(),
            body: "unrelated".into(),
            reputation_score: Default::default(),
            parent_id: None,
            visibility: CommentVisibility::Public,
        });
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version: 0,
                }],
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: self.ids.next_event_id(),
                        causation_id: stream,
                        correlation_id: stream,
                        actor: human(OWNER).actor,
                        recorded_at: self.clock.now_micros(),
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: vec![],
                attachment_writes: vec![],
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Unrelated".into(),
                        scope_marker: "unrelated".into(),
                        key: stream,
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("unrelated commit");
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

    fn wording_version(&self) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                )
            })
            .count() as u64
    }

    fn official_events(&self) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::DecisionOfficialized(_)))
            .collect()
    }

    fn official_version(&self) -> u64 {
        self.official_events().len() as u64
    }

    /// Every execution event of this topic with its header, in ledger order.
    fn execution_events(&self) -> Vec<(EventHeader, ExecutionEvent)> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::Execution(event) if event.topic_id() == self.topic => {
                    Some((recorded.header, event))
                }
                _ => None,
            })
            .collect()
    }

    /// The header id of `who`'s latest statement.
    fn latest_statement(&self, who: u128) -> Uuid {
        self.execution_events()
            .into_iter()
            .rev()
            .find_map(|(header, event)| match event {
                ExecutionEvent::ExecutionJudgmentStated(stated) if stated.judge == id(who) => {
                    Some(header.event_id)
                }
                _ => None,
            })
            .expect("statement")
    }

    /// The current version of execution `number` (0 when there is none).
    async fn execution_version(&self, number: u64) -> u64 {
        fold_executions(&self.snapshot().await)
            .unwrap()
            .get(number)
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

    /// A progress (or completion) request at the execution's current version.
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

    fn ports<'a>(&'a self, f: &'a Fixture) -> TopicCommandPorts<'a> {
        TopicCommandPorts {
            commit: self,
            reads: self,
            ids: &f.ids,
            clock: f.clock.as_ref(),
        }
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
        self.store.workbench_snapshot(topic_id).await
    }
}

/// What lands between an executions read's snapshot and its access recheck.
enum Change {
    Remove(u128),
    Advance,
    Unrelated,
}

/// Commits `change` when the executions read rechecks access.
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
            Change::Remove(member) => {
                self.fixture.member(member, MembershipAction::Remove).await;
            }
            Change::Advance => self.fixture.advance().await,
            Change::Unrelated => self.fixture.unrelated().await,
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

#[tokio::test]
async fn a_related_member_registers_on_the_execution_stream_without_a_topic_guard() {
    let f = Fixture::new().await;
    let version = f.version().await;
    let official_event = f.official_events()[0].header.event_id;
    let recording = Recording::new(f.store.clone());
    let command = f.command();
    let receipt = register_execution(
        &recording.ports(&f),
        &human(A),
        RegisterExecutionRequest {
            topic_id: f.topic,
            command_id: command,
            official_version: 1,
            name: "  Pilot rollout  ".into(),
            description: "\nRoll out\nto two teams  ".into(),
            assignee: " owner ".into(),
            reversibility: Reversibility::Reversible,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        (receipt.number, receipt.version, receipt.held),
        (1, 1, None)
    );
    assert!(!receipt.cursor.is_empty());

    let batch = recording.batch();
    // Exactly the topic, official and execution streams; no topic guard.
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            },
            ExpectedStreamVersion {
                stream_id: official_stream_id(f.topic),
                version: 1,
            },
            ExpectedStreamVersion {
                stream_id: execution_stream_id(f.topic),
                version: 0,
            },
        ]
    );
    assert_eq!(batch.topic_guard, None);
    assert!(batch.attachment_writes.is_empty());
    assert_eq!(batch.reservation_judged_at_micros, None);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(A),
            command_type: "RegisterExecution".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        register_digest(f.topic, 1, 0, "owner", NAME, DESCRIPTION)
    );
    assert_eq!(
        batch.idempotency.result_bytes,
        br#"{"number":1,"version":1,"held":null}"#
    );
    // The trimmed name and description, each a new version-1 body.
    let bodies: Vec<_> = batch
        .content_writes
        .iter()
        .map(|write| (write.reference.version, write.body.as_str()))
        .collect();
    assert_eq!(bodies, vec![(1, NAME), (1, DESCRIPTION)]);

    assert_eq!(batch.events.len(), 1);
    let recorded = &batch.events[0];
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) = &recorded.event
    else {
        panic!("a registration: {:?}", recorded.event);
    };
    assert_eq!(
        registered,
        &ExecutionRegistered {
            execution_id: registered.execution_id,
            number: 1,
            topic_id: f.topic,
            topic_version: version,
            registered_by: id(A),
            name: batch.content_writes[0].reference.clone(),
            description: batch.content_writes[1].reference.clone(),
            assignee: id(OWNER),
            official_version: 1,
            official_event_id: official_event,
            reversibility: Reversibility::Reversible,
        }
    );
    assert_eq!(recorded.header.stream_id, execution_stream_id(f.topic));
    assert_eq!(recorded.header.causation_id, command);
    assert_eq!(recorded.header.correlation_id, command);
    assert_eq!(recorded.header.actor, human(A).actor);
    assert_eq!(recorded.header.recorded_at, f.clock.now_micros());
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(f.store.events().last(), Some(recorded));
    for write in &batch.content_writes {
        assert_eq!(
            f.store.content(&write.reference).as_deref(),
            Some(write.body.as_str())
        );
    }
    assert_eq!(f.version().await, version, "the topic does not advance");

    // The next registration is number 2 on the same stream.
    let recording = Recording::new(f.store.clone());
    let second = register_execution(
        &recording.ports(&f),
        &human(OWNER),
        f.registration("zara", Reversibility::Unclassified),
    )
    .await
    .unwrap();
    assert_eq!((second.number, second.version), (2, 1));
    assert_eq!(
        recording.batch().expected_versions[2],
        ExpectedStreamVersion {
            stream_id: execution_stream_id(f.topic),
            version: 1,
        }
    );
}

#[tokio::test]
async fn registration_needs_official_content_a_related_registrant_and_a_related_assignee() {
    let bare = Fixture::bare().await;
    let before = bare.store.event_count();
    assert_eq!(
        bare.register_now(A, "owner", Reversibility::Reversible)
            .await,
        Err(invalid(NO_OFFICIAL))
    );
    assert_eq!(bare.store.event_count(), before);

    let f = Fixture::new().await;
    let before = f.store.event_count();
    for who in [B, C] {
        assert_eq!(
            f.register_now(who, "owner", Reversibility::Reversible)
                .await,
            Err(invalid(NOT_RELATED)),
            "member {who}"
        );
    }
    // An unrelated member, an unknown handle, a near miss and a blank value.
    for assignee in ["mina", "nobody", "Owner", "   "] {
        assert_eq!(
            f.register_now(A, assignee, Reversibility::Reversible).await,
            Err(invalid(INVALID_ASSIGNEE)),
            "assignee {assignee:?}"
        );
    }
    for official_version in [0, 2] {
        let request = RegisterExecutionRequest {
            official_version,
            ..f.registration("owner", Reversibility::Reversible)
        };
        assert_eq!(f.register(A, request).await, Err(WorkbenchError::Conflict));
    }
    assert_eq!(f.store.event_count(), before);
    assert!(f.execution_events().is_empty());

    // Previewed at official version 1, officialized again before the commit.
    let previewed = f.registration("owner", Reversibility::Reversible);
    f.officialize_again().await;
    assert_eq!(
        f.register(A, previewed).await,
        Err(WorkbenchError::Conflict)
    );
    let receipt = f
        .register_now(A, "owner", Reversibility::Reversible)
        .await
        .unwrap();
    assert_eq!(receipt.number, 1);
    let current = f.official_events()[1].header.event_id;
    match &f.execution_events()[0].1 {
        ExecutionEvent::ExecutionRegistered(registered) => {
            assert_eq!(registered.official_version, 2);
            assert_eq!(registered.official_event_id, current);
        }
        other => panic!("a registration: {other:?}"),
    }

    // An owner who is no longer related cannot register.
    f.unrelate(OWNER).await;
    assert_eq!(
        f.register_now(OWNER, "zara", Reversibility::Reversible)
            .await,
        Err(invalid(NOT_RELATED))
    );
}

#[tokio::test]
async fn the_person_check_and_input_validation_make_no_port_call() {
    let f = Fixture::new().await;
    f.register_now(A, "owner", Reversibility::Reversible)
        .await
        .unwrap();
    let recording = Recording::new(f.store.clone());
    let ports = recording.ports(&f);
    let before = f.store.event_count();
    let register = f.registration("owner", Reversibility::Reversible);
    let progress = f.progress_request(1, false).await;
    let judgment = f.judgment(1, Maintain).await;

    for kind in [ActorKind::Agent, ActorKind::System] {
        let who = principal(id(A).to_string(), kind);
        assert_eq!(
            register_execution(&ports, &who, register.clone()).await,
            Err(invalid(NOT_HUMAN))
        );
        assert_eq!(
            record_execution_progress(&ports, &who, progress.clone()).await,
            Err(invalid(NOT_HUMAN))
        );
        assert_eq!(
            state_execution_judgment(&ports, &who, judgment.clone()).await,
            Err(invalid(NOT_HUMAN))
        );
    }

    let long = |count: usize| "x".repeat(count);
    let registrations = [
        (
            RegisterExecutionRequest {
                name: "  ".into(),
                ..register.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionName,
            },
        ),
        (
            RegisterExecutionRequest {
                name: "Pilot\nrollout".into(),
                ..register.clone()
            },
            MessageCodeWire::OneLine {
                field: RefusalFieldWire::ExecutionName,
            },
        ),
        (
            RegisterExecutionRequest {
                name: long(121),
                ..register.clone()
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionName,
                limit: 120,
            },
        ),
        (
            RegisterExecutionRequest {
                description: " \n ".into(),
                ..register.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionDescription,
            },
        ),
        (
            RegisterExecutionRequest {
                description: "Ring\u{7}".into(),
                ..register.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionDescription,
            },
        ),
        (
            RegisterExecutionRequest {
                description: "Tab\there".into(),
                ..register.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionDescription,
            },
        ),
        (
            RegisterExecutionRequest {
                description: long(2001),
                ..register.clone()
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionDescription,
                limit: 2000,
            },
        ),
        (
            RegisterExecutionRequest {
                assignee: " ".into(),
                ..register.clone()
            },
            INVALID_ASSIGNEE,
        ),
    ];
    for (request, message) in registrations {
        assert_eq!(
            register_execution(&ports, &human(A), request).await,
            Err(invalid(message))
        );
    }

    let completion = RecordExecutionProgressRequest {
        completes: true,
        ..progress.clone()
    };
    let notes = [
        (
            RecordExecutionProgressRequest {
                note: " ".into(),
                ..progress.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionProgressNote,
            },
        ),
        (
            RecordExecutionProgressRequest {
                note: String::new(),
                ..completion.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionCompletionNote,
            },
        ),
        (
            RecordExecutionProgressRequest {
                note: "Esc\u{1b}".into(),
                ..progress.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionProgressNote,
            },
        ),
        (
            RecordExecutionProgressRequest {
                note: long(1001),
                ..completion
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionCompletionNote,
                limit: 1000,
            },
        ),
    ];
    for (request, message) in notes {
        assert_eq!(
            record_execution_progress(&ports, &human(A), request).await,
            Err(invalid(message))
        );
    }

    let judgments = [
        (
            StateExecutionJudgmentRequest {
                reason: " ".into(),
                ..judgment.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionReason,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                reason: "Bell\u{7}".into(),
                ..judgment.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionReason,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                reason: long(1001),
                ..judgment.clone()
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionReason,
                limit: 1000,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                conditions: None,
                ..judgment.clone()
            },
            CONDITIONS_REQUIRED,
        ),
        (
            StateExecutionJudgmentRequest {
                judgment: Restrict,
                conditions: Some(" \n ".into()),
                ..judgment.clone()
            },
            CONDITIONS_REQUIRED,
        ),
        (
            StateExecutionJudgmentRequest {
                judgment: Resume,
                conditions: None,
                ..judgment.clone()
            },
            CONDITIONS_REQUIRED,
        ),
        (
            StateExecutionJudgmentRequest {
                conditions: Some("Null\u{0}".into()),
                ..judgment.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionConditions,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                conditions: Some(long(1001)),
                ..judgment.clone()
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionConditions,
                limit: 1000,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                review_condition: "".into(),
                ..judgment.clone()
            },
            MessageCodeWire::Required {
                field: RefusalFieldWire::ExecutionReviewCondition,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                review_condition: "Del\u{7f}".into(),
                ..judgment.clone()
            },
            MessageCodeWire::ControlCharacters {
                field: RefusalFieldWire::ExecutionReviewCondition,
            },
        ),
        (
            StateExecutionJudgmentRequest {
                review_condition: long(501),
                ..judgment.clone()
            },
            MessageCodeWire::TooLong {
                field: RefusalFieldWire::ExecutionReviewCondition,
                limit: 500,
            },
        ),
    ];
    for (request, message) in judgments {
        assert_eq!(
            state_execution_judgment(&ports, &human(A), request).await,
            Err(invalid(message))
        );
    }
    assert_eq!(recording.calls.load(Ordering::SeqCst), 0);
    assert_eq!(f.store.event_count(), before);

    // At the limits, with line breaks in blocks, everything is accepted.
    let accepted = f
        .register(
            A,
            RegisterExecutionRequest {
                name: long(120),
                description: format!("{}\n{}", long(1000), long(999)),
                ..f.registration("owner", Reversibility::Reversible)
            },
        )
        .await
        .unwrap();
    assert_eq!(accepted.number, 2);
    let stop_without_conditions = StateExecutionJudgmentRequest {
        conditions: Some("   ".into()),
        review_condition: long(500),
        ..f.judgment(2, Stop).await
    };
    f.judge(OWNER, stop_without_conditions).await.unwrap();
    match &f.execution_events().last().unwrap().1 {
        ExecutionEvent::ExecutionJudgmentStated(stated) => assert_eq!(stated.conditions, None),
        other => panic!("a statement: {other:?}"),
    }
}

#[tokio::test]
async fn related_members_and_the_assignee_record_progress_until_completion() {
    let f = Fixture::new().await;
    f.relate(B).await;
    f.register_now(A, "mina", Reversibility::Reversible)
        .await
        .unwrap();
    // The assignee stays a member but is no longer related.
    f.unrelate(B).await;
    let before = f.store.event_count();
    assert_eq!(
        f.progress_now(C, 1, false).await,
        Err(invalid(NOT_RECORDER))
    );
    assert_eq!(f.progress_now(A, 9, false).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.store.event_count(), before);

    let recording = Recording::new(f.store.clone());
    let command = f.command();
    let request = RecordExecutionProgressRequest {
        command_id: command,
        ..f.progress_request(1, false).await
    };
    let receipt = record_execution_progress(&recording.ports(&f), &human(B), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.number, receipt.version, receipt.held),
        (1, 2, None)
    );
    let batch = recording.batch();
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version: f.version().await,
            },
            ExpectedStreamVersion {
                stream_id: execution_stream_id(f.topic),
                version: 1,
            },
        ]
    );
    assert_eq!(batch.topic_guard, None);
    assert_eq!(batch.content_writes.len(), 1);
    assert_eq!(batch.content_writes[0].body, NOTE);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(B),
            command_type: "RecordExecutionProgress".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        progress_digest(f.topic, 1, 1, false, NOTE)
    );
    assert!(matches!(
        batch.events[0].event,
        DomainEvent::Execution(ExecutionEvent::ExecutionProgressRecorded(_))
    ));

    assert_eq!(f.progress_now(A, 1, false).await.unwrap().version, 3);
    // A view from before the last record is stale.
    let stale = RecordExecutionProgressRequest {
        version: 2,
        ..f.progress_request(1, false).await
    };
    assert_eq!(f.progress(B, stale).await, Err(WorkbenchError::Conflict));

    let recording = Recording::new(f.store.clone());
    let completion = f.progress_request(1, true).await;
    let completed = record_execution_progress(&recording.ports(&f), &human(B), completion)
        .await
        .unwrap();
    assert_eq!(completed.version, 4);
    let batch = recording.batch();
    assert_eq!(batch.idempotency.key.command_type, "CompleteExecution");
    assert!(matches!(
        batch.events[0].event,
        DomainEvent::Execution(ExecutionEvent::ExecutionCompleted(_))
    ));

    let before = f.store.event_count();
    for completes in [false, true] {
        assert_eq!(
            f.progress_now(B, 1, completes).await,
            Err(invalid(COMPLETED))
        );
    }
    assert_eq!(f.judge_now(A, 1, Stop).await, Err(invalid(COMPLETED)));
    assert_eq!(f.store.event_count(), before);

    let view = f.execution(C, 1).await;
    assert!(view.completed);
    assert_eq!(view.version, 4);
    let progress: Vec<_> = view
        .progress
        .iter()
        .map(|record| {
            (
                record.recorded_by.as_str(),
                record.note.as_str(),
                record.completes,
            )
        })
        .collect();
    assert_eq!(
        progress,
        vec![
            ("mina", NOTE, false),
            ("zara", NOTE, false),
            ("mina", NOTE, true)
        ]
    );
    assert!(view.allowed_judgments.is_empty());
    assert!(f.execution(B, 1).await.viewer_may_record_progress);
    assert!(!view.viewer_may_record_progress);
}

#[tokio::test]
async fn a_judgment_holds_only_when_every_required_judge_states_the_same_one() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversibility::Irreversible)
        .await
        .unwrap();
    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    assert_eq!(
        (view.round, view.round_status),
        (1, RoundStatusWire::NotStated)
    );
    assert_eq!(view.pending_reason, None);
    assert_eq!(handles(&view), vec!["owner", "zara"]);
    assert!(view.judges[0].owner && view.judges[0].related);
    assert!(!view.judges[1].owner && view.judges[1].related);
    assert!(view.held.is_empty());

    // One of two judges stated: pending, nothing changes, progress continues.
    let first = f.judge_now(OWNER, 1, Stop).await.unwrap();
    assert_eq!((first.number, first.version, first.held), (1, 2, None));
    let view = f.execution(C, 1).await;
    assert_eq!(view.round_status, RoundStatusWire::Pending);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::Missing));
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    let statement = view.judges[0].statement.clone().unwrap();
    assert_eq!(statement.judge, "owner");
    assert_eq!(statement.judgment, ExecutionJudgmentWire::Stop);
    assert_eq!(statement.reason, REASON);
    assert_eq!(statement.conditions, None);
    assert_eq!(statement.review_condition, REVIEW);
    assert_eq!(view.judges[1].statement, None);
    assert_eq!(f.progress_now(A, 1, false).await.unwrap().version, 3);

    // Different judgments do not hold.
    f.judge_now(A, 1, Maintain).await.unwrap();
    let view = f.execution(C, 1).await;
    assert_eq!(view.pending_reason, Some(PendingReasonWire::Differ));
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    assert_eq!(
        view.judges[1]
            .statement
            .as_ref()
            .unwrap()
            .conditions
            .as_deref(),
        Some(CONDITIONS)
    );

    // The same judgment from every judge holds in the same batch.
    let owner_statement = f.latest_statement(OWNER);
    let version = f.version().await;
    let recording = Recording::new(f.store.clone());
    let request = f.judgment(1, Stop).await;
    let command = request.command_id;
    let held = state_execution_judgment(&recording.ports(&f), &human(A), request)
        .await
        .unwrap();
    assert_eq!((held.version, held.held), (6, Some(Stop)));
    let batch = recording.batch();
    assert_eq!(
        batch.expected_versions,
        vec![
            ExpectedStreamVersion {
                stream_id: f.topic,
                version,
            },
            ExpectedStreamVersion {
                stream_id: execution_stream_id(f.topic),
                version: 4,
            },
        ]
    );
    assert_eq!(batch.topic_guard, None);
    // The reason and the review condition; a Stop states no conditions here.
    assert_eq!(batch.content_writes.len(), 2);
    assert_eq!(
        batch.idempotency.key,
        IdempotencyKey {
            principal_id: id(A),
            command_type: "StateExecutionJudgment".into(),
            scope_marker: f.topic.to_string(),
            key: command,
        }
    );
    assert_eq!(
        batch.idempotency.request_digest,
        judgment_digest(f.topic, 1, 4, 2, None)
    );
    assert_eq!(batch.events.len(), 2);
    for recorded in &batch.events {
        assert_eq!(recorded.header.stream_id, execution_stream_id(f.topic));
        assert_eq!(recorded.header.causation_id, command);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    }
    let statement_id = batch.events[0].header.event_id;
    match (&batch.events[0].event, &batch.events[1].event) {
        (
            DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentStated(stated)),
            DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(holding)),
        ) => {
            assert_eq!(
                (stated.judge, stated.judgment, stated.round),
                (id(A), Stop, 1)
            );
            assert_eq!(stated.topic_version, version);
            assert_eq!((holding.round, holding.judgment), (1, Stop));
            assert_eq!(holding.topic_version, version);
            assert_eq!(
                holding.statements,
                vec![
                    HeldStatement {
                        judge: id(OWNER),
                        statement_id: owner_statement,
                    },
                    HeldStatement {
                        judge: id(A),
                        statement_id,
                    },
                ]
            );
        }
        other => panic!("a statement and its holding: {other:?}"),
    }

    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Stopped);
    assert_eq!(
        (view.round, view.round_status),
        (2, RoundStatusWire::NotStated)
    );
    assert_eq!(view.version, 6);
    assert_eq!(view.held.len(), 1);
    assert_eq!(
        (
            view.held[0].round,
            view.held[0].judgment,
            view.held[0].topic_version
        ),
        (1, ExecutionJudgmentWire::Stop, version)
    );
    let judges: Vec<_> = view.held[0]
        .statements
        .iter()
        .map(|statement| (statement.judge.as_str(), statement.judgment))
        .collect();
    assert_eq!(
        judges,
        vec![
            ("owner", ExecutionJudgmentWire::Stop),
            ("zara", ExecutionJudgmentWire::Stop)
        ]
    );
    assert!(view.judges.iter().all(|judge| judge.statement.is_none()));

    // Stopped: no progress or completion, only Stop or Resume.
    let before = f.store.event_count();
    for completes in [false, true] {
        assert_eq!(f.progress_now(A, 1, completes).await, Err(invalid(STOPPED)));
    }
    for judgment in [Maintain, Restrict] {
        assert_eq!(
            f.judge_now(OWNER, 1, judgment).await,
            Err(invalid(STOPPED_NEEDS_RESUME))
        );
    }
    assert_eq!(f.store.event_count(), before);
    assert_eq!(
        f.execution(OWNER, 1).await.allowed_judgments,
        vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
    );

    // One Resume is not enough.
    f.judge_now(OWNER, 1, Resume).await.unwrap();
    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Stopped);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::Missing));
    assert_eq!(f.progress_now(A, 1, false).await, Err(invalid(STOPPED)));

    // Every judge's Resume lifts it.
    let resumed = f.judge_now(A, 1, Resume).await.unwrap();
    assert_eq!(resumed.held, Some(Resume));
    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Resumed);
    let rounds: Vec<_> = view
        .held
        .iter()
        .map(|held| (held.round, held.judgment))
        .collect();
    assert_eq!(
        rounds,
        vec![
            (2, ExecutionJudgmentWire::Resume),
            (1, ExecutionJudgmentWire::Stop)
        ],
        "newest first"
    );
    f.progress_now(A, 1, false).await.unwrap();
    assert_eq!(
        f.judge_now(OWNER, 1, Resume).await,
        Err(invalid(RESUME_NOT_STOPPED))
    );
    assert_eq!(
        f.execution(OWNER, 1).await.allowed_judgments,
        vec![
            ExecutionJudgmentWire::Maintain,
            ExecutionJudgmentWire::Restrict,
            ExecutionJudgmentWire::Stop
        ]
    );
}

#[tokio::test]
async fn restricted_executions_keep_progressing_and_non_judges_cannot_state() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    let before = f.store.event_count();
    assert_eq!(f.judge_now(C, 1, Stop).await, Err(invalid(NOT_JUDGE)));
    assert_eq!(
        f.judge_now(A, 1, Resume).await,
        Err(invalid(RESUME_NOT_STOPPED))
    );
    assert_eq!(f.judge_now(A, 7, Stop).await, Err(invalid(NO_SUCH)));
    assert_eq!(f.store.event_count(), before);
    assert!(f.execution(C, 1).await.allowed_judgments.is_empty());

    f.judge_now(OWNER, 1, Restrict).await.unwrap();
    assert_eq!(
        f.judge_now(A, 1, Restrict).await.unwrap().held,
        Some(Restrict)
    );
    let view = f.execution(A, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Restricted);
    assert_eq!(
        view.held[0].statements[0].conditions.as_deref(),
        Some(CONDITIONS)
    );
    f.progress_now(A, 1, false).await.unwrap();
    f.progress_now(A, 1, true).await.unwrap();
    assert!(f.execution(A, 1).await.completed);
}

#[tokio::test]
async fn a_related_member_added_mid_round_must_state_and_recorded_holdings_stay() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    f.judge_now(OWNER, 1, Maintain).await.unwrap();
    f.judge_now(A, 1, Maintain).await.unwrap();
    f.relate(B).await;
    let view = f.execution(C, 1).await;
    assert_eq!(handles(&view), vec!["owner", "mina", "zara"]);
    assert_eq!(view.state, ExecutionStateWire::Maintained);
    assert_eq!(view.held.len(), 1);
    assert_eq!(view.held[0].statements.len(), 2);
    assert_eq!(
        (view.round, view.round_status),
        (2, RoundStatusWire::NotStated)
    );

    f.judge_now(OWNER, 1, Restrict).await.unwrap();
    assert_eq!(f.judge_now(A, 1, Restrict).await.unwrap().held, None);
    let view = f.execution(C, 1).await;
    assert_eq!(view.pending_reason, Some(PendingReasonWire::Missing));
    assert_eq!(view.state, ExecutionStateWire::Maintained);
    assert_eq!(view.judges[1].handle, "mina");
    assert_eq!(view.judges[1].statement, None);

    assert_eq!(
        f.judge_now(B, 1, Restrict).await.unwrap().held,
        Some(Restrict)
    );
    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Restricted);
    assert_eq!(view.held[0].round, 2);
    assert_eq!(view.held[0].statements.len(), 3);
    assert_eq!(view.held[1].judgment, ExecutionJudgmentWire::Maintain);
}

#[tokio::test]
async fn removing_a_judge_never_completes_a_judgment_by_itself() {
    let f = Fixture::new().await;
    f.relate(B).await;
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    f.judge_now(OWNER, 1, Stop).await.unwrap();
    f.judge_now(A, 1, Stop).await.unwrap();
    f.judge_now(B, 1, Maintain).await.unwrap();
    assert_eq!(
        f.execution(C, 1).await.pending_reason,
        Some(PendingReasonWire::Differ)
    );
    let before = f.store.event_count();
    f.member(B, MembershipAction::Remove).await;
    assert_eq!(f.store.event_count(), before + 1, "only the removal");
    let view = f.execution(C, 1).await;
    assert_eq!(handles(&view), vec!["owner", "zara"]);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::JudgesChanged));
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    assert!(view.held.is_empty());

    // A remaining judge states again: now it holds for the current judges.
    assert_eq!(f.judge_now(A, 1, Stop).await.unwrap().held, Some(Stop));
    let view = f.execution(C, 1).await;
    assert_eq!(view.state, ExecutionStateWire::Stopped);
    assert_eq!(view.held[0].statements.len(), 2);
    let holding = f
        .execution_events()
        .into_iter()
        .rev()
        .find_map(|(_, event)| match event {
            ExecutionEvent::ExecutionJudgmentHeld(holding) => Some(holding),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        holding.statements,
        vec![
            HeldStatement {
                judge: id(OWNER),
                statement_id: f.latest_statement(OWNER),
            },
            HeldStatement {
                judge: id(A),
                statement_id: f.latest_statement(A),
            },
        ]
    );
}

#[tokio::test]
async fn nothing_holds_without_the_owner_as_a_member_or_with_a_single_judge() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    f.member(OWNER, MembershipAction::Remove).await;
    assert_eq!(f.judge_now(A, 1, Stop).await.unwrap().held, None);
    let view = f.execution(C, 1).await;
    assert_eq!(handles(&view), vec!["zara"]);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::OwnerNotMember));
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    assert_eq!(view.registered_by, "zara");

    // Back as a member (no longer related), the owner is a judge again.
    f.member(OWNER, MembershipAction::Admit).await;
    let view = f.execution(C, 1).await;
    assert_eq!(handles(&view), vec!["owner", "zara"]);
    assert!(view.judges[0].owner && !view.judges[0].related);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::Missing));
    assert_eq!(f.judge_now(OWNER, 1, Stop).await.unwrap().held, Some(Stop));

    let single = Fixture::new().await;
    single
        .register_now(A, "owner", Reversibility::Reversible)
        .await
        .unwrap();
    single.member(A, MembershipAction::Remove).await;
    assert_eq!(single.judge_now(OWNER, 1, Stop).await.unwrap().held, None);
    let view = single.execution(OWNER, 1).await;
    assert_eq!(handles(&view), vec!["owner"]);
    assert_eq!(view.pending_reason, Some(PendingReasonWire::TooFewJudges));
    assert_eq!(view.state, ExecutionStateWire::NotJudged);
    assert_eq!(view.registered_by, FORMER);
}

#[tokio::test]
async fn a_stale_view_conflicts_and_a_concurrent_write_to_a_declared_stream_wins() {
    let f = Arc::new(Fixture::new().await);
    for _ in 0..2 {
        f.register_now(A, "zara", Reversibility::Reversible)
            .await
            .unwrap();
    }
    // A judgment previewed before another statement on the same execution.
    let previewed = f.judgment(1, Stop).await;
    f.judge_now(A, 1, Maintain).await.unwrap();
    let before = f.store.event_count();
    assert_eq!(
        f.judge(OWNER, previewed).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);

    // Another execution's record and a topic stream change both land between
    // the snapshot and the commit; the command then commits on retry. A
    // recorded cause opens reconsideration of official version 1, whose
    // judgment requests change execution 1 too (story 5.9), so only a fresh
    // view of it commits after that change.
    for change in 0..2 {
        let request = f.judgment(1, Stop).await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let first = request.clone();
        let pending = tokio::spawn(async move { writer.judge(OWNER, first).await });
        hold.wait_held().await;
        match change {
            0 => {
                f.progress_now(A, 2, false).await.unwrap();
            }
            _ => f.advance().await,
        }
        let before = f.store.event_count();
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "change {change}"
        );
        assert_eq!(f.store.event_count(), before);
        if change == 0 {
            // Judged again on a new snapshot: execution 1 is unchanged.
            f.judge(OWNER, request).await.unwrap();
        } else {
            assert_eq!(
                f.judge(OWNER, request).await,
                Err(WorkbenchError::Conflict),
                "the judgment request moved execution 1 to a new round"
            );
            assert_eq!(f.store.event_count(), before);
            f.judge_now(OWNER, 1, Stop).await.unwrap();
        }
    }

    // No topic-wide guard: a commit attributed to no topic, or to another
    // topic, never conflicts with an execution command.
    let other = f.open_topic().await;
    for change in 0..2 {
        let request = f.progress_request(2, false).await;
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn(async move { writer.progress(A, request).await });
        hold.wait_held().await;
        match change {
            0 => f.unrelated().await,
            _ => {
                handle_membership(
                    f.store.as_ref(),
                    f.store.clone(),
                    &f.ids,
                    f.clock.as_ref(),
                    &human(OWNER),
                    MembershipRequest {
                        command_id: f.command(),
                        topic_id: other,
                        member_id: id(A),
                        action: MembershipAction::Admit,
                    },
                )
                .await
                .unwrap();
            }
        }
        hold.release();
        assert!(pending.await.unwrap().is_ok(), "change {change}");
    }
}

#[tokio::test]
async fn a_retry_replays_its_receipt_and_a_changed_request_does_not_commit() {
    let f = Fixture::new().await;
    let registration = f.registration("zara", Reversibility::Reversible);
    let registered = f.register(A, registration.clone()).await.unwrap();
    let progress = f.progress_request(1, false).await;
    let progressed = f.progress(A, progress.clone()).await.unwrap();
    f.judge_now(OWNER, 1, Stop).await.unwrap();
    let judgment = f.judgment(1, Stop).await;
    let held = f.judge(A, judgment.clone()).await.unwrap();
    assert_eq!(held.held, Some(Stop));
    let before = f.store.event_count();

    // Served before the state checks: the execution is stopped by now.
    assert_eq!(f.register(A, registration.clone()).await, Ok(registered));
    assert_eq!(f.progress(A, progress.clone()).await, Ok(progressed));
    assert_eq!(f.judge(A, judgment.clone()).await, Ok(held));
    assert_eq!(f.store.event_count(), before);

    assert_eq!(
        f.register(
            A,
            RegisterExecutionRequest {
                name: "Other".into(),
                ..registration
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        f.progress(
            A,
            RecordExecutionProgressRequest {
                note: "Other".into(),
                ..progress
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        f.judge(
            A,
            StateExecutionJudgmentRequest {
                reason: "Other".into(),
                ..judgment
            }
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn a_replay_is_served_only_after_membership_and_permission_checks() {
    let f = Fixture::new().await;
    let registration = f.registration("owner", Reversibility::Reversible);
    f.register(A, registration.clone()).await.unwrap();
    let judgment = f.judgment(1, Stop).await;
    f.judge(A, judgment.clone()).await.unwrap();
    let progress = f.progress_request(1, false).await;
    f.progress(A, progress.clone()).await.unwrap();
    let before = f.store.event_count();

    // A member again, no longer related: neither registrant, judge nor recorder.
    f.unrelate(A).await;
    assert_eq!(
        f.register(A, registration.clone()).await,
        Err(invalid(NOT_RELATED))
    );
    assert_eq!(f.judge(A, judgment.clone()).await, Err(invalid(NOT_JUDGE)));
    assert_eq!(
        f.progress(A, progress.clone()).await,
        Err(invalid(NOT_RECORDER))
    );
    f.member(A, MembershipAction::Remove).await;
    assert_eq!(
        f.register(A, registration).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(f.judge(A, judgment).await, Err(WorkbenchError::NotFound));
    assert_eq!(f.progress(A, progress).await, Err(WorkbenchError::NotFound));
    assert_eq!(
        f.store.event_count(),
        before + 3,
        "only the membership changes"
    );
}

#[tokio::test]
async fn outsiders_missing_topics_and_unparsable_principals_look_alike() {
    let f = Fixture::new().await;
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    let before = f.store.event_count();
    let register = f.registration("zara", Reversibility::Reversible);
    let progress = f.progress_request(1, false).await;
    let judgment = f.judgment(1, Stop).await;
    let missing = Uuid::from_u128(0xDEAD);
    for (who, topic_id) in [
        (human(OUTSIDER), f.topic),
        (human(A), missing),
        (principal("not-a-uuid".into(), ActorKind::Human), f.topic),
    ] {
        assert_eq!(
            register_execution(
                &f.ports(),
                &who,
                RegisterExecutionRequest {
                    topic_id,
                    ..register.clone()
                }
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            record_execution_progress(
                &f.ports(),
                &who,
                RecordExecutionProgressRequest {
                    topic_id,
                    ..progress.clone()
                }
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            state_execution_judgment(
                &f.ports(),
                &who,
                StateExecutionJudgmentRequest {
                    topic_id,
                    ..judgment.clone()
                }
            )
            .await,
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), before);
    for (viewer, topic_id) in [(OUTSIDER, f.topic), (A, missing)] {
        assert_eq!(
            f.service().executions(id(viewer), topic_id).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(
            f.service().read_reflected(id(viewer), topic_id).await,
            Err(WorkbenchError::NotFound)
        );
    }
}

#[tokio::test]
async fn every_member_reads_the_same_executions_by_handle_without_identifiers() {
    let f = Fixture::new().await;
    f.relate(B).await;
    f.register_now(A, "mina", Reversibility::Reversible)
        .await
        .unwrap();
    f.register_now(A, "owner", Reversibility::Irreversible)
        .await
        .unwrap();
    f.register_now(OWNER, "zara", Reversibility::Unclassified)
        .await
        .unwrap();
    f.progress_now(B, 1, false).await.unwrap();
    f.judge_now(OWNER, 1, Stop).await.unwrap();

    let mut views = Vec::new();
    for viewer in [OWNER, A, B, C] {
        views.push(f.read(viewer).await);
    }
    let read = &views[3];
    assert_eq!(read.schema_version, 1);
    assert_eq!(read.topic_version, f.version().await);
    assert_eq!(read.read_at_micros, f.clock.now_micros());
    assert_eq!(read.current_official_version, Some(1));
    assert!(!read.viewer_may_register);
    assert!(read.assignable.is_empty());
    for related in &views[..3] {
        assert!(related.viewer_may_register);
        assert_eq!(related.assignable, vec!["mina", "owner", "zara"]);
    }
    let unflagged = without_flags(views[0].clone());
    assert!(views
        .iter()
        .all(|view| without_flags(view.clone()) == unflagged));

    let numbers: Vec<_> = read
        .executions
        .iter()
        .map(|execution| execution.number)
        .collect();
    assert_eq!(numbers, vec![1, 2, 3]);
    let reversibility: Vec<_> = read
        .executions
        .iter()
        .map(|execution| (execution.reversibility, execution.treated_as_irreversible))
        .collect();
    assert_eq!(
        reversibility,
        vec![
            (ReversibilityWire::Reversible, false),
            (ReversibilityWire::Irreversible, true),
            (ReversibilityWire::Unclassified, true),
        ]
    );
    let first = &read.executions[0];
    assert_eq!(first.name, NAME);
    assert_eq!(first.description, DESCRIPTION);
    assert_eq!(
        (first.assignee.as_str(), first.registered_by.as_str()),
        ("mina", "zara")
    );
    assert_eq!(first.registered_at_micros, f.clock.now_micros());
    assert_eq!(first.official_version, 1);
    assert_eq!(handles(first), vec!["owner", "mina", "zara"]);
    assert_eq!(read.executions[2].registered_by, "owner");
    // Viewer flags: the assignee and related members record; only judges judge.
    assert!(views[2].executions[0].viewer_may_record_progress);
    assert!(!read.executions[0].viewer_may_record_progress);
    assert!(read.executions[0].allowed_judgments.is_empty());
    assert_eq!(views[1].executions[0].allowed_judgments.len(), 3);
    let json = serde_json::to_string(&views).unwrap();
    assert!(!has_uuid(&json), "{json}");

    // Ids stay in the application.
    let (executions, position) = f.service().executions(id(C), f.topic).await.unwrap();
    assert_eq!(position, f.snapshot().await.access.authorization_position);
    let view = &executions.executions[0];
    assert_eq!(view.record.registered.assignee, id(B));
    assert_eq!(view.record.registered.registered_by, id(A));
    assert_eq!(view.judges[0].member_id, id(OWNER));
    assert_eq!(view.progress[0].recorded_by_id, id(B));
    assert_eq!(executions.required.owner, id(OWNER));

    // Removed people are no longer named.
    f.member(B, MembershipAction::Remove).await;
    let first = f.execution(OWNER, 1).await;
    assert_eq!(first.assignee, FORMER);
    assert_eq!(first.progress[0].recorded_by, FORMER);
    assert_eq!(handles(&first), vec!["owner", "zara"]);
    f.member(A, MembershipAction::Remove).await;
    let read = f.read(OWNER).await;
    assert_eq!(read.executions[0].registered_by, FORMER);
    assert_eq!(read.assignable, vec!["owner"]);
    let json = serde_json::to_string(&read).unwrap();
    assert!(!has_uuid(&json), "{json}");
    for removed in [A, B] {
        assert_eq!(
            f.service().read_reflected(id(removed), f.topic).await,
            Err(WorkbenchError::NotFound)
        );
    }
}

#[tokio::test]
async fn the_access_recheck_refuses_removed_viewers_and_moved_topics_and_keeps_the_snapshot_position(
) {
    let f = Arc::new(Fixture::new().await);
    f.register_now(A, "zara", Reversibility::Reversible)
        .await
        .unwrap();
    let service = |change| {
        ExecutionService::new(
            f.store.clone(),
            Arc::new(DuringRecheck {
                fixture: f.clone(),
                change,
            }),
            f.store.clone(),
            f.clock.clone(),
        )
    };
    let judged: LedgerPosition = f.snapshot().await.access.authorization_position;
    let (read, position) = service(Change::Unrelated)
        .executions(id(C), f.topic)
        .await
        .unwrap();
    assert_eq!(read.executions.len(), 1);
    assert_eq!(position, judged, "the position the read reflects");
    assert!(f.snapshot().await.access.authorization_position.0 > judged.0);
    assert_eq!(
        service(Change::Remove(C)).executions(id(C), f.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        service(Change::Advance)
            .read_reflected(id(OWNER), f.topic)
            .await
            .map(|(read, _)| read.topic_version),
        Err(WorkbenchError::Conflict)
    );
}

#[tokio::test]
async fn executions_change_nothing_outside_their_stream_and_stay_in_their_topic() {
    let f = Fixture::new().await;
    let workbench = TopicWorkbenchService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let agreement = TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let official = OfficialContentService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let understanding = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
        None,
    );
    let mut before = Vec::new();
    for viewer in [OWNER, A, B, C] {
        before.push((
            workbench.read(id(viewer), f.topic).await.unwrap(),
            agreement.read(id(viewer), f.topic).await.unwrap(),
            official
                .read_reflected(id(viewer), f.topic)
                .await
                .unwrap()
                .0,
        ));
    }
    let mut checks = Vec::new();
    for member in [OWNER, A] {
        checks.push(understanding.read(id(member), f.topic).await.unwrap());
    }
    let version = f.version().await;
    let mark = f.store.event_count();

    f.register_now(A, "owner", Reversibility::Reversible)
        .await
        .unwrap();
    f.progress_now(OWNER, 1, false).await.unwrap();
    f.judge_now(OWNER, 1, Stop).await.unwrap();
    f.judge_now(A, 1, Stop).await.unwrap();
    f.judge_now(OWNER, 1, Resume).await.unwrap();
    f.judge_now(A, 1, Resume).await.unwrap();
    f.progress_now(OWNER, 1, true).await.unwrap();

    for (viewer, expected) in [OWNER, A, B, C].into_iter().zip(&before) {
        let after = (
            workbench.read(id(viewer), f.topic).await.unwrap(),
            agreement.read(id(viewer), f.topic).await.unwrap(),
            official
                .read_reflected(id(viewer), f.topic)
                .await
                .unwrap()
                .0,
        );
        assert_eq!(&after, expected, "viewer {viewer}");
    }
    for (member, expected) in [OWNER, A].into_iter().zip(&checks) {
        assert_eq!(
            &understanding.read(id(member), f.topic).await.unwrap(),
            expected
        );
    }
    assert_eq!(f.version().await, version);
    let appended = f.store.events()[mark..].to_vec();
    assert_eq!(appended.len(), 9);
    assert!(appended.iter().all(|recorded| {
        recorded.header.stream_id == execution_stream_id(f.topic)
            && matches!(recorded.event, DomainEvent::Execution(_))
    }));

    // Another topic of the same owner reads no executions.
    let other = f.open_topic().await;
    let (read, _) = f.service().read_reflected(id(OWNER), other).await.unwrap();
    assert!(read.executions.is_empty());
    assert_eq!(read.current_official_version, None);
    assert!(!read.viewer_may_register, "the owner is not related there");
}
