// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client statement correction and supersession: the correction event and
//! the `supersedes` field (goldens and wire shape), the relay-stream fold of
//! both, the correction and supersession decision tables, the revision facts
//! and cause, and citations after a correction.
use ideapot_domain::{
    access::TopicAccessFacts,
    canonicalize,
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    claim::ClientStatementCitation,
    client_relay::*,
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::de::IgnoredAny;
use std::collections::BTreeMap;

const TOPIC: Uuid = Uuid::from_u128(1);
/// Another topic.
const OTHER: Uuid = Uuid::from_u128(2);
/// The topic owner, a related member.
const O: Uuid = Uuid::from_u128(11);
/// A related member.
const B: Uuid = Uuid::from_u128(12);
/// A current member who is not related: the recorder of the answers.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);
/// A claim of the topic at v1, the one record a later statement may mark.
const A: Uuid = Uuid::from_u128(20);

/// 2025-11-03T00:00:00Z, the entry 1 golden's source date.
const SAID: i64 = 1_762_128_000_000_000;
const DAY: i64 = 86_400_000_000;
/// The recording time of every command below.
const NOW: i64 = SAID + DAY;

type R = ClientRelayEvent;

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

fn regen_or_assert(file: &str, actual: &str, expected: &str) {
    assert_eq!(
        actual,
        expected.trim(),
        "canonical golden mismatch for {file}"
    );
}

/// The position of a length-prefixed canonical map key in the bytes.
fn key_position(bytes: &[u8], name: &str) -> Option<usize> {
    let mut needle = (name.len() as u64).to_be_bytes().to_vec();
    needle.extend_from_slice(name.as_bytes());
    bytes
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
}

// ── Goldens and wire shape ───────────────────────────────────────────────────

/// The entry 1 golden answer.
fn golden_answer() -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: r(6, 1),
        speaker: r(7, 1),
        channel: ClientChannel::Email,
        source_time_micros: SAID,
        recorder: id(4),
        changes: None,
        supersedes: None,
    }
}

/// The entry 1 golden answer corrected by its recorder to wording v2.
fn golden_corrected() -> ClientStatementCorrected {
    ClientStatementCorrected {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        version: 2,
        quote: r(8, 1),
        speaker: r(9, 1),
        channel: ClientChannel::Email,
        source_time_micros: SAID,
        reason: r(10, 1),
        corrected_by: id(4),
    }
}

/// The entry 1 golden answer as statement 2, superseding statement 1.
fn golden_superseding() -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement: 2,
        supersedes: Some(1),
        ..golden_answer()
    }
}

const CORRECTED_KEYS: &[&str] = &[
    "channel",
    "corrected_by",
    "event_type",
    "quote",
    "reason",
    "source_time_micros",
    "speaker",
    "statement",
    "statement_id",
    "topic_id",
    "topic_version",
    "version",
];

const SUPERSEDING_KEYS: &[&str] = &[
    "channel",
    "event_type",
    "kind",
    "quote",
    "recorder",
    "source_time_micros",
    "speaker",
    "statement",
    "statement_id",
    "supersedes",
    "topic_id",
    "topic_version",
];

fn golden_events() -> Vec<(&'static str, R, &'static [&'static str], &'static str)> {
    vec![
        (
            "client_relay_statement_corrected",
            R::ClientStatementCorrected(golden_corrected()),
            CORRECTED_KEYS,
            include_str!("golden/client_relay_statement_corrected.canonical.hex"),
        ),
        (
            "client_relay_statement_recorded_supersedes",
            R::ClientStatementRecorded(golden_superseding()),
            SUPERSEDING_KEYS,
            include_str!("golden/client_relay_statement_recorded_supersedes.canonical.hex"),
        ),
    ]
}

#[test]
fn correction_and_supersession_replay_static_canonical_goldens() {
    for (name, event, _, expected) in golden_events() {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&DomainEvent::ClientRelay(event)),
            expected,
        );
    }
}

#[test]
fn an_absent_supersedes_keeps_the_entry_1_bytes() {
    // Read only: the entry 1 golden is never rewritten.
    let entry_1 = include_str!("golden/client_relay_statement_recorded.canonical.hex");
    assert_eq!(
        encode_hex(&DomainEvent::ClientRelay(R::ClientStatementRecorded(
            golden_answer()
        ))),
        entry_1.trim()
    );
    let unsuperseded = canonicalize(&golden_answer());
    assert_eq!(key_position(unsuperseded.as_bytes(), "supersedes"), None);
    let superseding = canonicalize(&golden_superseding());
    assert!(key_position(superseding.as_bytes(), "supersedes").is_some());
}

#[test]
fn canonical_keys_sit_in_name_order_with_the_event_type() {
    for (name, event, keys, _) in golden_events() {
        let bytes = canonicalize(&event);
        // Content references also contain a nested `version` key. Search
        // after the preceding top-level field, not from the map's start.
        let mut after = 0;
        let positions: Vec<usize> = keys
            .iter()
            .map(|key| {
                let position = key_position(&bytes.as_bytes()[after..], key)
                    .map(|relative| after + relative)
                    .expect("canonical field");
                after = position + 8 + key.len();
                position
            })
            .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{name} {positions:?}"
        );
        // The top-level map has exactly these keys.
        assert_eq!(
            &bytes.as_bytes()[2..10],
            &(keys.len() as u64).to_be_bytes(),
            "{name} key count"
        );
    }
}

#[test]
fn the_domain_event_nests_the_correction_under_the_client_relay_key() {
    for (name, event, _, _) in golden_events() {
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("ClientRelay", &event);
        encoder.finish_map();
        assert_eq!(
            canonicalize(&DomainEvent::ClientRelay(event.clone())),
            encoder.finish(),
            "nested canonical shape for {name}"
        );
        assert_eq!(event.topic_id(), id(1));
    }
    let mut corrected = golden_corrected();
    corrected.topic_id = id(42);
    assert_eq!(R::ClientStatementCorrected(corrected).topic_id(), id(42));
}

#[test]
fn serde_is_externally_tagged_with_the_canonical_payload_keys() -> Result<(), serde_json::Error> {
    let arms = ["ClientStatementCorrected", "ClientStatementRecorded"];
    for ((_, event, keys, _), arm) in golden_events().into_iter().zip(arms) {
        let json = serde_json::to_string(&event)?;
        let outer: BTreeMap<String, BTreeMap<String, IgnoredAny>> = serde_json::from_str(&json)?;
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec![arm]
        );
        let payload: Vec<&str> = outer[arm].keys().map(String::as_str).collect();
        let canonical: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|key| *key != "event_type")
            .collect();
        assert_eq!(payload, canonical, "{arm} payload keys");
        let round: ClientRelayEvent = serde_json::from_str(&json)?;
        assert_eq!(round, event);
    }
    // No `supersedes` key without a superseded statement, and its absence
    // reads back as `None`.
    let unsuperseded = serde_json::to_string(&R::ClientStatementRecorded(golden_answer()))?;
    assert!(!unsuperseded.contains("supersedes"));
    let superseding = serde_json::to_string(&R::ClientStatementRecorded(golden_superseding()))?;
    assert!(superseding.contains(r#""supersedes":1"#));
    let round: ClientRelayEvent = serde_json::from_str(&unsuperseded)?;
    assert_eq!(round, R::ClientStatementRecorded(golden_answer()));
    Ok(())
}

// ── Fixture ──────────────────────────────────────────────────────────────────

/// One topic: owner O and B related, C a member only, E an outsider.
fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: [O, B, C].into(),
        related: [O, B].into(),
        version: 7,
    }
}

/// The topic's one claim A at v1.
fn context() -> ClientContextFacts {
    ClientContextFacts {
        claims: vec![(A, 1)],
        ..ClientContextFacts::default()
    }
}

fn posed(question: u64, topic_id: Uuid) -> R {
    R::ClientQuestionPosed(ClientQuestionPosed {
        question,
        topic_id,
        topic_version: 7,
        author: C,
        body: r(100 + u128::from(question), 1),
    })
}

fn statement(statement: u64, kind: ClientStatementKind, topic_id: Uuid) -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement,
        statement_id: id(200 + u128::from(statement)),
        topic_id,
        topic_version: 7,
        kind,
        quote: r(300 + u128::from(statement), 1),
        speaker: r(400 + u128::from(statement), 1),
        channel: ClientChannel::Call,
        source_time_micros: SAID,
        recorder: C,
        changes: None,
        supersedes: None,
    }
}

fn answer(number: u64, question: u64) -> ClientStatementRecorded {
    statement(number, ClientStatementKind::Answer { question }, TOPIC)
}

fn opinion(number: u64) -> ClientStatementRecorded {
    ClientStatementRecorded {
        recorder: B,
        ..statement(number, ClientStatementKind::Opinion, TOPIC)
    }
}

fn superseding(number: u64, kind: ClientStatementKind, supersedes: u64) -> ClientStatementRecorded {
    ClientStatementRecorded {
        recorder: B,
        supersedes: Some(supersedes),
        ..statement(number, kind, TOPIC)
    }
}

/// Statement `number` corrected to wording `version` by its recorder C.
fn corrected(number: u64, version: u64) -> ClientStatementCorrected {
    let n = u128::from(number) * 10 + u128::from(version);
    ClientStatementCorrected {
        statement: number,
        statement_id: id(200 + u128::from(number)),
        topic_id: TOPIC,
        topic_version: 7,
        version,
        quote: r(500 + n, 1),
        speaker: r(600 + n, 1),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID - DAY,
        reason: r(700 + n, 1),
        corrected_by: C,
    }
}

fn fold(events: &[R]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

/// Questions 1 and 2; statement 1 C's answer to question 1, statement 2 B's
/// opinion, statement 3 C's answer to question 2. Relay version 5.
fn base_events() -> Vec<R> {
    vec![
        posed(1, TOPIC),
        posed(2, TOPIC),
        R::ClientStatementRecorded(answer(1, 1)),
        R::ClientStatementRecorded(opinion(2)),
        R::ClientStatementRecorded(answer(3, 2)),
    ]
}

fn base() -> ClientRelayState {
    fold(&base_events()).expect("in-order relay")
}

fn with(events: &[R]) -> ClientRelayState {
    let mut all = base_events();
    all.extend_from_slice(events);
    fold(&all).expect("in-order relay")
}

fn wording_of(corrected: &ClientStatementCorrected) -> ClientWording {
    ClientWording {
        quote: corrected.quote.clone(),
        speaker: corrected.speaker.clone(),
        channel: corrected.channel,
        source_time_micros: corrected.source_time_micros,
    }
}

// ── Fold ─────────────────────────────────────────────────────────────────────

#[test]
fn a_recorded_statement_starts_at_wording_version_1_with_its_recorded_wording() {
    let state = base();
    let record = state.statement(1).expect("statement 1");
    assert_eq!(record.version, 1);
    assert_eq!(
        record.current,
        ClientWording {
            quote: r(301, 1),
            speaker: r(401, 1),
            channel: ClientChannel::Call,
            source_time_micros: SAID,
        }
    );
    assert!(record.corrections.is_empty());
    assert_eq!(record.superseded_by, None);
}

#[test]
fn each_correction_moves_the_current_wording_to_the_next_version() {
    let mut state = base();
    let second = corrected(1, 2);
    evolve(
        &mut state,
        id(950),
        &R::ClientStatementCorrected(second.clone()),
    )
    .expect("v2");
    let third = corrected(1, 3);
    evolve(
        &mut state,
        id(951),
        &R::ClientStatementCorrected(third.clone()),
    )
    .expect("v3");
    assert_eq!(state.version, 7);
    let record = state.statement(1).expect("statement 1");
    assert_eq!(record.version, 3);
    assert_eq!(record.current, wording_of(&third));
    assert_eq!(
        record.corrections,
        vec![
            CorrectionRecord {
                event_id: id(950),
                corrected: second,
            },
            CorrectionRecord {
                event_id: id(951),
                corrected: third,
            },
        ]
    );
    // The recording event, kind and question stay as recorded; the other
    // statements are untouched.
    assert_eq!(record.recorded, answer(1, 1));
    assert_eq!(record.event_id, id(902));
    assert_eq!(state.statement(3), base().statement(3));
}

#[test]
fn an_out_of_order_correction_leaves_the_state_untouched() {
    let state = base();
    let cases = [
        // A skipped wording version, the same version, version 0.
        corrected(1, 3),
        corrected(1, 1),
        corrected(1, 0),
        // The number names another statement than the id.
        ClientStatementCorrected {
            statement_id: id(299),
            ..corrected(1, 2)
        },
        ClientStatementCorrected {
            statement: 2,
            ..corrected(1, 2)
        },
        // An unknown number, number 0, another topic.
        ClientStatementCorrected {
            statement: 9,
            ..corrected(1, 2)
        },
        ClientStatementCorrected {
            statement: 0,
            ..corrected(1, 2)
        },
        ClientStatementCorrected {
            topic_id: OTHER,
            ..corrected(1, 2)
        },
    ];
    for bad in cases {
        let mut folded = state.clone();
        assert_eq!(
            evolve(
                &mut folded,
                id(950),
                &R::ClientStatementCorrected(bad.clone())
            ),
            Err(ClientRelayError::OutOfOrder),
            "{bad:?}"
        );
        assert_eq!(folded, state, "{bad:?}");
    }
    let mut empty = ClientRelayState::default();
    assert_eq!(
        evolve(
            &mut empty,
            id(950),
            &R::ClientStatementCorrected(corrected(1, 2))
        ),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(empty, ClientRelayState::default());
}

#[test]
fn a_superseding_statement_marks_the_earlier_one_and_chains_stay_linear() {
    let answer_1 = ClientStatementKind::Answer { question: 1 };
    let state = with(&[
        R::ClientStatementRecorded(superseding(4, answer_1, 1)),
        R::ClientStatementRecorded(superseding(5, answer_1, 4)),
        R::ClientStatementRecorded(superseding(6, ClientStatementKind::Opinion, 2)),
    ]);
    let superseded_by = |number| {
        state
            .statement(number)
            .and_then(|record| record.superseded_by)
    };
    assert_eq!(superseded_by(1), Some(4));
    assert_eq!(superseded_by(4), Some(5));
    assert_eq!(superseded_by(5), None);
    assert_eq!(superseded_by(2), Some(6));
    assert_eq!(superseded_by(3), None);
    // The superseded statements keep their own wording and version.
    let first = state.statement(1).expect("statement 1");
    assert_eq!(first.version, 1);
    assert_eq!(first.recorded, answer(1, 1));
    // Answers to question 1 list the earlier and the later statements.
    assert_eq!(
        state
            .answers_to(1)
            .map(|record| record.recorded.statement)
            .collect::<Vec<_>>(),
        vec![1, 4, 5]
    );
    assert_eq!(
        state
            .opinions()
            .map(|record| record.recorded.statement)
            .collect::<Vec<_>>(),
        vec![2, 6]
    );
}

#[test]
fn an_out_of_order_supersession_leaves_the_state_untouched() {
    let answer_1 = ClientStatementKind::Answer { question: 1 };
    let answer_2 = ClientStatementKind::Answer { question: 2 };
    let state = with(&[R::ClientStatementRecorded(superseding(4, answer_1, 1))]);
    let cases = [
        // Another question, another kind (both ways).
        superseding(5, answer_2, 4),
        superseding(5, ClientStatementKind::Opinion, 4),
        superseding(5, answer_1, 2),
        // Twice: statement 1 is already superseded by 4.
        superseding(5, answer_1, 1),
        // Itself, a later number, an unknown number and 0.
        superseding(5, answer_1, 5),
        superseding(5, answer_1, 6),
        superseding(5, answer_1, 99),
        superseding(5, answer_1, 0),
    ];
    for bad in cases {
        let mut folded = state.clone();
        assert_eq!(
            evolve(
                &mut folded,
                id(960),
                &R::ClientStatementRecorded(bad.clone())
            ),
            Err(ClientRelayError::OutOfOrder),
            "{bad:?}"
        );
        assert_eq!(folded, state, "{bad:?}");
    }
}

#[test]
fn a_superseded_statement_can_still_be_corrected() {
    let state = with(&[
        R::ClientStatementRecorded(superseding(
            4,
            ClientStatementKind::Answer { question: 1 },
            1,
        )),
        R::ClientStatementCorrected(corrected(1, 2)),
    ]);
    let record = state.statement(1).expect("statement 1");
    assert_eq!((record.version, record.superseded_by), (2, Some(4)));
}

// ── Correction decisions ─────────────────────────────────────────────────────

fn correct(by: Uuid, number: u64, version: u64) -> CorrectClientStatement {
    CorrectClientStatement {
        topic_id: TOPIC,
        statement: number,
        version,
        corrected_by: by,
        quote: r(800, 1),
        speaker: r(801, 1),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID,
        reason: r(802, 1),
        recorded_at_micros: NOW,
    }
}

#[test]
fn only_the_recorder_who_is_a_current_member_may_correct() {
    let state = base();
    let facts = facts();
    let number = |result: Result<&StatementRecord, ClientRelayError>| {
        result.map(|record| record.recorded.statement)
    };
    assert_eq!(
        number(authorize_correction(&facts, &state, TOPIC, 1, C)),
        Ok(1)
    );
    // B recorded the opinion.
    assert_eq!(
        number(authorize_correction(&facts, &state, TOPIC, 2, B)),
        Ok(2)
    );
    // The owner and a related member are not the recorder.
    for principal in [O, B] {
        assert_eq!(
            number(authorize_correction(&facts, &state, TOPIC, 1, principal)),
            Err(ClientRelayError::NotRecorder)
        );
    }
    // A removed recorder is no longer a member, whatever the statement.
    let mut removed = facts.clone();
    removed.members.remove(&C);
    for statement in [1, 999] {
        assert_eq!(
            number(authorize_correction(&removed, &state, TOPIC, statement, C)),
            Err(ClientRelayError::NotMember)
        );
    }
    // An outsider and another topic come first.
    assert_eq!(
        number(authorize_correction(&facts, &state, TOPIC, 999, E)),
        Err(ClientRelayError::NotMember)
    );
    assert_eq!(
        number(authorize_correction(&facts, &state, OTHER, 1, C)),
        Err(ClientRelayError::NotMember)
    );
}

#[test]
fn every_statement_outside_this_topic_is_the_same_refusal() {
    let state = base();
    let other = fold(&[
        posed(1, OTHER),
        R::ClientStatementRecorded(statement(
            1,
            ClientStatementKind::Answer { question: 1 },
            OTHER,
        )),
        R::ClientStatementRecorded(statement(2, ClientStatementKind::Opinion, OTHER)),
    ])
    .expect("other topic");
    let empty = ClientRelayState::default();
    let refusals = [
        authorize_correction(&facts(), &state, TOPIC, 999, O),
        authorize_correction(&facts(), &state, TOPIC, 0, O),
        authorize_correction(&facts(), &state, TOPIC, u64::MAX, O),
        authorize_correction(&facts(), &empty, TOPIC, 1, C),
        authorize_correction(&facts(), &other, TOPIC, 1, C),
        authorize_correction(&facts(), &other, TOPIC, 2, C),
    ];
    for refusal in refusals {
        assert_eq!(
            refusal.map(|record| record.recorded.statement),
            Err(ClientRelayError::NoSuchStatement)
        );
    }
}

#[test]
fn the_recorder_corrects_to_the_next_wording_version() {
    let state = base();
    assert_eq!(
        decide_correct(&facts(), &state, correct(C, 1, 1)),
        Ok(ClientStatementCorrected {
            statement: 1,
            statement_id: id(201),
            topic_id: TOPIC,
            topic_version: 7,
            version: 2,
            quote: r(800, 1),
            speaker: r(801, 1),
            channel: ClientChannel::Meeting,
            source_time_micros: SAID,
            reason: r(802, 1),
            corrected_by: C,
        })
    );
    // After a correction the next one names v2 and records v3.
    let corrected = with(&[R::ClientStatementCorrected(corrected(1, 2))]);
    assert_eq!(
        decide_correct(&facts(), &corrected, correct(C, 1, 1)),
        Err(ClientRelayError::Conflict)
    );
    assert_eq!(
        decide_correct(&facts(), &corrected, correct(C, 1, 2)).map(|event| event.version),
        Ok(3)
    );
    // A superseded statement is still corrected.
    let superseded = with(&[R::ClientStatementRecorded(superseding(
        4,
        ClientStatementKind::Answer { question: 1 },
        1,
    ))]);
    assert_eq!(
        decide_correct(&facts(), &superseded, correct(C, 1, 1)).map(|event| event.version),
        Ok(2)
    );
}

#[test]
fn the_correction_decision_checks_in_its_order() {
    let state = base();
    let facts = facts();
    // Every stage fails at once; each earlier failure wins.
    let all_wrong = |by, number| CorrectClientStatement {
        version: 9,
        quote: r(800, 0),
        source_time_micros: NOW + DAY + 1,
        ..correct(by, number, 1)
    };
    assert_eq!(
        decide_correct(&facts, &state, all_wrong(E, 999)),
        Err(ClientRelayError::NotMember)
    );
    assert_eq!(
        decide_correct(&facts, &state, all_wrong(O, 999)),
        Err(ClientRelayError::NoSuchStatement)
    );
    assert_eq!(
        decide_correct(&facts, &state, all_wrong(O, 1)),
        Err(ClientRelayError::NotRecorder)
    );
    assert_eq!(
        decide_correct(&facts, &state, all_wrong(C, 1)),
        Err(ClientRelayError::SaidAfterRecording)
    );
    assert_eq!(
        decide_correct(
            &facts,
            &state,
            CorrectClientStatement {
                source_time_micros: SAID,
                ..all_wrong(C, 1)
            }
        ),
        Err(ClientRelayError::Conflict)
    );
    for zero in [
        CorrectClientStatement {
            quote: r(800, 0),
            ..correct(C, 1, 1)
        },
        CorrectClientStatement {
            speaker: r(801, 0),
            ..correct(C, 1, 1)
        },
        CorrectClientStatement {
            reason: r(802, 0),
            ..correct(C, 1, 1)
        },
    ] {
        assert_eq!(
            decide_correct(&facts, &state, zero),
            Err(ClientRelayError::InvalidContentReference)
        );
    }
    // A wording version that cannot grow is a conflict.
    let mut full = state.clone();
    full.statements[0].version = u64::MAX;
    assert_eq!(
        decide_correct(&facts, &full, correct(C, 1, u64::MAX)),
        Err(ClientRelayError::Conflict)
    );
}

#[test]
fn the_corrected_date_may_lie_one_day_past_the_recording_time() {
    let state = base();
    let at = |source_time_micros| CorrectClientStatement {
        source_time_micros,
        ..correct(C, 1, 1)
    };
    assert!(decide_correct(&facts(), &state, at(NOW + DAY)).is_ok());
    assert_eq!(
        decide_correct(&facts(), &state, at(NOW + DAY + 1)),
        Err(ClientRelayError::SaidAfterRecording)
    );
}

// ── Supersession decisions ───────────────────────────────────────────────────

fn supersede(
    recorder: Uuid,
    supersedes: u64,
    changes: Vec<ClientContextMark>,
) -> SupersedeClientStatement {
    SupersedeClientStatement {
        topic_id: TOPIC,
        statement_id: id(990),
        recorder,
        supersedes,
        quote: r(991, 1),
        speaker: r(992, 1),
        channel: ClientChannel::Message,
        source_time_micros: SAID,
        recorded_at_micros: NOW,
        changes,
    }
}

fn claim(id: Uuid, version: u64) -> ClientContextMark {
    ClientContextMark::Claim { id, version }
}

#[test]
fn any_member_records_the_later_statement_with_the_earlier_kind() {
    let state = base();
    let later = |recorder, supersedes, changes| {
        decide_supersede(
            &facts(),
            &state,
            &context(),
            supersede(recorder, supersedes, changes),
        )
    };
    // An answer is superseded by an answer to the same question.
    assert_eq!(
        later(O, 1, Vec::new()),
        Ok(ClientStatementRecorded {
            statement: 4,
            statement_id: id(990),
            topic_id: TOPIC,
            topic_version: 7,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: r(991, 1),
            speaker: r(992, 1),
            channel: ClientChannel::Message,
            source_time_micros: SAID,
            recorder: O,
            changes: None,
            supersedes: Some(1),
        })
    );
    // An opinion by an opinion, recorded by a member who is not related; the
    // later statement may itself mark what it changes.
    let opinion = later(C, 2, vec![claim(A, 1)]).expect("later opinion");
    assert_eq!(opinion.kind, ClientStatementKind::Opinion);
    assert_eq!(opinion.supersedes, Some(2));
    assert_eq!(
        opinion.changes,
        Some(vec![ClientContextTarget::Claim { id: A, version: 1 }])
    );
    assert_eq!(
        later(B, 3, Vec::new()).map(|recorded| recorded.kind),
        Ok(ClientStatementKind::Answer { question: 2 })
    );
    // The decided event folds in order.
    let recorded = later(O, 1, Vec::new()).expect("later answer");
    let mut folded = state.clone();
    evolve(&mut folded, id(970), &R::ClientStatementRecorded(recorded)).expect("in order");
    assert_eq!(
        folded.statement(1).and_then(|record| record.superseded_by),
        Some(4)
    );
}

#[test]
fn the_supersession_decision_checks_in_its_order() {
    let facts = facts();
    let context = context();
    let superseded = with(&[R::ClientStatementRecorded(superseding(
        4,
        ClientStatementKind::Answer { question: 1 },
        1,
    ))]);
    let nine: Vec<ClientContextMark> = (30..39).map(|n| claim(id(n), 1)).collect();
    let decide =
        |state: &ClientRelayState, command| decide_supersede(&facts, state, &context, command);
    // Each case also fails every later stage.
    let late = NOW + DAY + 1;
    let all_later = |recorder, supersedes| SupersedeClientStatement {
        source_time_micros: late,
        quote: r(991, 0),
        ..supersede(recorder, supersedes, nine.clone())
    };
    // 1. Not a member, 2. no such statement (unknown, 0, another topic).
    assert_eq!(
        decide(&superseded, all_later(E, 999)),
        Err(ClientRelayError::NotMember)
    );
    for number in [999, 0, u64::MAX] {
        assert_eq!(
            decide(&superseded, all_later(B, number)),
            Err(ClientRelayError::NoSuchStatement)
        );
    }
    let other = fold(&[R::ClientStatementRecorded(statement(
        1,
        ClientStatementKind::Opinion,
        OTHER,
    ))])
    .expect("other topic");
    assert_eq!(
        decide(&other, all_later(B, 1)),
        Err(ClientRelayError::NoSuchStatement)
    );
    // 3. Already superseded.
    assert_eq!(
        decide(&superseded, all_later(B, 1)),
        Err(ClientRelayError::AlreadySuperseded)
    );
    // 4. The date, 5. too many marks.
    assert_eq!(
        decide(&superseded, all_later(B, 4)),
        Err(ClientRelayError::SaidAfterRecording)
    );
    assert_eq!(
        decide(
            &superseded,
            SupersedeClientStatement {
                source_time_micros: SAID,
                ..all_later(B, 4)
            }
        ),
        Err(ClientRelayError::TooManyContextTargets)
    );
    // 6. A repeated mark, 7. an unknown target, 8. a stale version, each
    // with a version-0 quote.
    for (marks, error) in [
        (
            vec![claim(A, 1), claim(A, 1)],
            ClientRelayError::DuplicateContextTarget,
        ),
        (
            vec![claim(A, 2), claim(id(99), 1)],
            ClientRelayError::NoSuchContextTarget,
        ),
        (vec![claim(A, 2)], ClientRelayError::Conflict),
    ] {
        assert_eq!(
            decide(
                &superseded,
                SupersedeClientStatement {
                    source_time_micros: SAID,
                    changes: marks,
                    ..all_later(B, 4)
                }
            ),
            Err(error)
        );
    }
    // 9. The content references.
    for zero in [
        SupersedeClientStatement {
            quote: r(991, 0),
            ..supersede(B, 4, Vec::new())
        },
        SupersedeClientStatement {
            speaker: r(992, 0),
            ..supersede(B, 4, Vec::new())
        },
    ] {
        assert_eq!(
            decide(&superseded, zero),
            Err(ClientRelayError::InvalidContentReference)
        );
    }
    // 10. The next number; the one-day leeway holds as for an answer.
    assert_eq!(
        decide(
            &superseded,
            SupersedeClientStatement {
                source_time_micros: NOW + DAY,
                ..supersede(B, 4, Vec::new())
            }
        )
        .map(|recorded| (recorded.statement, recorded.supersedes)),
        Ok((5, Some(4)))
    );
}

#[test]
fn the_new_refusals_read_as_the_plan_words_them() {
    assert_eq!(
        ClientRelayError::NoSuchStatement.to_string(),
        "There is no such client statement in this topic."
    );
    assert_eq!(
        ClientRelayError::NotRecorder.to_string(),
        "Only the member who recorded this client statement can correct it."
    );
    assert_eq!(
        ClientRelayError::AlreadySuperseded.to_string(),
        "This client statement was already superseded. Record what the client said later against the latest statement."
    );
}

// ── Revision facts and cause ─────────────────────────────────────────────────

#[test]
fn a_revision_advances_when_the_statement_moved_the_context_or_is_cited() {
    let cited = vec![(id(20), 3)];
    for (advanced, citing_claims, expected) in [
        (false, Vec::new(), false),
        (true, Vec::new(), true),
        (false, cited.clone(), true),
        (true, cited, true),
    ] {
        let facts = ClientRevisionFacts {
            advanced,
            citing_claims,
        };
        assert_eq!(revision_advances(&facts), expected, "{facts:?}");
    }
    assert!(!revision_advances(&ClientRevisionFacts::default()));
}

#[test]
fn the_revision_cause_is_the_client_statement_cause_of_its_source_event() {
    // A correction: the corrected statement and the correction event.
    assert_eq!(
        revision_cause(id(950), id(201)),
        ChangeCause {
            kind: ChangeCauseKind::ClientStatementRecorded,
            target: ChangeTarget::ClientStatement { id: id(201) },
            event_id: id(950),
        }
    );
    // A supersession: the new statement and its own recording event, the
    // same cause a marked later statement carries.
    let marked = ClientStatementRecorded {
        changes: Some(vec![ClientContextTarget::Claim { id: A, version: 1 }]),
        ..superseding(4, ClientStatementKind::Answer { question: 1 }, 1)
    };
    assert_eq!(
        context_cause(id(960), &marked),
        Some(revision_cause(id(960), marked.statement_id))
    );
}

// ── Citations after a correction ─────────────────────────────────────────────

#[test]
fn a_citation_names_the_current_wording_version() {
    let state = with(&[R::ClientStatementCorrected(corrected(1, 2))]);
    let cite = |version| {
        cite_statements(
            &state,
            TOPIC,
            &[StatementCite {
                statement: 1,
                version,
            }],
        )
    };
    assert_eq!(cite(1), Err(ClientRelayError::Conflict));
    assert_eq!(
        cite(2),
        Ok(vec![ClientStatementCitation {
            statement_id: id(201),
            version: 2,
        }])
    );
    // A superseded statement is still cited at its own version.
    let superseded = with(&[R::ClientStatementRecorded(superseding(
        4,
        ClientStatementKind::Answer { question: 1 },
        1,
    ))]);
    assert_eq!(
        cite_statements(
            &superseded,
            TOPIC,
            &[
                StatementCite {
                    statement: 4,
                    version: 1,
                },
                StatementCite {
                    statement: 1,
                    version: 1,
                },
            ]
        ),
        Ok(vec![
            ClientStatementCitation {
                statement_id: id(201),
                version: 1,
            },
            ClientStatementCitation {
                statement_id: id(204),
                version: 1,
            },
        ])
    );
}
