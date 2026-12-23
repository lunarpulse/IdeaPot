// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Responses to dispatched expert requests and their withdrawals.
//!
//! Each request has one exchange stream (`stream_id = request_id`). The
//! requester's private session stream is read, never written or
//! version-guarded: the facts read from it (recipient, requester, topic,
//! dispatched) are monotonic, and declaring its version would let the
//! requester's private questions conflict with a response.

use ideapot_domain::expert_exchange::{
    self, AnswerExpertRequest, DeclineExpertRequest, ExchangeRequestFacts, ExpertExchangeError,
    ExpertExchangeEvent, ExpertExchangeState, WithdrawExpertAnswer, WithdrawExpertRequest,
};
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    Uuid,
};
use serde::{Deserialize, Serialize};

use super::ai_session::{map_commit, record, AiSessionCommandError};
use super::expert_request::{owned_view, require_human};
use super::expert_request_delivery::{ExpertRequestDelivery, IncomingExpertRequest};
use crate::{
    ports::{
        AiSessionReadPort, ClockPort, CommitBatch, CommitPort, ContentStorePort, ContentWrite,
        ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, WorkbenchReadPort,
    },
    ContentRef, DomainEvent, ExpertExchangeEntry, IdPort, Principal, SentExpertRequest,
    TopicAccessFacts,
};

/// Immutable receipt payload; the current state is read again on every replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ExpertExchangeReceipt {
    request_id: Uuid,
    topic_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_id: Option<Uuid>,
}

fn map_decision(error: ExpertExchangeError) -> AiSessionCommandError {
    match error {
        ExpertExchangeError::NotVisible => AiSessionCommandError::NotFound,
        ExpertExchangeError::NotOpen => {
            AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::ExchangeNotOpen)
        }
        ExpertExchangeError::NotAnswered => {
            AiSessionCommandError::Invalid(ideapot_wire::MessageCodeWire::NoAnswerToWithdraw)
        }
    }
}

fn digest(domain: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn length_prefixed(text: &str) -> Vec<u8> {
    let mut bytes = (text.len() as u64).to_be_bytes().to_vec();
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

fn exchange_state(entry: &ExpertExchangeEntry) -> ExpertExchangeState {
    ExpertExchangeState {
        status: entry.exchange.status,
        responder_id: entry.exchange.responder_id,
    }
}

fn request_facts(entry: &ExpertExchangeEntry) -> ExchangeRequestFacts {
    ExchangeRequestFacts {
        request_id: entry.request.request_id,
        topic_id: entry.topic_id,
        requester_id: entry.requester_id,
        recipient_id: entry.request.recipient_id,
        dispatched: entry.request.status
            == ideapot_domain::ai_session::ExpertRequestStatus::Pending,
    }
}

/// The topic facts the decision is made against and the exchange the caller is
/// a party to. A non-member, an unknown topic or request, an unresolved
/// request and a request the caller is not a party to are all `NotFound`.
async fn party_exchange(
    sessions: &dyn AiSessionReadPort,
    principal: Uuid,
    topic_id: Uuid,
    request_id: Uuid,
) -> Result<(TopicAccessFacts, ExpertExchangeEntry), AiSessionCommandError> {
    let snapshot = sessions
        .topic_access_snapshot(topic_id)
        .await
        .map_err(map_commit)?
        .ok_or(AiSessionCommandError::NotFound)?;
    if !super::access::AccessService::<dyn crate::ports::AccessReadPort>::topic_decision(
        principal, &snapshot,
    )
    .allowed
    {
        return Err(AiSessionCommandError::NotFound);
    }
    let entry = sessions
        .expert_exchanges_for(topic_id, principal)
        .await
        .map_err(map_commit)?
        .entries
        .into_iter()
        .find(|entry| entry.request.request_id == request_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    Ok((snapshot.facts, entry))
}

async fn incoming_after(
    sessions: &dyn AiSessionReadPort,
    workbench: &dyn WorkbenchReadPort,
    content: &dyn ContentStorePort,
    principal: &Principal,
    receipt_bytes: &[u8],
) -> Result<IncomingExpertRequest, AiSessionCommandError> {
    let receipt: ExpertExchangeReceipt =
        serde_json::from_slice(receipt_bytes).map_err(|_| AiSessionCommandError::Storage)?;
    let delivery = ExpertRequestDelivery {
        sessions,
        workbench,
        content,
    };
    delivery
        .incoming_reflected(principal, receipt.topic_id)
        .await?
        .0
        .into_iter()
        .find(|request| request.request_id == receipt.request_id)
        .ok_or(AiSessionCommandError::NotFound)
}

async fn sent_after(
    sessions: &dyn AiSessionReadPort,
    workbench: &dyn WorkbenchReadPort,
    content: &dyn ContentStorePort,
    principal: &Principal,
    receipt_bytes: &[u8],
) -> Result<SentExpertRequest, AiSessionCommandError> {
    let receipt: ExpertExchangeReceipt =
        serde_json::from_slice(receipt_bytes).map_err(|_| AiSessionCommandError::Storage)?;
    let session_id = receipt.session_id.ok_or(AiSessionCommandError::Storage)?;
    let delivery = ExpertRequestDelivery {
        sessions,
        workbench,
        content,
    };
    delivery
        .sent_reflected(principal, session_id)
        .await?
        .0
        .into_iter()
        .find(|sent| sent.summary.request_id == receipt.request_id)
        .ok_or(AiSessionCommandError::NotFound)
}

/// What one exchange commit writes. The exchange stream is always guarded;
/// the topic stream only when the decision read eligibility from it.
struct ExchangeWrite<'a> {
    topic_guard_version: Option<(Uuid, u64)>,
    exchange_version: u64,
    events: Vec<ExpertExchangeEvent>,
    content_writes: Vec<ContentWrite>,
    key: IdempotencyKey,
    request_digest: [u8; 32],
    receipt: &'a ExpertExchangeReceipt,
}

async fn commit_exchange(
    commit: &dyn CommitPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    request_id: Uuid,
    command_id: Uuid,
    write: ExchangeWrite<'_>,
) -> Result<Vec<u8>, AiSessionCommandError> {
    let result_bytes =
        serde_json::to_vec(write.receipt).map_err(|_| AiSessionCommandError::Storage)?;
    let mut expected_versions = Vec::new();
    if let Some((topic_id, version)) = write.topic_guard_version {
        expected_versions.push(ExpectedStreamVersion {
            stream_id: topic_id,
            version,
        });
    }
    expected_versions.push(ExpectedStreamVersion {
        stream_id: request_id,
        version: write.exchange_version,
    });
    let committed = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions,
            events: write
                .events
                .into_iter()
                .map(|event| {
                    record(
                        DomainEvent::ExpertExchange(event),
                        principal,
                        request_id,
                        ids,
                        clock,
                        command_id,
                    )
                })
                .collect(),
            content_writes: write.content_writes,
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: write.key,
                request_digest: write.request_digest,
                result_bytes,
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(committed.result_bytes)
}

fn key(principal: Uuid, command_type: &str, request_id: Uuid, command_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: principal,
        command_type: command_type.into(),
        scope_marker: request_id.to_string(),
        key: command_id,
    }
}

/// The ports an exchange command reads and commits through.
#[derive(Clone, Copy)]
pub struct ExpertExchangePorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub sessions: &'a dyn AiSessionReadPort,
    pub workbench: &'a dyn WorkbenchReadPort,
    pub content: &'a dyn ContentStorePort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// The recipient's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertAnswerRequest {
    pub topic_id: Uuid,
    pub request_id: Uuid,
    pub command_id: Uuid,
    pub answer: String,
}

/// The recipient's "cannot answer", with an optional note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertDeclineRequest {
    pub topic_id: Uuid,
    pub request_id: Uuid,
    pub command_id: Uuid,
    pub note: Option<String>,
}

/// The responder taking their own answer back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertAnswerWithdrawalRequest {
    pub topic_id: Uuid,
    pub request_id: Uuid,
    pub command_id: Uuid,
}

/// The requester withdrawing a sent request from their session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestWithdrawalRequest {
    pub session_id: Uuid,
    pub request_id: Uuid,
    pub command_id: Uuid,
}

/// The recipient answers a request once. Sending is the explicit release: the
/// answer is visible to the requester only, from the moment it is stored.
pub async fn answer_expert_request(
    ports: &ExpertExchangePorts<'_>,
    principal: &Principal,
    request: ExpertAnswerRequest,
) -> Result<IncomingExpertRequest, AiSessionCommandError> {
    let ExpertExchangePorts {
        commit,
        sessions,
        workbench,
        content,
        ids,
        clock,
    } = *ports;
    let ExpertAnswerRequest {
        topic_id,
        request_id,
        command_id,
        answer,
    } = request;
    let responder = require_human(principal)?;
    if answer.trim().is_empty() {
        return Err(AiSessionCommandError::Invalid(
            ideapot_wire::MessageCodeWire::Required {
                field: ideapot_wire::RefusalFieldWire::Answer,
            },
        ));
    }
    let key = key(responder, "AnswerExpertRequest", request_id, command_id);
    let request_digest = digest(
        b"expert-answer-v1",
        &[request_id.as_bytes(), &length_prefixed(&answer)],
    );
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return incoming_after(
            sessions,
            workbench,
            content,
            principal,
            &receipt.result_bytes,
        )
        .await;
    }
    let (facts, entry) = party_exchange(sessions, responder, topic_id, request_id).await?;
    let answer_ref = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    let events = expert_exchange::decide_answer(
        &exchange_state(&entry),
        &facts,
        &request_facts(&entry),
        AnswerExpertRequest {
            request_id,
            responder_id: responder,
            answer: answer_ref.clone(),
        },
    )
    .map_err(map_decision)?;
    let receipt_bytes = commit_exchange(
        commit,
        ids,
        clock,
        principal,
        request_id,
        command_id,
        ExchangeWrite {
            topic_guard_version: Some((topic_id, facts.version)),
            exchange_version: entry.exchange.version,
            events,
            content_writes: vec![ContentWrite {
                reference: answer_ref,
                body: answer,
            }],
            key,
            request_digest,
            receipt: &ExpertExchangeReceipt {
                request_id,
                topic_id,
                session_id: None,
            },
        },
    )
    .await?;
    incoming_after(sessions, workbench, content, principal, &receipt_bytes).await
}

/// The recipient records that they cannot answer, with an optional note.
pub async fn decline_expert_request(
    ports: &ExpertExchangePorts<'_>,
    principal: &Principal,
    request: ExpertDeclineRequest,
) -> Result<IncomingExpertRequest, AiSessionCommandError> {
    let ExpertExchangePorts {
        commit,
        sessions,
        workbench,
        content,
        ids,
        clock,
    } = *ports;
    let ExpertDeclineRequest {
        topic_id,
        request_id,
        command_id,
        note,
    } = request;
    let responder = require_human(principal)?;
    let note = note.filter(|note| !note.trim().is_empty());
    let key = key(responder, "DeclineExpertRequest", request_id, command_id);
    let note_part = match &note {
        Some(note) => [&[1u8][..], &length_prefixed(note)].concat(),
        None => vec![0u8],
    };
    let request_digest = digest(b"expert-decline-v1", &[request_id.as_bytes(), &note_part]);
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return incoming_after(
            sessions,
            workbench,
            content,
            principal,
            &receipt.result_bytes,
        )
        .await;
    }
    let (facts, entry) = party_exchange(sessions, responder, topic_id, request_id).await?;
    let note_ref = note.as_ref().map(|_| ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    });
    let events = expert_exchange::decide_decline(
        &exchange_state(&entry),
        &facts,
        &request_facts(&entry),
        DeclineExpertRequest {
            request_id,
            responder_id: responder,
            note: note_ref.clone(),
        },
    )
    .map_err(map_decision)?;
    let content_writes = note_ref
        .zip(note)
        .map(|(reference, body)| ContentWrite { reference, body })
        .into_iter()
        .collect();
    let receipt_bytes = commit_exchange(
        commit,
        ids,
        clock,
        principal,
        request_id,
        command_id,
        ExchangeWrite {
            topic_guard_version: Some((topic_id, facts.version)),
            exchange_version: entry.exchange.version,
            events,
            content_writes,
            key,
            request_digest,
            receipt: &ExpertExchangeReceipt {
                request_id,
                topic_id,
                session_id: None,
            },
        },
    )
    .await?;
    incoming_after(sessions, workbench, content, principal, &receipt_bytes).await
}

/// The responder takes their own answer back. Only the exchange stream is
/// guarded: a withdrawal narrows who can read, so a newer topic is harmless.
pub async fn withdraw_expert_answer(
    ports: &ExpertExchangePorts<'_>,
    principal: &Principal,
    request: ExpertAnswerWithdrawalRequest,
) -> Result<IncomingExpertRequest, AiSessionCommandError> {
    let ExpertExchangePorts {
        commit,
        sessions,
        workbench,
        content,
        ids,
        clock,
    } = *ports;
    let ExpertAnswerWithdrawalRequest {
        topic_id,
        request_id,
        command_id,
    } = request;
    let responder = require_human(principal)?;
    let key = key(responder, "WithdrawExpertAnswer", request_id, command_id);
    let request_digest = digest(b"expert-answer-withdraw-v1", &[request_id.as_bytes()]);
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return incoming_after(
            sessions,
            workbench,
            content,
            principal,
            &receipt.result_bytes,
        )
        .await;
    }
    let (facts, entry) = party_exchange(sessions, responder, topic_id, request_id).await?;
    let events = expert_exchange::decide_withdraw_answer(
        &exchange_state(&entry),
        &facts,
        &request_facts(&entry),
        WithdrawExpertAnswer {
            request_id,
            responder_id: responder,
        },
    )
    .map_err(map_decision)?;
    let receipt_bytes = commit_exchange(
        commit,
        ids,
        clock,
        principal,
        request_id,
        command_id,
        ExchangeWrite {
            topic_guard_version: None,
            exchange_version: entry.exchange.version,
            events,
            content_writes: vec![],
            key,
            request_digest,
            receipt: &ExpertExchangeReceipt {
                request_id,
                topic_id,
                session_id: None,
            },
        },
    )
    .await?;
    incoming_after(sessions, workbench, content, principal, &receipt_bytes).await
}

/// The requester withdraws a sent request that has no response yet. The
/// question limit it used is not returned.
pub async fn withdraw_expert_request(
    ports: &ExpertExchangePorts<'_>,
    principal: &Principal,
    request: ExpertRequestWithdrawalRequest,
) -> Result<SentExpertRequest, AiSessionCommandError> {
    let ExpertExchangePorts {
        commit,
        sessions,
        workbench,
        content,
        ids,
        clock,
    } = *ports;
    let ExpertRequestWithdrawalRequest {
        session_id,
        request_id,
        command_id,
    } = request;
    let owner = require_human(principal)?;
    let key = key(owner, "WithdrawExpertRequest", request_id, command_id);
    let request_digest = digest(
        b"expert-request-withdraw-v1",
        &[session_id.as_bytes(), request_id.as_bytes()],
    );
    let _guard = commit
        .acquire_command_guard(&key)
        .await
        .map_err(map_commit)?;
    if let Some(receipt) = commit
        .lookup_idempotent(&key, request_digest)
        .await
        .map_err(map_commit)?
    {
        return sent_after(
            sessions,
            workbench,
            content,
            principal,
            &receipt.result_bytes,
        )
        .await;
    }
    let (view, snapshot, _) = owned_view(sessions, owner, session_id).await?;
    let topic_id = view.state.topic_id;
    let entry = sessions
        .expert_exchanges_for(topic_id, owner)
        .await
        .map_err(map_commit)?
        .entries
        .into_iter()
        .find(|entry| entry.session_id == session_id && entry.request.request_id == request_id)
        .ok_or(AiSessionCommandError::NotFound)?;
    let events = expert_exchange::decide_withdraw_request(
        &exchange_state(&entry),
        &snapshot.facts,
        &request_facts(&entry),
        WithdrawExpertRequest {
            request_id,
            requester_id: owner,
        },
    )
    .map_err(map_decision)?;
    let receipt_bytes = commit_exchange(
        commit,
        ids,
        clock,
        principal,
        request_id,
        command_id,
        ExchangeWrite {
            topic_guard_version: None,
            exchange_version: entry.exchange.version,
            events,
            content_writes: vec![],
            key,
            request_digest,
            receipt: &ExpertExchangeReceipt {
                request_id,
                topic_id,
                session_id: Some(session_id),
            },
        },
    )
    .await?;
    sent_after(sessions, workbench, content, principal, &receipt_bytes).await
}
