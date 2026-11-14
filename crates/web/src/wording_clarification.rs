// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-08 AI wording suggestions: the requester's own, private suggestions for
//! clearer decision wording, conditions and uncertainty. The data comes from
//! the page's S-03 private session payload; a suggestion only ever fills the
//! 5.5 refinement editor, where a person edits it and submits it as their own.
//! The list is `ol`/`li`, never `article` (S-03 turns are counted as articles).
use crate::wording_refinement::{Refinement, RefinementBase, RefinementFields};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::DecisionWordingWire;
use ideapot_wire::{
    AiSessionWire, ClarifiedFieldWire, WordingClarificationRequestWire, WordingClarificationWire,
};

pub(crate) const UNKNOWN: &str = "The outcome of your suggestion request is unknown. Request again to confirm; the same request is reused.";
const NOT_RELATED: &str = "Only related members can request an AI wording suggestion.";
const NO_WORDING: &str = "There is no decision wording to clarify.";
const HELP_ID: &str = "wording-clarification-help";

/// Requests an AI wording suggestion for the stored decision wording version
/// the owner is looking at. A non-owner or unknown session gets the same
/// "not found" as a missing one.
#[server]
pub async fn suggest_wording_clarification(
    request: WordingClarificationRequestWire,
) -> Result<AiSessionWire, ServerFnError> {
    let WordingClarificationRequestWire {
        session_id,
        command_id,
        topic_version,
        wording_version,
    } = request;
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?;
    if state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(ServerFnError::new("request denied"));
    }
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    ideapot_application::suggest_wording_clarification(
        &ideapot_application::AiSessionModelPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            workbench: state
                .workbench_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            content: state
                .topic_content
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            model: state
                .ai_model
                .as_deref()
                .ok_or_else(|| ServerFnError::new("AI response unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::SuggestWordingClarificationRequest {
            session_id,
            command_id,
            topic_version,
            wording_version,
            model_id,
            input_budget: state.ai_context_input_budget,
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    let (_, view) = crate::routes::owned_ai_session(&session_id.to_string()).await?;
    crate::routes::session_payload(view).await
}

/// The wire form of the owner's stored suggestions; numbers only, no ids.
#[cfg(feature = "server")]
pub(crate) fn clarification_wires(
    views: Vec<ideapot_application::WordingClarificationView>,
) -> Vec<WordingClarificationWire> {
    use ideapot_application::ClarifiedField;
    views
        .into_iter()
        .map(|view| WordingClarificationWire {
            number: view.number,
            topic_version: view.topic_version,
            wording_version: view.wording_version,
            unchanged: view.unchanged,
            wording: view.wording,
            conditions: view.conditions,
            uncertainty: view.uncertainty,
            change_points: view
                .change_points
                .into_iter()
                .map(|point| ideapot_wire::MeaningChangePointWire {
                    field: match point.field {
                        ClarifiedField::Wording => ClarifiedFieldWire::Wording,
                        ClarifiedField::Conditions => ClarifiedFieldWire::Conditions,
                        ClarifiedField::Uncertainty => ClarifiedFieldWire::Uncertainty,
                    },
                    point: point.point,
                })
                .collect(),
            premises_used: view.premises_used,
            premises_omitted: view.premises_omitted,
            stale: view.stale,
        })
        .collect()
}

/// The browser's text for a refused or lost request. Anything that is not a
/// definitive server answer leaves the outcome unknown.
pub(crate) fn clarification_failure(error: &ServerFnError) -> String {
    let ServerFnError::ServerError { message, .. } = error else {
        return UNKNOWN.into();
    };
    match message.as_str() {
        "request conflicts with current state" => "The suggestion was not made: the topic or the decision wording changed. No question was used.",
        "question budget exhausted" => "The suggestion was not made: your private session has no questions left.",
        "request denied" => "The suggestion was not made: AI processing is not approved for this topic. No question was used.",
        "AI response unavailable" => "The suggestion could not be made. No question was used; try again.",
        NOT_RELATED => NOT_RELATED,
        NO_WORDING => NO_WORDING,
        "not found" => "Topic unavailable",
        _ => UNKNOWN,
    }
    .into()
}

/// Only a definitive conflict ends the retained command identity; any other
/// failure keeps it so a retry can never spend a second question.
pub(crate) fn failure_resets_request(error: &ServerFnError) -> bool {
    matches!(error, ServerFnError::ServerError { message, .. } if message == "request conflicts with current state")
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

/// The request controller's state. It lives in the stable `TopicAgreement`
/// scope so live updates and "Reload decision" never drop a retained request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClarificationRequestState {
    pub retry: Option<WordingClarificationRequestWire>,
    pub pending: bool,
    pub unknown: bool,
    pub error: Option<String>,
    /// The number of the suggestion the last request produced.
    pub ready: Option<u32>,
}

/// Every reason a suggestion no longer describes the current decision, in the
/// order they are shown. Empty means the suggestion is current.
pub(crate) fn stale_lines(
    clarification: &WordingClarificationWire,
    topic_version: u64,
    wording_version: u64,
) -> Vec<String> {
    let mut lines = Vec::new();
    if clarification.wording_version != wording_version {
        lines.push(format!(
            "Stale: the decision wording is now v{wording_version}. This suggestion was made for v{}.",
            clarification.wording_version
        ));
    }
    if clarification.topic_version != topic_version {
        lines.push(format!(
            "Stale: the topic context is now Topic v{topic_version}. This suggestion was made at Topic v{}.",
            clarification.topic_version
        ));
    }
    for reason in &clarification.stale {
        lines.push(format!(
            "Stale: {}",
            crate::i18n::Text::english().get(crate::ai_output::stale_reason_label(*reason))
        ));
    }
    lines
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
        && stale_lines(clarification, topic_version, wording_version).is_empty()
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

fn field_label(field: ClarifiedFieldWire) -> &'static str {
    match field {
        ClarifiedFieldWire::Wording => "Wording",
        ClarifiedFieldWire::Conditions => "Conditions",
        ClarifiedFieldWire::Uncertainty => "Uncertainty",
    }
}

pub(crate) fn heading_id(number: u32) -> String {
    format!("wording-clarification-{number}-heading")
}

/// The S-08 region. Every member of a topic with a decision sees the heading
/// and help; everything else is the viewer's own session data.
#[component]
pub(crate) fn WordingClarifications(
    topic_version: u64,
    wording_version: u64,
    viewer_related: bool,
    session: Option<Signal<Option<AiSessionWire>>>,
    request: Signal<ClarificationRequestState>,
    confirm: Signal<Option<u32>>,
    adopt_blocked: bool,
    /// The open refinement editor has unsaved field changes.
    editor_changed: bool,
    onrequest: EventHandler<()>,
    onrecover: EventHandler<()>,
    onuse: EventHandler<u32>,
    onreplace: EventHandler<u32>,
) -> Element {
    let mut confirm = confirm;
    let current = session.and_then(|session| session());
    let state = request();
    let w = wording_version;
    rsx! {
        section { "data-component": "wording-clarification", "aria-labelledby": "wording-clarification-heading", class: "mt-5 rounded border border-rule p-4",
            h3 { id: "wording-clarification-heading", class: "font-semibold", "AI wording suggestions (private)" }
            p { id: HELP_ID, "Only you see these suggestions. Each request uses one question from your private AI session and sends the current decision wording, its conditions and uncertainty and its linked premises to the AI. A suggestion is AI generated and is not agreement." }
            if !viewer_related {
                p { "{NOT_RELATED}" }
            } else if let Some(current) = &current {
                p { "Questions left in your private session: {current.remaining}" }
                button { id: "wording-clarification-request", r#type: "button", "aria-describedby": HELP_ID,
                    disabled: crate::private_facilitator::private_question_input_disabled(Some(current), state.pending) || state.unknown,
                    onclick: move |_| onrequest.call(()),
                    if state.pending { "Requesting an AI suggestion…" } else { "Suggest clearer wording for decision wording v{w}" }
                }
                if crate::private_facilitator::private_question_input_disabled(Some(current), false) {
                    p { "Your private session has no questions left, so a suggestion cannot be requested." }
                }
            } else {
                p { "Open your private session in Private AI facilitation to request a suggestion." }
            }
            if let Some(error) = &state.error {
                p { id: "wording-clarification-error", role: "alert", "{error}" }
            }
            // Outside every volatile form: resubmits the exact retained request.
            if state.unknown && state.retry.is_some() {
                p { id: "wording-clarification-recover-reason", "Confirm the outcome of your earlier suggestion request. This reuses that exact request and cannot use a second question." }
                button { id: "wording-clarification-recover", r#type: "button", "aria-describedby": "wording-clarification-recover-reason", disabled: state.pending,
                    onclick: move |_| onrecover.call(()),
                    if state.pending { "Confirming your suggestion request…" } else { "Request again to confirm" }
                }
            }
            if let Some(number) = state.ready {
                p { role: "status", "AI suggestion {number} is ready. Only you can see it." }
            }
            if let Some(current) = &current {
                if !current.wording_clarifications.is_empty() {
                    ol { id: "wording-clarifications",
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
                                    crate::workbench::restore_focus(&format!("wording-clarification-use-{number}"));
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
    let stale = stale_lines(&clarification, topic_version, wording_version);
    let can_use = adoptable(
        &clarification,
        topic_version,
        wording_version,
        viewer_related,
    );
    let n = clarification.number;
    let w = clarification.wording_version;
    let t = clarification.topic_version;
    let status = if stale.is_empty() { "current" } else { "stale" };
    let none = "None stated";
    rsx! {
        li { id: "wording-clarification-{n}", "data-clarification-status": status, class: "mt-3",
            h4 { id: heading_id(n), tabindex: "-1", class: "font-semibold", "AI suggestion {n} for decision wording v{w} at Topic v{t}" }
            p { "data-component": "ai-generated-not-agreement", "AI generated (not agreement)" }
            for line in stale.iter() { p { "{line}" } }
            if clarification.unchanged {
                p { "The AI did not suggest different wording." }
            } else {
                h5 { "Suggested wording" }
                p { class: "whitespace-pre-wrap", "{clarification.wording}" }
                h5 { "Suggested conditions" }
                p { class: "whitespace-pre-wrap", "{clarification.conditions.as_deref().unwrap_or(none)}" }
                h5 { "Suggested uncertainty" }
                p { class: "whitespace-pre-wrap", "{clarification.uncertainty.as_deref().unwrap_or(none)}" }
                h5 { "Points where meaning or conditions may change" }
                ul { for point in clarification.change_points.iter() { li { "{field_label(point.field)}: {point.point}" } } }
            }
            p { "Inputs used: decision wording v{w}, its conditions and uncertainty, and {clarification.premises_used} premise(s)." }
            if clarification.premises_omitted > 0 {
                p { "{clarification.premises_omitted} premise(s) were not given to the AI because of the input budget." }
            }
            if can_use {
                p { id: "wording-clarification-use-help-{n}", "Using a suggestion only fills the refinement editor. You edit it, enter your own reason, and become the author of the new wording version; every related member must state on it again." }
                button { id: "wording-clarification-use-{n}", r#type: "button", "aria-describedby": "wording-clarification-use-help-{n}", disabled: adopt_blocked,
                    onclick: move |_| onuse.call(n),
                    "Use suggestion {n} in the refinement editor"
                }
                if confirming {
                    p { role: "alert", tabindex: "-1",
                        onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                        "Using suggestion {n} replaces your unsaved refinement."
                    }
                    button { r#type: "button", onclick: move |_| onreplace.call(n), "Replace with suggestion {n}" }
                    button { r#type: "button", onclick: move |_| onkeep.call(n), "Keep my refinement" }
                }
            } else if viewer_related && !clarification.unchanged && !stale.is_empty() {
                p { "Request a new suggestion for the current wording to use one." }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::agreement::DecisionPremiseWire;
    use ideapot_wire::{AiStaleReasonWire, MeaningChangePointWire};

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
            stale: vec![],
        }
    }

    fn session(clarifications: Vec<WordingClarificationWire>, remaining: u32) -> AiSessionWire {
        AiSessionWire {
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
    }

    #[component]
    fn RegionHarness(props: RegionProps) -> Element {
        let session = use_signal(|| props.session.clone());
        let request = use_signal(|| props.request.clone());
        let confirm = use_signal(|| props.confirm);
        rsx! {
            WordingClarifications {
                topic_version: props.topic_version,
                wording_version: props.wording_version,
                viewer_related: props.viewer_related,
                session: props.session.is_some().then_some(session),
                request,
                confirm,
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
        }
    }

    const HEADING: &str = "AI wording suggestions (private)";
    const OPEN: &str =
        "Open your private session in Private AI facilitation to request a suggestion.";
    const EXHAUSTED: &str =
        "Your private session has no questions left, so a suggestion cannot be requested.";

    #[test]
    fn state_line_is_the_first_that_applies_and_heading_is_always_shown() {
        let unrelated = render(props(Some(session(vec![clarification(1)], 2)), false));
        assert!(unrelated.contains(HEADING));
        assert!(unrelated.contains("id=\"wording-clarification-help\""));
        assert!(unrelated.contains(NOT_RELATED));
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
        assert!(unrelated_no_session.contains(NOT_RELATED));
        assert!(!unrelated_no_session.contains(OPEN));

        let open = render(props(Some(session(vec![], 2)), true));
        assert!(open.contains("Questions left in your private session: 2"));
        assert!(!open.contains("Remaining questions:"));
        assert!(open.contains("id=\"wording-clarification-request\""));
        assert!(open.contains("aria-describedby=\"wording-clarification-help\""));
        assert!(open.contains("Suggest clearer wording for decision wording v1"));
        assert!(!open.contains("disabled"));
        assert!(!open.contains(EXHAUSTED));
        assert!(!open.contains("<ol"));
        for html in [&unrelated, &no_session, &open] {
            assert!(!html.contains("role=\"status\""));
            assert!(!html.contains("role=\"alert\""));
            assert!(!html.contains("<article"));
            assert!(!html.contains("wording-clarification-recover"));
        }
    }

    #[test]
    fn request_button_is_disabled_when_spent_paused_pending_or_unknown() {
        let spent = render(props(Some(session(vec![], 0)), true));
        assert!(spent.contains("Questions left in your private session: 0"));
        assert!(spent.contains("disabled"));
        assert!(spent.contains(EXHAUSTED));

        let mut paused = session(vec![], 1);
        paused.exhausted = true;
        let html = render(props(Some(paused.clone()), true));
        assert!(html.contains("disabled"));
        assert!(html.contains(EXHAUSTED));
        paused.resumed = true;
        assert!(!render(props(Some(paused), true)).contains("disabled"));

        let mut pending = props(Some(session(vec![], 2)), true);
        pending.request.pending = true;
        let html = render(pending);
        assert!(html.contains("disabled"));
        assert!(html.contains("Requesting an AI suggestion…"));
        assert!(!html.contains(EXHAUSTED));

        let mut unknown = props(Some(session(vec![], 2)), true);
        unknown.request.unknown = true;
        unknown.request.error = Some(UNKNOWN.into());
        unknown.request.retry = Some(WordingClarificationRequestWire {
            session_id: Uuid::from_u128(9).to_string(),
            command_id: Uuid::from_u128(10).to_string(),
            topic_version: 7,
            wording_version: 1,
        });
        let html = render(unknown);
        assert!(tag(&html, "wording-clarification-request").contains("disabled"));
        assert!(html.contains("id=\"wording-clarification-error\" role=\"alert\""));
        assert!(html.contains(UNKNOWN));
        assert!(html.contains("id=\"wording-clarification-recover\""));
        assert!(html.contains("Request again to confirm"));
    }

    #[test]
    fn recovery_is_shown_while_an_unknown_request_is_retained_whatever_the_state_line() {
        let mut state = ClarificationRequestState {
            retry: Some(WordingClarificationRequestWire {
                session_id: Uuid::from_u128(9).to_string(),
                command_id: Uuid::from_u128(10).to_string(),
                topic_version: 7,
                wording_version: 1,
            }),
            pending: false,
            unknown: true,
            error: Some(UNKNOWN.into()),
            ready: None,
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
        assert!(render(value).contains("Confirming your suggestion request…"));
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
        assert!(html.contains("id=\"wording-clarification-1-heading\" tabindex=\"-1\""));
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
        assert!(
            html.contains("<p role=\"status\">AI suggestion 2 is ready. Only you can see it.</p>")
        );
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
        for (server, shown) in [
            ("request conflicts with current state", "The suggestion was not made: the topic or the decision wording changed. No question was used."),
            ("question budget exhausted", "The suggestion was not made: your private session has no questions left."),
            ("request denied", "The suggestion was not made: AI processing is not approved for this topic. No question was used."),
            ("AI response unavailable", "The suggestion could not be made. No question was used; try again."),
            (NOT_RELATED, NOT_RELATED),
            (NO_WORDING, NO_WORDING),
            ("not found", "Topic unavailable"),
            ("session unavailable", UNKNOWN),
        ] {
            let error = ServerFnError::new(server);
            assert_eq!(clarification_failure(&error), shown);
            assert_eq!(
                failure_resets_request(&error),
                server == "request conflicts with current state"
            );
        }
        let lost = ServerFnError::StreamError("lost response".into());
        assert_eq!(clarification_failure(&lost), UNKNOWN);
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
                        }
                    }
                }
                p { "This historical output cannot be used as context, selected, or shared. Ask the question again or generate a new summary using current inputs. Current permissions, processing approval, and the question budget apply." }
            }
        }
    }

    #[component]
    fn Shared(reasons: Vec<AiStaleReasonWire>) -> Element {
        rsx! { crate::ai_output::StaleNotice { reasons } }
    }

    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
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
}
