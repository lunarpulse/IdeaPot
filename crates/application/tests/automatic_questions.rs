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
    approve_data_processing, handle_membership, handle_open_topic, open_ai_session,
    services::ai_impact::AiImpact,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    },
    Actor, ActorKind, AiSessionCommandError as Error, AiSessionCommandPorts, AiSessionEvent,
    AiSessionModelPorts, AiSessionReadPort, AiSessionResult, AiSessionView, ApproveDataProcessing,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, DomainEvent, IdempotencyKey,
    MembershipAction, MembershipRequest, ModelAnswer, ModelError, ModelPort, ModelRequest,
    NoProgress, OpenTopicRequest, PartialPerspective, PortError, Principal, Uuid,
    WorkbenchReadPort,
};
use ideapot_domain::automatic_questions::{AutomaticRunEvent, AutomaticRunStatus};
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, StopSharingWire},
    workbench::{MaterialCitationWire, WorkbenchActionWire, WorkbenchCommandWire},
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
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl Recorder {
    fn calls(&self) -> usize {
        self.requests.lock().len()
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

#[async_trait]
impl ModelPort for Recorder {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let step = step_of(&request.prompt).unwrap_or(0);
        self.requests.lock().push(request);
        let mode = *self.mode.lock();
        if *self.held.lock() {
            self.entered.notify_one();
            self.release.notified().await;
        }
        if mode == Mode::Fail {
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
            automatic_question: (mode != Mode::Empty).then(|| {
                ideapot_application::AutomaticModelQuestion {
                    question: if mode == Mode::Same {
                        "What is still unclear?".into()
                    } else {
                        format!("What is unclear at step {step}?")
                    },
                    reason: format!("Reason for step {step}"),
                }
            }),
        })
    }
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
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
            },
            store,
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(1_700_000_000_000)),
            model: Recorder {
                requests: Mutex::new(Vec::new()),
                mode: Mutex::new(Mode::Distinct),
                held: Mutex::new(false),
                entered: tokio::sync::Notify::new(),
                release: tokio::sync::Notify::new(),
            },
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
        start_automatic_questions_with_progress(
            &self.ports(),
            &human(who),
            StartAutomaticQuestionsRequest {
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
        answer_automatic_question_with_progress(
            &self.ports(),
            &human(OWNER),
            AnswerAutomaticQuestionRequest {
                session_id: self.session,
                run_id: run,
                question_id: question,
                command_id: command,
                answer: text.into(),
                model_id: MODEL,
                input_budget: Some(BUDGET),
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
    assert!(request.prompt.starts_with(&framed));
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
    assert_eq!(w.model.calls(), 2);
    assert_eq!(w.used().await, 2);
    let second = w.model.requests.lock()[1].clone();
    assert_eq!(step_of(&second.prompt), Some(2));
    assert!(second.prompt.contains("서울 ANSWER-SENTINEL"));
    assert!(second.prompt.contains("What is unclear at step 1?"));
    let view = w.view().await;
    let run = &view.automatic_runs[0];
    assert_eq!(run.state.questions.len(), 2);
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
async fn a_refusal_for_good_before_the_next_call_ends_the_continuing_run_as_interrupted() {
    let w = World::new(true, 5).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    // The approval no longer covers the topic once the answer is in.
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
            approved_topic_ids: vec![],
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
    let w = World::new(true, 2).await;
    w.start().await.expect("start");
    let (run, question, _) = w.run().await;
    w.answer_with(w.command(), run, question, "first")
        .await
        .expect("answer");
    assert_eq!(w.used().await, 2);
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
    assert_eq!(w.used().await, 2);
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
        2,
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
        w.model.release.notify_one();
        refused
    };
    let (first, second) = tokio::join!(first, second);
    first.expect("first command completes");
    assert_eq!(second, Err(Error::Conflict));
    assert_eq!(w.model.calls(), 2, "one start call and one answer call");
    assert_eq!(w.used().await, 2);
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
    // OTHER's private material, shared with OWNER only, cited by a claim the
    // question's prompt carries.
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
            body: "Demand is unknown".into(),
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
