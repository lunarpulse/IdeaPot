// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    ai_session::{self, AiSessionEvent, AiSessionState, AskQuestion, ComposeSummary},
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
