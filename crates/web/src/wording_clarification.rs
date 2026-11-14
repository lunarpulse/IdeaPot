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
use ideapot_wire::{AiSessionWire, WordingClarificationRequestWire};
#[cfg(feature = "server")]
use ideapot_wire::{ClarifiedFieldWire, WordingClarificationWire};

/// What the server says of a request for a suggestion it refuses.
pub(crate) const REQUEST_CONFLICT: &str = "request conflicts with current state";
pub(crate) const BUDGET_EXHAUSTED: &str = "question budget exhausted";
pub(crate) const REQUEST_DENIED: &str = "request denied";
pub(crate) const AI_UNAVAILABLE: &str = "AI response unavailable";
pub(crate) const NOT_RELATED: &str = "Only related members can request an AI wording suggestion.";
pub(crate) const NO_WORDING: &str = "There is no decision wording to clarify.";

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
