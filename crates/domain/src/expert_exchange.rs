// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Expert exchange aggregate: one stream per dispatched expert request
//! (`stream_id = request_id`) that records the recipient's response.
//!
//! The requester's private session stream is read-only evidence for these
//! decisions and is never written or version-guarded by them: the facts read
//! from it (recipient, requester, topic, dispatched) never change once true.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::access::{expert_request_visible, TopicAccessFacts};
use crate::topic::ContentRef;

/// Exchange lifecycle, separate from the 4.4 request status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpertExchangeStatus {
    /// No exchange event yet.
    #[default]
    Open,
    Answered,
    Declined,
    AnswerWithdrawn,
    RequestWithdrawn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpertExchangeState {
    pub status: ExpertExchangeStatus,
    pub responder_id: Option<Uuid>,
}

/// The folded, never-changing session facts the exchange decisions read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExchangeRequestFacts {
    pub request_id: Uuid,
    pub topic_id: Uuid,
    pub requester_id: Uuid,
    pub recipient_id: Uuid,
    pub dispatched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerExpertRequest {
    pub request_id: Uuid,
    pub responder_id: Uuid,
    pub answer: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclineExpertRequest {
    pub request_id: Uuid,
    pub responder_id: Uuid,
    pub note: Option<ContentRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawExpertAnswer {
    pub request_id: Uuid,
    pub responder_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawExpertRequest {
    pub request_id: Uuid,
    pub requester_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpertExchangeEvent {
    ExpertAnswerRecorded {
        request_id: Uuid,
        topic_id: Uuid,
        requester_id: Uuid,
        responder_id: Uuid,
        answer: ContentRef,
        context_topic_version: u64,
    },
    ExpertRequestDeclined {
        request_id: Uuid,
        topic_id: Uuid,
        requester_id: Uuid,
        responder_id: Uuid,
        note: Option<ContentRef>,
        context_topic_version: u64,
    },
    ExpertAnswerWithdrawn {
        request_id: Uuid,
        topic_id: Uuid,
        requester_id: Uuid,
        responder_id: Uuid,
    },
    ExpertRequestWithdrawn {
        request_id: Uuid,
        topic_id: Uuid,
        requester_id: Uuid,
        recipient_id: Uuid,
    },
}

impl ExpertExchangeEvent {
    pub fn request_id(&self) -> Uuid {
        match self {
            Self::ExpertAnswerRecorded { request_id, .. }
            | Self::ExpertRequestDeclined { request_id, .. }
            | Self::ExpertAnswerWithdrawn { request_id, .. }
            | Self::ExpertRequestWithdrawn { request_id, .. } => *request_id,
        }
    }

    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ExpertAnswerRecorded { topic_id, .. }
            | Self::ExpertRequestDeclined { topic_id, .. }
            | Self::ExpertAnswerWithdrawn { topic_id, .. }
            | Self::ExpertRequestWithdrawn { topic_id, .. } => *topic_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpertExchangeError {
    /// Not a party that may act, the request was never sent, or the topic
    /// facts no longer allow it. Callers must not distinguish these.
    NotVisible,
    NotOpen,
    NotAnswered,
}

fn responder_may_act(
    state: &ExpertExchangeState,
    facts: &TopicAccessFacts,
    request: &ExchangeRequestFacts,
    request_id: Uuid,
    responder_id: Uuid,
) -> Result<(), ExpertExchangeError> {
    if !request.dispatched
        || request.request_id != request_id
        || request.topic_id != facts.topic_id
        || responder_id != request.recipient_id
        || !expert_request_visible(
            responder_id,
            facts,
            request.requester_id,
            request.recipient_id,
        )
    {
        return Err(ExpertExchangeError::NotVisible);
    }
    if state.status != ExpertExchangeStatus::Open {
        return Err(ExpertExchangeError::NotOpen);
    }
    Ok(())
}

pub fn decide_answer(
    state: &ExpertExchangeState,
    facts: &TopicAccessFacts,
    request: &ExchangeRequestFacts,
    command: AnswerExpertRequest,
) -> Result<Vec<ExpertExchangeEvent>, ExpertExchangeError> {
    responder_may_act(
        state,
        facts,
        request,
        command.request_id,
        command.responder_id,
    )?;
    Ok(vec![ExpertExchangeEvent::ExpertAnswerRecorded {
        request_id: request.request_id,
        topic_id: request.topic_id,
        requester_id: request.requester_id,
        responder_id: command.responder_id,
        answer: command.answer,
        context_topic_version: facts.version,
    }])
}

pub fn decide_decline(
    state: &ExpertExchangeState,
    facts: &TopicAccessFacts,
    request: &ExchangeRequestFacts,
    command: DeclineExpertRequest,
) -> Result<Vec<ExpertExchangeEvent>, ExpertExchangeError> {
    responder_may_act(
        state,
        facts,
        request,
        command.request_id,
        command.responder_id,
    )?;
    Ok(vec![ExpertExchangeEvent::ExpertRequestDeclined {
        request_id: request.request_id,
        topic_id: request.topic_id,
        requester_id: request.requester_id,
        responder_id: command.responder_id,
        note: command.note,
        context_topic_version: facts.version,
    }])
}

/// The responder may always take their own answer back while still a member;
/// losing relatedness alone does not stop that.
pub fn decide_withdraw_answer(
    state: &ExpertExchangeState,
    facts: &TopicAccessFacts,
    request: &ExchangeRequestFacts,
    command: WithdrawExpertAnswer,
) -> Result<Vec<ExpertExchangeEvent>, ExpertExchangeError> {
    if !request.dispatched
        || request.request_id != command.request_id
        || request.topic_id != facts.topic_id
        || command.responder_id != request.recipient_id
        || !facts.members.contains(&command.responder_id)
    {
        return Err(ExpertExchangeError::NotVisible);
    }
    if state.status != ExpertExchangeStatus::Answered
        || state.responder_id != Some(command.responder_id)
    {
        return Err(ExpertExchangeError::NotAnswered);
    }
    Ok(vec![ExpertExchangeEvent::ExpertAnswerWithdrawn {
        request_id: request.request_id,
        topic_id: request.topic_id,
        requester_id: request.requester_id,
        responder_id: command.responder_id,
    }])
}

/// The requester may withdraw only a sent request that has no response yet.
pub fn decide_withdraw_request(
    state: &ExpertExchangeState,
    facts: &TopicAccessFacts,
    request: &ExchangeRequestFacts,
    command: WithdrawExpertRequest,
) -> Result<Vec<ExpertExchangeEvent>, ExpertExchangeError> {
    if !request.dispatched
        || request.request_id != command.request_id
        || request.topic_id != facts.topic_id
        || command.requester_id != request.requester_id
        || !facts.members.contains(&command.requester_id)
    {
        return Err(ExpertExchangeError::NotVisible);
    }
    if state.status != ExpertExchangeStatus::Open {
        return Err(ExpertExchangeError::NotOpen);
    }
    Ok(vec![ExpertExchangeEvent::ExpertRequestWithdrawn {
        request_id: request.request_id,
        topic_id: request.topic_id,
        requester_id: request.requester_id,
        recipient_id: request.recipient_id,
    }])
}

/// Fold one recorded event. An event that does not fit the lifecycle is an
/// ordering violation of the stored stream (`NotOpen`/`NotAnswered`).
pub fn evolve(
    state: &mut ExpertExchangeState,
    event: &ExpertExchangeEvent,
) -> Result<(), ExpertExchangeError> {
    match event {
        ExpertExchangeEvent::ExpertAnswerRecorded { responder_id, .. } => {
            require_open(state)?;
            state.status = ExpertExchangeStatus::Answered;
            state.responder_id = Some(*responder_id);
        }
        ExpertExchangeEvent::ExpertRequestDeclined { responder_id, .. } => {
            require_open(state)?;
            state.status = ExpertExchangeStatus::Declined;
            state.responder_id = Some(*responder_id);
        }
        ExpertExchangeEvent::ExpertAnswerWithdrawn { responder_id, .. } => {
            if state.status != ExpertExchangeStatus::Answered
                || state.responder_id != Some(*responder_id)
            {
                return Err(ExpertExchangeError::NotAnswered);
            }
            state.status = ExpertExchangeStatus::AnswerWithdrawn;
        }
        ExpertExchangeEvent::ExpertRequestWithdrawn { .. } => {
            require_open(state)?;
            state.status = ExpertExchangeStatus::RequestWithdrawn;
        }
    }
    Ok(())
}

fn require_open(state: &ExpertExchangeState) -> Result<(), ExpertExchangeError> {
    if state.status == ExpertExchangeStatus::Open {
        Ok(())
    } else {
        Err(ExpertExchangeError::NotOpen)
    }
}

impl CanonicalEncode for ExpertExchangeEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ExpertAnswerRecorded {
                request_id,
                topic_id,
                requester_id,
                responder_id,
                answer,
                context_topic_version,
            } => {
                enc.begin_map();
                enc.field("answer", answer);
                enc.field("context_topic_version", context_topic_version);
                enc.field("event_type", "ExpertAnswerRecorded");
                enc.field("request_id", request_id);
                enc.field("requester_id", requester_id);
                enc.field("responder_id", responder_id);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::ExpertRequestDeclined {
                request_id,
                topic_id,
                requester_id,
                responder_id,
                note,
                context_topic_version,
            } => {
                enc.begin_map();
                enc.field("context_topic_version", context_topic_version);
                enc.field("event_type", "ExpertRequestDeclined");
                enc.field("note", note);
                enc.field("request_id", request_id);
                enc.field("requester_id", requester_id);
                enc.field("responder_id", responder_id);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::ExpertAnswerWithdrawn {
                request_id,
                topic_id,
                requester_id,
                responder_id,
            } => {
                enc.begin_map();
                enc.field("event_type", "ExpertAnswerWithdrawn");
                enc.field("request_id", request_id);
                enc.field("requester_id", requester_id);
                enc.field("responder_id", responder_id);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::ExpertRequestWithdrawn {
                request_id,
                topic_id,
                requester_id,
                recipient_id,
            } => {
                enc.begin_map();
                enc.field("event_type", "ExpertRequestWithdrawn");
                enc.field("recipient_id", recipient_id);
                enc.field("request_id", request_id);
                enc.field("requester_id", requester_id);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
        }
    }
}
