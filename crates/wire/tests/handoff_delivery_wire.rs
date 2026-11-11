// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The handoff export and delivery DTOs: round trips, exact key sets, the
//! always-present `null`s, the refusal of unknown request fields and the
//! absence of any UUID outside the two request identifiers.
use ideapot_wire::{
    BundleArtifactKindV1, HandoffCandidateWire, HandoffCandidatesWire, HandoffChangeWire,
    HandoffComparisonWire, HandoffDeliveryReceiptWire, HandoffDeliveryRecordWire,
    HandoffDeliveryRequestWire, HandoffExcludedWire, HandoffExportReceiptWire,
    HandoffExportRecordWire, HandoffExportRequestWire, HandoffIncludedWire, HandoffItemWire,
    HandoffMeaningWire, HandoffPreviewRequestWire, HandoffPreviewWire,
    HandoffRedeliveryPreviewWire, HandoffSelectionWire, HandoffSuccessorWire, HANDOFF_MAX_RECORDS,
};
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;

const SHA: &str = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
const TOPIC: Uuid = Uuid::from_u128(0x1111);
const COMMAND: Uuid = Uuid::from_u128(0x2222);

/// Whether `text` holds a canonical UUID spelling (8-4-4-4-12 hex digits).
fn has_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    let groups = [8usize, 4, 4, 4, 12];
    'start: for start in 0..bytes.len() {
        let mut at = start;
        for (index, length) in groups.iter().enumerate() {
            if index > 0 {
                if bytes.get(at) != Some(&b'-') {
                    continue 'start;
                }
                at += 1;
            }
            for _ in 0..*length {
                if !bytes.get(at).is_some_and(u8::is_ascii_hexdigit) {
                    continue 'start;
                }
                at += 1;
            }
        }
        return true;
    }
    false
}

fn keys_of<T: Serialize>(value: &T) -> Vec<String> {
    let mut keys: Vec<String> = serde_json::to_value(value)
        .expect("serializes")
        .as_object()
        .expect("an object")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + core::fmt::Debug>(value: &T) -> String {
    let text = serde_json::to_string(value).expect("serializes");
    let back: T = serde_json::from_str(&text).expect("deserializes");
    assert_eq!(&back, value);
    text
}

fn selections() -> Vec<HandoffSelectionWire> {
    vec![
        HandoffSelectionWire {
            item: HandoffItemWire::OfficialRecord {
                official_version: 2,
            },
            confirmed: true,
        },
        HandoffSelectionWire {
            item: HandoffItemWire::ArtifactDraft {
                artifact_kind: BundleArtifactKindV1::Prd,
                version: 1,
            },
            confirmed: true,
        },
        HandoffSelectionWire {
            item: HandoffItemWire::Concept {
                concept: 1,
                meanings: vec![HandoffMeaningWire {
                    meaning: 2,
                    version: 3,
                }],
            },
            confirmed: true,
        },
        HandoffSelectionWire {
            item: HandoffItemWire::Relation {
                relation: 4,
                version: 5,
            },
            confirmed: true,
        },
    ]
}

fn export_request() -> HandoffExportRequestWire {
    HandoffExportRequestWire {
        topic_id: TOPIC,
        command_id: COMMAND,
        target: "Implementation agent".into(),
        purpose: "Plan the first slice.".into(),
        items: selections(),
        bundle_sha256: SHA.into(),
        redelivers: None,
    }
}

fn delivery_request() -> HandoffDeliveryRequestWire {
    HandoffDeliveryRequestWire {
        topic_id: TOPIC,
        command_id: COMMAND,
        export: 3,
        delivered_on_micros: 1_719_360_000_000_000,
        acknowledged: true,
    }
}

fn export_receipt(bundle_json: Option<String>) -> HandoffExportReceiptWire {
    HandoffExportReceiptWire {
        export: 3,
        bundle_sha256: SHA.into(),
        bundle_json,
        cursor: "opaque-cursor".into(),
    }
}

fn delivery_receipt() -> HandoffDeliveryReceiptWire {
    HandoffDeliveryReceiptWire {
        delivery: 2,
        cursor: "opaque-cursor".into(),
    }
}

fn delivery_record() -> HandoffDeliveryRecordWire {
    HandoffDeliveryRecordWire {
        delivery: 2,
        confirmed_by: "bea".into(),
        delivered_on_micros: 1_719_360_000_000_000,
    }
}

fn export_record(delivery: Option<HandoffDeliveryRecordWire>) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        export: 3,
        context_version: 12,
        item_count: 4,
        exported_by: "ada".into(),
        exported_at_micros: 1_719_396_000_000_000,
        target: "Implementation agent".into(),
        purpose: "Plan the first slice.".into(),
        items: vec![
            "Official record v2".into(),
            "PRD draft v1".into(),
            "Concept 1 (1 meanings)".into(),
            "Relation 4 v5".into(),
        ],
        bundle_sha256: SHA.into(),
        delivery,
        item_refs: Vec::new(),
        redelivers: None,
        redelivered_as: Vec::new(),
        comparison: None,
    }
}

fn candidates() -> HandoffCandidatesWire {
    HandoffCandidatesWire {
        schema_version: 1,
        topic_version: 12,
        read_at_micros: 9,
        items: vec![HandoffCandidateWire {
            item: HandoffItemWire::OfficialRecord {
                official_version: 2,
            },
            title: "Official record v2".into(),
            lineage: "Based on 3 inputs".into(),
            note: None,
        }],
        records: vec![export_record(Some(delivery_record())), export_record(None)],
        records_total: 2,
        records_unavailable: false,
    }
}

fn preview(exportable: bool) -> HandoffPreviewWire {
    HandoffPreviewWire {
        schema_version: 1,
        topic_version: 12,
        read_at_micros: 9,
        included: vec![HandoffIncludedWire {
            title: "Official record v2".into(),
        }],
        excluded: if exportable {
            Vec::new()
        } else {
            vec![HandoffExcludedWire {
                title: "PRD draft v1".into(),
                reason: "Not included: external sharing was not confirmed for this item.".into(),
            }]
        },
        bundle_json: Some("{}".into()),
        bundle_sha256: Some(SHA.into()),
        exportable,
        redelivery: None,
    }
}

#[test]
fn the_record_limit_is_twenty() {
    assert_eq!(HANDOFF_MAX_RECORDS, 20);
}

#[test]
fn every_new_dto_round_trips() {
    round_trip(&export_request());
    round_trip(&delivery_request());
    round_trip(&export_receipt(Some(
        "{\n  \"schema_version\": 1\n}".into(),
    )));
    round_trip(&export_receipt(None));
    round_trip(&delivery_receipt());
    round_trip(&delivery_record());
    round_trip(&export_record(Some(delivery_record())));
    round_trip(&export_record(None));
    round_trip(&candidates());
    round_trip(&preview(true));
    round_trip(&preview(false));
}

#[test]
fn every_new_dto_has_its_exact_key_set() {
    assert_eq!(
        keys_of(&export_request()),
        [
            "bundle_sha256",
            "command_id",
            "items",
            "purpose",
            "target",
            "topic_id"
        ]
    );
    assert_eq!(
        keys_of(&delivery_request()),
        [
            "acknowledged",
            "command_id",
            "delivered_on_micros",
            "export",
            "topic_id"
        ]
    );
    assert_eq!(
        keys_of(&export_receipt(None)),
        ["bundle_json", "bundle_sha256", "cursor", "export"]
    );
    assert_eq!(keys_of(&delivery_receipt()), ["cursor", "delivery"]);
    assert_eq!(
        keys_of(&delivery_record()),
        ["confirmed_by", "delivered_on_micros", "delivery"]
    );
    let record_keys = [
        "bundle_sha256",
        "context_version",
        "delivery",
        "exported_at_micros",
        "exported_by",
        "item_count",
        "items",
        "purpose",
        "target",
    ];
    let mut expected: Vec<&str> = record_keys.to_vec();
    expected.push("export");
    expected.sort_unstable();
    assert_eq!(keys_of(&export_record(None)), expected);
    assert_eq!(keys_of(&export_record(Some(delivery_record()))), expected);
}

#[test]
fn the_candidate_read_and_the_preview_carry_their_new_fields() {
    let read = candidates();
    assert_eq!(
        keys_of(&read),
        [
            "items",
            "read_at_micros",
            "records",
            "records_total",
            "schema_version",
            "topic_version"
        ]
    );
    assert_eq!(
        keys_of(&read.items[0]),
        ["item", "lineage", "note", "title"]
    );
    assert_eq!(
        keys_of(&preview(true)),
        [
            "bundle_json",
            "bundle_sha256",
            "excluded",
            "exportable",
            "included",
            "read_at_micros",
            "schema_version",
            "topic_version"
        ]
    );
    let value = serde_json::to_value(preview(false)).unwrap();
    assert_eq!(value["exportable"], serde_json::json!(false));
    let value = serde_json::to_value(preview(true)).unwrap();
    assert_eq!(value["exportable"], serde_json::json!(true));
    // An empty topic still names both record fields.
    let empty = HandoffCandidatesWire {
        records: Vec::new(),
        records_total: 0,
        ..candidates()
    };
    let text = serde_json::to_string(&empty).unwrap();
    assert!(text.contains("\"records\":[]"), "{text}");
    assert!(text.contains("\"records_total\":0"), "{text}");
}

#[test]
fn records_unavailable_is_omitted_when_false_and_defaults_when_absent() {
    let unavailable = HandoffCandidatesWire {
        records: Vec::new(),
        records_total: 3,
        records_unavailable: true,
        ..candidates()
    };
    assert_eq!(
        keys_of(&unavailable),
        [
            "items",
            "read_at_micros",
            "records",
            "records_total",
            "records_unavailable",
            "schema_version",
            "topic_version"
        ]
    );
    let text = serde_json::to_string(&unavailable).unwrap();
    assert!(text.contains("\"records_unavailable\":true"), "{text}");
    round_trip(&unavailable);
    let available = serde_json::to_string(&candidates()).unwrap();
    assert!(!available.contains("records_unavailable"), "{available}");
    let read: HandoffCandidatesWire = serde_json::from_str(&available).unwrap();
    assert!(!read.records_unavailable);
}

#[test]
fn optional_fields_serialize_as_null() {
    let receipt = serde_json::to_string(&export_receipt(None)).unwrap();
    assert!(receipt.contains("\"bundle_json\":null"), "{receipt}");
    let record = serde_json::to_string(&export_record(None)).unwrap();
    assert!(record.contains("\"delivery\":null"), "{record}");
    let delivered = serde_json::to_value(export_record(Some(delivery_record()))).unwrap();
    assert_eq!(
        delivered["delivery"],
        serde_json::json!({
            "delivery": 2,
            "confirmed_by": "bea",
            "delivered_on_micros": 1_719_360_000_000_000_i64
        })
    );
}

#[test]
fn both_request_dtos_refuse_unknown_fields_at_every_level() {
    let export = serde_json::to_string(&export_request()).unwrap();
    assert!(serde_json::from_str::<HandoffExportRequestWire>(&export).is_ok());
    for bad in [
        export.replacen("\"target\"", "\"extra\":1,\"target\"", 1),
        export.replacen("\"confirmed\":true", "\"confirmed\":true,\"extra\":1", 1),
        export.replacen(
            "\"official_version\":2",
            "\"official_version\":2,\"extra\":1",
            1,
        ),
        export.replacen("\"meaning\":2", "\"meaning\":2,\"extra\":1", 1),
        export.replacen(
            "\"bundle_sha256\"",
            "\"bundle\":\"{}\",\"bundle_sha256\"",
            1,
        ),
        // A request field may not be smuggled in under another name.
        export.replacen("\"topic_id\"", "\"exported_by\":\"ada\",\"topic_id\"", 1),
    ] {
        assert_ne!(bad, export, "the mutation changed the text");
        assert!(
            serde_json::from_str::<HandoffExportRequestWire>(&bad).is_err(),
            "{bad}"
        );
    }
    // Every field is required.
    for field in ["topic_id", "command_id", "bundle_sha256", "items"] {
        let mut value = serde_json::to_value(export_request()).unwrap();
        value.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<HandoffExportRequestWire>(value).is_err(),
            "{field}"
        );
    }

    let delivery = serde_json::to_string(&delivery_request()).unwrap();
    assert!(serde_json::from_str::<HandoffDeliveryRequestWire>(&delivery).is_ok());
    for bad in [
        delivery.replacen("\"export\"", "\"extra\":1,\"export\"", 1),
        delivery.replacen("\"export\"", "\"bundle_sha256\":\"x\",\"export\"", 1),
        delivery.replacen("\"export\"", "\"confirmed_by\":\"bea\",\"export\"", 1),
    ] {
        assert_ne!(bad, delivery, "the mutation changed the text");
        assert!(
            serde_json::from_str::<HandoffDeliveryRequestWire>(&bad).is_err(),
            "{bad}"
        );
    }
    for field in [
        "topic_id",
        "command_id",
        "export",
        "delivered_on_micros",
        "acknowledged",
    ] {
        let mut value = serde_json::to_value(delivery_request()).unwrap();
        value.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<HandoffDeliveryRequestWire>(value).is_err(),
            "{field}"
        );
    }
}

#[test]
fn no_uuid_leaves_the_server_in_a_receipt_a_record_or_a_read() {
    assert!(has_uuid(&TOPIC.to_string()), "the scan is not vacuous");
    let texts = [
        serde_json::to_string(&export_receipt(Some("{}".into()))).unwrap(),
        serde_json::to_string(&export_receipt(None)).unwrap(),
        serde_json::to_string(&delivery_receipt()).unwrap(),
        serde_json::to_string(&delivery_record()).unwrap(),
        serde_json::to_string(&export_record(Some(delivery_record()))).unwrap(),
        serde_json::to_string(&candidates()).unwrap(),
        serde_json::to_string(&preview(true)).unwrap(),
        serde_json::to_string(&preview(false)).unwrap(),
    ];
    for text in texts {
        assert!(!has_uuid(&text), "{text}");
    }
}

#[test]
fn only_the_topic_and_command_ids_of_a_request_are_uuids() {
    for value in [
        serde_json::to_value(export_request()).unwrap(),
        serde_json::to_value(delivery_request()).unwrap(),
    ] {
        let object = value.as_object().unwrap();
        assert_eq!(object["topic_id"], TOPIC.to_string());
        assert_eq!(object["command_id"], COMMAND.to_string());
        let mut rest = object.clone();
        rest.remove("topic_id");
        rest.remove("command_id");
        let text = serde_json::to_string(&rest).unwrap();
        assert!(!has_uuid(&text), "{text}");
    }
}

#[test]
fn the_exact_request_bytes_are_stable() {
    assert_eq!(
        serde_json::to_string(&delivery_request()).unwrap(),
        concat!(
            "{\"topic_id\":\"00000000-0000-0000-0000-000000001111\",",
            "\"command_id\":\"00000000-0000-0000-0000-000000002222\",",
            "\"export\":3,\"delivered_on_micros\":1719360000000000,\"acknowledged\":true}"
        )
    );
    let export = serde_json::to_string(&export_request()).unwrap();
    assert!(
        export.starts_with(concat!(
            "{\"topic_id\":\"00000000-0000-0000-0000-000000001111\",",
            "\"command_id\":\"00000000-0000-0000-0000-000000002222\",",
            "\"target\":\"Implementation agent\",\"purpose\":\"Plan the first slice.\",\"items\":["
        )),
        "{export}"
    );
    assert!(
        export.ends_with(&format!("],\"bundle_sha256\":\"{SHA}\"}}")),
        "{export}"
    );
}

fn redelivered_record() -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        item_refs: vec![
            HandoffItemWire::OfficialRecord {
                official_version: 2,
            },
            HandoffItemWire::Relation {
                relation: 4,
                version: 5,
            },
        ],
        redelivers: Some(2),
        redelivered_as: vec![
            HandoffSuccessorWire {
                export: 4,
                delivered: true,
            },
            HandoffSuccessorWire {
                export: 5,
                delivered: false,
            },
        ],
        comparison: Some(HandoffComparisonWire {
            changes: vec![
                HandoffChangeWire {
                    item_title: "PRD draft v1".into(),
                    text: "PRD draft v1 needs review: Invariant 1 was revised: version 1 → 2."
                        .into(),
                    part: Some("undetermined".into()),
                },
                HandoffChangeWire {
                    item_title: "Official record v2".into(),
                    text: "Official record v2 is under reconsideration.".into(),
                    part: None,
                },
            ],
            withdrawn_sources: true,
            unavailable: false,
        }),
        ..export_record(Some(delivery_record()))
    }
}

fn redelivery_preview() -> HandoffPreviewWire {
    HandoffPreviewWire {
        redelivery: Some(HandoffRedeliveryPreviewWire {
            previous_export: 2,
            rows: vec![
                "Unchanged: Official record v2".into(),
                "Delivered: PRD draft v1 → Now: PRD draft v2".into(),
            ],
            identical: false,
        }),
        ..preview(true)
    }
}

#[test]
fn a_request_without_a_redelivery_keeps_its_bytes_and_a_redelivery_extends_them() {
    // Absent: not serialized, so the bytes of every earlier request hold, and
    // an earlier client's request still parses.
    let plain = serde_json::to_string(&export_request()).unwrap();
    assert!(!plain.contains("redelivers"), "{plain}");
    let parsed: HandoffExportRequestWire = serde_json::from_str(&plain).unwrap();
    assert_eq!(parsed.redelivers, None);
    let request = HandoffExportRequestWire {
        redelivers: Some(2),
        ..export_request()
    };
    let text = serde_json::to_string(&request).unwrap();
    assert!(
        text.ends_with(&format!("\"bundle_sha256\":\"{SHA}\",\"redelivers\":2}}")),
        "{text}"
    );
    round_trip(&request);
    assert_eq!(
        keys_of(&request),
        [
            "bundle_sha256",
            "command_id",
            "items",
            "purpose",
            "redelivers",
            "target",
            "topic_id"
        ]
    );
    // An unknown field is still refused next to it.
    let bad = text.replacen("\"redelivers\":2", "\"redelivers\":2,\"extra\":1", 1);
    assert!(serde_json::from_str::<HandoffExportRequestWire>(&bad).is_err());
    // A negative, fractional or textual number is not an export number.
    for bad in ["-1", "1.5", "\"1\"", "null "] {
        let text = plain.replacen(
            &format!("\"bundle_sha256\":\"{SHA}\""),
            &format!("\"bundle_sha256\":\"{SHA}\",\"redelivers\":{bad}"),
            1,
        );
        let parsed = serde_json::from_str::<HandoffExportRequestWire>(&text);
        if bad == "null " {
            assert_eq!(parsed.unwrap().redelivers, None);
        } else {
            assert!(parsed.is_err(), "{text}");
        }
    }

    let preview = HandoffPreviewRequestWire {
        topic_id: TOPIC,
        target: "agent".into(),
        purpose: "plan".into(),
        items: selections(),
        redelivers: None,
    };
    let plain = serde_json::to_string(&preview).unwrap();
    assert!(!plain.contains("redelivers"), "{plain}");
    let with = HandoffPreviewRequestWire {
        redelivers: Some(1),
        ..preview
    };
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.ends_with("\"redelivers\":1}"), "{text}");
    round_trip(&with);
    let bad = text.replacen("\"redelivers\":1", "\"redelivers\":1,\"extra\":1", 1);
    assert!(serde_json::from_str::<HandoffPreviewRequestWire>(&bad).is_err());
    assert_eq!(
        serde_json::from_str::<HandoffPreviewRequestWire>(&plain)
            .unwrap()
            .redelivers,
        None
    );
}

#[test]
fn a_record_without_a_chain_or_a_comparison_keeps_its_key_set() {
    let plain = [
        "bundle_sha256",
        "context_version",
        "delivery",
        "export",
        "exported_at_micros",
        "exported_by",
        "item_count",
        "items",
        "purpose",
        "target",
    ];
    assert_eq!(keys_of(&export_record(None)), plain);
    assert_eq!(keys_of(&export_record(Some(delivery_record()))), plain);
    let text = serde_json::to_string(&export_record(None)).unwrap();
    for field in ["item_refs", "redelivers", "redelivered_as", "comparison"] {
        assert!(!text.contains(field), "{field}: {text}");
    }
    // An earlier read without any of them still parses.
    let read: HandoffExportRecordWire = serde_json::from_str(&text).unwrap();
    assert_eq!(read, export_record(None));
    let preview = serde_json::to_string(&preview(true)).unwrap();
    assert!(!preview.contains("redelivery"), "{preview}");
}

#[test]
fn the_chain_and_the_comparison_have_their_exact_key_sets_and_round_trip() {
    let record = redelivered_record();
    round_trip(&record);
    assert_eq!(
        keys_of(&record),
        [
            "bundle_sha256",
            "comparison",
            "context_version",
            "delivery",
            "export",
            "exported_at_micros",
            "exported_by",
            "item_count",
            "item_refs",
            "items",
            "purpose",
            "redelivered_as",
            "redelivers",
            "target"
        ]
    );
    let comparison = record.comparison.as_ref().unwrap();
    assert_eq!(
        keys_of(comparison),
        ["changes", "withdrawn_sources"],
        "unavailable is omitted when false"
    );
    assert_eq!(
        keys_of(&comparison.changes[0]),
        ["item_title", "part", "text"]
    );
    assert_eq!(
        keys_of(&comparison.changes[1]),
        ["item_title", "text"],
        "a change without a part has no part key"
    );
    assert_eq!(keys_of(&record.redelivered_as[0]), ["delivered", "export"]);
    // A comparison that could not be assessed says so; it is never empty-and-fine.
    let unavailable = HandoffComparisonWire {
        changes: Vec::new(),
        withdrawn_sources: false,
        unavailable: true,
    };
    round_trip(&unavailable);
    assert_eq!(
        keys_of(&unavailable),
        ["changes", "unavailable", "withdrawn_sources"]
    );
    let read: HandoffComparisonWire =
        serde_json::from_str(r#"{"changes":[],"withdrawn_sources":false}"#).unwrap();
    assert!(!read.unavailable);

    let preview = redelivery_preview();
    round_trip(&preview);
    assert_eq!(
        keys_of(&preview),
        [
            "bundle_json",
            "bundle_sha256",
            "excluded",
            "exportable",
            "included",
            "read_at_micros",
            "redelivery",
            "schema_version",
            "topic_version"
        ]
    );
    assert_eq!(
        keys_of(preview.redelivery.as_ref().unwrap()),
        ["identical", "previous_export", "rows"]
    );
}

#[test]
fn the_chain_and_the_comparison_carry_no_uuid() {
    for text in [
        serde_json::to_string(&redelivered_record()).unwrap(),
        serde_json::to_string(&redelivery_preview()).unwrap(),
        serde_json::to_string(&HandoffCandidatesWire {
            records: vec![redelivered_record()],
            records_total: 1,
            ..candidates()
        })
        .unwrap(),
    ] {
        assert!(!has_uuid(&text), "{text}");
    }
}
