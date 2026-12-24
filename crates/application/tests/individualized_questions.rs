// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private key questions against the in-memory ledger: the breadth and depth
//! check proposes them in its one model call, only the check's owner adopts
//! them as a private set on their own session stream, the set joins only that
//! member's understanding check, and nobody else can learn that it exists.
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::services::understanding::{handle_understanding, UnderstandingReads};
use ideapot_application::{
    adopt_key_questions, approve_data_processing, ask_question, canonicalize, check_breadth_depth,
    compose_summary, handle_agreement, handle_membership, handle_open_topic, handle_share_items,
    handle_stop_sharing, handle_workbench, open_ai_session, present_breadth_depth_checks,
    services::ai_impact::AiImpact,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    AccessReadPort, Actor, ActorKind, AiSessionCommandError as Error, AiSessionEvent,
    AiSessionReadPort, AiSessionResult, AiSessionState, AiSessionView, AlignmentInvalidated,
    AlignmentOutcome, AlignmentRecorded, ApproveDataProcessing, AreaImportance,
    BreadthDepthCheckOutput, BreadthDepthCheckView, CheckArea, CommandExecutionGuard, CommitBatch,
    CommitPort, CommitReceipt, ContentRef, CoverageFinding, CoverageLevel,
    DataProcessingApprovalSet, DomainEvent, EventId, ExpectedStreamVersion, IdempotencyKey,
    KeyQuestionAdoption, KeyQuestionAnswer, KeyQuestionSelection, LedgerPosition, MembershipAction,
    MembershipRequest, MisunderstandingMark, ModelAnswer, ModelError, ModelPort, ModelRequest,
    OpenTopicRequest, PartialPerspective, ParticipantExpertExchanges, PortError, Principal,
    ProposalSource, ProposedKeyQuestion, SessionTurn, SharingService, TopicAccessSnapshot,
    TopicAiContext, TopicSnapshotGuard, TopicUnderstandingService, Uuid, WorkbenchError,
    WorkbenchReadPort, WorkbenchSnapshot, BREADTH_DEPTH_ASSEMBLY_VERSION,
    BREADTH_DEPTH_CHECK_PURPOSE, BREADTH_DEPTH_PROMPT_PREFIX,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire, StopSharingWire},
    understanding::{
        KeyQuestionAnswerInputWire, MisunderstandingMarkWire as MarkWire, PersonalAnswerInputWire,
        PersonalAnswersInputWire, PersonalKeyQuestionAnswerWire, PersonalKeyQuestionSetWire,
        PersonalMarkWire, PersonalSetStatusWire, TopicUnderstandingWire, UnderstandingActionWire,
        UnderstandingCommandWire,
    },
    workbench::{
        MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    },
    AiStaleReasonWire,
};
use parking_lot::Mutex;

/// The topic owner: related, runs checks and adopts a private set.
const OWNER: u128 = 1;
/// A related member who must never learn about the owner's set.
const OBSERVER: u128 = 2;
/// A member who is not related.
const BYSTANDER: u128 = 3;
const OUTSIDER: u128 = 99;

const MODEL: &str = "gpt-6-luna";
const BUDGET: u32 = 12_000;
const OWNER_REASON: &str = "Owns pilot scope";
const OBSERVER_REASON: &str = "Reviews pilot evidence";
const COMMON_QUESTION: &str = "What does the pilot decide?";
const SECOND_COMMON: &str = "Who runs the pilot?";
const MEMO_TITLE: &str = "Pilot memo";
const SHARED_TITLE: &str = "Observer private memo";
const REASON: &str = "I read the records myself";
const UNKNOWN: &str = "Whether the budget is approved";

const P1: &str = "How would you explain requested area 1 in your own words?";
const P1_M: &str = "The records you can access do not show operating cost as settled.";
const P2: &str = "Which record would most change your understanding of this topic?";
const P2_M1: &str = "The records you can access describe the pilot as limited to two teams.";
const P2_M2: &str = "No record you can access gives a final rollout date.";
const EDITED_P1: &str = "How would I explain the pilot scope myself?";
const ANSWER_ONE: &str = "PRIVATE-ANSWER-ONE";
const ANSWER_TWO: &str = "PRIVATE-ANSWER-TWO";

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

fn handle_of(n: u128) -> String {
    format!("member-handle-{n}-zq")
}

fn area(label: &str) -> CheckArea {
    CheckArea {
        label: label.into(),
        importance: AreaImportance::High,
    }
}

fn cite(material_id: Uuid) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version: 1,
    }
}

fn output(check: &SessionTurn) -> BreadthDepthCheckOutput {
    serde_json::from_str(&check.answer).expect("stored check output")
}

fn pick(proposal: u32, question: &str) -> KeyQuestionSelection {
    KeyQuestionSelection {
        proposal,
        question: question.into(),
    }
}

/// Both proposals, out of order and padded; the first one edited.
fn both() -> Vec<KeyQuestionSelection> {
    vec![
        pick(2, &format!("  {P2}\n")),
        pick(1, &format!(" {EDITED_P1} ")),
    ]
}

fn common(question_id: Uuid, answer: &str, meaning_unclear: bool) -> KeyQuestionAnswerInputWire {
    KeyQuestionAnswerInputWire {
        question_id,
        answer: answer.into(),
        meaning_unclear,
    }
}

fn record(
    topic_version: u64,
    answers: Vec<KeyQuestionAnswerInputWire>,
    personal: Option<PersonalAnswersInputWire>,
) -> UnderstandingActionWire {
    UnderstandingActionWire::RecordAlignment {
        topic_version,
        answers,
        reason: REASON.into(),
        personal,
    }
}

/// Private answers for every question of a current set, in set order.
fn personal(
    set: &PersonalKeyQuestionSetWire,
    entries: Vec<(&str, Vec<MarkWire>)>,
) -> PersonalAnswersInputWire {
    assert_eq!(set.questions.len(), entries.len());
    PersonalAnswersInputWire {
        set_id: set.set_id,
        answers: set
            .questions
            .iter()
            .zip(entries)
            .map(|(question, (answer, marks))| PersonalAnswerInputWire {
                question_id: question.question_id,
                answer: answer.to_owned(),
                marks,
            })
            .collect(),
    }
}

/// Every private question answered and every possible misunderstanding marked
/// understood.
fn resolved(set: &PersonalKeyQuestionSetWire) -> PersonalAnswersInputWire {
    personal(
        set,
        vec![
            (ANSWER_ONE, vec![MarkWire::Understood]),
            (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
        ],
    )
}

/// Private questions a check record shows as unanswered or with an unmarked
/// possible misunderstanding: what the held line counts.
fn unresolved(answers: &[PersonalKeyQuestionAnswerWire]) -> usize {
    answers
        .iter()
        .filter(|answer| {
            answer.answer.is_none()
                || answer
                    .marks
                    .iter()
                    .any(|mark| mark.mark == MarkWire::Unmarked)
        })
        .count()
}

fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, serde::de::IgnoredAny>>(json)
        .expect("a JSON object")
        .into_keys()
        .collect()
}

// ── Recording model ─────────────────────────────────────────────────────────

/// What the model proposes in a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Proposals {
    /// P1 with one possible misunderstanding, P2 with two; padded.
    Two,
    Empty,
    /// Five proposals of 300 characters with three 300-character points each.
    Widest,
    Six,
    BlankQuestion,
    LongQuestion,
    BlankMisunderstanding,
    LongMisunderstanding,
    FourMisunderstandings,
    Duplicate,
    ControlCharacter,
    QuestionEdgeControl(&'static str),
    MisunderstandingEdgeControl(&'static str),
}

fn proposal(question: &str, misunderstandings: &[&str]) -> ProposedKeyQuestion {
    ProposedKeyQuestion {
        question: question.into(),
        misunderstandings: misunderstandings
            .iter()
            .map(|text| (*text).to_owned())
            .collect(),
    }
}

fn proposals(mode: Proposals) -> Vec<ProposedKeyQuestion> {
    let padded_point = format!("\t{P1_M}  ");
    let mut two = vec![
        proposal(&format!("  {P1}\n"), &[padded_point.as_str()]),
        proposal(P2, &[P2_M1, P2_M2]),
    ];
    match mode {
        Proposals::Two => two,
        Proposals::Empty => Vec::new(),
        Proposals::Widest => {
            let point = "나".repeat(300);
            (0..5)
                .map(|index| {
                    proposal(
                        &format!("{}{index}", "가".repeat(299)),
                        &[point.as_str(), point.as_str(), point.as_str()],
                    )
                })
                .collect()
        }
        Proposals::Six => (1..=6)
            .map(|number| proposal(&format!("Proposed question {number}?"), &[]))
            .collect(),
        Proposals::BlankQuestion => {
            two.push(proposal(" \t ", &[]));
            two
        }
        Proposals::LongQuestion => {
            two.push(proposal(&"가".repeat(301), &[]));
            two
        }
        Proposals::BlankMisunderstanding => {
            two.push(proposal("Another question?", &["  "]));
            two
        }
        Proposals::LongMisunderstanding => {
            let long = "나".repeat(301);
            two.push(proposal("Another question?", &[long.as_str()]));
            two
        }
        Proposals::FourMisunderstandings => {
            two.push(proposal(
                "Another question?",
                &["One", "Two", "Three", "Four"],
            ));
            two
        }
        Proposals::Duplicate => vec![
            proposal("Which record matters most?", &[]),
            proposal("  which   RECORD matters MOST ", &[]),
        ],
        Proposals::ControlCharacter => {
            two.push(proposal("Another\u{7} question?", &[]));
            two
        }
        Proposals::QuestionEdgeControl(text) => {
            two.push(proposal(text, &[]));
            two
        }
        Proposals::MisunderstandingEdgeControl(text) => {
            two.push(proposal("Another question?", &[text]));
            two
        }
    }
}

/// The `k` of the assembler-owned first line, the only place a model may read it.
fn requested_areas(prompt: &str) -> Option<u32> {
    prompt
        .strip_prefix(BREADTH_DEPTH_PROMPT_PREFIX)?
        .lines()
        .next()?
        .strip_suffix(" requested area(s)")?
        .parse()
        .ok()
}

fn coverage(requested: u32) -> Vec<CoverageFinding> {
    let mut findings: Vec<CoverageFinding> = (1..=requested)
        .map(|number| CoverageFinding {
            requested_area: Some(number),
            label: format!("Area {number}"),
            level: CoverageLevel::Shallow,
            note: String::new(),
        })
        .collect();
    findings.push(CoverageFinding {
        requested_area: None,
        label: "Operating cost".into(),
        level: CoverageLevel::Missing,
        note: "No accessible record covers it.".into(),
    });
    findings
}

/// Records every request. A check gets a valid coverage table and the
/// proposals `mode` asks for; every other purpose also gets proposals, which
/// the question and summary paths must drop. Every answer carries an unknown.
struct Recorder {
    requests: Mutex<Vec<ModelRequest>>,
    mode: Mutex<Proposals>,
}

impl Recorder {
    fn new() -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            mode: Mutex::new(Proposals::Two),
        }
    }

    fn set(&self, mode: Proposals) {
        *self.mode.lock() = mode;
    }

    fn calls(&self) -> usize {
        self.requests.lock().len()
    }

    fn last(&self) -> ModelRequest {
        self.requests.lock().last().cloned().expect("a model call")
    }
}

#[async_trait]
impl ModelPort for Recorder {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let (coverage, key_questions) = if request.purpose == BREADTH_DEPTH_CHECK_PURPOSE {
            let requested = requested_areas(&request.data).expect("assembler-owned check header");
            (coverage(requested), proposals(*self.mode.lock()))
        } else {
            (Vec::new(), proposals(Proposals::Two))
        };
        self.requests.lock().push(request);
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Recorded evidence".into()],
            hypotheses: vec!["A hypothesis".into()],
            unknowns: vec![UNKNOWN.into()],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: None,
            coverage,
            key_questions,
            clarification: None,
        })
    }
}

// ── Port wrappers ───────────────────────────────────────────────────────────

/// Forwards to the store and records every batch it commits.
struct RecordingCommit {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
}

impl RecordingCommit {
    fn new(store: &Arc<MemoryCommitPort>) -> Self {
        Self {
            store: store.clone(),
            batches: Mutex::new(Vec::new()),
        }
    }

    fn only_batch(&self) -> CommitBatch {
        let batches = self.batches.lock();
        assert_eq!(batches.len(), 1, "exactly one commit");
        batches[0].clone()
    }
}

#[async_trait]
impl CommitPort for RecordingCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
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
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

/// Reads like the store and records every read-port call in order. With
/// `hide_topic` the topic's access snapshot is gone: access to it was lost.
struct Probe {
    store: Arc<MemoryCommitPort>,
    hide_topic: bool,
    calls: Mutex<Vec<String>>,
}

impl Probe {
    fn new(store: &Arc<MemoryCommitPort>, hide_topic: bool) -> Arc<Self> {
        Arc::new(Self {
            store: store.clone(),
            hide_topic,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn log(&self, call: String) {
        self.calls.lock().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().clone()
    }
}

#[async_trait]
impl AccessReadPort for Probe {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.log(format!("topic_access_snapshot({topic_id})"));
        if self.hide_topic {
            return Ok(None);
        }
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.log(format!("topic_access_snapshots({principal})"));
        self.store.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl AiSessionReadPort for Probe {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.log(format!("session_content({session_id})"));
        self.store.session_content(session_id).await
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.log(format!("session_facts_for_topic({topic_id})"));
        self.store.session_facts_for_topic(topic_id).await
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.log(format!("session_facts({session_id})"));
        self.store.session_facts(session_id).await
    }

    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.log(format!("topic_content({topic_id})"));
        self.store.topic_content(topic_id).await
    }

    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        self.log("current_data_processing".into());
        self.store
            .current_data_processing(topic_id, provider, purpose)
            .await
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.log(format!(
            "expert_request_recipient({session_id}, {request_id})"
        ));
        self.store
            .expert_request_recipient(session_id, request_id)
            .await
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<ParticipantExpertExchanges, PortError> {
        self.log(format!("expert_exchanges_for({topic_id}, {participant})"));
        self.store.expert_exchanges_for(topic_id, participant).await
    }
}

#[async_trait]
impl WorkbenchReadPort for Probe {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.log(format!("workbench_snapshot({topic_id})"));
        self.store.workbench_snapshot(topic_id).await
    }
}

/// Advances the topic (another member poses a key question) right before or
/// right after the adoption's workbench read.
struct Advancing<'a> {
    world: &'a World,
    before_read: bool,
}

#[async_trait]
impl WorkbenchReadPort for Advancing<'_> {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.before_read {
            self.world.pose(OBSERVER, "Raced question").await;
            return self.world.store.workbench_snapshot(topic_id).await;
        }
        let snapshot = self.world.store.workbench_snapshot(topic_id).await;
        self.world.pose(OBSERVER, "Raced question").await;
        snapshot
    }
}

// ── World ───────────────────────────────────────────────────────────────────

/// Ports and identity of one adoption; `World::adoption` is the owner's
/// ordinary call through the store.
struct Adopt<'a> {
    commit: &'a dyn CommitPort,
    reader: &'a dyn AiSessionReadPort,
    workbench: &'a dyn WorkbenchReadPort,
    principal: Principal,
    session: Uuid,
    command: Uuid,
    check: Uuid,
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    blobs: MemoryBlobStore,
    extraction: StubExtractionPort,
    model: Recorder,
    topic: Uuid,
    /// The owner's session.
    session: Uuid,
    /// The owner's topic-members material, cited by the owner's claim.
    memo: Uuid,
    commands: AtomicU64,
}

impl World {
    /// The owner (related), the related observer, the unrelated bystander, the
    /// processing approval, the owner's memo with a claim citing it, and the
    /// owner's session with `limit` questions.
    async fn new(limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in [OWNER, OBSERVER, BYSTANDER] {
            store.set_handle(id(member), handle_of(member));
        }
        let mut world = World {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(1_700_000_000_000)),
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
            model: Recorder::new(),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            memo: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        world.topic = handle_open_topic(
            world.store.as_ref(),
            &world.ids,
            world.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: world.command(),
                title: "Pilot topic".into(),
                purpose: "Decide the pilot".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        for member in [OBSERVER, BYSTANDER] {
            world.member(member, MembershipAction::Admit).await;
        }
        world.relate(OWNER, OWNER_REASON).await;
        world.relate(OBSERVER, OBSERVER_REASON).await;
        world.approve(vec![world.topic]).await;
        world.memo = world.material(OWNER, "Topic members", MEMO_TITLE).await;
        world
            .claim(
                OWNER,
                "The pilot evidence is tentative",
                vec![cite(world.memo)],
            )
            .await;
        world.session = world.open_session(OWNER, limit).await;
        world
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn approve(&self, topics: Vec<Uuid>) {
        approve_data_processing(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: MODEL.into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: id(OWNER),
                criteria: Default::default(),
                approved_topic_ids: topics,
            },
            self.command(),
        )
        .await
        .expect("approval");
    }

    /// Withdraws the approval of this world's topic for the model calls.
    async fn revoke(&self) {
        ideapot_application::revoke_data_processing(
            self.store.as_ref(),
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            ideapot_application::RevokeDataProcessingApproval {
                topic_id: self.topic,
                provider: "openai".into(),
                purpose: "demo".into(),
                revoked_by: id(OWNER),
            },
            self.command(),
        )
        .await
        .expect("approval withdrawn");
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

    async fn relate(&self, member: u128, reason: &str) {
        let action = MembershipAction::Relate {
            reason: reason.into(),
        };
        self.member(member, action).await;
    }

    async fn open_session(&self, who: u128, limit: u32) -> Uuid {
        open_ai_session(
            self.store.as_ref(),
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            self.topic,
            Some(limit),
        )
        .await
        .expect("session")
        .session_id
    }

    async fn wb(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &self.blobs,
                content_store: self.store.as_ref(),
                extraction: &self.extraction,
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
        .expect("workbench command")
        .target_id
    }

    async fn material(&self, who: u128, audience: &str, title: &str) -> Uuid {
        let action = WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: title.into(),
            body: format!("# {title}\nMaterial body"),
            audience: audience.into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        };
        self.wb(who, action).await
    }

    async fn revise_material(&self, who: u128, material_id: Uuid, version: u64) {
        let action = WorkbenchActionWire::ReviseMaterial {
            material_id,
            version,
            filename: "memo.md".into(),
            body: "# Revised\nNew figures".into(),
            reason: "New figures".into(),
            attachment: None,
            interpretation: None,
            position: None,
        };
        self.wb(who, action).await;
    }

    async fn withdraw_material(&self, who: u128, material_id: Uuid) {
        let action = WorkbenchActionWire::WithdrawMaterial {
            material_id,
            reason: "No longer valid".into(),
        };
        self.wb(who, action).await;
    }

    async fn report_access_lost(&self, who: u128, material_id: Uuid) {
        let action = WorkbenchActionWire::ReportMaterialAccessLost {
            material_id,
            reason: "The original is gone".into(),
        };
        self.wb(who, action).await;
    }

    async fn claim(&self, who: u128, body: &str, evidence: Vec<MaterialCitationWire>) -> Uuid {
        let action = WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence,
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        };
        self.wb(who, action).await
    }

    /// Shares one material and returns the share id.
    async fn share(&self, sharer: u128, material_id: Uuid, recipient: u128) -> Uuid {
        let items = vec![ShareSelectionWire::Material { material_id }];
        let preview =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
                .preview(
                    id(sharer),
                    SharingPreviewRequestWire {
                        topic_id: self.topic,
                        items: items.clone(),
                        recipients: vec![id(recipient)],
                    },
                )
                .await
                .expect("share preview");
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(sharer),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items,
                recipients: vec![id(recipient)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("shared")
        .into_iter()
        .next()
        .expect("one share")
    }

    async fn stop_sharing(&self, sharer: u128, share_id: Uuid) {
        handle_stop_sharing(
            ideapot_application::StopSharingPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(sharer),
            StopSharingWire {
                command_id: self.command(),
                topic_id: self.topic,
                share_id,
            },
        )
        .await
        .expect("sharing stopped");
    }

    async fn ask(&self, question: &str) -> Result<AiSessionResult, Error> {
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &self.model,
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.command(),
                question: question.into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: MODEL,
                input_budget: Some(BUDGET),
            },
        )
        .await
    }

    async fn summarize(&self, turn_id: Uuid) -> Result<AiSessionResult, Error> {
        compose_summary(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &self.model,
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::ComposeSummaryRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.command(),
                turn_ids: vec![turn_id],
                material_ids: Vec::new(),
                model_id: MODEL,
                input_budget: Some(BUDGET),
            },
        )
        .await
    }

    async fn check_as(
        &self,
        who: u128,
        session: Uuid,
        areas: Vec<CheckArea>,
    ) -> Result<AiSessionResult, Error> {
        check_breadth_depth(
            &ideapot_application::AiSessionModelPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &self.model,
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            ideapot_application::CheckBreadthDepthRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: session,
                command_id: self.command(),
                areas,
                model_id: MODEL,
                input_budget: Some(BUDGET),
            },
        )
        .await
    }

    async fn check(&self, areas: Vec<CheckArea>) -> Result<AiSessionResult, Error> {
        self.check_as(OWNER, self.session, areas).await
    }

    fn adoption(&self, check: Uuid) -> Adopt<'_> {
        Adopt {
            commit: self.store.as_ref(),
            reader: self.store.as_ref(),
            workbench: self.store.as_ref(),
            principal: human(OWNER),
            session: self.session,
            command: self.command(),
            check,
        }
    }

    async fn adopt_with(
        &self,
        attempt: Adopt<'_>,
        selections: Vec<KeyQuestionSelection>,
    ) -> Result<KeyQuestionAdoption, Error> {
        adopt_key_questions(
            &ideapot_application::services::key_questions::AdoptKeyQuestionsPorts {
                commit: attempt.commit,
                reader: attempt.reader,
                workbench: attempt.workbench,
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &attempt.principal,
            ideapot_application::services::key_questions::AdoptKeyQuestionsRequest {
                session_id: attempt.session,
                command_id: attempt.command,
                check_id: attempt.check,
                selections,
            },
        )
        .await
    }

    async fn adopt(
        &self,
        check: Uuid,
        selections: Vec<KeyQuestionSelection>,
    ) -> Result<KeyQuestionAdoption, Error> {
        self.adopt_with(self.adoption(check), selections).await
    }

    async fn understand_via(
        &self,
        commit: &dyn CommitPort,
        with_sessions: bool,
        who: u128,
        command_id: Uuid,
        action: UnderstandingActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let sessions = if with_sessions {
            Some(self.store.as_ref() as &dyn AiSessionReadPort)
        } else {
            None
        };
        handle_understanding(
            commit,
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions,
            },
            &self.ids,
            self.clock.as_ref(),
            &human(who),
            UnderstandingCommandWire {
                command_id,
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn understand(
        &self,
        who: u128,
        action: UnderstandingActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.understand_via(self.store.as_ref(), true, who, self.command(), action)
            .await
    }

    async fn pose(&self, who: u128, question: &str) -> Uuid {
        let action = UnderstandingActionWire::PoseKeyQuestion {
            question: question.into(),
        };
        self.understand(who, action)
            .await
            .expect("key question posed")
            .target_id
    }

    async fn agree_action(
        &self,
        action: AgreementActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn propose_decision(&self, topic_version: u64) {
        self.agree_action(AgreementActionWire::ProposeDecision {
            topic_version,
            wording: "Ship the pilot".into(),
            conditions: "After review".into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        })
        .await
        .expect("decision proposed");
    }

    async fn agree(&self, topic_version: u64) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.agree_action(AgreementActionWire::RecordDecisionStatement {
            topic_version,
            wording_version: 1,
            position: "Agree".into(),
            reason: "Ready".into(),
            audience: "Holder".into(),
        })
        .await
    }

    fn understanding_service(&self) -> TopicUnderstandingService {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
            Some(self.store.clone() as Arc<dyn AiSessionReadPort>),
        )
    }

    /// S-07 as `who` reads it.
    async fn s07(&self, who: u128) -> TopicUnderstandingWire {
        self.understanding_service()
            .read(id(who), self.topic)
            .await
            .expect("S-07")
    }

    async fn current_set(&self) -> PersonalKeyQuestionSetWire {
        self.s07(OWNER)
            .await
            .my_key_questions
            .expect("the owner's private set")
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .expect("topic")
    }

    async fn version(&self) -> u64 {
        self.snapshot().await.access.facts.version
    }

    async fn view_of(&self, session: Uuid) -> AiSessionView {
        self.store
            .session_content(session)
            .await
            .unwrap()
            .expect("session")
    }

    async fn view(&self) -> AiSessionView {
        self.view_of(self.session).await
    }

    async fn last_check(&self, session: Uuid) -> SessionTurn {
        self.view_of(session)
            .await
            .breadth_depth_checks
            .last()
            .cloned()
            .expect("a stored check")
    }

    async fn impact(&self) -> AiImpact {
        AiImpact::evaluate(id(OWNER), &self.snapshot().await, &self.view().await)
    }

    /// The owner's stored checks as S-03 presents them.
    async fn present(&self) -> Vec<BreadthDepthCheckView> {
        let snapshot = self.snapshot().await;
        let view = self.view().await;
        let impact = AiImpact::evaluate(id(OWNER), &snapshot, &view);
        present_breadth_depth_checks(id(OWNER), &snapshot, &view, &impact).expect("stored checks")
    }

    fn session_events(&self, session: Uuid) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == session)
            .count()
    }

    fn adoption_events(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::AiSession(AiSessionEvent::KeyQuestionsAdopted { .. })
                )
            })
            .count()
    }

    fn alignment_events(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::AlignmentRecorded(_)))
            .count()
    }

    fn posed_count(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::TopicKeyQuestionPosed(_)))
            .count()
    }

    /// The member's last relation event and their participation reason.
    fn related(&self, member: u128) -> (EventId, ContentRef) {
        self.store
            .events()
            .iter()
            .rev()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::TopicMemberRelated(event) if event.member_id == id(member) => {
                    Some((recorded.header.event_id, event.reason.clone()))
                }
                _ => None,
            })
            .expect("related event")
    }

    fn posed(&self, question_id: Uuid) -> (EventId, ContentRef) {
        self.store
            .events()
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::TopicKeyQuestionPosed(event) if event.question_id == question_id => {
                    Some((recorded.header.event_id, event.question.clone()))
                }
                _ => None,
            })
            .expect("posed event")
    }

    fn material_title(&self, material_id: Uuid) -> ContentRef {
        self.store
            .events()
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::MaterialRegistered(event) if event.material_id == material_id => {
                    Some(event.title.clone())
                }
                _ => None,
            })
            .expect("registered material")
    }

    fn evidence_for(&self, output: &ContentRef) -> AiSessionEvent {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::AiSession(event) => Some(event),
                _ => None,
            })
            .find(|event| {
                matches!(
                    event,
                    AiSessionEvent::EvidenceUsed { output_id, .. } if output_id == output
                )
            })
            .expect("evidence recorded")
    }

    fn invalidation_of(&self, alignment_id: Uuid) -> AlignmentInvalidated {
        self.store
            .events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::AlignmentInvalidated(event) if event.alignment_id == alignment_id => {
                    Some(event)
                }
                _ => None,
            })
            .expect("alignment invalidated")
    }
}

/// A world with one common key question and one owner check, nothing adopted.
async fn checked(limit: u32) -> (World, Uuid, Uuid) {
    let w = World::new(limit).await;
    let question = w.pose(OWNER, COMMON_QUESTION).await;
    w.check(Vec::new()).await.expect("check");
    let check = w.last_check(w.session).await.answer_ref.content_id;
    (w, question, check)
}

/// As `checked`, with both proposals adopted (the first one edited).
async fn adopted(limit: u32) -> (World, Uuid, KeyQuestionAdoption) {
    let (w, question, check) = checked(limit).await;
    let adoption = w.adopt(check, both()).await.expect("adopt");
    (w, question, adoption)
}

// ── Proposal generation ─────────────────────────────────────────────────────

#[tokio::test]
async fn a_check_proposes_trimmed_key_questions_in_its_one_call_and_debit() {
    let w = World::new(3).await;
    let question_id = w.pose(OWNER, COMMON_QUESTION).await;
    let before = w.store.event_count();
    let result = w.check(vec![area("Pilot scope")]).await.expect("check");
    assert_eq!(result.remaining, 2);
    assert_eq!(w.model.calls(), 1, "no separate call for the proposals");

    let appended = w.store.events()[before..].to_vec();
    assert_eq!(
        appended.len(),
        4,
        "admission, answer, evidence and output link only"
    );
    for recorded in &appended {
        assert_eq!(recorded.header.stream_id, w.session);
    }
    assert!(matches!(
        &appended[0].event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(call)) if call.used == 1
    ));
    assert!(matches!(
        &appended[1].event,
        DomainEvent::AiSession(AiSessionEvent::QuestionAnswered { .. })
    ));
    assert!(matches!(
        &appended[2].event,
        DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { .. })
    ));
    assert!(matches!(
        &appended[3].event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallOutputRecorded { .. })
    ));

    let check = w.last_check(w.session).await;
    let stored = output(&check);
    assert_eq!(
        stored.answer.key_questions,
        vec![proposal(P1, &[P1_M]), proposal(P2, &[P2_M1, P2_M2])],
        "stored trimmed"
    );
    assert_eq!(stored.answer.unknowns, vec![UNKNOWN.to_owned()]);

    // The check's evidence record covers what the proposals were built from.
    let AiSessionEvent::EvidenceUsed {
        purpose,
        assembly_version,
        used_content,
        used_event_ids,
        ..
    } = w.evidence_for(&check.answer_ref)
    else {
        unreachable!("evidence_for returns EvidenceUsed");
    };
    assert_eq!(purpose, BREADTH_DEPTH_CHECK_PURPOSE);
    assert_eq!(assembly_version, "breadth-depth-v3");
    assert_eq!(assembly_version, BREADTH_DEPTH_ASSEMBLY_VERSION);
    let (related_event, reason) = w.related(OWNER);
    assert!(used_event_ids.contains(&related_event));
    assert!(used_content.contains(&reason));
    let (posed_event, posed_question) = w.posed(question_id);
    assert!(used_event_ids.contains(&posed_event));
    assert!(used_content.contains(&posed_question));

    // S-03 shows them to the owner as current, not yet adopted.
    let presented = w.present().await;
    let shown = presented[0].proposals.clone().expect("proposals");
    assert_eq!(shown.status, ProposalSource::Current);
    assert_eq!(
        shown
            .questions
            .iter()
            .map(|question| (
                question.proposal,
                question.question.as_str(),
                question.misunderstandings.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (1, P1, vec![P1_M.to_owned()]),
            (2, P2, vec![P2_M1.to_owned(), P2_M2.to_owned()]),
        ]
    );
    assert_eq!(shown.adopted_for_topic_version, None);
    assert!(!shown.replaces_current);
    assert!(
        presented[0].answer.key_questions.is_empty(),
        "the proposals are not part of the presented answer"
    );

    let view = w.view().await;
    assert_eq!(view.state.questions_used, 1);
    assert!(view.key_question_sets.is_empty(), "the AI adopts nothing");
}

#[tokio::test]
async fn the_v2_prompt_adds_the_requester_reason_and_common_questions_without_people_or_ids() {
    let w = World::new(4).await;
    w.check(Vec::new())
        .await
        .expect("check without common questions");
    let first = w.model.last().data;
    assert!(first.contains(&format!("\n요청자 참여 이유: {OWNER_REASON}\n")));
    assert!(first.contains("\n공통 핵심 질문: 없음\n"));

    w.pose(OWNER, COMMON_QUESTION).await;
    w.pose(OBSERVER, SECOND_COMMON).await;
    w.check(vec![area("Pilot scope")]).await.expect("check");
    let prompt = w.model.last().data;
    let header = format!("{BREADTH_DEPTH_PROMPT_PREFIX}1 requested area(s)");
    assert_eq!(prompt.lines().next(), Some(header.as_str()));
    let parts = [
        "\n요청 영역:\n[요청 영역 1] 중요도: 높음 / Pilot scope\n".to_owned(),
        format!("\n요청자 참여 이유: {OWNER_REASON}\n"),
        format!("\n관련 구성원 관점:\n[관련 구성원 1] 참여 이유: {OBSERVER_REASON} / "),
        format!(
            "\n공통 핵심 질문:\n[핵심 질문 1] {COMMON_QUESTION}\n[핵심 질문 2] {SECOND_COMMON}\n"
        ),
        "\n자료:\n".to_owned(),
        "\n관점 기록:\n".to_owned(),
    ];
    let mut at = 0;
    for part in &parts {
        let found = prompt[at..]
            .find(part.as_str())
            .unwrap_or_else(|| panic!("{part:?} after byte {at} in {prompt:?}"));
        at += found + part.len();
    }
    assert_eq!(prompt.matches("[관련 구성원 ").count(), 1);
    assert!(!prompt.contains("member-handle-"));
    for member in [OWNER, OBSERVER, BYSTANDER, OUTSIDER] {
        assert!(!prompt.contains(&id(member).to_string()));
    }
    for recorded in w.store.events() {
        assert!(!prompt.contains(&recorded.header.event_id.to_string()));
    }

    // A requester who is not related has no participation reason to send.
    let bystander = w.open_session(BYSTANDER, 2).await;
    w.check_as(BYSTANDER, bystander, Vec::new())
        .await
        .expect("bystander check");
    let unrelated = w.model.last().data;
    assert!(unrelated.contains("\n요청자 참여 이유: 없음\n"));
    assert!(!unrelated.contains(&format!("요청자 참여 이유: {OWNER_REASON}")));
}

#[tokio::test]
async fn check_proposal_edge_controls_keep_the_debit_without_an_output() {
    for text in [
        "\u{000b}May narrow scope",
        "May narrow scope\u{000b}",
        "\u{000c}May narrow scope",
        "May narrow scope\u{000c}",
        "\u{0085}May narrow scope",
        "May narrow scope\u{0085}",
    ] {
        for mode in [
            Proposals::QuestionEdgeControl(text),
            Proposals::MisunderstandingEdgeControl(text),
        ] {
            // Independent state per case: each rejected reply keeps its one
            // admitted debit, so a shared budget would run out.
            let w = World::new(3).await;
            let before = w.store.events();
            w.model.set(mode);
            assert_eq!(
                w.check(Vec::new()).await,
                Err(Error::CallUnavailable),
                "{mode:?}"
            );
            assert_eq!(w.model.calls(), 1, "{mode:?}");
            let appended = w.store.events()[before.len()..].to_vec();
            assert_eq!(appended.len(), 1, "only the admission: {mode:?}");
            assert!(
                matches!(
                    &appended[0].event,
                    DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(call)) if call.used == 1
                ),
                "{mode:?}"
            );
            let view = w.view().await;
            assert_eq!(view.state.questions_used, 1, "{mode:?}");
            assert!(view.breadth_depth_checks.is_empty(), "{mode:?}");
        }
    }
}
#[tokio::test]
async fn invalid_proposals_keep_the_debit_and_zero_proposals_are_valid() {
    for mode in [
        Proposals::Six,
        Proposals::BlankQuestion,
        Proposals::LongQuestion,
        Proposals::BlankMisunderstanding,
        Proposals::LongMisunderstanding,
        Proposals::FourMisunderstandings,
        Proposals::Duplicate,
        Proposals::ControlCharacter,
    ] {
        // Independent state per case: each rejected reply keeps its one
        // admitted debit, so a shared budget would run out.
        let w = World::new(3).await;
        let session_events = w.session_events(w.session);
        w.model.set(mode);
        assert_eq!(
            w.check(Vec::new()).await,
            Err(Error::CallUnavailable),
            "{mode:?}"
        );
        assert_eq!(w.model.calls(), 1, "{mode:?}");
        assert_eq!(
            w.session_events(w.session),
            session_events + 1,
            "only the admission is written: {mode:?}"
        );
        let view = w.view().await;
        assert_eq!(
            view.state.questions_used, 1,
            "the admitted call spent exactly one question: {mode:?}"
        );
        assert!(view.breadth_depth_checks.is_empty(), "{mode:?}");
    }

    let w = World::new(3).await;
    w.model.set(Proposals::Empty);
    let result = w.check(Vec::new()).await.expect("no proposals is valid");
    assert_eq!(result.remaining, 2);
    let empty = w.last_check(w.session).await;
    assert!(output(&empty).answer.key_questions.is_empty());
    assert!(!empty.answer.contains("key_questions"));
    assert_eq!(w.present().await[0].proposals, None);

    // The bounds are inclusive and counted in characters.
    w.model.set(Proposals::Widest);
    w.check(Vec::new())
        .await
        .expect("five proposals at the bounds");
    let widest = w.last_check(w.session).await;
    let stored = output(&widest).answer.key_questions;
    assert_eq!(stored.len(), 5);
    for proposed in &stored {
        assert_eq!(proposed.question.chars().count(), 300);
        assert_eq!(proposed.misunderstandings.len(), 3);
    }
    // All five can be adopted as written, still without a model call.
    let calls = w.model.calls();
    w.adopt(
        widest.answer_ref.content_id,
        stored
            .iter()
            .zip(1u32..)
            .map(|(proposed, number)| pick(number, &proposed.question))
            .collect(),
    )
    .await
    .expect("adopt five");
    assert_eq!(w.model.calls(), calls);
    let sets = w.view().await.key_question_sets;
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].questions.len(), 5);
    for question in &sets[0].questions {
        assert!(!question.edited);
        assert_eq!(question.misunderstandings.len(), 3);
    }
}

#[tokio::test]
async fn the_question_and_summary_paths_drop_proposals_and_keep_their_bytes() {
    let w = World::new(4).await;
    let asked = w.ask("What is the pilot?").await.expect("answer");
    assert!(asked
        .answer
        .iter()
        .all(|answer| answer.key_questions.is_empty()));
    let turn = w.view().await.turns[0].clone();
    assert!(!turn.answer.contains("key_questions"));
    assert!(!turn.answer.contains(P1));
    let stored: ModelAnswer = serde_json::from_str(&turn.answer).expect("stored answer");
    assert!(stored.key_questions.is_empty());
    assert_eq!(
        serde_json::to_string(&stored).expect("encode"),
        turn.answer,
        "the stored bytes are those of an answer without proposals"
    );

    let summary = w
        .summarize(turn.answer_ref.content_id)
        .await
        .expect("summary");
    assert!(summary
        .answer
        .iter()
        .all(|answer| answer.key_questions.is_empty()));
    let output_ref = w.view().await.summaries[0].output.clone();
    let body = w.store.content(&output_ref).expect("summary body");
    assert!(!body.contains("key_questions"));
    assert!(!body.contains(P1));
    assert_eq!(w.model.calls(), 2);
    assert!(w.view().await.key_question_sets.is_empty());
}

// ── Adoption ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn adopting_records_one_private_session_event_with_human_text_and_no_debit() {
    let (w, _, check_id) = checked(3).await;
    let check = w.last_check(w.session).await;
    let version = w.version().await;
    let before_view = w.view().await;
    let calls = w.model.calls();
    let recording = RecordingCommit::new(&w.store);
    let command = w.command();
    let before = w.store.event_count();
    let adoption = w
        .adopt_with(
            Adopt {
                commit: &recording,
                command,
                ..w.adoption(check_id)
            },
            both(),
        )
        .await
        .expect("adopt");
    assert_eq!(adoption.session_id, w.session);
    assert_eq!(adoption.topic_version, version);
    assert_eq!(adoption.cursor, format!("memory:{}", before + 1));

    let appended = w.store.events()[before..].to_vec();
    assert_eq!(appended.len(), 1, "exactly one event");
    assert_eq!(appended[0].header.stream_id, w.session);
    assert_eq!(appended[0].header.causation_id, command);
    let DomainEvent::AiSession(AiSessionEvent::KeyQuestionsAdopted {
        session_id,
        owner_id,
        set_id,
        source,
        topic_version,
        questions,
    }) = &appended[0].event
    else {
        panic!("adoption event {:?}", appended[0].event);
    };
    assert_eq!(*session_id, w.session);
    assert_eq!(*owner_id, id(OWNER));
    assert_eq!(*set_id, adoption.set_id);
    assert_eq!(*source, check.answer_ref);
    assert_eq!(*topic_version, version);
    assert_eq!(questions.len(), 2);
    assert_eq!(
        questions
            .iter()
            .map(|question| (
                question.proposal,
                question.edited,
                question.misunderstandings.len()
            ))
            .collect::<Vec<_>>(),
        vec![(1, true, 1), (2, false, 2)],
        "set order follows the proposals; only the edited one is marked"
    );
    let body = |reference: &ContentRef| w.store.content(reference).expect("body");
    assert_eq!(
        body(&questions[0].question),
        EDITED_P1,
        "trimmed human text"
    );
    assert_eq!(body(&questions[0].misunderstandings[0]), P1_M);
    assert_eq!(body(&questions[1].question), P2);
    assert_eq!(
        questions[1]
            .misunderstandings
            .iter()
            .map(body)
            .collect::<Vec<_>>(),
        vec![P2_M1.to_owned(), P2_M2.to_owned()]
    );

    // One atomic batch: two question bodies and three copied points, no
    // topic guard, the session and the topic version the set is bound to.
    let batch = recording.only_batch();
    assert_eq!(batch.topic_guard, None);
    assert_eq!(
        batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        vec![EDITED_P1, P1_M, P2, P2_M1, P2_M2]
    );
    assert!(batch.expected_versions.contains(&ExpectedStreamVersion {
        stream_id: w.session,
        version: before_view.version,
    }));
    // The topic stream is never declared (decision 9): another member's topic
    // write cannot make an adoption conflict.
    assert!(batch
        .expected_versions
        .iter()
        .all(|expected| expected.stream_id != w.topic));

    // No model call, no debit.
    assert_eq!(w.model.calls(), calls);
    let view = w.view().await;
    assert_eq!(view.state.questions_used, before_view.state.questions_used);
    assert_eq!(view.key_question_sets.len(), 1);
    let set = &view.key_question_sets[0];
    assert_eq!(set.set_id, adoption.set_id);
    assert_eq!(set.source, check.answer_ref);
    assert_eq!(set.topic_version, version);
    assert_eq!(set.event_id, appended[0].header.event_id);
    assert_eq!(set.adopted_at_micros, appended[0].header.recorded_at);
    assert_eq!(set.questions[0].question, EDITED_P1);
    assert!(set.questions[0].edited);
    assert_eq!(
        set.questions[1]
            .misunderstandings
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        vec![P2_M1, P2_M2]
    );

    // S-03 now marks the check's proposals as adopted for this version.
    let shown = w.present().await[0].proposals.clone().expect("proposals");
    assert_eq!(shown.status, ProposalSource::Current);
    assert_eq!(shown.adopted_for_topic_version, Some(version));
    // Only a current set from another check is replaced by a new adoption.
    assert!(!shown.replaces_current);
}

#[tokio::test]
async fn adoption_needs_no_question_left_no_resumed_session_and_no_processing_approval() {
    // The processing approval no longer covers the topic.
    let (w, _, check) = checked(3).await;
    w.revoke().await;
    assert_eq!(w.check(Vec::new()).await, Err(Error::Denied));
    let calls = w.model.calls();
    w.adopt(check, both())
        .await
        .expect("adopt without processing approval");
    assert_eq!(w.model.calls(), calls);
    assert_eq!(w.view().await.key_question_sets.len(), 1);

    // The only question was spent by the check: the session is paused.
    let (w, _, check) = checked(1).await;
    let paused = w.view().await;
    assert!(paused.state.exhausted);
    assert!(!paused.state.resumed);
    assert_eq!(w.check(Vec::new()).await, Err(Error::BudgetExhausted));
    let calls = w.model.calls();
    w.adopt(check, vec![pick(2, P2)])
        .await
        .expect("adopt on an exhausted session");
    assert_eq!(w.model.calls(), calls);
    let view = w.view().await;
    assert_eq!(view.state.questions_used, paused.state.questions_used);
    assert!(view.state.exhausted);
    assert_eq!(view.key_question_sets.len(), 1);
}

#[tokio::test]
async fn invalid_selections_are_rejected_before_any_read_or_write() {
    let (w, _, check) = checked(3).await;
    let before = w.store.event_count();
    let six: Vec<KeyQuestionSelection> = (1..=6)
        .map(|number| pick(number, &format!("Question {number}?")))
        .collect();
    for (selections, message) in [
        (
            Vec::new(),
            MessageCodeWire::Choose {
                field: RefusalFieldWire::KeyQuestion,
            },
        ),
        (six, MessageCodeWire::TooManyKeyQuestions),
        (vec![pick(1, " \t\n ")], MessageCodeWire::KeyQuestionBlank),
        (
            vec![pick(1, "First line\nSecond line")],
            MessageCodeWire::KeyQuestionMultiline,
        ),
        (
            vec![pick(1, "Bell\u{7} question")],
            MessageCodeWire::KeyQuestionMultiline,
        ),
        (
            vec![pick(1, &"가".repeat(301))],
            MessageCodeWire::KeyQuestionTooLong { limit: 300 },
        ),
        (
            vec![pick(1, "One"), pick(1, "Two")],
            MessageCodeWire::InvalidProposalSelection,
        ),
        (
            vec![pick(0, "Zero")],
            MessageCodeWire::InvalidProposalSelection,
        ),
    ] {
        // Judged before the session is even looked up.
        assert_eq!(
            w.adopt_with(
                Adopt {
                    session: id(0xBAD5_0001),
                    ..w.adoption(check)
                },
                selections.clone(),
            )
            .await,
            Err(Error::Invalid(message)),
            "{message:?}"
        );
        assert_eq!(
            w.adopt(check, selections).await,
            Err(Error::Invalid(message)),
            "{message:?}"
        );
    }
    // A number beyond the check's proposals is judged against the check.
    for selections in [vec![pick(3, "Third")], vec![pick(1, P1), pick(3, "Third")]] {
        assert_eq!(
            w.adopt(check, selections).await,
            Err(Error::Invalid(MessageCodeWire::InvalidProposalSelection))
        );
    }
    assert_eq!(w.store.event_count(), before);
    assert!(w.view().await.key_question_sets.is_empty());

    // 300 characters, counted in characters, is accepted.
    let widest = "가".repeat(300);
    w.adopt(check, vec![pick(1, &widest)])
        .await
        .expect("300 characters");
    let view = w.view().await;
    let set = &view.key_question_sets[0];
    assert_eq!(set.questions[0].question, widest);
    assert!(set.questions[0].edited);
}

#[tokio::test]
async fn a_retry_replays_and_a_changed_selection_under_the_same_command_conflicts() {
    let (w, _, check) = checked(4).await;
    let command = w.command();
    let first = w
        .adopt_with(
            Adopt {
                command,
                ..w.adoption(check)
            },
            both(),
        )
        .await
        .expect("first adoption");
    let events = w.store.event_count();
    // Trimmed text is the same request.
    let replayed = w
        .adopt_with(
            Adopt {
                command,
                ..w.adoption(check)
            },
            vec![pick(2, P2), pick(1, EDITED_P1)],
        )
        .await
        .expect("replay");
    assert_eq!(replayed, first);
    assert_eq!(w.store.event_count(), events);

    w.check(Vec::new()).await.expect("second check");
    let other_check = w.last_check(w.session).await.answer_ref.content_id;
    let events = w.store.event_count();
    for (selections, target) in [
        (vec![pick(1, EDITED_P1), pick(2, P2)], check),
        (vec![pick(2, P2)], check),
        (vec![pick(2, P2), pick(1, P1)], check),
        (both(), other_check),
    ] {
        assert_eq!(
            w.adopt_with(
                Adopt {
                    command,
                    ..w.adoption(target)
                },
                selections,
            )
            .await,
            Err(Error::Conflict)
        );
    }
    assert_eq!(w.store.event_count(), events);
    assert_eq!(w.view().await.key_question_sets.len(), 1);
}

#[tokio::test]
async fn a_replay_is_authorized_first() {
    let (w, _, check) = checked(3).await;
    let command = w.command();
    w.adopt_with(
        Adopt {
            command,
            ..w.adoption(check)
        },
        both(),
    )
    .await
    .expect("first adoption");
    // Access lost: the same replay is NotFound, never the stored receipt.
    let lost = Probe::new(&w.store, true);
    assert_eq!(
        w.adopt_with(
            Adopt {
                reader: lost.as_ref(),
                command,
                ..w.adoption(check)
            },
            both(),
        )
        .await,
        Err(Error::NotFound)
    );
    assert!(lost
        .calls()
        .contains(&format!("topic_access_snapshot({})", w.topic)));
    // Another member reusing the command id gets nothing either.
    assert_eq!(
        w.adopt_with(
            Adopt {
                principal: human(OBSERVER),
                command,
                ..w.adoption(check)
            },
            both(),
        )
        .await,
        Err(Error::NotFound)
    );
    assert_eq!(w.adoption_events(), 1);
}

#[tokio::test]
async fn non_owners_unknown_sessions_and_foreign_check_ids_get_the_same_not_found() {
    let w = World::new(3).await;
    w.check(Vec::new()).await.expect("owner check");
    let check = w.last_check(w.session).await.answer_ref.content_id;
    let observer_session = w.open_session(OBSERVER, 2).await;
    w.check_as(OBSERVER, observer_session, Vec::new())
        .await
        .expect("observer check");
    let observer_check = w.last_check(observer_session).await.answer_ref.content_id;
    let before = w.store.event_count();
    for (label, attempt) in [
        (
            "related member",
            Adopt {
                principal: human(OBSERVER),
                ..w.adoption(check)
            },
        ),
        (
            "unrelated member",
            Adopt {
                principal: human(BYSTANDER),
                ..w.adoption(check)
            },
        ),
        (
            "non-member",
            Adopt {
                principal: human(OUTSIDER),
                ..w.adoption(check)
            },
        ),
        (
            "unknown session",
            Adopt {
                session: id(0xBAD5_0001),
                ..w.adoption(check)
            },
        ),
        ("another session's check", w.adoption(observer_check)),
        ("unknown check", w.adoption(id(0xBAD5_0002))),
        (
            "own session, another member's check",
            Adopt {
                principal: human(OBSERVER),
                session: observer_session,
                ..w.adoption(check)
            },
        ),
    ] {
        assert_eq!(
            w.adopt_with(attempt, both()).await,
            Err(Error::NotFound),
            "{label}"
        );
    }
    // Only a person adopts; an agent or the system is denied before anything else.
    for kind in [ActorKind::Agent, ActorKind::System] {
        let principal = Principal {
            actor: Actor {
                kind,
                id: id(OWNER).to_string(),
            },
        };
        for selections in [both(), Vec::new()] {
            assert_eq!(
                w.adopt_with(
                    Adopt {
                        principal: principal.clone(),
                        ..w.adoption(check)
                    },
                    selections,
                )
                .await,
                Err(Error::Denied)
            );
        }
    }
    assert_eq!(w.store.event_count(), before);
    assert!(w.view().await.key_question_sets.is_empty());
    assert!(w
        .view_of(observer_session)
        .await
        .key_question_sets
        .is_empty());
}

#[tokio::test]
async fn stale_proposals_are_shown_with_a_reason_but_cannot_be_adopted() {
    let (w, _, check) = checked(3).await;
    w.revise_material(OWNER, w.memo, 1).await;
    assert_eq!(
        w.impact().await.stale(check),
        vec![AiStaleReasonWire::EvidenceRevised]
    );
    let before = w.store.event_count();
    assert_eq!(
        w.adopt(check, both()).await,
        Err(Error::Invalid(MessageCodeWire::ProposalsOutOfDate))
    );
    assert_eq!(w.store.event_count(), before);
    let shown = w.present().await[0].proposals.clone().expect("proposals");
    assert_eq!(shown.status, ProposalSource::Stale);
    assert_eq!(shown.questions.len(), 2);
    assert_eq!(shown.adopted_for_topic_version, None);
    assert!(!shown.replaces_current);
}

#[derive(Debug, Clone, Copy)]
enum Revocation {
    Withdrawn,
    AccessLost,
    SharingStopped,
}

#[tokio::test]
async fn revoked_proposals_are_withheld_and_cannot_be_adopted() {
    for revocation in [
        Revocation::Withdrawn,
        Revocation::AccessLost,
        Revocation::SharingStopped,
    ] {
        let w = World::new(3).await;
        let shared = match revocation {
            Revocation::SharingStopped => {
                let material = w.material(OBSERVER, "Only me", SHARED_TITLE).await;
                Some((material, w.share(OBSERVER, material, OWNER).await))
            }
            Revocation::Withdrawn | Revocation::AccessLost => None,
        };
        w.check(Vec::new()).await.expect("check");
        let check = w.last_check(w.session).await;
        let used_title = w.material_title(shared.map_or(w.memo, |(material, _)| material));
        assert!(
            check
                .provenance
                .as_ref()
                .is_some_and(|provenance| provenance.used_content.contains(&used_title)),
            "{revocation:?}: the check used the title"
        );
        match revocation {
            Revocation::Withdrawn => w.withdraw_material(OWNER, w.memo).await,
            Revocation::AccessLost => w.report_access_lost(OWNER, w.memo).await,
            Revocation::SharingStopped => {
                let (_, share_id) = shared.expect("shared material");
                w.stop_sharing(OBSERVER, share_id).await;
            }
        }
        let before = w.store.event_count();
        assert_eq!(
            w.adopt(check.answer_ref.content_id, both()).await,
            Err(Error::Invalid(MessageCodeWire::ProposalsGone)),
            "{revocation:?}"
        );
        assert_eq!(w.store.event_count(), before);
        let shown = w.present().await[0].proposals.clone().expect("proposals");
        assert_eq!(shown.status, ProposalSource::Revoked, "{revocation:?}");
        assert!(shown.questions.is_empty(), "{revocation:?}");
        assert_eq!(shown.adopted_for_topic_version, None);
    }
}

#[tokio::test]
async fn a_topic_advance_between_the_judgement_reads_conflicts() {
    let (w, _, check) = checked(3).await;
    let advancing = Advancing {
        world: &w,
        before_read: true,
    };
    let session_events = w.session_events(w.session);
    let posed = w.posed_count();
    assert_eq!(
        w.adopt_with(
            Adopt {
                workbench: &advancing,
                ..w.adoption(check)
            },
            both(),
        )
        .await,
        Err(Error::Conflict)
    );
    assert_eq!(w.posed_count(), posed + 1);
    assert_eq!(w.session_events(w.session), session_events);
    assert!(w.view().await.key_question_sets.is_empty());
    // A fresh attempt binds the set to the version as it is now.
    let adoption = w.adopt(check, both()).await.expect("fresh adoption");
    assert_eq!(adoption.topic_version, w.version().await);
}

#[tokio::test]
async fn another_members_topic_write_before_the_commit_does_not_conflict() {
    // The write lands after the judgement read and before the commit. The
    // adoption declares no topic stream, so it commits, stays bound to the
    // version it judged and is superseded at read time.
    let (w, _, check) = checked(3).await;
    let advancing = Advancing {
        world: &w,
        before_read: false,
    };
    let judged = w.version().await;
    let adoption = w
        .adopt_with(
            Adopt {
                workbench: &advancing,
                ..w.adoption(check)
            },
            both(),
        )
        .await
        .expect("adoption is not blocked by another member's topic write");
    assert_eq!(adoption.topic_version, judged);
    assert!(w.version().await > judged);
    let sets = w.view().await.key_question_sets;
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].topic_version, judged);
    assert_eq!(
        w.current_set().await.status,
        PersonalSetStatusWire::Superseded
    );
}

#[tokio::test]
async fn two_concurrent_adoptions_commit_exactly_once() {
    let (w, _, check) = checked(3).await;
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let paused = w.adopt(check, both());
    let competing = async {
        hold.wait_held().await;
        let adopted = w.adopt(check, vec![pick(2, P2)]).await;
        hold.release();
        adopted
    };
    let (paused, competing) = tokio::join!(paused, competing);
    assert_eq!(paused, Err(Error::Conflict));
    let committed = competing.expect("the competing adoption commits first");
    assert_eq!(w.adoption_events(), 1);
    let sets = w.view().await.key_question_sets;
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].set_id, committed.set_id);
    assert_eq!(sets[0].questions.len(), 1);
}

// ── Understanding ───────────────────────────────────────────────────────────

#[tokio::test]
async fn private_questions_hold_only_when_unanswered_or_unmarked() {
    let (w, question, adoption) = adopted(3).await;
    let version = w.version().await;
    let set = w.current_set().await;
    assert_eq!(set.set_id, adoption.set_id);
    assert_eq!(set.status, PersonalSetStatusWire::Current);
    assert_eq!(set.topic_version, version);
    assert_eq!(set.source_check, 1);
    assert!(!set.included_in_latest_check);
    assert_eq!(
        set.questions
            .iter()
            .map(|question| (
                question.question.as_str(),
                question.edited,
                question.misunderstandings.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (EDITED_P1, true, vec![P1_M.to_owned()]),
            (P2, false, vec![P2_M1.to_owned(), P2_M2.to_owned()]),
        ]
    );

    for (label, unclear, first, second, outcome, held) in [
        (
            "a private question unanswered",
            false,
            ("", vec![MarkWire::Understood]),
            (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
            "Held",
            1,
        ),
        (
            "a possible misunderstanding unmarked",
            false,
            (ANSWER_ONE, vec![MarkWire::Understood]),
            (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Unmarked]),
            "Held",
            1,
        ),
        (
            "nothing answered or marked",
            false,
            ("", vec![MarkWire::Unmarked]),
            (" ", vec![MarkWire::Unmarked, MarkWire::Unmarked]),
            "Held",
            2,
        ),
        (
            "disagreement marked, everything else understood",
            false,
            (ANSWER_ONE, vec![MarkWire::Disagree]),
            (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
            "Aligned",
            0,
        ),
        (
            "disagreement everywhere",
            false,
            (ANSWER_ONE, vec![MarkWire::Disagree]),
            (ANSWER_TWO, vec![MarkWire::Disagree, MarkWire::Disagree]),
            "Aligned",
            0,
        ),
        (
            "an unclear common question still holds",
            true,
            (ANSWER_ONE, vec![MarkWire::Understood]),
            (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
            "Held",
            0,
        ),
    ] {
        let before = w.alignment_events();
        w.understand(
            OWNER,
            record(
                version,
                vec![common(question, "Shared answer", unclear)],
                Some(personal(&set, vec![first, second])),
            ),
        )
        .await
        .expect(label);
        assert_eq!(w.alignment_events(), before + 1);
        let s07 = w.s07(OWNER).await;
        let latest = &s07.my_checks[0];
        assert_eq!(latest.outcome, outcome, "{label}");
        assert_eq!(latest.personal_answers.len(), 2, "{label}");
        assert_eq!(unresolved(&latest.personal_answers), held, "{label}");
        assert!(
            s07.my_key_questions
                .as_ref()
                .is_some_and(|set| set.included_in_latest_check),
            "{label}"
        );
    }

    // The model's unknowns are no possible misunderstanding and hold nothing.
    let check = w.last_check(w.session).await;
    assert_eq!(output(&check).answer.unknowns, vec![UNKNOWN.to_owned()]);
    assert!(set.questions.iter().all(|question| question
        .misunderstandings
        .iter()
        .all(|point| point.as_str() != UNKNOWN)));

    // What the record holds: the member's own text, the set's references.
    let recording = RecordingCommit::new(&w.store);
    w.understand_via(
        &recording,
        true,
        OWNER,
        w.command(),
        record(
            version,
            vec![common(question, "Shared answer", false)],
            Some(personal(
                &set,
                vec![
                    (ANSWER_ONE, vec![MarkWire::Disagree]),
                    (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
                ],
            )),
        ),
    )
    .await
    .expect("aligned with a disagreement");
    let batch = recording.only_batch();
    assert_eq!(
        batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        vec!["Shared answer", ANSWER_ONE, ANSWER_TWO, REASON],
        "questions and points are referenced, not written again"
    );
    assert!(batch.expected_versions.contains(&ExpectedStreamVersion {
        stream_id: w.session,
        version: w.view().await.version,
    }));
    let DomainEvent::AlignmentRecorded(event) = &batch.events[0].event else {
        panic!("alignment event {:?}", batch.events[0].event);
    };
    assert_eq!(event.outcome, AlignmentOutcome::Aligned);
    let recorded = event.personal.as_ref().expect("private answers recorded");
    assert_eq!(recorded.session_id, w.session);
    assert_eq!(recorded.set_id, set.set_id);
    let sets = w.view().await.key_question_sets;
    assert_eq!(recorded.answers.len(), sets[0].questions.len());
    for (answer, question) in recorded.answers.iter().zip(&sets[0].questions) {
        assert_eq!(answer.question_id, question.question_id);
        assert_eq!(answer.question, question.question_ref);
        assert_eq!(
            answer
                .misunderstandings
                .iter()
                .map(|marked| marked.misunderstanding.clone())
                .collect::<Vec<_>>(),
            question
                .misunderstandings
                .iter()
                .map(|(reference, _)| reference.clone())
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(
        recorded.answers[0].misunderstandings[0].mark,
        MisunderstandingMark::Disagree
    );
    assert_eq!(
        w.s07(OWNER).await.my_checks[0].personal_answers,
        vec![
            PersonalKeyQuestionAnswerWire {
                question: Some(EDITED_P1.into()),
                answer: Some(ANSWER_ONE.into()),
                marks: vec![PersonalMarkWire {
                    misunderstanding: P1_M.into(),
                    mark: MarkWire::Disagree,
                }],
            },
            PersonalKeyQuestionAnswerWire {
                question: Some(P2.into()),
                answer: Some(ANSWER_TWO.into()),
                marks: vec![
                    PersonalMarkWire {
                        misunderstanding: P2_M1.into(),
                        mark: MarkWire::Understood,
                    },
                    PersonalMarkWire {
                        misunderstanding: P2_M2.into(),
                        mark: MarkWire::Understood,
                    },
                ],
            },
        ]
    );

    // Marks that do not match the points, unknown and repeated questions.
    let before = w.store.event_count();
    let mut unknown = resolved(&set);
    unknown.answers[0].question_id = id(0x0D5E_7002);
    let mut repeated = resolved(&set);
    repeated.answers[1].question_id = repeated.answers[0].question_id;
    for invalid in [
        personal(
            &set,
            vec![
                (ANSWER_ONE, Vec::new()),
                (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
            ],
        ),
        personal(
            &set,
            vec![
                (ANSWER_ONE, vec![MarkWire::Understood, MarkWire::Understood]),
                (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
            ],
        ),
        unknown,
        repeated,
    ] {
        assert_eq!(
            w.understand(
                OWNER,
                record(
                    version,
                    vec![common(question, "Shared answer", false)],
                    Some(invalid)
                ),
            )
            .await,
            Err(WorkbenchError::Invalid(MessageCodeWire::InvalidRequest))
        );
    }
    assert_eq!(w.store.event_count(), before);
}

#[tokio::test]
async fn a_private_set_mismatch_conflicts_without_a_commit() {
    let (w, question, _) = adopted(3).await;
    let version = w.version().await;
    let set = w.current_set().await;
    let answers = || vec![common(question, "Shared answer", false)];
    let mut old = resolved(&set);
    old.set_id = id(0x0D5E_7001);
    for (label, who, personal) in [
        ("current set without private answers", OWNER, None),
        ("answers for another set", OWNER, Some(old)),
        (
            "private answers without a session",
            OBSERVER,
            Some(resolved(&set)),
        ),
    ] {
        assert_eq!(
            w.understand(who, record(version, answers(), personal))
                .await,
            Err(WorkbenchError::Conflict),
            "{label}"
        );
    }
    w.open_session(OBSERVER, 2).await;
    assert_eq!(
        w.understand(OBSERVER, record(version, answers(), Some(resolved(&set))))
            .await,
        Err(WorkbenchError::Conflict),
        "private answers from a session without a set"
    );
    assert_eq!(w.alignment_events(), 0);
}

#[tokio::test]
async fn a_current_set_alone_makes_an_understanding_check_possible() {
    let w = World::new(3).await;
    let version = w.version().await;
    for who in [OWNER, OBSERVER] {
        assert_eq!(
            w.understand(who, record(version, Vec::new(), None)).await,
            Err(WorkbenchError::Invalid(MessageCodeWire::NoKeyQuestions))
        );
    }
    w.check(Vec::new()).await.expect("check");
    let check = w.last_check(w.session).await.answer_ref.content_id;
    w.adopt(check, both()).await.expect("adopt");
    let set = w.current_set().await;
    assert_eq!(
        w.understand(OWNER, record(version, Vec::new(), None)).await,
        Err(WorkbenchError::Conflict)
    );
    w.understand(OWNER, record(version, Vec::new(), Some(resolved(&set))))
        .await
        .expect("a check of the private questions alone");
    let s07 = w.s07(OWNER).await;
    let latest = &s07.my_checks[0];
    assert_eq!(latest.outcome, "Aligned");
    assert!(latest.answers.is_empty());
    assert_eq!(latest.personal_answers.len(), 2);
}

#[tokio::test]
async fn a_superseded_set_is_not_required_and_its_check_is_readopted_without_debit() {
    let (w, question, first) = adopted(3).await;
    let check = w.last_check(w.session).await.answer_ref.content_id;
    let old = w.current_set().await;
    let second = w.pose(OBSERVER, SECOND_COMMON).await;
    let version = w.version().await;
    assert_eq!(version, first.topic_version + 1);

    let set = w.current_set().await;
    assert_eq!(set.status, PersonalSetStatusWire::Superseded);
    assert_eq!(set.set_id, first.set_id);
    assert_eq!(set.topic_version, first.topic_version);
    assert_eq!(set.source_check, 1);
    assert!(set.questions.is_empty());

    let answers = || {
        vec![
            common(question, "Shared answer", false),
            common(second, "Second answer", false),
        ]
    };
    assert_eq!(
        w.understand(OWNER, record(version, answers(), Some(resolved(&old))))
            .await,
        Err(WorkbenchError::Conflict),
        "a superseded set cannot be answered"
    );
    w.understand(OWNER, record(version, answers(), None))
        .await
        .expect("aligned without the superseded set");
    let s07 = w.s07(OWNER).await;
    let latest = &s07.my_checks[0];
    assert_eq!(latest.outcome, "Aligned");
    assert!(latest.personal_answers.is_empty());
    let shown = w.present().await[0].proposals.clone().expect("proposals");
    assert_eq!(shown.status, ProposalSource::Current);
    assert_eq!(shown.adopted_for_topic_version, None);
    assert!(!shown.replaces_current);

    // The same proposals are adopted again for the new version, without a debit.
    let calls = w.model.calls();
    let used = w.view().await.state.questions_used;
    let again = w.adopt(check, both()).await.expect("readopt");
    assert_eq!(again.topic_version, version);
    assert_ne!(again.set_id, first.set_id);
    assert_eq!(w.model.calls(), calls);
    assert_eq!(w.view().await.state.questions_used, used);
    let set = w.current_set().await;
    assert_eq!(set.status, PersonalSetStatusWire::Current);
    assert_eq!(set.set_id, again.set_id);
    assert_eq!(set.topic_version, version);
    assert_eq!(set.questions.len(), 2);
    assert!(!set.included_in_latest_check);
    assert_eq!(w.view().await.key_question_sets.len(), 2);
}

#[tokio::test]
async fn a_stale_set_is_not_required() {
    let (w, question, adoption) = adopted(3).await;
    let old = w.current_set().await;
    w.revise_material(OWNER, w.memo, 1).await;
    let version = w.version().await;
    let set = w.current_set().await;
    assert_eq!(set.status, PersonalSetStatusWire::Stale);
    assert_eq!(set.set_id, adoption.set_id);
    assert!(set.questions.is_empty());
    let answers = || vec![common(question, "Shared answer", false)];
    assert_eq!(
        w.understand(OWNER, record(version, answers(), Some(resolved(&old))))
            .await,
        Err(WorkbenchError::Conflict)
    );
    w.understand(OWNER, record(version, answers(), None))
        .await
        .expect("aligned without the stale set");
    assert_eq!(w.s07(OWNER).await.my_checks[0].outcome, "Aligned");
}

#[tokio::test]
async fn a_revoked_set_is_not_required_and_its_text_is_gone_everywhere() {
    let (w, question, adoption) = adopted(3).await;
    let set = w.current_set().await;
    let version = w.version().await;
    w.understand(
        OWNER,
        record(
            version,
            vec![common(question, "Shared answer", false)],
            Some(resolved(&set)),
        ),
    )
    .await
    .expect("aligned with the private set");
    w.withdraw_material(OWNER, w.memo).await;

    let s07 = w.s07(OWNER).await;
    let revoked = s07.my_key_questions.clone().expect("set status");
    assert_eq!(revoked.status, PersonalSetStatusWire::Revoked);
    assert_eq!(revoked.set_id, adoption.set_id);
    assert!(revoked.questions.is_empty());
    assert_eq!(
        s07.my_checks[0].personal_answers,
        vec![
            PersonalKeyQuestionAnswerWire {
                question: None,
                answer: Some(ANSWER_ONE.into()),
                marks: Vec::new(),
            },
            PersonalKeyQuestionAnswerWire {
                question: None,
                answer: Some(ANSWER_TWO.into()),
                marks: Vec::new(),
            },
        ],
        "the member's own answers stay; the question and point text does not"
    );
    let json = serde_json::to_string(&s07).expect("encode");
    for text in [EDITED_P1, P2, P1_M, P2_M1, P2_M2] {
        assert!(!json.contains(text), "{text}");
    }
    assert!(json.contains(ANSWER_ONE));
    let shown = w.present().await[0].proposals.clone().expect("proposals");
    assert_eq!(shown.status, ProposalSource::Revoked);
    assert!(shown.questions.is_empty());

    let version = w.version().await;
    w.understand(
        OWNER,
        record(
            version,
            vec![common(question, "Shared answer", false)],
            None,
        ),
    )
    .await
    .expect("aligned without the revoked set");
    assert_eq!(w.s07(OWNER).await.my_checks[0].outcome, "Aligned");
}

#[tokio::test]
async fn an_earlier_aligned_check_stays_and_agreeing_follows_the_latest_check() {
    let (w, question, check) = checked(3).await;
    let version = w.version().await;
    w.propose_decision(version).await;
    w.understand(
        OWNER,
        record(
            version,
            vec![common(question, "Shared answer", false)],
            None,
        ),
    )
    .await
    .expect("aligned before adopting");
    w.adopt(check, both()).await.expect("adopt");

    // Adoption holds nothing retroactively.
    let s07 = w.s07(OWNER).await;
    assert_eq!(s07.my_checks.len(), 1);
    assert_eq!(s07.my_checks[0].outcome, "Aligned");
    assert!(s07.my_checks[0].personal_answers.is_empty());
    let set = s07.my_key_questions.expect("set");
    assert_eq!(set.status, PersonalSetStatusWire::Current);
    assert!(!set.included_in_latest_check);
    w.agree(version)
        .await
        .expect("the earlier aligned check still allows agreeing");

    // Held by an unanswered private question: agreeing is refused.
    w.understand(
        OWNER,
        record(
            version,
            vec![common(question, "Shared answer", false)],
            Some(personal(
                &set,
                vec![
                    ("", vec![MarkWire::Understood]),
                    (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
                ],
            )),
        ),
    )
    .await
    .expect("held check");
    assert!(w.current_set().await.included_in_latest_check);
    let before = w.store.event_count();
    assert_eq!(
        w.agree(version).await,
        Err(WorkbenchError::Invalid(MessageCodeWire::AlignRequired {
            topic_version: version
        }))
    );
    assert_eq!(w.store.event_count(), before);

    // Resolved, disagreement included: agreeing is allowed again.
    w.understand(
        OWNER,
        record(
            version,
            vec![common(question, "Shared answer", false)],
            Some(personal(
                &set,
                vec![
                    (ANSWER_ONE, vec![MarkWire::Disagree]),
                    (ANSWER_TWO, vec![MarkWire::Understood, MarkWire::Understood]),
                ],
            )),
        ),
    )
    .await
    .expect("aligned check");
    w.agree(version).await.expect("agree after aligning");
}

#[tokio::test]
async fn a_check_with_private_answers_is_invalidated_like_any_other() {
    let (w, question, _) = adopted(3).await;
    let set = w.current_set().await;
    let version = w.version().await;
    let private = w
        .understand(
            OWNER,
            record(
                version,
                vec![common(question, "Shared answer", false)],
                Some(resolved(&set)),
            ),
        )
        .await
        .expect("private check")
        .target_id;
    let plain = w
        .understand(
            OBSERVER,
            record(
                version,
                vec![common(question, "Observer answer", false)],
                None,
            ),
        )
        .await
        .expect("plain check")
        .target_id;
    w.revise_material(OWNER, w.memo, 1).await;

    let private_invalidation = w.invalidation_of(private);
    let plain_invalidation = w.invalidation_of(plain);
    assert_eq!(private_invalidation.member, id(OWNER));
    assert_eq!(private_invalidation.topic_version, version + 1);
    let mut expected = plain_invalidation.clone();
    expected.alignment_id = private;
    expected.member = id(OWNER);
    assert_eq!(private_invalidation, expected);
    for who in [OWNER, OBSERVER] {
        assert!(w.s07(who).await.my_checks[0].invalidation.is_some());
    }
}

// ── Members without a private set ───────────────────────────────────────────

/// One common key question and an owner check, adopted when `adopt`.
async fn twin(adopt: bool) -> (World, Uuid) {
    let (w, question, check) = checked(3).await;
    if adopt {
        w.adopt(check, both()).await.expect("adopt");
    }
    (w, question)
}

#[tokio::test]
async fn a_member_without_a_session_commits_the_baseline_batch() {
    let mut runs = Vec::new();
    for with_sessions in [false, true] {
        // Another member's set exists in both worlds.
        let (w, question) = twin(true).await;
        let version = w.version().await;
        let recording = RecordingCommit::new(&w.store);
        let head = w.store.event_count();
        let result = w
            .understand_via(
                &recording,
                with_sessions,
                OBSERVER,
                w.command(),
                record(
                    version,
                    vec![common(question, "Shared answer", false)],
                    None,
                ),
            )
            .await
            .expect("aligned");
        let batch = recording.only_batch();
        assert_eq!(
            batch.expected_versions,
            vec![
                ExpectedStreamVersion {
                    stream_id: w.topic,
                    version,
                },
                ExpectedStreamVersion {
                    stream_id: result.target_id,
                    version: 0,
                },
            ]
        );
        assert_eq!(
            batch.topic_guard,
            Some(TopicSnapshotGuard::for_topic(
                w.topic,
                LedgerPosition(head as u64)
            ))
        );
        assert_eq!(
            batch
                .content_writes
                .iter()
                .map(|write| write.body.as_str())
                .collect::<Vec<_>>(),
            vec!["Shared answer", REASON]
        );
        let expected = AlignmentRecorded {
            schema_version: 1,
            alignment_id: result.target_id,
            topic_id: w.topic,
            member: id(OBSERVER),
            topic_version: version,
            answers: vec![KeyQuestionAnswer {
                question_id: question,
                answer: Some(batch.content_writes[0].reference.clone()),
                meaning_unclear: false,
            }],
            reason: batch.content_writes[1].reference.clone(),
            outcome: AlignmentOutcome::Aligned,
            personal: None,
        };
        assert_eq!(batch.events.len(), 1);
        let recorded = &batch.events[0];
        assert_eq!(recorded.header.stream_id, result.target_id);
        assert_eq!(recorded.event, DomainEvent::AlignmentRecorded(expected));
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert!(!String::from_utf8_lossy(recorded.header.payload.as_bytes()).contains("personal"));
        runs.push((batch, result));
    }
    assert_eq!(
        runs[0], runs[1],
        "reading sessions changes nothing for a member without one"
    );
}

#[tokio::test]
async fn a_member_with_a_session_but_no_set_only_declares_the_session_version() {
    let mut runs = Vec::new();
    for with_sessions in [false, true] {
        let (w, question) = twin(false).await;
        let version = w.version().await;
        let session_version = w.view().await.version;
        let recording = RecordingCommit::new(&w.store);
        let result = w
            .understand_via(
                &recording,
                with_sessions,
                OWNER,
                w.command(),
                record(
                    version,
                    vec![common(question, "Shared answer", false)],
                    None,
                ),
            )
            .await
            .expect("aligned");
        runs.push((recording.only_batch(), result, session_version, w.session));
    }
    let (baseline, baseline_result, _, _) = &runs[0];
    let (batch, result, session_version, session) = &runs[1];
    assert_eq!(result, baseline_result);
    assert_eq!(batch.events, baseline.events);
    assert_eq!(batch.content_writes, baseline.content_writes);
    assert_eq!(batch.topic_guard, baseline.topic_guard);
    assert_eq!(batch.idempotency, baseline.idempotency);
    assert!(matches!(
        &batch.events[0].event,
        DomainEvent::AlignmentRecorded(event) if event.personal.is_none()
    ));
    let sorted = |mut versions: Vec<ExpectedStreamVersion>| {
        versions.sort_by_key(|expected| expected.stream_id);
        versions
    };
    let mut expected = baseline.expected_versions.clone();
    expected.push(ExpectedStreamVersion {
        stream_id: *session,
        version: *session_version,
    });
    assert_eq!(
        sorted(batch.expected_versions.clone()),
        sorted(expected),
        "only the member's own session stream is added"
    );
}

#[tokio::test]
async fn understanding_json_without_a_set_keeps_its_keys() {
    const VIEW_KEYS: [&str; 8] = [
        "key_questions",
        "my_checks",
        "my_stances",
        "read_at_micros",
        "schema_version",
        "shared_stances",
        "topic_id",
        "topic_version",
    ];
    const CHECK_KEYS: [&str; 8] = [
        "alignment_id",
        "answers",
        "context_changed",
        "invalidation",
        "outcome",
        "reason",
        "recorded_at_micros",
        "topic_version",
    ];
    // The owner has a session with a check, the observer has no session.
    let (w, question) = twin(false).await;
    let version = w.version().await;
    for who in [OWNER, OBSERVER] {
        w.understand(
            who,
            record(
                version,
                vec![common(question, "Shared answer", false)],
                None,
            ),
        )
        .await
        .expect("aligned");
    }
    for who in [OWNER, OBSERVER] {
        let s07 = w.s07(who).await;
        assert_eq!(
            keys(&serde_json::to_string(&s07).expect("encode")),
            VIEW_KEYS
        );
        assert_eq!(
            keys(&serde_json::to_string(&s07.my_checks[0]).expect("encode")),
            CHECK_KEYS
        );
    }
    // Once the owner adopts, only the owner's read gains the private set.
    let check = w.last_check(w.session).await.answer_ref.content_id;
    w.adopt(check, both()).await.expect("adopt");
    let owner_keys = keys(&serde_json::to_string(&w.s07(OWNER).await).expect("encode"));
    assert!(owner_keys
        .iter()
        .any(|key| key.as_str() == "my_key_questions"));
    let observer = w.s07(OBSERVER).await;
    assert_eq!(
        keys(&serde_json::to_string(&observer).expect("encode")),
        VIEW_KEYS
    );
    assert_eq!(
        keys(&serde_json::to_string(&observer.my_checks[0]).expect("encode")),
        CHECK_KEYS
    );
}

// ── Non-disclosure ──────────────────────────────────────────────────────────

/// S-07 as `who` reads it through a recording probe: the view without its read
/// time, the reflected position and every read-port call made.
async fn observed(w: &World, who: u128) -> (TopicUnderstandingWire, LedgerPosition, Vec<String>) {
    let probe = Probe::new(&w.store, false);
    let service = TopicUnderstandingService::new(
        probe.clone(),
        probe.clone(),
        w.store.clone(),
        w.clock.clone(),
        Some(probe.clone() as Arc<dyn AiSessionReadPort>),
    );
    let (mut view, position) = service
        .read_reflected(id(who), w.topic)
        .await
        .expect("S-07");
    view.read_at_micros = 0;
    (view, position, probe.calls())
}

#[tokio::test]
async fn another_members_set_changes_neither_their_reads_nor_their_commits() {
    let w = World::new(4).await;
    let observer_session = w.open_session(OBSERVER, 3).await;
    let question = w.pose(OWNER, COMMON_QUESTION).await;
    w.check(Vec::new()).await.expect("owner check");
    let check = w.last_check(w.session).await.answer_ref.content_id;

    let (before, before_position, before_calls) = observed(&w, OBSERVER).await;
    assert_eq!(
        before_position,
        LedgerPosition(w.store.event_count() as u64)
    );
    let recording = RecordingCommit::new(&w.store);
    w.adopt_with(
        Adopt {
            commit: &recording,
            ..w.adoption(check)
        },
        both(),
    )
    .await
    .expect("owner adopts");
    let batch = recording.only_batch();
    assert_eq!(
        batch.topic_guard, None,
        "no topic guard, so no conflict oracle"
    );
    for recorded in &batch.events {
        assert_eq!(recorded.header.stream_id, w.session);
        assert!(matches!(recorded.event, DomainEvent::AiSession(_)));
    }
    assert!(!batch
        .expected_versions
        .iter()
        .any(|expected| expected.stream_id == observer_session));

    let (after, after_position, after_calls) = observed(&w, OBSERVER).await;
    assert_eq!(after, before);
    assert_eq!(after_calls, before_calls, "the same read-port calls");
    assert!(before_calls.contains(&format!("session_content({observer_session})")));
    assert!(
        !before_calls.contains(&format!("session_content({})", w.session)),
        "another member's session is never read"
    );
    assert_eq!(
        after_position,
        LedgerPosition(w.store.event_count() as u64),
        "only the ledger head, which every commit moves"
    );
    let json = serde_json::to_string(&after).expect("encode");
    for absent in [
        "my_key_questions",
        "personal_answers",
        EDITED_P1,
        P2,
        P1_M,
        P2_M1,
        P2_M2,
    ] {
        assert!(!json.contains(absent), "{absent}");
    }
    assert!(observed(&w, OWNER).await.0.my_key_questions.is_some());

    // The observer's understanding check commits around the owner's adoption.
    let version = w.version().await;
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let aligned = w.understand(
        OBSERVER,
        record(
            version,
            vec![common(question, "Observer answer", false)],
            None,
        ),
    );
    let competing = async {
        hold.wait_held().await;
        let adopted = w.adopt(check, both()).await;
        hold.release();
        adopted
    };
    let (aligned, adopted) = tokio::join!(aligned, competing);
    aligned.expect("the observer's check is not blocked by the owner's adoption");
    adopted.expect("the owner adopts again");

    // So does the observer's own adoption.
    w.check_as(OBSERVER, observer_session, Vec::new())
        .await
        .expect("observer check");
    let observer_check = w.last_check(observer_session).await.answer_ref.content_id;
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let observer_adoption = w.adopt_with(
        Adopt {
            principal: human(OBSERVER),
            session: observer_session,
            ..w.adoption(observer_check)
        },
        vec![pick(1, "Observer question")],
    );
    let competing = async {
        hold.wait_held().await;
        let adopted = w.adopt(check, vec![pick(2, P2)]).await;
        hold.release();
        adopted
    };
    let (observer_adoption, adopted) = tokio::join!(observer_adoption, competing);
    observer_adoption.expect("the observer's adoption is not blocked by the owner's");
    adopted.expect("the owner adopts a third time");

    // Each member sees only their own set.
    let owner_set = w.current_set().await;
    assert_eq!(owner_set.questions.len(), 1);
    assert_eq!(owner_set.questions[0].question, P2);
    let observer = w.s07(OBSERVER).await;
    let observer_set = observer.my_key_questions.clone().expect("observer set");
    assert_eq!(observer_set.questions.len(), 1);
    assert_eq!(observer_set.questions[0].question, "Observer question");
    let json = serde_json::to_string(&observer).expect("encode");
    for absent in [EDITED_P1, P2] {
        assert!(!json.contains(absent), "{absent}");
    }
}

// ── The AI records no understanding ─────────────────────────────────────────

#[tokio::test]
async fn checks_and_adoptions_record_only_session_events() {
    let w = World::new(3).await;
    w.pose(OWNER, COMMON_QUESTION).await;
    let mark = w.store.event_count();
    w.check(Vec::new()).await.expect("check");
    let check = w.last_check(w.session).await.answer_ref.content_id;
    w.adopt(check, both()).await.expect("adopt");
    let appended = w.store.events()[mark..].to_vec();
    assert_eq!(
        appended.len(),
        5,
        "admission, answer, evidence, output link and adoption"
    );
    for recorded in &appended {
        assert_eq!(recorded.header.stream_id, w.session);
        assert!(
            matches!(recorded.event, DomainEvent::AiSession(_)),
            "only session events: {:?}",
            recorded.event
        );
    }
    assert!(!w.store.events().iter().any(|recorded| matches!(
        recorded.event,
        DomainEvent::AlignmentRecorded(_)
            | DomainEvent::StanceRecorded(_)
            | DomainEvent::DecisionProposed(_)
            | DomainEvent::DecisionRevised(_)
            | DomainEvent::DecisionStatementRecorded(_)
            | DomainEvent::ObjectionRaised(_)
    )));
    for viewer in [OWNER, OBSERVER, BYSTANDER] {
        let s07 = w.s07(viewer).await;
        assert!(s07.my_checks.is_empty());
        assert!(s07.my_stances.is_empty());
        assert!(s07.shared_stances.is_empty());
    }
}
