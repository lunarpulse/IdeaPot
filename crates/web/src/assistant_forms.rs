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

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::MaterialWire;
use ideapot_wire::{AiSessionWire, AskTopicAiRequestWire};

use crate::command::Command;
use crate::controls::{
    CheckOption, ChoiceGroup, FeedbackMessage, InputControl, SelectControl, Tone,
};
use crate::form::{
    use_form, use_form_store, use_landing, FormDisclosure, FormRequest, FormShell, FormSpec,
    FormStatus, FormStore, Issue, Issues, Landing, LandingReads,
};
use crate::i18n::{use_text, Msg};
use crate::private_facilitator::{budget_stop, private_question_input_disabled};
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
        let question = self.question.clone();
        let session = crate::routes::ask_topic_ai(self).await?;
        Ok(recorded_turn(&session, &question))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::Turn { id: *recorded })
    }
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
    fn server_field(_message: &str) -> Option<AskField> {
        None
    }

    /// The session and the objection the question is about at this touch.
    fn refresh_pin(draft: &mut AskDraft, ctx: &AskCtx) {
        draft.session_id = ctx.session_id.clone();
        draft.objection = ctx.objection;
    }
}

/// The question form as drawn: the facilitation mode and the question, both
/// beside the mark that says they are private. A refused question says the
/// ask sentence; an unknown one and the rest say the shared ones.
#[component]
pub(crate) fn AskFormView(
    base: String,
    draft: AskDraft,
    issues: Issues<AskField>,
    status: Option<FormStatus>,
    busy: bool,
    disabled: bool,
    blocked_reason: Option<Msg>,
    #[props(default)] onedit: EventHandler<AskEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
    children: Element,
) -> Element {
    let t = use_text();
    let refused = matches!(status, Some(FormStatus::Rejected(_)));
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::AskFormName).into_owned(),
            submit: t.get(Msg::AskSubmit).into_owned(),
            working: t.get(Msg::AskWorking).into_owned(),
            busy,
            status: if refused { None } else { status },
            blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
            onsubmit,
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
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                disabled,
                onchange: move |event: FormEvent| onedit.call(AskEdit::Mode(event.value())),
            }
            div { class: "stack-tight",
                span { class: "private-mark", "{t.get(Msg::PrivateMark)}" }
                InputControl {
                    id: AskSpec::field_id(AskField::Question, &base),
                    label: t.get(Msg::QuestionField).into_owned(),
                    multiline: true,
                    value: Some(draft.question.clone()),
                    hint: t.get(Msg::QuestionHint).into_owned(),
                    error: issues
                        .message_of(AskField::Question)
                        .map(|message| t.get(message.clone()).into_owned()),
                    disabled,
                    oninput: move |event: FormEvent| onedit.call(AskEdit::Question(event.value())),
                }
            }
            {children}
            if refused {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(Msg::AskNotAnswered).into_owned(),
                }
            }
        }
    }
}

/// The question form on the frame's state. It is always there (a question
/// can be drafted before the session is opened) and never closes; a confirmed
/// question lands on its turn.
#[component]
pub(crate) fn AskForm(topic_id: String) -> Element {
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
    let blocked_reason = match &session {
        None => Some(Msg::AskBlockedNoSession),
        Some(current) => budget_stop(current),
    };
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
    rsx! {
        AskFormView {
            base,
            draft,
            issues,
            status,
            busy,
            disabled,
            blocked_reason,
            onedit: move |edit| editing.edit(&edit_ctx, edit),
            onsubmit: move |_| {
                if sendable {
                    submitting.submit(&submit_ctx);
                }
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

    fn server_field(_message: &str) -> Option<InsightField> {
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
        let session = crate::sharing::generate_sharing_summary(
            self.session_id,
            self.command_id.to_string(),
            self.turn_ids,
            self.material_ids,
        )
        .await?;
        Ok(recorded_summary(&session))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::Summary { id: *recorded })
    }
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

    fn server_field(_message: &str) -> Option<SummaryField> {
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
/// chosen) and the materials that can be attached.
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
    #[props(default)] onedit: EventHandler<SummaryEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let candidates: Vec<&MaterialWire> = materials
        .iter()
        .filter(|material| crate::workbench::ai_selectable(material))
        .collect();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::GenerateSummary).into_owned(),
            submit: t.get(Msg::GenerateSummary).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            blocked_reason: blocked_reason.map(|reason| t.get(reason).into_owned()),
            onsubmit,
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
        ServerFnError::ServerError {
            message: "request denied".into(),
            code: 500,
            details: None,
        }
    }

    fn lost() -> ServerFnError {
        ServerFnError::ServerError {
            message: "unavailable".into(),
            code: 500,
            details: None,
        }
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
    fn AskView(status: Option<FormStatus>) -> Element {
        rsx! {
            AskFormView {
                base: "ask-ai".to_owned(),
                draft: AskDraft::default(),
                issues: Issues::none(),
                status,
                busy: false,
                disabled: false,
                blocked_reason: None,
                p { "children" }
            }
        }
    }

    fn render_ask(status: Option<FormStatus>) -> String {
        let mut vdom = VirtualDom::new_with_props(AskView, AskViewProps { status });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn a_refused_question_says_the_ask_sentence() {
        let refused = render_ask(Some(FormStatus::Rejected("request denied".into())));
        assert!(
            refused.contains(
                "The response could not be generated. Your question is still available to retry."
            ),
            "{refused}"
        );
        assert!(!refused.contains("request denied"), "{refused}");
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
