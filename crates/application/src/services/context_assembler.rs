// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Product-owned, deliberately thin prompt assembly for private AI sessions.

use crate::{AiSessionView, ContentRef, EventId, EvidenceFilterResult};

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
        evidence: EvidenceFilterResult,
    ) -> AssembledContext {
        let used_content = evidence
            .allowed
            .iter()
            .map(|candidate| candidate.reference.clone())
            .collect::<Vec<_>>();
        let mut used_event_ids = Vec::with_capacity(evidence.allowed.len());
        for event_id in evidence
            .allowed
            .iter()
            .filter_map(|candidate| candidate.event_id)
        {
            if !used_event_ids.contains(&event_id) {
                used_event_ids.push(event_id);
            }
        }
        let mut conversation = String::with_capacity(
            session
                .turns
                .iter()
                .map(|turn| turn.question.len() + turn.answer.len() + 24)
                .sum(),
        );
        for turn in &session.turns {
            let question_allowed = evidence
                .allowed
                .iter()
                .any(|candidate| candidate.reference == turn.question_ref);
            let answer_allowed = evidence
                .allowed
                .iter()
                .any(|candidate| candidate.reference == turn.answer_ref);
            if question_allowed && answer_allowed {
                conversation.push_str("질문: ");
                conversation.push_str(&turn.question);
                conversation.push_str("\n답변: ");
                conversation.push_str(&turn.answer);
                conversation.push('\n');
            }
        }
        let prompt = format!("사안 제목: {title}\n사안 목적: {purpose}\n\n사용자 질문: {question}\n\n이전 대화:\n{conversation}");
        AssembledContext {
            prompt,
            used_content,
            used_event_ids,
            excluded_count: evidence.excluded_count,
            excluded_reason: evidence.excluded_reason,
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
            authorization_position: ideapot_kernel::LedgerPosition(50),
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
        let evidence = EvidenceFilterResult {
            allowed: vec![
                (session.state.title.clone(), None, None),
                (session.state.purpose.clone(), None, None),
                (reference(3), Some(session.state.owner_id), Some(11)),
                (reference(4), Some(session.state.owner_id), Some(11)),
                (reference(5), Some(session.state.owner_id), Some(12)),
                (reference(6), Some(session.state.owner_id), Some(12)),
                (reference(7), Some(session.state.owner_id), Some(22)),
            ]
            .into_iter()
            .map(
                |(reference, private_owner, event_id)| crate::EvidenceCandidate {
                    reference,
                    topic_id: session.state.topic_id,
                    private_owner,
                    event_id,
                },
            )
            .collect(),
            excluded_count: 0,
            excluded_reason: "none".to_owned(),
            authorization_position: ideapot_kernel::LedgerPosition(50),
        };
        let assembled = ContextAssembler::private_question(
            &session,
            "private topic title",
            "private topic purpose",
            "current follow-up question",
            evidence,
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

    #[test]
    fn excluded_candidates_never_enter_prompt_or_used_lineage() {
        let session = AiSessionView {
            state: AiSessionState {
                session_id: Uuid::from_u128(100),
                topic_id: Uuid::from_u128(101),
                owner_id: Uuid::from_u128(102),
                title: reference(1),
                purpose: reference(2),
                question_limit: 2,
                questions_used: 0,
                exhausted: false,
                resumed: false,
            },
            version: 1,
            authorization_position: ideapot_kernel::LedgerPosition(50),
            turns: vec![],
        };
        let excluded = reference(99);
        let assembled = ContextAssembler::private_question(
            &session,
            "title",
            "purpose",
            "question",
            EvidenceFilterResult {
                allowed: vec![],
                excluded_count: 1,
                excluded_reason: "topic_access".into(),
                authorization_position: ideapot_kernel::LedgerPosition(50),
            },
        );
        assert!(!assembled.prompt.contains(&excluded.content_id.to_string()));
        assert!(!assembled.used_content.contains(&excluded));
        assert!(assembled.used_event_ids.is_empty());
        assert_eq!(assembled.excluded_count, 1);
        assert_eq!(assembled.excluded_reason, "topic_access");
    }
}
