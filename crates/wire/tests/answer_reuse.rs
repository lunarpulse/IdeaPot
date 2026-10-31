// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::{AiAnswerWire, ReuseCandidateWire, ReuseContextChangeWire, ReuseSourceWire};

#[test]
fn candidates_round_trip_with_typed_source_and_visible_change_categories() {
    for (source, encoded_source) in [
        (ReuseSourceWire::Own, "own"),
        (ReuseSourceWire::Shared, "shared"),
    ] {
        let candidate = ReuseCandidateWire {
            session_id: "session".into(),
            turn_id: "turn".into(),
            source,
            author: if source == ReuseSourceWire::Own {
                "You"
            } else {
                "Member"
            }
            .into(),
            question: "What matters here?".into(),
            facilitation_mode: Some("clarification".into()),
            answer: AiAnswerWire {
                evidence: vec!["Recorded input".into()],
                hypotheses: Vec::new(),
                unknowns: Vec::new(),
                inaccessible_evidence_count: 0,
                follow_up: None,
                partial_perspective: Default::default(),
                stale: Vec::new(),
            },
            changed_context: vec![
                ReuseContextChangeWire::Claim,
                ReuseContextChangeWire::Invariant,
                ReuseContextChangeWire::Material,
            ],
        };
        let encoded = serde_json::to_string(&candidate).unwrap();
        assert!(encoded.contains(&format!(r#""source":"{encoded_source}""#)));
        assert!(encoded.contains(r#""changed_context":["claim","invariant","material"]"#));
        assert_eq!(
            serde_json::from_str::<ReuseCandidateWire>(&encoded).unwrap(),
            candidate
        );
    }
}

#[test]
fn unselected_mode_is_optional_and_does_not_change_the_answer_contract() {
    let encoded = r#"{"session_id":"session","turn_id":"turn","source":"own","author":"You","question":"Question","answer":{"evidence":[],"hypotheses":[],"unknowns":[],"inaccessible_evidence_count":0,"follow_up":null},"changed_context":[]}"#;
    let candidate: ReuseCandidateWire = serde_json::from_str(encoded).unwrap();
    assert_eq!(candidate.facilitation_mode, None);
    assert!(!serde_json::to_string(&candidate)
        .unwrap()
        .contains("facilitation_mode"));
    assert!(candidate.answer.stale.is_empty());
    assert!(candidate.answer.partial_perspective.missing.is_empty());
}

#[test]
fn question_normalization_is_shared_unicode_exact_matching() {
    for (question, expected) in [
        ("  ＷＨＡＴ　matters\\there？！ 。 ", "what matters\\there"),
        ("  ＷＨＡＴ　matters\there？！ 。 ", "what matters here"),
        ("Straße?", "strasse"),
        ("ΟΣ.", "οσ"),
        ("ﬃ", "ffi"),
        ("a \n\t b! ? 。 ", "a b"),
        ("  ?!。？！  ", ""),
        ("One, two: three;", "one, two: three;"),
    ] {
        assert_eq!(ideapot_wire::normalize_reuse_question(question), expected);
    }
    assert_eq!(
        ideapot_wire::normalize_reuse_question("ﬃ").chars().count(),
        3
    );
    assert_eq!(
        ideapot_wire::normalize_reuse_question("ß?!")
            .chars()
            .count(),
        2
    );
    assert_ne!(
        ideapot_wire::normalize_reuse_question("What matters?"),
        ideapot_wire::normalize_reuse_question("What is important?")
    );
}
