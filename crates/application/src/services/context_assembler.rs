// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Product-owned, deliberately thin prompt assembly for private AI sessions.

use crate::{AiSessionView, ContentRef, EventId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledContext {
    pub prompt: String,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    pub excluded_count: u32,
    pub excluded_reason: String,
}

pub struct ContextAssembler;

impl ContextAssembler {
    pub fn private_question(
        session: &AiSessionView,
        title: &str,
        purpose: &str,
        question: &str,
        question_ref: ContentRef,
        question_event_id: EventId,
    ) -> AssembledContext {
        let mut used_content = Vec::with_capacity(3 + session.turns.len() * 2);
        used_content.push(session.state.title.clone());
        used_content.push(session.state.purpose.clone());
        used_content.push(question_ref);
        let mut used_event_ids = Vec::with_capacity(1 + session.turns.len());
        used_event_ids.push(question_event_id);
        let mut conversation = String::with_capacity(
            session
                .turns
                .iter()
                .map(|turn| turn.question.len() + turn.answer.len() + 24)
                .sum(),
        );
        for turn in &session.turns {
            used_content.push(turn.question_ref.clone());
            used_content.push(turn.answer_ref.clone());
            used_event_ids.push(turn.event_id);
            conversation.push_str("질문: ");
            conversation.push_str(&turn.question);
            conversation.push_str("\n답변: ");
            conversation.push_str(&turn.answer);
            conversation.push('\n');
        }
        let prompt = format!("사안 제목: {title}\n사안 목적: {purpose}\n\n사용자 질문: {question}\n\n이전 대화:\n{conversation}");
        AssembledContext {
            prompt,
            used_content,
            used_event_ids,
            excluded_count: 0,
            excluded_reason: "none".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AiSessionState, SessionTurn, Uuid};

    fn reference(id: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(id),
            version: 1,
        }
    }

    #[test]
    fn follow_up_preserves_prior_turn_order_and_complete_input_lineage() {
        let session = AiSessionView {
            state: AiSessionState {
                session_id: Uuid::from_u128(100),
                topic_id: Uuid::from_u128(101),
                owner_id: Uuid::from_u128(102),
                title: reference(1),
                purpose: reference(2),
                question_limit: 10,
                questions_used: 2,
                exhausted: false,
                resumed: false,
            },
            version: 7,
            authorization_position: 50,
            turns: vec![
                SessionTurn {
                    question: "first private question".into(),
                    answer: "first private answer".into(),
                    question_ref: reference(3),
                    answer_ref: reference(4),
                    event_id: 11,
                },
                SessionTurn {
                    question: "second private question".into(),
                    answer: "second private answer".into(),
                    question_ref: reference(5),
                    answer_ref: reference(6),
                    event_id: 12,
                },
            ],
        };
        let assembled = ContextAssembler::private_question(
            &session,
            "private topic title",
            "private topic purpose",
            "current follow-up question",
            reference(7),
            22,
        );
        for input in [
            "private topic title",
            "private topic purpose",
            "current follow-up question",
        ] {
            assert!(assembled.prompt.contains(input));
        }
        let positions: Vec<_> = [
            "first private question",
            "first private answer",
            "second private question",
            "second private answer",
        ]
        .iter()
        .map(|input| assembled.prompt.find(input).expect("prior input retained"))
        .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

        let mut content = assembled.used_content;
        content.sort_by_key(|reference| reference.content_id);
        assert_eq!(content, (1..=7).map(reference).collect::<Vec<_>>());
        let mut events = assembled.used_event_ids;
        events.sort_unstable();
        assert_eq!(events, vec![11, 12, 22]);
    }
}
