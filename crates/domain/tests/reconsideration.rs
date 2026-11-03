// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{
        decision_stream_id, evolve_official, reconsideration::*, DecisionOfficialized,
        DecisionProposed, OfficialAgreement, OfficialState,
    },
    canonicalize,
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::{canonical::CanonicalEncoder, Uuid};
use std::collections::BTreeSet;

const TOPIC: Uuid = Uuid::from_u128(1);
/// Related members, in related-set order.
const A: Uuid = Uuid::from_u128(11);
const B: Uuid = Uuid::from_u128(12);
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
const D: Uuid = Uuid::from_u128(15);
const OUTSIDER: Uuid = Uuid::from_u128(14);
const OFFICIAL_1: Uuid = Uuid::from_u128(100);
const OPENED_1: Uuid = Uuid::from_u128(101);

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}

fn encode_hex(event: &DomainEvent) -> String {
    canonicalize(event)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn cause(event: u128) -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::MaterialRevised,
        target: ChangeTarget::Material { id: id(50) },
        event_id: id(event),
    }
}

fn facts(related: &[Uuid], version: u64) -> TopicAccessFacts {
    let mut members: BTreeSet<Uuid> = [A, B, C, D].into();
    members.extend(related.iter().copied());
    TopicAccessFacts {
        topic_id: TOPIC,
        members,
        related: related.iter().copied().collect(),
        version,
    }
}

fn officialized(official_version: u64, topic_version: u64) -> DomainEvent {
    DomainEvent::DecisionOfficialized(DecisionOfficialized {
        schema_version: 1,
        official_version,
        decision_id: decision_stream_id(TOPIC),
        topic_id: TOPIC,
        wording_version: 1,
        topic_version,
        wording: r(60, 1),
        conditions: None,
        uncertainty: None,
        agreements: vec![OfficialAgreement {
            member: A,
            statement_id: id(61),
        }],
        officialized_by: A,
    })
}

fn wrap(event: ReconsiderationEvent) -> DomainEvent {
    DomainEvent::Reconsideration(event)
}

fn opened(
    reconsideration: u64,
    official_version: u64,
    official_event_id: Uuid,
    agreed: u64,
    topic_version: u64,
) -> DomainEvent {
    wrap(ReconsiderationEvent::ReconsiderationOpened(
        ReconsiderationOpened {
            reconsideration,
            topic_id: TOPIC,
            decision_id: decision_stream_id(TOPIC),
            official_version,
            official_event_id,
            agreed_topic_version: agreed,
            topic_version,
            causes: vec![cause(70)],
        },
    ))
}

fn confirmed(reconsideration: u64, member: Uuid, topic_version: u64) -> DomainEvent {
    wrap(ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
        reconsideration,
        topic_id: TOPIC,
        topic_version,
        member,
        reason: r(80, 1),
    }))
}

fn closed(reconsideration: u64, topic_version: u64) -> DomainEvent {
    wrap(ReconsiderationEvent::ReconsiderationClosed(
        ReconsiderationClosed {
            reconsideration,
            topic_id: TOPIC,
            topic_version,
            confirmations: Vec::new(),
        },
    ))
}

fn fold(events: &[(Uuid, DomainEvent)]) -> Result<ReconsiderationState, ReconsiderationError> {
    let mut state = ReconsiderationState::default();
    for (event_id, event) in events {
        evolve(&mut state, *event_id, event)?;
    }
    Ok(state)
}

/// Official version 1 agreed at Topic v5, reconsideration 1 opened at Topic v6.
fn open_ledger() -> Vec<(Uuid, DomainEvent)> {
    vec![
        (OFFICIAL_1, officialized(1, 5)),
        (OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6)),
    ]
}

fn open_state() -> ReconsiderationState {
    fold(&open_ledger()).expect("open ledger folds")
}

fn confirm(
    state: &ReconsiderationState,
    facts: &TopicAccessFacts,
    member: Uuid,
    confirmation_id: Uuid,
) -> Result<Vec<ReconsiderationEvent>, ReconsiderationError> {
    decide_confirm_no_change(
        facts,
        state,
        ConfirmNoChange {
            topic_id: TOPIC,
            reconsideration: 1,
            topic_version: facts.version,
            member,
            confirmation_id,
            reason: r(90, 1),
        },
    )
}

/// Decide and fold one confirmation, returning the decided events.
fn confirm_and_fold(
    state: &mut ReconsiderationState,
    facts: &TopicAccessFacts,
    member: Uuid,
    confirmation_id: Uuid,
) -> Vec<ReconsiderationEvent> {
    let events = confirm(state, facts, member, confirmation_id).expect("confirmation decides");
    for (index, event) in events.iter().enumerate() {
        let event_id = if index == 0 {
            confirmation_id
        } else {
            id(confirmation_id.as_u128() + 1000)
        };
        evolve(state, event_id, &wrap(event.clone())).expect("decided events fold");
    }
    events
}

fn open_command(topic_version: u64, causes: Vec<ChangeCause>) -> OpenReconsideration {
    OpenReconsideration {
        topic_id: TOPIC,
        topic_version,
        causes,
    }
}

// ── Goldens ──────────────────────────────────────────────────────────────────

fn golden_events() -> Vec<(&'static str, DomainEvent, &'static str)> {
    vec![
        (
            "agreement_reconsideration_opened",
            wrap(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: id(1),
                    decision_id: id(2),
                    official_version: 1,
                    official_event_id: id(3),
                    agreed_topic_version: 8,
                    topic_version: 10,
                    causes: vec![
                        ChangeCause {
                            kind: ChangeCauseKind::MaterialRevised,
                            target: ChangeTarget::Material { id: id(4) },
                            event_id: id(5),
                        },
                        ChangeCause {
                            kind: ChangeCauseKind::PremiseChanged,
                            target: ChangeTarget::Decision { id: id(2) },
                            event_id: id(5),
                        },
                    ],
                },
            )),
            include_str!("golden/agreement_reconsideration_opened.canonical.hex"),
        ),
        (
            "agreement_no_change_confirmed",
            wrap(ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
                reconsideration: 1,
                topic_id: id(1),
                topic_version: 10,
                member: id(6),
                reason: r(7, 1),
            })),
            include_str!("golden/agreement_no_change_confirmed.canonical.hex"),
        ),
        (
            "agreement_reconsideration_closed",
            wrap(ReconsiderationEvent::ReconsiderationClosed(
                ReconsiderationClosed {
                    reconsideration: 1,
                    topic_id: id(1),
                    topic_version: 10,
                    confirmations: vec![
                        NoChangeConfirmation {
                            member: id(6),
                            confirmation_id: id(9),
                        },
                        NoChangeConfirmation {
                            member: id(11),
                            confirmation_id: id(12),
                        },
                    ],
                },
            )),
            include_str!("golden/agreement_reconsideration_closed.canonical.hex"),
        ),
    ]
}

#[test]
fn reconsideration_events_replay_static_canonical_goldens() {
    for (name, event, expected) in golden_events() {
        assert_eq!(
            encode_hex(&event),
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
}

#[test]
fn the_domain_event_nests_the_reconsideration_event_under_its_own_key() {
    for (name, event, _) in golden_events() {
        let DomainEvent::Reconsideration(inner) = &event else {
            panic!("reconsideration golden {name}");
        };
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("Reconsideration", inner);
        encoder.finish_map();
        assert_eq!(
            canonicalize(&event),
            encoder.finish(),
            "nested canonical shape for {name}"
        );
    }
}

#[test]
fn reconsideration_event_accessors_name_the_topic_and_number() {
    for (_, event, _) in golden_events() {
        let DomainEvent::Reconsideration(inner) = event else {
            panic!("reconsideration golden");
        };
        assert_eq!(inner.topic_id(), id(1));
        assert_eq!(inner.reconsideration(), 1);
    }
}

// ── Official stream version ──────────────────────────────────────────────────

#[test]
fn official_state_version_counts_both_event_kinds_and_records_only_officializations() {
    let ledger = [
        officialized(1, 5),
        opened(1, 1, OFFICIAL_1, 5, 6),
        confirmed(1, A, 6),
        closed(1, 6),
        officialized(2, 7),
    ];
    let mut official = OfficialState::default();
    for (index, event) in ledger.iter().enumerate() {
        evolve_official(&mut official, event);
        assert_eq!(official.version, index as u64 + 1);
    }
    assert_eq!(official.records.len(), 2);
    assert_eq!(official.records[0].official_version, 1);
    assert_eq!(official.records[1].official_version, 2);
    // Non-official-stream events never move it.
    evolve_official(
        &mut official,
        &DomainEvent::DecisionProposed(DecisionProposed {
            schema_version: 1,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            topic_version: 7,
            wording: r(60, 1),
            conditions: None,
            uncertainty: None,
            proposed_by: A,
            premises: None,
        }),
    );
    assert_eq!(official.version, 5);
    assert_eq!(official.records.len(), 2);
}

// ── Fold ─────────────────────────────────────────────────────────────────────

#[test]
fn officialization_sets_the_agreed_record_and_opening_records_the_reconsideration() {
    let state = fold(&[(OFFICIAL_1, officialized(1, 5))]).unwrap();
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id: OFFICIAL_1,
            agreed_topic_version: 5,
        })
    );
    assert!(state.open().is_none());
    let state = open_state();
    let open = state.open().expect("reconsideration 1 is open");
    assert_eq!(open.opened_event_id, OPENED_1);
    assert_eq!(open.opened.reconsideration, 1);
    assert!(open.confirmations.is_empty());
    assert!(open.closure.is_none());
}

#[test]
fn reofficialization_closes_the_open_reconsideration_and_moves_the_agreed_record() {
    let mut ledger = open_ledger();
    ledger.push((id(102), officialized(2, 7)));
    let state = fold(&ledger).unwrap();
    assert!(state.open().is_none());
    assert_eq!(
        state.reconsiderations[0].closure,
        Some(Closure::Reofficialized {
            official_version: 2,
            event_id: id(102),
        })
    );
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 2,
            official_event_id: id(102),
            agreed_topic_version: 7,
        })
    );
    // A later officialization without an open reconsideration closes nothing.
    ledger.push((id(103), officialized(3, 8)));
    let later = fold(&ledger).unwrap();
    assert_eq!(later.reconsiderations, state.reconsiderations);
    assert_eq!(later.agreed.map(|agreed| agreed.official_version), Some(3));
}

#[test]
fn a_joint_closure_closes_the_reconsideration_and_moves_the_agreed_topic_version() {
    let mut ledger = open_ledger();
    ledger.push((id(201), confirmed(1, A, 6)));
    ledger.push((id(202), confirmed(1, B, 6)));
    ledger.push((id(203), closed(1, 6)));
    let state = fold(&ledger).unwrap();
    assert!(state.open().is_none());
    let record = &state.reconsiderations[0];
    assert_eq!(record.confirmations.len(), 2);
    assert_eq!(record.confirmations[0].0, id(201));
    assert!(matches!(
        &record.closure,
        Some(Closure::NoChangeNeeded { event_id, closed: closure })
            if *event_id == id(203) && closure.topic_version == 6
    ));
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id: OFFICIAL_1,
            agreed_topic_version: 6,
        })
    );
}

#[test]
fn stored_ordering_violations_are_out_of_order() {
    let official = (OFFICIAL_1, officialized(1, 5));
    let cases: Vec<(&str, Vec<(Uuid, DomainEvent)>)> = vec![
        (
            "opening without an official record",
            vec![(OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6))],
        ),
        (
            "number gap",
            vec![official.clone(), (OPENED_1, opened(2, 1, OFFICIAL_1, 5, 6))],
        ),
        (
            "opening while open",
            vec![
                official.clone(),
                (OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6)),
                (id(102), opened(2, 1, OFFICIAL_1, 5, 7)),
            ],
        ),
        (
            "other official version",
            vec![official.clone(), (OPENED_1, opened(1, 2, OFFICIAL_1, 5, 6))],
        ),
        (
            "other official event",
            vec![official.clone(), (OPENED_1, opened(1, 1, id(999), 5, 6))],
        ),
        (
            "confirmation without an open reconsideration",
            vec![official.clone(), (id(201), confirmed(1, A, 6))],
        ),
        (
            "confirmation of another number",
            vec![
                official.clone(),
                (OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6)),
                (id(201), confirmed(2, A, 6)),
            ],
        ),
        (
            "closure without an open reconsideration",
            vec![official.clone(), (id(203), closed(1, 6))],
        ),
        (
            "closure of another number",
            vec![
                official.clone(),
                (OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6)),
                (id(203), closed(2, 6)),
            ],
        ),
        (
            "confirmation after closure",
            vec![
                official.clone(),
                (OPENED_1, opened(1, 1, OFFICIAL_1, 5, 6)),
                (id(203), closed(1, 6)),
                (id(204), confirmed(1, A, 6)),
            ],
        ),
    ];
    for (name, ledger) in cases {
        assert_eq!(
            fold(&ledger),
            Err(ReconsiderationError::OutOfOrder),
            "{name}"
        );
    }
}

#[test]
fn other_events_are_ignored_by_the_fold() {
    let before = open_state();
    let mut after = before.clone();
    evolve(
        &mut after,
        id(300),
        &DomainEvent::DecisionProposed(DecisionProposed {
            schema_version: 1,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            topic_version: 6,
            wording: r(60, 1),
            conditions: None,
            uncertainty: None,
            proposed_by: A,
            premises: None,
        }),
    )
    .unwrap();
    assert_eq!(after, before);
}

// ── Opening ──────────────────────────────────────────────────────────────────

#[test]
fn nothing_opens_without_causes_an_official_record_or_while_open() {
    let none = ReconsiderationState::default();
    assert_eq!(
        decide_open_reconsideration(&none, open_command(6, vec![cause(70)])),
        Ok(None)
    );
    let official = fold(&[(OFFICIAL_1, officialized(1, 5))]).unwrap();
    assert_eq!(
        decide_open_reconsideration(&official, open_command(6, Vec::new())),
        Ok(None)
    );
    assert_eq!(
        decide_open_reconsideration(&open_state(), open_command(7, vec![cause(71)])),
        Ok(None)
    );
}

#[test]
fn the_first_opening_refers_to_the_current_official_record() {
    let official = fold(&[(OFFICIAL_1, officialized(1, 5))]).unwrap();
    let causes = vec![cause(70), cause(71)];
    let opened = decide_open_reconsideration(&official, open_command(7, causes.clone()))
        .unwrap()
        .expect("opens");
    assert_eq!(
        opened,
        ReconsiderationOpened {
            reconsideration: 1,
            topic_id: TOPIC,
            decision_id: decision_stream_id(TOPIC),
            official_version: 1,
            official_event_id: OFFICIAL_1,
            agreed_topic_version: 5,
            topic_version: 7,
            causes,
        }
    );
}

#[test]
fn an_opening_at_or_before_the_agreed_topic_version_conflicts() {
    let official = fold(&[(OFFICIAL_1, officialized(1, 5))]).unwrap();
    for topic_version in [4, 5] {
        assert_eq!(
            decide_open_reconsideration(&official, open_command(topic_version, vec![cause(70)])),
            Err(ReconsiderationError::Conflict)
        );
    }
}

#[test]
fn the_second_opening_after_a_joint_closure_starts_from_the_closure_version() {
    let mut ledger = open_ledger();
    ledger.push((id(201), confirmed(1, A, 8)));
    ledger.push((id(202), confirmed(1, B, 8)));
    ledger.push((id(203), closed(1, 8)));
    let state = fold(&ledger).unwrap();
    assert_eq!(
        decide_open_reconsideration(&state, open_command(8, vec![cause(72)])),
        Err(ReconsiderationError::Conflict)
    );
    let second = decide_open_reconsideration(&state, open_command(9, vec![cause(72)]))
        .unwrap()
        .expect("opens");
    assert_eq!(second.reconsideration, 2);
    assert_eq!(second.official_version, 1);
    assert_eq!(second.official_event_id, OFFICIAL_1);
    assert_eq!(second.agreed_topic_version, 8);
    assert_eq!(second.topic_version, 9);
}

#[test]
fn the_second_opening_after_reofficialization_refers_to_the_new_record() {
    let mut ledger = open_ledger();
    ledger.push((id(102), officialized(2, 7)));
    let state = fold(&ledger).unwrap();
    let second = decide_open_reconsideration(&state, open_command(8, vec![cause(72)]))
        .unwrap()
        .expect("opens");
    assert_eq!(second.reconsideration, 2);
    assert_eq!(second.official_version, 2);
    assert_eq!(second.official_event_id, id(102));
    assert_eq!(second.agreed_topic_version, 7);
    // The decided opening folds after the reofficialization.
    ledger.push((
        id(103),
        wrap(ReconsiderationEvent::ReconsiderationOpened(second)),
    ));
    assert!(fold(&ledger).unwrap().open().is_some());
}

// ── Confirmation ─────────────────────────────────────────────────────────────

#[test]
fn confirmation_checks_run_in_the_specified_order() {
    let open = open_state();
    let none = fold(&[(OFFICIAL_1, officialized(1, 5))]).unwrap();
    let related = facts(&[A, B], 6);
    let command = |member: Uuid, topic_version: u64, reconsideration: u64, reason: ContentRef| {
        ConfirmNoChange {
            topic_id: TOPIC,
            reconsideration,
            topic_version,
            member,
            confirmation_id: id(201),
            reason,
        }
    };
    // ① Not a current related member, before every other check.
    for member in [C, OUTSIDER] {
        assert_eq!(
            decide_confirm_no_change(&related, &none, command(member, 99, 9, r(90, 0))),
            Err(ReconsiderationError::NotRelated)
        );
    }
    let mut removed = related.clone();
    removed.members.remove(&A);
    assert_eq!(
        decide_confirm_no_change(&removed, &open, command(A, 6, 1, r(90, 1))),
        Err(ReconsiderationError::NotRelated)
    );
    // ② Topic version, before the open check.
    assert_eq!(
        decide_confirm_no_change(&related, &none, command(A, 5, 9, r(90, 0))),
        Err(ReconsiderationError::Conflict)
    );
    // ③ Nothing open, before the number and reference checks.
    assert_eq!(
        decide_confirm_no_change(&related, &none, command(A, 6, 9, r(90, 0))),
        Err(ReconsiderationError::NotOpen)
    );
    // ④ Another number.
    assert_eq!(
        decide_confirm_no_change(&related, &open, command(A, 6, 2, r(90, 0))),
        Err(ReconsiderationError::Conflict)
    );
    // ⑤ The same person at the same reconsideration and topic version.
    let mut confirmed_once = open.clone();
    evolve(&mut confirmed_once, id(201), &confirmed(1, A, 6)).unwrap();
    assert_eq!(
        decide_confirm_no_change(&related, &confirmed_once, command(A, 6, 1, r(90, 0))),
        Err(ReconsiderationError::AlreadyConfirmed)
    );
    // ⑥ Reference version 0.
    assert_eq!(
        decide_confirm_no_change(&related, &open, command(A, 6, 1, r(90, 0))),
        Err(ReconsiderationError::InvalidContentReference)
    );
    // ⑦ One confirmation, no closure while another related member is missing.
    assert_eq!(
        decide_confirm_no_change(&related, &open, command(A, 6, 1, r(90, 1))),
        Ok(vec![ReconsiderationEvent::NoChangeConfirmed(
            NoChangeConfirmed {
                reconsideration: 1,
                topic_id: TOPIC,
                topic_version: 6,
                member: A,
                reason: r(90, 1),
            }
        )])
    );
}

#[test]
fn the_last_related_confirmation_closes_with_every_related_member_in_set_order() {
    let mut state = open_state();
    let related = facts(&[A, B], 6);
    // B confirms first; the closure still lists A before B.
    let first = confirm_and_fold(&mut state, &related, B, id(202));
    assert_eq!(first.len(), 1);
    let tally = no_change_tally(&related, state.open().unwrap());
    assert_eq!(
        tally,
        NoChangeTally {
            confirmed: 1,
            required: 2,
            too_few: false,
        }
    );
    let second = confirm(&state, &related, A, id(201)).unwrap();
    assert_eq!(second.len(), 2);
    assert_eq!(
        second[1],
        ReconsiderationEvent::ReconsiderationClosed(ReconsiderationClosed {
            reconsideration: 1,
            topic_id: TOPIC,
            topic_version: 6,
            confirmations: vec![
                NoChangeConfirmation {
                    member: A,
                    confirmation_id: id(201),
                },
                NoChangeConfirmation {
                    member: B,
                    confirmation_id: id(202),
                },
            ],
        })
    );
    confirm_and_fold(&mut state, &related, A, id(201));
    assert!(state.open().is_none());
    assert_eq!(
        state.agreed.map(|agreed| agreed.agreed_topic_version),
        Some(6)
    );
    // Closed: nothing is left to confirm.
    assert_eq!(
        confirm(&state, &related, A, id(205)),
        Err(ReconsiderationError::NotOpen)
    );
}

#[test]
fn a_single_related_member_never_closes_alone() {
    let mut state = open_state();
    let alone = facts(&[A], 6);
    let events = confirm_and_fold(&mut state, &alone, A, id(201));
    assert_eq!(events.len(), 1);
    assert!(state.open().is_some());
    assert_eq!(
        no_change_tally(&alone, state.open().unwrap()),
        NoChangeTally {
            confirmed: 1,
            required: 1,
            too_few: true,
        }
    );
}

#[test]
fn confirmations_of_people_no_longer_related_are_excluded() {
    let mut state = open_state();
    let three = facts(&[A, B, D], 6);
    assert_eq!(confirm_and_fold(&mut state, &three, A, id(201)).len(), 1);
    assert_eq!(confirm_and_fold(&mut state, &three, B, id(202)).len(), 1);
    // A is no longer related (pure facts; the topic version is held fixed so
    // only the related set differs).
    let two = facts(&[B, D], 6);
    assert_eq!(
        no_change_tally(&two, state.open().unwrap()),
        NoChangeTally {
            confirmed: 1,
            required: 2,
            too_few: false,
        }
    );
    let events = confirm(&state, &two, D, id(203)).unwrap();
    let ReconsiderationEvent::ReconsiderationClosed(closure) = &events[1] else {
        panic!("closes: {events:?}");
    };
    assert_eq!(
        closure.confirmations,
        vec![
            NoChangeConfirmation {
                member: B,
                confirmation_id: id(202),
            },
            NoChangeConfirmation {
                member: D,
                confirmation_id: id(203),
            },
        ]
    );
}

#[test]
fn confirmations_at_an_earlier_topic_version_never_count() {
    let mut state = open_state();
    let at_six = facts(&[A, B], 6);
    confirm_and_fold(&mut state, &at_six, A, id(201));
    // The topic advanced: A's confirmation stays recorded but does not count.
    let at_seven = facts(&[A, B], 7);
    assert_eq!(
        no_change_tally(&at_seven, state.open().unwrap()),
        NoChangeTally {
            confirmed: 0,
            required: 2,
            too_few: false,
        }
    );
    let events = confirm_and_fold(&mut state, &at_seven, B, id(202));
    assert_eq!(events.len(), 1, "A's Topic v6 confirmation does not close");
    assert!(state.open().is_some());
    // A may confirm again at the new version, which closes.
    let events = confirm(&state, &at_seven, A, id(203)).unwrap();
    assert_eq!(events.len(), 2);
    let ReconsiderationEvent::ReconsiderationClosed(closure) = &events[1] else {
        panic!("closes: {events:?}");
    };
    assert_eq!(closure.topic_version, 7);
    assert_eq!(
        closure.confirmations,
        vec![
            NoChangeConfirmation {
                member: A,
                confirmation_id: id(203),
            },
            NoChangeConfirmation {
                member: B,
                confirmation_id: id(202),
            },
        ]
    );
}

#[test]
fn error_messages_shown_to_people_are_fixed() {
    assert_eq!(
        ReconsiderationError::NotRelated.to_string(),
        "Only related members can confirm that no change is needed."
    );
    assert_eq!(
        ReconsiderationError::NotOpen.to_string(),
        "There is no open reconsideration to confirm."
    );
    assert_eq!(
        ReconsiderationError::AlreadyConfirmed.to_string(),
        "You already confirmed at this topic version that no change is needed."
    );
}
