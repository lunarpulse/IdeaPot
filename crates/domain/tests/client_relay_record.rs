// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Question relays and recorded no responses: the two events (goldens, the
//! nested canonical shape, key sets and wire shape), the relay-stream fold of
//! both, the relay and no-response decision tables with their date
//! boundaries, the independent numbers, and the question status that follows
//! from the relay records alone.
use ideapot_domain::{
    access::TopicAccessFacts, canonicalize, client_relay::*, topic::ContentRef, DomainEvent,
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
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);

/// 2025-11-03T00:00:00Z, the relay golden's date.
const RELAYED: i64 = 1_762_128_000_000_000;
/// 2025-11-10T00:00:00Z, the no-response golden's date.
const CHECKED: i64 = 1_762_732_800_000_000;
const DAY: i64 = 86_400_000_000;
/// The recording time of every command below: the checked day's midnight.
const NOW: i64 = CHECKED;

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

fn golden_relayed() -> ClientQuestionRelayed {
    ClientQuestionRelayed {
        relay: 1,
        question: 1,
        topic_id: id(1),
        topic_version: 7,
        channel: ClientChannel::Email,
        relayed_on_micros: RELAYED,
        relayer: id(4),
    }
}

fn golden_no_response() -> ClientNoResponseRecorded {
    ClientNoResponseRecorded {
        no_response: 1,
        question: 1,
        relay: 1,
        topic_id: id(1),
        topic_version: 7,
        checked_on_micros: CHECKED,
        reason: r(8, 1),
        recorder: id(3),
    }
}

const RELAYED_KEYS: &[&str] = &[
    "channel",
    "event_type",
    "question",
    "relay",
    "relayed_on_micros",
    "relayer",
    "topic_id",
    "topic_version",
];

const NO_RESPONSE_KEYS: &[&str] = &[
    "checked_on_micros",
    "event_type",
    "no_response",
    "question",
    "reason",
    "recorder",
    "relay",
    "topic_id",
    "topic_version",
];

fn golden_events() -> Vec<(&'static str, R, &'static [&'static str], &'static str)> {
    vec![
        (
            "client_relay_question_relayed",
            R::ClientQuestionRelayed(golden_relayed()),
            RELAYED_KEYS,
            include_str!("golden/client_relay_question_relayed.canonical.hex"),
        ),
        (
            "client_relay_no_response_recorded",
            R::ClientNoResponseRecorded(golden_no_response()),
            NO_RESPONSE_KEYS,
            include_str!("golden/client_relay_no_response_recorded.canonical.hex"),
        ),
    ]
}

#[test]
fn relay_and_no_response_replay_static_canonical_goldens() {
    for (name, event, _, expected) in golden_events() {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&DomainEvent::ClientRelay(event)),
            expected,
        );
    }
}

#[test]
fn the_domain_event_nests_both_records_under_the_client_relay_key() {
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
    }
}

#[test]
fn canonical_keys_sit_in_name_order_with_the_event_type() {
    for (name, event, keys, _) in golden_events() {
        let bytes = canonicalize(&event);
        // The reason reference also contains a nested `version` key. Search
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
    // The event type is the arm's name.
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("channel", &ClientChannel::Email);
    encoder.field("event_type", "ClientQuestionRelayed");
    encoder.field("question", &1u64);
    encoder.field("relay", &1u64);
    encoder.field("relayed_on_micros", &RELAYED);
    encoder.field("relayer", &id(4));
    encoder.field("topic_id", &id(1));
    encoder.field("topic_version", &7u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&golden_relayed()), encoder.finish());
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("checked_on_micros", &CHECKED);
    encoder.field("event_type", "ClientNoResponseRecorded");
    encoder.field("no_response", &1u64);
    encoder.field("question", &1u64);
    encoder.field("reason", &r(8, 1));
    encoder.field("recorder", &id(3));
    encoder.field("relay", &1u64);
    encoder.field("topic_id", &id(1));
    encoder.field("topic_version", &7u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&golden_no_response()), encoder.finish());
}

#[test]
fn serde_is_externally_tagged_with_the_canonical_payload_keys() -> Result<(), serde_json::Error> {
    let arms = ["ClientQuestionRelayed", "ClientNoResponseRecorded"];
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
    Ok(())
}

#[test]
fn topic_id_reads_both_new_arms() {
    let mut relayed = golden_relayed();
    assert_eq!(R::ClientQuestionRelayed(relayed.clone()).topic_id(), id(1));
    relayed.topic_id = id(42);
    assert_eq!(R::ClientQuestionRelayed(relayed).topic_id(), id(42));
    let mut recorded = golden_no_response();
    assert_eq!(
        R::ClientNoResponseRecorded(recorded.clone()).topic_id(),
        id(1)
    );
    recorded.topic_id = id(43);
    assert_eq!(R::ClientNoResponseRecorded(recorded).topic_id(), id(43));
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

fn posed(question: u64) -> R {
    R::ClientQuestionPosed(ClientQuestionPosed {
        question,
        topic_id: TOPIC,
        topic_version: 7,
        author: C,
        body: r(100 + u128::from(question), 1),
    })
}

fn statement(statement: u64, kind: ClientStatementKind) -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement,
        statement_id: id(200 + u128::from(statement)),
        topic_id: TOPIC,
        topic_version: 7,
        kind,
        quote: r(300 + u128::from(statement), 1),
        speaker: r(400 + u128::from(statement), 1),
        channel: ClientChannel::Call,
        source_time_micros: RELAYED,
        recorder: C,
        changes: None,
        supersedes: None,
    }
}

fn answered(number: u64, question: u64) -> R {
    R::ClientStatementRecorded(statement(number, ClientStatementKind::Answer { question }))
}

fn opined(number: u64) -> R {
    R::ClientStatementRecorded(statement(number, ClientStatementKind::Opinion))
}

fn relayed(relay: u64, question: u64) -> ClientQuestionRelayed {
    ClientQuestionRelayed {
        relay,
        question,
        topic_id: TOPIC,
        topic_version: 7,
        channel: ClientChannel::Call,
        relayed_on_micros: RELAYED,
        relayer: B,
    }
}

fn rel(relay: u64, question: u64) -> R {
    R::ClientQuestionRelayed(relayed(relay, question))
}

fn no_response(number: u64, question: u64, relay: u64) -> ClientNoResponseRecorded {
    ClientNoResponseRecorded {
        no_response: number,
        question,
        relay,
        topic_id: TOPIC,
        topic_version: 7,
        checked_on_micros: CHECKED,
        reason: r(700 + u128::from(number), 1),
        recorder: C,
    }
}

fn nr(number: u64, question: u64, relay: u64) -> R {
    R::ClientNoResponseRecorded(no_response(number, question, relay))
}

fn fold(events: &[R]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

/// Questions 1..=5. Question 1 answered (statement 1), then relayed (relay
/// 1). Question 2 only kept. Question 3 relayed (relay 2), no response 1 on
/// relay 2, relayed again (relay 3). Question 4 relayed (relay 4). Question 5
/// relayed (relay 5) with no response 2. Relay version 13.
fn base_events() -> Vec<R> {
    vec![
        posed(1),
        posed(2),
        posed(3),
        posed(4),
        posed(5),
        answered(1, 1),
        rel(1, 1),
        rel(2, 3),
        nr(1, 3, 2),
        rel(3, 3),
        rel(4, 4),
        rel(5, 5),
        nr(2, 5, 5),
    ]
}

fn base() -> ClientRelayState {
    fold(&base_events()).expect("in-order relay")
}

fn relay_command(relayer: Uuid, question: u64) -> RecordClientQuestionRelayed {
    RecordClientQuestionRelayed {
        topic_id: TOPIC,
        relayer,
        question,
        channel: ClientChannel::Email,
        relayed_on_micros: RELAYED,
        recorded_at_micros: NOW,
    }
}

fn no_response_command(recorder: Uuid, question: u64, relay: u64) -> RecordClientNoResponse {
    RecordClientNoResponse {
        topic_id: TOPIC,
        recorder,
        question,
        relay,
        checked_on_micros: CHECKED,
        reason: r(800, 1),
        recorded_at_micros: NOW,
    }
}

// ── Fold ─────────────────────────────────────────────────────────────────────

#[test]
fn the_fold_keeps_relays_and_no_responses_in_number_order_with_their_event_ids() {
    let state = base();
    assert_eq!(state.version, 13);
    assert_eq!(
        state
            .relays
            .iter()
            .map(|record| (record.relayed.relay, record.relayed.question))
            .collect::<Vec<_>>(),
        [(1, 1), (2, 3), (3, 3), (4, 4), (5, 5)]
    );
    assert_eq!(
        state.relays[1],
        RelayRecord {
            event_id: id(907),
            relayed: relayed(2, 3),
        }
    );
    assert_eq!(
        state.no_responses,
        [
            NoResponseRecord {
                event_id: id(908),
                recorded: no_response(1, 3, 2),
            },
            NoResponseRecord {
                event_id: id(912),
                recorded: no_response(2, 5, 5),
            },
        ]
    );
    // The per-question readers.
    let numbers = |records: Vec<&RelayRecord>| -> Vec<u64> {
        records.iter().map(|record| record.relayed.relay).collect()
    };
    assert_eq!(numbers(state.relays_of(3).collect()), [2, 3]);
    assert_eq!(numbers(state.relays_of(2).collect()), Vec::<u64>::new());
    assert_eq!(numbers(state.relays_of(9).collect()), Vec::<u64>::new());
    assert_eq!(
        state
            .no_responses_of(3)
            .map(|record| record.recorded.no_response)
            .collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(state.no_responses_of(4).count(), 0);
    assert_eq!(
        state.latest_relay(3).map(|record| record.relayed.relay),
        Some(3)
    );
    assert_eq!(
        state.latest_relay(1).map(|record| record.relayed.relay),
        Some(1)
    );
    assert_eq!(state.latest_relay(2), None);
    assert_eq!(state.latest_relay(9), None);
    assert_eq!(
        state
            .no_response_for(2)
            .map(|record| record.recorded.no_response),
        Some(1)
    );
    assert_eq!(
        state
            .no_response_for(5)
            .map(|record| record.recorded.no_response),
        Some(2)
    );
    assert_eq!(state.no_response_for(3), None);
    assert_eq!(state.no_response_for(0), None);
    // Relays and no responses are neither questions nor statements.
    assert_eq!(state.questions.len(), 5);
    assert_eq!(state.statements.len(), 1);
}

#[test]
fn an_out_of_order_relay_or_no_response_leaves_the_state_untouched() {
    let state = base();
    let mut other_topic = relayed(6, 2);
    other_topic.topic_id = OTHER;
    let mut other_topic_no_response = no_response(3, 4, 4);
    other_topic_no_response.topic_id = OTHER;
    let bad = [
        // Relays: a number out of sequence, a missing question.
        rel(7, 2),
        rel(5, 2),
        rel(0, 2),
        rel(6, 9),
        rel(6, 0),
        // No responses: a number out of sequence.
        nr(4, 4, 4),
        nr(2, 4, 4),
        // A missing question.
        nr(3, 9, 4),
        // A missing relay, or another question's relay.
        nr(3, 4, 0),
        nr(3, 4, 9),
        nr(3, 4, 3),
        // A relay of the question that is not its latest.
        nr(3, 3, 2),
        // A second no response on the same relay.
        nr(3, 5, 5),
        // Another topic (entry 1 rule).
        R::ClientQuestionRelayed(other_topic),
        R::ClientNoResponseRecorded(other_topic_no_response),
    ];
    for event in bad {
        let mut folded = state.clone();
        assert_eq!(
            evolve(&mut folded, id(1), &event),
            Err(ClientRelayError::OutOfOrder),
            "{event:?}"
        );
        assert_eq!(folded, state, "{event:?}");
    }
    // A relay or a no response before any question.
    for event in [rel(1, 1), nr(1, 1, 1)] {
        let mut empty = ClientRelayState::default();
        assert_eq!(
            evolve(&mut empty, id(1), &event),
            Err(ClientRelayError::OutOfOrder)
        );
        assert_eq!(empty, ClientRelayState::default());
    }
    // A version overflow.
    let mut full = ClientRelayState {
        version: u64::MAX,
        ..state.clone()
    };
    let before = full.clone();
    assert_eq!(
        evolve(&mut full, id(1), &rel(6, 2)),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(full, before);
    // The latest relay of a question takes its first no response.
    let mut folded = state.clone();
    evolve(&mut folded, id(1), &nr(3, 3, 3)).expect("latest relay");
    evolve(&mut folded, id(2), &nr(4, 4, 4)).expect("latest relay");
    evolve(&mut folded, id(3), &rel(6, 2)).expect("next relay");
    assert_eq!(folded.version, state.version + 3);
}

// ── Relay decisions ──────────────────────────────────────────────────────────

#[test]
fn the_relay_decision_checks_in_its_order() {
    let state = base();
    let facts = facts();
    let worst = |mut command: RecordClientQuestionRelayed| {
        command.question = 9;
        command.relayed_on_micros = NOW + DAY + 1;
        command
    };
    // 1. Not a current member of this topic, before anything else.
    assert_eq!(
        decide_record_relay(&facts, &state, worst(relay_command(E, 1))),
        Err(ClientRelayError::NotMember)
    );
    let mut command = worst(relay_command(C, 1));
    command.topic_id = OTHER;
    assert_eq!(
        decide_record_relay(&facts, &state, command),
        Err(ClientRelayError::NotMember)
    );
    // 2. No such question, before the date.
    for question in [0, 6, 9, u64::MAX] {
        let mut command = worst(relay_command(C, 1));
        command.question = question;
        assert_eq!(
            decide_record_relay(&facts, &state, command),
            Err(ClientRelayError::NoSuchQuestion),
            "question {question}"
        );
    }
    assert_eq!(
        decide_record_relay(&facts, &ClientRelayState::default(), relay_command(C, 1)),
        Err(ClientRelayError::NoSuchQuestion)
    );
    // 3. Relayed after the recording time plus the leeway.
    let mut command = relay_command(C, 2);
    command.relayed_on_micros = NOW + DAY + 1;
    assert_eq!(
        decide_record_relay(&facts, &state, command),
        Err(ClientRelayError::RelayedAfterRecording)
    );
    // 4. The next relay number, at the snapshot's topic version.
    assert_eq!(
        decide_record_relay(&facts, &state, relay_command(C, 2)),
        Ok(ClientQuestionRelayed {
            relay: 6,
            question: 2,
            topic_id: TOPIC,
            topic_version: 7,
            channel: ClientChannel::Email,
            relayed_on_micros: RELAYED,
            relayer: C,
        })
    );
}

#[test]
fn any_member_relays_any_question_as_often_also_after_an_answer() {
    let mut state = fold(&[posed(1), answered(1, 1)]).expect("in order");
    assert_eq!(
        state.question_status(1),
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    for (index, relayer) in (0u128..).zip([O, B, C, C]) {
        let event = decide_record_relay(&facts(), &state, relay_command(relayer, 1))
            .expect("any member relays");
        assert_eq!(event.relayer, relayer);
        assert_eq!(event.relay, state.relays.len() as u64 + 1);
        evolve(&mut state, id(50 + index), &R::ClientQuestionRelayed(event)).expect("in order");
        // Relaying never changes an answered question's status.
        assert_eq!(
            state.question_status(1),
            Some(ClientQuestionStatus::AnswerRecorded)
        );
    }
    assert_eq!(state.relays_of(1).count(), 4);
    // The topic version recorded is the snapshot's, whatever it is.
    let mut later = facts();
    later.version = 12;
    assert_eq!(
        decide_record_relay(&later, &state, relay_command(B, 1)).map(|event| event.topic_version),
        Ok(12)
    );
}

#[test]
fn the_relay_date_may_lie_one_day_past_the_recording_time_and_long_before() {
    let state = base();
    let at = |relayed_on_micros: i64| {
        let mut command = relay_command(C, 2);
        command.relayed_on_micros = relayed_on_micros;
        decide_record_relay(&facts(), &state, command).map(|event| event.relayed_on_micros)
    };
    assert_eq!(at(NOW + DAY), Ok(NOW + DAY));
    assert_eq!(
        at(NOW + DAY + 1),
        Err(ClientRelayError::RelayedAfterRecording)
    );
    assert_eq!(
        at(NOW + 2 * DAY),
        Err(ClientRelayError::RelayedAfterRecording)
    );
    assert_eq!(at(NOW), Ok(NOW));
    // No lower bound: a relay long ago may be recorded later.
    assert_eq!(at(NOW - 400 * DAY), Ok(NOW - 400 * DAY));
}

// ── No-response decisions ────────────────────────────────────────────────────

#[test]
fn the_no_response_decision_checks_in_its_order() {
    let state = base();
    let facts = facts();
    let decide =
        |command: RecordClientNoResponse| decide_record_no_response(&facts, &state, command);
    // Every later stage fails too: a late check date, relay 0 and a
    // version-0 reason.
    let worst = |mut command: RecordClientNoResponse| {
        command.checked_on_micros = NOW + DAY + 1;
        command.relay = 0;
        command.reason.version = 0;
        command
    };
    // 1. Not a current member of this topic.
    assert_eq!(
        decide(worst(no_response_command(E, 9, 0))),
        Err(ClientRelayError::NotMember)
    );
    let mut command = worst(no_response_command(C, 9, 0));
    command.topic_id = OTHER;
    assert_eq!(decide(command), Err(ClientRelayError::NotMember));
    // 2. No such question.
    for question in [0, 6, 9, u64::MAX] {
        assert_eq!(
            decide(worst(no_response_command(C, question, 0))),
            Err(ClientRelayError::NoSuchQuestion),
            "question {question}"
        );
    }
    // 3. Checked after the recording time plus the leeway, on an answered
    // question.
    assert_eq!(
        decide(worst(no_response_command(C, 1, 0))),
        Err(ClientRelayError::CheckedAfterRecording)
    );
    // From here the date is fine but before every relay, and the reason has
    // version 0.
    let early = |mut command: RecordClientNoResponse| {
        command.checked_on_micros = RELAYED - DAY;
        command.reason.version = 0;
        command
    };
    // 4. Already answered, whatever the relay.
    for relay in [0, 1, 9] {
        assert_eq!(
            decide(early(no_response_command(C, 1, relay))),
            Err(ClientRelayError::AlreadyAnswered),
            "relay {relay}"
        );
    }
    // 5. Never relayed, whatever the relay.
    for relay in [0, 1, 9] {
        assert_eq!(
            decide(early(no_response_command(C, 2, relay))),
            Err(ClientRelayError::NotRelayed),
            "relay {relay}"
        );
    }
    // 6. Relay 0, a missing relay or another question's relay.
    for relay in [0, 1, 4, 5, 9, u64::MAX] {
        assert_eq!(
            decide(early(no_response_command(C, 3, relay))),
            Err(ClientRelayError::NoSuchRelay),
            "relay {relay}"
        );
    }
    // 7. A relay of the question that is no longer its latest: a stale
    // screen, though that relay also has its no response.
    assert_eq!(
        decide(early(no_response_command(C, 3, 2))),
        Err(ClientRelayError::Conflict)
    );
    // 8. The latest relay already has its no response.
    assert_eq!(
        decide(early(no_response_command(C, 5, 5))),
        Err(ClientRelayError::NoResponseAlreadyRecorded)
    );
    // 9. Checked before the latest relay's date.
    assert_eq!(
        decide(early(no_response_command(C, 4, 4))),
        Err(ClientRelayError::CheckedBeforeRelay)
    );
    // 10. The reason reference needs a positive version.
    let mut command = no_response_command(C, 4, 4);
    command.reason.version = 0;
    assert_eq!(
        decide(command),
        Err(ClientRelayError::InvalidContentReference)
    );
    // 11. The next no-response number, at the snapshot's topic version.
    assert_eq!(
        decide(no_response_command(C, 4, 4)),
        Ok(ClientNoResponseRecorded {
            no_response: 3,
            question: 4,
            relay: 4,
            topic_id: TOPIC,
            topic_version: 7,
            checked_on_micros: CHECKED,
            reason: r(800, 1),
            recorder: C,
        })
    );
    // The re-relayed question takes a no response on its latest relay.
    assert_eq!(
        decide(no_response_command(B, 3, 3)).map(|event| (event.no_response, event.relay)),
        Ok((3, 3))
    );
}

#[test]
fn the_no_response_dates_follow_the_recording_time_and_the_latest_relay() {
    let mut state = base();
    // Question 4's relay 4 is on RELAYED; record a later relay of question 2.
    let mut later = relay_command(O, 2);
    later.relayed_on_micros = NOW - DAY;
    let event = decide_record_relay(&facts(), &state, later).expect("relay");
    evolve(&mut state, id(60), &R::ClientQuestionRelayed(event)).expect("in order");
    let at = |question: u64, relay: u64, checked_on_micros: i64| {
        let mut command = no_response_command(C, question, relay);
        command.checked_on_micros = checked_on_micros;
        decide_record_no_response(&facts(), &state, command).map(|event| event.checked_on_micros)
    };
    // One day past the recording time is allowed, one microsecond more is not.
    assert_eq!(at(4, 4, NOW + DAY), Ok(NOW + DAY));
    assert_eq!(
        at(4, 4, NOW + DAY + 1),
        Err(ClientRelayError::CheckedAfterRecording)
    );
    assert_eq!(
        at(4, 4, NOW + 2 * DAY),
        Err(ClientRelayError::CheckedAfterRecording)
    );
    // The relay's own date is allowed, the day before is not.
    assert_eq!(at(2, 6, NOW - DAY), Ok(NOW - DAY));
    assert_eq!(
        at(2, 6, NOW - 2 * DAY),
        Err(ClientRelayError::CheckedBeforeRelay)
    );
    assert_eq!(at(4, 4, RELAYED), Ok(RELAYED));
    assert_eq!(
        at(4, 4, RELAYED - DAY),
        Err(ClientRelayError::CheckedBeforeRelay)
    );
    assert_eq!(
        at(4, 4, RELAYED - 1),
        Err(ClientRelayError::CheckedBeforeRelay)
    );
}

#[test]
fn an_answer_after_a_no_response_is_always_allowed_and_ends_unconfirmed() {
    let mut state = base();
    assert_eq!(
        state.question_status(5),
        Some(ClientQuestionStatus::NoResponseRecorded)
    );
    let answer = decide_record_answer(
        &facts(),
        &state,
        &ClientContextFacts::default(),
        RecordClientAnswer {
            topic_id: TOPIC,
            statement_id: id(70),
            recorder: O,
            question: 5,
            quote: r(71, 1),
            speaker: r(72, 1),
            channel: ClientChannel::Email,
            source_time_micros: CHECKED,
            recorded_at_micros: NOW,
            changes: Vec::new(),
        },
    )
    .expect("an answer after a no response");
    assert_eq!(answer.statement, 2);
    evolve(&mut state, id(73), &R::ClientStatementRecorded(answer)).expect("in order");
    let status = state.question_status(5).expect("question 5");
    assert_eq!(status, ClientQuestionStatus::AnswerRecorded);
    assert!(!status.client_unconfirmed());
    // The no response and the relay stay as history.
    assert_eq!(state.no_responses_of(5).count(), 1);
    assert_eq!(state.relays_of(5).count(), 1);
    // No further no response on an answered question.
    assert_eq!(
        decide_record_no_response(&facts(), &state, no_response_command(C, 5, 5)),
        Err(ClientRelayError::AlreadyAnswered)
    );
}

#[test]
fn question_statement_relay_and_no_response_numbers_count_apart() {
    let mut state = base();
    let facts = facts();
    // Five questions, one statement, five relays, two no responses so far.
    let question = decide_pose(
        &facts,
        &state,
        PoseClientQuestion {
            topic_id: TOPIC,
            author: C,
            body: r(80, 1),
        },
    )
    .expect("pose");
    assert_eq!(question.question, 6);
    evolve(&mut state, id(81), &R::ClientQuestionPosed(question)).expect("in order");
    let opinion = decide_record_opinion(
        &facts,
        &state,
        &ClientContextFacts::default(),
        RecordClientOpinion {
            topic_id: TOPIC,
            statement_id: id(82),
            recorder: B,
            quote: r(83, 1),
            speaker: r(84, 1),
            channel: ClientChannel::Meeting,
            source_time_micros: CHECKED,
            recorded_at_micros: NOW,
            changes: Vec::new(),
        },
    )
    .expect("opinion");
    assert_eq!(opinion.statement, 2);
    evolve(&mut state, id(85), &R::ClientStatementRecorded(opinion)).expect("in order");
    let relay = decide_record_relay(&facts, &state, relay_command(C, 6)).expect("relay");
    assert_eq!(relay.relay, 6);
    evolve(&mut state, id(86), &R::ClientQuestionRelayed(relay)).expect("in order");
    let recorded =
        decide_record_no_response(&facts, &state, no_response_command(O, 6, 6)).expect("no");
    assert_eq!(recorded.no_response, 3);
    evolve(&mut state, id(87), &R::ClientNoResponseRecorded(recorded)).expect("in order");
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.relays.len(),
            state.no_responses.len()
        ),
        (6, 2, 6, 3)
    );
    assert_eq!(state.version, 17);
}

// ── Question status ──────────────────────────────────────────────────────────

#[test]
fn the_question_status_follows_the_relay_records_alone() {
    use ClientQuestionStatus::*;
    let state = base();
    // Kept: no answer, no relay.
    assert_eq!(state.question_status(2), Some(Kept));
    // Relayed: the latest relay has no no response.
    assert_eq!(state.question_status(4), Some(Relayed));
    // Relayed again after a no response: back to relayed.
    assert_eq!(state.question_status(3), Some(Relayed));
    // A no response on the latest relay.
    assert_eq!(state.question_status(5), Some(NoResponseRecorded));
    // Relayed after an answer: still answered.
    assert_eq!(state.question_status(1), Some(AnswerRecorded));
    // No such question.
    for question in [0, 6, u64::MAX] {
        assert_eq!(state.question_status(question), None, "{question}");
    }
    // Before the relay of question 3 was repeated, it stood at no response.
    let before = fold(&base_events()[..9]).expect("in order");
    assert_eq!(before.question_status(3), Some(NoResponseRecorded));
    // An answer recorded after the no response.
    let mut events = base_events();
    events.push(answered(2, 5));
    assert_eq!(
        fold(&events).expect("in order").question_status(5),
        Some(AnswerRecorded)
    );
    // Only opinions are never an answer.
    let opinions = fold(&[posed(1), opined(1), rel(1, 1), opined(2)]).expect("in order");
    assert_eq!(opinions.answers_to(1).count(), 0);
    assert_eq!(opinions.question_status(1), Some(Relayed));
    let opinions = fold(&[posed(1), opined(1)]).expect("in order");
    assert_eq!(opinions.question_status(1), Some(Kept));
    // A superseded answer is still a recorded answer.
    let mut later = statement(2, ClientStatementKind::Answer { question: 1 });
    later.supersedes = Some(1);
    let superseded =
        fold(&[posed(1), answered(1, 1), R::ClientStatementRecorded(later)]).expect("in order");
    assert_eq!(superseded.question_status(1), Some(AnswerRecorded));
}

#[test]
fn dates_and_topic_versions_never_change_a_status() {
    // The same records with other dates, channels, recorders and topic
    // versions give the same statuses: nothing but the record order counts.
    let shifted: Vec<R> = base_events()
        .into_iter()
        .map(|event| match event {
            R::ClientQuestionRelayed(mut relayed) => {
                relayed.relayed_on_micros -= 3_650 * DAY;
                relayed.topic_version = 1;
                relayed.channel = ClientChannel::Other;
                relayed.relayer = O;
                R::ClientQuestionRelayed(relayed)
            }
            R::ClientNoResponseRecorded(mut recorded) => {
                recorded.checked_on_micros = i64::MIN;
                recorded.topic_version = 99;
                recorded.recorder = B;
                R::ClientNoResponseRecorded(recorded)
            }
            other => other,
        })
        .collect();
    let base = base();
    let shifted = fold(&shifted).expect("in order");
    for question in 0..=6 {
        assert_eq!(
            base.question_status(question),
            shifted.question_status(question),
            "question {question}"
        );
    }
}

#[test]
fn only_a_recorded_answer_confirms_a_question() {
    use ClientQuestionStatus::*;
    for (status, unconfirmed) in [
        (Kept, true),
        (Relayed, true),
        (NoResponseRecorded, true),
        (AnswerRecorded, false),
    ] {
        assert_eq!(status.client_unconfirmed(), unconfirmed, "{status:?}");
    }
}

#[test]
fn entry_1_to_5_records_fold_without_relays() {
    // A relay stream written before this entry: questions, an answer, an
    // opinion, a correction and a supersession.
    let mut later = statement(3, ClientStatementKind::Answer { question: 1 });
    later.supersedes = Some(1);
    let state = fold(&[
        posed(1),
        posed(2),
        answered(1, 1),
        opined(2),
        R::ClientStatementCorrected(ClientStatementCorrected {
            statement: 1,
            statement_id: id(201),
            topic_id: TOPIC,
            topic_version: 7,
            version: 2,
            quote: r(500, 1),
            speaker: r(501, 1),
            channel: ClientChannel::Meeting,
            source_time_micros: RELAYED,
            reason: r(502, 1),
            corrected_by: C,
        }),
        R::ClientStatementRecorded(later),
    ])
    .expect("in order");
    assert!(state.relays.is_empty());
    assert!(state.no_responses.is_empty());
    assert_eq!(
        state.question_status(1),
        Some(ClientQuestionStatus::AnswerRecorded)
    );
    assert_eq!(state.question_status(2), Some(ClientQuestionStatus::Kept));
}

#[test]
fn the_new_refusals_read_as_the_plan_words_them() {
    for (error, text) in [
        (
            ClientRelayError::RelayedAfterRecording,
            "The date the question was relayed cannot be later than today.",
        ),
        (
            ClientRelayError::CheckedAfterRecording,
            "The date you checked for a response cannot be later than today.",
        ),
        (
            ClientRelayError::AlreadyAnswered,
            "A client answer to this question is already recorded; record no response only for an unanswered question.",
        ),
        (
            ClientRelayError::NotRelayed,
            "Record that this question was relayed to the client before recording no response.",
        ),
        (
            ClientRelayError::NoSuchRelay,
            "There is no such relay of this question.",
        ),
        (
            ClientRelayError::NoResponseAlreadyRecorded,
            "No response is already recorded for the latest relay of this question. Record a new relay first.",
        ),
        (
            ClientRelayError::CheckedBeforeRelay,
            "The date you checked for a response cannot be earlier than the date of the latest relay.",
        ),
    ] {
        assert_eq!(error.to_string(), text, "{error:?}");
        // No identifier reaches a refusal.
        assert!(!text.contains("00000000-"));
    }
}
