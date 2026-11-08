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
