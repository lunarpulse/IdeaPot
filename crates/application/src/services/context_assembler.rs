// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Product-owned private-question assembly, authorization and input budgeting.

use crate::{
    AiSessionView, ContentRef, DataProcessingApproved, DomainEvent, EpistemicState, EventId,
    EvidenceCandidate, EvidenceFilterResult, MissingPerspective, ModelAnswer, PartialPerspective,
    PerspectiveKind, PerspectiveTarget, RelationKind, WorkbenchSnapshot,
};

pub const PRIVATE_QUESTION_ASSEMBLY_VERSION: &str = "private-question-v2";

pub(crate) struct PerspectiveRecord {
    pub missing: MissingPerspective,
    pub candidates: Vec<EvidenceCandidate>,
    label: &'static str,
    details: [Option<&'static str>; 2],
}

impl PerspectiveRecord {
    fn render(&self, bodies: &[String]) -> String {
        match self.missing.target {
            PerspectiveTarget::Disputes { .. } => format!(
                "[미해결 이견] \"{}\" 이(가) \"{}\" 에 반론한다 (미해결)\n",
                bodies[0], bodies[1]
            ),
            PerspectiveTarget::Invariant { .. } => format!(
                "[조건 · 제안된 불변 조건] {} / 출처: {} / 적용 범위: {}\n",
                bodies[0], bodies[1], bodies[2]
            ),
            PerspectiveTarget::Claim { .. } => {
                let mut block = format!("[{}] {}", self.label, bodies[0]);
                for (label, body) in self.details.iter().flatten().zip(bodies.iter().skip(1)) {
                    block.push_str(label);
                    block.push_str(body);
                }
                block.push('\n');
                block
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledContext {
    pub prompt: String,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    pub excluded_count: u32,
    pub excluded_reason: String,
    pub partial_perspective: PartialPerspective,
}

pub struct ContextAssembler;
impl ContextAssembler {
    /// Candidates retain creation order, while references reflect the current fold.
    pub(crate) fn perspectives(snapshot: &WorkbenchSnapshot) -> Vec<PerspectiveRecord> {
        let fold = super::workbench::Fold::from_snapshot(snapshot);
        let mut records = Vec::new();
        for recorded in &snapshot.events {
            let record = match &recorded.event {
                DomainEvent::ClaimRecorded(created) => {
                    let Some(claim) = fold.claims.get(&created.claim_id) else {
                        continue;
                    };
                    let claim = &claim.current;
                    let (kind, label) = match claim.state {
                        EpistemicState::ConditionalAssumption => {
                            (PerspectiveKind::Condition, "조건 · 조건부 가정")
                        }
                        EpistemicState::IfPremise => (
                            PerspectiveKind::Condition,
                            "조건 · if 전제, 참으로 채택하지 않음",
                        ),
                        EpistemicState::Uncertainty => (PerspectiveKind::Uncertainty, "불확실성"),
                        EpistemicState::VerifiedFact => continue,
                    };
                    let event_id = snapshot
                        .events
                        .iter()
                        .rev()
                        .find(|event| match &event.event {
                            DomainEvent::ClaimReviewed(review) => review.claim_id == claim.claim_id,
                            DomainEvent::ClaimRecorded(original) => {
                                original.claim_id == claim.claim_id
                            }
                            _ => false,
                        })
                        .map(|event| event.header.event_id);
                    let refs = std::iter::once(claim.body.clone())
                        .chain(claim.condition.clone())
                        .chain(claim.scope.clone());
                    PerspectiveRecord {
                        missing: MissingPerspective {
                            kind,
                            target: PerspectiveTarget::Claim { id: claim.claim_id },
                        },
                        candidates: refs
                            .map(|reference| EvidenceCandidate {
                                reference,
                                topic_id: claim.topic_id,
                                private_owner: None,
                                event_id,
                            })
                            .collect(),
                        label,
                        details: [
                            claim.condition.as_ref().map(|_| " / 확인 조건: "),
                            claim.scope.as_ref().map(|_| " / 유효 범위: "),
                        ],
                    }
                }
                DomainEvent::TopicInvariantProposed(created) => {
                    let Some(invariant) = fold.invariants.get(&created.invariant_id) else {
                        continue;
                    };
                    let event_id = snapshot
                        .events
                        .iter()
                        .rev()
                        .find(|event| match &event.event {
                            DomainEvent::TopicInvariantRevised(revision) => {
                                revision.invariant_id == created.invariant_id
                            }
                            DomainEvent::TopicInvariantProposed(original) => {
                                original.invariant_id == created.invariant_id
                            }
                            _ => false,
                        })
                        .map(|event| event.header.event_id);
                    PerspectiveRecord {
                        missing: MissingPerspective {
                            kind: PerspectiveKind::Condition,
                            target: PerspectiveTarget::Invariant {
                                id: created.invariant_id,
                            },
                        },
                        candidates: [
                            &invariant.statement,
                            &invariant.source,
                            &invariant.applicability,
                        ]
                        .into_iter()
                        .map(|reference| EvidenceCandidate {
                            reference: reference.clone(),
                            topic_id: created.topic_id,
                            private_owner: None,
                            event_id,
                        })
                        .collect(),
                        label: "조건 · 제안된 불변 조건",
                        details: [None; 2],
                    }
                }
                DomainEvent::ClaimRelated(relation) if relation.kind == RelationKind::Disputes => {
                    let (Some(from), Some(to)) = (
                        fold.claims.get(&relation.claim_id),
                        fold.claims.get(&relation.related_claim_id),
                    ) else {
                        continue;
                    };
                    PerspectiveRecord {
                        missing: MissingPerspective {
                            kind: PerspectiveKind::UnresolvedDissent,
                            target: PerspectiveTarget::Disputes {
                                from: relation.claim_id,
                                to: relation.related_claim_id,
                            },
                        },
                        candidates: [&from.current, &to.current]
                            .into_iter()
                            .map(|claim| EvidenceCandidate {
                                reference: claim.body.clone(),
                                topic_id: claim.topic_id,
                                private_owner: None,
                                event_id: Some(recorded.header.event_id),
                            })
                            .collect(),
                        label: "미해결 이견",
                        details: [None; 2],
                    }
                }
                _ => continue,
            };
            // No inferred scope: each reference carries its actual topic through AD-8 and AD-11.
            records.push(record);
        }
        records
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn private_question(
        session: &AiSessionView,
        title: &str,
        purpose: &str,
        question: &str,
        evidence: EvidenceFilterResult,
        fixed: &[ContentRef],
        perspectives: Vec<(PerspectiveRecord, Vec<String>)>,
        input_budget: u32,
        approval: &DataProcessingApproved,
        model_id: &str,
    ) -> Result<AssembledContext, super::ai_session::AiSessionCommandError> {
        if evidence
            .allowed
            .iter()
            .any(|candidate| !approval.permits("openai", model_id, "demo", candidate.topic_id))
        {
            return Err(super::ai_session::AiSessionCommandError::Denied);
        }
        let mut result = AssembledContext {
            prompt: format!("사안 제목: {title}\n사안 목적: {purpose}\n\n사용자 질문: {question}\n\n관점 기록:\n"),
            used_content: Vec::new(), used_event_ids: Vec::new(),
            excluded_count: evidence.excluded_count, excluded_reason: evidence.excluded_reason.clone(),
            partial_perspective: PartialPerspective { input_budget: Some(input_budget), missing: Vec::new() },
        };
        let include =
            |reference: &ContentRef, event_id: Option<EventId>, result: &mut AssembledContext| {
                if !result.used_content.contains(reference) {
                    result.used_content.push(reference.clone());
                }
                if let Some(event) = event_id {
                    if !result.used_event_ids.contains(&event) {
                        result.used_event_ids.push(event);
                    }
                }
            };
        for reference in fixed {
            if let Some(candidate) = evidence
                .allowed
                .iter()
                .find(|candidate| candidate.reference == *reference)
            {
                include(reference, candidate.event_id, &mut result);
            }
        }
        let mut remaining = input_budget as usize;
        for (record, bodies) in perspectives {
            let block = record.render(&bodies);
            let cost = block.chars().count();
            if cost > remaining {
                result.partial_perspective.missing.push(record.missing);
                continue;
            }
            remaining -= cost;
            result.prompt.push_str(&block);
            for candidate in &record.candidates {
                include(&candidate.reference, candidate.event_id, &mut result);
            }
        }
        let mut turns = Vec::new();
        for turn in session.turns.iter().rev() {
            if ![&turn.question_ref, &turn.answer_ref]
                .iter()
                .all(|reference| {
                    evidence
                        .allowed
                        .iter()
                        .any(|candidate| candidate.reference == **reference)
                })
            {
                continue;
            }
            let answer: ModelAnswer = serde_json::from_str(&turn.answer)
                .map_err(|_| super::ai_session::AiSessionCommandError::Storage)?;
            let answer = answer
                .evidence
                .into_iter()
                .chain(answer.hypotheses)
                .chain(answer.unknowns)
                .chain(
                    answer
                        .follow_up
                        .map(|follow_up| format!("{} ({})", follow_up.question, follow_up.reason)),
                )
                .collect::<Vec<_>>()
                .join("\n");
            let block = format!("질문: {}\n답변: {}\n", turn.question, answer);
            let cost = block.chars().count();
            if cost > remaining {
                break;
            }
            remaining -= cost;
            include(&turn.question_ref, Some(turn.event_id), &mut result);
            include(&turn.answer_ref, Some(turn.event_id), &mut result);
            turns.push(block);
        }
        result.prompt.push_str("\n이전 대화:\n");
        for block in turns.iter().rev() {
            result.prompt.push_str(block);
        }
        if !result.partial_perspective.missing.is_empty() {
            let counts = [
                PerspectiveKind::UnresolvedDissent,
                PerspectiveKind::Condition,
                PerspectiveKind::Uncertainty,
            ]
            .map(|kind| {
                result
                    .partial_perspective
                    .missing
                    .iter()
                    .filter(|record| record.kind == kind)
                    .count()
            });
            result.prompt.push_str(&format!("\n일부 관점이 빠짐: 입력 예산 때문에 미해결 이견 {}개, 조건 {}개, 불확실성 {}개를 넣지 못했다. 전체 분석처럼 답하지 말 것.\n", counts[0], counts[1], counts[2]));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AiSessionState, LedgerPosition, SessionTurn, Uuid};

    fn reference(id: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(id),
            version: 1,
        }
    }
    fn session() -> AiSessionView {
        AiSessionView {
            state: AiSessionState {
                session_id: Uuid::from_u128(100),
                topic_id: Uuid::from_u128(101),
                owner_id: Uuid::from_u128(102),
                title: reference(1),
                purpose: reference(2),
                question_limit: 10,
                questions_used: 0,
                exhausted: false,
                resumed: false,
            },
            version: 1,
            authorization_position: LedgerPosition(1),
            turns: Vec::new(),
        }
    }
    fn approval() -> DataProcessingApproved {
        DataProcessingApproved {
            provider: "openai".into(),
            model_id: "model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            approver_id: Uuid::from_u128(102),
            approved_topic_ids: vec![Uuid::from_u128(101)],
        }
    }
    fn candidate(id: u128) -> EvidenceCandidate {
        EvidenceCandidate {
            reference: reference(id),
            topic_id: Uuid::from_u128(101),
            private_owner: None,
            event_id: Some(id as EventId),
        }
    }
    fn record(id: u128, kind: PerspectiveKind, body: &str) -> (PerspectiveRecord, Vec<String>) {
        (
            PerspectiveRecord {
                missing: MissingPerspective {
                    kind,
                    target: PerspectiveTarget::Claim {
                        id: Uuid::from_u128(id),
                    },
                },
                candidates: vec![candidate(id)],
                label: "불확실성",
                details: [None; 2],
            },
            vec![body.into()],
        )
    }
    fn assemble(
        session: &AiSessionView,
        records: Vec<(PerspectiveRecord, Vec<String>)>,
        budget: u32,
    ) -> AssembledContext {
        let allowed = [candidate(1), candidate(2), candidate(3)]
            .into_iter()
            .chain(
                records
                    .iter()
                    .flat_map(|(record, _)| record.candidates.clone()),
            )
            .chain(session.turns.iter().flat_map(|turn| {
                [
                    EvidenceCandidate {
                        reference: turn.question_ref.clone(),
                        topic_id: session.state.topic_id,
                        private_owner: Some(session.state.owner_id),
                        event_id: Some(turn.event_id),
                    },
                    EvidenceCandidate {
                        reference: turn.answer_ref.clone(),
                        topic_id: session.state.topic_id,
                        private_owner: Some(session.state.owner_id),
                        event_id: Some(turn.event_id),
                    },
                ]
            }))
            .collect();
        ContextAssembler::private_question(
            session,
            "title",
            "purpose",
            "question",
            EvidenceFilterResult {
                allowed,
                excluded_count: 2,
                excluded_reason: "private_owner".into(),
                authorization_position: LedgerPosition(1),
            },
            &[reference(1), reference(2), reference(3)],
            records,
            budget,
            &approval(),
            "model",
        )
        .unwrap()
    }
    #[test]
    fn scalar_budget_first_fit_preserves_only_actual_input_lineage() {
        let short = record(5, PerspectiveKind::Condition, "한글😀");
        let budget = short.0.render(&short.1).chars().count() as u32;
        let context = assemble(
            &session(),
            vec![
                record(4, PerspectiveKind::Uncertainty, &"x".repeat(100)),
                short,
            ],
            budget,
        );
        assert_eq!(context.partial_perspective.input_budget, Some(budget));
        assert_eq!(context.partial_perspective.missing.len(), 1);
        assert_eq!(
            context.partial_perspective.missing[0].kind,
            PerspectiveKind::Uncertainty
        );
        assert!(context.prompt.contains("한글😀"));
        assert!(!context.used_content.contains(&reference(4)));
        assert!(!context.used_event_ids.contains(&4));
        assert!(context.used_event_ids.contains(&5));
        assert_eq!(context.excluded_count, 2);
        assert!(context.prompt.contains("전체 분석처럼 답하지 말 것"));
    }
    #[test]
    fn all_fit_has_no_missing_warning_and_empty_omissions() {
        let context = assemble(
            &session(),
            vec![record(4, PerspectiveKind::Uncertainty, "visible")],
            1000,
        );
        assert!(context.partial_perspective.missing.is_empty());
        assert!(!context.prompt.contains("일부 관점이 빠짐"));
        assert!(context.used_content.contains(&reference(4)));
    }
    fn turn(id: u128, question: &str) -> SessionTurn {
        SessionTurn {
            question: question.into(),
            answer: serde_json::json!({
                "evidence": ["answer"], "hypotheses": [], "unknowns": [], "follow_up": null
            })
            .to_string(),
            question_ref: reference(id),
            answer_ref: reference(id + 1),
            event_id: id as EventId,
        }
    }
    #[test]
    fn history_is_latest_contiguous_suffix_rendered_chronologically_not_json() {
        let mut session = session();
        session.turns = vec![
            turn(10, "old"),
            turn(12, &"huge".repeat(100)),
            turn(14, "new"),
            turn(16, "last"),
        ];
        let context = assemble(&session, Vec::new(), 100);
        assert!(context.prompt.contains("new"));
        assert!(context.prompt.contains("last"));
        assert!(context.prompt.find("new") < context.prompt.find("last"));
        assert!(!context.prompt.contains("old"));
        assert!(!context.prompt.contains("huge"));
        assert!(!context.prompt.contains("\"evidence\""));
        assert!(context.partial_perspective.missing.is_empty());
        assert!(!context.used_content.contains(&reference(10)));
    }
    #[test]
    fn unknown_processing_scope_fails_closed() {
        let mut foreign = candidate(5);
        foreign.topic_id = Uuid::from_u128(999);
        let result = ContextAssembler::private_question(
            &session(),
            "title",
            "purpose",
            "question",
            EvidenceFilterResult {
                allowed: vec![foreign],
                excluded_count: 0,
                excluded_reason: "none".into(),
                authorization_position: LedgerPosition(1),
            },
            &[],
            Vec::new(),
            100,
            &approval(),
            "model",
        );
        assert_eq!(
            result,
            Err(super::super::ai_session::AiSessionCommandError::Denied)
        );
    }
    #[test]
    fn old_answers_default_to_no_partial_perspective() {
        let answer: ModelAnswer = serde_json::from_str(&turn(10, "question").answer).unwrap();
        assert_eq!(answer.partial_perspective, PartialPerspective::default());
    }
}
