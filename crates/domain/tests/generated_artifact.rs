// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Generated artifacts: the golden and wire shape, the stream id, the
//! generate decision and the generated-stream fold.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{decision_stream_id, official_stream_id},
    artifact::generated::*,
    canonicalize,
    claim::{EpistemicState, ObjectionStatus},
    client_relay::client_relay_stream_id,
    execution::execution_stream_id,
    topic::{scope_objection::scope_objection_stream_id, ContentRef},
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

const TOPIC: Uuid = Uuid::from_u128(1);
const MEMBER: Uuid = Uuid::from_u128(11);
const OUTSIDER: Uuid = Uuid::from_u128(15);

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}

fn encode_hex<T: CanonicalEncode>(value: &T) -> String {
    canonicalize(value)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: BTreeSet::from([MEMBER]),
        related: BTreeSet::new(),
        version: 9,
    }
}

fn entry(section: DraftSection, source: LineageSource) -> LineageEntry {
    LineageEntry {
        section,
        source,
        event_id: id(100),
        content: None,
        source_id: None,
        related_id: None,
        version: None,
        state: None,
        member: None,
        statement: None,
    }
}

fn lineage() -> Vec<LineageEntry> {
    vec![
        LineageEntry {
            content: Some(r(21, 1)),
            ..entry(
                DraftSection::OfficialDecision,
                LineageSource::OfficialWording,
            )
        },
        LineageEntry {
            member: Some(id(12)),
            statement: Some(id(13)),
            ..entry(
                DraftSection::OfficialDecision,
                LineageSource::OfficialAgreement,
            )
        },
        LineageEntry {
            content: Some(r(22, 1)),
            source_id: Some(id(30)),
            version: Some(2),
            state: Some(LineageState::Epistemic(EpistemicState::IfPremise)),
            ..entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::PremiseClaim,
            )
        },
        LineageEntry {
            content: Some(r(23, 1)),
            source_id: Some(id(31)),
            version: Some(3),
            ..entry(DraftSection::PremisesAndEvidence, LineageSource::Evidence)
        },
        LineageEntry {
            content: Some(r(24, 1)),
            source_id: Some(id(32)),
            member: Some(id(14)),
            state: Some(LineageState::Objection(ObjectionStatus::Unresolved)),
            ..entry(DraftSection::OpenDissent, LineageSource::Objection)
        },
        LineageEntry {
            state: Some(LineageState::Omitted {
                kind: OmissionKind::OpenPoints,
                count: 3,
            }),
            ..entry(DraftSection::OpenDissent, LineageSource::Omission)
        },
        LineageEntry {
            state: Some(LineageState::Unconfirmed),
            ..entry(DraftSection::Unconfirmed, LineageSource::OfficialConditions)
        },
    ]
}

fn golden() -> DraftGenerated {
    DraftGenerated {
        topic_id: TOPIC,
        version: 1,
        kind: GeneratedArtifactKind::Prd,
        generated_by: MEMBER,
        generated_topic_version: 9,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        body: r(20, 1),
        lineage: lineage(),
    }
}

fn command(state_lineage: Vec<LineageEntry>) -> GenerateDraft {
    GenerateDraft {
        topic_id: TOPIC,
        generated_by: MEMBER,
        kind: GeneratedArtifactKind::Prd,
        generated_topic_version: 9,
        official: Some(OfficialBasis {
            event_id: id(100),
            official_version: 1,
            wording_version: 1,
            topic_version: 7,
        }),
        body: r(20, 1),
        lineage: state_lineage,
    }
}

#[test]
fn the_draft_replays_the_static_canonical_golden() {
    let event = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(golden()));
    assert_eq!(
        encode_hex(&event),
        include_str!("golden/artifact_draft_generated.canonical.hex").trim(),
        "canonical golden mismatch for artifact_draft_generated"
    );
}

/// The same draft as the golden, with the impact lineage entry 2 records:
/// the marker, an invariant and its omission, a client statement citation
/// and its omission.
fn impact_lineage_golden() -> DraftGenerated {
    let mut draft = golden();
    let at = draft
        .lineage
        .iter()
        .position(|entry| entry.section == DraftSection::OpenDissent)
        .expect("open dissent starts");
    let premises = draft
        .lineage
        .iter()
        .position(|entry| entry.source == LineageSource::PremiseClaim)
        .expect("a premise");
    let citation = LineageEntry {
        source_id: Some(id(60)),
        related_id: Some(draft.lineage[premises].source_id.expect("claim")),
        version: Some(2),
        event_id: id(106),
        ..entry(
            DraftSection::PremisesAndEvidence,
            LineageSource::ClientCitation,
        )
    };
    let omitted = |kind, count| LineageEntry {
        state: Some(LineageState::Omitted { kind, count }),
        ..entry(DraftSection::PremisesAndEvidence, LineageSource::Omission)
    };
    let impact = vec![
        LineageEntry {
            version: Some(1),
            ..entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::ImpactBasis,
            )
        },
        LineageEntry {
            content: Some(r(61, 3)),
            source_id: Some(id(62)),
            version: Some(3),
            event_id: id(105),
            ..entry(DraftSection::PremisesAndEvidence, LineageSource::Invariant)
        },
        omitted(OmissionKind::Invariants, 2),
    ];
    draft
        .lineage
        .splice(at..at, [citation, omitted(OmissionKind::Citations, 4)]);
    draft.lineage.splice(premises..premises, impact);
    draft
}

#[test]
fn the_impact_lineage_draft_replays_its_own_golden() {
    let draft = impact_lineage_golden();
    let event = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft));
    assert_eq!(
        encode_hex(&event),
        include_str!("golden/artifact_draft_generated_impact_lineage.canonical.hex").trim(),
        "canonical golden mismatch for artifact_draft_generated_impact_lineage"
    );
}

#[test]
fn the_impact_lineage_round_trips_and_the_earlier_golden_is_unchanged() {
    let event = GeneratedArtifactEvent::DraftGenerated(impact_lineage_golden());
    let json = serde_json::to_string(&event).expect("serialize");
    let back: GeneratedArtifactEvent = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, event);
    // A draft recorded before the impact lineage has none of its entries
    // and keeps its bytes.
    let earlier = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(golden()));
    assert!(!golden().lineage.iter().any(|entry| matches!(
        entry.source,
        LineageSource::ImpactBasis | LineageSource::Invariant | LineageSource::ClientCitation
    )));
    assert_eq!(
        encode_hex(&earlier),
        include_str!("golden/artifact_draft_generated.canonical.hex").trim()
    );
    let stream = GeneratedArtifactState::default();
    let mut state = stream.clone();
    evolve(
        &mut state,
        id(900),
        &GeneratedArtifactEvent::DraftGenerated(impact_lineage_golden()),
    )
    .expect("the fold keeps a draft with the impact lineage");
    assert_eq!(state.drafts.len(), 1);
}

#[test]
fn the_domain_event_nests_the_generated_event_under_its_own_key() {
    let inner = GeneratedArtifactEvent::DraftGenerated(golden());
    let event = DomainEvent::GeneratedArtifact(inner.clone());
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("GeneratedArtifact", &inner);
    encoder.finish_map();
    assert_eq!(canonicalize(&event), encoder.finish());
    assert_eq!(inner.topic_id(), TOPIC);
}

#[test]
fn the_draft_round_trips_through_serde() {
    let event = GeneratedArtifactEvent::DraftGenerated(golden());
    let json = serde_json::to_string(&event).expect("serialize");
    assert!(json.starts_with(r#"{"DraftGenerated":"#));
    let back: GeneratedArtifactEvent = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, event);
}

#[test]
fn the_stream_is_the_topics_own_and_apart_from_every_other_namespace() {
    let stream = generated_artifact_stream_id(TOPIC);
    assert_eq!(stream, generated_artifact_stream_id(TOPIC));
    assert_ne!(stream, generated_artifact_stream_id(id(2)));
    for other in [
        TOPIC,
        decision_stream_id(TOPIC),
        official_stream_id(TOPIC),
        execution_stream_id(TOPIC),
        scope_objection_stream_id(TOPIC),
        client_relay_stream_id(TOPIC),
    ] {
        assert_ne!(stream, other);
    }
}

#[test]
fn enum_tags_and_sections_are_frozen_and_ordered() {
    for (actual, expected) in [
        (encode_hex(&GeneratedArtifactKind::Prd), "Prd"),
        (encode_hex(&GeneratedArtifactKind::Ux), "Ux"),
        (
            encode_hex(&GeneratedArtifactKind::Architecture),
            "Architecture",
        ),
        (encode_hex(&GeneratedArtifactKind::Epic), "Epic"),
        (encode_hex(&GeneratedArtifactKind::Story), "Story"),
        (encode_hex(&DraftSection::OpenDissent), "OpenDissent"),
        (encode_hex(&LineageSource::Evidence), "Evidence"),
        (encode_hex(&OmissionKind::PremiseChain), "PremiseChain"),
        (encode_hex(&OmissionKind::Invariants), "Invariants"),
        (encode_hex(&OmissionKind::Citations), "Citations"),
        (encode_hex(&LineageSource::Invariant), "Invariant"),
        (encode_hex(&LineageSource::ClientCitation), "ClientCitation"),
        (encode_hex(&LineageSource::ImpactBasis), "ImpactBasis"),
    ] {
        let tag = expected
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert!(actual.ends_with(&tag), "{expected}: {actual}");
    }
    assert!(DraftSection::OfficialDecision < DraftSection::ConditionsAndUncertainty);
    assert!(DraftSection::PremisesAndEvidence < DraftSection::OpenDissent);
    assert!(DraftSection::OpenDissent < DraftSection::Unconfirmed);
}

#[test]
fn a_member_generates_draft_one_from_an_official_record() {
    let state = GeneratedArtifactState::default();
    let draft = decide_generate(&state, &facts(), command(lineage())).expect("draft");
    assert_eq!(draft, golden());
}

#[test]
fn decide_refuses_outsiders_missing_official_and_bad_input() {
    let state = GeneratedArtifactState::default();
    let mut outsider = command(lineage());
    outsider.generated_by = OUTSIDER;
    assert_eq!(
        decide_generate(&state, &facts(), outsider),
        Err(GeneratedArtifactError::NotMember)
    );
    let mut other_topic = command(lineage());
    other_topic.topic_id = id(2);
    assert_eq!(
        decide_generate(&state, &facts(), other_topic),
        Err(GeneratedArtifactError::NotMember)
    );
    let mut none = command(lineage());
    none.official = None;
    assert_eq!(
        decide_generate(&state, &facts(), none),
        Err(GeneratedArtifactError::NoOfficial)
    );
    let mut zero_body = command(lineage());
    zero_body.body.version = 0;
    assert_eq!(
        decide_generate(&state, &facts(), zero_body),
        Err(GeneratedArtifactError::InvalidReference)
    );
    let mut zero_entry = command(lineage());
    zero_entry.lineage[0].content = Some(r(21, 0));
    assert_eq!(
        decide_generate(&state, &facts(), zero_entry),
        Err(GeneratedArtifactError::InvalidReference)
    );
    assert_eq!(
        decide_generate(&state, &facts(), command(Vec::new())),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let mut unordered = lineage();
    unordered.swap(0, 6);
    assert_eq!(
        decide_generate(&state, &facts(), command(unordered)),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let too_many = vec![lineage()[0].clone(); MAX_LINEAGE_ENTRIES + 1];
    assert_eq!(
        decide_generate(&state, &facts(), command(too_many)),
        Err(GeneratedArtifactError::InvalidLineage)
    );
}

#[test]
fn the_fold_numbers_drafts_from_one_and_counts_the_stream_apart() {
    let mut state = GeneratedArtifactState::default();
    assert_eq!(state.next_version(GeneratedArtifactKind::Prd), Some(1));
    let first = decide_generate(&state, &facts(), command(lineage())).unwrap();
    evolve(
        &mut state,
        id(200),
        &GeneratedArtifactEvent::DraftGenerated(first),
    )
    .unwrap();
    assert_eq!((state.version, state.drafts.len()), (1, 1));
    assert_eq!(state.topic(), Some(TOPIC));
    let second = decide_generate(&state, &facts(), command(lineage())).unwrap();
    assert_eq!(second.version, 2);
    evolve(
        &mut state,
        id(201),
        &GeneratedArtifactEvent::DraftGenerated(second),
    )
    .unwrap();
    assert_eq!((state.version, state.drafts.len()), (2, 2));
    assert_eq!(state.drafts[1].event_id, id(201));
    assert_eq!(state.drafts[0].generated.version, 1, "earlier draft kept");
}

#[test]
fn the_fold_rejects_other_topics_order_violations_and_zero_references() {
    let mut state = GeneratedArtifactState::default();
    let mut other = golden();
    other.topic_id = id(2);
    let before = state.clone();
    for (bad, expected) in [
        (
            DraftGenerated {
                version: 2,
                ..golden()
            },
            GeneratedArtifactError::OutOfOrder,
        ),
        (
            DraftGenerated {
                version: 0,
                ..golden()
            },
            GeneratedArtifactError::OutOfOrder,
        ),
        (
            DraftGenerated {
                official_version: 0,
                ..golden()
            },
            GeneratedArtifactError::InvalidReference,
        ),
        (
            DraftGenerated {
                body: r(20, 0),
                ..golden()
            },
            GeneratedArtifactError::InvalidReference,
        ),
    ] {
        assert_eq!(
            evolve(
                &mut state,
                id(200),
                &GeneratedArtifactEvent::DraftGenerated(bad)
            ),
            Err(expected)
        );
        assert_eq!(state, before, "a rejected event changes nothing");
    }
    evolve(
        &mut state,
        id(200),
        &GeneratedArtifactEvent::DraftGenerated(golden()),
    )
    .unwrap();
    assert_eq!(
        evolve(
            &mut state,
            id(201),
            &GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
                version: 2,
                ..other
            })
        ),
        Err(GeneratedArtifactError::OutOfOrder),
        "another topic's draft"
    );
    assert_eq!(state.version, 1);
}

#[test]
fn generating_leaves_the_decision_stream_alone() {
    assert_ne!(
        generated_artifact_stream_id(TOPIC),
        decision_stream_id(TOPIC)
    );
}

// ---- Entry 3: partial regeneration and the official-artifact mark ----

fn related_facts() -> TopicAccessFacts {
    TopicAccessFacts {
        related: BTreeSet::from([MEMBER]),
        ..facts()
    }
}

fn generated_state() -> GeneratedArtifactState {
    let mut state = GeneratedArtifactState::default();
    evolve(
        &mut state,
        id(200),
        &GeneratedArtifactEvent::DraftGenerated(golden()),
    )
    .unwrap();
    state
}

/// Draft 2: the `Premises and evidence` part rendered again at topic
/// version 12 from another official record; the other parts are draft 1's.
fn regenerated_golden() -> DraftPartsRegenerated {
    let state = generated_state();
    let base = state.latest(GeneratedArtifactKind::Prd).unwrap();
    let basis = PartBasis {
        rendered_version: 2,
        topic_version: 12,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
    };
    let parts = base
        .parts
        .iter()
        .map(|part| {
            if part.section == DraftSection::PremisesAndEvidence {
                DraftPart {
                    basis,
                    lineage: vec![LineageEntry {
                        content: Some(r(25, 1)),
                        source_id: Some(id(30)),
                        version: Some(3),
                        state: Some(LineageState::Premise {
                            state: EpistemicState::IfPremise,
                            depth: 0,
                        }),
                        event_id: id(120),
                        ..entry(
                            DraftSection::PremisesAndEvidence,
                            LineageSource::PremiseClaim,
                        )
                    }],
                    section: part.section,
                }
            } else {
                part.clone()
            }
        })
        .collect();
    DraftPartsRegenerated {
        topic_id: TOPIC,
        version: 2,
        base_version: 1,
        kind: GeneratedArtifactKind::Prd,
        regenerated_by: MEMBER,
        generated_topic_version: 12,
        body: r(26, 1),
        parts,
        causes: vec![
            PartCause {
                section: DraftSection::PremisesAndEvidence,
                event_id: None,
                kind: PartCauseKind::InputsChanged,
            },
            PartCause {
                section: DraftSection::PremisesAndEvidence,
                event_id: Some(id(121)),
                kind: PartCauseKind::InvariantRevised {
                    ordinal: 1,
                    from_version: 1,
                    to_version: 2,
                },
            },
        ],
    }
}

fn marked_golden() -> ArtifactVersionOfficialMarked {
    ArtifactVersionOfficialMarked {
        topic_id: TOPIC,
        kind: GeneratedArtifactKind::Prd,
        version: 2,
        marked_by: MEMBER,
        marked_topic_version: 13,
    }
}

#[test]
fn the_new_events_replay_their_own_goldens_and_the_earlier_ones_stay() {
    let regenerated = DomainEvent::GeneratedArtifact(
        GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    );
    assert_eq!(
        encode_hex(&regenerated),
        include_str!("golden/artifact_draft_parts_regenerated.canonical.hex").trim(),
        "canonical golden mismatch for artifact_draft_parts_regenerated"
    );
    let marked = DomainEvent::GeneratedArtifact(
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(marked_golden()),
    );
    assert_eq!(
        encode_hex(&marked),
        include_str!("golden/artifact_version_official_marked.canonical.hex").trim(),
        "canonical golden mismatch for artifact_version_official_marked"
    );
    let earlier = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(golden()));
    assert_eq!(
        encode_hex(&earlier),
        include_str!("golden/artifact_draft_generated.canonical.hex").trim()
    );
}

#[test]
fn the_new_events_round_trip_through_serde_with_their_own_tags() {
    for (event, tag) in [
        (
            GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
            r#"{"DraftPartsRegenerated":"#,
        ),
        (
            GeneratedArtifactEvent::ArtifactVersionOfficialMarked(marked_golden()),
            r#"{"ArtifactVersionOfficialMarked":"#,
        ),
    ] {
        let json = serde_json::to_string(&event).expect("serialize");
        assert!(json.starts_with(tag), "{json}");
        let back: GeneratedArtifactEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, event);
        assert_eq!(event.topic_id(), TOPIC);
    }
}

#[test]
fn a_regeneration_keeps_the_other_parts_and_counts_events_apart_from_versions() {
    let mut state = generated_state();
    let event = decide_regenerate(
        &state,
        &facts(),
        RegenerateParts {
            topic_id: TOPIC,
            regenerated_by: MEMBER,
            kind: GeneratedArtifactKind::Prd,
            base_version: 1,
            generated_topic_version: 12,
            body: r(26, 1),
            parts: regenerated_golden().parts,
            causes: regenerated_golden().causes,
        },
    )
    .expect("regeneration");
    assert_eq!(event, regenerated_golden());
    evolve(
        &mut state,
        id(201),
        &GeneratedArtifactEvent::DraftPartsRegenerated(event),
    )
    .unwrap();
    assert_eq!((state.version, state.drafts.len()), (2, 2));
    let newest = state.latest(GeneratedArtifactKind::Prd).unwrap();
    assert_eq!(newest.generated.version, 2);
    assert_eq!(newest.base_version(), Some(1));
    assert_eq!(
        newest.rendered_sections(),
        vec![DraftSection::PremisesAndEvidence]
    );
    // The other parts keep draft 1's own basis and lineage.
    let first = &state.drafts[0];
    for section in [
        DraftSection::OfficialDecision,
        DraftSection::OpenDissent,
        DraftSection::Unconfirmed,
    ] {
        assert_eq!(newest.part(section), first.part(section));
        assert_eq!(newest.part(section).unwrap().basis.rendered_version, 1);
    }
    assert_eq!(newest.generated.generated_topic_version, 12);
    assert_eq!(
        newest.generated.lineage.len(),
        newest.parts.iter().map(|p| p.lineage.len()).sum::<usize>()
    );
    assert_eq!(first.parts.len(), 5, "a whole generation has every part");
    assert_eq!(first.rendered_sections().len(), 5);
}

#[test]
fn a_regeneration_is_refused_for_outsiders_stale_bases_and_unfaithful_copies() {
    let state = generated_state();
    let command = || RegenerateParts {
        topic_id: TOPIC,
        regenerated_by: MEMBER,
        kind: GeneratedArtifactKind::Prd,
        base_version: 1,
        generated_topic_version: 12,
        body: r(26, 1),
        parts: regenerated_golden().parts,
        causes: regenerated_golden().causes,
    };
    let mut outsider = command();
    outsider.regenerated_by = OUTSIDER;
    assert_eq!(
        decide_regenerate(&state, &facts(), outsider),
        Err(GeneratedArtifactError::NotMember)
    );
    let mut missing = command();
    missing.base_version = 4;
    assert_eq!(
        decide_regenerate(&state, &facts(), missing),
        Err(GeneratedArtifactError::NoSuchVersion)
    );
    let mut older = state.clone();
    evolve(
        &mut older,
        id(201),
        &GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    )
    .unwrap();
    assert_eq!(
        decide_regenerate(&older, &facts(), command()),
        Err(GeneratedArtifactError::NotLatest),
        "only the newest draft is a base"
    );
    let mut altered = command();
    altered.parts[0].lineage[0].version = Some(9);
    assert_eq!(
        decide_regenerate(&state, &facts(), altered),
        Err(GeneratedArtifactError::InvalidLineage),
        "a copied part must equal the base's"
    );
    let mut no_cause = command();
    no_cause.causes.clear();
    assert_eq!(
        decide_regenerate(&state, &facts(), no_cause),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let mut stray_cause = command();
    stray_cause.causes.push(PartCause {
        section: DraftSection::OpenDissent,
        event_id: None,
        kind: PartCauseKind::InputsChanged,
    });
    assert_eq!(
        decide_regenerate(&state, &facts(), stray_cause),
        Err(GeneratedArtifactError::InvalidLineage),
        "a cause for a part that was not rendered again"
    );
    let mut shuffled = command();
    shuffled.parts.swap(0, 1);
    assert_eq!(
        decide_regenerate(&state, &facts(), shuffled),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let mut stale_basis = command();
    stale_basis.parts[2].basis.topic_version = 9;
    assert_eq!(
        decide_regenerate(&state, &facts(), stale_basis),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let mut unchanged = command();
    unchanged.parts = generated_state().drafts[0].parts.clone();
    unchanged.causes.clear();
    assert_eq!(
        decide_regenerate(&state, &facts(), unchanged),
        Err(GeneratedArtifactError::InvalidLineage),
        "nothing rendered again"
    );
    let mut zero = command();
    zero.body.version = 0;
    assert_eq!(
        decide_regenerate(&state, &facts(), zero),
        Err(GeneratedArtifactError::InvalidReference)
    );
    let mut cloned = state.clone();
    let before = cloned.clone();
    let mut bad = regenerated_golden();
    bad.version = 3;
    assert_eq!(
        evolve(
            &mut cloned,
            id(201),
            &GeneratedArtifactEvent::DraftPartsRegenerated(bad)
        ),
        Err(GeneratedArtifactError::OutOfOrder)
    );
    let mut other_base = regenerated_golden();
    other_base.base_version = 2;
    assert_eq!(
        evolve(
            &mut cloned,
            id(201),
            &GeneratedArtifactEvent::DraftPartsRegenerated(other_base)
        ),
        Err(GeneratedArtifactError::OutOfOrder)
    );
    assert_eq!(cloned, before, "a rejected event changes nothing");
}

#[test]
fn a_mark_needs_a_related_member_the_newest_version_and_is_recorded_once() {
    let mut state = generated_state();
    evolve(
        &mut state,
        id(201),
        &GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    )
    .unwrap();
    let mark = |version, by| MarkVersion {
        topic_id: TOPIC,
        marked_by: by,
        kind: GeneratedArtifactKind::Prd,
        version,
        marked_topic_version: 13,
    };
    assert_eq!(
        decide_mark(&state, &facts(), mark(2, MEMBER)),
        Err(GeneratedArtifactError::NotRelated),
        "a member who is not related cannot mark"
    );
    assert_eq!(
        decide_mark(&state, &related_facts(), mark(2, OUTSIDER)),
        Err(GeneratedArtifactError::NotMember)
    );
    assert_eq!(
        decide_mark(&state, &related_facts(), mark(1, MEMBER)),
        Err(GeneratedArtifactError::NotLatest)
    );
    assert_eq!(
        decide_mark(&state, &related_facts(), mark(3, MEMBER)),
        Err(GeneratedArtifactError::NoSuchVersion)
    );
    let event = decide_mark(&state, &related_facts(), mark(2, MEMBER)).expect("mark");
    assert_eq!(event, marked_golden());
    let before = state.version;
    evolve(
        &mut state,
        id(202),
        &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(event.clone()),
    )
    .unwrap();
    assert_eq!(state.version, before + 1, "the mark is a stream event");
    assert_eq!(state.drafts.len(), 2, "the mark is not a version");
    assert_eq!(
        state
            .mark_of(GeneratedArtifactKind::Prd, 2)
            .map(|m| m.marked_by),
        Some(MEMBER)
    );
    assert!(state.mark_of(GeneratedArtifactKind::Prd, 1).is_none());
    assert_eq!(
        decide_mark(&state, &related_facts(), mark(2, MEMBER)),
        Err(GeneratedArtifactError::AlreadyMarked)
    );
    let snapshot = state.clone();
    assert_eq!(
        evolve(
            &mut state,
            id(203),
            &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(event)
        ),
        Err(GeneratedArtifactError::OutOfOrder),
        "a version is marked once"
    );
    assert_eq!(state, snapshot);
    // A mark of a version that was not the newest at that point never folds.
    let mut older = generated_state();
    evolve(
        &mut older,
        id(201),
        &GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    )
    .unwrap();
    let stale = ArtifactVersionOfficialMarked {
        version: 1,
        ..marked_golden()
    };
    assert_eq!(
        evolve(
            &mut older,
            id(204),
            &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(stale)
        ),
        Err(GeneratedArtifactError::OutOfOrder)
    );
    // After a newer draft a past mark stays a fact.
    let mut marked_then_updated = generated_state();
    evolve(
        &mut marked_then_updated,
        id(205),
        &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked {
            version: 1,
            ..marked_golden()
        }),
    )
    .unwrap();
    evolve(
        &mut marked_then_updated,
        id(206),
        &GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    )
    .unwrap();
    assert!(marked_then_updated
        .mark_of(GeneratedArtifactKind::Prd, 1)
        .is_some());
    assert!(marked_then_updated
        .mark_of(GeneratedArtifactKind::Prd, 2)
        .is_none());
    assert_eq!(marked_then_updated.version, 3);
}

#[test]
fn the_new_enum_tags_are_frozen() {
    for (actual, expected) in [
        (encode_hex(&PartCauseKind::InputsChanged), "InputsChanged"),
        (
            encode_hex(&PartCauseKind::ReconsiderationChange { number: 1 }),
            "ReconsiderationChange",
        ),
    ] {
        let tag = expected
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert!(actual.contains(&tag), "{expected}: {actual}");
    }
}

#[test]
fn rendered_parts_share_one_basis_equal_to_the_official_decision_parts() {
    let state = generated_state();
    let refused = |event: DraftPartsRegenerated| {
        let mut state = state.clone();
        let before = state.clone();
        assert_eq!(
            evolve(
                &mut state,
                id(201),
                &GeneratedArtifactEvent::DraftPartsRegenerated(event)
            ),
            Err(GeneratedArtifactError::InvalidLineage)
        );
        assert_eq!(state, before);
    };
    // Two rendered parts with different official wording versions.
    let mut split = regenerated_golden();
    let mut dissent = split.parts[3].clone();
    dissent.basis = split.parts[2].basis;
    dissent.basis.wording_version = 2;
    dissent.lineage = state.drafts[0].parts[3].lineage.clone();
    split.parts[3] = dissent;
    split.causes.push(PartCause {
        section: DraftSection::OpenDissent,
        event_id: None,
        kind: PartCauseKind::InputsChanged,
    });
    refused(split);
    // A rendered part on another official record than the copied
    // `Official decision` part.
    let mut other = regenerated_golden();
    other.parts[2].basis.official_event_id = id(101);
    refused(other);
    let mut version = regenerated_golden();
    version.parts[2].basis.official_version = 2;
    refused(version);
    // The same basis on every rendered part is accepted.
    let mut both = regenerated_golden();
    both.parts[3] = DraftPart {
        basis: both.parts[2].basis,
        lineage: state.drafts[0].parts[3].lineage.clone(),
        section: DraftSection::OpenDissent,
    };
    both.causes.push(PartCause {
        section: DraftSection::OpenDissent,
        event_id: None,
        kind: PartCauseKind::InputsChanged,
    });
    let mut accepted = state.clone();
    evolve(
        &mut accepted,
        id(201),
        &GeneratedArtifactEvent::DraftPartsRegenerated(both),
    )
    .expect("one shared basis");
    assert_eq!(accepted.drafts[1].generated.official_event_id, id(100));
}

#[test]
fn a_regeneration_beyond_the_lineage_or_cause_budget_is_refused_by_decide_and_the_fold() {
    let state = generated_state();
    let command = |parts: Vec<DraftPart>, causes: Vec<PartCause>| RegenerateParts {
        topic_id: TOPIC,
        regenerated_by: MEMBER,
        kind: GeneratedArtifactKind::Prd,
        base_version: 1,
        generated_topic_version: 12,
        body: r(26, 1),
        parts,
        causes,
    };
    // One more lineage entry than the draft may hold.
    let mut parts = regenerated_golden().parts;
    let filler = parts[2].lineage[0].clone();
    parts[2].lineage = vec![filler; MAX_LINEAGE_ENTRIES];
    let others: usize = parts
        .iter()
        .filter(|part| part.section != DraftSection::PremisesAndEvidence)
        .map(|part| part.lineage.len())
        .sum();
    assert!(others > 0);
    assert_eq!(
        decide_regenerate(
            &state,
            &facts(),
            command(parts.clone(), regenerated_golden().causes)
        ),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    let mut event = regenerated_golden();
    event.parts = parts;
    let mut folded = state.clone();
    assert_eq!(
        evolve(
            &mut folded,
            id(201),
            &GeneratedArtifactEvent::DraftPartsRegenerated(event)
        ),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    // One more cause than the limit.
    let cause = regenerated_golden().causes[0];
    assert_eq!(
        decide_regenerate(
            &state,
            &facts(),
            command(regenerated_golden().parts, vec![cause; MAX_PART_CAUSES + 1])
        ),
        Err(GeneratedArtifactError::InvalidLineage)
    );
    assert!(decide_regenerate(
        &state,
        &facts(),
        command(regenerated_golden().parts, vec![cause; MAX_PART_CAUSES])
    )
    .is_ok());
}

const NEW_KINDS: [GeneratedArtifactKind; 4] = [
    GeneratedArtifactKind::Ux,
    GeneratedArtifactKind::Architecture,
    GeneratedArtifactKind::Epic,
    GeneratedArtifactKind::Story,
];

fn of_kind(kind: GeneratedArtifactKind) -> DraftGenerated {
    DraftGenerated { kind, ..golden() }
}

#[test]
fn each_new_kind_replays_its_own_golden_and_the_prd_golden_stays() {
    let goldens = [
        include_str!("golden/artifact_draft_generated_ux.canonical.hex"),
        include_str!("golden/artifact_draft_generated_architecture.canonical.hex"),
        include_str!("golden/artifact_draft_generated_epic.canonical.hex"),
        include_str!("golden/artifact_draft_generated_story.canonical.hex"),
    ];
    for (kind, golden_hex) in NEW_KINDS.into_iter().zip(goldens) {
        let event =
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(of_kind(kind)));
        assert_eq!(
            encode_hex(&event),
            golden_hex.trim(),
            "canonical golden mismatch for {kind:?}"
        );
        assert_ne!(
            golden_hex.trim(),
            include_str!("golden/artifact_draft_generated.canonical.hex").trim(),
            "{kind:?} is not the PRD bytes"
        );
    }
    // A kind is the only difference to the PRD draft: the string tag, not an ordinal.
    let prd = encode_hex(&DomainEvent::GeneratedArtifact(
        GeneratedArtifactEvent::DraftGenerated(golden()),
    ));
    assert_eq!(
        prd,
        include_str!("golden/artifact_draft_generated.canonical.hex").trim(),
        "the PRD golden is unchanged"
    );
}

#[test]
fn every_kind_round_trips_for_a_draft_an_update_and_a_mark() {
    for kind in GENERATED_ARTIFACT_KINDS {
        let mut state = GeneratedArtifactState::default();
        let events = [
            GeneratedArtifactEvent::DraftGenerated(of_kind(kind)),
            GeneratedArtifactEvent::DraftPartsRegenerated(DraftPartsRegenerated {
                kind,
                ..regenerated_golden()
            }),
            GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked {
                kind,
                ..marked_golden()
            }),
        ];
        for (index, event) in events.iter().enumerate() {
            let json = serde_json::to_string(event).expect("serialize");
            let back: GeneratedArtifactEvent = serde_json::from_str(&json).expect("decode");
            assert_eq!(&back, event, "{kind:?} event {index}");
            evolve(&mut state, id(300 + index as u128), &back).expect("fold");
        }
        assert_eq!(state.drafts.len(), 2);
        assert!(state.drafts.iter().all(|d| d.generated.kind == kind));
        assert_eq!(state.mark_of(kind, 2).map(|m| m.kind), Some(kind));
    }
    // Draft tags are the names the earlier PRD events already use.
    assert_eq!(
        serde_json::to_string(&GeneratedArtifactKind::Prd).unwrap(),
        "\"Prd\""
    );
    assert_eq!(
        serde_json::from_str::<GeneratedArtifactKind>("\"Architecture\"").unwrap(),
        GeneratedArtifactKind::Architecture
    );
}

#[test]
fn kinds_count_their_versions_apart_and_a_same_number_is_another_draft() {
    let mut state = generated_state();
    // A UX draft is its own number 1 on the same stream.
    let ux = decide_generate(
        &state,
        &facts(),
        GenerateDraft {
            kind: GeneratedArtifactKind::Ux,
            ..command(lineage())
        },
    )
    .expect("ux v1 beside prd v1");
    assert_eq!((ux.kind, ux.version), (GeneratedArtifactKind::Ux, 1));
    evolve(
        &mut state,
        id(210),
        &GeneratedArtifactEvent::DraftGenerated(ux),
    )
    .unwrap();
    assert_eq!(state.version, 2, "the stream counts events");
    assert_eq!(state.next_version(GeneratedArtifactKind::Prd), Some(2));
    assert_eq!(state.next_version(GeneratedArtifactKind::Ux), Some(2));
    assert_eq!(state.next_version(GeneratedArtifactKind::Story), Some(1));
    assert_eq!(
        state
            .draft(GeneratedArtifactKind::Ux, 1)
            .map(|d| d.event_id),
        Some(id(210))
    );
    assert_eq!(
        state
            .draft(GeneratedArtifactKind::Prd, 1)
            .map(|d| d.event_id),
        Some(id(200))
    );
    assert!(state.draft(GeneratedArtifactKind::Epic, 1).is_none());
    // A number out of order is judged within its own kind.
    let snapshot = state.clone();
    assert_eq!(
        evolve(
            &mut state,
            id(211),
            &GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
                version: 3,
                ..of_kind(GeneratedArtifactKind::Ux)
            })
        ),
        Err(GeneratedArtifactError::OutOfOrder)
    );
    assert_eq!(state, snapshot);
    // The newest of each kind is its own.
    assert_eq!(
        state
            .latest(GeneratedArtifactKind::Ux)
            .map(|d| d.generated.kind),
        Some(GeneratedArtifactKind::Ux)
    );
}

#[test]
fn a_new_draft_of_one_kind_never_supersedes_a_mark_or_an_update_of_another() {
    let mut state = generated_state();
    // Mark PRD v1, then add UX v1: UX v1 is a different draft and may be marked.
    let prd_mark = decide_mark(
        &state,
        &related_facts(),
        MarkVersion {
            topic_id: TOPIC,
            marked_by: MEMBER,
            kind: GeneratedArtifactKind::Prd,
            version: 1,
            marked_topic_version: 13,
        },
    )
    .expect("prd v1 mark");
    evolve(
        &mut state,
        id(220),
        &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(prd_mark),
    )
    .unwrap();
    evolve(
        &mut state,
        id(221),
        &GeneratedArtifactEvent::DraftGenerated(of_kind(GeneratedArtifactKind::Ux)),
    )
    .unwrap();
    assert!(state.mark_of(GeneratedArtifactKind::Prd, 1).is_some());
    assert!(
        state.mark_of(GeneratedArtifactKind::Ux, 1).is_none(),
        "the PRD mark of the same number is not the UX draft's"
    );
    let mark_ux = |state: &GeneratedArtifactState| {
        decide_mark(
            state,
            &related_facts(),
            MarkVersion {
                topic_id: TOPIC,
                marked_by: MEMBER,
                kind: GeneratedArtifactKind::Ux,
                version: 1,
                marked_topic_version: 14,
            },
        )
    };
    let ux_mark = mark_ux(&state).expect("ux v1 is not already marked by the PRD v1 mark");
    evolve(
        &mut state,
        id(222),
        &GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ux_mark),
    )
    .unwrap();
    assert_eq!(
        mark_ux(&state),
        Err(GeneratedArtifactError::AlreadyMarked),
        "each kind's version is marked once"
    );
    // An update of PRD v1 leaves UX v1 the newest UX draft and marked.
    evolve(
        &mut state,
        id(223),
        &GeneratedArtifactEvent::DraftPartsRegenerated(regenerated_golden()),
    )
    .unwrap();
    assert_eq!(
        state
            .latest(GeneratedArtifactKind::Ux)
            .map(|d| d.generated.version),
        Some(1)
    );
    assert!(state.mark_of(GeneratedArtifactKind::Ux, 1).is_some());
    assert!(state.mark_of(GeneratedArtifactKind::Prd, 2).is_none());
    // A regeneration of UX names its own kind's base.
    assert_eq!(
        decide_regenerate(
            &state,
            &facts(),
            RegenerateParts {
                topic_id: TOPIC,
                regenerated_by: MEMBER,
                kind: GeneratedArtifactKind::Story,
                base_version: 1,
                generated_topic_version: 12,
                body: r(40, 1),
                parts: regenerated_golden().parts,
                causes: regenerated_golden().causes,
            }
        ),
        Err(GeneratedArtifactError::NoSuchVersion)
    );
}
