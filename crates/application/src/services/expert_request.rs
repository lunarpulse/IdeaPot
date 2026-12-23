// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Expert clarification requests recorded on the originating private AI
//! session stream, sharing that session's question budget.

use ideapot_domain::ai_session::{
    budget_block, expert_recipient_eligible, AiSessionError, BudgetBlock, DispatchExpertRequest,
    ExpertRequestFacts, ExpertRequestScope, ExpertRequestStatus, RequestExpert,
};
use ideapot_kernel::{
    hashchain::EventId,
    sha2::{Digest, Sha256},
    Uuid,
};
use serde::{Deserialize, Serialize};

use super::ai_session::{hash, map_commit, principal_id, record, AiSessionCommandError};
use crate::{
    ports::{
        AccessReadPort, AiSessionReadPort, ClockPort, CommitBatch, CommitPort, ContentWrite,
        ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, WorkbenchReadPort,
    },
    AiSessionView, ContentRef, DomainEvent, ExpertRequestRecord, IdPort, Principal,
    TopicAccessFacts,
};
use ideapot_kernel::hashchain::ActorKind;

/// Why an unresolved request cannot be sent right now, computed on read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpertRequestBlock {
    RecipientUnavailable,
    QuestionLimit,
    SessionPaused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestSummary {
    pub request_id: Uuid,
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub recipient_id: Uuid,
    pub question: String,
    pub reason: String,
    pub scope: ExpertRequestScope,
    pub context_topic_version: u64,
    pub source_turn_id: EventId,
    pub status: ExpertRequestStatus,
    pub blocked_by: Option<ExpertRequestBlock>,
    pub remaining: u32,
    /// Whether the recipient can read this request now: dispatched and still
    /// a related member while the requester is still a member.
    pub recipient_can_see: bool,
    pub dispatched_at_micros: Option<i64>,
    /// Envelope time of the 4.4 recording event.
    pub recorded_at_micros: i64,
}

/// Immutable receipt payload; the current state is read again on every replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ExpertRequestReceipt {
    request_id: Uuid,
    session_id: Uuid,
    topic_id: Uuid,
}

pub(super) fn require_human(principal: &Principal) -> Result<Uuid, AiSessionCommandError> {
    let id = principal_id(principal)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(AiSessionCommandError::Denied);
    }
    Ok(id)
}

fn map_decision(error: AiSessionError) -> AiSessionCommandError {
    match error {
        AiSessionError::RecipientIneligible => {
            AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::RecipientIneligible)
        }
        AiSessionError::RequestAlreadyDispatched => {
            AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::RequestAlreadySent)
        }
        AiSessionError::BudgetExhausted => AiSessionCommandError::BudgetExhausted,
        AiSessionError::OwnerMismatch | AiSessionError::SessionMissing => {
            AiSessionCommandError::NotFound
        }
        AiSessionError::InvalidLimit
        | AiSessionError::InvalidIncrease
        | AiSessionError::InvalidKeyQuestions
        | AiSessionError::AdmissionMismatch => AiSessionCommandError::Denied,
    }
}

/// The owner's current session view plus the topic facts it was authorized
/// against, or `NotFound` for anyone else.
pub(super) async fn owned_view(
    reader: &dyn AiSessionReadPort,
    owner: Uuid,
    session_id: Uuid,
) -> Result<(AiSessionView, crate::TopicAccessSnapshot, u64), AiSessionCommandError> {
    let (state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let snapshot = reader
        .topic_access_snapshot(state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let access = super::access::AccessService::<dyn AccessReadPort>::session_decision(
        owner,
        &snapshot,
        state.owner_id,
    );
    if !access.allowed {
        return Err(AiSessionCommandError::NotFound);
    }
    let view = reader
        .session_content(session_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    Ok((view, snapshot, access.topic_version))
}

pub(super) fn summarize(
    view: &AiSessionView,
    facts: &TopicAccessFacts,
    viewer: Uuid,
    request: &ExpertRequestRecord,
) -> ExpertRequestSummary {
    let blocked_by = if request.status == ExpertRequestStatus::Unresolved {
        if !expert_recipient_eligible(facts, viewer, request.recipient_id) {
            Some(ExpertRequestBlock::RecipientUnavailable)
        } else {
            budget_block(&view.state).map(|block| match block {
                BudgetBlock::QuestionLimit => ExpertRequestBlock::QuestionLimit,
                BudgetBlock::SessionPaused => ExpertRequestBlock::SessionPaused,
            })
        }
    } else {
        None
    };
    ExpertRequestSummary {
        request_id: request.request_id,
        session_id: view.state.session_id,
        topic_id: view.state.topic_id,
        recipient_id: request.recipient_id,
        question: request.question.clone(),
        reason: request.reason.clone(),
        scope: request.scope,
        context_topic_version: request.context_topic_version,
        source_turn_id: request.source_turn_id,
        status: request.status,
        blocked_by,
        remaining: view
            .state
            .question_limit
            .saturating_sub(view.state.questions_used),
        recipient_can_see: request.status == ExpertRequestStatus::Pending
            && super::access::AccessService::<dyn AccessReadPort>::expert_request_visible(
                request.recipient_id,
                facts,
                viewer,
                request.recipient_id,
            ),
        dispatched_at_micros: request.dispatched_at_micros,
        recorded_at_micros: request.recorded_at_micros,
    }
}

/// Receipts are immutable; ownership and request state are current.
async fn present(
    reader: &dyn AiSessionReadPort,
    owner: Uuid,
    receipt_bytes: &[u8],
) -> Result<ExpertRequestSummary, AiSessionCommandError> {
    let receipt: ExpertRequestReceipt =
        serde_json::from_slice(receipt_bytes).map_err(|_| AiSessionCommandError::Storage)?;
    let (view, snapshot, _) = owned_view(reader, owner, receipt.session_id).await?;
    let request = view
        .expert_requests
        .iter()
        .find(|request| request.request_id == receipt.request_id)
        .ok_or(AiSessionCommandError::Storage)?;
    Ok(summarize(&view, &snapshot.facts, owner, request))
}

/// The ports an expert-request command reads and commits through.
#[derive(Clone, Copy)]
pub struct ExpertRequestPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reader: &'a dyn AiSessionReadPort,
    pub workbench: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// One clarification request recorded on the owner's session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertClarificationRequest {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub recipient_id: Uuid,
    pub source_turn_id: EventId,
    pub question: String,
    pub reason: String,
}

/// Sending one recorded request to its recipient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestDispatchRequest {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub request_id: Uuid,
}

/// Refuses a request whose source answer rests on a connector material: the
/// requester's stored copy never leaves the topic through an AI answer.
async fn ensure_answer_sendable(
    workbench: &dyn WorkbenchReadPort,
    owner: Uuid,
    view: &AiSessionView,
    answer: Uuid,
) -> Result<(), AiSessionCommandError> {
    let snapshot = workbench
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    let impact = super::ai_impact::AiImpact::evaluate(owner, &snapshot, view);
    if impact.is_connector_derived(answer) {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::SourceNotSent,
        ));
    }
    // An answer made from an original whose deletion was requested is not
    // sent to anyone else.
    if impact.withholds(answer) {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::AnswerFromDeletedOriginal,
        ));
    }
    Ok(())
}

pub async fn request_expert_clarification(
    ports: &ExpertRequestPorts<'_>,
    principal: &Principal,
    request: ExpertClarificationRequest,
) -> Result<ExpertRequestSummary, AiSessionCommandError> {
    let ExpertRequestPorts {
        commit,
        reader,
        workbench,
        ids,
        clock,
    } = *ports;
    let ExpertClarificationRequest {
        session_id,
        command_id,
        recipient_id,
        source_turn_id,
        question,
        reason,
    } = request;
    let owner = require_human(principal)?;
    if question.trim().is_empty() {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::Question,
            },
        ));
    }
    if reason.trim().is_empty() {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::Reason,
            },
        ));
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "RequestExpertClarification".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let mut digest = Sha256::new();
    digest.update(b"expert-request-v1");
    digest.update(session_id.as_bytes());
    digest.update(recipient_id.as_bytes());
    digest.update(source_turn_id.as_bytes());
    digest.update((question.len() as u64).to_be_bytes());
    digest.update(question.as_bytes());
    digest.update((reason.len() as u64).to_be_bytes());
    digest.update(reason.as_bytes());
    let digest: [u8; 32] = digest.finalize().into();
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return present(reader, owner, &receipt.result_bytes).await;
    }
    let (view, snapshot, topic_version) = owned_view(reader, owner, session_id).await?;
    let Some(turn) = view
        .turns
        .iter()
        .find(|turn| turn.event_id == source_turn_id)
    else {
        return Err(AiSessionCommandError::NotFound);
    };
    ensure_answer_sendable(workbench, owner, &view, turn.answer_ref.content_id).await?;
    let request_id = ids.next_uuid();
    let question_ref = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let reason_ref = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let events = ideapot_domain::ai_session::decide_request_expert(
        &view.state,
        &snapshot.facts,
        RequestExpert {
            session_id,
            owner_id: owner,
            request_id,
            recipient_id,
            question: question_ref.clone(),
            reason: reason_ref.clone(),
            scope: ExpertRequestScope::Recipient,
            source_turn_id,
        },
    )
    .map_err(map_decision)?;
    let result_bytes = serde_json::to_vec(&ExpertRequestReceipt {
        request_id,
        session_id,
        topic_id: view.state.topic_id,
    })
    .map_err(|_| AiSessionCommandError::Storage)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: view.state.topic_id,
                    version: topic_version,
                },
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: view.version,
                },
            ],
            events: events
                .into_iter()
                .map(|event| {
                    record(
                        DomainEvent::AiSession(event),
                        principal,
                        session_id,
                        ids,
                        clock,
                        command_id,
                    )
                })
                .collect(),
            content_writes: vec![
                ContentWrite {
                    reference: question_ref,
                    body: question,
                },
                ContentWrite {
                    reference: reason_ref,
                    body: reason,
                },
            ],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    present(reader, owner, &receipt.result_bytes).await
}

pub async fn dispatch_expert_request(
    ports: &ExpertRequestPorts<'_>,
    principal: &Principal,
    request: ExpertRequestDispatchRequest,
) -> Result<ExpertRequestSummary, AiSessionCommandError> {
    let ExpertRequestPorts {
        commit,
        reader,
        workbench,
        ids,
        clock,
    } = *ports;
    let ExpertRequestDispatchRequest {
        session_id,
        command_id,
        request_id,
    } = request;
    let owner = require_human(principal)?;
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "DispatchExpertRequest".into(),
        scope_marker: session_id.to_string(),
        key: command_id,
    };
    let digest = hash(&[&session_id.as_bytes()[..], &request_id.as_bytes()[..]].concat());
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return present(reader, owner, &receipt.result_bytes).await;
    }
    let (view, snapshot, topic_version) = owned_view(reader, owner, session_id).await?;
    let request = view
        .expert_requests
        .iter()
        .find(|request| request.request_id == request_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    // The source answer is judged again: a citation added since the request
    // was recorded can make it rest on a connector material.
    if let Some(turn) = view
        .turns
        .iter()
        .find(|turn| turn.event_id == request.source_turn_id)
    {
        ensure_answer_sendable(workbench, owner, &view, turn.answer_ref.content_id).await?;
    }
    let events = ideapot_domain::ai_session::decide_dispatch_expert_request(
        &view.state,
        &snapshot.facts,
        &ExpertRequestFacts {
            request_id,
            recipient_id: request.recipient_id,
            status: request.status,
        },
        DispatchExpertRequest {
            session_id,
            owner_id: owner,
            request_id,
        },
    )
    .map_err(map_decision)?;
    let result_bytes = serde_json::to_vec(&ExpertRequestReceipt {
        request_id,
        session_id,
        topic_id: view.state.topic_id,
    })
    .map_err(|_| AiSessionCommandError::Storage)?;
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: view.state.topic_id,
                    version: topic_version,
                },
                ExpectedStreamVersion {
                    stream_id: session_id,
                    version: view.version,
                },
            ],
            events: events
                .into_iter()
                .map(|event| {
                    record(
                        DomainEvent::AiSession(event),
                        principal,
                        session_id,
                        ids,
                        clock,
                        command_id,
                    )
                })
                .collect(),
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    present(reader, owner, &receipt.result_bytes).await
}

/// Owner-only list of the session's requests in ledger order.
pub async fn expert_requests(
    reader: &dyn AiSessionReadPort,
    principal: &Principal,
    session_id: Uuid,
) -> Result<Vec<ExpertRequestSummary>, AiSessionCommandError> {
    let owner = principal_id(principal)?;
    let (view, snapshot, _) = owned_view(reader, owner, session_id).await?;
    Ok(view
        .expert_requests
        .iter()
        .map(|request| summarize(&view, &snapshot.facts, owner, request))
        .collect())
}
