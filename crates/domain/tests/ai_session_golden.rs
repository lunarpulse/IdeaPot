// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    ai_session::{AiSessionEvent, ExpertRequestScope},
    data_processing::{
        ApprovalCriteria, DataProcessingApprovalRevoked, DataProcessingApprovalSet,
        DataProcessingApproved,
    },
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
        (
            "data_processing_approval_set",
            encode_hex(&DataProcessingApprovalSet {
                topic_id: topic,
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: owner,
                criteria: ApprovalCriteria {
                    training_use_excluded: Some(true),
                    abuse_log_retention_accepted: Some(true),
                    abuse_log_note: Some("Reviewed provider terms.".into()),
                    subprocessors_reviewed_on: Some("2026-12-07".into()),
                },
            }),
            include_str!("golden/data_processing_approval_set.canonical.hex"),
        ),
        (
            "data_processing_approval_set_no_criteria",
            encode_hex(&DataProcessingApprovalSet {
                topic_id: topic,
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: owner,
                criteria: ApprovalCriteria::default(),
            }),
            include_str!("golden/data_processing_approval_set_no_criteria.canonical.hex"),
        ),
        (
            "data_processing_approval_revoked",
            encode_hex(&DataProcessingApprovalRevoked {
                topic_id: topic,
                provider: "openai".into(),
                purpose: "demo".into(),
                revoked_by: owner,
            }),
            include_str!("golden/data_processing_approval_revoked.canonical.hex"),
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

// An independent writer of the frozen canonical form (version byte, tagged
// values, 8-byte big-endian lengths, sorted map keys): the bytes of events that
// existed before the review and scope-check steps must not move.
fn ref_len(n: usize) -> Vec<u8> {
    (n as u64).to_be_bytes().to_vec()
}

fn ref_tagged(tag: u8, text: &str) -> Vec<u8> {
    let mut out = vec![1, tag];
    out.extend(ref_len(text.len()));
    out.extend(text.as_bytes());
    out
}

fn ref_uuid(n: u128) -> Vec<u8> {
    ref_tagged(b's', &Uuid::from_u128(n).hyphenated().to_string())
}

fn ref_u64(n: u64) -> Vec<u8> {
    ref_tagged(b'u', &n.to_string())
}

fn ref_content(n: u128) -> Vec<u8> {
    ref_map(vec![("content_id", ref_uuid(n)), ("version", ref_u64(1))])
}

fn ref_map(mut fields: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    fields.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = vec![1, b'm'];
    out.extend(ref_len(fields.len()));
    for (key, value) in fields {
        out.extend(ref_len(key.len()));
        out.extend(key.as_bytes());
        out.extend(ref_len(value.len()));
        out.extend(value);
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn existing_model_call_and_automatic_run_events_keep_their_canonical_bytes() {
    use ideapot_domain::{
        ai_session::{AdmittedModelCall, ModelCallKind},
        automatic_questions::{AutomaticRunEnd, AutomaticRunEvent},
    };
    for (kind, tag) in [
        (ModelCallKind::PrivateQuestion, "PrivateQuestion"),
        (ModelCallKind::ShareSummary, "ShareSummary"),
        (ModelCallKind::BreadthDepthCheck, "BreadthDepthCheck"),
        (ModelCallKind::WordingClarification, "WordingClarification"),
        (ModelCallKind::ClaimDraftProposal, "ClaimDraftProposal"),
        (ModelCallKind::AutomaticQuestions, "AutomaticQuestions"),
    ] {
        for run_id in [Some(Uuid::from_u128(52)), None] {
            let mut fields = vec![
                ("call_id", ref_uuid(50)),
                ("command_id", ref_uuid(51)),
                ("event_type", ref_tagged(b's', "ModelCallAdmitted")),
                ("kind", ref_tagged(b'e', tag)),
                ("session_id", ref_uuid(1)),
                ("used", ref_u64(1)),
            ];
            if run_id.is_some() {
                fields.push(("run_id", ref_uuid(52)));
            }
            assert_eq!(
                encode_hex(&AiSessionEvent::ModelCallAdmitted(AdmittedModelCall {
                    session_id: Uuid::from_u128(1),
                    call_id: Uuid::from_u128(50),
                    command_id: Uuid::from_u128(51),
                    kind,
                    run_id,
                    used: 1,
                })),
                hex(&ref_map(fields))
            );
        }
    }
    assert_eq!(
        encode_hex(&AiSessionEvent::ModelCallOutputRecorded {
            session_id: Uuid::from_u128(1),
            call_id: Uuid::from_u128(50),
            output_id: ContentRef {
                content_id: Uuid::from_u128(7),
                version: 1,
            },
        }),
        hex(&ref_map(vec![
            ("call_id", ref_uuid(50)),
            ("event_type", ref_tagged(b's', "ModelCallOutputRecorded")),
            ("output_id", ref_content(7)),
            ("session_id", ref_uuid(1)),
        ]))
    );
    // A run event wrapped in a session event encodes as the run event itself.
    let ended = AutomaticRunEvent::Ended {
        session_id: Uuid::from_u128(1),
        run_id: Uuid::from_u128(2),
        status: AutomaticRunEnd::Exhausted,
    };
    assert_eq!(
        encode_hex(&AiSessionEvent::AutomaticRun(ended)),
        hex(&ref_map(vec![
            ("event_type", ref_tagged(b's', "AutomaticRunEnded")),
            ("run_id", ref_uuid(2)),
            ("session_id", ref_uuid(1)),
            ("status", ref_tagged(b'e', "Exhausted")),
        ]))
    );
}
