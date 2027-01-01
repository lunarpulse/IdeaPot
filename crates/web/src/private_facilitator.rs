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
    use_assistant_forms, AskCtx, AskForm, AskSpec, AssistantForms, InsightForm, SummaryForm,
};
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::form::{record_anchor, FormHandle};
use crate::i18n::{use_text, Msg};
use crate::sharing_preview::{PreviewPlace, ShareOrigin, SharingOutcome, SharingPreview};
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

/// What follows a session opened for a question: the question form, which is
/// submitted again with the opened session, and the objection the question
/// was about when it was asked.
#[derive(Clone)]
pub(crate) struct AskAfterOpen {
    pub(crate) form: FormHandle<AskSpec>,
    pub(crate) objection: Option<Uuid>,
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
    /// The claim draft request and the sources chosen for it.
    pub(crate) claim_drafts: crate::claim_drafts::ClaimDraftState,
    /// The owner's automatic question requests and the answer being typed.
    pub(crate) automatic: crate::automatic_questions::AutomaticState,
    generation: Signal<u64>,
    open_session: Callback<(String, Option<AskAfterOpen>)>,
    resume_session: Callback<()>,
}

/// The panel's state, created once per topic by the topic frame.
pub(crate) fn use_assistant_state() -> AssistantState {
    let session = use_signal(|| None::<AiSessionWire>);
    let session_revision = use_signal(|| 0_u64);
    let forms = use_assistant_forms(session_revision);
    let checks = crate::breadth_depth::use_check_forms(session_revision);
    let claim_drafts = crate::claim_drafts::use_claim_draft_state(session);
    let automatic = crate::automatic_questions::use_automatic_state(session, session_revision);
    let opening = use_signal(SessionAction::default);
    let resuming = use_signal(SessionAction::default);
    let pending = use_signal(|| false);
    let generation = use_signal(|| 0_u64);
    use_effect(move || {
        let busy = forms.busy()
            || checks.busy()
            || claim_drafts.busy()
            || automatic.busy()
            || opening().busy
            || resuming().busy;
        let mut pending = pending;
        if *pending.peek() != busy {
            pending.set(busy);
        }
    });
    // Opening is idempotent (the member's one session of the topic). Opened
    // for a question, the same question form is submitted with the session
    // the server answered with, and a failure is said in that form (nothing
    // is asked); opened from the panel's tools, a failure is said there.
    let open_session = use_callback(move |(topic_id, then): (String, Option<AskAfterOpen>)| {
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
            match (result, then) {
                (Ok(opened), then) => {
                    opening.set(SessionAction::default());
                    let mut revision = session_revision;
                    revision += 1;
                    if let Some(then) = then {
                        then.form.submit(&AskCtx {
                            session_id: opened.session_id,
                            objection: then.objection,
                        });
                    }
                }
                (Err(error), Some(then)) => {
                    opening.set(SessionAction::default());
                    let mut model = then.form.slot.model;
                    crate::assistant_forms::session_not_opened(
                        &mut model.write(),
                        crate::assistant_forms::not_opened_message(&error),
                    );
                }
                (Err(error), None) => opening.set(SessionAction {
                    problem: Some(crate::assistant_forms::not_opened_message(&error)),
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
        claim_drafts,
        automatic,
        generation,
        open_session,
        resume_session,
    }
}

impl AssistantState {
    /// Opens the member's session for the topic; the frame sends it.
    pub(crate) fn open_session(self, topic_id: String) {
        self.open_session.call((topic_id, None));
    }

    /// Opens the session for the question the member asked, then submits
    /// the same question form with it (see [`AskAfterOpen`]).
    pub(crate) fn open_session_and_ask(self, topic_id: String, then: AskAfterOpen) {
        self.open_session.call((topic_id, Some(then)));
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
        self.claim_drafts.reset();
        self.automatic.reset();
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

/// The panel: the private head, the question form right below it, the
/// session's budget right after `Ask privately` (so the ask fits the panel's
/// visible height for a returning member too; while the budget stops asking,
/// its stop and the way to resume are inside the form, right after the
/// ask), the private conversation and its records, the less frequent
/// private tools behind one closed disclosure, and the sharing group.
/// Hidden while closed, never unmounted; closing it closes a preview opened
/// in it ([`crate::sharing_preview::SharingState::panel_closed`]).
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
    // A preview opened in the panel would be hidden with it, and so would
    // what a share from it says.
    let sharing = frame.sharing;
    use_effect(move || {
        if !(context.assistant)() {
            sharing.panel_closed();
        }
    });
    let stopped = current
        .as_ref()
        .is_some_and(|current| budget_stop(current).is_some());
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
            div { class: "private-facilitator__private-group",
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
                AskForm {
                    topic_id: topic_id.clone(),
                    after_ask: stopped.then(|| rsx! { SessionBlock {} }),
                }
                if !stopped {
                    SessionBlock {}
                }
                if let Some(current) = current {
                    if current.turns.is_empty() {
                        EmptyState { text: t.get(Msg::AskEmpty).into_owned() }
                    }
                    for (index, turn) in current.turns.iter().enumerate() {
                        QaTurn { key: "{index}", index, turn: turn.clone(), topic_id: topic_id.clone() }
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
                    crate::breadth_depth::BreadthDepthResults {
                        session: current.clone(),
                        onfollow: move |target| follow.call(target),
                    }
                    section { class: "stack", "aria-labelledby": "insights-and-summaries-heading",
                        h3 { id: "insights-and-summaries-heading", class: "type-label",
                            "{t.get(Msg::InsightsAndSummaries)}"
                        }
                        InsightList { session: current.clone(), topic_id: topic_id.clone() }
                        SummaryList {
                            session: current.clone(),
                            topic_id: topic_id.clone(),
                            onfollow: move |target| follow.call(target),
                        }
                    }
                }
                crate::claim_drafts::ClaimDrafts { topic_id: topic_id.clone() }
                crate::automatic_questions::AutomaticQuestions { topic_id: topic_id.clone() }
                DetailDisclosure {
                    id: "private-tools",
                    summary: t.get(Msg::MoreTools).into_owned(),
                    PrivateTools { topic_id: topic_id.clone() }
                }
            }
            crate::sharing_preview::SharingSection { topic_id: topic_id.clone() }
        }
    }
}

/// The panel's less frequent private tools, behind `More private tools`:
/// without a session the way to open it (the first question opens it too);
/// with one the way to make a breadth and depth check (its results are with
/// the panel's records), a private insight and a summary to share, each
/// opened in place.
#[component]
fn PrivateTools(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let opening = (assistant.opening)();
    if (assistant.session)().is_none() {
        return rsx! {
            div { class: "stack-tight",
                p { "{t.get(Msg::SessionNotOpened)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "open-private-session",
                        label: t.get(Msg::OpenSession).into_owned(),
                        kind: ActionKind::Secondary,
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
    }
    rsx! {
        crate::breadth_depth::BreadthDepthChecks { topic_id: topic_id.clone() }
        InsightForm { topic_id: topic_id.clone() }
        SummaryForm { topic_id: topic_id.clone() }
    }
}

/// The session's question budget, why it is stopped and the way to resume
/// it; nothing before the session is opened.
#[component]
fn SessionBlock() -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let assistant = frame.assistant;
    let resuming = (assistant.resuming)();
    let Some(current) = (assistant.session)() else {
        return rsx! {};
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

/// The share of one item: its preview opens right below this button, in the
/// item, and is of that item alone until the member adds others there. The
/// control keeps the focus's way back.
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
                        PreviewPlace::Panel,
                        ShareOrigin {
                            item: item.clone(),
                            focus_return: id.clone(),
                            from: from.clone(),
                        },
                    );
            },
        }
    }
}

/// One question and the AI's answer: private, with its share action and,
/// below it, the preview it opened. The turn is an `article`, the one kind
/// of article the panel has; its id is the turn's anchor, never the turn's
/// own identifier.
#[component]
fn QaTurn(index: usize, turn: AiSessionTurnWire, topic_id: String) -> Element {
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
            SharingOutcome { place: PreviewPlace::Panel, opener: "share-{anchor}" }
            SharingPreview { topic_id, place: PreviewPlace::Panel, opener: "share-{anchor}" }
        }
    }
}

/// The member's own insights, as a numbered list, each with its share action
/// and the preview it opened.
#[component]
fn InsightList(session: AiSessionWire, topic_id: String) -> Element {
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
                                        ShareButton {
                                            id: "share-{anchor}",
                                            label: t.get(Msg::ShareInsight { n }).into_owned(),
                                            item: ShareSelectionWire::Insight { session_id, insight_id },
                                            from: Msg::PreviewFromInsights,
                                        }
                                    }
                                }
                                SharingOutcome { place: PreviewPlace::Panel, opener: "share-{anchor}" }
                                SharingPreview {
                                    topic_id: topic_id.clone(),
                                    place: PreviewPlace::Panel,
                                    opener: "share-{anchor}",
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The member's own summaries, as a numbered list, each with its share
/// action and the preview it opened.
#[component]
fn SummaryList(
    session: AiSessionWire,
    topic_id: String,
    onfollow: EventHandler<String>,
) -> Element {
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
                                            ShareButton {
                                                id: "share-{anchor}",
                                                label: t.get(Msg::ShareSummary { n }).into_owned(),
                                                item: ShareSelectionWire::Summary { session_id, summary_id },
                                                from: Msg::PreviewFromInsights,
                                                blocked_reason: (!summary.stale.is_empty()).then(|| t.get(Msg::ShareHistoricalBlocked).into_owned()),
                                            }
                                        }
                                    }
                                    SharingPreview {
                                        topic_id: topic_id.clone(),
                                        place: PreviewPlace::Panel,
                                        opener: "share-{anchor}",
                                    }
                                } else {
                                    p { "{t.get(Msg::SummaryUnavailable)}" }
                                }
                                // Also when the summary can no longer be
                                // read: its preview closed and says so here.
                                SharingOutcome { place: PreviewPlace::Panel, opener: "share-{anchor}" }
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
            claim_drafts: vec![],
            automatic_runs: vec![],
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
        /// The question form's status line before the render.
        ask_status: Option<crate::form::FormStatus>,
        /// A preview opened before the render.
        preview: Option<(PreviewPlace, ShareOrigin)>,
        /// What the last share said before the render, and the share button
        /// it was sent from (none: a material's).
        outcome: Option<(crate::controls::Tone, Msg, Option<String>)>,
    }

    fn panel_props(session: Option<AiSessionWire>) -> PanelProps {
        PanelProps {
            session,
            open: true,
            draft: String::new(),
            objection: None,
            data: fixtures::topic_data(vec![]),
            ask_status: None,
            preview: None,
            outcome: None,
        }
    }

    /// The share of the first turn, the insight or the summary of
    /// `session_read`, or of material 9, as its button opens it.
    fn opened_from(item: &str) -> (PreviewPlace, ShareOrigin) {
        let session_id = id(7);
        let (place, item, focus_return, from) = match item {
            "qa" => (
                PreviewPlace::Panel,
                ShareSelectionWire::Turn {
                    session_id,
                    turn_id: id(4),
                },
                "share-qa-000000000004",
                Msg::PreviewFromQuestions,
            ),
            "insight" => (
                PreviewPlace::Panel,
                ShareSelectionWire::Insight {
                    session_id,
                    insight_id: id(5),
                },
                "share-insight-000000000005",
                Msg::PreviewFromInsights,
            ),
            "summary" => (
                PreviewPlace::Panel,
                ShareSelectionWire::Summary {
                    session_id,
                    summary_id: id(6),
                },
                "share-summary-000000000006",
                Msg::PreviewFromInsights,
            ),
            _ => (
                PreviewPlace::Column,
                ShareSelectionWire::Material { material_id: id(9) },
                "share-material-000000000009",
                Msg::PreviewFromMaterial {
                    title: "Prep".into(),
                },
            ),
        };
        (
            place,
            ShareOrigin {
                item,
                focus_return: focus_return.to_owned(),
                from,
            },
        )
    }

    #[component]
    fn Panel(props: PanelProps) -> Element {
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
        let frame = crate::test_support::provide_frame(&props.data);
        use_hook(|| {
            let mut session = frame.assistant.session;
            session.set(props.session.clone());
            let mut selected = frame.selected_objection;
            selected.set(props.objection);
            let mut ask = frame.assistant.forms.ask.slot(Uuid::nil()).model;
            ask.write().draft.question = props.draft.clone();
            ask.write().status = props.ask_status.clone();
            if let Some((place, origin)) = props.preview.clone() {
                frame.sharing.open_item(place, origin);
            }
            if let Some((tone, message, at)) = props.outcome.clone() {
                let mut outcome = frame.sharing.outcome;
                outcome.set(Some((tone, message)));
                let mut outcome_at = frame.sharing.outcome_at;
                outcome_at.set(at);
            }
        });
        // The head of the area's column, as the topic frame draws it.
        rsx! {
            div { class: "screen-column",
                SharingPreview { topic_id: id(7).to_string(), place: PreviewPlace::Column }
                SharingOutcome { place: PreviewPlace::Column }
            }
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
            // What the member chooses to share is in the preview opened in
            // the panel, which the simple view hides (mounted).
            let mut props = panel_props(Some(session_read()));
            props.preview = Some(opened_from("qa"));
            let mut dom = VirtualDom::new_with_props(Panel, props);
            crate::test_support::provide_mode_root(&mut dom, mode);
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            let at = html
                .find("id=\"sharing-preview\"")
                .unwrap_or_else(|| panic!("{html}"));
            let parent = &html[..at];
            let region = &parent[parent
                .rfind("class=\"write-region\"")
                .expect("preview write region")..];
            assert_eq!(
                region.contains("data-work-mode-hidden=\"true\""),
                mode == WorkMode::Simple,
                "{region}"
            );
            assert!(html.contains("id=\"sharing-preview-preparing\""), "{html}");
        }
    }

    /// 13.34: a server without an AI setup says so, in the screen's language;
    /// any other failure to open keeps the general sentence.
    #[test]
    fn a_session_that_cannot_open_says_when_ai_is_not_set_up() {
        use crate::assistant_forms::not_opened_message;
        use crate::i18n::{Text, UiLocale};
        use ideapot_wire::MessageCodeWire as C;
        let said = |code, locale| {
            let error = crate::test_support::coded(code);
            Text::new(locale).get(not_opened_message(&error))
        };
        assert_eq!(
            said(C::AiNotConfigured, UiLocale::En),
            "AI is not set up on this server. An administrator has to set it up."
        );
        assert_eq!(
            said(C::AiNotConfigured, UiLocale::Ko),
            "이 서버에 AI가 설정되어 있지 않습니다. 관리자가 설정해야 합니다."
        );
        for code in [C::Denied, C::Unavailable, C::NotFound] {
            assert_eq!(
                said(code, UiLocale::En),
                "A private session is unavailable. Please check the session settings."
            );
            assert_eq!(
                said(code, UiLocale::Ko),
                "비공개 세션을 열 수 없습니다. 세션 설정을 확인하세요."
            );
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
            html.contains(
                "Private — other topic members do not see this until you choose to share it."
            ),
            "{html}"
        );
        assert!(
            !html.contains("only you and the AI see"),
            "the head no longer says only the AI sees it: {html}"
        );
        assert!(
            html.contains("This conversation is private to you. AI responses do not represent agreement or shared decisions."),
            "{html}"
        );
        // A mark in the turn, one by the question input (between the head and
        // the input, the form being right after the head), one on the insight
        // and one on the summary.
        let turn = html.find("<article").unwrap();
        let turn_end = html[turn..].find("</article>").unwrap() + turn;
        assert!(
            html[turn..turn_end].contains("class=\"private-mark\">Private</span>"),
            "{html}"
        );
        let head_end = html.find("id=\"private-facilitator-close\"").unwrap();
        let question = html.find("id=\"private-ai-question\"").unwrap();
        let before_question = &html[head_end..question];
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
        // Both are among the panel's tools, behind `More private tools`.
        let tools = &html[html.find("id=\"private-tools\"").expect("the tools")..];
        assert!(
            tools.contains("A private AI session has not been opened for this topic."),
            "{html}"
        );
        assert!(tools.contains(">Open private session</button>"), "{html}");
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
        // And before the session is opened the draft and the ask are both
        // allowed: the first question opens the session.
        let html = render(panel_props(None));
        assert!(
            !tag(&html, "private-ai-question").contains("disabled"),
            "{html}"
        );
        assert!(
            !tag(&html, "ask-ai-submit").contains("aria-disabled"),
            "{html}"
        );
        assert!(
            !html.contains("Open your private session to ask."),
            "{html}"
        );
    }

    /// The panel's head, then a selected objection, then the question form;
    /// right after `Ask privately` the facilitation mode and (with a session)
    /// the budget line, so the ask fits the panel's visible height; the
    /// conversation, the records and the tools come after them, whatever the
    /// conversation holds.
    #[test]
    fn the_question_form_comes_right_after_the_panel_head() {
        let mut props = panel_props(Some(session_read()));
        props.data = fixtures::topic_data(vec![claim_with_objections("Ship it", 1)]);
        props.objection = Some(id(11));
        let html = render(props);
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {html}"))
        };
        let question = at("id=\"private-ai-question\"");
        for before in [
            "id=\"private-facilitator-close\"",
            "id=\"selected-objection\"",
        ] {
            assert!(
                at(before) < question,
                "{before} before the question: {html}"
            );
        }
        let submit = at("id=\"ask-ai-submit\"");
        assert!(question < submit, "{html}");
        for after_ask in ["id=\"ask-ai-options\"", "id=\"remaining-questions\""] {
            assert!(submit < at(after_ask), "{after_ask} after the ask: {html}");
            assert!(
                at(after_ask) < at("<article id=\"qa-"),
                "{after_ask} before the conversation: {html}"
            );
        }
        for after in [
            "<article id=\"qa-",
            "id=\"insights-and-summaries-heading\"",
            "id=\"private-tools\"",
            "class=\"private-facilitator__sharing-group\"",
        ] {
            assert!(question < at(after), "{after} after the question: {html}");
        }
        // The tools are where the insight and summary forms and the breadth
        // and depth check open; the records stay outside them.
        let tools = at("id=\"private-tools\"");
        for opener in [
            ">Check breadth and depth</button>",
            ">Write a private insight</button>",
            ">Generate a summary</button>",
        ] {
            assert!(tools < at(opener), "{opener}: {html}");
        }
        assert!(at("<li id=\"insight-000000000005\"") < tools, "{html}");
        assert!(at("<li id=\"summary-000000000006\"") < tools, "{html}");
    }

    /// The controls a sighted member sees in the panel: buttons, fields,
    /// links and the summaries of disclosures, not what a closed disclosure
    /// or a hidden element holds. A control is named by its id, a summary by
    /// its disclosure's.
    fn visible_controls(html: &str) -> Vec<String> {
        #[derive(Clone, Copy, PartialEq)]
        enum Children {
            Shown,
            Hidden,
            SummaryOnly,
        }
        const VOID: [&str; 6] = ["input", "br", "img", "hr", "meta", "link"];
        let attr = |tag: &str, name: &str| -> Option<String> {
            let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
            Some(tag[start..start + tag[start..].find('"')?].to_owned())
        };
        let mut stack: Vec<(String, Children, Option<String>)> = Vec::new();
        let mut found = Vec::new();
        let mut rest = html;
        while let Some(open) = rest.find('<') {
            rest = &rest[open + 1..];
            let end = rest.find('>').expect("a tag ends");
            let tag = &rest[..end];
            rest = &rest[end + 1..];
            if tag.starts_with('!') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                while let Some((element, ..)) = stack.pop() {
                    if element == name.trim() {
                        break;
                    }
                }
                continue;
            }
            let name = tag
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_owned();
            let visible = match stack.last() {
                None => true,
                Some((_, Children::Shown, _)) => true,
                Some((_, Children::Hidden, _)) => false,
                Some((_, Children::SummaryOnly, _)) => name == "summary",
            };
            let control = match name.as_str() {
                "button" | "textarea" | "select" => attr(tag, "id"),
                "input" => (attr(tag, "type").as_deref() != Some("hidden"))
                    .then(|| attr(tag, "id"))
                    .flatten(),
                "a" => attr(tag, "href"),
                "summary" => Some(format!(
                    "summary:{}",
                    stack
                        .last()
                        .and_then(|(_, _, id)| id.clone())
                        .unwrap_or_default()
                )),
                _ => None,
            };
            if visible {
                if let Some(control) = control {
                    found.push(control);
                }
            }
            if VOID.contains(&name.as_str()) || tag.ends_with('/') {
                continue;
            }
            let children = if !visible || tag.contains(" hidden=true") {
                Children::Hidden
            } else if name == "details" && !tag.contains(" open") {
                Children::SummaryOnly
            } else {
                Children::Shown
            };
            stack.push((name, children, attr(tag, "id")));
        }
        found
    }

    /// A new member opens the panel: the close button, the question, `Ask
    /// privately`, the closed facilitation mode, the path to the automation
    /// limit settings and the closed tools — six controls; opening the
    /// session is one of the tools.
    #[test]
    fn on_open_the_panel_shows_six_controls_for_a_new_member() {
        let html = render(panel_props(None));
        let panel = &html[html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel")..];
        assert_eq!(
            visible_controls(panel),
            vec![
                "private-facilitator-close",
                "private-ai-question",
                "ask-ai-submit",
                "summary:ask-ai-options",
                "automatic-settings",
                "summary:private-tools",
            ],
            "{html}"
        );
        let tools = &html[html
            .find("<details id=\"private-tools\"")
            .expect("the tools")..];
        assert!(tools.contains("id=\"open-private-session\""), "{html}");
        assert!(!tag(&html, "private-tools").contains(" open"), "{html}");
        // Positive control: the count sees what an open disclosure holds.
        let mut dom = VirtualDom::new_with_props(Panel, panel_props(None));
        dom.provide_root_context(crate::test_support::ExpandedDisclosures(true));
        dom.rebuild_in_place();
        let expanded = dioxus_ssr::render(&dom);
        let controls = visible_controls(&expanded);
        for control in ["ask-ai-purpose", "open-private-session"] {
            assert!(
                controls.iter().any(|seen| seen == control),
                "{control}: {controls:?}"
            );
        }
    }

    /// S2: without a session `Ask privately` is offered; a question to send
    /// has the frame open the session and submit the same form with it, a
    /// draft with a problem only shows it, and a session that cannot be
    /// opened is said in the question form with nothing sent.
    #[test]
    fn asking_without_a_session_opens_it_then_sends_the_same_question() {
        use crate::assistant_forms::{
            ask_blocked, ask_start, not_opened_message, session_not_opened, AskDraft, AskEdit,
            AskField, AskStart,
        };
        use crate::form::{FormModel, FormStatus, Submission};
        // The panel offers the ask before the session: nothing blocks it.
        let mut props = panel_props(None);
        props.draft = "What matters?".into();
        let html = render(props.clone());
        let submit = tag(&html, "ask-ai-submit");
        assert!(!submit.contains("aria-disabled"), "{submit}");
        assert!(!html.contains("ask-ai-submit-reason"), "{html}");
        assert_eq!(ask_blocked(None), None);
        // Positive control: a spent budget still blocks it.
        assert_eq!(
            ask_blocked(Some(&exhausted(false, 0))),
            Some(Msg::BudgetExhausted)
        );
        // A question to send and no session: the session is opened first.
        let no_session = AskCtx {
            session_id: String::new(),
            objection: Some(id(11)),
        };
        let mut model = FormModel::<AskSpec>::default();
        model.pin(&no_session);
        model.edit(AskEdit::Question("What matters?".into()));
        model.edit(AskEdit::Mode("clarification".into()));
        assert_eq!(ask_start(None, &model.draft, true), AskStart::OpenSession);
        // With a session it is the form's own submit, and so it is for a
        // draft with a problem, which sends nothing and opens nothing.
        assert_eq!(
            ask_start(Some(&session_read()), &model.draft, true),
            AskStart::Submit
        );
        assert_eq!(
            ask_start(None, &AskDraft::default(), true),
            AskStart::Submit
        );
        let mut empty = FormModel::<AskSpec>::default();
        empty.pin(&no_session);
        assert_eq!(empty.submit(id(7)), Submission::Invalid(AskField::Question));
        assert!(empty.retry.request.is_none());
        // A request of the panel under way (the opening itself): nothing.
        assert_eq!(ask_start(None, &model.draft, false), AskStart::Wait);
        // The session opened: the same form is submitted with it — the same
        // question, mode and objection, to the opened session.
        let opened = session_read();
        let with_session = AskCtx {
            session_id: opened.session_id.clone(),
            objection: Some(id(11)),
        };
        let mut asked = model.clone();
        asked.pin(&with_session);
        let Submission::Send(first) = asked.submit(id(7)) else {
            panic!("not sent");
        };
        assert_eq!(first.session_id, opened.session_id);
        assert_eq!(first.question, "What matters?");
        assert_eq!(first.facilitation_mode.as_deref(), Some("clarification"));
        assert_eq!(first.objection_id, Some(id(11).to_string()));
        // Its answer lost, asking again with the session read is the same
        // command (no second question).
        let generation = asked.generation;
        let lost = crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable);
        let settled = asked.settle(generation, Err(lost)).expect("settled");
        assert_eq!(settled.0, Err(FormStatus::Unknown));
        assert!(asked.retry.unknown);
        asked.pin(&with_session);
        let Submission::Send(again) = asked.submit(id(7)) else {
            panic!("not sent again");
        };
        assert_eq!(again.command_id, first.command_id);
        // The session could not be opened: the question form says so, nothing
        // was sent and the question stays.
        let lost = crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable);
        session_not_opened(&mut model, not_opened_message(&lost));
        assert_eq!(
            model.status,
            Some(FormStatus::Refused(Msg::SessionUnavailable))
        );
        assert!(model.retry.request.is_none());
        assert_eq!(model.draft.question, "What matters?");
        props.ask_status = model.status.clone();
        let html = render(props);
        let form = &html[html.find("id=\"ask-ai-form-element\"").expect("the form")..];
        let status = &form[form.find("id=\"ask-ai-status\"").expect("its status line")..];
        assert!(
            status.contains("A private session is unavailable. Please check the session settings."),
            "{html}"
        );
        assert!(html.contains("What matters?"), "the question stays: {html}");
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
        let html = render(panel_props(Some(session.clone())));
        // No selection in the panel; a preview of another item offers the
        // turn under `Also share`, disabled.
        assert!(!html.contains("select-qa-"), "{html}");
        let insight = ShareSelectionWire::Insight {
            session_id: id(7),
            insight_id: id(5),
        };
        let offered = crate::sharing_preview::also_share_options(&session, &insight);
        assert!(
            offered[0].id == "also-share-qa-1" && offered[0].disabled,
            "{offered:?}"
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
        // Positive control: a current turn can be offered and shared.
        let html = render(panel_props(Some(session_read())));
        let offered = crate::sharing_preview::also_share_options(&session_read(), &insight);
        assert!(
            offered[0].id == "also-share-qa-1" && !offered[0].disabled,
            "{offered:?}"
        );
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
            ">Write a private insight</button>",
            ">Generate a summary</button>",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        // One way to share each: no selection box beside them.
        for text in [
            "Select insight 1 for sharing",
            "Select summary 1 for sharing",
        ] {
            assert!(!html.contains(text), "{text}: {html}");
        }
        for id in ["share-insight-000000000005", "share-summary-000000000006"] {
            assert!(!tag(&html, id).contains("aria-disabled"), "{id}: {html}");
        }
        // A summary that became history cannot be shared.
        let mut stale = session_read();
        stale.summaries[0].stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        let html = render(panel_props(Some(stale)));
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
        assert!(!html.contains("also-share-summary-1"), "{html}");
        assert!(!html.contains("share-summary-"), "{html}");
        // Without a session there are no forms and no lists.
        let html = render(panel_props(None));
        assert!(!html.contains("Write a private insight"), "{html}");
        assert!(!html.contains("<ol"), "{html}");
    }

    /// G7: one `Share …` per item and no selection or review of it in the
    /// panel; the preview an item's button opens is in that item, never at
    /// the head of the area's column, where a material's preview opens.
    #[test]
    fn the_panel_has_one_share_action_per_item_and_no_selection_review() {
        let html = render(panel_props(Some(session_read())));
        let panel = &html[html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel")..];
        for absent in [
            "review-sharing",
            "Review sharing",
            "select-qa-",
            "select-insight-",
            "select-summary-",
            "for sharing",
        ] {
            assert!(!panel.contains(absent), "{absent}: {panel}");
        }
        // One share per turn, insight and summary, and no other.
        assert_eq!(panel.matches(" id=\"share-").count(), 3, "{panel}");
        for share in [
            "share-qa-000000000004",
            "share-insight-000000000005",
            "share-summary-000000000006",
        ] {
            assert_eq!(
                panel.matches(&format!(" id=\"{share}\"")).count(),
                1,
                "{share}: {panel}"
            );
        }
        // Each item's preview opens in it, right after its share button (the
        // insight and the summary are the only items of their lists).
        for (item, start, end, share) in [
            (
                "qa",
                "<article id=\"qa-000000000004\"",
                "</article>",
                "share-qa-000000000004",
            ),
            (
                "insight",
                "<li id=\"insight-000000000005\"",
                "</ol>",
                "share-insight-000000000005",
            ),
            (
                "summary",
                "<li id=\"summary-000000000006\"",
                "</ol>",
                "share-summary-000000000006",
            ),
        ] {
            let mut props = panel_props(Some(session_read()));
            props.preview = Some(opened_from(item));
            let html = render(props);
            assert_eq!(html.matches("id=\"sharing-preview\"").count(), 1, "{html}");
            let column = &html[..html
                .find("<section id=\"private-facilitator\"")
                .expect("the panel")];
            assert!(!column.contains("sharing-preview"), "{item}: {html}");
            let inside = &html[html.find(start).expect("the item")..];
            let inside = &inside[..inside.find(end).expect("its end")];
            let preview = inside.find("id=\"sharing-preview\"");
            let button = inside.find(&format!("id=\"{share}\""));
            assert!(
                matches!((button, preview), (Some(button), Some(preview)) if button < preview),
                "{item}: {html}"
            );
        }
        // Positive control: a material's preview opens at the head of the
        // column, not in the panel.
        let mut props = panel_props(Some(session_read()));
        props.preview = Some(opened_from("material"));
        let html = render(props);
        let panel_at = html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel");
        let preview_at = html.find("id=\"sharing-preview\"").expect("the preview");
        assert!(preview_at < panel_at, "{html}");
        assert_eq!(html.matches("id=\"sharing-preview\"").count(), 1, "{html}");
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

    /// Intent F1: the stored breadth and depth checks are records of the
    /// panel, drawn with them after the conversation and never behind the
    /// closed `More private tools`, where only the way to make one is.
    #[test]
    fn breadth_and_depth_results_are_never_behind_the_tools() {
        let mut session = session_read();
        session.breadth_depth_checks = vec![ideapot_wire::BreadthDepthCheckWire {
            check_id: id(20).to_string(),
            areas: vec![],
            answer: session.turns[0].answer.clone(),
            missing_members: vec![],
            members_changed: false,
            records_used: ideapot_wire::RecordsUsedWire {
                perspective_records: 0,
                materials: 0,
                related_reasons: 0,
            },
            proposals: None,
        }];
        let html = render(panel_props(Some(session)));
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {html}"))
        };
        let result = at("Breadth and depth check 1");
        let tools = at("<details id=\"private-tools\"");
        assert!(at("<article id=\"qa-") < result, "{html}");
        assert!(result < tools, "not behind the tools: {html}");
        assert!(
            result < at("id=\"insights-and-summaries-heading\""),
            "{html}"
        );
        // The way to make one stays among the tools.
        assert!(tools < at(">Check breadth and depth</button>"), "{html}");
        // Positive control: without a check there is no result.
        let html = render(panel_props(Some(session_read())));
        assert!(!html.contains("Breadth and depth check 1"), "{html}");
    }

    /// Intent F3 / UX A1: what a share from the panel did is said right
    /// below the share button of its item while the panel is open; with the
    /// panel closed, and for a material's share, at the head of the area's
    /// column. One place at a time, as a status.
    #[test]
    fn a_share_says_its_outcome_beside_the_button_it_was_sent_from() {
        use crate::controls::Tone;
        let opener = "share-insight-000000000005";
        let mut props = panel_props(Some(session_read()));
        props.outcome = Some((Tone::Success, Msg::Shared, Some(opener.to_owned())));
        let html = render(props.clone());
        assert_eq!(html.matches("id=\"sharing-outcome\"").count(), 1, "{html}");
        let item = &html[html
            .find("<li id=\"insight-000000000005\"")
            .expect("the insight")..];
        let item = &item[..item.find("</li>").expect("its end")];
        let button = item.find(&format!("id=\"{opener}\"")).expect("its share");
        let said = item
            .find("id=\"sharing-outcome\"")
            .unwrap_or_else(|| panic!("in the insight: {html}"));
        assert!(button < said, "{item}");
        assert!(item[said..].contains(">Shared.<"), "{item}");
        assert!(
            tag(&html, "sharing-outcome").contains("role=\"status\""),
            "{html}"
        );
        // Positive control for the place: the column says nothing then.
        let panel_at = html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel");
        assert!(!html[..panel_at].contains("sharing-outcome"), "{html}");
        // The panel closed: the column says it, once.
        props.open = false;
        let html = render(props.clone());
        assert_eq!(html.matches("id=\"sharing-outcome\"").count(), 1, "{html}");
        let panel_at = html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel");
        assert!(
            html.find("id=\"sharing-outcome\"").expect("said") < panel_at,
            "{html}"
        );
        // A material's share is said at the head of the column, the panel
        // open or not.
        props.open = true;
        props.outcome = Some((Tone::Success, Msg::Shared, None));
        let html = render(props);
        assert_eq!(html.matches("id=\"sharing-outcome\"").count(), 1, "{html}");
        let panel_at = html
            .find("<section id=\"private-facilitator\"")
            .expect("the panel");
        assert!(
            html.find("id=\"sharing-outcome\"").expect("said") < panel_at,
            "{html}"
        );
    }

    /// UX A3: in the panel the preview is a part of the item it was opened
    /// from, under the panel's `h2`: its heading is an `h3`; at the head of
    /// the column it is an `h2`. Same id, class and focus target.
    #[test]
    fn the_preview_heading_is_an_h3_in_the_panel_and_an_h2_in_the_column() {
        let mut props = panel_props(Some(session_read()));
        props.preview = Some(opened_from("insight"));
        let html = render(props.clone());
        let heading = tag(&html, "sharing-heading");
        assert!(heading.starts_with("<h3 "), "{heading}");
        assert!(
            heading.contains("class=\"type-heading focus-target\""),
            "{heading}"
        );
        assert!(heading.contains("tabindex=\"-1\""), "{heading}");
        assert!(html.contains(">Review before sharing</h3>"), "{html}");
        props.preview = Some(opened_from("material"));
        let html = render(props);
        let heading = tag(&html, "sharing-heading");
        assert!(heading.starts_with("<h2 "), "{heading}");
        assert!(
            heading.contains("class=\"type-heading focus-target\""),
            "{heading}"
        );
        assert!(html.contains(">Review before sharing</h2>"), "{html}");
    }

    /// UX A6: while the budget stops asking (spent, or the session paused)
    /// the stop and `Resume session` come right after `Ask privately`,
    /// inside the question form and before the facilitation mode; a session
    /// that can be asked keeps its budget line below the form.
    #[test]
    fn while_the_budget_stops_asking_the_way_on_is_right_after_the_ask() {
        for session in [exhausted(false, 4), exhausted(false, 0)] {
            let html = render(panel_props(Some(session.clone())));
            let at = |needle: &str| {
                html.find(needle)
                    .unwrap_or_else(|| panic!("{needle}: {html}"))
            };
            let submit = at("id=\"ask-ai-submit\"");
            let resume = at("id=\"resume-session\"");
            let form_end = submit + html[submit..].find("</form>").expect("the form ends");
            assert!(submit < resume, "{html}");
            assert!(resume < at("id=\"ask-ai-options\""), "{html}");
            assert!(resume < form_end, "{html}");
            assert!(at("id=\"remaining-questions\"") < form_end, "{html}");
            assert_eq!(
                html.matches("id=\"remaining-questions\"").count(),
                1,
                "{html}"
            );
            // Between the ask and resuming: no other control (the button
            // counted is resuming's own).
            let between = &html[submit..resume];
            assert_eq!(between.matches("<button").count(), 1, "{between}");
            for control in ["<textarea", "<select", "<details", "<input", "<a "] {
                assert!(!between.contains(control), "{control}: {between}");
            }
        }
        // Positive control: a session that can be asked keeps its budget
        // line below the form, and there is nothing to resume.
        let html = render(panel_props(Some(session_read())));
        let submit = html.find("id=\"ask-ai-submit\"").expect("the ask");
        let form_end = submit + html[submit..].find("</form>").expect("the form ends");
        assert!(
            html.find("id=\"remaining-questions\"").expect("the budget") > form_end,
            "{html}"
        );
        assert!(!html.contains("resume-session"), "{html}");
    }
}
