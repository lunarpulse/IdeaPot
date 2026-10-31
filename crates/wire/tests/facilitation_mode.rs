// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::{AiSessionTurnWire, AskTopicAiRequestWire};

const LEGACY_REQUEST: &str =
    r#"{"session_id":"session","command_id":"command","question":"Question","objection_id":null}"#;
const LEGACY_ANSWER: &str = r#"{"evidence":["Evidence"],"hypotheses":[],"unknowns":[],"inaccessible_evidence_count":0,"follow_up":null,"partial_perspective":{"input_budget":null,"missing":[]}}"#;

#[test]
fn legacy_requests_and_turns_default_to_no_mode_without_changing_bytes() {
    let request: AskTopicAiRequestWire = serde_json::from_str(LEGACY_REQUEST).unwrap();
    assert_eq!(request.facilitation_mode, None);
    assert_eq!(serde_json::to_string(&request).unwrap(), LEGACY_REQUEST);
    let without_optional_fields: AskTopicAiRequestWire = serde_json::from_str(
        r#"{"session_id":"session","command_id":"command","question":"Question"}"#,
    )
    .unwrap();
    assert_eq!(without_optional_fields.objection_id, None);
    assert_eq!(without_optional_fields.facilitation_mode, None);

    let legacy_turn =
        format!(r#"{{"turn_id":"turn","question":"Question","answer":{LEGACY_ANSWER}}}"#);
    let turn: AiSessionTurnWire = serde_json::from_str(&legacy_turn).unwrap();
    assert_eq!(turn.facilitation_mode, None);
    assert_eq!(serde_json::to_string(&turn).unwrap(), legacy_turn);
}

#[test]
fn all_modes_round_trip_on_requests_and_owner_turns_only() {
    for mode in [
        "clarification",
        "conflict_detection",
        "minority_views",
        "insight_generation",
        "socratic",
    ] {
        let mut request: AskTopicAiRequestWire = serde_json::from_str(LEGACY_REQUEST).unwrap();
        request.facilitation_mode = Some(mode.into());
        let encoded = serde_json::to_string(&request).unwrap();
        assert!(encoded.contains(&format!(r#""facilitation_mode":"{mode}""#)));
        assert_eq!(
            serde_json::from_str::<AskTopicAiRequestWire>(&encoded).unwrap(),
            request
        );

        let mut turn = AiSessionTurnWire {
            turn_id: "turn".into(),
            question: "Question".into(),
            answer: serde_json::from_str(LEGACY_ANSWER).unwrap(),
            facilitation_mode: Some(mode.into()),
        };
        let encoded = serde_json::to_string(&turn).unwrap();
        assert!(encoded.contains(&format!(r#""facilitation_mode":"{mode}""#)));
        assert_eq!(
            serde_json::from_str::<AiSessionTurnWire>(&encoded).unwrap(),
            turn
        );
        assert_eq!(serde_json::to_string(&turn.answer).unwrap(), LEGACY_ANSWER);
        turn.facilitation_mode = None;
        assert!(!serde_json::to_string(&turn)
            .unwrap()
            .contains("facilitation_mode"));
    }
}
