// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Private AI-session aggregate and its ledger vocabulary.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::hashchain::EventId;
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::claim::MaterialCitation;
use crate::topic::ContentRef;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordInsight {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub insight_id: Uuid,
    pub body: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeSummary {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub summary_id: Uuid,
    pub turns: Vec<ContentRef>,
    pub materials: Vec<MaterialCitation>,
    pub generation: AskQuestion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiSession {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub question_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskQuestion {
    pub session_id: Uuid,
    pub owner_id: Uuid,
    pub question: ContentRef,
    pub answer: ContentRef,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    pub model_id: String,
    pub assembly_version: String,
    pub authorization_position: i64,
    pub excluded_count: u32,
    pub excluded_reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaiseQuestionLimit {
    pub session_id: Uuid,
    pub new_limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeAiSession {
    pub session_id: Uuid,
    pub owner_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiSessionEvent {
    InsightRecorded {
        session_id: Uuid,
        owner_id: Uuid,
        insight_id: Uuid,
        body: ContentRef,
    },
    SummaryComposed {
        session_id: Uuid,
        owner_id: Uuid,
        summary_id: Uuid,
        turns: Vec<ContentRef>,
        materials: Vec<MaterialCitation>,
        output: ContentRef,
    },
    SessionOpened {
        session_id: Uuid,
        topic_id: Uuid,
        owner_id: Uuid,
        title: ContentRef,
        purpose: ContentRef,
        question_limit: u32,
    },
    QuestionAnswered {
        session_id: Uuid,
        owner_id: Uuid,
        question: ContentRef,
        answer: ContentRef,
    },
    EvidenceUsed {
        output_id: ContentRef,
        purpose: String,
        recipient_id: Uuid,
        model_id: String,
        assembly_version: String,
        used_content: Vec<ContentRef>,
        used_event_ids: Vec<EventId>,
        authorization_position: i64,
        excluded_count: u32,
        excluded_reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        facilitation_mode: Option<String>,
    },
    QuestionBudgetDebited {
        session_id: Uuid,
        used: u32,
    },
    QuestionBudgetExhausted {
        session_id: Uuid,
    },
    QuestionLimitRaised {
        session_id: Uuid,
        new_limit: u32,
    },
    AiSessionResumed {
        session_id: Uuid,
        owner_id: Uuid,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSessionState {
    pub session_id: Uuid,
    pub topic_id: Uuid,
    pub owner_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub question_limit: u32,
    pub questions_used: u32,
    pub exhausted: bool,
    pub resumed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSessionError {
    InvalidLimit,
    OwnerMismatch,
    BudgetExhausted,
    InvalidIncrease,
    SessionMissing,
}

pub fn initial_state() -> Option<AiSessionState> {
    None
}

pub fn decide_open(command: OpenAiSession) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.question_limit == 0 {
        return Err(AiSessionError::InvalidLimit);
    }
    Ok(vec![AiSessionEvent::SessionOpened {
        session_id: command.session_id,
        topic_id: command.topic_id,
        owner_id: command.owner_id,
        title: command.title,
        purpose: command.purpose,
        question_limit: command.question_limit,
    }])
}

pub fn decide_ask(
    state: &AiSessionState,
    command: AskQuestion,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if state.owner_id != command.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if state.questions_used >= state.question_limit || (state.exhausted && !state.resumed) {
        return Err(AiSessionError::BudgetExhausted);
    }
    let used = state.questions_used + 1;
    let mut events = vec![
        AiSessionEvent::QuestionAnswered {
            session_id: state.session_id,
            owner_id: state.owner_id,
            question: command.question.clone(),
            answer: command.answer.clone(),
        },
        AiSessionEvent::EvidenceUsed {
            output_id: command.answer,
            purpose: "private-question".to_owned(),
            recipient_id: state.owner_id,
            model_id: command.model_id,
            assembly_version: command.assembly_version,
            used_content: command.used_content,
            used_event_ids: command.used_event_ids,
            authorization_position: command.authorization_position,
            excluded_count: command.excluded_count,
            excluded_reason: command.excluded_reason,
            facilitation_mode: command.facilitation_mode,
        },
        AiSessionEvent::QuestionBudgetDebited {
            session_id: state.session_id,
            used,
        },
    ];
    if used == state.question_limit {
        events.push(AiSessionEvent::QuestionBudgetExhausted {
            session_id: state.session_id,
        });
    }
    Ok(events)
}

pub fn decide_record_insight(
    state: &AiSessionState,
    command: RecordInsight,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    Ok(vec![AiSessionEvent::InsightRecorded {
        session_id: state.session_id,
        owner_id: state.owner_id,
        insight_id: command.insight_id,
        body: command.body,
    }])
}

pub fn decide_compose_summary(
    state: &AiSessionState,
    command: ComposeSummary,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if command.owner_id != state.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    let output = command.generation.answer.clone();
    let mut generation = command.generation;
    generation.facilitation_mode = None;
    let mut events = decide_ask(state, generation)?;
    events[0] = AiSessionEvent::SummaryComposed {
        session_id: state.session_id,
        owner_id: state.owner_id,
        summary_id: command.summary_id,
        turns: command.turns,
        materials: command.materials,
        output,
    };
    if let AiSessionEvent::EvidenceUsed { purpose, .. } = &mut events[1] {
        *purpose = "share-summary".to_owned();
    }
    Ok(events)
}

pub fn decide_raise_limit(
    state: &AiSessionState,
    command: RaiseQuestionLimit,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if command.new_limit <= state.questions_used || command.new_limit <= state.question_limit {
        return Err(AiSessionError::InvalidIncrease);
    }
    Ok(vec![AiSessionEvent::QuestionLimitRaised {
        session_id: state.session_id,
        new_limit: command.new_limit,
    }])
}

pub fn decide_resume(
    state: &AiSessionState,
    command: ResumeAiSession,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    if state.owner_id != command.owner_id {
        return Err(AiSessionError::OwnerMismatch);
    }
    if command.session_id != state.session_id {
        return Err(AiSessionError::SessionMissing);
    }
    if state.questions_used >= state.question_limit {
        return Err(AiSessionError::BudgetExhausted);
    }
    Ok(vec![AiSessionEvent::AiSessionResumed {
        session_id: state.session_id,
        owner_id: state.owner_id,
    }])
}

pub fn evolve(state: &mut Option<AiSessionState>, event: &AiSessionEvent) {
    match event {
        AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id,
            title,
            purpose,
            question_limit,
        } => {
            *state = Some(AiSessionState {
                session_id: *session_id,
                topic_id: *topic_id,
                owner_id: *owner_id,
                title: title.clone(),
                purpose: purpose.clone(),
                question_limit: *question_limit,
                questions_used: 0,
                exhausted: false,
                resumed: false,
            })
        }
        AiSessionEvent::QuestionBudgetDebited { used, .. } => {
            if let Some(value) = state {
                value.questions_used = *used;
                value.resumed = false;
            }
        }
        AiSessionEvent::QuestionBudgetExhausted { .. } => {
            if let Some(value) = state {
                value.exhausted = true;
                value.resumed = false;
            }
        }
        AiSessionEvent::QuestionLimitRaised { new_limit, .. } => {
            if let Some(value) = state {
                value.question_limit = *new_limit;
            }
        }
        AiSessionEvent::AiSessionResumed { .. } => {
            if let Some(value) = state {
                value.exhausted = false;
                value.resumed = true;
            }
        }
        AiSessionEvent::QuestionAnswered { .. }
        | AiSessionEvent::InsightRecorded { .. }
        | AiSessionEvent::SummaryComposed { .. }
        | AiSessionEvent::EvidenceUsed { .. } => {}
    }
}

impl CanonicalEncode for AiSessionEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::InsightRecorded {
                session_id,
                owner_id,
                insight_id,
                body,
            } => {
                enc.begin_map();
                enc.field("body", body);
                enc.field("event_type", "InsightRecorded");
                enc.field("insight_id", insight_id);
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::SummaryComposed {
                session_id,
                owner_id,
                summary_id,
                turns,
                materials,
                output,
            } => {
                enc.begin_map();
                enc.field("event_type", "SummaryComposed");
                enc.field("materials", materials);
                enc.field("output", output);
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.field("summary_id", summary_id);
                enc.field("turns", turns);
                enc.finish_map();
            }
            Self::SessionOpened {
                session_id,
                topic_id,
                owner_id,
                title,
                purpose,
                question_limit,
            } => {
                enc.begin_map();
                enc.field("event_type", "SessionOpened");
                enc.field("owner_id", owner_id);
                enc.field("purpose", purpose);
                enc.field("question_limit", question_limit);
                enc.field("session_id", session_id);
                enc.field("title", title);
                enc.field("topic_id", topic_id);
                enc.finish_map();
            }
            Self::QuestionAnswered {
                session_id,
                owner_id,
                question,
                answer,
            } => {
                enc.begin_map();
                enc.field("answer", answer);
                enc.field("event_type", "QuestionAnswered");
                enc.field("owner_id", owner_id);
                enc.field("question", question);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::EvidenceUsed {
                output_id,
                purpose,
                recipient_id,
                model_id,
                assembly_version,
                used_content,
                used_event_ids,
                authorization_position,
                excluded_count,
                excluded_reason,
                facilitation_mode,
            } => {
                enc.begin_map();
                enc.field("assembly_version", assembly_version);
                enc.field("authorization_position", authorization_position);
                enc.field("event_type", "EvidenceUsed");
                enc.field("excluded_count", excluded_count);
                enc.field("excluded_reason", excluded_reason);
                enc.field("facilitation_mode", facilitation_mode);
                enc.field("model_id", model_id);
                enc.field("output_id", output_id);
                enc.field("purpose", purpose);
                enc.field("recipient_id", recipient_id);
                enc.field("used_content", used_content);
                enc.field("used_event_ids", used_event_ids);
                enc.finish_map();
            }
            Self::QuestionBudgetDebited { session_id, used } => {
                enc.begin_map();
                enc.field("event_type", "QuestionBudgetDebited");
                enc.field("session_id", session_id);
                enc.field("used", used);
                enc.finish_map();
            }
            Self::QuestionBudgetExhausted { session_id } => {
                enc.begin_map();
                enc.field("event_type", "QuestionBudgetExhausted");
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::QuestionLimitRaised {
                session_id,
                new_limit,
            } => {
                enc.begin_map();
                enc.field("event_type", "QuestionLimitRaised");
                enc.field("new_limit", new_limit);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
            Self::AiSessionResumed {
                session_id,
                owner_id,
            } => {
                enc.begin_map();
                enc.field("event_type", "AiSessionResumed");
                enc.field("owner_id", owner_id);
                enc.field("session_id", session_id);
                enc.finish_map();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(limit: u32) -> AiSessionState {
        AiSessionState {
            session_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            owner_id: Uuid::from_u128(3),
            title: ContentRef {
                content_id: Uuid::from_u128(4),
                version: 1,
            },
            purpose: ContentRef {
                content_id: Uuid::from_u128(5),
                version: 1,
            },
            question_limit: limit,
            questions_used: 0,
            exhausted: false,
            resumed: false,
        }
    }
    #[test]
    fn commands_fail_closed_for_budget_and_wrong_owner() {
        let initial = state(1);
        let question = AskQuestion {
            session_id: initial.session_id,
            owner_id: initial.owner_id,
            question: initial.title.clone(),
            answer: initial.purpose.clone(),
            used_content: vec![initial.title.clone()],
            used_event_ids: vec![],
            model_id: "model".into(),
            assembly_version: "thin-v1".into(),
            authorization_position: 42,
            excluded_count: 0,
            excluded_reason: "none".into(),
            facilitation_mode: None,
        };
        let events = decide_ask(&initial, question.clone()).unwrap_or_default();
        assert!(matches!(
            events.last(),
            Some(AiSessionEvent::QuestionBudgetExhausted { .. })
        ));
        let mut folded = Some(initial);
        for event in &events {
            evolve(&mut folded, event);
        }
        let exhausted = folded.unwrap_or_else(|| state(1));
        assert_eq!(
            decide_ask(&exhausted, question.clone()),
            Err(AiSessionError::BudgetExhausted)
        );
        let raised = decide_raise_limit(
            &exhausted,
            RaiseQuestionLimit {
                session_id: exhausted.session_id,
                new_limit: 2,
            },
        )
        .unwrap_or_default();
        let mut after_raise = Some(exhausted.clone());
        for event in &raised {
            evolve(&mut after_raise, event);
        }
        let raised_state = after_raise.unwrap_or_else(|| exhausted.clone());
        assert!(matches!(
            decide_resume(
                &raised_state,
                ResumeAiSession {
                    session_id: raised_state.session_id,
                    owner_id: Uuid::from_u128(9)
                }
            ),
            Err(AiSessionError::OwnerMismatch)
        ));
        let resumed = decide_resume(
            &raised_state,
            ResumeAiSession {
                session_id: raised_state.session_id,
                owner_id: raised_state.owner_id,
            },
        )
        .unwrap_or_default();
        let mut active = Some(raised_state.clone());
        for event in &resumed {
            evolve(&mut active, event);
        }
        assert!(decide_ask(active.as_ref().unwrap_or(&state(1)), question).is_ok());
    }
}
