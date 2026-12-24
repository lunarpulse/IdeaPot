// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private automatic question runs against the in-memory ledger: explicit
//! start only, one question per run step, one admission and one provider
//! entry per call, exact retries that never re-enter the provider, shared
//! budget with exhaustion that keeps the open question answerable, no human
//! state written, and no ordinary turn produced.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::services::automatic_questions::{
    answer_automatic_question_with_progress, present_automatic_runs,
    start_automatic_questions_with_progress, stop_automatic_questions,
    AnswerAutomaticQuestionRequest, AutomaticQuestionPorts, StartAutomaticQuestionsRequest,
    StopAutomaticQuestionsRequest,
};
use ideapot_application::{
    approve_data_processing, ask_question_with_progress, handle_membership, handle_open_topic,
    open_ai_session, raise_question_limit, resume_ai_session,
    services::ai_impact::AiImpact,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    Actor, ActorKind, AiSessionCommandError as Error, AiSessionCommandPorts, AiSessionEvent,
    AiSessionModelPorts, AiSessionReadPort, AiSessionResult, AiSessionView, ApproveDataProcessing,
    AskQuestionRequest, AutomaticAnswerReview, AutomaticContextCheck, AutomaticRunView,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentRef, DomainEvent,
    IdempotencyKey, MembershipAction, MembershipRequest, ModelAnswer, ModelError, ModelPort,
    ModelRequest, NoProgress, OpenTopicRequest, PartialPerspective, PortError, Principal,
    RaiseQuestionLimitRequest, SessionTurn, Uuid, WorkbenchReadPort,
    AUTOMATIC_ANSWER_REVIEW_PREFIX, AUTOMATIC_CONTEXT_CHECK_PREFIX,
};
use ideapot_domain::automatic_questions::{AutomaticRunEvent, AutomaticRunStatus, CheckStep};
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, StopSharingWire},
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
    AiStaleReasonWire, CheckStepWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const OTHER: u128 = 2;
const MODEL: &str = "gpt-6-luna";
const BUDGET: u32 = 12_000;
const TITLE: &str = "서울 TITLE-SENTINEL";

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

/// What the fake model puts in `sufficient_evidence` of its one proposal.
#[derive(Clone, PartialEq)]
enum Names {
    Nothing,
    /// Every handle its prompt offered.
    Offered,
    /// These handles, offered or not.
    Fixed(Vec<String>),
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// A different question for each step.
    Distinct,
    /// The same question every step.
    Same,
    Fail,
    /// No question in the answer.
    Empty,
}

struct Recorder {
    requests: Mutex<Vec<ModelRequest>>,
    mode: Mutex<Mode>,
    /// When set, a call announces itself on `entered` and waits for `release`.
    held: Mutex<bool>,
    /// When set, a call of this purpose fails at the provider.
    fail_purpose: Mutex<Option<&'static str>>,
    /// When set, the scope check finds nothing for the open items.
    empty_findings: Mutex<bool>,
    /// The evidence the proposal names as sufficient.
    names: Mutex<Names>,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl Recorder {
    fn new() -> Self {
        Recorder {
            requests: Mutex::new(Vec::new()),
            mode: Mutex::new(Mode::Distinct),
            held: Mutex::new(false),
            fail_purpose: Mutex::new(None),
            empty_findings: Mutex::new(false),
            names: Mutex::new(Names::Nothing),
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
        }
    }

    fn calls(&self) -> usize {
        self.requests.lock().len()
    }

    fn purposes(&self) -> Vec<String> {
        self.requests
            .lock()
            .iter()
            .map(|request| request.purpose.clone())
            .collect()
    }
}

/// The step the assembler wrote right after the byte-counted title frame.
fn step_of(prompt: &str) -> Option<u32> {
    let rest = prompt.strip_prefix("Automatic question topic (")?;
    let (bytes, rest) = rest.split_once(" bytes):\n")?;
    let rest = rest.get(bytes.parse::<usize>().ok()?..)?;
    rest.strip_prefix("\nAutomatic step: ")?
        .split_once('\n')?
        .0
        .parse()
        .ok()
}

/// The bytes the assembler framed after `prefix`: `<prefix><n> bytes):\n` and
/// then exactly `n` bytes.
fn frame_body<'a>(prompt: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = prompt.strip_prefix(prefix)?;
    let (bytes, rest) = rest.split_once(" bytes):\n")?;
    rest.get(..bytes.parse::<usize>().ok()?)
}

/// The handles the assembler printed after its `Existing evidence:` header.
fn offered_handles(prompt: &str) -> Vec<String> {
    prompt
        .split_once("\nExisting evidence:\n")
        .map(|(_, offered)| {
            offered
                .lines()
                .filter_map(|line| line.strip_prefix("Evidence ["))
                .filter_map(|line| line.split_once(']'))
                .map(|(handle, _)| handle.to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// The answer text that makes the fake review leave a scope open.
const MARKER: &str = "[ip-test:open-scope]";

#[async_trait]
impl ModelPort for Recorder {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let step = step_of(&request.data).unwrap_or(0);
        let data = request.data.clone();
        let purpose = request.purpose.clone();
        let open_scope = frame_body(&request.data, AUTOMATIC_ANSWER_REVIEW_PREFIX)
            .is_some_and(|body| body.contains(MARKER));
        self.requests.lock().push(request);
        let mode = *self.mode.lock();
        let failing = *self.fail_purpose.lock() == Some(purpose.as_str());
        let empty_findings = *self.empty_findings.lock();
        let sufficient_evidence = match &*self.names.lock() {
            Names::Nothing => Vec::new(),
            Names::Fixed(handles) => handles.clone(),
            Names::Offered => offered_handles(&data),
        };
        if *self.held.lock() {
            self.entered.notify_one();
            self.release.notified().await;
        }
        if mode == Mode::Fail || failing {
            return Err(ModelError::Unavailable);
        }
        Ok(ModelAnswer {
            evidence: vec!["LEAKED-EVIDENCE".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 9,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: None,
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
            claim_draft: None,
            automatic_question: (mode != Mode::Empty && purpose == "automatic-question").then(
                || ideapot_application::AutomaticModelQuestion {
                    question: if mode == Mode::Same {
                        "What is still unclear?".into()
                    } else {
                        format!("What is unclear at step {step}?")
                    },
                    reason: format!("Reason for step {step}"),
                    sufficient_evidence,
                },
            ),
            automatic_review: (purpose == "automatic-answer-review").then(|| {
                AutomaticAnswerReview {
                    settled: if open_scope {
                        vec!["SETTLED-WITH-OPEN".into()]
                    } else {
                        vec!["SETTLED-SENTINEL".into()]
                    },
                    open: if open_scope {
                        vec!["OPEN-SCOPE-ITEM".into()]
                    } else {
                        Vec::new()
                    },
                }
            }),
            automatic_context_check: (purpose == "automatic-context-check").then(|| {
                AutomaticContextCheck {
                    findings: if empty_findings {
                        Vec::new()
                    } else {
                        vec!["SCOPE-FINDING".into()]
                    },
                }
            }),
            expert_suggestion: None,
        })
    }
}

/// Another command that commits to the session just before a chosen
/// admission: the admission batch whose command type ends with `suffix`.
struct Race {
    suffix: &'static str,
    run:
        Box<dyn FnOnce() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send>,
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
    race: Mutex<Option<Race>>,
}

#[async_trait]
impl CommitPort for Recording {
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
        let admits = batch.events.iter().any(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            )
        });
        if admits {
            let due = {
                let mut race = self.race.lock();
                match race.as_ref() {
                    Some(r) if batch.idempotency.key.command_type.ends_with(r.suffix) => {
                        race.take()
                    }
                    _ => None,
                }
            };
            if let Some(race) = due {
                (race.run)().await;
            }
        }
        self.store.commit(batch).await
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    commit: Recording,
    blobs: MemoryBlobStore,
    extraction: StubExtractionPort,
    ids: FakeId,
    clock: Arc<FakeClock>,
    model: Recorder,
    topic: Uuid,
    session: Uuid,
    commands: AtomicU64,
}

impl World {
    async fn new(approved: bool, limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in [OWNER, OTHER] {
            store.set_handle(id(member), format!("member-handle-{member}-zq"));
        }
        let mut w = World {
            commit: Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
                race: Mutex::new(None),
            },
            store,
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(1_700_000_000_000)),
            model: Recorder::new(),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        w.topic = handle_open_topic(
            w.store.as_ref(),
            &w.ids,
            w.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: w.command(),
                title: TITLE.into(),
                purpose: "PURPOSE-SENTINEL".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        handle_membership(
            w.store.as_ref(),
            w.store.clone(),
            &w.ids,
            w.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: w.command(),
                topic_id: w.topic,
                member_id: id(OTHER),
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("admit");
        if approved {
            approve_data_processing(
                w.store.as_ref(),
                &w.ids,
                w.clock.as_ref(),
                &human(OWNER),
                ApproveDataProcessing {
                    provider: "openai".into(),
                    model_id: MODEL.into(),
                    purpose: "demo".into(),
                    store_responses: false,
                    hosted_tools: vec![],
                    approver_id: id(OWNER),
                    criteria: Default::default(),
                    approved_topic_ids: vec![w.topic],
                },
                w.command(),
            )
            .await
            .expect("approval");
        }
        w.session = open_ai_session(
            w.store.as_ref(),
            w.store.as_ref(),
            &w.ids,
            w.clock.as_ref(),
            &human(OWNER),
            w.topic,
            Some(limit),
        )
        .await
        .expect("session")
        .session_id;
        w
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn wb(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        ideapot_application::handle_workbench(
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

    fn ports<'a>(&'a self) -> AutomaticQuestionPorts<'a> {
        AutomaticQuestionPorts {
            model: AiSessionModelPorts {
                commit: &self.commit,
                reader: self.store.as_ref(),
                workbench: self.store.as_ref(),
                content: self.store.as_ref(),
                model: &self.model,
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            ledger: self.store.as_ref(),
        }
    }

    async fn start_as(&self, who: u128, command: Uuid) -> Result<AiSessionResult, Error> {
        self.start_in(ideapot_application::AnswerLanguage::English, who, command)
            .await
    }

    async fn start_in(
        &self,
        answer_language: ideapot_application::AnswerLanguage,
        who: u128,
        command: Uuid,
    ) -> Result<AiSessionResult, Error> {
        start_automatic_questions_with_progress(
            &self.ports(),
            &human(who),
            StartAutomaticQuestionsRequest {
                answer_language,
                session_id: self.session,
                command_id: command,
                model_id: MODEL,
                input_budget: Some(BUDGET),
            },
            &NoProgress,
        )
        .await
    }

    async fn start(&self) -> Result<AiSessionResult, Error> {
        self.start_as(OWNER, self.command()).await
    }

    async fn answer_with(
        &self,
        command: Uuid,
        run: Uuid,
        question: Uuid,
        text: &str,
    ) -> Result<AiSessionResult, Error> {
        self.answer_with_budget(command, run, question, text, BUDGET)
            .await
    }

    async fn answer_with_budget(
        &self,
        command: Uuid,
        run: Uuid,
        question: Uuid,
        text: &str,
        input_budget: u32,
    ) -> Result<AiSessionResult, Error> {
        self.answer_in(
            ideapot_application::AnswerLanguage::English,
            command,
            run,
            question,
            text,
            input_budget,
        )
        .await
    }

    async fn answer_in(
        &self,
        answer_language: ideapot_application::AnswerLanguage,
        command: Uuid,
        run: Uuid,
        question: Uuid,
        text: &str,
        input_budget: u32,
    ) -> Result<AiSessionResult, Error> {
        answer_automatic_question_with_progress(
            &self.ports(),
            &human(OWNER),
            AnswerAutomaticQuestionRequest {
                answer_language,
                session_id: self.session,
                run_id: run,
                question_id: question,
                command_id: command,
                answer: text.into(),
                model_id: MODEL,
                input_budget: Some(input_budget),
            },
            &NoProgress,
        )
        .await
    }

    async fn stop(&self, run: Uuid, command: Uuid) -> Result<AiSessionResult, Error> {
        stop_automatic_questions(
            &AiSessionCommandPorts {
                commit: &self.commit,
                reader: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            StopAutomaticQuestionsRequest {
                session_id: self.session,
                run_id: run,
                command_id: command,
            },
        )
        .await
    }

    async fn view(&self) -> AiSessionView {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .expect("session")
    }

    /// The only run, its id and its latest question id.
    async fn run(&self) -> (Uuid, Uuid, AutomaticRunStatus) {
        let view = self.view().await;
        let run = view.automatic_runs.last().expect("run");
        (
            run.state.run_id,
            run.state
                .questions
                .last()
                .map_or(Uuid::nil(), |q| q.question_id),
            run.state.status,
        )
    }

    async fn used(&self) -> u32 {
        self.view().await.state.questions_used
    }

    fn untouched(&self) {
        assert_eq!(self.model.calls(), 0, "no provider call");
        assert!(self.commit.batches.lock().is_empty(), "no commit");
    }

    fn run_events(&self) -> Vec<AutomaticRunEvent> {
        self.store
            .events()
            .into_iter()
            .filter_map(|recorded| match recorded.event {
                DomainEvent::AiSession(AiSessionEvent::AutomaticRun(event)) => Some(event),
                _ => None,
            })
            .collect()
    }
}

/// OTHER's private material, shared with OWNER only, cited by a claim the
/// question's prompt carries. Returns the material and the share ids.
async fn plant_shared_claim(w: &World) -> (Uuid, Vec<Uuid>) {
    plant_shared_claim_with_body(w, "Demand is unknown").await
}

/// `plant_shared_claim` with a claim body of the caller's choice.
async fn plant_shared_claim_with_body(w: &World, body: &str) -> (Uuid, Vec<Uuid>) {
    let material = w
        .wb(
            OTHER,
            WorkbenchActionWire::RegisterMaterial {
                filename: "private.md".into(),
                title: "Private".into(),
                body: "PRIVATE-SOURCE-SENTINEL".into(),
                audience: "Only me".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await;
    let sharing = ideapot_application::SharingService::new(
        w.store.clone(),
        w.store.clone() as Arc<dyn AiSessionReadPort>,
        w.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = sharing
        .preview(
            id(OTHER),
            ideapot_wire::sharing::SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(OWNER)],
            },
        )
        .await
        .expect("preview");
    let shares = ideapot_application::handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OTHER),
        ShareItemsWire {
            command_id: w.command(),
            topic_id: w.topic,
            items,
            recipients: vec![id(OWNER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share");
    w.wb(
        OTHER,
        WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![MaterialCitationWire {
                material_id: material,
                version: 1,
            }],
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        },
    )
    .await;
    (material, shares)
}

/// The material is withdrawn and its share stopped.
async fn withdraw_and_unshare(w: &World, material: Uuid, shares: &[Uuid]) {
    w.wb(
        OTHER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: material,
            reason: "Retracted".into(),
        },
    )
    .await;
    ideapot_application::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OTHER),
        StopSharingWire {
            command_id: w.command(),
            topic_id: w.topic,
            share_id: shares[0],
        },
    )
    .await
    .expect("stop sharing");
}

impl World {
    /// One manual question: exactly one model call.
    async fn manual(&self, text: &str) -> Result<AiSessionResult, Error> {
        let ports = self.ports();
        ask_question_with_progress(
            &ports.model,
            &human(OWNER),
            AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session,
                command_id: self.command(),
                question: text.into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: MODEL,
                input_budget: Some(BUDGET),
            },
            &NoProgress,
        )
        .await
    }

    /// The owner raises the limit and resumes the paused session; nothing
    /// else happens.
    async fn raise_and_resume(&self, new_limit: u32) {
        raise_question_limit(
            &AiSessionCommandPorts {
                commit: &self.commit,
                reader: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            RaiseQuestionLimitRequest {
                session_id: self.session,
                new_limit,
                command_id: self.command(),
            },
        )
        .await
        .expect("raise");
        resume_ai_session(
            &self.commit,
            self.store.as_ref(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            self.session,
            self.command(),
        )
        .await
        .expect("resume");
    }

    /// The runs as the owner's screen gets them.
    async fn present(&self) -> Vec<ideapot_wire::AutomaticRunWire> {
        let view = self.view().await;
        let snapshot = self
            .store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .expect("topic");
        let impact = AiImpact::evaluate(id(OWNER), &snapshot, &view);
        present_automatic_runs(id(OWNER), &snapshot, &view, &impact)
    }

    /// Admitted model calls so far, as their `ModelCallAdmitted` events.
    fn admitted_calls(&self) -> usize {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
                )
            })
            .count()
    }

    /// The command type of every batch that admitted a call, in order.
    fn admission_keys(&self) -> Vec<String> {
        self.commit
            .batches
            .lock()
            .iter()
            .filter(|batch| {
                batch.events.iter().any(|recorded| {
                    matches!(
                        recorded.event,
                        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
                    )
                })
            })
            .map(|batch| batch.idempotency.key.command_type.clone())
            .collect()
    }

    /// The latest run ended exhausted at `step` of `question`, which is
    /// answered and keeps the steps already `done`, and nothing was proposed
    /// after the target.
    async fn assert_exhausted_at(&self, question: Uuid, step: CheckStep, done: &[CheckStep]) {
        let view = self.view().await;
        let run = view.automatic_runs.last().expect("run");
        assert_eq!(run.state.status, AutomaticRunStatus::Exhausted);
        let target = run.state.next_check.expect("next check");
        assert_eq!((target.question_id, target.step), (question, step));
        assert_eq!(run.state.questions.len(), 1, "no later question");
        assert!(run.state.questions[0].answer.is_some(), "answer stays");
        assert_eq!(run.state.questions[0].steps, done);
        let events = self.run_events();
        let last = events.len() - 1;
        assert!(matches!(
            events[last - 1],
            AutomaticRunEvent::CheckTargetRecorded { .. }
        ));
        assert!(matches!(events[last], AutomaticRunEvent::Ended { .. }));
    }
}

#[tokio::test]
async fn an_explicit_start_asks_one_private_question_with_a_framed_prompt() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    assert_eq!(w.model.calls(), 1);
    let request = w.model.requests.lock()[0].clone();
    assert_eq!(request.purpose, "automatic-question");
    let framed = format!(
        "Automatic question topic ({} bytes):\n{TITLE}\nAutomatic step: 1\n",
        TITLE.len()
    );
    assert!(request.data.starts_with(&framed));
    assert_eq!(w.used().await, 1);

    let view = w.view().await;
    let run = &view.automatic_runs[0];
    assert_eq!(run.state.status, AutomaticRunStatus::WaitingForAnswer);
    assert_eq!(run.state.owner_id, id(OWNER));
    assert_eq!(
        run.questions[0].question.as_deref(),
        Some("What is unclear at step 1?")
    );
    assert_eq!(
        run.questions[0].reason.as_deref(),
        Some("Reason for step 1")
    );
    // Private output: never an ordinary turn, and the answer's leaked fields
    // are not stored as the reason.
    assert!(view.turns.is_empty());
    assert_eq!(view.automatic_question_outputs.len(), 1);
    // Admission and the run start share one batch; the output is a second.
    let batches = w.commit.batches.lock().clone();
    assert_eq!(batches.len(), 2);
    assert!(batches[0].events.iter().any(|e| matches!(
        e.event,
        DomainEvent::AiSession(AiSessionEvent::AutomaticRun(
            AutomaticRunEvent::Started { .. }
        ))
    )));
    assert!(batches[0].events.iter().any(|e| matches!(
        e.event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
    )));
    // No claim or review is written by a run.
    assert!(w.store.events().iter().all(|recorded| !matches!(
        recorded.event,
        DomainEvent::ClaimRecorded(_) | DomainEvent::ClaimReviewed(_)
    )));
}

#[tokio::test]
async fn an_exact_retry_returns_the_result_without_a_second_call_or_charge() {
    let w = World::new(true, 5).await;
    let command = w.command();
    let first = w.start_as(OWNER, command).await.expect("start");
    let again = w.start_as(OWNER, command).await.expect("retry");
    assert_eq!(first.remaining, again.remaining);
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.used().await, 1);
    assert_eq!(w.view().await.automatic_runs.len(), 1);
}

#[tokio::test]
async fn a_second_start_while_a_question_is_open_is_refused_uncharged() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    assert_eq!(w.start().await, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.used().await, 1);
}

#[tokio::test]
async fn refusals_before_admission_write_and_charge_nothing() {
    let w = World::new(false, 5).await;
    assert_eq!(w.start().await, Err(Error::Denied), "no approval");
    w.untouched();
    let approved = World::new(true, 5).await;
    assert_eq!(
        approved.start_as(OTHER, approved.command()).await,
        Err(Error::NotFound),
        "not the session owner"
    );
    approved.untouched();
    let no_budget = start_automatic_questions_with_progress(
        &approved.ports(),
        &human(OWNER),
        StartAutomaticQuestionsRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: approved.session,
            command_id: approved.command(),
            model_id: MODEL,
            input_budget: None,
        },
        &NoProgress,
    )
    .await;
    assert_eq!(no_budget, Err(Error::Denied));
    approved.untouched();
    let agent = Principal {
        actor: Actor {
            kind: ActorKind::Agent,
            id: id(OWNER).to_string(),
        },
    };
    let refused = start_automatic_questions_with_progress(
        &approved.ports(),
        &agent,
        StartAutomaticQuestionsRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: approved.session,
            command_id: approved.command(),
            model_id: MODEL,
            input_budget: Some(BUDGET),
        },
        &NoProgress,
    )
    .await;
    assert!(matches!(refused, Err(Error::Invalid(_))));
    approved.untouched();
}

#[tokio::test]
async fn an_answer_asks_the_next_question_with_the_next_step_and_charges_once() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "서울 ANSWER-SENTINEL")
        .await
        .expect("answer");
    // Without an open scope: the review and the next question, one debit each.
    assert_eq!(w.model.calls(), 3);
    assert_eq!(w.used().await, 3);
    assert_eq!(
        w.model.purposes(),
        [
            "automatic-question",
            "automatic-answer-review",
            "automatic-question"
        ]
    );
    let next = w.model.requests.lock()[2].clone();
    assert_eq!(step_of(&next.data), Some(2));
    assert!(next.data.contains("서울 ANSWER-SENTINEL"));
    assert!(next.data.contains("What is unclear at step 1?"));
    assert!(next.data.contains("SETTLED-SENTINEL"), "the review note");
    let view = w.view().await;
    let run = &view.automatic_runs[0];
    assert_eq!(run.state.questions.len(), 2);
    assert_eq!(
        run.state.questions[0].steps,
        [CheckStep::AnswerReview, CheckStep::NextQuestion]
    );
    assert_eq!(
        run.questions[0].answer.as_deref(),
        Some("서울 ANSWER-SENTINEL")
    );
    assert_eq!(
        run.questions[1].question.as_deref(),
        Some("What is unclear at step 2?")
    );
    assert_eq!(run.state.status, AutomaticRunStatus::WaitingForAnswer);
    // The answered question cannot be answered again, nor can a made-up one.
    assert_eq!(
        w.answer_with(
            w.command(),
            run.state.run_id,
            run.state.questions[0].question_id,
            "x"
        )
        .await,
        Err(Error::Conflict)
    );
    assert_eq!(
        w.answer_with(w.command(), run.state.run_id, id(999), "x")
            .await,
        Err(Error::NotFound)
    );
}

#[tokio::test]
async fn an_answer_runs_review_scope_check_and_next_question_with_one_debit_each() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("서울 answer {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    // The review left a scope open: the scope check is the one extra call.
    assert_eq!(
        w.model.purposes(),
        [
            "automatic-question",
            "automatic-answer-review",
            "automatic-context-check",
            "automatic-question"
        ]
    );
    assert_eq!(w.used().await, 4);
    assert_eq!(w.admitted_calls(), 4, "questions_used equals admissions");
    assert!(w.used().await <= 5, "never over the limit");
    assert_eq!(
        w.admission_keys(),
        [
            "AutomaticQuestionsStartModelCall",
            "AutomaticQuestionAnswerModelCallAnswerReview",
            "AutomaticQuestionAnswerModelCallContextCheck",
            "AutomaticQuestionAnswerModelCall"
        ],
        "each step has its own admission key"
    );
    let requests = w.model.requests.lock().clone();
    assert!(requests[1].data.starts_with(&format!(
        "{AUTOMATIC_ANSWER_REVIEW_PREFIX}{} bytes):\n{answer}\n",
        answer.len()
    )));
    assert!(requests[2].data.starts_with(&format!(
        "{AUTOMATIC_CONTEXT_CHECK_PREFIX}{} bytes):\nOPEN-SCOPE-ITEM\n",
        "OPEN-SCOPE-ITEM".len()
    )));
    assert!(requests[3].data.contains("OPEN-SCOPE-ITEM"));
    assert!(requests[3].data.contains("SCOPE-FINDING"));
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].state.questions[0].steps,
        [
            CheckStep::AnswerReview,
            CheckStep::ContextCheck,
            CheckStep::NextQuestion
        ]
    );
    // Step outputs are private records: no turn and no run text shows them.
    assert!(view.turns.is_empty());
    assert_eq!(view.automatic_step_outputs.len(), 2);
    let review: AutomaticAnswerReview =
        serde_json::from_str(&view.automatic_step_outputs[0].answer).expect("review output");
    assert_eq!(review.open, ["OPEN-SCOPE-ITEM"]);
    let shown = w.present().await;
    assert_eq!(
        shown[0].questions[0].steps,
        [
            CheckStepWire::AnswerReview,
            CheckStepWire::ContextCheck,
            CheckStepWire::NextQuestion
        ]
    );
}

#[tokio::test]
async fn exhaustion_before_the_review_records_it_as_the_next_check() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    // A manual question takes the last unit before the answer arrives.
    w.manual("manual question").await.expect("manual");
    let calls = w.model.calls();
    let result = w
        .answer_with(w.command(), run, question, "kept answer")
        .await
        .expect("the saved state is the normal result");
    assert_eq!(result.remaining, 0);
    assert_eq!(w.model.calls(), calls, "no provider call");
    assert_eq!(w.used().await, 2, "nothing is charged");
    w.assert_exhausted_at(question, CheckStep::AnswerReview, &[])
        .await;
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].questions[0].answer.as_deref(),
        Some("kept answer")
    );
}

#[tokio::test]
async fn exhaustion_before_the_scope_check_records_it_as_the_next_check() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let command = w.command();
    let answer = format!("answer {MARKER}");
    let first = w
        .answer_with(command, run, question, &answer)
        .await
        .expect("the saved state is the normal result");
    assert_eq!(first.remaining, 0);
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"],
        "the scope check never reached the provider"
    );
    assert_eq!(w.used().await, 2);
    assert_eq!(w.admitted_calls(), 2);
    w.assert_exhausted_at(
        question,
        CheckStep::ContextCheck,
        &[CheckStep::AnswerReview],
    )
    .await;
    // The exact retry of the root command is served from its receipt.
    let retry = w
        .answer_with(command, run, question, &answer)
        .await
        .expect("retry");
    assert_eq!(retry, first);
    assert_eq!(w.model.calls(), 2);
    assert_eq!(w.used().await, 2);
    let shown = w.present().await;
    assert_eq!(shown[0].next_check, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[0].continued, None);
    assert_eq!(shown[0].questions[0].steps, [CheckStepWire::AnswerReview]);
}

#[tokio::test]
async fn exhaustion_before_the_next_question_records_it_as_the_next_check() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "plain answer")
        .await
        .expect("the saved state is the normal result");
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"]
    );
    assert_eq!(w.used().await, 2);
    w.assert_exhausted_at(
        question,
        CheckStep::NextQuestion,
        &[CheckStep::AnswerReview],
    )
    .await;
    let shown = w.present().await;
    assert_eq!(shown[0].next_check, Some(CheckStepWire::NextQuestion));
    assert_eq!(
        shown[0].status,
        ideapot_wire::AutomaticRunStatusWire::Exhausted
    );
}

#[tokio::test]
async fn an_exact_retry_after_an_unknown_scope_check_outcome_redispatches_nothing() {
    let w = World::new(true, 6).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let command = w.command();
    let answer = format!("answer {MARKER}");
    // The scope check is admitted and then its outcome is lost: the command
    // never finishes.
    *w.model.held.lock() = true;
    let first = w.answer_with(command, run, question, &answer);
    let lost = async {
        w.model.entered.notified().await;
        w.model.release.notify_one();
        w.model.entered.notified().await;
    };
    tokio::select! {
        _ = first => panic!("the held scope check cannot finish"),
        () = lost => {}
    }
    *w.model.held.lock() = false;
    assert_eq!(w.model.calls(), 3, "start, review and the held scope check");
    assert_eq!(w.used().await, 3);
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Generating);
    let retry = w.answer_with(command, run, question, &answer).await;
    assert_eq!(retry, Err(Error::CallInterrupted));
    assert_eq!(w.model.calls(), 3, "no recorded step is sent again");
    assert_eq!(w.used().await, 3, "nothing more is debited");
    assert_eq!(w.admitted_calls(), 3);
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Interrupted);
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].state.questions[0].steps,
        [CheckStep::AnswerReview],
        "the recorded review stays"
    );
}

#[tokio::test]
async fn with_one_unit_left_the_automatic_step_admits_and_the_manual_question_is_refused() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    *w.model.held.lock() = true;
    let automatic = w.answer_with(w.command(), run, question, "answer words");
    let manual = async {
        w.model.entered.notified().await;
        // The review holds the last unit inside the provider.
        let refused = w.manual("manual question").await;
        *w.model.held.lock() = false;
        w.model.release.notify_one();
        refused
    };
    let (automatic, manual) = tokio::join!(automatic, manual);
    assert_eq!(manual, Err(Error::BudgetExhausted));
    automatic.expect("the automatic command ends with the saved state");
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"],
        "the loser made no provider call"
    );
    assert_eq!(w.used().await, 2, "exactly one admission took the unit");
    assert_eq!(w.admitted_calls(), 2);
    w.assert_exhausted_at(
        question,
        CheckStep::NextQuestion,
        &[CheckStep::AnswerReview],
    )
    .await;
}

#[tokio::test]
async fn with_one_unit_left_the_manual_question_admits_and_the_automatic_step_is_refused() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    *w.model.held.lock() = true;
    let manual = w.manual("manual question");
    let automatic = async {
        w.model.entered.notified().await;
        // The manual call holds the last unit inside the provider.
        let result = w
            .answer_with(w.command(), run, question, "answer words")
            .await;
        *w.model.held.lock() = false;
        w.model.release.notify_one();
        result
    };
    let (manual, automatic) = tokio::join!(manual, automatic);
    // The automatic command recorded the owner's answer while the manual call
    // was in flight: a session change between admission and recording
    // conflicts and keeps the charge (the rule for a started manual call).
    assert_eq!(manual, Err(Error::CallConflict));
    automatic.expect("the automatic command ends with the saved state");
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "private-question"],
        "the loser made no provider call"
    );
    assert_eq!(w.used().await, 2, "exactly one admission took the unit");
    assert_eq!(w.admitted_calls(), 2);
    w.assert_exhausted_at(question, CheckStep::AnswerReview, &[])
        .await;
}

#[tokio::test]
async fn raise_and_resume_make_no_call_and_leave_the_run_ended() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "plain answer")
        .await
        .expect("answer");
    let calls = w.model.calls();
    let before: Vec<AutomaticRunView> = w.view().await.automatic_runs;
    w.raise_and_resume(6).await;
    assert_eq!(w.model.calls(), calls, "no provider call");
    assert_eq!(w.used().await, 2);
    let after = w.view().await;
    assert_eq!(after.automatic_runs, before, "the run is untouched");
    assert_eq!(
        after.automatic_runs[0].state.status,
        AutomaticRunStatus::Exhausted
    );
    assert_eq!(
        after.automatic_runs[0].state.next_check.map(|t| t.step),
        Some(CheckStep::NextQuestion)
    );
}

#[tokio::test]
async fn a_new_start_continues_at_the_next_question_with_the_earlier_question_and_answer() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "서울 ANSWER-SENTINEL")
        .await
        .expect("answer");
    w.raise_and_resume(6).await;
    let old = w.view().await.automatic_runs[0].clone();
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    assert_eq!(w.model.calls(), calls + 1, "the target is the first call");
    let first = w.model.requests.lock()[calls].clone();
    assert_eq!(first.purpose, "automatic-question");
    assert!(first.data.contains("서울 ANSWER-SENTINEL"));
    assert!(first.data.contains("What is unclear at step 1?"));
    assert!(first.data.contains("SETTLED-SENTINEL"));
    assert_eq!(w.used().await, 3);
    assert_eq!(
        w.admission_keys().last().map(String::as_str),
        Some("AutomaticQuestionsStartModelCall")
    );
    let view = w.view().await;
    assert_eq!(view.automatic_runs.len(), 2);
    assert_eq!(view.automatic_runs[0], old, "the ended run is untouched");
    let new = &view.automatic_runs[1].state;
    let carried = new.continued.as_ref().expect("continued");
    assert_eq!(carried.previous_run_id, old.state.run_id);
    assert_eq!(carried.question_id, question);
    assert_eq!(carried.step, CheckStep::NextQuestion);
    assert_eq!(new.questions.len(), 1);
}

#[tokio::test]
async fn a_new_start_continues_at_the_scope_check_and_then_asks_the_next_question() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("answer {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    w.raise_and_resume(6).await;
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    let purposes = w.model.purposes();
    assert_eq!(
        purposes[calls..],
        ["automatic-context-check", "automatic-question"],
        "the scope check is the first admitted call, the review is not repeated"
    );
    let requests = w.model.requests.lock().clone();
    assert!(requests[calls].data.starts_with(&format!(
        "{AUTOMATIC_CONTEXT_CHECK_PREFIX}{} bytes):\nOPEN-SCOPE-ITEM\n",
        "OPEN-SCOPE-ITEM".len()
    )));
    assert!(requests[calls + 1].data.contains(&answer));
    assert!(requests[calls + 1].data.contains("SCOPE-FINDING"));
    assert_eq!(
        step_of(&requests[calls + 1].data),
        Some(2),
        "the question carried from the ended run counts"
    );
    assert_eq!(
        &w.admission_keys()[calls..],
        [
            "AutomaticQuestionsStartModelCallContextCheck",
            "AutomaticQuestionsStartModelCall"
        ]
    );
    assert_eq!(w.used().await, 4);
    let shown = w.present().await;
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].next_check, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[1].continued, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[1].next_check, None);
    assert_eq!(shown[1].questions.len(), 1);
}

#[tokio::test]
async fn a_new_start_begins_at_the_next_question_when_the_target_answer_is_no_longer_current() {
    let w = World::new(true, 2).await;
    let (material, shares) = plant_shared_claim(&w).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "서울 ANSWER-SENTINEL")
        .await
        .expect("answer");
    // The question rested on the shared claim; its source is withdrawn.
    withdraw_and_unshare(&w, material, &shares).await;
    w.raise_and_resume(6).await;
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    assert_eq!(w.model.calls(), calls + 1);
    let first = w.model.requests.lock()[calls].clone();
    assert_eq!(first.purpose, "automatic-question");
    assert!(!first.data.contains("ANSWER-SENTINEL"));
    assert_eq!(step_of(&first.data), Some(1));
    let view = w.view().await;
    assert_eq!(view.automatic_runs.len(), 2);
    assert!(view.automatic_runs[1].state.continued.is_none());
    assert_eq!(
        view.automatic_runs[0].state.next_check.map(|t| t.step),
        Some(CheckStep::NextQuestion),
        "the ended run keeps its target"
    );
}

#[tokio::test]
async fn a_stop_during_a_step_runs_no_later_step_and_the_charge_stays() {
    let w = World::new(true, 6).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    *w.model.held.lock() = true;
    let answer = format!("answer {MARKER}");
    let automatic = w.answer_with(w.command(), run, question, &answer);
    let stopping = async {
        w.model.entered.notified().await;
        // The review is admitted and held inside the provider.
        w.stop(run, w.command()).await.expect("stop");
        *w.model.held.lock() = false;
        w.model.release.notify_one();
    };
    let (automatic, ()) = tokio::join!(automatic, stopping);
    assert!(
        matches!(automatic, Err(Error::CallConflict)),
        "the step cannot be recorded in a stopped run: {automatic:?}"
    );
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"],
        "no later step ran"
    );
    assert_eq!(w.used().await, 2, "the admitted review stays charged");
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Stopped);
    assert!(w.view().await.automatic_runs[0].state.questions[0]
        .steps
        .is_empty());
}

#[tokio::test]
async fn a_failed_step_closes_the_run_and_runs_no_later_step() {
    let w = World::new(true, 6).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    *w.model.fail_purpose.lock() = Some("automatic-answer-review");
    let answer = format!("answer {MARKER}");
    assert_eq!(
        w.answer_with(w.command(), run, question, &answer).await,
        Err(Error::CallUnavailable)
    );
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"],
        "no scope check and no next question"
    );
    assert_eq!(w.used().await, 2, "the failed call stays charged");
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Interrupted);
    let view = w.view().await;
    assert_eq!(view.automatic_runs[0].state.questions.len(), 1);
    assert!(view.automatic_runs[0].state.questions[0].steps.is_empty());
    assert_eq!(
        view.automatic_runs[0].questions[0].answer.as_deref(),
        Some(answer.as_str()),
        "the answer stays"
    );
}

#[tokio::test]
async fn a_manual_question_still_makes_exactly_one_call() {
    let w = World::new(true, 5).await;
    w.manual("manual question").await.expect("manual");
    assert_eq!(w.model.purposes(), ["private-question"]);
    assert_eq!(w.used().await, 1);
    assert_eq!(w.admitted_calls(), 1);
    assert!(w.view().await.automatic_runs.is_empty());
}

#[tokio::test]
async fn presentation_names_the_next_check_the_continued_step_and_each_questions_steps() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let shown = w.present().await;
    assert_eq!(shown[0].next_check, None);
    assert_eq!(shown[0].continued, None);
    assert!(shown[0].questions[0].steps.is_empty());
    let (run, question, _) = w.run().await;
    let answer = format!("answer {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    let shown = w.present().await;
    assert_eq!(shown[0].next_check, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[0].questions[0].steps, [CheckStepWire::AnswerReview]);
    w.raise_and_resume(6).await;
    w.start().await.expect("new explicit start");
    let shown = w.present().await;
    assert_eq!(shown[0].next_check, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[1].continued, Some(CheckStepWire::ContextCheck));
    assert_eq!(shown[1].next_check, None);
    assert!(shown[1].questions[0].steps.is_empty());
}

#[tokio::test]
async fn a_refusal_for_good_before_the_next_call_ends_the_continuing_run_as_interrupted() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    // The approval no longer covers the topic once the answer is in.
    ideapot_application::revoke_data_processing(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &human(OWNER),
        ideapot_application::RevokeDataProcessingApproval {
            topic_id: w.topic,
            provider: "openai".into(),
            purpose: "demo".into(),
            revoked_by: id(OWNER),
        },
        w.command(),
    )
    .await
    .expect("approval withdrawn");
    assert_eq!(
        w.answer_with(w.command(), run, question, "ANSWER-KEPT")
            .await,
        Err(Error::Denied)
    );
    // The answer is saved and nothing was charged for the refused call; the
    // run no longer says that it prepares a question.
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.used().await, 1);
    let view = w.view().await;
    let state = &view.automatic_runs[0];
    assert_eq!(state.state.status, AutomaticRunStatus::Interrupted);
    assert_eq!(state.questions[0].answer.as_deref(), Some("ANSWER-KEPT"));
}

#[tokio::test]
async fn the_last_slot_proposes_then_exhausts_and_the_open_question_stays_answerable() {
    let w = World::new(true, 3).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "first")
        .await
        .expect("answer");
    assert_eq!(w.used().await, 3);
    let (run, question, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Exhausted);
    let view = w.view().await;
    let shown = &view.automatic_runs[0];
    assert_eq!(shown.state.questions.len(), 2);
    assert!(
        shown.state.pending().is_some(),
        "the unanswered question shows"
    );
    // Propose, then end, in that order in the same batch: no proposal after.
    let events = w.run_events();
    let ended = events
        .iter()
        .position(|e| matches!(e, AutomaticRunEvent::Ended { .. }))
        .expect("ended");
    assert_eq!(ended, events.len() - 1);
    assert!(matches!(
        events[ended - 1],
        AutomaticRunEvent::QuestionProposed { .. }
    ));
    // The human answers it without a model call or a charge.
    let calls = w.model.calls();
    w.answer_with(w.command(), run, question, "last")
        .await
        .expect("answer exhausted");
    assert_eq!(w.model.calls(), calls);
    assert_eq!(w.used().await, 3);
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Exhausted, "never restarts");
    // A new start is refused by the shared budget before any call.
    assert_eq!(w.start().await, Err(Error::BudgetExhausted));
    assert_eq!(w.model.calls(), calls);
}

#[tokio::test]
async fn a_stopped_run_takes_no_answer_and_stop_is_idempotent() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let command = w.command();
    w.stop(run, command).await.expect("stop");
    w.stop(run, command).await.expect("stop retry");
    assert_eq!(w.stop(run, w.command()).await, Err(Error::Conflict));
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Stopped);
    let calls = w.model.calls();
    assert_eq!(
        w.answer_with(w.command(), run, question, "late").await,
        Err(Error::Conflict)
    );
    assert_eq!(w.model.calls(), calls);
    assert_eq!(w.used().await, 1, "the charge stays");
}

#[tokio::test]
async fn a_provider_failure_keeps_the_debit_closes_the_run_and_a_retry_never_resends() {
    let w = World::new(true, 5).await;
    *w.model.mode.lock() = Mode::Fail;
    let command = w.command();
    assert_eq!(
        w.start_as(OWNER, command).await,
        Err(Error::CallUnavailable)
    );
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.used().await, 1, "charged though the provider failed");
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::Interrupted);
    *w.model.mode.lock() = Mode::Distinct;
    assert_eq!(
        w.start_as(OWNER, command).await,
        Err(Error::CallInterrupted)
    );
    assert_eq!(w.model.calls(), 1, "no automatic resend");
    assert_eq!(w.used().await, 1);
    // Only a new explicit start asks again, with a new charge.
    w.start().await.expect("new start");
    assert_eq!(w.used().await, 2);
}

#[tokio::test]
async fn a_response_without_a_question_is_charged_and_typed() {
    let w = World::new(true, 5).await;
    *w.model.mode.lock() = Mode::Empty;
    assert_eq!(w.start().await, Err(Error::CallUnavailable));
    assert_eq!(w.used().await, 1);
    assert!(w
        .view()
        .await
        .automatic_runs
        .iter()
        .all(|run| run.state.questions.is_empty()));
}

#[tokio::test]
async fn a_repeated_question_in_the_run_is_covered_by_its_earlier_answer() {
    let w = World::new(true, 5).await;
    *w.model.mode.lock() = Mode::Same;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "already said")
        .await
        .expect("answer");
    let view = w.view().await;
    let shown = &view.automatic_runs[0];
    assert_eq!(shown.state.status, AutomaticRunStatus::Completed);
    assert_eq!(shown.state.questions.len(), 2);
    assert!(shown.questions[1].reused);
    assert_eq!(shown.questions[1].answer, None, "no reused body is exposed");
    assert!(
        shown.state.pending().is_none(),
        "no duplicate left unresolved"
    );
    assert_eq!(
        w.used().await,
        3,
        "the call was already made and stays charged"
    );
}

#[tokio::test]
async fn an_answer_without_an_input_budget_is_saved_and_closes_the_run() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    answer_automatic_question_with_progress(
        &w.ports(),
        &human(OWNER),
        AnswerAutomaticQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: w.session,
            run_id: run,
            question_id: question,
            command_id: w.command(),
            answer: "kept".into(),
            model_id: MODEL,
            input_budget: None,
        },
        &NoProgress,
    )
    .await
    .expect("saved");
    assert_eq!(w.model.calls(), 1, "no call");
    assert_eq!(w.used().await, 1);
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].questions[0].answer.as_deref(),
        Some("kept")
    );
    assert_eq!(
        view.automatic_runs[0].state.status,
        AutomaticRunStatus::Interrupted
    );
}

#[tokio::test]
async fn the_same_words_under_another_command_never_admit_a_second_call() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    *w.model.held.lock() = true;
    let (first_command, second_command) = (w.command(), w.command());
    let first = w.answer_with(first_command, run, question, "same words");
    let second = async {
        w.model.entered.notified().await;
        // The first command's answer is recorded and its call admitted and
        // held inside the provider.
        let refused = w
            .answer_with(second_command, run, question, "same words")
            .await;
        *w.model.held.lock() = false;
        w.model.release.notify_one();
        refused
    };
    let (first, second) = tokio::join!(first, second);
    first.expect("first command completes");
    assert_eq!(second, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 3, "start, review and next question");
    assert_eq!(w.used().await, 3);
}

#[tokio::test]
async fn presentation_is_owner_only_and_hides_nothing_current() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let view = w.view().await;
    let snapshot = w
        .store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .expect("topic");
    let impact = AiImpact::evaluate(id(OWNER), &snapshot, &view);
    let shown = present_automatic_runs(id(OWNER), &snapshot, &view, &impact);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].questions[0].question.is_some());
    let other = AiImpact::evaluate(id(OTHER), &snapshot, &view);
    assert!(present_automatic_runs(id(OTHER), &snapshot, &view, &other).is_empty());
}

#[tokio::test]
async fn a_question_resting_on_a_withdrawn_and_unshared_source_stays_hidden() {
    let w = World::new(true, 5).await;
    let (material, shares) = plant_shared_claim(&w).await;
    w.start().await.expect("start");
    async fn present(w: &World) -> Vec<ideapot_wire::AutomaticRunWire> {
        let view = w.view().await;
        let snapshot = w
            .store
            .workbench_snapshot(w.topic)
            .await
            .unwrap()
            .expect("topic");
        let impact = AiImpact::evaluate(id(OWNER), &snapshot, &view);
        present_automatic_runs(id(OWNER), &snapshot, &view, &impact)
    }
    let before = present(&w).await;
    assert!(
        before[0].questions[0].question.is_some(),
        "readable while shared"
    );

    withdraw_and_unshare(&w, material, &shares).await;
    for _ in 0..2 {
        let after = present(&w).await;
        let question = &after[0].questions[0];
        assert_eq!(
            (&question.question, &question.reason, &question.answer),
            (&None, &None, &None),
            "hidden on every re-read"
        );
    }
    // The owner's own rights are judged before the content: a hidden question
    // cannot be answered as if it were current.
    let (run, question, _) = w.run().await;
    assert_eq!(
        w.answer_with(w.command(), run, question, "late").await,
        Err(Error::NotFound)
    );
}

/// OWNER's memo, readable by every topic member.
async fn register_memo(w: &World, title: &str, body: &str) -> Uuid {
    w.wb(
        OWNER,
        WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: title.into(),
            body: body.into(),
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
}

/// The stored body of the first version of `material`.
fn memo_body(w: &World, material: Uuid) -> ContentRef {
    w.store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) if recorded.header.stream_id == material => {
                Some(event.body)
            }
            _ => None,
        })
        .expect("the registered material")
}

/// The question content of the `index`-th question of `run`.
fn run_question_ref(view: &AiSessionView, run: Uuid, index: usize) -> ContentRef {
    view.automatic_runs
        .iter()
        .find(|candidate| candidate.state.run_id == run)
        .expect("the run")
        .state
        .questions[index]
        .question
        .clone()
}

/// The recorded output of the automatic question `question`.
fn output_for<'v>(view: &'v AiSessionView, question: &ContentRef) -> &'v SessionTurn {
    view.automatic_question_outputs
        .iter()
        .find(|output| output.question_ref == *question)
        .expect("the question's output")
}

/// Appends a second `EvidenceUsed` fact for each of `outputs` that records it
/// as also made from `body`. The prompts of an automatic call carry
/// perspective records only (a claim that cites a material never carries the
/// material's text), so no real automatic call rests on a material's text
/// yet; the session read takes the latest provenance of an output, which is
/// what a prompt that had carried the text would have recorded.
async fn record_as_made_from(w: &World, body: &ContentRef, outputs: &[&SessionTurn]) {
    for output in outputs {
        let provenance = output.provenance.as_ref().expect("a recorded provenance");
        let mut used_content = provenance.used_content.clone();
        used_content.push(body.clone());
        let event = DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
            output_id: provenance.output_id.clone(),
            purpose: provenance.purpose.clone(),
            recipient_id: id(OWNER),
            model_id: MODEL.into(),
            assembly_version: "recorded-lineage".into(),
            used_content,
            used_event_ids: provenance.used_event_ids.clone(),
            authorization_position: 1,
            excluded_count: 0,
            excluded_reason: String::new(),
            facilitation_mode: provenance.facilitation_mode.clone(),
        });
        let n = w.command().as_u128();
        let version = w.view().await.version;
        w.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ideapot_application::ExpectedStreamVersion {
                    stream_id: w.session,
                    version,
                }],
                events: vec![ideapot_application::RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id: id(0xE000_0000_0000 + n),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: human(OWNER).actor,
                        recorded_at: 1,
                        stream_id: w.session,
                        payload: ideapot_application::canonicalize(&event),
                    },
                    event,
                }],
                content_writes: Vec::new(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: ideapot_application::IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: w.session.to_string(),
                        key: id(0xF000_0000_0000 + n),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .expect("the fixture fact is recorded");
    }
}

/// OWNER asks for the deletion of `material` and the stored text of
/// everything the request lists is erased.
async fn request_and_erase(w: &World, material: Uuid) {
    use ideapot_application::RecoveryRecordPort;
    let recorder =
        Arc::new(ideapot_application::testkit::recovery_memory::MemoryRecoveryRecord::default());
    recorder.init(id(0x5001)).await.unwrap();
    let recording = ideapot_application::RecordingCommitPort::new(w.store.clone(), recorder);
    ideapot_application::handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: &recording,
            reads: w.store.clone(),
            access: w.store.clone(),
            blobs: &w.blobs,
            content_store: w.store.as_ref(),
            extraction: &w.extraction,
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OWNER),
        WorkbenchCommandWire {
            command_id: w.command(),
            topic_id: w.topic,
            action: WorkbenchActionWire::RequestMaterialDeletion {
                material_id: material,
            },
        },
    )
    .await
    .expect("the request is accepted");
    let request = w
        .store
        .events()
        .into_iter()
        .find(|recorded| {
            recorded.header.stream_id == material
                && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
        })
        .expect("the request event")
        .header
        .event_id;
    let snapshot = w
        .store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .expect("topic");
    let targets = ideapot_application::RemovalTargets::trace(&snapshot, w.store.as_ref(), request)
        .await
        .unwrap()
        .expect("the request is in the ledger");
    let report = ideapot_application::erase_requested(w.store.as_ref(), &targets).await;
    assert!(report.texts_removed(), "{report:?}");
}

#[tokio::test]
async fn erased_automatic_outputs_read_without_text_and_an_unrelated_run_is_unchanged() {
    let w = World::new(true, 6).await;
    let unrelated = register_memo(&w, "Unrelated memo", "UNRELATED-MEMO-BODY").await;
    // Run A asks one question and is stopped. The memo to be erased is
    // registered afterwards, so run A's prompt (which offers every readable
    // memo as existing evidence) never carried it. Run B is asked, answered
    // (review and scope check) and asks a second question that stays open.
    w.start().await.expect("start run A");
    let (run_a, ..) = w.run().await;
    w.stop(run_a, w.command()).await.expect("stop run A");
    let erased = register_memo(&w, "Erased memo", "ERASED-MEMO-BODY").await;
    w.start().await.expect("start run B");
    let (run_b, first, _) = w.run().await;
    let answer = format!("ERASED-ANSWER-SENTINEL {MARKER}");
    w.answer_with(w.command(), run_b, first, &answer)
        .await
        .expect("answer");
    let (_, second, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::WaitingForAnswer);
    assert_eq!(
        w.model.purposes(),
        [
            "automatic-question",
            "automatic-question",
            "automatic-answer-review",
            "automatic-context-check",
            "automatic-question"
        ]
    );
    let view = w.view().await;
    let a_question = run_question_ref(&view, run_a, 0);
    let first_question = run_question_ref(&view, run_b, 0);
    let second_question = run_question_ref(&view, run_b, 1);
    let steps: Vec<&SessionTurn> = view.automatic_step_outputs.iter().collect();
    assert_eq!(steps.len(), 2, "the review and the scope check");
    // Run A rests on the unrelated memo; the first question of run B and both
    // of its steps rest on the memo to be deleted. The second question of run
    // B carried them and so rests on it through them.
    record_as_made_from(
        &w,
        &memo_body(&w, unrelated),
        &[output_for(&view, &a_question)],
    )
    .await;
    record_as_made_from(
        &w,
        &memo_body(&w, erased),
        &[output_for(&view, &first_question), steps[0], steps[1]],
    )
    .await;
    let before = w.present().await;
    assert_eq!(before.len(), 2);
    for question in &before[1].questions {
        assert!(question.question.is_some() && question.reason.is_some());
    }
    assert!(before[1].questions[0].answer.is_some());
    assert!(before[1].questions[1].answerable);
    let texts: Vec<String> = before[1]
        .questions
        .iter()
        .flat_map(|question| [&question.question, &question.reason, &question.answer])
        .flatten()
        .cloned()
        .collect();
    assert!(texts
        .iter()
        .any(|text| text.contains("ERASED-ANSWER-SENTINEL")));
    let held = w.view().await;
    for stored in ["OPEN-SCOPE-ITEM", "SCOPE-FINDING"] {
        assert!(
            held.automatic_step_outputs
                .iter()
                .any(|step| step.answer.contains(stored)),
            "{stored} is stored before the erasure"
        );
    }

    request_and_erase(&w, erased).await;
    let (calls, used) = (w.model.calls(), w.used().await);

    // The session still reads and the erased outputs carry no text.
    let after_view = w.view().await;
    let snapshot = w
        .store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .expect("topic");
    let impact = AiImpact::evaluate(id(OWNER), &snapshot, &after_view);
    let withheld = ModelAnswer::withheld();
    for question in [&first_question, &second_question] {
        let output = output_for(&after_view, question);
        assert!(impact.withholds(output.answer_ref.content_id));
        assert_eq!(w.store.content(&output.question_ref), None);
        assert_eq!(w.store.content(&output.answer_ref), None);
        assert_eq!(output.question, "");
        assert_eq!(
            serde_json::from_str::<ModelAnswer>(&output.answer).unwrap(),
            withheld
        );
    }
    assert_eq!(after_view.automatic_step_outputs.len(), 2);
    for step in &after_view.automatic_step_outputs {
        assert!(impact.withholds(step.answer_ref.content_id));
        assert_eq!(w.store.content(&step.answer_ref), None);
        assert_eq!(
            serde_json::from_str::<ModelAnswer>(&step.answer).unwrap(),
            withheld
        );
    }
    // Run A rests on another memo: its text, its stored body and its
    // judgment are what they were.
    let (a_before, a_after) = (
        output_for(&view, &a_question),
        output_for(&after_view, &a_question),
    );
    assert_eq!(
        (&a_after.question, &a_after.answer),
        (&a_before.question, &a_before.answer)
    );
    assert!(w.store.content(&a_after.question_ref).is_some());
    assert!(w.store.content(&a_after.answer_ref).is_some());
    assert!(!impact.withholds(a_after.answer_ref.content_id));
    assert!(!impact.is_stale(a_after.answer_ref.content_id));

    // The owner's presentation reads, shows none of the erased text and
    // leaves the unrelated run as it was.
    let after = w.present().await;
    assert_eq!(after.len(), 2);
    assert_eq!(after[0], before[0], "the unrelated run reads as it did");
    assert_eq!(after[1].run_id, before[1].run_id);
    assert_eq!(after[1].status, before[1].status);
    for (shown, was) in after[1].questions.iter().zip(&before[1].questions) {
        assert_eq!(
            (&shown.question, &shown.reason, &shown.answer),
            (&None, &None, &None)
        );
        assert!(!shown.answerable);
        assert_eq!(shown.steps, was.steps, "what was finished is still told");
    }
    let shown = format!("{:?}", after[1]);
    for text in &texts {
        assert!(!shown.contains(text.as_str()), "{text}");
    }

    // The erased open question is not answerable as if it were current.
    assert_eq!(
        w.answer_with(w.command(), run_b, second, "late").await,
        Err(Error::NotFound)
    );
    assert_eq!((w.model.calls(), w.used().await), (calls, used));
}

#[tokio::test]
async fn an_exhausted_run_whose_outputs_were_erased_is_not_continued_and_nothing_of_it_is_sent() {
    let w = World::new(true, 3).await;
    let erased = register_memo(&w, "Erased memo", "ERASED-MEMO-BODY").await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("ERASED-ANSWER-SENTINEL {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    w.assert_exhausted_at(
        question,
        CheckStep::NextQuestion,
        &[CheckStep::AnswerReview, CheckStep::ContextCheck],
    )
    .await;
    let view = w.view().await;
    let mut outputs: Vec<&SessionTurn> = view.automatic_question_outputs.iter().collect();
    outputs.extend(&view.automatic_step_outputs);
    assert_eq!(
        outputs.len(),
        3,
        "the question, the review, the scope check"
    );
    record_as_made_from(&w, &memo_body(&w, erased), &outputs).await;
    let ended = w.view().await.automatic_runs[0].state.clone();

    request_and_erase(&w, erased).await;
    w.raise_and_resume(8).await;
    let calls = w.model.calls();
    w.start().await.expect("a new explicit start");

    // The ended run is not taken over: the new run starts clean at its first
    // question and nothing of the erased outputs or of the answer is sent.
    assert_eq!(w.model.calls(), calls + 1);
    let requests = w.model.requests.lock().clone();
    assert_eq!(requests[calls].purpose, "automatic-question");
    assert_eq!(step_of(&requests[calls].data), Some(1));
    for request in &requests[calls..] {
        let sent = format!("{}\n{}", request.instructions, request.data);
        for absent in [
            "ERASED-ANSWER-SENTINEL",
            "OPEN-SCOPE-ITEM",
            "SETTLED-WITH-OPEN",
            "SCOPE-FINDING",
            "What is unclear at step 1?",
        ] {
            assert!(!sent.contains(absent), "{absent}");
        }
    }
    let after = w.view().await;
    assert_eq!(after.automatic_runs.len(), 2);
    assert!(after.automatic_runs[1].state.continued.is_none());
    assert_eq!(
        after.automatic_runs[0].state, ended,
        "the ended run keeps its target"
    );
}

#[tokio::test]
async fn the_scope_check_prompt_carries_the_records_it_compares_the_open_items_with() {
    let w = World::new(true, 6).await;
    plant_shared_claim(&w).await;
    w.start().await.expect("start");
    assert!(
        w.model.requests.lock()[0]
            .data
            .contains("Demand is unknown"),
        "the question rested on the perspective record"
    );
    let (run, question, _) = w.run().await;
    let answer = format!("ANSWER-TEXT {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    let requests = w.model.requests.lock().clone();
    let check = &requests[2].data;
    assert_eq!(requests[2].purpose, "automatic-context-check");
    let at = |needle: &str| {
        check
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} missing"))
    };
    let order = [
        at("The question the member answered: What is unclear at step 1?\n"),
        at(&format!("The member's answer: {answer}\n")),
        at("What the review settled: SETTLED-WITH-OPEN\n"),
        at("사안: 서울 TITLE-SENTINEL\n사안 목적: PURPOSE-SENTINEL\n"),
        at("관점 기록:\n"),
    ];
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    assert!(check.contains("Demand is unknown"));
    // The review reads the question, the topic and the perspective too.
    let review = &requests[1].data;
    assert!(review.contains("The question the member answered: What is unclear at step 1?"));
    assert!(review.contains("사안: 서울 TITLE-SENTINEL"));
    assert!(review.contains("Demand is unknown"));
}

#[tokio::test]
async fn a_continued_scope_check_prompt_carries_the_earlier_question_answer_settled_items_and_perspective(
) {
    let w = World::new(true, 2).await;
    plant_shared_claim(&w).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("answer {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    w.raise_and_resume(6).await;
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    let requests = w.model.requests.lock().clone();
    assert_eq!(requests[calls].purpose, "automatic-context-check");
    let check = &requests[calls].data;
    assert!(check.contains("The question the member answered: What is unclear at step 1?"));
    assert!(check.contains(&format!("The member's answer: {answer}\n")));
    assert!(check.contains("What the review settled: SETTLED-WITH-OPEN\n"));
    assert!(check.contains("Demand is unknown"));
}

#[tokio::test]
async fn a_scope_check_without_findings_is_recorded_and_the_next_question_follows() {
    let w = World::new(true, 5).await;
    *w.model.empty_findings.lock() = true;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, &format!("answer {MARKER}"))
        .await
        .expect("an empty finding list is a valid check");
    assert_eq!(
        w.model.purposes(),
        [
            "automatic-question",
            "automatic-answer-review",
            "automatic-context-check",
            "automatic-question"
        ]
    );
    assert_eq!(w.used().await, 4);
    let view = w.view().await;
    let state = &view.automatic_runs[0].state;
    assert_eq!(state.status, AutomaticRunStatus::WaitingForAnswer);
    assert_eq!(
        state.questions[0].steps,
        [
            CheckStep::AnswerReview,
            CheckStep::ContextCheck,
            CheckStep::NextQuestion
        ]
    );
    let check: AutomaticContextCheck =
        serde_json::from_str(&view.automatic_step_outputs[1].answer).expect("check output");
    assert!(check.findings.is_empty());
    assert!(w.model.requests.lock()[3].data.contains("Findings: none"));
}

#[tokio::test]
async fn the_next_question_records_the_step_outputs_its_notes_came_from() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, &format!("answer {MARKER}"))
        .await
        .expect("answer");
    let view = w.view().await;
    assert_eq!(view.automatic_step_outputs.len(), 2);
    let next = view
        .automatic_question_outputs
        .last()
        .expect("the next question");
    let used = &next.provenance.as_ref().expect("provenance").used_content;
    for step_output in &view.automatic_step_outputs {
        assert!(
            used.contains(&step_output.answer_ref),
            "the memo's source is a dependency of the next question"
        );
    }
}

#[tokio::test]
async fn a_next_question_that_carried_only_the_notes_is_stale_once_its_step_outputs_are() {
    let w = World::new(true, 5).await;
    let (material, shares) = plant_shared_claim_with_body(&w, &"long claim ".repeat(40)).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    // The budget is too small for the next question's prompt to carry the
    // long claim record or the question-and-answer exchange. The review notes
    // still fit, so the next question rests on the step outputs alone.
    let answer = format!("{} {MARKER}", "long answer ".repeat(30));
    w.answer_with_budget(w.command(), run, question, &answer, 300)
        .await
        .expect("answer");
    let requests = w.model.requests.lock().clone();
    assert_eq!(requests[3].purpose, "automatic-question");
    let next = &requests[3].data;
    assert!(!next.contains("long claim"));
    assert!(!next.contains(&answer));
    assert!(next.contains("Note (Answer review): "));
    assert!(next.contains("Note (Context check): "));

    // The claim's source goes away: the step outputs are no longer current,
    // and the next question that read them is not either.
    withdraw_and_unshare(&w, material, &shares).await;
    let view = w.view().await;
    let snapshot = w
        .store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .expect("topic");
    let impact = AiImpact::evaluate(id(OWNER), &snapshot, &view);
    assert_eq!(view.automatic_step_outputs.len(), 2);
    for step in &view.automatic_step_outputs {
        assert!(impact.is_stale(step.answer_ref.content_id));
    }
    let last = view
        .automatic_question_outputs
        .last()
        .expect("the next question");
    assert!(
        impact
            .stale(last.answer_ref.content_id)
            .contains(&AiStaleReasonWire::DependsOnStaleAnswer),
        "losing the step outputs reaches the question that read them"
    );
}

#[tokio::test]
async fn a_continued_run_reuses_the_carried_question_when_the_next_one_repeats_it() {
    let w = World::new(true, 2).await;
    *w.model.mode.lock() = Mode::Same;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, &format!("answer {MARKER}"))
        .await
        .expect("answer");
    w.raise_and_resume(6).await;
    w.start().await.expect("new explicit start");
    let view = w.view().await;
    let new = &view.automatic_runs[1];
    assert!(new.state.continued.is_some());
    assert_eq!(new.state.questions.len(), 1);
    assert!(new.questions[0].reused, "the carried answer covers it");
    assert_eq!(new.state.status, AutomaticRunStatus::Completed);
    assert!(new.state.pending().is_none(), "nothing left pending");
}

fn record_claim(body: &str, evidence: Vec<MaterialCitationWire>) -> WorkbenchActionWire {
    WorkbenchActionWire::RecordClaim {
        body: body.into(),
        form: "Claim".into(),
        state: "Uncertainty".into(),
        evidence,
        condition: None,
        scope: None,
        review_result: None,
        interprets: Vec::new(),
    }
}

fn citing(material_id: Uuid) -> Vec<MaterialCitationWire> {
    vec![MaterialCitationWire {
        material_id,
        version: 1,
    }]
}

/// OTHER's fetched web page, cited by one of OTHER's claims; a second claim
/// of OTHER cites nothing. The owner cannot read the page.
async fn plant_connector_claims(w: &World) {
    let page = id(950);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        page,
        id(OTHER),
        "CONNECTOR-TITLE",
        "CONNECTOR-BODY",
    )
    .await;
    w.wb(OTHER, record_claim("CONNECTOR-CLAIM-BODY", citing(page)))
        .await;
    w.wb(OTHER, record_claim("PLAIN-CLAIM-BODY", Vec::new()))
        .await;
}

#[tokio::test]
async fn records_resting_on_a_connector_material_never_reach_an_automatic_prompt() {
    use ideapot_application::services::context_assembler::WITHHELD_RECORDS_NOTICE;

    let w = World::new(true, 6).await;
    plant_connector_claims(&w).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, &format!("ANSWER {MARKER}"))
        .await
        .expect("answer");
    let requests = w.model.requests.lock().clone();
    assert_eq!(
        w.model.purposes()[..3],
        [
            "automatic-question",
            "automatic-answer-review",
            "automatic-context-check"
        ]
    );
    for request in &requests {
        let sent = format!("{}\n{}", request.instructions, request.data);
        for absent in ["CONNECTOR-BODY", "CONNECTOR-TITLE", "CONNECTOR-CLAIM-BODY"] {
            assert!(!sent.contains(absent), "{}: {absent}", request.purpose);
        }
        // Every prompt of the run says records were withheld.
        assert!(
            request.instructions.contains(WITHHELD_RECORDS_NOTICE),
            "{}",
            request.purpose
        );
    }
    assert!(requests[0].data.contains("PLAIN-CLAIM-BODY"));
}

#[tokio::test]
async fn the_same_automatic_run_over_a_file_material_is_unchanged() {
    let w = World::new(true, 6).await;
    plant_shared_claim_with_body(&w, "FILE-CLAIM-BODY").await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, &format!("ANSWER {MARKER}"))
        .await
        .expect("answer");
    let requests = w.model.requests.lock().clone();
    assert!(requests[0].data.contains("FILE-CLAIM-BODY"));
    for request in &requests {
        assert!(
            !request.instructions.contains("were withheld"),
            "{}",
            request.purpose
        );
    }
}

#[tokio::test]
async fn an_earlier_exchange_resting_on_a_connector_material_is_not_carried_into_a_new_run() {
    for connector in [true, false] {
        let w = World::new(true, 2).await;
        let claim = w
            .wb(OTHER, record_claim("HISTORY-CLAIM-BODY", Vec::new()))
            .await;
        w.start().await.expect("start");
        let (run, question, _) = w.run().await;
        w.answer_with(w.command(), run, question, "서울 ANSWER-SENTINEL")
            .await
            .expect("answer");
        // After the exchange, the claim it rested on is reviewed to cite the page.
        let page = if connector {
            let page = id(951);
            ideapot_application::testkit::connector_stub::seed_connector_material(
                w.store.as_ref(),
                w.store.as_ref(),
                w.topic,
                page,
                id(OTHER),
                "History page",
                "HISTORY-PAGE-BODY",
            )
            .await;
            page
        } else {
            w.wb(
                OTHER,
                WorkbenchActionWire::RegisterMaterial {
                    filename: "memo.md".into(),
                    title: "History file".into(),
                    body: "HISTORY-FILE-BODY".into(),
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
        };
        w.wb(
            OTHER,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version: 1,
                condition: None,
                state: "Uncertainty".into(),
                evidence: citing(page),
                result: "Looked again".into(),
                interprets: None,
            },
        )
        .await;
        w.raise_and_resume(6).await;
        let calls = w.model.calls();
        w.start().await.expect("new explicit start");
        let first = w.model.requests.lock()[calls].clone();
        assert_eq!(first.purpose, "automatic-question");
        let sent = format!("{}\n{}", first.instructions, first.data);
        if connector {
            // The earlier question and answer rested on the claim, which now
            // rests on the page: the new run starts clean.
            for absent in [
                "서울 ANSWER-SENTINEL",
                "What is unclear at step 1?",
                "HISTORY-CLAIM-BODY",
                "HISTORY-PAGE-BODY",
            ] {
                assert!(!sent.contains(absent), "{absent}");
            }
            let view = w.view().await;
            assert!(view.automatic_runs[1].state.continued.is_none());
        } else {
            for present in [
                "서울 ANSWER-SENTINEL",
                "What is unclear at step 1?",
                "HISTORY-CLAIM-BODY",
            ] {
                assert!(sent.contains(present), "{present}");
            }
        }
    }
}

#[tokio::test]
async fn a_scope_check_whose_review_rested_on_a_connector_material_is_not_continued_or_sent() {
    let w = World::new(true, 2).await;
    // The claim exists before the question, so the question and the review
    // that follows both rest on it.
    let claim = w
        .wb(OTHER, record_claim("REVIEWED-CLAIM-BODY", Vec::new()))
        .await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("ANSWER-SENTINEL {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("answer");
    w.assert_exhausted_at(
        question,
        CheckStep::ContextCheck,
        &[CheckStep::AnswerReview],
    )
    .await;
    let page = id(952);
    ideapot_application::testkit::connector_stub::seed_connector_material(
        w.store.as_ref(),
        w.store.as_ref(),
        w.topic,
        page,
        id(OTHER),
        "Later page",
        "LATER-PAGE-BODY",
    )
    .await;
    w.wb(
        OTHER,
        WorkbenchActionWire::ReviewClaim {
            claim_id: claim,
            version: 1,
            condition: None,
            state: "Uncertainty".into(),
            evidence: citing(page),
            result: "Looked again".into(),
            interprets: None,
        },
    )
    .await;
    w.raise_and_resume(6).await;
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    // The scope check is never dispatched: the run starts clean and nothing
    // of the review, the answer or the claim is sent.
    assert!(!w.model.purposes()[calls..].contains(&"automatic-context-check".to_owned()));
    for request in &w.model.requests.lock()[calls..] {
        let sent = format!("{}\n{}", request.instructions, request.data);
        for absent in [
            "OPEN-SCOPE-ITEM",
            "ANSWER-SENTINEL",
            "REVIEWED-CLAIM-BODY",
            "LATER-PAGE-BODY",
        ] {
            assert!(!sent.contains(absent), "{absent}");
        }
    }
    let view = w.view().await;
    assert!(view
        .automatic_runs
        .last()
        .unwrap()
        .state
        .continued
        .is_none());
}

// ── Existing evidence that makes a proposed question unnecessary ────────────

use ideapot_domain::automatic_questions::CoveringEvidence;
use ideapot_wire::{
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    CoveredByWire,
};

async fn register_material(w: &World, who: u128, title: &str, audience: &str) -> Uuid {
    w.wb(
        who,
        WorkbenchActionWire::RegisterMaterial {
            filename: "evidence.md".into(),
            title: title.into(),
            body: format!("BODY-OF-{title}"),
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

async fn topic_version(w: &World) -> u64 {
    w.store
        .workbench_snapshot(w.topic)
        .await
        .unwrap()
        .expect("topic")
        .access
        .facts
        .version
}

async fn understand(w: &World, who: u128, action: UnderstandingActionWire) -> Uuid {
    ideapot_application::handle_understanding(
        w.store.as_ref(),
        ideapot_application::UnderstandingReads {
            reads: w.store.clone(),
            access: w.store.clone(),
            sessions: None,
        },
        &w.ids,
        w.clock.as_ref(),
        &human(who),
        UnderstandingCommandWire {
            command_id: w.command(),
            topic_id: w.topic,
            action,
        },
    )
    .await
    .expect("understanding record")
    .target_id
}

/// `who`'s understanding check at the topic version of this moment.
async fn align(w: &World, who: u128) -> Uuid {
    let question = understand(
        w,
        who,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "What is settled?".into(),
        },
    )
    .await;
    let version = topic_version(w).await;
    understand(
        w,
        who,
        UnderstandingActionWire::RecordAlignment {
            topic_version: version,
            answers: vec![KeyQuestionAnswerInputWire {
                question_id: question,
                answer: "CHECK-ANSWER".into(),
                meaning_unclear: false,
            }],
            reason: "CHECK-REASON".into(),
            personal: None,
        },
    )
    .await
}

fn material_handle(material: Uuid) -> String {
    format!("material:{material}:1")
}

fn check_handle(alignment: Uuid) -> String {
    format!("understanding-check:{alignment}")
}

/// Starts a run on which the model proposes one question and names `names`,
/// then returns the run as the owner reads it.
async fn proposed_with(w: &World, names: Names) -> ideapot_wire::AutomaticQuestionWire {
    *w.model.names.lock() = names;
    w.start().await.expect("start");
    let shown = w.present().await;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].questions.len(), 1);
    shown[0].questions[0].clone()
}

/// The run's one question was recorded for the model call but is not asked.
async fn assert_covered(w: &World, shown: &ideapot_wire::AutomaticQuestionWire) {
    let run = w.present().await.remove(0);
    assert_eq!(run.status, ideapot_wire::AutomaticRunStatusWire::Completed);
    assert_eq!(shown.answer, None);
    assert!(!shown.reused);
    assert!(shown.answerable, "the owner can still answer it");
    let view = w.view().await;
    assert!(
        view.automatic_runs[0].state.pending().is_none(),
        "a covered question is not left waiting"
    );
    assert!(w
        .run_events()
        .iter()
        .any(|event| matches!(event, AutomaticRunEvent::QuestionCovered { .. })));
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.used().await, 1, "the one call stays charged");
}

/// The run's one question is asked as ever.
async fn assert_asked(w: &World, shown: &ideapot_wire::AutomaticQuestionWire) {
    assert!(shown.covered_by.is_empty());
    assert!(shown.answerable);
    let (_, _, status) = w.run().await;
    assert_eq!(status, AutomaticRunStatus::WaitingForAnswer);
    assert!(w.view().await.automatic_runs[0].state.pending().is_some());
    assert!(!w
        .run_events()
        .iter()
        .any(|event| matches!(event, AutomaticRunEvent::QuestionCovered { .. })));
}

#[tokio::test]
async fn a_material_the_owner_can_read_covers_a_question_the_model_names_it_for() {
    let w = World::new(true, 5).await;
    let material = register_material(&w, OWNER, "Covering", "Topic members").await;
    let shown = proposed_with(&w, Names::Offered).await;
    assert_eq!(
        shown.covered_by,
        vec![CoveredByWire::Material {
            material_id: material,
            version: 1
        }]
    );
    assert_covered(&w, &shown).await;
    let prompt = w.model.requests.lock()[0].data.clone();
    assert!(
        prompt.contains("BODY-OF-Covering"),
        "the material was offered"
    );
    // The owner can still take the question: answering records it and calls nothing.
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "my own answer")
        .await
        .expect("answer");
    assert_eq!(w.model.calls(), 1);
    let shown = w.present().await.remove(0).questions.remove(0);
    assert_eq!(shown.answer.as_deref(), Some("my own answer"));
}

#[tokio::test]
async fn the_owners_own_current_understanding_check_covers_a_question_the_model_names_it_for() {
    let w = World::new(true, 5).await;
    let alignment = align(&w, OWNER).await;
    let shown = proposed_with(&w, Names::Offered).await;
    assert_eq!(
        shown.covered_by,
        vec![CoveredByWire::UnderstandingCheck {
            topic_version: topic_version(&w).await
        }]
    );
    assert_covered(&w, &shown).await;
    let named = w.run_events().into_iter().find_map(|event| match event {
        AutomaticRunEvent::QuestionCovered { evidence, .. } => Some(evidence),
        _ => None,
    });
    assert!(matches!(
        named.as_deref(),
        Some([CoveringEvidence::UnderstandingCheck { alignment_id, .. }]) if *alignment_id == alignment
    ));
    let prompt = w.model.requests.lock()[0].data.clone();
    assert!(prompt.contains("CHECK-REASON"));
}

#[tokio::test]
async fn a_withdrawn_material_is_no_evidence_and_the_question_is_asked() {
    let w = World::new(true, 5).await;
    let material = register_material(&w, OWNER, "Withdrawn", "Topic members").await;
    w.wb(
        OWNER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: material,
            reason: "Retracted".into(),
        },
    )
    .await;
    // The same proposal naming it: it was never offered, so it is ignored.
    let shown = proposed_with(&w, Names::Fixed(vec![material_handle(material)])).await;
    assert_asked(&w, &shown).await;
    assert!(!w.model.requests.lock()[0]
        .data
        .contains("BODY-OF-Withdrawn"));
}

#[tokio::test]
async fn a_check_of_an_older_topic_version_is_no_evidence_and_the_question_is_asked() {
    let w = World::new(true, 5).await;
    let alignment = align(&w, OWNER).await;
    // The topic moves on: the check no longer speaks for the current version.
    w.store
        .set_handle(id(3), String::from("member-handle-3-zq"));
    let before = topic_version(&w).await;
    handle_membership(
        w.store.as_ref(),
        w.store.clone(),
        &w.ids,
        w.clock.as_ref(),
        &human(OWNER),
        MembershipRequest {
            command_id: w.command(),
            topic_id: w.topic,
            member_id: id(3),
            action: MembershipAction::Admit,
        },
    )
    .await
    .expect("admit");
    assert!(topic_version(&w).await > before);
    let shown = proposed_with(&w, Names::Fixed(vec![check_handle(alignment)])).await;
    assert_asked(&w, &shown).await;
    assert!(!w.model.requests.lock()[0].data.contains("CHECK-REASON"));
}

#[tokio::test]
async fn another_members_understanding_check_is_never_evidence() {
    let w = World::new(true, 5).await;
    let other = align(&w, OTHER).await;
    let shown = proposed_with(&w, Names::Fixed(vec![check_handle(other)])).await;
    assert_asked(&w, &shown).await;
    assert!(!w.model.requests.lock()[0].data.contains("CHECK-REASON"));
}

#[tokio::test]
async fn evidence_the_prompt_never_offered_is_ignored_even_beside_offered_evidence() {
    let w = World::new(true, 5).await;
    let material = register_material(&w, OWNER, "Visible", "Topic members").await;
    let hidden = register_material(&w, OTHER, "Hidden", "Only me").await;
    let invented = Uuid::from_u128(0xDEAD);
    let shown = proposed_with(
        &w,
        Names::Fixed(vec![
            material_handle(material),
            material_handle(invented),
            material_handle(hidden),
        ]),
    )
    .await;
    assert_asked(&w, &shown).await;
    let prompt = w.model.requests.lock()[0].data.clone();
    assert!(prompt.contains("BODY-OF-Visible"));
    assert!(!prompt.contains("BODY-OF-Hidden"), "never offered");
    // Naming only what is not offered is ignored as well.
    let w = World::new(true, 5).await;
    let hidden = register_material(&w, OTHER, "Hidden", "Only me").await;
    let shown = proposed_with(&w, Names::Fixed(vec![material_handle(hidden)])).await;
    assert_asked(&w, &shown).await;
}

#[tokio::test]
async fn evidence_that_is_merely_present_does_not_cover_the_question() {
    let w = World::new(true, 5).await;
    register_material(&w, OWNER, "Present", "Topic members").await;
    align(&w, OWNER).await;
    let shown = proposed_with(&w, Names::Nothing).await;
    assert_asked(&w, &shown).await;
    // Offered, not relied on.
    assert!(w.model.requests.lock()[0].data.contains("BODY-OF-Present"));
}

/// OTHER's private material shared with OWNER alone, with no claim over it.
async fn share_material_only(w: &World, title: &str, body: &str) -> (Uuid, Vec<Uuid>) {
    let material = w
        .wb(
            OTHER,
            WorkbenchActionWire::RegisterMaterial {
                filename: "shared.md".into(),
                title: title.into(),
                body: body.into(),
                audience: "Only me".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        )
        .await;
    let sharing = ideapot_application::SharingService::new(
        w.store.clone(),
        w.store.clone() as Arc<dyn AiSessionReadPort>,
        w.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = sharing
        .preview(
            id(OTHER),
            ideapot_wire::sharing::SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(OWNER)],
            },
        )
        .await
        .expect("preview");
    let shares = ideapot_application::handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OTHER),
        ShareItemsWire {
            command_id: w.command(),
            topic_id: w.topic,
            items,
            recipients: vec![id(OWNER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share");
    (material, shares)
}

async fn stop_share(w: &World, share: Uuid) {
    ideapot_application::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            ids: &w.ids,
            clock: w.clock.as_ref(),
        },
        &human(OTHER),
        StopSharingWire {
            command_id: w.command(),
            topic_id: w.topic,
            share_id: share,
        },
    )
    .await
    .expect("stop sharing");
}

#[tokio::test]
async fn a_question_offered_a_shared_material_keeps_no_readable_text_once_the_share_stops() {
    let w = World::new(true, 5).await;
    let (_, shares) = share_material_only(&w, "Shared", "BODY-OF-Shared").await;
    // Offered but not named: the question is asked and rests on it anyway.
    let shown = proposed_with(&w, Names::Nothing).await;
    assert!(w.model.requests.lock()[0].data.contains("BODY-OF-Shared"));
    assert!(shown.question.is_some() && shown.reason.is_some());
    stop_share(&w, shares[0]).await;
    let after = w.present().await.remove(0).questions.remove(0);
    assert_eq!(
        (&after.question, &after.reason, after.answerable),
        (&None, &None, false),
        "text that was derived from the shared original is no longer readable"
    );
}

#[tokio::test]
async fn a_material_too_large_for_the_input_budget_is_left_out_without_failing_or_binding_the_question(
) {
    let w = World::new(true, 5).await;
    let huge = "H".repeat(2 * BUDGET as usize);
    let (material, shares) = share_material_only(&w, "Huge", &huge).await;
    let shown = proposed_with(&w, Names::Nothing).await;
    assert!(
        !w.model.requests.lock()[0].data.contains("HHHH"),
        "the oversized body is not sent"
    );
    assert!(shown.question.is_some());
    // The call's commit does not guard the stream of a material it never sent.
    let guarded = w.commit.batches.lock().iter().any(|batch| {
        batch
            .expected_versions
            .iter()
            .any(|expected| expected.stream_id == material)
    });
    assert!(!guarded, "the omitted material's stream is guarded");
    // It was no input, so its share stopping leaves the question as it was.
    stop_share(&w, shares[0]).await;
    let after = w.present().await.remove(0).questions.remove(0);
    assert!(after.question.is_some() && after.answerable);
}

// Another tab commits to the session between a step's read and its admission.

impl World {
    /// Before the admission whose command type ends with `suffix`, another
    /// command asks one manual question (taking a unit) and, when `stop` names
    /// a run, the owner stops it.
    fn race_before(&self, suffix: &'static str, stop: Option<Uuid>) {
        self.race_with(suffix, stop, false);
    }

    /// As `race_before`, and when `move_topic` is set the topic version moves
    /// too (a new member is admitted).
    fn race_with(&self, suffix: &'static str, stop: Option<Uuid>, move_topic: bool) {
        let topic = self.topic;
        let store = self.store.clone();
        let clock = self.clock.clone();
        let session = self.session;
        let command = Uuid::from_u128(0xFACE_0000);
        let run = Box::new(move || {
            Box::pin(async move {
                let ids = FakeId::new(9_000_000_000, 9_000_000_000);
                let model = Recorder::new();
                ask_question_with_progress(
                    &AiSessionModelPorts {
                        commit: store.as_ref(),
                        reader: store.as_ref(),
                        workbench: store.as_ref(),
                        content: store.as_ref(),
                        model: &model,
                        ids: &ids,
                        clock: clock.as_ref(),
                    },
                    &human(OWNER),
                    AskQuestionRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: session,
                        command_id: command,
                        question: "race question".into(),
                        objection_id: None,
                        facilitation_mode: None,
                        model_id: MODEL,
                        input_budget: Some(BUDGET),
                    },
                    &NoProgress,
                )
                .await
                .expect("the racing question");
                if move_topic {
                    handle_membership(
                        store.as_ref(),
                        store.clone(),
                        &ids,
                        clock.as_ref(),
                        &human(OWNER),
                        MembershipRequest {
                            command_id: Uuid::from_u128(0xFACE_0002),
                            topic_id: topic,
                            member_id: id(3),
                            action: MembershipAction::Admit,
                        },
                    )
                    .await
                    .expect("the racing membership");
                }
                if let Some(run_id) = stop {
                    stop_automatic_questions(
                        &AiSessionCommandPorts {
                            commit: store.as_ref(),
                            reader: store.as_ref(),
                            ids: &ids,
                            clock: clock.as_ref(),
                        },
                        &human(OWNER),
                        StopAutomaticQuestionsRequest {
                            session_id: session,
                            run_id,
                            command_id: Uuid::from_u128(0xFACE_0001),
                        },
                    )
                    .await
                    .expect("the racing stop");
                }
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
        });
        *self.commit.race.lock() = Some(Race { suffix, run });
    }
}

#[tokio::test]
async fn the_last_unit_taken_before_the_review_ends_the_run_exhausted_at_the_review() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("AnswerReview", None);
    let result = w
        .answer_with(w.command(), run, question, "kept answer")
        .await
        .expect("the saved state is the normal result");
    assert_eq!(result.remaining, 0);
    assert_eq!(w.model.calls(), 1, "the review never reached the provider");
    assert_eq!(w.used().await, 2, "only the racing question is charged");
    assert_eq!(w.admitted_calls(), 2);
    w.assert_exhausted_at(question, CheckStep::AnswerReview, &[])
        .await;
    assert_eq!(
        w.view().await.automatic_runs[0].questions[0]
            .answer
            .as_deref(),
        Some("kept answer")
    );
}

#[tokio::test]
async fn the_last_unit_taken_before_the_context_check_ends_the_run_exhausted_at_the_check() {
    let w = World::new(true, 3).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("ContextCheck", None);
    let answer = format!("answer {MARKER}");
    w.answer_with(w.command(), run, question, &answer)
        .await
        .expect("the saved state is the normal result");
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"]
    );
    assert_eq!(w.used().await, 3);
    assert_eq!(w.admitted_calls(), 3);
    w.assert_exhausted_at(
        question,
        CheckStep::ContextCheck,
        &[CheckStep::AnswerReview],
    )
    .await;
}

#[tokio::test]
async fn the_last_unit_taken_before_the_next_question_ends_the_run_exhausted_at_the_question() {
    let w = World::new(true, 3).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("AnswerModelCall", None);
    w.answer_with(w.command(), run, question, "plain answer")
        .await
        .expect("the saved state is the normal result");
    assert_eq!(
        w.model.purposes(),
        ["automatic-question", "automatic-answer-review"]
    );
    assert_eq!(w.used().await, 3);
    assert_eq!(w.admitted_calls(), 3);
    w.assert_exhausted_at(
        question,
        CheckStep::NextQuestion,
        &[CheckStep::AnswerReview],
    )
    .await;
}

#[tokio::test]
async fn a_conflict_with_budget_left_is_never_shown_as_exhausted() {
    let w = World::new(true, 6).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("AnswerReview", None);
    let refused = w
        .answer_with(w.command(), run, question, "kept answer")
        .await;
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 1, "the step is never retried");
    assert_eq!(w.used().await, 2);
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].state.status,
        AutomaticRunStatus::Interrupted
    );
    assert_eq!(view.automatic_runs[0].state.next_check, None);
}

#[tokio::test]
async fn a_topic_change_during_the_race_ends_the_run_interrupted_with_no_next_check() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_with("AnswerReview", None, true);
    let refused = w
        .answer_with(w.command(), run, question, "kept answer")
        .await;
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 1, "no provider call");
    assert_eq!(w.used().await, 2, "only the racing question is charged");
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].state.status,
        AutomaticRunStatus::Interrupted
    );
    assert_eq!(view.automatic_runs[0].state.next_check, None);
}

#[tokio::test]
async fn a_stop_during_the_race_stays_and_records_no_next_check() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("AnswerReview", Some(run));
    let refused = w
        .answer_with(w.command(), run, question, "kept answer")
        .await;
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 1);
    let view = w.view().await;
    assert_eq!(
        view.automatic_runs[0].state.status,
        AutomaticRunStatus::Stopped
    );
    assert_eq!(view.automatic_runs[0].state.next_check, None);
}

#[tokio::test]
async fn a_first_start_that_loses_the_last_unit_is_refused_free_and_leaves_no_run() {
    let w = World::new(true, 1).await;
    w.race_before("StartModelCall", None);
    let refused = w.start().await;
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 0);
    assert_eq!(w.used().await, 1, "only the racing question is charged");
    assert!(w.view().await.automatic_runs.is_empty());
}

#[tokio::test]
async fn a_run_exhausted_by_the_race_continues_at_the_review_after_the_limit_is_raised() {
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.race_before("AnswerReview", None);
    w.answer_with(w.command(), run, question, "plain answer")
        .await
        .expect("the saved state is the normal result");
    w.raise_and_resume(6).await;
    let calls = w.model.calls();
    w.start().await.expect("new explicit start");
    assert_eq!(
        w.model.purposes()[calls..],
        ["automatic-answer-review", "automatic-question"],
        "the review is the first admitted call"
    );
    let shown = w.present().await;
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].next_check, Some(CheckStepWire::AnswerReview));
    assert_eq!(shown[1].continued, Some(CheckStepWire::AnswerReview));
}

/// One run in which the start command comes from `first` and the answer
/// command (three steps) from `second`; the four requests the model got.
async fn run_in_languages(
    first: ideapot_application::AnswerLanguage,
    second: ideapot_application::AnswerLanguage,
) -> Vec<ModelRequest> {
    use ideapot_application::AnswerLanguage;
    let w = World::new(true, 5).await;
    let start = w.command();
    let started = w.start_in(first, OWNER, start).await.expect("start");
    let (run, question, _) = w.run().await;
    let answer = format!("서울 answer {MARKER}");
    let command = w.command();
    let answered = w
        .answer_in(second, command, run, question, &answer, BUDGET)
        .await
        .expect("answer");
    let calls = w.model.calls();
    let used = w.used().await;
    let other = |answer_language: AnswerLanguage| match answer_language {
        AnswerLanguage::English => AnswerLanguage::Korean,
        AnswerLanguage::Korean => AnswerLanguage::English,
    };
    // A repeat from the other screen language returns the first result, with
    // no call and no debit.
    let again = w
        .answer_in(other(second), command, run, question, &answer, BUDGET)
        .await
        .expect("repeat");
    assert_eq!(again.remaining, answered.remaining);
    let restart = w
        .start_in(other(first), OWNER, start)
        .await
        .expect("restart");
    assert_eq!(restart.remaining, started.remaining);
    assert_eq!(w.model.calls(), calls);
    assert_eq!(w.used().await, used);
    let requests = w.model.requests.lock().clone();
    assert_eq!(requests.len(), 4);
    for (index, request) in requests.iter().enumerate() {
        let want = if index == 0 { first } else { second };
        let (want, other) = match want {
            AnswerLanguage::English => (
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO,
            ),
            AnswerLanguage::Korean => (
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN,
            ),
        };
        assert_eq!(
            request.instructions.matches(want).count(),
            1,
            "step {index}"
        );
        assert_eq!(
            request.instructions.matches(other).count(),
            0,
            "step {index}"
        );
        assert!(!request.data.contains(want), "never in the data part");
    }
    requests
}

#[tokio::test]
async fn every_step_of_an_automatic_run_names_the_language_of_its_command() {
    use ideapot_application::AnswerLanguage::{English as En, Korean as Ko};
    let ko_en = run_in_languages(Ko, En).await;
    let en_ko = run_in_languages(En, Ko).await;
    // Each step names its own command's language in both orders, and the
    // matching steps carry the same data whichever language was asked for.
    for (step, (a, b)) in ko_en.iter().zip(&en_ko).enumerate() {
        assert_eq!(a.data, b.data, "step {step}");
        assert_eq!(a.purpose, b.purpose, "step {step}");
    }
}
