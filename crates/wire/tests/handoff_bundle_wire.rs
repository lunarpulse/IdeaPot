// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The handoff bundle v1: the exact bytes of a fixed bundle (a hand-written
//! golden file, never produced by the encoder under test), the field order,
//! the always-present `null`s, the enum spellings, the round trip, the
//! refusal of unknown fields and the absence of any identifier.
use ideapot_wire::{
    BundleAgreementStateV1, BundleAgreementV1, BundleArtifactKindV1, BundleArtifactV1,
    BundleClaimStateV1, BundleClientReviewStateV1, BundleClientReviewV1, BundleConceptV1,
    BundleEndV1, BundleEvidenceV1, BundleHandoffV1, BundleInvariantV1, BundleLineageV1,
    BundleMarkingV1, BundleMeaningV1, BundleOfficialV1, BundleOmissionKindV1, BundleOmissionV1,
    BundlePointKindV1, BundlePointStateV1, BundlePointV1, BundlePremiseV1, BundleRelationKindV1,
    BundleRelationV1, BundleScopeV1, BundleSourceV1, BundleTopicV1, HandoffBundleV1,
    HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire, HandoffSelectionWire,
    HANDOFF_BUNDLE_FORMAT, HANDOFF_BUNDLE_SCHEMA_VERSION, HANDOFF_SCOPE_NOTICE,
    HANDOFF_STATES_NOTICE,
};
use uuid::Uuid;

const GOLDEN: &str = include_str!("golden/handoff_bundle_v1.json");

fn fixture() -> HandoffBundleV1 {
    let text = |value: &str| value.to_owned();
    HandoffBundleV1 {
        schema_version: HANDOFF_BUNDLE_SCHEMA_VERSION,
        format: HANDOFF_BUNDLE_FORMAT.into(),
        handoff: BundleHandoffV1 {
            target: text("Implementation agent"),
            purpose: text("Plan the first slice.\nNo writes."),
        },
        topic: BundleTopicV1 {
            title: text("Launch plan"),
            purpose: text("Decide the launch scope"),
            context_version: 12,
        },
        allowed_scope: BundleScopeV1 {
            included: [
                "official-record-v2",
                "prd-draft-v1",
                "concept-1",
                "concept-2",
                "relation-1",
            ]
            .map(text)
            .to_vec(),
            grants_write: false,
            grants_execution: false,
            recallable: false,
            notice: HANDOFF_SCOPE_NOTICE.into(),
        },
        states_notice: HANDOFF_STATES_NOTICE.into(),
        official_record: Some(BundleOfficialV1 {
            official_version: 2,
            wording_version: 3,
            agreed_topic_version: 9,
            wording: text("Launch in two steps."),
            conditions: Some(text("Only after the pilot.")),
            uncertainty: None,
            agreement: BundleAgreementV1 {
                state: BundleAgreementStateV1::UnderReconsideration,
                agreed_members: 3,
                since_topic_version: Some(11),
            },
            client_review: BundleClientReviewV1 {
                state: BundleClientReviewStateV1::ConditionallyAccepted,
                official_version: Some(1),
            },
            invariants: vec![BundleInvariantV1 {
                number: 1,
                version: 2,
                statement: text("Never ship without review."),
            }],
            premises: vec![
                BundlePremiseV1 {
                    number: 1,
                    text: text("The pilot is complete."),
                    state: BundleClaimStateV1::VerifiedFact,
                    depth: 0,
                    condition: None,
                    evidence: vec![BundleEvidenceV1 {
                        title: text("Pilot notes"),
                        version: 1,
                    }],
                },
                BundlePremiseV1 {
                    number: 2,
                    text: text("Budget is available."),
                    state: BundleClaimStateV1::IfPremise,
                    depth: 1,
                    condition: Some(text("If finance confirms.")),
                    evidence: Vec::new(),
                },
            ],
            open_points: vec![
                BundlePointV1 {
                    kind: BundlePointKindV1::Objection,
                    text: text("Two steps is too slow."),
                    state: BundlePointStateV1::UnderReview,
                    disputes: None,
                },
                BundlePointV1 {
                    kind: BundlePointKindV1::Dispute,
                    text: text("One step is enough."),
                    state: BundlePointStateV1::Unresolved,
                    disputes: Some(text("Two steps are needed.")),
                },
                BundlePointV1 {
                    kind: BundlePointKindV1::ConditionalClaim,
                    text: text("Demand will triple."),
                    state: BundlePointStateV1::ConditionalAssumption,
                    disputes: None,
                },
            ],
        }),
        artifacts: vec![BundleArtifactV1 {
            kind: BundleArtifactKindV1::Prd,
            version: 1,
            marking: BundleMarkingV1::OfficialMarked,
            based_on_official_version: 2,
            generated_topic_version: 10,
            body: text("# PRD draft\n\n## Official decision\n\n> Launch in two steps.\n"),
            lineage: vec![
                BundleLineageV1 {
                    section: text("Official decision"),
                    source: text("Official wording"),
                    state: None,
                    version: Some(3),
                },
                BundleLineageV1 {
                    section: text("Conditions and uncertainty"),
                    source: text("Official uncertainty"),
                    state: Some(text("Unconfirmed")),
                    version: None,
                },
            ],
        }],
        concepts: vec![
            BundleConceptV1 {
                concept: 1,
                term: text("Launch"),
                meanings: vec![
                    BundleMeaningV1 {
                        meaning: 1,
                        version: 2,
                        text: text("Public availability."),
                        sources: vec![
                            BundleSourceV1::ClientStatement {
                                statement: 3,
                                version: 1,
                            },
                            BundleSourceV1::Material {
                                title: text("Pilot notes"),
                                version: 1,
                            },
                        ],
                    },
                    BundleMeaningV1 {
                        meaning: 2,
                        version: 1,
                        text: text("Internal rollout."),
                        sources: Vec::new(),
                    },
                ],
            },
            BundleConceptV1 {
                concept: 2,
                term: text("Beta"),
                meanings: vec![BundleMeaningV1 {
                    meaning: 3,
                    version: 1,
                    text: text("Invited users only."),
                    sources: Vec::new(),
                }],
            },
        ],
        relations: vec![BundleRelationV1 {
            relation: 1,
            version: 2,
            kind: BundleRelationKindV1::DependsOn,
            from: BundleEndV1 {
                concept: 1,
                meaning: 1,
                recorded_meaning_version: 1,
                current_meaning_version: 2,
            },
            to: BundleEndV1 {
                concept: 2,
                meaning: 3,
                recorded_meaning_version: 1,
                current_meaning_version: 1,
            },
            condition: None,
        }],
        omissions: vec![
            BundleOmissionV1 {
                kind: BundleOmissionKindV1::PremiseChain,
                count: 0,
            },
            BundleOmissionV1 {
                kind: BundleOmissionKindV1::Evidence,
                count: 2,
            },
        ],
    }
}

fn golden() -> &'static str {
    GOLDEN.trim_end_matches('\n')
}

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

#[test]
fn the_fixed_bundle_is_byte_identical_to_the_golden_file() {
    let encoded = fixture().to_pretty_json().expect("encode");
    assert_eq!(encoded, golden());
    assert!(
        GOLDEN.ends_with("}\n"),
        "the golden file ends with one line feed"
    );
    assert!(
        !encoded.ends_with('\n'),
        "the hash names the encoder's bytes, which end without a line feed"
    );
}

#[test]
fn the_golden_decodes_to_the_fixture_and_encodes_back_to_the_same_bytes() {
    let decoded: HandoffBundleV1 = serde_json::from_str(golden()).expect("decode");
    assert_eq!(decoded, fixture());
    assert_eq!(decoded.to_pretty_json().expect("encode"), golden());
}

#[test]
fn every_optional_field_serializes_as_null_and_the_order_is_declaration_order() {
    let json = golden();
    for null in [
        "\"uncertainty\": null",
        "\"condition\": null",
        "\"disputes\": null",
    ] {
        assert!(json.contains(null), "{null}");
    }
    let order = [
        "\"schema_version\"",
        "\"format\"",
        "\"handoff\"",
        "\"topic\"",
        "\"allowed_scope\"",
        "\"states_notice\"",
        "\"official_record\"",
        "\"artifacts\"",
        "\"concepts\"",
        "\"relations\"",
        "\"omissions\"",
    ];
    let positions: Vec<usize> = order
        .iter()
        .map(|key| json.find(key).unwrap_or_else(|| panic!("{key} is missing")))
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    // A bundle without an official record keeps the key as null.
    let mut bundle = fixture();
    bundle.official_record = None;
    assert!(bundle
        .to_pretty_json()
        .unwrap()
        .contains("\"official_record\": null"));
}

#[test]
fn enums_use_snake_case_spellings() {
    let json = golden();
    for spelled in [
        "\"under_reconsideration\"",
        "\"conditionally_accepted\"",
        "\"verified_fact\"",
        "\"if_premise\"",
        "\"under_review\"",
        "\"conditional_claim\"",
        "\"conditional_assumption\"",
        "\"official_marked\"",
        "\"client_statement\"",
        "\"depends_on\"",
        "\"premise_chain\"",
    ] {
        assert!(json.contains(spelled), "{spelled}");
    }
}

#[test]
fn the_bundle_holds_no_identifier_and_no_time() {
    assert!(!has_uuid(golden()));
    assert!(!golden().contains("_micros"));
    assert!(!golden().contains("handle"));
    assert!(
        has_uuid(&Uuid::from_u128(7).to_string()),
        "the scan is not vacuous"
    );
}

#[test]
fn unknown_fields_are_refused_at_every_level() {
    // One field of each struct, each unique in the golden text; an `extra`
    // field is added right after it.
    for field in [
        "\"format\": \"ideapot.handoff-bundle\"",
        "\"target\": \"Implementation agent\"",
        "\"title\": \"Launch plan\"",
        "\"recallable\": false",
        "\"wording_version\": 3",
        "\"agreed_members\": 3",
        "\"state\": \"conditionally_accepted\"",
        "\"statement\": \"Never ship without review.\"",
        "\"text\": \"The pilot is complete.\"",
        "\"text\": \"Two steps is too slow.\"",
        "\"marking\": \"official_marked\"",
        "\"source\": \"Official wording\"",
        "\"term\": \"Launch\"",
        "\"text\": \"Public availability.\"",
        "\"kind\": \"client_statement\"",
        "\"kind\": \"material\"",
        "\"relation\": 1",
        "\"current_meaning_version\": 2",
        "\"kind\": \"premise_chain\"",
    ] {
        assert_eq!(golden().matches(field).count(), 1, "{field} is not unique");
        let altered = golden().replacen(field, &format!("{field}, \"extra\": true"), 1);
        assert!(
            serde_json::from_str::<HandoffBundleV1>(&altered).is_err(),
            "{field}: an unknown field was accepted"
        );
    }
}

#[test]
fn the_request_names_items_by_kind_handles_and_versions_only() {
    let request = HandoffPreviewRequestWire {
        topic_id: Uuid::from_u128(1),
        target: "agent".into(),
        purpose: "plan".into(),
        items: vec![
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
                confirmed: false,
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
        ],
        redelivers: None,
    };
    let json = serde_json::to_string(&request).unwrap();
    assert_eq!(
        json,
        concat!(
            "{\"topic_id\":\"00000000-0000-0000-0000-000000000001\",",
            "\"target\":\"agent\",\"purpose\":\"plan\",\"items\":[",
            "{\"item\":{\"kind\":\"official_record\",\"official_version\":2},\"confirmed\":true},",
            "{\"item\":{\"kind\":\"artifact_draft\",\"artifact_kind\":\"prd\",\"version\":1},\"confirmed\":false},",
            "{\"item\":{\"kind\":\"concept\",\"concept\":1,\"meanings\":[{\"meaning\":2,\"version\":3}]},\"confirmed\":true},",
            "{\"item\":{\"kind\":\"relation\",\"relation\":4,\"version\":5},\"confirmed\":true}]}"
        )
    );
    assert_eq!(
        serde_json::from_str::<HandoffPreviewRequestWire>(&json).unwrap(),
        request
    );
    for bad in [
        json.replace("\"target\"", "\"extra\":1,\"target\""),
        json.replace("\"confirmed\":true", "\"confirmed\":true,\"extra\":1"),
        json.replace(
            "\"official_version\":2",
            "\"official_version\":2,\"extra\":1",
        ),
        json.replace("\"kind\":\"relation\"", "\"kind\":\"claim\""),
        json.replace("\"meaning\":2", "\"meaning\":2,\"extra\":1"),
        json.replace("\"artifact_kind\":\"prd\"", "\"artifact_kind\":\"wiki\""),
        json.replace("\"artifact_kind\":\"prd\"", "\"artifact_kind\":\"PRD\""),
    ] {
        assert!(
            serde_json::from_str::<HandoffPreviewRequestWire>(&bad).is_err(),
            "{bad}"
        );
    }
}
