// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The progress stream of every other AI job at the server-function boundary
//! (14.2): a summary (`generate_sharing_summary`), a breadth and depth check
//! (`check_topic_breadth_depth`) and a wording suggestion
//! (`suggest_wording_clarification`) each send their stages to the requester
//! only, in order, carrying codes and whole seconds only; every refusal
//! before authorization is one `Completed` with no stage, the refusals a
//! screen tells apart by sentence included; a requester who loses access
//! gets no further stage, while a check or read-back that fails as a storage
//! error leaves the outcome unknown and the same command replays it; the
//! job's task outlives its response; and progress writes nothing. The
//! private question's own stream has its own test binary (14.1).
//!
//! The application state is one per test binary, so the tests share one
//! world, run one at a time, and each opens its own topics.
#![cfg(feature = "server")]
mod support {
    pub mod job;
}
use async_trait::async_trait;
use dioxus::fullstack::ByteStream;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        relation_fixture::relate_member as relate,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    agreement::{read_topic_agreement_reflected, submit_agreement},
    app_state::{init_app_state, AppState},
    routes::{
        answer_automatic_question_job, ask_topic_ai, check_topic_breadth_depth,
        open_topic_ai_session, propose_automatic_questions_job, propose_claim_draft_job,
    },
    sharing::generate_sharing_summary,
    wording_clarification::suggest_wording_clarification,
    workbench::submit_workbench,
};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    encode_frame, AiSessionWire, AnswerAutomaticQuestionWire, AreaImportanceWire,
    AskTopicAiRequestWire, BreadthDepthCheckRequestWire, CheckAreaRequestWire,
    ClaimDraftRequestWire, JobFailureWire, JobKindWire, JobOutcomeWire, MaterialCitationWire,
    ProgressDecoder, ProgressFrameWire, ProgressStageWire, ReflectedReadWire,
    StartAutomaticQuestionsWire, WordingClarificationRequestWire, WorkbenchActionWire,
    WorkbenchCommandWire, PROGRESS_MAGIC, WIRE_SCHEMA_VERSION,
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::{Mutex, Notify, OnceCell};

const OWNER: Uuid = Uuid::from_u128(1);
const MEMBER: Uuid = Uuid::from_u128(2);
const CONSULTANT: Uuid = Uuid::from_u128(3);
/// A job whose data holds this fails as unavailable (a private question
/// never does, so a summary's Q&A can carry it).
const FAILING: &str = "Failing model sentinel";
/// A start (one call) and an answer that opens a scope (a review, a context
/// check and the next question) fit one session.
const QUESTION_LIMIT: u32 = 8;
/// An answer holding this marker makes the model's answer review leave one
/// scope open, so the pipeline runs the context check.
const OPEN_SCOPE: &str = "[ip-test:open-scope]";
const BUDGET: u32 = 1500;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

struct Model;

#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        if request.purpose != "private-question" && request.data.contains(FAILING) {
            return Err(ModelError::Unavailable);
        }
        let check = request.purpose == BREADTH_DEPTH_CHECK_PURPOSE;
        let wording = request.purpose == WORDING_CLARIFICATION_PURPOSE;
        let claim_draft = (request.purpose == CLAIM_DRAFT_PROPOSAL_PURPOSE)
            .then(|| claim_source(&request.data))
            .flatten();
        Ok(ModelAnswer {
            evidence: vec!["Answer sentinel".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage: if check {
                vec![CoverageFinding {
                    requested_area: None,
                    label: "Operating cost".into(),
                    level: CoverageLevel::Missing,
                    note: "No accessible record covers operating cost.".into(),
                }]
            } else {
                Vec::new()
            },
            key_questions: Vec::new(),
            clarification: wording.then(|| WordingClarificationProposal {
                wording: "Clarified wording sentinel".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                change_points: vec![MeaningChangePoint {
                    field: ClarifiedField::Wording,
                    point: "Change point sentinel".into(),
                }],
            }),
            claim_draft: claim_draft.map(|source| ClaimDraftModelProposal {
                body: "Claim draft sentinel".into(),
                citations: vec![ClaimDraftModelCitation {
                    source: 1,
                    excerpt: source,
                }],
            }),
            automatic_question: (request.purpose == "automatic-question").then(|| {
                AutomaticModelQuestion {
                    question: "Automatic question sentinel?".into(),
                    reason: "Automatic reason sentinel".into(),
                    sufficient_evidence: Vec::new(),
                }
            }),
            automatic_review: (request.purpose == "automatic-answer-review").then(|| {
                AutomaticAnswerReview {
                    settled: vec!["Settled sentinel".into()],
                    open: if request.data.contains(OPEN_SCOPE) {
                        vec!["Open scope sentinel".into()]
                    } else {
                        Vec::new()
                    },
                }
            }),
            automatic_context_check: (request.purpose == "automatic-context-check").then(|| {
                AutomaticContextCheck {
                    findings: vec!["Finding sentinel".into()],
                }
            }),
            expert_suggestion: None,
        })
    }
}

/// The first claim source's body in a claim draft data: the bytes its frame
/// header (`Claim source 1 (<n> bytes):`) counts.
fn claim_source(data: &str) -> Option<String> {
    let header = data.split_once("Claim source 1 (")?.1;
    let (count, rest) = header.split_once(" bytes):\n")?;
    let count = count.parse::<usize>().ok()?;
    String::from_utf8(rest.as_bytes().get(..count)?.to_vec()).ok()
}

/// What the stage hook does for one job, keyed by the job's probe.
#[derive(Clone)]
enum Pace {
    /// Moves the clock on by this many milliseconds after each stage.
    Advance(i64),
    /// The topic owner removes the requester after context assembly.
    RemoveAfterContext { topic: Uuid, member: Uuid },
    /// Context assembly waits until the test releases it.
    HoldAfterContext { release: Arc<Notify> },
    /// The next access check after this stage fails as a storage error.
    FailAccessAfter(ProgressStageWire),
}

/// The application state's access reads: the store's, except that the next
/// check can be made to fail once as a storage error.
struct FlakyAccess {
    store: Arc<MemoryCommitPort>,
    failing: AtomicBool,
}

impl FlakyAccess {
    fn fail_next(&self) {
        self.failing.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl AccessReadPort for FlakyAccess {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        if self.failing.swap(false, Ordering::SeqCst) {
            return Err(PortError::Unavailable("access_store_down".into()));
        }
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// The application state's stage hook, paced per probe; it also records
/// every job and probe it is handed.
struct Hook {
    store: Arc<MemoryCommitPort>,
    access: Arc<FlakyAccess>,
    clock: Arc<FakeClock>,
    ids: FakeId,
    paces: std::sync::Mutex<HashMap<String, Pace>>,
    seen: std::sync::Mutex<Vec<(JobKindWire, String)>>,
}

impl Hook {
    fn pace(&self, probe: &str, pace: Pace) {
        self.paces
            .lock()
            .expect("paces")
            .insert(probe.to_owned(), pace);
    }

    fn seen(&self) -> Vec<(JobKindWire, String)> {
        self.seen.lock().expect("seen").clone()
    }
}

#[async_trait]
impl StageHook for Hook {
    async fn after_stage(&self, job: JobKindWire, stage: ProgressStageWire, probe: &str) {
        self.seen
            .lock()
            .expect("seen")
            .push((job, probe.to_owned()));
        let pace = self.paces.lock().expect("paces").get(probe).cloned();
        match pace {
            Some(Pace::Advance(millis)) => self.clock.set_time(self.clock.now_millis() + millis),
            Some(Pace::RemoveAfterContext { topic, member })
                if stage == ProgressStageWire::ContextAssembly =>
            {
                handle_membership(
                    self.store.as_ref(),
                    self.store.clone(),
                    &self.ids,
                    self.clock.as_ref(),
                    &actor(OWNER),
                    MembershipRequest {
                        command_id: Uuid::now_v7(),
                        topic_id: topic,
                        member_id: member,
                        action: MembershipAction::Remove,
                    },
                )
                .await
                .expect("removal");
            }
            Some(Pace::HoldAfterContext { release })
                if stage == ProgressStageWire::ContextAssembly =>
            {
                release.notified().await;
            }
            Some(Pace::FailAccessAfter(after)) if stage == after => self.access.fail_next(),
            _ => {}
        }
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    clock: Arc<FakeClock>,
    ids: FakeId,
    hook: Arc<Hook>,
    rings: Arc<AtomicUsize>,
}

static WORLD: OnceCell<World> = OnceCell::const_new();
static SERIAL: Mutex<()> = Mutex::const_new(());

async fn world() -> &'static World {
    WORLD
        .get_or_init(|| async {
            let store = Arc::new(MemoryCommitPort::default());
            for (id, handle) in [(OWNER, "junho"), (MEMBER, "jimin"), (CONSULTANT, "minseo")] {
                store.set_handle(id, handle);
            }
            let clock = Arc::new(FakeClock::new(1_700_000_000_000));
            let access = Arc::new(FlakyAccess {
                store: store.clone(),
                failing: AtomicBool::new(false),
            });
            let hook = Arc::new(Hook {
                store: store.clone(),
                access: access.clone(),
                clock: clock.clone(),
                ids: FakeId::new(50_000, 500_000),
                paces: Default::default(),
                seen: Default::default(),
            });
            let rings = Arc::new(AtomicUsize::new(0));
            let doorbell = rings.clone();
            let (writer, ledger) = make_in_memory_ledger();
            init_app_state(AppState {
                ledger_writer: Box::new(writer),
                ledger_reader: Box::new(ledger),
                renderer: Box::new(StubContentRenderPort::new()),
                acquisition: Box::new(AcquisitionStub::with_error(
                    ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                        "unused".into(),
                    ),
                )),
                id_port: Box::new(FakeId::new(10_000, 100_000)),
                clock_port: clock.clone(),
                identity: Box::new(RequestIdentity),
                cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
                topic_commit: Some(store.clone()),
                topic_content: Some(store.clone()),
                blob_store: Some(Arc::new(MemoryBlobStore::new())),
                topic_access: Some(access),
                topic_list: None,
                workbench_read: Some(store.clone()),
                data_processing_read: None,
                ai_session_read: Some(store.clone()),
                ai_model: Some(Arc::new(Model)),
                ai_model_id: Some("test-model".into()),
                ai_question_limit: Some(QUESTION_LIMIT),
                ai_context_input_budget: Some(BUDGET),
                ai_stage_hook: Some(hook.clone()),
                durable_doorbell: Arc::new(move |_| {
                    doorbell.fetch_add(1, Ordering::SeqCst);
                }),
                extraction: Some(Arc::new(StubExtractionPort::new())),
                connector: None,
            });
            World {
                store,
                clock,
                ids: FakeId::new(100, 1000),
                hook,
                rings,
            }
        })
        .await
}

/// A topic of the owner titled `title`, with `members` admitted.
async fn topic(w: &World, title: &str, members: &[Uuid]) -> Uuid {
    let topic = handle_open_topic(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: title.into(),
            purpose: "Decide the pilot".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member in members {
        handle_membership(
            w.store.as_ref(),
            w.store.clone(),
            &w.ids,
            w.clock.as_ref(),
            &actor(OWNER),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: *member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("membership");
    }
    topic
}

/// Approves each of `topics`; one topic's approval is its own and leaves the others as they were.
async fn approve(w: &World, topics: Vec<Uuid>) {
    approve_data_processing(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: Default::default(),
            approved_topic_ids: topics,
            approver_id: OWNER,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
}

/// Withdraws `topic`'s own approval and no other.
async fn revoke(w: &World, topic: Uuid) {
    revoke_data_processing(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        RevokeDataProcessingApproval {
            topic_id: topic,
            provider: "openai".into(),
            purpose: "demo".into(),
            revoked_by: OWNER,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("withdrawal");
}

/// `who`'s own session on `topic`, opened or read again.
async fn session(who: Uuid, topic: Uuid) -> AiSessionWire {
    with_request_principal(Some(actor(who)), open_topic_ai_session(topic.to_string()))
        .await
        .expect("session")
}

/// The session after `who` asked `question` on it.
async fn ask(who: Uuid, session_id: &str, question: &str) -> AiSessionWire {
    support::job::answered(
        with_request_principal(
            Some(actor(who)),
            ask_topic_ai(AskTopicAiRequestWire {
                session_id: session_id.to_owned(),
                command_id: Uuid::now_v7().to_string(),
                question: question.to_owned(),
                objection_id: None,
                facilitation_mode: None,
            }),
        )
        .await
        .expect("a stream"),
    )
    .await
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Summary,
    Check,
    Wording,
    ClaimDraft,
    Automatic,
}

const KINDS: [Kind; 5] = [
    Kind::Summary,
    Kind::Check,
    Kind::Wording,
    Kind::ClaimDraft,
    Kind::Automatic,
];

impl Kind {
    fn wire(self) -> JobKindWire {
        match self {
            Self::Summary => JobKindWire::ShareSummary,
            Self::Check => JobKindWire::BreadthDepthCheck,
            Self::Wording => JobKindWire::WordingClarification,
            Self::ClaimDraft => JobKindWire::ClaimDraftProposal,
            Self::Automatic => JobKindWire::AutomaticQuestions,
        }
    }

    /// The job's code in a `Progress` frame's JSON.
    fn code(self) -> &'static str {
        match self {
            Self::Summary => "ShareSummary",
            Self::Check => "BreadthDepthCheck",
            Self::Wording => "WordingClarification",
            Self::ClaimDraft => "ClaimDraftProposal",
            Self::Automatic => "AutomaticQuestions",
        }
    }

    /// How many results of this job `session` holds.
    fn recorded(self, session: &AiSessionWire) -> usize {
        match self {
            Self::Summary => session.summaries.len(),
            Self::Check => session.breadth_depth_checks.len(),
            Self::Wording => session.wording_clarifications.len(),
            Self::ClaimDraft => session.claim_drafts.len(),
            Self::Automatic => session
                .automatic_runs
                .iter()
                .map(|run| run.questions.len())
                .sum(),
        }
    }

    /// A topic titled `text` (the wording suggestion's probe) with `members`
    /// and, for a wording suggestion, the requester related.
    async fn topic(self, w: &World, text: &str, members: &[Uuid]) -> Uuid {
        let topic = topic(w, text, members).await;
        if self == Self::Wording {
            relate(w.store.as_ref(), OWNER, topic, OWNER).await;
            for member in members {
                relate(w.store.as_ref(), OWNER, topic, *member).await;
            }
        }
        topic
    }
}

/// One job of `who` on `topic`, ready to send: `text` is the requester's own
/// words that the job's probe carries — the summary's chosen question
/// (asked here), the check's area name, or the wording suggestion's topic
/// title (and its decision wording, proposed here).
struct Prepared {
    kind: Kind,
    who: Uuid,
    topic: Uuid,
    session_id: String,
    text: String,
    turn_id: String,
    versions: (u64, u64),
    materials: Vec<MaterialCitationWire>,
}

impl Prepared {
    async fn new(kind: Kind, who: Uuid, topic: Uuid, text: &str) -> Self {
        let opened = session(who, topic).await;
        let mut turn_id = String::new();
        let mut versions = (0, 0);
        let mut materials = Vec::new();
        match kind {
            Kind::Summary => {
                let asked = ask(who, &opened.session_id, text).await;
                turn_id = asked.turns.last().expect("the chosen Q&A").turn_id.clone();
            }
            Kind::Check | Kind::Automatic => {}
            Kind::ClaimDraft => {
                // The requester's own material, whose body is `text`: a
                // private draft source the requester may read.
                let material = with_request_principal(
                    Some(actor(who)),
                    submit_workbench(WorkbenchCommandWire {
                        command_id: Uuid::now_v7(),
                        topic_id: topic,
                        action: WorkbenchActionWire::RegisterMaterial {
                            filename: "source.md".into(),
                            title: "Claim draft source".into(),
                            body: text.into(),
                            audience: "Only me".into(),
                            original_location: None,
                            source_revision: None,
                            authored_at_micros: None,
                            attachment: None,
                            interpretation: None,
                            position: None,
                            offline: None,
                        },
                    }),
                )
                .await
                .expect("draft source")
                .target_id;
                materials = vec![MaterialCitationWire {
                    material_id: material,
                    version: 1,
                }];
            }
            Kind::Wording => {
                // One decision per topic: the first job proposes it, a later
                // one on the same topic requests on it as it stands.
                versions = decision_version(who, topic).await;
                if versions.1 == 0 {
                    with_request_principal(
                        Some(actor(who)),
                        submit_agreement(AgreementCommandWire {
                            command_id: Uuid::now_v7(),
                            topic_id: topic,
                            action: AgreementActionWire::ProposeDecision {
                                topic_version: versions.0,
                                wording: text.into(),
                                conditions: String::new(),
                                uncertainty: String::new(),
                                premises: Vec::new(),
                            },
                        }),
                    )
                    .await
                    .expect("decision");
                    versions = decision_version(who, topic).await;
                }
            }
        }
        Self {
            kind,
            who,
            topic,
            session_id: opened.session_id,
            text: text.to_owned(),
            turn_id,
            versions,
            materials,
        }
    }

    /// The job's response stream for `command_id`.
    async fn send(&self, command_id: Uuid) -> ByteStream {
        let command_id = command_id.to_string();
        let principal = Some(actor(self.who));
        let stream = match self.kind {
            Kind::Summary => {
                with_request_principal(
                    principal,
                    generate_sharing_summary(
                        self.session_id.clone(),
                        command_id,
                        vec![self.turn_id.clone()],
                        Vec::new(),
                    ),
                )
                .await
            }
            Kind::Check => {
                with_request_principal(
                    principal,
                    check_topic_breadth_depth(BreadthDepthCheckRequestWire {
                        session_id: self.session_id.clone(),
                        command_id,
                        areas: vec![CheckAreaRequestWire {
                            label: self.text.clone(),
                            importance: AreaImportanceWire::High,
                        }],
                    }),
                )
                .await
            }
            Kind::Wording => {
                with_request_principal(
                    principal,
                    suggest_wording_clarification(WordingClarificationRequestWire {
                        session_id: self.session_id.clone(),
                        command_id,
                        topic_version: self.versions.0,
                        wording_version: self.versions.1,
                    }),
                )
                .await
            }
            Kind::ClaimDraft => {
                with_request_principal(
                    principal,
                    propose_claim_draft_job(ClaimDraftRequestWire {
                        session_id: Uuid::parse_str(&self.session_id).expect("session id"),
                        command_id: Uuid::parse_str(&command_id).expect("command id"),
                        materials: self.materials.clone(),
                    }),
                )
                .await
            }
            Kind::Automatic => {
                with_request_principal(
                    principal,
                    propose_automatic_questions_job(StartAutomaticQuestionsWire {
                        session_id: Uuid::parse_str(&self.session_id).expect("session id"),
                        command_id: Uuid::parse_str(&command_id).expect("command id"),
                    }),
                )
                .await
            }
        };
        stream.expect("a stream, refusals included")
    }

    /// The job's whole response body for `command_id`.
    async fn run(&self, command_id: Uuid) -> Vec<u8> {
        support::job::body(self.send(command_id).await).await
    }

    /// The same job straight through the application, without progress.
    async fn without_progress(&self, w: &World, ids: &FakeId) {
        let model = Model;
        let ports = AiSessionModelPorts {
            commit: w.store.as_ref(),
            reader: w.store.as_ref(),
            workbench: w.store.as_ref(),
            content: w.store.as_ref(),
            model: &model,
            ids,
            clock: w.clock.as_ref(),
        };
        let principal = actor(self.who);
        let session_id = Uuid::parse_str(&self.session_id).expect("session id");
        let command_id = Uuid::now_v7();
        let result = match self.kind {
            Kind::Summary => {
                compose_summary(
                    &ports,
                    &principal,
                    ComposeSummaryRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id,
                        command_id,
                        turn_ids: vec![Uuid::parse_str(&self.turn_id).expect("turn id")],
                        material_ids: Vec::new(),
                        model_id: "test-model",
                        input_budget: Some(BUDGET),
                    },
                )
                .await
            }
            Kind::Check => {
                check_breadth_depth(
                    &ports,
                    &principal,
                    CheckBreadthDepthRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id,
                        command_id,
                        areas: vec![CheckArea {
                            label: self.text.clone(),
                            importance: AreaImportance::High,
                        }],
                        model_id: "test-model",
                        input_budget: Some(BUDGET),
                    },
                )
                .await
            }
            Kind::Wording => {
                ideapot_application::suggest_wording_clarification(
                    &ports,
                    &principal,
                    SuggestWordingClarificationRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id,
                        command_id,
                        topic_version: self.versions.0,
                        wording_version: self.versions.1,
                        model_id: "test-model",
                        input_budget: Some(BUDGET),
                    },
                )
                .await
            }
            Kind::ClaimDraft => {
                suggest_claim_draft_with_progress(
                    &ports,
                    &principal,
                    SuggestClaimDraftRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id,
                        command_id,
                        materials: self.materials.clone(),
                        model_id: "test-model",
                        input_budget: Some(BUDGET),
                    },
                    &NoProgress,
                )
                .await
            }
            Kind::Automatic => {
                let (_writer, ledger) = make_in_memory_ledger();
                ideapot_application::services::automatic_questions::start_automatic_questions_with_progress(
                    &ideapot_application::services::automatic_questions::AutomaticQuestionPorts {
                        model: ports,
                        ledger: &ledger,
                    },
                    &principal,
                    ideapot_application::services::automatic_questions::StartAutomaticQuestionsRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id,
                        command_id,
                        model_id: "test-model",
                        input_budget: Some(BUDGET),
                    },
                    &NoProgress,
                )
                .await
            }
        };
        result.expect("recorded without progress");
    }

    async fn reopened(&self) -> AiSessionWire {
        session(self.who, self.topic).await
    }

    /// The session once the job's task recorded its result.
    async fn landed(&self, before: &AiSessionWire) -> AiSessionWire {
        let mut reopened = self.reopened().await;
        for _ in 0..500 {
            if self.kind.recorded(&reopened) > self.kind.recorded(before) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            reopened = self.reopened().await;
        }
        reopened
    }
}

/// The topic version and current wording version `who` reads on S-08.
async fn decision_version(who: Uuid, topic: Uuid) -> (u64, u64) {
    let read = with_request_principal(
        Some(actor(who)),
        read_topic_agreement_reflected(topic.to_string(), None),
    )
    .await
    .expect("agreement view");
    let ReflectedReadWire::Ready { value, .. } = read else {
        panic!("a read without a minimum is ready");
    };
    (
        value.topic_version,
        value
            .decision
            .as_ref()
            .map_or(0, |decision| decision.wording_version),
    )
}

/// The stages and elapsed seconds of the `Progress` frames, in order.
fn stages(frames: &[ProgressFrameWire]) -> Vec<(ProgressStageWire, u32)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            ProgressFrameWire::Progress {
                stage, elapsed_s, ..
            } => Some((*stage, *elapsed_s)),
            _ => None,
        })
        .collect()
}

/// The job, stage and elapsed seconds of the `Progress` frames, in order.
fn progress(frames: &[ProgressFrameWire]) -> Vec<(JobKindWire, ProgressStageWire, u32)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            ProgressFrameWire::Progress {
                job,
                stage,
                elapsed_s,
                ..
            } => Some((*job, *stage, *elapsed_s)),
            _ => None,
        })
        .collect()
}

fn outcome(frames: &[ProgressFrameWire]) -> &JobOutcomeWire {
    match frames.last() {
        Some(ProgressFrameWire::Completed { outcome, .. }) => outcome,
        other => panic!("no outcome: {other:?}"),
    }
}

/// The body of a stream that is exactly one refusal.
fn refusal(code: JobFailureWire) -> Vec<u8> {
    let mut body = PROGRESS_MAGIC.to_vec();
    body.extend(
        encode_frame(&ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome: JobOutcomeWire::Refused(code),
        })
        .expect("frame"),
    );
    body
}

/// The JSON of each frame, split by its length prefix.
fn raw_frames(body: &[u8]) -> Vec<&[u8]> {
    let mut rest = &body[PROGRESS_MAGIC.len()..];
    let mut frames = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let length = usize::try_from(u32::from_be_bytes(*length)).expect("length");
        let (frame, tail) = tail.split_at(length);
        frames.push(frame);
        rest = tail;
    }
    frames
}

/// Exactly the keys of a `Progress` frame; any other key fails to decode.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressKeys {
    schema_version: u32,
    frame: String,
    job: String,
    stage: String,
    elapsed_s: u32,
}

/// Whether `text` holds a UUID-shaped run (8-4-4-4-12 hex digits).
fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

#[tokio::test]
async fn stages_reach_only_the_requester_in_order() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} stage order sentinel");
        let topic = kind.topic(w, &text, &[MEMBER]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, OWNER, topic, &text).await;
        let before = job.reopened().await;
        w.hook.pace(&text, Pace::Advance(1_500));
        let rings = w.rings.load(Ordering::SeqCst);

        let body = job.run(Uuid::now_v7()).await;
        let frames = support::job::frames(&body);
        assert_eq!(
            progress(&frames),
            [
                (kind.wire(), ProgressStageWire::ContextAssembly, 0),
                (kind.wire(), ProgressStageWire::ModelWait, 1),
                (kind.wire(), ProgressStageWire::Recording, 3),
            ],
            "{kind:?}"
        );
        let JobOutcomeWire::Answered { session: answered } = outcome(&frames) else {
            panic!("{kind:?} answered: {frames:?}");
        };
        assert_eq!(
            kind.recorded(answered),
            kind.recorded(&before) + 1,
            "{kind:?}"
        );
        assert_eq!(answered.remaining, before.remaining - 1, "{kind:?}");

        // A `Progress` frame is codes and whole seconds only: exactly its
        // keys, no text of the job, no identifier.
        let raw = raw_frames(&body);
        assert_eq!(raw.len(), frames.len());
        let coded: Vec<(String, u32)> = raw[..raw.len() - 1]
            .iter()
            .map(|frame| {
                let json = std::str::from_utf8(frame).expect("UTF-8 JSON");
                assert!(!json.contains(&text), "{kind:?}: {json}");
                assert!(!json.contains("sentinel"), "{kind:?}: {json}");
                assert!(!has_uuid(json), "{kind:?}: {json}");
                let keys: ProgressKeys = serde_json::from_str(json).expect("exactly the keys");
                assert_eq!(
                    (keys.schema_version, keys.frame.as_str(), keys.job.as_str()),
                    (WIRE_SCHEMA_VERSION, "Progress", kind.code()),
                );
                (keys.stage, keys.elapsed_s)
            })
            .collect();
        assert_eq!(
            coded,
            [
                ("ContextAssembly".to_owned(), 0),
                ("ModelWait".to_owned(), 1),
                ("Recording".to_owned(), 3),
            ],
            "{kind:?}"
        );
        // The hook was handed the job's own kind and the requester's words.
        assert!(
            w.hook.seen().contains(&(kind.wire(), text.clone())),
            "{kind:?}: {:?}",
            w.hook.seen()
        );
        // Regression guard: the sink rings no doorbell for the progress. The
        // count watches `durable_doorbell`, the change feed's trigger, so it
        // fails if a doorbell call is added to the sink; it does not observe
        // the SSE stream.
        assert_eq!(w.rings.load(Ordering::SeqCst), rings, "{kind:?}");
    }
}

#[tokio::test]
async fn missing_and_foreign_sessions_get_the_same_refusal_before_any_stage() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} foreign sentinel");
        let topic = kind.topic(w, &text, &[MEMBER]).await;
        approve(w, vec![topic]).await;
        let own = Prepared::new(kind, OWNER, topic, &text).await;
        let foreign = Prepared::new(kind, MEMBER, topic, &text).await;
        let events = w.store.event_count();

        // The owner sends the member's session id; then a random one.
        let stolen = Prepared {
            who: OWNER,
            session_id: foreign.session_id.clone(),
            ..own
        };
        let foreign_body = stolen.run(Uuid::now_v7()).await;
        let missing = Prepared {
            session_id: Uuid::now_v7().to_string(),
            ..stolen
        };
        let missing_body = missing.run(Uuid::now_v7()).await;
        assert_eq!(
            missing_body, foreign_body,
            "{kind:?}: the two refusals are byte for byte the same"
        );
        assert_eq!(missing_body, refusal(JobFailureWire::NotFound), "{kind:?}");
        assert_eq!(w.store.event_count(), events, "{kind:?}");
    }
}

#[tokio::test]
async fn budget_and_approval_refusals_send_no_progress() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let spent_text = format!("{kind:?} spent sentinel");
        let unapproved_text = format!("{kind:?} unapproved sentinel");
        let spent = kind.topic(w, &spent_text, &[]).await;
        let unapproved = kind.topic(w, &unapproved_text, &[]).await;
        approve(w, vec![spent, unapproved]).await;
        let spent_job = Prepared::new(kind, OWNER, spent, &spent_text).await;
        let unapproved_job = Prepared::new(kind, OWNER, unapproved, &unapproved_text).await;
        let mut left = spent_job.reopened().await;
        while left.remaining > 0 {
            left = ask(OWNER, &spent_job.session_id, "Spending sentinel").await;
        }
        // The second topic's approval is withdrawn; the first topic's stays.
        revoke(w, unapproved).await;
        let events = w.store.event_count();

        assert_eq!(
            spent_job.run(Uuid::now_v7()).await,
            refusal(JobFailureWire::BudgetExhausted),
            "{kind:?}"
        );
        assert_eq!(
            unapproved_job.run(Uuid::now_v7()).await,
            refusal(JobFailureWire::Denied),
            "{kind:?}"
        );
        assert_eq!(w.store.event_count(), events, "{kind:?}");
    }
}

#[tokio::test]
async fn access_lost_mid_run_stops_further_stages() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} access loss sentinel");
        let topic = kind.topic(w, &text, &[MEMBER]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, MEMBER, topic, &text).await;
        w.hook.pace(
            &text,
            Pace::RemoveAfterContext {
                topic,
                member: MEMBER,
            },
        );
        let events = w.store.event_count();

        let body = job.run(Uuid::now_v7()).await;
        let frames = support::job::frames(&body);
        assert_eq!(
            stages(&frames),
            [(ProgressStageWire::ContextAssembly, 0)],
            "{kind:?}"
        );
        assert_eq!(
            outcome(&frames),
            &JobOutcomeWire::Refused(JobFailureWire::NotFound),
            "{kind:?}"
        );
        // Only the removal was recorded; the job committed nothing.
        assert_eq!(w.store.event_count(), events + 1, "{kind:?}");
    }
}

#[tokio::test]
async fn dropping_the_stream_does_not_cancel_the_commit() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} dropped stream sentinel");
        let topic = kind.topic(w, &text, &[]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, OWNER, topic, &text).await;
        let before = job.reopened().await;
        let release = Arc::new(Notify::new());
        w.hook.pace(
            &text,
            Pace::HoldAfterContext {
                release: release.clone(),
            },
        );
        let command_id = Uuid::now_v7();

        // Read up to the first stage, then leave.
        let mut stream = job.send(command_id).await;
        let mut decoder = ProgressDecoder::new();
        let mut first = Vec::new();
        while first.is_empty() {
            let chunk = stream
                .next()
                .await
                .expect("the first stage")
                .expect("chunk");
            first = decoder.push(&chunk).expect("frames");
        }
        assert_eq!(
            stages(&first),
            [(ProgressStageWire::ContextAssembly, 0)],
            "{kind:?}"
        );
        drop(stream);
        release.notify_one();

        // The job still lands: one result, one question spent.
        let reopened = job.landed(&before).await;
        assert_eq!(
            kind.recorded(&reopened),
            kind.recorded(&before) + 1,
            "{kind:?} committed"
        );
        assert_eq!(reopened.remaining, before.remaining - 1, "{kind:?}");

        // The same command again replays the result without any stage.
        let body = job.run(command_id).await;
        let frames = support::job::frames(&body);
        assert!(stages(&frames).is_empty(), "{kind:?}: {frames:?}");
        let JobOutcomeWire::Answered { session: replayed } = outcome(&frames) else {
            panic!("{kind:?} answered: {frames:?}");
        };
        assert_eq!(
            kind.recorded(replayed),
            kind.recorded(&reopened),
            "{kind:?}"
        );
        assert_eq!(replayed.remaining, reopened.remaining, "{kind:?}");
    }
}

/// A job whose stream ended without `Completed` (its outcome unknown to the
/// requester) at `expected`: it was still recorded exactly once, and the
/// same command sent again replays that result with no stage.
async fn unknown_then_replayed(job: &Prepared, expected: &[(ProgressStageWire, u32)]) {
    let kind = job.kind;
    let before = job.reopened().await;
    let command_id = Uuid::now_v7();
    let body = job.run(command_id).await;
    assert!(body.starts_with(&PROGRESS_MAGIC), "a progress stream");
    let frames = ProgressDecoder::new()
        .push(&body)
        .expect("well-formed frames");
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, ProgressFrameWire::Completed { .. })),
        "{kind:?} no outcome: {frames:?}"
    );
    assert_eq!(stages(&frames), expected, "{kind:?}");

    // The job's task went on after its stream closed.
    let reopened = job.landed(&before).await;
    assert_eq!(
        kind.recorded(&reopened),
        kind.recorded(&before) + 1,
        "{kind:?} committed"
    );
    assert_eq!(reopened.remaining, before.remaining - 1, "{kind:?}");

    let body = job.run(command_id).await;
    let frames = support::job::frames(&body);
    assert!(stages(&frames).is_empty(), "{kind:?}: {frames:?}");
    let JobOutcomeWire::Answered { session: replayed } = outcome(&frames) else {
        panic!("{kind:?} answered: {frames:?}");
    };
    assert_eq!(
        kind.recorded(replayed),
        kind.recorded(&reopened),
        "{kind:?}"
    );
    let after = job.reopened().await;
    assert_eq!(
        kind.recorded(&after),
        kind.recorded(&before) + 1,
        "{kind:?} recorded exactly once"
    );
    assert_eq!(
        after.remaining,
        before.remaining - 1,
        "{kind:?} charged exactly once"
    );
}

/// An access check that fails as a storage error says nothing about access:
/// the stream ends without `Completed` (never "nothing was used") while the
/// job goes on and is recorded.
#[tokio::test]
async fn an_access_check_that_fails_mid_run_leaves_the_outcome_unknown() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} access storage failure sentinel");
        let topic = kind.topic(w, &text, &[]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, OWNER, topic, &text).await;
        w.hook.pace(
            &text,
            Pace::FailAccessAfter(ProgressStageWire::ContextAssembly),
        );
        unknown_then_replayed(&job, &[(ProgressStageWire::ContextAssembly, 0)]).await;
    }
}

/// A recorded job whose session fails to be read back (here its access
/// check, as a storage error) is an unknown outcome, not a refusal.
#[tokio::test]
async fn a_recorded_job_whose_session_cannot_be_read_back_is_an_unknown_outcome() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} read back failure sentinel");
        let topic = kind.topic(w, &text, &[]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, OWNER, topic, &text).await;
        w.hook
            .pace(&text, Pace::FailAccessAfter(ProgressStageWire::Recording));
        unknown_then_replayed(
            &job,
            &[
                (ProgressStageWire::ContextAssembly, 0),
                (ProgressStageWire::ModelWait, 0),
                (ProgressStageWire::Recording, 0),
            ],
        )
        .await;
    }
}

#[tokio::test]
async fn a_provider_failure_after_admission_completes_as_call_unavailable_with_one_debit() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let text = format!("{kind:?} {FAILING}");
        let topic = kind.topic(w, &text, &[]).await;
        approve(w, vec![topic]).await;
        let job = Prepared::new(kind, OWNER, topic, &text).await;
        let before = job.reopened().await;
        let events = w.store.event_count();

        let body = job.run(Uuid::now_v7()).await;
        let frames = support::job::frames(&body);
        assert_eq!(
            stages(&frames),
            [
                (ProgressStageWire::ContextAssembly, 0),
                (ProgressStageWire::ModelWait, 0),
            ],
            "{kind:?}"
        );
        // The call was admitted and charged, then the provider failed: the
        // outcome says so (never a free "AI unavailable" retry), nothing but
        // the debit is recorded, and no result is.
        assert_eq!(
            outcome(&frames),
            &JobOutcomeWire::Refused(JobFailureWire::CallUnavailable),
            "{kind:?}"
        );
        assert!(w.store.event_count() > events, "{kind:?} debit recorded");
        let reopened = job.reopened().await;
        assert_eq!(kind.recorded(&reopened), kind.recorded(&before), "{kind:?}");
        assert_eq!(reopened.remaining, before.remaining - 1, "{kind:?}");
    }
}

/// The ledger count compares each streamed job with the same job run without
/// progress. The doorbell count is a regression guard against a doorbell
/// call added to the sink, not an observation of the SSE stream.
#[tokio::test]
async fn progress_adds_no_ledger_event_and_rings_no_doorbell() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let ids = FakeId::new(70_000, 700_000);
    for kind in KINDS {
        let quiet_text = format!("{kind:?} quiet ledger sentinel");
        let streamed_text = format!("{kind:?} streamed ledger sentinel");
        let quiet = kind.topic(w, &quiet_text, &[]).await;
        let streamed = kind.topic(w, &streamed_text, &[]).await;
        approve(w, vec![quiet, streamed]).await;
        let quiet_job = Prepared::new(kind, OWNER, quiet, &quiet_text).await;
        let streamed_job = Prepared::new(kind, OWNER, streamed, &streamed_text).await;
        let rings = w.rings.load(Ordering::SeqCst);

        let before = w.store.event_count();
        quiet_job.without_progress(w, &ids).await;
        let without_progress = w.store.event_count() - before;

        let before = w.store.event_count();
        let body = streamed_job.run(Uuid::now_v7()).await;
        let frames = support::job::frames(&body);
        assert_eq!(stages(&frames).len(), 3, "{kind:?}");
        assert!(
            matches!(outcome(&frames), JobOutcomeWire::Answered { .. }),
            "{kind:?}"
        );
        assert_eq!(w.store.event_count() - before, without_progress, "{kind:?}");
        assert_eq!(
            w.rings.load(Ordering::SeqCst),
            rings,
            "{kind:?}: the sink rang no doorbell"
        );
    }
}

#[tokio::test]
async fn hidden_materials_do_not_change_the_progress_frames() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    for kind in KINDS {
        let plain_text = format!("{kind:?} plain sentinel");
        let hidden_text = format!("{kind:?} hidden sentinel");
        let plain = kind.topic(w, &plain_text, &[CONSULTANT]).await;
        let hidden = kind.topic(w, &hidden_text, &[CONSULTANT]).await;
        approve(w, vec![plain, hidden]).await;
        // Only in the second topic: the consultant's own material and a claim
        // citing it, neither of which the owner may see.
        let material = with_request_principal(
            Some(actor(CONSULTANT)),
            submit_workbench(WorkbenchCommandWire {
                command_id: Uuid::now_v7(),
                topic_id: hidden,
                action: WorkbenchActionWire::RegisterMaterial {
                    filename: "note.md".into(),
                    title: "Hidden consultant note".into(),
                    body: "Hidden consultant body".into(),
                    audience: "Only me".into(),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    attachment: None,
                    interpretation: None,
                    position: None,
                    offline: None,
                },
            }),
        )
        .await
        .expect("hidden material")
        .target_id;
        with_request_principal(
            Some(actor(CONSULTANT)),
            submit_workbench(WorkbenchCommandWire {
                command_id: Uuid::now_v7(),
                topic_id: hidden,
                action: WorkbenchActionWire::RecordClaim {
                    body: "Hidden claim body".into(),
                    form: "Claim".into(),
                    state: "Conditional assumption".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: material,
                        version: 1,
                    }],
                    condition: Some("Only while the pilot runs".into()),
                    scope: None,
                    review_result: None,
                    interprets: Vec::new(),
                },
            }),
        )
        .await
        .expect("hidden claim");

        let mut seen = Vec::new();
        for (topic, text) in [(plain, &plain_text), (hidden, &hidden_text)] {
            let job = Prepared::new(kind, OWNER, topic, text).await;
            w.hook.pace(text, Pace::Advance(1_200));
            let body = job.run(Uuid::now_v7()).await;
            let frames = support::job::frames(&body);
            assert!(
                matches!(outcome(&frames), JobOutcomeWire::Answered { .. }),
                "{kind:?}"
            );
            seen.push(progress(&frames));
        }
        assert_eq!(seen[0].len(), 3, "{kind:?}");
        assert_eq!(seen[0], seen[1], "{kind:?}");
    }
}

/// The wording suggestion's refusals a screen tells apart by sentence have
/// codes of their own, each before any stage.
#[tokio::test]
async fn wording_refusals_keep_their_own_codes_before_any_stage() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let text = "Wording refusal sentinel";
    let topic = topic(w, text, &[CONSULTANT]).await;
    relate(w.store.as_ref(), OWNER, topic, OWNER).await;
    approve(w, vec![topic]).await;
    let related = Prepared::new(Kind::Wording, OWNER, topic, text).await;
    // The consultant is a member, not related to the topic.
    let unrelated = Prepared {
        who: CONSULTANT,
        session_id: session(CONSULTANT, topic).await.session_id,
        ..related
    };
    let events = w.store.event_count();
    assert_eq!(
        unrelated.run(Uuid::now_v7()).await,
        refusal(JobFailureWire::NotRelated)
    );
    let related = Prepared {
        who: OWNER,
        session_id: session(OWNER, topic).await.session_id,
        ..unrelated
    };
    let no_wording = Prepared {
        versions: (related.versions.0, 0),
        ..related
    };
    assert_eq!(
        no_wording.run(Uuid::now_v7()).await,
        refusal(JobFailureWire::NoWording)
    );
    let unseen = Prepared {
        versions: (no_wording.versions.0, 2),
        ..no_wording
    };
    assert_eq!(
        unseen.run(Uuid::now_v7()).await,
        refusal(JobFailureWire::Conflict)
    );
    assert_eq!(w.store.event_count(), events);
}

/// A summary of a Q&A whose evidence changed since it was answered is
/// refused with its own code, before any stage.
#[tokio::test]
async fn a_summary_of_changed_evidence_is_refused_before_any_stage() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let text = "Changed evidence sentinel";
    let topic = Kind::Summary.topic(w, text, &[]).await;
    approve(w, vec![topic]).await;
    let material = with_request_principal(
        Some(actor(OWNER)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "note.md".into(),
                title: "Cited note".into(),
                body: "Cited body".into(),
                audience: "Topic members".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        }),
    )
    .await
    .expect("material")
    .target_id;
    with_request_principal(
        Some(actor(OWNER)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::RecordClaim {
                body: "Cited claim body".into(),
                form: "Claim".into(),
                state: "Conditional assumption".into(),
                evidence: vec![MaterialCitationWire {
                    material_id: material,
                    version: 1,
                }],
                condition: Some("Only while the pilot runs".into()),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        }),
    )
    .await
    .expect("claim");
    // The chosen Q&A rests on the claim; then its source is withdrawn.
    let job = Prepared::new(Kind::Summary, OWNER, topic, text).await;
    with_request_principal(
        Some(actor(OWNER)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            action: WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: "Superseded".into(),
            },
        }),
    )
    .await
    .expect("withdrawal");
    let events = w.store.event_count();
    assert_eq!(
        job.run(Uuid::now_v7()).await,
        refusal(JobFailureWire::EvidenceChanged)
    );
    assert_eq!(w.store.event_count(), events);
}

/// A chosen Q&A that is not in the requester's own session is refused only
/// after context assembly (the turns are read with the topic's content), and
/// the same way whether the id names nothing or another member's Q&A.
#[tokio::test]
async fn a_summary_of_a_qa_outside_the_session_is_refused_the_same_way_after_context_assembly() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let text = "Outside Q&A sentinel";
    let topic = Kind::Summary.topic(w, text, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    let own = Prepared::new(Kind::Summary, OWNER, topic, text).await;
    let members = Prepared::new(Kind::Summary, MEMBER, topic, "Member's own question").await;
    let events = w.store.event_count();

    let foreign = Prepared {
        turn_id: members.turn_id.clone(),
        ..own
    };
    let foreign_body = foreign.run(Uuid::now_v7()).await;
    let missing = Prepared {
        turn_id: Uuid::now_v7().to_string(),
        ..foreign
    };
    let missing_body = missing.run(Uuid::now_v7()).await;
    assert_eq!(missing_body, foreign_body, "byte for byte the same");
    assert_eq!(
        support::job::settled(&missing_body),
        Err((
            vec![ProgressStageWire::ContextAssembly],
            JobFailureWire::NotFound
        ))
    );
    assert_eq!(w.store.event_count(), events);
}

/// The job and stage of each `Progress` frame, in order.
fn job_stages(frames: &[ProgressFrameWire]) -> Vec<(JobKindWire, ProgressStageWire)> {
    progress(frames)
        .into_iter()
        .map(|(job, stage, _)| (job, stage))
        .collect()
}

/// The three stages of one step's job: gathering the context, waiting for the
/// model and recording.
fn step(job: JobKindWire) -> [(JobKindWire, ProgressStageWire); 3] {
    [
        (job, ProgressStageWire::ContextAssembly),
        (job, ProgressStageWire::ModelWait),
        (job, ProgressStageWire::Recording),
    ]
}

/// The owner's answer to the pending question of the run `session` holds,
/// sent as the answer job for `command_id` by `who`.
async fn send_answer(
    who: Uuid,
    session: &AiSessionWire,
    answer: &str,
    command_id: Uuid,
) -> Vec<u8> {
    let run = session.automatic_runs.last().expect("a run");
    let question = run
        .questions
        .iter()
        .find(|question| question.answerable)
        .expect("a pending question");
    support::job::body(
        with_request_principal(
            Some(actor(who)),
            answer_automatic_question_job(AnswerAutomaticQuestionWire {
                session_id: Uuid::parse_str(&session.session_id).expect("session id"),
                run_id: run.run_id,
                question_id: question.question_id,
                command_id,
                answer: answer.to_owned(),
            }),
        )
        .await
        .expect("a stream, refusals included"),
    )
    .await
}

/// A start on a fresh topic titled `text`, then the owner's `answer`: the
/// session after the start, the start's and the answer's frames.
async fn start_then_answer(
    w: &World,
    text: &str,
    answer: &str,
) -> (
    AiSessionWire,
    Vec<ProgressFrameWire>,
    Vec<ProgressFrameWire>,
) {
    let topic = topic(w, text, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    let job = Prepared::new(Kind::Automatic, OWNER, topic, text).await;
    let start = support::job::frames(&job.run(Uuid::now_v7()).await);
    let JobOutcomeWire::Answered { session } = outcome(&start).clone() else {
        panic!("the start was answered: {start:?}");
    };
    let answered = send_answer(OWNER, &session, answer, Uuid::now_v7()).await;
    let answered = support::job::frames(&answered);
    (session, start, answered)
}

#[tokio::test]
async fn a_start_and_an_answer_report_each_steps_job_in_order() {
    let _serial = SERIAL.lock().await;
    let w = world().await;

    // The owner's answer opens a scope: the review, the scope check, then the
    // next question, each step's three stages under its own job kind.
    let open_answer = format!("Pipeline open answer sentinel {OPEN_SCOPE}");
    let (_, start, answered) =
        start_then_answer(w, "Pipeline open title sentinel", &open_answer).await;
    assert_eq!(
        job_stages(&start),
        step(JobKindWire::AutomaticQuestions),
        "a start runs only the next question"
    );
    let expected: Vec<_> = [
        JobKindWire::AutomaticAnswerReview,
        JobKindWire::AutomaticContextCheck,
        JobKindWire::AutomaticQuestions,
    ]
    .into_iter()
    .flat_map(step)
    .collect();
    assert_eq!(job_stages(&answered), expected);
    assert!(
        matches!(outcome(&answered), JobOutcomeWire::Answered { .. }),
        "the answer was answered: {answered:?}"
    );
    // The stage hook was handed each step's own job kind and the owner's
    // answer as the probe.
    for job in [
        JobKindWire::AutomaticAnswerReview,
        JobKindWire::AutomaticContextCheck,
        JobKindWire::AutomaticQuestions,
    ] {
        assert!(
            w.hook.seen().contains(&(job, open_answer.clone())),
            "{job:?}: {:?}",
            w.hook.seen()
        );
    }
    // The seconds never run backwards across the steps.
    let seconds: Vec<u32> = progress(&answered).iter().map(|(_, _, s)| *s).collect();
    assert!(
        seconds.windows(2).all(|pair| pair[0] <= pair[1]),
        "{seconds:?}"
    );

    // Without the marker no scope is open: the review, then the next question.
    let (_, _, answered) = start_then_answer(
        w,
        "Pipeline plain title sentinel",
        "Pipeline plain answer sentinel",
    )
    .await;
    let expected: Vec<_> = [
        JobKindWire::AutomaticAnswerReview,
        JobKindWire::AutomaticQuestions,
    ]
    .into_iter()
    .flat_map(step)
    .collect();
    assert_eq!(job_stages(&answered), expected);
}

#[tokio::test]
async fn another_member_receives_no_step_of_the_owners_stream() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let text = "Pipeline foreign title sentinel";
    let topic = topic(w, text, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    let job = Prepared::new(Kind::Automatic, OWNER, topic, text).await;
    let start = support::job::frames(&job.run(Uuid::now_v7()).await);
    let JobOutcomeWire::Answered { session } = outcome(&start).clone() else {
        panic!("the start was answered: {start:?}");
    };
    let events = w.store.event_count();

    // The member sends the owner's session and run: one refusal, no stage of
    // any job, nothing recorded, for the answer as for a start.
    let answer = format!("Foreign answer sentinel {OPEN_SCOPE}");
    assert_eq!(
        send_answer(MEMBER, &session, &answer, Uuid::now_v7()).await,
        refusal(JobFailureWire::NotFound)
    );
    let stolen = Prepared { who: MEMBER, ..job };
    assert_eq!(
        stolen.run(Uuid::now_v7()).await,
        refusal(JobFailureWire::NotFound)
    );
    assert_eq!(w.store.event_count(), events);
    assert!(
        w.hook.seen().iter().all(|(_, probe)| probe != &answer),
        "no step ran for the member's answer"
    );
}
