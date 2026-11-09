// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Concepts and meanings: the three goldens and wire shape, the stream id, the
//! decisions and the concept-stream fold.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{decision_stream_id, official_stream_id},
    artifact::generated::generated_artifact_stream_id,
    canonicalize,
    client_relay::client_relay_stream_id,
    concept::*,
    execution::execution_stream_id,
    topic::{scope_objection::scope_objection_stream_id, ContentRef},
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

const TOPIC: Uuid = Uuid::from_u128(1);
const AUTHOR: Uuid = Uuid::from_u128(11);
const OTHER: Uuid = Uuid::from_u128(12);
const OUTSIDER: Uuid = Uuid::from_u128(15);

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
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
        members: BTreeSet::from([AUTHOR, OTHER]),
        related: BTreeSet::new(),
        version: 9,
    }
}

fn statement(statement: u64, version: u64) -> ConceptSource {
    ConceptSource::ClientStatement { statement, version }
}

fn material(n: u128, version: u64) -> ConceptSource {
    ConceptSource::Material {
        material_id: id(n),
        version,
    }
}

fn created() -> ConceptCreated {
    ConceptCreated {
        topic_id: TOPIC,
        topic_version: 9,
        concept: 1,
        meaning: 1,
        version: 1,
        term: r(20),
        text: r(21),
        author: AUTHOR,
        sources: vec![statement(3, 2), material(30, 1)],
    }
}

fn added() -> MeaningAdded {
    MeaningAdded {
        topic_id: TOPIC,
        topic_version: 9,
        concept: 1,
        meaning: 2,
        version: 1,
        text: r(22),
        author: OTHER,
        sources: Vec::new(),
    }
}

fn corrected() -> MeaningCorrected {
    MeaningCorrected {
        topic_id: TOPIC,
        topic_version: 10,
        concept: 1,
        meaning: 1,
        previous_version: 1,
        version: 2,
        text: r(23),
        reason: r(24),
        author: OTHER,
        sources: vec![material(31, 4)],
    }
}

#[test]
fn the_three_events_replay_their_static_canonical_goldens() {
    assert_eq!(
        encode_hex(&DomainEvent::Concept(ConceptEvent::ConceptCreated(
            created()
        ))),
        include_str!("golden/concept_created.canonical.hex").trim(),
        "canonical golden mismatch for concept_created"
    );
    assert_eq!(
        encode_hex(&DomainEvent::Concept(ConceptEvent::MeaningAdded(added()))),
        include_str!("golden/meaning_added.canonical.hex").trim(),
        "canonical golden mismatch for meaning_added"
    );
    assert_eq!(
        encode_hex(&DomainEvent::Concept(ConceptEvent::MeaningCorrected(
            corrected()
        ))),
        include_str!("golden/meaning_corrected.canonical.hex").trim(),
        "canonical golden mismatch for meaning_corrected"
    );
}

#[test]
fn the_domain_event_nests_the_concept_event_under_its_own_key() {
    let inner = ConceptEvent::ConceptCreated(created());
    let event = DomainEvent::Concept(inner.clone());
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("Concept", &inner);
    encoder.finish_map();
    assert_eq!(canonicalize(&event), encoder.finish());
    assert_eq!(inner.topic_id(), TOPIC);
}

#[test]
fn every_event_round_trips_through_serde_under_its_own_name() {
    for (event, name) in [
        (ConceptEvent::ConceptCreated(created()), "ConceptCreated"),
        (ConceptEvent::MeaningAdded(added()), "MeaningAdded"),
        (
            ConceptEvent::MeaningCorrected(corrected()),
            "MeaningCorrected",
        ),
    ] {
        let json = serde_json::to_string(&event).expect("serialize");
        assert!(json.starts_with(&format!(r#"{{"{name}":"#)), "{json}");
        let back: ConceptEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, event);
        assert_eq!(event.topic_id(), TOPIC);
    }
    // A source is an internal reference with no text and no title.
    let json = serde_json::to_string(&created().sources).expect("serialize");
    assert_eq!(
        json,
        format!(
            r#"[{{"ClientStatement":{{"statement":3,"version":2}}}},{{"Material":{{"material_id":"{}","version":1}}}}]"#,
            id(30)
        )
    );
}

#[test]
fn the_stream_is_the_topics_own_and_apart_from_every_other_namespace() {
    let stream = concept_stream_id(TOPIC);
    assert_eq!(stream, concept_stream_id(TOPIC));
    assert_ne!(stream, concept_stream_id(id(2)));
    for other in [
        TOPIC,
        decision_stream_id(TOPIC),
        official_stream_id(TOPIC),
        execution_stream_id(TOPIC),
        scope_objection_stream_id(TOPIC),
        client_relay_stream_id(TOPIC),
        generated_artifact_stream_id(TOPIC),
    ] {
        assert_ne!(stream, other);
    }
    assert_ne!(CONCEPT_NAMESPACE, Uuid::nil());
}

fn create(term: u128, text: u128, sources: Vec<ConceptSource>) -> CreateConcept {
    CreateConcept {
        topic_id: TOPIC,
        author: AUTHOR,
        topic_version: 9,
        term: r(term),
        text: r(text),
        sources,
    }
}

fn state_with(events: &[ConceptEvent]) -> ConceptState {
    let mut state = ConceptState::default();
    for (index, event) in events.iter().enumerate() {
        evolve(&mut state, id(900 + index as u128), event).expect("a valid stream");
    }
    state
}

#[test]
fn creating_numbers_the_concept_and_its_first_meaning_from_one() {
    let state = ConceptState::default();
    let event = decide_create(&state, &facts(), create(20, 21, vec![statement(1, 1)])).unwrap();
    assert_eq!((event.concept, event.meaning, event.version), (1, 1, 1));
    assert_eq!(event.topic_version, 9);
    assert_eq!(event.author, AUTHOR);
    assert_eq!(event.sources, vec![statement(1, 1)]);
}

#[test]
fn the_same_spelling_is_a_separate_concept_and_meaning_numbers_are_topic_wide() {
    // The domain never sees a spelling: it numbers what it is told.
    let mut state = ConceptState::default();
    let first = decide_create(&state, &facts(), create(20, 21, Vec::new())).unwrap();
    evolve(&mut state, id(900), &ConceptEvent::ConceptCreated(first)).unwrap();
    let second = decide_create(&state, &facts(), create(20, 25, Vec::new())).unwrap();
    assert_eq!((second.concept, second.meaning), (2, 2));
    evolve(&mut state, id(901), &ConceptEvent::ConceptCreated(second)).unwrap();
    // A meaning added under concept 1 takes the next topic-wide number.
    let extra = decide_add_meaning(
        &state,
        &facts(),
        AddMeaning {
            topic_id: TOPIC,
            author: OTHER,
            topic_version: 9,
            concept: 1,
            text: r(26),
            sources: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!((extra.concept, extra.meaning, extra.version), (1, 3, 1));
    evolve(&mut state, id(902), &ConceptEvent::MeaningAdded(extra)).unwrap();
    assert_eq!(state.concepts.len(), 2);
    assert_eq!(
        state.concepts[0]
            .meanings
            .iter()
            .map(|m| m.meaning)
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
    assert_eq!(state.concepts[1].meanings[0].meaning, 2);
    assert_eq!(state.next_concept(), Some(3));
    assert_eq!(state.next_meaning(), Some(4));
    assert_eq!(state.version, 3);
    // Both numbers are found only under their own concept.
    assert!(state.meaning(1, 3).is_some());
    assert!(state.meaning(2, 3).is_none());
    assert!(state.meaning(1, 2).is_none());
}

fn two_meanings() -> ConceptState {
    state_with(&[
        ConceptEvent::ConceptCreated(created()),
        ConceptEvent::MeaningAdded(added()),
    ])
}

#[test]
fn a_correction_is_the_next_version_and_keeps_every_earlier_one_and_the_other_meaning() {
    let mut state = two_meanings();
    let before = state.meaning(1, 2).unwrap().clone();
    let event = decide_correct_meaning(
        &state,
        &facts(),
        CorrectMeaning {
            topic_id: TOPIC,
            author: OTHER,
            topic_version: 10,
            concept: 1,
            meaning: 1,
            previous_version: 1,
            text: r(23),
            reason: r(24),
            sources: vec![material(31, 4)],
        },
    )
    .unwrap();
    assert_eq!((event.version, event.previous_version), (2, 1));
    evolve(&mut state, id(910), &ConceptEvent::MeaningCorrected(event)).unwrap();
    let record = state.meaning(1, 1).unwrap();
    let versions: Vec<_> = record.versions().collect();
    assert_eq!(versions.len(), 2);
    // Version 1 is untouched: text, author, sources and no reason.
    assert_eq!(versions[0].version, 1);
    assert_eq!(versions[0].author, AUTHOR);
    assert_eq!(versions[0].text, r(21));
    assert_eq!(versions[0].reason, None);
    assert_eq!(versions[0].sources, vec![statement(3, 2), material(30, 1)]);
    assert_eq!(versions[0].event_id, id(900));
    // Version 2 is the corrector's, with the reason and its own list.
    assert_eq!(record.current.version, 2);
    assert_eq!(record.current.author, OTHER);
    assert_eq!(record.current.text, r(23));
    assert_eq!(record.current.reason, Some(r(24)));
    assert_eq!(record.current.sources, vec![material(31, 4)]);
    assert_eq!(record.current.event_id, id(910));
    // The other member's meaning is untouched.
    assert_eq!(state.meaning(1, 2).unwrap(), &before);
}

#[test]
fn a_correction_of_a_stale_version_is_refused_without_a_write() {
    let state = two_meanings();
    let mut command = CorrectMeaning {
        topic_id: TOPIC,
        author: AUTHOR,
        topic_version: 10,
        concept: 1,
        meaning: 1,
        previous_version: 2,
        text: r(23),
        reason: r(24),
        sources: Vec::new(),
    };
    assert_eq!(
        decide_correct_meaning(&state, &facts(), command.clone()),
        Err(ConceptError::StaleVersion)
    );
    command.previous_version = 0;
    assert_eq!(
        decide_correct_meaning(&state, &facts(), command.clone()),
        Err(ConceptError::StaleVersion)
    );
    command.previous_version = u64::MAX;
    assert_eq!(
        decide_correct_meaning(&state, &facts(), command),
        Err(ConceptError::StaleVersion)
    );
}

#[test]
fn decisions_name_a_missing_target_and_never_find_a_meaning_under_another_concept() {
    let state = state_with(&[
        ConceptEvent::ConceptCreated(created()),
        ConceptEvent::ConceptCreated(ConceptCreated {
            concept: 2,
            meaning: 2,
            term: r(40),
            text: r(41),
            ..created()
        }),
    ]);
    let add = |concept| {
        decide_add_meaning(
            &state,
            &facts(),
            AddMeaning {
                topic_id: TOPIC,
                author: AUTHOR,
                topic_version: 9,
                concept,
                text: r(26),
                sources: Vec::new(),
            },
        )
    };
    assert_eq!(add(3).unwrap_err(), ConceptError::NoSuchConcept);
    assert_eq!(add(0).unwrap_err(), ConceptError::NoSuchConcept);
    assert!(add(2).is_ok());
    let correct = |concept, meaning| {
        decide_correct_meaning(
            &state,
            &facts(),
            CorrectMeaning {
                topic_id: TOPIC,
                author: AUTHOR,
                topic_version: 9,
                concept,
                meaning,
                previous_version: 1,
                text: r(26),
                reason: r(27),
                sources: Vec::new(),
            },
        )
    };
    assert_eq!(correct(9, 1).unwrap_err(), ConceptError::NoSuchConcept);
    assert_eq!(correct(1, 2).unwrap_err(), ConceptError::NoSuchMeaning);
    assert_eq!(correct(2, 1).unwrap_err(), ConceptError::NoSuchMeaning);
    assert_eq!(correct(1, 9).unwrap_err(), ConceptError::NoSuchMeaning);
    assert!(correct(2, 2).is_ok());
}

#[test]
fn only_a_current_member_of_that_topic_records() {
    let state = ConceptState::default();
    let mut command = create(20, 21, Vec::new());
    command.author = OUTSIDER;
    assert_eq!(
        decide_create(&state, &facts(), command),
        Err(ConceptError::NotMember)
    );
    let mut other_topic = facts();
    other_topic.topic_id = id(2);
    assert_eq!(
        decide_create(&state, &other_topic, create(20, 21, Vec::new())),
        Err(ConceptError::NotMember)
    );
}

#[test]
fn sources_are_optional_at_most_ten_and_never_listed_twice() {
    let state = ConceptState::default();
    assert!(decide_create(&state, &facts(), create(20, 21, Vec::new())).is_ok());
    let ten: Vec<_> = (1..=10).map(|n| statement(n, 1)).collect();
    assert!(decide_create(&state, &facts(), create(20, 21, ten.clone())).is_ok());
    let mut eleven = ten;
    eleven.push(statement(11, 1));
    assert_eq!(
        decide_create(&state, &facts(), create(20, 21, eleven)),
        Err(ConceptError::InvalidSources)
    );
    assert_eq!(
        decide_create(
            &state,
            &facts(),
            create(20, 21, vec![material(30, 1), material(30, 1)])
        ),
        Err(ConceptError::InvalidSources)
    );
    // A source is named by its kind and number, not by the version cited: the
    // same statement or material at two versions is the same source twice,
    // while a statement and a material, or two materials, are different.
    for twice in [
        vec![statement(1, 1), statement(1, 2)],
        vec![material(30, 1), material(30, 2)],
    ] {
        assert_eq!(
            decide_create(&state, &facts(), create(20, 21, twice)),
            Err(ConceptError::InvalidSources)
        );
    }
    assert!(decide_create(
        &state,
        &facts(),
        create(
            20,
            21,
            vec![
                statement(1, 1),
                statement(2, 1),
                material(30, 1),
                material(31, 1)
            ]
        )
    )
    .is_ok());
    // The count is judged first, like the application.
    let mut eleven_with_zero: Vec<_> = (1..=11).map(|n| statement(n, 1)).collect();
    eleven_with_zero[0] = statement(0, 1);
    assert_eq!(
        decide_create(&state, &facts(), create(20, 21, eleven_with_zero)),
        Err(ConceptError::InvalidSources)
    );
    for zero in [statement(0, 1), statement(1, 0), material(30, 0)] {
        assert_eq!(
            decide_create(&state, &facts(), create(20, 21, vec![zero])),
            Err(ConceptError::InvalidReference)
        );
    }
}

#[test]
fn a_content_reference_that_is_not_version_one_is_refused() {
    let state = ConceptState::default();
    for version in [0, 2, u64::MAX] {
        let mut command = create(20, 21, Vec::new());
        command.text.version = version;
        assert_eq!(
            decide_create(&state, &facts(), command),
            Err(ConceptError::InvalidReference),
            "text v{version}"
        );
        let mut command = create(20, 21, Vec::new());
        command.term.version = version;
        assert_eq!(
            decide_create(&state, &facts(), command),
            Err(ConceptError::InvalidReference),
            "term v{version}"
        );
    }
    // The fold keeps the same rule for a stored event, reason included.
    let state = two_meanings();
    let mut reason = corrected();
    reason.reason.version = 2;
    assert_eq!(
        rejected(&state, ConceptEvent::MeaningCorrected(reason)),
        ConceptError::InvalidReference
    );
}

fn rejected(state: &ConceptState, event: ConceptEvent) -> ConceptError {
    let mut copy = state.clone();
    let error = evolve(&mut copy, id(999), &event).expect_err("the fold refuses it");
    assert_eq!(&copy, state, "a refused event changes nothing");
    error
}

#[test]
fn the_fold_refuses_numbers_versions_and_topics_out_of_order() {
    let empty = ConceptState::default();
    for (concept, meaning) in [(2, 1), (1, 2), (0, 1), (1, 0), (u64::MAX, 1)] {
        assert!(matches!(
            rejected(
                &empty,
                ConceptEvent::ConceptCreated(ConceptCreated {
                    concept,
                    meaning,
                    ..created()
                })
            ),
            ConceptError::OutOfOrder | ConceptError::InvalidReference
        ));
    }
    assert_eq!(
        rejected(
            &empty,
            ConceptEvent::ConceptCreated(ConceptCreated {
                version: 2,
                ..created()
            })
        ),
        ConceptError::InvalidReference
    );
    let state = two_meanings();
    // Another topic.
    assert_eq!(
        rejected(
            &state,
            ConceptEvent::MeaningAdded(MeaningAdded {
                topic_id: id(2),
                meaning: 3,
                ..added()
            })
        ),
        ConceptError::OutOfOrder
    );
    // A meaning number that is not the next, or a concept that is missing.
    for (concept, meaning) in [(1, 2), (1, 4), (3, 3)] {
        assert_eq!(
            rejected(
                &state,
                ConceptEvent::MeaningAdded(MeaningAdded {
                    concept,
                    meaning,
                    ..added()
                })
            ),
            ConceptError::OutOfOrder,
            "{concept}/{meaning}"
        );
    }
    // A wrong previous version, a skipped version, a missing or foreign
    // meaning.
    for (concept, meaning, previous, version) in [
        (1, 1, 2, 3),
        (1, 1, 0, 1),
        (1, 1, 1, 3),
        (1, 1, 1, 1),
        (1, 3, 1, 2),
        (2, 1, 1, 2),
        (1, 2, 2, 3),
        (1, 1, u64::MAX, 1),
    ] {
        let error = rejected(
            &state,
            ConceptEvent::MeaningCorrected(MeaningCorrected {
                concept,
                meaning,
                previous_version: previous,
                version,
                ..corrected()
            }),
        );
        assert!(
            matches!(
                error,
                ConceptError::OutOfOrder | ConceptError::InvalidReference
            ),
            "{concept}/{meaning} {previous}->{version}: {error:?}"
        );
    }
    // A zero reference, a zero topic version, a source list over the limit.
    let mut zero_reason = corrected();
    zero_reason.reason.version = 0;
    assert_eq!(
        rejected(&state, ConceptEvent::MeaningCorrected(zero_reason)),
        ConceptError::InvalidReference
    );
    let mut zero_topic = added();
    zero_topic.meaning = 3;
    zero_topic.topic_version = 0;
    assert_eq!(
        rejected(&state, ConceptEvent::MeaningAdded(zero_topic)),
        ConceptError::InvalidReference
    );
    let mut many = added();
    many.meaning = 3;
    many.sources = (1..=11).map(|n| statement(n, 1)).collect();
    assert_eq!(
        rejected(&state, ConceptEvent::MeaningAdded(many)),
        ConceptError::InvalidSources
    );
}

#[test]
fn a_stream_folds_to_the_same_state_each_time_and_counts_its_events() {
    let events = [
        ConceptEvent::ConceptCreated(created()),
        ConceptEvent::MeaningAdded(added()),
        ConceptEvent::MeaningCorrected(corrected()),
    ];
    let state = state_with(&events);
    assert_eq!(state, state_with(&events));
    assert_eq!(state.version, 3);
    assert_eq!(state.topic(), Some(TOPIC));
    assert_eq!(state.concepts[0].created_by, AUTHOR);
    assert_eq!(state.concepts[0].term, r(20));
}
