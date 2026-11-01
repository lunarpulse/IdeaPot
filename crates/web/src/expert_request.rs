// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-03 expert clarification requests: the owner's recipient choice, preview
//! and sent list, the recipient's "Expert requests for you" section with its
//! answer, "cannot answer" and withdrawal actions, and scoped reuse of earlier
//! expert answers.
//!
//! The recipient surface is fed only by `read_incoming_expert_requests_reflected`
//! and the recipient's own commands, whose DTO carries no session, turn or
//! command identifier. Expert answers are human text: they never carry the
//! generated-content notice and are never anyone's understanding check.
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    normalize_reuse_question, AiSessionWire, ChangeKind, ExpertAnswerCandidateWire,
    ExpertAnswerSourceWire, ExpertAnswerWire, ExpertCandidateWire, ExpertDeclineWire,
    ExpertExchangeCommandWire, ExpertRequestBlockWire, ExpertRequestCreateWire,
    ExpertRequestStatusWire, ExpertRequestWire, ExpertResponseStateWire, ExpertResponseWire,
    IncomingExpertRequestWire, ReuseContextChangeWire,
};
use std::collections::BTreeMap;

#[cfg(feature = "server")]
fn delivery(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::ExpertRequestDelivery<'_>, ServerFnError> {
    let unavailable = || ServerFnError::new("session unavailable");
    Ok(ideapot_application::ExpertRequestDelivery {
        sessions: state.ai_session_read.as_deref().ok_or_else(unavailable)?,
        workbench: state.workbench_read.as_deref().ok_or_else(unavailable)?,
        content: state.topic_content.as_deref().ok_or_else(unavailable)?,
    })
}

#[cfg(feature = "server")]
fn exchange_commit(
    state: &crate::app_state::AppState,
) -> Result<&dyn ideapot_application::CommitPort, ServerFnError> {
    state
        .topic_commit
        .as_deref()
        .ok_or_else(|| ServerFnError::new("session unavailable"))
}

#[cfg(feature = "server")]
async fn authenticated() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))
}

/// Topic, request and command ids of a recipient command. Unparseable topic
/// and request ids are indistinguishable from unknown ones.
#[cfg(feature = "server")]
fn exchange_ids(
    topic_id: &str,
    request_id: &str,
    command_id: &str,
) -> Result<(Uuid, Uuid, Uuid), ServerFnError> {
    let not_found = |_| ServerFnError::new("not found");
    Ok((
        Uuid::parse_str(topic_id).map_err(not_found)?,
        Uuid::parse_str(request_id).map_err(not_found)?,
        Uuid::parse_str(command_id).map_err(|_| ServerFnError::new("invalid request"))?,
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
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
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

/// Requests sent to the viewer in this topic. A member with nothing addressed
/// to them gets an empty list; a non-member gets "not found".
#[server]
pub async fn read_incoming_expert_requests_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<Vec<IncomingExpertRequestWire>>, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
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
    let reads = delivery(state)?;
    ideapot_application::answer_expert_request(
        exchange_commit(state)?,
        reads.sessions,
        reads.workbench,
        reads.content,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        topic_id,
        request_id,
        command_id,
        request.answer,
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
    let reads = delivery(state)?;
    ideapot_application::decline_expert_request(
        exchange_commit(state)?,
        reads.sessions,
        reads.workbench,
        reads.content,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        topic_id,
        request_id,
        command_id,
        request.note,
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
    let reads = delivery(state)?;
    ideapot_application::withdraw_expert_answer(
        exchange_commit(state)?,
        reads.sessions,
        reads.workbench,
        reads.content,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        topic_id,
        request_id,
        command_id,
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
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_question_limit.is_none() {
        return Err(ServerFnError::new("request denied"));
    }
    let parsed_session =
        Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let request_id = Uuid::parse_str(&request_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let reads = delivery(&state)?;
    let sent = ideapot_application::withdraw_expert_request(
        exchange_commit(&state)?,
        reads.sessions,
        reads.workbench,
        reads.content,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        parsed_session,
        request_id,
        command_id,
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
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_question_limit.is_none() {
        return Err(ServerFnError::new("request denied"));
    }
    let parsed_session =
        Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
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
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let Some(viewers) = expert_reuse_viewers(asker, recipient_id) else {
        return Ok(Vec::new());
    };
    crate::routes::reuse_service()?
        .find_expert_answers(asker, &viewers, topic_id, &question)
        .await
        .map_err(|error| crate::routes::persistence_failure(error, "earlier answers"))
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
        .map_err(|error| crate::routes::persistence_failure(error, "earlier answer"))
}

/// The composer's starting point: which turn asked, and the AI's follow-up
/// suggestion (if any) that prefills the text. Never a recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertDraft {
    pub index: usize,
    pub turn_id: String,
    pub question: String,
    pub reason: String,
    pub prefilled: bool,
}

const PREFILL_HINT: &str =
    "Prefilled from the AI's follow-up suggestion. Edit it before you preview.";

/// Server message of a response or withdrawal on an exchange that moved on.
const NO_LONGER_OPEN: &str = "This request is no longer open";
const ANSWER_NOT_OPEN: &str = "This request is no longer open.";
const ANSWER_NOT_SENT: &str = "The answer could not be sent. Your text is kept; try again.";
const ANSWER_NOT_WITHDRAWN: &str = "The answer could not be withdrawn. Try again.";
const REQUEST_ANSWERED: &str = "This request already has a response and cannot be withdrawn.";
const REQUEST_NOT_WITHDRAWN: &str = "The request could not be withdrawn. Try again.";

fn no_longer_open(error: &ServerFnError) -> bool {
    error.to_string().contains(NO_LONGER_OPEN)
}

/// Alert for a failed "Send answer" or "Confirm cannot answer"; the text is
/// kept unless the request can no longer take a response.
fn response_failure(error: &ServerFnError) -> &'static str {
    if no_longer_open(error) {
        ANSWER_NOT_OPEN
    } else {
        ANSWER_NOT_SENT
    }
}

fn answer_withdrawal_failure(error: &ServerFnError) -> &'static str {
    if no_longer_open(error) {
        ANSWER_NOT_OPEN
    } else {
        ANSWER_NOT_WITHDRAWN
    }
}

fn request_withdrawal_failure(error: &ServerFnError) -> &'static str {
    if no_longer_open(error) {
        REQUEST_ANSWERED
    } else {
        REQUEST_NOT_WITHDRAWN
    }
}

/// The command id for `key`: the previous one while the same input is
/// retried, a fresh one otherwise. Cleared by the caller on success.
fn retry_command<K: PartialEq + 'static>(mut retry: Signal<Option<(K, String)>>, key: K) -> String {
    if let Some((previous, command_id)) = &*retry.peek() {
        if previous == &key {
            return command_id.clone();
        }
    }
    let command_id = Uuid::now_v7().to_string();
    retry.set(Some((key, command_id.clone())));
    command_id
}

/// One command id per request until that request's command succeeds.
fn request_command(mut retries: Signal<BTreeMap<String, String>>, request_id: &str) -> String {
    if let Some(command_id) = retries.peek().get(request_id) {
        return command_id.clone();
    }
    let command_id = Uuid::now_v7().to_string();
    retries
        .write()
        .insert(request_id.to_owned(), command_id.clone());
    command_id
}

fn limit_line(session: &AiSessionWire) -> String {
    if session.remaining == 0 {
        "Not sent now: your question limit is used up. It will be saved as unresolved until you send it later.".into()
    } else if session.exhausted && !session.resumed {
        "Not sent now: this session is paused. It will be saved as unresolved until you send it later.".into()
    } else {
        format!(
            "Sending uses 1 of the {} questions left in this private session.",
            session.remaining
        )
    }
}

/// What the owner is told right after a send.
pub fn send_notice(request: &ExpertRequestWire) -> String {
    match request.status {
        ExpertRequestStatusWire::Pending => format!(
            "Request sent to {}.",
            request
                .recipient_handle
                .as_deref()
                .unwrap_or("the recipient")
        ),
        ExpertRequestStatusWire::Unresolved => {
            "Request saved as unresolved; it was not sent.".into()
        }
    }
}

#[component]
pub fn ExpertRequestComposer(
    session: AiSessionWire,
    topic_title: String,
    draft: ExpertDraft,
    onclose: EventHandler<()>,
    onsent: EventHandler<ExpertRequestWire>,
) -> Element {
    let session_id = session.session_id.clone();
    let mut candidates = use_resource(use_reactive!(|session_id| async move {
        list_expert_candidates(session_id).await
    }));
    let mut recipient = use_signal(|| None::<String>);
    let mut question = use_signal(|| draft.question.clone());
    let mut reason = use_signal(|| draft.reason.clone());
    let mut previewing = use_signal(|| false);
    let mut problem = use_signal(|| None::<String>);
    let mut pending = use_signal(|| false);
    // The same (turn, recipient, question, reason) keeps one command id, so a
    // retry after a lost response cannot record a second request.
    let mut retry = use_signal(|| None::<((String, String, String, String), String)>);
    let turn_id = draft.turn_id.clone();
    let choices: Vec<ExpertCandidateWire> = match &*candidates.read() {
        Some(Ok(list)) => list.clone(),
        _ => Vec::new(),
    };
    let loaded = matches!(&*candidates.read(), Some(Ok(_)));
    let load_failed = matches!(&*candidates.read(), Some(Err(_)));
    let chosen = recipient().and_then(|id| {
        choices
            .iter()
            .find(|candidate| candidate.member_id == id)
            .cloned()
    });
    // Replacing this keyed scope cancels the idle timer and any in-flight
    // lookup whenever the recipient or the question changes.
    let reuse_key = format!("{:?}", (recipient(), question()));
    rsx! {
        section {
            class: "mt-5 rounded border border-rule p-4",
            "aria-labelledby": "expert-request-heading",
            "data-component": "expert-request-composer",
            h3 { id: "expert-request-heading", class: "text-ui-meta font-semibold text-ink-soft", "Ask an expert" }
            p { class: "mt-1 text-ui text-ink-soft",
                "Choose one related member of this topic. Suggestions are the topic's related members with the reason each was added; you decide who receives the request."
            }
            if load_failed {
                p { role: "alert", class: "mt-2 text-doc-body text-danger", "Related members could not be loaded." }
            }
            if let Some(message) = problem() {
                p { role: "alert", class: "mt-2 text-doc-body text-danger", "{message}" }
            }
            if !previewing() {
                form {
                    "aria-label": "Expert request",
                    class: "mt-3 flex flex-col gap-3",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let ready = recipient().is_some()
                            && !question().trim().is_empty()
                            && !reason().trim().is_empty();
                        if ready {
                            problem.set(None);
                            previewing.set(true);
                        } else {
                            problem.set(Some("Choose a recipient and write both the question and the reason.".into()));
                        }
                    },
                    fieldset { class: "flex flex-col gap-2",
                        legend { class: "text-doc-body text-ink", "Recipient" }
                        if loaded && choices.is_empty() {
                            p { class: "text-ui text-ink-soft", "No related member other than you can receive a request in this topic." }
                        }
                        for candidate in choices.iter() {
                            div { key: "{candidate.member_id}",
                                input {
                                    r#type: "radio",
                                    id: "expert-recipient-{candidate.member_id}",
                                    name: "expert-recipient",
                                    value: "{candidate.member_id}",
                                    checked: recipient().as_deref() == Some(candidate.member_id.as_str()),
                                    "aria-describedby": "expert-recipient-reason-{candidate.member_id}",
                                    onchange: {
                                        let member_id = candidate.member_id.clone();
                                        move |_| recipient.set(Some(member_id.clone()))
                                    },
                                }
                                label { r#for: "expert-recipient-{candidate.member_id}", class: "ml-2 text-doc-body text-ink", "{candidate.handle}" }
                                p { id: "expert-recipient-reason-{candidate.member_id}", class: "ml-6 text-ui text-ink-soft", "Related because: {candidate.reason}" }
                            }
                        }
                    }
                    label { r#for: "expert-question", class: "text-doc-body text-ink", "Question for the expert" }
                    textarea {
                        id: "expert-question",
                        value: "{question}",
                        oninput: move |event| question.set(event.value()),
                        class: "min-h-20 rounded border border-border-default bg-surface-base p-3 text-ink",
                    }
                    if let Some(chosen) = chosen.as_ref() {
                        if !question().trim().is_empty() {
                            ExpertAnswerReuse {
                                key: "{reuse_key}",
                                id_prefix: "composer",
                                topic_id: session.topic_id.clone(),
                                question: question(),
                                recipient_id: Some(chosen.member_id.clone()),
                                recipient_handle: Some(chosen.handle.clone()),
                            }
                        }
                    }
                    label { r#for: "expert-reason", class: "text-doc-body text-ink", "Reason for asking" }
                    textarea {
                        id: "expert-reason",
                        value: "{reason}",
                        oninput: move |event| reason.set(event.value()),
                        class: "min-h-20 rounded border border-border-default bg-surface-base p-3 text-ink",
                    }
                    if draft.prefilled {
                        p { class: "text-ui-meta text-ink-faint", "{PREFILL_HINT}" }
                    }
                    div { class: "flex gap-3",
                        button {
                            r#type: "submit",
                            class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                            "Preview request"
                        }
                        button {
                            r#type: "button",
                            class: "rounded border border-border-default px-4 py-3 text-ink",
                            onclick: move |_| onclose.call(()),
                            "Cancel"
                        }
                    }
                }
            } else if let Some(chosen) = chosen {
                section {
                    class: "mt-3 rounded border border-rule p-4",
                    "aria-labelledby": "expert-request-preview-heading",
                    "data-component": "expert-request-preview",
                    h4 { id: "expert-request-preview-heading", class: "text-ui-meta font-semibold text-ink-soft", "Request preview" }
                    p { "Topic: {topic_title}" }
                    p { "To: {chosen.handle}" }
                    p { "Related because: {chosen.reason}" }
                    p { class: "whitespace-pre-wrap", "Question: {question}" }
                    p { class: "whitespace-pre-wrap", "Reason: {reason}" }
                    p { "Visible to: you and {chosen.handle} only" }
                    p { "Not shared: your private AI session, its other questions and answers, and its evidence." }
                    p { "{limit_line(&session)}" }
                    div { class: "mt-3 flex gap-3",
                        button {
                            r#type: "button",
                            disabled: pending(),
                            class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                            onclick: {
                                let session_id = session.session_id.clone();
                                let turn_id = turn_id.clone();
                                let member_id = chosen.member_id.clone();
                                move |_| {
                                    if pending() { return; }
                                    let (q, r) = (question(), reason());
                                    let signature = (turn_id.clone(), member_id.clone(), q.clone(), r.clone());
                                    let command_id = retry_command(retry, signature);
                                    pending.set(true);
                                    problem.set(None);
                                    let request = ExpertRequestCreateWire {
                                        session_id: session_id.clone(),
                                        command_id,
                                        recipient_id: member_id.clone(),
                                        source_turn_id: turn_id.clone(),
                                        question: q,
                                        reason: r,
                                    };
                                    spawn(async move {
                                        match crate::routes::request_expert_clarification(request).await {
                                            Ok(sent) => {
                                                retry.set(None);
                                                onsent.call(sent);
                                            }
                                            Err(error) => {
                                                if error.to_string().contains("Choose a related topic member other than yourself") {
                                                    problem.set(Some("This member can no longer receive requests. Choose another recipient.".into()));
                                                    recipient.set(None);
                                                    previewing.set(false);
                                                    candidates.restart();
                                                } else {
                                                    problem.set(Some("The request could not be sent. Your text is kept; review it and try again.".into()));
                                                }
                                            }
                                        }
                                        pending.set(false);
                                    });
                                }
                            },
                            "Send request"
                        }
                        button {
                            r#type: "button",
                            disabled: pending(),
                            class: "rounded border border-border-default px-4 py-3 text-ink",
                            onclick: move |_| previewing.set(false),
                            "Edit request"
                        }
                    }
                }
            }
        }
    }
}

/// Replace the matching item with a command's result; `None` only re-reads.
fn apply_update<T: Clone + 'static>(
    mut items: Signal<Vec<T>>,
    updated: Option<T>,
    same: impl Fn(&T, &T) -> bool,
) {
    if let Some(updated) = updated {
        items.with_mut(|items| {
            if let Some(slot) = items.iter_mut().find(|item| same(item, &updated)) {
                *slot = updated;
            }
        });
    }
}

/// The owner's own requests in this session, with each one's delivery state
/// and the recipient's response, read live.
#[component]
pub fn SentExpertRequests(
    session: AiSessionWire,
    refresh: String,
    notice: Signal<Option<String>>,
    onchanged: EventHandler<()>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(
        Some(session.topic_id.clone()),
        &[ChangeKind::ExpertRequest, ChangeKind::Topic],
    );
    let session_id = session.session_id.clone();
    let mut resource = use_resource(use_reactive!(|session_id, refresh| {
        let _ = refresh;
        let minimum = minimum();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                read_sent_expert_requests_reflected(session_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result.map(|(requests, _)| requests)
        }
    }));
    let mut requests = use_signal(Vec::<ExpertRequestWire>::new);
    // Only a new read replaces the list, so a command's own result is never
    // overwritten by the read it superseded.
    let mut applied = use_signal(|| None::<Vec<ExpertRequestWire>>);
    if let Some(Ok(current)) = &*resource.read() {
        if applied.peek().as_ref() != Some(current) {
            applied.set(Some(current.clone()));
            requests.set(current.clone());
        }
    }
    let current = requests();
    if current.is_empty() {
        return rsx! {};
    }
    rsx! {
        SentExpertRequestSection {
            session_id: session.session_id.clone(),
            requests: current,
            notice,
            onchanged,
            onupdated: move |updated: Option<ExpertRequestWire>| {
                apply_update(requests, updated, |a, b| a.request_id == b.request_id);
                resource.restart();
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct SentUi {
    notice: Signal<Option<String>>,
    sending: Signal<Option<String>>,
    failed: Signal<bool>,
    retries: Signal<BTreeMap<String, String>>,
    confirming: Signal<Option<String>>,
    withdrawing: Signal<bool>,
    withdraw_retries: Signal<BTreeMap<String, String>>,
    withdraw_problem: Signal<Option<&'static str>>,
}

impl SentUi {
    fn busy(&self) -> bool {
        self.sending.read().is_some() || (self.withdrawing)()
    }

    fn send_now(
        mut self,
        session_id: String,
        request_id: String,
        onchanged: EventHandler<()>,
        onupdated: EventHandler<Option<ExpertRequestWire>>,
    ) {
        if self.busy() {
            return;
        }
        let command_id = request_command(self.retries, &request_id);
        self.sending.set(Some(request_id.clone()));
        self.failed.set(false);
        self.withdraw_problem.set(None);
        spawn(async move {
            match crate::routes::send_expert_request(session_id, request_id.clone(), command_id)
                .await
            {
                Ok(sent) => {
                    self.retries.write().remove(&request_id);
                    self.notice.set(Some(send_notice(&sent)));
                    onchanged.call(());
                    onupdated.call(Some(sent));
                }
                Err(_) => self.failed.set(true),
            }
            self.sending.set(None);
        });
    }

    fn withdraw(
        mut self,
        session_id: String,
        request_id: String,
        onupdated: EventHandler<Option<ExpertRequestWire>>,
    ) {
        if self.busy() {
            return;
        }
        let command_id = request_command(self.withdraw_retries, &request_id);
        self.withdrawing.set(true);
        self.failed.set(false);
        self.withdraw_problem.set(None);
        spawn(async move {
            match withdraw_expert_request(session_id, request_id.clone(), command_id).await {
                Ok(withdrawn) => {
                    self.withdraw_retries.write().remove(&request_id);
                    self.confirming.set(None);
                    self.notice.set(Some("Request withdrawn.".into()));
                    onupdated.call(Some(withdrawn));
                    crate::workbench::restore_focus(&format!("sent-expert-question-{request_id}"));
                }
                Err(error) => {
                    self.withdraw_problem
                        .set(Some(request_withdrawal_failure(&error)));
                    if no_longer_open(&error) {
                        self.withdraw_retries.write().remove(&request_id);
                        self.confirming.set(None);
                        onupdated.call(None);
                    }
                }
            }
            self.withdrawing.set(false);
        });
    }
}

#[component]
fn SentExpertRequestSection(
    session_id: String,
    requests: Vec<ExpertRequestWire>,
    notice: Signal<Option<String>>,
    onchanged: EventHandler<()>,
    onupdated: EventHandler<Option<ExpertRequestWire>>,
) -> Element {
    let ui = SentUi {
        notice,
        sending: use_signal(|| None),
        failed: use_signal(|| false),
        retries: use_signal(BTreeMap::new),
        confirming: use_signal(|| None),
        withdrawing: use_signal(|| false),
        withdraw_retries: use_signal(BTreeMap::new),
        withdraw_problem: use_signal(|| None),
    };
    rsx! {
        section {
            class: "mt-5 rounded border border-rule p-4",
            "aria-labelledby": "sent-expert-requests-heading",
            "data-component": "sent-expert-requests",
            h3 { id: "sent-expert-requests-heading", class: "text-ui-meta font-semibold text-ink-soft", "Expert requests you sent" }
            if let Some(message) = notice() {
                p { role: "status", class: "mt-2 text-doc-body text-ink-soft", "{message}" }
            }
            if (ui.failed)() {
                p { role: "alert", class: "mt-2 text-doc-body text-danger", "The request could not be sent. Try again." }
            }
            if let Some(problem) = (ui.withdraw_problem)() {
                p { role: "alert", class: "mt-2 text-doc-body text-danger", "{problem}" }
            }
            ul { class: "mt-3 flex flex-col gap-4",
                for request in requests {
                    SentExpertRequestItem {
                        key: "{request.request_id}",
                        session_id: session_id.clone(),
                        request,
                        ui,
                        onchanged,
                        onupdated,
                    }
                }
            }
        }
    }
}

#[component]
fn SentExpertRequestItem(
    session_id: String,
    request: ExpertRequestWire,
    ui: SentUi,
    onchanged: EventHandler<()>,
    onupdated: EventHandler<Option<ExpertRequestWire>>,
) -> Element {
    let mut confirming = ui.confirming;
    let id = request.request_id.clone();
    let question_id = format!("sent-expert-question-{id}");
    let withdraw_id = format!("sent-expert-withdraw-{id}");
    let expert = request
        .recipient_handle
        .clone()
        .unwrap_or_else(|| "the expert".into());
    let withdrawable =
        request.status == ExpertRequestStatusWire::Pending && request.response.is_none();
    let is_confirming = confirming.read().as_deref() == Some(id.as_str());
    // Starts a sentence in the confirmation line.
    let recipient = request
        .recipient_handle
        .clone()
        .unwrap_or_else(|| "The recipient".into());
    rsx! {
        li { class: "rounded border border-rule p-3",
            p {
                if let Some(handle) = &request.recipient_handle { "To: {handle}" } else { "To: a former topic member" }
            }
            p { id: "{question_id}", tabindex: "-1", class: "whitespace-pre-wrap", "Question: {request.question}" }
            p { class: "whitespace-pre-wrap", "Reason: {request.reason}" }
            p {
                if let Some(handle) = &request.recipient_handle { "Visible to: you and {handle} only" } else { "Visible to: you and the recipient only" }
            }
            p { "Asked at topic version {request.context_topic_version}" }
            if let Some(response) = &request.response {
                SentResponseLines { request_id: id.clone(), expert, response: response.clone() }
            } else {
                p { "{status_line(&request)}" }
            }
            if request.status == ExpertRequestStatusWire::Unresolved && request.blocked_by.is_none() {
                button {
                    r#type: "button",
                    disabled: ui.busy(),
                    "aria-describedby": "{question_id}",
                    class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                    onclick: {
                        let session_id = session_id.clone();
                        let request_id = id.clone();
                        move |_| ui.send_now(session_id.clone(), request_id.clone(), onchanged, onupdated)
                    },
                    "Send now"
                }
            }
            if withdrawable {
                button {
                    r#type: "button",
                    id: "{withdraw_id}",
                    disabled: ui.busy(),
                    "aria-describedby": "{question_id}",
                    class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                    onclick: {
                        let request_id = id.clone();
                        move |_| confirming.set(Some(request_id.clone()))
                    },
                    "Withdraw request"
                }
                if is_confirming {
                    p { class: "mt-2 text-doc-body text-ink",
                        "Withdraw this request? {recipient} will no longer see it. The question it used is not returned."
                    }
                    div { class: "mt-2 flex gap-3",
                        button {
                            r#type: "button",
                            disabled: ui.busy(),
                            class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                            onclick: {
                                let session_id = session_id.clone();
                                let request_id = id.clone();
                                move |_| ui.withdraw(session_id.clone(), request_id.clone(), onupdated)
                            },
                            "Confirm withdrawal"
                        }
                        button {
                            r#type: "button",
                            disabled: ui.busy(),
                            class: "rounded border border-border-default px-4 py-3 text-ink",
                            onclick: {
                                let withdraw_id = withdraw_id.clone();
                                move |_| {
                                    confirming.set(None);
                                    crate::workbench::restore_focus(&withdraw_id);
                                }
                            },
                            "Keep request"
                        }
                    }
                }
            }
        }
    }
}

/// The requester's view of a response; replaces the 4.5 pending line.
#[component]
fn SentResponseLines(request_id: String, expert: String, response: ExpertResponseWire) -> Element {
    match response.state {
        ExpertResponseStateWire::Answered => match (&response.answer, response.available) {
            (Some(answer), true) => rsx! {
                p { "Answered by {expert}." }
                p { id: "sent-expert-answer-label-{request_id}", class: "font-semibold",
                    "Expert answer by {expert} · not your understanding check"
                }
                p { class: "whitespace-pre-wrap", "Answer: {answer}" }
                if let (Some(version), Some(at)) = (response.context_topic_version, response.responded_at_micros) {
                    p { "Answered at topic version {version} · {utc(at)}" }
                }
            },
            _ => rsx! {
                p { "Answered — this answer is no longer available." }
            },
        },
        ExpertResponseStateWire::Declined => rsx! {
            p { "Not answered — {expert} could not answer this request." }
            if let (Some(note), true) = (&response.note, response.available) {
                p { class: "whitespace-pre-wrap", "Note from {expert}: {note}" }
            }
        },
        ExpertResponseStateWire::AnswerWithdrawn => rsx! {
            p { "Answer withdrawn by {expert}." }
        },
        ExpertResponseStateWire::RequestWithdrawn => rsx! {
            p { "Withdrawn — you withdrew this request. The question it used is not returned." }
        },
    }
}

fn status_line(request: &ExpertRequestWire) -> String {
    match request.status {
        ExpertRequestStatusWire::Pending if request.recipient_can_see => format!(
            "Pending — {} can see this request. No response yet.",
            request.recipient_handle.as_deref().unwrap_or("the recipient")
        ),
        ExpertRequestStatusWire::Pending => {
            "Pending — the recipient can no longer see this request. The question it used is not returned.".into()
        }
        ExpertRequestStatusWire::Unresolved => match request.blocked_by {
            Some(ExpertRequestBlockWire::QuestionLimit) => "Unresolved — not sent because the question limit is used up. After an admin raises the limit and you resume the session, send it.".into(),
            Some(ExpertRequestBlockWire::SessionPaused) => "Unresolved — not sent because the session is paused. Resume the session, then send it.".into(),
            Some(ExpertRequestBlockWire::RecipientUnavailable) => "Unresolved — the recipient is no longer a related member, so it cannot be sent.".into(),
            None => "Unresolved — ready to send.".into(),
        },
    }
}

/// Requests addressed to the viewer in this topic. Renders nothing until one
/// exists; the viewer never sees the requester's private session.
#[component]
pub fn IncomingExpertRequests(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[ChangeKind::ExpertRequest, ChangeKind::Topic],
    );
    let lookup_topic_id = topic_id.clone();
    let mut resource = use_resource(use_reactive!(|lookup_topic_id| {
        let minimum = minimum();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                read_incoming_expert_requests_reflected(lookup_topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let mut snapshot = use_signal(Vec::<IncomingExpertRequestWire>::new);
    // Only a new read replaces the list, so a command's own result is never
    // overwritten by the read it superseded.
    let mut applied = use_signal(|| None::<Vec<IncomingExpertRequestWire>>);
    let response = resource.read();
    let not_found = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    match &*response {
        Some(Ok((requests, _))) => {
            if applied.peek().as_ref() != Some(requests) {
                applied.set(Some(requests.clone()));
                snapshot.set(requests.clone());
            }
        }
        _ if not_found && !snapshot.peek().is_empty() => {
            applied.set(None);
            snapshot.set(Vec::new());
        }
        _ => {}
    }
    let failed = matches!(&*response, Some(Err(_))) && !not_found;
    let current = snapshot();
    if !current.iter().any(listed) && !failed {
        return rsx! {};
    }
    rsx! {
        IncomingExpertRequestSection {
            topic_id,
            requests: current,
            failed,
            onretry: move |_| resource.restart(),
            onupdated: move |updated: Option<IncomingExpertRequestWire>| {
                apply_update(snapshot, updated, |a, b| a.request_id == b.request_id);
                resource.restart();
            },
        }
    }
}

/// A request the requester withdrew is no longer the recipient's to see.
fn listed(request: &IncomingExpertRequestWire) -> bool {
    request
        .response
        .as_ref()
        .is_none_or(|response| response.state != ExpertResponseStateWire::RequestWithdrawn)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IncomingForm {
    Answer,
    Decline,
    WithdrawAnswer,
}

/// Per-section state of the recipient's actions. Only one form is open at a
/// time; texts stay until their command succeeds.
#[derive(Clone, Copy, PartialEq)]
struct IncomingUi {
    open: Signal<Option<(String, IncomingForm)>>,
    previewing: Signal<bool>,
    answer: Signal<String>,
    note: Signal<String>,
    empty_answer: Signal<bool>,
    pending: Signal<bool>,
    outcome: Signal<Option<String>>,
    problem: Signal<Option<&'static str>>,
    answer_retry: Signal<Option<((String, String), String)>>,
    decline_retry: Signal<Option<((String, String), String)>>,
    withdraw_retries: Signal<BTreeMap<String, String>>,
}

impl IncomingUi {
    fn is_open(&self, request_id: &str, form: IncomingForm) -> bool {
        self.open
            .read()
            .as_ref()
            .is_some_and(|(open, current)| open == request_id && *current == form)
    }

    fn show(mut self, request_id: &str, form: IncomingForm) {
        if self.is_open(request_id, form) {
            return;
        }
        let same_request = self
            .open
            .peek()
            .as_ref()
            .is_some_and(|(open, _)| open == request_id);
        if !same_request {
            self.answer.set(String::new());
            self.note.set(String::new());
        }
        self.open.set(Some((request_id.to_owned(), form)));
        self.previewing.set(false);
        self.empty_answer.set(false);
        self.outcome.set(None);
        self.problem.set(None);
    }

    fn close(mut self) {
        self.open.set(None);
        self.previewing.set(false);
        self.empty_answer.set(false);
    }

    fn preview(mut self) {
        if self.answer.peek().trim().is_empty() {
            self.empty_answer.set(true);
        } else {
            self.empty_answer.set(false);
            self.problem.set(None);
            self.previewing.set(true);
        }
    }

    fn finish(
        mut self,
        request_id: &str,
        outcome: String,
        updated: IncomingExpertRequestWire,
        onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
    ) {
        self.close();
        self.outcome.set(Some(outcome));
        onupdated.call(Some(updated));
        crate::workbench::restore_focus(&format!("incoming-expert-state-{request_id}"));
    }

    fn send_answer(
        mut self,
        topic_id: String,
        request_id: String,
        requester: String,
        onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
    ) {
        if *self.pending.peek() {
            return;
        }
        let answer = self.answer.peek().clone();
        let command_id = retry_command(self.answer_retry, (request_id.clone(), answer.clone()));
        self.pending.set(true);
        self.outcome.set(None);
        self.problem.set(None);
        spawn(async move {
            let result = answer_expert_request(ExpertAnswerWire {
                topic_id,
                request_id: request_id.clone(),
                command_id,
                answer,
            })
            .await;
            match result {
                Ok(updated) => {
                    self.answer_retry.set(None);
                    self.answer.set(String::new());
                    self.finish(
                        &request_id,
                        format!("Answer sent to {requester}."),
                        updated,
                        onupdated,
                    );
                }
                Err(error) => {
                    self.problem.set(Some(response_failure(&error)));
                    if no_longer_open(&error) {
                        self.answer_retry.set(None);
                        self.close();
                        onupdated.call(None);
                    }
                }
            }
            self.pending.set(false);
        });
    }

    fn decline(
        mut self,
        topic_id: String,
        request_id: String,
        requester: String,
        onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
    ) {
        if *self.pending.peek() {
            return;
        }
        let note = self.note.peek().clone();
        let command_id = retry_command(self.decline_retry, (request_id.clone(), note.clone()));
        self.pending.set(true);
        self.outcome.set(None);
        self.problem.set(None);
        spawn(async move {
            let result = decline_expert_request(ExpertDeclineWire {
                topic_id,
                request_id: request_id.clone(),
                command_id,
                note: (!note.trim().is_empty()).then_some(note),
            })
            .await;
            match result {
                Ok(updated) => {
                    self.decline_retry.set(None);
                    self.note.set(String::new());
                    self.finish(
                        &request_id,
                        format!("{requester} will see that you could not answer."),
                        updated,
                        onupdated,
                    );
                }
                Err(error) => {
                    self.problem.set(Some(response_failure(&error)));
                    if no_longer_open(&error) {
                        self.decline_retry.set(None);
                        self.close();
                        onupdated.call(None);
                    }
                }
            }
            self.pending.set(false);
        });
    }

    fn withdraw_answer(
        mut self,
        topic_id: String,
        request_id: String,
        onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
    ) {
        if *self.pending.peek() {
            return;
        }
        let command_id = request_command(self.withdraw_retries, &request_id);
        self.pending.set(true);
        self.outcome.set(None);
        self.problem.set(None);
        spawn(async move {
            let result = withdraw_expert_answer(ExpertExchangeCommandWire {
                topic_id,
                request_id: request_id.clone(),
                command_id,
            })
            .await;
            match result {
                Ok(updated) => {
                    self.withdraw_retries.write().remove(&request_id);
                    self.finish(&request_id, "Answer withdrawn.".into(), updated, onupdated);
                }
                Err(error) => {
                    self.problem.set(Some(answer_withdrawal_failure(&error)));
                    if error.to_string().contains("There is no answer to withdraw") {
                        self.withdraw_retries.write().remove(&request_id);
                        self.close();
                        onupdated.call(None);
                    }
                }
            }
            self.pending.set(false);
        });
    }
}

#[component]
fn IncomingExpertRequestSection(
    topic_id: String,
    requests: Vec<IncomingExpertRequestWire>,
    failed: bool,
    onretry: EventHandler<()>,
    onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
) -> Element {
    let ui = IncomingUi {
        open: use_signal(|| None),
        previewing: use_signal(|| false),
        answer: use_signal(String::new),
        note: use_signal(String::new),
        empty_answer: use_signal(|| false),
        pending: use_signal(|| false),
        outcome: use_signal(|| None),
        problem: use_signal(|| None),
        answer_retry: use_signal(|| None),
        decline_retry: use_signal(|| None),
        withdraw_retries: use_signal(BTreeMap::new),
    };
    rsx! {
        section {
            class: "mt-8 rounded border border-rule bg-surface-card p-5",
            "aria-labelledby": "incoming-expert-requests-heading",
            "data-component": "incoming-expert-requests",
            h2 { id: "incoming-expert-requests-heading", class: "text-doc-h3 text-ink", "Expert requests for you" }
            p { class: "mt-2 text-ui text-ink-soft",
                "Only you and the requester can see each request. Their private AI session is not shared with you."
            }
            if failed {
                p { role: "alert", class: "mt-3 text-doc-body text-danger", "Expert requests could not be loaded." }
                button {
                    r#type: "button",
                    class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                    onclick: move |_| onretry.call(()),
                    "Retry expert requests"
                }
            }
            if let Some(outcome) = (ui.outcome)() {
                p { role: "status", class: "mt-3 text-doc-body text-ink-soft", "{outcome}" }
            }
            if let Some(problem) = (ui.problem)() {
                p { role: "alert", class: "mt-3 text-doc-body text-danger", "{problem}" }
            }
            ul { class: "mt-3 flex flex-col gap-4",
                for request in requests.into_iter().filter(listed) {
                    IncomingExpertRequestItem {
                        key: "{request.request_id}",
                        topic_id: topic_id.clone(),
                        request,
                        ui,
                        onupdated,
                    }
                }
            }
        }
    }
}

#[component]
fn IncomingExpertRequestItem(
    topic_id: String,
    request: IncomingExpertRequestWire,
    ui: IncomingUi,
    onupdated: EventHandler<Option<IncomingExpertRequestWire>>,
) -> Element {
    let id = request.request_id.clone();
    let question_id = format!("incoming-expert-question-{id}");
    let state_id = format!("incoming-expert-state-{id}");
    let answer_button = format!("incoming-expert-answer-{id}");
    let decline_button = format!("incoming-expert-decline-{id}");
    let withdraw_button = format!("incoming-expert-withdraw-{id}");
    let requester = request.requester.clone();
    let pending = (ui.pending)();
    let (mut answer, mut note) = (ui.answer, ui.note);
    rsx! {
        li { class: "rounded border border-rule p-3",
            p { "From: {request.requester}" }
            p { id: "{question_id}", class: "whitespace-pre-wrap", "Question: {request.question}" }
            p { class: "whitespace-pre-wrap", "Reason: {request.reason}" }
            p { "Visible to: you and {request.requester} only" }
            p { "Asked at topic version {request.context_topic_version} · sent {utc(request.sent_at_micros)}" }
            match &request.response {
                None => rsx! {
                    p { id: "{state_id}", tabindex: "-1", "Pending — no response recorded yet." }
                    div { class: "mt-2 flex gap-3",
                        button {
                            r#type: "button",
                            id: "{answer_button}",
                            disabled: pending,
                            "aria-describedby": "{question_id}",
                            class: "rounded border border-border-default px-4 py-3 text-ink",
                            onclick: {
                                let id = id.clone();
                                move |_| ui.show(&id, IncomingForm::Answer)
                            },
                            "Answer"
                        }
                        button {
                            r#type: "button",
                            id: "{decline_button}",
                            disabled: pending,
                            "aria-describedby": "{question_id}",
                            class: "rounded border border-border-default px-4 py-3 text-ink",
                            onclick: {
                                let id = id.clone();
                                move |_| ui.show(&id, IncomingForm::Decline)
                            },
                            "Cannot answer"
                        }
                    }
                    if ui.is_open(&id, IncomingForm::Answer) && !(ui.previewing)() {
                        form {
                            "aria-label": "Expert answer",
                            class: "mt-3 flex flex-col gap-3",
                            onsubmit: move |event| {
                                event.prevent_default();
                                ui.preview();
                            },
                            label { r#for: "expert-answer-{id}", class: "text-doc-body text-ink", "Your answer" }
                            textarea {
                                id: "expert-answer-{id}",
                                value: "{answer}",
                                oninput: move |event| answer.set(event.value()),
                                class: "min-h-20 rounded border border-border-default bg-surface-base p-3 text-ink",
                            }
                            p { class: "text-ui text-ink-soft",
                                "Only {requester} will see your answer. It stays your own contribution and does not record anyone's understanding, stance or agreement."
                            }
                            if (ui.empty_answer)() {
                                p { role: "alert", class: "text-doc-body text-danger", "Write your answer before you preview it." }
                            }
                            div { class: "flex gap-3",
                                button {
                                    r#type: "submit",
                                    class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                                    "Preview answer"
                                }
                                button {
                                    r#type: "button",
                                    class: "rounded border border-border-default px-4 py-3 text-ink",
                                    onclick: {
                                        let answer_button = answer_button.clone();
                                        move |_| {
                                            ui.close();
                                            crate::workbench::restore_focus(&answer_button);
                                        }
                                    },
                                    "Cancel"
                                }
                            }
                        }
                    }
                    if ui.is_open(&id, IncomingForm::Answer) && (ui.previewing)() {
                        section {
                            class: "mt-3 rounded border border-rule p-4",
                            "aria-labelledby": "expert-answer-preview-heading",
                            "data-component": "expert-answer-preview",
                            h3 { id: "expert-answer-preview-heading", class: "text-ui-meta font-semibold text-ink-soft", "Answer preview" }
                            p { "To: {requester}" }
                            p { class: "whitespace-pre-wrap", "Question: {request.question}" }
                            p { class: "whitespace-pre-wrap", "Answer: {answer}" }
                            p { "Visible to: you and {requester} only" }
                            p { "Not shared with other members. You can withdraw it later, but {requester} may already have read it." }
                            div { class: "mt-3 flex gap-3",
                                button {
                                    r#type: "button",
                                    disabled: pending,
                                    class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                                    onclick: {
                                        let (topic_id, id, requester) = (topic_id.clone(), id.clone(), requester.clone());
                                        move |_| ui.send_answer(topic_id.clone(), id.clone(), requester.clone(), onupdated)
                                    },
                                    "Send answer"
                                }
                                button {
                                    r#type: "button",
                                    disabled: pending,
                                    class: "rounded border border-border-default px-4 py-3 text-ink",
                                    onclick: move |_| {
                                        let mut previewing = ui.previewing;
                                        previewing.set(false);
                                    },
                                    "Edit answer"
                                }
                            }
                        }
                    }
                    if ui.is_open(&id, IncomingForm::Decline) {
                        form {
                            "aria-label": "Cannot answer",
                            class: "mt-3 flex flex-col gap-3",
                            onsubmit: {
                                let (topic_id, id, requester) = (topic_id.clone(), id.clone(), requester.clone());
                                move |event: FormEvent| {
                                    event.prevent_default();
                                    ui.decline(topic_id.clone(), id.clone(), requester.clone(), onupdated);
                                }
                            },
                            label { r#for: "expert-decline-note-{id}", class: "text-doc-body text-ink", "Note for {requester} (optional)" }
                            textarea {
                                id: "expert-decline-note-{id}",
                                value: "{note}",
                                oninput: move |event| note.set(event.value()),
                                class: "min-h-20 rounded border border-border-default bg-surface-base p-3 text-ink",
                            }
                            p { class: "text-ui text-ink-soft",
                                "{requester} will see that you could not answer, and your note if you write one."
                            }
                            div { class: "flex gap-3",
                                button {
                                    r#type: "submit",
                                    disabled: pending,
                                    class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                                    "Confirm cannot answer"
                                }
                                button {
                                    r#type: "button",
                                    disabled: pending,
                                    class: "rounded border border-border-default px-4 py-3 text-ink",
                                    onclick: {
                                        let decline_button = decline_button.clone();
                                        move |_| {
                                            ui.close();
                                            crate::workbench::restore_focus(&decline_button);
                                        }
                                    },
                                    "Cancel"
                                }
                            }
                        }
                    }
                },
                Some(response) => match response.state {
                    ExpertResponseStateWire::Answered => rsx! {
                        p { id: "{state_id}", tabindex: "-1", "Answered — {requester} can see your answer." }
                        if let Some(text) = &response.answer {
                            p { class: "whitespace-pre-wrap", "Your answer: {text}" }
                        }
                        if let (Some(version), Some(at)) = (response.context_topic_version, response.responded_at_micros) {
                            p { "Answered at topic version {version} · {utc(at)}" }
                        }
                        button {
                            r#type: "button",
                            id: "{withdraw_button}",
                            disabled: pending,
                            "aria-describedby": "{question_id}",
                            class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                            onclick: {
                                let id = id.clone();
                                move |_| ui.show(&id, IncomingForm::WithdrawAnswer)
                            },
                            "Withdraw answer"
                        }
                        if ui.is_open(&id, IncomingForm::WithdrawAnswer) {
                            p { class: "mt-2 text-doc-body text-ink",
                                "Withdraw your answer? {requester} will no longer see it, but may already have read it."
                            }
                            div { class: "mt-2 flex gap-3",
                                button {
                                    r#type: "button",
                                    disabled: pending,
                                    class: "rounded bg-accent-primary px-4 py-3 text-on-accent",
                                    onclick: {
                                        let (topic_id, id) = (topic_id.clone(), id.clone());
                                        move |_| ui.withdraw_answer(topic_id.clone(), id.clone(), onupdated)
                                    },
                                    "Confirm withdrawal"
                                }
                                button {
                                    r#type: "button",
                                    disabled: pending,
                                    class: "rounded border border-border-default px-4 py-3 text-ink",
                                    onclick: {
                                        let withdraw_button = withdraw_button.clone();
                                        move |_| {
                                            ui.close();
                                            crate::workbench::restore_focus(&withdraw_button);
                                        }
                                    },
                                    "Keep answer"
                                }
                            }
                        }
                    },
                    ExpertResponseStateWire::Declined => rsx! {
                        p { id: "{state_id}", tabindex: "-1", "Not answered — you told {requester} you cannot answer." }
                        if let Some(text) = &response.note {
                            p { class: "whitespace-pre-wrap", "Your note: {text}" }
                        }
                    },
                    ExpertResponseStateWire::AnswerWithdrawn => rsx! {
                        p { id: "{state_id}", tabindex: "-1", "Answer withdrawn — {requester} no longer sees it." }
                    },
                    // Never listed: the requester withdrew it.
                    ExpertResponseStateWire::RequestWithdrawn => rsx! {},
                },
            }
        }
    }
}

fn expert_answer_summary(answer: &str) -> String {
    let mut chars = answer.chars();
    let mut summary: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        summary.push('…');
    }
    summary
}

#[component]
fn ExpertAnswerCandidateList(
    id_prefix: String,
    heading: String,
    candidates: Vec<ExpertAnswerCandidateWire>,
    onuse: EventHandler<String>,
    onagain: EventHandler<()>,
) -> Element {
    if candidates.is_empty() {
        return rsx! {};
    }
    let nested = id_prefix == "composer";
    rsx! {
        section { "aria-labelledby": "{id_prefix}-expert-reuse-heading", class: "rounded border border-rule p-4",
            if nested {
                h4 { id: "{id_prefix}-expert-reuse-heading", class: "text-ui-meta font-semibold text-ink-soft", "{heading}" }
            } else {
                h3 { id: "{id_prefix}-expert-reuse-heading", class: "text-doc-h3", "{heading}" }
            }
            ul {
                for (index, candidate) in candidates.into_iter().enumerate() {
                    li { key: "{candidate.request_id}", class: "mt-3 rounded border border-rule p-3",
                        p {
                            id: "{id_prefix}-expert-reuse-author-{index}",
                            class: "text-ui font-semibold",
                            "Answered by: {candidate.author}"
                        }
                        p { class: "text-ui text-ink-soft", "Asked by: {candidate.requester}" }
                        p { class: "text-ui text-ink-soft",
                            match candidate.source {
                                ExpertAnswerSourceWire::AnswerToYou => rsx! { "Source: An expert answer to your request" },
                                ExpertAnswerSourceWire::YourAnswer => rsx! { "Source: Your answer to {candidate.requester}'s request" },
                            }
                        }
                        p { class: "whitespace-pre-wrap text-doc-body", "Question: {candidate.question}" }
                        p { class: "text-doc-body", "Answer: {expert_answer_summary(&candidate.answer)}" }
                        p { class: "text-ui text-ink-soft", "Answered at topic version {candidate.context_topic_version}" }
                        if candidate.source == ExpertAnswerSourceWire::AnswerToYou {
                            p { class: "mt-2 text-ui text-ink-soft",
                                "An expert's answer is their own contribution — it is not your understanding check"
                            }
                        }
                        if !candidate.changed_context.is_empty() {
                            p { class: "mt-2 text-ui text-ink-soft",
                                "Context changed since this answer: "
                                for (change_index, change) in candidate.changed_context.iter().enumerate() {
                                    if change_index > 0 { ", " }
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
                                "aria-describedby": "{id_prefix}-expert-reuse-author-{index}",
                                class: "rounded border border-border-default px-4 py-3",
                                onclick: {
                                    let request_id = candidate.request_id.clone();
                                    move |_| onuse.call(request_id.clone())
                                },
                                "Use this answer"
                            }
                            button {
                                r#type: "button",
                                "aria-describedby": "{id_prefix}-expert-reuse-author-{index}",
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

/// The full text of a chosen earlier expert answer: human text attributed to
/// its author, never a generated answer and never an understanding check.
#[component]
fn ReusedExpertAnswer(id_prefix: String, candidate: ExpertAnswerCandidateWire) -> Element {
    let heading = match candidate.source {
        ExpertAnswerSourceWire::AnswerToYou => format!(
            "Expert answer by {} · not your understanding check",
            candidate.author
        ),
        ExpertAnswerSourceWire::YourAnswer => {
            "Your earlier expert answer · not an understanding check".to_owned()
        }
    };
    let nested = id_prefix == "composer";
    rsx! {
        section { "aria-labelledby": "{id_prefix}-reused-expert-answer-heading", class: "rounded border border-rule p-4",
            if nested {
                h4 { id: "{id_prefix}-reused-expert-answer-heading", class: "text-ui-meta font-semibold text-ink-soft", "{heading}" }
            } else {
                h3 { id: "{id_prefix}-reused-expert-answer-heading", class: "text-doc-h3", "{heading}" }
            }
            p { class: "whitespace-pre-wrap text-doc-body", "Question: {candidate.question}" }
            p { class: "whitespace-pre-wrap text-doc-body", "Answer: {candidate.answer}" }
        }
    }
}

/// Earlier expert answers for the question being written. S-03's question box
/// passes no recipient (viewer = the asker); the request composer passes the
/// chosen recipient (viewers = the asker and that recipient). Keyed by the
/// complete input at the callsite: changing it unmounts this scope, cancelling
/// the idle timer and in-flight reads. Never submits or fills anything.
#[component]
pub fn ExpertAnswerReuse(
    id_prefix: String,
    topic_id: String,
    question: String,
    recipient_id: Option<String>,
    #[props(default)] recipient_handle: Option<String>,
) -> Element {
    let mut dismissed = use_signal(|| false);
    let mut selection_generation = use_signal(|| 0_u64);
    let mut selected = use_signal(|| None::<ExpertAnswerCandidateWire>);
    let mut notice = use_signal(|| None::<&'static str>);
    let lookup_topic_id = topic_id.clone();
    let lookup_recipient = recipient_id.clone();
    let mut candidates = use_resource(move || {
        let topic_id = lookup_topic_id.clone();
        let question = question.clone();
        let recipient_id = lookup_recipient.clone();
        async move {
            if normalize_reuse_question(&question).chars().count() < 3 {
                return Ok(Vec::new());
            }
            #[cfg(feature = "web")]
            {
                gloo_timers::future::TimeoutFuture::new(600).await;
                find_expert_answer_candidates(topic_id, question, recipient_id).await
            }
            #[cfg(not(feature = "web"))]
            {
                let _ = (topic_id, recipient_id);
                Ok::<_, ServerFnError>(Vec::<ExpertAnswerCandidateWire>::new())
            }
        }
    });
    let heading = match &recipient_handle {
        Some(handle) => format!("Earlier expert answers you and {handle} can see"),
        None => "Earlier expert answers you can see".to_owned(),
    };
    rsx! {
        if !dismissed() {
            if let Some(Ok(found)) = &*candidates.read_unchecked() {
                ExpertAnswerCandidateList {
                    id_prefix: id_prefix.clone(),
                    heading,
                    candidates: found.clone(),
                    onuse: move |request_id: String| {
                        // Never render the list's cached answer as the selected answer.
                        dismissed.set(true);
                        selected.set(None);
                        notice.set(None);
                        let generation = selection_generation().wrapping_add(1);
                        selection_generation.set(generation);
                        let topic_id = topic_id.clone();
                        let recipient_id = recipient_id.clone();
                        spawn(async move {
                            let result = read_expert_answer_candidate(topic_id, request_id, recipient_id).await;
                            if selection_generation() != generation { return; }
                            match result {
                                Ok(Some(candidate)) => selected.set(Some(candidate)),
                                Ok(None) => notice.set(Some("This answer is no longer available")),
                                Err(_) => {
                                    dismissed.set(false);
                                    notice.set(Some("Earlier answers could not be loaded. Please try again."));
                                }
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
            ReusedExpertAnswer { id_prefix: id_prefix.clone(), candidate }
        }
        if let Some(text) = notice() {
            p { role: "status", class: "text-ui text-ink-soft", "{text}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn incoming(id: &str, response: Option<ExpertResponseWire>) -> IncomingExpertRequestWire {
        IncomingExpertRequestWire {
            request_id: id.into(),
            requester: "junho".into(),
            question: format!("Question {id}?"),
            reason: "Needs a reviewer".into(),
            context_topic_version: 4,
            sent_at_micros: 2_000_000,
            response,
        }
    }

    fn response(
        state: ExpertResponseStateWire,
        answer: Option<&str>,
        note: Option<&str>,
        available: bool,
    ) -> ExpertResponseWire {
        ExpertResponseWire {
            state,
            answer: answer.map(Into::into),
            note: note.map(Into::into),
            responded_at_micros: Some(1_000_000),
            context_topic_version: Some(7),
            available,
        }
    }

    #[component]
    fn IncomingHarness(requests: Vec<IncomingExpertRequestWire>) -> Element {
        rsx! {
            IncomingExpertRequestSection {
                topic_id: "topic",
                requests,
                failed: false,
                onretry: move |_: ()| {},
                onupdated: move |_: Option<IncomingExpertRequestWire>| {},
            }
        }
    }

    fn render_incoming(requests: Vec<IncomingExpertRequestWire>) -> String {
        render(IncomingHarness, IncomingHarnessProps { requests })
    }

    fn assert_quiet(html: &str) {
        for absent in [
            "<article",
            "<details",
            "role=\"status\"",
            "role=\"alert\"",
            "ai-generated-notice",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn an_open_request_offers_answer_and_cannot_answer_with_no_form_until_pressed() {
        let html = render_incoming(vec![incoming("r1", None)]);
        for text in [
            "Expert requests for you",
            "<ul",
            "<li",
            "From: junho",
            "id=\"incoming-expert-question-r1\"",
            "Question: Question r1?",
            "Visible to: you and junho only",
            "id=\"incoming-expert-state-r1\"",
            "Pending — no response recorded yet.",
            ">Answer</button>",
            ">Cannot answer</button>",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert_eq!(
            html.matches("aria-describedby=\"incoming-expert-question-r1\"")
                .count(),
            2,
            "{html}"
        );
        for absent in [
            "<form",
            "<textarea",
            "Preview answer",
            "Answer preview",
            "Confirm cannot answer",
            "Withdraw answer",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn the_recipient_sees_each_response_state_and_withdraws_only_an_answer() {
        let html = render_incoming(vec![
            incoming(
                "r1",
                Some(response(
                    ExpertResponseStateWire::Answered,
                    Some("A-1"),
                    None,
                    true,
                )),
            ),
            incoming(
                "r2",
                Some(response(
                    ExpertResponseStateWire::Declined,
                    None,
                    Some("Out of scope"),
                    true,
                )),
            ),
            incoming(
                "r3",
                Some(response(
                    ExpertResponseStateWire::AnswerWithdrawn,
                    None,
                    None,
                    true,
                )),
            ),
        ]);
        for text in [
            "Answered — junho can see your answer.",
            "Your answer: A-1",
            "Answered at topic version 7 · 1970-01-01 00:00:01 UTC",
            ">Withdraw answer</button>",
            "Not answered — you told junho you cannot answer.",
            "Your note: Out of scope",
            "Answer withdrawn — junho no longer sees it.",
            "id=\"incoming-expert-state-r1\"",
            "id=\"incoming-expert-state-r2\"",
            "id=\"incoming-expert-state-r3\"",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert_eq!(html.matches(">Withdraw answer</button>").count(), 1);
        for absent in [
            ">Answer</button>",
            ">Cannot answer</button>",
            "Pending — no response recorded yet.",
            "Withdraw your answer?",
            "Confirm withdrawal",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn a_request_the_requester_withdrew_is_not_rendered_to_the_recipient() {
        let html = render_incoming(vec![
            incoming("r1", None),
            incoming(
                "r2",
                Some(response(
                    ExpertResponseStateWire::RequestWithdrawn,
                    None,
                    None,
                    true,
                )),
            ),
        ]);
        assert!(html.contains("Question r1?"), "{html}");
        assert!(!html.contains("Question r2?"), "{html}");
        assert_eq!(html.matches("<li").count(), 1, "{html}");
    }

    fn sent(id: &str, status: ExpertRequestStatusWire) -> ExpertRequestWire {
        ExpertRequestWire {
            request_id: id.into(),
            session_id: "session-secret".into(),
            topic_id: "topic".into(),
            recipient_id: "recipient".into(),
            question: format!("Question {id}?"),
            reason: "Needs a reviewer".into(),
            scope: "recipient".into(),
            context_topic_version: 4,
            source_turn_id: "turn-secret".into(),
            status,
            blocked_by: None,
            remaining: 2,
            recipient_handle: Some("jimin".into()),
            recipient_can_see: status == ExpertRequestStatusWire::Pending,
            sent_at_micros: Some(2_000_000),
            response: None,
        }
    }

    fn answered(id: &str, response: ExpertResponseWire) -> ExpertRequestWire {
        ExpertRequestWire {
            response: Some(response),
            ..sent(id, ExpertRequestStatusWire::Pending)
        }
    }

    #[component]
    fn SentHarness(requests: Vec<ExpertRequestWire>) -> Element {
        let notice = use_signal(|| None::<String>);
        rsx! {
            SentExpertRequestSection {
                session_id: "session-secret",
                requests,
                notice,
                onchanged: move |_: ()| {},
                onupdated: move |_: Option<ExpertRequestWire>| {},
            }
        }
    }

    fn render_sent(requests: Vec<ExpertRequestWire>) -> String {
        render(SentHarness, SentHarnessProps { requests })
    }

    #[test]
    fn only_a_pending_request_without_response_can_be_withdrawn() {
        let html = render_sent(vec![
            sent("r1", ExpertRequestStatusWire::Pending),
            sent("r2", ExpertRequestStatusWire::Unresolved),
            answered(
                "r3",
                response(ExpertResponseStateWire::Declined, None, None, true),
            ),
        ]);
        assert_eq!(
            html.matches(">Withdraw request</button>").count(),
            1,
            "{html}"
        );
        assert!(html.contains("id=\"sent-expert-withdraw-r1\""), "{html}");
        assert!(
            html.contains("Pending — jimin can see this request. No response yet."),
            "{html}"
        );
        assert!(html.contains("Unresolved — ready to send."), "{html}");
        assert!(html.contains(">Send now</button>"), "{html}");
        for absent in [
            "Withdraw this request?",
            "Keep request",
            "Confirm withdrawal",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn the_requester_sees_attributed_answers_never_as_an_understanding_check() {
        let html = render_sent(vec![
            answered(
                "r1",
                response(ExpertResponseStateWire::Answered, Some("A-1"), None, true),
            ),
            answered(
                "r2",
                response(ExpertResponseStateWire::Answered, None, None, false),
            ),
            answered(
                "r3",
                response(
                    ExpertResponseStateWire::Declined,
                    None,
                    Some("Out of scope"),
                    true,
                ),
            ),
            answered(
                "r4",
                response(ExpertResponseStateWire::AnswerWithdrawn, None, None, true),
            ),
            answered(
                "r5",
                response(ExpertResponseStateWire::RequestWithdrawn, None, None, true),
            ),
        ]);
        for text in [
            "Answered by jimin.",
            "id=\"sent-expert-answer-label-r1\"",
            "Expert answer by jimin · not your understanding check",
            "Answer: A-1",
            "Answered at topic version 7 · 1970-01-01 00:00:01 UTC",
            "Answered — this answer is no longer available.",
            "Not answered — jimin could not answer this request.",
            "Note from jimin: Out of scope",
            "Answer withdrawn by jimin.",
            "Withdrawn — you withdrew this request. The question it used is not returned.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert_eq!(html.matches("Expert answer by").count(), 1, "{html}");
        for absent in ["Pending —", "Withdraw request", "Send now"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn an_unavailable_note_and_a_former_member_never_show_a_body_or_handle() {
        let mut request = answered(
            "r1",
            response(ExpertResponseStateWire::Declined, None, None, false),
        );
        request.recipient_handle = None;
        let html = render_sent(vec![request]);
        assert!(
            html.contains("Not answered — the expert could not answer this request."),
            "{html}"
        );
        assert!(!html.contains("Note from"), "{html}");
        assert!(!html.contains("jimin"), "{html}");
    }

    fn candidate(
        id: &str,
        source: ExpertAnswerSourceWire,
        answer: &str,
    ) -> ExpertAnswerCandidateWire {
        ExpertAnswerCandidateWire {
            request_id: id.into(),
            source,
            author: match source {
                ExpertAnswerSourceWire::AnswerToYou => "jimin".into(),
                ExpertAnswerSourceWire::YourAnswer => "You".into(),
            },
            requester: match source {
                ExpertAnswerSourceWire::AnswerToYou => "You".into(),
                ExpertAnswerSourceWire::YourAnswer => "junho".into(),
            },
            question: "Which cohort?".into(),
            answer: answer.into(),
            context_topic_version: 7,
            changed_context: vec![
                ReuseContextChangeWire::Claim,
                ReuseContextChangeWire::Material,
            ],
        }
    }

    #[component]
    fn CandidateHarness(
        id_prefix: String,
        heading: String,
        candidates: Vec<ExpertAnswerCandidateWire>,
    ) -> Element {
        rsx! {
            ExpertAnswerCandidateList {
                id_prefix,
                heading,
                candidates,
                onuse: move |_: String| {},
                onagain: move |_: ()| {},
            }
        }
    }

    fn render_candidates(
        id_prefix: &str,
        heading: &str,
        candidates: Vec<ExpertAnswerCandidateWire>,
    ) -> String {
        render(
            CandidateHarness,
            CandidateHarnessProps {
                id_prefix: id_prefix.into(),
                heading: heading.into(),
                candidates,
            },
        )
    }

    #[test]
    fn expert_answer_candidates_carry_attribution_source_and_reasons() {
        let long = "x".repeat(130);
        let html = render_candidates(
            "private",
            "Earlier expert answers you can see",
            vec![
                candidate("r1", ExpertAnswerSourceWire::AnswerToYou, &long),
                candidate("r2", ExpertAnswerSourceWire::YourAnswer, "Short answer"),
            ],
        );
        for text in [
            "aria-labelledby=\"private-expert-reuse-heading\"",
            "<h3 id=\"private-expert-reuse-heading\"",
            "Earlier expert answers you can see",
            "<ul",
            "Answered by: jimin",
            "Asked by: You",
            "Source: An expert answer to your request",
            "Answered by: You",
            "Asked by: junho",
            "Source: Your answer to junho&#39;s request",
            "Question: Which cohort?",
            "Answer: Short answer",
            "Answered at topic version 7",
            "Context changed since this answer: ",
            "claim",
            "material",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(
            html.contains(&format!("Answer: {}…", "x".repeat(120))),
            "{html}"
        );
        assert!(!html.contains(&"x".repeat(121)), "{html}");
        assert_eq!(
            html.matches(
                "An expert&#39;s answer is their own contribution — it is not your understanding check"
            )
            .count(),
            1,
            "only another member's answer carries the contribution line: {html}"
        );
        for id in [
            "private-expert-reuse-author-0",
            "private-expert-reuse-author-1",
        ] {
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{html}");
            assert_eq!(
                html.matches(&format!("aria-describedby=\"{id}\"")).count(),
                2,
                "{html}"
            );
        }
        assert_eq!(html.matches(">Use this answer</button>").count(), 2);
        assert_eq!(html.matches(">Ask again</button>").count(), 2);
        assert!(!html.contains("type=\"submit\""), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn the_composer_list_is_a_nested_section_naming_the_recipient_and_absent_when_empty() {
        let html = render_candidates(
            "composer",
            "Earlier expert answers you and jimin can see",
            vec![candidate("r1", ExpertAnswerSourceWire::AnswerToYou, "A-1")],
        );
        assert!(
            html.contains("<h4 id=\"composer-expert-reuse-heading\""),
            "{html}"
        );
        assert!(
            html.contains("Earlier expert answers you and jimin can see"),
            "{html}"
        );
        assert!(
            html.contains("id=\"composer-expert-reuse-author-0\""),
            "{html}"
        );
        let empty = render_candidates("composer", "Earlier expert answers", Vec::new());
        assert!(!empty.contains("<section"), "{empty}");
        assert!(!empty.contains("Earlier expert answers"), "{empty}");
    }

    #[component]
    fn ReusedHarness(id_prefix: String, candidate: ExpertAnswerCandidateWire) -> Element {
        rsx! { ReusedExpertAnswer { id_prefix, candidate } }
    }

    #[test]
    fn a_used_expert_answer_is_full_human_text_and_not_an_understanding_check() {
        let long = "y".repeat(130);
        let html = render(
            ReusedHarness,
            ReusedHarnessProps {
                id_prefix: "private".into(),
                candidate: candidate("r1", ExpertAnswerSourceWire::AnswerToYou, &long),
            },
        );
        for text in [
            "aria-labelledby=\"private-reused-expert-answer-heading\"",
            "<h3 id=\"private-reused-expert-answer-heading\"",
            "Expert answer by jimin · not your understanding check",
            "Question: Which cohort?",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(html.contains(&format!("Answer: {long}")), "{html}");
        assert_quiet(&html);
        let own = render(
            ReusedHarness,
            ReusedHarnessProps {
                id_prefix: "composer".into(),
                candidate: candidate("r1", ExpertAnswerSourceWire::YourAnswer, "A-1"),
            },
        );
        assert!(
            own.contains("<h4 id=\"composer-reused-expert-answer-heading\""),
            "{own}"
        );
        assert!(
            own.contains("Your earlier expert answer · not an understanding check"),
            "{own}"
        );
    }

    #[test]
    fn failures_name_a_closed_request_and_otherwise_keep_the_text() {
        let closed = ServerFnError::new("This request is no longer open");
        let other = ServerFnError::new("request conflicts with current state");
        assert_eq!(response_failure(&closed), "This request is no longer open.");
        assert_eq!(
            response_failure(&other),
            "The answer could not be sent. Your text is kept; try again."
        );
        assert_eq!(
            answer_withdrawal_failure(&other),
            "The answer could not be withdrawn. Try again."
        );
        assert_eq!(
            request_withdrawal_failure(&closed),
            "This request already has a response and cannot be withdrawn."
        );
        assert_eq!(
            request_withdrawal_failure(&other),
            "The request could not be withdrawn. Try again."
        );
    }
}
