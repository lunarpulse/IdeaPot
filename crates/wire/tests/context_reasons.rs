// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::{agreement::DecisionContextChangeWire, understanding::AlignmentCheckWire};

const LEGACY_CHECK: &str = r#"{"alignment_id":"00000000-0000-0000-0000-000000000001","topic_version":3,"answers":[],"reason":"Checked previous context","outcome":"Aligned","recorded_at_micros":0,"invalidation":null,"context_changed":true}"#;
const LEGACY_CONTEXT_CHANGE: &str =
    r#"{"since_topic_version":3,"changes":[],"other_topic_changes":true}"#;

#[test]
fn legacy_alignment_check_defaults_reasons_and_omits_empty_field() {
    let check: AlignmentCheckWire = serde_json::from_str(LEGACY_CHECK).unwrap();
    assert!(check.invalidation_reasons.is_empty());
    assert_eq!(serde_json::to_string(&check).unwrap(), LEGACY_CHECK);

    let explicit_empty = format!(
        r#"{},"invalidation_reasons":[]}}"#,
        LEGACY_CHECK.strip_suffix('}').unwrap()
    );
    let decoded: AlignmentCheckWire = serde_json::from_str(&explicit_empty).unwrap();
    assert_eq!(decoded, check);
    assert_eq!(serde_json::to_string(&decoded).unwrap(), LEGACY_CHECK);
}

#[test]
fn alignment_check_round_trips_ordered_display_reasons() {
    let mut check: AlignmentCheckWire = serde_json::from_str(LEGACY_CHECK).unwrap();
    check.invalidation_reasons = vec![
        "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty".into(),
        "Invariant “Keep the audit trail” was revised to v2".into(),
    ];
    let encoded = serde_json::to_string(&check).unwrap();
    assert!(encoded.contains(r#""invalidation_reasons":["#));
    let decoded: AlignmentCheckWire = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, check);
}

#[test]
fn legacy_decision_context_defaults_reasons_and_omits_empty_field() {
    let change: DecisionContextChangeWire = serde_json::from_str(LEGACY_CONTEXT_CHANGE).unwrap();
    assert!(change.reasons.is_empty());
    assert_eq!(
        serde_json::to_string(&change).unwrap(),
        LEGACY_CONTEXT_CHANGE
    );

    let explicit_empty = format!(
        r#"{},"reasons":[]}}"#,
        LEGACY_CONTEXT_CHANGE.strip_suffix('}').unwrap()
    );
    let decoded: DecisionContextChangeWire = serde_json::from_str(&explicit_empty).unwrap();
    assert_eq!(decoded, change);
    assert_eq!(
        serde_json::to_string(&decoded).unwrap(),
        LEGACY_CONTEXT_CHANGE
    );
}

#[test]
fn decision_context_round_trips_ordered_display_reasons() {
    let mut change: DecisionContextChangeWire =
        serde_json::from_str(LEGACY_CONTEXT_CHANGE).unwrap();
    change.reasons = vec![
        "A claim was corrected after an objection: “Pilot is safe” Fact → Uncertainty".into(),
        "Invariant “Keep the audit trail” was revised to v2".into(),
    ];
    let encoded = serde_json::to_string(&change).unwrap();
    assert!(encoded.contains(r#""reasons":["#));
    let decoded: DecisionContextChangeWire = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, change);
}
