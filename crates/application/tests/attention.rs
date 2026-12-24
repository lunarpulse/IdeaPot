// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own attention list and personal notification settings against
//! the in-memory ledger: every item kind appears only for the members whose
//! next step it is and leaves when that step is gone, settings and read marks
//! live on the viewer's own stream and change nothing else, the list never
//! carries bodies or ids beyond its own screen anchors, and a topic that cannot
//! be read consistently fails the whole read.
use ideapot_wire::MessageCodeWire;
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    answer_expert_request, approve_data_processing, ask_question, correct_client_statement,
    decline_expert_request, dispatch_expert_request, handle_agreement, handle_membership,
    handle_open_topic, handle_share_items, handle_understanding, handle_workbench,
    mark_attention_read, notification_preferences_stream_id, officialize_decision, open_ai_session,
    ports::topic::TopicListSnapshot,
    pose_client_question, raise_question_limit, read_notification_settings, record_client_answer,
    record_execution_progress, register_execution, request_expert_clarification, resume_ai_session,
    set_notification_settings, state_execution_judgment, supersede_client_statement,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    withdraw_expert_answer, withdraw_expert_request, AccessReadPort, Actor, ActorKind,
    AiSessionReadPort, ApproveDataProcessing, AttentionCommandPorts, AttentionError,
    AttentionItemKey, AttentionReadPorts, AttentionService, ClientChannel,
    CorrectClientStatementRequest, DomainEvent, ExecutionJudgment, ExpertRequestStatus,
    ExpertRequestSummary, IdPort, LedgerPosition, LedgerReaderPort, MembershipAction,
    MembershipRequest, ModelAnswer, ModelError, ModelPort, ModelRequest, NotificationDelivery,
    NotificationEvent, OfficializeDecisionRequest, OpenTopicRequest, PartialPerspective, PortError,
    PoseClientQuestionRequest, Principal, RecordClientAnswerRequest,
    RecordExecutionProgressRequest, RecordedDomainEvent, RegisterExecutionRequest, Reversibility,
    ShareItemsPorts, SharingService, StateExecutionJudgmentRequest,
    SupersedeClientStatementRequest, TopicAccessSnapshot, TopicAgreementService, TopicCommandPorts,
    TopicListItem, TopicListPort, TopicUnderstandingService, TopicWorkbenchService,
    UnderstandingReads, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire, TopicAgreementWire},
    understanding::{
        KeyQuestionAnswerInputWire, TopicUnderstandingWire, UnderstandingActionWire,
        UnderstandingCommandWire,
    },
    AttentionCategoryWire as Category, AttentionImportanceWire as Importance, AttentionItemWire,
    AttentionListWire, AttentionPremiseWire, AttentionScreenWire as Screen, AttentionSummaryWire,
    ClaimReviewNeedWire, ClientStatementCitationWire, MaterialCitationWire,
    NotificationDeliveryWire as Delivery, NotificationSettingsWire, ShareItemsWire,
    ShareSelectionWire, SharingPreviewRequestWire, WorkbenchActionWire, WorkbenchCommandWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Related member and the expert the owner asks.
const R: u128 = 2;
/// Member who is not related.
const B: u128 = 3;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 3] = [OWNER, R, B];

const TITLE: &str = "Pilot topic";
const CONDITION: &str = "Confirm with a pilot";
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;
/// 2024-02-28T00:00:00Z.
const BASE_MS: i64 = 1_709_078_400_000;
/// 2024-02-29T00:00:00Z, a leap day.
const LEAP_DAY_MS: i64 = 1_709_164_800_000;
/// 2024-12-31T00:00:00Z.
const NEW_YEARS_EVE_MS: i64 = 1_735_603_200_000;

const CHANGED: &str = "Evidence you cited changed after you recorded this claim.";
const UNAVAILABLE: &str = "Evidence you cited was withdrawn or became unavailable.";
const PRIVATE_REVISED: &str = "Your Only-me material cited here was revised.";
const STATEMENT_CHANGED: &str =
    "A client statement your claim interprets was corrected or superseded.";
const INVALID_KEYS: MessageCodeWire = MessageCodeWire::Choose {
    field: ideapot_wire::RefusalFieldWire::AttentionItem,
};
const MEANING_CORRECTED: &str = "A concept meaning your claim is linked to was corrected.";
const IMPACT_LINK: &str = "Review the impact";

fn impact_anchor(topic_version: u64) -> String {
    format!("impact-change-v{topic_version}")
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn micros(millis: i64) -> i64 {
    millis * 1_000
}

fn principal(n: u128, kind: ActorKind) -> Principal {
    Principal {
        actor: Actor {
            kind,
            id: id(n).to_string(),
        },
    }
}

fn human(n: u128) -> Principal {
    principal(n, ActorKind::Human)
}

fn handle_of(n: u128) -> &'static str {
    match n {
        OWNER => "owner",
        R => "zed",
        B => "bystander",
        _ => "a member",
    }
}

fn cite(material_id: Uuid, version: u64) -> MaterialCitationWire {
    MaterialCitationWire {
        material_id,
        version,
    }
}

fn conditional(condition: &str) -> AttentionPremiseWire {
    AttentionPremiseWire {
        state: "Conditional assumption".into(),
        previous_state: None,
        condition: Some(condition.into()),
    }
}

fn settings(expert_requests: Delivery, changes_affecting_me: Delivery) -> NotificationSettingsWire {
    NotificationSettingsWire {
        expert_requests,
        changes_affecting_me,
    }
}

/// Answers every question.
struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

/// Every topic the world opened, with its current access facts; the service
/// itself decides which ones the viewer may list.
struct Topics {
    store: Arc<MemoryCommitPort>,
    titles: Mutex<Vec<(Uuid, String)>>,
    /// Reported instead of the ledger head when set.
    position: Mutex<Option<LedgerPosition>>,
}

#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _principal: Uuid) -> Result<TopicListSnapshot, PortError> {
        let titles = self.titles.lock().clone();
        let mut listed = Vec::new();
        for (topic_id, title) in titles {
            if let Some(snapshot) = self.store.topic_access_snapshot(topic_id).await? {
                listed.push((
                    TopicListItem {
                        topic_id,
                        title,
                        cursor: String::new(),
                    },
                    snapshot,
                ));
            }
        }
        let head = LedgerPosition(self.store.event_count() as u64);
        Ok((listed, self.position.lock().unwrap_or(head)))
    }
}

/// What an [`Interleaving`] reader does on the calls it acts on.
#[derive(Clone, Copy)]
enum Interleave {
    Nothing,
    /// Commits the member's removal before delegating.
    Remove(u128),
    /// Commits a new member's admission (a topic change) before delegating.
    AdmitNewMember,
    /// Reports this authorization position instead of the real one.
    Lower(LedgerPosition),
}

/// Delegates to the store and counts the reads of one topic; on the chosen
/// call (or every call) it changes the ledger or the reported position.
struct Interleaving {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    calls: AtomicUsize,
    /// 1-based calls to act on; `None` acts on every call.
    at: Option<Vec<usize>>,
    action: Interleave,
}

impl Interleaving {
    async fn membership(&self, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("interleaved membership change");
    }
}

impl Interleaving {
    /// Counts this topic's read and performs the chosen change before it.
    async fn act(&self) -> bool {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let acting = self.at.as_ref().is_none_or(|at| at.contains(&call));
        if acting {
            match self.action {
                Interleave::Remove(member) => {
                    self.membership(id(member), MembershipAction::Remove).await;
                }
                Interleave::AdmitNewMember => {
                    let member = self.ids.next_uuid();
                    self.membership(member, MembershipAction::Admit).await;
                }
                Interleave::Nothing | Interleave::Lower(_) => {}
            }
        }
        acting
    }
}

/// The attempt's one full snapshot is the first read of the topic.
#[async_trait]
impl WorkbenchReadPort for Interleaving {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if topic_id != self.topic {
            return self.store.workbench_snapshot(topic_id).await;
        }
        let acting = self.act().await;
        let mut snapshot = self.store.workbench_snapshot(topic_id).await?;
        if let (true, Interleave::Lower(position), Some(snapshot)) =
            (acting, self.action, snapshot.as_mut())
        {
            snapshot.access.authorization_position = position;
        }
        Ok(snapshot)
    }
}

/// The final authorization is the second read of the topic.
#[async_trait]
impl AccessReadPort for Interleaving {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        if topic_id != self.topic {
            return self.store.topic_access_snapshot(topic_id).await;
        }
        let acting = self.act().await;
        let mut snapshot = self.store.topic_access_snapshot(topic_id).await?;
        if let (true, Interleave::Lower(position), Some(snapshot)) =
            (acting, self.action, snapshot.as_mut())
        {
            snapshot.authorization_position = position;
        }
        Ok(snapshot)
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// One expected item, compared field by field.
#[derive(Debug, Clone)]
struct Expect {
    category: Category,
    reason: String,
    impact: String,
    action: String,
    links: Vec<(&'static str, String)>,
    /// The row anchor of the `Review the impact (S-09)` link the item's
    /// topic links are followed by, if it has one.
    impact_anchor: Option<String>,
    premise: Option<AttentionPremiseWire>,
    conditions: Option<String>,
    since_micros: i64,
}

impl Expect {
    fn new(
        category: Category,
        reason: impl Into<String>,
        impact: impl Into<String>,
        action: impl Into<String>,
        links: Vec<(&'static str, String)>,
        since_micros: i64,
    ) -> Self {
        Self {
            category,
            reason: reason.into(),
            impact: impact.into(),
            action: action.into(),
            links,
            impact_anchor: None,
            premise: None,
            conditions: None,
            since_micros,
        }
    }

    fn with_premise(mut self, premise: AttentionPremiseWire) -> Self {
        self.premise = Some(premise);
        self
    }

    fn with_conditions(mut self, conditions: &str) -> Self {
        self.conditions = Some(conditions.into());
        self
    }

    /// The item ends with the S-09 link to `anchor` (`impact-change-v{t}`,
    /// else `impact-review`).
    fn with_impact(mut self, anchor: impl Into<String>) -> Self {
        self.impact_anchor = Some(anchor.into());
        self
    }

    fn anchor(&self) -> &str {
        &self.links[0].1
    }
}

fn claim_anchor(claim: Uuid) -> String {
    format!("claim-{claim}")
}

fn decision_link() -> Vec<(&'static str, String)> {
    vec![("Open decision and consensus", "decision".into())]
}

fn e1(request: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ExpertRequests,
        "owner asked you a clarification question.",
        "owner is waiting for your answer.",
        "Answer it or tell owner you cannot answer.",
        vec![(
            "Open the request",
            format!("incoming-expert-question-{request}"),
        )],
        since,
    )
}

fn sent_link(request: Uuid) -> Vec<(&'static str, String)> {
    vec![(
        "Open your request",
        format!("sent-expert-question-{request}"),
    )]
}

fn e2_answered(request: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ExpertRequests,
        "zed answered your request.",
        "An expert answer is available to you. It is not your understanding check.",
        "Read the answer.",
        sent_link(request),
        since,
    )
}

fn e2_declined(request: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ExpertRequests,
        "zed could not answer your request.",
        "Your request has no answer.",
        "Ask someone else if you still need an answer.",
        sent_link(request),
        since,
    )
}

fn e3(request: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ExpertRequests,
        "Your request to zed was saved but not sent.",
        "zed has not received it.",
        "Send it from your private session.",
        sent_link(request),
        since,
    )
}

fn c1(checked_at: u64, changes: usize, current: u64, since: i64) -> Expect {
    Expect::new(
        Category::ChangesAffectingMe,
        format!(
            "The topic changed after your understanding check at Topic v{checked_at} ({changes} change(s))."
        ),
        "Your understanding check is no longer current.",
        format!("Check your understanding again at Topic v{current}."),
        vec![("Open understanding and stance", "understanding".into())],
        since,
    )
}

fn c2(reason: &str, claim: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ChangesAffectingMe,
        reason,
        "Your claim may no longer be current.",
        "Review your claim.",
        vec![("Open your claim", claim_anchor(claim))],
        since,
    )
}

fn c3(raiser: &str, claim: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::ChangesAffectingMe,
        format!("{raiser} raised an objection to your claim."),
        "Your claim is under review.",
        "Respond to the objection.",
        vec![("Open the objection", claim_anchor(claim))],
        since,
    )
}

fn c4(stated_at: u64, current: u64, since: i64) -> Expect {
    Expect::new(
        Category::ChangesAffectingMe,
        format!("The topic changed after your decision statement at Topic v{stated_at}."),
        "Your statement no longer counts toward consensus.",
        format!("State your position again at Topic v{current}."),
        decision_link(),
        since,
    )
}

fn d1(raiser: &str, claim: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::DissentAndPremises,
        format!("An objection by {raiser} remains unresolved."),
        "Members disagree about this claim.",
        "Read the objection before relying on this claim.",
        vec![("Open the objection", claim_anchor(claim))],
        since,
    )
}

fn d2(contributor: &str, disputing: Uuid, disputed: Uuid, since: i64) -> Expect {
    Expect::new(
        Category::DissentAndPremises,
        format!("A claim by {contributor} disputes another claim."),
        "The two claims are in unresolved dispute.",
        "Read both claims.",
        vec![
            ("Open the disputing claim", claim_anchor(disputing)),
            ("Open the disputed claim", claim_anchor(disputed)),
        ],
        since,
    )
}

fn d3(member: &str, wording: u64, since: i64) -> Expect {
    Expect::new(
        Category::DissentAndPremises,
        format!("{member} dissents from decision wording v{wording}."),
        "There is no consensus on this wording.",
        "Read the dissent before stating or relying on the decision.",
        decision_link(),
        since,
    )
}

fn d4(conclusion: Uuid, premise: Uuid, since: i64, wire: AttentionPremiseWire) -> Expect {
    Expect::new(
        Category::DissentAndPremises,
        "A premise of a conclusion changed.",
        "A conclusion depends on this premise.",
        "Review the conclusion.",
        vec![
            ("Open the conclusion", claim_anchor(conclusion)),
            ("Open the premise", claim_anchor(premise)),
        ],
        since,
    )
    .with_premise(wire)
}

fn d5(wording: u64, related: bool, conditions: &str, since: i64) -> Expect {
    Expect::new(
        Category::DissentAndPremises,
        format!("The conditions of decision wording v{wording} changed."),
        "Statements on earlier wording do not apply.",
        if related {
            "Review the conditions and state your position."
        } else {
            "Review the conditions."
        },
        decision_link(),
        since,
    )
    .with_conditions(conditions)
}

fn importance_of(category: Category) -> Importance {
    match category {
        Category::DissentAndPremises => Importance::High,
        Category::ExpertRequests | Category::ChangesAffectingMe => Importance::Normal,
    }
}

/// Items with this reason whose first link goes to `anchor`.
fn find<'a>(list: &'a AttentionListWire, reason: &str, anchor: &str) -> Vec<&'a AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.reason == reason && item.links.first().is_some_and(|link| link.anchor == anchor)
        })
        .collect()
}

fn keys(list: &AttentionListWire) -> BTreeSet<String> {
    list.items
        .iter()
        .map(|item| item.item_key.clone())
        .collect()
}

/// The item kind, told apart by its fixed needed-action sentence.
fn kind(item: &AttentionItemWire) -> &'static str {
    match item.action.as_str() {
        action if action.starts_with("Answer it or tell ") => "E1",
        "Read the answer." => "E2 answer",
        "Ask someone else if you still need an answer." => "E2 decline",
        "Send it from your private session." => "E3",
        action if action.starts_with("Check your understanding again") => "C1",
        "Review your claim." => "C2",
        "Respond to the objection." => "C3",
        action if action.starts_with("State your position again") => "C4",
        "Read the objection before relying on this claim." => "D1",
        "Read both claims." => "D2",
        "Read the dissent before stating or relying on the decision." => "D3",
        "Review the conclusion." => "D4",
        action if action.starts_with("Review the conditions") => "D5",
        "Read the objection, then accept or reject it with a reason." => "S1",
        "Read the other judgments; state your judgment again if your view changed." => "S2",
        "Check your understanding and state your position on the decision." => "S3 accepted",
        "Read the judgments and their reasons." => "S3 rejected",
        action
            if action.starts_with("Read what the client said, then check your understanding") =>
        {
            "K1"
        }
        "Read the client's response." => "K2",
        action
            if action.starts_with("Read the client's response, then check your understanding") =>
        {
            "K2"
        }
        "Read the client's answer." => "K3",
        other => panic!("unknown item action {other:?}"),
    }
}

fn kinds(list: &AttentionListWire) -> BTreeSet<&'static str> {
    list.items.iter().map(kind).collect()
}

fn is_key(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

struct World {
    store: Arc<MemoryCommitPort>,
    topics: Arc<Topics>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    blobs: MemoryBlobStore,
    extraction: StubExtractionPort,
    topic: Uuid,
    session: Uuid,
    turn: Uuid,
    commands: AtomicU64,
}

impl World {
    /// Owner `owner` (related, the requester), related expert `zed` and the
    /// unrelated member `bystander`, and the owner's private session with
    /// `limit` questions that answered one.
    async fn new(limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in MEMBERS {
            store.set_handle(id(member), handle_of(member));
        }
        let topics = Arc::new(Topics {
            store: store.clone(),
            titles: Mutex::new(Vec::new()),
            position: Mutex::new(None),
        });
        let mut world = World {
            store,
            topics,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(BASE_MS)),
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            turn: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        world.topic = world.open_topic(TITLE).await;
        for member in [R, B] {
            world
                .member(world.topic, member, MembershipAction::Admit)
                .await;
        }
        world.relate(world.topic, R, "Reviews the pilot").await;
        world.relate(world.topic, OWNER, "Asked the question").await;
        approve_data_processing(
            world.store.as_ref(),
            &world.ids,
            world.clock.as_ref(),
            &human(OWNER),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: id(OWNER),
                criteria: Default::default(),
                approved_topic_ids: vec![world.topic],
            },
            world.command(),
        )
        .await
        .expect("approval");
        world.session = open_ai_session(
            world.store.as_ref(),
            world.store.as_ref(),
            &world.ids,
            world.clock.as_ref(),
            &human(OWNER),
            world.topic,
            Some(limit),
        )
        .await
        .expect("session")
        .session_id;
        ask_question(
            &ideapot_application::AiSessionModelPorts {
                commit: world.store.as_ref(),
                reader: world.store.as_ref(),
                workbench: world.store.as_ref(),
                content: world.store.as_ref(),
                model: &Model,
                ids: &world.ids,
                clock: world.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: world.session,
                command_id: world.command(),
                question: "first question".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12000),
            },
        )
        .await
        .expect("first answer");
        world.turn = world
            .store
            .session_content(world.session)
            .await
            .unwrap()
            .unwrap()
            .turns[0]
            .event_id;
        world
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    fn at(&self, millis: i64) {
        self.clock.set_time(millis);
    }

    // ── Topics and members ──────────────────────────────────────────────────

    async fn open_topic(&self, title: &str) -> Uuid {
        let topic = handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: self.command(),
                title: title.into(),
                purpose: "purpose".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        self.topics.titles.lock().push((topic, title.into()));
        topic
    }

    async fn member(&self, topic: Uuid, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id: topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn relate(&self, topic: Uuid, member: u128, reason: &str) {
        let action = MembershipAction::Relate {
            reason: reason.into(),
        };
        self.member(topic, member, action).await;
    }

    async fn topic_version(&self) -> u64 {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
            .access
            .facts
            .version
    }

    // ── Expert requests ─────────────────────────────────────────────────────

    /// The owner asks `zed`; dispatched when the session has questions left.
    async fn request(&self, question: &str) -> ExpertRequestSummary {
        request_expert_clarification(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::ExpertClarificationRequest {
                session_id: self.session,
                command_id: self.command(),
                recipient_id: id(R),
                source_turn_id: self.turn,
                question: question.into(),
                reason: format!("SECRET-REQUEST-REASON {question}"),
            },
        )
        .await
        .expect("request recorded")
    }

    async fn dispatch(&self, request: Uuid) -> ExpertRequestSummary {
        dispatch_expert_request(
            &ideapot_application::ExpertRequestPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::ExpertRequestDispatchRequest {
                session_id: self.session,
                command_id: self.command(),
                request_id: request,
            },
        )
        .await
        .expect("dispatched")
    }

    async fn answer(&self, request: Uuid, answer: &str) {
        answer_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(R),
            ideapot_application::ExpertAnswerRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: self.command(),
                answer: answer.into(),
            },
        )
        .await
        .expect("answer");
    }

    async fn decline(&self, request: Uuid, note: &str) {
        decline_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(R),
            ideapot_application::ExpertDeclineRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: self.command(),
                note: Some(note.into()),
            },
        )
        .await
        .expect("decline");
    }

    async fn withdraw_answer(&self, request: Uuid) {
        withdraw_expert_answer(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(R),
            ideapot_application::ExpertAnswerWithdrawalRequest {
                topic_id: self.topic,
                request_id: request,
                command_id: self.command(),
            },
        )
        .await
        .expect("answer withdrawn");
    }

    async fn withdraw_request(&self, request: Uuid) {
        withdraw_expert_request(
            &ideapot_application::ExpertExchangePorts {
                commit: self.store.as_ref(),
                sessions: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ideapot_application::ExpertRequestWithdrawalRequest {
                session_id: self.session,
                request_id: request,
                command_id: self.command(),
            },
        )
        .await
        .expect("request withdrawn");
    }

    // ── Workbench ───────────────────────────────────────────────────────────

    async fn wb_in(&self, topic: Uuid, who: u128, action: WorkbenchActionWire) -> Uuid {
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
                topic_id: topic,
                action,
            },
        )
        .await
        .expect("workbench command")
        .target_id
    }

    async fn wb(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        self.wb_in(self.topic, who, action).await
    }

    async fn material(&self, who: u128, audience: &str, title: &str) -> Uuid {
        let action = WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: title.into(),
            body: "# Memo\nSECRET-MATERIAL-BODY".into(),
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
            body: "# Memo\nSECRET-REVISED-BODY".into(),
            reason: "SECRET-REVISION-REASON".into(),
            attachment: None,
            interpretation: None,
            position: None,
        };
        self.wb(who, action).await;
    }

    async fn withdraw_material(&self, who: u128, material_id: Uuid) {
        let action = WorkbenchActionWire::WithdrawMaterial {
            material_id,
            reason: "SECRET-WITHDRAWAL-REASON".into(),
        };
        self.wb(who, action).await;
    }

    async fn lose_access(&self, who: u128, material_id: Uuid) {
        let action = WorkbenchActionWire::ReportMaterialAccessLost {
            material_id,
            reason: "SECRET-ACCESS-LOSS-REASON".into(),
        };
        self.wb(who, action).await;
    }

    /// `who` shares their own materials with `recipient` through the real
    /// preview and share command.
    async fn share_materials(&self, who: u128, materials: &[Uuid], recipient: u128) {
        let items: Vec<ShareSelectionWire> = materials
            .iter()
            .map(|&material_id| ShareSelectionWire::Material { material_id })
            .collect();
        let preview =
            SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
                .preview(
                    id(who),
                    SharingPreviewRequestWire {
                        topic_id: self.topic,
                        items: items.clone(),
                        recipients: vec![id(recipient)],
                    },
                )
                .await
                .expect("share preview");
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items,
                recipients: vec![id(recipient)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share");
    }

    fn claim_action(
        state: &str,
        body: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Insight".into(),
            state: state.into(),
            evidence,
            condition: condition.map(str::to_owned),
            scope: None,
            review_result: (state == "Verified fact").then(|| "SECRET-REVIEW-RESULT".into()),
            interprets: Vec::new(),
        }
    }

    async fn claim(
        &self,
        who: u128,
        state: &str,
        body: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) -> Uuid {
        self.wb(who, Self::claim_action(state, body, condition, evidence))
            .await
    }

    async fn review(
        &self,
        who: u128,
        claim_id: Uuid,
        version: u64,
        state: &str,
        condition: Option<&str>,
        evidence: Vec<MaterialCitationWire>,
    ) {
        let action = WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition: condition.map(str::to_owned),
            state: state.into(),
            evidence,
            result: "SECRET-REVIEW-RESULT".into(),
            interprets: None,
        };
        self.wb(who, action).await;
    }

    async fn relate_claims(&self, who: u128, claim_id: Uuid, related_claim_id: Uuid, kind: &str) {
        let action = WorkbenchActionWire::RelateClaim {
            claim_id,
            related_claim_id,
            kind: kind.into(),
        };
        self.wb(who, action).await;
    }

    /// Two of the owner's claims in `topic`, the first disputing the second.
    async fn dispute_in(&self, topic: Uuid) -> (Uuid, Uuid) {
        let mut claims = Vec::new();
        for body in ["SECRET-DISPUTING-BODY", "SECRET-DISPUTED-BODY"] {
            let action = Self::claim_action("Uncertainty", body, None, Vec::new());
            claims.push(self.wb_in(topic, OWNER, action).await);
        }
        let action = WorkbenchActionWire::RelateClaim {
            claim_id: claims[0],
            related_claim_id: claims[1],
            kind: "Disputes".into(),
        };
        self.wb_in(topic, OWNER, action).await;
        (claims[0], claims[1])
    }

    async fn raise(&self, who: u128, claim_id: Uuid, version: u64) -> Uuid {
        let action = WorkbenchActionWire::RaiseObjection {
            claim_id,
            version,
            cited_evidence: None,
            reason: "SECRET-OBJECTION-REASON".into(),
        };
        self.wb(who, action).await
    }

    async fn resolve(
        &self,
        who: u128,
        objection_id: Uuid,
        version: u64,
        claim_version: u64,
        status: &str,
        evidence: Vec<MaterialCitationWire>,
    ) {
        let action = WorkbenchActionWire::ResolveObjection {
            objection_id,
            version,
            claim_version,
            status: status.into(),
            known_reason: None,
            state: "Verified fact".into(),
            evidence,
            condition: None,
            result: "SECRET-RESOLUTION-RESULT".into(),
        };
        self.wb(who, action).await;
    }

    async fn propose_invariant(&self) -> Uuid {
        let action = WorkbenchActionWire::ProposeInvariant {
            statement: "SECRET-INVARIANT".into(),
            source: "SECRET-INVARIANT-SOURCE".into(),
            applicability: "Pilot".into(),
        };
        self.wb(OWNER, action).await
    }

    async fn revise_invariant(&self, invariant_id: Uuid, version: u64) {
        let action = WorkbenchActionWire::ReviseInvariant {
            invariant_id,
            version,
            statement: format!("SECRET-INVARIANT v{}", version + 1),
            source: "SECRET-INVARIANT-SOURCE".into(),
            applicability: "Pilot".into(),
            reason: "SECRET-INVARIANT-REASON".into(),
        };
        self.wb(OWNER, action).await;
    }

    // ── Understanding and agreement ─────────────────────────────────────────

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

    async fn key_question(&self, who: u128) -> Uuid {
        let action = UnderstandingActionWire::PoseKeyQuestion {
            question: "SECRET-KEY-QUESTION".into(),
        };
        self.understand(who, action).await
    }

    /// An understanding check at the current topic version.
    async fn align(&self, who: u128, question: Uuid) {
        let action = UnderstandingActionWire::RecordAlignment {
            topic_version: self.topic_version().await,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id: question,
                answer: "SECRET-ALIGNMENT-ANSWER".into(),
                meaning_unclear: false,
            }],
            reason: "SECRET-ALIGNMENT-REASON".into(),
            personal: None,
        };
        self.understand(who, action).await;
    }

    async fn stance(&self, who: u128) {
        let action = UnderstandingActionWire::RecordStance {
            topic_version: self.topic_version().await,
            position: "Support".into(),
            reason: "SECRET-STANCE-REASON".into(),
            audience: "TopicMembers".into(),
        };
        self.understand(who, action).await;
    }

    async fn agree(&self, who: u128, action: AgreementActionWire) {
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
        .expect("agreement record");
    }

    async fn propose_decision(&self, conditions: &str) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.topic_version().await,
            wording: "SECRET-WORDING".into(),
            conditions: conditions.into(),
            uncertainty: String::new(),
            premises: Vec::new(),
        };
        self.agree(OWNER, action).await;
    }

    /// Revises the current wording `wording_version` into the next one.
    async fn revise_decision(&self, wording_version: u64, conditions: &str) {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.topic_version().await,
            wording_version,
            wording: format!("SECRET-WORDING v{}", wording_version + 1),
            conditions: conditions.into(),
            uncertainty: String::new(),
            reason: "SECRET-DECISION-REASON".into(),
            premises: Vec::new(),
        };
        self.agree(OWNER, action).await;
    }

    /// A statement at the current topic version.
    async fn state(&self, who: u128, wording_version: u64, position: &str) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.topic_version().await,
            wording_version,
            position: position.into(),
            reason: "SECRET-STATEMENT-REASON".into(),
            audience: "RelatedMembers".into(),
        };
        self.agree(who, action).await;
    }

    // ── Attention ───────────────────────────────────────────────────────────

    fn reads_with<T: WorkbenchReadPort + AccessReadPort + 'static>(
        &self,
        port: Arc<T>,
    ) -> AttentionReadPorts<'_> {
        AttentionReadPorts {
            topic_list: self.topics.clone(),
            access: port.clone(),
            workbench: port,
            sessions: Some(self.store.clone() as Arc<dyn AiSessionReadPort>),
            content: self.store.clone(),
            ledger: self.store.as_ref(),
            clock: self.clock.clone(),
        }
    }

    fn reads(&self) -> AttentionReadPorts<'_> {
        self.reads_with(self.store.clone())
    }

    fn commands(&self) -> AttentionCommandPorts<'_> {
        AttentionCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn read_with<T: WorkbenchReadPort + AccessReadPort + 'static>(
        &self,
        port: Arc<T>,
        who: u128,
        scope: Option<Uuid>,
    ) -> Result<(AttentionListWire, LedgerPosition), AttentionError> {
        AttentionService {
            ports: self.reads_with(port),
        }
        .read_reflected(&human(who), scope)
        .await
    }

    async fn read(
        &self,
        who: u128,
        scope: Option<Uuid>,
    ) -> Result<(AttentionListWire, LedgerPosition), AttentionError> {
        self.read_with(self.store.clone(), who, scope).await
    }

    async fn list(&self, who: u128) -> AttentionListWire {
        self.read(who, None).await.expect("attention list").0
    }

    async fn set(
        &self,
        who: u128,
        expert_requests: Delivery,
        changes_affecting_me: Delivery,
        command: Uuid,
    ) -> Result<NotificationSettingsWire, AttentionError> {
        set_notification_settings(
            self.commands(),
            &human(who),
            expert_requests,
            changes_affecting_me,
            command,
        )
        .await
    }

    async fn mark(
        &self,
        who: u128,
        scope: Option<Uuid>,
        keys: Vec<String>,
        command: Uuid,
    ) -> Result<(), AttentionError> {
        mark_attention_read(
            self.commands(),
            self.reads(),
            &human(who),
            scope,
            keys,
            command,
        )
        .await
    }

    /// The member's own personal stream.
    async fn personal(&self, who: u128) -> Vec<RecordedDomainEvent> {
        self.store
            .load_events(notification_preferences_stream_id(id(who)))
            .await
            .unwrap()
    }

    fn interleaving(
        &self,
        topic: Uuid,
        at: Option<Vec<usize>>,
        action: Interleave,
    ) -> Arc<Interleaving> {
        // Fresh ids per reader, so no change replays an earlier command.
        let seed = 5_000_000 + 10_000 * self.commands.fetch_add(1, Ordering::SeqCst);
        Arc::new(Interleaving {
            store: self.store.clone(),
            ids: FakeId::new(seed, seed),
            clock: self.clock.clone(),
            topic,
            calls: AtomicUsize::new(0),
            at,
            action,
        })
    }

    /// Exactly one item matching `expect`, unread and announced, for each of
    /// `viewers` (all on default settings); their item keys.
    async fn shows(&self, viewers: &[u128], expect: &Expect) -> Vec<String> {
        let mut found_keys = Vec::new();
        for &viewer in viewers {
            let list = self.list(viewer).await;
            let found = find(&list, &expect.reason, expect.anchor());
            assert_eq!(
                found.len(),
                1,
                "viewer {viewer} sees `{}` once: {:#?}",
                expect.reason,
                list.items
            );
            let item = found[0];
            let links: Vec<(&str, &str, Screen)> = item
                .links
                .iter()
                .map(|link| (link.label.as_str(), link.anchor.as_str(), link.screen))
                .collect();
            let expected_links: Vec<(&str, &str, Screen)> = expect
                .links
                .iter()
                .map(|(label, anchor)| (*label, anchor.as_str(), Screen::Topic))
                .chain(
                    expect
                        .impact_anchor
                        .as_deref()
                        .map(|anchor| (IMPACT_LINK, anchor, Screen::Impact)),
                )
                .collect();
            assert_eq!(
                (
                    item.category,
                    item.importance,
                    item.topic_id,
                    item.topic_title.as_str(),
                    item.impact.as_str(),
                    item.action.as_str(),
                    links,
                    item.premise.as_ref(),
                    item.conditions.as_deref(),
                    item.since_micros,
                    item.read,
                    item.announce,
                ),
                (
                    expect.category,
                    importance_of(expect.category),
                    self.topic,
                    TITLE,
                    expect.impact.as_str(),
                    expect.action.as_str(),
                    expected_links,
                    expect.premise.as_ref(),
                    expect.conditions.as_deref(),
                    expect.since_micros,
                    false,
                    true,
                ),
                "viewer {viewer}: {}",
                expect.reason
            );
            assert!(is_key(&item.item_key), "{}", item.item_key);
            found_keys.push(item.item_key.clone());
        }
        found_keys
    }

    async fn hides(&self, viewers: &[u128], expect: &Expect) {
        for &viewer in viewers {
            let list = self.list(viewer).await;
            assert!(
                find(&list, &expect.reason, expect.anchor()).is_empty(),
                "viewer {viewer} does not see `{}`: {:#?}",
                expect.reason,
                list.items
            );
        }
    }

    /// No item of `kind` for any of `viewers`.
    async fn none_of(&self, viewers: &[u128], item_kind: &str) {
        for &viewer in viewers {
            let list = self.list(viewer).await;
            assert!(
                !kinds(&list).contains(item_kind),
                "viewer {viewer} has no {item_kind}: {:#?}",
                list.items
            );
        }
    }
}

// ── Category 1: expert requests ──────────────────────────────────────────────

#[tokio::test]
async fn expert_request_items_reach_only_their_party_and_leave_when_the_step_is_done() {
    let w = World::new(8).await;
    w.at(BASE_MS + 1_000);
    let answered = w.request("SECRET-QUESTION-ANSWERED").await;
    assert_eq!(answered.status, ExpertRequestStatus::Pending);
    let incoming = e1(answered.request_id, answered.dispatched_at_micros.unwrap());
    w.shows(&[R], &incoming).await;
    w.hides(&[OWNER, B], &incoming).await;

    // Answered: the recipient's step is done, the requester has an answer.
    w.at(BASE_MS + 2_000);
    w.answer(answered.request_id, "SECRET-ANSWER").await;
    w.hides(&[R], &incoming).await;
    let answer = e2_answered(answered.request_id, micros(BASE_MS + 2_000));
    w.shows(&[OWNER], &answer).await;
    w.hides(&[R, B], &answer).await;
    // A withdrawn answer is no longer there to read.
    w.withdraw_answer(answered.request_id).await;
    w.hides(&[OWNER], &answer).await;

    // Declined.
    let declined = w.request("SECRET-QUESTION-DECLINED").await;
    let incoming_declined = e1(declined.request_id, declined.dispatched_at_micros.unwrap());
    w.shows(&[R], &incoming_declined).await;
    w.at(BASE_MS + 3_000);
    w.decline(declined.request_id, "SECRET-DECLINE-NOTE").await;
    w.hides(&[R], &incoming_declined).await;
    let decline = e2_declined(declined.request_id, micros(BASE_MS + 3_000));
    w.shows(&[OWNER], &decline).await;
    w.hides(&[R, B], &decline).await;

    // Withdrawn by the requester.
    let withdrawn = w.request("SECRET-QUESTION-WITHDRAWN").await;
    let incoming_withdrawn = e1(
        withdrawn.request_id,
        withdrawn.dispatched_at_micros.unwrap(),
    );
    w.shows(&[R], &incoming_withdrawn).await;
    w.withdraw_request(withdrawn.request_id).await;
    w.hides(&MEMBERS, &incoming_withdrawn).await;

    // The recipient loses eligibility: removed, then back without relation.
    let pending = w.request("SECRET-QUESTION-PENDING").await;
    let incoming_pending = e1(pending.request_id, pending.dispatched_at_micros.unwrap());
    w.shows(&[R], &incoming_pending).await;
    w.member(w.topic, R, MembershipAction::Remove).await;
    // The responder is gone: the decline is no longer available to read.
    w.hides(&[OWNER], &decline).await;
    assert!(w.list(R).await.items.is_empty(), "nothing of a lost topic");
    w.member(w.topic, R, MembershipAction::Admit).await;
    w.hides(&[R], &incoming_pending).await;
    w.none_of(&[OWNER, B], "E3").await;
}

#[tokio::test]
async fn an_unsent_request_is_the_owners_item_until_it_is_sent() {
    let w = World::new(2).await;
    let first = w.request("SECRET-QUESTION-FIRST").await;
    assert_eq!(first.status, ExpertRequestStatus::Pending);
    // The limit is used up, so the next request is saved, not sent.
    w.at(BASE_MS + 5_000);
    let blocked = w.request("SECRET-QUESTION-BLOCKED").await;
    assert_eq!(blocked.status, ExpertRequestStatus::Unresolved);
    assert!(blocked.blocked_by.is_some());
    assert_eq!(blocked.recorded_at_micros, micros(BASE_MS + 5_000));
    let unsent = e3(blocked.request_id, micros(BASE_MS + 5_000));
    // Not ready to send while blocked.
    w.hides(&MEMBERS, &unsent).await;

    raise_question_limit(
        &ideapot_application::AiSessionCommandPorts {
            commit: w.store.as_ref(),
            reader: w.store.as_ref(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OWNER),
        ideapot_application::RaiseQuestionLimitRequest {
            session_id: w.session,
            new_limit: 6,
            command_id: w.command(),
        },
    )
    .await
    .unwrap();
    resume_ai_session(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &human(OWNER),
        w.session,
        w.command(),
    )
    .await
    .unwrap();
    w.shows(&[OWNER], &unsent).await;
    w.hides(&[R, B], &unsent).await;

    let sent = w.dispatch(blocked.request_id).await;
    w.hides(&MEMBERS, &unsent).await;
    w.shows(
        &[R],
        &e1(blocked.request_id, sent.dispatched_at_micros.unwrap()),
    )
    .await;
}

// ── Category 2: changes that affect the viewer ───────────────────────────────

#[tokio::test]
async fn an_outdated_understanding_check_is_the_checkers_item_and_a_new_cause_is_a_new_key() {
    let w = World::new(4).await;
    let invariant = w.propose_invariant().await;
    let question = w.key_question(OWNER).await;
    let checked_at = w.topic_version().await;
    w.align(R, question).await;
    w.none_of(&MEMBERS, "C1").await;

    w.at(BASE_MS + 10_000);
    w.revise_invariant(invariant, 1).await;
    let revised_at = w.topic_version().await;
    let first = c1(checked_at, 1, revised_at, micros(BASE_MS + 10_000))
        .with_impact(impact_anchor(revised_at));
    let first_key = w.shows(&[R], &first).await.remove(0);
    w.none_of(&[OWNER, B], "C1").await;

    // Read, then a new cause: a new key, unread again; the old one is gone.
    w.mark(R, None, vec![first_key.clone()], w.command())
        .await
        .unwrap();
    w.at(BASE_MS + 20_000);
    w.revise_invariant(invariant, 2).await;
    // The S-09 link follows the last cause.
    let revised_again_at = w.topic_version().await;
    let second = c1(checked_at, 2, revised_again_at, micros(BASE_MS + 20_000))
        .with_impact(impact_anchor(revised_again_at));
    let second_key = w.shows(&[R], &second).await.remove(0);
    assert_ne!(second_key, first_key);
    assert!(!keys(&w.list(R).await).contains(&first_key));

    // Checking again at the current version ends it.
    w.align(R, question).await;
    w.none_of(&MEMBERS, "C1").await;
}

#[tokio::test]
async fn a_claim_whose_cited_evidence_changed_is_its_contributors_item_until_reviewed() {
    let w = World::new(4).await;
    let memo = w
        .material(OWNER, "Topic members", "SECRET-MATERIAL-TITLE")
        .await;
    let claim = w
        .claim(
            R,
            "Conditional assumption",
            "SECRET-CLAIM-BODY",
            Some(CONDITION),
            vec![cite(memo, 1)],
        )
        .await;
    w.none_of(&MEMBERS, "C2").await;

    w.at(BASE_MS + 10_000);
    w.revise_material(OWNER, memo, 1).await;
    let changed = c2(CHANGED, claim, micros(BASE_MS + 10_000))
        .with_premise(conditional(CONDITION))
        .with_impact(impact_anchor(w.topic_version().await));
    w.shows(&[R], &changed).await;
    w.none_of(&[OWNER, B], "C2").await;

    w.review(
        R,
        claim,
        1,
        "Conditional assumption",
        Some(CONDITION),
        vec![cite(memo, 2)],
    )
    .await;
    w.none_of(&MEMBERS, "C2").await;

    w.at(BASE_MS + 20_000);
    w.withdraw_material(OWNER, memo).await;
    let unavailable = c2(UNAVAILABLE, claim, micros(BASE_MS + 20_000))
        .with_premise(conditional(CONDITION))
        .with_impact(impact_anchor(w.topic_version().await));
    w.shows(&[R], &unavailable).await;
    w.none_of(&[OWNER, B], "C2").await;

    let private = w.material(R, "Only me", "SECRET-PRIVATE-TITLE").await;
    let own = w
        .claim(
            R,
            "Uncertainty",
            "SECRET-PRIVATE-CLAIM",
            None,
            vec![cite(private, 1)],
        )
        .await;
    // An Only-me revision is no S-09 change: no impact link.
    let before_private = w.topic_version().await;
    w.at(BASE_MS + 30_000);
    w.revise_material(R, private, 1).await;
    assert_eq!(w.topic_version().await, before_private);
    w.shows(&[R], &c2(PRIVATE_REVISED, own, micros(BASE_MS + 30_000)))
        .await;
    w.none_of(&[OWNER, B], "C2").await;
}

#[tokio::test]
async fn only_me_withdrawals_and_lost_locations_have_no_impact_link_even_when_shared() {
    let w = World::new(4).await;
    // Positive control: a Topic members withdrawal has an S-09 row.
    let topic_memo = w
        .material(OWNER, "Topic members", "SECRET-MATERIAL-TITLE")
        .await;
    let control = w
        .claim(
            R,
            "Uncertainty",
            "SECRET-CONTROL-CLAIM",
            None,
            vec![cite(topic_memo, 1)],
        )
        .await;
    // R's Only-me materials: two kept private, two shared with the owner.
    let withdrawn = w.material(R, "Only me", "SECRET-PRIVATE-WITHDRAWN").await;
    let lost = w.material(R, "Only me", "SECRET-PRIVATE-LOST").await;
    let shared_withdrawn = w.material(R, "Only me", "SECRET-SHARED-WITHDRAWN").await;
    let shared_lost = w.material(R, "Only me", "SECRET-SHARED-LOST").await;
    let private_revised = w.material(R, "Only me", "SECRET-PRIVATE-REVISED").await;
    w.share_materials(R, &[shared_withdrawn, shared_lost], OWNER)
        .await;
    let mut claims = Vec::new();
    for (n, material) in [
        withdrawn,
        lost,
        shared_withdrawn,
        shared_lost,
        private_revised,
    ]
    .into_iter()
    .enumerate()
    {
        let body = format!("SECRET-PRIVATE-CLAIM-{n}");
        claims.push(
            w.claim(R, "Uncertainty", &body, None, vec![cite(material, 1)])
                .await,
        );
    }
    w.none_of(&MEMBERS, "C2").await;

    w.at(BASE_MS + 10_000);
    w.withdraw_material(OWNER, topic_memo).await;
    let withdrawn_at = w.topic_version().await;
    w.shows(
        &[R],
        &c2(UNAVAILABLE, control, micros(BASE_MS + 10_000))
            .with_impact(impact_anchor(withdrawn_at)),
    )
    .await;

    // None of these advances the topic, so none has an S-09 row or link.
    w.at(BASE_MS + 20_000);
    w.withdraw_material(R, withdrawn).await;
    w.at(BASE_MS + 30_000);
    w.lose_access(R, lost).await;
    w.at(BASE_MS + 40_000);
    w.withdraw_material(R, shared_withdrawn).await;
    w.at(BASE_MS + 50_000);
    w.lose_access(R, shared_lost).await;
    w.at(BASE_MS + 60_000);
    w.revise_material(R, private_revised, 1).await;
    assert_eq!(w.topic_version().await, withdrawn_at);

    for (claim, reason, at) in [
        (claims[0], UNAVAILABLE, BASE_MS + 20_000),
        (claims[1], UNAVAILABLE, BASE_MS + 30_000),
        (claims[2], UNAVAILABLE, BASE_MS + 40_000),
        (claims[3], UNAVAILABLE, BASE_MS + 50_000),
        (claims[4], PRIVATE_REVISED, BASE_MS + 60_000),
    ] {
        // `shows` compares the full link list: only "Open your claim".
        w.shows(&[R], &c2(reason, claim, micros(at))).await;
    }
    // The control item keeps its S-09 link after the Only-me changes.
    w.shows(
        &[R],
        &c2(UNAVAILABLE, control, micros(BASE_MS + 10_000))
            .with_impact(impact_anchor(withdrawn_at)),
    )
    .await;
    w.none_of(&[OWNER, B], "C2").await;
    // No S-09 link anywhere in R's list names a row these changes would key.
    let list = w.list(R).await;
    let impact: Vec<&str> = list
        .items
        .iter()
        .flat_map(|item| &item.links)
        .filter(|link| link.screen == Screen::Impact)
        .map(|link| link.anchor.as_str())
        .collect();
    assert!(
        impact
            .iter()
            .all(|anchor| *anchor == "impact-review" || *anchor == impact_anchor(withdrawn_at)),
        "{impact:?}"
    );
}

#[tokio::test]
async fn objections_reach_the_contributor_while_reviewing_and_everyone_while_unresolved() {
    let w = World::new(4).await;
    let claim = w
        .claim(
            R,
            "Conditional assumption",
            "SECRET-CLAIM-BODY",
            Some(CONDITION),
            Vec::new(),
        )
        .await;
    // The contributor's own objection is no task for them.
    w.raise(R, claim, 1).await;
    w.none_of(&MEMBERS, "C3").await;

    w.at(BASE_MS + 10_000);
    let objection = w.raise(B, claim, 1).await;
    let reviewing =
        c3("bystander", claim, micros(BASE_MS + 10_000)).with_premise(conditional(CONDITION));
    w.shows(&[R], &reviewing).await;
    w.none_of(&[OWNER, B], "C3").await;

    w.at(BASE_MS + 20_000);
    w.resolve(R, objection, 1, 1, "Unresolved", Vec::new())
        .await;
    w.none_of(&MEMBERS, "C3").await;
    let unresolved =
        d1("bystander", claim, micros(BASE_MS + 20_000)).with_premise(conditional(CONDITION));
    w.shows(&MEMBERS, &unresolved).await;

    w.resolve(OWNER, objection, 2, 1, "Rejected", Vec::new())
        .await;
    w.none_of(&MEMBERS, "D1").await;

    // Resolved again as accepted.
    let memo = w
        .material(OWNER, "Topic members", "SECRET-MATERIAL-TITLE")
        .await;
    let second = w.raise(OWNER, claim, 1).await;
    w.at(BASE_MS + 30_000);
    w.resolve(B, second, 1, 1, "Unresolved", Vec::new()).await;
    let again = d1("owner", claim, micros(BASE_MS + 30_000)).with_premise(conditional(CONDITION));
    w.shows(&MEMBERS, &again).await;
    w.resolve(R, second, 2, 1, "Accepted", vec![cite(memo, 1)])
        .await;
    w.none_of(&MEMBERS, "D1").await;
}

#[tokio::test]
async fn a_decision_statement_that_no_longer_counts_is_the_stating_members_item() {
    let w = World::new(4).await;
    w.propose_decision("").await;
    let stated_at = w.topic_version().await;
    w.state(R, 1, "Hold").await;
    w.none_of(&MEMBERS, "C4").await;

    w.at(BASE_MS + 10_000);
    let invariant = w.propose_invariant().await;
    let current = w.topic_version().await;
    assert!(current > stated_at);
    // A change without a recorded cause has no S-09 row: the link opens the
    // impact review's heading.
    w.shows(
        &[R],
        &c4(stated_at, current, micros(BASE_MS + 10_000)).with_impact("impact-review"),
    )
    .await;
    w.none_of(&[OWNER, B], "C4").await;

    w.state(R, 1, "Hold").await;
    w.none_of(&MEMBERS, "C4").await;

    // A recorded cause after the statement: the link opens that change's row.
    w.at(BASE_MS + 20_000);
    w.revise_invariant(invariant, 1).await;
    let revised = w.topic_version().await;
    assert_eq!(revised, current + 1);
    w.shows(
        &[R],
        &c4(current, revised, micros(BASE_MS + 20_000)).with_impact(impact_anchor(revised)),
    )
    .await;
    w.none_of(&[OWNER, B], "C4").await;

    w.state(R, 1, "Hold").await;
    w.none_of(&MEMBERS, "C4").await;
}

// ── Category 3: dissent and conditional premises ─────────────────────────────

#[tokio::test]
async fn a_dispute_is_shown_to_every_member_but_its_recorder_while_it_is_recorded() {
    let w = World::new(4).await;
    let disputing = w
        .claim(
            OWNER,
            "Uncertainty",
            "SECRET-DISPUTING-BODY",
            None,
            Vec::new(),
        )
        .await;
    let disputed = w
        .claim(R, "Uncertainty", "SECRET-DISPUTED-BODY", None, Vec::new())
        .await;
    w.relate_claims(OWNER, disputed, disputing, "Depends on")
        .await;
    w.none_of(&MEMBERS, "D2").await;

    w.at(BASE_MS + 10_000);
    w.relate_claims(OWNER, disputing, disputed, "Disputes")
        .await;
    let dispute = d2("owner", disputing, disputed, micros(BASE_MS + 10_000));
    let first = w.shows(&[R, B], &dispute).await;
    assert!(
        first.iter().all(|key| *key == first[0]),
        "one fact, one key"
    );
    // The member who recorded the relation is not told of it.
    w.none_of(&[OWNER], "D2").await;

    // Nothing ends a dispute: it stays through later changes.
    w.propose_invariant().await;
    assert_eq!(w.shows(&[R, B], &dispute).await, first);
    w.none_of(&[OWNER], "D2").await;
}

#[tokio::test]
async fn a_relation_recorded_by_another_member_still_reaches_the_claims_author() {
    let w = World::new(4).await;
    let disputing = w
        .claim(
            OWNER,
            "Uncertainty",
            "SECRET-DISPUTING-BODY",
            None,
            Vec::new(),
        )
        .await;
    let disputed = w
        .claim(
            OWNER,
            "Uncertainty",
            "SECRET-DISPUTED-BODY",
            None,
            Vec::new(),
        )
        .await;

    w.at(BASE_MS + 10_000);
    w.relate_claims(R, disputing, disputed, "Disputes").await;
    let dispute = d2("owner", disputing, disputed, micros(BASE_MS + 10_000));
    w.shows(&[OWNER, B], &dispute).await;
    w.none_of(&[R], "D2").await;
}

#[tokio::test]
async fn a_dissent_on_the_current_wording_is_shown_to_every_other_member() {
    let w = World::new(4).await;
    w.propose_decision("").await;
    w.at(BASE_MS + 10_000);
    w.state(R, 1, "Dissent").await;
    let dissent = d3("zed", 1, micros(BASE_MS + 10_000));
    let first = w.shows(&[OWNER, B], &dissent).await;
    w.none_of(&[R], "D3").await;

    // Stating another position ends it.
    w.state(R, 1, "Hold").await;
    w.none_of(&MEMBERS, "D3").await;

    // Dissent again: a new statement, a new key.
    w.at(BASE_MS + 20_000);
    w.state(R, 1, "Dissent").await;
    let again = w
        .shows(&[OWNER, B], &d3("zed", 1, micros(BASE_MS + 20_000)))
        .await;
    assert_ne!(again[0], first[0]);

    // Revising the wording ends it too.
    w.revise_decision(1, "").await;
    w.none_of(&MEMBERS, "D3").await;
}

/// 12.25 S2: the viewer's own records that no longer count (an outdated
/// understanding check, a statement on an earlier version) lead the list,
/// ahead of an older important dissent and of every other topic's items;
/// below them the order is importance, then the newest. One topic's list is
/// the same items in the same order as that topic's part of the whole list.
/// The order is display only: importance and every item stay as they were.
#[tokio::test]
async fn attention_puts_your_own_rechecks_first() {
    let w = World::new(4).await;
    let private = w.material(R, "Only me", "SECRET-PRIVATE-TITLE").await;
    w.claim(
        R,
        "Uncertainty",
        "SECRET-PRIVATE-CLAIM",
        None,
        vec![cite(private, 1)],
    )
    .await;
    let invariant = w.propose_invariant().await;
    let question = w.key_question(OWNER).await;
    w.propose_decision("").await;
    w.align(R, question).await;
    w.state(R, 1, "Hold").await;
    // Another member's dissent: important, and older than the change.
    w.at(BASE_MS + 10_000);
    w.state(OWNER, 1, "Dissent").await;
    // The change: R's check and statement no longer count.
    w.at(BASE_MS + 20_000);
    w.revise_invariant(invariant, 1).await;
    // A normal item newer than the dissent (an Only-me revision changes no
    // topic version).
    w.at(BASE_MS + 30_000);
    w.revise_material(R, private, 1).await;
    // The newest important item, in another topic of R.
    w.at(BASE_MS + 40_000);
    let second = w.open_topic("Second topic").await;
    w.member(second, R, MembershipAction::Admit).await;
    w.dispute_in(second).await;

    let order = |list: &AttentionListWire| -> Vec<(&'static str, bool)> {
        list.items
            .iter()
            .map(|item| (kind(item), item.topic_id == second))
            .collect()
    };
    let importance_kept = |list: &AttentionListWire| {
        list.items
            .iter()
            .all(|item| item.importance == importance_of(item.category))
    };
    let home = w.list(R).await;
    let shown = order(&home);
    assert_eq!(shown.len(), 5, "{:#?}", home.items);
    let mut first_two: Vec<&str> = shown[..2].iter().map(|(kind, _)| *kind).collect();
    first_two.sort_unstable();
    assert_eq!(first_two, ["C1", "C4"], "{:#?}", home.items);
    assert!(shown[..2].iter().all(|(_, other)| !other));
    assert_eq!(
        shown[2..],
        [("D2", true), ("D3", false), ("C2", false)],
        "{:#?}",
        home.items
    );
    assert!(importance_kept(&home), "{:#?}", home.items);
    // The topic's own list (its overview, and the impact area's subset) is
    // the home's items of that topic, in the same order.
    let topic = w.read(R, Some(w.topic)).await.unwrap().0;
    let keys_of = |list: &AttentionListWire, only: Option<Uuid>| -> Vec<String> {
        list.items
            .iter()
            .filter(|item| only.is_none_or(|topic| item.topic_id == topic))
            .map(|item| item.item_key.clone())
            .collect()
    };
    assert_eq!(keys_of(&topic, None), keys_of(&home, Some(w.topic)));
    assert_eq!(keys_of(&topic, None).len(), 4);

    // Another viewer in the same world: R's re-checks are R's own. B, who
    // neither checked nor stated, has nothing to redo, and B's list keeps
    // importance, then the newest, then the key.
    let other = w.list(B).await;
    assert!(
        other.items.iter().any(|item| kind(item) == "D3"),
        "{:#?}",
        other.items
    );
    assert!(
        other
            .items
            .iter()
            .all(|item| !matches!(kind(item), "C1" | "C4")),
        "{:#?}",
        other.items
    );
    assert!(
        other.items.is_sorted_by_key(|item| (
            item.importance != Importance::High,
            std::cmp::Reverse(item.since_micros),
            item.item_key.clone(),
        )),
        "{:#?}",
        other.items
    );
    assert!(importance_kept(&other), "{:#?}", other.items);

    // Counter-case: once R checks and states again, nothing is to redo and
    // the order is importance, then the newest: the older important dissent
    // stays above the newer normal item.
    w.align(R, question).await;
    w.state(R, 1, "Hold").await;
    let home = w.list(R).await;
    assert_eq!(
        order(&home),
        [("D2", true), ("D3", false), ("C2", false)],
        "{:#?}",
        home.items
    );
    assert!(importance_kept(&home), "{:#?}", home.items);
}

#[tokio::test]
async fn a_changed_conditional_premise_is_shown_to_every_member_until_the_conclusion_is_reviewed() {
    let w = World::new(4).await;
    let premise = w
        .claim(
            OWNER,
            "Conditional assumption",
            "SECRET-PREMISE-BODY",
            Some("COND-ONE"),
            Vec::new(),
        )
        .await;
    let conclusion = w
        .claim(R, "Uncertainty", "SECRET-CONCLUSION-BODY", None, Vec::new())
        .await;
    w.relate_claims(R, conclusion, premise, "Depends on").await;
    w.none_of(&MEMBERS, "D4").await;

    // Only the condition changes.
    w.at(BASE_MS + 10_000);
    w.review(
        B,
        premise,
        1,
        "Conditional assumption",
        Some("COND-TWO"),
        Vec::new(),
    )
    .await;
    w.shows(
        &MEMBERS,
        &d4(
            conclusion,
            premise,
            micros(BASE_MS + 10_000),
            conditional("COND-TWO"),
        ),
    )
    .await;

    // Reviewing the conclusion ends it.
    w.review(OWNER, conclusion, 1, "Uncertainty", None, Vec::new())
        .await;
    w.none_of(&MEMBERS, "D4").await;

    // The state changes: the item keeps the state it changed from and, like
    // the S-02 claim record, the last condition stated for the premise.
    w.at(BASE_MS + 20_000);
    w.review(B, premise, 2, "Uncertainty", None, Vec::new())
        .await;
    w.shows(
        &MEMBERS,
        &d4(
            conclusion,
            premise,
            micros(BASE_MS + 20_000),
            AttentionPremiseWire {
                state: "Uncertainty".into(),
                previous_state: Some("Conditional assumption".into()),
                condition: Some("COND-TWO".into()),
            },
        ),
    )
    .await;
}

#[tokio::test]
async fn a_premise_review_that_keeps_its_state_and_condition_is_no_premise_change() {
    let w = World::new(4).await;
    let premise = w
        .claim(
            OWNER,
            "Conditional assumption",
            "SECRET-PREMISE-BODY",
            Some("COND-ONE"),
            Vec::new(),
        )
        .await;
    let conclusion = w
        .claim(R, "Uncertainty", "SECRET-CONCLUSION-BODY", None, Vec::new())
        .await;
    w.relate_claims(R, conclusion, premise, "Depends on").await;
    // The same text again, and no condition at all: the domain keeps the
    // stated condition when a review omits it.
    w.review(
        B,
        premise,
        1,
        "Conditional assumption",
        Some("COND-ONE"),
        Vec::new(),
    )
    .await;
    w.none_of(&MEMBERS, "D4").await;
    w.review(B, premise, 2, "Conditional assumption", None, Vec::new())
        .await;
    let view = TopicWorkbenchService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        w.clock.clone(),
    )
    .read(id(B), w.topic)
    .await
    .unwrap();
    let shown = view
        .claims
        .iter()
        .find(|claim| claim.claim_id == premise)
        .unwrap();
    assert_eq!(
        (shown.state.as_str(), shown.condition.as_deref()),
        ("Conditional assumption", Some("COND-ONE")),
        "S-02 shows the premise unchanged"
    );
    w.none_of(&MEMBERS, "D4").await;
}

#[tokio::test]
async fn changed_decision_conditions_stay_until_a_related_member_states_again() {
    let w = World::new(4).await;
    w.propose_decision("COND-A").await;
    // A statement on the earlier wording does not count for the new one.
    w.state(R, 1, "Hold").await;
    w.none_of(&MEMBERS, "D5").await;

    w.at(BASE_MS + 10_000);
    w.revise_decision(1, "COND-B").await;
    let related = d5(2, true, "COND-B", micros(BASE_MS + 10_000));
    let unrelated = d5(2, false, "COND-B", micros(BASE_MS + 10_000));
    w.shows(&[OWNER, R], &related).await;
    w.shows(&[B], &unrelated).await;

    // A related member's own statement on the current wording ends theirs;
    // the unrelated member keeps it while the wording is current.
    w.state(R, 2, "Hold").await;
    w.none_of(&[R], "D5").await;
    w.shows(&[OWNER], &related).await;
    w.shows(&[B], &unrelated).await;

    // A revision that keeps the conditions is no conditions change.
    w.revise_decision(2, "COND-B").await;
    w.none_of(&MEMBERS, "D5").await;
}

// ── Personal settings, read marks and summaries ──────────────────────────────

#[tokio::test]
async fn each_member_sees_only_their_own_items_and_settings_never_change_the_list() {
    let w = World::new(4).await;
    assert_eq!(
        w.set(R, Delivery::DailySummary, Delivery::Immediate, w.command())
            .await,
        Ok(settings(Delivery::DailySummary, Delivery::Immediate))
    );
    let request = w.request("SECRET-QUESTION").await;
    let incoming = e1(request.request_id, request.dispatched_at_micros.unwrap());
    let r_list = w.list(R).await;
    assert_eq!(
        r_list.settings,
        settings(Delivery::DailySummary, Delivery::Immediate)
    );
    let item = find(&r_list, &incoming.reason, incoming.anchor())[0];
    assert_eq!(
        (item.category, item.importance, item.read, item.announce),
        (Category::ExpertRequests, Importance::Normal, false, false),
        "batched: listed, not announced"
    );
    for viewer in [OWNER, B] {
        let list = w.list(viewer).await;
        assert!(keys(&list).is_disjoint(&keys(&r_list)), "viewer {viewer}");
        assert_eq!(
            list.settings,
            settings(Delivery::Immediate, Delivery::Immediate)
        );
    }

    // An unresolved objection on a conditional claim reaches both, important
    // and announced regardless of settings.
    let claim = w
        .claim(
            OWNER,
            "Conditional assumption",
            "SECRET-CLAIM-BODY",
            Some(CONDITION),
            Vec::new(),
        )
        .await;
    let objection = w.raise(B, claim, 1).await;
    w.resolve(OWNER, objection, 1, 1, "Unresolved", Vec::new())
        .await;
    let unresolved = d1("bystander", claim, 0);
    let mut d1_keys = BTreeSet::new();
    for viewer in [R, B] {
        let list = w.list(viewer).await;
        let found = find(&list, &unresolved.reason, unresolved.anchor());
        assert_eq!(found.len(), 1, "viewer {viewer}");
        let item = found[0];
        assert_eq!(
            (
                item.category,
                item.importance,
                item.read,
                item.announce,
                item.premise.clone()
            ),
            (
                Category::DissentAndPremises,
                Importance::High,
                false,
                true,
                Some(conditional(CONDITION))
            ),
            "viewer {viewer}"
        );
        d1_keys.insert(item.item_key.clone());
    }
    assert_eq!(d1_keys.len(), 1, "the same item for both");

    // Changing settings changes no item, only the announcement.
    let before: Vec<_> = {
        let mut lists = Vec::new();
        for viewer in MEMBERS {
            lists.push(keys(&w.list(viewer).await));
        }
        lists
    };
    w.set(R, Delivery::Immediate, Delivery::DailySummary, w.command())
        .await
        .unwrap();
    w.set(
        B,
        Delivery::DailySummary,
        Delivery::DailySummary,
        w.command(),
    )
    .await
    .unwrap();
    for (viewer, keys_before) in MEMBERS.into_iter().zip(before) {
        assert_eq!(keys(&w.list(viewer).await), keys_before, "viewer {viewer}");
    }
    let r_list = w.list(R).await;
    assert!(find(&r_list, &incoming.reason, incoming.anchor())[0].announce);
    let b_list = w.list(B).await;
    assert!(find(&b_list, &unresolved.reason, unresolved.anchor())[0].announce);
}

#[tokio::test]
async fn a_daily_summary_counts_yesterdays_batched_items_on_the_next_utc_day_only() {
    let w = World::new(8).await;
    w.set(
        R,
        Delivery::DailySummary,
        Delivery::DailySummary,
        w.command(),
    )
    .await
    .unwrap();
    // A leap day.
    w.at(LEAP_DAY_MS + 10 * HOUR_MS);
    let request = w.request("SECRET-QUESTION-LEAP").await;
    let incoming = e1(request.request_id, request.dispatched_at_micros.unwrap());

    w.at(LEAP_DAY_MS + 23 * HOUR_MS);
    let same_day = w.list(R).await;
    assert!(same_day.summaries.is_empty(), "no summary on the same day");
    assert_eq!(
        find(&same_day, &incoming.reason, incoming.anchor()).len(),
        1
    );

    w.at(LEAP_DAY_MS + DAY_MS + 8 * HOUR_MS);
    let next_day = w.list(R).await;
    assert_eq!(
        next_day.summaries,
        vec![AttentionSummaryWire {
            category: Category::ExpertRequests,
            day: "2024-02-29".into(),
            count: 1,
        }]
    );
    assert_eq!(
        next_day.read_at_micros,
        micros(LEAP_DAY_MS + DAY_MS + 8 * HOUR_MS)
    );
    assert!(
        w.list(OWNER).await.summaries.is_empty(),
        "immediate delivery"
    );

    w.at(LEAP_DAY_MS + 2 * DAY_MS + 8 * HOUR_MS);
    let later = w.list(R).await;
    assert!(later.summaries.is_empty(), "only the next day");
    assert_eq!(find(&later, &incoming.reason, incoming.anchor()).len(), 1);

    // New Year's Eve: one line per batched category, none for dissent.
    w.at(NEW_YEARS_EVE_MS + 12 * HOUR_MS);
    w.request("SECRET-QUESTION-EVE").await;
    let claim = w
        .claim(R, "Uncertainty", "SECRET-CLAIM-BODY", None, Vec::new())
        .await;
    w.raise(B, claim, 1).await;
    w.dispute_in(w.topic).await;
    w.at(NEW_YEARS_EVE_MS + DAY_MS + HOUR_MS);
    let new_year = w.list(R).await;
    assert_eq!(
        new_year.summaries,
        vec![
            AttentionSummaryWire {
                category: Category::ExpertRequests,
                day: "2024-12-31".into(),
                count: 1,
            },
            AttentionSummaryWire {
                category: Category::ChangesAffectingMe,
                day: "2024-12-31".into(),
                count: 1,
            },
        ]
    );
    assert!(kinds(&new_year).contains("D2"));
}

#[tokio::test]
async fn marking_read_keeps_the_item_and_only_the_viewers_current_keys_can_be_marked() {
    let w = World::new(8).await;
    let request = w.request("SECRET-QUESTION").await;
    let incoming = e1(request.request_id, request.dispatched_at_micros.unwrap());
    let (disputing, disputed) = w.dispute_in(w.topic).await;
    let dispute = d2("owner", disputing, disputed, 0);
    // The owner's own item: an objection on the owner's claim.
    w.raise(B, disputing, 1).await;

    let r_before = w.list(R).await;
    let b_before = w.list(B).await;
    let incoming_key = find(&r_before, &incoming.reason, incoming.anchor())[0]
        .item_key
        .clone();
    let dispute_key = find(&r_before, &dispute.reason, dispute.anchor())[0]
        .item_key
        .clone();
    assert!(w.personal(R).await.is_empty());

    w.mark(R, None, vec![incoming_key.clone()], w.command())
        .await
        .unwrap();
    let r_after = w.list(R).await;
    assert_eq!(keys(&r_after), keys(&r_before), "reading removes nothing");
    let marked = find(&r_after, &incoming.reason, incoming.anchor())[0];
    assert_eq!((marked.read, marked.announce), (true, false));
    let other = find(&r_after, &dispute.reason, dispute.anchor())[0];
    assert_eq!((other.read, other.announce), (false, true));
    assert_eq!(
        w.list(B).await,
        b_before,
        "another member's list is unchanged"
    );
    let personal = w.personal(R).await;
    assert_eq!(personal.len(), 1);
    assert_eq!(
        personal[0].event,
        DomainEvent::Notification(NotificationEvent::AttentionItemsMarkedRead {
            person_id: id(R),
            item_keys: vec![AttentionItemKey::parse_hex(&incoming_key).unwrap()],
        })
    );

    // Already read: nothing to record.
    w.mark(R, None, vec![incoming_key.clone()], w.command())
        .await
        .unwrap();
    assert_eq!(w.personal(R).await.len(), 1);

    // Another member's, an unknown and a vanished key all fail alike, with
    // nothing written even for the valid key beside them.
    let owner_only = keys(&w.list(OWNER).await)
        .difference(&keys(&r_after))
        .next()
        .cloned()
        .expect("an item only the owner has");
    let vanishing = w.request("SECRET-QUESTION-DECLINED").await;
    let vanishing_item = e1(
        vanishing.request_id,
        vanishing.dispatched_at_micros.unwrap(),
    );
    let vanished_key = w.shows(&[R], &vanishing_item).await.remove(0);
    w.decline(vanishing.request_id, "SECRET-DECLINE-NOTE").await;
    let events = w.store.event_count();
    for (label, bad) in [
        ("another member's", owner_only),
        ("unknown", "ab".repeat(32)),
        ("vanished", vanished_key),
    ] {
        for scope in [None, Some(w.topic)] {
            assert_eq!(
                w.mark(
                    R,
                    scope,
                    vec![dispute_key.clone(), bad.clone()],
                    w.command()
                )
                .await,
                Err(AttentionError::NotFound),
                "{label}"
            );
        }
    }
    assert_eq!(w.store.event_count(), events);
    assert_eq!(w.personal(R).await.len(), 1);

    // Malformed keys.
    for malformed in [
        Vec::new(),
        vec!["not hex".to_owned()],
        vec![dispute_key.to_uppercase()],
        vec![format!("{dispute_key}0")],
        vec![dispute_key.clone(), String::new()],
    ] {
        assert_eq!(
            w.mark(R, None, malformed.clone(), w.command()).await,
            Err(AttentionError::Invalid(INVALID_KEYS)),
            "{malformed:?}"
        );
    }
    assert_eq!(w.store.event_count(), events);

    // A retry replays; the same command with other keys or scope conflicts.
    let command = w.command();
    w.mark(R, Some(w.topic), vec![dispute_key.clone()], command)
        .await
        .unwrap();
    assert_eq!(w.personal(R).await.len(), 2);
    w.mark(R, Some(w.topic), vec![dispute_key.clone()], command)
        .await
        .unwrap();
    assert_eq!(w.personal(R).await.len(), 2);
    for (scope, keys) in [
        (Some(w.topic), vec![incoming_key.clone()]),
        (None, vec![dispute_key.clone()]),
    ] {
        assert_eq!(
            w.mark(R, scope, keys, command).await,
            Err(AttentionError::Conflict)
        );
    }
    assert_eq!(w.personal(R).await.len(), 2);
    let dispute_for_b = find(&w.list(B).await, &dispute.reason, dispute.anchor())[0].clone();
    assert!(
        !dispute_for_b.read,
        "the same item is still unread for others"
    );
}

#[tokio::test]
async fn a_non_human_principal_reads_and_writes_nothing() {
    let w = World::new(4).await;
    let (disputing, disputed) = w.dispute_in(w.topic).await;
    let key = w
        .shows(&[R], &d2("owner", disputing, disputed, micros(BASE_MS)))
        .await
        .remove(0);
    let events = w.store.event_count();
    for actor_kind in [ActorKind::Agent, ActorKind::System] {
        let agent = principal(R, actor_kind);
        assert_eq!(
            set_notification_settings(
                w.commands(),
                &agent,
                Delivery::DailySummary,
                Delivery::DailySummary,
                w.command(),
            )
            .await,
            Err(AttentionError::Denied)
        );
        assert_eq!(
            mark_attention_read(
                w.commands(),
                w.reads(),
                &agent,
                None,
                vec![key.clone()],
                w.command(),
            )
            .await,
            Err(AttentionError::Denied)
        );
        assert_eq!(
            read_notification_settings(w.store.as_ref(), &agent).await,
            Err(AttentionError::Denied)
        );
        assert_eq!(
            AttentionService { ports: w.reads() }
                .read_reflected(&agent, None)
                .await
                .map(|_| ()),
            Err(AttentionError::Denied)
        );
    }
    assert_eq!(w.store.event_count(), events);
    assert!(w.personal(R).await.is_empty());
}

#[tokio::test]
async fn settings_are_personal_replayable_and_recorded_only_when_they_change() {
    let w = World::new(4).await;
    let defaults = settings(Delivery::Immediate, Delivery::Immediate);
    assert_eq!(
        read_notification_settings(w.store.as_ref(), &human(R)).await,
        Ok(defaults)
    );
    assert_eq!(w.list(R).await.settings, defaults);
    assert!(w.personal(R).await.is_empty());

    let command = w.command();
    let batched = settings(Delivery::DailySummary, Delivery::Immediate);
    assert_eq!(
        w.set(R, Delivery::DailySummary, Delivery::Immediate, command)
            .await,
        Ok(batched)
    );
    let personal = w.personal(R).await;
    assert_eq!(personal.len(), 1);
    assert_eq!(
        personal[0].header.stream_id,
        notification_preferences_stream_id(id(R))
    );
    assert_eq!(personal[0].header.actor.id, id(R).to_string());
    assert_eq!(
        personal[0].event,
        DomainEvent::Notification(NotificationEvent::NotificationDeliverySet {
            person_id: id(R),
            expert_requests: NotificationDelivery::DailySummary,
            changes_affecting_me: NotificationDelivery::Immediate,
        })
    );

    // Replay: the current settings, no second event.
    let events = w.store.event_count();
    assert_eq!(
        w.set(R, Delivery::DailySummary, Delivery::Immediate, command)
            .await,
        Ok(batched)
    );
    assert_eq!(w.store.event_count(), events);
    // The same command with other values: nothing committed.
    assert_eq!(
        w.set(R, Delivery::Immediate, Delivery::DailySummary, command)
            .await,
        Err(AttentionError::Conflict)
    );
    assert_eq!(w.store.event_count(), events);
    // The same values again under a new command: nothing to record.
    assert_eq!(
        w.set(R, Delivery::DailySummary, Delivery::Immediate, w.command())
            .await,
        Ok(batched)
    );
    assert_eq!(w.store.event_count(), events);
    // Only R's own settings changed.
    for other in [OWNER, B] {
        assert_eq!(
            read_notification_settings(w.store.as_ref(), &human(other)).await,
            Ok(defaults)
        );
        assert!(w.personal(other).await.is_empty());
    }

    // A replay returns the settings as they are now.
    let changed = settings(Delivery::Immediate, Delivery::DailySummary);
    assert_eq!(
        w.set(R, Delivery::Immediate, Delivery::DailySummary, w.command())
            .await,
        Ok(changed)
    );
    assert_eq!(
        w.set(R, Delivery::DailySummary, Delivery::Immediate, command)
            .await,
        Ok(changed)
    );
    assert_eq!(w.personal(R).await.len(), 2);
}

#[tokio::test]
async fn concurrent_settings_from_the_same_personal_version_commit_once() {
    let w = World::new(4).await;
    let events = w.store.event_count();
    let hold = w.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let paused = w.set(R, Delivery::DailySummary, Delivery::Immediate, w.command());
    let competing = async {
        hold.wait_held().await;
        let result = w
            .set(R, Delivery::Immediate, Delivery::DailySummary, w.command())
            .await;
        hold.release();
        result
    };
    let (paused, competing) = tokio::join!(paused, competing);
    let winner = settings(Delivery::Immediate, Delivery::DailySummary);
    assert_eq!(competing, Ok(winner));
    assert_eq!(paused, Err(AttentionError::Conflict));
    assert_eq!(w.store.event_count(), events + 1);
    assert_eq!(w.personal(R).await.len(), 1);
    assert_eq!(
        read_notification_settings(w.store.as_ref(), &human(R)).await,
        Ok(winner)
    );
}

// ── Scope, access and consistency ────────────────────────────────────────────

#[tokio::test]
async fn a_scope_shows_one_topic_and_non_member_and_missing_topics_fail_alike() {
    let w = World::new(4).await;
    w.dispute_in(w.topic).await;
    let other = w.open_topic("Second topic").await;
    w.member(other, B, MembershipAction::Admit).await;
    w.dispute_in(other).await;

    let topics_of = |list: &AttentionListWire| -> BTreeSet<(Uuid, String)> {
        list.items
            .iter()
            .map(|item| (item.topic_id, item.topic_title.clone()))
            .collect()
    };
    assert_eq!(
        topics_of(&w.list(B).await),
        [
            (w.topic, TITLE.to_owned()),
            (other, "Second topic".to_owned())
        ]
        .into()
    );
    for (topic, title) in [(w.topic, TITLE), (other, "Second topic")] {
        let (scoped, _) = w.read(B, Some(topic)).await.unwrap();
        assert_eq!(scoped.scope_topic_id, Some(topic));
        assert_eq!(topics_of(&scoped), [(topic, title.to_owned())].into());
    }
    // R is not a member of the second topic.
    assert!(w
        .list(R)
        .await
        .items
        .iter()
        .all(|item| item.topic_id == w.topic));
    for (who, topic) in [(R, other), (R, id(777)), (OUTSIDER, w.topic)] {
        assert_eq!(
            w.read(who, Some(topic)).await.map(|_| ()),
            Err(AttentionError::NotFound),
            "{who} {topic}"
        );
    }

    // Removal drops every item of that topic.
    w.member(w.topic, B, MembershipAction::Remove).await;
    assert_eq!(
        topics_of(&w.list(B).await),
        [(other, "Second topic".to_owned())].into()
    );
    assert_eq!(
        w.read(B, Some(w.topic)).await.map(|_| ()),
        Err(AttentionError::NotFound)
    );
}

#[tokio::test]
async fn a_removal_after_the_sub_reads_drops_that_topic_without_an_error() {
    let w = World::new(4).await;
    w.dispute_in(w.topic).await;
    let other = w.open_topic("Second topic").await;
    w.member(other, B, MembershipAction::Admit).await;
    w.dispute_in(other).await;
    let plain = w.list(B).await;

    for scope in [None, Some(w.topic)] {
        // Count this topic's reads: the snapshot, then the final check.
        let counter = w.interleaving(w.topic, None, Interleave::Nothing);
        let (counted, _) = w.read_with(counter.clone(), B, scope).await.unwrap();
        if scope.is_none() {
            assert_eq!(counted, plain);
        }
        let last = counter.calls.load(Ordering::SeqCst);
        assert_eq!(
            last, 2,
            "one full snapshot and one final check per topic read"
        );

        let removing = w.interleaving(w.topic, Some(vec![last]), Interleave::Remove(B));
        let result = w.read_with(removing.clone(), B, scope).await;
        assert_eq!(removing.calls.load(Ordering::SeqCst), last);
        match scope {
            None => {
                let (list, _) = result.unwrap();
                assert!(!list.items.is_empty());
                assert!(list.items.iter().all(|item| item.topic_id == other));
            }
            Some(_) => assert_eq!(result.map(|_| ()), Err(AttentionError::NotFound)),
        }
        w.member(w.topic, B, MembershipAction::Admit).await;
    }
}

/// The number of this topic's reads in one consistent attempt.
async fn reads_per_attempt(w: &World, who: u128, scope: Option<Uuid>) -> usize {
    let counter = w.interleaving(w.topic, None, Interleave::Nothing);
    w.read_with(counter.clone(), who, scope).await.unwrap();
    counter.calls.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_topic_that_keeps_changing_fails_the_whole_read_and_a_single_change_is_retried() {
    let w = World::new(4).await;
    w.dispute_in(w.topic).await;
    let other = w.open_topic("Second topic").await;
    w.member(other, B, MembershipAction::Admit).await;
    w.dispute_in(other).await;

    for scope in [None, Some(w.topic)] {
        let restless = w.interleaving(w.topic, None, Interleave::AdmitNewMember);
        assert_eq!(
            w.read_with(restless, B, scope).await.map(|_| ()),
            Err(AttentionError::Conflict),
            "no partial list"
        );
    }

    // A change after the first snapshot: that topic alone is read again.
    let per_attempt = reads_per_attempt(&w, B, None).await;
    let once = w.interleaving(w.topic, Some(vec![2]), Interleave::AdmitNewMember);
    let (list, _) = w.read_with(once.clone(), B, None).await.unwrap();
    assert_eq!(
        once.calls.load(Ordering::SeqCst),
        2 * per_attempt,
        "one retry"
    );
    assert!(list.items.iter().any(|item| item.topic_id == w.topic));
    assert!(list.items.iter().any(|item| item.topic_id == other));
    let plain = w.list(B).await;
    assert_eq!(keys(&list), keys(&plain));
}

#[tokio::test]
async fn a_changing_topic_is_read_again_up_to_three_times() {
    let w = World::new(4).await;
    w.dispute_in(w.topic).await;
    for scope in [None, Some(w.topic)] {
        let per_attempt = reads_per_attempt(&w, B, scope).await;
        // A change after the first snapshot of each of the first `changed` reads.
        let changing = |changed: usize| {
            let calls = (0..changed).map(|read| read * per_attempt + 2).collect();
            w.interleaving(w.topic, Some(calls), Interleave::AdmitNewMember)
        };
        // The first read and three re-reads change; a fourth would not.
        assert_eq!(
            w.read_with(changing(4), B, scope).await.map(|_| ()),
            Err(AttentionError::Conflict),
            "{scope:?}"
        );
        // The first read and two re-reads change; the third re-read is stable.
        let three = changing(3);
        let result = w.read_with(three.clone(), B, scope).await;
        assert_eq!(
            (
                result.map(|(list, _)| list.items.len()),
                three.calls.load(Ordering::SeqCst)
            ),
            (Ok(1), 4 * per_attempt),
            "{scope:?}: three re-reads, then the list"
        );
    }
}

#[tokio::test]
async fn the_reflected_position_is_the_minimum_of_every_read() {
    let w = World::new(4).await;
    w.dispute_in(w.topic).await;
    let other = w.open_topic("Second topic").await;
    w.member(other, B, MembershipAction::Admit).await;
    w.dispute_in(other).await;

    let snapshot_position = w
        .store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .unwrap()
        .access
        .authorization_position;
    let (_, scoped) = w.read(B, Some(w.topic)).await.unwrap();
    assert!(scoped <= snapshot_position);
    let (_, all) = w.read(B, None).await.unwrap();
    assert!(all <= LedgerPosition(w.store.event_count() as u64));

    let low = LedgerPosition(1);
    for scope in [None, Some(w.topic)] {
        let last = reads_per_attempt(&w, B, scope).await;
        // The first snapshot and the final authorization both count.
        for at in [1, last] {
            let lowering = w.interleaving(w.topic, Some(vec![at]), Interleave::Lower(low));
            let (_, position) = w.read_with(lowering, B, scope).await.unwrap();
            assert_eq!(position, low, "call {at} of {last}");
        }
    }

    // The topic list's position counts for the all-topics read.
    *w.topics.position.lock() = Some(LedgerPosition(2));
    assert_eq!(w.read(B, None).await.unwrap().1, LedgerPosition(2));
    assert!(w.read(B, Some(w.topic)).await.unwrap().1 > LedgerPosition(2));
}

// ── A topic with every kind of item ──────────────────────────────────────────

/// Ids of the records behind the rich world's items.
struct Rich {
    requests: Vec<Uuid>,
    ids: Vec<Uuid>,
}

/// Every item kind but the unsent request, with secret-marked bodies:
/// `zed` (R) has E1 C1 C2 C3 C4 D1 D2 D4, the owner E2 (answer and decline)
/// C1 D1 D2 D3 D4 D5, and the bystander D1 D2 D3 D4 D5.
async fn rich_world() -> (World, Rich) {
    let w = World::new(8).await;
    let invariant = w.propose_invariant().await;
    let question = w.key_question(OWNER).await;
    w.align(R, question).await;
    w.stance(R).await;
    w.align(OWNER, question).await;
    w.stance(OWNER).await;

    let pending = w.request("SECRET-QUESTION-PENDING").await.request_id;
    let answered = w.request("SECRET-QUESTION-ANSWERED").await.request_id;
    w.answer(answered, "SECRET-ANSWER").await;
    let declined = w.request("SECRET-QUESTION-DECLINED").await.request_id;
    w.decline(declined, "SECRET-DECLINE-NOTE").await;

    let memo = w
        .material(OWNER, "Topic members", "SECRET-MATERIAL-TITLE")
        .await;
    let cited = w
        .claim(
            R,
            "Conditional assumption",
            "SECRET-CLAIM-CITED",
            Some(CONDITION),
            vec![cite(memo, 1)],
        )
        .await;
    w.revise_material(OWNER, memo, 1).await;
    let reviewing = w.raise(B, cited, 1).await;
    let disputing = w
        .claim(
            OWNER,
            "Conditional assumption",
            "SECRET-CLAIM-DISPUTING",
            Some(CONDITION),
            Vec::new(),
        )
        .await;
    let unresolved = w.raise(B, disputing, 1).await;
    w.resolve(R, unresolved, 1, 1, "Unresolved", Vec::new())
        .await;
    w.relate_claims(OWNER, disputing, cited, "Disputes").await;
    let premise = w
        .claim(
            OWNER,
            "Conditional assumption",
            "SECRET-CLAIM-PREMISE",
            Some("COND-ONE"),
            Vec::new(),
        )
        .await;
    let conclusion = w
        .claim(
            R,
            "Uncertainty",
            "SECRET-CLAIM-CONCLUSION",
            None,
            Vec::new(),
        )
        .await;
    w.relate_claims(R, conclusion, premise, "Depends on").await;
    w.review(
        B,
        premise,
        1,
        "Conditional assumption",
        Some("COND-TWO"),
        Vec::new(),
    )
    .await;

    w.propose_decision("COND-A").await;
    w.revise_decision(1, "COND-B").await;
    w.state(R, 2, "Dissent").await;
    w.revise_invariant(invariant, 1).await;

    let rich = Rich {
        requests: vec![pending, answered, declined],
        ids: vec![
            w.session,
            w.turn,
            invariant,
            question,
            memo,
            cited,
            reviewing,
            disputing,
            unresolved,
            premise,
            conclusion,
            id(OWNER),
            id(R),
            id(B),
        ],
    };
    (w, rich)
}

#[tokio::test]
async fn items_carry_no_bodies_or_ids_beyond_their_own_screen_anchors() {
    let (w, rich) = rich_world().await;
    let expected: [(u128, &[&str]); 3] = [
        (R, &["C1", "C2", "C3", "C4", "D1", "D2", "D4", "E1"]),
        // The owner recorded the rich world's dispute: every member but the
        // owner has its item (D2).
        (
            OWNER,
            &["C1", "D1", "D3", "D4", "D5", "E2 answer", "E2 decline"],
        ),
        (B, &["D1", "D2", "D3", "D4", "D5"]),
    ];
    let mut impact_links = 0;
    for (viewer, expected_kinds) in expected {
        let list = w.list(viewer).await;
        assert_eq!(
            kinds(&list),
            expected_kinds.iter().copied().collect(),
            "viewer {viewer}"
        );
        for item in &list.items {
            let whole = serde_json::to_string(item).unwrap();
            assert!(!whole.contains("SECRET"), "no body or title: {whole}");
            for link in &item.links {
                if link.screen == Screen::Impact {
                    // An S-09 link carries a topic version, never an id, and
                    // only after the item's own S-02 links.
                    assert_eq!(link.label, IMPACT_LINK);
                    assert!(
                        link.anchor == "impact-review"
                            || link
                                .anchor
                                .strip_prefix("impact-change-v")
                                .is_some_and(|version| version.parse::<u64>().is_ok()),
                        "an S-09 anchor: {}",
                        link.anchor
                    );
                    assert!(
                        std::ptr::eq(link, item.links.last().unwrap()) && item.links.len() > 1,
                        "the S-09 link comes last: {:?}",
                        item.links
                    );
                    assert!(
                        ["C1", "C2", "C4"].contains(&kind(item)),
                        "only changes with an S-09 row link there: {:?}",
                        item
                    );
                    impact_links += 1;
                    continue;
                }
                let allowed = [
                    "claim-",
                    "incoming-expert-question-",
                    "sent-expert-question-",
                ]
                .iter()
                .any(|prefix| {
                    link.anchor
                        .strip_prefix(prefix)
                        .is_some_and(|rest| rest.parse::<Uuid>().is_ok())
                }) || ["understanding", "decision"].contains(&link.anchor.as_str());
                assert!(allowed, "an S-02 anchor: {}", link.anchor);
            }
            // Outside the link anchors, no request, claim, session, event or
            // person id at all.
            let mut bare = item.clone();
            bare.links.clear();
            let bare = serde_json::to_string(&bare).unwrap();
            for secret in rich.requests.iter().chain(&rich.ids) {
                assert!(!bare.contains(&secret.to_string()), "{secret} in {bare}");
            }
        }
        // The session id appears nowhere, anchors included.
        let whole = serde_json::to_string(&list).unwrap();
        assert!(!whole.contains(&w.session.to_string()));
    }
    // C1 and C4 always end with the S-09 link.
    assert!(impact_links >= 3, "{impact_links} S-09 links");
    // Requests reach only their two parties, even as anchors.
    let bystander = serde_json::to_string(&w.list(B).await).unwrap();
    for request in &rich.requests {
        assert!(!bystander.contains(&request.to_string()));
    }
}

/// S-07 and S-08 as every member reads them, without the read time.
async fn understanding_and_agreement(
    w: &World,
) -> Vec<(TopicUnderstandingWire, TopicAgreementWire)> {
    let understanding = TopicUnderstandingService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        w.clock.clone(),
        None,
    );
    let agreement = TopicAgreementService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        w.clock.clone(),
    );
    let mut views = Vec::new();
    for viewer in MEMBERS {
        let mut s07 = understanding.read(id(viewer), w.topic).await.unwrap();
        let mut s08 = agreement.read(id(viewer), w.topic).await.unwrap();
        s07.read_at_micros = 0;
        s08.read_at_micros = 0;
        views.push((s07, s08));
    }
    views
}

#[tokio::test]
async fn settings_read_marks_and_list_reads_leave_understanding_and_agreement_untouched() {
    let (w, _) = rich_world().await;
    let before = understanding_and_agreement(&w).await;
    let mut item_keys = Vec::new();
    for viewer in MEMBERS {
        item_keys.push(keys(&w.list(viewer).await));
    }
    let mark = w.store.event_count();

    w.at(BASE_MS + DAY_MS);
    for (viewer, delivery) in [(R, Delivery::DailySummary), (B, Delivery::Immediate)] {
        w.set(viewer, delivery, Delivery::DailySummary, w.command())
            .await
            .unwrap();
    }
    for (viewer, viewer_keys) in MEMBERS.into_iter().zip(&item_keys) {
        let scoped = w.read(viewer, Some(w.topic)).await.unwrap().0;
        assert_eq!(&keys(&scoped), viewer_keys);
        let mut scoped_keys = viewer_keys.iter().cloned().collect::<Vec<_>>();
        let rest = scoped_keys.split_off(1);
        w.mark(viewer, Some(w.topic), scoped_keys, w.command())
            .await
            .unwrap();
        w.mark(viewer, None, rest, w.command()).await.unwrap();
        let after = w.list(viewer).await;
        assert_eq!(&keys(&after), viewer_keys, "viewer {viewer}");
        assert!(after.items.iter().all(|item| item.read && !item.announce));
    }

    assert_eq!(understanding_and_agreement(&w).await, before);
    let appended = w.store.events()[mark..].to_vec();
    assert!(!appended.is_empty());
    for record in &appended {
        let DomainEvent::Notification(event) = &record.event else {
            panic!("only personal events: {:?}", record.event);
        };
        assert_eq!(
            record.header.stream_id,
            notification_preferences_stream_id(event.person_id())
        );
        assert_eq!(record.header.actor.id, event.person_id().to_string());
    }
}

#[tokio::test]
async fn officializing_adds_no_item_and_changes_no_members_list() {
    let w = World::new(4).await;
    let (_, disputed) = w.dispute_in(w.topic).await;
    // The owner recorded that dispute and is not told of it; one that R
    // records reaches the owner, so every member has an item.
    let r_disputing = w
        .claim(
            R,
            "Uncertainty",
            "SECRET-R-DISPUTING-BODY",
            None,
            Vec::new(),
        )
        .await;
    w.relate_claims(R, r_disputing, disputed, "Disputes").await;
    let question = w.key_question(OWNER).await;
    w.propose_decision(CONDITION).await;
    for member in [OWNER, R] {
        w.align(member, question).await;
    }
    for member in [OWNER, R] {
        w.state(member, 1, "Agree").await;
    }
    let mut before = Vec::new();
    for viewer in MEMBERS {
        before.push(w.list(viewer).await);
    }
    assert!(
        before.iter().all(|list| !list.items.is_empty()),
        "a dispute is listed for every member"
    );
    let receipt = officialize_decision(
        &TopicCommandPorts {
            commit: w.store.as_ref(),
            reads: w.store.as_ref(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(R),
        OfficializeDecisionRequest {
            topic_id: w.topic,
            command_id: w.command(),
            topic_version: w.topic_version().await,
            wording_version: 1,
        },
    )
    .await
    .expect("officialized");
    assert_eq!(receipt.official_version, 1);
    for (viewer, list) in MEMBERS.into_iter().zip(&before) {
        assert_eq!(&w.list(viewer).await, list, "viewer {viewer}");
    }
}

#[tokio::test]
async fn claim_review_items_agree_with_the_s02_claim_review_need_for_own_claims_only() {
    let w = World::new(4).await;
    let memo = w.material(OWNER, "Topic members", "SECRET-MEMO").await;
    let spare = w.material(OWNER, "Topic members", "SECRET-SPARE").await;
    let gone = w.material(OWNER, "Topic members", "SECRET-GONE").await;
    let private = w.material(R, "Only me", "SECRET-PRIVATE").await;
    for (who, evidence) in [
        (OWNER, cite(memo, 1)),
        (R, cite(memo, 1)),
        (R, cite(spare, 1)),
        (R, cite(private, 1)),
        (B, cite(spare, 1)),
        (B, cite(gone, 1)),
        (B, cite(memo, 1)),
    ] {
        w.claim(who, "Uncertainty", "SECRET-CLAIM", None, vec![evidence])
            .await;
    }
    w.revise_material(OWNER, memo, 1).await;
    let revised_at = w.topic_version().await;
    w.revise_material(R, private, 1).await;
    w.withdraw_material(OWNER, gone).await;
    let withdrawn_at = w.topic_version().await;
    assert!(withdrawn_at > revised_at);
    // The bystander records a client statement the related member's claim
    // interprets, then corrects it: that claim's contributor's item only.
    w.client_question(OWNER).await;
    let statement = w.client_answer(B, "SECRET-CLIENT-WORDS").await;
    w.interpreting_claim(R, &[(statement, 1)]).await;
    let corrected_at = w
        .correct_statement(B, statement, 1)
        .await
        .expect("a cited statement advances the context");
    assert!(corrected_at > withdrawn_at);
    // The owner links a concept meaning to the bystander's claim and then
    // corrects that meaning. The claim is outside every decision, so the
    // correction advances no topic version: the claim's contributor gets an
    // item without an S-09 link.
    w.link_claim_then_correct_meaning(OWNER, B, "SECRET-LINKED-CLAIM")
        .await;

    let workbench = TopicWorkbenchService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        w.clock.clone(),
    );
    let mut needs = Vec::new();
    for viewer in MEMBERS {
        let view = workbench.read(id(viewer), w.topic).await.unwrap();
        let list = w.list(viewer).await;
        let reviews: Vec<&AttentionItemWire> = list
            .items
            .iter()
            .filter(|item| kind(item) == "C2")
            .collect();
        let mut matched = 0;
        for claim in &view.claims {
            let anchor = claim_anchor(claim.claim_id);
            let items: Vec<_> = reviews
                .iter()
                .filter(|item| item.links[0].anchor == anchor)
                .collect();
            let need = view
                .claim_review_need(claim)
                .filter(|_| claim.contributor == handle_of(viewer));
            match need {
                Some(need) => {
                    assert_eq!(items.len(), 1, "viewer {viewer}: {anchor}");
                    let (reason, impact) = match need {
                        ClaimReviewNeedWire::CitedEvidenceChanged => {
                            (CHANGED, Some(impact_anchor(revised_at)))
                        }
                        ClaimReviewNeedWire::EvidenceUnavailable => {
                            (UNAVAILABLE, Some(impact_anchor(withdrawn_at)))
                        }
                        // An Only-me revision is no S-09 change.
                        ClaimReviewNeedWire::PrivateMaterialRevised => (PRIVATE_REVISED, None),
                        ClaimReviewNeedWire::CitedClientStatementChanged => {
                            (STATEMENT_CHANGED, Some(impact_anchor(corrected_at)))
                        }
                        // The correction reached no decision: no S-09 row.
                        ClaimReviewNeedWire::LinkedMeaningCorrected => (MEANING_CORRECTED, None),
                    };
                    assert_eq!(items[0].reason, reason);
                    let links: Vec<(&str, &str, Screen)> = items[0]
                        .links
                        .iter()
                        .map(|link| (link.label.as_str(), link.anchor.as_str(), link.screen))
                        .collect();
                    let mut expected = vec![("Open your claim", anchor.as_str(), Screen::Topic)];
                    expected.extend(
                        impact
                            .as_deref()
                            .map(|impact| (IMPACT_LINK, impact, Screen::Impact)),
                    );
                    assert_eq!(links, expected, "viewer {viewer}: {need:?}");
                    needs.push(need);
                    matched += 1;
                }
                None => assert!(items.is_empty(), "viewer {viewer}: {anchor}"),
            }
        }
        assert_eq!(reviews.len(), matched, "viewer {viewer}: no other C2");
    }
    for need in [
        ClaimReviewNeedWire::CitedEvidenceChanged,
        ClaimReviewNeedWire::EvidenceUnavailable,
        ClaimReviewNeedWire::PrivateMaterialRevised,
        ClaimReviewNeedWire::CitedClientStatementChanged,
        ClaimReviewNeedWire::LinkedMeaningCorrected,
    ] {
        assert!(needs.contains(&need), "{need:?} exercised");
    }
}

#[tokio::test]
async fn executions_and_their_judgments_add_no_item_and_change_no_members_list() {
    let w = World::new(4).await;
    let (_, disputed) = w.dispute_in(w.topic).await;
    // The owner recorded that dispute and is not told of it; one that R
    // records reaches the owner, so every member has an item.
    let r_disputing = w
        .claim(
            R,
            "Uncertainty",
            "SECRET-R-DISPUTING-BODY",
            None,
            Vec::new(),
        )
        .await;
    w.relate_claims(R, r_disputing, disputed, "Disputes").await;
    let question = w.key_question(OWNER).await;
    w.propose_decision(CONDITION).await;
    for member in [OWNER, R] {
        w.align(member, question).await;
    }
    for member in [OWNER, R] {
        w.state(member, 1, "Agree").await;
    }
    officialize_decision(
        &TopicCommandPorts {
            commit: w.store.as_ref(),
            reads: w.store.as_ref(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(R),
        OfficializeDecisionRequest {
            topic_id: w.topic,
            command_id: w.command(),
            topic_version: w.topic_version().await,
            wording_version: 1,
        },
    )
    .await
    .expect("officialized");
    let mut before = Vec::new();
    for viewer in MEMBERS {
        before.push(w.list(viewer).await);
    }
    assert!(
        before.iter().all(|list| !list.items.is_empty()),
        "a dispute is listed for every member"
    );
    let events = w.store.event_count();

    let ports = TopicCommandPorts {
        commit: w.store.as_ref(),
        reads: w.store.as_ref(),
        ids: &w.ids,
        clock: w.clock.as_ref(),
    };
    let registered = register_execution(
        &ports,
        &human(R),
        RegisterExecutionRequest {
            topic_id: w.topic,
            command_id: w.command(),
            official_version: 1,
            name: "Pilot rollout".into(),
            description: "Two teams first".into(),
            assignee: handle_of(OWNER).into(),
            reversibility: Reversibility::Unclassified,
        },
    )
    .await
    .expect("registered");
    let mut version = record_execution_progress(
        &ports,
        &human(OWNER),
        RecordExecutionProgressRequest {
            topic_id: w.topic,
            command_id: w.command(),
            number: registered.number,
            version: registered.version,
            note: "First team onboarded".into(),
            completes: false,
        },
    )
    .await
    .expect("progress")
    .version;
    let mut held = None;
    for judge in [OWNER, R] {
        let receipt = state_execution_judgment(
            &ports,
            &human(judge),
            StateExecutionJudgmentRequest {
                topic_id: w.topic,
                command_id: w.command(),
                number: registered.number,
                version,
                judgment: ExecutionJudgment::Stop,
                reason: "Vendor contract unsigned".into(),
                conditions: None,
                review_condition: "When the contract is signed".into(),
            },
        )
        .await
        .expect("statement");
        version = receipt.version;
        held = receipt.held;
    }
    assert_eq!(held, Some(ExecutionJudgment::Stop));
    assert_eq!(w.store.event_count(), events + 5);
    for (viewer, list) in MEMBERS.into_iter().zip(&before) {
        assert_eq!(&w.list(viewer).await, list, "viewer {viewer}");
    }
}

// ── Client statements a claim interprets ────────────────────────────────────

/// 2024-02-27T00:00:00Z, the day before `BASE_MS`: when the client spoke.
const SAID_MICROS: i64 = (BASE_MS - DAY_MS) * 1_000;

fn statement_citations(statements: &[(u64, u64)]) -> Vec<ClientStatementCitationWire> {
    statements
        .iter()
        .map(|&(statement, version)| ClientStatementCitationWire { statement, version })
        .collect()
}

impl World {
    /// `who` records concept 1 with one meaning, links that meaning to the
    /// new claim `body` of `claim_owner` and corrects the meaning.
    async fn link_claim_then_correct_meaning(&self, who: u128, claim_owner: u128, body: &str) {
        self.claim(claim_owner, "Uncertainty", body, None, Vec::new())
            .await;
        let ports = self.scope_ports();
        ideapot_application::create_concept(
            &ports,
            &human(who),
            ideapot_application::CreateConceptRequest {
                topic_id: self.topic,
                command_id: self.command(),
                term: "Account".into(),
                text: "A billing entity".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("concept created");
        let read = ideapot_application::ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(who), self.topic)
        .await
        .expect("concept read")
        .0;
        let target = read
            .target_candidates
            .iter()
            .find(|candidate| {
                candidate.kind == ideapot_wire::LinkTargetKindWire::Claim
                    && candidate.text.as_deref() == Some(body)
            })
            .expect("the claim is a link target");
        ideapot_application::record_link(
            &ports,
            &human(who),
            ideapot_application::RecordLinkRequest {
                topic_id: self.topic,
                command_id: self.command(),
                meaning: ideapot_wire::MeaningEndWire {
                    concept: 1,
                    meaning: 1,
                    version: 1,
                },
                target: ideapot_wire::LinkTargetChoiceWire {
                    kind: target.kind,
                    handle: target.handle,
                    version: target.version,
                },
                target_snapshot: read.target_snapshot,
                condition: String::new(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("link recorded");
        ideapot_application::correct_meaning(
            &ports,
            &human(who),
            ideapot_application::CorrectMeaningRequest {
                topic_id: self.topic,
                command_id: self.command(),
                concept: 1,
                meaning: 1,
                version: 1,
                text: "A paying organisation".into(),
                reason: "SECRET-CONCEPT-REASON".into(),
                candidate_snapshot: 0,
                sources: Vec::new(),
            },
        )
        .await
        .expect("meaning corrected");
    }

    /// `who` keeps client question 1.
    async fn client_question(&self, who: u128) {
        pose_client_question(
            &self.scope_ports(),
            &human(who),
            PoseClientQuestionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                question: "SECRET-CLIENT-QUESTION".into(),
            },
        )
        .await
        .expect("question kept");
    }

    /// `who` records the client's unmarked answer to question 1; its
    /// statement number.
    async fn client_answer(&self, who: u128, quote: &str) -> u64 {
        record_client_answer(
            &self.scope_ports(),
            &human(who),
            RecordClientAnswerRequest {
                topic_id: self.topic,
                command_id: self.command(),
                question: 1,
                quote: quote.into(),
                speaker: "SECRET-SPEAKER".into(),
                channel: ClientChannel::Email,
                source_time_micros: SAID_MICROS,
                changes: Vec::new(),
            },
        )
        .await
        .expect("answer recorded")
        .statement
        .expect("a statement")
    }

    /// `who` corrects statement `statement` at wording `version`; the topic
    /// version the correction advanced the context to, if it did.
    async fn correct_statement(&self, who: u128, statement: u64, version: u64) -> Option<u64> {
        correct_client_statement(
            &self.scope_ports(),
            &human(who),
            CorrectClientStatementRequest {
                topic_id: self.topic,
                command_id: self.command(),
                statement,
                version,
                quote: "SECRET-CORRECTED-WORDS".into(),
                speaker: "SECRET-SPEAKER".into(),
                channel: ClientChannel::Email,
                source_time_micros: SAID_MICROS,
                reason: "SECRET-CORRECTION-REASON".into(),
            },
        )
        .await
        .expect("statement corrected")
        .context_topic_version
    }

    /// `who` records what the client said later instead of `supersedes`,
    /// unmarked; the new statement number and the topic version it advanced
    /// the context to, if it did.
    async fn supersede_statement(&self, who: u128, supersedes: u64) -> (u64, Option<u64>) {
        let receipt = supersede_client_statement(
            &self.scope_ports(),
            &human(who),
            SupersedeClientStatementRequest {
                topic_id: self.topic,
                command_id: self.command(),
                supersedes,
                quote: "SECRET-LATER-WORDS".into(),
                speaker: "SECRET-SPEAKER".into(),
                channel: ClientChannel::Call,
                source_time_micros: SAID_MICROS,
                changes: Vec::new(),
            },
        )
        .await
        .expect("later statement recorded");
        assert_eq!(receipt.supersedes, supersedes);
        (receipt.statement, receipt.context_topic_version)
    }

    /// `who`'s uncertainty interpreting `(statement, version)` citations.
    async fn interpreting_claim(&self, who: u128, statements: &[(u64, u64)]) -> Uuid {
        let mut action =
            Self::claim_action("Uncertainty", "SECRET-INTERPRETATION", None, Vec::new());
        if let WorkbenchActionWire::RecordClaim { interprets, .. } = &mut action {
            *interprets = statement_citations(statements);
        }
        self.wb(who, action).await
    }

    /// `who` reviews claim `claim_id` at `version`, citing `statements`
    /// instead.
    async fn reinterpret(
        &self,
        who: u128,
        claim_id: Uuid,
        version: u64,
        statements: &[(u64, u64)],
    ) {
        let action = WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition: None,
            state: "Uncertainty".into(),
            evidence: Vec::new(),
            result: "SECRET-REVIEW-RESULT".into(),
            interprets: Some(statement_citations(statements)),
        };
        self.wb(who, action).await;
    }
}

#[tokio::test]
async fn a_corrected_or_superseded_client_statement_is_the_interpreting_contributors_item() {
    let w = World::new(4).await;
    w.client_question(OWNER).await;
    let first = w.client_answer(R, "SECRET-CLIENT-WORDS").await;
    let spare = w.client_answer(R, "SECRET-CLIENT-SPARE").await;
    let own = w.interpreting_claim(OWNER, &[(first, 1)]).await;
    let other = w.interpreting_claim(B, &[(first, 1)]).await;
    // The recorder's own claim interprets a statement that never changes.
    w.interpreting_claim(R, &[(spare, 1)]).await;
    w.none_of(&MEMBERS, "C2").await;

    // The recorder corrects the cited statement: the topic advances, and
    // each citing contributor, only that one, gets an item keyed on the
    // correction and linking to its S-09 row.
    w.at(BASE_MS + 10_000);
    let corrected_at = w
        .correct_statement(R, first, 1)
        .await
        .expect("a cited statement advances the context");
    let corrected = |claim| {
        c2(STATEMENT_CHANGED, claim, micros(BASE_MS + 10_000))
            .with_impact(impact_anchor(corrected_at))
    };
    let corrected_key = w.shows(&[OWNER], &corrected(own)).await;
    w.shows(&[B], &corrected(other)).await;
    w.hides(&[R, B], &corrected(own)).await;
    w.hides(&[OWNER, R], &corrected(other)).await;
    w.none_of(&[R], "C2").await;

    // Citing the current wording again clears the contributor's item only.
    w.reinterpret(OWNER, own, 1, &[(first, 2)]).await;
    w.hides(&[OWNER], &corrected(own)).await;
    w.shows(&[B], &corrected(other)).await;

    // A later statement superseding the cited one is now the latest change:
    // both items are keyed on it and link to its S-09 row.
    w.at(BASE_MS + 20_000);
    let (later, superseded_at) = w.supersede_statement(OWNER, first).await;
    let superseded_at = superseded_at.expect("a cited statement advances the context");
    assert!(superseded_at > corrected_at);
    let superseded = |claim| {
        c2(STATEMENT_CHANGED, claim, micros(BASE_MS + 20_000))
            .with_impact(impact_anchor(superseded_at))
    };
    let superseded_key = w.shows(&[OWNER], &superseded(own)).await;
    assert_ne!(superseded_key, corrected_key);
    w.shows(&[B], &superseded(other)).await;
    w.none_of(&[R], "C2").await;

    // Interpreting the end of the chain as well clears it.
    w.reinterpret(OWNER, own, 2, &[(first, 2), (later, 1)])
        .await;
    w.hides(&[OWNER], &superseded(own)).await;
    w.shows(&[B], &superseded(other)).await;

    // A later statement superseding an unrelated statement advances nothing;
    // a claim citing only the earlier statement afterwards is keyed on that
    // later statement, without an S-09 link since it has no row.
    w.at(BASE_MS + 30_000);
    let aside = w.client_answer(R, "SECRET-CLIENT-ASIDE").await;
    let before = w.topic_version().await;
    let (_, advanced) = w.supersede_statement(B, aside).await;
    assert_eq!((advanced, w.topic_version().await), (None, before));
    w.at(BASE_MS + 40_000);
    let past = w.interpreting_claim(B, &[(aside, 1)]).await;
    w.shows(&[B], &c2(STATEMENT_CHANGED, past, micros(BASE_MS + 30_000)))
        .await;
    w.none_of(&[R], "C2").await;
}

// ── Participation objections ────────────────────────────────────────────────

const SCOPE_KINDS: [&str; 4] = ["S1", "S2", "S3 accepted", "S3 rejected"];
const SCOPE_LINK: &str = "Open the participation objection";

impl World {
    fn scope_ports(&self) -> ideapot_application::TopicCommandPorts<'_> {
        ideapot_application::TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// `who` objects to being left out; returns the objection number.
    async fn object(&self, who: u128) -> u64 {
        ideapot_application::raise_scope_objection(
            &self.scope_ports(),
            &human(who),
            ideapot_application::RaiseScopeObjectionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                impact: "SECRET-SCOPE-IMPACT".into(),
                reason: "SECRET-SCOPE-REASON".into(),
            },
        )
        .await
        .expect("objection raised")
        .objection
    }

    /// `who` judges objection `objection` at its `version`; returns the
    /// objection's version after the commit.
    async fn judge_scope(
        &self,
        who: u128,
        objection: u64,
        version: u64,
        judgment: ideapot_application::ScopeJudgment,
    ) -> u64 {
        ideapot_application::judge_scope_objection(
            &self.scope_ports(),
            &human(who),
            ideapot_application::JudgeScopeObjectionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                objection,
                version,
                judgment,
                reason: "SECRET-SCOPE-JUDGMENT".into(),
            },
        )
        .await
        .expect("objection judged")
        .version
    }

    /// Exactly one participation item with `reason` for each of `viewers`,
    /// linking to S-09's objection `objection` (then `extra` topic links).
    async fn shows_scope(
        &self,
        viewers: &[u128],
        category: Category,
        objection: u64,
        [reason, impact, action]: [&str; 3],
        extra: &[(&str, &str)],
        since_micros: i64,
    ) -> Vec<String> {
        let anchor = format!("impact-scope-objection-{objection}");
        let mut found_keys = Vec::new();
        for &viewer in viewers {
            let list = self.list(viewer).await;
            let found = find(&list, reason, &anchor);
            assert_eq!(
                found.len(),
                1,
                "viewer {viewer} sees `{reason}` once: {:#?}",
                list.items
            );
            let item = found[0];
            assert_eq!(
                (
                    item.category,
                    item.importance,
                    item.topic_id,
                    item.topic_title.as_str(),
                    item.impact.as_str(),
                    item.action.as_str(),
                    item.links
                        .iter()
                        .map(|link| (link.label.as_str(), link.anchor.as_str(), link.screen))
                        .collect::<Vec<_>>(),
                    item.premise.as_ref(),
                    item.conditions.as_deref(),
                    item.since_micros,
                    item.read,
                ),
                (
                    category,
                    importance_of(category),
                    self.topic,
                    TITLE,
                    impact,
                    action,
                    std::iter::once((SCOPE_LINK, anchor.as_str(), Screen::Impact))
                        .chain(
                            extra
                                .iter()
                                .map(|(label, anchor)| (*label, *anchor, Screen::Topic))
                        )
                        .collect::<Vec<_>>(),
                    None,
                    None,
                    since_micros,
                    false,
                ),
                "viewer {viewer}: {reason}"
            );
            assert!(is_key(&item.item_key), "{}", item.item_key);
            found_keys.push(item.item_key.clone());
        }
        found_keys
    }

    /// The kinds of participation items `viewer` has, in any topic.
    async fn scope_kinds(&self, viewer: u128) -> BTreeSet<&'static str> {
        kinds(&self.list(viewer).await)
            .into_iter()
            .filter(|kind| SCOPE_KINDS.contains(kind))
            .collect()
    }
}

fn scope_judgment_request(objection: u64) -> [String; 3] {
    [
        format!("bystander objects to being left out of the related members (participation objection {objection})."),
        "The participation scope stays unchanged until the topic owner, bystander and every related member state the same judgment.".into(),
        "Read the objection, then accept or reject it with a reason.".into(),
    ]
}

fn scope_unresolved(objection: u64) -> [String; 3] {
    [
        format!("Participation objection {objection} by bystander is unresolved: the required parties stated different judgments."),
        "The participation scope stays unchanged. Silence or a single judgment does not decide it.".into(),
        "Read the other judgments; state your judgment again if your view changed.".into(),
    ]
}

fn texts(texts: &[String; 3]) -> [&str; 3] {
    [&texts[0], &texts[1], &texts[2]]
}

#[tokio::test]
async fn participation_objection_items_follow_the_parties_and_the_result_reaches_the_objector() {
    use ideapot_application::ScopeJudgment::{Accept, Reject};
    let w = World::new(4).await;
    // A member who is not related is no party: it never gets a scope item.
    w.member(w.topic, OUTSIDER, MembershipAction::Admit).await;
    let other = w.open_topic("Second topic").await;
    for member in [R, B] {
        w.member(other, member, MembershipAction::Admit).await;
    }
    for viewer in [OWNER, R, B, OUTSIDER] {
        assert!(w.scope_kinds(viewer).await.is_empty());
    }

    // The bystander objects: the owner and zed each have a judgment to
    // state; the objector's raise is its own judgment.
    w.at(BASE_MS + 10_000);
    let objection = w.object(B).await;
    assert_eq!(objection, 1);
    let request = scope_judgment_request(1);
    let judgment_keys = w
        .shows_scope(
            &[OWNER, R],
            Category::DissentAndPremises,
            1,
            texts(&request),
            &[],
            micros(BASE_MS + 10_000),
        )
        .await;
    // The same objection/revision has one key; each viewer's read mark lives
    // on their own notification-preferences stream.
    assert_eq!(judgment_keys[0], judgment_keys[1]);
    for viewer in [B, OUTSIDER] {
        assert!(w.scope_kinds(viewer).await.is_empty(), "viewer {viewer}");
    }

    // Once the owner judged, only zed's request remains; a missing judgment
    // is no disagreement.
    w.at(BASE_MS + 20_000);
    let version = w.judge_scope(OWNER, 1, 2, Accept).await;
    assert_eq!(w.scope_kinds(OWNER).await, BTreeSet::new());
    assert_eq!(
        w.shows_scope(
            &[R],
            Category::DissentAndPremises,
            1,
            texts(&request),
            &[],
            micros(BASE_MS + 10_000),
        )
        .await,
        judgment_keys[1..]
    );

    // Zed rejects: the judgments differ, and every party who judged (the
    // objector included) has the unresolved item since the last judgment.
    w.at(BASE_MS + 30_000);
    let version = w.judge_scope(R, 1, version, Reject).await;
    let unresolved = scope_unresolved(1);
    let unresolved_keys = w
        .shows_scope(
            &[OWNER, R, B],
            Category::DissentAndPremises,
            1,
            texts(&unresolved),
            &[],
            micros(BASE_MS + 30_000),
        )
        .await;
    for viewer in [OWNER, R, B] {
        assert_eq!(
            w.scope_kinds(viewer).await,
            ["S2"].into(),
            "viewer {viewer}"
        );
    }
    assert!(w.scope_kinds(OUTSIDER).await.is_empty());
    assert!(unresolved_keys
        .iter()
        .all(|key| !judgment_keys.contains(key)));

    // Zed accepts after all: the acceptance relates the bystander (two topic
    // versions) and only the objector gets the result, linking to S-09 and
    // the decision.
    let before = w.topic_version().await;
    w.at(BASE_MS + 40_000);
    w.judge_scope(R, 1, version, Accept).await;
    assert_eq!(w.topic_version().await, before + 2);
    let accepted = [
        "Your participation objection 1 was accepted.".to_owned(),
        format!("You are a related member from Topic v{}. The decision now needs your agreement, and earlier statements no longer count.", before + 2),
        "Check your understanding and state your position on the decision.".into(),
    ];
    w.shows_scope(
        &[B],
        Category::ChangesAffectingMe,
        1,
        texts(&accepted),
        &[("Open decision and consensus", "decision")],
        micros(BASE_MS + 40_000),
    )
    .await;
    assert_eq!(w.scope_kinds(B).await, ["S3 accepted"].into());
    for viewer in [OWNER, R, OUTSIDER] {
        assert!(w.scope_kinds(viewer).await.is_empty(), "viewer {viewer}");
    }

    // Once the topic changes again the result leaves the list (the record
    // stays on S-09).
    w.relate(w.topic, OUTSIDER, "Joins the pilot").await;
    for viewer in [OWNER, R, B, OUTSIDER] {
        assert!(w.scope_kinds(viewer).await.is_empty(), "viewer {viewer}");
    }
}

#[tokio::test]
async fn a_rejected_objection_reaches_only_its_objector_until_a_new_objection() {
    use ideapot_application::ScopeJudgment::Reject;
    let w = World::new(4).await;
    let topic_version = w.topic_version().await;
    w.at(BASE_MS + 10_000);
    w.object(B).await;
    let mut version = 2;
    for judge in [OWNER, R] {
        version = w.judge_scope(judge, 1, version, Reject).await;
    }
    w.at(BASE_MS + 20_000);
    w.judge_scope(B, 1, version, Reject).await;
    assert_eq!(w.topic_version().await, topic_version);
    let rejected = [
        "Your participation objection 1 was rejected.",
        "Every required party rejected it; the participation scope is unchanged.",
        "Read the judgments and their reasons.",
    ];
    w.shows_scope(
        &[B],
        Category::ChangesAffectingMe,
        1,
        rejected,
        &[],
        micros(BASE_MS + 20_000),
    )
    .await;
    assert_eq!(w.scope_kinds(B).await, ["S3 rejected"].into());
    for viewer in [OWNER, R] {
        assert!(w.scope_kinds(viewer).await.is_empty(), "viewer {viewer}");
    }

    // A new objection replaces the result with the new judgment requests.
    w.at(BASE_MS + 30_000);
    assert_eq!(w.object(B).await, 2);
    assert!(w.scope_kinds(B).await.is_empty());
    w.shows_scope(
        &[OWNER, R],
        Category::DissentAndPremises,
        2,
        texts(&scope_judgment_request(2)),
        &[],
        micros(BASE_MS + 30_000),
    )
    .await;
}

#[tokio::test]
async fn removing_a_dissenting_party_never_decides_an_objection_or_makes_a_result() {
    use ideapot_application::ScopeJudgment::{Accept, Reject};
    let w = World::new(4).await;
    w.object(B).await;
    let version = w.judge_scope(OWNER, 1, 2, Accept).await;
    w.judge_scope(R, 1, version, Reject).await;
    for viewer in [OWNER, R, B] {
        assert_eq!(
            w.scope_kinds(viewer).await,
            ["S2"].into(),
            "viewer {viewer}"
        );
    }
    // Everyone left accepts, but parties changed is no disagreement, no
    // request (both judged) and no result: the scope is unchanged.
    let topic_version = w.topic_version().await;
    w.member(w.topic, R, MembershipAction::Remove).await;
    assert_eq!(w.topic_version().await, topic_version + 1);
    for viewer in [OWNER, B] {
        assert!(w.scope_kinds(viewer).await.is_empty(), "viewer {viewer}");
    }
}
