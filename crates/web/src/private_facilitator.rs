// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private AI panel: a column beside the area that any of the topic's four
//! screens opens from the context header. It holds the member's private
//! session (its question budget, its questions and the AI's answers), the
//! forms that ask, write an insight and generate a summary, and, in a group
//! apart, what the member chose to share. Everything in it is the member's
//! own until they share it from a preview; the panel never asks the server for
//! anyone else's session.
//!
//! The panel's state is the topic frame's ([`AssistantState`]): a draft, a
//! request in flight or the open panel outlives a move between the screens,
//! and a closed panel is hidden, never unmounted.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::TopicWorkbenchWire;
use ideapot_wire::{AiSessionTurnWire, AiSessionWire, ShareSelectionWire};

use crate::ai_output::{self, SharingAnswer};
use crate::assistant_forms::{
    use_assistant_forms, AskForm, AssistantForms, InsightForm, SummaryForm,
};
use crate::context_header::TopicContext;
use crate::controls::{ActionControl, ActionKind, CheckOption, EmptyState, FeedbackMessage, Tone};
use crate::form::record_anchor;
use crate::i18n::{use_text, Msg};
use crate::topic_frame::{DetailRequest, TopicFrameState};

/// How much of a claim a selected objection's line quotes.
const CLAIM_EXCERPT_CHARS: usize = 60;

/// Whether the private question inputs (the question and the mode) cannot be
/// used: another request of the panel is under way, the question budget is
/// spent, or the session is paused. With no session an input can still be
/// drafted (the draft waits for the session).
pub(crate) fn private_question_input_disabled(
    current: Option<&AiSessionWire>,
    pending: bool,
) -> bool {
    pending
        || current.is_some_and(|current| {
            current.remaining == 0 || (current.exhausted && !current.resumed)
        })
}

/// Why the question budget forbids asking now, as the panel says it: spent, or
/// paused. `None` while the session can be asked.
pub(crate) fn budget_stop(current: &AiSessionWire) -> Option<Msg> {
    if current.remaining == 0 {
        Some(Msg::BudgetExhausted)
    } else if current.exhausted && !current.resumed {
        Some(Msg::SessionPaused)
    } else {
        None
    }
}

/// The objection a question is about, named by where the member sees it: its
/// place among its claim's objections (counted from one, in the order the
/// evidence screen draws them) and the start of the claim. `None` when the
/// workbench read does not hold it (not read yet, or the objection is gone).
pub(crate) fn selected_objection_line(
    data: &TopicWorkbenchWire,
    id: Uuid,
) -> Option<(usize, String)> {
    data.claims.iter().find_map(|claim| {
        let position = claim
            .objections
            .iter()
            .position(|objection| objection.objection_id == id)?;
        let words = claim.body.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut excerpt: String = words.chars().take(CLAIM_EXCERPT_CHARS).collect();
        if words.chars().count() > CLAIM_EXCERPT_CHARS {
            excerpt.push('…');
        }
        Some((position + 1, excerpt))
    })
}

/// What a session action (opening the session, resuming it) is doing: it is
/// under way, the command id it keeps until the server confirms it, and the
/// sentence of its last failure.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SessionAction {
    pub(crate) busy: bool,
    /// The resume command's id: the same command is sent again until the
    /// server confirms it.
    pub(crate) retry: Option<String>,
    pub(crate) problem: Option<Msg>,
}

/// What the simple view would hide of the session actions: one the panel
/// keeps — opening or resuming, on its way or without a confirmed result —
/// is one unconfirmed step; the forms' and checks' stores report their own.
fn held_by_session(opening: &SessionAction, resuming: &SessionAction) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: 0,
        unconfirmed: u32::from(
            opening.busy || opening.retry.is_some() || resuming.busy || resuming.retry.is_some(),
        ),
    }
}

/// The topic frame's state of the private AI panel. The frame sends what the
/// panel asks (the session actions here, the three forms' requests through
/// their stores), so a request outlives a screen and a late answer is
/// dropped by `generation` after a refusal clears everything.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AssistantState {
    pub(crate) session: Signal<Option<AiSessionWire>>,
    /// Raised by whatever changed the session; the frame's read of the topic
    /// and its session starts again.
    pub(crate) session_revision: Signal<u64>,
    pub(crate) forms: AssistantForms,
    pub(crate) opening: Signal<SessionAction>,
    pub(crate) resuming: Signal<SessionAction>,
    /// Whether any request of the panel is under way: the forms', the breadth
    /// and depth check's and key question reviews' and the session actions',
    /// raised and lowered by one effect.
    pub(crate) pending: Signal<bool>,
    /// The breadth and depth check form and the key question reviews.
    pub(crate) checks: crate::breadth_depth::CheckForms,
    generation: Signal<u64>,
    open_session: Callback<String>,
    resume_session: Callback<()>,
}

/// The panel's state, created once per topic by the topic frame.
pub(crate) fn use_assistant_state() -> AssistantState {
    let session = use_signal(|| None::<AiSessionWire>);
    let session_revision = use_signal(|| 0_u64);
    let forms = use_assistant_forms(session_revision);
    let checks = crate::breadth_depth::use_check_forms(session_revision);
    let opening = use_signal(SessionAction::default);
    let resuming = use_signal(SessionAction::default);
    let pending = use_signal(|| false);
    let generation = use_signal(|| 0_u64);
    use_effect(move || {
        let busy = forms.busy() || checks.busy() || opening().busy || resuming().busy;
        let mut pending = pending;
        if *pending.peek() != busy {
            pending.set(busy);
        }
    });
    let open_session = use_callback(move |topic_id: String| {
        let started = *generation.peek();
        let mut opening = opening;
        opening.set(SessionAction {
            busy: true,
            ..SessionAction::default()
        });
        spawn(async move {
            let result = crate::routes::open_topic_ai_session(topic_id).await;
            if *generation.peek() != started {
                return;
            }
            match result {
                Ok(_) => {
                    opening.set(SessionAction::default());
                    let mut revision = session_revision;
                    revision += 1;
                }
                Err(_) => opening.set(SessionAction {
                    problem: Some(Msg::SessionUnavailable),
                    ..SessionAction::default()
                }),
            }
        });
    });
    let resume_session = use_callback(move |_: ()| {
        let Some(session_id) = session
            .peek()
            .as_ref()
            .map(|current| current.session_id.clone())
        else {
            return;
        };
        let started = *generation.peek();
        let command_id = resuming
            .peek()
            .retry
            .clone()
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let mut resuming = resuming;
        resuming.set(SessionAction {
            busy: true,
            retry: Some(command_id.clone()),
            problem: None,
        });
        spawn(async move {
            let result =
                crate::routes::resume_topic_ai_session(session_id, command_id.clone()).await;
            if *generation.peek() != started {
                return;
            }
            match result {
                Ok(_) => {
                    resuming.set(SessionAction::default());
                    let mut revision = session_revision;
                    revision += 1;
                }
                // The command stays: the next try confirms the same one.
                Err(_) => resuming.set(SessionAction {
                    busy: false,
                    retry: Some(command_id),
                    problem: Some(Msg::ResumeFailed),
                }),
            }
        });
    });
    // A session action the panel keeps — opening or resuming, on its way or
    // without a confirmed result — is a step the simple view would hide.
    crate::work_mode::use_held_input(move || held_by_session(&opening(), &resuming()));
    AssistantState {
        session,
        session_revision,
        forms,
        opening,
        resuming,
        pending,
        checks,
        generation,
        open_session,
        resume_session,
    }
}

impl AssistantState {
    /// Opens the member's session for the topic; the frame sends it.
    pub(crate) fn open_session(self, topic_id: String) {
        self.open_session.call(topic_id);
    }

    /// Resumes the paused session with its retained command.
    pub(crate) fn resume_session(self) {
        self.resume_session.call(());
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        let mut session = self.session;
        session.set(None);
        self.forms.reset();
        let mut opening = self.opening;
        opening.set(SessionAction::default());
        let mut resuming = self.resuming;
        resuming.set(SessionAction::default());
        self.checks.reset();
        let mut pending = self.pending;
        pending.set(false);
    }
}

/// The header's button that opens and closes the panel. It names what it
/// controls and says whether it is open; opening moves the focus to the
/// panel's heading, closing leaves it here.
#[component]
pub(crate) fn PanelToggle(context: TopicContext) -> Element {
    let t = use_text();
    let open = (context.assistant)();
    rsx! {
        ActionControl {
            id: "private-facilitator-toggle",
            stays_in_simple: true,
            label: t.get(Msg::PrivatePanelToggle).into_owned(),
            kind: ActionKind::Secondary,
            expanded: open,
            controls: "private-facilitator",
            onclick: move |_| {
                let mut flag = context.assistant;
                let opening = !*flag.peek();
                flag.set(opening);
                if opening {
                    crate::section_scroll::focus_element_when_settled("private-ai-heading");
                }
            },
        }
    }
}

/// The panel: the private head, the session, the private conversation and
/// its forms, and the sharing group. Hidden while closed, never unmounted.
#[component]
pub(crate) fn PrivateFacilitator(topic_id: String, topic_title: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let expert = frame.expert;
    let context = use_context::<TopicContext>();
    let assistant = frame.assistant;
    let open = (context.assistant)();
    let current = (assistant.session)();
    let follow = use_callback(move |target: String| {
        let mut request = frame.detail_request;
        request.set(Some(DetailRequest::new(target)));
    });
    let objection = (frame.selected_objection)().map(|id| {
        let line = frame
            .workbench
            .snapshot()
            .and_then(|snapshot| selected_objection_line(&snapshot.data, id));
        match line {
            Some((position, claim)) => Msg::SelectedObjection { position, claim },
            None => Msg::SelectedObjectionUnnamed,
        }
    });
    rsx! {
        section {
            id: "private-facilitator",
            class: "private-facilitator",
            "data-component": "private-facilitator",
            "aria-labelledby": "private-ai-heading",
            hidden: !open,
            div { class: "private-facilitator__head",
                h2 {
                    id: "private-ai-heading",
                    class: "type-heading focus-target",
                    tabindex: "-1",
                    "{t.get(Msg::PrivatePanelHeading)}"
                }
                p { class: "private-facilitator__scope type-label", "{t.get(Msg::PrivateScope)}" }
                p { class: "type-meta", "{t.get(Msg::PrivateNotAgreement)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "private-facilitator-close",
                        stays_in_simple: true,
                        label: t.get(Msg::PrivatePanelClose).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut flag = context.assistant;
                            flag.set(false);
                            crate::section_scroll::focus_element_when_settled("private-facilitator-toggle");
                        },
                    }
                }
            }
            SessionBlock { topic_id: topic_id.clone() }
            div { class: "private-facilitator__private-group",
                if let Some(current) = current.clone() {
                    if current.turns.is_empty() {
                        EmptyState { text: t.get(Msg::AskEmpty).into_owned() }
                    }
                    for (index, turn) in current.turns.iter().enumerate() {
                        QaTurn { key: "{index}", index, turn: turn.clone() }
                    }
                    // The composer of the turn that is open, a keyed one-item
                    // list: another turn's composer is another one.
                    if let Some(draft) = (expert.composing)() {
                        if expert.forms.request.slot(Uuid::parse_str(&draft.turn_id).unwrap_or_default()).on_demand.read().open {
                            for draft in [draft] {
                                crate::expert_forms::ExpertRequestComposer {
                                    key: "{draft.turn_id}",
                                    session: current.clone(),
                                    topic_title: topic_title.clone(),
                                    draft,
                                }
                            }
                        }
                    }
                    crate::expert_records::SentExpertRequests { session: current.clone() }
                }
                if let Some(objection) = objection {
                    FeedbackMessage {
                        id: "selected-objection",
                        tone: Tone::Info,
                        text: t.get(objection).into_owned(),
                    }
                    div { class: "action-row",
                        ActionControl {
                            id: "clear-selected-objection",
                            label: t.get(Msg::ClearSelectedObjection).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| {
                                let mut selected = frame.selected_objection;
                                selected.set(None);
                            },
                        }
                    }
                }
                AskForm { topic_id: topic_id.clone() }
                crate::breadth_depth::BreadthDepthChecks {
                    topic_id: topic_id.clone(),
                    onfollow: move |target| follow.call(target),
                }
                if let Some(current) = current {
                    section { class: "stack", "aria-labelledby": "insights-and-summaries-heading",
                        h3 { id: "insights-and-summaries-heading", class: "type-label",
                            "{t.get(Msg::InsightsAndSummaries)}"
                        }
                        InsightForm { topic_id: topic_id.clone() }
                        InsightList { session: current.clone() }
                        SummaryForm { topic_id: topic_id.clone() }
                        SummaryList { session: current.clone(), onfollow: move |target| follow.call(target) }
                    }
                }
            }
            crate::sharing_preview::SharingSection { topic_id: topic_id.clone() }
        }
    }
}

/// The session: not opened yet (with the way to open it), or its question
/// budget, why it is stopped and the way to resume it.
#[component]
fn SessionBlock(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let opening = (assistant.opening)();
    let resuming = (assistant.resuming)();
    let Some(current) = (assistant.session)() else {
        return rsx! {
            div { class: "stack-tight",
                p { "{t.get(Msg::SessionNotOpened)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "open-private-session",
                        label: t.get(Msg::OpenSession).into_owned(),
                        kind: ActionKind::Primary,
                        busy: opening.busy,
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        onclick: move |_| assistant.open_session(topic_id.clone()),
                    }
                }
                if let Some(problem) = opening.problem {
                    FeedbackMessage {
                        id: "open-private-session-problem",
                        tone: Tone::Error,
                        text: t.get(problem).into_owned(),
                    }
                }
            }
        };
    };
    let stop = budget_stop(&current);
    let paused = current.exhausted && !current.resumed;
    rsx! {
        div { class: "stack-tight",
            p { id: "remaining-questions",
                {t.get(Msg::RemainingQuestions { n: current.remaining }).into_owned()}
            }
            p { class: "type-meta", "{t.get(Msg::BudgetNote)}" }
            if let Some(reason) = stop.clone() {
                p { role: "status", {t.get(reason).into_owned()} }
            }
            if paused {
                div { class: "action-row",
                    ActionControl {
                        id: "resume-session",
                        label: t.get(Msg::ResumeSession).into_owned(),
                        kind: ActionKind::Secondary,
                        busy: resuming.busy,
                        busy_label: t.get(Msg::AskWorking).into_owned(),
                        blocked_reason: (current.remaining == 0).then(|| t.get(Msg::ResumeBlocked).into_owned()),
                        onclick: move |_| {
                            if (current.remaining > 0) && !resuming.busy {
                                assistant.resume_session();
                            }
                        },
                    }
                }
            }
            if let Some(problem) = resuming.problem {
                FeedbackMessage {
                    id: "resume-session-problem",
                    tone: Tone::Error,
                    text: t.get(problem).into_owned(),
                }
            }
        }
    }
}

/// A checkbox that puts one item in the member's selection for sharing; the
/// simple view hides it and keeps the selection.
#[component]
fn SelectionBox(
    id: String,
    label: String,
    value: ShareSelectionWire,
    #[props(default)] disabled: bool,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let selection = frame.sharing.selection;
    rsx! {
        crate::work_mode::WriteRegion {
            CheckOption {
                id,
                label,
                checked: !disabled && selection.read().contains(&value),
                disabled,
                onchange: move |event: FormEvent| {
                    if !disabled {
                        crate::sharing_preview::toggle(selection, value.clone(), event.checked());
                    }
                },
            }
        }
    }
}

/// The direct share of one item: its preview opens, and nothing else changes
/// (the selection stays as it is). The control keeps the focus's way back.
#[component]
fn ShareButton(
    id: String,
    label: String,
    item: ShareSelectionWire,
    from: Msg,
    #[props(default)] blocked_reason: Option<String>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    rsx! {
        ActionControl {
            id: id.clone(),
            label,
            kind: ActionKind::Secondary,
            blocked_reason,
            onclick: move |_| {
                sharing
                    .open_item(
                        item.clone(),
                        crate::sharing_preview::ShareOrigin {
                            focus_return: id.clone(),
                            from: from.clone(),
                        },
                    );
            },
        }
    }
}

/// One question and the AI's answer: private, with its sharing actions. The
/// turn is an `article`, the one kind of article the panel has; its id is the
/// turn's anchor, never the turn's own identifier.
#[component]
fn QaTurn(index: usize, turn: AiSessionTurnWire) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let n = index + 1;
    let turn_id = Uuid::parse_str(&turn.turn_id).ok();
    let session_id =
        (assistant.session)().and_then(|current| Uuid::parse_str(&current.session_id).ok());
    let anchor = turn_id.map_or_else(|| format!("qa-position-{n}"), |id| record_anchor("qa", &id));
    let historical = !turn.answer.stale.is_empty();
    let follow = use_callback(move |target: String| {
        let mut request = frame.detail_request;
        request.set(Some(DetailRequest::new(target)));
    });
    rsx! {
        article { id: "{anchor}", class: "qa-turn focus-target", tabindex: "-1",
            span { class: "private-mark", "{t.get(Msg::PrivateMark)}" }
            h3 { "{t.get(Msg::YourQuestion)}" }
            p { class: "pre-wrap", "{turn.question}" }
            h3 { "{t.get(Msg::PrivateAiResponse)}" }
            if let Some(mode) = turn.facilitation_mode.as_deref().and_then(ai_output::facilitation_mode) {
                p { class: "type-meta",
                    {t.get(Msg::FacilitationModeLine { label: t.get(mode).into_owned() }).into_owned()}
                }
            }
            SharingAnswer { answer: turn.answer.clone(), onfollow: move |target| follow.call(target) }
            div { class: "action-row",
                if let (Some(session_id), Some(turn_id)) = (session_id, turn_id) {
                    SelectionBox {
                        id: "select-qa-{n}",
                        label: t.get(Msg::SelectQaForSharing { n }).into_owned(),
                        value: ShareSelectionWire::Turn { session_id, turn_id },
                        disabled: historical,
                    }
                    ShareButton {
                        id: "share-{anchor}",
                        label: t.get(Msg::ShareQa { n }).into_owned(),
                        item: ShareSelectionWire::Turn { session_id, turn_id },
                        from: Msg::PreviewFromQuestions,
                        blocked_reason: historical.then(|| t.get(Msg::ShareHistoricalBlocked).into_owned()),
                    }
                }
                crate::expert_forms::ExpertOpener { index, turn: turn.clone() }
            }
        }
    }
}

/// The member's own insights, as a numbered list.
#[component]
fn InsightList(session: AiSessionWire) -> Element {
    let t = use_text();
    let current = session;
    let session_id = Uuid::parse_str(&current.session_id).ok();
    rsx! {
        if current.insights.is_empty() {
            EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
        } else {
            ol { class: "item-list",
                for (index, item) in current.insights.iter().enumerate() {
                    {
                        let n = index + 1;
                        let insight_id = Uuid::parse_str(&item.insight_id).ok();
                        let anchor = insight_id.map_or_else(
                            || format!("insight-position-{n}"),
                            |id| record_anchor("insight", &id),
                        );
                        rsx! {
                            li { key: "{index}", id: "{anchor}", class: "item stack-tight focus-target", tabindex: "-1",
                                span { class: "private-mark", "{t.get(Msg::PrivateMark)}" }
                                h4 { {t.get(Msg::InsightItem { n }).into_owned()} }
                                p { class: "pre-wrap", "{item.body}" }
                                div { class: "action-row",
                                    if let (Some(session_id), Some(insight_id)) = (session_id, insight_id) {
                                        SelectionBox {
                                            id: "select-insight-{n}",
                                            label: t.get(Msg::SelectInsight { n }).into_owned(),
                                            value: ShareSelectionWire::Insight { session_id, insight_id },
                                        }
                                        ShareButton {
                                            id: "share-{anchor}",
                                            label: t.get(Msg::ShareInsight { n }).into_owned(),
                                            item: ShareSelectionWire::Insight { session_id, insight_id },
                                            from: Msg::PreviewFromInsights,
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The member's own summaries, as a numbered list.
#[component]
fn SummaryList(session: AiSessionWire, onfollow: EventHandler<String>) -> Element {
    let t = use_text();
    let session_id = Uuid::parse_str(&session.session_id).ok();
    rsx! {
        if session.summaries.is_empty() {
            EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
        } else {
            ol { class: "item-list",
                for (index, summary) in session.summaries.iter().enumerate() {
                    {
                        let n = index + 1;
                        let summary_id = Uuid::parse_str(&summary.summary_id).ok();
                        let anchor = summary_id.map_or_else(
                            || format!("summary-position-{n}"),
                            |id| record_anchor("summary", &id),
                        );
                        rsx! {
                            li { key: "{index}", id: "{anchor}", class: "item stack-tight focus-target", tabindex: "-1",
                                span { class: "private-mark", "{t.get(Msg::PrivateMark)}" }
                                h4 { {t.get(Msg::SummaryItem { n }).into_owned()} }
                                if summary.available {
                                    if let Some(answer) = &summary.answer {
                                        SharingAnswer { answer: answer.clone(), onfollow }
                                    }
                                    h5 { "{t.get(Msg::InputsUsed)}" }
                                    for (input_index, input) in summary.inputs.iter().enumerate() {
                                        p { key: "{input_index}", "{input}" }
                                    }
                                    div { class: "action-row",
                                        if let (Some(session_id), Some(summary_id)) = (session_id, summary_id) {
                                            SelectionBox {
                                                id: "select-summary-{n}",
                                                label: t.get(Msg::SelectSummary { n }).into_owned(),
                                                value: ShareSelectionWire::Summary { session_id, summary_id },
                                                disabled: !summary.stale.is_empty(),
                                            }
                                            ShareButton {
                                                id: "share-{anchor}",
                                                label: t.get(Msg::ShareSummary { n }).into_owned(),
                                                item: ShareSelectionWire::Summary { session_id, summary_id },
                                                from: Msg::PreviewFromInsights,
                                                blocked_reason: (!summary.stale.is_empty()).then(|| t.get(Msg::ShareHistoricalBlocked).into_owned()),
                                            }
                                        }
                                    }
                                } else {
                                    p { "{t.get(Msg::SummaryUnavailable)}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::context_header::{ContentView, TopicContext};
    use crate::form::tests::{fixtures, session_read};
    use crate::test_support::has_uuid;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[derive(Clone, Copy)]
    struct PendingProbe {
        busy: Signal<bool>,
    }

    #[component]
    fn PendingHarness() -> Element {
        let probe = use_context::<PendingProbe>();
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let mut model = frame.assistant.checks.breadth.slot(Uuid::nil()).model;
        use_effect(move || {
            let busy = (probe.busy)();
            model.write().retry.pending = busy;
        });
        let pending = (frame.assistant.pending)();
        rsx! { p { "pending={pending}" } }
    }

    async fn settled(dom: &mut VirtualDom) -> String {
        for _ in 0..8 {
            tokio::select! {
                biased;
                () = dom.wait_for_work() => {}
                () = tokio::task::yield_now() => {}
            }
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dioxus_ssr::render(dom)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_panel_is_pending_while_a_check_runs() {
        let mut dom = VirtualDom::new(PendingHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || PendingProbe {
            busy: Signal::new(false),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            #[cfg(feature = "web")]
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        let context = dom.in_scope(ScopeId::ROOT, || TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(true),
        });
        dom.provide_root_context(context);
        dom.rebuild_in_place();
        // Positive control: with no check running the panel is not pending.
        assert!(settled(&mut dom).await.contains("pending=false"));
        // The check form is under way: the panel is pending, by the one effect.
        dom.in_runtime(|| {
            let mut busy = probe.busy;
            busy.set(true);
        });
        assert!(settled(&mut dom).await.contains("pending=true"));
        // It settles: the flag goes down.
        dom.in_runtime(|| {
            let mut busy = probe.busy;
            busy.set(false);
        });
        assert!(settled(&mut dom).await.contains("pending=false"));
    }

    #[test]
    fn drafts_allow_pre_session_selection_but_lock_on_exhaustion_and_pause_until_eligible() {
        assert!(!private_question_input_disabled(None, false));
        assert!(private_question_input_disabled(None, true));
        let mut session = AiSessionWire {
            session_id: "session".into(),
            topic_id: "topic".into(),
            question_limit: 10,
            questions_used: 9,
            remaining: 1,
            exhausted: false,
            resumed: false,
            turns: vec![],
            insights: vec![],
            summaries: vec![],
            breadth_depth_checks: vec![],
            wording_clarifications: vec![],
        };
        assert!(!private_question_input_disabled(Some(&session), false));
        assert!(private_question_input_disabled(Some(&session), true));
        session.questions_used = 10;
        session.remaining = 0;
        session.exhausted = true;
        assert!(private_question_input_disabled(Some(&session), false));
        session.resumed = true;
        assert!(private_question_input_disabled(Some(&session), false));
        session.question_limit = 11;
        session.remaining = 1;
        session.resumed = false;
        assert!(private_question_input_disabled(Some(&session), false));
        session.resumed = true;
        assert!(!private_question_input_disabled(Some(&session), false));
    }

    #[derive(Clone, PartialEq)]
    struct PanelProps {
        session: Option<AiSessionWire>,
        open: bool,
        /// A question typed before the render.
        draft: String,
        objection: Option<Uuid>,
        data: TopicWorkbenchWire,
    }

    fn panel_props(session: Option<AiSessionWire>) -> PanelProps {
        PanelProps {
            session,
            open: true,
            draft: String::new(),
            objection: None,
            data: fixtures::topic_data(vec![]),
        }
    }

    #[component]
    fn Panel(props: PanelProps) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            #[cfg(feature = "web")]
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(props.open),
        });
        let frame = crate::test_support::provide_frame(&props.data);
        use_hook(|| {
            let mut session = frame.assistant.session;
            session.set(props.session.clone());
            let mut selected = frame.selected_objection;
            selected.set(props.objection);
            let mut ask = frame.assistant.forms.ask.slot(Uuid::nil()).model;
            ask.write().draft.question = props.draft.clone();
        });
        rsx! {
            PrivateFacilitator {
                topic_id: id(7).to_string(),
                topic_title: "Pilot".to_owned(),
            }
        }
    }

    fn render(props: PanelProps) -> String {
        let mut vdom = VirtualDom::new_with_props(Panel, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_share_selection_is_hidden_in_the_simple_view() {
        use crate::work_mode::WorkMode;
        for mode in [WorkMode::Full, WorkMode::Simple] {
            let mut dom = VirtualDom::new_with_props(Panel, panel_props(Some(session_read())));
            crate::test_support::provide_mode_root(&mut dom, mode);
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            let at = html
                .find("id=\"select-qa-1\"")
                .unwrap_or_else(|| panic!("{html}"));
            let parent = &html[..at];
            let region = &parent[parent
                .rfind("class=\"write-region\"")
                .expect("selection write region")..];
            assert_eq!(
                region.contains("data-work-mode-hidden=\"true\""),
                mode == WorkMode::Simple,
                "{region}"
            );
            assert!(html.contains("type=\"checkbox\""), "{html}");
        }
    }

    /// The opening tag of the element with `id`.
    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
    }

    fn exhausted(resumed: bool, remaining: u32) -> AiSessionWire {
        AiSessionWire {
            remaining,
            exhausted: true,
            resumed,
            ..session_read()
        }
    }

    #[test]
    fn the_closed_panel_is_hidden_and_keeps_its_contents_mounted() {
        let mut closed = panel_props(Some(session_read()));
        closed.open = false;
        closed.draft = "A question typed earlier".into();
        let html = render(closed.clone());
        assert!(
            tag(&html, "private-facilitator").contains("hidden=true"),
            "{html}"
        );
        // Mounted: the draft is still in the page.
        assert!(html.contains("A question typed earlier"), "{html}");
        // Positive control: the open panel is not hidden.
        let mut open = closed;
        open.open = true;
        let html = render(open);
        assert!(
            !tag(&html, "private-facilitator").contains("hidden"),
            "{html}"
        );
    }

    #[test]
    fn the_panel_says_private_at_its_head_and_beside_each_turn_and_input() {
        let html = render(panel_props(Some(session_read())));
        assert!(
            html.contains("Private — only you and the AI see this until you choose to share it."),
            "{html}"
        );
        assert!(
            html.contains("This conversation is private to you. AI responses do not represent agreement or shared decisions."),
            "{html}"
        );
        // A mark in the turn, one by the question input, one on the insight
        // and one on the summary.
        let turn = html.find("<article").unwrap();
        let turn_end = html[turn..].find("</article>").unwrap() + turn;
        assert!(
            html[turn..turn_end].contains("class=\"private-mark\">Private</span>"),
            "{html}"
        );
        let question = html.find("id=\"private-ai-question\"").unwrap();
        let before_question = &html[turn_end..question];
        assert!(
            before_question.contains("class=\"private-mark\">Private</span>"),
            "{html}"
        );
        assert!(
            html.matches("class=\"private-mark\"").count() >= 4,
            "{html}"
        );
    }

    #[test]
    fn the_budget_line_stands_alone_with_its_note() {
        let mut session = session_read();
        session.remaining = 3;
        let html = render(panel_props(Some(session)));
        assert!(
            html.contains("<p id=\"remaining-questions\">Remaining questions: 3</p>"),
            "{html}"
        );
        assert!(
            html.contains("it is never renewed automatically."),
            "{html}"
        );
        // Without a session there is no budget to state.
        let html = render(panel_props(None));
        assert!(!html.contains("Remaining questions"), "{html}");
        assert!(
            html.contains("A private AI session has not been opened for this topic."),
            "{html}"
        );
        assert!(html.contains(">Open private session</button>"), "{html}");
    }

    #[test]
    fn an_exhausted_session_disables_inputs_and_blocks_asking_with_its_reason() {
        let html = render(panel_props(Some(exhausted(false, 0))));
        assert!(
            html.contains("Question budget exhausted. Unresolved questions remain."),
            "{html}"
        );
        assert!(
            tag(&html, "private-ai-question").contains("disabled=true"),
            "{html}"
        );
        assert!(
            tag(&html, "ask-ai-purpose").contains("disabled=true"),
            "{html}"
        );
        let submit = tag(&html, "ask-ai-submit");
        assert!(submit.contains("aria-disabled=\"true\""), "{html}");
        assert!(
            submit.contains("aria-describedby=\"ask-ai-submit-reason\""),
            "{html}"
        );
        assert!(
            html.contains("<p id=\"ask-ai-submit-reason\" class=\"action-reason\">Question budget exhausted. Unresolved questions remain.</p>"),
            "{html}"
        );
        // Positive control: a session with questions left can be asked.
        let html = render(panel_props(Some(session_read())));
        assert!(
            !tag(&html, "private-ai-question").contains("disabled"),
            "{html}"
        );
        assert!(
            !tag(&html, "ask-ai-submit").contains("aria-disabled"),
            "{html}"
        );
        // And before the session is opened the draft is allowed, the ask is not.
        let html = render(panel_props(None));
        assert!(
            !tag(&html, "private-ai-question").contains("disabled"),
            "{html}"
        );
        assert!(html.contains("Open your private session to ask."), "{html}");
        assert!(
            tag(&html, "ask-ai-submit").contains("aria-disabled=\"true\""),
            "{html}"
        );
    }

    #[test]
    fn resume_is_blocked_until_a_new_limit_is_set() {
        // Spent and paused: nothing to resume with yet.
        let html = render(panel_props(Some(exhausted(false, 0))));
        let resume = tag(&html, "resume-session");
        assert!(resume.contains("aria-disabled=\"true\""), "{html}");
        assert!(
            html.contains(
                "A new question limit has not been set yet. Ask an administrator to raise it."
            ),
            "{html}"
        );
        // An administrator raised the limit: paused, and it can resume.
        let html = render(panel_props(Some(exhausted(false, 4))));
        assert!(
            html.contains("The session is paused. Resume to continue asking questions."),
            "{html}"
        );
        assert!(
            !tag(&html, "resume-session").contains("aria-disabled"),
            "{html}"
        );
        assert!(
            !html.contains("A new question limit has not been set yet."),
            "{html}"
        );
        // A session that is not stopped has nothing to resume.
        let html = render(panel_props(Some(session_read())));
        assert!(!html.contains("resume-session"), "{html}");
    }

    #[test]
    fn turns_are_the_only_articles_in_the_panel() {
        let session = session_read();
        let html = render(panel_props(Some(session.clone())));
        // One turn, one insight, one summary: one article.
        assert_eq!(html.matches("<article").count(), 1, "{html}");
        assert_eq!(html.matches("<li ").count(), 2, "{html}");
        // Positive control: a second turn is a second article.
        let mut two = session;
        let again = two.turns[0].clone();
        two.turns.push(ideapot_wire::AiSessionTurnWire {
            turn_id: id(40).to_string(),
            ..again
        });
        let html = render(panel_props(Some(two)));
        assert_eq!(html.matches("<article").count(), 2, "{html}");
    }

    #[test]
    fn a_stale_turn_cannot_be_selected_or_shared() {
        let mut session = session_read();
        session.turns[0].answer.stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        let html = render(panel_props(Some(session)));
        assert!(
            tag(&html, "select-qa-1").contains("disabled=true"),
            "{html}"
        );
        // The direct share is held back with its reason, described by it.
        let share = tag(&html, "share-qa-000000000004");
        assert!(share.contains("aria-disabled=\"true\""), "{share}");
        assert!(
            share.contains("aria-describedby=\"share-qa-000000000004-reason\""),
            "{share}"
        );
        assert!(
            html.contains(
                "Historical content cannot be shared. Ask again or generate a new summary."
            ),
            "{html}"
        );
        // Positive control: a current turn can be selected and shared.
        let html = render(panel_props(Some(session_read())));
        assert!(!tag(&html, "select-qa-1").contains("disabled"), "{html}");
        assert!(
            !tag(&html, "share-qa-000000000004").contains("aria-disabled"),
            "{html}"
        );
        assert!(html.contains(">Share Q&#38;A 1</button>"), "{html}");
    }

    #[test]
    fn insights_and_summaries_are_list_items_with_share_actions() {
        let html = render(panel_props(Some(session_read())));
        // List items, in numbered lists, with the anchors of their ids.
        assert!(html.contains("<li id=\"insight-000000000005\""), "{html}");
        assert!(html.contains("<li id=\"summary-000000000006\""), "{html}");
        assert_eq!(html.matches("<ol class=\"item-list\"").count(), 2, "{html}");
        for text in [
            ">Insight 1</h4>",
            ">AI summary 1</h4>",
            ">Inputs used</h5>",
            ">Share insight 1</button>",
            ">Share summary 1</button>",
            "Select insight 1 for sharing",
            "Select summary 1 for sharing",
            ">Write a private insight</button>",
            ">Generate a summary</button>",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for id in ["share-insight-000000000005", "share-summary-000000000006"] {
            assert!(!tag(&html, id).contains("aria-disabled"), "{id}: {html}");
        }
        // A summary that became history cannot be selected or shared.
        let mut stale = session_read();
        stale.summaries[0].stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        let html = render(panel_props(Some(stale)));
        assert!(
            tag(&html, "select-summary-1").contains("disabled=true"),
            "{html}"
        );
        assert!(
            tag(&html, "share-summary-000000000006").contains("aria-disabled=\"true\""),
            "{html}"
        );
        // One the member can no longer read says so and has no actions.
        let mut gone = session_read();
        gone.summaries[0].available = false;
        let html = render(panel_props(Some(gone)));
        assert!(
            html.contains(
                "This summary is unavailable because you can no longer access one of its inputs."
            ),
            "{html}"
        );
        assert!(!html.contains("select-summary-1"), "{html}");
        assert!(!html.contains("share-summary-"), "{html}");
        // Without a session there are no forms and no lists.
        let html = render(panel_props(None));
        assert!(!html.contains("Write a private insight"), "{html}");
        assert!(!html.contains("<ol"), "{html}");
    }

    #[test]
    fn the_panel_never_carries_a_record_identifier() {
        let session = session_read();
        let html = render(panel_props(Some(session.clone())));
        assert!(!has_uuid(&html), "{html}");
        for record in [
            session.session_id.clone(),
            session.turns[0].turn_id.clone(),
            session.insights[0].insight_id.clone(),
            session.summaries[0].summary_id.clone(),
        ] {
            assert!(!html.contains(&record), "{record}: {html}");
        }
        // Positive control: the check finds one when one is drawn.
        assert!(has_uuid(&format!(
            "<p id=\"{}\">",
            session.turns[0].turn_id
        )));
        // The anchors are there instead: a position and the id's tail.
        assert!(html.contains("id=\"qa-000000000004\""), "{html}");
        assert!(html.contains("id=\"insight-000000000005\""), "{html}");
        assert!(html.contains("id=\"summary-000000000006\""), "{html}");
    }

    fn claim_with_objections(body: &str, count: u128) -> ideapot_wire::workbench::ClaimWire {
        let mut claim = fixtures::claim(1, 1);
        claim.body = body.into();
        claim.objections = (0..count)
            .map(|index| fixtures::objection(11 + index, 1))
            .collect();
        claim
    }

    #[test]
    fn the_selected_objection_is_named_by_its_position_and_claim() {
        let data = fixtures::topic_data(vec![claim_with_objections("Ship it   on\nTuesday", 3)]);
        // Counted from one in the order the claim lists them.
        assert_eq!(
            selected_objection_line(&data, id(11)),
            Some((1, "Ship it on Tuesday".into()))
        );
        assert_eq!(
            selected_objection_line(&data, id(12)),
            Some((2, "Ship it on Tuesday".into()))
        );
        assert_eq!(
            selected_objection_line(&data, id(13)),
            Some((3, "Ship it on Tuesday".into()))
        );
        // A long claim is cut at sixty characters.
        let long = "word ".repeat(30);
        let data = fixtures::topic_data(vec![claim_with_objections(&long, 3)]);
        let (position, excerpt) = selected_objection_line(&data, id(12)).unwrap();
        assert_eq!(position, 2);
        assert!(excerpt.ends_with('…'), "{excerpt}");
        assert_eq!(excerpt.chars().count(), CLAIM_EXCERPT_CHARS + 1);
        // An objection the read does not hold has no name.
        assert_eq!(selected_objection_line(&data, id(99)), None);
        // On the panel.
        let mut props = panel_props(Some(session_read()));
        props.data = fixtures::topic_data(vec![claim_with_objections("Ship it", 3)]);
        props.objection = Some(id(12));
        let html = render(props.clone());
        assert!(
            html.contains(">Selected objection: objection 2 on “Ship it”</span>"),
            "{html}"
        );
        assert!(!has_uuid(&html), "{html}");
        assert!(
            html.contains(">Clear selected objection</button>"),
            "{html}"
        );
        // Not in the read: the short sentence.
        props.objection = Some(id(99));
        let html = render(props.clone());
        assert!(html.contains(">Selected objection</span>"), "{html}");
        assert!(!html.contains("Selected objection: objection"), "{html}");
        // Positive control: no selection, no line.
        props.objection = None;
        let html = render(props);
        assert!(!html.contains("Selected objection"), "{html}");
    }

    #[test]
    fn a_session_action_the_panel_keeps_is_one_unconfirmed_step() {
        use crate::work_mode::Held;
        let step = Held {
            unsent: 0,
            unconfirmed: 1,
        };
        assert_eq!(
            held_by_session(&SessionAction::default(), &SessionAction::default()),
            Held::default()
        );
        let on_way = SessionAction {
            busy: true,
            ..SessionAction::default()
        };
        let unknown = SessionAction {
            retry: Some("command-1".into()),
            ..SessionAction::default()
        };
        assert_eq!(held_by_session(&on_way, &SessionAction::default()), step);
        assert_eq!(held_by_session(&SessionAction::default(), &unknown), step);
        // Still one step, not two, when both actions are kept.
        assert_eq!(held_by_session(&on_way, &unknown), step);
        // A definite failure keeps nothing.
        let refused = SessionAction {
            problem: Some(Msg::SessionUnavailable),
            ..SessionAction::default()
        };
        assert_eq!(
            held_by_session(&refused, &SessionAction::default()),
            Held::default()
        );
    }
}
