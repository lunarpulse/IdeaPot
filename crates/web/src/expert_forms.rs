//! The expert request forms on the shared form behaviour: the owner's request
//! (a recipient, the question and the reason, then a preview that is sent
//! explicitly), the recipient's answer (an answer, then a preview that is sent
//! explicitly) and "cannot answer" (an optional note). Every problem of a
//! visible field is shown at once in field order at the preview step, the
//! first one takes the focus, and nothing is sent until the preview's send.
//! The drafts, the retained requests and the open forms are the topic frame's
//! ([`crate::expert_records::ExpertState`]): they outlive a move between the
//! screens and the panel's closing, and the frame sends the requests.
//!
//! A person asked is named by where they stand in the list, never by their
//! identifier: the draft holds the member in memory, the page only a position.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, ExpertAnswerWire, ExpertCandidateWire, ExpertDeclineWire,
    ExpertRequestCreateWire,
};

use crate::command::Command;
use crate::controls::{
    ActionControl, ActionKind, ChoiceGroup, FeedbackMessage, InputControl, RadioOption, Tone,
};
use crate::expert_records::ExpertState;
use crate::form::{
    use_form, use_form_store_with, FormModel, FormRequest, FormShell, FormSpec, FormStatus,
    FormStatusLine, FormStore, Issue, Issues, Landing, OnDemand,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;

/// The id base of the request form (the section that holds it is
/// `expert-request-composer`).
const BASE: &str = "expert-request";

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn id_of(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| Uuid::nil())
}

/// The composer's starting point: which turn asked, and the AI's follow-up
/// suggestion (if any) that prefills the text. Never a recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpertDraft {
    pub(crate) index: usize,
    pub(crate) turn_id: String,
    pub(crate) question: String,
    pub(crate) reason: String,
    pub(crate) prefilled: bool,
}

/// Whether the composer cannot be cancelled: a request of it is in flight or
/// its outcome is unknown, so the server may have recorded it and it is
/// confirmed first (sent unchanged), never dropped.
pub(crate) fn cancel_blocked(model: &FormModel<ExpertRequestSpec>) -> bool {
    model.unsettled()
}

/// The recipient of the composer's unconfirmed request: the one the retained
/// request names, whatever the draft says now (a changed recipient is refused
/// as changed input, and choosing the original again must stay possible).
pub(crate) fn retained_recipient(model: &FormModel<ExpertRequestSpec>) -> Option<String> {
    if !cancel_blocked(model) {
        return None;
    }
    model
        .retry
        .request
        .as_ref()
        .map(|request| request.recipient_id.clone())
}

/// The candidates a composer offers: the ones read and, while a request of it
/// is unconfirmed, its `retained` recipient even when the member can no longer
/// receive requests. Sent unchanged, the request
/// is confirmed for the recipient it names, with the handle and the reason it
/// was previewed with; no one else can be chosen meanwhile.
pub(crate) fn with_unconfirmed_recipient(
    mut candidates: Candidates,
    retained: Option<&str>,
    known: &[ExpertCandidateWire],
) -> Candidates {
    if let Some(member) = retained {
        if !candidates
            .list
            .iter()
            .any(|candidate| candidate.member_id == member)
        {
            if let Some(held) = known.iter().find(|held| held.member_id == member) {
                candidates.list.push(held.clone());
            }
        }
    }
    candidates
}

/// What the request says of the question limit before it is sent: sending
/// uses a question, and a spent or paused session saves it unresolved.
pub(crate) fn limit_line(session: &AiSessionWire) -> Msg {
    if session.remaining == 0 {
        Msg::ExpertLimitSpent
    } else if session.exhausted && !session.resumed {
        Msg::ExpertLimitPaused
    } else {
        Msg::ExpertLimitUses {
            remaining: session.remaining,
        }
    }
}

/// What the web says of a refused request: the refusal's code decides which
/// of two.
pub(crate) fn request_refusal(refusal: Rejection) -> Msg {
    if refusal.is(ideapot_wire::MessageCodeWire::RecipientIneligible) {
        Msg::ExpertRecipientGone
    } else {
        Msg::ExpertRequestNotSent
    }
}

/// What the web says of a refused answer or "cannot answer".
pub(crate) fn answer_refusal(refusal: Rejection) -> Msg {
    if refusal.is(ideapot_wire::MessageCodeWire::ExchangeNotOpen) {
        Msg::AnswerNotOpen
    } else {
        Msg::AnswerNotSent
    }
}

// ── The requests ──────────────────────────────────────────────────────────

impl Command for ExpertRequestCreateWire {
    fn command_id(&self) -> Uuid {
        id_of(&self.command_id)
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

impl FormRequest for ExpertRequestCreateWire {
    type Receipt = Uuid;

    /// The record of the request is the request the server made.
    async fn send(self) -> Result<Uuid, ServerFnError> {
        let sent = crate::routes::request_expert_clarification(self).await?;
        Ok(id_of(&sent.request_id))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::SentRequest { id: *recorded })
    }
}

impl Command for ExpertAnswerWire {
    fn command_id(&self) -> Uuid {
        id_of(&self.command_id)
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

impl FormRequest for ExpertAnswerWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        let updated = crate::expert_request::answer_expert_request(self).await?;
        Ok(id_of(&updated.request_id))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::IncomingState { id: *recorded })
    }
}

impl Command for ExpertDeclineWire {
    fn command_id(&self) -> Uuid {
        id_of(&self.command_id)
    }

    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            command_id: command_id.to_string(),
            ..self
        }
    }
}

impl FormRequest for ExpertDeclineWire {
    type Receipt = Uuid;

    async fn send(self) -> Result<Uuid, ServerFnError> {
        let updated = crate::expert_request::decline_expert_request(self).await?;
        Ok(id_of(&updated.request_id))
    }

    fn landing(&self, recorded: &Uuid) -> Option<Landing> {
        (!recorded.is_nil()).then_some(Landing::IncomingState { id: *recorded })
    }
}

// ── The request form ──────────────────────────────────────────────────────

/// The fields of the request form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ExpertField {
    Recipient,
    Question,
    Reason,
}

/// The request the member is writing. The recipient is the member's
/// identifier, held here and never drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExpertRequestDraft {
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    pub(crate) recipient: Option<String>,
    pub(crate) question: String,
    pub(crate) reason: String,
}

/// What a press of "Preview request" is waiting for: the earlier-answer lookup
/// of the current question text. `Waiting` opens the preview when the lookup
/// ends empty; when it ends with answers or a failure they are shown first and
/// the press is `Held` for the person to repeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewIntent {
    Idle,
    Waiting,
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExpertEdit {
    Recipient(String),
    Question(String),
    Reason(String),
}

/// What the request reads from the frame at each touch: the session, the turn
/// it is about and the AI's follow-up suggestion an untouched draft shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpertCtx {
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    pub(crate) question: String,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExpertRequestSpec;

impl FormSpec for ExpertRequestSpec {
    type Draft = ExpertRequestDraft;
    type Field = ExpertField;
    type Edit = ExpertEdit;
    type Ctx = ExpertCtx;
    type Request = ExpertRequestCreateWire;
    /// An untouched draft shows the AI's follow-up suggestion; the first edit
    /// pins it.
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ExpertCtx) -> ExpertRequestDraft {
        ExpertRequestDraft {
            session_id: ctx.session_id.clone(),
            turn_id: ctx.turn_id.clone(),
            recipient: None,
            question: ctx.question.clone(),
            reason: ctx.reason.clone(),
        }
    }

    fn apply(draft: &mut ExpertRequestDraft, edit: ExpertEdit) -> ExpertField {
        match edit {
            ExpertEdit::Recipient(member) => {
                draft.recipient = Some(member);
                ExpertField::Recipient
            }
            ExpertEdit::Question(question) => {
                draft.question = question;
                ExpertField::Question
            }
            ExpertEdit::Reason(reason) => {
                draft.reason = reason;
                ExpertField::Reason
            }
        }
    }

    /// Every rule at once: a recipient, the question and the reason.
    fn validate(draft: &ExpertRequestDraft) -> Issues<ExpertField> {
        let mut issues = Vec::new();
        if draft.recipient.is_none() {
            issues.push(Issue {
                field: ExpertField::Recipient,
                message: Msg::ExpertRecipientRequired,
            });
        }
        if blank(&draft.question) {
            issues.push(Issue {
                field: ExpertField::Question,
                message: Msg::ExpertQuestionRequired,
            });
        }
        if blank(&draft.reason) {
            issues.push(Issue {
                field: ExpertField::Reason,
                message: Msg::ExpertReasonRequired,
            });
        }
        Issues::new(issues)
    }

    fn revalidates(_: ExpertField) -> bool {
        false
    }

    fn request(_topic_id: Uuid, draft: &ExpertRequestDraft) -> ExpertRequestCreateWire {
        ExpertRequestCreateWire {
            session_id: draft.session_id.clone(),
            command_id: String::new(),
            recipient_id: draft.recipient.clone().unwrap_or_default(),
            source_turn_id: draft.turn_id.clone(),
            question: draft.question.clone(),
            reason: draft.reason.clone(),
        }
    }

    fn field_id(field: ExpertField, base: &str) -> String {
        match field {
            ExpertField::Recipient => format!("{base}-recipient"),
            ExpertField::Question => format!("{base}-question"),
            ExpertField::Reason => format!("{base}-reason"),
        }
    }

    /// A member who can no longer receive requests is the recipient's problem.
    fn server_field(refusal: Rejection) -> Option<ExpertField> {
        refusal
            .is(ideapot_wire::MessageCodeWire::RecipientIneligible)
            .then_some(ExpertField::Recipient)
    }

    /// The member who can no longer receive requests is no longer chosen.
    fn after_refusal(draft: &mut ExpertRequestDraft, refusal: Rejection) {
        if refusal.is(ideapot_wire::MessageCodeWire::RecipientIneligible) {
            draft.recipient = None;
        }
    }

    /// A refused request recorded nothing: the next attempt is a new command.
    fn forgets_refused() -> bool {
        true
    }

    fn refresh_pin(draft: &mut ExpertRequestDraft, ctx: &ExpertCtx) {
        draft.session_id = ctx.session_id.clone();
        draft.turn_id = ctx.turn_id.clone();
    }
}

/// The candidates the recipient is chosen among, and how reading them went.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Candidates {
    pub(crate) list: Vec<ExpertCandidateWire>,
    pub(crate) loaded: bool,
    pub(crate) failed: bool,
}

/// The request form as drawn: the recipient among the related members with
/// the reason each was added, the question (with the earlier expert answers
/// the children draw) and the reason; then the preview and the way to cancel.
/// A refused request says its own sentence; an unknown outcome and the rest
/// say the shared ones.
#[component]
pub(crate) fn ExpertRequestFormView(
    base: String,
    draft: ExpertRequestDraft,
    issues: Issues<ExpertField>,
    status: Option<FormStatus>,
    busy: bool,
    candidates: Candidates,
    prefilled: bool,
    cancel_blocked: bool,
    #[props(default)] onedit: EventHandler<ExpertEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
    #[props(default)] oncancel: EventHandler<()>,
    children: Element,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(request_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ExpertRequestFormName).into_owned(),
            submit: t.get(Msg::PreviewRequest).into_owned(),
            working: t.get(Msg::ExpertSending).into_owned(),
            busy,
            status: if refusal.is_some() { None } else { status },
            onsubmit,
            if candidates.failed {
                FeedbackMessage {
                    id: "{base}-candidates-error",
                    tone: Tone::Error,
                    text: t.get(Msg::ExpertCandidatesFailed).into_owned(),
                }
            }
            ChoiceGroup {
                id: ExpertRequestSpec::field_id(ExpertField::Recipient, &base),
                legend: t.get(Msg::RecipientLegend).into_owned(),
                error: issues
                    .message_of(ExpertField::Recipient)
                    .map(|message| t.get(message.clone()).into_owned()),
                if candidates.loaded && candidates.list.is_empty() {
                    p { class: "type-meta", "{t.get(Msg::NoRecipient)}" }
                }
                for (index, candidate) in candidates.list.iter().enumerate() {
                    {
                        let n = index + 1;
                        let member = candidate.member_id.clone();
                        rsx! {
                            div { key: "{n}", class: "stack-tight",
                                RadioOption {
                                    id: "{base}-recipient-{n}",
                                    name: "{base}-recipient",
                                    value: "{n}",
                                    label: candidate.handle.clone(),
                                    checked: draft.recipient.as_deref() == Some(candidate.member_id.as_str()),
                                    describedby: Some(format!("{base}-recipient-{n}-reason")),
                                    onchange: move |_| onedit.call(ExpertEdit::Recipient(member.clone())),
                                }
                                p { id: "{base}-recipient-{n}-reason", class: "type-meta",
                                    {t.get(Msg::RelatedBecause { reason: candidate.reason.clone() }).into_owned()}
                                }
                            }
                        }
                    }
                }
            }
            InputControl {
                id: ExpertRequestSpec::field_id(ExpertField::Question, &base),
                label: t.get(Msg::QuestionForExpert).into_owned(),
                multiline: true,
                value: Some(draft.question.clone()),
                error: issues
                    .message_of(ExpertField::Question)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(ExpertEdit::Question(event.value())),
            }
            {children}
            InputControl {
                id: ExpertRequestSpec::field_id(ExpertField::Reason, &base),
                label: t.get(Msg::ReasonForAsking).into_owned(),
                multiline: true,
                value: Some(draft.reason.clone()),
                hint: prefilled.then(|| t.get(Msg::PrefillHint).into_owned()),
                error: issues
                    .message_of(ExpertField::Reason)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(ExpertEdit::Reason(event.value())),
            }
            if let Some(refusal) = refusal {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refusal).into_owned(),
                }
            }
        }
        div { class: "action-row",
            ActionControl {
                id: "{base}-cancel",
                label: t.get(Msg::Cancel).into_owned(),
                kind: ActionKind::Secondary,
                blocked_reason: cancel_blocked.then(|| t.get(Msg::ExpertCancelBlocked).into_owned()),
                onclick: move |_| oncancel.call(()),
            }
        }
    }
}

/// The request preview, drawn in place of the form: who would be asked, the
/// text, who sees it, what is not shared and what sending uses. Its lines are
/// the eight paragraphs; the send's outcome is the line after it.
#[component]
pub(crate) fn ExpertPreviewView(
    base: String,
    topic_title: String,
    handle: String,
    related: String,
    question: String,
    reason: String,
    limit: Msg,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onsend: EventHandler<()>,
    #[props(default)] onedit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(request_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        section {
            class: "expert-preview",
            "aria-labelledby": "{base}-preview-heading",
            "data-component": "expert-request-preview",
            h4 { id: "{base}-preview-heading", "{t.get(Msg::RequestPreview)}" }
            p { {t.get(Msg::PreviewTopic { title: topic_title }).into_owned()} }
            p { {t.get(Msg::ExpertToLine { handle: handle.clone() }).into_owned()} }
            p { {t.get(Msg::RelatedBecause { reason: related }).into_owned()} }
            p { class: "pre-wrap", {t.get(Msg::ExpertQuestionLine { text: question }).into_owned()} }
            p { class: "pre-wrap", {t.get(Msg::ExpertReasonLine { text: reason }).into_owned()} }
            p { {t.get(Msg::ExpertVisibleTo { handle }).into_owned()} }
            p { "{t.get(Msg::ExpertNotShared)}" }
            p { "{t.get(limit.clone())}" }
            div { class: "action-row",
                ActionControl {
                    id: "{base}-send",
                    label: t.get(Msg::SendRequest).into_owned(),
                    kind: ActionKind::Primary,
                    busy,
                    busy_label: t.get(Msg::ExpertSending).into_owned(),
                    onclick: move |_| onsend.call(()),
                }
                ActionControl {
                    id: "{base}-edit",
                    label: t.get(Msg::EditRequest).into_owned(),
                    kind: ActionKind::Secondary,
                    busy,
                    onclick: move |_| onedit.call(()),
                }
            }
        }
        if let Some(refusal) = refusal {
            FeedbackMessage {
                id: "{base}-status",
                tone: Tone::Error,
                text: t.get(refusal).into_owned(),
            }
        } else {
            FormStatusLine { id: "{base}-status", status }
        }
    }
}

/// The composer on the frame's state: the heading and help, then the form or
/// its preview. It is drawn only while it is open (the frame closes it when a
/// request is confirmed or cancelled); what was written stays in the frame
/// when the screen changes, the panel closes or another turn's composer
/// opens.
#[component]
pub(crate) fn ExpertRequestComposer(
    session: AiSessionWire,
    topic_title: String,
    draft: ExpertDraft,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let turn_key = id_of(&draft.turn_id);
    let topic = id_of(&session.topic_id);
    let session_id = session.session_id.clone();
    let generation = (expert.candidates_generation)();
    let read = use_resource(use_reactive!(|session_id, generation| async move {
        let _ = generation;
        crate::expert_request::list_expert_candidates(session_id).await
    }));
    let ctx = ExpertCtx {
        session_id: session.session_id.clone(),
        turn_id: draft.turn_id.clone(),
        question: draft.question.clone(),
        reason: draft.reason.clone(),
    };
    let form = use_form(expert.forms.request, turn_key, topic, BASE.to_owned(), 0);
    let mut intent = use_signal(|| PreviewIntent::Idle);
    let mut looked_up = use_signal(|| None::<String>);
    let (shown, issues, status, busy) = form.shown(&ctx);
    let candidates = match &*read.read() {
        Some(Ok(list)) => Candidates {
            list: list.clone(),
            loaded: true,
            failed: false,
        },
        Some(Err(_)) => Candidates {
            failed: true,
            ..Candidates::default()
        },
        None => Candidates::default(),
    };
    // Every candidate read is remembered by the frame: a request that is sent
    // but not confirmed is confirmed by sending it unchanged to the recipient it
    // names, even when that member is no longer among those who can receive.
    let listed = candidates.list.clone();
    use_effect(use_reactive!(|listed| {
        let mut known = expert.known;
        let mut known = known.write();
        for candidate in listed {
            match known
                .iter_mut()
                .find(|held| held.member_id == candidate.member_id)
            {
                Some(held) => *held = candidate,
                None => known.push(candidate),
            }
        }
    }));
    let unconfirmed = cancel_blocked(&form.slot.model.read());
    let retained = retained_recipient(&form.slot.model.read());
    let candidates =
        with_unconfirmed_recipient(candidates, retained.as_deref(), &expert.known.read());
    let chosen = shown
        .recipient
        .as_ref()
        .and_then(|member| {
            candidates
                .list
                .iter()
                .find(|candidate| &candidate.member_id == member)
        })
        .cloned();
    let previewing = (expert.previewing)() && chosen.is_some();
    // The first recipient takes the focus once the candidates are read (the
    // question when there is none to choose), once per opening; a person who
    // has moved into a text field meanwhile keeps it.
    let (settled, any) = (
        candidates.loaded || candidates.failed,
        !candidates.list.is_empty(),
    );
    let mut focused = use_signal(|| false);
    let focus_scope = crate::section_scroll::use_focus_scope();
    use_effect(use_reactive!(|settled, any, previewing| {
        if settled && !previewing && !*focused.peek() {
            focused.set(true);
            if any {
                let scope = focus_scope.clone();
                spawn(async move {
                    let _ = scope.focus_when_shown("expert-request-recipient-1").await;
                });
            } else {
                crate::section_scroll::focus_first_field_when_shown("expert-request-composer");
            }
        }
    }));
    // A member who can no longer receive requests ends the preview and the
    // candidates are read again: the next recipient is chosen among the
    // members who still can.
    let gone = matches!(
        &status,
        Some(FormStatus::Rejected(refusal))
            if refusal.is(ideapot_wire::MessageCodeWire::RecipientIneligible)
    );
    use_effect(use_reactive!(|gone| {
        if gone {
            let mut previewing = expert.previewing;
            previewing.set(false);
            let mut generation = expert.candidates_generation;
            generation += 1;
        }
    }));
    let cancel_blocked = unconfirmed;
    let (editing, reviewing, sending) = (form.clone(), form.clone(), form);
    let (edit_ctx, review_ctx, send_ctx) = (ctx.clone(), ctx.clone(), ctx);
    // The earlier expert answers for the question, for the chosen recipient;
    // the lookup restarts when the recipient or the question changes.
    let reuse = chosen
        .as_ref()
        .filter(|_| !blank(&shown.question))
        .map(|chosen| {
            (
                format!("{:?}", (&shown.recipient, &shown.question)),
                chosen.clone(),
            )
        });
    let lookup_key = reuse.as_ref().map(|(key, _)| key.clone());
    // What the current lookup was asked for; an edit to either is a new lookup.
    let asked = (shown.recipient.clone(), shown.question.clone());
    let opener = format!("expert-request-opener-{}", draft.index);
    let turn_id = draft.turn_id.clone();
    rsx! {
        section {
            id: "expert-request-composer",
            class: "expert-request",
            "aria-labelledby": "expert-request-heading",
            "data-component": "expert-request-composer",
            h3 { id: "expert-request-heading", "{t.get(Msg::AskExpertHeading)}" }
            p { class: "type-meta", "{t.get(Msg::ExpertComposerHelp)}" }
            if previewing {
                if let Some(chosen) = chosen {
                    ExpertPreviewView {
                        base: BASE.to_owned(),
                        topic_title,
                        handle: chosen.handle.clone(),
                        related: chosen.reason.clone(),
                        question: shown.question.clone(),
                        reason: shown.reason.clone(),
                        limit: limit_line(&session),
                        status,
                        busy,
                        onsend: move |_| sending.submit(&send_ctx),
                        onedit: move |_| {
                            // The form draws its lookup anew.
                            looked_up.set(None);
                            let mut previewing = expert.previewing;
                            previewing.set(false);
                        },
                    }
                }
            } else {
                ExpertRequestFormView {
                    base: BASE.to_owned(),
                    draft: shown.clone(),
                    issues,
                    status,
                    busy,
                    candidates,
                    prefilled: draft.prefilled,
                    cancel_blocked,
                    onedit: move |edit| {
                        intent.set(PreviewIntent::Idle);
                        // A changed recipient or question is a new lookup. An
                        // unchanged value keeps the mounted lookup, which will
                        // not settle again.
                        let new_lookup = match &edit {
                            ExpertEdit::Recipient(member) => asked.0.as_ref() != Some(member),
                            ExpertEdit::Question(question) => *question != asked.1,
                            ExpertEdit::Reason(_) => false,
                        };
                        if new_lookup {
                            looked_up.set(None);
                        }
                        editing.edit(&edit_ctx, edit)
                    },
                    onsubmit: move |_| {
                        if reviewing.review(&review_ctx) {
                            // The preview waits for the lookup of this question text.
                            let resolved = lookup_key
                                .as_ref()
                                .is_none_or(|key| looked_up.peek().as_ref() == Some(key));
                            if resolved {
                                intent.set(PreviewIntent::Idle);
                                let mut previewing = expert.previewing;
                                previewing.set(true);
                            } else {
                                intent.set(PreviewIntent::Waiting);
                            }
                        }
                    },
                    oncancel: move |_| expert.cancel_composer(&turn_id, &opener),
                    crate::expert_suggestion::ExpertSuggestion {
                        session_id: session.session_id.clone(),
                        question: shown.question.clone(),
                    }
                    if intent() == PreviewIntent::Waiting {
                        FeedbackMessage {
                            id: "expert-request-lookup-notice",
                            tone: Tone::Info,
                            text: t.get(Msg::ExpertLookupPending).into_owned(),
                        }
                    }
                    if intent() == PreviewIntent::Held {
                        FeedbackMessage {
                            id: "expert-request-lookup-notice",
                            tone: Tone::Info,
                            text: t.get(Msg::ExpertLookupContinue).into_owned(),
                        }
                    }
                    if let Some((key, chosen)) = reuse {
                        for key in [key] {
                            crate::answer_reuse::ExpertAnswerReuse {
                                key: "{key}",
                                onstarted: move |_| looked_up.set(None),
                                onsettled: {
                                    let key = key.clone();
                                    move |outcome| {
                                        looked_up.set(Some(key.clone()));
                                        if *intent.peek() == PreviewIntent::Waiting {
                                            if outcome == crate::answer_reuse::LookupOutcome::Empty {
                                                intent.set(PreviewIntent::Idle);
                                                let mut previewing = expert.previewing;
                                                previewing.set(true);
                                            } else {
                                                intent.set(PreviewIntent::Held);
                                            }
                                        }
                                    }
                                },
                                id_prefix: "composer",
                                topic_id: session.topic_id.clone(),
                                question: shown.question.clone(),
                                recipient_id: Some(chosen.member_id.clone()),
                                recipient_handle: Some(chosen.handle.clone()),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The button that opens a turn's composer: it says whether the composer is
/// open and what it controls, and it is where a confirmed request lands the
/// focus (the sent request, once the read that holds it is drawn).
#[component]
pub(crate) fn ExpertOpener(index: usize, turn: ideapot_wire::AiSessionTurnWire) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let assistant = frame.assistant;
    let key = id_of(&turn.turn_id);
    let slot = expert.forms.request.slot(key);
    let _landing = crate::form::use_landing(
        slot.on_demand,
        crate::form::LandingReads {
            workbench: None,
            understanding: None,
            agreement: None,
            session: None,
            sent: (expert.sent)(),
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
    let open = slot.on_demand.read().open
        && (expert.composing)().is_some_and(|draft| draft.turn_id == turn.turn_id);
    let follow_up = turn.answer.follow_up.clone();
    let turn_id = turn.turn_id.clone();
    rsx! {
        ActionControl {
            id: "expert-request-opener-{index}",
            label: t.get(Msg::AskExpertAbout { n: index + 1 }).into_owned(),
            kind: ActionKind::Secondary,
            busy: (assistant.pending)(),
            expanded: open,
            controls: "expert-request-composer",
            onclick: move |_| {
                expert
                    .open_composer(ExpertDraft {
                        index,
                        turn_id: turn_id.clone(),
                        question: follow_up
                            .as_ref()
                            .map(|follow_up| follow_up.question.clone())
                            .unwrap_or_default(),
                        reason: follow_up
                            .as_ref()
                            .map(|follow_up| follow_up.reason.clone())
                            .unwrap_or_default(),
                        prefilled: follow_up.is_some(),
                    });
            },
        }
    }
}

impl ExpertState {
    /// Opens the composer for a turn: another turn's composer closes (what it
    /// holds stays), the previous sentence goes, and the first field takes the
    /// focus once the composer is shown. Pressing the opener of the open
    /// composer changes nothing.
    pub(crate) fn open_composer(self, draft: ExpertDraft) {
        let key = id_of(&draft.turn_id);
        let slot = self.forms.request.slot(key);
        let mut on_demand = slot.on_demand;
        let open = self
            .composing
            .peek()
            .as_ref()
            .is_some_and(|open| open.turn_id == draft.turn_id)
            && on_demand.peek().open;
        if open {
            return;
        }
        let previous = self.composing.peek().clone();
        if let Some(previous) = previous {
            if previous.turn_id != draft.turn_id {
                let mut earlier = self.forms.request.slot(id_of(&previous.turn_id)).on_demand;
                earlier.write().closed();
            }
        }
        let mut composing = self.composing;
        composing.set(Some(draft));
        let mut previewing = self.previewing;
        previewing.set(false);
        let mut notice = self.notice;
        notice.set(None);
        on_demand.write().opened();
        // The focus follows once the candidates are read (`ExpertRequestComposer`).
    }

    /// Cancels the composer of a turn: with no unconfirmed request its draft
    /// is dropped and it closes, and the focus goes back to the opener (or,
    /// when that is gone, to the panel's heading, its button or the page). An
    /// unconfirmed request is confirmed first, so nothing is cancelled that
    /// the server may have recorded.
    pub(crate) fn cancel_composer(self, turn_id: &str, opener: &str) {
        let slot = self.forms.request.slot(id_of(turn_id));
        let (mut model, mut on_demand) = (slot.model, slot.on_demand);
        if cancel_blocked(&model.peek()) {
            return;
        }
        model.write().reset();
        let away = on_demand.peek().away;
        on_demand.set(OnDemand {
            away,
            ..OnDemand::default()
        });
        let mut composing = self.composing;
        composing.set(None);
        let mut previewing = self.previewing;
        previewing.set(false);
        crate::section_scroll::focus_first_present_when_settled(&[
            opener,
            "private-ai-heading",
            "private-facilitator-toggle",
            "main-content",
        ]);
    }
}

// ── The recipient's answer and "cannot answer" ────────────────────────────

/// The answer the recipient is writing, for the request it answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AnswerDraft {
    pub(crate) request_id: String,
    pub(crate) answer: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AnswerField {
    Answer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnswerEdit(pub(crate) String);

/// What a response form reads from the frame at each touch: the request it
/// answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResponseCtx {
    pub(crate) request_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExpertAnswerSpec;

impl FormSpec for ExpertAnswerSpec {
    type Draft = AnswerDraft;
    type Field = AnswerField;
    type Edit = AnswerEdit;
    type Ctx = ResponseCtx;
    type Request = ExpertAnswerWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &ResponseCtx) -> AnswerDraft {
        AnswerDraft {
            request_id: ctx.request_id.clone(),
            answer: String::new(),
        }
    }

    fn apply(draft: &mut AnswerDraft, edit: AnswerEdit) -> AnswerField {
        draft.answer = edit.0;
        AnswerField::Answer
    }

    fn validate(draft: &AnswerDraft) -> Issues<AnswerField> {
        Issues::new(if blank(&draft.answer) {
            vec![Issue {
                field: AnswerField::Answer,
                message: Msg::AnswerRequired,
            }]
        } else {
            Vec::new()
        })
    }

    fn revalidates(_: AnswerField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &AnswerDraft) -> ExpertAnswerWire {
        ExpertAnswerWire {
            topic_id: topic_id.to_string(),
            request_id: draft.request_id.clone(),
            command_id: String::new(),
            answer: draft.answer.clone(),
        }
    }

    fn field_id(_: AnswerField, base: &str) -> String {
        format!("{base}-text")
    }

    /// The server's refusals are general sentences; none belongs to a field.
    fn server_field(_: Rejection) -> Option<AnswerField> {
        None
    }

    fn refresh_pin(draft: &mut AnswerDraft, ctx: &ResponseCtx) {
        draft.request_id = ctx.request_id.clone();
    }
}

/// The note a recipient who cannot answer leaves for the requester.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeclineDraft {
    pub(crate) request_id: String,
    pub(crate) note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DeclineField {
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeclineEdit(pub(crate) String);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExpertDeclineSpec;

impl FormSpec for ExpertDeclineSpec {
    type Draft = DeclineDraft;
    type Field = DeclineField;
    type Edit = DeclineEdit;
    type Ctx = ResponseCtx;
    type Request = ExpertDeclineWire;
    const FOLLOWS_READ: bool = false;

    fn initial(ctx: &ResponseCtx) -> DeclineDraft {
        DeclineDraft {
            request_id: ctx.request_id.clone(),
            note: String::new(),
        }
    }

    fn apply(draft: &mut DeclineDraft, edit: DeclineEdit) -> DeclineField {
        draft.note = edit.0;
        DeclineField::Note
    }

    /// The note is optional: there is nothing to refuse.
    fn validate(_: &DeclineDraft) -> Issues<DeclineField> {
        Issues::none()
    }

    fn revalidates(_: DeclineField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &DeclineDraft) -> ExpertDeclineWire {
        ExpertDeclineWire {
            topic_id: topic_id.to_string(),
            request_id: draft.request_id.clone(),
            command_id: String::new(),
            note: (!blank(&draft.note)).then(|| draft.note.clone()),
        }
    }

    fn field_id(_: DeclineField, base: &str) -> String {
        format!("{base}-note")
    }

    fn server_field(_: Rejection) -> Option<DeclineField> {
        None
    }

    fn refresh_pin(draft: &mut DeclineDraft, ctx: &ResponseCtx) {
        draft.request_id = ctx.request_id.clone();
    }
}

/// The answer form as drawn: the answer, with who will see it. The preview
/// step reports the problem; a refused answer says its own sentence.
#[component]
pub(crate) fn ExpertAnswerFormView(
    base: String,
    requester: String,
    draft: AnswerDraft,
    issues: Issues<AnswerField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<AnswerEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(answer_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::ExpertAnswerForm).into_owned(),
            submit: t.get(Msg::PreviewAnswer).into_owned(),
            working: t.get(Msg::ExpertSending).into_owned(),
            busy,
            status: if refusal.is_some() { None } else { status },
            onsubmit,
            InputControl {
                id: ExpertAnswerSpec::field_id(AnswerField::Answer, &base),
                label: t.get(Msg::YourAnswer).into_owned(),
                multiline: true,
                value: Some(draft.answer.clone()),
                hint: t.get(Msg::AnswerHelp { requester }).into_owned(),
                error: issues
                    .message_of(AnswerField::Answer)
                    .map(|message| t.get(message.clone()).into_owned()),
                oninput: move |event: FormEvent| onedit.call(AnswerEdit(event.value())),
            }
            if let Some(refusal) = refusal {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refusal).into_owned(),
                }
            }
        }
    }
}

/// The answer preview, drawn in place of the form: to whom, the question and
/// the answer, who sees it and that it is not shared. Five lines, then the
/// send and the way back to the form.
#[component]
pub(crate) fn ExpertAnswerPreviewView(
    base: String,
    requester: String,
    question: String,
    answer: String,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onsend: EventHandler<()>,
    #[props(default)] onedit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(answer_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        section {
            class: "expert-preview",
            "aria-labelledby": "{base}-preview-heading",
            "data-component": "expert-answer-preview",
            h3 { id: "{base}-preview-heading", "{t.get(Msg::AnswerPreview)}" }
            p { {t.get(Msg::ExpertToLine { handle: requester.clone() }).into_owned()} }
            p { class: "pre-wrap", {t.get(Msg::ExpertQuestionLine { text: question }).into_owned()} }
            p { class: "pre-wrap", {t.get(Msg::ExpertAnswerLine { text: answer }).into_owned()} }
            p { {t.get(Msg::ExpertVisibleTo { handle: requester.clone() }).into_owned()} }
            p { {t.get(Msg::AnswerNotShared { requester }).into_owned()} }
            div { class: "action-row",
                ActionControl {
                    id: "{base}-send",
                    label: t.get(Msg::SendAnswer).into_owned(),
                    kind: ActionKind::Primary,
                    busy,
                    busy_label: t.get(Msg::ExpertSending).into_owned(),
                    onclick: move |_| onsend.call(()),
                }
                ActionControl {
                    id: "{base}-edit",
                    label: t.get(Msg::EditAnswer).into_owned(),
                    kind: ActionKind::Secondary,
                    busy,
                    onclick: move |_| onedit.call(()),
                }
            }
        }
        if let Some(refusal) = refusal {
            FeedbackMessage {
                id: "{base}-status",
                tone: Tone::Error,
                text: t.get(refusal).into_owned(),
            }
        } else {
            FormStatusLine { id: "{base}-status", status }
        }
    }
}

/// The "cannot answer" form as drawn: the optional note, with who will see it.
#[component]
pub(crate) fn ExpertDeclineFormView(
    base: String,
    requester: String,
    draft: DeclineDraft,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<DeclineEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let refusal = match &status {
        Some(FormStatus::Rejected(refusal)) => Some(answer_refusal(*refusal)),
        _ => None,
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::CannotAnswer).into_owned(),
            submit: t.get(Msg::ConfirmCannotAnswer).into_owned(),
            working: t.get(Msg::ExpertSending).into_owned(),
            busy,
            status: if refusal.is_some() { None } else { status },
            onsubmit,
            InputControl {
                id: ExpertDeclineSpec::field_id(DeclineField::Note, &base),
                label: t.get(Msg::DeclineNote { requester: requester.clone() }).into_owned(),
                multiline: true,
                value: Some(draft.note.clone()),
                hint: t.get(Msg::DeclineHelp { requester }).into_owned(),
                oninput: move |event: FormEvent| onedit.call(DeclineEdit(event.value())),
            }
            if let Some(refusal) = refusal {
                FeedbackMessage {
                    id: "{base}-status",
                    tone: Tone::Error,
                    text: t.get(refusal).into_owned(),
                }
            }
        }
    }
}

// ── The frame's stores ────────────────────────────────────────────────────

/// The frame's states of the three expert forms, one store per kind (see
/// [`crate::form::FormStore`]): the request by the turn it is about, the
/// answer and "cannot answer" by the request they respond to.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ExpertForms {
    pub(crate) request: FormStore<ExpertRequestSpec>,
    pub(crate) answer: FormStore<ExpertAnswerSpec>,
    pub(crate) decline: FormStore<ExpertDeclineSpec>,
}

/// The stores of the expert forms, created once per topic by the topic frame.
/// A confirmed request reads the session again (`session`: its question
/// budget changed), a confirmed answer or "cannot answer" reads the incoming
/// requests again (`revision`); each is also told to the frame
/// (`requested`, `answered`, `declined`, with the form's key and the id the
/// server answered with).
pub(crate) fn use_expert_forms(
    session: Signal<u64>,
    revision: Signal<u64>,
    requested: Callback<(Uuid, Uuid)>,
    answered: Callback<(Uuid, Uuid)>,
    declined: Callback<(Uuid, Uuid)>,
) -> ExpertForms {
    ExpertForms {
        request: use_form_store_with(session, Some(requested)),
        answer: use_form_store_with(revision, Some(answered)),
        decline: use_form_store_with(revision, Some(declined)),
    }
}

impl ExpertForms {
    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.request.reset();
        self.answer.reset();
        self.decline.reset();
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

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        crate::test_support::provide_frame_roots(&mut vdom);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn rejected(code: ideapot_wire::MessageCodeWire) -> ServerFnError {
        crate::test_support::coded(code)
    }

    fn lost() -> ServerFnError {
        rejected(ideapot_wire::MessageCodeWire::Unavailable)
    }

    fn ctx(question: &str, reason: &str) -> ExpertCtx {
        ExpertCtx {
            session_id: id(7).to_string(),
            turn_id: id(4).to_string(),
            question: question.into(),
            reason: reason.into(),
        }
    }

    fn candidate(n: u128, handle: &str, reason: &str) -> ExpertCandidateWire {
        ExpertCandidateWire {
            member_id: id(n).to_string(),
            handle: handle.into(),
            reason: reason.into(),
        }
    }

    fn messages(model: &FormModel<ExpertRequestSpec>) -> Vec<(ExpertField, Msg)> {
        model
            .issues
            .clone()
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, issue.message))
            .collect()
    }

    /// A model of the request form with a recipient, a question and a reason.
    fn written(question: &str, reason: &str) -> FormModel<ExpertRequestSpec> {
        let mut model = FormModel::<ExpertRequestSpec>::default();
        model.pin(&ctx("", ""));
        model.edit(ExpertEdit::Recipient(id(11).to_string()));
        model.edit(ExpertEdit::Question(question.into()));
        model.edit(ExpertEdit::Reason(reason.into()));
        model
    }

    fn sent(
        submission: Submission<ExpertField, ExpertRequestCreateWire>,
    ) -> ExpertRequestCreateWire {
        match submission {
            Submission::Send(request) => *request,
            other => panic!("not sent: {other:?}"),
        }
    }

    #[test]
    fn an_expert_request_draft_reports_recipient_question_and_reason_at_once() {
        let mut model = FormModel::<ExpertRequestSpec>::default();
        model.pin(&ctx("", ""));
        model.edit(ExpertEdit::Question("  ".into()));
        // Nothing is chosen or written: all three at the preview, in field
        // order, the first one for the focus.
        assert_eq!(model.review(), Some(ExpertField::Recipient));
        assert_eq!(model.status, Some(FormStatus::Invalid(3)));
        assert_eq!(
            messages(&model),
            vec![
                (ExpertField::Recipient, Msg::ExpertRecipientRequired),
                (ExpertField::Question, Msg::ExpertQuestionRequired),
                (ExpertField::Reason, Msg::ExpertReasonRequired),
            ]
        );
        assert!(model.retry.request.is_none());
        assert!(!model.busy());
        // The send step finds the same three and sends nothing.
        assert_eq!(
            model.submit(id(8)),
            Submission::Invalid(ExpertField::Recipient)
        );
        assert!(model.retry.request.is_none());
        // A corrected field loses only its own problem.
        model.edit(ExpertEdit::Recipient(id(11).to_string()));
        assert_eq!(model.review(), Some(ExpertField::Question));
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
        // Positive control: all three given, nothing is wrong and the
        // request carries them as written.
        let mut model = written("Which cohort?", "Needs a reviewer");
        assert_eq!(model.review(), None);
        let request = sent(model.submit(id(8)));
        assert_eq!(request.recipient_id, id(11).to_string());
        assert_eq!(request.source_turn_id, id(4).to_string());
        assert_eq!(request.question, "Which cohort?");
        assert_eq!(request.reason, "Needs a reviewer");
    }

    #[test]
    fn an_untouched_draft_follows_the_follow_up_suggestion() {
        let mut model = FormModel::<ExpertRequestSpec>::default();
        let shown = model.shown(&ctx("Suggested?", "Because"));
        assert_eq!(
            (shown.question.as_str(), shown.reason.as_str()),
            ("Suggested?", "Because")
        );
        assert_eq!(shown.recipient, None);
        // Whatever the follow-up becomes, an untouched draft shows it.
        assert_eq!(model.shown(&ctx("Another?", "")).question, "Another?");
        // The first edit pins what was shown: the suggestion is now the
        // member's text.
        model.pin(&ctx("Suggested?", "Because"));
        model.edit(ExpertEdit::Recipient(id(11).to_string()));
        let pinned = model.shown(&ctx("Another?", "Else"));
        assert_eq!(
            (pinned.question.as_str(), pinned.reason.as_str()),
            ("Suggested?", "Because")
        );
        assert_eq!(model.review(), None);
    }

    #[test]
    fn a_recipient_who_can_no_longer_receive_is_cleared_and_named() {
        let mut model = written("Which cohort?", "Needs a reviewer");
        let first = sent(model.submit(id(8)));
        let generation = model.generation;
        let (settled, focus) = model
            .settle(
                generation,
                Err(rejected(ideapot_wire::MessageCodeWire::RecipientIneligible)),
            )
            .unwrap();
        assert!(matches!(settled, Err(FormStatus::Rejected(_))));
        // The member is no longer chosen, the text stays, and the refusal is
        // the recipient's own problem, which takes the focus.
        assert_eq!(model.draft.recipient, None);
        assert_eq!(model.draft.question, "Which cohort?");
        assert_eq!(focus, Some(ExpertField::Recipient));
        assert_eq!(
            messages(&model),
            vec![(
                ExpertField::Recipient,
                Msg::Refused(crate::test_support::refusal(
                    ideapot_wire::MessageCodeWire::RecipientIneligible
                ))
            )]
        );
        // The request recorded nothing: the next one is a new command.
        model.edit(ExpertEdit::Recipient(id(12).to_string()));
        let next = sent(model.submit(id(8)));
        assert_ne!(next.command_id, first.command_id);
        assert_eq!(next.recipient_id, id(12).to_string());
        // Positive control: any other refusal keeps the recipient and names
        // no field (a refusal recorded nothing, so the next send is a new
        // command as well).
        let mut model = written("Which cohort?", "Needs a reviewer");
        let first = sent(model.submit(id(8)));
        let generation = model.generation;
        let (_, focus) = model
            .settle(
                generation,
                Err(rejected(ideapot_wire::MessageCodeWire::Denied)),
            )
            .unwrap();
        assert_eq!(model.draft.recipient, Some(id(11).to_string()));
        assert_eq!(focus, None);
        assert!(model.issues.is_empty());
        assert_ne!(sent(model.submit(id(8))).command_id, first.command_id);
    }

    #[test]
    fn an_unknown_request_is_confirmed_only_by_the_same_text() {
        let mut model = written("Which cohort?", "Needs a reviewer");
        let first = sent(model.submit(id(8)));
        let generation = model.generation;
        model.settle(generation, Err(lost()));
        assert!(model.retry.unknown);
        // The rules do not hold the earlier request back: a reason changed
        // is not sent, and does not move the focus.
        model.edit(ExpertEdit::Reason("Another reason".into()));
        assert_eq!(model.submit(id(8)), Submission::Edited);
        assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
        // Put back, it is the same command.
        model.edit(ExpertEdit::Reason("Needs a reviewer".into()));
        assert_eq!(sent(model.submit(id(8))).command_id, first.command_id);
    }

    #[derive(Clone, PartialEq, Props)]
    struct FormViewProps {
        draft: ExpertRequestDraft,
        issues: Issues<ExpertField>,
        status: Option<FormStatus>,
        candidates: Candidates,
        prefilled: bool,
        cancel_blocked: bool,
    }

    #[component]
    fn FormViewHarness(props: FormViewProps) -> Element {
        rsx! {
            ExpertRequestFormView {
                base: BASE.to_owned(),
                draft: props.draft,
                issues: props.issues,
                status: props.status,
                busy: false,
                candidates: props.candidates,
                prefilled: props.prefilled,
                cancel_blocked: props.cancel_blocked,
            }
        }
    }

    fn two_candidates() -> Candidates {
        Candidates {
            list: vec![
                candidate(11, "tracer_observer", "Raised the objection"),
                candidate(12, "tracer_consultant", "Owns the pilot"),
            ],
            loaded: true,
            failed: false,
        }
    }

    fn form_view(
        draft: ExpertRequestDraft,
        issues: Issues<ExpertField>,
        status: Option<FormStatus>,
        cancel_blocked: bool,
    ) -> String {
        render(
            FormViewHarness,
            FormViewProps {
                draft,
                issues,
                status,
                candidates: two_candidates(),
                prefilled: false,
                cancel_blocked,
            },
        )
    }

    #[derive(Clone, PartialEq, Props)]
    struct PreviewProps {
        status: Option<FormStatus>,
        limit: Msg,
    }

    #[component]
    fn PreviewHarness(props: PreviewProps) -> Element {
        rsx! {
            ExpertPreviewView {
                base: BASE.to_owned(),
                topic_title: "Pilot".to_owned(),
                handle: "tracer_observer".to_owned(),
                related: "Raised the objection".to_owned(),
                question: "Which cohort?".to_owned(),
                reason: "Needs a reviewer".to_owned(),
                limit: props.limit,
                status: props.status,
                busy: false,
            }
        }
    }

    fn preview(status: Option<FormStatus>, limit: Msg) -> String {
        render(PreviewHarness, PreviewProps { status, limit })
    }

    /// The paragraphs of the preview section, in order.
    fn paragraphs(html: &str) -> Vec<String> {
        let section = &html[html.find("<section").expect("a section")..];
        let section = &section[..section.find("</section>").expect("its end")];
        section
            .split("<p")
            .skip(1)
            .map(|part| {
                let text = &part[part.find('>').unwrap() + 1..part.find("</p>").unwrap()];
                text.replace("&#39;", "'")
            })
            .collect()
    }

    #[test]
    fn request_refusals_say_their_sentences() {
        // The two branches of the table, each by the server's own code.
        for (code, expected) in [
            (
                ideapot_wire::MessageCodeWire::RecipientIneligible,
                "This member can no longer receive requests. Choose another recipient.",
            ),
            (
                ideapot_wire::MessageCodeWire::Denied,
                "The request could not be sent. Your text is kept; review it and try again.",
            ),
        ] {
            let server = ideapot_wire::refusal_token(code);
            let server = server.as_str();
            let rejection = crate::test_support::refusal(code);
            assert_eq!(
                crate::i18n::Text::english().get(request_refusal(rejection)),
                expected
            );
            let draft = written("Q", "R").draft;
            let html = form_view(
                draft,
                Issues::none(),
                Some(FormStatus::Rejected(rejection)),
                false,
            );
            assert!(html.contains(expected), "{server}: {html}");
            assert!(html.contains("role=\"alert\""), "{server}: {html}");
            assert!(!html.contains(&format!(">{server}<")), "{server}: {html}");
            // The preview says the same.
            let html = preview(
                Some(FormStatus::Rejected(rejection)),
                Msg::ExpertLimitUses { remaining: 3 },
            );
            assert!(html.contains(expected), "{server}: {html}");
        }
        // The unknown outcome keeps the shared sentence in both.
        let unknown = preview(
            Some(FormStatus::Unknown),
            Msg::ExpertLimitUses { remaining: 3 },
        );
        assert!(
            unknown.contains("Outcome unknown: the result could not be confirmed."),
            "{unknown}"
        );
        assert!(!unknown.contains("could not be sent"), "{unknown}");
        // Positive control: no status, no line.
        let none = form_view(written("Q", "R").draft, Issues::none(), None, false);
        assert!(!none.contains("role=\"alert\""), "{none}");
    }

    #[test]
    fn the_form_names_every_problem_on_its_own_field() {
        let mut model = FormModel::<ExpertRequestSpec>::default();
        model.pin(&ctx("", ""));
        model.edit(ExpertEdit::Question(String::new()));
        model.review();
        let html = form_view(
            model.draft.clone(),
            model.issues.clone(),
            model.status.clone(),
            false,
        );
        assert!(
            html.contains("Not submitted: 3 fields need attention."),
            "{html}"
        );
        let group = &html[html.find("id=\"expert-request-recipient\"").unwrap()..];
        let group = &group[..group.find('>').unwrap()];
        assert!(group.contains("aria-invalid=\"true\""), "{html}");
        assert!(
            group.contains("aria-describedby=\"expert-request-recipient-error\""),
            "{html}"
        );
        for text in [
            "Choose a recipient",
            "Question for the expert is required",
            "Reason for asking is required",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for field in ["expert-request-question", "expert-request-reason"] {
            let control = &html[html.find(&format!("id=\"{field}\"")).unwrap()..];
            let control = &control[..control.find('>').unwrap()];
            assert!(control.contains("aria-invalid=\"true\""), "{field}: {html}");
            assert!(
                control.contains(&format!("aria-describedby=\"{field}-error\"")),
                "{field}: {html}"
            );
        }
        // Positive control: a complete draft has no problem.
        let model = written("Q", "R");
        let quiet = form_view(model.draft, Issues::none(), None, false);
        assert!(!quiet.contains("aria-invalid"), "{quiet}");
        assert!(!quiet.contains("need attention"), "{quiet}");
    }

    #[test]
    fn a_blocked_cancel_says_why_and_a_free_one_does_not() {
        let reason = "Confirm the earlier request first: send it unchanged.";
        let blocked = form_view(
            written("Q", "R").draft,
            Issues::none(),
            Some(FormStatus::Unknown),
            true,
        );
        let cancel = &blocked[blocked.find("id=\"expert-request-cancel\"").unwrap()..];
        let cancel = &cancel[..cancel.find('>').unwrap()];
        assert!(cancel.contains("aria-disabled=\"true\""), "{blocked}");
        assert!(
            cancel.contains("aria-describedby=\"expert-request-cancel-reason\""),
            "{blocked}"
        );
        assert!(
            blocked.contains(&format!(
                "<p id=\"expert-request-cancel-reason\" class=\"action-reason\">{reason}</p>"
            )),
            "{blocked}"
        );
        // Positive control: with nothing to confirm Cancel is not blocked.
        let open = form_view(written("Q", "R").draft, Issues::none(), None, false);
        let cancel = &open[open.find("id=\"expert-request-cancel\"").unwrap()..];
        let cancel = &cancel[..cancel.find('>').unwrap()];
        assert!(!cancel.contains("aria-disabled"), "{open}");
        assert!(!open.contains("action-reason"), "{open}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct CancelProps {
        unknown: bool,
    }

    /// A composer that is open for a turn, its request unconfirmed or not,
    /// and the member who cancels it.
    #[component]
    fn CancelHarness(props: CancelProps) -> Element {
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let expert = frame.expert;
        use_hook(|| {
            expert.open_composer(ExpertDraft {
                index: 0,
                turn_id: id(4).to_string(),
                question: String::new(),
                reason: String::new(),
                prefilled: false,
            });
            let mut model = expert.forms.request.slot(id(4)).model;
            model.write().retry.unknown = props.unknown;
            expert.cancel_composer(&id(4).to_string(), "expert-request-opener-0");
        });
        let composing = expert.composing.read().is_some();
        let open = expert.forms.request.slot(id(4)).on_demand.read().open;
        rsx! { p { "composing={composing} open={open}" } }
    }

    #[test]
    fn cancel_is_blocked_while_a_request_is_unconfirmed() {
        // The rule: an unknown or in-flight request blocks it; a settled one does not.
        let mut model = FormModel::<ExpertRequestSpec>::default();
        assert!(!cancel_blocked(&model));
        model.retry.unknown = true;
        assert!(cancel_blocked(&model));
        model.retry.unknown = false;
        model.retry.pending = true;
        assert!(cancel_blocked(&model));
        // The composer of an unconfirmed request stays open, with its draft.
        let html = render(CancelHarness, CancelProps { unknown: true });
        assert!(html.contains("composing=true open=true"), "{html}");
        let html = render(CancelHarness, CancelProps { unknown: false });
        assert!(html.contains("composing=false open=false"), "{html}");
    }

    #[test]
    fn the_preview_keeps_its_eight_lines_in_order() {
        let html = preview(None, Msg::ExpertLimitUses { remaining: 3 });
        assert_eq!(
            paragraphs(&html),
            vec![
                "Topic: Pilot",
                "To: tracer_observer",
                "Related because: Raised the objection",
                "Question: Which cohort?",
                "Reason: Needs a reviewer",
                "Visible to: you and tracer_observer only",
                "Not shared: your private AI session, its other questions and answers, and its evidence.",
                "Sending uses 1 of the 3 questions left in this private session.",
            ]
        );
        assert!(html.contains(">Send request</button>"), "{html}");
        assert!(html.contains(">Edit request</button>"), "{html}");
        assert!(
            html.contains("<h4 id=\"expert-request-preview-heading\">Request preview</h4>"),
            "{html}"
        );
        // The outcome of a send is a line after the preview, never one of its lines.
        let unknown = preview(
            Some(FormStatus::Unknown),
            Msg::ExpertLimitUses { remaining: 3 },
        );
        assert_eq!(paragraphs(&unknown).len(), 8, "{unknown}");
        assert!(unknown.contains("role=\"alert\""), "{unknown}");
        // The limit line follows the session.
        let mut session = session_read();
        session.remaining = 0;
        assert_eq!(
            crate::i18n::Text::english().get(limit_line(&session)),
            "Not sent now: your question limit is used up. It will be saved as unresolved until you send it later."
        );
        session.remaining = 2;
        session.exhausted = true;
        assert_eq!(
            crate::i18n::Text::english().get(limit_line(&session)),
            "Not sent now: this session is paused. It will be saved as unresolved until you send it later."
        );
        session.resumed = true;
        assert_eq!(
            crate::i18n::Text::english().get(limit_line(&session)),
            "Sending uses 1 of the 2 questions left in this private session."
        );
    }

    #[test]
    fn recipients_are_named_by_position_not_identifier() {
        let mut draft = written("Q", "R").draft;
        draft.recipient = Some(id(12).to_string());
        let html = form_view(draft, Issues::none(), None, false);
        assert!(!crate::test_support::has_uuid(&html), "{html}");
        for (position, handle, checked) in [
            (1, "tracer_observer", false),
            (2, "tracer_consultant", true),
        ] {
            let radio = &html[html
                .find(&format!("id=\"expert-request-recipient-{position}\""))
                .unwrap()..];
            let radio = &radio[..radio.find('>').unwrap()];
            assert!(radio.contains(&format!("value=\"{position}\"")), "{html}");
            assert!(
                radio.contains(&format!(
                    "aria-describedby=\"expert-request-recipient-{position}-reason\""
                )),
                "{html}"
            );
            assert_eq!(radio.contains("checked"), checked, "{position}: {html}");
            assert!(html.contains(handle), "{html}");
        }
        assert!(
            html.contains("Related because: Raised the objection"),
            "{html}"
        );
        // Positive control: the detector sees an identifier when there is one.
        assert!(crate::test_support::has_uuid(&format!(
            "value=\"{}\"",
            id(12)
        )));
    }

    #[test]
    fn an_empty_candidate_list_says_nobody_can_receive_it() {
        let html = render(
            FormViewHarness,
            FormViewProps {
                draft: ExpertRequestDraft::default(),
                issues: Issues::none(),
                status: None,
                candidates: Candidates {
                    list: Vec::new(),
                    loaded: true,
                    failed: false,
                },
                prefilled: true,
                cancel_blocked: false,
            },
        );
        assert!(
            html.contains("No related member other than you can receive a request in this topic."),
            "{html}"
        );
        // The prefill hint is the reason's hint, linked to it.
        assert!(
            html.contains(
                "Prefilled from the AI&#39;s follow-up suggestion. Edit it before you preview."
            ),
            "{html}"
        );
        let reason = &html[html.find("id=\"expert-request-reason\"").unwrap()..];
        assert!(
            reason[..reason.find('>').unwrap()]
                .contains("aria-describedby=\"expert-request-reason-hint\""),
            "{html}"
        );
        // A failed read says so.
        let failed = render(
            FormViewHarness,
            FormViewProps {
                draft: ExpertRequestDraft::default(),
                issues: Issues::none(),
                status: None,
                candidates: Candidates {
                    list: Vec::new(),
                    loaded: false,
                    failed: true,
                },
                prefilled: false,
                cancel_blocked: false,
            },
        );
        assert!(
            failed.contains("Related members could not be loaded."),
            "{failed}"
        );
        assert!(!failed.contains("No related member"), "{failed}");
    }

    // ── The recipient's answer and "cannot answer" ──

    fn response_ctx() -> ResponseCtx {
        ResponseCtx {
            request_id: id(30).to_string(),
        }
    }

    #[test]
    fn an_empty_answer_is_refused_on_its_field() {
        let mut model = FormModel::<ExpertAnswerSpec>::default();
        model.pin(&response_ctx());
        model.edit(AnswerEdit("  \n".into()));
        assert_eq!(model.review(), Some(AnswerField::Answer));
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        assert_eq!(
            model.issues.message_of(AnswerField::Answer),
            Some(&Msg::AnswerRequired)
        );
        assert!(model.retry.request.is_none());
        // Positive control: an answer is sent, as written, to its request.
        model.edit(AnswerEdit("Cohort B".into()));
        assert_eq!(model.review(), None);
        let Submission::Send(request) = model.submit(id(8)) else {
            panic!("sent");
        };
        assert_eq!(request.answer, "Cohort B");
        assert_eq!(request.request_id, id(30).to_string());
        assert_eq!(request.topic_id, id(8).to_string());
    }

    #[test]
    fn a_decline_needs_no_note() {
        let mut model = FormModel::<ExpertDeclineSpec>::default();
        model.pin(&response_ctx());
        let Submission::Send(request) = model.submit(id(8)) else {
            panic!("sent");
        };
        assert_eq!(request.note, None);
        // A note is sent when there is one, and a blank one is none.
        let mut model = FormModel::<ExpertDeclineSpec>::default();
        model.pin(&response_ctx());
        model.edit(DeclineEdit("Out of scope".into()));
        let Submission::Send(request) = model.submit(id(8)) else {
            panic!("sent");
        };
        assert_eq!(request.note.as_deref(), Some("Out of scope"));
        let mut model = FormModel::<ExpertDeclineSpec>::default();
        model.pin(&response_ctx());
        model.edit(DeclineEdit("   ".into()));
        let Submission::Send(request) = model.submit(id(8)) else {
            panic!("sent");
        };
        assert_eq!(request.note, None);
    }

    #[derive(Clone, PartialEq, Props)]
    struct AnswerViewProps {
        status: Option<FormStatus>,
        issues: Issues<AnswerField>,
        preview: bool,
    }

    #[component]
    fn AnswerViewHarness(props: AnswerViewProps) -> Element {
        rsx! {
            if props.preview {
                ExpertAnswerPreviewView {
                    base: "incoming-request-0123456789ab-answer".to_owned(),
                    requester: "tracer_owner".to_owned(),
                    question: "Which cohort?".to_owned(),
                    answer: "Cohort B".to_owned(),
                    status: props.status,
                    busy: false,
                }
            } else {
                ExpertAnswerFormView {
                    base: "incoming-request-0123456789ab-answer".to_owned(),
                    requester: "tracer_owner".to_owned(),
                    draft: AnswerDraft::default(),
                    issues: props.issues,
                    status: props.status,
                    busy: false,
                }
            }
        }
    }

    fn answer_view(
        status: Option<FormStatus>,
        issues: Issues<AnswerField>,
        preview: bool,
    ) -> String {
        render(
            AnswerViewHarness,
            AnswerViewProps {
                status,
                issues,
                preview,
            },
        )
    }

    #[test]
    fn answer_refusals_say_their_sentences() {
        // The two branches of the table, in the form and in the preview.
        for (code, expected) in [
            (
                ideapot_wire::MessageCodeWire::ExchangeNotOpen,
                "This request is no longer open.",
            ),
            (
                ideapot_wire::MessageCodeWire::RequestConflict,
                "The answer could not be sent. Your text is kept; try again.",
            ),
        ] {
            let server = ideapot_wire::refusal_token(code);
            let server = server.as_str();
            let rejection = crate::test_support::refusal(code);
            assert_eq!(
                crate::i18n::Text::english().get(answer_refusal(rejection)),
                expected
            );
            for preview in [false, true] {
                let html = answer_view(
                    Some(FormStatus::Rejected(rejection)),
                    Issues::none(),
                    preview,
                );
                assert!(html.contains(expected), "{server} {preview}: {html}");
                assert!(html.contains("role=\"alert\""), "{server}: {html}");
                assert!(!html.contains(&format!(">{server}<")), "{server}: {html}");
            }
        }
    }

    #[test]
    fn the_answer_form_names_its_problem_and_the_preview_keeps_its_lines() {
        let issues = Issues::new(vec![Issue {
            field: AnswerField::Answer,
            message: Msg::AnswerRequired,
        }]);
        let html = answer_view(Some(FormStatus::Invalid(1)), issues, false);
        assert!(
            html.contains("Not submitted: 1 field needs attention."),
            "{html}"
        );
        let field = &html[html
            .find("id=\"incoming-request-0123456789ab-answer-text\"")
            .unwrap()..];
        let field = &field[..field.find('>').unwrap()];
        assert!(field.contains("aria-invalid=\"true\""), "{html}");
        // The help and the problem are both the field's description, in order.
        assert!(
            field.contains("aria-describedby=\"incoming-request-0123456789ab-answer-text-hint incoming-request-0123456789ab-answer-text-error\""),
            "{html}"
        );
        assert!(
            html.contains("Write your answer before you preview it."),
            "{html}"
        );
        assert!(
            html.contains("Only tracer_owner will see your answer. It stays your own contribution and does not record anyone&#39;s understanding, stance or agreement."),
            "{html}"
        );
        let html = answer_view(None, Issues::none(), true);
        assert_eq!(
            paragraphs(&html),
            vec![
                "To: tracer_owner",
                "Question: Which cohort?",
                "Answer: Cohort B",
                "Visible to: you and tracer_owner only",
                "Not shared with other members. You can withdraw it later, but tracer_owner may already have read it.",
            ]
        );
        assert!(html.contains(">Send answer</button>"), "{html}");
        assert!(html.contains(">Edit answer</button>"), "{html}");
        // The anchor of the request is the only name in the page.
        assert!(!crate::test_support::has_uuid(&html), "{html}");
    }

    #[test]
    fn an_unconfirmed_request_keeps_its_recipient_whoever_can_receive_now() {
        let read = Candidates {
            list: vec![candidate(12, "tracer_consultant", "Owns the pilot")],
            loaded: true,
            failed: false,
        };
        let known = vec![
            candidate(11, "tracer_observer", "Raised the objection"),
            candidate(12, "tracer_consultant", "Owns the pilot"),
        ];
        let recipient = id(11).to_string();
        // The recipient of the unconfirmed request is offered again, named as
        // it was previewed (handle and reason), after the ones who can receive.
        let kept = with_unconfirmed_recipient(read.clone(), Some(&recipient), &known);
        let names: Vec<_> = kept.list.iter().map(|c| c.handle.as_str()).collect();
        assert_eq!(names, ["tracer_consultant", "tracer_observer"]);
        assert_eq!(kept.list[1].reason, "Raised the objection");
        // Positive controls: nothing unconfirmed offers only the read; a
        // recipient who is still a candidate is not offered twice; one the
        // frame never read is not invented.
        assert_eq!(with_unconfirmed_recipient(read.clone(), None, &known), read);
        let listed = id(12).to_string();
        assert_eq!(
            with_unconfirmed_recipient(read.clone(), Some(&listed), &known),
            read
        );
        let unknown = id(13).to_string();
        assert_eq!(
            with_unconfirmed_recipient(read.clone(), Some(&unknown), &known),
            read
        );
    }

    #[test]
    fn the_unconfirmed_recipient_stays_whatever_the_draft_chooses_meanwhile() {
        let read = Candidates {
            list: vec![candidate(12, "tracer_consultant", "Owns the pilot")],
            loaded: true,
            failed: false,
        };
        let known = vec![
            candidate(11, "tracer_observer", "Raised the objection"),
            candidate(12, "tracer_consultant", "Owns the pilot"),
        ];
        let offered = |model: &FormModel<ExpertRequestSpec>| {
            let retained = retained_recipient(model);
            with_unconfirmed_recipient(read.clone(), retained.as_deref(), &known)
                .list
                .iter()
                .map(|c| c.handle.clone())
                .collect::<Vec<_>>()
        };
        // Nothing is retained before a send, so only the read is offered.
        let mut model = written("Which cohort?", "Needs a reviewer");
        assert_eq!(retained_recipient(&model), None);
        // A request to A (11) loses its answer; A can no longer receive.
        let first = sent(model.submit(id(8)));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert_eq!(retained_recipient(&model), Some(id(11).to_string()));
        assert_eq!(offered(&model), ["tracer_consultant", "tracer_observer"]);
        // Choosing B (12) is changed input and sends nothing; A stays offered
        // although the draft no longer names it.
        model.edit(ExpertEdit::Recipient(id(12).to_string()));
        assert_eq!(model.submit(id(8)), Submission::Edited);
        assert_eq!(retained_recipient(&model), Some(id(11).to_string()));
        assert_eq!(offered(&model), ["tracer_consultant", "tracer_observer"]);
        // Choosing A again and sending unchanged confirms the same command;
        // the retained request is also what a turn switch and back finds.
        model.edit(ExpertEdit::Recipient(id(11).to_string()));
        let again = sent(model.submit(id(8)));
        assert_eq!(again.command_id, first.command_id);
        // Confirmed: nothing is retained any more.
        let generation = model.generation;
        let _ = model.settle(generation, Ok(id(30)));
        assert_eq!(retained_recipient(&model), None);
        assert_eq!(offered(&model), ["tracer_consultant"]);
    }
}
