// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The three forms of the private AI panel on the shared form behaviour: the
//! question, a private insight and a summary to share. Every problem the
//! input alone decides is shown at once in field order, the first one takes
//! the focus, and nothing is sent until the input is valid. The drafts live
//! in the topic frame, so they outlive a move between screens and closing the
//! panel; the frame sends the requests. Asking is the panel's standing form
//! (it never closes); an insight and a summary open in place and close with
//! their sentence once the server confirmed them.
//!
//! The question budget is the server's: a question, an insight's summary and
//! every AI check spend it, and nothing here renews or works around it.

use std::rc::Rc;

use dioxus::fullstack::ByteStream;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::MaterialWire;
use ideapot_wire::{AiSessionWire, AskTopicAiRequestWire};

use crate::command::Command;
use crate::controls::{
    CheckOption, ChoiceGroup, DetailDisclosure, FeedbackMessage, InputControl, SelectControl, Tone,
};
use crate::form::{
    use_form, use_form_store, use_landing, FormDisclosure, FormModel, FormRequest, FormShell,
    FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads, ProgressShown,
};
use crate::i18n::{use_text, Msg};
use crate::private_facilitator::{budget_stop, private_question_input_disabled};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// The turn a confirmed question made: the last turn of the response whose
/// question is this one (a retained command is only ever sent again with the
/// same question, so it is the same command's turn). The nil id when the
/// response holds none: nothing to land on, the confirmation stands.
pub(crate) fn recorded_turn(session: &AiSessionWire, question: &str) -> Uuid {
    session
        .turns
        .iter()
        .rev()
        .find(|turn| turn.question.trim() == question.trim())
        .and_then(|turn| Uuid::parse_str(&turn.turn_id).ok())
        .unwrap_or_else(Uuid::nil)
}

/// The insight a confirmed request made: the last one with this text.
pub(crate) fn recorded_insight(session: &AiSessionWire, body: &str) -> Uuid {
    session
        .insights
        .iter()
        .rev()
        .find(|insight| insight.body.trim() == body.trim())
        .and_then(|insight| Uuid::parse_str(&insight.insight_id).ok())
        .unwrap_or_else(Uuid::nil)
}

/// The summary a confirmed request made: the last one of the session.
pub(crate) fn recorded_summary(session: &AiSessionWire) -> Uuid {
    session
        .summaries
        .last()
        .and_then(|summary| Uuid::parse_str(&summary.summary_id).ok())
        .unwrap_or_else(Uuid::nil)
}

/// The keys of what an earlier-answer lookup depends on: the topic, the
/// session, the question and the mode. Replacing the keyed scope that holds
/// the lookup cancels every read that is still outstanding, A → B → A edits
/// included.
pub(crate) fn reuse_key(
    topic_id: &str,
    session_id: Option<&str>,
    question: &str,
    mode: &str,
) -> String {
    format!("{:?}", (topic_id, session_id, question, mode))
}

// ── The question ──────────────────────────────────────────────────────────

impl Command for AskTopicAiRequestWire {
    fn command_id(&self) -> Uuid {
        Uuid::parse_str(&self.command_id).unwrap_or_else(|_| Uuid::nil())
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

impl FormRequest for AskTopicAiRequestWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        self.send_reporting(|_| {}).await
    }

    /// The answer is a progress stream: each stage the question enters is
    /// reported as it arrives.
    async fn send_reporting(
        self,
        report: impl FnMut(ProgressShown) + 'static,
    ) -> Result<Uuid, ServerFnError> {
        let question = self.question.clone();
        let stream = crate::routes::ask_topic_ai(self).await?;
        asked_turn(stream, &question, report).await
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::Turn { id: *recorded })
    }
}

/// The turn the question of `stream` recorded, each stage it entered told to
/// `report` on the way. A stream that ends without its outcome is an unknown
/// one (see [`crate::job_progress::read_job_stream`]): the form keeps the
/// same request to confirm it.
pub(crate) async fn asked_turn(
    stream: ByteStream,
    question: &str,
    report: impl FnMut(ProgressShown),
) -> Result<Uuid, ServerFnError> {
    let session = crate::job_progress::read_job_reporting(stream, report).await?;
    Ok(recorded_turn(&session, question))
}

/// The fields of the question form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AskField {
    Mode,
    Question,
}

/// The question the member is typing. The session and the objection it is
/// about are pinned at every touch, so the same question, mode and objection
/// are the same command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AskDraft {
    pub(crate) mode: String,
    pub(crate) question: String,
    pub(crate) session_id: String,
    pub(crate) objection: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AskEdit {
    Mode(String),
    Question(String),
}

/// What the question reads from the frame at each touch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskCtx {
    pub(crate) session_id: String,
    pub(crate) objection: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AskSpec;

impl FormSpec for AskSpec {
    type Draft = AskDraft;
    type Field = AskField;
    type Edit = AskEdit;
    type Ctx = AskCtx;
    type Request = AskTopicAiRequestWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &AskCtx) -> AskDraft {
        AskDraft {
            session_id: ctx.session_id.clone(),
            objection: ctx.objection,
            ..AskDraft::default()
        }
    }

    fn apply(draft: &mut AskDraft, edit: AskEdit) -> AskField {
        match edit {
            AskEdit::Mode(mode) => {
                draft.mode = mode;
                AskField::Mode
            }
            AskEdit::Question(question) => {
                draft.question = question;
                AskField::Question
            }
        }
    }

    fn validate(draft: &AskDraft) -> Issues<AskField> {
        Issues::new(if blank(&draft.question) {
            vec![Issue {
                field: AskField::Question,
                message: Msg::QuestionRequired,
            }]
        } else {
            Vec::new()
        })
    }

    fn revalidates(_: AskField) -> bool {
        false
    }

    fn request(_topic_id: Uuid, draft: &AskDraft) -> AskTopicAiRequestWire {
        AskTopicAiRequestWire {
            session_id: draft.session_id.clone(),
            command_id: String::new(),
            question: draft.question.clone(),
            objection_id: draft.objection.map(|id| id.to_string()),
            facilitation_mode: (!draft.mode.is_empty()).then(|| draft.mode.clone()),
        }
    }

    fn field_id(field: AskField, _base: &str) -> String {
        match field {
            AskField::Mode => "ask-ai-purpose".to_owned(),
            AskField::Question => "private-ai-question".to_owned(),
        }
    }

    /// The server's refusals are general sentences; none belongs to a field.
    fn server_field(_: Rejection) -> Option<AskField> {
        None
    }

    /// The session and the objection the question is about at this touch.
    fn refresh_pin(draft: &mut AskDraft, ctx: &AskCtx) {
        draft.session_id = ctx.session_id.clone();
        draft.objection = ctx.objection;
    }
}

/// What a refused question says, chosen by the refusal's code (the same
/// four the clarification request tells apart): a changed topic, an AI
/// processing approval that is missing and an unusable model answer each say
/// that no question was used; a spent budget says the budget's sentence; any
/// other refusal the general one. The retained command is the form's, as
/// before.
pub(crate) fn ask_failure(refusal: Rejection) -> Msg {
    use ideapot_wire::MessageCodeWire as C;
    if let Some(charged) = refusal.model_call_failure() {
        return charged;
    }
    match refusal.code() {
        Some(C::RequestConflict) => Msg::AskFailConflict,
        Some(C::Denied) => Msg::AskFailDenied,
        Some(C::AiUnavailable) => Msg::AskFailUnavailable,
        Some(C::BudgetExhausted) => Msg::BudgetExhausted,
        Some(C::SourceNotSent) => Msg::ConnectorSourceNotSent,
        _ => Msg::AskNotAnswered,
    }
}

/// Why `Ask privately` cannot be used now: only the session's question
/// budget stops it. Without a session the first question opens one.
pub(crate) fn ask_blocked(session: Option<&AiSessionWire>) -> Option<Msg> {
    session.and_then(budget_stop)
}

/// What `Ask privately` does with the draft as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskStart {
    /// The form submits: to the session, or, without one, to show the
    /// draft's problems (nothing is sent).
    Submit,
    /// No session yet and a question to send: the frame opens the session
    /// (opening is idempotent), then submits the same form with it.
    OpenSession,
    /// Nothing: a request of the panel is under way, or the budget stops it.
    Wait,
}

pub(crate) fn ask_start(
    session: Option<&AiSessionWire>,
    draft: &AskDraft,
    sendable: bool,
) -> AskStart {
    if !sendable {
        AskStart::Wait
    } else if session.is_some() || !AskSpec::validate(draft).is_empty() {
        AskStart::Submit
    } else {
        AskStart::OpenSession
    }
}

/// What the screen says when the session did not open: a server without an
/// AI setup says that; every other failure has the general sentence.
pub(crate) fn not_opened_message(error: &ServerFnError) -> Msg {
    let refusal = crate::refusal::rejection_of(error);
    if refusal.is(ideapot_wire::MessageCodeWire::AiNotConfigured) {
        Msg::Refused(refusal)
    } else {
        Msg::SessionUnavailable
    }
}

/// The session could not be opened for a question: the question form's
/// status line says why; nothing was sent and the question stays.
pub(crate) fn session_not_opened(model: &mut FormModel<AskSpec>, why: Msg) {
    model.status = Some(FormStatus::Refused(why));
}

/// The question form as drawn: the question beside the mark that says it is
/// private, and, right above `Ask privately`, the sentence that says what
/// asking sends to the external model provider (it describes the question
/// too); beside `Ask privately`, the progress line of a question under way
/// (the stage, announced as it changes, then the seconds it has taken,
/// outside the announcement; `waited` is the seconds since the stage
/// arrived); after the ask, what the panel puts right there (`after_ask`:
/// the budget's stop and the way to resume while it stops asking), then the
/// facilitation mode behind a closed "Advanced" disclosure (no mode is the
/// general answer; a chosen one stays named on the closed summary). A
/// refused question says its own sentence; an unknown one and the rest say
/// the shared ones.
#[component]
pub(crate) fn AskFormView(
    base: String,
    draft: AskDraft,
    issues: Issues<AskField>,
    status: Option<FormStatus>,
    busy: bool,
    disabled: bool,
    blocked_reason: Option<Msg>,
    #[props(default)] progress: Option<ProgressShown>,
    #[props(default)] waited: u32,
    #[props(default)] onedit: EventHandler<AskEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
    #[props(default)] after_ask: Option<Element>,
    children: Element,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(ask_failure(*refusal)),
        _ => None,
    };
    let provider = format!("{base}-provider");
    let chosen_mode = crate::ai_output::facilitation_mode(&draft.mode).map(|mode| {
        t.get(Msg::FacilitationModeLine {
            label: t.get(mode).into_owned(),
        })
        .into_owned()
    });
    // While the budget stops asking nothing can be under way, and the row is
    // as before.
    let beside_submit = blocked_reason.is_none().then(|| {
        rsx! {
            crate::job_progress::ProgressLine { base: base.clone(), progress, waited }
        }
    });
    // What the panel puts right after the ask, then the facilitation mode:
    // both follow `Ask privately` (and the form's status line), so the
    // question, the provider notice and the ask fit the panel's visible
    // height at a 900px window; the mode is outside the fields' fieldset, so
    // it takes the busy state itself.
    let after_submit = rsx! {
        if let Some(after_ask) = after_ask {
            {after_ask}
        }
        DetailDisclosure {
            id: "{base}-options",
            summary: t.get(Msg::AskOptions).into_owned(),
            note: chosen_mode,
            SelectControl {
                id: AskSpec::field_id(AskField::Mode, &base),
                label: t.get(Msg::FacilitationModeField).into_owned(),
                options: vec![
                    ("clarification".to_owned(), t.get(Msg::ModeClarification).into_owned()),
                    ("conflict_detection".to_owned(), t.get(Msg::ModeConflictDetection).into_owned()),
                    ("minority_views".to_owned(), t.get(Msg::ModeMinorityViews).into_owned()),
                    ("insight_generation".to_owned(), t.get(Msg::ModeInsightGeneration).into_owned()),
                    ("socratic".to_owned(), t.get(Msg::ModeSocratic).into_owned()),
                ],
                value: draft.mode.clone(),
                placeholder: t.get(Msg::ModeGeneral).into_owned(),
                hint: t.get(Msg::ModeHelp).into_owned(),
                disabled: disabled || busy,
                onchange: move |event: FormEvent| onedit.call(AskEdit::Mode(event.value())),
            }
        }
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::AskFormName).into_owned(),
            submit: t.get(Msg::AskSubmit).into_owned(),
            working: t.get(Msg::AskWorking).into_owned(),
            busy,
            status: if refusal.is_some() { None } else { status },
            blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
            onsubmit,
            after_submit,
            beside_submit,
            div { class: "private-facilitator__question",
                span { class: "private-mark", "{t.get(Msg::PrivateMark)}" }
                InputControl {
                    id: AskSpec::field_id(AskField::Question, &base),
                    label: t.get(Msg::QuestionField).into_owned(),
                    multiline: true,
                    value: Some(draft.question.clone()),
                    hint: t.get(Msg::QuestionHint).into_owned(),
                    described_by: provider.clone(),
                    error: issues
                        .message_of(AskField::Question)
                        .map(|message| t.get(message.clone()).into_owned()),
                    disabled,
                    oninput: move |event: FormEvent| onedit.call(AskEdit::Question(event.value())),
                }
            }
            {children}
            if let Some(refusal) = refusal {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refusal).into_owned(),
                }
            }
            p { id: "{provider}", class: "form-note", "{t.get(Msg::AskProviderNotice)}" }
        }
    }
}

/// The question form on the frame's state. It is always there and never
/// closes; a confirmed question lands on its turn. Without a session the
/// first `Ask privately` has the frame open it and then send the same
/// question (see [`ask_start`]); a session that cannot be opened is said in
/// the form's status line and nothing is asked. `after_ask` is drawn right
/// after the ask (see [`AskFormView`]).
#[component]
pub(crate) fn AskForm(topic_id: String, #[props(default)] after_ask: Option<Element>) -> Element {
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let base = "ask-ai".to_owned();
    let Ok(topic) = Uuid::parse_str(&topic_id) else {
        return rsx! {};
    };
    let session = (assistant.session)();
    let objection = (frame.selected_objection)();
    let ctx = AskCtx {
        session_id: session
            .as_ref()
            .map(|current| current.session_id.clone())
            .unwrap_or_default(),
        objection,
    };
    let form = use_form(assistant.forms.ask, Uuid::nil(), topic, base.clone(), 0);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let progress = form.progress();
    let waited = crate::job_progress::use_waited(progress);
    let _deferred = use_landing(
        form.slot.on_demand,
        LandingReads {
            workbench: None,
            understanding: None,
            agreement: None,
            session: session.clone().map(Rc::new),
            sent: None,
            incoming: None,
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        },
    );
    let pending = (assistant.pending)();
    let disabled = private_question_input_disabled(session.as_ref(), pending);
    let blocked_reason = ask_blocked(session.as_ref());
    // Opening the session for the question is part of asking it.
    let busy = busy || (session.is_none() && (assistant.opening)().busy);
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    let reuse = reuse_key(
        &topic_id,
        session.as_ref().map(|current| current.session_id.as_str()),
        &draft.question,
        &draft.mode,
    );
    let mode = (!draft.mode.is_empty()).then(|| draft.mode.clone());
    let question = draft.question.clone();
    let follow = use_callback(move |target: String| {
        let mut request = frame.detail_request;
        request.set(Some(crate::topic_frame::DetailRequest::new(target)));
    });
    let sendable = blocked_reason.is_none() && !pending;
    let start = ask_start(session.as_ref(), &draft, sendable);
    rsx! {
        AskFormView {
            base,
            draft,
            issues,
            status,
            busy,
            disabled,
            blocked_reason,
            progress,
            waited,
            after_ask,
            onedit: move |edit| editing.edit(&edit_ctx, edit),
            onsubmit: move |_| match start {
                AskStart::Submit => submitting.submit(&submit_ctx),
                AskStart::OpenSession => assistant.open_session_and_ask(
                    topic.to_string(),
                    crate::private_facilitator::AskAfterOpen {
                        form: submitting.clone(),
                        objection: submit_ctx.objection,
                    },
                ),
                AskStart::Wait => {}
            },
            if !blank(&question) {
                for key in [reuse.clone()] {
                    crate::answer_reuse::ReuseAnswers {
                        key: "{key}",
                        topic_id: topic_id.clone(),
                        question: question.clone(),
                        facilitation_mode: mode.clone(),
                        onfollow: move |target| follow.call(target),
                    }
                }
                for key in [reuse] {
                    crate::answer_reuse::ExpertAnswerReuse {
                        key: "expert-{key}",
                        id_prefix: "private",
                        topic_id: topic_id.clone(),
                        question: question.clone(),
                        recipient_id: None,
                    }
                }
            }
        }
    }
}

// ── A private insight ─────────────────────────────────────────────────────

/// A request to keep a private insight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InsightRequest {
    pub(crate) session_id: String,
    pub(crate) command_id: Uuid,
    pub(crate) body: String,
}

impl Command for InsightRequest {
    fn command_id(&self) -> Uuid {
        self.command_id
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for InsightRequest {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        let session = crate::sharing::save_private_insight(
            self.session_id,
            self.command_id.to_string(),
            self.body.clone(),
        )
        .await?;
        Ok(recorded_insight(&session, &self.body))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::Insight { id: *recorded })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum InsightField {
    Insight,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InsightDraft {
    pub(crate) body: String,
    pub(crate) session_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InsightEdit(pub(crate) String);

/// What the insight reads from the frame at each touch: the session it is
/// kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionCtx {
    pub(crate) session_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InsightSpec;

impl FormSpec for InsightSpec {
    type Draft = InsightDraft;
    type Field = InsightField;
    type Edit = InsightEdit;
    type Ctx = SessionCtx;
    type Request = InsightRequest;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &SessionCtx) -> InsightDraft {
        InsightDraft {
            body: String::new(),
            session_id: ctx.session_id.clone(),
        }
    }

    fn apply(draft: &mut InsightDraft, edit: InsightEdit) -> InsightField {
        draft.body = edit.0;
        InsightField::Insight
    }

    fn validate(draft: &InsightDraft) -> Issues<InsightField> {
        Issues::new(if blank(&draft.body) {
            vec![Issue {
                field: InsightField::Insight,
                message: Msg::InsightRequired,
            }]
        } else {
            Vec::new()
        })
    }

    fn revalidates(_: InsightField) -> bool {
        false
    }

    fn request(_topic_id: Uuid, draft: &InsightDraft) -> InsightRequest {
        InsightRequest {
            session_id: draft.session_id.clone(),
            command_id: Uuid::nil(),
            body: draft.body.clone(),
        }
    }

    fn field_id(_: InsightField, base: &str) -> String {
        format!("{base}-body")
    }

    fn server_field(_: Rejection) -> Option<InsightField> {
        None
    }

    fn refresh_pin(draft: &mut InsightDraft, ctx: &SessionCtx) {
        draft.session_id = ctx.session_id.clone();
    }
}

/// The insight form as drawn.
#[component]
pub(crate) fn InsightFormView(
    base: String,
    draft: InsightDraft,
    issues: Issues<InsightField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<InsightEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::InsightSubmit).into_owned(),
            submit: t.get(Msg::InsightSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            InputControl {
                id: InsightSpec::field_id(InsightField::Insight, &base),
                label: t.get(Msg::InsightField).into_owned(),
                multiline: true,
                value: Some(draft.body.clone()),
                error: issues
                    .message_of(InsightField::Insight)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(InsightEdit(event.value())),
            }
        }
    }
}

/// The "Write a private insight" form on the frame's state.
#[component]
pub(crate) fn InsightForm(topic_id: String) -> Element {
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let base = "private-insight".to_owned();
    let Ok(topic) = Uuid::parse_str(&topic_id) else {
        return rsx! {};
    };
    let session = (assistant.session)();
    let ctx = SessionCtx {
        session_id: session
            .as_ref()
            .map(|current| current.session_id.clone())
            .unwrap_or_default(),
    };
    let form = use_form(assistant.forms.insight, Uuid::nil(), topic, base.clone(), 0);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::InsightOpen,
            outcome: Msg::InsightSaved,
            offered: session.is_some(),
            on_demand,
            panel: true,
            data: LandingReads {
                workbench: None,
                understanding: None,
                agreement: None,
                session: session.map(Rc::new),
                sent: None,
                incoming: None,
                concepts: None,
                impact: None,
                executions: None,
                artifacts: None,
                handoff: None,
                client_relay: None,
                sharing_policy: None,
                notifications: None,
            },
            InsightFormView {
                base,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

// ── A summary to share ────────────────────────────────────────────────────

/// A request to summarize chosen questions, and the materials attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SummaryRequest {
    pub(crate) session_id: String,
    pub(crate) command_id: Uuid,
    pub(crate) turn_ids: Vec<String>,
    pub(crate) material_ids: Vec<Uuid>,
}

impl Command for SummaryRequest {
    fn command_id(&self) -> Uuid {
        self.command_id
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for SummaryRequest {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        self.send_reporting(|_| {}).await
    }

    /// The answer is the summary's progress stream: each stage the summary
    /// enters is reported as it arrives.
    async fn send_reporting(
        self,
        report: impl FnMut(ProgressShown) + 'static,
    ) -> Result<Uuid, ServerFnError> {
        let stream = crate::sharing::generate_sharing_summary(
            self.session_id,
            self.command_id.to_string(),
            self.turn_ids,
            self.material_ids,
        )
        .await?;
        summary_made(stream, report).await
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::Summary { id: *recorded })
    }
}

/// The summary the stream of a summary request recorded, each stage it
/// entered told to `report` on the way. A stream that ends without its
/// outcome is an unknown one: the form keeps the same request to confirm it.
pub(crate) async fn summary_made(
    stream: ByteStream,
    report: impl FnMut(ProgressShown),
) -> Result<Uuid, ServerFnError> {
    let session = crate::job_progress::read_job_reporting(stream, report).await?;
    Ok(recorded_summary(&session))
}

/// The materials a summary may attach among those the workbench read holds:
/// still selected, and still citable for the AI. A withdrawn, unavailable or
/// otherwise excluded source cannot stay selected without being seen.
pub(crate) fn current_summary_materials(
    selected: &[Uuid],
    materials: &[MaterialWire],
) -> Vec<Uuid> {
    selected
        .iter()
        .copied()
        .filter(|id| {
            materials.iter().any(|material| {
                material.material_id == *id && crate::workbench::ai_selectable(material)
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SummaryField {
    Turns,
    Materials,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SummaryDraft {
    pub(crate) turns: Vec<String>,
    pub(crate) materials: Vec<Uuid>,
    pub(crate) session_id: String,
    /// The questions the session says a summary can use now (history cannot),
    /// as of the last touch.
    pub(crate) usable: Vec<String>,
}

impl SummaryDraft {
    /// The chosen questions a summary can still use.
    fn chosen_turns(&self) -> Vec<String> {
        self.turns
            .iter()
            .filter(|id| self.usable.contains(id))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SummaryEdit {
    Turn(String, bool),
    Material(Uuid, bool),
}

/// What the summary reads from the frame at each touch: the session, the
/// questions it can use and the workbench read the materials come from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SummaryCtx {
    pub(crate) session_id: String,
    pub(crate) usable: Vec<String>,
    pub(crate) materials: Option<Rc<ideapot_wire::workbench::TopicWorkbenchWire>>,
}

/// The questions of a session a summary or a share can still use.
pub(crate) fn usable_turns(session: &AiSessionWire) -> Vec<String> {
    session
        .turns
        .iter()
        .filter(|turn| turn.answer.stale.is_empty())
        .map(|turn| turn.turn_id.clone())
        .collect()
}

fn toggled<T: PartialEq>(list: &mut Vec<T>, value: T, on: bool) {
    list.retain(|item| item != &value);
    if on {
        list.push(value);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SummarySpec;

impl FormSpec for SummarySpec {
    type Draft = SummaryDraft;
    type Field = SummaryField;
    type Edit = SummaryEdit;
    type Ctx = SummaryCtx;
    type Request = SummaryRequest;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &SummaryCtx) -> SummaryDraft {
        SummaryDraft {
            session_id: ctx.session_id.clone(),
            usable: ctx.usable.clone(),
            ..SummaryDraft::default()
        }
    }

    fn apply(draft: &mut SummaryDraft, edit: SummaryEdit) -> SummaryField {
        match edit {
            SummaryEdit::Turn(id, on) => {
                toggled(&mut draft.turns, id, on);
                SummaryField::Turns
            }
            SummaryEdit::Material(id, on) => {
                toggled(&mut draft.materials, id, on);
                SummaryField::Materials
            }
        }
    }

    fn validate(draft: &SummaryDraft) -> Issues<SummaryField> {
        Issues::new(if draft.chosen_turns().is_empty() {
            vec![Issue {
                field: SummaryField::Turns,
                message: Msg::SummaryTurnsRequired,
            }]
        } else {
            Vec::new()
        })
    }

    fn revalidates(_: SummaryField) -> bool {
        false
    }

    fn request(_topic_id: Uuid, draft: &SummaryDraft) -> SummaryRequest {
        SummaryRequest {
            session_id: draft.session_id.clone(),
            command_id: Uuid::nil(),
            turn_ids: draft.chosen_turns(),
            material_ids: draft.materials.clone(),
        }
    }

    fn field_id(field: SummaryField, base: &str) -> String {
        match field {
            SummaryField::Turns => format!("{base}-turns"),
            SummaryField::Materials => format!("{base}-materials"),
        }
    }

    fn server_field(_: Rejection) -> Option<SummaryField> {
        None
    }

    /// What the read says now: the questions a summary can use, the
    /// materials it can attach (a selection that no longer qualifies goes).
    fn refresh_pin(draft: &mut SummaryDraft, ctx: &SummaryCtx) {
        draft.session_id = ctx.session_id.clone();
        draft.usable = ctx.usable.clone();
        let usable = draft.usable.clone();
        draft.turns.retain(|id| usable.contains(id));
        if let Some(data) = &ctx.materials {
            draft.materials = current_summary_materials(&draft.materials, &data.materials);
        }
    }
}

/// The summary form as drawn: the questions to summarize (history cannot be
/// chosen), the materials that can be attached and, above the submit button
/// it describes, what generating sends to the external model provider;
/// right below the submit button's row, the progress line of a summary under
/// way (see [`crate::job_progress::ProgressLine`]; `waited` is the seconds
/// since the stage arrived), the button keeping one box for both its labels.
/// While the session stops generating there is no line.
#[component]
pub(crate) fn SummaryFormView(
    base: String,
    session: AiSessionWire,
    materials: Vec<MaterialWire>,
    draft: SummaryDraft,
    issues: Issues<SummaryField>,
    status: Option<FormStatus>,
    busy: bool,
    blocked_reason: Option<Msg>,
    #[props(default)] progress: Option<ProgressShown>,
    #[props(default)] waited: u32,
    #[props(default)] onedit: EventHandler<SummaryEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let candidates: Vec<&MaterialWire> = materials
        .iter()
        .filter(|material| crate::workbench::ai_selectable(material))
        .collect();
    let below_submit = blocked_reason.is_none().then(|| {
        rsx! {
            crate::job_progress::ProgressLine { base: base.clone(), progress, waited }
        }
    });
    let status = match status {
        Some(FormStatus::Rejected(refusal)) => match refusal.model_call_failure() {
            Some(charged) => Some(FormStatus::Refused(charged)),
            None if refusal.is(ideapot_wire::MessageCodeWire::SourceNotSent) => {
                Some(FormStatus::Refused(Msg::ConnectorSourceNotSent))
            }
            None => Some(FormStatus::Rejected(refusal)),
        },
        other => other,
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::GenerateSummary).into_owned(),
            submit: t.get(Msg::GenerateSummary).into_owned(),
            working: t.get(Msg::AskWorking).into_owned(),
            busy,
            status,
            blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
            // What generating sends to the external model provider.
            submit_note: t.get(Msg::SummaryProviderNotice).into_owned(),
            onsubmit,
            below_submit,
            steady_submit: true,
            ChoiceGroup {
                id: SummarySpec::field_id(SummaryField::Turns, &base),
                legend: t.get(Msg::SummaryTurnsLegend).into_owned(),
                error: issues
                    .message_of(SummaryField::Turns)
                    .map(|message| t.get(message.clone()).into_owned()),
                for (index, turn) in session.turns.iter().enumerate() {
                    {
                        let id = turn.turn_id.clone();
                        let stale = !turn.answer.stale.is_empty();
                        let chosen = !stale && draft.turns.contains(&id);
                        rsx! {
                            CheckOption {
                                key: "{index}",
                                id: "{base}-qa-{index + 1}",
                                label: t.get(Msg::IncludeQa { n: index + 1 }).into_owned(),
                                checked: chosen,
                                disabled: stale,
                                onchange: move |event: FormEvent| {
                                    if !stale {
                                        onedit.call(SummaryEdit::Turn(id.clone(), event.checked()));
                                    }
                                },
                            }
                        }
                    }
                }
            }
            if !candidates.is_empty() {
                ChoiceGroup {
                    id: SummarySpec::field_id(SummaryField::Materials, &base),
                    legend: t.get(Msg::SummaryMaterialsLegend).into_owned(),
                    for (index, material) in candidates.iter().enumerate() {
                        {
                            let id = material.material_id;
                            rsx! {
                                CheckOption {
                                    key: "{index}",
                                    id: "{base}-material-{index + 1}",
                                    label: t.get(Msg::AttachMaterial { title: material.title.clone() }).into_owned(),
                                    checked: draft.materials.contains(&id),
                                    onchange: move |event: FormEvent| onedit.call(SummaryEdit::Material(id, event.checked())),
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The "Generate a summary" form on the frame's state. It opens even with no
/// question yet (the materials can be seen); generating is blocked with the
/// reason while the session is stopped.
#[component]
pub(crate) fn SummaryForm(topic_id: String) -> Element {
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let base = "sharing-summary".to_owned();
    let Ok(topic) = Uuid::parse_str(&topic_id) else {
        return rsx! {};
    };
    let Some(session) = (assistant.session)() else {
        return rsx! {};
    };
    let data = frame
        .workbench
        .snapshot()
        .map(|snapshot| snapshot.data.clone());
    let ctx = SummaryCtx {
        session_id: session.session_id.clone(),
        usable: usable_turns(&session),
        materials: data.clone(),
    };
    let form = use_form(assistant.forms.summary, Uuid::nil(), topic, base.clone(), 0);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let progress = form.progress();
    let waited = crate::job_progress::use_waited(progress);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    let stopped = budget_stop(&session);
    let sendable = stopped.is_none() && !(assistant.pending)();
    let materials = data
        .as_ref()
        .map(|data| data.materials.clone())
        .unwrap_or_default();
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::SummaryOpen,
            outcome: Msg::SummaryGenerated,
            offered: true,
            on_demand,
            panel: true,
            data: LandingReads {
                workbench: None,
                understanding: None,
                agreement: None,
                session: Some(Rc::new(session.clone())),
                sent: None,
                incoming: None,
                concepts: None,
                impact: None,
                executions: None,
                artifacts: None,
                handoff: None,
                client_relay: None,
                sharing_policy: None,
                notifications: None,
            },
            SummaryFormView {
                base,
                session,
                materials,
                draft,
                issues,
                status,
                busy,
                blocked_reason: stopped,
                progress,
                waited,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| {
                    if sendable {
                        submitting.submit(&submit_ctx);
                    }
                },
            }
        }
    }
}

// ── The frame's stores ────────────────────────────────────────────────────

/// The frame's states of the panel's three forms, one store per kind (see
/// [`crate::form::FormStore`]): drafts, problems, status lines, retained
/// requests and the open or closed state outlive a move between the topic's
/// screens and the panel's closing, and a coded refusal of the topic clears
/// them all.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AssistantForms {
    pub(crate) ask: FormStore<AskSpec>,
    pub(crate) insight: FormStore<InsightSpec>,
    pub(crate) summary: FormStore<SummarySpec>,
}

/// The stores of the panel's forms, created once per topic by the topic
/// frame; a confirmed submission reads the session again (`revision`).
pub(crate) fn use_assistant_forms(revision: Signal<u64>) -> AssistantForms {
    AssistantForms {
        ask: use_form_store(revision),
        insight: use_form_store(revision),
        summary: use_form_store(revision),
    }
}

impl AssistantForms {
    /// Whether any of the forms has a request under way.
    pub(crate) fn busy(self) -> bool {
        self.ask.slot(Uuid::nil()).model.read().busy()
            || self.insight.slot(Uuid::nil()).model.read().busy()
            || self.summary.slot(Uuid::nil()).model.read().busy()
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.ask.reset();
        self.insight.reset();
        self.summary.reset();
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::form::tests::{fixtures, session_read};
    use crate::form::{FormModel, Submission};
    use ideapot_wire::MessageCodeWire;
    use ideapot_wire::{JobKindWire, ProgressStageWire};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn ask_ctx() -> AskCtx {
        AskCtx {
            session_id: id(7).to_string(),
            objection: None,
        }
    }

    /// A model of the question form with `question` typed.
    fn typed(question: &str, mode: &str) -> FormModel<AskSpec> {
        let mut model = FormModel::<AskSpec>::default();
        model.pin(&ask_ctx());
        model.edit(AskEdit::Question(question.into()));
        model.edit(AskEdit::Mode(mode.into()));
        model
    }

    fn sent(submission: Submission<AskField, AskTopicAiRequestWire>) -> AskTopicAiRequestWire {
        match submission {
            Submission::Send(request) => *request,
            other => panic!("not sent: {other:?}"),
        }
    }

    fn refused() -> ServerFnError {
        crate::test_support::coded(ideapot_wire::MessageCodeWire::Denied)
    }

    fn lost() -> ServerFnError {
        crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable)
    }

    #[test]
    fn an_empty_question_is_refused_on_its_field() {
        let mut model = typed("   ", "");
        let submission = model.submit(id(7));
        assert_eq!(submission, Submission::Invalid(AskField::Question));
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        assert_eq!(
            model.issues.message_of(AskField::Question),
            Some(&Msg::QuestionRequired)
        );
        // Nothing was retained or sent.
        assert!(model.retry.request.is_none());
        assert!(!model.busy());
        // Positive control: a question is sent.
        let mut model = typed("What matters?", "");
        assert!(matches!(model.submit(id(7)), Submission::Send(_)));
    }

    #[test]
    fn the_same_question_mode_and_objection_reuse_the_command() {
        let mut model = typed("What matters?", "clarification");
        let first = sent(model.submit(id(7)));
        let generation = model.generation;
        // The server refused it: the input stays and the next submit of the
        // same input is the same command.
        let settled = model.settle(generation, Err(refused())).unwrap();
        assert!(matches!(settled.0, Err(FormStatus::Rejected(_))));
        assert_eq!(model.draft.question, "What matters?");
        let again = sent(model.submit(id(7)));
        assert_eq!(again.command_id, first.command_id);
        assert_eq!(again, first);
        // A changed mode is another command (nothing is unknown here).
        let settled = model.settle(generation, Err(refused())).unwrap();
        assert!(settled.0.is_err());
        model.edit(AskEdit::Mode("socratic".into()));
        let other_mode = sent(model.submit(id(7)));
        assert_ne!(other_mode.command_id, first.command_id);
        assert_eq!(other_mode.facilitation_mode.as_deref(), Some("socratic"));
        // So is another objection.
        let settled = model.settle(generation, Err(refused())).unwrap();
        assert!(settled.0.is_err());
        model.pin(&AskCtx {
            objection: Some(id(11)),
            ..ask_ctx()
        });
        let with_objection = sent(model.submit(id(7)));
        assert_ne!(with_objection.command_id, other_mode.command_id);
        assert_eq!(with_objection.objection_id, Some(id(11).to_string()));
    }

    #[test]
    fn an_unknown_question_is_compared_before_the_rules() {
        let mut model = typed("What matters?", "clarification");
        let first = sent(model.submit(id(7)));
        let generation = model.generation;
        let settled = model.settle(generation, Err(lost())).unwrap();
        assert_eq!(settled.0, Err(FormStatus::Unknown));
        assert!(model.retry.unknown);
        // A changed input (here one the rules would refuse, too) is not
        // sent and not validated: the earlier submission comes first.
        model.edit(AskEdit::Question(String::new()));
        assert_eq!(model.submit(id(7)), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        model.edit(AskEdit::Question("Another question".into()));
        assert_eq!(model.submit(id(7)), Submission::Edited);
        // Put back, the same request confirms it: the same command.
        model.edit(AskEdit::Question("What matters?".into()));
        let confirm = sent(model.submit(id(7)));
        assert_eq!(confirm.command_id, first.command_id);
    }

    #[test]
    fn a_successful_question_clears_the_question_and_mode() {
        let mut model = typed("What matters?", "clarification");
        sent(model.submit(id(7)));
        let generation = model.generation;
        let settled = model.settle(generation, Ok(id(40))).unwrap();
        assert_eq!(settled.0, Ok(id(40)));
        assert_eq!(model.draft.question, "");
        assert_eq!(model.draft.mode, "");
        assert!(model.status.is_none());
        assert!(model.retry.request.is_none());
    }

    #[test]
    fn recorded_turn_takes_the_last_turn_of_the_question() {
        let mut session = session_read();
        session.turns[0].question = "What matters?".into();
        let again = ideapot_wire::AiSessionTurnWire {
            turn_id: id(41).to_string(),
            ..session.turns[0].clone()
        };
        session.turns.push(again);
        assert_eq!(recorded_turn(&session, "What matters?"), id(41));
        // Whitespace around the text is not a difference.
        assert_eq!(recorded_turn(&session, "  What matters?\n"), id(41));
        // No such question: nothing to land on.
        assert_eq!(recorded_turn(&session, "Something else"), Uuid::nil());
        assert_eq!(recorded_insight(&session, "B"), id(5));
        assert_eq!(recorded_insight(&session, "Other"), Uuid::nil());
        assert_eq!(recorded_summary(&session), id(6));
        let mut empty = session;
        empty.summaries.clear();
        assert_eq!(recorded_summary(&empty), Uuid::nil());
    }

    #[component]
    fn AskView(
        status: Option<FormStatus>,
        #[props(default)] mode: String,
        #[props(default)] korean: bool,
        #[props(default)] progress: Option<ProgressShown>,
        #[props(default)] waited: u32,
        #[props(default)] blocked: bool,
    ) -> Element {
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        rsx! {
            AskFormView {
                base: "ask-ai".to_owned(),
                draft: AskDraft {
                    mode,
                    ..AskDraft::default()
                },
                issues: Issues::none(),
                status,
                busy: progress.is_some(),
                disabled: false,
                blocked_reason: blocked.then_some(Msg::BudgetExhausted),
                progress,
                waited,
                p { "children" }
            }
        }
    }

    fn render_ask(status: Option<FormStatus>) -> String {
        render_ask_with(status, "", false)
    }

    fn render_ask_with(status: Option<FormStatus>, mode: &str, korean: bool) -> String {
        render_view(AskViewProps {
            status,
            mode: mode.to_owned(),
            korean,
            progress: None,
            waited: 0,
            blocked: false,
        })
    }

    fn render_view(props: AskViewProps) -> String {
        let mut vdom = VirtualDom::new_with_props(AskView, props);
        vdom.rebuild_in_place();
        unescaped(&dioxus_ssr::render(&vdom))
    }

    /// The question form while its question is under way: the stage the
    /// server reported with its seconds, and the seconds waited since.
    fn render_progress(
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
        blocked: bool,
    ) -> String {
        render_view(AskViewProps {
            status: None,
            mode: String::new(),
            korean,
            progress,
            waited,
            blocked,
        })
    }

    fn stage(stage: ProgressStageWire, elapsed_s: u32) -> Option<ProgressShown> {
        Some(ProgressShown {
            job: JobKindWire::PrivateQuestion,
            stage,
            elapsed_s,
        })
    }

    /// The page's text as a reader gets it (the renderer escapes quotes,
    /// apostrophes and ampersands).
    fn unescaped(html: &str) -> String {
        html.replace("&#39;", "'")
            .replace("&#34;", "\"")
            .replace("&#38;", "&")
            .replace("&quot;", "\"")
            .replace("&amp;", "&")
    }

    /// The opening tag of the element with `id`.
    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        &html[start..at + html[at..].find('>').unwrap()]
    }

    #[test]
    fn a_refused_question_says_the_ask_sentence() {
        // A refusal the form does not tell apart says the general sentence.
        let refused = render_ask(Some(FormStatus::Rejected(crate::test_support::refusal(
            ideapot_wire::MessageCodeWire::SessionUnavailable,
        ))));
        assert!(
            refused.contains(
                "The response could not be generated. Your question is still available to retry."
            ),
            "{refused}"
        );
        assert!(!refused.contains("SessionUnavailable"), "{refused}");
        assert!(!refused.contains("Not committed"), "{refused}");
        assert!(refused.contains("role=\"alert\""), "{refused}");
        // The unknown outcome and the rest keep the shared sentences.
        let unknown = render_ask(Some(FormStatus::Unknown));
        assert!(
            unknown.contains("Outcome unknown: the result could not be confirmed."),
            "{unknown}"
        );
        assert!(!unknown.contains("could not be generated"), "{unknown}");
        let edited = render_ask(Some(FormStatus::UnconfirmedEdited));
        assert!(
            edited.contains("The earlier submission is not confirmed yet."),
            "{edited}"
        );
        // Positive control: no status, no line.
        let none = render_ask(None);
        assert!(!none.contains("role=\"alert\""), "{none}");
    }

    /// D5c: the four refusals the server says of a question are four
    /// sentences (a spent budget is the budget's own); any other is the
    /// general one. The server's words are never shown, and the retained
    /// command is unchanged: the same input asked again is the same command.
    #[test]
    fn each_ask_refusal_says_its_own_sentence() {
        let table = [
            (
                MessageCodeWire::RequestConflict,
                Msg::AskFailConflict,
                "The topic changed while the answer was being prepared. No question was used; ask again.",
            ),
            (
                MessageCodeWire::Denied,
                Msg::AskFailDenied,
                "Not asked: AI is not available for this topic. No question was used.",
            ),
            (
                MessageCodeWire::AiUnavailable,
                Msg::AskFailUnavailable,
                "The AI model did not return a usable answer. No question was used; your question is still here to try again.",
            ),
            (
                MessageCodeWire::BudgetExhausted,
                Msg::BudgetExhausted,
                "Question budget exhausted. Unresolved questions remain.",
            ),
            (
                MessageCodeWire::SessionUnavailable,
                Msg::AskNotAnswered,
                "The response could not be generated. Your question is still available to retry.",
            ),
        ];
        for (code, msg, english) in &table {
            let refusal = crate::test_support::refusal(*code);
            assert_eq!(ask_failure(refusal), *msg, "{code:?}");
            let html = render_ask(Some(FormStatus::Rejected(refusal)));
            let line = &html[html.find("id=\"ask-ai-status\"").expect("the status line")..];
            assert!(line.contains(english), "{code:?}: {html}");
            assert!(!html.contains(&format!("{code:?}")), "{code:?}: {html}");
            for (other, _, other_english) in &table {
                if other != code {
                    assert!(!html.contains(other_english), "{code:?}: {html}");
                }
            }
        }
        // A charged call says its closed copy and keeps the exact command.
        for (code, msg) in [
            (MessageCodeWire::CallInterrupted, Msg::ModelCallInterrupted),
            (MessageCodeWire::CallConflict, Msg::ModelCallConflict),
            (MessageCodeWire::CallDenied, Msg::ModelCallDenied),
            (MessageCodeWire::CallUnavailable, Msg::ModelCallUnavailable),
        ] {
            let refusal = crate::test_support::refusal(code);
            assert_eq!(ask_failure(refusal), msg, "{code:?}");
            let html = render_ask(Some(FormStatus::Rejected(refusal)));
            assert!(
                html.contains(&*crate::i18n::Text::english().get(msg)),
                "{code:?}: {html}"
            );
        }
        // The same input asked again after a refusal is the same command.
        let mut model = typed("What matters?", "");
        let first = sent(model.submit(id(7)));
        let generation = model.generation;
        let unavailable = crate::test_support::coded(MessageCodeWire::AiUnavailable);
        let settled = model.settle(generation, Err(unavailable)).unwrap();
        assert_eq!(
            settled.0,
            Err(FormStatus::Rejected(crate::test_support::refusal(
                MessageCodeWire::AiUnavailable
            )))
        );
        assert_eq!(model.draft.question, "What matters?");
        let again = sent(model.submit(id(7)));
        assert_eq!(again.command_id, first.command_id);
    }

    /// S5: right above `Ask privately`, always shown, the sentence that says
    /// what asking sends to OpenAI; it describes the question too. The
    /// summary form says what generating sends above its own submit button.
    /// The sentence is short enough (three facts: what is sent, to OpenAI,
    /// under the topic's approval) for the ask to fit the panel's visible
    /// height at a 900px window.
    #[test]
    fn the_provider_notice_describes_the_question_in_both_locales() {
        let notice = "Asking sends your questions and the claims, conditions and objections you can see to OpenAI under this topic's data-processing approval.";
        let html = render_ask(None);
        assert!(
            html.contains(&format!(
                "<p id=\"ask-ai-provider\" class=\"form-note\">{notice}</p>"
            )),
            "{html}"
        );
        assert!(
            tag(&html, "private-ai-question")
                .contains("aria-describedby=\"private-ai-question-hint ask-ai-provider\""),
            "{html}"
        );
        // Directly above the submit button: nothing else is drawn between.
        let provider = html.find("id=\"ask-ai-provider\"").unwrap();
        let end = provider + html[provider..].find("</p>").unwrap();
        let submit = html.find("id=\"ask-ai-submit\"").unwrap();
        let between = &html[end..submit];
        for element in ["<p", "<span", "<textarea", "<select", "<details", "<input"] {
            assert!(!between.contains(element), "{element}: {between}");
        }
        // Not behind the closed facilitation mode either: that comes after
        // the ask, still in the form.
        let options = html.find("id=\"ask-ai-options\"").unwrap();
        let options_end = options + html[options..].find("</details>").unwrap();
        assert!(submit < options, "{html}");
        assert!(
            options_end < html.find("</form>").expect("the form ends"),
            "{html}"
        );
        // In Korean, and no English value is left.
        let korean = render_ask_with(None, "", true);
        assert!(
            korean.contains("<p id=\"ask-ai-provider\" class=\"form-note\">질문하면 내 질문과 여기서 볼 수 있는 주장·조건·이의가 이 사안의 데이터 처리 승인에 따라 OpenAI로 전송됩니다.</p>"),
            "{korean}"
        );
        assert!(!korean.contains(notice), "{korean}");
        assert!(
            tag(&korean, "private-ai-question").contains("ask-ai-provider"),
            "{korean}"
        );
        // The summary form: above its submit button, which it describes.
        let summary_notice = "Generating a summary sends the topic's title and purpose, the claims, conditions and objections you can see, the selected questions and answers, and the contents of the selected materials to OpenAI, the external model provider, under this topic's data-processing approval.";
        let summary = render_summary(false);
        assert!(
            summary.contains(&format!(
                "<p id=\"sharing-summary-note\" class=\"form-note\">{summary_notice}</p>"
            )),
            "{summary}"
        );
        assert!(
            tag(&summary, "sharing-summary-submit")
                .contains("aria-describedby=\"sharing-summary-note\""),
            "{summary}"
        );
        let summary_korean = render_summary(true);
        assert!(
            summary_korean.contains("요약을 만들면 사안의 제목과 목적, 여기서 볼 수 있는 주장·조건·이의, 고른 질문과 답, 고른 자료의 본문이 이 사안의 데이터 처리 승인에 따라 외부 모델 제공자 OpenAI로 전송됩니다."),
            "{summary_korean}"
        );
        assert!(!summary_korean.contains(summary_notice), "{summary_korean}");
    }

    #[component]
    fn SummaryView(korean: bool) -> Element {
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        rsx! {
            SummaryFormView {
                base: "sharing-summary".to_owned(),
                session: session_read(),
                materials: Vec::new(),
                draft: SummaryDraft::default(),
                issues: Issues::none(),
                status: None,
                busy: false,
                blocked_reason: None,
            }
        }
    }

    fn render_summary(korean: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(SummaryView, SummaryViewProps { korean });
        vdom.rebuild_in_place();
        unescaped(&dioxus_ssr::render(&vdom))
    }

    /// S4: the facilitation mode waits behind a closed `Advanced`
    /// disclosure; no mode is `General (no particular mode)` with one line
    /// of help, a chosen mode stays named on the closed summary, and the
    /// request is as before (no mode, no value).
    #[test]
    fn the_mode_waits_behind_advanced_and_defaults_to_general() {
        let html = render_ask(None);
        let details = tag(&html, "ask-ai-options");
        assert!(details.starts_with("<details"), "{html}");
        assert!(!details.contains(" open"), "closed: {details}");
        let summary = &html[html.find("<summary").unwrap()..html.find("</summary>").unwrap()];
        assert!(
            summary.contains(">Advanced: facilitation mode</span>"),
            "{html}"
        );
        assert!(!summary.contains("detail-disclosure__note"), "{summary}");
        // The mode's choice is inside the disclosure's body.
        let body = &html[html.find("<div class=\"detail-disclosure__body\"").unwrap()
            ..html.find("</details>").unwrap()];
        assert!(body.contains("id=\"ask-ai-purpose\""), "{html}");
        assert!(
            body.contains("<option value=\"\" selected=true>General (no particular mode)</option>")
                || body
                    .contains("<option value=\"\" selected>General (no particular mode)</option>"),
            "{html}"
        );
        assert!(!html.contains("Choose explicitly"), "{html}");
        assert!(
            body.contains("<p id=\"ask-ai-purpose-hint\" class=\"input-control__hint\">Optional. General gives an ordinary answer; a mode asks the AI to clarify, find conflicts, gather minority views, generate insights or question you Socratically.</p>"),
            "{html}"
        );
        assert!(
            tag(&html, "ask-ai-purpose").contains("aria-describedby=\"ask-ai-purpose-hint\""),
            "{html}"
        );
        // A chosen mode is named on the closed summary.
        let chosen = render_ask_with(None, "clarification", false);
        let summary = &chosen[chosen.find("<summary").unwrap()..chosen.find("</summary>").unwrap()];
        assert!(
            summary.contains(
                "<span class=\"detail-disclosure__note\">Facilitation mode: Clarification</span>"
            ),
            "{chosen}"
        );
        assert!(
            !tag(&chosen, "ask-ai-options").contains(" open"),
            "{chosen}"
        );
        // The request: no mode is no value, a chosen one is sent.
        let draft = AskDraft {
            question: "What matters?".into(),
            session_id: id(7).to_string(),
            ..AskDraft::default()
        };
        assert_eq!(AskSpec::request(id(7), &draft).facilitation_mode, None);
        let with_mode = AskDraft {
            mode: "clarification".into(),
            ..draft
        };
        assert_eq!(
            AskSpec::request(id(7), &with_mode)
                .facilitation_mode
                .as_deref(),
            Some("clarification")
        );
    }

    // ── The question under way (14.1) ──

    /// D3: the progress line stands beside `Ask privately`, in its action
    /// row, after it; the question, the provider sentence and the ask keep
    /// their order (12.24). While the budget stops asking there is no line
    /// and the row is the plain one.
    #[test]
    fn the_progress_line_sits_beside_ask_privately() {
        let html = render_progress(stage(ProgressStageWire::ModelWait, 3), 0, false, false);
        let submit = html.find("id=\"ask-ai-submit\"").expect("the ask");
        let row = html[..submit]
            .rfind("<div class=\"action-row action-row--beside\">")
            .expect("the ask's row");
        let line = html
            .find("<p id=\"ask-ai-progress-line\" class=\"form-progress\">")
            .expect("the progress line");
        let row_end = line + html[line..].find("</div>").expect("the row ends");
        assert!(row < submit && submit < line && line < row_end, "{html}");
        // The row holds the ask and the line only.
        let inside = &html[row..row_end];
        assert_eq!(inside.matches("<div").count(), 1, "{inside}");
        assert_eq!(inside.matches("<button").count(), 1, "{inside}");
        let question = html.find("id=\"private-ai-question\"").expect("question");
        let provider = html.find("id=\"ask-ai-provider\"").expect("provider");
        assert!(question < provider && provider < submit, "{html}");
        let options = html.find("id=\"ask-ai-options\"").expect("options");
        assert!(row_end < options, "{html}");
        // Positive control: the budget stops asking, nothing is beside it.
        let blocked = render_progress(None, 0, false, true);
        assert!(!blocked.contains("ask-ai-progress"), "{blocked}");
        assert!(!blocked.contains("action-row--beside"), "{blocked}");
        assert!(blocked.contains("<div class=\"action-row\">"), "{blocked}");
    }

    /// D4, a11y: only the stage is in the status element, which is there
    /// (empty) before any stage; the elapsed seconds (the stage's own plus
    /// those waited since) are its sibling outside it. Nothing in the line
    /// takes the focus.
    #[test]
    fn only_the_stage_is_announced() {
        let html = render_progress(stage(ProgressStageWire::ModelWait, 7), 2, false, false);
        assert!(
            html.contains(
                "<p id=\"ask-ai-progress-line\" class=\"form-progress\"><span id=\"ask-ai-progress\" role=\"status\">Waiting for the AI model</span><span class=\"form-progress__elapsed\">9 seconds</span></p>"
            ),
            "{html}"
        );
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
        let line = &html[html.find("id=\"ask-ai-progress-line\"").unwrap()..];
        let line = &line[..line.find("</p>").unwrap()];
        for focus in ["tabindex", "autofocus", "aria-hidden"] {
            assert!(!line.contains(focus), "{focus}: {line}");
        }
        // Nothing under way: the empty status element, no seconds.
        let idle = render_progress(None, 0, false, false);
        assert!(
            idle.contains(
                "<p id=\"ask-ai-progress-line\" class=\"form-progress\"><span id=\"ask-ai-progress\" role=\"status\"></span></p>"
            ),
            "{idle}"
        );
        assert!(!idle.contains("form-progress__elapsed"), "{idle}");
    }

    /// Each stage says its catalog sentence, in English and Korean; a stage
    /// this build does not know says the general `Working…`. The progress
    /// never says that anything is done.
    #[test]
    fn each_stage_says_its_catalog_sentence_in_both_locales() {
        let table = [
            (
                ProgressStageWire::ContextAssembly,
                Msg::ProgressContext,
                "Gathering the topic context",
                "사안 맥락을 모으는 중",
            ),
            (
                ProgressStageWire::ModelWait,
                Msg::ProgressModel,
                "Waiting for the AI model",
                "AI 모델의 답을 기다리는 중",
            ),
            (
                ProgressStageWire::Recording,
                Msg::ProgressAskSaving,
                "Checking and saving the answer",
                "답을 확인하고 저장하는 중",
            ),
            (
                ProgressStageWire::Unknown,
                Msg::AskWorking,
                "Working…",
                "처리 중…",
            ),
        ];
        for (code, msg, english, korean) in table {
            assert_eq!(
                crate::job_progress::stage_text(JobKindWire::PrivateQuestion, code),
                msg,
                "{code:?}"
            );
            let html = render_progress(stage(code, 4), 1, false, false);
            assert!(
                html.contains(&format!(
                    "role=\"status\">{english}</span><span class=\"form-progress__elapsed\">5 seconds</span>"
                )),
                "{code:?}: {html}"
            );
            let html = render_progress(stage(code, 4), 1, true, false);
            assert!(
                html.contains(&format!(
                    "role=\"status\">{korean}</span><span class=\"form-progress__elapsed\">5초</span>"
                )),
                "{code:?}: {html}"
            );
            assert!(!html.contains(english), "{code:?}: {html}");
        }
    }

    /// The question's line before it was the shared `ProgressLine` (14.1),
    /// drawn by hand.
    #[component]
    fn Legacy(progress: Option<ProgressShown>, waited: u32, korean: bool) -> Element {
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        let t = use_text();
        let base = "ask-ai";
        let stage = progress
            .map(|shown| match shown.stage {
                ProgressStageWire::ContextAssembly => Msg::ProgressContext,
                ProgressStageWire::ModelWait => Msg::ProgressModel,
                ProgressStageWire::Recording => Msg::ProgressAskSaving,
                ProgressStageWire::Unknown => Msg::AskWorking,
            })
            .map(|msg| t.get(msg).into_owned())
            .unwrap_or_default();
        let elapsed = progress.map(|shown| {
            t.get(Msg::ProgressElapsed {
                seconds: shown.elapsed_s.saturating_add(waited),
            })
            .into_owned()
        });
        rsx! {
            p { id: "{base}-progress-line", class: "form-progress",
                span { id: "{base}-progress", role: "status", "{stage}" }
                if let Some(elapsed) = elapsed {
                    span { class: "form-progress__elapsed", "{elapsed}" }
                }
            }
        }
    }

    /// The question's progress line is byte for byte what 14.1 drew, now
    /// that the shared line draws it, in every stage, idle and in Korean.
    #[test]
    fn the_question_line_renders_as_before() {
        let shown = [
            None,
            stage(ProgressStageWire::ContextAssembly, 0),
            stage(ProgressStageWire::ModelWait, 3),
            stage(ProgressStageWire::Recording, 61),
            stage(ProgressStageWire::Unknown, 2),
        ];
        for progress in shown {
            for korean in [false, true] {
                let mut legacy = VirtualDom::new_with_props(
                    Legacy,
                    LegacyProps {
                        progress,
                        waited: 4,
                        korean,
                    },
                );
                legacy.rebuild_in_place();
                let before = unescaped(&dioxus_ssr::render(&legacy));
                let html = render_progress(progress, 4, korean, false);
                assert!(html.contains(&before), "{progress:?}\n{before}\n{html}");
                assert_eq!(html.matches("ask-ai-progress-line").count(), 1, "{html}");
            }
        }
    }

    /// The labels of the steady control `id` in `html`: the idle and the busy
    /// label it keeps its box for, and the one label it shows (its only text).
    fn steady_labels(html: &str, id: &str) -> (String, String, String) {
        let open = tag(html, id);
        let attr = |name: &str| {
            let key = format!("{name}=\"");
            let at = open.find(&key).unwrap_or_else(|| panic!("{name}: {open}")) + key.len();
            open[at..at + open[at..].find('"').expect("closing quote")].to_owned()
        };
        let rest = &html[html.find(open).expect("the control") + open.len()..];
        let shown = rest
            .strip_prefix("><span class=\"action-control__text\">")
            .unwrap_or_else(|| panic!("one shown label: {rest}"));
        let shown = &shown[..shown.find("</span></button>").expect("one label")];
        (
            attr("data-idle-label"),
            attr("data-busy-label"),
            shown.to_owned(),
        )
    }

    /// S5: every control that reports a job's progress says `Working…` while
    /// it runs, and is busy; here the question and the summary. The summary's
    /// button keeps one box for both labels (S5 below): idle and busy, it
    /// carries the same two labels and shows the one of its state.
    #[test]
    fn the_busy_label_is_working() {
        let progress = stage(ProgressStageWire::ModelWait, 1);
        for (korean, working) in [(false, "Working…"), (true, "처리 중…")] {
            let ask = render_progress(progress, 0, korean, false);
            let submit = tag(&ask, "ask-ai-submit");
            assert!(submit.contains("aria-busy=\"true\""), "{ask}");
            assert!(
                ask.contains(&format!("{submit}>{working}</button>")),
                "{ask}"
            );
            let generate = crate::i18n::Text::new(if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            })
            .get(Msg::GenerateSummary)
            .into_owned();
            let summary = render_summary_progress(
                summary_stage(ProgressStageWire::ModelWait, 1),
                0,
                korean,
                false,
            );
            let submit = tag(&summary, "sharing-summary-submit");
            assert!(submit.contains("aria-busy=\"true\""), "{summary}");
            assert_eq!(
                steady_labels(&summary, "sharing-summary-submit"),
                (generate.clone(), working.to_owned(), working.to_owned())
            );
            // Idle: the same two labels, its own one shown.
            let idle = render_summary_progress(None, 0, korean, false);
            assert_eq!(
                steady_labels(&idle, "sharing-summary-submit"),
                (generate.clone(), working.to_owned(), generate)
            );
            assert!(!tag(&idle, "sharing-summary-submit").contains("aria-busy"));
        }
        // The question's button is as 14.1 drew it: its label is its text.
        let ask = render_progress(None, 0, false, false);
        assert!(!tag(&ask, "ask-ai-submit").contains("data-idle-label"));
        assert!(ask.contains(">Ask privately</button>"), "{ask}");
    }

    #[component]
    fn SummaryProgressView(
        #[props(default)] korean: bool,
        #[props(default)] progress: Option<ProgressShown>,
        #[props(default)] waited: u32,
        #[props(default)] blocked: bool,
    ) -> Element {
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        rsx! {
            SummaryFormView {
                base: "sharing-summary".to_owned(),
                session: session_read(),
                materials: vec![],
                draft: SummaryDraft::default(),
                issues: Issues::none(),
                status: None,
                busy: progress.is_some(),
                blocked_reason: blocked.then_some(Msg::BudgetExhausted),
                progress,
                waited,
            }
        }
    }

    /// The summary form while its summary is under way.
    fn render_summary_progress(
        progress: Option<ProgressShown>,
        waited: u32,
        korean: bool,
        blocked: bool,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            SummaryProgressView,
            SummaryProgressViewProps {
                korean,
                progress,
                waited,
                blocked,
            },
        );
        vdom.rebuild_in_place();
        unescaped(&dioxus_ssr::render(&vdom))
    }

    fn summary_stage(stage: ProgressStageWire, elapsed_s: u32) -> Option<ProgressShown> {
        Some(ProgressShown {
            job: JobKindWire::ShareSummary,
            stage,
            elapsed_s,
        })
    }

    /// S5 (below): the summary's progress line stands on its own row right
    /// below the row of `Generate summary`, in the form, as wide as the form:
    /// the button's row holds the button only and is the plain one, the
    /// provider sentence still right above it; the stage alone is announced,
    /// the seconds outside it. Idle the line is the empty status element in
    /// the same place (no height); while the session stops generating there
    /// is no line.
    #[test]
    fn summary_progress_line_sits_below_generate_summary() {
        let html = render_summary_progress(
            summary_stage(ProgressStageWire::Recording, 3),
            2,
            false,
            false,
        );
        assert!(!html.contains("action-row--beside"), "{html}");
        let submit = html
            .find("id=\"sharing-summary-submit\"")
            .expect("the submit");
        let row = html[..submit]
            .rfind("<div class=\"action-row\">")
            .expect("the submit's row");
        let row_end = submit + html[submit..].find("</div>").expect("the row ends") + 6;
        let inside = &html[row..row_end];
        assert_eq!(inside.matches("<div").count(), 1, "{inside}");
        assert_eq!(inside.matches("<button").count(), 1, "{inside}");
        assert!(!inside.contains("form-progress"), "{inside}");
        assert!(
            html[row_end..].starts_with(
                "<p id=\"sharing-summary-progress-line\" class=\"form-progress\"><span id=\"sharing-summary-progress\" role=\"status\">Checking and saving the summary</span><span class=\"form-progress__elapsed\">5 seconds</span></p>"
            ),
            "{html}"
        );
        let form = html
            .find("id=\"sharing-summary-form-element\"")
            .expect("the form");
        let form_end = html.find("</form>").expect("the form ends");
        assert!(form < row && row_end < form_end, "{html}");
        let note = html.find("id=\"sharing-summary-note\"").expect("the note");
        assert!(note < row, "{html}");
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
        // Idle: the empty status element in the same place, no seconds.
        let idle = render_summary_progress(None, 0, false, false);
        let submit = idle.find("id=\"sharing-summary-submit\"").expect("submit");
        let row_end = submit + idle[submit..].find("</div>").expect("row ends") + 6;
        assert!(
            idle[row_end..].starts_with(
                "<p id=\"sharing-summary-progress-line\" class=\"form-progress\"><span id=\"sharing-summary-progress\" role=\"status\"></span></p>"
            ),
            "{idle}"
        );
        // Positive control: the session stops generating, nothing is below it.
        let blocked = render_summary_progress(None, 0, false, true);
        assert!(!blocked.contains("sharing-summary-progress"), "{blocked}");
        assert!(!blocked.contains("action-row--beside"), "{blocked}");
        assert!(blocked.contains("<div class=\"action-row\">"), "{blocked}");
    }

    /// The magic, then `frames`, as a progress response body.
    fn progress_body(frames: &[ideapot_wire::ProgressFrameWire]) -> Vec<u8> {
        let mut body = ideapot_wire::PROGRESS_MAGIC.to_vec();
        for frame in frames {
            body.extend(ideapot_wire::encode_frame(frame).expect("a frame"));
        }
        body
    }

    /// `body` as a response stream in chunks of three bytes (a frame is read
    /// across chunks), ending after it.
    fn byte_stream(body: &[u8]) -> ByteStream {
        let (sender, receiver) = futures_channel::mpsc::unbounded();
        for chunk in body.chunks(3) {
            sender
                .unbounded_send(dioxus::fullstack::body::Bytes::copy_from_slice(chunk))
                .expect("an open channel");
        }
        ByteStream::new(receiver)
    }

    /// G10: a stream that ends without its outcome (whatever stages it
    /// reported) is an unknown outcome: the question stays, the progress is
    /// gone, and the same command confirms it. With its outcome the turn is
    /// the receipt; a body without the magic and every refusal code are
    /// classified as the sentences before the stream were.
    #[tokio::test]
    async fn a_stream_without_completed_is_an_unknown_outcome() {
        use ideapot_wire::{JobFailureWire, JobOutcomeWire, ProgressFrameWire};
        let progress = |stage, elapsed_s| ProgressFrameWire::Progress {
            schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
            job: JobKindWire::PrivateQuestion,
            stage,
            elapsed_s,
        };
        let completed = |outcome| ProgressFrameWire::Completed {
            schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
            outcome,
        };
        let mut model = typed("What matters?", "");
        let first = sent(model.submit(id(7)));
        let generation = model.generation;
        let mut seen = Vec::new();
        let result = asked_turn(
            byte_stream(&progress_body(&[
                progress(ProgressStageWire::ContextAssembly, 0),
                progress(ProgressStageWire::ModelWait, 1),
            ])),
            "What matters?",
            |shown| seen.push(shown),
        )
        .await;
        assert_eq!(
            seen,
            [
                stage(ProgressStageWire::ContextAssembly, 0).unwrap(),
                stage(ProgressStageWire::ModelWait, 1).unwrap(),
            ]
        );
        for shown in &seen {
            model.progressed(generation, *shown);
        }
        assert_eq!(model.progress, seen.last().copied());
        let settled = model
            .settle(generation, result)
            .expect("the current request");
        assert_eq!(settled.0, Err(FormStatus::Unknown));
        assert!(model.retry.unknown);
        assert_eq!(model.progress, None);
        assert_eq!(model.draft.question, "What matters?");
        assert_eq!(sent(model.submit(id(7))).command_id, first.command_id);

        // Positive control: with its outcome, the turn of the question.
        let mut session = session_read();
        session.turns[0].question = "What matters?".into();
        let expected = recorded_turn(&session, "What matters?");
        assert!(!expected.is_nil());
        let answered = asked_turn(
            byte_stream(&progress_body(&[
                progress(ProgressStageWire::Recording, 2),
                completed(JobOutcomeWire::Answered { session }),
            ])),
            "What matters?",
            |_| {},
        )
        .await;
        assert_eq!(answered.expect("answered"), expected);

        // A body without the magic is the error payload a layer in front
        // wrote, classified as before.
        let before = ServerFnError::ServerError {
            message: "unauthenticated".into(),
            code: 401,
            details: None,
        };
        let error = asked_turn(
            byte_stream(br#"{"message":"unauthenticated","code":401}"#),
            "What matters?",
            |_| {},
        )
        .await
        .expect_err("refused in front of the server function");
        assert_eq!(
            crate::form::classify(&error),
            crate::form::classify(&before)
        );

        // Every refusal code says the sentence its refusal said before.
        for (code, said) in [
            (JobFailureWire::NotFound, Msg::AskNotAnswered),
            (JobFailureWire::Unauthenticated, Msg::AskNotAnswered),
            (JobFailureWire::Denied, Msg::AskFailDenied),
            (JobFailureWire::BudgetExhausted, Msg::BudgetExhausted),
            (JobFailureWire::Conflict, Msg::AskFailConflict),
            (JobFailureWire::AiUnavailable, Msg::AskFailUnavailable),
            (JobFailureWire::SourceNotSent, Msg::ConnectorSourceNotSent),
            (JobFailureWire::InvalidRequest, Msg::AskNotAnswered),
            (JobFailureWire::Unavailable, Msg::AskNotAnswered),
            (JobFailureWire::Unknown, Msg::AskNotAnswered),
        ] {
            let mut model = typed("What matters?", "");
            sent(model.submit(id(7)));
            let generation = model.generation;
            let result = asked_turn(
                byte_stream(&progress_body(&[
                    progress(ProgressStageWire::ModelWait, 1),
                    completed(JobOutcomeWire::Refused(code)),
                ])),
                "What matters?",
                |shown| model.progressed(generation, shown),
            )
            .await;
            let settled = model
                .settle(generation, result)
                .expect("the current request");
            assert!(settled.0.is_err(), "{code:?}");
            match &model.status {
                Some(FormStatus::Rejected(refusal)) => {
                    assert_eq!(ask_failure(*refusal), said, "{code:?}")
                }
                other => panic!("{code:?}: {other:?}"),
            }
            assert_eq!(model.progress, None, "{code:?}");
            assert_eq!(model.draft.question, "What matters?", "{code:?}");
        }

        // The summary reads its stream alike: a stream that ends without its
        // outcome is an unknown one; the chosen question stays, the progress
        // is gone and the same command confirms it.
        let summary_frame = |stage, elapsed_s| ProgressFrameWire::Progress {
            schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
            job: JobKindWire::ShareSummary,
            stage,
            elapsed_s,
        };
        let turn = id(4);
        let mut summary = FormModel::<SummarySpec>::default();
        summary.pin(&summary_ctx(&[turn]));
        summary.edit(SummaryEdit::Turn(turn.to_string(), true));
        let Submission::Send(first) = summary.submit(id(7)) else {
            panic!("the summary is sent");
        };
        let generation = summary.generation;
        let result = summary_made(
            byte_stream(&progress_body(&[
                summary_frame(ProgressStageWire::ContextAssembly, 0),
                summary_frame(ProgressStageWire::ModelWait, 1),
            ])),
            |shown| summary.progressed(generation, shown),
        )
        .await;
        assert_eq!(
            summary.progress,
            summary_stage(ProgressStageWire::ModelWait, 1)
        );
        let settled = summary
            .settle(generation, result)
            .expect("the current request");
        assert_eq!(settled.0, Err(FormStatus::Unknown));
        assert!(summary.retry.unknown);
        assert_eq!(summary.progress, None);
        assert_eq!(summary.draft.turns, vec![turn.to_string()]);
        let Submission::Send(again) = summary.submit(id(7)) else {
            panic!("the same summary is sent again");
        };
        assert_eq!(again.command_id, first.command_id);
        // Positive control: with its outcome, the summary it recorded.
        let session = session_read();
        let expected = recorded_summary(&session);
        assert!(!expected.is_nil());
        let made = summary_made(
            byte_stream(&progress_body(&[
                summary_frame(ProgressStageWire::Recording, 2),
                completed(JobOutcomeWire::Answered { session }),
            ])),
            |_| {},
        )
        .await;
        assert_eq!(made.expect("answered"), expected);
    }

    // ── An insight and a summary ──

    fn summary_ctx(usable: &[Uuid]) -> SummaryCtx {
        SummaryCtx {
            session_id: id(7).to_string(),
            usable: usable.iter().map(Uuid::to_string).collect(),
            materials: None,
        }
    }

    #[test]
    fn an_empty_insight_is_refused_on_its_field() {
        let mut model = FormModel::<InsightSpec>::default();
        model.pin(&SessionCtx {
            session_id: id(7).to_string(),
        });
        model.edit(InsightEdit("  \n".into()));
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(InsightField::Insight)
        );
        assert_eq!(
            model.issues.message_of(InsightField::Insight),
            Some(&Msg::InsightRequired)
        );
        // Positive control.
        model.edit(InsightEdit("A thought".into()));
        match model.submit(id(7)) {
            Submission::Send(request) => {
                assert_eq!(request.body, "A thought");
                assert_eq!(request.session_id, id(7).to_string());
            }
            other => panic!("not sent: {other:?}"),
        }
    }

    #[test]
    fn a_summary_needs_one_current_qa() {
        let (current, history) = (id(4), id(5));
        let mut model = FormModel::<SummarySpec>::default();
        // Only a turn that is history is chosen: the same error as no turn.
        model.pin(&summary_ctx(&[current]));
        model.edit(SummaryEdit::Turn(history.to_string(), true));
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(SummaryField::Turns)
        );
        assert_eq!(
            model.issues.message_of(SummaryField::Turns),
            Some(&Msg::SummaryTurnsRequired)
        );
        // Choosing a current turn makes the request, with that turn only.
        model.edit(SummaryEdit::Turn(current.to_string(), true));
        match model.submit(id(7)) {
            Submission::Send(request) => {
                assert_eq!(request.turn_ids, vec![current.to_string()]);
            }
            other => panic!("not sent: {other:?}"),
        }
    }

    #[test]
    fn a_turn_that_became_history_leaves_the_chosen_turns() {
        let turn = id(4);
        let mut model = FormModel::<SummarySpec>::default();
        model.pin(&summary_ctx(&[turn]));
        model.edit(SummaryEdit::Turn(turn.to_string(), true));
        assert_eq!(model.draft.turns, vec![turn.to_string()]);
        // The read now says it is history: the next touch drops it.
        model.pin(&summary_ctx(&[]));
        assert!(model.draft.turns.is_empty());
        assert_eq!(
            model.submit(id(7)),
            Submission::Invalid(SummaryField::Turns)
        );
    }

    #[test]
    fn summary_material_selection_prunes_excluded_and_missing_sources_but_keeps_revisions() {
        let mut material = fixtures::material(1, "Public evidence", 1);
        let selected = vec![material.material_id, Uuid::from_u128(2)];
        assert_eq!(
            current_summary_materials(&selected, &[material.clone()]),
            vec![material.material_id]
        );
        material.version = 2;
        assert_eq!(
            current_summary_materials(&selected, &[material.clone()]),
            vec![material.material_id],
            "a still-citable revised material remains explicitly selected"
        );
        material.excluded = true;
        assert!(current_summary_materials(&selected, &[material]).is_empty(),
            "a withdrawn, unavailable, or otherwise excluded source cannot survive as a hidden selection");
        assert!(
            current_summary_materials(&selected, &[]).is_empty(),
            "lost access also removes material ids from the next summary request"
        );
    }

    #[test]
    fn a_summary_pins_its_materials_to_the_read_at_every_touch() {
        let kept = fixtures::material(1, "Kept", 1);
        let mut gone = fixtures::material(2, "Gone", 1);
        let mut model = FormModel::<SummarySpec>::default();
        let ctx = |materials: Vec<ideapot_wire::workbench::MaterialWire>| SummaryCtx {
            session_id: id(7).to_string(),
            usable: vec![id(4).to_string()],
            materials: Some(Rc::new(fixtures::topic_data_with_materials(materials))),
        };
        model.pin(&ctx(vec![kept.clone(), gone.clone()]));
        model.edit(SummaryEdit::Material(kept.material_id, true));
        model.edit(SummaryEdit::Material(gone.material_id, true));
        assert_eq!(model.draft.materials.len(), 2);
        gone.excluded = true;
        model.pin(&ctx(vec![kept.clone(), gone]));
        assert_eq!(model.draft.materials, vec![kept.material_id]);
    }

    #[test]
    fn a_summary_form_opens_without_any_qa() {
        // The materials are for the form to show even before a question.
        let mut session = session_read();
        session.turns.clear();
        assert!(usable_turns(&session).is_empty());
        let mut with_stale = session_read();
        with_stale.turns[0].answer.stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        assert!(usable_turns(&with_stale).is_empty());
        assert_eq!(usable_turns(&session_read()), vec![id(4).to_string()]);
    }

    #[test]
    fn the_reuse_key_follows_every_input_of_the_lookup() {
        let base = reuse_key("t", Some("s"), "q", "m");
        assert_eq!(base, reuse_key("t", Some("s"), "q", "m"));
        for other in [
            reuse_key("t2", Some("s"), "q", "m"),
            reuse_key("t", Some("s2"), "q", "m"),
            reuse_key("t", None, "q", "m"),
            reuse_key("t", Some("s"), "q2", "m"),
            reuse_key("t", Some("s"), "q", "m2"),
        ] {
            assert_ne!(base, other);
        }
    }
}
