// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-08 records explicit decision statements independently of understanding.
use crate::reconsideration::{
    closed_line, is_open, not_current_line, use_no_change_controller, NoChangeOutcome,
    ReconsiderationPanel,
};
use crate::wording_clarification::{
    adoptable, adopted_refinement, adoption_step, clarification_failure, failure_resets_request,
    heading_id, next_request, AdoptionStep, ClarificationRequestState, WordingClarifications,
};
use crate::wording_refinement::{
    Refinement, RefinementBase, RefinementEditor, WordingChangeSection,
};
use crate::workbench::{submission_failure, utc, Choice, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;
use std::collections::BTreeMap;

#[cfg(feature = "server")]
fn service(
) -> Result<ideapot_application::services::agreement::TopicAgreementService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(
        ideapot_application::services::agreement::TopicAgreementService::new(
            state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state
                .topic_access
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state
                .topic_content
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            state.clock_port.clone(),
        ),
    )
}
#[cfg(feature = "server")]
pub async fn read_topic_agreement(topic_id: String) -> Result<TopicAgreementWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected_with_premise_candidates(actor_id, topic_id)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn read_topic_agreement_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<TopicAgreementWire>, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected_with_premise_candidates(actor_id, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}
#[server]
pub async fn submit_agreement(
    request: AgreementCommandWire,
) -> Result<ideapot_wire::WorkbenchResultWire, ServerFnError> {
    let actor = crate::workbench::principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::agreement::handle_agreement(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &actor,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}

fn tally_text(data: &TopicAgreementWire) -> String {
    let tally = &data.consensus;
    if tally.outcome == "Consensus" {
        return format!(
            "Consensus — all {} related members agree to wording v{}.",
            tally.related,
            data.decision
                .as_ref()
                .map_or(0, |decision| decision.wording_version)
        );
    }
    let counts = [
        (tally.agree, "agree"),
        (tally.dissent, "dissent"),
        (tally.hold, "hold"),
        (tally.not_stated, "not stated"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, label)| format!("{count} {label}"))
    .collect::<Vec<_>>()
    .join(", ");
    if tally.related == 0 {
        return "Not consensus — this topic has no related members.".into();
    }
    let noun = if tally.related == 1 {
        "member"
    } else {
        "members"
    };
    format!(
        "Not consensus — of {} related {noun}: {counts}",
        tally.related
    )
}
fn understanding_text(value: &DecisionUnderstandingWire, current: u64) -> String {
    match value {
        DecisionUnderstandingWire::Own {
            outcome,
            topic_version,
        } => {
            let label = if outcome == "Aligned" {
                "Aligned"
            } else {
                "Alignment held"
            };
            let suffix = if *topic_version == current {
                String::new()
            } else {
                format!("; the topic is now at v{current}")
            };
            format!("{label} at Topic v{topic_version}{suffix}")
        }
        DecisionUnderstandingWire::NoneYet => "No understanding check yet".into(),
        DecisionUnderstandingWire::NotVisible => "Cannot be confirmed with your access".into(),
    }
}

fn block_text(reason: Option<&str>) -> &'static str {
    match reason {
        Some("NoDecision") => "Propose decision wording before collecting agreement.",
        Some("TooFewRelatedMembers") => "Consensus needs at least two related members; one person's declaration is not consensus.",
        Some("StatementsNotCurrent") => "The topic context changed after statements were recorded; statements at earlier topic versions do not count.",
        Some("AgreementMissing") => "Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.",
        _ => "All related members have explicitly agreed. This preview does not formalize the decision.",
    }
}
fn wording_mode(has_decision: bool) -> &'static str {
    if has_decision {
        "Revise wording"
    } else {
        "Propose decision wording"
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PreviewInvalidation {
    ContextChanged,
    WordingChanged,
    ConsensusLost,
}

#[derive(Clone, Copy, PartialEq)]
enum Preview {
    Open {
        topic_version: u64,
        wording_version: u64,
    },
    Invalidated {
        topic_version: u64,
        wording_version: u64,
        cause: PreviewInvalidation,
    },
}
#[component]
pub fn TopicAgreement(
    topic_id: String,
    /// The page's S-03 private session; the S-08 AI wording suggestions are
    /// read from it and a request's answer updates it. No read of its own.
    #[props(default)]
    private_session: Option<Signal<Option<ideapot_wire::AiSessionWire>>>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[
            ideapot_wire::ChangeKind::Topic,
            ideapot_wire::ChangeKind::Understanding,
            ideapot_wire::ChangeKind::Agreement,
        ],
    );
    let mut reload = use_signal(|| 0_u64);
    let mut snapshot = use_signal(|| None::<(TopicAgreementWire, String)>);
    let mut hydrated = use_signal(|| false);
    let mut preview = use_signal(|| None::<Preview>);
    let mut official_retry = use_signal(|| None::<OfficializeDecisionWire>);
    let mut official_pending = use_signal(|| false);
    let mut official_success = use_signal(|| None::<u64>);
    let mut official_error = use_signal(|| None::<String>);
    let mut official_unknown = use_signal(|| false);
    let mut refinement = use_signal(|| None::<Refinement>);
    let mut refinement_success = use_signal(|| None::<u64>);
    let mut rebase_refinement = use_signal(|| false);
    let mut refinement_restore_focus = use_signal(|| false);
    // The "no change needed" request is owned here, not by the reconsideration
    // panel, which closes with the reconsideration; live updates and "Reload
    // decision" never drop a retained request.
    let no_change = use_no_change_controller(reload());
    // A new key remounts the editor, so a suggestion replaces its fields.
    let mut editor_generation = use_signal(|| 0_u64);
    // The AI wording suggestion request is owned here, not by the region, so
    // live updates and "Reload decision" never drop a retained request.
    let mut clarify = use_signal(ClarificationRequestState::default);
    let mut clarify_confirm = use_signal(|| None::<u32>);
    let mut clarify_focus = use_signal(|| None::<String>);
    use_effect(move || hydrated.set(true));
    // Runs after the new suggestion renders; its heading does not exist before.
    use_effect(move || {
        if let Some(session) = private_session {
            let _ = session.read();
        }
        if let Some(target) = clarify_focus() {
            crate::workbench::restore_focus(&target);
            clarify_focus.set(None);
        }
    });
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                read_topic_agreement_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((data, _)) = &result {
                if *rebase_refinement.peek() {
                    if let Some(state) =
                        refinement.write().as_mut().filter(|state| state.conflicted)
                    {
                        if let Some(decision) = &data.decision {
                            state.base =
                                RefinementBase::from_decision(data.topic_version, decision);
                            state.retry = None;
                            state.error = None;
                            state.conflicted = false;
                        }
                    }
                    rebase_refinement.set(false);
                }
            }
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    // The panel's confirmation and outcome-unknown recovery share this path,
    // spawned from this stable scope; recovery supplies the exact retained
    // request. A success or a conflict reads the decision again.
    let send_no_change = move |request: ConfirmNoChangeNeededWire| {
        no_change.sending();
        spawn(async move {
            let sent = crate::reconsideration::confirm_no_change_needed(request).await;
            if no_change.settle(sent) {
                resource.restart();
            }
        });
    };
    // Both the preview action and outcome-unknown recovery use this same
    // submission path; recovery supplies the exact retained request.
    let mut submit_official = move |request: OfficializeDecisionWire| {
        if official_pending() {
            return;
        }
        official_retry.set(Some(request.clone()));
        official_pending.set(true);
        official_error.set(None);
        official_success.set(None);
        refinement_success.set(None);
        spawn(async move {
            match crate::official::officialize_decision(request).await {
                Ok(result) => {
                    official_retry.set(None);
                    official_unknown.set(false);
                    official_success.set(Some(result.official_version));
                    preview.set(None);
                    refinement.set(None);
                    resource.restart();
                    crate::workbench::restore_focus("officialization-status");
                }
                Err(error) => {
                    let message = officialization_failure(&error);
                    official_unknown.set(message == OFFICIALIZATION_UNKNOWN);
                    official_error.set(Some(message));
                }
            }
            official_pending.set(false);
        });
    };
    // Spawn from the stable TopicAgreement scope, never from the volatile preview
    // or editor: live updates must not cancel an in-flight retained request.
    let mut submit_refinement = move |request: AgreementCommandWire| {
        let Some(mut state) = refinement() else {
            return;
        };
        if state.pending {
            return;
        }
        let next_version = state.base.wording_version + 1;
        state.retry = Some(request.clone());
        state.pending = true;
        state.conflicted = false;
        state.error = None;
        refinement.set(Some(state));
        spawn(async move {
            match submit_agreement(request).await {
                Ok(_) => {
                    preview.set(None);
                    refinement.set(None);
                    refinement_success.set(Some(next_version));
                    resource.restart();
                    crate::workbench::restore_focus("wording-refinement-status");
                }
                Err(error) => {
                    let (message, conflict) = crate::wording_refinement::refinement_failure(&error);
                    if let Some(state) = refinement.write().as_mut() {
                        state.pending = false;
                        state.conflicted = conflict;
                        state.unknown = message == crate::wording_refinement::UNKNOWN;
                        state.error = Some(message);
                        if conflict {
                            state.retry = None;
                        }
                    }
                }
            }
        });
    };
    // The region's request and the outcome-unknown recovery share this path;
    // recovery supplies the exact retained request.
    let mut submit_clarification = move |request: ideapot_wire::WordingClarificationRequestWire| {
        if clarify.peek().pending {
            return;
        }
        clarify.with_mut(|state| {
            state.retry = Some(request.clone());
            state.pending = true;
            state.error = None;
            state.ready = None;
        });
        spawn(async move {
            match crate::wording_clarification::suggest_wording_clarification(request).await {
                Ok(updated) => {
                    clarify.with_mut(|state| {
                        state.retry = None;
                        state.unknown = false;
                        state.pending = false;
                    });
                    let Some(mut session) = private_session else {
                        return;
                    };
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
                        clarify.with_mut(|state| state.ready = number);
                        clarify_focus.set(number.map(heading_id));
                    }
                }
                Err(error) => {
                    let message = clarification_failure(&error);
                    let reset = failure_resets_request(&error);
                    clarify.with_mut(|state| {
                        state.pending = false;
                        state.unknown = message == crate::wording_clarification::UNKNOWN;
                        if reset {
                            state.retry = None;
                        }
                        state.error = Some(message);
                    });
                }
            }
        });
    };
    // Using a suggestion only fills the 5.5 editor; nothing is sent.
    let mut use_suggestion = move |number: u32,
                                   confirmed: bool,
                                   topic_version: u64,
                                   decision: &DecisionWordingWire,
                                   viewer_related: bool| {
        let clarification = private_session.as_ref().and_then(|session| {
            session.peek().as_ref().and_then(|current| {
                current
                    .wording_clarifications
                    .iter()
                    .find(|item| item.number == number)
                    .cloned()
            })
        });
        let Some(clarification) = clarification.filter(|item| {
            adoptable(
                item,
                topic_version,
                decision.wording_version,
                viewer_related,
            )
        }) else {
            clarify_confirm.set(None);
            return;
        };
        let step = adoption_step(refinement.peek().as_ref(), confirmed);
        match step {
            AdoptionStep::Blocked => {}
            AdoptionStep::Confirm => clarify_confirm.set(Some(number)),
            AdoptionStep::Open => {
                clarify_confirm.set(None);
                refinement_success.set(None);
                refinement.set(Some(adopted_refinement(
                    topic_version,
                    decision,
                    &clarification,
                )));
                editor_generation += 1;
            }
        }
    };
    let response = resource.read();
    let denied = matches!(&*response, Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found");
    if denied {
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
            let opened_preview = *preview.peek();
            if let Some(Preview::Open {
                topic_version,
                wording_version,
            }) = opened_preview
            {
                let data = &value.0;
                let cause = if data.topic_version != topic_version {
                    Some(PreviewInvalidation::ContextChanged)
                } else if data.decision.as_ref().map(|d| d.wording_version) != Some(wording_version)
                {
                    Some(PreviewInvalidation::WordingChanged)
                } else if data.consensus.outcome != "Consensus" {
                    Some(PreviewInvalidation::ConsensusLost)
                } else {
                    None
                };
                if let Some(cause) = cause {
                    preview.set(Some(Preview::Invalidated {
                        topic_version: data.topic_version,
                        wording_version,
                        cause,
                    }));
                }
            }
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    let preview_invalidated = matches!(preview(), Some(Preview::Invalidated { .. }));
    rsx! {
        section { id: "decision", "data-component": "consensus-panel", "data-hydrated": "{hydrated}", class: "mt-8 rounded border border-rule bg-surface-card p-5",
            h2 { class: "text-doc-h3", "Decision and consensus" }
            if denied { p { role: "alert", "Topic unavailable" } }
            else if let Some((data, cursor)) = snapshot() {
                div { "data-reflected-cursor": "{cursor}",
                    p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
                    if let Some(change) = &data.context_change {
                        section { "data-component": "feedback-message",
                            h3 { "Not current — the topic context changed to Topic v{data.topic_version}" }
                            {context_change_reasons(change)}
                            p { "Statements recorded at earlier topic versions remain as records of those versions and do not count at Topic v{data.topic_version}." }
                            p { "Re-check only what changed: confirm your understanding at Topic v{data.topic_version} and state again on this decision." }
                            a { id: "decision-impact-link", class: "underline", href: "{crate::impact::impact_href(data.topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
                        }
                    }
                    if let Some(item) = data.reconsideration.clone().filter(is_open) {
                        ReconsiderationPanel { topic_id: data.topic_id, topic_version: data.topic_version, item, controller: no_change, onconfirm: move |request: ConfirmNoChangeNeededWire| send_no_change(request) }
                    }
                    NoChangeOutcome { controller: no_change, onrecover: move |_| { if let Some(request) = no_change.recover() { send_no_change(request); } } }
                    if failed { p { role: "alert", "Agreement updates could not be loaded. Your inputs are retained." } }
                    button { r#type: "button", onclick: move |_| { rebase_refinement.set(true); reload += 1; resource.restart(); }, "Reload decision" }
                    if let Some(decision) = &data.decision {
                        h3 { class: "mt-5 font-semibold", "Decision wording v{decision.wording_version} · Topic v{decision.topic_version}" }
                        p { class: "whitespace-pre-wrap", "{decision.wording}" }
                        WordingContext { conditions: decision.conditions.clone(), uncertainty: decision.uncertainty.clone() }
                        DecisionPremises { topic_id: data.topic_id, wording_version: decision.wording_version, premises: decision.premises.clone(), review: decision.premise_review.clone(), truncated: decision.premise_chain_truncated }
                        p { "{decision.recorded_by} · {utc(decision.recorded_at_micros)}" }
                        if let Some(reason) = &decision.revision_reason { p { "Reason for revision: {reason}" } }
                        WordingChangeSection { data: data.clone() }
                        if !decision.earlier_versions.is_empty() { details { summary { "Earlier wording versions" }
                            for earlier in &decision.earlier_versions { article { key: "{earlier.wording_version}",
                                h4 { "Decision wording v{earlier.wording_version} · Topic v{earlier.topic_version}" }
                                p { "{earlier.wording}" }
                                WordingContext { conditions: earlier.conditions.clone(), uncertainty: earlier.uncertainty.clone() }
                                if !earlier.premises.is_empty() { p { "{premises_line(&earlier.premises)}" } }
                                p { "{earlier.recorded_by} · {utc(earlier.recorded_at_micros)}" }
                                if let Some(reason) = &earlier.revision_reason { p { "Reason for revision: {reason}" } }
                            } }
                        } }
                        WordingClarifications {
                            topic_version: data.topic_version,
                            wording_version: decision.wording_version,
                            viewer_related: data.viewer_related,
                            session: private_session,
                            request: clarify,
                            confirm: clarify_confirm,
                            adopt_blocked: refinement().as_ref().is_some_and(|state| state.pending || state.unknown),
                            editor_changed: refinement().as_ref().is_some_and(Refinement::changed),
                            onrequest: {
                                let topic_version = data.topic_version;
                                let wording_version = decision.wording_version;
                                move |_| {
                                    let Some(session_id) = private_session.as_ref().and_then(|session| session.peek().as_ref().map(|current| current.session_id.clone())) else { return; };
                                    let request = next_request(clarify.peek().retry.as_ref(), &session_id, topic_version, wording_version);
                                    submit_clarification(request);
                                }
                            },
                            onrecover: move |_| {
                                let retained = clarify.peek().retry.clone();
                                if let Some(request) = retained { submit_clarification(request); }
                            },
                            onuse: {
                                let topic_version = data.topic_version;
                                let viewer_related = data.viewer_related;
                                let decision = decision.clone();
                                move |number: u32| use_suggestion(number, false, topic_version, &decision, viewer_related)
                            },
                            onreplace: {
                                let topic_version = data.topic_version;
                                let viewer_related = data.viewer_related;
                                let decision = decision.clone();
                                move |number: u32| use_suggestion(number, true, topic_version, &decision, viewer_related)
                            },
                        }
                    } else { p { "No decision wording yet." } }
                    if data.viewer_related {
                        AgreementForm { mode: wording_mode(data.decision.is_some()), topic_id: data.topic_id, viewed_version: data.topic_version, wording_version: data.decision.as_ref().map_or(0, |decision| decision.wording_version), reload_generation: reload(), initial_fields: data.decision.as_ref().map_or_else(BTreeMap::new, |decision| BTreeMap::from([("Decision wording".into(), decision.wording.clone()), ("Conditions (optional)".into(), decision.conditions.clone().unwrap_or_default()), ("Known uncertainty (optional)".into(), decision.uncertainty.clone().unwrap_or_default())])), premise_candidates: data.premise_candidates.clone(), initial_premises: data.decision.as_ref().map_or_else(Vec::new, |decision| decision.premises.iter().map(|premise| premise.claim_id).collect()), oncommitted: move |_| resource.restart() }
                    } else { p { "Only related members can propose wording or state on this decision." } }
                    h3 { class: "mt-5 font-semibold", "Related members and participation reasons" }
                    table { caption { "Related members and participation reasons" }
                        thead { tr { th { "Member" } th { "Understanding (S-07 record)" } th { "Statement on this decision" } th { "Reason" } } }
                        tbody { for member in &data.related_members { tr { key: "{member.handle}",
                            td { "{member.handle}" if member.is_viewer { " (you)" } p { "{member.participation_reason}" } }
                            td { "{understanding_text(&member.understanding, data.topic_version)}" }
                            td { if let Some(statement) = &member.statement {
                                if statement.topic_version == data.topic_version { "{statement.position} (v{statement.wording_version})" }
                                else { "Not stated at Topic v{data.topic_version} (earlier: {statement.position} (v{statement.wording_version}) at Topic v{statement.topic_version})" }
                                p { "Topic v{statement.topic_version} · {utc(statement.recorded_at_micros)}" }
                            } else { "Not stated" } }
                            td { if let Some(statement) = &member.statement { "{statement.reason.as_deref().unwrap_or(\"Reason not shared.\")}" } else { "—" } }
                        } } }
                    }
                    p { role: "status", "{tally_text(&data)}" }
                    p { "An understanding check records understanding; it does not mean agreement with this decision." }
                    if data.viewer_related && data.decision.is_some() {
                        AgreementForm { mode: "Your statement", topic_id: data.topic_id, viewed_version: data.topic_version, wording_version: data.decision.as_ref().map_or(0, |decision| decision.wording_version), reload_generation: reload(), oncommitted: move |_| resource.restart() }
                    }
                    h3 { class: "mt-5 font-semibold", "Officialization" }
                    p { "Official content can be previewed only after every related member has explicitly agreed." }
                    if let Some(official) = data.official.clone() {
                        OfficialStatus { official, reconsideration: data.reconsideration.clone() }
                    }
                    button { id: "agreement-preview-opener", r#type: "button", "aria-disabled": "{data.consensus.outcome != \"Consensus\" || preview_invalidated}", "aria-describedby": "agreement-preview-reason",
                        onclick: { let allowed = data.consensus.outcome == "Consensus"; let versions = Preview::Open { topic_version: data.topic_version, wording_version: data.decision.as_ref().map_or(0, |decision| decision.wording_version) }; move |_| { if allowed && !matches!(*preview.peek(), Some(Preview::Invalidated { .. })) { preview.set(Some(versions)); } } }, "Preview official content"
                    }
                    p { id: "agreement-preview-reason",
                        if preview_invalidated { "Close the invalidated preview before opening a new preview. " }
                        if data.consensus.block_reason.as_deref() == Some("StatementsNotCurrent") { "The topic context changed after statements were recorded; statements at earlier topic versions do not count. Every related member must state again at Topic v{data.topic_version}." }
                        else { "{block_text(data.consensus.block_reason.as_deref())}" }
                    }
                    if let Some(version) = official_success() {
                        p { id: "officialization-status", role: "status", tabindex: "-1",
                            onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                            "Officialized as official version {version}. Read it in the Official view of the topic workbench."
                        }
                    }
                    if let Some(version) = refinement_success() {
                        p { id: "wording-refinement-status", role: "status", tabindex: "-1",
                            onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                            "Submitted as decision wording v{version}. It is not official: every related member must state on it again before it can be officialized."
                        }
                    }
                    if let Some(error) = official_error() { p { id: "officialization-error", role: "alert", "{error}" } }
                    if official_unknown() {
                        if let Some(request) = official_retry() {
                            OfficializationRecovery { pending: official_pending(), onretry: move |_| submit_official(request.clone()) }
                        }
                    }
                    if let Some(Preview::Invalidated { topic_version, wording_version, cause }) = preview() {
                        section { role: "alert", tabindex: "-1",
                            onmounted: move |event| { if crate::workbench::focus_was_lost() { spawn(async move { let _ = event.set_focus(true).await; }); } },
                            onkeydown: move |event| { if event.key() == Key::Escape { preview.set(None); crate::workbench::restore_focus("agreement-preview-opener"); } },
                            match cause {
                                PreviewInvalidation::ContextChanged => rsx! { p { "This preview is no longer valid: the topic context changed to Topic v{topic_version}. Decision wording v{wording_version} cannot be formalized at this version." } },
                                PreviewInvalidation::WordingChanged => rsx! { p { "This preview is no longer valid: the decision wording changed. Decision wording v{wording_version} cannot be formalized." } },
                                PreviewInvalidation::ConsensusLost => rsx! { p { "This preview is no longer valid: consensus was lost for decision wording v{wording_version} at Topic v{topic_version}." } },
                            }
                            button { r#type: "button", onclick: move |_| { preview.set(None); crate::workbench::restore_focus("agreement-preview-opener"); }, "Close" }
                        }
                    }
                    if data.consensus.outcome == "Consensus" {
                        if let Some(decision) = &data.decision {
                            if preview() == Some(Preview::Open { topic_version: data.topic_version, wording_version: decision.wording_version }) {
                                section { "aria-label": "Official content preview", tabindex: "-1",
                                    onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                                    onkeydown: move |event| { if event.key() == Key::Escape { preview.set(None); crate::workbench::restore_focus("agreement-preview-opener"); } },
                                    h3 { "Official content preview" }
                                    p { "Decision wording v{decision.wording_version} · Topic v{data.topic_version}" }
                                    p { "{decision.wording}" }
                                    WordingContext { conditions: decision.conditions.clone(), uncertainty: decision.uncertainty.clone() }
                                    h4 { "Agreed by" } ul { for member in &data.related_members { li { "{member.handle}" } } }
                                    p { "This preview does not formalize the decision." }
                                    OfficializeControls {
                                        official: data.official.clone(), viewer_related: data.viewer_related,
                                        topic_version: data.topic_version, wording_version: decision.wording_version,
                                        pending: official_pending(), recovering: official_unknown(),
                                        refinement_changed: refinement().as_ref().is_some_and(Refinement::changed),
                                        closes_reconsideration: data.reconsideration.as_ref().filter(|item| is_open(item)).map(|item| (item.reconsideration, item.official_version)),
                                        onofficialize: {
                                                let topic_id = data.topic_id;
                                                let topic_version = data.topic_version;
                                                let wording_version = decision.wording_version;
                                                move |_| {
                                                    if official_pending() { return; }
                                                    let request = official_retry.peek().as_ref().filter(|request| request.topic_version == topic_version && request.wording_version == wording_version).cloned().unwrap_or_else(|| OfficializeDecisionWire { command_id: Uuid::now_v7(), topic_id, topic_version, wording_version });
                                                    submit_official(request);
                                                }
                                            },
                                    }
                                    if data.viewer_related && refinement().is_none() && !official_pending() && !official_unknown() {
                                        button { id: "refine-wording", r#type: "button", "aria-describedby": "refine-wording-help", "aria-controls": "wording-refinement",
                                            onmounted: move |event| {
                                                if *refinement_restore_focus.peek() {
                                                    refinement_restore_focus.set(false);
                                                    spawn(async move { let _ = event.set_focus(true).await; });
                                                }
                                            },
                                            onclick: { let base = RefinementBase::from_decision(data.topic_version, decision); move |_| { refinement_success.set(None); refinement.set(Some(Refinement::start(base.clone()))); } },
                                            "Refine wording"
                                        }
                                        p { id: "refine-wording-help", "Refining starts from this wording. Any change to the wording, conditions or uncertainty, even a typo fix, becomes a new wording version that every related member states on again; it cannot be officialized directly." }
                                    }
                                    button { r#type: "button", onclick: move |_| { preview.set(None); crate::workbench::restore_focus("agreement-preview-opener"); }, "Close preview" }
                                }
                            }
                        }
                    }
                    if refinement().is_some() {
                        // Keyed by generation: a suggestion used while the editor is
                        // open remounts it with the suggestion's fields.
                        for generation in [editor_generation()] {
                            RefinementEditor {
                                key: "{generation}",
                                refinement,
                                onsubmit: { let topic_id = data.topic_id; move |_| {
                                    if let Some(state) = refinement() {
                                        let request = if state.unknown { state.retry.clone().expect("unknown request retained") } else { state.request(topic_id) };
                                        submit_refinement(request);
                                    }
                                } },
                                ondiscard: {
                                    let valid_preview = Preview::Open { topic_version: data.topic_version, wording_version: data.decision.as_ref().map_or(0, |decision| decision.wording_version) };
                                    let viewer_can_refine = data.viewer_related && data.consensus.outcome == "Consensus";
                                    move |_| {
                                        let adopted_from = refinement.peek().as_ref().and_then(|state| state.adopted_from);
                                        refinement.set(None);
                                        if let Some(number) = adopted_from {
                                            refinement_restore_focus.set(false);
                                            crate::workbench::restore_focus(&format!("wording-clarification-use-{number}"));
                                            return;
                                        }
                                        let restore_to_refine = viewer_can_refine && preview() == Some(valid_preview) && !official_pending() && !official_unknown();
                                        refinement_restore_focus.set(restore_to_refine);
                                        if !restore_to_refine { crate::workbench::restore_focus("agreement-preview-opener"); }
                                    }
                                },
                            }
                        }
                    }
                    details { summary { "Statement history" }
                        if data.history.is_empty() { p { "None yet" } }
                        for (index, record) in data.history.iter().enumerate() { article { key: "{index}", p { "{record.handle}: {record.position} (v{record.wording_version})" } p { "Topic v{record.topic_version} · {utc(record.recorded_at_micros)}" } p { "{record.reason.as_deref().unwrap_or(\"Reason not shared.\")}" } } }
                    }
                }
            } else if failed { p { role: "alert", "Agreement could not be loaded." } button { onclick: move |_| resource.restart(), "Retry decision" } }
            else { p { role: "status", "Loading decision…" } }
        }
    }
}

const OFFICIALIZATION_UNKNOWN: &str = "Outcome unknown: officialization may or may not have been recorded. Officialize again to confirm; the same request is reused.";

fn officialization_failure(error: &ServerFnError) -> String {
    let ServerFnError::ServerError { message, .. } = error else {
        return OFFICIALIZATION_UNKNOWN.into();
    };
    match message.as_str() {
        "Context changed since you loaded it; reload to compare" => "Officialization was not recorded: the topic, the wording or the statements changed. Reload the decision and preview again.",
        "Officializing requires explicit agreement from every related member on the current wording at the current topic version." => "Officialization was not recorded: every related member must explicitly agree on this wording at the current topic version.",
        "This wording is already official at the current topic version." => "This wording is already official at the current topic version.",
        "Only related members can officialize this decision." => "Only related members can officialize this decision.",
        "not found" => "Topic unavailable",
        _ => OFFICIALIZATION_UNKNOWN,
    }.into()
}

/// The current official record in S-08: where it is, whether it is still the
/// current agreement, and how the last reconsideration closed. An open
/// reconsideration is stated by its own section instead.
#[component]
fn OfficialStatus(
    official: OfficialStatusWire,
    reconsideration: Option<ReconsiderationWire>,
) -> Element {
    rsx! {
        p { id: "decision-official-status", "Official version {official.official_version} records decision wording v{official.wording_version} at Topic v{official.topic_version}. Read it in the Official view of the topic workbench." }
        if let Some(OfficialAgreementStateWire::NotCurrent { agreed_topic_version }) = official.agreement {
            p { id: "decision-official-not-current", "{not_current_line(official.official_version, agreed_topic_version)}" }
        }
        if let Some(line) = reconsideration.as_ref().and_then(closed_line) {
            p { id: "decision-reconsideration-closed", "{line}" }
        }
    }
}

/// Recovery remains outside the preview so live context/wording changes cannot
/// discard an unconfirmed command or make the user submit a different one.
#[component]
fn OfficializationRecovery(pending: bool, onretry: EventHandler<MouseEvent>) -> Element {
    rsx! {
        p { id: "officialization-recovery-reason", "Confirm the outcome of your earlier officialization request. This reuses that exact request and cannot record a second official version." }
        button { id: "officialize-recovery", r#type: "button", "aria-describedby": "officialization-recovery-reason", disabled: pending, onclick: move |event| onretry.call(event),
            if pending { "Confirming officialization…" } else { "Officialize again to confirm" }
        }
    }
}

#[component]
fn OfficializeControls(
    official: Option<OfficialStatusWire>,
    viewer_related: bool,
    topic_version: u64,
    wording_version: u64,
    pending: bool,
    #[props(default)] recovering: bool,
    #[props(default)] refinement_changed: bool,
    /// The open reconsideration (number, official version) a new official
    /// version would close.
    #[props(default)]
    closes_reconsideration: Option<(u64, u64)>,
    onofficialize: EventHandler<MouseEvent>,
) -> Element {
    if refinement_changed {
        if !viewer_related {
            return rsx! { p { "Only related members can officialize this decision." } };
        }
        return rsx! { p { id: "officialize-blocked", "Your refinement changes the agreed wording, conditions or uncertainty, so this preview cannot be officialized. Submit the refinement as a new wording version, or discard it to officialize the preview as it is." } };
    }
    if let Some(official) = official.filter(|official| {
        official.wording_version == wording_version && official.topic_version == topic_version
    }) {
        return rsx! { p { "This wording is already official as official version {official.official_version} at Topic v{official.topic_version}." } };
    }
    if !viewer_related {
        return rsx! { p { "Only related members can officialize this decision." } };
    }
    if recovering {
        return rsx! {};
    }
    rsx! {
        p { "Officializing records this wording, its conditions and uncertainty, Topic v{topic_version} and the members who agreed as the decision's official content." }
        p { id: "officialize-not-verification", "Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open." }
        if let Some((reconsideration, official_version)) = closes_reconsideration {
            p { id: "officialize-closes-reconsideration", "Officializing closes reconsideration {reconsideration}. Official version {official_version} then stays as a past official version." }
        }
        button { id: "officialize-decision", r#type: "button", "aria-describedby": "officialize-not-verification", disabled: pending, onclick: move |event| onofficialize.call(event),
            if pending { "Officializing…" } else { "Officialize decision" }
        }
    }
}
#[component]
fn WordingContext(conditions: Option<String>, uncertainty: Option<String>) -> Element {
    rsx! { h4 { "Conditions" } p { "{conditions.as_deref().unwrap_or(\"None stated\")}" } h4 { "Uncertainty" } p { "{uncertainty.as_deref().unwrap_or(\"None stated\")}" } }
}

pub(crate) fn premises_line(premises: &[DecisionPremiseWire]) -> String {
    let claims = premises
        .iter()
        .map(|premise| format!("“{}”", premise.claim))
        .collect::<Vec<_>>()
        .join("; ");
    format!("Premises: {claims}")
}

pub(crate) fn chain_line(path: &[String]) -> String {
    let claims = path
        .iter()
        .map(|claim| format!("“{claim}”"))
        .collect::<Vec<_>>()
        .join(" → ");
    format!("Chain: {claims}")
}

fn premise_status_text(wording_version: u64, review: &PremiseReviewWire) -> Option<String> {
    let last = review.changes.last()?.topic_version;
    Some(if review.review_needed {
        format!("Premise changed — review needed. A premise of decision wording v{wording_version} changed at Topic v{last}.")
    } else {
        format!("Premise changed at Topic v{last}. Every related member stated on decision wording v{wording_version} again since.")
    })
}

#[component]
fn DecisionPremises(
    topic_id: Uuid,
    wording_version: u64,
    premises: Vec<DecisionPremiseWire>,
    review: Option<PremiseReviewWire>,
    truncated: bool,
) -> Element {
    rsx! {
        h4 { "Premises" }
        if premises.is_empty() { p { "No premises linked." } }
        else {
            ul { id: "decision-premises", for premise in &premises { li { key: "{premise.claim_id}", "data-premise-state": "{premise.state}",
                "{premise.state}: “{premise.claim}”"
                if let Some(condition) = &premise.condition { " Condition: {condition}" }
                " "
                a { href: "#claim-{premise.claim_id}", "Open premise" }
            } } }
        }
        if truncated { p { id: "decision-premise-truncated", "Dependencies more than 8 steps away or beyond 64 claims are not followed for this wording." } }
        if let Some(review) = &review {
            if let Some(status) = premise_status_text(wording_version, review) {
                p { id: "decision-premise-status", "{status}" }
                ol { id: "decision-premise-changes", for (index, change) in review.changes.iter().enumerate() { li { key: "{index}",
                    "{change.text}"
                    if change.path.len() >= 2 { p { "{chain_line(&change.path)}" } }
                } } }
                a { id: "decision-premise-impact-link", class: "underline", href: "{crate::impact::impact_href(topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
            }
        }
    }
}

const TOO_MANY_PREMISES: &str = "Link at most 8 premises to a decision wording.";

/// Checked claim ids in candidate (recorded) order, independent of click order;
/// more than 8 are refused in the browser before any server call.
fn requested_premises(
    candidates: &[PremiseCandidateWire],
    selected: &[Uuid],
) -> Result<Vec<Uuid>, &'static str> {
    let premises: Vec<Uuid> = candidates
        .iter()
        .map(|candidate| candidate.claim_id)
        .filter(|claim_id| selected.contains(claim_id))
        .collect();
    if premises.len() > 8 {
        return Err(TOO_MANY_PREMISES);
    }
    Ok(premises)
}

#[component]
fn PremiseChoices(
    candidates: Vec<PremiseCandidateWire>,
    selected: Vec<Uuid>,
    ontoggle: EventHandler<(Uuid, bool)>,
) -> Element {
    rsx! {
        fieldset { "aria-describedby": "premise-help",
            legend { "Premises (optional)" }
            p { id: "premise-help", "Link the claims this wording depends on. If a linked claim, a claim it depends on, or a source they cite changes, the decision is marked for review." }
            if candidates.is_empty() { p { "No claims to link yet." } }
            for candidate in &candidates {
                label { key: "{candidate.claim_id}", class: "block",
                    input { r#type: "checkbox", checked: selected.contains(&candidate.claim_id), onchange: {
                        let claim_id = candidate.claim_id;
                        move |event: Event<FormData>| ontoggle.call((claim_id, event.checked()))
                    } }
                    "{candidate.state}: “{candidate.claim}”"
                }
            }
        }
    }
}

fn agreement_field_errors(mode: &str, fields: &Fields) -> Fields {
    let required: &[(&str, &str)] = match mode {
        "Your statement" => &[
            (
                "Statement on this decision",
                "Choose a statement explicitly.",
            ),
            ("Reason visibility", "Choose reason visibility explicitly."),
            ("Reason", "Enter a reason."),
        ],
        "Propose decision wording" => &[("Decision wording", "Enter decision wording.")],
        "Revise wording" => &[
            ("Decision wording", "Enter decision wording."),
            ("Reason for revision", "Enter a reason for revision."),
        ],
        _ => &[],
    };
    required
        .iter()
        .filter(|(field, _)| {
            fields
                .get(*field)
                .is_none_or(|value| value.trim().is_empty())
        })
        .map(|(field, message)| ((*field).into(), (*message).into()))
        .collect()
}

#[component]
fn AgreementForm(
    mode: &'static str,
    topic_id: Uuid,
    viewed_version: u64,
    wording_version: u64,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
    #[props(default)] initial_fields: BTreeMap<String, String>,
    #[props(default)] premise_candidates: Vec<PremiseCandidateWire>,
    /// Current premises pre-checked for a revision; a revision carries the full set.
    #[props(default)]
    initial_premises: Vec<Uuid>,
) -> Element {
    let mut fields = use_signal(|| initial_fields.clone());
    let mut field_errors = use_signal(Fields::new);
    let mut dirty = use_signal(|| false);
    let mut draft_version = use_signal(|| None::<(u64, u64)>);
    // A live first proposal must not turn an uncertain proposal retry into a revision.
    let mut draft_mode = use_signal(|| None::<&'static str>);
    let mut retry = use_signal(|| None::<AgreementCommandWire>);
    let mut pending = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut conflicted = use_signal(|| false);
    let mut applied_reload = use_signal(|| reload_generation);
    // `None` follows the current premises; a toggle or submission freezes the selection.
    let mut premise_selection = use_signal(|| None::<Vec<Uuid>>);
    let selected_premises = premise_selection().unwrap_or_else(|| initial_premises.clone());
    use_effect(use_reactive!(|initial_fields| {
        if !dirty() {
            fields.set(initial_fields);
        }
    }));
    use_effect(use_reactive!(|reload_generation| {
        if *applied_reload.peek() != reload_generation && *conflicted.peek() {
            draft_version.set(None);
            draft_mode.set(None);
            retry.set(None);
            conflicted.set(false);
            message.set(None);
            field_errors.write().clear();
        }
        applied_reload.set(reload_generation);
    }));
    let mode = draft_mode().unwrap_or(mode);
    let feedback_id = format!("agreement-{}", mode.replace(' ', "-"));
    let submit_initial = initial_premises.clone();
    let submit_candidates = premise_candidates.clone();
    rsx! { details { class: "mt-4 rounded border border-rule p-4", summary { "{mode}" }
        form { "aria-label": "{mode}", "aria-describedby": "{feedback_id}",
            oninput: move |_| { dirty.set(true); if draft_version().is_none() { draft_version.set(Some((viewed_version, wording_version))); draft_mode.set(Some(mode)); } },
            onchange: move |_| { dirty.set(true); if draft_version().is_none() { draft_version.set(Some((viewed_version, wording_version))); draft_mode.set(Some(mode)); } },
            onsubmit: move |event| {
                event.prevent_default(); if pending() { return; }
                dirty.set(true);
                let (topic_version, wording_version) = *draft_version.write().get_or_insert((viewed_version, wording_version));
                draft_mode.set(Some(mode));
                let selected = (*premise_selection.peek()).clone().unwrap_or_else(|| submit_initial.clone());
                premise_selection.set(Some(selected.clone()));
                let f = fields(); let get = |name: &str| f.get(name).cloned().unwrap_or_default();
                field_errors.set(agreement_field_errors(mode, &f));
                let action = if mode == "Your statement" {
                    let position = get("Statement on this decision"); let audience = get("Reason visibility"); let reason = get("Reason");
                    if position.is_empty() || audience.is_empty() || reason.trim().is_empty() { message.set(Some("Choose Statement on this decision and Reason visibility explicitly and enter a Reason. Your inputs are retained.".into())); return; }
                    AgreementActionWire::RecordDecisionStatement { topic_version, wording_version, position, reason, audience }
                } else {
                    let wording = get("Decision wording"); let conditions = get("Conditions (optional)"); let uncertainty = get("Known uncertainty (optional)");
                    if wording.trim().is_empty() { message.set(Some("Enter decision wording. Your inputs are retained.".into())); return; }
                    let reason = (mode == "Revise wording").then(|| get("Reason for revision"));
                    if reason.as_ref().is_some_and(|reason| reason.trim().is_empty()) { message.set(Some("Enter a reason for revision. Your inputs are retained.".into())); return; }
                    let premises = match requested_premises(&submit_candidates, &selected) { Ok(premises) => premises, Err(error) => { message.set(Some(error.into())); return; } };
                    match reason {
                        Some(reason) => AgreementActionWire::ReviseDecision { topic_version, wording_version, wording, conditions, uncertainty, reason, premises },
                        None => AgreementActionWire::ProposeDecision { topic_version, wording, conditions, uncertainty, premises },
                    }
                };
                let request = retry().filter(|request| request.action == action).unwrap_or_else(|| AgreementCommandWire { command_id: Uuid::now_v7(), topic_id, action });
                retry.set(Some(request.clone())); pending.set(true); message.set(None);
                spawn(async move {
                    match submit_agreement(request).await {
                        Ok(_) => { retry.set(None); draft_version.set(None); draft_mode.set(None); conflicted.set(false); dirty.set(false); field_errors.write().clear(); fields.write().clear(); premise_selection.set(None); message.set(Some("Committed.".into())); oncommitted.call(()); }
                        Err(error) => { let (text, conflict) = submission_failure(error); if conflict { conflicted.set(true); } message.set(Some(text)); }
                    }
                    pending.set(false);
                });
            },
            fieldset { disabled: pending(),
                if mode == "Your statement" {
                    p { "An understanding check is not agreement. Your statement is not shown as saved until the server confirms it." }
                    Choice { name: "Statement on this decision", fields, errors: field_errors, scope: feedback_id.clone(), options: vec![("Agree".into(), "Agree".into()), ("Dissent".into(), "Dissent".into()), ("Hold".into(), "Hold".into())] }
                    TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    Choice { name: "Reason visibility", fields, errors: field_errors, scope: feedback_id.clone(), options: vec![("Holder".into(), "Only me".into()), ("RelatedMembers".into(), "Related members of this decision".into())] }
                } else {
                    TextField { name: "Decision wording", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    TextField { name: "Conditions (optional)", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    TextField { name: "Known uncertainty (optional)", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    PremiseChoices { candidates: premise_candidates.clone(), selected: selected_premises.clone(), ontoggle: {
                        let initial_premises = initial_premises.clone();
                        move |(claim_id, checked): (Uuid, bool)| {
                            let mut next = (*premise_selection.peek()).clone().unwrap_or_else(|| initial_premises.clone());
                            next.retain(|id| *id != claim_id);
                            if checked { next.push(claim_id); }
                            premise_selection.set(Some(next));
                        }
                    } }
                    if mode == "Revise wording" { TextField { name: "Reason for revision", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true } }
                }
                button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", if pending() { "Committing…" } else if mode == "Your statement" { "Submit statement" } else { "{mode}" } }
            }
            if let Some(text) = message() { p { id: "{feedback_id}", role: "status", "{text}" } }
        }
    } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_errors_cover_statements_proposals_and_revisions() {
        let mut fields = Fields::new();
        assert_eq!(
            agreement_field_errors("Your statement", &fields),
            Fields::from([
                (
                    "Statement on this decision".into(),
                    "Choose a statement explicitly.".into()
                ),
                (
                    "Reason visibility".into(),
                    "Choose reason visibility explicitly.".into()
                ),
                ("Reason".into(), "Enter a reason.".into()),
            ])
        );
        fields.insert("Statement on this decision".into(), "Agree".into());
        let errors = agreement_field_errors("Your statement", &fields);
        assert!(!errors.contains_key("Statement on this decision"));
        assert_eq!(errors.len(), 2);
        fields.insert("Reason visibility".into(), "Holder".into());
        fields.insert("Reason".into(), " A reason ".into());
        assert!(agreement_field_errors("Your statement", &fields).is_empty());
        assert_eq!(
            agreement_field_errors("Propose decision wording", &Fields::new()),
            Fields::from([("Decision wording".into(), "Enter decision wording.".into())])
        );
        assert_eq!(
            agreement_field_errors("Revise wording", &Fields::new()),
            Fields::from([
                ("Decision wording".into(), "Enter decision wording.".into()),
                (
                    "Reason for revision".into(),
                    "Enter a reason for revision.".into()
                ),
            ])
        );
        fields.insert("Decision wording".into(), "A decision".into());
        assert_eq!(agreement_field_errors("Revise wording", &fields).len(), 1);
        fields.insert("Reason for revision".into(), "A revision reason".into());
        assert!(agreement_field_errors("Revise wording", &fields).is_empty());
    }
}

fn context_change_text(change: &ideapot_wire::agreement::ContextChangeWire) -> String {
    let action = match change.cause.as_ref().map(|c| c.kind.as_str()) {
        Some("MaterialWithdrawn") => "withdrawn".to_owned(),
        Some("MaterialAccessLost") => "original location unavailable".to_owned(),
        _ => format!("v{} → v{}", change.previous_version, change.version),
    };
    format!(
        "{} {} · Topic v{}. Reason: {}",
        change.material_title, action, change.topic_version, change.reason
    )
}

fn context_change_reasons(change: &DecisionContextChangeWire) -> Element {
    // A populated vector is the application's complete topic-ordered merge of
    // resolved causes and cause-less legacy material explanations.
    rsx! {
        if !change.reasons.is_empty() {
            ul { for reason in &change.reasons { li { "{reason}" } } }
        } else {
            ul { for item in &change.changes { li { "{context_change_text(item)}" } } }
            if change.other_topic_changes { p { "Topic context changed (purpose, invariants, key questions, members or a corrected claim)." } }
        }
    }
}

#[cfg(test)]
mod withdrawal_tests {
    use super::*;
    #[test]
    fn withdrawn_and_unavailable_context_causes_are_not_revision_arrows() {
        use ideapot_wire::{
            agreement::ContextChangeWire,
            workbench::{ChangeCauseWire, ChangeTargetWire},
        };
        let mut change = ContextChangeWire {
            topic_version: 4,
            material_id: Uuid::from_u128(1),
            material_title: "Memo".into(),
            previous_version: 0,
            version: 1,
            reason: "Gone".into(),
            cause: None,
        };
        for (kind, text) in [
            ("MaterialWithdrawn", "withdrawn"),
            ("MaterialAccessLost", "original location unavailable"),
        ] {
            change.cause = Some(ChangeCauseWire {
                kind: kind.into(),
                target: ChangeTargetWire::Material {
                    id: change.material_id,
                },
                event_id: Uuid::from_u128(2),
            });
            let rendered = context_change_text(&change);
            assert!(rendered.contains(text));
            assert!(rendered.contains("Reason: Gone"));
            assert!(!rendered.contains('→'));
        }
    }

    #[component]
    fn ContextChangeHarness(change: DecisionContextChangeWire) -> Element {
        context_change_reasons(&change)
    }

    fn render_context_change(reasons: Vec<String>, other_topic_changes: bool) -> String {
        let change = DecisionContextChangeWire {
            since_topic_version: 3,
            changes: vec![ContextChangeWire {
                material_id: Uuid::from_u128(1),
                material_title: "Legacy memo".into(),
                previous_version: 1,
                version: 2,
                topic_version: 4,
                reason: "Corrected evidence".into(),
                cause: None,
            }],
            other_topic_changes,
            reasons,
        };
        let mut vdom =
            VirtualDom::new_with_props(ContextChangeHarness, ContextChangeHarnessProps { change });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn claim_and_invariant_reasons_replace_legacy_context_descriptions() {
        for reason in [
            "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty",
            "Invariant “Keep the audit trail” was revised to v2",
        ] {
            let html = render_context_change(vec![reason.into()], true);
            assert!(html.contains(reason));
            assert!(!html.contains("Legacy memo"));
            assert!(!html.contains("Topic context changed (purpose"));
        }
    }

    #[test]
    fn multiple_context_change_reasons_render_once_in_order() {
        let claim = "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty";
        let invariant = "Invariant “Keep the audit trail” was revised to v2";
        let html = render_context_change(vec![claim.into(), invariant.into()], true);
        assert!(html.find(claim).unwrap() < html.find(invariant).unwrap());
        assert_eq!(html.matches(claim).count(), 1);
        assert_eq!(html.matches(invariant).count(), 1);
        assert!(!html.contains("Legacy memo"));
        assert!(!html.contains("Topic context changed (purpose"));
    }

    #[test]
    fn empty_reasons_preserve_material_and_other_topic_change_descriptions() {
        for other_topic_changes in [false, true] {
            let html = render_context_change(vec![], other_topic_changes);
            assert!(html.contains("Legacy memo v1 → v2 · Topic v4. Reason: Corrected evidence"));
            assert_eq!(
                html.contains("Topic context changed (purpose, invariants, key questions, members or a corrected claim)."),
                other_topic_changes
            );
        }
    }

    #[test]
    fn merged_legacy_and_specific_reasons_render_once_in_topic_order() {
        let earlier = "Invariant “Keep provenance” was revised to v2";
        let legacy = "Legacy memo v1 → v2 · Topic v4. Reason: Corrected evidence";
        let later =
            "A claim was corrected after an objection: “Pilot is safe” Uncertainty → Verified fact";
        let html = render_context_change(vec![earlier.into(), legacy.into(), later.into()], true);
        assert!(html.find(earlier).unwrap() < html.find(legacy).unwrap());
        assert!(html.find(legacy).unwrap() < html.find(later).unwrap());
        assert_eq!(html.matches(legacy).count(), 1);
        assert!(html.contains("Corrected evidence"));
    }
}

#[cfg(test)]
mod officialization_tests {
    use super::*;

    #[component]
    fn ControlsHarness(
        viewer_related: bool,
        official: Option<OfficialStatusWire>,
        pending: bool,
        #[props(default)] refinement_changed: bool,
    ) -> Element {
        rsx! { OfficializeControls { official, viewer_related, topic_version: 7, wording_version: 2, pending, refinement_changed, onofficialize: move |_| {} } }
    }

    fn render(viewer_related: bool, official: Option<OfficialStatusWire>, pending: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            ControlsHarness,
            ControlsHarnessProps {
                official,
                viewer_related,
                pending,
                refinement_changed: false,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn changed_refinement_blocks_even_already_official_and_keeps_unrelated_notice() {
        for viewer_related in [false, true] {
            let mut dom = VirtualDom::new_with_props(
                ControlsHarness,
                ControlsHarnessProps {
                    official: Some(OfficialStatusWire {
                        official_version: 1,
                        topic_version: 7,
                        wording_version: 2,
                        agreement: None,
                    }),
                    viewer_related,
                    pending: false,
                    refinement_changed: true,
                },
            );
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert_eq!(html.contains("officialize-blocked"), viewer_related);
            assert_eq!(
                html.contains("Only related members can officialize"),
                !viewer_related
            );
            assert!(!html.contains("<button"));
            assert!(!html.contains("already official"));
        }
    }

    #[test]
    fn only_related_members_see_the_officialization_action() {
        let denied = render(false, None, false);
        assert!(denied.contains("Only related members can officialize this decision."));
        assert!(!denied.contains("<button"));
        let allowed = render(true, None, false);
        assert!(allowed.contains("Officialize decision"));
        assert!(allowed.contains("Officializing is not verification."));
        assert!(allowed.contains("aria-describedby=\"officialize-not-verification\""));
        assert!(!allowed.contains("role=\"status\""));
        assert!(!allowed.contains("role=\"alert\""));
        assert!(!allowed.contains("<article"));
        let pending = render(true, None, true);
        assert!(pending.contains("Officializing…"));
        assert!(pending.contains("disabled"));
    }

    #[test]
    fn already_official_wording_has_no_action_but_new_context_does() {
        let status = OfficialStatusWire {
            official_version: 3,
            wording_version: 2,
            topic_version: 7,
            agreement: None,
        };
        let html = render(true, Some(status.clone()), false);
        assert!(
            html.contains("This wording is already official as official version 3 at Topic v7.")
        );
        assert!(!html.contains("<button"));
        let html = render(
            true,
            Some(OfficialStatusWire {
                topic_version: 6,
                ..status
            }),
            false,
        );
        assert!(html.contains("Officialize decision"));
    }

    #[component]
    fn RecoveryHarness(official: Option<OfficialStatusWire>, pending: bool) -> Element {
        rsx! {
            OfficializeControls { official, viewer_related: true, topic_version: 7, wording_version: 2, pending, recovering: true, onofficialize: move |_| {} }
            OfficializationRecovery { pending, onretry: move |_| {} }
        }
    }

    #[test]
    fn outcome_unknown_keeps_recovery_after_live_official_status_without_a_new_action() {
        for official in [
            None,
            Some(OfficialStatusWire {
                official_version: 3,
                wording_version: 2,
                topic_version: 7,
                agreement: None,
            }),
        ] {
            for pending in [false, true] {
                let mut dom = VirtualDom::new_with_props(
                    RecoveryHarness,
                    RecoveryHarnessProps {
                        official: official.clone(),
                        pending,
                    },
                );
                dom.rebuild_in_place();
                let html = dioxus_ssr::render(&dom);
                assert!(html.contains("id=\"officialize-recovery\""));
                assert!(html.contains("aria-describedby=\"officialization-recovery-reason\""));
                assert!(!html.contains("id=\"officialize-decision\""));
                assert_eq!(html.matches("<button").count(), 1);
                assert_eq!(html.contains("disabled"), pending);
                assert!(html.contains(if pending {
                    "Confirming officialization…"
                } else {
                    "Officialize again to confirm"
                }));
                if official.is_some() {
                    assert!(html.contains(
                        "This wording is already official as official version 3 at Topic v7."
                    ));
                }
            }
        }
    }

    #[test]
    fn officialization_errors_preserve_known_outcomes_and_uncertain_retries() {
        for (error, expected) in [
            ("Context changed since you loaded it; reload to compare", "the topic, the wording or the statements changed"),
            ("Officializing requires explicit agreement from every related member on the current wording at the current topic version.", "every related member must explicitly agree"),
            ("This wording is already official at the current topic version.", "This wording is already official"),
            ("Only related members can officialize this decision.", "Only related members"),
            ("not found", "Topic unavailable"),
            ("unavailable", "Outcome unknown: officialization may or may not have been recorded."),
        ] {
            assert!(officialization_failure(&ServerFnError::new(error)).contains(expected));
        }
    }

    #[component]
    fn ClosesHarness(closes_reconsideration: Option<(u64, u64)>) -> Element {
        rsx! { OfficializeControls { official: None, viewer_related: true, topic_version: 9, wording_version: 2, pending: false, closes_reconsideration, onofficialize: move |_| {} } }
    }

    #[test]
    fn officializing_during_reconsideration_says_it_closes_it_after_the_not_verification_line() {
        let render = |closes_reconsideration| {
            let mut dom = VirtualDom::new_with_props(
                ClosesHarness,
                ClosesHarnessProps {
                    closes_reconsideration,
                },
            );
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom)
        };
        let html = render(Some((1, 1)));
        let line = "<p id=\"officialize-closes-reconsideration\">Officializing closes reconsideration 1. Official version 1 then stays as a past official version.</p>";
        assert!(
            html.contains(&format!(
                "stay open.</p>{line}<button id=\"officialize-decision\""
            )),
            "{html}"
        );
        assert!(
            html.contains("aria-describedby=\"officialize-not-verification\""),
            "the action keeps its description: {html}"
        );
        assert!(!render(None).contains("officialize-closes-reconsideration"));
    }

    fn reconsideration(status: ReconsiderationStatusWire) -> ReconsiderationWire {
        ReconsiderationWire {
            reconsideration: 1,
            official_version: 1,
            agreed_topic_version: 6,
            opened_topic_version: 7,
            opened_at_micros: 0,
            status,
            closed_topic_version: (status != ReconsiderationStatusWire::Open).then_some(8),
            closed_at_micros: (status != ReconsiderationStatusWire::Open).then_some(0),
            reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized).then_some(2),
            causes: vec![],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: false,
            viewer_confirmed: false,
        }
    }

    #[component]
    fn StatusHarness(
        official: OfficialStatusWire,
        reconsideration: Option<ReconsiderationWire>,
    ) -> Element {
        rsx! { OfficialStatus { official, reconsideration } }
    }

    fn render_status(
        agreement: Option<OfficialAgreementStateWire>,
        reconsideration: Option<ReconsiderationWire>,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            StatusHarness,
            StatusHarnessProps {
                official: OfficialStatusWire {
                    official_version: 1,
                    wording_version: 2,
                    topic_version: 6,
                    agreement,
                },
                reconsideration,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn the_official_status_states_not_current_and_closed_reconsiderations_only() {
        let status = "<p id=\"decision-official-status\">Official version 1 records decision wording v2 at Topic v6. Read it in the Official view of the topic workbench.</p>";
        let current = render_status(None, None);
        assert_eq!(current, status);
        let html = render_status(
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version: 6,
            }),
            None,
        );
        assert_eq!(html, format!("{status}<p id=\"decision-official-not-current\">Official version 1 is no longer the current agreement: the topic changed after Topic v6 without a change that opens reconsideration. It stays the official content.</p>"));
        let open = render_status(
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: 7,
            }),
            Some(reconsideration(ReconsiderationStatusWire::Open)),
        );
        assert_eq!(open, status, "the open reconsideration has its own section");
        let html = render_status(
            None,
            Some(reconsideration(ReconsiderationStatusWire::NoChangeNeeded)),
        );
        assert!(html.ends_with("<p id=\"decision-reconsideration-closed\">Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.</p>"), "{html}");
        let html = render_status(
            None,
            Some(reconsideration(ReconsiderationStatusWire::Reofficialized)),
        );
        assert!(html.ends_with("<p id=\"decision-reconsideration-closed\">Reconsideration 1 closed when the decision was officialized again as official version 2.</p>"), "{html}");
        for html in [current, open] {
            assert!(!html.contains("role="), "{html}");
        }
    }
}

#[cfg(test)]
mod premise_tests {
    use super::*;

    const P: &str = "Most decisions are written down";
    const Q: &str = "Teams keep meeting notes";

    fn premise(id: u128, claim: &str, condition: Option<&str>) -> DecisionPremiseWire {
        DecisionPremiseWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Conditional assumption".into(),
            condition: condition.map(Into::into),
        }
    }

    fn candidate(id: u128, claim: &str) -> PremiseCandidateWire {
        PremiseCandidateWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Conditional assumption".into(),
        }
    }

    fn change(topic_version: u64, path: &[&str]) -> PremiseChangeWire {
        PremiseChangeWire {
            topic_version,
            premise_claim_id: Uuid::from_u128(10),
            text: format!("Premise changed — review needed: “{Q}”, on which decision premise “{P}” depends, changed from Conditional assumption to Uncertainty at Topic v{topic_version}."),
            path: path.iter().map(|claim| (*claim).into()).collect(),
        }
    }

    #[component]
    fn PremisesHarness(
        premises: Vec<DecisionPremiseWire>,
        review: Option<PremiseReviewWire>,
        truncated: bool,
    ) -> Element {
        rsx! { DecisionPremises { topic_id: Uuid::from_u128(7), wording_version: 2, premises, review, truncated } }
    }

    fn render(
        premises: Vec<DecisionPremiseWire>,
        review: Option<PremiseReviewWire>,
        truncated: bool,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            PremisesHarness,
            PremisesHarnessProps {
                premises,
                review,
                truncated,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn wording_without_premises_says_none_linked_only() {
        let html = render(Vec::new(), None, false);
        assert!(html.contains("<h4>Premises</h4>"));
        assert!(html.contains("<p>No premises linked.</p>"));
        for absent in [
            "decision-premises",
            "decision-premise-truncated",
            "decision-premise-status",
            "decision-premise-changes",
            "role=\"status\"",
            "role=\"alert\"",
            "<article",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn linked_premises_show_state_condition_and_claim_anchor() {
        let html = render(
            vec![premise(10, P, Some("Audit first")), premise(11, Q, None)],
            None,
            true,
        );
        assert!(html.contains("<ul id=\"decision-premises\">"));
        assert!(html.contains("data-premise-state=\"Conditional assumption\""));
        assert!(html.contains(&format!(
            "Conditional assumption: “{P}” Condition: Audit first"
        )));
        assert!(html.contains(&format!("Conditional assumption: “{Q}”")));
        assert!(!html.contains(&format!("“{Q}” Condition:")));
        assert!(html.contains(&format!("href=\"#claim-{}\"", Uuid::from_u128(10))));
        assert_eq!(html.matches("Open premise").count(), 2);
        assert!(html.contains("<p id=\"decision-premise-truncated\">Dependencies more than 8 steps away or beyond 64 claims are not followed for this wording.</p>"));
        assert!(!html.contains("No premises linked."));
        assert!(!html.contains("decision-premise-status"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("<article"));
    }

    #[test]
    fn premise_review_states_need_and_resolution_with_chain_lines() {
        let changes = vec![change(5, &[P]), change(7, &[P, Q])];
        let html = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: true,
                changes: changes.clone(),
            }),
            false,
        );
        assert!(html.contains("<p id=\"decision-premise-status\">Premise changed — review needed. A premise of decision wording v2 changed at Topic v7.</p>"));
        assert!(html.contains("<ol id=\"decision-premise-changes\">"));
        assert!(html.contains(&changes[0].text));
        assert!(html.contains(&changes[1].text));
        assert_eq!(html.matches("Chain: ").count(), 1);
        assert!(html.contains(&format!("<p>Chain: “{P}” → “{Q}”</p>")));
        let resolved = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: false,
                changes,
            }),
            false,
        );
        assert!(resolved.contains("Premise changed at Topic v7. Every related member stated on decision wording v2 again since."));
        assert!(!resolved.contains("review needed. A premise"));
        assert!(!resolved.contains("role=\"status\""));
        assert!(!resolved.contains("role=\"alert\""));
    }

    #[test]
    fn premise_changes_are_followed_by_the_impact_review_link_only() {
        let link = "<a id=\"decision-premise-impact-link\" class=\"underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact\">Review the impact (S-09)</a>";
        let changes = vec![change(7, &[P, Q])];
        let html = render(
            vec![premise(10, P, None)],
            Some(PremiseReviewWire {
                review_needed: true,
                changes: changes.clone(),
            }),
            false,
        );
        assert!(html.contains(&format!("</ol>{link}")), "{html}");
        assert!(html.find(&changes[0].text).unwrap() < html.find(link).unwrap());
        assert_eq!(html.matches("Review the impact (S-09)").count(), 1);
        for review in [
            None,
            Some(PremiseReviewWire {
                review_needed: false,
                changes: Vec::new(),
            }),
        ] {
            let html = render(vec![premise(10, P, None)], review, false);
            assert!(!html.contains("Review the impact"), "{html}");
        }
    }

    #[component]
    fn ChoicesHarness(candidates: Vec<PremiseCandidateWire>, selected: Vec<Uuid>) -> Element {
        rsx! { PremiseChoices { candidates, selected, ontoggle: move |_| {} } }
    }

    fn render_choices(candidates: Vec<PremiseCandidateWire>, selected: Vec<Uuid>) -> String {
        let mut dom = VirtualDom::new_with_props(
            ChoicesHarness,
            ChoicesHarnessProps {
                candidates,
                selected,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn premise_choices_label_candidates_and_precheck_current_premises() {
        let html = render_choices(
            vec![candidate(10, P), candidate(11, Q)],
            vec![Uuid::from_u128(11)],
        );
        assert!(html.contains("<legend>Premises (optional)</legend>"));
        assert!(html.contains("<p id=\"premise-help\">Link the claims this wording depends on. If a linked claim, a claim it depends on, or a source they cite changes, the decision is marked for review.</p>"));
        assert_eq!(html.matches("type=\"checkbox\"").count(), 2);
        assert_eq!(html.matches("checked").count(), 1);
        assert!(html.find("checked").unwrap() > html.find(&format!("“{P}”")).unwrap());
        assert!(html.contains(&format!("Conditional assumption: “{Q}”")));
        assert!(!html.contains("No claims to link yet."));
        assert!(!html.contains(&Uuid::from_u128(10).to_string()));
        let empty = render_choices(Vec::new(), Vec::new());
        assert!(empty.contains("<p>No claims to link yet.</p>"));
        assert!(!empty.contains("checkbox"));
        assert!(!empty.contains("role=\"alert\""));
    }

    #[test]
    fn requested_premises_follow_candidate_order_and_lines_quote_claims() {
        let candidates = vec![candidate(10, P), candidate(11, Q), candidate(12, "Lunch")];
        assert_eq!(
            requested_premises(&candidates, &[Uuid::from_u128(12), Uuid::from_u128(10)]),
            Ok(vec![Uuid::from_u128(10), Uuid::from_u128(12)])
        );
        assert_eq!(
            requested_premises(&candidates, &[Uuid::from_u128(99)]),
            Ok(Vec::new())
        );
        let nine: Vec<PremiseCandidateWire> = (20..29).map(|id| candidate(id, "Claim")).collect();
        let checked: Vec<Uuid> = nine.iter().map(|candidate| candidate.claim_id).collect();
        assert_eq!(
            requested_premises(&nine[..8], &checked).map(|premises| premises.len()),
            Ok(8)
        );
        assert_eq!(
            requested_premises(&nine, &checked),
            Err("Link at most 8 premises to a decision wording.")
        );
        assert_eq!(
            premises_line(&[premise(10, P, None), premise(11, Q, Some("c"))]),
            format!("Premises: “{P}”; “{Q}”")
        );
        assert_eq!(
            chain_line(&[P.into(), Q.into()]),
            format!("Chain: “{P}” → “{Q}”")
        );
    }
}
