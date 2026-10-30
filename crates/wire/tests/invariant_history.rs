// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_wire::workbench::{InvariantHistoryWire, InvariantWire};

#[test]
fn invariant_history_preserves_original_values_optional_reason_and_actor_time() {
    let legacy = r#"{"invariant_id":"00000000-0000-0000-0000-000000000001","version":1,"statement":"Original requirement","source":"Policy","applicability":"Every release","status":"Proposed","latest_change":null}"#;
    let mut invariant: InvariantWire = serde_json::from_str(legacy).unwrap();
    assert!(invariant.history.is_empty());
    assert_eq!(serde_json::to_string(&invariant).unwrap(), legacy);
    invariant.history = vec![
        InvariantHistoryWire {
            version: 1,
            statement: "Original requirement".into(),
            source: "Policy".into(),
            applicability: "Every release".into(),
            reason: None,
            changed_by: "proposer".into(),
            changed_at_micros: 100,
        },
        InvariantHistoryWire {
            version: 2,
            statement: "Revised requirement".into(),
            source: "Revised policy".into(),
            applicability: "Published releases".into(),
            reason: Some("Clarify scope".into()),
            changed_by: "reviser".into(),
            changed_at_micros: 200,
        },
    ];
    let encoded = serde_json::to_string(&invariant).unwrap();
    let decoded: InvariantWire = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, invariant);
    assert!(decoded.history[0].reason.is_none());
    assert_eq!(decoded.history[1].reason.as_deref(), Some("Clarify scope"));
}
