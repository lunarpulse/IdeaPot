// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The concept-correction cause vocabulary: the strict kind × target
//! validity matrix, the canonical shape of the new target and cause, the two
//! new goldens (the topic context advance and the reconsideration opening it
//! causes), the serde shape, and that every earlier variant keeps its bytes.
use ideapot_domain::{
    agreement::reconsideration::{ReconsiderationEvent, ReconsiderationOpened},
    artifact::generated::PartCauseKind,
    canonicalize,
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    topic::TopicContextAdvanced,
    DomainEvent,
};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn encode_hex<T: CanonicalEncode>(value: &T) -> String {
    canonicalize(value)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn regen_or_assert(file: &str, actual: &str, expected: &str) {
    assert_eq!(
        actual,
        expected.trim(),
        "canonical golden mismatch for {file}"
    );
}

fn cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 3,
            meaning: 5,
        },
        event_id: id(40),
    }
}

const KINDS: [ChangeCauseKind; 10] = [
    ChangeCauseKind::MaterialRevised,
    ChangeCauseKind::MaterialWithdrawn,
    ChangeCauseKind::MaterialAccessLost,
    ChangeCauseKind::ClaimCorrected,
    ChangeCauseKind::InvariantRevised,
    ChangeCauseKind::PremiseChanged,
    ChangeCauseKind::ParticipationScopeAccepted,
    ChangeCauseKind::ClientStatementRecorded,
    ChangeCauseKind::ClientReviewRecorded,
    ChangeCauseKind::ConceptCorrected,
];

fn targets() -> [ChangeTarget; 8] {
    [
        ChangeTarget::Material { id: id(2) },
        ChangeTarget::Claim { id: id(2) },
        ChangeTarget::Invariant { id: id(2) },
        ChangeTarget::Decision { id: id(2) },
        ChangeTarget::ScopeObjection { id: id(2) },
        ChangeTarget::ClientStatement { id: id(2) },
        ChangeTarget::ClientReview { id: id(2) },
        ChangeTarget::ConceptMeaning {
            concept: 3,
            meaning: 5,
        },
    ]
}

/// The one target each kind names.
fn expected_target(kind: ChangeCauseKind, target: &ChangeTarget) -> bool {
    matches!(
        (kind, target),
        (
            ChangeCauseKind::MaterialRevised
                | ChangeCauseKind::MaterialWithdrawn
                | ChangeCauseKind::MaterialAccessLost,
            ChangeTarget::Material { .. }
        ) | (ChangeCauseKind::ClaimCorrected, ChangeTarget::Claim { .. })
            | (
                ChangeCauseKind::InvariantRevised,
                ChangeTarget::Invariant { .. }
            )
            | (
                ChangeCauseKind::PremiseChanged,
                ChangeTarget::Decision { .. }
            )
            | (
                ChangeCauseKind::ParticipationScopeAccepted,
                ChangeTarget::ScopeObjection { .. }
            )
            | (
                ChangeCauseKind::ClientStatementRecorded,
                ChangeTarget::ClientStatement { .. }
            )
            | (
                ChangeCauseKind::ClientReviewRecorded,
                ChangeTarget::ClientReview { .. }
            )
            | (
                ChangeCauseKind::ConceptCorrected,
                ChangeTarget::ConceptMeaning { .. }
            )
    )
}

#[test]
fn only_the_matching_kind_and_target_pair_is_a_valid_context_change() {
    for kind in KINDS {
        for target in targets() {
            let cause = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            let matched = expected_target(kind, &target);
            // A material cause carries the material and its version; every
            // other cause carries neither.
            let material = matches!(target, ChangeTarget::Material { .. });
            let (material_id, version) = if material {
                (Some(id(2)), Some(2))
            } else {
                (None, None)
            };
            assert_eq!(
                valid_context_change(material_id, version, Some(&cause)),
                matched,
                "{kind:?} × {target:?}"
            );
            if !material {
                // A non-material cause never carries a material or version.
                assert!(
                    !valid_context_change(Some(id(2)), None, Some(&cause)),
                    "{kind:?} × {target:?} with a material"
                );
                assert!(
                    !valid_context_change(None, Some(2), Some(&cause)),
                    "{kind:?} × {target:?} with a version"
                );
            }
        }
    }
}

#[test]
fn a_concept_cause_names_two_positive_numbers_and_no_material() {
    let valid = |concept, meaning, material: Option<Uuid>, version: Option<u64>| {
        valid_context_change(
            material,
            version,
            Some(&ChangeCause {
                kind: ChangeCauseKind::ConceptCorrected,
                target: ChangeTarget::ConceptMeaning { concept, meaning },
                event_id: id(9),
            }),
        )
    };
    assert!(valid(1, 1, None, None));
    assert!(!valid(0, 1, None, None), "concept 0");
    assert!(!valid(1, 0, None, None), "meaning 0");
    assert!(!valid(1, 1, Some(id(2)), None), "a material");
    assert!(!valid(1, 1, None, Some(2)), "a version");
    // No cause at all is the legacy material shape, which needs both.
    assert!(!valid_context_change(None, None, None));
}

#[test]
fn the_new_target_and_cause_encode_in_name_order_without_changing_the_others() {
    // The oracle builds the bytes by hand: the target's map holds `concept`,
    // `kind` and `meaning` in name order, the cause `event_id`, `kind` and
    // `target`.
    let mut target = CanonicalEncoder::new();
    target.begin_map();
    target.field("concept", &3u64);
    target.field("kind", "ConceptMeaning");
    target.field("meaning", &5u64);
    target.finish_map();
    assert_eq!(
        canonicalize(&ChangeTarget::ConceptMeaning {
            concept: 3,
            meaning: 5
        }),
        target.finish()
    );
    let mut tag = CanonicalEncoder::new();
    tag.encode_enum_tag("ConceptCorrected");
    assert_eq!(
        canonicalize(&ChangeCauseKind::ConceptCorrected),
        tag.finish()
    );
    let mut whole = CanonicalEncoder::new();
    whole.begin_map();
    whole.field("event_id", &id(40));
    whole.field("kind", &ChangeCauseKind::ConceptCorrected);
    whole.field(
        "target",
        &ChangeTarget::ConceptMeaning {
            concept: 3,
            meaning: 5,
        },
    );
    whole.finish_map();
    assert_eq!(canonicalize(&cause()), whole.finish());
    // Earlier variants keep their `id`/`kind` maps and tags.
    let mut claim = CanonicalEncoder::new();
    claim.begin_map();
    claim.field("id", &id(2));
    claim.field("kind", "Claim");
    claim.finish_map();
    assert_eq!(
        canonicalize(&ChangeTarget::Claim { id: id(2) }),
        claim.finish()
    );
    let mut review = CanonicalEncoder::new();
    review.encode_enum_tag("ClientReviewRecorded");
    assert_eq!(
        canonicalize(&ChangeCauseKind::ClientReviewRecorded),
        review.finish()
    );
}

#[test]
fn the_cause_serializes_as_externally_tagged_numbers() {
    let text = serde_json::to_string(&cause()).unwrap();
    assert_eq!(
        text,
        format!(
            r#"{{"kind":"ConceptCorrected","target":{{"ConceptMeaning":{{"concept":3,"meaning":5}}}},"event_id":"{}"}}"#,
            id(40)
        )
    );
    assert_eq!(serde_json::from_str::<ChangeCause>(&text).unwrap(), cause());
}

#[test]
fn the_concept_cause_advance_and_opening_replay_static_canonical_goldens() {
    let advanced = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(cause()),
        advanced_by: id(3),
    });
    regen_or_assert(
        "topic_context_advanced_concept_corrected.canonical.hex",
        &encode_hex(&advanced),
        include_str!("golden/topic_context_advanced_concept_corrected.canonical.hex"),
    );
    let opened = DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
        ReconsiderationOpened {
            reconsideration: 1,
            topic_id: id(1),
            decision_id: id(2),
            official_version: 1,
            official_event_id: id(3),
            agreed_topic_version: 8,
            topic_version: 10,
            causes: vec![cause()],
        },
    ));
    regen_or_assert(
        "agreement_reconsideration_opened_concept_corrected.canonical.hex",
        &encode_hex(&opened),
        include_str!("golden/agreement_reconsideration_opened_concept_corrected.canonical.hex"),
    );
}

#[test]
fn a_regenerated_part_records_a_concept_correction_by_numbers_only() {
    let kind = PartCauseKind::ConceptCorrected {
        concept: 3,
        meaning: 5,
        from_version: 1,
        to_version: 2,
    };
    // The oracle: a map of `concept`, `from_version`, `kind`, `meaning` and
    // `to_version` in name order, numbers and the tag only.
    let mut expected = CanonicalEncoder::new();
    expected.begin_map();
    expected.field("concept", &3u64);
    expected.field("from_version", &1u64);
    expected.field("kind", "ConceptCorrected");
    expected.field("meaning", &5u64);
    expected.field("to_version", &2u64);
    expected.finish_map();
    assert_eq!(canonicalize(&kind), expected.finish());
    let text = serde_json::to_string(&kind).unwrap();
    assert_eq!(
        text,
        r#"{"ConceptCorrected":{"concept":3,"meaning":5,"from_version":1,"to_version":2}}"#
    );
    assert_eq!(serde_json::from_str::<PartCauseKind>(&text).unwrap(), kind);
    // The earlier causes keep their bytes.
    let mut reconsideration = CanonicalEncoder::new();
    reconsideration.begin_map();
    reconsideration.field("kind", "ReconsiderationChange");
    reconsideration.field("number", &1u64);
    reconsideration.finish_map();
    assert_eq!(
        canonicalize(&PartCauseKind::ReconsiderationChange { number: 1 }),
        reconsideration.finish()
    );
}

/// A regeneration that records the concept correction as the cause of the
/// part it rendered again, with every field fixed by hand.
fn regenerated_by_a_correction() -> DomainEvent {
    use ideapot_domain::artifact::generated::{
        DraftPart, DraftPartsRegenerated, DraftSection, GeneratedArtifactEvent,
        GeneratedArtifactKind, LineageEntry, LineageSource, PartBasis, PartCause, DRAFT_SECTIONS,
    };
    use ideapot_domain::topic::ContentRef;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let basis = |rendered_version: u64| PartBasis {
        rendered_version,
        topic_version: 9 + rendered_version,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
    };
    let part = |section: DraftSection, rendered_version: u64| DraftPart {
        section,
        basis: basis(rendered_version),
        lineage: if section == DraftSection::Unconfirmed {
            Vec::new()
        } else {
            vec![LineageEntry {
                section,
                source: LineageSource::OfficialWording,
                event_id: id(100),
                content: Some(reference(21)),
                source_id: None,
                related_id: None,
                version: Some(1),
                state: None,
                member: None,
                statement: None,
            }]
        },
    };
    DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(
        DraftPartsRegenerated {
            topic_id: id(1),
            version: 2,
            base_version: 1,
            kind: GeneratedArtifactKind::Prd,
            regenerated_by: id(11),
            generated_topic_version: 11,
            body: reference(26),
            parts: DRAFT_SECTIONS
                .iter()
                .map(|section| {
                    part(
                        *section,
                        if *section == DraftSection::OpenDissent {
                            2
                        } else {
                            1
                        },
                    )
                })
                .collect(),
            causes: vec![PartCause {
                section: DraftSection::OpenDissent,
                event_id: Some(id(122)),
                kind: PartCauseKind::ConceptCorrected {
                    concept: 3,
                    meaning: 5,
                    from_version: 1,
                    to_version: 2,
                },
            }],
        },
    ))
}

#[test]
fn a_regeneration_caused_by_a_concept_correction_replays_its_static_golden() {
    regen_or_assert(
        "artifact_draft_parts_regenerated_concept_corrected.canonical.hex",
        &encode_hex(&regenerated_by_a_correction()),
        include_str!("golden/artifact_draft_parts_regenerated_concept_corrected.canonical.hex"),
    );
}
