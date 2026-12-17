// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::{AiAnswerWire, AiStaleReasonWire, AiSummaryWire, SharingContentWire};

const LEGACY_ANSWER: &str = r#"{"evidence":["Evidence"],"hypotheses":[],"unknowns":[],"inaccessible_evidence_count":0,"follow_up":null,"partial_perspective":{"input_budget":null,"missing":[]}}"#;

#[test]
fn legacy_ai_and_shared_payloads_omit_empty_stale() {
    let answer: AiAnswerWire = serde_json::from_str(LEGACY_ANSWER).unwrap();
    assert!(answer.stale.is_empty());
    assert_eq!(serde_json::to_string(&answer).unwrap(), LEGACY_ANSWER);
    let summary = format!(
        r#"{{"summary_id":"summary","answer":{LEGACY_ANSWER},"inputs":[],"available":true}}"#
    );
    let decoded: AiSummaryWire = serde_json::from_str(&summary).unwrap();
    assert!(decoded.stale.is_empty());
    assert_eq!(serde_json::to_string(&decoded).unwrap(), summary);
    let shared = format!(
        r#"{{"kind":"Q&A","title":"Q&A","author":"Owner","body":"","question":"Question","answer":{LEGACY_ANSWER},"inputs":[],"material_metadata":null}}"#
    );
    let decoded: SharingContentWire = serde_json::from_str(&shared).unwrap();
    assert!(decoded.stale.is_empty());
    assert_eq!(serde_json::to_string(&decoded).unwrap(), shared);
}

#[test]
fn stale_wire_contains_only_explicit_reason_categories() {
    let reasons = [
        (AiStaleReasonWire::EvidenceRevised, "evidence_revised"),
        (AiStaleReasonWire::SourceWithdrawn, "source_withdrawn"),
        (
            AiStaleReasonWire::OriginalLocationUnavailable,
            "original_location_unavailable",
        ),
        (
            AiStaleReasonWire::DependsOnStaleAnswer,
            "depends_on_stale_answer",
        ),
        (AiStaleReasonWire::ClaimCorrected, "claim_corrected"),
        (AiStaleReasonWire::InvariantRevised, "invariant_revised"),
        (
            AiStaleReasonWire::SourceDeletionRequested,
            "source_deletion_requested",
        ),
    ];
    for (reason, encoded) in reasons {
        let json = format!("\"{encoded}\"");
        assert_eq!(serde_json::to_string(&reason).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<AiStaleReasonWire>(&json).unwrap(),
            reason
        );
    }
    let mut answer: AiAnswerWire = serde_json::from_str(LEGACY_ANSWER).unwrap();
    answer.stale = vec![AiStaleReasonWire::EvidenceRevised];
    let encoded = serde_json::to_string(&answer).unwrap();
    assert!(encoded.contains(r#""stale":["evidence_revised"]"#));
    assert_eq!(
        serde_json::from_str::<AiAnswerWire>(&encoded).unwrap(),
        answer
    );
}
