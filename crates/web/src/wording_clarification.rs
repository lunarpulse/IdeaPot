// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AI wording suggestions, server side: the server function that requests one
//! for the stored decision wording version the owner is looking at, the wire
//! form of the owner's stored suggestions, and the sentences and tokens the
//! server says of a request it refuses, which the screen compares with. The
//! region, its request state and the use of a suggestion are
//! `wording_suggestions.rs`.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::WordingClarificationRequestWire;
#[cfg(feature = "server")]
use ideapot_wire::{ClarifiedFieldWire, WordingClarificationWire};

/// Requests an AI wording suggestion for the stored decision wording version
/// the owner is looking at, as its progress stream (`crate::job_progress`).
/// A non-owner or unknown session gets the same "not found" refusal as a
/// missing one.
#[server]
pub async fn suggest_wording_clarification(
    request: WordingClarificationRequestWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    Ok(crate::job_progress::job_stream(wording_job(request)).await)
}

/// The checks `suggest_wording_clarification` makes before the suggestion
/// runs, in order: the requester's session, the model, the limits, then the
/// ids. A wording suggestion has no text of the requester's own: only when a
/// stage hook is set (a test build) is the topic's title read as its probe.
#[cfg(feature = "server")]
async fn wording_job(
    request: WordingClarificationRequestWire,
) -> Result<crate::job_progress::Job, ServerFnError> {
    let WordingClarificationRequestWire {
        session_id,
        command_id,
        topic_version,
        wording_version,
    } = request;
    let (state, view) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| crate::refusal::refused(ideapot_wire::MessageCodeWire::AiUnavailable))?
        .to_owned();
    if state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(crate::refusal::refused(
            ideapot_wire::MessageCodeWire::Denied,
        ));
    }
    let session_id = Uuid::parse_str(&session_id).map_err(|_| crate::refusal::not_found())?;
    let command_id = Uuid::parse_str(&command_id).map_err(|_| crate::refusal::invalid_request())?;
    let probe = match (
        state.ai_stage_hook.is_some(),
        state.ai_session_read.as_deref(),
    ) {
        (true, Some(reader)) => reader
            .topic_content(view.state.topic_id)
            .await
            .ok()
            .flatten()
            .map(|topic| topic.title_text)
            .unwrap_or_default(),
        _ => String::new(),
    };
    crate::job_progress::Job::accepted(
        state,
        &view,
        principal,
        crate::job_progress::JobRequest {
            session_id,
            command_id,
            model_id,
            probe,
            work: crate::job_progress::JobWork::Wording {
                topic_version,
                wording_version,
            },
        },
    )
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
            perspective_omissions: view.perspective_omissions,
            stale: view.stale,
        })
        .collect()
}
