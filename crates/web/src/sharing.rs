// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-04 selected-content review and server-authoritative sharing delivery.
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::*;

pub(crate) fn facilitation_mode_label(mode: &str) -> Option<&'static str> {
    match mode {
        "clarification" => Some("Clarification"),
        "conflict_detection" => Some("Conflict detection"),
        "minority_views" => Some("Minority views"),
        "insight_generation" => Some("Insight generation"),
        "socratic" => Some("Socratic questioning"),
        _ => None,
    }
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::services::sharing::SharingService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::services::sharing::SharingService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .ai_session_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
    ))
}
#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("not found"))
}
#[cfg(feature = "server")]
fn actor_id(principal: &ideapot_application::Principal) -> Result<Uuid, ServerFnError> {
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}
#[cfg(feature = "server")]
pub async fn preview_sharing(
    request: SharingPreviewRequestWire,
) -> Result<SharingPreviewWire, ServerFnError> {
    let principal = principal().await?;
    service()?
        .preview(actor_id(&principal)?, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[cfg(feature = "server")]
pub async fn read_received_shares(topic_id: Uuid) -> Result<Vec<SharedItemWire>, ServerFnError> {
    let principal = principal().await?;
    service()?
        .received(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[cfg(feature = "server")]
pub async fn read_own_shares(topic_id: Uuid) -> Result<Vec<OwnShareWire>, ServerFnError> {
    let principal = principal().await?;
    service()?
        .own_shares(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn preview_sharing_reflected(
    request: SharingPreviewRequestWire,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<SharingPreviewWire>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .preview_reflected(actor_id(&principal)?, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn read_received_shares_reflected(
    topic_id: Uuid,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<Vec<SharedItemWire>>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .received_reflected(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn read_own_shares_reflected(
    topic_id: Uuid,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<Vec<OwnShareWire>>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .own_shares_reflected(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn share_selected_items(request: ShareItemsWire) -> Result<Vec<Uuid>, ServerFnError> {
    let principal = principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing::handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            sessions: state
                .ai_session_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            content: state
                .topic_content
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn stop_selected_share(request: StopSharingWire) -> Result<Vec<Uuid>, ServerFnError> {
    let principal = principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn save_private_insight(
    session_id: String,
    command_id: String,
    body: String,
) -> Result<AiSessionWire, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = principal().await?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    ideapot_application::record_insight(
        &ideapot_application::AiSessionCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::RecordInsightRequest {
            session_id,
            command_id,
            body,
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    let (_, view) = crate::routes::owned_ai_session(&session_id.to_string()).await?;
    crate::routes::session_payload(view).await
}

#[server]
pub async fn generate_sharing_summary(
    session_id: String,
    command_id: String,
    turn_ids: Vec<String>,
    material_ids: Vec<Uuid>,
) -> Result<AiSessionWire, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = principal().await?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let turns = turn_ids
        .iter()
        .map(|id| Uuid::parse_str(id).map_err(|_| ServerFnError::new("invalid request")))
        .collect::<Result<Vec<_>, _>>()?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?;
    ideapot_application::compose_summary(
        &ideapot_application::AiSessionModelPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            workbench: state
                .workbench_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            content: state
                .topic_content
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            model: state
                .ai_model
                .as_deref()
                .ok_or_else(|| ServerFnError::new("AI response unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::ComposeSummaryRequest {
            session_id,
            command_id,
            turn_ids: turns,
            material_ids,
            model_id,
            input_budget: state.ai_context_input_budget,
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    let (_, view) = crate::routes::owned_ai_session(&session_id.to_string()).await?;
    crate::routes::session_payload(view).await
}

#[cfg(feature = "server")]
pub(crate) async fn session_sharing_content(
    view: &ideapot_application::AiSessionView,
) -> Result<(Vec<AiInsightWire>, Vec<AiSummaryWire>), ServerFnError> {
    if view.insights.is_empty() && view.summaries.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    use ideapot_application::{AccessReadPort, AccessService, DomainEvent};
    let state = crate::app_state::app_state();
    let principal = actor_id(&principal().await?)?;
    let reads = state
        .workbench_read
        .as_ref()
        .ok_or_else(|| ServerFnError::new("unavailable"))?;
    let content = state
        .topic_content
        .as_ref()
        .ok_or_else(|| ServerFnError::new("unavailable"))?;
    let snapshot = reads
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(|_| ServerFnError::new("unavailable"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if !AccessService::<dyn AccessReadPort>::session_decision(
        principal,
        &snapshot.access,
        view.state.owner_id,
    )
    .allowed
    {
        return Err(ServerFnError::new("not found"));
    }
    let mut insights = Vec::new();
    for insight in &view.insights {
        let body = content
            .get(&insight.body)
            .await
            .map_err(|_| ServerFnError::new("unavailable"))?
            .ok_or_else(|| ServerFnError::new("unavailable"))?;
        insights.push(AiInsightWire {
            insight_id: insight.insight_id.to_string(),
            body,
        });
    }
    let mut summaries = Vec::new();
    for summary in &view.summaries {
        let available = AccessService::<dyn AccessReadPort>::summary_inputs_visible(
            principal,
            &snapshot,
            view.state.owner_id,
            &summary.materials,
        );
        let mut wire = AiSummaryWire {
            summary_id: summary.summary_id.to_string(),
            answer: None,
            inputs: Vec::new(),
            available,
            stale: Vec::new(),
        };
        if available {
            let body = content
                .get(&summary.output)
                .await
                .map_err(|_| ServerFnError::new("unavailable"))?
                .ok_or_else(|| ServerFnError::new("unavailable"))?;
            wire.answer =
                Some(serde_json::from_str(&body).map_err(|_| ServerFnError::new("unavailable"))?);
            for reference in &summary.turns {
                if let Some(index) = view
                    .turns
                    .iter()
                    .position(|turn| &turn.answer_ref == reference)
                {
                    wire.inputs.push(format!("Q&A {}", index + 1));
                }
            }
            for citation in &summary.materials {
                if let Some(material) = snapshot.events.iter().find_map(|recorded| match &recorded
                    .event
                {
                    DomainEvent::MaterialRegistered(item)
                        if item.material_id == citation.material_id =>
                    {
                        Some(item)
                    }
                    _ => None,
                }) {
                    let title = content
                        .get(&material.title)
                        .await
                        .map_err(|_| ServerFnError::new("unavailable"))?
                        .ok_or_else(|| ServerFnError::new("unavailable"))?;
                    wire.inputs.push(title);
                }
            }
        }
        summaries.push(wire);
    }
    // Re-evaluate each derivative, not just the topic version: input-share streams
    // may have been stopped while content was being read.
    let current = reads
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(|_| ServerFnError::new("unavailable"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if !AccessService::<dyn AccessReadPort>::session_decision(
        principal,
        &current.access,
        view.state.owner_id,
    )
    .allowed
    {
        return Err(ServerFnError::new("not found"));
    }
    let impact =
        ideapot_application::services::ai_impact::AiImpact::evaluate(principal, &current, view);
    for (summary, wire) in view.summaries.iter().zip(&mut summaries) {
        if !AccessService::<dyn AccessReadPort>::summary_inputs_visible(
            principal,
            &current,
            view.state.owner_id,
            &summary.materials,
        ) {
            wire.available = false;
            wire.answer = None;
            wire.inputs.clear();
        }
        if wire.available {
            wire.stale = impact.stale(summary.output.content_id);
            if let Some(answer) = &mut wire.answer {
                answer.stale = wire.stale.clone();
            }
        }
    }
    Ok((insights, summaries))
}

fn failure(error: ServerFnError) -> String {
    let text = error.to_string();
    if text.contains("stale") || text.contains("regenerate before use") {
        "Evidence changed — regenerate before use. Ask the question again or generate a new summary using current inputs.".into()
    } else if text.contains("Conflict")
        || text.contains("conflict")
        || text.contains("Sharing changed")
    {
        "Sharing changed since the preview; review again.".into()
    } else if text.contains("Denied")
        || text.contains("denied")
        || text.contains("recipient cannot")
    {
        "Not shared: a recipient cannot access every input. Review the preview again.".into()
    } else {
        "Sharing could not be confirmed. Your selections are retained; retry to confirm the same request.".into()
    }
}
fn excluded_notice(excluded: &SharingExcludedWire) -> String {
    let mut parts = Vec::new();
    for (count, singular, plural) in [
        (excluded.turns, "private Q&A turn", "private Q&A turns"),
        (excluded.insights, "insight", "insights"),
        (excluded.summaries, "summary", "summaries"),
    ] {
        if count > 0 {
            parts.push(format!(
                "{count} {}",
                if count == 1 { singular } else { plural }
            ));
        }
    }
    match parts.split_last() {
        None => "Not shared: no other private content is included.".into(),
        Some((last, [])) => format!("Not shared: {last} you did not select."),
        Some((last, earlier)) => format!(
            "Not shared: {} and {last} you did not select.",
            earlier.join(", ")
        ),
    }
}
fn excerpt(content: &SharingContentWire) -> String {
    let text = if !content.body.is_empty() {
        content.body.as_str()
    } else if let Some(question) = &content.question {
        question.as_str()
    } else {
        content
            .answer
            .as_ref()
            .and_then(|answer| {
                answer
                    .evidence
                    .iter()
                    .chain(&answer.hypotheses)
                    .chain(&answer.unknowns)
                    .next()
            })
            .map_or(content.title.as_str(), String::as_str)
    };
    let mut chars = text.chars();
    let mut value: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        value.push('…');
    }
    value
}
fn toggle<T: PartialEq + 'static>(mut signal: Signal<Vec<T>>, value: T, checked: bool) {
    signal.write().retain(|item| item != &value);
    if checked {
        signal.write().push(value);
    }
}

fn current_summary_materials(
    selected: &[Uuid],
    materials: &[ideapot_wire::workbench::MaterialWire],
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
fn close_preview(mut open: Signal<bool>, focus_return: String) {
    open.set(false);
    crate::workbench::restore_focus(&focus_return);
}

/// The channel of shared material whose body carries S-05 markers (an
/// offline record's blocks, an image's region); `None` for plain text.
fn structured_channel(content: &SharingContentWire) -> Option<String> {
    content
        .material_metadata
        .as_ref()
        .map(|metadata| metadata.channel.clone())
        .filter(|channel| {
            !content.body.is_empty() && (channel == "Offline record" || channel == "Image")
        })
}
#[component]
pub fn SharedContent(content: SharingContentWire, onfollow: EventHandler<String>) -> Element {
    rsx! {
        article { class: "mt-3 rounded border border-rule p-4",
            h3 { "{content.title}" }
            p {
                if content.kind == "AI summary" { "AI summary · derived" }
                else if content.kind == "Q&A" { "Q&A · original" }
                else { "{content.kind}" }
                " · by {content.author}"
            }
            if content.answer.is_none() {
                StaleNotice { reasons: content.stale.clone() }
            }
            if let Some(metadata) = &content.material_metadata {
                dl { "data-component": "shared-material-metadata",
                    dt { "Original location" } dd { "{metadata.original_location}" }
                    dt { "Source revision" } dd { "{metadata.source_revision}" }
                    dt { "Authored at" }
                    dd { "{metadata.authored_at_micros.map(crate::workbench::utc).unwrap_or_else(|| \"Unknown\".into())}" }
                    dt { "Channel" } dd { "{metadata.channel}" }
                }
                // The status S-05 shows travels with the shared material.
                if let Some(extraction) = &metadata.extraction { p { "{extraction}" } }
                if let Some(reason) = &metadata.extraction_reason { p { "Extraction reason: {reason}" } }
                if let Some(offline) = &metadata.offline {
                    div { role: "group", "aria-label": "Offline record", class: "mt-3",
                        p { "Kind: {offline.kind}" }
                        if let Some(status) = &offline.status { p { class: "font-semibold", "{status}" } }
                        p { "Recorder: {content.author}" }
                        p { class: "whitespace-pre-wrap", "Participation context: {offline.participation_context}" }
                    }
                }
            }
            // An offline record's or image's body shows as S-05 shows it.
            if let Some(channel) = structured_channel(&content) {
                crate::workbench::MaterialBody { channel, body: content.body.clone() }
            } else if !content.body.is_empty() {
                p { class: "whitespace-pre-wrap", "{content.body}" }
            }
            if let Some(question) = &content.question { h4 { "Question" } p { "{question}" } }
            if let Some(answer) = &content.answer { SharingAnswer { answer: answer.clone(), onfollow } }
            if !content.inputs.is_empty() {
                h4 { "Inputs used" }
                for (index, input) in content.inputs.iter().enumerate() { p { key: "{index}", "{input.title}" } }
            }
        }
    }
}
/// The existing wording for one stale cause; shared by every AI output notice.
pub(crate) fn stale_reason_label(reason: ideapot_wire::AiStaleReasonWire) -> &'static str {
    use ideapot_wire::AiStaleReasonWire;
    match reason {
        AiStaleReasonWire::EvidenceRevised => "Evidence changed — regenerate before use",
        AiStaleReasonWire::SourceWithdrawn => "Source withdrawn",
        AiStaleReasonWire::OriginalLocationUnavailable => "Original location unavailable",
        AiStaleReasonWire::DependsOnStaleAnswer => "Depends on a stale answer",
        AiStaleReasonWire::ClaimCorrected => "Claim corrected after an objection",
        AiStaleReasonWire::InvariantRevised => "Invariant revised",
    }
}
#[component]
pub(crate) fn StaleNotice(reasons: Vec<ideapot_wire::AiStaleReasonWire>) -> Element {
    if reasons.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { "data-component": "ai-stale", role: "status", class: "mt-2 rounded border border-rule p-3",
            for reason in reasons {
                p { "{stale_reason_label(reason)}" }
            }
            p { "This historical output cannot be used as context, selected, or shared. Ask the question again or generate a new summary using current inputs. Current permissions, processing approval, and the question budget apply." }
        }
    }
}

#[component]
pub fn SharingAnswer(answer: AiAnswerWire, onfollow: EventHandler<String>) -> Element {
    rsx! {
        StaleNotice { reasons: answer.stale.clone() }
        if answer.stale.is_empty() {
            AnswerBody { answer, onfollow }
        } else {
            details {
                summary { "Historical — evidence changed" }
                AnswerBody { answer, onfollow }
            }
        }
    }
}

#[component]
fn AnswerBody(answer: AiAnswerWire, onfollow: EventHandler<String>) -> Element {
    rsx! {
        crate::routes::PartialPerspectiveNotice { perspective: answer.partial_perspective.clone(), onfollow }
        if answer.inaccessible_evidence_count > 0 {
            p { "{answer.inaccessible_evidence_count} evidence items were omitted because they are not accessible." }
        }
        p { "data-component": "ai-generated-notice", class: "mt-2 text-ui text-ink-soft", "생성된 내용(검증 아님)" }
        h4 { "Evidence" }
        for (index, text) in answer.evidence.iter().enumerate() { p { key: "e-{index}", class: "whitespace-pre-wrap", "{text}" } }
        h4 { "Hypotheses" }
        for (index, text) in answer.hypotheses.iter().enumerate() { p { key: "h-{index}", class: "whitespace-pre-wrap", "{text}" } }
        h4 { "Unknowns" }
        for (index, text) in answer.unknowns.iter().enumerate() { p { key: "u-{index}", class: "whitespace-pre-wrap", "{text}" } }
        if let Some(follow_up) = &answer.follow_up {
            h4 { "Follow-up question" }
            p { class: "whitespace-pre-wrap", "{follow_up.question}" }
            p { "{follow_up.reason}" }
        }
    }
}

fn reuse_summary(answer: &AiAnswerWire) -> String {
    let text = answer
        .evidence
        .iter()
        .chain(&answer.hypotheses)
        .chain(&answer.unknowns)
        .find(|text| !text.trim().is_empty())
        .map_or("", String::as_str);
    let mut chars = text.chars();
    let mut summary: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        summary.push('…');
    }
    summary
}

#[component]
fn ReuseCandidateList(
    candidates: Vec<ReuseCandidateWire>,
    onuse: EventHandler<(String, String)>,
    onagain: EventHandler<()>,
) -> Element {
    if candidates.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { "aria-labelledby": "reuse-candidates-heading", class: "rounded border border-rule p-4",
            h3 { id: "reuse-candidates-heading", class: "text-doc-h3", "Earlier answers you can see" }
            ul {
                for (candidate_index, candidate) in candidates.into_iter().enumerate() {
                    li { key: "{candidate.session_id}-{candidate.turn_id}", class: "mt-3 rounded border border-rule p-3",
                        p {
                            id: "reuse-author-{candidate_index}",
                            class: "text-ui font-semibold",
                            "Author: {candidate.author}"
                        }
                        p { class: "text-ui text-ink-soft",
                            match candidate.source {
                                ReuseSourceWire::Own => "Source: Your earlier answer",
                                ReuseSourceWire::Shared => "Source: Shared answer",
                            }
                        }
                        if let Some(label) = candidate.facilitation_mode.as_deref().and_then(facilitation_mode_label) {
                            p { class: "text-ui text-ink-soft", "Facilitation mode: {label}" }
                        }
                        p { class: "whitespace-pre-wrap text-doc-body", "Question: {candidate.question}" }
                        p { class: "text-doc-body", "Summary: {reuse_summary(&candidate.answer)}" }
                        if candidate.source == ReuseSourceWire::Shared {
                            p { class: "mt-2 text-ui text-ink-soft",
                                "Another member's answer — your own question is asked from your perspective"
                            }
                        }
                        if !candidate.changed_context.is_empty() {
                            p { class: "mt-2 text-ui text-ink-soft",
                                "Context changed since this answer: "
                                for (index, change) in candidate.changed_context.iter().enumerate() {
                                    if index > 0 { ", " }
                                    match change {
                                        ReuseContextChangeWire::Claim => "claim",
                                        ReuseContextChangeWire::Invariant => "invariant",
                                        ReuseContextChangeWire::Material => "material",
                                    }
                                }
                            }
                        }
                        div { class: "mt-3 flex gap-3",
                            button {
                                r#type: "button",
                                "aria-describedby": "reuse-author-{candidate_index}",
                                class: "rounded border border-border-default px-4 py-3",
                                onclick: move |_| onuse.call((candidate.session_id.clone(), candidate.turn_id.clone())),
                                "Use this answer"
                            }
                            button {
                                r#type: "button",
                                "aria-describedby": "reuse-author-{candidate_index}",
                                class: "rounded border border-border-default px-4 py-3",
                                onclick: move |_| onagain.call(()),
                                "Ask again"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ReusedAnswer(candidate: ReuseCandidateWire, onfollow: EventHandler<String>) -> Element {
    rsx! {
        section { "aria-labelledby": "reused-answer-heading", class: "rounded border border-rule p-4",
            h3 { id: "reused-answer-heading", class: "text-doc-h3",
                "Earlier answer by {candidate.author} · not your understanding check"
            }
            SharingAnswer { answer: candidate.answer, onfollow }
        }
    }
}

/// Keyed by the complete input context at the callsite. Changing any input
/// unmounts this scope, cancelling both the idle timer and in-flight Use reads.
#[component]
pub(crate) fn ReuseAnswers(
    topic_id: String,
    question: String,
    facilitation_mode: Option<String>,
    onfollow: EventHandler<String>,
) -> Element {
    let mut dismissed = use_signal(|| false);
    let mut selection_generation = use_signal(|| 0_u64);
    let mut selected = use_signal(|| None::<ReuseCandidateWire>);
    let mut notice = use_signal(|| None::<&'static str>);
    let lookup_topic_id = topic_id.clone();
    let mut candidates = use_resource(move || {
        let topic_id = lookup_topic_id.clone();
        let question = question.clone();
        let facilitation_mode = facilitation_mode.clone();
        async move {
            #[cfg(feature = "web")]
            {
                if normalize_reuse_question(&question).chars().count() < 3 {
                    return Ok(Vec::new());
                }
                gloo_timers::future::TimeoutFuture::new(600).await;
                crate::routes::find_reuse_candidates(topic_id, question, facilitation_mode).await
            }
            #[cfg(not(feature = "web"))]
            {
                let _ = (topic_id, question, facilitation_mode);
                Ok::<_, ServerFnError>(Vec::<ReuseCandidateWire>::new())
            }
        }
    });
    rsx! {
        if !dismissed() {
            if let Some(Ok(found)) = &*candidates.read_unchecked() {
                ReuseCandidateList {
                    candidates: found.clone(),
                    onuse: move |(session_id, turn_id): (String, String)| {
                        // Never render the list's cached answer as the selected answer.
                        dismissed.set(true);
                        selected.set(None);
                        notice.set(None);
                        let generation = selection_generation().wrapping_add(1);
                        selection_generation.set(generation);
                        let topic_id = topic_id.clone();
                        spawn(async move {
                            let result = crate::routes::read_reuse_candidate(topic_id, session_id, turn_id).await;
                            if selection_generation() != generation { return; }
                            match result {
                                Ok(Some(candidate)) => selected.set(Some(candidate)),
                                Ok(None) => notice.set(Some("This answer is no longer available")),
                                Err(_) => {
                                    dismissed.set(false);
                                    notice.set(Some("Earlier answers could not be loaded. Please try again."));
                                },
                            }
                        });
                    },
                    onagain: move |_| {
                        dismissed.set(true);
                        candidates.cancel();
                        selection_generation.with_mut(|generation| *generation = generation.wrapping_add(1));
                        selected.set(None);
                        notice.set(None);
                    },
                }
            }
        }
        if let Some(candidate) = selected() {
            ReusedAnswer { candidate, onfollow }
        }
        if let Some(text) = notice() {
            p { role: "status", class: "text-ui text-ink-soft", "{text}" }
        }
    }
}

#[component]
pub fn SharingWorkspace(
    topic_id: String,
    mut workbench_revision: Signal<u64>,
    session: Signal<Option<AiSessionWire>>,
    selection: Signal<Vec<ShareSelectionWire>>,
    mut preview_open: Signal<bool>,
    mut focus_return: Signal<String>,
    onfollow: EventHandler<String>,
    on_session_changed: EventHandler<()>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let Ok(topic) = Uuid::parse_str(&topic_id) else {
        return rsx! {};
    };
    let mut recipients = use_signal(Vec::<Uuid>::new);
    let mut preview_cursor = use_signal(String::new);
    let mut own_cursor = use_signal(String::new);
    let preview_minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::AiSession,
        ],
    );
    let own_minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[ChangeKind::Topic, ChangeKind::Share, ChangeKind::Material],
    );
    let material_minimum = crate::live_updates::use_minimum(
        Some(topic_id),
        &[
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Claim,
            ChangeKind::Share,
        ],
    );
    let mut preview = use_resource(move || {
        let open = preview_open();
        let minimum = preview_minimum();
        let request = SharingPreviewRequestWire {
            topic_id: topic,
            items: selection(),
            recipients: recipients(),
        };
        async move {
            if open {
                let result = crate::live_updates::read_reflected(|| {
                    preview_sharing_reflected(request.clone(), minimum.clone())
                })
                .await
                .map(|(value, cursor)| {
                    if minimum.is_some() {
                        live.applied.set(Some(cursor.clone()));
                    }
                    preview_cursor.set(cursor);
                    value
                });
                Some((request, result))
            } else {
                None
            }
        }
    });
    let own = use_resource(move || {
        let _revision = workbench_revision();
        let minimum = own_minimum();
        async move {
            crate::live_updates::read_reflected(|| {
                read_own_shares_reflected(topic, minimum.clone())
            })
            .await
            .map(|(value, cursor)| {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
                own_cursor.set(cursor);
                value
            })
        }
    });
    let materials = use_resource(move || {
        let _revision = workbench_revision();
        let minimum = material_minimum();
        async move {
            crate::live_updates::read_reflected(|| {
                crate::workbench::read_topic_workbench_reflected(topic.to_string(), minimum.clone())
            })
            .await
            .map(|(value, _)| value)
        }
    });
    let mut pending = use_signal(|| false);
    let mut feedback = use_signal(|| None::<String>);
    let mut retry = use_signal(|| None::<ShareItemsWire>);
    let mut stopping = use_signal(|| None::<OwnShareWire>);
    let mut stop_retry = use_signal(|| None::<StopSharingWire>);
    let mut insight = use_signal(String::new);
    let mut insight_retry = use_signal(|| None::<(String, String)>);
    let mut summary_turns = use_signal(Vec::<String>::new);
    let mut summary_materials = use_signal(Vec::<Uuid>::new);
    let mut summary_retry = use_signal(|| None::<(Vec<String>, Vec<Uuid>, String)>);
    use_effect(move || {
        let current = materials.read();
        let Some(Ok(current)) = &*current else {
            return;
        };
        let retained = current_summary_materials(&summary_materials.peek(), &current.materials);
        if *summary_materials.peek() != retained {
            summary_materials.set(retained);
        }
    });
    use_effect(move || {
        let Some(current) = session() else {
            return;
        };
        let usable_turn = |id: &str| {
            current
                .turns
                .iter()
                .any(|turn| turn.turn_id == id && turn.answer.stale.is_empty())
        };
        let retained_turns: Vec<_> = summary_turns
            .peek()
            .iter()
            .filter(|id| usable_turn(id))
            .cloned()
            .collect();
        if *summary_turns.peek() != retained_turns {
            summary_turns.set(retained_turns);
        }
        let retained_selection: Vec<_> = selection
            .peek()
            .iter()
            .filter(|item| match item {
                ShareSelectionWire::Turn {
                    session_id,
                    turn_id,
                } if session_id.to_string() == current.session_id => {
                    usable_turn(&turn_id.to_string())
                }
                ShareSelectionWire::Summary {
                    session_id,
                    summary_id,
                } if session_id.to_string() == current.session_id => {
                    current.summaries.iter().any(|summary| {
                        summary.summary_id == summary_id.to_string()
                            && summary.available
                            && summary.stale.is_empty()
                    })
                }
                _ => true,
            })
            .cloned()
            .collect();
        if *selection.peek() != retained_selection {
            let mut selection = selection;
            selection.set(retained_selection);
        }
    });
    rsx! {
        section { class: "mt-5 rounded border border-rule p-5", "aria-label": "Private sharing selections",
            if let Some(current) = session() {
                h2 { "Private insights" }
                form { onsubmit: move |event| {
                    event.prevent_default();
                    let Some(current) = session() else { return; };
                    let body = insight();
                    if pending() || body.trim().is_empty() { return; }
                    let command = insight_retry().filter(|(old, _)| old == &body).map(|(_, id)| id).unwrap_or_else(|| Uuid::now_v7().to_string());
                    insight_retry.set(Some((body.clone(), command.clone()))); pending.set(true);
                    spawn(async move {
                        match save_private_insight(current.session_id, command, body).await {
                            Ok(_) => { on_session_changed.call(()); insight.set(String::new()); insight_retry.set(None); feedback.set(Some("Insight saved.".into())); },
                            Err(error) => feedback.set(Some(failure(error))),
                        }
                        pending.set(false);
                    });
                },
                    label { r#for: "private-insight", "Insight" }
                    textarea { id: "private-insight", value: "{insight}", disabled: pending(), oninput: move |event| { if !pending() { insight.set(event.value()); } }, class: "block w-full rounded border border-rule p-3" }
                    button { r#type: "submit", disabled: pending(), "Save insight" }
                }
                for (index, item) in current.insights.iter().enumerate() {
                    article { key: "{item.insight_id}", h3 { "Insight {index + 1}" } p { "{item.body}" }
                        if let (Ok(session_id), Ok(insight_id)) = (Uuid::parse_str(&current.session_id), Uuid::parse_str(&item.insight_id)) {
                            Selection { label: format!("Select insight {} for sharing", index + 1), value: ShareSelectionWire::Insight { session_id, insight_id }, selection }
                        }
                    }
                }
                h2 { "Summaries for sharing" }
                for (index, turn) in current.turns.iter().enumerate() {
                    label { class: "block", input { r#type: "checkbox", disabled: !turn.answer.stale.is_empty(), checked: turn.answer.stale.is_empty() && summary_turns.read().contains(&turn.turn_id), onchange: {
                        let id = turn.turn_id.clone(); let stale = !turn.answer.stale.is_empty();
                        move |event: Event<FormData>| { if !stale { toggle(summary_turns, id.clone(), event.checked()); } }
                    } } "Include Q&A {index + 1}" }
                }
                if let Some(Ok(data)) = &*materials.read() {
                    for material in data.materials.iter().filter(|material| crate::workbench::ai_selectable(material)) {
                        label { class: "block", input { r#type: "checkbox", checked: summary_materials.read().contains(&material.material_id), onchange: {
                            let id = material.material_id; move |event: Event<FormData>| toggle(summary_materials, id, event.checked())
                        } } "Attach material: {material.title}" }
                    }
                }
                button { r#type: "button", disabled: pending() || !current.turns.iter().any(|turn| turn.answer.stale.is_empty() && summary_turns.read().contains(&turn.turn_id)) || current.remaining == 0 || (current.exhausted && !current.resumed),
                    onclick: move |_| {
                        let Some(current) = session() else { return; };
                        let turns: Vec<_> = summary_turns().into_iter().filter(|id| current.turns.iter().any(|turn| &turn.turn_id == id && turn.answer.stale.is_empty())).collect();
                        let attached = match &*materials.read() {
                            Some(Ok(data)) => current_summary_materials(&summary_materials.read(), &data.materials),
                            _ => summary_materials(),
                        };
                        if pending() || turns.is_empty() || current.remaining == 0 || (current.exhausted && !current.resumed) { return; }
                        let command = summary_retry().filter(|(old_turns, old_materials, _)| old_turns == &turns && old_materials == &attached).map(|(_, _, id)| id).unwrap_or_else(|| Uuid::now_v7().to_string());
                        summary_retry.set(Some((turns.clone(), attached.clone(), command.clone()))); pending.set(true);
                        spawn(async move {
                            match generate_sharing_summary(current.session_id, command, turns, attached).await {
                                Ok(_) => { on_session_changed.call(()); summary_retry.set(None); feedback.set(Some("Summary generated.".into())); },
                                Err(error) => feedback.set(Some(failure(error))),
                            }
                            pending.set(false);
                        });
                    }, "Generate summary"
                }
                for (index, summary) in current.summaries.iter().enumerate() {
                    article { key: "{summary.summary_id}", h3 { "AI summary {index + 1}" }
                        if summary.available {
                            if let Some(answer) = &summary.answer { SharingAnswer { answer: answer.clone(), onfollow } }
                            h4 { "Inputs used" }
                            for (input_index, input) in summary.inputs.iter().enumerate() { p { key: "{input_index}", "{input}" } }
                            if let (Ok(session_id), Ok(summary_id)) = (Uuid::parse_str(&current.session_id), Uuid::parse_str(&summary.summary_id)) {
                                Selection { label: format!("Select summary {} for sharing", index + 1), value: ShareSelectionWire::Summary { session_id, summary_id }, selection, disabled: !summary.stale.is_empty() }
                            }
                        } else { p { "This summary is unavailable because you can no longer access one of its inputs." } }
                    }
                }
                p { id: "review-sharing-reason", if selection.read().is_empty() { "Select at least one item to share." } }
                button { id: "review-sharing", r#type: "button", "aria-disabled": "{selection.read().is_empty()}", "aria-describedby": "review-sharing-reason",
                    onclick: move |_| { if !selection.read().is_empty() { focus_return.set("review-sharing".into()); preview_open.set(true); } }, "Review sharing" }
            }
            if let Some(text) = feedback() { p { role: "status", "{text}" } }
        }
        if preview_open() {
            section { "data-component": "sharing-preview", "data-reflected-cursor": "{preview_cursor}", "aria-labelledby": "sharing-heading", class: "mt-5 rounded border border-rule p-5",
                tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                onkeydown: move |event| { if event.key() == Key::Escape { close_preview(preview_open, focus_return()); } },
                h2 { id: "sharing-heading", "Review before sharing" }
                match &*preview.read() {
                    Some(Some((request, Ok(value)))) => rsx! {
                        h3 { "Selected content" }
                        for (index, content) in value.content.iter().enumerate() { SharedContent { key: "{index}", content: content.clone(), onfollow } }
                        p { "{excluded_notice(&value.excluded)}" }
                        section { "data-component": "permission-panel",
                            h3 { "Recipients, scope and permission" }
                            fieldset { legend { "Recipients" }
                                for candidate in &value.candidates {
                                    label { class: "block", input { r#type: "checkbox", checked: recipients.read().contains(&candidate.principal_id), onchange: {
                                        let id = candidate.principal_id; move |event: Event<FormData>| toggle(recipients, id, event.checked())
                                    } } "{candidate.handle}" }
                                }
                            }
                            p { "Scope: This topic" } p { "Permission: Read" }
                        }
                        div { id: "sharing-reason", "data-component": "feedback-message", role: "status",
                            if !value.blocks.is_empty() {
                                p { span { "aria-hidden": "true", "✕ " } "Sharing blocked — a recipient cannot access an input" }
                                for (index, block) in value.blocks.iter().enumerate() {
                                    p { key: "reason-{index}", "{block.recipient_handle} cannot access “{block.input_title}”, an input of {block.item_title}. Widening a derived item requires a share from every input owner." }
                                    button { r#type: "button", onclick: { let id = block.recipient_id; move |_| recipients.write().retain(|recipient| recipient != &id) }, "Remove {block.recipient_handle} from recipients" }
                                }
                            } else if recipients.read().is_empty() { p { "Choose at least one recipient." } }
                            else { p { "All recipients can access every input of the selected content." } }
                        }
                        p { "If you stop sharing later, new reads use the current permissions. Content already read is not recalled." }
                        button { r#type: "button", disabled: pending() || *preview.state().read() != UseResourceState::Ready || request.items != *selection.read() || request.recipients != *recipients.read() || !value.blocks.is_empty() || recipients.read().is_empty(),
                            "aria-disabled": "{pending() || *preview.state().read() != UseResourceState::Ready || request.items != *selection.read() || request.recipients != *recipients.read() || !value.blocks.is_empty() || recipients.read().is_empty()}", "aria-describedby": "sharing-reason",
                            onclick: {
                                let value = value.clone();
                                let reviewed = request.clone();
                                move |_| {
                                    if pending() || *preview.state().peek() != UseResourceState::Ready || reviewed.items != *selection.peek() || reviewed.recipients != *recipients.peek() || !value.blocks.is_empty() || reviewed.recipients.is_empty() { return; }
                                    let proposed = ShareItemsWire { command_id: Uuid::now_v7(), topic_id: topic, items: reviewed.items.clone(), recipients: reviewed.recipients.clone(), expected_versions: value.expected_versions.clone() };
                                    let request = retry().filter(|old| old.items == proposed.items && old.recipients == proposed.recipients && old.expected_versions == proposed.expected_versions).unwrap_or(proposed);
                                    retry.set(Some(request.clone())); pending.set(true);
                                    spawn(async move {
                                        match share_selected_items(request).await {
                                            Ok(_) => { retry.set(None); recipients.set(Vec::new()); feedback.set(Some("Shared.".into())); close_preview(preview_open, focus_return()); workbench_revision += 1; },
                                            Err(error) => {
                                                let text = failure(error);
                                                if text.starts_with("Sharing changed") || text.starts_with("Not shared:") { retry.set(None); preview.restart(); }
                                                feedback.set(Some(text));
                                            },
                                        }
                                        pending.set(false);
                                    });
                                }
                            }, "Share"
                        }
                    },
                    Some(Some((_, Err(_)))) => rsx! { p { role: "alert", "The sharing preview is unavailable. Your selections are retained." } },
                    _ => rsx! { p { role: "status", "Preparing sharing preview…" } },
                }
                button { r#type: "button", onclick: move |_| close_preview(preview_open, focus_return()), "Back to edit" }
                button { r#type: "button", onclick: move |_| close_preview(preview_open, focus_return()), "Cancel" }
            }
        }
        section { "aria-label": "Your shares", "data-reflected-cursor": "{own_cursor}", class: "mt-5 rounded border border-rule p-5", h2 { "Your shares" }
            match &*own.read() {
                Some(Ok(items)) => rsx! {
                    if items.is_empty() { p { "You have no active shares in this topic." } }
                    for share in items {
                        article { key: "{share.share_id}",
                            p { "{share.content.kind}: {excerpt(&share.content)} — shared with {share.recipients.iter().map(|recipient| recipient.handle.as_str()).collect::<Vec<_>>().join(\", \")}" }
                            button { r#type: "button", onclick: { let share = share.clone(); move |_| stopping.set(Some(share.clone())) }, "Stop sharing" }
                        }
                    }
                },
                Some(Err(_)) => rsx! { p { role: "alert", "Your shares are unavailable." } },
                None => rsx! { p { role: "status", "Reading your shares…" } },
            }
            if let Some(share) = stopping() {
                p { "Stop sharing with {share.recipients.iter().map(|recipient| recipient.handle.as_str()).collect::<Vec<_>>().join(\", \")}? New reads use the current permissions. Content already read is not recalled." }
                button { r#type: "button", disabled: pending(), onclick: move |_| {
                    if pending() { return; }
                    let request = stop_retry().filter(|old| old.share_id == share.share_id).unwrap_or_else(|| StopSharingWire { command_id: Uuid::now_v7(), topic_id: topic, share_id: share.share_id });
                    stop_retry.set(Some(request.clone())); pending.set(true);
                    spawn(async move {
                        match stop_selected_share(request).await {
                            Ok(_) => { stop_retry.set(None); stopping.set(None); workbench_revision += 1; feedback.set(Some("Sharing stopped.".into())); },
                            Err(error) => feedback.set(Some(failure(error))),
                        }
                        pending.set(false);
                    });
                }, "Confirm stop sharing" }
                button { r#type: "button", onclick: move |_| stopping.set(None), "Keep sharing" }
            }
        }
    }
}
#[component]
pub(crate) fn Selection(
    label: String,
    value: ShareSelectionWire,
    selection: Signal<Vec<ShareSelectionWire>>,
    #[props(default)] disabled: bool,
) -> Element {
    rsx! { label { class: "block", input { r#type: "checkbox", disabled, checked: !disabled && selection.read().contains(&value), onchange: move |event: Event<FormData>| { if !disabled { toggle(selection, value.clone(), event.checked()); } } } "{label}" } }
}

#[component]
pub(crate) fn ReceivedShares(
    topic_id: Uuid,
    workbench_revision: Signal<u64>,
    onfollow: EventHandler<String>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut reflected_cursor = use_signal(String::new);
    let minimum_cursor = crate::live_updates::use_minimum(
        Some(topic_id.to_string()),
        &[
            ChangeKind::Topic,
            ChangeKind::Share,
            ChangeKind::Material,
            ChangeKind::AiSession,
        ],
    );
    let received = use_resource(move || {
        let _revision = workbench_revision();
        let minimum = minimum_cursor();
        async move {
            crate::live_updates::read_reflected(|| {
                read_received_shares_reflected(topic_id, minimum.clone())
            })
            .await
            .map(|(value, cursor)| {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
                reflected_cursor.set(cursor);
                value
            })
        }
    });
    rsx! {
        section { "aria-label": "Shared with you", "data-reflected-cursor": "{reflected_cursor}", class: "mt-5 rounded border border-rule p-5", h2 { "Shared with you" }
            match &*received.read() {
                Some(Ok(items)) => rsx! {
                    if items.is_empty() { p { "Nothing has been shared with you in this topic." } }
                    for share in items {
                        div { key: "{share.share_id}",
                            h3 { "{share.content.kind} shared by {share.sharer}" }
                            SharedContent { content: share.content.clone(), onfollow }
                        }
                    }
                },
                Some(Err(_)) => rsx! { p { role: "alert", "Shared content is unavailable." } },
                None => rsx! { p { role: "status", "Reading shared content…" } },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn SharedHarness(content: SharingContentWire) -> Element {
        rsx! { SharedContent { content, onfollow: move |_: String| {} } }
    }

    fn render(channel: &str, body: &str, offline: Option<OfflineMaterialWire>) -> String {
        let content = SharingContentWire {
            kind: "Material".into(),
            title: "Prep meeting".into(),
            author: "junho".into(),
            body: body.into(),
            question: None,
            answer: None,
            inputs: Vec::new(),
            stale: Vec::new(),
            material_metadata: Some(SharingMaterialMetadataWire {
                original_location: "Unknown".into(),
                source_revision: "Unknown".into(),
                authored_at_micros: None,
                channel: channel.into(),
                extraction: (channel == "Image").then(|| "Extraction unconfirmed".into()),
                extraction_reason: (channel == "Image")
                    .then(|| "Interpretation entered by a contributor; not verified".into()),
                unconfirmed: channel != "Markdown",
                offline,
            }),
        };
        let mut vdom = VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn shared_material_shows_its_s05_status_and_blocks_without_markers() {
        let missing = render(
            "Offline record",
            "[missing record]\nNobody took notes",
            Some(OfflineMaterialWire {
                kind: "Missing record".into(),
                participation_context: "junho (owner)".into(),
                status: Some("Missing record — not evidence".into()),
            }),
        );
        for text in [
            "Kind: Missing record",
            "Missing record — not evidence",
            "Participation context: junho (owner)",
            "Reason no record exists",
            "Nobody took notes",
        ] {
            assert!(missing.contains(text), "{text}: {missing}");
        }
        assert!(!missing.contains("[missing record]"), "{missing}");
        let explanation = render(
            "Offline record",
            "[interpretation]\nRead as a pause",
            Some(OfflineMaterialWire {
                kind: "Recorder explanation".into(),
                participation_context: "junho (owner)".into(),
                status: Some("Recorder explanation — not verified".into()),
            }),
        );
        assert!(explanation.contains("Recorder explanation — not verified"));
        assert!(explanation.contains("Recorder interpretation"));
        assert!(!explanation.contains("[interpretation]"), "{explanation}");
        let image = render("Image", "[region: top-right sign]\n\nExit B", None);
        assert!(image.contains("Extraction unconfirmed"));
        assert!(image.contains("Position: top-right sign"));
        assert!(!image.contains("[region:"), "{image}");
        // Plain text stays as it was shared.
        let markdown = render("Markdown", "[quote] is plain here", None);
        assert!(markdown.contains("[quote] is plain here"));
    }

    #[component]
    fn AnswerHarness(answer: AiAnswerWire) -> Element {
        rsx! { SharingAnswer { answer, onfollow: move |_: String| {} } }
    }

    #[test]
    fn shared_answer_labels_generated_content() {
        for stale in [
            Vec::new(),
            vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised],
        ] {
            let content = SharingContentWire {
                kind: "Q&A".into(),
                title: "Shared answer".into(),
                author: "Owner".into(),
                body: String::new(),
                question: Some("Question".into()),
                answer: Some(AiAnswerWire {
                    evidence: vec!["Generated evidence".into()],
                    hypotheses: vec!["Generated hypothesis".into()],
                    unknowns: vec!["Generated unknown".into()],
                    inaccessible_evidence_count: 0,
                    follow_up: Some(ideapot_wire::AiFollowUpWire {
                        question: "Suggested question".into(),
                        reason: "Remaining uncertainty".into(),
                    }),
                    partial_perspective: Default::default(),
                    stale,
                }),
                inputs: Vec::new(),
                stale: Vec::new(),
                material_metadata: None,
            };
            let mut vdom =
                VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
            vdom.rebuild_in_place();
            let html = dioxus_ssr::render(&vdom);
            for text in [
                "data-component=\"ai-generated-notice\"",
                "생성된 내용(검증 아님)",
                "Evidence",
                "Hypotheses",
                "Unknowns",
                "Follow-up question",
                "Generated evidence",
                "Suggested question",
            ] {
                assert!(html.contains(text), "{text}: {html}");
            }
        }
    }

    #[test]
    fn generated_notice_preserves_partial_notice_adjacency_and_answer_section_order() {
        fn ordered_answer(answer: AiAnswerWire) -> Element {
            rsx! {
                h3 { "Private AI response" }
                SharingAnswer { answer, onfollow: move |_: String| {} }
            }
        }
        let answer = AiAnswerWire {
            evidence: vec!["Recorded input".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 1,
            follow_up: None,
            partial_perspective: ideapot_wire::PartialPerspectiveWire {
                input_budget: Some(1),
                missing: vec![ideapot_wire::MissingPerspectiveWire {
                    kind: ideapot_wire::PerspectiveKindWire::Condition,
                    target: ideapot_wire::PerspectiveTargetWire::Claim {
                        id: Uuid::from_u128(1).to_string(),
                    },
                }],
            },
            stale: Vec::new(),
        };
        let mut vdom = VirtualDom::new_with_props(ordered_answer, answer);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        let after_heading = html.split_once("</h3>").unwrap().1;
        assert!(after_heading.starts_with("<div data-component=\"partial-perspective\""));
        let partial = html.find("data-component=\"partial-perspective\"").unwrap();
        let inaccessible = html.find("1 evidence items were omitted").unwrap();
        let generated = html.find("data-component=\"ai-generated-notice\"").unwrap();
        let evidence = html.find("<h4>Evidence</h4>").unwrap();
        assert!(partial < inaccessible && inaccessible < generated && generated < evidence);
    }

    fn reuse_candidate(source: ReuseSourceWire) -> ReuseCandidateWire {
        ReuseCandidateWire {
            session_id: "session".into(),
            turn_id: "turn".into(),
            source,
            author: if source == ReuseSourceWire::Own {
                "You"
            } else {
                "junho"
            }
            .into(),
            question: "What matters here?".into(),
            facilitation_mode: Some("clarification".into()),
            answer: AiAnswerWire {
                evidence: vec!["Recorded input".into()],
                hypotheses: Vec::new(),
                unknowns: Vec::new(),
                inaccessible_evidence_count: 0,
                follow_up: None,
                partial_perspective: Default::default(),
                stale: Vec::new(),
            },
            changed_context: vec![
                ReuseContextChangeWire::Claim,
                ReuseContextChangeWire::Material,
            ],
        }
    }

    #[component]
    fn ReuseListHarness(candidates: Vec<ReuseCandidateWire>) -> Element {
        rsx! { ReuseCandidateList { candidates, onuse: move |_| {}, onagain: move |_| {} } }
    }

    fn render_reuse_list(candidates: Vec<ReuseCandidateWire>) -> String {
        let mut vdom =
            VirtualDom::new_with_props(ReuseListHarness, ReuseListHarnessProps { candidates });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn reuse_candidates_preserve_turn_locators_and_show_attribution_and_reasons() {
        let html = render_reuse_list(vec![reuse_candidate(ReuseSourceWire::Shared)]);
        for text in [
            "aria-labelledby=\"reuse-candidates-heading\"",
            "Earlier answers you can see",
            "<ul",
            "<li",
            "Author: junho",
            "Source: Shared answer",
            "Facilitation mode: Clarification",
            "Question: What matters here?",
            "Summary: Recorded input",
            "your own question is asked from your perspective",
            "Context changed since this answer:",
            "claim",
            "material",
            "Use this answer",
            "Ask again",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains(">What matters here?</p>"), "{html}");
        assert!(!html.contains(">Recorded input</p>"), "{html}");
        assert!(!html.contains("type=\"submit\""), "{html}");
        let own = render_reuse_list(vec![reuse_candidate(ReuseSourceWire::Own)]);
        assert!(own.contains("Author: You"), "{own}");
        assert!(!own.contains("Another member"), "{own}");
        let empty = render_reuse_list(Vec::new());
        assert!(!empty.contains("<section"), "{empty}");
        assert!(!empty.contains("Earlier answers"), "{empty}");
    }

    #[test]
    fn reuse_actions_keep_exact_names_and_describe_their_own_author() {
        let first = reuse_candidate(ReuseSourceWire::Shared);
        let mut second = reuse_candidate(ReuseSourceWire::Own);
        second.turn_id = "other-turn".into();
        let html = render_reuse_list(vec![first, second]);
        for id in ["reuse-author-0", "reuse-author-1"] {
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{html}");
            assert_eq!(
                html.matches(&format!("aria-describedby=\"{id}\"")).count(),
                2,
                "{html}"
            );
        }
        assert_eq!(
            html.matches(">Use this answer</button>").count(),
            2,
            "{html}"
        );
        assert_eq!(html.matches(">Ask again</button>").count(), 2, "{html}");
    }

    #[component]
    fn ReusedHarness(candidate: ReuseCandidateWire) -> Element {
        rsx! { ReusedAnswer { candidate, onfollow: move |_| {} } }
    }

    #[test]
    fn reused_answer_is_not_an_understanding_check_and_uses_existing_generated_renderer() {
        let mut vdom = VirtualDom::new_with_props(
            ReusedHarness,
            ReusedHarnessProps {
                candidate: reuse_candidate(ReuseSourceWire::Shared),
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(
            html.contains("Earlier answer by junho · not your understanding check"),
            "{html}"
        );
        let notice = html.find("data-component=\"ai-generated-notice\"").unwrap();
        let evidence = html.find("<h4>Evidence</h4>").unwrap();
        assert!(notice < evidence, "{html}");
        assert!(html.contains("Recorded input"), "{html}");
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains("checkbox"), "{html}");
    }

    #[test]
    fn stale_answer_is_expandable_history_with_authorized_reasons_only() {
        let answer: AiAnswerWire = serde_json::from_value(serde_json::json!({
            "evidence": ["Historical evidence text"],
            "hypotheses": [],
            "unknowns": [],
            "inaccessible_evidence_count": 0,
            "follow_up": null,
            "stale": ["evidence_revised", "depends_on_stale_answer"]
        }))
        .unwrap();
        let mut vdom = VirtualDom::new_with_props(AnswerHarness, AnswerHarnessProps { answer });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("Evidence changed — regenerate before use"));
        assert!(html.contains("Depends on a stale answer"));
        assert!(html.contains("<details"));
        assert!(html.contains("Historical — evidence changed"));
        assert!(html.contains("Historical evidence text"));
        assert!(!html.contains("Source withdrawn"));
        assert!(!html.contains("Original location unavailable"));
    }

    #[test]
    fn summary_material_selection_prunes_excluded_and_missing_sources_but_keeps_revisions() {
        let mut material: ideapot_wire::workbench::MaterialWire = serde_json::from_str(
            r#"{
            "material_id":"00000000-0000-0000-0000-000000000001",
            "title":"Public evidence","contributor":"Owner","registered_at_micros":1,
            "version":1,"audience":"Topic members","can_revise":true,"versions":[],
            "original_location":"Unknown","source_revision":"Unknown","authored_at_micros":null
        }"#,
        )
        .unwrap();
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
}
