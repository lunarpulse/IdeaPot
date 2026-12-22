// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::collections::BTreeSet;

use ideapot_domain::{
    access::TopicAccessFacts,
    ai_session::{
        self, AdmittedModelCall, AiSessionError, AiSessionEvent, AiSessionState, AskQuestion,
        BudgetBlock, ComposeSummary, DispatchExpertRequest, ExpertRequestFacts, ExpertRequestScope,
        ExpertRequestStatus, ModelCallKind, RaiseQuestionLimit, RequestExpert, ResumeAiSession,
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
fn admission_events(
    state: &AiSessionState,
    kind: ModelCallKind,
    run_id: Option<Uuid>,
) -> Result<Vec<AiSessionEvent>, AiSessionError> {
    ai_session::decide_admit_model_call(
        state,
        state.owner_id,
        Uuid::from_u128(60),
        Uuid::from_u128(61),
        kind,
        run_id,
    )
}

fn admission(state: &AiSessionState, kind: ModelCallKind) -> AdmittedModelCall {
    AdmittedModelCall::from_events(&admission_events(state, kind, None).unwrap_or_default())
        .expect("admitted")
}

fn output_events(
    state: &AiSessionState,
    purpose: &str,
    mode: Option<String>,
) -> Vec<AiSessionEvent> {
    vec![
        AiSessionEvent::QuestionAnswered {
            session_id: state.session_id,
            owner_id: state.owner_id,
            question: content(6),
            answer: content(7),
        },
        AiSessionEvent::EvidenceUsed {
            output_id: content(7),
            purpose: purpose.into(),
            recipient_id: state.owner_id,
            model_id: "gpt-6-luna".into(),
            assembly_version: "ai-thin-v1".into(),
            used_content: vec![content(4), content(5)],
            used_event_ids: vec![Uuid::from_u128(11)],
            authorization_position: 12,
            excluded_count: 0,
            excluded_reason: "none".into(),
            facilitation_mode: mode,
        },
        AiSessionEvent::ModelCallOutputRecorded {
            session_id: state.session_id,
            call_id: Uuid::from_u128(60),
            output_id: content(7),
        },
    ]
}

#[test]
fn admission_debits_once_before_the_call_and_the_last_slot_exhausts() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    let run = Some(Uuid::from_u128(70));
    let first = admission_events(&initial, ModelCallKind::AutomaticQuestions, run);
    let expected = AdmittedModelCall {
        session_id: initial.session_id,
        call_id: Uuid::from_u128(60),
        command_id: Uuid::from_u128(61),
        kind: ModelCallKind::AutomaticQuestions,
        run_id: run,
        used: 1,
    };
    assert_eq!(first, Ok(vec![AiSessionEvent::ModelCallAdmitted(expected)]));
    let after_first = fold(&initial, &first.unwrap_or_default());
    assert_eq!(
        (after_first.questions_used, after_first.exhausted),
        (1, false)
    );
    let last = admission_events(&after_first, ModelCallKind::PrivateQuestion, None);
    assert!(matches!(
        last.as_deref(),
        Ok([
            AiSessionEvent::ModelCallAdmitted(AdmittedModelCall {
                used: 2,
                run_id: None,
                ..
            }),
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ])
    ));
    let after_last = fold(&after_first, &last.unwrap_or_default());
    assert_eq!((after_last.questions_used, after_last.exhausted), (2, true));
    // Rejection happens before any admission event, so it costs nothing.
    assert_eq!(
        admission_events(&after_last, ModelCallKind::PrivateQuestion, None),
        Err(AiSessionError::BudgetExhausted)
    );
    assert_eq!(
        ai_session::decide_admit_model_call(
            &initial,
            Uuid::from_u128(99),
            Uuid::from_u128(60),
            Uuid::from_u128(61),
            ModelCallKind::PrivateQuestion,
            None
        ),
        Err(AiSessionError::OwnerMismatch)
    );
    assert_eq!(after_last.questions_used, after_last.question_limit);
}

#[test]
fn private_question_records_explicit_mode_and_links_without_debiting() {
    for mode in [None, Some("clarification".to_owned())] {
        let initial = state();
        let admitted = admission(&initial, ModelCallKind::PrivateQuestion);
        // The only slot is admitted first; the answer still completes after exhaustion.
        let exhausted = fold(
            &initial,
            &admission_events(&initial, ModelCallKind::PrivateQuestion, None).unwrap_or_default(),
        );
        assert!(exhausted.exhausted);
        let result = ai_session::decide_ask(&exhausted, question(mode.clone()), &admitted);
        let expected = output_events(&initial, "private-question", mode);
        assert_eq!(result, Ok(expected.clone()));
        assert_eq!(fold(&exhausted, &expected), exhausted);
    }
}

#[test]
fn summary_forces_mode_to_none_even_when_generation_requests_clarification() {
    let initial = state();
    let admitted = admission(&initial, ModelCallKind::ShareSummary);
    let summary = ComposeSummary {
        session_id: initial.session_id,
        owner_id: initial.owner_id,
        summary_id: Uuid::from_u128(8),
        turns: vec![content(9)],
        materials: vec![],
        generation: question(None),
    };
    let unselected = ai_session::decide_compose_summary(&initial, summary.clone(), &admitted);
    let selected = ai_session::decide_compose_summary(
        &initial,
        ComposeSummary {
            generation: question(Some("clarification".into())),
            ..summary
        },
        &admitted,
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
            AiSessionEvent::ModelCallOutputRecorded { call_id, .. },
        ]) if purpose == "share-summary" && *call_id == Uuid::from_u128(60)
    ));
    assert_eq!(
        ai_session::decide_compose_summary(
            &initial,
            ComposeSummary {
                session_id: initial.session_id,
                owner_id: initial.owner_id,
                summary_id: Uuid::from_u128(8),
                turns: vec![],
                materials: vec![],
                generation: question(None),
            },
            &admission(&initial, ModelCallKind::PrivateQuestion)
        ),
        Err(AiSessionError::AdmissionMismatch)
    );
}

#[test]
fn breadth_depth_check_records_question_events_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    let admitted = admission(&initial, ModelCallKind::BreadthDepthCheck);
    let plain = ai_session::decide_breadth_depth_check(&initial, question(None), &admitted);
    let forced = ai_session::decide_breadth_depth_check(
        &initial,
        question(Some("clarification".into())),
        &admitted,
    );
    assert_eq!(plain, forced);
    assert_eq!(
        plain,
        Ok(output_events(
            &initial,
            ai_session::BREADTH_DEPTH_CHECK_PURPOSE,
            None
        ))
    );
    assert_eq!(
        ai_session::BREADTH_DEPTH_CHECK_PURPOSE,
        "breadth-depth-check"
    );
    // The last admitted call completes after it exhausted the session.
    let single = state();
    let last =
        admission_events(&single, ModelCallKind::BreadthDepthCheck, None).unwrap_or_default();
    assert!(matches!(
        last.as_slice(),
        [
            AiSessionEvent::ModelCallAdmitted(AdmittedModelCall { used: 1, .. }),
            AiSessionEvent::QuestionBudgetExhausted { .. },
        ]
    ));
    let spent = fold(&single, &last);
    assert!(ai_session::decide_breadth_depth_check(
        &spent,
        question(None),
        &AdmittedModelCall::from_events(&last).expect("admitted")
    )
    .is_ok());
}

#[test]
fn breadth_depth_check_rejects_other_owner_other_session_and_spent_budget() {
    let admitted = admission(&state(), ModelCallKind::BreadthDepthCheck);
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_breadth_depth_check(&state(), other, &admitted),
        Err(AiSessionError::OwnerMismatch)
    );
    assert_eq!(
        ai_session::decide_breadth_depth_check(
            &state(),
            question(None),
            &AdmittedModelCall {
                session_id: Uuid::from_u128(98),
                ..admitted
            }
        ),
        Err(AiSessionError::SessionMissing)
    );
    let spent = AiSessionState {
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        admission_events(&spent, ModelCallKind::BreadthDepthCheck, None),
        Err(AiSessionError::BudgetExhausted)
    );
}

#[test]
fn wording_clarification_records_question_events_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    let admitted = admission(&initial, ModelCallKind::WordingClarification);
    let plain = ai_session::decide_wording_clarification(&initial, question(None), &admitted);
    let forced = ai_session::decide_wording_clarification(
        &initial,
        question(Some("clarification".into())),
        &admitted,
    );
    assert_eq!(plain, forced);
    assert_eq!(
        plain,
        Ok(output_events(&initial, "wording-clarification", None))
    );
    assert_eq!(
        ai_session::WORDING_CLARIFICATION_PURPOSE,
        "wording-clarification"
    );
    // Another feature's admission is refused, whatever the purpose.
    assert_eq!(
        ai_session::decide_wording_clarification(
            &initial,
            question(None),
            &admission(&initial, ModelCallKind::BreadthDepthCheck)
        ),
        Err(AiSessionError::AdmissionMismatch)
    );
}

#[test]
fn claim_draft_records_output_with_its_own_purpose_and_no_mode() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    assert_eq!(
        ai_session::CLAIM_DRAFT_PROPOSAL_PURPOSE,
        "claim-draft-proposal"
    );
    let admitted = admission(&initial, ModelCallKind::ClaimDraftProposal);
    let plain = ai_session::decide_claim_draft(&initial, question(None), &admitted);
    let forced =
        ai_session::decide_claim_draft(&initial, question(Some("clarification".into())), &admitted);
    assert_eq!(plain, forced);
    assert_eq!(
        plain,
        Ok(output_events(&initial, "claim-draft-proposal", None))
    );
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_claim_draft(&initial, other, &admitted),
        Err(AiSessionError::OwnerMismatch)
    );
}

#[test]
fn automatic_question_output_is_its_own_purpose_and_kind() {
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    assert_eq!(ai_session::AUTOMATIC_QUESTION_PURPOSE, "automatic-question");
    let admitted = admission(&initial, ModelCallKind::AutomaticQuestions);
    assert_eq!(
        ai_session::decide_automatic_question_output(
            &initial,
            question(Some("clarification".into())),
            &admitted
        ),
        Ok(output_events(&initial, "automatic-question", None))
    );
    assert_eq!(
        ai_session::decide_automatic_question_output(
            &initial,
            question(None),
            &admission(&initial, ModelCallKind::PrivateQuestion)
        ),
        Err(AiSessionError::AdmissionMismatch)
    );
}

#[test]
fn wording_clarification_rejects_other_owner_spent_budget_and_paused_session() {
    let admitted = admission(&state(), ModelCallKind::WordingClarification);
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_wording_clarification(&state(), other, &admitted),
        Err(AiSessionError::OwnerMismatch)
    );
    let spent = AiSessionState {
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        admission_events(&spent, ModelCallKind::WordingClarification, None),
        Err(AiSessionError::BudgetExhausted)
    );
    let paused = AiSessionState {
        question_limit: 3,
        questions_used: 1,
        exhausted: true,
        ..state()
    };
    assert_eq!(
        admission_events(&paused, ModelCallKind::WordingClarification, None),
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
    let events = ai_session::decide_ask(
        &state(),
        command,
        &admission(&state(), ModelCallKind::PrivateQuestion),
    );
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
        admission_events(&after, ModelCallKind::PrivateQuestion, None),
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
        &admission_events(&initial, ModelCallKind::PrivateQuestion, None).unwrap_or_default(),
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

#[test]
fn automatic_review_and_check_outputs_have_their_own_kind_and_purpose_and_never_debit() {
    let initial = AiSessionState {
        question_limit: 3,
        ..state()
    };
    assert_eq!(
        ai_session::AUTOMATIC_ANSWER_REVIEW_PURPOSE,
        "automatic-answer-review"
    );
    assert_eq!(
        ai_session::AUTOMATIC_CONTEXT_CHECK_PURPOSE,
        "automatic-context-check"
    );
    let review = admission(&initial, ModelCallKind::AutomaticAnswerReview);
    let check = admission(&initial, ModelCallKind::AutomaticContextCheck);
    let reviewed = ai_session::decide_automatic_answer_review_output(
        &initial,
        question(Some("clarification".into())),
        &review,
    );
    assert_eq!(
        reviewed,
        Ok(output_events(&initial, "automatic-answer-review", None))
    );
    let checked = ai_session::decide_automatic_context_check_output(
        &initial,
        question(Some("clarification".into())),
        &check,
    );
    assert_eq!(
        checked,
        Ok(output_events(&initial, "automatic-context-check", None))
    );
    for events in [reviewed, checked].into_iter().flatten() {
        assert!(matches!(
            events.as_slice(),
            [
                AiSessionEvent::QuestionAnswered { .. },
                AiSessionEvent::EvidenceUsed { .. },
                AiSessionEvent::ModelCallOutputRecorded { .. }
            ]
        ));
    }
    // Each output is refused under any other feature's admission.
    for other in [
        ModelCallKind::PrivateQuestion,
        ModelCallKind::AutomaticQuestions,
        ModelCallKind::AutomaticContextCheck,
    ] {
        assert_eq!(
            ai_session::decide_automatic_answer_review_output(
                &initial,
                question(None),
                &admission(&initial, other)
            ),
            Err(AiSessionError::AdmissionMismatch)
        );
    }
    for other in [
        ModelCallKind::PrivateQuestion,
        ModelCallKind::AutomaticQuestions,
        ModelCallKind::AutomaticAnswerReview,
    ] {
        assert_eq!(
            ai_session::decide_automatic_context_check_output(
                &initial,
                question(None),
                &admission(&initial, other)
            ),
            Err(AiSessionError::AdmissionMismatch)
        );
    }
    // The question pipeline's own output refuses these admissions too.
    assert_eq!(
        ai_session::decide_automatic_question_output(&initial, question(None), &review),
        Err(AiSessionError::AdmissionMismatch)
    );
    let mut other = question(None);
    other.owner_id = Uuid::from_u128(99);
    assert_eq!(
        ai_session::decide_automatic_answer_review_output(&initial, other.clone(), &review),
        Err(AiSessionError::OwnerMismatch)
    );
    assert_eq!(
        ai_session::decide_automatic_context_check_output(&initial, other, &check),
        Err(AiSessionError::OwnerMismatch)
    );
}

#[test]
fn automatic_review_and_check_admissions_debit_exactly_one_each() {
    let run = Some(Uuid::from_u128(70));
    let initial = AiSessionState {
        question_limit: 2,
        ..state()
    };
    for kind in [
        ModelCallKind::AutomaticAnswerReview,
        ModelCallKind::AutomaticContextCheck,
    ] {
        let events = admission_events(&initial, kind, run).expect("admitted");
        assert!(matches!(
            events.as_slice(),
            [AiSessionEvent::ModelCallAdmitted(AdmittedModelCall {
                used: 1,
                run_id: Some(_),
                ..
            })]
        ));
        assert_eq!(
            AdmittedModelCall::from_events(&events).map(|a| a.kind),
            Some(kind)
        );
    }
    // The last slot is taken and exhausts; nothing is admitted after it.
    let one = AiSessionState {
        question_limit: 1,
        ..state()
    };
    let events =
        admission_events(&one, ModelCallKind::AutomaticAnswerReview, run).expect("admitted");
    assert!(matches!(
        events.as_slice(),
        [
            AiSessionEvent::ModelCallAdmitted(AdmittedModelCall { used: 1, .. }),
            AiSessionEvent::QuestionBudgetExhausted { .. }
        ]
    ));
    let mut spent = Some(one);
    for event in &events {
        ai_session::evolve(&mut spent, event);
    }
    let spent = spent.expect("state");
    assert_eq!(
        admission_events(&spent, ModelCallKind::AutomaticContextCheck, run),
        Err(AiSessionError::BudgetExhausted)
    );
}

#[test]
fn every_model_call_kind_has_its_frozen_canonical_tag() {
    for (kind, tag) in [
        (ModelCallKind::PrivateQuestion, "PrivateQuestion"),
        (ModelCallKind::ShareSummary, "ShareSummary"),
        (ModelCallKind::BreadthDepthCheck, "BreadthDepthCheck"),
        (ModelCallKind::WordingClarification, "WordingClarification"),
        (ModelCallKind::ClaimDraftProposal, "ClaimDraftProposal"),
        (ModelCallKind::AutomaticQuestions, "AutomaticQuestions"),
        (
            ModelCallKind::AutomaticAnswerReview,
            "AutomaticAnswerReview",
        ),
        (
            ModelCallKind::AutomaticContextCheck,
            "AutomaticContextCheck",
        ),
        (ModelCallKind::ExpertSuggestion, "ExpertSuggestion"),
    ] {
        let mut encoder = CanonicalEncoder::new();
        kind.encode(&mut encoder);
        let mut expected = vec![1, b'e'];
        expected.extend((tag.len() as u64).to_be_bytes());
        expected.extend(tag.as_bytes());
        assert_eq!(encoder.finish().as_bytes(), expected.as_slice());
    }
}
