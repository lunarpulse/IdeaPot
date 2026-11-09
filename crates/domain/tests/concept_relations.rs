// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Concept relations and links: the six goldens and wire shape, the decisions
//! and the fold of the concept stream.
use ideapot_domain::{
    access::TopicAccessFacts, canonicalize, concept::*, topic::ContentRef, DomainEvent,
};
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

fn hex<T: ideapot_kernel::canonical::CanonicalEncode>(value: &T) -> String {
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

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEnd {
    MeaningEnd {
        concept,
        meaning,
        version,
    }
}

fn source() -> ConceptSource {
    ConceptSource::ClientStatement {
        statement: 3,
        version: 2,
    }
}

fn recorded() -> RelationRecorded {
    RelationRecorded {
        topic_id: TOPIC,
        topic_version: 9,
        relation: 1,
        version: 1,
        from: end(1, 1, 1),
        to: end(2, 2, 1),
        relation_type: RelationType::DependsOn,
        condition: Some(r(40)),
        author: AUTHOR,
        sources: vec![source()],
    }
}

fn corrected() -> RelationCorrected {
    RelationCorrected {
        topic_id: TOPIC,
        topic_version: 10,
        relation: 1,
        previous_version: 1,
        version: 2,
        from: end(1, 1, 1),
        to: end(2, 2, 1),
        relation_type: RelationType::Disputes,
        condition: None,
        reason: r(41),
        author: OTHER,
        sources: Vec::new(),
    }
}

fn retracted() -> RelationRetracted {
    RelationRetracted {
        topic_id: TOPIC,
        topic_version: 11,
        relation: 1,
        previous_version: 2,
        reason: r(42),
        author: AUTHOR,
    }
}

fn claim_target() -> LinkTarget {
    LinkTarget::Claim {
        claim_id: id(500),
        version: 2,
    }
}

fn link_recorded() -> MeaningLinkRecorded {
    MeaningLinkRecorded {
        topic_id: TOPIC,
        topic_version: 9,
        link_id: id(600),
        version: 1,
        meaning: end(1, 1, 1),
        target: claim_target(),
        condition: Some(r(43)),
        author: AUTHOR,
        sources: vec![source()],
    }
}

fn link_corrected() -> MeaningLinkCorrected {
    MeaningLinkCorrected {
        topic_id: TOPIC,
        topic_version: 10,
        link_id: id(600),
        previous_version: 1,
        version: 2,
        meaning: end(1, 1, 1),
        target: LinkTarget::Official {
            official_version: 2,
            wording_version: 3,
            topic_version: 8,
        },
        condition: None,
        reason: r(44),
        author: OTHER,
        sources: Vec::new(),
    }
}

fn link_retracted() -> MeaningLinkRetracted {
    MeaningLinkRetracted {
        topic_id: TOPIC,
        topic_version: 11,
        link_id: id(600),
        previous_version: 2,
        reason: r(45),
        author: AUTHOR,
    }
}

#[test]
fn the_six_events_replay_their_static_canonical_goldens() {
    for (name, actual, golden) in [
        (
            "relation_recorded",
            hex(&DomainEvent::Concept(ConceptEvent::RelationRecorded(
                recorded(),
            ))),
            include_str!("golden/relation_recorded.canonical.hex"),
        ),
        (
            "relation_corrected",
            hex(&DomainEvent::Concept(ConceptEvent::RelationCorrected(
                corrected(),
            ))),
            include_str!("golden/relation_corrected.canonical.hex"),
        ),
        (
            "relation_retracted",
            hex(&DomainEvent::Concept(ConceptEvent::RelationRetracted(
                retracted(),
            ))),
            include_str!("golden/relation_retracted.canonical.hex"),
        ),
        (
            "meaning_link_recorded",
            hex(&DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(
                link_recorded(),
            ))),
            include_str!("golden/meaning_link_recorded.canonical.hex"),
        ),
        (
            "meaning_link_corrected",
            hex(&DomainEvent::Concept(ConceptEvent::MeaningLinkCorrected(
                link_corrected(),
            ))),
            include_str!("golden/meaning_link_corrected.canonical.hex"),
        ),
        (
            "meaning_link_retracted",
            hex(&DomainEvent::Concept(ConceptEvent::MeaningLinkRetracted(
                link_retracted(),
            ))),
            include_str!("golden/meaning_link_retracted.canonical.hex"),
        ),
    ] {
        assert_eq!(
            actual,
            golden.trim(),
            "canonical golden mismatch for {name}"
        );
    }
}

#[test]
fn every_new_event_round_trips_through_serde_under_its_own_name() {
    for (event, name) in [
        (
            ConceptEvent::RelationRecorded(recorded()),
            "RelationRecorded",
        ),
        (
            ConceptEvent::RelationCorrected(corrected()),
            "RelationCorrected",
        ),
        (
            ConceptEvent::RelationRetracted(retracted()),
            "RelationRetracted",
        ),
        (
            ConceptEvent::MeaningLinkRecorded(link_recorded()),
            "MeaningLinkRecorded",
        ),
        (
            ConceptEvent::MeaningLinkCorrected(link_corrected()),
            "MeaningLinkCorrected",
        ),
        (
            ConceptEvent::MeaningLinkRetracted(link_retracted()),
            "MeaningLinkRetracted",
        ),
    ] {
        let json = serde_json::to_string(&event).expect("serialize");
        assert!(json.starts_with(&format!(r#"{{"{name}":"#)), "{json}");
        let back: ConceptEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, event);
        assert_eq!(event.topic_id(), TOPIC);
    }
}

fn event_id(n: usize) -> Uuid {
    id(9000 + n as u128)
}

/// Applies `events` in order and returns the folded state.
fn fold(events: &[ConceptEvent]) -> Result<ConceptState, ConceptError> {
    let mut state = ConceptState::default();
    for (index, event) in events.iter().enumerate() {
        evolve(&mut state, event_id(index), event)?;
    }
    Ok(state)
}

/// Concept 1 with meaning 1 and meaning 3, concept 2 with meaning 2.
fn base() -> Vec<ConceptEvent> {
    vec![
        ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: TOPIC,
            topic_version: 9,
            concept: 1,
            meaning: 1,
            version: 1,
            term: r(20),
            text: r(21),
            author: AUTHOR,
            sources: Vec::new(),
        }),
        ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: TOPIC,
            topic_version: 9,
            concept: 2,
            meaning: 2,
            version: 1,
            term: r(22),
            text: r(23),
            author: OTHER,
            sources: Vec::new(),
        }),
        ConceptEvent::MeaningAdded(MeaningAdded {
            topic_id: TOPIC,
            topic_version: 9,
            concept: 1,
            meaning: 3,
            version: 1,
            text: r(24),
            author: OTHER,
            sources: Vec::new(),
        }),
    ]
}

fn state_of(extra: Vec<ConceptEvent>) -> ConceptState {
    let mut events = base();
    events.extend(extra);
    fold(&events).expect("fold")
}

fn record_relation(from: MeaningEnd, to: MeaningEnd, kind: RelationType) -> RecordRelation {
    RecordRelation {
        topic_id: TOPIC,
        author: AUTHOR,
        topic_version: 9,
        from,
        to,
        relation_type: kind,
        condition: None,
        sources: Vec::new(),
    }
}

fn apply(state: &mut ConceptState, event: ConceptEvent) {
    let index = state.version as usize;
    evolve(state, event_id(index), &event).expect("evolve");
}

fn recorded_state() -> ConceptState {
    let mut state = state_of(Vec::new());
    let event = decide_record_relation(
        &state,
        &facts(),
        RecordRelation {
            condition: Some(r(40)),
            sources: vec![source()],
            ..record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::DependsOn)
        },
    )
    .expect("record");
    apply(&mut state, ConceptEvent::RelationRecorded(event));
    state
}

#[test]
fn a_recorded_relation_keeps_its_direction_type_condition_author_and_sources() {
    let state = recorded_state();
    let record = state.relation(1).expect("relation 1");
    assert_eq!(record.current.version, 1);
    assert_eq!(record.current.from, end(1, 1, 1));
    assert_eq!(record.current.to, end(2, 2, 1));
    assert_eq!(record.current.relation_type, RelationType::DependsOn);
    assert_eq!(record.current.condition, Some(r(40)));
    assert_eq!(record.current.sources, vec![source()]);
    assert_eq!(record.created_by(), AUTHOR);
    assert!(record.is_active() && record.earlier.is_empty());
    // No reverse relation and no other fact is created.
    assert_eq!(state.relations.len(), 1);
    assert!(state.links.is_empty());
    assert_eq!(state.next_relation(), Some(2));
}

#[test]
fn a_relation_to_itself_is_refused_whatever_the_versions() {
    let state = state_of(Vec::new());
    for (from, to) in [(end(1, 1, 1), end(1, 1, 1)), (end(1, 1, 1), end(1, 1, 7))] {
        assert_eq!(
            decide_record_relation(
                &state,
                &facts(),
                record_relation(from, to, RelationType::RelatedTo)
            ),
            Err(ConceptError::SelfRelation)
        );
    }
}

#[test]
fn an_active_key_is_unique_but_reverse_other_types_and_cycles_are_allowed() {
    let mut state = recorded_state();
    // Same key: versions, condition and sources do not matter.
    let duplicate = RecordRelation {
        condition: Some(r(50)),
        sources: Vec::new(),
        ..record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::DependsOn)
    };
    assert_eq!(
        decide_record_relation(&state, &facts(), duplicate),
        Err(ConceptError::DuplicateRelation)
    );
    // Another type, another direction, another meaning pair are different.
    for command in [
        record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::Disputes),
        record_relation(end(2, 2, 1), end(1, 1, 1), RelationType::DependsOn),
        record_relation(end(1, 3, 1), end(2, 2, 1), RelationType::DependsOn),
    ] {
        let event = decide_record_relation(&state, &facts(), command).expect("allowed");
        apply(&mut state, ConceptEvent::RelationRecorded(event));
    }
    // A -> B and B -> A of one type is a cycle: allowed, direct rows only.
    assert_eq!(state.relations.len(), 4);
    assert_eq!(state.relation(3).expect("reverse").current.from.meaning, 2);
}

#[test]
fn a_new_relation_needs_current_existing_ends_of_one_topic() {
    let state = state_of(Vec::new());
    let ask = |from, to| {
        decide_record_relation(
            &state,
            &facts(),
            record_relation(from, to, RelationType::RelatedTo),
        )
    };
    assert_eq!(
        ask(end(1, 1, 2), end(2, 2, 1)),
        Err(ConceptError::StaleVersion)
    );
    assert_eq!(
        ask(end(1, 1, 1), end(2, 2, 2)),
        Err(ConceptError::StaleVersion)
    );
    assert_eq!(
        ask(end(9, 1, 1), end(2, 2, 1)),
        Err(ConceptError::NoSuchConcept)
    );
    assert_eq!(
        ask(end(1, 1, 1), end(2, 9, 1)),
        Err(ConceptError::NoSuchMeaning)
    );
    // A meaning number under another concept is not found.
    assert_eq!(
        ask(end(1, 1, 1), end(2, 3, 1)),
        Err(ConceptError::NoSuchMeaning)
    );
    assert_eq!(
        ask(end(0, 1, 1), end(2, 2, 1)),
        Err(ConceptError::InvalidReference)
    );
    assert_eq!(
        ask(end(1, 1, 0), end(2, 2, 1)),
        Err(ConceptError::InvalidReference)
    );
}

#[test]
fn relation_authors_and_bodies_are_checked() {
    let state = state_of(Vec::new());
    let command = |author, condition, sources| RecordRelation {
        author,
        condition,
        sources,
        ..record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::RelatedTo)
    };
    assert_eq!(
        decide_record_relation(&state, &facts(), command(OUTSIDER, None, Vec::new())),
        Err(ConceptError::NotMember)
    );
    let mut other_topic = facts();
    other_topic.topic_id = id(2);
    assert_eq!(
        decide_record_relation(&state, &other_topic, command(AUTHOR, None, Vec::new())),
        Err(ConceptError::NotMember)
    );
    for bad in [
        ContentRef {
            content_id: id(60),
            version: 0,
        },
        ContentRef {
            content_id: id(60),
            version: 2,
        },
    ] {
        assert_eq!(
            decide_record_relation(&state, &facts(), command(AUTHOR, Some(bad), Vec::new())),
            Err(ConceptError::InvalidReference)
        );
    }
    let twice = vec![
        ConceptSource::ClientStatement {
            statement: 3,
            version: 1,
        },
        ConceptSource::ClientStatement {
            statement: 3,
            version: 2,
        },
    ];
    assert_eq!(
        decide_record_relation(&state, &facts(), command(AUTHOR, None, twice)),
        Err(ConceptError::InvalidSources)
    );
    let eleven: Vec<_> = (1..=11)
        .map(|n| ConceptSource::Material {
            material_id: id(700 + n),
            version: 1,
        })
        .collect();
    assert_eq!(
        decide_record_relation(&state, &facts(), command(AUTHOR, None, eleven)),
        Err(ConceptError::InvalidSources)
    );
    let ten: Vec<_> = (1..=10)
        .map(|n| ConceptSource::Material {
            material_id: id(700 + n),
            version: 1,
        })
        .collect();
    assert!(decide_record_relation(&state, &facts(), command(AUTHOR, None, ten)).is_ok());
}

fn correct_relation(previous_version: u64) -> CorrectRelation {
    CorrectRelation {
        topic_id: TOPIC,
        author: OTHER,
        topic_version: 10,
        relation: 1,
        previous_version,
        from: end(1, 1, 1),
        to: end(2, 2, 1),
        relation_type: RelationType::Disputes,
        condition: None,
        reason: r(41),
        sources: Vec::new(),
    }
}

#[test]
fn another_member_corrects_then_retracts_and_every_version_stays() {
    let mut state = recorded_state();
    let event = decide_correct_relation(&state, &facts(), correct_relation(1)).expect("correct");
    assert_eq!(event.version, 2);
    apply(&mut state, ConceptEvent::RelationCorrected(event));
    let record = state.relation(1).expect("relation");
    assert_eq!(record.current.version, 2);
    assert_eq!(record.current.author, OTHER);
    assert_eq!(record.current.reason, Some(r(41)));
    assert_eq!(record.created_by(), AUTHOR);
    assert_eq!(record.earlier.len(), 1);
    assert_eq!(record.earlier[0].relation_type, RelationType::DependsOn);
    assert_eq!(record.earlier[0].condition, Some(r(40)));
    assert_eq!(record.versions().count(), 2);

    // A stale version is refused.
    assert_eq!(
        decide_correct_relation(&state, &facts(), correct_relation(1)),
        Err(ConceptError::StaleVersion)
    );
    let retract = decide_retract_relation(
        &state,
        &facts(),
        RetractRelation {
            topic_id: TOPIC,
            author: AUTHOR,
            topic_version: 11,
            relation: 1,
            previous_version: 1,
            reason: r(42),
        },
    );
    assert_eq!(retract, Err(ConceptError::StaleVersion));
    let retract = decide_retract_relation(
        &state,
        &facts(),
        RetractRelation {
            topic_id: TOPIC,
            author: AUTHOR,
            topic_version: 11,
            relation: 1,
            previous_version: 2,
            reason: r(42),
        },
    )
    .expect("retract");
    apply(&mut state, ConceptEvent::RelationRetracted(retract));
    let record = state.relation(1).expect("relation");
    assert!(!record.is_active());
    let closed = record.retracted.as_ref().expect("retraction");
    assert_eq!(
        (closed.version, closed.author, closed.reason.clone()),
        (2, AUTHOR, r(42))
    );
    // The version history is untouched by the retraction.
    assert_eq!(record.versions().count(), 2);
    assert_eq!(record.current.version, 2);

    // A retracted relation takes neither a correction nor a second retraction.
    let mut again = correct_relation(2);
    again.author = AUTHOR;
    assert_eq!(
        decide_correct_relation(&state, &facts(), again),
        Err(ConceptError::Retracted)
    );
    assert_eq!(
        decide_retract_relation(
            &state,
            &facts(),
            RetractRelation {
                topic_id: TOPIC,
                author: AUTHOR,
                topic_version: 12,
                relation: 1,
                previous_version: 2,
                reason: r(46),
            },
        ),
        Err(ConceptError::Retracted)
    );
    // The retracted key can be recorded again as a new relation.
    let fresh = decide_record_relation(
        &state,
        &facts(),
        record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::DependsOn),
    )
    .expect("record again");
    assert_eq!(fresh.relation, 2);
    apply(&mut state, ConceptEvent::RelationRecorded(fresh));
    assert!(state.relation(1).is_some_and(|record| !record.is_active()));
    assert!(state.relation(2).is_some_and(RelationRecord::is_active));
}

#[test]
fn a_correction_cannot_take_another_active_relations_key_or_a_stale_end() {
    let mut state = recorded_state();
    let second = decide_record_relation(
        &state,
        &facts(),
        record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::RelatedTo),
    )
    .expect("second");
    apply(&mut state, ConceptEvent::RelationRecorded(second));
    // Relation 2 would become DependsOn A -> B, the key of relation 1.
    let mut into_taken = correct_relation(1);
    into_taken.relation = 2;
    into_taken.relation_type = RelationType::DependsOn;
    assert_eq!(
        decide_correct_relation(&state, &facts(), into_taken),
        Err(ConceptError::DuplicateRelation)
    );
    // Keeping its own key is fine.
    let mut own = correct_relation(1);
    own.relation = 1;
    own.relation_type = RelationType::DependsOn;
    assert!(decide_correct_relation(&state, &facts(), own).is_ok());

    // A meaning corrected later moves the ends: the old version is stale and
    // is never rebased silently.
    let correct_meaning = decide_correct_meaning(
        &state,
        &facts(),
        CorrectMeaning {
            topic_id: TOPIC,
            author: OTHER,
            topic_version: 10,
            concept: 1,
            meaning: 1,
            previous_version: 1,
            text: r(70),
            reason: r(71),
            sources: Vec::new(),
        },
    )
    .expect("meaning correction");
    apply(&mut state, ConceptEvent::MeaningCorrected(correct_meaning));
    assert_eq!(
        decide_correct_relation(&state, &facts(), correct_relation(1)),
        Err(ConceptError::StaleVersion)
    );
    let mut rebased = correct_relation(1);
    rebased.from = end(1, 1, 2);
    assert!(decide_correct_relation(&state, &facts(), rebased).is_ok());
    // The relation kept the version it recorded.
    assert_eq!(state.relation(1).expect("relation").current.from.version, 1);
    assert_eq!(
        decide_correct_relation(
            &state,
            &facts(),
            CorrectRelation {
                relation: 9,
                ..correct_relation(1)
            }
        ),
        Err(ConceptError::NoSuchRelation)
    );
}

#[test]
fn a_relation_reason_must_be_a_first_version_body() {
    let state = recorded_state();
    let mut bad = correct_relation(1);
    bad.reason = ContentRef {
        content_id: id(80),
        version: 2,
    };
    assert_eq!(
        decide_correct_relation(&state, &facts(), bad),
        Err(ConceptError::InvalidReference)
    );
    assert_eq!(
        decide_retract_relation(
            &state,
            &facts(),
            RetractRelation {
                topic_id: TOPIC,
                author: AUTHOR,
                topic_version: 11,
                relation: 1,
                previous_version: 1,
                reason: ContentRef {
                    content_id: id(80),
                    version: 0
                },
            }
        ),
        Err(ConceptError::InvalidReference)
    );
}

#[test]
fn the_fold_refuses_relation_events_the_decisions_would_refuse() {
    let mut wrong_number = recorded();
    wrong_number.relation = 2;
    let mut other_topic = recorded();
    other_topic.topic_id = id(2);
    let mut stale_end = recorded();
    stale_end.to = end(2, 2, 5);
    let mut zero_topic_version = recorded();
    zero_topic_version.topic_version = 0;
    let mut itself = recorded();
    itself.to = end(1, 1, 1);
    let mut late_version = recorded();
    late_version.version = 2;
    let mut loose_condition = recorded();
    loose_condition.condition = Some(ContentRef {
        content_id: id(90),
        version: 2,
    });
    for event in [
        wrong_number,
        other_topic,
        stale_end,
        zero_topic_version,
        itself,
        late_version,
        loose_condition,
    ] {
        let mut state = state_of(Vec::new());
        let before = state.clone();
        assert!(evolve(
            &mut state,
            event_id(50),
            &ConceptEvent::RelationRecorded(event)
        )
        .is_err());
        assert_eq!(state, before, "a refused event changes nothing");
    }
    // A correction or retraction of a missing relation, or at the wrong
    // version, is out.
    let mut state = state_of(Vec::new());
    assert!(evolve(
        &mut state,
        event_id(51),
        &ConceptEvent::RelationCorrected(corrected())
    )
    .is_err());
    assert!(evolve(
        &mut state,
        event_id(52),
        &ConceptEvent::RelationRetracted(retracted())
    )
    .is_err());
    let mut state = recorded_state();
    let mut skip = corrected();
    skip.version = 3;
    assert!(evolve(
        &mut state,
        event_id(53),
        &ConceptEvent::RelationCorrected(skip)
    )
    .is_err());
    // A duplicate key through the fold is refused too.
    let mut duplicate = recorded();
    duplicate.relation = 2;
    assert_eq!(
        evolve(
            &mut state,
            event_id(54),
            &ConceptEvent::RelationRecorded(duplicate)
        ),
        Err(ConceptError::DuplicateRelation)
    );
}

fn record_link(target: LinkTarget, link_id: Uuid) -> RecordLink {
    RecordLink {
        topic_id: TOPIC,
        author: AUTHOR,
        topic_version: 9,
        link_id,
        meaning: end(1, 1, 1),
        target,
        condition: Some(r(43)),
        sources: vec![source()],
    }
}

fn linked_state() -> ConceptState {
    let mut state = state_of(Vec::new());
    let event =
        decide_record_link(&state, &facts(), record_link(claim_target(), id(600))).expect("link");
    apply(&mut state, ConceptEvent::MeaningLinkRecorded(event));
    state
}

#[test]
fn a_link_keeps_the_meaning_and_target_versions_the_member_chose() {
    let state = linked_state();
    let record = state.link(id(600)).expect("link");
    assert_eq!(record.current.meaning, end(1, 1, 1));
    assert_eq!(record.current.target, claim_target());
    assert_eq!(record.current.condition, Some(r(43)));
    assert_eq!(record.created_by(), AUTHOR);
    // Linking records nothing else: no relation, no other link.
    assert!(state.relations.is_empty());
    assert_eq!(state.links.len(), 1);
}

#[test]
fn the_four_target_kinds_are_distinct_identities() {
    let targets = [
        claim_target(),
        LinkTarget::Decision { wording_version: 2 },
        LinkTarget::Official {
            official_version: 2,
            wording_version: 2,
            topic_version: 2,
        },
        LinkTarget::Statement {
            statement: 2,
            version: 2,
        },
    ];
    let mut state = state_of(Vec::new());
    for (index, target) in targets.into_iter().enumerate() {
        let event = decide_record_link(
            &state,
            &facts(),
            record_link(target, id(600 + index as u128)),
        )
        .expect("each kind links");
        apply(&mut state, ConceptEvent::MeaningLinkRecorded(event));
    }
    assert_eq!(state.links.len(), 4);
    let identities: BTreeSet<_> = state
        .links
        .iter()
        .map(|link| link.current.target.identity())
        .collect();
    assert_eq!(identities.len(), 4);
    // Equal numbers never make a statement a claim, a decision an official.
    assert_eq!(state.links_to(LinkTargetIdentity::Decision).count(), 1);
    assert_eq!(state.links_to(LinkTargetIdentity::Official).count(), 1);
    assert_eq!(state.links_to(LinkTargetIdentity::Statement(2)).count(), 1);
    assert_eq!(
        state.links_to(LinkTargetIdentity::Claim(id(500))).count(),
        1
    );
    assert_eq!(state.links_to(LinkTargetIdentity::Statement(3)).count(), 0);
}

#[test]
fn a_duplicate_active_link_is_refused_whatever_the_versions() {
    let mut state = linked_state();
    // The same claim at another version or condition is the same target.
    for target in [
        claim_target(),
        LinkTarget::Claim {
            claim_id: id(500),
            version: 9,
        },
    ] {
        assert_eq!(
            decide_record_link(&state, &facts(), record_link(target, id(601))),
            Err(ConceptError::DuplicateLink)
        );
    }
    // Another claim, or the same claim from another meaning, is different.
    let other_claim = LinkTarget::Claim {
        claim_id: id(501),
        version: 1,
    };
    assert!(decide_record_link(&state, &facts(), record_link(other_claim, id(601))).is_ok());
    let mut from_other = record_link(claim_target(), id(602));
    from_other.meaning = end(2, 2, 1);
    assert!(decide_record_link(&state, &facts(), from_other).is_ok());

    // A retracted link frees the key; the new link has its own id.
    let retract = decide_retract_link(
        &state,
        &facts(),
        RetractLink {
            topic_id: TOPIC,
            author: OTHER,
            topic_version: 10,
            link_id: id(600),
            previous_version: 1,
            reason: r(45),
        },
    )
    .expect("retract");
    apply(&mut state, ConceptEvent::MeaningLinkRetracted(retract));
    let again = decide_record_link(&state, &facts(), record_link(claim_target(), id(603)))
        .expect("key is free");
    apply(&mut state, ConceptEvent::MeaningLinkRecorded(again));
    assert_eq!(state.links.len(), 2);
    assert!(state.link(id(600)).is_some_and(|link| !link.is_active()));
    // The same internal id is never recorded twice.
    assert_eq!(
        decide_record_link(
            &state,
            &facts(),
            record_link(
                LinkTarget::Statement {
                    statement: 9,
                    version: 1
                },
                id(600)
            )
        ),
        Err(ConceptError::OutOfOrder)
    );
}

fn correct_link(previous_version: u64, target: LinkTarget) -> CorrectLink {
    CorrectLink {
        topic_id: TOPIC,
        author: OTHER,
        topic_version: 10,
        link_id: id(600),
        previous_version,
        meaning: end(1, 1, 1),
        target,
        condition: None,
        reason: r(44),
        sources: Vec::new(),
    }
}

#[test]
fn a_link_correction_replaces_the_whole_value_and_keeps_the_history() {
    let mut state = linked_state();
    let to_official = LinkTarget::Official {
        official_version: 2,
        wording_version: 3,
        topic_version: 8,
    };
    let event =
        decide_correct_link(&state, &facts(), correct_link(1, to_official)).expect("correct");
    apply(&mut state, ConceptEvent::MeaningLinkCorrected(event));
    let record = state.link(id(600)).expect("link");
    assert_eq!(record.current.version, 2);
    assert_eq!(record.current.target, to_official);
    assert_eq!(record.current.condition, None);
    assert_eq!(record.current.author, OTHER);
    assert_eq!(record.earlier[0].target, claim_target());
    assert_eq!(record.earlier[0].condition, Some(r(43)));
    assert_eq!(record.created_by(), AUTHOR);
    assert_eq!(
        decide_correct_link(&state, &facts(), correct_link(1, to_official)),
        Err(ConceptError::StaleVersion)
    );
    assert_eq!(
        decide_correct_link(
            &state,
            &facts(),
            CorrectLink {
                link_id: id(999),
                ..correct_link(2, to_official)
            }
        ),
        Err(ConceptError::NoSuchLink)
    );
    let retract = decide_retract_link(
        &state,
        &facts(),
        RetractLink {
            topic_id: TOPIC,
            author: OTHER,
            topic_version: 11,
            link_id: id(600),
            previous_version: 2,
            reason: r(45),
        },
    )
    .expect("retract");
    apply(&mut state, ConceptEvent::MeaningLinkRetracted(retract));
    assert_eq!(
        decide_correct_link(&state, &facts(), correct_link(2, to_official)),
        Err(ConceptError::Retracted)
    );
    assert_eq!(
        decide_retract_link(
            &state,
            &facts(),
            RetractLink {
                topic_id: TOPIC,
                author: OTHER,
                topic_version: 12,
                link_id: id(600),
                previous_version: 2,
                reason: r(46),
            }
        ),
        Err(ConceptError::Retracted)
    );
}

#[test]
fn a_link_correction_cannot_take_another_active_links_key() {
    let mut state = linked_state();
    let second = LinkTarget::Statement {
        statement: 4,
        version: 1,
    };
    let event = decide_record_link(&state, &facts(), record_link(second, id(601))).expect("second");
    apply(&mut state, ConceptEvent::MeaningLinkRecorded(event));
    // Link 601 may not become the claim link 600 already is.
    let mut into_taken = correct_link(1, claim_target());
    into_taken.link_id = id(601);
    assert_eq!(
        decide_correct_link(&state, &facts(), into_taken),
        Err(ConceptError::DuplicateLink)
    );
    // The same link keeps its own key at a newer target version.
    assert!(decide_correct_link(
        &state,
        &facts(),
        correct_link(
            1,
            LinkTarget::Claim {
                claim_id: id(500),
                version: 3
            }
        )
    )
    .is_ok());
}

#[test]
fn links_refuse_stale_meanings_non_members_and_malformed_values() {
    let state = state_of(Vec::new());
    let ask = |command: RecordLink| decide_record_link(&state, &facts(), command);
    let mut stale = record_link(claim_target(), id(600));
    stale.meaning = end(1, 1, 3);
    assert_eq!(ask(stale), Err(ConceptError::StaleVersion));
    let mut missing = record_link(claim_target(), id(600));
    missing.meaning = end(1, 7, 1);
    assert_eq!(ask(missing), Err(ConceptError::NoSuchMeaning));
    let mut outsider = record_link(claim_target(), id(600));
    outsider.author = OUTSIDER;
    assert_eq!(ask(outsider), Err(ConceptError::NotMember));
    for target in [
        LinkTarget::Claim {
            claim_id: Uuid::nil(),
            version: 1,
        },
        LinkTarget::Claim {
            claim_id: id(500),
            version: 0,
        },
        LinkTarget::Decision { wording_version: 0 },
        LinkTarget::Official {
            official_version: 1,
            wording_version: 0,
            topic_version: 1,
        },
        LinkTarget::Official {
            official_version: 1,
            wording_version: 1,
            topic_version: 0,
        },
        LinkTarget::Statement {
            statement: 0,
            version: 1,
        },
        LinkTarget::Statement {
            statement: 1,
            version: 0,
        },
    ] {
        assert_eq!(
            ask(record_link(target, id(600))),
            Err(ConceptError::InvalidReference),
            "{target:?}"
        );
    }
    assert_eq!(
        ask(record_link(claim_target(), Uuid::nil())),
        Err(ConceptError::InvalidReference)
    );
    let mut loose = record_link(claim_target(), id(600));
    loose.condition = Some(ContentRef {
        content_id: id(90),
        version: 3,
    });
    assert_eq!(ask(loose), Err(ConceptError::InvalidReference));
    let mut twice = record_link(claim_target(), id(600));
    twice.sources = vec![source(), source()];
    assert_eq!(ask(twice), Err(ConceptError::InvalidSources));
}

#[test]
fn the_fold_refuses_link_events_the_decisions_would_refuse() {
    let mut state = linked_state();
    let before = state.clone();
    let mut again = link_recorded();
    again.target = LinkTarget::Statement {
        statement: 8,
        version: 1,
    };
    let mut duplicate = link_recorded();
    duplicate.link_id = id(601);
    let mut stale = link_recorded();
    stale.link_id = id(602);
    stale.meaning = end(1, 1, 2);
    stale.target = LinkTarget::Decision { wording_version: 1 };
    let mut other_topic = link_recorded();
    other_topic.link_id = id(603);
    other_topic.topic_id = id(2);
    other_topic.target = LinkTarget::Decision { wording_version: 1 };
    for event in [again, duplicate, stale, other_topic] {
        assert!(evolve(
            &mut state,
            event_id(60),
            &ConceptEvent::MeaningLinkRecorded(event)
        )
        .is_err());
        assert_eq!(state, before);
    }
    let mut bad_version = link_corrected();
    bad_version.version = 3;
    assert!(evolve(
        &mut state,
        event_id(61),
        &ConceptEvent::MeaningLinkCorrected(bad_version)
    )
    .is_err());
    let mut unknown = link_retracted();
    unknown.link_id = id(999);
    unknown.previous_version = 1;
    assert!(evolve(
        &mut state,
        event_id(62),
        &ConceptEvent::MeaningLinkRetracted(unknown)
    )
    .is_err());
    assert_eq!(state, before);
}

#[test]
fn relation_and_link_events_share_the_one_stream_version_and_never_touch_meanings() {
    let mut state = recorded_state();
    let meanings_before: Vec<_> = state.concepts.clone();
    let version_before = state.version;
    let event =
        decide_record_link(&state, &facts(), record_link(claim_target(), id(600))).expect("link");
    apply(&mut state, ConceptEvent::MeaningLinkRecorded(event));
    assert_eq!(state.version, version_before + 1);
    assert_eq!(state.concepts, meanings_before);
    assert_eq!(state.topic(), Some(TOPIC));
}

#[test]
fn correcting_a_relation_or_link_off_its_key_frees_the_old_key() {
    // Relation 1 (A -> B depends on) is corrected to Disputes: its old key is free.
    let mut state = recorded_state();
    let event = decide_correct_relation(&state, &facts(), correct_relation(1)).expect("correct");
    apply(&mut state, ConceptEvent::RelationCorrected(event));
    let again = decide_record_relation(
        &state,
        &facts(),
        record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::DependsOn),
    )
    .expect("the freed key records");
    assert_eq!(again.relation, 2);
    // ...and the key it moved to is now taken.
    assert_eq!(
        decide_record_relation(
            &state,
            &facts(),
            record_relation(end(1, 1, 1), end(2, 2, 1), RelationType::Disputes)
        ),
        Err(ConceptError::DuplicateRelation)
    );

    // Link 600 (meaning 1 -> claim 500) is corrected to the decision: the claim key is free.
    let mut state = linked_state();
    let event = decide_correct_link(
        &state,
        &facts(),
        correct_link(1, LinkTarget::Decision { wording_version: 1 }),
    )
    .expect("correct");
    apply(&mut state, ConceptEvent::MeaningLinkCorrected(event));
    assert!(decide_record_link(&state, &facts(), record_link(claim_target(), id(601))).is_ok());
    assert_eq!(
        decide_record_link(
            &state,
            &facts(),
            record_link(LinkTarget::Decision { wording_version: 4 }, id(602))
        ),
        Err(ConceptError::DuplicateLink)
    );
}

#[test]
fn the_fold_refuses_a_link_with_a_zero_topic_version_or_a_loose_condition_like_a_relation() {
    let mut zero = link_recorded();
    zero.topic_version = 0;
    let mut loose = link_recorded();
    loose.condition = Some(ContentRef {
        content_id: id(90),
        version: 2,
    });
    let mut zero_correction = link_corrected();
    zero_correction.topic_version = 0;
    let mut loose_reason = link_corrected();
    loose_reason.reason = ContentRef {
        content_id: id(91),
        version: 0,
    };
    for event in [
        ConceptEvent::MeaningLinkRecorded(zero),
        ConceptEvent::MeaningLinkRecorded(loose),
    ] {
        let mut state = state_of(Vec::new());
        let before = state.clone();
        assert_eq!(
            evolve(&mut state, event_id(70), &event),
            Err(ConceptError::InvalidReference)
        );
        assert_eq!(state, before);
    }
    for event in [zero_correction, loose_reason] {
        let mut state = linked_state();
        let before = state.clone();
        assert_eq!(
            evolve(
                &mut state,
                event_id(71),
                &ConceptEvent::MeaningLinkCorrected(event)
            ),
            Err(ConceptError::InvalidReference)
        );
        assert_eq!(state, before);
    }
}
