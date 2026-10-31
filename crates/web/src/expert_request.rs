// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-03 expert clarification requests: the owner's recipient choice, preview
//! and sent list, and the recipient's "Expert requests for you" section.
//!
//! The recipient surface is fed only by `read_incoming_expert_requests_reflected`,
//! whose DTO carries no session, turn or command identifier.
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, ChangeKind, ExpertCandidateWire, ExpertRequestBlockWire,
    ExpertRequestCreateWire, ExpertRequestStatusWire, ExpertRequestWire, IncomingExpertRequestWire,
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
        requests
            .into_iter()
            .map(|request| IncomingExpertRequestWire {
                request_id: request.request_id.to_string(),
                requester: request.requester_handle,
                question: request.question,
                reason: request.reason,
                context_topic_version: request.context_topic_version,
                sent_at_micros: request.dispatched_at_micros,
            })
            .collect(),
        position,
        minimum,
    )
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
                                    let command_id = retry()
                                        .filter(|(previous, _)| previous == &signature)
                                        .map(|(_, command_id)| command_id)
                                        .unwrap_or_else(|| {
                                            let command_id = Uuid::now_v7().to_string();
                                            retry.set(Some((signature.clone(), command_id.clone())));
                                            command_id
                                        });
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

/// The owner's own requests in this session, with each one's delivery state.
#[component]
pub fn SentExpertRequests(
    session: AiSessionWire,
    refresh: String,
    mut notice: Signal<Option<String>>,
    onchanged: EventHandler<()>,
) -> Element {
    let session_id = session.session_id.clone();
    let mut resource = use_resource(use_reactive!(|session_id, refresh| async move {
        let _ = refresh;
        crate::routes::list_expert_requests(session_id).await
    }));
    let mut requests = use_signal(Vec::<ExpertRequestWire>::new);
    if let Some(Ok(current)) = &*resource.read() {
        if requests.peek().as_slice() != current.as_slice() {
            requests.set(current.clone());
        }
    }
    let mut sending = use_signal(|| None::<String>);
    let mut failed = use_signal(|| false);
    let mut retries = use_signal(BTreeMap::<String, String>::new);
    let current = requests();
    if current.is_empty() {
        return rsx! {};
    }
    rsx! {
        section {
            class: "mt-5 rounded border border-rule p-4",
            "aria-labelledby": "sent-expert-requests-heading",
            "data-component": "sent-expert-requests",
            h3 { id: "sent-expert-requests-heading", class: "text-ui-meta font-semibold text-ink-soft", "Expert requests you sent" }
            if let Some(message) = notice() {
                p { role: "status", class: "mt-2 text-doc-body text-ink-soft", "{message}" }
            }
            if failed() {
                p { role: "alert", class: "mt-2 text-doc-body text-danger", "The request could not be sent. Try again." }
            }
            ul { class: "mt-3 flex flex-col gap-4",
                for request in current.iter() {
                    li { key: "{request.request_id}", class: "rounded border border-rule p-3",
                        p {
                            if let Some(handle) = &request.recipient_handle { "To: {handle}" } else { "To: a former topic member" }
                        }
                        p { id: "sent-expert-question-{request.request_id}", class: "whitespace-pre-wrap", "Question: {request.question}" }
                        p { class: "whitespace-pre-wrap", "Reason: {request.reason}" }
                        p {
                            if let Some(handle) = &request.recipient_handle { "Visible to: you and {handle} only" } else { "Visible to: you and the recipient only" }
                        }
                        p { "Asked at topic version {request.context_topic_version}" }
                        p { "{status_line(request)}" }
                        if request.status == ExpertRequestStatusWire::Unresolved && request.blocked_by.is_none() {
                            button {
                                r#type: "button",
                                disabled: sending().is_some(),
                                "aria-describedby": "sent-expert-question-{request.request_id}",
                                class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                                onclick: {
                                    let session_id = session.session_id.clone();
                                    let request_id = request.request_id.clone();
                                    move |_| {
                                        if sending().is_some() { return; }
                                        let command_id = retries().get(&request_id).cloned().unwrap_or_else(|| {
                                            let command_id = Uuid::now_v7().to_string();
                                            retries.write().insert(request_id.clone(), command_id.clone());
                                            command_id
                                        });
                                        sending.set(Some(request_id.clone()));
                                        failed.set(false);
                                        let session_id = session_id.clone();
                                        let request_id = request_id.clone();
                                        spawn(async move {
                                            match crate::routes::send_expert_request(session_id, request_id.clone(), command_id).await {
                                                Ok(sent) => {
                                                    retries.write().remove(&request_id);
                                                    notice.set(Some(send_notice(&sent)));
                                                    onchanged.call(());
                                                    resource.restart();
                                                }
                                                Err(_) => failed.set(true),
                                            }
                                            sending.set(None);
                                        });
                                    }
                                },
                                "Send now"
                            }
                        }
                    }
                }
            }
        }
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
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let minimum = minimum();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                read_incoming_expert_requests_reflected(topic_id.clone(), minimum.clone())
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
    let response = resource.read();
    let not_found = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    match &*response {
        Some(Ok((requests, _))) => {
            if snapshot.peek().as_slice() != requests.as_slice() {
                snapshot.set(requests.clone());
            }
        }
        _ if not_found && !snapshot.peek().is_empty() => snapshot.set(Vec::new()),
        _ => {}
    }
    let failed = matches!(&*response, Some(Err(_))) && !not_found;
    let current = snapshot();
    if current.is_empty() && !failed {
        return rsx! {};
    }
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
                    onclick: move |_| resource.restart(),
                    "Retry expert requests"
                }
            }
            ul { class: "mt-3 flex flex-col gap-4",
                for request in current.iter() {
                    li { key: "{request.request_id}", class: "rounded border border-rule p-3",
                        p { "From: {request.requester}" }
                        p { class: "whitespace-pre-wrap", "Question: {request.question}" }
                        p { class: "whitespace-pre-wrap", "Reason: {request.reason}" }
                        p { "Visible to: you and {request.requester} only" }
                        p { "Asked at topic version {request.context_topic_version} · sent {utc(request.sent_at_micros)}" }
                        p { "Pending — no response recorded yet." }
                    }
                }
            }
        }
    }
}
