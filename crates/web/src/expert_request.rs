// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Expert clarification requests, server side: the server functions that list
//! the related members a request may go to, read and answer the requests sent
//! to the viewer, withdraw a request or an answer and read earlier expert
//! answers, the wire conversions they share, and the sentences the server says
//! of a request that cannot take a response, which the screens compare with.
//! The forms, the lists and the earlier-answer lookups are `expert_forms.rs`,
//! `expert_records.rs` and `answer_reuse.rs`.
//!
//! The recipient surface is fed only by `read_incoming_expert_requests_reflected`
//! and the recipient's own commands, whose DTO carries no session, turn or
//! command identifier.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::{
    ExpertAnswerCandidateWire, ExpertAnswerWire, ExpertCandidateWire, ExpertDeclineWire,
    ExpertExchangeCommandWire, ExpertRequestWire, ExpertSuggestionRequestWire,
    ExpertSuggestionWire, IncomingExpertRequestWire,
};
#[cfg(feature = "server")]
use ideapot_wire::{ExpertResponseStateWire, ExpertResponseWire};
#[cfg(feature = "server")]
use std::collections::BTreeMap;

#[cfg(feature = "server")]
fn delivery(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::ExpertRequestDelivery<'_>, ServerFnError> {
    let unavailable = crate::refusal::session_unavailable;
    Ok(ideapot_application::ExpertRequestDelivery {
        sessions: state.ai_session_read.as_deref().ok_or_else(unavailable)?,
        workbench: state.workbench_read.as_deref().ok_or_else(unavailable)?,
        content: state.topic_content.as_deref().ok_or_else(unavailable)?,
    })
}

#[cfg(feature = "server")]
fn exchange_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::ExpertExchangePorts<'_>, ServerFnError> {
    let reads = delivery(state)?;
    Ok(ideapot_application::ExpertExchangePorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(crate::refusal::session_unavailable)?,
        sessions: reads.sessions,
        workbench: reads.workbench,
        content: reads.content,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

#[cfg(feature = "server")]
async fn authenticated() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)
}

/// Topic, request and command ids of a recipient command. Unparseable topic
/// and request ids are indistinguishable from unknown ones.
#[cfg(feature = "server")]
fn exchange_ids(
    topic_id: &str,
    request_id: &str,
    command_id: &str,
) -> Result<(Uuid, Uuid, Uuid), ServerFnError> {
    let not_found = |_| crate::refusal::not_found();
    Ok((
        Uuid::parse_str(topic_id).map_err(not_found)?,
        Uuid::parse_str(request_id).map_err(not_found)?,
        Uuid::parse_str(command_id).map_err(|_| crate::refusal::invalid_request())?,
    ))
}

/// A response as its reader may see it; an open exchange has none.
#[cfg(feature = "server")]
pub(crate) fn expert_response_wire(
    response: ideapot_application::ExpertResponseSummary,
) -> Option<ExpertResponseWire> {
    use ideapot_application::ExpertExchangeStatus as Status;
    let state = match response.status {
        Status::Open => return None,
        Status::Answered => ExpertResponseStateWire::Answered,
        Status::Declined => ExpertResponseStateWire::Declined,
        Status::AnswerWithdrawn => ExpertResponseStateWire::AnswerWithdrawn,
        Status::RequestWithdrawn => ExpertResponseStateWire::RequestWithdrawn,
    };
    Some(ExpertResponseWire {
        state,
        answer: response.answer,
        note: response.note,
        responded_at_micros: response.responded_at_micros,
        context_topic_version: response.context_topic_version,
        available: response.available,
    })
}

#[cfg(feature = "server")]
fn incoming_wire(request: ideapot_application::IncomingExpertRequest) -> IncomingExpertRequestWire {
    IncomingExpertRequestWire {
        request_id: request.request_id.to_string(),
        requester: request.requester_handle,
        question: request.question,
        reason: request.reason,
        context_topic_version: request.context_topic_version,
        sent_at_micros: request.dispatched_at_micros,
        response: request.response.and_then(expert_response_wire),
    }
}

/// Handles of the topic's current members, for a caller that already proved it
/// owns a session in the topic.
#[cfg(feature = "server")]
pub(crate) async fn member_handles(
    state: &crate::app_state::AppState,
    topic_id: Uuid,
) -> Result<BTreeMap<Uuid, String>, ServerFnError> {
    delivery(state)?
        .member_handles(topic_id)
        .await
        .map_err(crate::routes::ai_session_failure)
}

/// Related members the session owner may choose from. Not found for anyone
/// who does not own the session.
#[server]
pub async fn list_expert_candidates(
    session_id: String,
) -> Result<Vec<ExpertCandidateWire>, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| crate::refusal::not_found())?;
    let candidates = delivery(&state)?
        .candidates(&principal, session_id)
        .await
        .map_err(crate::routes::ai_session_failure)?;
    Ok(candidates
        .into_iter()
        .map(|candidate| ExpertCandidateWire {
            member_id: candidate.member_id.to_string(),
            handle: candidate.handle,
            reason: candidate.reason,
        })
        .collect())
}

/// The author's explicit ask for an AI order over the candidates, after
/// writing the question. It runs on the existing model admission path
/// (processing approval, one question of the session limit) and is refused
/// like any other model call; the order is returned to the requester only and
/// never stored. Not found for anyone who does not own the session.
#[server]
pub async fn suggest_expert_recipients(
    request: ExpertSuggestionRequestWire,
) -> Result<ExpertSuggestionWire, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&request.session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)?;
    let unavailable = crate::refusal::session_unavailable;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| crate::refusal::refused(ideapot_wire::MessageCodeWire::AiUnavailable))?;
    if state.ai_question_limit.is_none() {
        return Err(crate::refusal::refused(
            ideapot_wire::MessageCodeWire::Denied,
        ));
    }
    let session_id =
        Uuid::parse_str(&request.session_id).map_err(|_| crate::refusal::not_found())?;
    let command_id =
        Uuid::parse_str(&request.command_id).map_err(|_| crate::refusal::invalid_request())?;
    let ports = ideapot_application::AiSessionModelPorts {
        commit: state.topic_commit.as_deref().ok_or_else(unavailable)?,
        reader: state.ai_session_read.as_deref().ok_or_else(unavailable)?,
        workbench: state.workbench_read.as_deref().ok_or_else(unavailable)?,
        content: state.topic_content.as_deref().ok_or_else(unavailable)?,
        model: state
            .ai_model
            .as_deref()
            .ok_or_else(|| crate::refusal::refused(ideapot_wire::MessageCodeWire::AiUnavailable))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    };
    let suggestion = ideapot_application::suggest_expert_recipients(
        &ports,
        &principal,
        ideapot_application::SuggestExpertRecipientsRequest {
            session_id,
            command_id,
            question: request.question,
            model_id,
            input_budget: state.ai_context_input_budget,
            answer_language: crate::i18n::request_answer_language(),
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    Ok(ExpertSuggestionWire {
        suggestions: suggestion
            .suggestions
            .into_iter()
            .map(|expert| ideapot_wire::SuggestedExpertWire {
                member_id: expert.member_id.to_string(),
                handle: expert.handle,
                reason: expert.reason,
            })
            .collect(),
        remaining: suggestion.remaining,
    })
}

/// Requests sent to the viewer in this topic. A member with nothing addressed
/// to them gets an empty list; a non-member gets "not found".
#[server]
pub async fn read_incoming_expert_requests_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<Vec<IncomingExpertRequestWire>>, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let state = crate::app_state::app_state();
    let (requests, position) = delivery(state)?
        .incoming_reflected(&principal, topic_id)
        .await
        .map_err(crate::routes::ai_session_failure)?;
    crate::live_updates::reflected(
        requests.into_iter().map(incoming_wire).collect(),
        position,
        minimum,
    )
}

/// The recipient's explicit "Send answer" after the preview. Anyone but the
/// request's eligible recipient gets the same "not found".
#[server]
pub async fn answer_expert_request(
    request: ExpertAnswerWire,
) -> Result<IncomingExpertRequestWire, ServerFnError> {
    let principal = authenticated().await?;
    let (topic_id, request_id, command_id) =
        exchange_ids(&request.topic_id, &request.request_id, &request.command_id)?;
    let state = crate::app_state::app_state();
    ideapot_application::answer_expert_request(
        &exchange_ports(state)?,
        &principal,
        ideapot_application::ExpertAnswerRequest {
            topic_id,
            request_id,
            command_id,
            answer: request.answer,
        },
    )
    .await
    .map(incoming_wire)
    .map_err(crate::routes::ai_session_failure)
}

/// The recipient's "Cannot answer", with an optional note for the requester.
#[server]
pub async fn decline_expert_request(
    request: ExpertDeclineWire,
) -> Result<IncomingExpertRequestWire, ServerFnError> {
    let principal = authenticated().await?;
    let (topic_id, request_id, command_id) =
        exchange_ids(&request.topic_id, &request.request_id, &request.command_id)?;
    let state = crate::app_state::app_state();
    ideapot_application::decline_expert_request(
        &exchange_ports(state)?,
        &principal,
        ideapot_application::ExpertDeclineRequest {
            topic_id,
            request_id,
            command_id,
            note: request.note,
        },
    )
    .await
    .map(incoming_wire)
    .map_err(crate::routes::ai_session_failure)
}

/// The responder withdraws their own answer; its body is no longer provided.
#[server]
pub async fn withdraw_expert_answer(
    request: ExpertExchangeCommandWire,
) -> Result<IncomingExpertRequestWire, ServerFnError> {
    let principal = authenticated().await?;
    let (topic_id, request_id, command_id) =
        exchange_ids(&request.topic_id, &request.request_id, &request.command_id)?;
    let state = crate::app_state::app_state();
    ideapot_application::withdraw_expert_answer(
        &exchange_ports(state)?,
        &principal,
        ideapot_application::ExpertAnswerWithdrawalRequest {
            topic_id,
            request_id,
            command_id,
        },
    )
    .await
    .map(incoming_wire)
    .map_err(crate::routes::ai_session_failure)
}

/// The session owner withdraws a sent request that has no response yet. The
/// question it used is not returned. Not found for anyone but the owner.
#[server]
pub async fn withdraw_expert_request(
    session_id: String,
    request_id: String,
    command_id: String,
) -> Result<ExpertRequestWire, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)?;
    if state.ai_question_limit.is_none() {
        return Err(crate::refusal::refused(
            ideapot_wire::MessageCodeWire::Denied,
        ));
    }
    let parsed_session = Uuid::parse_str(&session_id).map_err(|_| crate::refusal::not_found())?;
    let request_id = Uuid::parse_str(&request_id).map_err(|_| crate::refusal::not_found())?;
    let command_id = Uuid::parse_str(&command_id).map_err(|_| crate::refusal::invalid_request())?;
    let sent = ideapot_application::withdraw_expert_request(
        &exchange_ports(&state)?,
        &principal,
        ideapot_application::ExpertRequestWithdrawalRequest {
            session_id: parsed_session,
            request_id,
            command_id,
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    let (state, view) = crate::routes::owned_ai_session(&session_id).await?;
    let handles = member_handles(&state, view.state.topic_id).await?;
    Ok(crate::routes::expert_request_wire(
        sent.summary,
        sent.response,
        &view,
        &handles,
    ))
}

/// The owner's requests on one session with each recipient's response, read
/// so that it reflects at least `minimum`. Not found for anyone but the owner.
#[server]
pub async fn read_sent_expert_requests_reflected(
    session_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<Vec<ExpertRequestWire>>, ServerFnError> {
    let (state, view) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = crate::routes::request_principal(state.identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)?;
    if state.ai_question_limit.is_none() {
        return Err(crate::refusal::refused(
            ideapot_wire::MessageCodeWire::Denied,
        ));
    }
    let parsed_session = Uuid::parse_str(&session_id).map_err(|_| crate::refusal::not_found())?;
    let (sent, position) = delivery(&state)?
        .sent_reflected(&principal, parsed_session)
        .await
        .map_err(crate::routes::ai_session_failure)?;
    let handles = member_handles(&state, view.state.topic_id).await?;
    crate::live_updates::reflected(
        sent.into_iter()
            .map(|sent| {
                crate::routes::expert_request_wire(sent.summary, sent.response, &view, &handles)
            })
            .collect(),
        position,
        minimum,
    )
}

/// Viewers of an expert-answer lookup: the asker, plus the chosen recipient.
/// An unparseable recipient matches nothing rather than erroring.
#[cfg(feature = "server")]
fn expert_reuse_viewers(asker: Uuid, recipient_id: Option<String>) -> Option<Vec<Uuid>> {
    match recipient_id {
        None => Some(vec![asker]),
        Some(recipient) => Uuid::parse_str(&recipient)
            .ok()
            .map(|recipient| vec![asker, recipient]),
    }
}

/// Earlier expert answers the asker (and the chosen recipient, if any) may
/// read now, for the same normalized question. Read-only: no command, charge
/// or model call. Anyone else gets the same empty list.
#[server]
pub async fn find_expert_answer_candidates(
    topic_id: String,
    question: String,
    recipient_id: Option<String>,
) -> Result<Vec<ExpertAnswerCandidateWire>, ServerFnError> {
    let asker = crate::routes::reuse_asker().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let Some(viewers) = expert_reuse_viewers(asker, recipient_id) else {
        return Ok(Vec::new());
    };
    crate::routes::reuse_service()?
        .find_expert_answers(asker, &viewers, topic_id, &question)
        .await
        .map_err(crate::routes::persistence_failure)
}

/// Fresh read of one earlier expert answer for "Use this answer". Withdrawn,
/// missing and no-longer-visible answers are all the same `None`.
#[server]
pub async fn read_expert_answer_candidate(
    topic_id: String,
    request_id: String,
    recipient_id: Option<String>,
) -> Result<Option<ExpertAnswerCandidateWire>, ServerFnError> {
    let asker = crate::routes::reuse_asker().await?;
    let (Ok(topic_id), Ok(request_id), Some(viewers)) = (
        Uuid::parse_str(&topic_id),
        Uuid::parse_str(&request_id),
        expert_reuse_viewers(asker, recipient_id),
    ) else {
        return Ok(None);
    };
    crate::routes::reuse_service()?
        .read_expert_answer(asker, &viewers, topic_id, request_id)
        .await
        .map_err(crate::routes::persistence_failure)
}
