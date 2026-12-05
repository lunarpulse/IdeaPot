// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    ai_session::{AiSessionEvent, ExpertRequestScope},
    data_processing::DataProcessingApproved,
    topic::ContentRef,
};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn encode_hex(event: &impl CanonicalEncode) -> String {
    let mut encoder = CanonicalEncoder::new();
    event.encode(&mut encoder);
    encoder
        .finish()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn every_ai_and_processing_event_replays_static_canonical_goldens() {
    let session = Uuid::from_u128(1);
    let topic = Uuid::from_u128(2);
    let owner = Uuid::from_u128(3);
    let title = ContentRef {
        content_id: Uuid::from_u128(4),
        version: 1,
    };
    let purpose = ContentRef {
        content_id: Uuid::from_u128(5),
        version: 1,
    };
    let question = ContentRef {
        content_id: Uuid::from_u128(6),
        version: 1,
    };
    let answer = ContentRef {
        content_id: Uuid::from_u128(7),
        version: 1,
    };
    let cases = [
        (
            "ai_insight_recorded",
            encode_hex(&AiSessionEvent::InsightRecorded {
                session_id: session,
                owner_id: owner,
                insight_id: answer.content_id,
                body: answer.clone(),
            }),
            include_str!("golden/ai_insight_recorded.canonical.hex"),
        ),
        (
            "ai_summary_composed",
            encode_hex(&AiSessionEvent::SummaryComposed {
                session_id: session,
                owner_id: owner,
                summary_id: answer.content_id,
                turns: vec![answer.clone()],
                materials: vec![],
                output: answer.clone(),
            }),
            include_str!("golden/ai_summary_composed.canonical.hex"),
        ),
        (
            "ai_session_opened",
            encode_hex(&AiSessionEvent::SessionOpened {
                session_id: session,
                topic_id: topic,
                owner_id: owner,
                title: title.clone(),
                purpose: purpose.clone(),
                question_limit: 2,
            }),
            include_str!("golden/ai_session_opened.canonical.hex"),
        ),
        (
            "ai_question_answered",
            encode_hex(&AiSessionEvent::QuestionAnswered {
                session_id: session,
                owner_id: owner,
                question: question.clone(),
                answer: answer.clone(),
            }),
            include_str!("golden/ai_question_answered.canonical.hex"),
        ),
        (
            "ai_evidence_used",
            encode_hex(&AiSessionEvent::EvidenceUsed {
                output_id: answer.clone(),
                purpose: "private-question".into(),
                recipient_id: owner,
                model_id: "gpt-6-luna".into(),
                assembly_version: "ai-thin-v1".into(),
                used_content: vec![title.clone(), purpose.clone()],
                used_event_ids: vec![Uuid::from_u128(11)],
                authorization_position: 12,
                excluded_count: 0,
                excluded_reason: "none".into(),
                facilitation_mode: None,
            }),
            include_str!("golden/ai_evidence_used.canonical.hex"),
        ),
        (
            "ai_evidence_used_clarification",
            encode_hex(&AiSessionEvent::EvidenceUsed {
                output_id: answer.clone(),
                purpose: "private-question".into(),
                recipient_id: owner,
                model_id: "gpt-6-luna".into(),
                assembly_version: "ai-thin-v1".into(),
                used_content: vec![title.clone(), purpose.clone()],
                used_event_ids: vec![Uuid::from_u128(11)],
                authorization_position: 12,
                excluded_count: 0,
                excluded_reason: "none".into(),
                facilitation_mode: Some("clarification".into()),
            }),
            include_str!("golden/ai_evidence_used_clarification.canonical.hex"),
        ),
        (
            "ai_budget_debited",
            encode_hex(&AiSessionEvent::QuestionBudgetDebited {
                session_id: session,
                used: 1,
            }),
            include_str!("golden/ai_budget_debited.canonical.hex"),
        ),
        (
            "ai_budget_exhausted",
            encode_hex(&AiSessionEvent::QuestionBudgetExhausted {
                session_id: session,
            }),
            include_str!("golden/ai_budget_exhausted.canonical.hex"),
        ),
        (
            "ai_limit_raised",
            encode_hex(&AiSessionEvent::QuestionLimitRaised {
                session_id: session,
                new_limit: 3,
            }),
            include_str!("golden/ai_limit_raised.canonical.hex"),
        ),
        (
            "ai_session_resumed",
            encode_hex(&AiSessionEvent::AiSessionResumed {
                session_id: session,
                owner_id: owner,
            }),
            include_str!("golden/ai_session_resumed.canonical.hex"),
        ),
        (
            "ai_expert_request_recorded",
            encode_hex(&AiSessionEvent::ExpertRequestRecorded {
                session_id: session,
                owner_id: owner,
                request_id: Uuid::from_u128(21),
                topic_id: topic,
                recipient_id: Uuid::from_u128(22),
                question: question.clone(),
                reason: answer.clone(),
                scope: ExpertRequestScope::Recipient,
                context_topic_version: 9,
                source_turn_id: Uuid::from_u128(23),
            }),
            include_str!("golden/ai_expert_request_recorded.canonical.hex"),
        ),
        (
            "ai_expert_request_dispatched",
            encode_hex(&AiSessionEvent::ExpertRequestDispatched {
                session_id: session,
                request_id: Uuid::from_u128(21),
            }),
            include_str!("golden/ai_expert_request_dispatched.canonical.hex"),
        ),
        (
            "data_processing_approved",
            encode_hex(&DataProcessingApproved {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: owner,
                approved_topic_ids: vec![topic],
            }),
            include_str!("golden/data_processing_approved.canonical.hex"),
        ),
    ];
    for (name, actual, expected) in cases {
        regen_or_assert(&format!("{name}.canonical.hex"), &actual, expected);
    }
}

fn regen_or_assert(file: &str, actual: &str, expected: &str) {
    assert_eq!(
        actual,
        expected.trim(),
        "canonical golden mismatch for {file}"
    );
}

#[test]
fn topic_membership_events_replay_static_canonical_goldens() {
    use ideapot_domain::{
        topic::{TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved},
        DomainEvent,
    };
    let topic_id = Uuid::from_u128(2);
    let member_id = Uuid::from_u128(3);
    let cases = [
        (
            "topic_member_admitted",
            DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
                schema_version: 1,
                topic_id,
                member_id,
            }),
            include_str!("golden/topic_member_admitted.canonical.hex"),
        ),
        (
            "topic_member_removed",
            DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                schema_version: 1,
                topic_id,
                member_id,
            }),
            include_str!("golden/topic_member_removed.canonical.hex"),
        ),
        (
            "topic_member_related",
            DomainEvent::TopicMemberRelated(TopicMemberRelated {
                schema_version: 1,
                topic_id,
                member_id,
                reason: ContentRef {
                    content_id: Uuid::from_u128(4),
                    version: 1,
                },
            }),
            include_str!("golden/topic_member_related.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        let actual = encode_hex(&event);
        regen_or_assert(&format!("{name}.canonical.hex"), &actual, expected);
    }
}

#[test]
fn key_questions_adopted_replays_static_canonical_golden() {
    use ideapot_domain::ai_session::AdoptedKeyQuestion;
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let event = AiSessionEvent::KeyQuestionsAdopted {
        session_id: Uuid::from_u128(1),
        owner_id: Uuid::from_u128(3),
        set_id: Uuid::from_u128(40),
        source: reference(41),
        topic_version: 9,
        questions: vec![
            AdoptedKeyQuestion {
                question_id: Uuid::from_u128(42),
                proposal: 1,
                question: reference(43),
                edited: true,
                misunderstandings: vec![reference(44), reference(45)],
            },
            AdoptedKeyQuestion {
                question_id: Uuid::from_u128(46),
                proposal: 2,
                question: reference(47),
                edited: false,
                misunderstandings: vec![],
            },
        ],
    };
    regen_or_assert(
        "ai_key_questions_adopted.canonical.hex",
        &encode_hex(&event),
        include_str!("golden/ai_key_questions_adopted.canonical.hex"),
    );
}
#[test]
fn model_call_events_encode_deterministically_and_bind_every_field() {
    use ideapot_domain::ai_session::{AdmittedModelCall, ModelCallKind};
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let admitted = AdmittedModelCall {
        session_id: Uuid::from_u128(1),
        call_id: Uuid::from_u128(50),
        command_id: Uuid::from_u128(51),
        kind: ModelCallKind::AutomaticQuestions,
        run_id: Some(Uuid::from_u128(52)),
        used: 1,
    };
    let base = encode_hex(&AiSessionEvent::ModelCallAdmitted(admitted));
    assert_eq!(
        base,
        encode_hex(&AiSessionEvent::ModelCallAdmitted(admitted))
    );
    for changed in [
        AdmittedModelCall {
            session_id: Uuid::from_u128(2),
            ..admitted
        },
        AdmittedModelCall {
            call_id: Uuid::from_u128(53),
            ..admitted
        },
        AdmittedModelCall {
            command_id: Uuid::from_u128(53),
            ..admitted
        },
        AdmittedModelCall {
            kind: ModelCallKind::PrivateQuestion,
            ..admitted
        },
        AdmittedModelCall {
            run_id: None,
            ..admitted
        },
        AdmittedModelCall {
            used: 2,
            ..admitted
        },
    ] {
        assert_ne!(
            base,
            encode_hex(&AiSessionEvent::ModelCallAdmitted(changed))
        );
    }
    let linked = AiSessionEvent::ModelCallOutputRecorded {
        session_id: Uuid::from_u128(1),
        call_id: Uuid::from_u128(50),
        output_id: reference(7),
    };
    assert_ne!(base, encode_hex(&linked));
    assert_ne!(
        encode_hex(&linked),
        encode_hex(&AiSessionEvent::ModelCallOutputRecorded {
            session_id: Uuid::from_u128(1),
            call_id: Uuid::from_u128(50),
            output_id: reference(8),
        })
    );
}
