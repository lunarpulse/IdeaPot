// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Automatic questions of the private panel: the owner's explicit start of a
//! run in which the AI asks them, one at a time, a question for their own
//! perspective, and the owner's answer. A run, its questions and their
//! reasons are private to the session owner ("You", "Only me"); a question is
//! never the member's understanding, stance or agreement, and the model
//! records nothing of a person.
//!
//! What the panel keeps is the topic frame's ([`AutomaticState`], held by the
//! private panel's [`AssistantState`]): the command of a start, an answer or
//! a stop that has no confirmed result, the answer being typed, and the
//! stage a request under way reported. They outlive a move between the
//! screens, are dropped when the topic is refused (`reset`), and nothing
//! here ever sends by itself: a mount, a refresh, a reconnect or the resume
//! of the session reads the runs and starts nothing, and a command whose
//! outcome is unknown is sent again only by the owner pressing its button,
//! as the same command.
//!
//! [`AssistantState`]: crate::private_facilitator::AssistantState

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, AnswerAutomaticQuestionWire, AutomaticQuestionWire, AutomaticRunStatusWire,
    AutomaticRunWire, AutomationLimitPolicyWire, CheckStepWire, CoveredByWire,
    StartAutomaticQuestionsWire, StopAutomaticQuestionsWire,
};

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, InputControl, Tone};
use crate::form::{record_anchor, ProgressShown};
use crate::i18n::{use_text, Msg};
use crate::job_progress::ProgressLine;
use crate::topic_frame::TopicFrameState;

const SECTION_ID: &str = "automatic-questions";
const HELP_ID: &str = "automatic-questions-help";
const START_ID: &str = "automatic-start";
const STOP_ID: &str = "automatic-stop";
const ANSWER_ID: &str = "automatic-answer";
const RECORD_ID: &str = "automatic-answer-record";
const RECOVER_REASON_ID: &str = "automatic-recover-reason";

/// Which request of the panel is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Start,
    Answer,
    Stop,
}

/// What the web says of a refused or lost request, and whether the request's
/// outcome is still unknown. Only a server answer the web knows is definitive;
/// a lost connection, an interrupted call and anything else leave the
/// outcome unknown and the command retained.
pub(crate) fn automatic_failure(error: &ServerFnError) -> (Msg, bool) {
    use ideapot_wire::MessageCodeWire as C;
    if !matches!(error, ServerFnError::ServerError { .. }) {
        return (Msg::AutomaticUnknown, true);
    }
    let refusal = crate::refusal::rejection_of(error);
    if let Some(call) = refusal.model_call_failure() {
        // A charged call: only an interruption leaves its result unknown.
        return (call.clone(), call == Msg::ModelCallInterrupted);
    }
    match refusal.code() {
        Some(C::RequestConflict) => (Msg::AutomaticFailConflict, false),
        Some(C::BudgetExhausted) => (Msg::AutomaticFailBudget, false),
        Some(C::Denied) => (Msg::AutomaticFailDenied, false),
        Some(C::AiUnavailable) => (Msg::AutomaticFailUnavailable, false),
        Some(C::SourceNotSent) => (Msg::ConnectorSourceNotSent, false),
        Some(C::InvalidRequest | C::NotFound) => (Msg::AutomaticFailRequest, false),
        _ => (Msg::AutomaticUnknown, true),
    }
}

/// The answer being typed: the question it is for and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnswerDraft {
    pub(crate) question_id: Uuid,
    pub(crate) text: String,
}

/// The panel's requests of automatic questions, kept by the frame. At most one
/// is under way; an `unknown` one keeps its exact command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AutomaticRequest {
    pub(crate) start: Option<StartAutomaticQuestionsWire>,
    pub(crate) answer: Option<AnswerAutomaticQuestionWire>,
    pub(crate) stop: Option<StopAutomaticQuestionsWire>,
    pub(crate) draft: Option<AnswerDraft>,
    pub(crate) pending: Option<Step>,
    pub(crate) unknown: Option<Step>,
    /// A stop runs beside a start or an answer: it has its own flags, so it
    /// can end a run the other request is still waiting on.
    pub(crate) stop_pending: bool,
    pub(crate) stop_unknown: bool,
    pub(crate) error: Option<(Step, Msg)>,
    /// The last stage the request under way reported; none once it settled.
    pub(crate) progress: Option<ProgressShown>,
    /// Whole seconds since that stage arrived, counted by the frame.
    pub(crate) waited: u32,
}

impl AutomaticRequest {
    fn forget(&mut self, step: Step) {
        match step {
            Step::Start => self.start = None,
            Step::Answer => self.answer = None,
            Step::Stop => self.stop = None,
        }
    }

    /// Marks or clears the unknown outcome of `step`.
    fn set_unknown(&mut self, step: Step, on: bool) {
        if step == Step::Stop {
            self.stop_unknown = on;
        } else if on {
            self.unknown = Some(step);
        } else if self.unknown == Some(step) {
            self.unknown = None;
        }
    }
}

/// What the simple view would hide of the requests: one without a confirmed
/// result, on its way or unknown, is one unconfirmed step; an answer typed
/// and not recorded is one unsent input.
fn held_by_request(request: &AutomaticRequest) -> crate::work_mode::Held {
    let unsent = request
        .draft
        .as_ref()
        .is_some_and(|draft| !draft.text.trim().is_empty() && request.answer.is_none());
    crate::work_mode::Held {
        unsent: u32::from(unsent),
        unconfirmed: u32::from(
            request.pending.is_some()
                || request.unknown.is_some()
                || request.stop_pending
                || request.stop_unknown,
        ),
    }
}

/// The run that is open: one the AI is writing for or one waiting for the
/// owner's answer.
fn active_run(session: &AiSessionWire) -> Option<&AutomaticRunWire> {
    session.automatic_runs.iter().find(|run| {
        matches!(
            run.status,
            AutomaticRunStatusWire::Generating | AutomaticRunStatusWire::WaitingForAnswer
        )
    })
}

/// Where the automatic questions of a session stand: nothing started, a run
/// open, or the budget (or the last run) spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutomaticProgress {
    BeforeStart,
    InProgress,
    Exhausted,
}

/// The progress of the session's automatic questions, told from the session
/// wire alone: an open run is in progress; otherwise a spent or paused budget
/// or a last run that was exhausted is exhausted; anything else (a stopped,
/// interrupted or completed last run, or none) does not keep a new explicit
/// start from being made, so it is before the start.
pub(crate) fn automatic_progress(session: &AiSessionWire) -> AutomaticProgress {
    if active_run(session).is_some() {
        AutomaticProgress::InProgress
    } else if crate::private_facilitator::budget_stop(session).is_some()
        || session
            .automatic_runs
            .last()
            .is_some_and(|run| matches!(run.status, AutomaticRunStatusWire::Exhausted))
    {
        AutomaticProgress::Exhausted
    } else {
        AutomaticProgress::BeforeStart
    }
}

impl AutomaticProgress {
    fn text(self) -> Msg {
        match self {
            Self::BeforeStart => Msg::AutomaticProgressBeforeStart,
            Self::InProgress => Msg::AutomaticProgressInProgress,
            Self::Exhausted => Msg::AutomaticProgressExhausted,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::BeforeStart => crate::machine_text::AUTOMATIC_PROGRESS_BEFORE_START,
            Self::InProgress => crate::machine_text::AUTOMATIC_PROGRESS_IN_PROGRESS,
            Self::Exhausted => crate::machine_text::AUTOMATIC_PROGRESS_EXHAUSTED,
        }
    }
}

/// The run and the question an answer may be recorded for: the readable,
/// unanswered last question of a run that waits for it, or the same question
/// of a run that was exhausted with it still unanswered (no further question
/// follows it). Nothing else of a run takes an answer.
pub(crate) fn answerable(
    session: &AiSessionWire,
) -> Option<(&AutomaticRunWire, &AutomaticQuestionWire)> {
    // A completed run still takes the answer of a question it covered with
    // existing evidence but did not ask. That optional answer comes last: a
    // question that was asked always gets the form, whatever run it is in.
    let pick = |covered_only: bool| {
        session.automatic_runs.iter().find_map(|run| {
            let last = run.questions.last()?;
            let covered =
                run.status == AutomaticRunStatusWire::Completed && !last.covered_by.is_empty();
            if covered != covered_only {
                return None;
            }
            if !covered
                && !matches!(
                    run.status,
                    AutomaticRunStatusWire::WaitingForAnswer | AutomaticRunStatusWire::Exhausted
                )
            {
                return None;
            }
            (last.answer.is_none() && last.question.is_some() && last.answerable)
                .then_some((run, last))
        })
    };
    pick(false).or_else(|| pick(true))
}

/// A request sent by the frame.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Sent {
    Start(StartAutomaticQuestionsWire),
    Answer(AnswerAutomaticQuestionWire),
    Stop(StopAutomaticQuestionsWire),
}

impl Sent {
    fn step(&self) -> Step {
        match self {
            Sent::Start(_) => Step::Start,
            Sent::Answer(_) => Step::Answer,
            Sent::Stop(_) => Step::Stop,
        }
    }
}

/// The frame's state of automatic questions, and the frame's sending of them.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AutomaticState {
    pub(crate) request: Signal<AutomaticRequest>,
    generation: Signal<u64>,
    send: Callback<Sent>,
}

fn reported(
    request: Signal<AutomaticRequest>,
    generation: Signal<u64>,
    started: u64,
    shown: ProgressShown,
) {
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    request.with_mut(|state| {
        if state.pending.is_some() {
            state.progress = Some(shown);
            state.waited = 0;
        }
    });
}

/// Settle the command, then let the frame read the current authorized
/// session. A delayed job snapshot must not restore stopped or revoked text.
fn settle(
    request: Signal<AutomaticRequest>,
    session_revision: Signal<u64>,
    generation: Signal<u64>,
    started: u64,
    step: Step,
    result: Result<AiSessionWire, ServerFnError>,
) {
    // A refusal of the topic, or a stop of the run, ended this request: its
    // answer is for a request that no longer exists.
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    request.with_mut(|state| {
        if step == Step::Stop {
            state.stop_pending = false;
        } else {
            state.pending = None;
            state.progress = None;
            state.waited = 0;
        }
    });
    match result {
        Ok(_) => {
            request.with_mut(|state| {
                state.forget(step);
                state.set_unknown(step, false);
                if step == Step::Answer {
                    state.draft = None;
                }
            });
        }
        Err(error) => {
            let (message, unknown) = automatic_failure(&error);
            request.with_mut(|state| {
                if unknown {
                    state.set_unknown(step, true);
                } else {
                    // A definitive refusal ends the command; the typed answer
                    // stays for the owner to change or send again.
                    state.forget(step);
                    state.set_unknown(step, false);
                }
                state.error = Some((step, message));
            });
        }
    }
    let mut revision = session_revision;
    revision += 1;
}

/// Frame-owned automatic question commands and progress.
pub(crate) fn use_automatic_state(
    session: Signal<Option<AiSessionWire>>,
    session_revision: Signal<u64>,
) -> AutomaticState {
    let request = use_signal(AutomaticRequest::default);
    let generation = use_signal(|| 0_u64);
    let send = use_callback(move |sent: Sent| {
        let mut request = request;
        let step = sent.step();
        let (pending, stopping) = {
            let state = request.peek();
            (state.pending.is_some(), state.stop_pending)
        };
        if (step == Step::Stop && stopping) || (step != Step::Stop && pending) {
            return;
        }
        // A stop ends the local request still waiting on the run: its answer
        // is dropped (what the server charged stays charged) and its command
        // is forgotten.
        if step == Step::Stop && pending {
            let mut generation = generation;
            generation += 1;
            request.with_mut(|state| {
                match state.pending.take() {
                    Some(Step::Start) => state.start = None,
                    Some(Step::Answer) => state.answer = None,
                    _ => {}
                }
                state.progress = None;
                state.waited = 0;
            });
        }
        let started = *generation.peek();
        request.with_mut(|state| {
            match &sent {
                Sent::Start(command) => state.start = Some(command.clone()),
                Sent::Answer(command) => state.answer = Some(command.clone()),
                Sent::Stop(command) => state.stop = Some(command.clone()),
            }
            if step == Step::Stop {
                state.stop_pending = true;
            } else {
                state.pending = Some(step);
                state.progress = None;
                state.waited = 0;
            }
            state.error = None;
        });
        spawn(async move {
            // Start and answer are the run's progress stream: each stage is
            // shown as it arrives, then the outcome settles the request.
            let result = match sent {
                Sent::Start(command) => {
                    match crate::routes::propose_automatic_questions_job(command).await {
                        Ok(stream) => {
                            crate::job_progress::read_job_reporting(stream, |shown| {
                                reported(request, generation, started, shown)
                            })
                            .await
                        }
                        Err(error) => Err(error),
                    }
                }
                Sent::Answer(command) => {
                    match crate::routes::answer_automatic_question_job(command).await {
                        Ok(stream) => {
                            crate::job_progress::read_job_reporting(stream, |shown| {
                                reported(request, generation, started, shown)
                            })
                            .await
                        }
                        Err(error) => Err(error),
                    }
                }
                Sent::Stop(command) => crate::routes::stop_automatic_questions(command).await,
            };
            settle(request, session_revision, generation, started, step, result);
        });
    });
    // The seconds of the stage on screen tick here, in the frame.
    #[cfg(feature = "web")]
    {
        let shown = use_memo(move || request.read().progress);
        let _ticking = use_resource(move || async move {
            let progress = shown();
            if progress.is_some() {
                loop {
                    gloo_timers::future::TimeoutFuture::new(1000).await;
                    let mut request = request;
                    request.with_mut(|state| {
                        if state.progress == progress {
                            state.waited += 1;
                        }
                    });
                }
            }
        });
    }
    // What the session read says of the question being answered: when it is
    // no longer one that takes an answer (answered elsewhere, its text no
    // longer readable, its run stopped), the typed answer and a retained
    // command for it are stale and dropped, so no protected text outlives its
    // read. A request under way settles first.
    use_effect(move || {
        let current = session.read();
        let target = current
            .as_ref()
            .and_then(answerable)
            .map(|(run, question)| (run.run_id, question.question_id));
        let snapshot = request.read();
        let settled = snapshot.pending.is_none();
        // An answer whose outcome is unknown keeps its command and text even
        // when the read no longer offers the question (the answer may be
        // durable and the next question's outcome unknown): the owner can
        // still replay it exactly. The question text is never kept for it.
        let keep = snapshot.unknown == Some(Step::Answer);
        let stale_draft = settled
            && !keep
            && snapshot.draft.as_ref().is_some_and(|draft| {
                target.map(|(_, question)| question) != Some(draft.question_id)
            });
        let stale_answer = settled
            && !keep
            && snapshot
                .answer
                .as_ref()
                .is_some_and(|answer| target != Some((answer.run_id, answer.question_id)));
        // A stop without a confirmed result is forgotten only when the read
        // proves its run is no longer open.
        let stale_stop = !snapshot.stop_pending
            && snapshot.stop.as_ref().is_some_and(|stop| {
                current.as_ref().is_some_and(|read| {
                    Uuid::parse_str(&read.session_id).is_ok_and(|id| id == stop.session_id)
                        && !active_run(read).is_some_and(|run| run.run_id == stop.run_id)
                })
            });
        drop(snapshot);
        if stale_draft || stale_answer || stale_stop {
            let mut request = request;
            request.with_mut(|state| {
                if stale_draft {
                    state.draft = None;
                }
                if stale_answer {
                    state.answer = None;
                }
                if stale_stop {
                    state.stop = None;
                    state.stop_unknown = false;
                }
            });
        }
    });
    crate::work_mode::use_held_input(move || held_by_request(&request()));
    AutomaticState {
        request,
        generation,
        send,
    }
}

impl AutomaticState {
    /// Whether a request is under way, for the panel's one pending flag.
    pub(crate) fn busy(self) -> bool {
        {
            let state = self.request.read();
            state.pending.is_some() || state.stop_pending
        }
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        let mut request = self.request;
        request.set(AutomaticRequest::default());
    }
}

fn status_text(status: AutomaticRunStatusWire) -> Msg {
    match status {
        AutomaticRunStatusWire::Generating => Msg::AutomaticStatusGenerating,
        AutomaticRunStatusWire::WaitingForAnswer => Msg::AutomaticStatusWaiting,
        AutomaticRunStatusWire::Exhausted => Msg::AutomaticStatusExhausted,
        AutomaticRunStatusWire::Stopped => Msg::AutomaticStatusStopped,
        AutomaticRunStatusWire::Interrupted => Msg::AutomaticStatusInterrupted,
        AutomaticRunStatusWire::Completed => Msg::AutomaticStatusCompleted,
    }
}

fn status_attr(status: AutomaticRunStatusWire) -> &'static str {
    match status {
        AutomaticRunStatusWire::Generating => "generating",
        AutomaticRunStatusWire::WaitingForAnswer => "waiting_for_answer",
        AutomaticRunStatusWire::Exhausted => "exhausted",
        AutomaticRunStatusWire::Stopped => "stopped",
        AutomaticRunStatusWire::Interrupted => "interrupted",
        AutomaticRunStatusWire::Completed => "completed",
    }
}

/// The catalog word of a pipeline step; the panel says only which step, never
/// what the step produced.
fn step_word(step: CheckStepWire) -> Msg {
    match step {
        CheckStepWire::AnswerReview => Msg::AutomaticStepAnswerReview,
        CheckStepWire::ContextCheck => Msg::AutomaticStepContextCheck,
        CheckStepWire::NextQuestion => Msg::AutomaticStepNextQuestion,
    }
}

/// The path to the topic's automation limit panel (S-12): a control, not a
/// link, so the topic's address stays out of the private panel's markup; it
/// moves through the router to the same address.
#[component]
fn AutomaticSettingsLink(topic_id: String) -> Element {
    let t = use_text();
    // Built here, outside the markup: the address never reaches the markup.
    let target = crate::topic_links::record_href(
        &topic_id,
        crate::machine_text::AUTOMATION_PANEL_HEADING_ANCHOR,
    );
    rsx! {
        p { class: "type-meta", "data-component": "automatic-settings-link",
            ActionControl {
                id: "automatic-settings",
                label: t.get(Msg::AutomaticSettingsLink).into_owned(),
                kind: ActionKind::Secondary,
                onclick: move |_| crate::topic_links::go_in_app(&target),
            }
        }
    }
}

/// The automatic progress line and, once the deployment's policy is read, the
/// question limit line (the same value S-12 shows). A policy still being read
/// or lost draws no limit line: the settings path beside it leads to the
/// panel that says why.
#[component]
fn AutomaticPolicyLines(
    progress: AutomaticProgress,
    policy: Option<AutomationLimitPolicyWire>,
) -> Element {
    let t = use_text();
    let limit = policy.map(|policy| {
        (
            policy.question_limit,
            match policy.question_limit {
                Some(limit) => Msg::AutomaticLimitLine { limit },
                None => Msg::AutomaticLimitUnset,
            },
        )
    });
    let token = limit.as_ref().map(|(limit, _)| {
        if limit.is_some() {
            crate::machine_text::AUTOMATION_LIMIT_SET
        } else {
            crate::machine_text::AUTOMATION_LIMIT_UNSET
        }
    });
    rsx! {
        p {
            id: "automatic-progress",
            class: "type-meta",
            "data-component": "automatic-progress",
            "data-automatic-progress": progress.token(),
            "{t.get(progress.text())}"
        }
        if let Some((limit, line)) = limit.clone() {
            p {
                id: "automatic-limit",
                class: "type-meta",
                "data-component": "automatic-limit",
                "data-limit": token,
                "data-question-limit": limit.map(|limit| limit.to_string()),
                "{t.get(line.clone())}"
            }
        }
    }
}

/// The section of the private panel for automatic questions.
#[component]
pub(crate) fn AutomaticQuestions(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    // The open private panel starts the frame's automation limit read, the
    // same one the settings screen shows. A closed panel keeps its contents
    // mounted, so it starts nothing for a screen nobody opened.
    let panel_open = use_context::<crate::context_header::TopicContext>().assistant;
    let mut automation_active = frame.automation_active;
    use_effect(move || {
        if panel_open() && !*automation_active.peek() {
            automation_active.set(true);
        }
    });
    let policy = frame.automation_policy.policy();
    let assistant = frame.assistant;
    let state = assistant.automatic;
    let request = (state.request)();
    let heading = rsx! {
        h3 { id: "automatic-questions-heading", "{t.get(Msg::AutomaticHeading)}" }
    };
    let Some(session) = (assistant.session)() else {
        return rsx! {
            section {
                id: SECTION_ID,
                "data-component": "automatic-questions",
                "aria-labelledby": "automatic-questions-heading",
                class: "stack-tight",
                {heading}
                p { "{t.get(Msg::AutomaticNeedsSession)}" }
                AutomaticSettingsLink { topic_id }
            }
        };
    };
    let session_id = Uuid::parse_str(&session.session_id).ok();
    let stop_reason = crate::private_facilitator::budget_stop(&session);
    let active = active_run(&session).map(|run| run.run_id);
    let busy = request.pending.is_some();
    let unknown = request.unknown;
    let waiting = |step: Step| {
        if step == Step::Stop {
            request.stop_pending
        } else {
            request.pending == Some(step)
        }
    };
    let line_for = |step: Step| {
        if step == Step::Stop {
            request.stop_pending || request.stop_unknown
        } else {
            waiting(step) || request.unknown == Some(step)
        }
    };
    let (progress, waited) = (request.progress, request.waited);
    // Another request of the panel, or an unknown outcome of another step
    // of these, holds the controls: one command at a time.
    let held_by_other = |step: Step| unknown.is_some_and(|held| held != step);
    let start_reason = if unknown == Some(Step::Start) {
        None
    } else if held_by_other(Step::Start) {
        Some(t.get(Msg::AutomaticConfirmFirst).into_owned())
    } else if active.is_some() {
        Some(t.get(Msg::AutomaticRunOpen).into_owned())
    } else {
        stop_reason.map(|reason| t.get(reason).into_owned())
    };
    let on_start = move |_| {
        let Some(session_id) = session_id else { return };
        let retained = state.request.peek().start.clone();
        let command = retained
            .filter(|command| command.session_id == session_id)
            .unwrap_or_else(|| StartAutomaticQuestionsWire {
                session_id,
                command_id: Uuid::now_v7(),
            });
        state.send.call(Sent::Start(command));
    };
    let stop_run = active;
    let on_stop = move |_| {
        let Some(session_id) = session_id else { return };
        let retained = state.request.peek().stop.clone();
        let command = match (retained, stop_run) {
            (Some(command), _) if command.session_id == session_id => command,
            (_, Some(run_id)) => StopAutomaticQuestionsWire {
                session_id,
                run_id,
                command_id: Uuid::now_v7(),
            },
            _ => return,
        };
        state.send.call(Sent::Stop(command));
    };
    let target = answerable(&session).map(|(run, question)| (run.run_id, question.question_id));
    rsx! {
        section {
            id: SECTION_ID,
            "data-component": "automatic-questions",
            "aria-labelledby": "automatic-questions-heading",
            class: "stack-tight",
            {heading}
            AutomaticPolicyLines { progress: automatic_progress(&session), policy }
            AutomaticSettingsLink { topic_id: topic_id.clone() }
            p { id: HELP_ID, class: "type-meta", "data-component": "automatic-purpose",
                "{t.get(Msg::AutomaticHelp)}"
            }
            p { class: "type-meta", "data-component": "automatic-scope",
                "{t.get(Msg::AutomaticRecipient)} {t.get(Msg::AutomaticScope)}"
            }
            div {
                div { class: "action-row",
                    ActionControl {
                        id: START_ID,
                        label: t.get(Msg::AutomaticStart).into_owned(),
                        kind: ActionKind::Secondary,
                        busy: waiting(Step::Start),
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        blocked_reason: start_reason,
                        described_by: Some(
                            if unknown == Some(Step::Start) { RECOVER_REASON_ID.to_owned() } else { HELP_ID.to_owned() },
                        ),
                        steady: true,
                        onclick: on_start,
                    }
                    if active.is_some() || request.stop.is_some() {
                        ActionControl {
                            id: STOP_ID,
                            label: t.get(Msg::AutomaticStopRun).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: waiting(Step::Stop),
                            busy_label: t.get(Msg::AskWorking).into_owned(),
                            steady: true,
                            onclick: on_stop,
                        }
                    }
                }
                if unknown == Some(Step::Start) && active.is_none() && !busy {
                    // The read shows no open run: the owner may leave the
                    // request instead of confirming it again. Nothing is sent.
                    ActionControl {
                        id: "automatic-leave",
                        label: t.get(Msg::AutomaticLeave).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| leave(state, Step::Start),
                    }
                }
                if line_for(Step::Start) || line_for(Step::Stop) {
                    ProgressLine { base: "automatic-questions", progress, waited }
                    if progress.is_none() && busy {
                        p { id: "automatic-questions-waiting", role: "status", class: "type-meta",
                            "{t.get(Msg::AutomaticWorking)}"
                        }
                    }
                }
            }
            if let Some((step, message)) = request.error.clone() {
                if step != Step::Answer {
                    FeedbackMessage {
                        id: "automatic-error",
                        tone: Tone::Error,
                        text: t.get(message).into_owned(),
                    }
                }
            }
            if (unknown.is_some() && unknown != Some(Step::Answer)) || request.stop_unknown {
                p { id: RECOVER_REASON_ID, class: "type-meta", "{t.get(Msg::AutomaticRecoverReason)}" }
            }
            if let Some(retained) = request.answer.clone().filter(|answer| {
                request.unknown == Some(Step::Answer)
                    && target != Some((answer.run_id, answer.question_id))
            }) {
                AutomaticAnswerRecovery { command: retained }
            }
            if session.automatic_runs.is_empty() {
                p { class: "type-meta", "data-component": "automatic-none",
                    "{t.get(Msg::AutomaticNone)}"
                }
            } else {
                ol { id: "automatic-runs", class: "item-list",
                    for (index, run) in session.automatic_runs.iter().enumerate() {
                        AutomaticRunItem {
                            key: "{run.run_id}",
                            n: index + 1,
                            run: run.clone(),
                            session_id,
                            answerable: target
                                .filter(|(run_id, _)| *run_id == run.run_id)
                                .map(|(_, question_id)| question_id),
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn AutomaticRunItem(
    n: usize,
    run: AutomaticRunWire,
    session_id: Option<Uuid>,
    answerable: Option<Uuid>,
) -> Element {
    let t = use_text();
    let anchor = record_anchor("automatic-run", &run.run_id);
    let last = run.questions.len().saturating_sub(1);
    rsx! {
        li {
            id: "{anchor}",
            class: "stack-tight",
            "data-component": "automatic-run",
            "data-run-status": status_attr(run.status),
            h4 { id: "{anchor}-heading", class: "focus-target", tabindex: "-1",
                {t.get(Msg::AutomaticRunHeading { n }).into_owned()}
            }
            p { "data-component": "automatic-run-status", role: "status",
                "{t.get(status_text(run.status))}"
            }
            p { class: "type-meta", "data-component": "automatic-run-scope",
                "{t.get(Msg::AutomaticRecipient)} {t.get(Msg::AutomaticScope)} "
                {t.get(Msg::AutomaticTopicVersion { version: run.topic_version }).into_owned()}
            }
            if let Some(step) = run.next_check {
                p { class: "type-meta", "data-component": "automatic-run-next-check",
                    {t.get(Msg::AutomaticNextCheck { step: t.get(step_word(step)).into_owned() }).into_owned()}
                }
            }
            if let Some(step) = run.continued {
                p { class: "type-meta", "data-component": "automatic-run-continued",
                    {t.get(Msg::AutomaticContinued { step: t.get(step_word(step)).into_owned() }).into_owned()}
                }
            }
            if run.questions.is_empty() && run.status == AutomaticRunStatusWire::Generating {
                p { class: "type-meta", "{t.get(Msg::AutomaticStatusGenerating)}" }
            }
            ol { class: "item-list",
                for (index, question) in run.questions.iter().enumerate() {
                    AutomaticQuestionItem {
                        key: "{question.question_id}",
                        n: index + 1,
                        question: question.clone(),
                        status: run.status,
                        is_last: index == last,
                        run_id: run.run_id,
                        session_id,
                        takes_answer: answerable == Some(question.question_id),
                    }
                }
            }
        }
    }
}

#[component]
fn AutomaticQuestionItem(
    n: usize,
    question: AutomaticQuestionWire,
    status: AutomaticRunStatusWire,
    is_last: bool,
    run_id: Uuid,
    session_id: Option<Uuid>,
    takes_answer: bool,
) -> Element {
    let t = use_text();
    let anchor = record_anchor("automatic-question", &question.question_id);
    // Unresolved: waiting for the owner. Exhausted: the run ended with this
    // question unanswered; the answer may still be recorded, nothing follows.
    // A question covered by an existing answer of the owner's is answered.
    let covered = !question.covered_by.is_empty() && question.answer.is_none();
    let mut asked_anyway = use_signal(|| false);
    let materials: Vec<ideapot_wire::workbench::MaterialWire> = use_context::<TopicFrameState>()
        .workbench
        .snapshot()
        .map(|snapshot| snapshot.data.materials.clone())
        .unwrap_or_default();
    let covered_lines: Vec<String> = question
        .covered_by
        .iter()
        .map(|evidence| match evidence {
            CoveredByWire::Material {
                material_id,
                version,
            } => {
                let title = materials
                    .iter()
                    .find(|material| material.material_id == *material_id)
                    .map(|material| material.title.clone())
                    .unwrap_or_else(|| material_id.to_string());
                t.get(Msg::AutomaticCoveredMaterial {
                    title,
                    version: *version,
                })
                .into_owned()
            }
            CoveredByWire::UnderstandingCheck { topic_version } => t
                .get(Msg::AutomaticCoveredCheck {
                    topic_version: *topic_version,
                })
                .into_owned(),
        })
        .collect();
    let unanswered = question.answer.is_none() && !question.reused && !covered;
    let show_pending = is_last && unanswered && question.question.is_some();
    let state_attr = match (&question.question, unanswered, status) {
        (None, _, _) => "unreadable",
        (_, false, _) if covered => "covered",
        (_, false, _) => "answered",
        (_, true, AutomaticRunStatusWire::Exhausted) if is_last => "exhausted",
        (_, true, AutomaticRunStatusWire::WaitingForAnswer) if is_last => "unresolved",
        (_, true, _) => "unanswered",
    };
    rsx! {
        li {
            id: "{anchor}",
            class: "stack-tight",
            "data-component": "automatic-question",
            "data-question-state": state_attr,
            h5 { class: "type-label", {t.get(Msg::AutomaticQuestionHeading { n }).into_owned()} }
            if let Some(text) = question.question.clone() {
                p { "data-component": "automatic-question-text", "{text}" }
            } else {
                p { "data-component": "automatic-question-text", "{t.get(Msg::AutomaticQuestionUnreadable)}" }
            }
            if let Some(reason) = question.reason.clone() {
                p { class: "type-meta", "data-component": "automatic-question-reason",
                    {t.get(Msg::AutomaticReason { reason }).into_owned()}
                }
            } else {
                p { class: "type-meta", "data-component": "automatic-question-reason",
                    "{t.get(Msg::AutomaticReasonUnreadable)}"
                }
            }
            if question.reused {
                p { class: "type-meta", "data-component": "automatic-question-reused",
                    "{t.get(Msg::AutomaticReused)}"
                }
            }
            if covered {
                p { class: "type-meta", "data-component": "automatic-question-covered",
                    "{t.get(Msg::AutomaticCovered)}"
                }
                ul { class: "item-list", "data-component": "automatic-question-covered-by",
                    for line in covered_lines.iter() {
                        li { "{line}" }
                    }
                }
                if takes_answer && !asked_anyway() {
                    ActionControl {
                        id: "automatic-ask-anyway-{question.question_id}",
                        label: t.get(Msg::AutomaticAskAnyway).into_owned(),
                        kind: ActionKind::Secondary,
                        steady: true,
                        onclick: move |_| asked_anyway.set(true),
                    }
                }
            }
            if !question.steps.is_empty() {
                p { class: "type-meta", "data-component": "automatic-question-steps",
                    {
                        let steps = question
                            .steps
                            .iter()
                            .map(|step| t.get(step_word(*step)).into_owned())
                            .collect::<Vec<_>>()
                            .join(", ");
                        t.get(Msg::AutomaticStepsRun { steps }).into_owned()
                    }
                }
            }
            if let Some(answer) = question.answer.clone() {
                p { "data-component": "automatic-question-answer",
                    {t.get(Msg::AutomaticAnswerShown { answer }).into_owned()}
                }
            } else if show_pending && status == AutomaticRunStatusWire::WaitingForAnswer {
                p { class: "type-meta", "data-component": "automatic-question-unresolved",
                    "{t.get(Msg::AutomaticUnresolved)}"
                }
            } else if show_pending && status == AutomaticRunStatusWire::Exhausted {
                p { class: "type-meta", "data-component": "automatic-question-exhausted",
                    "{t.get(Msg::AutomaticExhaustedPending)}"
                }
            }
            if takes_answer && (!covered || asked_anyway()) {
                AutomaticAnswerForm { run_id, question_id: question.question_id, session_id }
            }
        }
    }
}

/// The answer to the question that takes one. The typed text and the command
/// of an answer without a confirmed result are the frame's.
#[component]
fn AutomaticAnswerForm(run_id: Uuid, question_id: Uuid, session_id: Option<Uuid>) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let state = frame.assistant.automatic;
    let request = (state.request)();
    let text = request
        .draft
        .as_ref()
        .filter(|draft| draft.question_id == question_id)
        .map(|draft| draft.text.clone())
        .unwrap_or_default();
    let pending = request.pending == Some(Step::Answer);
    let unknown = request.unknown == Some(Step::Answer);
    let held = request.pending.is_some_and(|step| step != Step::Answer)
        || request.unknown.is_some_and(|step| step != Step::Answer);
    let error = request
        .error
        .clone()
        .filter(|(step, _)| *step == Step::Answer)
        .map(|(_, message)| message);
    let (progress, waited) = (request.progress, request.waited);
    let on_record = move |_| {
        let Some(session_id) = session_id else { return };
        let mut request = state.request;
        let retained = request.peek().answer.clone();
        if let Some(command) = retained.filter(|command| {
            command.session_id == session_id && command.question_id == question_id
        }) {
            state.send.call(Sent::Answer(command));
            return;
        }
        let typed = request
            .peek()
            .draft
            .as_ref()
            .filter(|draft| draft.question_id == question_id)
            .map(|draft| draft.text.trim().to_owned())
            .unwrap_or_default();
        if typed.is_empty() {
            request.with_mut(|state| state.error = Some((Step::Answer, Msg::AutomaticAnswerEmpty)));
            crate::section_scroll::focus_element_when_settled(ANSWER_ID);
            return;
        }
        request.with_mut(|state| {
            state.draft = Some(AnswerDraft {
                question_id,
                text: typed.clone(),
            });
        });
        state.send.call(Sent::Answer(AnswerAutomaticQuestionWire {
            session_id,
            run_id,
            question_id,
            command_id: Uuid::now_v7(),
            answer: typed,
        }));
    };
    rsx! {
        div { class: "stack-tight", "data-component": "automatic-answer-form",
            crate::work_mode::WriteRegion {
                InputControl {
                    id: ANSWER_ID,
                    label: t.get(Msg::AutomaticAnswerLabel).into_owned(),
                    multiline: true,
                    value: Some(text),
                    disabled: pending || unknown,
                    hint: Some(t.get(Msg::AutomaticAnswerHint).into_owned()),
                    error: error.map(|message| t.get(message).into_owned()),
                    oninput: move |event: FormEvent| {
                        let mut request = state.request;
                        request
                            .with_mut(|state| {
                                state.draft = Some(AnswerDraft {
                                    question_id,
                                    text: event.value(),
                                });
                                if matches!(state.error, Some((Step::Answer, _))) {
                                    state.error = None;
                                }
                            });
                    },
                }
            }
            if unknown {
                p { id: "automatic-answer-recover", class: "type-meta",
                    "{t.get(Msg::AutomaticRecoverReason)}"
                }
            }
            div {
                div { class: "action-row",
                    ActionControl {
                        id: RECORD_ID,
                        label: t.get(Msg::AutomaticRecordAnswer).into_owned(),
                        kind: ActionKind::Primary,
                        busy: pending,
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        blocked_reason: held.then(|| t.get(Msg::AutomaticConfirmFirst).into_owned()),
                        steady: true,
                        onclick: on_record,
                    }
                }
                if pending || unknown {
                    ProgressLine { base: "automatic-answer", progress, waited }
                    if pending && progress.is_none() {
                        p { id: "automatic-answer-waiting", role: "status", class: "type-meta",
                            "{t.get(Msg::AutomaticWorking)}"
                        }
                    }
                }
            }
        }
    }
}

/// The exact replay of an answer whose outcome is unknown after the read no
/// longer offers its question. It shows no question or answer text, only the
/// way to confirm or leave the same command.
#[component]
fn AutomaticAnswerRecovery(command: AnswerAutomaticQuestionWire) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let state = frame.assistant.automatic;
    let request = (state.request)();
    let pending = request.pending == Some(Step::Answer);
    let error = request
        .error
        .clone()
        .filter(|(step, _)| *step == Step::Answer)
        .map(|(_, message)| message);
    let (progress, waited) = (request.progress, request.waited);
    rsx! {
        div { class: "stack-tight", "data-component": "automatic-answer-recovery",
            p { id: "automatic-answer-recover", class: "type-meta",
                "{t.get(Msg::AutomaticRecoverReason)}"
            }
            if let Some(message) = error {
                FeedbackMessage {
                    id: "automatic-answer-error",
                    tone: Tone::Error,
                    text: t.get(message).into_owned(),
                }
            }
            div {
                div { class: "action-row",
                    ActionControl {
                        id: RECORD_ID,
                        label: t.get(Msg::AutomaticRecordAnswer).into_owned(),
                        kind: ActionKind::Primary,
                        busy: pending,
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        described_by: Some("automatic-answer-recover".to_owned()),
                        steady: true,
                        onclick: move |_| state.send.call(Sent::Answer(command.clone())),
                    }
                    if !pending {
                        ActionControl {
                            id: "automatic-answer-leave",
                            label: t.get(Msg::AutomaticLeave).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| leave(state, Step::Answer),
                        }
                    }
                }
                if pending {
                    ProgressLine { base: "automatic-answer", progress, waited }
                    if progress.is_none() {
                        p { id: "automatic-answer-waiting", role: "status", class: "type-meta",
                            "{t.get(Msg::AutomaticWorking)}"
                        }
                    }
                }
            }
        }
    }
}

/// Leaves a request whose outcome stays unknown: its command and typed text
/// are forgotten and nothing is sent. Whatever the server recorded stays
/// recorded; a new explicit action is a new command.
fn leave(state: AutomaticState, step: Step) {
    let mut request = state.request;
    request.with_mut(|state| {
        state.forget(step);
        state.set_unknown(step, false);
        state.error = None;
        if step == Step::Answer {
            state.draft = None;
        }
    });
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::context_header::{ContentView, TopicContext};
    use crate::form::tests::session_read;

    fn run(status: AutomaticRunStatusWire) -> AutomaticRunWire {
        AutomaticRunWire {
            run_id: Uuid::from_u128(30),
            status,
            topic_version: 1,
            questions: Vec::new(),
            next_check: None,
            continued: None,
        }
    }

    fn session_with(runs: &[AutomaticRunStatusWire], remaining: u32) -> AiSessionWire {
        let mut session = session_read();
        session.remaining = remaining;
        session.automatic_runs = runs.iter().copied().map(run).collect();
        session
    }

    #[test]
    fn a_covered_questions_optional_answer_never_hides_a_waiting_questions_form() {
        use ideapot_wire::CoveredByWire;
        let question = |n: u128, covered: bool| AutomaticQuestionWire {
            question_id: Uuid::from_u128(n),
            question: Some("Q".into()),
            reason: None,
            answer: None,
            reused: false,
            covered_by: if covered {
                vec![CoveredByWire::UnderstandingCheck { topic_version: 1 }]
            } else {
                Vec::new()
            },
            answerable: true,
            steps: Vec::new(),
        };
        let mut old = run(AutomaticRunStatusWire::Completed);
        old.run_id = Uuid::from_u128(1);
        old.questions = vec![question(10, true)];
        let mut newer = run(AutomaticRunStatusWire::WaitingForAnswer);
        newer.run_id = Uuid::from_u128(2);
        newer.questions = vec![question(20, false)];
        let mut session = session_read();
        session.automatic_runs = vec![old.clone(), newer];
        let (picked, asked) = answerable(&session).expect("the waiting question");
        assert_eq!(
            (picked.run_id, asked.question_id),
            (Uuid::from_u128(2), Uuid::from_u128(20))
        );
        // Alone, the covered question still takes its optional answer.
        session.automatic_runs = vec![old];
        assert_eq!(
            answerable(&session).map(|(_, asked)| asked.question_id),
            Some(Uuid::from_u128(10))
        );
    }

    #[test]
    fn progress_is_before_start_in_progress_or_exhausted_from_the_session_alone() {
        use AutomaticProgress::{BeforeStart, Exhausted, InProgress};
        use AutomaticRunStatusWire as Status;
        // Before the start: no run, or a last run that does not keep a new
        // explicit start from being made.
        assert_eq!(automatic_progress(&session_with(&[], 4)), BeforeStart);
        for status in [Status::Stopped, Status::Interrupted, Status::Completed] {
            assert_eq!(automatic_progress(&session_with(&[status], 4)), BeforeStart);
        }
        // An open run is in progress.
        for status in [Status::Generating, Status::WaitingForAnswer] {
            assert_eq!(automatic_progress(&session_with(&[status], 4)), InProgress);
        }
        assert_eq!(
            automatic_progress(&session_with(&[Status::Exhausted, Status::Generating], 4)),
            InProgress
        );
        // Exhausted: a last run that was, no questions left, or a pause.
        assert_eq!(
            automatic_progress(&session_with(&[Status::Exhausted], 4)),
            Exhausted
        );
        assert_eq!(
            automatic_progress(&session_with(&[Status::Completed], 0)),
            Exhausted
        );
        assert_eq!(automatic_progress(&session_with(&[], 0)), Exhausted);
        let mut paused = session_with(&[Status::Stopped], 4);
        paused.exhausted = true;
        assert_eq!(automatic_progress(&paused), Exhausted);
        // Resumed with questions left: a new start is possible again.
        paused.resumed = true;
        assert_eq!(automatic_progress(&paused), BeforeStart);
        // An earlier exhausted run followed by a later one does not count.
        assert_eq!(
            automatic_progress(&session_with(&[Status::Exhausted, Status::Completed], 4)),
            BeforeStart
        );
    }

    #[derive(Clone, PartialEq)]
    struct SectionProps {
        session: Option<AiSessionWire>,
        open: bool,
    }

    #[component]
    fn SectionHarness(props: SectionProps) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(props.open),
        });
        let frame =
            crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut session = frame.assistant.session;
            session.set(props.session.clone());
        });
        let started = (frame.automation_active)();
        rsx! {
            AutomaticQuestions { topic_id: Uuid::from_u128(7).to_string() }
            p { "automation-started={started}" }
        }
    }

    fn render_section(session: Option<AiSessionWire>) -> String {
        render_section_in(session, true, crate::work_mode::WorkMode::Full)
    }

    fn render_section_in(
        session: Option<AiSessionWire>,
        open: bool,
        mode: crate::work_mode::WorkMode,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(SectionHarness, SectionProps { session, open });
        crate::test_support::provide_mode_root(&mut dom, mode);
        dom.rebuild_in_place();
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn the_read_starts_only_while_the_private_panel_is_open() {
        use crate::work_mode::WorkMode;
        let closed = render_section_in(None, false, WorkMode::Full);
        assert!(closed.contains("automation-started=false"), "{closed}");
        let open = render_section_in(None, true, WorkMode::Full);
        assert!(open.contains("automation-started=true"), "{open}");
    }

    #[test]
    fn in_the_simple_view_the_private_panel_keeps_no_settings_control() {
        use crate::work_mode::WorkMode;
        // The simple view leaves the private panel only reading and points to
        // full work: the settings path is a control, so full work brings it
        // back (`work-mode.spec.ts` pins the panel's controls on the screen).
        for session in [None, Some(session_with(&[], 4))] {
            let html = render_section_in(session.clone(), true, WorkMode::Simple);
            assert!(!html.contains("id=\"automatic-settings\""), "{html}");
            let full = render_section_in(session, true, WorkMode::Full);
            assert!(full.contains("id=\"automatic-settings\""), "{full}");
        }
    }

    #[component]
    fn LinesHarness(
        progress: AutomaticProgress,
        policy: Option<AutomationLimitPolicyWire>,
    ) -> Element {
        rsx! { AutomaticPolicyLines { progress, policy } }
    }

    fn render_lines(
        progress: AutomaticProgress,
        policy: Option<AutomationLimitPolicyWire>,
    ) -> String {
        let mut dom =
            VirtualDom::new_with_props(LinesHarness, LinesHarnessProps { progress, policy });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn without_a_session_only_the_settings_path_is_shown() {
        let html = render_section(None);
        assert!(
            html.contains("data-component=\"automatic-settings-link\""),
            "{html}"
        );
        assert!(html.contains("id=\"automatic-settings\""), "{html}");
        assert!(
            html.contains(">Automation limit settings</button>"),
            "{html}"
        );
        // A control, not a link: no address is in the markup.
        assert!(!html.contains("sharing-settings"), "{html}");
        assert!(
            !html.contains("data-component=\"automatic-progress\""),
            "{html}"
        );
        assert!(
            !html.contains("data-component=\"automatic-limit\""),
            "{html}"
        );
        assert!(!html.contains("Automatic progress"), "{html}");
    }

    #[test]
    fn with_a_session_the_head_has_the_status_line_and_the_settings_path() {
        use AutomaticRunStatusWire as Status;
        for (runs, remaining, token, text) in [
            (vec![], 4, "before_start", "Automatic progress: not started"),
            (
                vec![Status::WaitingForAnswer],
                4,
                "in_progress",
                "Automatic progress: in progress",
            ),
            (
                vec![Status::Completed],
                0,
                "exhausted",
                "Automatic progress: exhausted",
            ),
        ] {
            let html = render_section(Some(session_with(&runs, remaining)));
            assert!(
                html.contains(&format!("data-automatic-progress=\"{token}\"")),
                "{html}"
            );
            assert!(html.contains(text), "{html}");
            assert!(html.contains("id=\"automatic-settings\""), "{html}");
            assert!(!html.contains("sharing-settings"), "{html}");
            // The head: heading, then progress, then the path, then the help.
            let at = |needle: &str| {
                html.find(needle)
                    .unwrap_or_else(|| panic!("{needle}: {html}"))
            };
            assert!(at("id=\"automatic-questions-heading\"") < at("id=\"automatic-progress\""));
            assert!(
                at("id=\"automatic-progress\"") < at("data-component=\"automatic-settings-link\"")
            );
            assert!(
                at("data-component=\"automatic-settings-link\"")
                    < at("id=\"automatic-questions-help\"")
            );
            // The start control and the empty-run line are as before.
            assert!(html.contains("id=\"automatic-start\""), "{html}");
        }
    }

    #[test]
    fn the_limit_line_shows_the_deployment_value_or_that_none_is_set() {
        use AutomaticProgress::BeforeStart;
        let set = render_lines(
            BeforeStart,
            Some(AutomationLimitPolicyWire {
                question_limit: Some(7),
            }),
        );
        assert!(set.contains("data-component=\"automatic-limit\""), "{set}");
        assert!(set.contains("data-limit=\"set\""), "{set}");
        assert!(set.contains("data-question-limit=\"7\""), "{set}");
        assert!(set.contains("Question limit: 7 per session"), "{set}");
        let unset = render_lines(
            BeforeStart,
            Some(AutomationLimitPolicyWire {
                question_limit: None,
            }),
        );
        assert!(unset.contains("data-limit=\"unset\""), "{unset}");
        assert!(!unset.contains("data-question-limit"), "{unset}");
        assert!(
            unset.contains("Question limit: not set; a private AI session cannot be opened."),
            "{unset}"
        );
        // A policy not read (being read or lost) draws no value, and the
        // progress stays.
        let html = render_lines(BeforeStart, None);
        assert!(!html.contains("automatic-limit"), "{html}");
        assert!(
            html.contains("data-automatic-progress=\"before_start\""),
            "{html}"
        );
    }
}
