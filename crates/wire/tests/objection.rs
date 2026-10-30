// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::workbench::ClaimWire;

#[test]
fn legacy_claim_bytes_remain_unchanged_when_objections_are_absent() {
    let legacy = r#"{"claim_id":"00000000-0000-0000-0000-000000000001","version":1,"body":"Claim","form":"Claim","state":"Uncertainty","contributor":"owner","evidence":[],"inaccessible_evidence_count":0,"condition":null,"scope":null,"review_history":[],"evidence_unavailable_count":0}"#;
    let claim: ClaimWire = serde_json::from_str(legacy).unwrap();
    assert!(claim.objections.is_empty());
    assert_eq!(serde_json::to_string(&claim).unwrap(), legacy);
}

#[test]
fn private_question_without_objection_selection_deserializes_as_ordinary_question() {
    let request: ideapot_wire::AskTopicAiRequestWire = serde_json::from_str(
        r#"{"session_id":"session","command_id":"command","question":"Ordinary question"}"#,
    )
    .unwrap();
    assert_eq!(request.objection_id, None);
    assert_eq!(request.question, "Ordinary question");
}
