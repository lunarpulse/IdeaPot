// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::collections::BTreeSet;

use ideapot_domain::{
    access::TopicAccessFacts,
    ai_session::{
        self, AiSessionError, AiSessionEvent, AiSessionState, AskQuestion, BudgetBlock,
        ComposeSummary, DispatchExpertRequest, ExpertRequestFacts, ExpertRequestScope,
        ExpertRequestStatus, RaiseQuestionLimit, RequestExpert, ResumeAiSession,
    },
    topic::ContentRef,
};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn content(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}

fn state() -> AiSessionState {
    AiSessionState {
        session_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(2),
        owner_id: Uuid::from_u128(3),
        title: content(4),
        purpose: content(5),
        question_limit: 1,
        questions_used: 0,
        exhausted: false,
        resumed: false,
    }
}

fn question(facilitation_mode: Option<String>) -> AskQuestion {
    AskQuestion {
        session_id: Uuid::from_u128(1),
        owner_id: Uuid::from_u128(3),
        question: content(6),
        answer: content(7),
        used_content: vec![content(4), content(5)],
        used_event_ids: vec![Uuid::from_u128(11)],
        model_id: "gpt-6-luna".into(),
        assembly_version: "ai-thin-v1".into(),
        authorization_position: 12,
        excluded_count: 0,
        excluded_reason: "none".into(),
        facilitation_mode,
    }
}

#[test]
fn private_question_records_explicit_mode_without_changing_evidence_or_budget() {
    for mode in [None, Some("clarification".to_owned())] {
        let initial = state();
        let result = ai_session::decide_ask(&initial, question(mode.clone()));
        let expected = vec![
            AiSessionEvent::QuestionAnswered {
                session_id: initial.session_id,
                owner_id: initial.owner_id,
                question: content(6),
                answer: content(7),
            },
            AiSessionEvent::EvidenceUsed {
                output_id: content(7),
                purpose: "private-question".into(),
                recipient_id: initial.owner_id,
                model_id: "gpt-6-luna".into(),
                assembly_version: "ai-thin-v1".into(),
                used_content: vec![content(4), content(5)],
                used_event_ids: vec![Uuid::from_u128(11)],
                authorization_position: 12,
                excluded_count: 0,
                excluded_reason: "none".into(),
                facilitation_mode: mode,
            },
            AiSessionEvent::QuestionBudgetDebited {
                session_id: initial.session_id,
                used: 1,
            },
            AiSessionEvent::QuestionBudgetExhausted {
                session_id: initial.session_id,
            },
        ];
        assert_eq!(result, Ok(expected.clone()));
        let mut folded = Some(initial.clone());
        for event in &expected {
            ai_session::evolve(&mut folded, event);
        }
        assert_eq!(
            folded,
            Some(AiSessionState {
                questions_used: 1,
                exhausted: true,
                ..initial
            })
        );
    }
}

#[test]
fn summary_forces_mode_to_none_even_when_generation_requests_clarification() {
    let initial = state();
    let summary = ComposeSummary {
        session_id: initial.session_id,
        owner_id: initial.owner_id,
        summary_id: Uuid::from_u128(8),
        turns: vec![content(9)],
        materials: vec![],
        generation: question(None),
    };
    let unselected = ai_session::decide_compose_summary(&initial, summary.clone());
    let selected = ai_session::decide_compose_summary(
        &initial,
        ComposeSummary {
            generation: question(Some("clarification".into())),
            ..summary
        },
    );
    assert_eq!(selected, unselected);
    assert!(matches!(
        selected.as_deref(),
        Ok([
            AiSessionEvent::SummaryComposed { .. },
            AiSessionEvent::EvidenceUsed {
                purpose,
                facilitation_mode: None,
                ..
            },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ]) if purpose == "share-summary"
    ));
}

#[test]
fn breadth_depth_check_records_question_events_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    let plain = ai_session::decide_breadth_depth_check(&initial, question(None));
    let forced =
        ai_session::decide_breadth_depth_check(&initial, question(Some("clarification".into())));
    assert_eq!(plain, forced);
    assert!(matches!(
        plain.as_deref(),
        Ok([
            AiSessionEvent::QuestionAnswered { .. },
            AiSessionEvent::EvidenceUsed {
                purpose,
                facilitation_mode: None,
                ..
            },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
        ]) if purpose == ai_session::BREADTH_DEPTH_CHECK_PURPOSE
    ));
    assert_eq!(
        ai_session::BREADTH_DEPTH_CHECK_PURPOSE,
        "breadth-depth-check"
    );
    // The last question also exhausts the session.
    let last = ai_session::decide_breadth_depth_check(&state(), question(None));
    assert!(matches!(
        last.as_deref(),
        Ok([
            AiSessionEvent::QuestionAnswered { .. },
            AiSessionEvent::EvidenceUsed { .. },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ])
    ));
}

#[test]
fn breadth_depth_check_rejects_other_owner_and_spent_budget() {
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_breadth_depth_check(&state(), other),
        Err(AiSessionError::OwnerMismatch)
    );
    let spent = AiSessionState {
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        ai_session::decide_breadth_depth_check(&spent, question(None)),
        Err(AiSessionError::BudgetExhausted)
    );
}

#[test]
fn wording_clarification_records_question_events_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    let plain = ai_session::decide_wording_clarification(&initial, question(None));
    let forced =
        ai_session::decide_wording_clarification(&initial, question(Some("clarification".into())));
    assert_eq!(plain, forced);
    assert_eq!(
        plain,
        Ok(vec![
            AiSessionEvent::QuestionAnswered {
                session_id: initial.session_id,
                owner_id: initial.owner_id,
                question: content(6),
                answer: content(7),
            },
            AiSessionEvent::EvidenceUsed {
                output_id: content(7),
                purpose: "wording-clarification".into(),
                recipient_id: initial.owner_id,
                model_id: "gpt-6-luna".into(),
                assembly_version: "ai-thin-v1".into(),
                used_content: vec![content(4), content(5)],
                used_event_ids: vec![Uuid::from_u128(11)],
                authorization_position: 12,
                excluded_count: 0,
                excluded_reason: "none".into(),
                facilitation_mode: None,
            },
            AiSessionEvent::QuestionBudgetDebited {
                session_id: initial.session_id,
                used: 1,
            },
        ])
    );
    assert_eq!(
        ai_session::WORDING_CLARIFICATION_PURPOSE,
        "wording-clarification"
    );
    // The last question also exhausts the session.
    let last = ai_session::decide_wording_clarification(&state(), question(None));
    assert!(matches!(
        last.as_deref(),
        Ok([
            AiSessionEvent::QuestionAnswered { .. },
            AiSessionEvent::EvidenceUsed { purpose, .. },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ]) if purpose == ai_session::WORDING_CLARIFICATION_PURPOSE
    ));
    // The breadth and depth check keeps its own purpose.
    assert!(matches!(
        ai_session::decide_breadth_depth_check(&initial, question(None)).as_deref(),
        Ok([_, AiSessionEvent::EvidenceUsed { purpose, .. }, _])
            if purpose == ai_session::BREADTH_DEPTH_CHECK_PURPOSE
    ));
}

#[test]
fn claim_draft_records_one_debit_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    assert_eq!(
        ai_session::CLAIM_DRAFT_PROPOSAL_PURPOSE,
        "claim-draft-proposal"
    );
    let plain = ai_session::decide_claim_draft(&initial, question(None));
    let forced = ai_session::decide_claim_draft(&initial, question(Some("clarification".into())));
    assert_eq!(plain, forced);
    assert!(matches!(
        plain.as_deref(),
        Ok([
            AiSessionEvent::QuestionAnswered { .. },
            AiSessionEvent::EvidenceUsed {
                purpose,
                facilitation_mode: None,
                ..
            },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
        ]) if purpose == ai_session::CLAIM_DRAFT_PROPOSAL_PURPOSE
    ));
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_claim_draft(&initial, other),
        Err(AiSessionError::OwnerMismatch)
    );
}

#[test]
fn wording_clarification_rejects_other_owner_spent_budget_and_paused_session() {
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_wording_clarification(&state(), other),
        Err(AiSessionError::OwnerMismatch)
    );
    let spent = AiSessionState {
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        ai_session::decide_wording_clarification(&spent, question(None)),
        Err(AiSessionError::BudgetExhausted)
    );
    let paused = AiSessionState {
        question_limit: 3,
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        ai_session::decide_wording_clarification(&paused, question(None)),
        Err(AiSessionError::BudgetExhausted)
    );
}

#[test]
fn legacy_question_json_defaults_mode_to_none_and_reserializes_unchanged(
) -> Result<(), serde_json::Error> {
    let legacy = concat!(
        r#"{"session_id":"00000000-0000-0000-0000-000000000001","owner_id":"00000000-0000-0000-0000-000000000003","#,
        r#""question":{"content_id":"00000000-0000-0000-0000-000000000006","version":1},"#,
        r#""answer":{"content_id":"00000000-0000-0000-0000-000000000007","version":1},"#,
        r#""used_content":[{"content_id":"00000000-0000-0000-0000-000000000004","version":1},{"content_id":"00000000-0000-0000-0000-000000000005","version":1}],"#,
        r#""used_event_ids":["00000000-0000-0000-0000-00000000000b"],"model_id":"gpt-6-luna","assembly_version":"ai-thin-v1","#,
        r#""authorization_position":12,"excluded_count":0,"excluded_reason":"none"}"#,
    );
    let decoded: AskQuestion = serde_json::from_str(legacy)?;
    assert_eq!(decoded, question(None));
    assert_eq!(serde_json::to_string(&decoded)?, legacy);
    Ok(())
}

#[test]
fn legacy_evidence_json_defaults_mode_to_none_and_preserves_canonical_golden(
) -> Result<(), serde_json::Error> {
    let legacy = concat!(
        r#"{"EvidenceUsed":{"output_id":{"content_id":"00000000-0000-0000-0000-000000000007","version":1},"#,
        r#""purpose":"private-question","recipient_id":"00000000-0000-0000-0000-000000000003","#,
        r#""model_id":"gpt-6-luna","assembly_version":"ai-thin-v1","#,
        r#""used_content":[{"content_id":"00000000-0000-0000-0000-000000000004","version":1},{"content_id":"00000000-0000-0000-0000-000000000005","version":1}],"#,
        r#""used_event_ids":["00000000-0000-0000-0000-00000000000b"],"authorization_position":12,"#,
        r#""excluded_count":0,"excluded_reason":"none"}}"#,
    );
    let decoded: AiSessionEvent = serde_json::from_str(legacy)?;
    assert!(matches!(
        &decoded,
        AiSessionEvent::EvidenceUsed {
            facilitation_mode: None,
            ..
        }
    ));
    assert_eq!(serde_json::to_string(&decoded)?, legacy);
    let mut encoder = CanonicalEncoder::new();
    decoded.encode(&mut encoder);
    let actual: String = encoder
        .finish()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        actual,
        include_str!("golden/ai_evidence_used.canonical.hex").trim()
    );
    Ok(())
}

#[test]
fn clarification_question_and_evidence_json_roundtrip() -> Result<(), serde_json::Error> {
    let command = question(Some("clarification".into()));
    let encoded = serde_json::to_string(&command)?;
    assert!(encoded.contains(r#""facilitation_mode":"clarification""#));
    assert_eq!(serde_json::from_str::<AskQuestion>(&encoded)?, command);
    let events = ai_session::decide_ask(&state(), command);
    assert!(events.is_ok());
    if let Ok(events) = events {
        for event in events {
            let encoded = serde_json::to_string(&event)?;
            if matches!(&event, AiSessionEvent::EvidenceUsed { .. }) {
                assert!(encoded.contains(r#""facilitation_mode":"clarification""#));
            } else {
                assert!(!encoded.contains("facilitation_mode"));
            }
            assert_eq!(serde_json::from_str::<AiSessionEvent>(&encoded)?, event);
        }
    }
    Ok(())
}

const REQUESTER: u128 = 3;
const EXPERT: u128 = 31;

fn facts(members: &[u128], related: &[u128]) -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: Uuid::from_u128(2),
        members: members.iter().copied().map(Uuid::from_u128).collect(),
        related: related
            .iter()
            .copied()
            .map(Uuid::from_u128)
            .collect::<BTreeSet<_>>(),
        version: 7,
    }
}

fn eligible_facts() -> TopicAccessFacts {
    facts(&[REQUESTER, EXPERT], &[REQUESTER, EXPERT])
}

fn request() -> RequestExpert {
    RequestExpert {
        session_id: Uuid::from_u128(1),
        owner_id: Uuid::from_u128(REQUESTER),
        request_id: Uuid::from_u128(40),
        recipient_id: Uuid::from_u128(EXPERT),
        question: content(41),
        reason: content(42),
        scope: ExpertRequestScope::Recipient,
        source_turn_id: Uuid::from_u128(43),
    }
}

fn fold(state: &AiSessionState, events: &[AiSessionEvent]) -> AiSessionState {
    let mut folded = Some(state.clone());
    for event in events {
        ai_session::evolve(&mut folded, event);
    }
    folded.unwrap_or_else(|| state.clone())
}

fn recorded_event(state: &AiSessionState) -> AiSessionEvent {
    AiSessionEvent::ExpertRequestRecorded {
        session_id: state.session_id,
        owner_id: state.owner_id,
        request_id: Uuid::from_u128(40),
        topic_id: state.topic_id,
        recipient_id: Uuid::from_u128(EXPERT),
        question: content(41),
        reason: content(42),
        scope: ExpertRequestScope::Recipient,
        context_topic_version: 7,
        source_turn_id: Uuid::from_u128(43),
    }
}

fn dispatched_event(state: &AiSessionState) -> AiSessionEvent {
    AiSessionEvent::ExpertRequestDispatched {
        session_id: state.session_id,
        request_id: Uuid::from_u128(40),
    }
}

#[test]
fn request_with_budget_records_dispatches_and_debits_in_order() {
    let initial = AiSessionState {
        question_limit: 3,
        ..state()
    };
    let events = ai_session::decide_request_expert(&initial, &eligible_facts(), request());
    assert_eq!(
        events,
        Ok(vec![
            recorded_event(&initial),
            dispatched_event(&initial),
            AiSessionEvent::QuestionBudgetDebited {
                session_id: initial.session_id,
                used: 1
            },
        ])
    );
    let after = fold(&initial, &events.unwrap_or_default());
    assert_eq!((after.questions_used, after.exhausted), (1, false));
}

#[test]
fn last_request_also_exhausts_and_blocks_everything_after() {
    let initial = state();
    let events = ai_session::decide_request_expert(&initial, &eligible_facts(), request())
        .unwrap_or_default();
    assert!(matches!(
        events.as_slice(),
        [
            AiSessionEvent::ExpertRequestRecorded { .. },
            AiSessionEvent::ExpertRequestDispatched { .. },
            AiSessionEvent::QuestionBudgetDebited { used: 1, .. },
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ]
    ));
    let after = fold(&initial, &events);
    assert_eq!(
        ai_session::budget_block(&after),
        Some(BudgetBlock::QuestionLimit)
    );
    assert_eq!(
        ai_session::decide_ask(&after, question(None)),
        Err(AiSessionError::BudgetExhausted)
    );
    // A blocked session still records, without debiting.
    assert_eq!(
        ai_session::decide_request_expert(&after, &eligible_facts(), request()),
        Ok(vec![recorded_event(&after)])
    );
}

#[test]
fn paused_session_records_only_until_resumed() {
    let mut paused = state();
    paused.question_limit = 2;
    paused.questions_used = 1;
    paused.exhausted = true;
    assert_eq!(
        ai_session::budget_block(&paused),
        Some(BudgetBlock::SessionPaused)
    );
    assert_eq!(
        ai_session::decide_request_expert(&paused, &eligible_facts(), request()),
        Ok(vec![recorded_event(&paused)])
    );
    let resumed = fold(
        &paused,
        &[AiSessionEvent::AiSessionResumed {
            session_id: paused.session_id,
            owner_id: paused.owner_id,
        }],
    );
    assert_eq!(ai_session::budget_block(&resumed), None);
    assert!(matches!(
        ai_session::decide_request_expert(&resumed, &eligible_facts(), request())
            .unwrap_or_default()
            .as_slice(),
        [
            AiSessionEvent::ExpertRequestRecorded { .. },
            AiSessionEvent::ExpertRequestDispatched { .. },
            AiSessionEvent::QuestionBudgetDebited { used: 2, .. },
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ]
    ));
}

#[test]
fn recorded_context_version_comes_from_topic_facts() {
    let events = ai_session::decide_request_expert(&state(), &eligible_facts(), request())
        .unwrap_or_default();
    assert!(matches!(
        events.first(),
        Some(AiSessionEvent::ExpertRequestRecorded {
            context_topic_version: 7,
            ..
        })
    ));
}

#[test]
fn recipient_eligibility_is_one_closed_rule() {
    let requester = Uuid::from_u128(REQUESTER);
    let expert = Uuid::from_u128(EXPERT);
    assert!(ai_session::expert_recipient_eligible(
        &eligible_facts(),
        requester,
        expert
    ));
    for (label, topic, recipient) in [
        ("not a member", facts(&[REQUESTER], &[REQUESTER]), EXPERT),
        (
            "member but not related",
            facts(&[REQUESTER, EXPERT], &[REQUESTER]),
            EXPERT,
        ),
        (
            "related but not member",
            facts(&[REQUESTER], &[REQUESTER, EXPERT]),
            EXPERT,
        ),
        ("requester", eligible_facts(), REQUESTER),
        ("unknown id", eligible_facts(), 99),
    ] {
        assert!(
            !ai_session::expert_recipient_eligible(&topic, requester, Uuid::from_u128(recipient)),
            "{label}"
        );
        let command = RequestExpert {
            recipient_id: Uuid::from_u128(recipient),
            ..request()
        };
        assert_eq!(
            ai_session::decide_request_expert(&state(), &topic, command),
            Err(AiSessionError::RecipientIneligible),
            "{label}"
        );
    }
}

#[test]
fn request_rejects_wrong_owner_and_session() {
    assert_eq!(
        ai_session::decide_request_expert(
            &state(),
            &eligible_facts(),
            RequestExpert {
                owner_id: Uuid::from_u128(9),
                ..request()
            }
        ),
        Err(AiSessionError::OwnerMismatch)
    );
    assert_eq!(
        ai_session::decide_request_expert(
            &state(),
            &eligible_facts(),
            RequestExpert {
                session_id: Uuid::from_u128(9),
                ..request()
            }
        ),
        Err(AiSessionError::SessionMissing)
    );
}

fn dispatch() -> DispatchExpertRequest {
    DispatchExpertRequest {
        session_id: Uuid::from_u128(1),
        owner_id: Uuid::from_u128(REQUESTER),
        request_id: Uuid::from_u128(40),
    }
}

fn unresolved() -> ExpertRequestFacts {
    ExpertRequestFacts {
        request_id: Uuid::from_u128(40),
        recipient_id: Uuid::from_u128(EXPERT),
        status: ExpertRequestStatus::Unresolved,
    }
}

#[test]
fn dispatch_needs_budget_and_resume_and_raise_never_send_by_themselves() {
    let initial = state();
    let exhausted = fold(
        &initial,
        &ai_session::decide_ask(&initial, question(None)).unwrap_or_default(),
    );
    assert_eq!(
        ai_session::decide_dispatch_expert_request(
            &exhausted,
            &eligible_facts(),
            &unresolved(),
            dispatch()
        ),
        Err(AiSessionError::BudgetExhausted)
    );
    let raised = fold(
        &exhausted,
        &ai_session::decide_raise_limit(
            &exhausted,
            RaiseQuestionLimit {
                session_id: exhausted.session_id,
                new_limit: 2,
            },
        )
        .unwrap_or_default(),
    );
    // Raised but not resumed: still paused.
    assert_eq!(
        ai_session::decide_dispatch_expert_request(
            &raised,
            &eligible_facts(),
            &unresolved(),
            dispatch()
        ),
        Err(AiSessionError::BudgetExhausted)
    );
    let resumed = fold(
        &raised,
        &ai_session::decide_resume(
            &raised,
            ResumeAiSession {
                session_id: raised.session_id,
                owner_id: raised.owner_id,
            },
        )
        .unwrap_or_default(),
    );
    let events = ai_session::decide_dispatch_expert_request(
        &resumed,
        &eligible_facts(),
        &unresolved(),
        dispatch(),
    );
    assert_eq!(
        events,
        Ok(vec![
            dispatched_event(&resumed),
            AiSessionEvent::QuestionBudgetDebited {
                session_id: resumed.session_id,
                used: 2
            },
            AiSessionEvent::QuestionBudgetExhausted {
                session_id: resumed.session_id
            },
        ])
    );
}

#[test]
fn dispatch_rejects_pending_ineligible_and_foreign_requests() {
    let initial = AiSessionState {
        question_limit: 3,
        ..state()
    };
    assert_eq!(
        ai_session::decide_dispatch_expert_request(
            &initial,
            &eligible_facts(),
            &ExpertRequestFacts {
                status: ExpertRequestStatus::Pending,
                ..unresolved()
            },
            dispatch()
        ),
        Err(AiSessionError::RequestAlreadyDispatched)
    );
    assert_eq!(
        ai_session::decide_dispatch_expert_request(
            &initial,
            &facts(&[REQUESTER, EXPERT], &[REQUESTER]),
            &unresolved(),
            dispatch()
        ),
        Err(AiSessionError::RecipientIneligible)
    );
    assert_eq!(
        ai_session::decide_dispatch_expert_request(
            &initial,
            &eligible_facts(),
            &unresolved(),
            DispatchExpertRequest {
                owner_id: Uuid::from_u128(9),
                ..dispatch()
            }
        ),
        Err(AiSessionError::OwnerMismatch)
    );
}

#[test]
fn expert_request_events_roundtrip_through_serde() -> Result<(), serde_json::Error> {
    let initial = state();
    for event in [recorded_event(&initial), dispatched_event(&initial)] {
        let encoded = serde_json::to_string(&event)?;
        assert_eq!(serde_json::from_str::<AiSessionEvent>(&encoded)?, event);
    }
    assert!(serde_json::to_string(&dispatched_event(&initial))?
        .starts_with(r#"{"ExpertRequestDispatched""#));
    assert_eq!(
        serde_json::to_string(&ExpertRequestScope::Recipient)?,
        r#""Recipient""#
    );
    Ok(())
}

fn adopted(proposal: u32, misunderstandings: usize) -> ai_session::AdoptedKeyQuestion {
    ai_session::AdoptedKeyQuestion {
        question_id: Uuid::from_u128(100 + u128::from(proposal)),
        proposal,
        question: content(200 + u128::from(proposal)),
        edited: proposal.is_multiple_of(2),
        misunderstandings: (0..misunderstandings)
            .map(|index| content(300 + u128::from(proposal) * 10 + index as u128))
            .collect(),
    }
}

fn adoption(questions: Vec<ai_session::AdoptedKeyQuestion>) -> ai_session::AdoptKeyQuestions {
    ai_session::AdoptKeyQuestions {
        session_id: Uuid::from_u128(1),
        owner_id: Uuid::from_u128(3),
        set_id: Uuid::from_u128(40),
        source: content(41),
        topic_version: 9,
        questions,
    }
}

#[test]
fn adoption_records_one_event_and_is_not_a_budget_event() {
    let initial = state();
    let events = ai_session::decide_adopt_key_questions(
        &initial,
        adoption(vec![adopted(1, 2), adopted(3, 0)]),
    )
    .expect("adopted");
    assert_eq!(events.len(), 1);
    let AiSessionEvent::KeyQuestionsAdopted {
        session_id,
        owner_id,
        set_id,
        topic_version,
        questions,
        ..
    } = &events[0]
    else {
        panic!("one KeyQuestionsAdopted event");
    };
    assert_eq!(*session_id, initial.session_id);
    assert_eq!(*owner_id, initial.owner_id);
    assert_eq!(*set_id, Uuid::from_u128(40));
    assert_eq!(*topic_version, 9);
    assert_eq!(questions.len(), 2);
    // The fold never moves the budget or the session.
    assert_eq!(fold(&initial, &events), initial);
}

#[test]
fn adoption_ignores_the_limit_and_a_paused_session() {
    let mut spent = state();
    spent.questions_used = spent.question_limit;
    spent.exhausted = true;
    assert!(ai_session::budget_block(&spent).is_some());
    assert!(ai_session::decide_adopt_key_questions(&spent, adoption(vec![adopted(1, 1)])).is_ok());
}

#[test]
fn adoption_rejects_other_owner_other_session_and_invalid_sets() {
    let initial = state();
    let mut other_owner = adoption(vec![adopted(1, 0)]);
    other_owner.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_adopt_key_questions(&initial, other_owner),
        Err(AiSessionError::OwnerMismatch)
    );
    let mut other_session = adoption(vec![adopted(1, 0)]);
    other_session.session_id = Uuid::from_u128(98);
    assert_eq!(
        ai_session::decide_adopt_key_questions(&initial, other_session),
        Err(AiSessionError::SessionMissing)
    );
    let mut zero_version = adopted(1, 1);
    zero_version.question.version = 0;
    let mut zero_point = adopted(1, 1);
    zero_point.misunderstandings[0].version = 0;
    let mut zero_source = adoption(vec![adopted(1, 0)]);
    zero_source.source.version = 0;
    for invalid in [
        adoption(vec![]),
        adoption((1..=6).map(|n| adopted(n, 0)).collect()),
        adoption(vec![adopted(1, 0), adopted(1, 0)]),
        adoption(vec![adopted(1, 4)]),
        adoption(vec![adopted(0, 0)]),
        adoption(vec![zero_version]),
        adoption(vec![zero_point]),
        zero_source,
    ] {
        assert_eq!(
            ai_session::decide_adopt_key_questions(&initial, invalid),
            Err(AiSessionError::InvalidKeyQuestions)
        );
    }
    // Five questions with three points each is the largest valid set.
    assert!(ai_session::decide_adopt_key_questions(
        &initial,
        adoption((1..=5).map(|n| adopted(n, 3)).collect())
    )
    .is_ok());
}

#[test]
fn key_questions_adopted_roundtrips_through_serde() -> Result<(), serde_json::Error> {
    let events = ai_session::decide_adopt_key_questions(
        &state(),
        adoption(vec![adopted(1, 2), adopted(2, 0)]),
    )
    .expect("adopted");
    let encoded = serde_json::to_string(&events[0])?;
    assert!(encoded.starts_with(r#"{"KeyQuestionsAdopted""#));
    assert_eq!(serde_json::from_str::<AiSessionEvent>(&encoded)?, events[0]);
    Ok(())
}
