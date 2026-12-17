//! AI wording suggestions of the decision screen: the requester's own,
//! private suggestions for clearer decision wording, conditions and
//! uncertainty. The data comes from the member's private session (the
//! frame's); a suggestion only ever fills the refinement editor, where a
//! person edits it and submits it as their own. The list is `ol`/`li`, never
//! `article` (private-session turns are counted as articles).
//!
//! Asking has no input: one action, whose outcome may be unknown. That
//! request and what it left behind (the retained request, the sentence, the
//! open replacement confirmation, the line the focus is to land on) are the
//! topic frame's ([`SuggestionState`]): they outlive the decision screen, the
//! frame sends the request, and a late answer after a refusal of the topic
//! settles nothing.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::DecisionWordingWire;
use ideapot_wire::{
    AiSessionWire, AiStaleReasonWire, ClarifiedFieldWire, PerspectiveOmissionsWire,
    WordingClarificationRequestWire, WordingClarificationWire,
};

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::form::ProgressShown;
use crate::i18n::{use_text, Msg, Text};
use crate::job_progress::ProgressLine;
use crate::wording_clarification::suggest_wording_clarification;
use crate::wording_refinement::{Refinement, RefinementBase, RefinementFields};

const HELP_ID: &str = "wording-clarification-help";
const RECOVER_REASON_ID: &str = "wording-clarification-recover-reason";

/// What the web says of a refused or lost request. Anything that is not a
/// definitive server answer leaves the outcome unknown.
pub(crate) fn clarification_failure(error: &ServerFnError) -> Msg {
    let ServerFnError::ServerError { message, .. } = error else {
        return Msg::WordingUnknown;
    };
    if let Some(charged) = crate::machine_text::model_call_failure(message) {
        return charged;
    }
    match message.as_str() {
        crate::machine_text::REQUEST_CONFLICT => Msg::WordingFailConflict,
        crate::machine_text::BUDGET_EXHAUSTED => Msg::WordingFailBudget,
        crate::machine_text::REQUEST_DENIED => Msg::WordingFailDenied,
        crate::machine_text::AI_UNAVAILABLE => Msg::WordingFailUnavailable,
        crate::machine_text::NOT_RELATED => Msg::WordingNotRelated,
        crate::machine_text::NO_WORDING => Msg::WordingNoWording,
        crate::machine_text::SOURCE_NOT_SENT => Msg::ConnectorSourceNotSent,
        crate::machine_text::NOT_FOUND => Msg::WordingTopicUnavailable,
        _ => Msg::WordingUnknown,
    }
}

/// A definitive conflict, or a charged call that settled without a result
/// (conflict, denied, unavailable), ends the retained command identity; the
/// next explicit attempt is new work. Any other failure, `CallInterrupted`
/// included, keeps it so a retry can never spend a second question.
pub(crate) fn failure_resets_request(error: &ServerFnError) -> bool {
    matches!(error, ServerFnError::ServerError { message, .. }
        if message == crate::machine_text::REQUEST_CONFLICT
            || crate::machine_text::settled_model_failure(message))
}

/// The request for `(session, topic_version, wording_version)`: the retained
/// one when it is for the same inputs, else a new command id.
pub(crate) fn next_request(
    retained: Option<&WordingClarificationRequestWire>,
    session_id: &str,
    topic_version: u64,
    wording_version: u64,
) -> WordingClarificationRequestWire {
    retained
        .filter(|request| {
            request.session_id == session_id
                && request.topic_version == topic_version
                && request.wording_version == wording_version
        })
        .cloned()
        .unwrap_or_else(|| WordingClarificationRequestWire {
            session_id: session_id.to_owned(),
            command_id: Uuid::now_v7().to_string(),
            topic_version,
            wording_version,
        })
}

/// The request controller's state. It lives in the topic frame so live
/// updates, "Reload decision" and a move between screens never drop a
/// retained request, nor the stage of a request under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClarificationRequestState {
    pub retry: Option<WordingClarificationRequestWire>,
    pub pending: bool,
    pub unknown: bool,
    pub error: Option<Msg>,
    /// The number of the suggestion the last request produced.
    pub ready: Option<u32>,
    /// The last stage the request under way reported; none once it settled.
    pub progress: Option<ProgressShown>,
    /// Whole seconds since that stage arrived, counted by the frame (see
    /// [`use_suggestion_state`]), so they go on while the decision screen is
    /// left and never go back when it is shown again.
    pub waited: u32,
}

/// What the simple view would hide of the suggestion request: one without a
/// confirmed result — on its way or unknown — is one unconfirmed step.
fn held_by_suggestion(request: &ClarificationRequestState) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: 0,
        unconfirmed: u32::from(request.pending || request.unknown),
    }
}

/// The frame's state of the suggestion request, and the frame's sending of
/// it. `session` is the member's private session the answer is read into.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SuggestionState {
    pub(crate) request: Signal<ClarificationRequestState>,
    /// The suggestion whose use asks to replace an unsaved refinement.
    pub(crate) confirm: Signal<Option<u32>>,
    /// The heading of the new suggestion, until the focus has landed on it.
    pub(crate) focus: Signal<Option<String>>,
    /// Whether the decision screen is gone: an answer that arrives then is
    /// settled into the session but told no ready line and given no focus
    /// for a screen nobody is on.
    pub(crate) away: Signal<bool>,
    generation: Signal<u64>,
    send: Callback<WordingClarificationRequestWire>,
}

/// What an answer to the suggestion request does to the state. A refusal of
/// the topic cleared everything and raised the generation: an answer to a
/// request sent before it is for a request that no longer exists, and settles
/// nothing.
fn settle(
    request: Signal<ClarificationRequestState>,
    session: Signal<Option<AiSessionWire>>,
    focus: Signal<Option<String>>,
    away: Signal<bool>,
    generation: Signal<u64>,
    started: u64,
    result: Result<AiSessionWire, ServerFnError>,
) {
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    // Whatever the answer, the request is no longer under way.
    request.with_mut(|state| {
        state.progress = None;
        state.waited = 0;
    });
    match result {
        Ok(updated) => {
            request.with_mut(|state| {
                state.retry = None;
                state.unknown = false;
                state.pending = false;
            });
            let mut session = session;
            // A late answer for another session is dropped.
            let same = session
                .peek()
                .as_ref()
                .map(|current| current.session_id.as_str())
                == Some(updated.session_id.as_str());
            if same {
                let number = updated
                    .wording_clarifications
                    .last()
                    .map(|item| item.number);
                session.set(Some(updated));
                if !*away.peek() {
                    request.with_mut(|state| state.ready = number);
                    let mut focus = focus;
                    focus.set(number.map(heading_id));
                }
            }
        }
        Err(error) => {
            let message = clarification_failure(&error);
            let reset = failure_resets_request(&error);
            request.with_mut(|state| {
                state.pending = false;
                state.unknown = message == Msg::WordingUnknown;
                if reset {
                    state.retry = None;
                }
                state.error = Some(message);
            });
        }
    }
}

/// A stage the request sent in `started`'s generation reported: shown, its
/// seconds counted again from it. A report for a request a refusal of the
/// topic ended, or for one that settled, shows nothing.
fn reported(
    request: Signal<ClarificationRequestState>,
    generation: Signal<u64>,
    started: u64,
    shown: ProgressShown,
) {
    if *generation.peek() != started {
        return;
    }
    let mut request = request;
    request.with_mut(|state| {
        if state.pending {
            state.progress = Some(shown);
            state.waited = 0;
        }
    });
}

/// The state of the suggestion request, created once per topic by the topic
/// frame.
pub(crate) fn use_suggestion_state(session: Signal<Option<AiSessionWire>>) -> SuggestionState {
    let request = use_signal(ClarificationRequestState::default);
    let confirm = use_signal(|| None::<u32>);
    let focus = use_signal(|| None::<String>);
    let away = use_signal(|| false);
    let generation = use_signal(|| 0_u64);
    let send = use_callback(move |sent: WordingClarificationRequestWire| {
        let mut request = request;
        if request.peek().pending {
            return;
        }
        let started = *generation.peek();
        request.with_mut(|state| {
            state.retry = Some(sent.clone());
            state.pending = true;
            state.error = None;
            state.ready = None;
        });
        spawn(async move {
            // The answer is the suggestion's progress stream: each stage is
            // shown as it arrives, then the outcome settles the request.
            let result = match suggest_wording_clarification(sent).await {
                Ok(stream) => {
                    crate::job_progress::read_job_reporting(stream, |shown| {
                        reported(request, generation, started, shown)
                    })
                    .await
                }
                Err(error) => Err(error),
            };
            settle(request, session, focus, away, generation, started, result);
        });
    });
    // The seconds of the stage on screen tick here, in the frame, not in the
    // decision screen: a one-second tick in the browser that every new stage
    // starts again (no clock is read). Nothing ticks in the server render.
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
    // A suggestion request without a confirmed result — on its way or
    // unknown — is a step the simple view would hide; the refinement editor
    // reports its own input.
    crate::work_mode::use_held_input(move || held_by_suggestion(&request()));
    SuggestionState {
        request,
        confirm,
        focus,
        away,
        generation,
        send,
    }
}

impl SuggestionState {
    /// Requests a suggestion; the frame sends it.
    pub(crate) fn request(self, request: WordingClarificationRequestWire) {
        self.send.call(request);
    }

    /// Sends the retained request again, to confirm an unknown outcome.
    pub(crate) fn recover(self) {
        let retained = self.request.peek().retry.clone();
        if let Some(request) = retained {
            self.send.call(request);
        }
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        let mut request = self.request;
        request.set(ClarificationRequestState::default());
        let mut confirm = self.confirm;
        confirm.set(None);
        let mut focus = self.focus;
        focus.set(None);
    }
}

/// Every reason a suggestion no longer describes the current decision, in the
/// order they are shown. Empty means the suggestion is current.
pub(crate) fn stale_lines(
    clarification: &WordingClarificationWire,
    topic_version: u64,
    wording_version: u64,
    t: Text,
) -> Vec<String> {
    let mut lines = Vec::new();
    if clarification.wording_version != wording_version {
        lines.push(
            t.get(Msg::WordingStaleWording {
                current: wording_version,
                made: clarification.wording_version,
            })
            .into_owned(),
        );
    }
    if clarification.topic_version != topic_version {
        lines.push(
            t.get(Msg::WordingStaleTopic {
                current: topic_version,
                made: clarification.topic_version,
            })
            .into_owned(),
        );
    }
    for reason in &clarification.stale {
        lines.push(
            t.get(Msg::WordingStaleReason {
                reason: t
                    .get(crate::ai_output::stale_reason_label(*reason))
                    .into_owned(),
            })
            .into_owned(),
        );
    }
    lines
}

/// Whether a suggestion still describes the current decision.
fn is_current(
    clarification: &WordingClarificationWire,
    topic_version: u64,
    wording_version: u64,
) -> bool {
    clarification.wording_version == wording_version
        && clarification.topic_version == topic_version
        && clarification.stale.is_empty()
}

/// Whether the source of a suggestion was withdrawn or can no longer be read.
/// The server has already dropped such a suggestion's text and disclosure.
pub(crate) fn is_revoked(clarification: &WordingClarificationWire) -> bool {
    clarification.stale.iter().any(|reason| {
        matches!(
            reason,
            AiStaleReasonWire::SourceWithdrawn | AiStaleReasonWire::OriginalLocationUnavailable
        )
    })
}

/// The standing of the suggestion that filled an editor, if the last
/// authorized session read knows it. Recovery of a previously sent command
/// is handled separately from starting a new submission.
pub(crate) fn adopted_source_status(
    session: &AiSessionWire,
    number: u32,
    topic_version: u64,
    wording_version: u64,
) -> Option<ideapot_wire::ProposalStatusWire> {
    use ideapot_wire::ProposalStatusWire;
    session
        .wording_clarifications
        .iter()
        .find(|item| item.number == number)
        .map(|item| {
            if is_revoked(item) {
                ProposalStatusWire::Revoked
            } else if is_current(item, topic_version, wording_version) {
                ProposalStatusWire::Current
            } else {
                ProposalStatusWire::Stale
            }
        })
}

pub(crate) fn adopted_source_unusable(
    session: &AiSessionWire,
    number: u32,
    topic_version: u64,
    wording_version: u64,
) -> bool {
    adopted_source_status(session, number, topic_version, wording_version)
        .is_some_and(|status| status != ideapot_wire::ProposalStatusWire::Current)
}

/// What the perspective records left out of the AI's input come to, in the
/// words the answers use: `None` while nothing was left out.
fn omission_summary(omissions: &PerspectiveOmissionsWire, t: Text) -> Option<String> {
    let parts: Vec<String> = [
        (omissions.unresolved_dissent, 0),
        (omissions.condition, 1),
        (omissions.uncertainty, 2),
        (omissions.objection, 3),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, kind)| {
        let count = count as usize;
        t.get(match kind {
            0 => Msg::PartialCountDissent { count },
            1 => Msg::PartialCountCondition { count },
            2 => Msg::PartialCountUncertainty { count },
            _ => Msg::PartialCountObjection { count },
        })
        .into_owned()
    })
    .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// What the suggestion was and was not given, one sentence each: the inputs,
/// premises over the budget, the scope, and the visible perspective records
/// left out (or that it cannot say, for a suggestion that never captured it).
fn provenance_notes(clarification: &WordingClarificationWire, t: Text) -> Vec<String> {
    let mut notes = vec![t
        .get(Msg::WordingInputs {
            w: clarification.wording_version,
            premises: clarification.premises_used as usize,
        })
        .into_owned()];
    if clarification.premises_omitted > 0 {
        notes.push(
            t.get(Msg::WordingOmitted {
                n: clarification.premises_omitted as usize,
            })
            .into_owned(),
        );
    }
    notes.push(t.get(Msg::WordingScopeLine).into_owned());
    let omissions_note = match &clarification.perspective_omissions {
        None => t.get(Msg::WordingPerspectivesUnrecorded).into_owned(),
        Some(omissions) => match omission_summary(omissions, t) {
            Some(summary) => {
                notes.push(t.get(Msg::PartialMissing).into_owned());
                t.get(Msg::WordingPerspectivesOmitted { summary })
                    .into_owned()
            }
            None => t.get(Msg::WordingPerspectivesComplete).into_owned(),
        },
    };
    notes.push(omissions_note);
    notes
}

/// A suggestion can fill the editor only while it is current, differs from the
/// wording and the viewer can submit a revision.
pub(crate) fn adoptable(
    clarification: &WordingClarificationWire,
    topic_version: u64,
    wording_version: u64,
    viewer_related: bool,
) -> bool {
    viewer_related
        && !clarification.unchanged
        && is_current(clarification, topic_version, wording_version)
}

/// The 5.5 editor filled from a suggestion: the base is the current decision
/// (its versions, stored text and premises), the reason is blank.
pub(crate) fn adopted_refinement(
    topic_version: u64,
    decision: &DecisionWordingWire,
    clarification: &WordingClarificationWire,
) -> Refinement {
    Refinement {
        adopted_from: Some(clarification.number),
        ..Refinement::adopt(
            RefinementBase::from_decision(topic_version, decision),
            RefinementFields {
                wording: clarification.wording.clone(),
                conditions: clarification.conditions.clone().unwrap_or_default(),
                uncertainty: clarification.uncertainty.clone().unwrap_or_default(),
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AdoptionStep {
    /// Replace (or open) the editor with the suggestion.
    Open,
    /// The open editor has unsaved changes; ask before replacing them.
    Confirm,
    /// The open editor owns a submission whose outcome is not settled.
    Blocked,
}

pub(crate) fn adoption_step(open: Option<&Refinement>, confirmed: bool) -> AdoptionStep {
    match open {
        Some(current) if current.pending || current.unknown => AdoptionStep::Blocked,
        Some(current) if current.changed() && !confirmed => AdoptionStep::Confirm,
        _ => AdoptionStep::Open,
    }
}

fn field_label(field: ClarifiedFieldWire) -> Msg {
    match field {
        ClarifiedFieldWire::Wording => Msg::FieldWording,
        ClarifiedFieldWire::Conditions => Msg::FieldConditions,
        ClarifiedFieldWire::Uncertainty => Msg::FieldUncertainty,
    }
}

/// An attempt to focus `target` landed: it ends the wait for that heading only.
/// A newer suggestion that settled meanwhile has put its own heading there,
/// and its wait stands.
fn landed(mut focus: Signal<Option<String>>, target: &str) {
    if let Ok(mut pending) = focus.try_write() {
        if pending.as_deref() == Some(target) {
            *pending = None;
        }
    }
}

pub(crate) fn heading_id(number: u32) -> String {
    format!("wording-clarification-{number}-heading")
}

/// The decision screen's region. Every member of a topic with a decision sees
/// the heading and help; everything else is the viewer's own session data.
/// The progress line of a request under way (see [`ProgressLine`]) stands on
/// its own row right below the control that sends it, the row and the line
/// one block of the region: below the confirmation while it is shown (the
/// request waits for it then), otherwise below the request, unless the
/// session stops requesting. Both controls keep one box for both labels.
#[component]
pub(crate) fn WordingClarifications(
    topic_version: u64,
    wording_version: u64,
    viewer_related: bool,
    session: Option<Signal<Option<AiSessionWire>>>,
    request: Signal<ClarificationRequestState>,
    confirm: Signal<Option<u32>>,
    focus: Signal<Option<String>>,
    away: Signal<bool>,
    adopt_blocked: bool,
    /// The open refinement editor has unsaved field changes.
    editor_changed: bool,
    onrequest: EventHandler<()>,
    onrecover: EventHandler<()>,
    onuse: EventHandler<u32>,
    onreplace: EventHandler<u32>,
) -> Element {
    let t = use_text();
    let mut confirm = confirm;
    let current = session.and_then(|session| session());
    let state = request();
    let w = wording_version;
    // A new suggestion takes the focus once its heading is drawn, and only
    // while the decision screen is here: leaving it ends the wait.
    let target = focus();
    let drawn = current
        .as_ref()
        .map_or(0, |current| current.wording_clarifications.len());
    let focus_scope = crate::section_scroll::use_focus_scope();
    use_effect(use_reactive!(|target, drawn| {
        let _ = drawn;
        if let Some(target) = target {
            let scope = focus_scope.clone();
            spawn(async move {
                if scope.focus_when_shown(&target).await {
                    landed(focus, &target);
                }
            });
        }
    }));
    // Mounting says the screen is here; leaving ends the wait and tells a later
    // answer that nobody is there to land on.
    use_effect(move || {
        if let Ok(mut gone) = away.try_write() {
            *gone = false;
        }
    });
    use_drop(move || {
        if let Ok(mut gone) = away.try_write() {
            *gone = true;
        }
        if let Ok(mut pending) = focus.try_write() {
            *pending = None;
        }
        // Leaving ends the ready sentence; the suggestion itself stays.
        let mut request = request;
        if let Ok(mut state) = request.try_write() {
            state.ready = None;
        };
    });
    let stopped = current.as_ref().is_some_and(|current| {
        crate::private_facilitator::private_question_input_disabled(Some(current), false)
    });
    let recovering = state.unknown && state.retry.is_some();
    let line_at_request = !recovering && !stopped;
    // The ready sentence also ends once the topic moved past the version the
    // suggestion was made at.
    let ready = state.ready.filter(|number| {
        !current.as_ref().is_some_and(|current| {
            current
                .wording_clarifications
                .iter()
                .any(|item| item.number == *number && item.topic_version < topic_version)
        })
    });
    let (progress, waited) = (state.progress, state.waited);
    rsx! {
        section {
            "data-component": "wording-clarification",
            "aria-labelledby": "wording-clarification-heading",
            class: "wording-suggestions",
            h3 { id: "wording-clarification-heading", "{t.get(Msg::WordingHeading)}" }
            p { id: HELP_ID, class: "type-meta", "{t.get(Msg::WordingHelp)}" }
            if !viewer_related {
                p { "{t.get(Msg::WordingNotRelated)}" }
            } else if let Some(current) = &current {
                p { {t.get(Msg::QuestionsLeft { n: current.remaining }).into_owned()} }
                div {
                    div { class: "action-row",
                        ActionControl {
                            id: "wording-clarification-request",
                            label: t.get(Msg::WordingRequest { version: w }).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: state.pending,
                            busy_label: t.get(Msg::AskWorking).into_owned(),
                            blocked: state.unknown,
                            blocked_reason: stopped.then(|| t.get(Msg::WordingNoQuestions).into_owned()),
                            described_by: Some(if state.unknown { RECOVER_REASON_ID.to_owned() } else { HELP_ID.to_owned() }),
                            steady: true,
                            onclick: move |_| onrequest.call(()),
                        }
                    }
                    if line_at_request {
                        ProgressLine { base: "wording-clarification", progress, waited }
                    }
                }
            } else {
                p { "{t.get(Msg::WordingOpenSession)}" }
            }
            if let Some(error) = state.error.clone() {
                FeedbackMessage {
                    id: "wording-clarification-error",
                    tone: Tone::Error,
                    text: t.get(error).into_owned(),
                }
            }
            // Outside every volatile form: resubmits the exact retained request.
            if recovering {
                p { id: RECOVER_REASON_ID, class: "type-meta", "{t.get(Msg::WordingRecoverReason)}" }
                div {
                    div { class: "action-row",
                        ActionControl {
                            id: "wording-clarification-recover",
                            label: t.get(Msg::WordingRecover).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: state.pending,
                            busy_label: t.get(Msg::AskWorking).into_owned(),
                            described_by: Some(RECOVER_REASON_ID.to_owned()),
                            steady: true,
                            onclick: move |_| onrecover.call(()),
                        }
                    }
                    ProgressLine { base: "wording-clarification", progress, waited }
                }
            }
            if let Some(number) = ready {
                FeedbackMessage {
                    id: "wording-clarification-ready",
                    tone: Tone::Success,
                    text: t.get(Msg::WordingReady { n: number }).into_owned(),
                }
            }
            if let Some(current) = &current {
                if !current.wording_clarifications.is_empty() {
                    ol { id: "wording-clarifications", class: "item-list",
                        for (number, clarification) in current.wording_clarifications.iter().map(|clarification| (clarification.number, clarification.clone())) {
                            ClarificationItem {
                                key: "{number}",
                                topic_version,
                                wording_version,
                                viewer_related,
                                confirming: editor_changed && confirm() == Some(number),
                                adopt_blocked,
                                clarification,
                                onuse,
                                onreplace,
                                onkeep: move |number: u32| {
                                    confirm.set(None);
                                    crate::section_scroll::focus_element_when_settled(&format!("wording-clarification-use-{number}"));
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ClarificationItem(
    clarification: WordingClarificationWire,
    topic_version: u64,
    wording_version: u64,
    viewer_related: bool,
    confirming: bool,
    adopt_blocked: bool,
    onuse: EventHandler<u32>,
    onreplace: EventHandler<u32>,
    onkeep: EventHandler<u32>,
) -> Element {
    let t = use_text();
    let stale = stale_lines(&clarification, topic_version, wording_version, t);
    let can_use = adoptable(
        &clarification,
        topic_version,
        wording_version,
        viewer_related,
    );
    let n = clarification.number;
    let w = clarification.wording_version;
    let topic = clarification.topic_version;
    let status = if stale.is_empty() { "current" } else { "stale" };
    let revoked = is_revoked(&clarification);
    let notes = if revoked {
        Vec::new()
    } else {
        provenance_notes(&clarification, t)
    };
    // Where the evidence this suggestion rests on can be read; only inside a
    // topic frame, and never a record of its own.
    let evidence_href = try_use_context::<crate::topic_links::AnchorScope>().map(|scope| {
        crate::topic_links::area_path(&scope.topic_id, crate::workspace_nav::Area::Evidence)
    });
    rsx! {
        li { id: "wording-clarification-{n}", "data-clarification-status": status, class: "wording-suggestions__item",
            h4 { id: heading_id(n), tabindex: "-1", class: "focus-target",
                {t.get(Msg::WordingItemHeading { n, w, t: topic }).into_owned()}
            }
            if revoked {
                p { "data-component": "wording-clarification-revoked", "{t.get(Msg::WordingSourceRevoked)}" }
            } else {
                // Origin, inputs and what was left out come before any text to review.
                crate::ai_output::DraftProvenance {
                    kind: "wording",
                    marker: Msg::AiGeneratedNotAgreement,
                    marker_component: "ai-generated-not-agreement",
                    notes,
                }
            }
            if !revoked {
                for line in stale.iter() { p { "{line}" } }
            }
            if !revoked {
                if clarification.unchanged {
                    p { "{t.get(Msg::WordingUnchanged)}" }
                } else {
                    h5 { "{t.get(Msg::SuggestedWording)}" }
                    p { class: "pre-wrap", "{clarification.wording}" }
                    h5 { "{t.get(Msg::SuggestedConditions)}" }
                    p { class: "pre-wrap",
                        if let Some(conditions) = &clarification.conditions {
                            "{conditions}"
                        } else {
                            "{t.get(Msg::NoneStated)}"
                        }
                    }
                    h5 { "{t.get(Msg::SuggestedUncertainty)}" }
                    p { class: "pre-wrap",
                        if let Some(uncertainty) = &clarification.uncertainty {
                            "{uncertainty}"
                        } else {
                            "{t.get(Msg::NoneStated)}"
                        }
                    }
                    h5 { "{t.get(Msg::SuggestedChangePoints)}" }
                    ul { class: "stack-tight",
                        for point in clarification.change_points.iter() {
                            li {
                                {t.get(Msg::ChangePointLine {
                                    field: t.get(field_label(point.field)).into_owned(),
                                    point: point.point.clone(),
                                }).into_owned()}
                            }
                        }
                    }
                }
            }
            if let Some(href) = evidence_href.filter(|_| !revoked) {
                a {
                    class: "link-control",
                    href: "{href}",
                    onclick: {
                        let target = href.clone();
                        move |event: MouseEvent| crate::topic_links::follow_in_app(&event, &target)
                    },
                    "{t.get(Msg::WordingEvidenceLink)}"
                }
            }
            if can_use {
                p { id: "wording-clarification-use-help-{n}", "{t.get(Msg::WordingUseHelp)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "wording-clarification-use-{n}",
                        label: t.get(Msg::WordingUse { n }).into_owned(),
                        kind: ActionKind::Secondary,
                        busy: adopt_blocked,
                        described_by: Some(format!("wording-clarification-use-help-{n}")),
                        onclick: move |_| onuse.call(n),
                    }
                }
                if confirming {
                    p {
                        role: "alert",
                        tabindex: "-1",
                        onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                        {t.get(Msg::WordingReplaceNotice { n }).into_owned()}
                    }
                    div { class: "action-row",
                        ActionControl {
                            id: "wording-clarification-replace-{n}",
                            label: t.get(Msg::WordingReplace { n }).into_owned(),
                            kind: ActionKind::Primary,
                            onclick: move |_| onreplace.call(n),
                        }
                        ActionControl {
                            id: "wording-clarification-keep-{n}",
                            label: t.get(Msg::WordingKeep).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| onkeep.call(n),
                        }
                    }
                }
            } else if viewer_related && !clarification.unchanged && !stale.is_empty() {
                p { "{t.get(Msg::WordingRequestNew)}" }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use ideapot_wire::agreement::DecisionPremiseWire;
    use ideapot_wire::{
        AiStaleReasonWire, JobKindWire, JobOutcomeWire, MeaningChangePointWire, ProgressFrameWire,
        ProgressStageWire,
    };

    fn decision() -> DecisionWordingWire {
        DecisionWordingWire {
            wording_version: 1,
            topic_version: 7,
            wording: "Adopt a pilot".into(),
            conditions: Some("Reversible only".into()),
            uncertainty: None,
            recorded_by: "owner".into(),
            recorded_at_micros: 0,
            revision_reason: None,
            earlier_versions: vec![],
            premises: vec![DecisionPremiseWire {
                claim_id: Uuid::from_u128(44),
                claim: "Decisions are written down".into(),
                state: "Fact".into(),
                condition: None,
            }],
            premise_review: None,
            premise_chain_truncated: false,
        }
    }

    fn clarification(number: u32) -> WordingClarificationWire {
        WordingClarificationWire {
            number,
            topic_version: 7,
            wording_version: 1,
            unchanged: false,
            wording: "Synthetic clarified wording: Adopt a pilot".into(),
            conditions: Some("Synthetic clarified conditions: Reversible only".into()),
            uncertainty: None,
            change_points: vec![
                MeaningChangePointWire {
                    field: ClarifiedFieldWire::Wording,
                    point: "May narrow who it covers.".into(),
                },
                MeaningChangePointWire {
                    field: ClarifiedFieldWire::Conditions,
                    point: "May change when it applies.".into(),
                },
            ],
            premises_used: 1,
            premises_omitted: 0,
            perspective_omissions: Some(PerspectiveOmissionsWire::default()),
            stale: vec![],
        }
    }

    fn session(clarifications: Vec<WordingClarificationWire>, remaining: u32) -> AiSessionWire {
        AiSessionWire {
            automatic_runs: Vec::new(),
            claim_drafts: Vec::new(),
            session_id: Uuid::from_u128(9).to_string(),
            topic_id: "topic".into(),
            question_limit: 3,
            questions_used: 3 - remaining,
            remaining,
            exhausted: remaining == 0,
            resumed: false,
            turns: vec![],
            insights: vec![],
            summaries: vec![],
            breadth_depth_checks: vec![],
            wording_clarifications: clarifications,
        }
    }

    const UNKNOWN: &str = "The outcome of your suggestion request is unknown. Request again to confirm; the same request is reused.";

    fn retained() -> WordingClarificationRequestWire {
        WordingClarificationRequestWire {
            session_id: Uuid::from_u128(9).to_string(),
            command_id: Uuid::from_u128(10).to_string(),
            topic_version: 7,
            wording_version: 1,
        }
    }

    #[derive(Props, Clone, PartialEq)]
    struct RegionProps {
        session: Option<AiSessionWire>,
        viewer_related: bool,
        topic_version: u64,
        wording_version: u64,
        #[props(default)]
        request: ClarificationRequestState,
        #[props(default)]
        confirm: Option<u32>,
        #[props(default)]
        adopt_blocked: bool,
        #[props(default)]
        editor_changed: bool,
        #[props(default)]
        korean: bool,
    }

    #[component]
    fn RegionHarness(props: RegionProps) -> Element {
        let korean = props.korean;
        use_context_provider(move || {
            if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            }
        });
        let session = use_signal(|| props.session.clone());
        let request = use_signal(|| props.request.clone());
        let confirm = use_signal(|| props.confirm);
        let focus = use_signal(|| None::<String>);
        let away = use_signal(|| false);
        rsx! {
            WordingClarifications {
                topic_version: props.topic_version,
                wording_version: props.wording_version,
                viewer_related: props.viewer_related,
                session: props.session.is_some().then_some(session),
                request,
                confirm,
                focus,
                away,
                adopt_blocked: props.adopt_blocked,
                editor_changed: props.editor_changed,
                onrequest: move |_| {},
                onrecover: move |_| {},
                onuse: move |_| {},
                onreplace: move |_| {},
            }
        }
    }

    fn render(props: RegionProps) -> String {
        let mut dom = VirtualDom::new_with_props(RegionHarness, props);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn props(session: Option<AiSessionWire>, viewer_related: bool) -> RegionProps {
        RegionProps {
            session,
            viewer_related,
            topic_version: 7,
            wording_version: 1,
            request: ClarificationRequestState::default(),
            confirm: None,
            adopt_blocked: false,
            editor_changed: false,
            korean: false,
        }
    }

    const HEADING: &str = "AI wording suggestions (private)";
    const OPEN: &str =
        "Open your private session in Private AI facilitation to request a suggestion.";
    const EXHAUSTED: &str =
        "Your private session has no questions left, so a suggestion cannot be requested.";
    const NOT_RELATED_TEXT: &str = "Only related members can request an AI wording suggestion.";

    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
    }

    #[test]
    fn state_line_is_the_first_that_applies_and_heading_is_always_shown() {
        let unrelated = render(props(Some(session(vec![clarification(1)], 2)), false));
        assert!(unrelated.contains(HEADING));
        assert!(unrelated.contains("id=\"wording-clarification-help\""));
        assert!(unrelated.contains(NOT_RELATED_TEXT));
        assert!(!unrelated.contains("wording-clarification-request"));
        assert!(!unrelated.contains("Questions left"));
        // The viewer's own earlier suggestions stay readable, without adoption.
        assert!(unrelated.contains("AI suggestion 1 for decision wording v1 at Topic v7"));
        assert!(!unrelated.contains("wording-clarification-use-1"));
        assert!(!unrelated.contains("Request a new suggestion"));

        let no_session = render(props(None, true));
        assert!(no_session.contains(HEADING));
        assert!(no_session.contains(OPEN));
        assert!(!no_session.contains("wording-clarification-request"));
        assert!(!no_session.contains("wording-clarifications"));

        let unrelated_no_session = render(props(None, false));
        assert!(unrelated_no_session.contains(NOT_RELATED_TEXT));
        assert!(!unrelated_no_session.contains(OPEN));

        let open = render(props(Some(session(vec![], 2)), true));
        assert!(open.contains("Questions left in your private session: 2"));
        assert!(!open.contains("Remaining questions:"));
        let request = tag(&open, "wording-clarification-request");
        assert!(request.contains("aria-describedby=\"wording-clarification-help\""));
        assert!(open.contains("Suggest clearer wording for decision wording v1"));
        assert!(!open.contains("disabled"));
        assert!(!open.contains(EXHAUSTED));
        assert!(!open.contains("<ol"));
        for html in [&unrelated, &no_session] {
            assert!(!html.contains("role=\"status\""));
            assert!(!html.contains("wording-clarification-progress"));
        }
        // The request's empty progress line is the open region's only live
        // region: nothing is under way.
        assert_eq!(open.matches("role=\"status\"").count(), 1, "{open}");
        assert!(open.contains(IDLE_LINE), "{open}");
        for html in [&unrelated, &no_session, &open] {
            assert!(!html.contains("role=\"alert\""));
            assert!(!html.contains("<article"));
            assert!(!html.contains("wording-clarification-recover"));
        }
    }

    /// The empty progress line of a request that is not under way.
    const IDLE_LINE: &str = "<p id=\"wording-clarification-progress-line\" class=\"form-progress\"><span id=\"wording-clarification-progress\" role=\"status\"></span></p>";

    fn shown(stage: ProgressStageWire, elapsed_s: u32) -> Option<ProgressShown> {
        Some(ProgressShown {
            job: JobKindWire::WordingClarification,
            stage,
            elapsed_s,
        })
    }

    /// The region while a request is under way, `recovering` it from an
    /// unknown outcome or not.
    fn under_way(recovering: bool) -> RegionProps {
        let mut value = props(Some(session(vec![], 2)), true);
        value.request.pending = true;
        value.request.retry = Some(retained());
        value.request.unknown = recovering;
        value.request.progress = shown(ProgressStageWire::ModelWait, 2);
        value.request.waited = 1;
        value
    }

    /// The row (`div.action-row`) that holds the control `id`, from its
    /// opening tag to its end.
    fn row_of<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind("<div class=\"action-row").unwrap();
        let end = at + html[at..].find("</div>").unwrap();
        &html[start..end]
    }

    /// S5 (below): the progress line stands on its own row right below the
    /// row of the control that sends the request, the two one block of the
    /// region: below the request, or below the confirmation while it is shown
    /// (then the request's block has no line). Both rows are the plain ones
    /// and hold their button only. The stage alone is announced, the seconds
    /// outside it. There is one line at most, none while the session stops
    /// requesting or there is no request to send.
    #[test]
    fn wording_progress_line_sits_below_its_request() {
        const LINE: &str = "<p id=\"wording-clarification-progress-line\" class=\"form-progress\"><span id=\"wording-clarification-progress\" role=\"status\">Waiting for the AI model</span><span class=\"form-progress__elapsed\">3 seconds</span></p>";
        // The block of the control `id`: its plain row, then what follows the
        // row up to the block's end.
        let block = |html: &str, id: &str| {
            let row = row_of(html, id);
            assert!(row.starts_with("<div class=\"action-row\">"), "{html}");
            assert_eq!(row.matches("<button").count(), 1, "{row}");
            assert!(!row.contains("form-progress"), "{row}");
            let start = html.find(row).expect("the row");
            assert!(html[..start].ends_with("<div>"), "{html}");
            let after = &html[start + row.len()..];
            let after = after.strip_prefix("</div>").expect("the row ends");
            after[..after.find("</div>").expect("the block ends")].to_owned()
        };
        let html = render(under_way(false));
        assert!(!html.contains("action-row--beside"), "{html}");
        assert_eq!(block(&html, "wording-clarification-request"), LINE);
        assert_eq!(
            html.matches("wording-clarification-progress-line").count(),
            1
        );
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");

        // Confirming an unknown outcome: the line is below the confirmation.
        let html = render(under_way(true));
        assert!(!html.contains("action-row--beside"), "{html}");
        assert_eq!(block(&html, "wording-clarification-recover"), LINE);
        assert_eq!(block(&html, "wording-clarification-request"), "");
        assert_eq!(
            html.matches("wording-clarification-progress-line").count(),
            1
        );

        // Idle: the request's empty status element in the same place.
        let idle = render(props(Some(session(vec![], 2)), true));
        assert_eq!(block(&idle, "wording-clarification-request"), IDLE_LINE);

        // No line while the session stops requesting, nor without a request.
        let spent = render(props(Some(session(vec![], 0)), true));
        assert!(!spent.contains("wording-clarification-progress"), "{spent}");
        assert!(!spent.contains("action-row--beside"), "{spent}");
        for html in [
            render(props(None, true)),
            render(props(Some(session(vec![], 2)), false)),
        ] {
            assert!(!html.contains("wording-clarification-progress"), "{html}");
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

    /// S5: the request and the confirmation say `Working…` while a request
    /// runs, and are busy; each keeps one box for both labels: idle and busy
    /// it carries the same two labels and shows the one of its state.
    #[test]
    fn the_busy_label_is_working() {
        for (korean, working, stage_text) in [
            (false, "Working…", "Waiting for the AI model"),
            (true, "처리 중…", "AI 모델의 답을 기다리는 중"),
        ] {
            let t = Text::new(if korean {
                ideapot_wire::UiLocale::Ko
            } else {
                ideapot_wire::UiLocale::En
            });
            for (recovering, control, own) in [
                (
                    false,
                    "wording-clarification-request",
                    t.get(Msg::WordingRequest { version: 1 }).into_owned(),
                ),
                (
                    true,
                    "wording-clarification-recover",
                    t.get(Msg::WordingRecover).into_owned(),
                ),
            ] {
                let mut value = under_way(recovering);
                value.korean = korean;
                let html = render(value.clone());
                let button = tag(&html, control);
                assert!(button.contains("aria-busy=\"true\""), "{html}");
                assert_eq!(
                    steady_labels(&html, control),
                    (own.clone(), working.to_owned(), working.to_owned())
                );
                assert!(
                    html.contains(&format!("role=\"status\">{stage_text}</span>")),
                    "{html}"
                );
                // Idle (the same request no longer under way): the same two
                // labels, its own one shown.
                value.request.pending = false;
                value.request.progress = None;
                let idle = render(value);
                assert!(!tag(&idle, control).contains("aria-busy"), "{idle}");
                assert_eq!(
                    steady_labels(&idle, control),
                    (own.clone(), working.to_owned(), own)
                );
            }
        }
    }

    #[test]
    fn request_button_is_disabled_when_spent_paused_pending_or_unknown() {
        // Spent: blocked with the reason beside it, linked to the button.
        let spent = render(props(Some(session(vec![], 0)), true));
        assert!(spent.contains("Questions left in your private session: 0"));
        let button = tag(&spent, "wording-clarification-request");
        assert!(button.contains("aria-disabled=\"true\""), "{spent}");
        assert!(
            button.contains("aria-describedby=\"wording-clarification-request-reason wording-clarification-help\""),
            "{spent}"
        );
        assert!(
            spent.contains(&format!(
                "<p id=\"wording-clarification-request-reason\" class=\"action-reason\">{EXHAUSTED}</p>"
            )),
            "{spent}"
        );

        // Paused until it is resumed.
        let mut paused = session(vec![], 1);
        paused.exhausted = true;
        let html = render(props(Some(paused.clone()), true));
        assert!(
            tag(&html, "wording-clarification-request").contains("aria-disabled=\"true\""),
            "{html}"
        );
        assert!(html.contains(EXHAUSTED));
        paused.resumed = true;
        let resumed = render(props(Some(paused), true));
        assert!(!resumed.contains("disabled"), "{resumed}");
        assert!(!resumed.contains(EXHAUSTED), "{resumed}");

        // A request under way: busy, saying `Working…`, and no reason.
        let mut pending = props(Some(session(vec![], 2)), true);
        pending.request.pending = true;
        let html = render(pending);
        assert!(tag(&html, "wording-clarification-request").contains("disabled"));
        assert!(
            html.contains("<span class=\"action-control__text\">Working…</span></button>"),
            "{html}"
        );
        assert!(!html.contains(EXHAUSTED));

        // An unknown outcome: blocked, and described by the recovery's reason.
        let mut unknown = props(Some(session(vec![], 2)), true);
        unknown.request.unknown = true;
        unknown.request.error = Some(Msg::WordingUnknown);
        unknown.request.retry = Some(retained());
        let html = render(unknown);
        let button = tag(&html, "wording-clarification-request");
        assert!(button.contains("aria-disabled=\"true\""), "{html}");
        assert!(
            button.contains("aria-describedby=\"wording-clarification-recover-reason\""),
            "{html}"
        );
        assert!(
            !button.contains("wording-clarification-request-reason"),
            "{html}"
        );
        let error = tag(&html, "wording-clarification-error");
        assert!(error.contains("role=\"alert\""), "{html}");
        assert!(html.contains(UNKNOWN));
        assert!(html.contains("id=\"wording-clarification-recover\""));
        assert!(html.contains("Request again to confirm"));
    }

    #[test]
    fn recovery_is_shown_while_an_unknown_request_is_retained_whatever_the_state_line() {
        let mut state = ClarificationRequestState {
            retry: Some(retained()),
            pending: false,
            unknown: true,
            error: Some(Msg::WordingUnknown),
            ready: None,
            progress: None,
            waited: 0,
        };
        for (session, related) in [
            (None, true),
            (Some(session(vec![], 0)), true),
            (None, false),
        ] {
            let mut value = props(session, related);
            value.request = state.clone();
            let html = render(value);
            assert!(
                html.contains("id=\"wording-clarification-recover\""),
                "{html}"
            );
            // Recovery is in the region but outside any form.
            assert!(!html.contains("<form"));
        }
        state.pending = true;
        let mut value = props(None, true);
        value.request = state.clone();
        assert!(
            render(value).contains("<span class=\"action-control__text\">Working…</span></button>")
        );
        state.unknown = false;
        let mut value = props(None, true);
        value.request = state;
        assert!(!render(value).contains("wording-clarification-recover"));
    }

    #[test]
    fn list_renders_in_ledger_order_with_marker_body_points_inputs_and_adoption() {
        let mut second = clarification(2);
        second.premises_omitted = 2;
        second.premises_used = 0;
        let mut value = props(Some(session(vec![clarification(1), second], 1)), true);
        value.request.ready = Some(2);
        let html = render(value);
        let first = html.find("id=\"wording-clarification-1\"").unwrap();
        let second = html.find("id=\"wording-clarification-2\"").unwrap();
        assert!(first < second);
        assert!(html.contains("<ol id=\"wording-clarifications\""));
        assert_eq!(
            html.matches("data-clarification-status=\"current\"")
                .count(),
            2
        );
        let heading = tag(&html, "wording-clarification-1-heading");
        assert!(heading.contains("tabindex=\"-1\""), "{html}");
        assert!(html.contains(">AI suggestion 1 for decision wording v1 at Topic v7<"));
        assert_eq!(
            html.matches("data-component=\"ai-generated-not-agreement\"")
                .count(),
            2
        );
        assert!(html.contains(">AI generated (not agreement)<"));
        for text in [
            ">Suggested wording<",
            ">Synthetic clarified wording: Adopt a pilot<",
            ">Suggested conditions<",
            ">Synthetic clarified conditions: Reversible only<",
            ">Suggested uncertainty<",
            ">None stated<",
            ">Points where meaning or conditions may change<",
            ">Wording: May narrow who it covers.<",
            ">Conditions: May change when it applies.<",
            ">Inputs used: decision wording v1, its conditions and uncertainty, and 1 premise(s).<",
            ">Inputs used: decision wording v1, its conditions and uncertainty, and 0 premise(s).<",
            ">2 premise(s) were not given to the AI because of the input budget.<",
            "id=\"wording-clarification-use-help-1\"",
            "aria-describedby=\"wording-clarification-use-help-1\"",
            ">Use suggestion 1 in the refinement editor<",
            ">Use suggestion 2 in the refinement editor<",
        ] {
            assert!(html.contains(text), "{text}\n{html}");
        }
        assert_eq!(html.matches("because of the input budget").count(), 1);
        let ready = tag(&html, "wording-clarification-ready");
        assert!(ready.contains("role=\"status\""), "{html}");
        assert!(html.contains("<span>AI suggestion 2 is ready. Only you can see it.</span>"));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("<article"));
        assert!(!html.contains("Stale:"));
        assert!(!html.contains(&Uuid::from_u128(9).to_string()));
    }

    #[test]
    fn stale_suggestions_show_every_reason_in_order_and_cannot_be_used() {
        let mut evidence = clarification(1);
        evidence.stale = vec![
            AiStaleReasonWire::EvidenceRevised,
            AiStaleReasonWire::ClaimCorrected,
        ];
        let mut value = props(Some(session(vec![evidence], 1)), true);
        value.topic_version = 9;
        value.wording_version = 2;
        let html = render(value);
        assert!(html.contains("data-clarification-status=\"stale\""));
        let lines = [
            ">Stale: the decision wording is now v2. This suggestion was made for v1.<",
            ">Stale: the topic context is now Topic v9. This suggestion was made at Topic v7.<",
            ">Stale: Evidence changed — regenerate before use<",
            ">Stale: Claim corrected after an objection<",
        ];
        let positions: Vec<_> = lines
            .iter()
            .map(|line| html.find(line).unwrap_or_else(|| panic!("{line}\n{html}")))
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(!html.contains("wording-clarification-use-1"));
        assert!(html.contains(">Request a new suggestion for the current wording to use one.<"));
        // The request button follows the current wording.
        assert!(html.contains("Suggest clearer wording for decision wording v2"));

        // Only the topic context moved.
        let mut value = props(Some(session(vec![clarification(1)], 1)), true);
        value.topic_version = 8;
        let html = render(value);
        assert!(!html.contains("Stale: the decision wording"));
        assert!(html.contains(
            "Stale: the topic context is now Topic v8. This suggestion was made at Topic v7."
        ));
        assert!(!html.contains("wording-clarification-use-1"));
    }

    #[test]
    fn provenance_and_omissions_come_before_the_text_to_review() {
        let mut counted = clarification(1);
        counted.perspective_omissions = Some(PerspectiveOmissionsWire {
            unresolved_dissent: 1,
            condition: 0,
            uncertainty: 2,
            objection: 0,
        });
        let mut legacy = clarification(2);
        legacy.perspective_omissions = None;
        let html = render(props(Some(session(vec![counted, legacy], 1)), true));
        let scope = ">Given to the AI: only this decision wording, its conditions and uncertainty, and the premises linked to it.<";
        assert_eq!(html.matches(scope).count(), 2, "{html}");
        let omitted = ">Perspective records you can see but the AI was not given: 1 unresolved dissent, 2 uncertainties.<";
        let unrecorded = ">This suggestion was made before left-out perspectives were recorded, so it cannot say which were missing. Do not read it as covering every perspective.<";
        let first_text = html.find(">Suggested wording<").unwrap();
        assert!(html.find(omitted).unwrap() < first_text, "{html}");
        assert!(html.find(unrecorded).unwrap() > first_text, "{html}");
        assert!(!html.contains("No omitted perspectives are available to show"));
        // Every suggestion's origin comes before its text.
        assert!(html.find("ai-generated-not-agreement").unwrap() < first_text);
    }

    #[test]
    fn a_captured_empty_disclosure_does_not_claim_current_coverage() {
        let html = render(props(Some(session(vec![clarification(1)], 1)), true));
        assert!(
            html.contains(">No omitted perspectives are available to show.<"),
            "{html}"
        );
    }

    #[test]
    fn a_revoked_suggestion_shows_no_text_disclosure_or_use() {
        let mut revoked = clarification(1);
        revoked.stale = vec![AiStaleReasonWire::SourceWithdrawn];
        revoked.wording = String::new();
        revoked.conditions = None;
        revoked.change_points.clear();
        revoked.perspective_omissions = None;
        revoked.premises_used = 0;
        let html = render(props(Some(session(vec![revoked.clone()], 1)), true));
        assert!(is_revoked(&revoked));
        assert!(html.contains(
            ">The source of this suggestion is no longer available, so its text is not shown.<"
        ));
        assert!(html.contains("data-clarification-status=\"stale\""));
        for gone in [
            "Suggested wording",
            "Points where meaning",
            "Inputs used",
            ">AI generated (not agreement)<",
            "Perspective records you can see",
            "Given to the AI",
            "wording-clarification-use-1",
        ] {
            assert!(!html.contains(gone), "{gone}\n{html}");
        }
        assert!(html.contains(">Request a new suggestion for the current wording to use one.<"));
    }

    #[test]
    fn a_filled_editor_is_unusable_only_for_a_known_stale_or_revoked_source() {
        let mut changed = clarification(2);
        changed.stale = vec![AiStaleReasonWire::EvidenceRevised];
        let mut revoked = clarification(3);
        revoked.stale = vec![AiStaleReasonWire::OriginalLocationUnavailable];
        let read = session(vec![clarification(1), changed, revoked], 1);
        assert!(!adopted_source_unusable(&read, 1, 7, 1));
        assert!(adopted_source_unusable(&read, 2, 7, 1));
        assert!(adopted_source_unusable(&read, 3, 7, 1));
        // The decision or topic moved on since the suggestion was made.
        assert!(adopted_source_unusable(&read, 1, 8, 1));
        assert!(adopted_source_unusable(&read, 1, 7, 2));
        // A suggestion this read does not hold is not known to be unusable.
        assert!(!adopted_source_unusable(&read, 9, 7, 1));
    }

    #[test]
    fn unchanged_suggestion_has_only_the_notice_and_no_adoption() {
        let mut same = clarification(1);
        same.unchanged = true;
        same.change_points.clear();
        let html = render(props(Some(session(vec![same.clone()], 1)), true));
        assert!(html.contains(">The AI did not suggest different wording.<"));
        assert!(!html.contains("Suggested wording"));
        assert!(!html.contains("Points where meaning"));
        assert!(!html.contains("wording-clarification-use-1"));
        assert!(!html.contains("Request a new suggestion"));
        assert!(html.contains("Inputs used: decision wording v1"));
        assert!(!adoptable(&same, 7, 1, true));
    }

    #[test]
    fn replacement_confirmation_and_blocked_adoption_render() {
        let mut value = props(Some(session(vec![clarification(1)], 1)), true);
        value.confirm = Some(1);
        // Without unsaved changes there is nothing to confirm.
        let html = render(value.clone());
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("Replace with suggestion"));
        value.editor_changed = true;
        let html = render(value);
        assert!(html.contains("role=\"alert\""));
        assert!(html.contains(">Using suggestion 1 replaces your unsaved refinement.<"));
        assert!(html.contains(">Replace with suggestion 1<"));
        assert!(html.contains(">Keep my refinement<"));
        assert!(
            html.find("wording-clarification-use-1").unwrap()
                < html.find("Using suggestion 1 replaces").unwrap()
        );
        let mut value = props(Some(session(vec![clarification(1)], 1)), true);
        value.adopt_blocked = true;
        let html = render(value);
        assert!(tag(&html, "wording-clarification-use-1").contains("disabled"));
    }

    #[test]
    fn failures_map_to_exact_text_and_only_conflict_resets_the_request() {
        let en = Text::english();
        for (server, shown) in [
            ("request conflicts with current state", "The suggestion was not made: the topic or the decision wording changed. No question was used."),
            ("question budget exhausted", "The suggestion was not made: your private session has no questions left."),
            ("request denied", "The suggestion was not made: AI processing is not approved for this topic. No question was used."),
            ("AI response unavailable", "The suggestion could not be made. No question was used; try again."),
            (crate::machine_text::NOT_RELATED, crate::machine_text::NOT_RELATED),
            (crate::machine_text::NO_WORDING, crate::machine_text::NO_WORDING),
            (
                crate::machine_text::SOURCE_NOT_SENT,
                "Nothing was sent: this request used material whose source cannot be sent to the AI. No question was used, and you do not need to retry.",
            ),
            ("not found", "Topic unavailable"),
            ("session unavailable", UNKNOWN),
        ] {
            let error = ServerFnError::new(server);
            assert_eq!(en.get(clarification_failure(&error)), shown, "{server}");
            assert_eq!(
                failure_resets_request(&error),
                server == "request conflicts with current state"
            );
        }
        for sentence in [
            crate::machine_text::MODEL_CALL_INTERRUPTED,
            crate::machine_text::MODEL_CALL_CONFLICT,
            crate::machine_text::MODEL_CALL_DENIED,
            crate::machine_text::MODEL_CALL_UNAVAILABLE,
        ] {
            let error = ServerFnError::new(sentence);
            assert_eq!(
                clarification_failure(&error),
                crate::machine_text::model_call_failure(sentence).unwrap()
            );
            assert_eq!(
                failure_resets_request(&error),
                sentence != crate::machine_text::MODEL_CALL_INTERRUPTED,
                "{sentence}"
            );
        }
        let lost = ServerFnError::StreamError("lost response".into());
        assert_eq!(clarification_failure(&lost), Msg::WordingUnknown);
        assert!(!failure_resets_request(&lost));
    }

    #[test]
    fn retry_reuses_the_command_only_for_the_same_session_and_versions() {
        let session_id = Uuid::from_u128(9).to_string();
        let first = next_request(None, &session_id, 7, 1);
        assert_eq!((first.topic_version, first.wording_version), (7, 1));
        assert_eq!(first.session_id, session_id);
        assert!(Uuid::parse_str(&first.command_id).is_ok());
        assert_eq!(next_request(Some(&first), &session_id, 7, 1), first);
        for (session, topic, wording) in [
            (session_id.as_str(), 8, 1),
            (session_id.as_str(), 7, 2),
            ("other", 7, 1),
        ] {
            let next = next_request(Some(&first), session, topic, wording);
            assert_ne!(next.command_id, first.command_id);
            assert_eq!(
                (
                    next.session_id.as_str(),
                    next.topic_version,
                    next.wording_version
                ),
                (session, topic, wording)
            );
        }
    }

    #[test]
    fn adoption_fills_the_editor_from_the_current_decision_with_a_blank_reason() {
        let decision = decision();
        let refinement = adopted_refinement(7, &decision, &clarification(3));
        assert_eq!(refinement.base, RefinementBase::from_decision(7, &decision));
        assert_eq!(refinement.base.premises, [Uuid::from_u128(44)]);
        assert_eq!(refinement.base.wording_version, 1);
        assert_eq!(
            refinement.fields,
            RefinementFields {
                wording: "Synthetic clarified wording: Adopt a pilot".into(),
                conditions: "Synthetic clarified conditions: Reversible only".into(),
                uncertainty: String::new(),
            }
        );
        assert!(refinement.reason.is_empty());
        assert_eq!(refinement.adopted_from, Some(3));
        assert!(refinement.retry.is_none());
        assert!(!refinement.pending && !refinement.unknown && refinement.error.is_none());
        assert!(refinement.changed());
        // The submitted revision is the 5.5 request: base versions and premises,
        // the person's own reason, no AI key.
        let mut submitted = refinement.clone();
        submitted.reason = "Clearer scope".into();
        let request = submitted.request(Uuid::from_u128(101));
        assert!(matches!(
            &request.action,
            ideapot_wire::agreement::AgreementActionWire::ReviseDecision {
                topic_version: 7,
                wording_version: 1,
                premises,
                reason,
                ..
            } if premises == &[Uuid::from_u128(44)] && reason == "Clearer scope"
        ));
        let manual = Refinement {
            adopted_from: None,
            ..submitted.clone()
        };
        assert_eq!(manual.request(Uuid::from_u128(101)).action, request.action);
    }

    #[test]
    fn a_changed_open_editor_is_not_replaced_before_confirmation() {
        let decision = decision();
        let base = RefinementBase::from_decision(7, &decision);
        assert_eq!(adoption_step(None, false), AdoptionStep::Open);
        let untouched = Refinement::start(base.clone());
        assert_eq!(adoption_step(Some(&untouched), false), AdoptionStep::Open);
        // A typed reason alone is not a field change (5.5 `field_changes`).
        let mut reason_only = untouched.clone();
        reason_only.reason = "Mine".into();
        assert_eq!(adoption_step(Some(&reason_only), false), AdoptionStep::Open);
        let mut edited = untouched.clone();
        edited.fields.wording.push('!');
        assert_eq!(adoption_step(Some(&edited), false), AdoptionStep::Confirm);
        assert_eq!(adoption_step(Some(&edited), true), AdoptionStep::Open);
        for (pending, unknown) in [(true, false), (false, true)] {
            let mut busy = edited.clone();
            busy.pending = pending;
            busy.unknown = unknown;
            assert_eq!(adoption_step(Some(&busy), true), AdoptionStep::Blocked);
            assert_eq!(adoption_step(Some(&busy), false), AdoptionStep::Blocked);
        }
    }

    /// The `StaleNotice` body before `stale_reason_label` was extracted.
    #[component]
    fn Legacy(reasons: Vec<AiStaleReasonWire>) -> Element {
        if reasons.is_empty() {
            return rsx! {};
        }
        let deletion = reasons.contains(&AiStaleReasonWire::SourceDeletionRequested);
        rsx! {
            div { "data-component": "ai-stale", role: "status", class: "ai-stale",
                for reason in reasons {
                    p {
                        match reason {
                            AiStaleReasonWire::EvidenceRevised => "Evidence changed — regenerate before use",
                            AiStaleReasonWire::SourceWithdrawn => "Source withdrawn",
                            AiStaleReasonWire::OriginalLocationUnavailable => "Original location unavailable",
                            AiStaleReasonWire::DependsOnStaleAnswer => "Depends on a stale answer",
                            AiStaleReasonWire::ClaimCorrected => "Claim corrected after an objection",
                            AiStaleReasonWire::InvariantRevised => "Invariant revised",
                            AiStaleReasonWire::SourceDeletionRequested => "Made from an original whose deletion was requested",
                        }
                    }
                }
                if deletion {
                    p { "The text of this output is withheld. It cannot be read, used as context, selected or shared. This does not mean it has been deleted." }
                } else {
                    p { "This historical output cannot be used as context, selected, or shared. Ask the question again or generate a new summary using current inputs. Current permissions, processing approval, and the question budget apply." }
                }
            }
        }
    }

    #[component]
    fn Shared(reasons: Vec<AiStaleReasonWire>) -> Element {
        rsx! { crate::ai_output::StaleNotice { reasons } }
    }

    #[test]
    fn stale_notice_output_is_unchanged_by_the_shared_label() {
        let all = vec![
            AiStaleReasonWire::EvidenceRevised,
            AiStaleReasonWire::SourceWithdrawn,
            AiStaleReasonWire::OriginalLocationUnavailable,
            AiStaleReasonWire::DependsOnStaleAnswer,
            AiStaleReasonWire::ClaimCorrected,
            AiStaleReasonWire::InvariantRevised,
            AiStaleReasonWire::SourceDeletionRequested,
        ];
        for reasons in [vec![], all] {
            let mut legacy = VirtualDom::new_with_props(
                Legacy,
                LegacyProps {
                    reasons: reasons.clone(),
                },
            );
            legacy.rebuild_in_place();
            let mut current = VirtualDom::new_with_props(Shared, SharedProps { reasons });
            current.rebuild_in_place();
            assert_eq!(dioxus_ssr::render(&current), dioxus_ssr::render(&legacy));
        }
    }

    // ── The state is the frame's ──

    #[derive(Clone, Copy)]
    struct ShownProbe {
        shown: Signal<bool>,
        /// The frame's suggestion state and private session, as the harness's
        /// frame holds them.
        held: Signal<Option<(SuggestionState, Signal<Option<AiSessionWire>>)>>,
    }

    /// The decision screen as production draws it (`TopicAgreement` and its
    /// body, on the frame's state): shown, then taken away and put back, with
    /// the request's unknown outcome set in the frame.
    #[component]
    fn OutlivesHarness() -> Element {
        use crate::member_states::tests as states;
        let probe = use_context::<ShownProbe>();
        use_context_provider(|| ideapot_wire::UiLocale::En);
        let mut mine = states::understanding();
        mine.topic_version = 7;
        let mut together = states::agreement(vec![
            states::member("owner", true),
            states::member("observer", false),
        ]);
        together.topic_version = 7;
        together.decision = Some(states::decision());
        let frame = crate::test_support::provide_frame_reads(
            &fixtures::topic_data(vec![]),
            Some(mine),
            Some(together),
        );
        let suggestions = frame.suggestions;
        use_hook(|| {
            let mut slot = frame.assistant.session;
            slot.set(Some(session(vec![], 2)));
            let mut request = suggestions.request;
            request.write().unknown = true;
            request.write().retry = Some(retained());
            request.write().error = Some(Msg::WordingUnknown);
            let mut held = probe.held;
            held.set(Some((suggestions, frame.assistant.session)));
        });
        rsx! {
            if (probe.shown)() {
                crate::agreement::TopicAgreement { private_session: Some(frame.assistant.session) }
            } else {
                p { "elsewhere" }
            }
        }
    }

    fn outlives_dom() -> (VirtualDom, ShownProbe) {
        let mut dom = VirtualDom::new(OutlivesHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || ShownProbe {
            shown: Signal::new(true),
            held: Signal::new(None),
        });
        dom.provide_root_context(probe);
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        (dom, probe)
    }

    fn show(dom: &mut VirtualDom, probe: ShownProbe, shown: bool) {
        dom.in_runtime(|| {
            let mut slot = probe.shown;
            slot.set(shown);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }

    #[test]
    fn the_suggestion_request_state_outlives_the_decision_screen() {
        let (mut dom, probe) = outlives_dom();
        let first = dioxus_ssr::render(&dom);
        assert!(
            first.contains("id=\"wording-clarification-recover\""),
            "{first}"
        );
        assert!(first.contains(UNKNOWN), "{first}");
        // The screen is left: the whole region is gone.
        show(&mut dom, probe, false);
        let away = dioxus_ssr::render(&dom);
        assert!(away.contains("elsewhere"), "{away}");
        assert!(!away.contains("wording-clarification-recover"), "{away}");
        // And back: the same unknown outcome and the same recovery.
        show(&mut dom, probe, true);
        let back = dioxus_ssr::render(&dom);
        assert!(
            back.contains("id=\"wording-clarification-recover\""),
            "{back}"
        );
        assert!(back.contains(UNKNOWN), "{back}");
        assert!(
            tag(&back, "wording-clarification-request").contains("aria-disabled=\"true\""),
            "{back}"
        );
    }

    /// A suggestion arrives for the request the frame sent: what is left of
    /// its focus, and the number it was told as.
    fn arrival(leave: bool) -> (Option<String>, Option<u32>) {
        let (mut dom, probe) = outlives_dom();
        if leave {
            show(&mut dom, probe, false);
        }
        dom.in_runtime(|| {
            let (state, slot) = (probe.held)().expect("the harness set the state");
            let started = *state.generation.peek();
            settle(
                state.request,
                slot,
                state.focus,
                state.away,
                state.generation,
                started,
                Ok(session(vec![clarification(1)], 1)),
            );
        });
        if leave {
            // Coming back much later does not pull the focus to the old suggestion.
            show(&mut dom, probe, true);
        }
        dom.in_runtime(|| {
            let (state, _) = (probe.held)().expect("the harness set the state");
            ((state.focus)(), (state.request)().ready)
        })
    }

    #[test]
    fn a_suggestion_arriving_after_the_screen_was_left_lands_no_focus_and_no_ready_line() {
        // Positive control: with the screen here the new suggestion takes the focus.
        let (focus, ready) = arrival(false);
        assert_eq!(focus.as_deref(), Some("wording-clarification-1-heading"));
        assert_eq!(ready, Some(1));
        // After the screen was left no focus waits and no ready line is told,
        // also on return; the suggestion itself is in the session.
        let (focus, ready) = arrival(true);
        assert_eq!(focus, None);
        assert_eq!(ready, None);
    }

    /// The ready sentence of the request the frame sent, as the decision
    /// screen is left, comes back and a new suggestion is requested.
    #[test]
    fn the_ready_sentence_ends_on_leaving_and_on_the_next_request() {
        const READY: &str = "id=\"wording-clarification-ready\"";
        let (mut dom, probe) = outlives_dom();
        let ready_now = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                let (state, _) = (probe.held)().expect("the harness set the state");
                (state.request)().ready
            })
        };
        dom.in_runtime(|| {
            let (state, slot) = (probe.held)().expect("the harness set the state");
            let started = *state.generation.peek();
            settle(
                state.request,
                slot,
                state.focus,
                state.away,
                state.generation,
                started,
                Ok(session(vec![clarification(1)], 1)),
            );
        });
        show(&mut dom, probe, true);
        assert_eq!(ready_now(&mut dom), Some(1));
        assert!(dioxus_ssr::render(&dom).contains(READY));
        // Leaving and returning: the sentence is gone, the suggestion stays.
        show(&mut dom, probe, false);
        assert_eq!(ready_now(&mut dom), None);
        show(&mut dom, probe, true);
        let back = dioxus_ssr::render(&dom);
        assert!(!back.contains(READY), "{back}");
        assert!(back.contains("id=\"wording-clarification-1\""), "{back}");
        // A new request is the follow-up change: a sentence told by the
        // answer before it ends with it.
        dom.in_runtime(|| {
            let (state, _) = (probe.held)().expect("the harness set the state");
            let mut request = state.request;
            request.write().ready = Some(1);
        });
        dom.in_scope(ScopeId::ROOT, || {
            let (state, _) = (probe.held)().expect("the harness set the state");
            state.request(retained());
        });
        assert_eq!(ready_now(&mut dom), None);
    }

    #[test]
    fn the_ready_sentence_ends_once_the_topic_moved_past_the_suggestion() {
        let mut value = props(Some(session(vec![clarification(1)], 1)), true);
        value.request.ready = Some(1);
        // Positive control: the suggestion was made at the topic version shown.
        assert!(render(value.clone()).contains("id=\"wording-clarification-ready\""));
        // Another member's change raised the topic: the sentence is gone, the
        // suggestion stays (as history).
        value.topic_version = 8;
        let html = render(value);
        assert!(!html.contains("wording-clarification-ready"), "{html}");
        assert!(html.contains("id=\"wording-clarification-1\""), "{html}");
    }

    #[derive(Clone, Copy)]
    struct CellsProbe {
        /// What a settlement left: (retry kept, unknown, ready, focus, session
        /// holds the suggestion).
        left: Signal<String>,
    }

    /// An answer that arrives for a request sent in `started`'s generation,
    /// after `resets` refusals of the topic.
    #[component]
    fn SettleHarness(started: u64, resets: u64, ok: bool) -> Element {
        let probe = use_context::<CellsProbe>();
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let suggestions = frame.suggestions;
        use_hook(|| {
            let mut slot = frame.assistant.session;
            slot.set(Some(session(vec![], 2)));
            let mut request = suggestions.request;
            request.write().pending = true;
            request.write().retry = Some(retained());
            for _ in 0..resets {
                // A refusal of the topic: the request that was in flight is
                // not the frame's any more.
                let mut state = suggestions.request;
                state.write().pending = true;
                suggestions.reset();
                state.write().pending = true;
                state.write().retry = Some(retained());
            }
            let result = if ok {
                Ok(session(vec![clarification(1)], 1))
            } else {
                Err(ServerFnError::StreamError("lost".into()))
            };
            settle(
                suggestions.request,
                frame.assistant.session,
                suggestions.focus,
                suggestions.away,
                suggestions.generation,
                started,
                result,
            );
        });
        let request = (suggestions.request)();
        let focus = (suggestions.focus)();
        let held = frame
            .assistant
            .session
            .read()
            .as_ref()
            .is_some_and(|current| !current.wording_clarifications.is_empty());
        let text = format!(
            "retry={} pending={} unknown={} ready={:?} focus={focus:?} held={held}",
            request.retry.is_some(),
            request.pending,
            request.unknown,
            request.ready,
        );
        let mut left = probe.left;
        if *left.peek() != text {
            left.set(text.clone());
        }
        rsx! { p { "{text}" } }
    }

    fn settled(started: u64, resets: u64, ok: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            SettleHarness,
            SettleHarnessProps {
                started,
                resets,
                ok,
            },
        );
        let probe = dom.in_scope(ScopeId::ROOT, || CellsProbe {
            left: Signal::new(String::new()),
        });
        dom.provide_root_context(probe);
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn a_late_answer_after_a_refusal_settles_nothing() {
        // Positive control: an answer for the current generation lands.
        let landed = settled(0, 0, true);
        assert!(
            landed.contains("retry=false pending=false unknown=false ready=Some(1) focus=Some(&#34;wording-clarification-1-heading&#34;) held=true"),
            "{landed}"
        );
        // A lost answer leaves the outcome unknown and the request retained.
        let lost = settled(0, 0, false);
        assert!(
            lost.contains("retry=true pending=false unknown=true ready=None focus=None held=false"),
            "{lost}"
        );
        // After a refusal of the topic the answer to the earlier request is
        // dropped: nothing lands, nothing is cleared, and nothing is left unknown.
        let late = settled(0, 1, true);
        assert!(
            late.contains("retry=true pending=true unknown=false ready=None focus=None held=false"),
            "{late}"
        );
        let late_loss = settled(0, 1, false);
        assert!(
            late_loss
                .contains("retry=true pending=true unknown=false ready=None focus=None held=false"),
            "{late_loss}"
        );
    }

    #[test]
    fn a_landed_attempt_ends_only_its_own_wait() {
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || {
            let focus = Signal::new(Some(heading_id(2)));
            // Suggestion 1's attempt completes after suggestion 2 settled: the
            // wait for suggestion 2's heading stands.
            landed(focus, &heading_id(1));
            assert_eq!(focus(), Some(heading_id(2)));
            // Positive control: the attempt for the heading that waits ends it.
            landed(focus, &heading_id(2));
            assert_eq!(focus(), None);
        });
    }

    #[derive(Clone, Copy)]
    struct GoneProbe {
        shown: Signal<bool>,
    }

    /// The region alone (no form of the screen around it), shown and then gone.
    #[component]
    fn GoneHarness() -> Element {
        let probe = use_context::<GoneProbe>();
        let request = use_signal(ClarificationRequestState::default);
        let confirm = use_signal(|| None::<u32>);
        let focus = use_signal(|| None::<String>);
        let away = use_signal(|| false);
        rsx! {
            if (probe.shown)() {
                WordingClarifications {
                    topic_version: 7,
                    wording_version: 1,
                    viewer_related: true,
                    session: None,
                    request,
                    confirm,
                    focus,
                    away,
                    adopt_blocked: false,
                    editor_changed: false,
                    onrequest: move |_| {},
                    onrecover: move |_| {},
                    onuse: move |_| {},
                    onreplace: move |_| {},
                }
            } else {
                p { "elsewhere" }
            }
        }
    }

    #[test]
    fn the_region_cancels_its_scheduled_focus_when_the_screen_is_left() {
        crate::section_scroll::CANCELLED_FOCUS_SCOPES
            .with(|cancelled| cancelled.borrow_mut().clear());
        let mut dom = VirtualDom::new(GoneHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || GoneProbe {
            shown: Signal::new(true),
        });
        dom.provide_root_context(probe);
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        // Positive control: shown, nothing is cancelled.
        assert!(crate::section_scroll::CANCELLED_FOCUS_SCOPES
            .with(|cancelled| cancelled.borrow().is_empty()));
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        assert_eq!(
            crate::section_scroll::CANCELLED_FOCUS_SCOPES
                .with(|cancelled| cancelled.borrow().len()),
            1
        );
    }

    #[test]
    fn a_suggestion_request_without_a_result_is_one_unconfirmed_step() {
        use crate::work_mode::Held;
        let step = Held {
            unsent: 0,
            unconfirmed: 1,
        };
        assert_eq!(
            held_by_suggestion(&ClarificationRequestState::default()),
            Held::default()
        );
        assert_eq!(
            held_by_suggestion(&ClarificationRequestState {
                pending: true,
                ..ClarificationRequestState::default()
            }),
            step
        );
        assert_eq!(
            held_by_suggestion(&ClarificationRequestState {
                unknown: true,
                retry: Some(retained()),
                ..ClarificationRequestState::default()
            }),
            step
        );
        // A definite failure keeps nothing.
        assert_eq!(
            held_by_suggestion(&ClarificationRequestState {
                error: Some(Msg::WordingFailUnavailable),
                ..ClarificationRequestState::default()
            }),
            Held::default()
        );
    }

    #[derive(Clone, Copy)]
    struct StateProbe {
        /// The frame's suggestion state and the private session it reads
        /// answers into.
        held: Signal<Option<(SuggestionState, Signal<Option<AiSessionWire>>)>>,
    }

    /// The frame's suggestion state, created as the topic frame creates it.
    #[component]
    fn StateHarness() -> Element {
        let probe = use_context::<StateProbe>();
        let session = use_signal(|| Some(session(vec![], 2)));
        let state = use_suggestion_state(session);
        use_hook(|| {
            let mut held = probe.held;
            held.set(Some((state, session)));
        });
        rsx! {}
    }

    fn state_dom() -> (VirtualDom, StateProbe) {
        let mut dom = VirtualDom::new(StateHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || StateProbe {
            held: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        (dom, probe)
    }

    /// The frame sent `retained()`: under way, nothing shown yet.
    fn sent(state: SuggestionState) {
        let mut request = state.request;
        request.with_mut(|current| {
            current.pending = true;
            current.retry = Some(retained());
            current.error = None;
        });
    }

    /// G8: a stage shows only while its request is under way: settling,
    /// whatever the answer, and a refusal of the topic clear it, and a
    /// report that arrives after them (or for the generation before a
    /// refusal) shows nothing.
    #[test]
    fn wording_progress_is_cleared_on_settle_and_reset() {
        let (dom, probe) = state_dom();
        dom.in_runtime(|| {
            let (state, slot) = (probe.held)().expect("the harness set the state");
            let progress = || state.request.peek().progress;
            let model_wait = shown(ProgressStageWire::ModelWait, 1).unwrap();
            let recording = shown(ProgressStageWire::Recording, 4).unwrap();
            for result in [
                Err(ServerFnError::StreamError("lost".into())),
                Err(ServerFnError::new(crate::machine_text::REQUEST_CONFLICT)),
                Ok(session(vec![clarification(1)], 1)),
            ] {
                sent(state);
                let started = *state.generation.peek();
                reported(state.request, state.generation, started, model_wait);
                assert_eq!(progress(), Some(model_wait));
                let mut request = state.request;
                request.write().waited = 3;
                reported(state.request, state.generation, started, recording);
                assert_eq!(progress(), Some(recording));
                assert_eq!(state.request.peek().waited, 0, "a new stage counts again");
                let answer = format!("{result:?}");
                settle(
                    state.request,
                    slot,
                    state.focus,
                    state.away,
                    state.generation,
                    started,
                    result,
                );
                assert_eq!(progress(), None, "{answer}");
                assert_eq!(state.request.peek().waited, 0, "{answer}");
                // A report after the answer shows nothing.
                reported(state.request, state.generation, started, model_wait);
                assert_eq!(progress(), None, "{answer}");
            }
            // A refusal of the topic clears the stage of the request under way,
            // and what that request still reports shows nothing.
            sent(state);
            let before = *state.generation.peek();
            reported(state.request, state.generation, before, model_wait);
            assert_eq!(progress(), Some(model_wait));
            state.reset();
            assert_eq!(progress(), None);
            sent(state);
            reported(state.request, state.generation, before, recording);
            assert_eq!(progress(), None);
            // Positive control: the request of the current generation shows.
            let now = *state.generation.peek();
            assert_ne!(now, before);
            reported(state.request, state.generation, now, recording);
            assert_eq!(progress(), Some(recording));
        });
    }

    /// `frames` as the response stream of a suggestion request, in chunks of
    /// three bytes, ending after them.
    fn stream_of(frames: &[ProgressFrameWire]) -> dioxus::fullstack::ByteStream {
        let mut body = ideapot_wire::PROGRESS_MAGIC.to_vec();
        for frame in frames {
            body.extend(ideapot_wire::encode_frame(frame).expect("a frame"));
        }
        let (sender, receiver) = futures_channel::mpsc::unbounded();
        for chunk in body.chunks(3) {
            sender
                .unbounded_send(dioxus::fullstack::body::Bytes::copy_from_slice(chunk))
                .expect("an open channel");
        }
        dioxus::fullstack::ByteStream::new(receiver)
    }

    /// G10: a suggestion whose stream ends without its outcome (whatever
    /// stages it reported) is an unknown outcome: the region says so, keeps
    /// the same request to confirm it with, and its stage is gone; with its
    /// outcome the suggestion is ready.
    #[tokio::test]
    async fn a_stream_without_completed_is_an_unknown_outcome() {
        let progress = |stage, elapsed_s| ProgressFrameWire::Progress {
            schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
            job: JobKindWire::WordingClarification,
            stage,
            elapsed_s,
        };
        let mut seen = Vec::new();
        let lost = crate::job_progress::read_job_reporting(
            stream_of(&[
                progress(ProgressStageWire::ContextAssembly, 0),
                progress(ProgressStageWire::ModelWait, 1),
            ]),
            |shown| seen.push(shown),
        )
        .await;
        assert_eq!(
            seen,
            [
                shown(ProgressStageWire::ContextAssembly, 0).unwrap(),
                shown(ProgressStageWire::ModelWait, 1).unwrap(),
            ]
        );
        let answered = crate::job_progress::read_job_reporting(
            stream_of(&[
                progress(ProgressStageWire::Recording, 2),
                ProgressFrameWire::Completed {
                    schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
                    outcome: JobOutcomeWire::Answered {
                        session: session(vec![clarification(1)], 1),
                    },
                },
            ]),
            |_| {},
        )
        .await;
        let (dom, probe) = state_dom();
        dom.in_runtime(|| {
            let (state, slot) = (probe.held)().expect("the harness set the state");
            sent(state);
            let started = *state.generation.peek();
            for stage in &seen {
                reported(state.request, state.generation, started, *stage);
            }
            assert_eq!(state.request.peek().progress, seen.last().copied());
            settle(
                state.request,
                slot,
                state.focus,
                state.away,
                state.generation,
                started,
                lost,
            );
            let left = state.request.peek().clone();
            assert!(left.unknown, "{left:?}");
            assert_eq!(left.error, Some(Msg::WordingUnknown));
            assert_eq!(left.retry, Some(retained()));
            assert_eq!(left.progress, None);
            assert!(!left.pending);
            // The same request confirms it: with its outcome, the suggestion.
            sent(state);
            settle(
                state.request,
                slot,
                state.focus,
                state.away,
                state.generation,
                started,
                answered,
            );
            let left = state.request.peek().clone();
            assert!(!left.unknown, "{left:?}");
            assert_eq!(left.ready, Some(1));
            assert_eq!(left.retry, None);
        });
    }
}
