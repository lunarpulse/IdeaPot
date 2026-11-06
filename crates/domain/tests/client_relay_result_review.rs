// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Result review relays: the event and its standing (goldens, the nested
//! canonical shape, key sets and wire shape), the relay-stream fold, the
//! result relay decision table with its date boundaries, the independent
//! numbers, the currency of a relay against the current official facts, and
//! the official, reconsideration and decision folds a relay never moves.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{self, reconsideration, DecisionState, OfficialState},
    canonicalize,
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
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);

/// 2025-11-03T00:00:00Z, the current golden's date.
const RELAYED: i64 = 1_762_128_000_000_000;
/// 2025-11-04T00:00:00Z, the under-reconsideration golden's date.
const RELAYED_LATER: i64 = 1_762_214_400_000_000;
const DAY: i64 = 86_400_000_000;
/// The day the current official version was officialized.
const OFFICIALIZED: i64 = RELAYED - 2 * DAY;
/// The recording time of every command below: noon of the relay golden's
/// day after next.
const NOW: i64 = RELAYED + 2 * DAY + DAY / 2;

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

/// The top-level canonical map key count of the bytes.
fn key_count<T: CanonicalEncode>(value: &T) -> u64 {
    let bytes = canonicalize(value);
    let mut count = [0u8; 8];
    count.copy_from_slice(&bytes.as_bytes()[2..10]);
    u64::from_be_bytes(count)
}

const UNDER_1: RelayedOfficialStanding = RelayedOfficialStanding::UnderReconsideration {
    reconsideration: 1,
    since_topic_version: 8,
};

// ── Goldens and wire shape ───────────────────────────────────────────────────

fn golden_current() -> ResultReviewRelayed {
    ResultReviewRelayed {
        result_relay: 1,
        topic_id: id(1),
        topic_version: 9,
        official_event_id: id(5),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: RELAYED,
        relayer: id(4),
    }
}

fn golden_under_reconsideration() -> ResultReviewRelayed {
    ResultReviewRelayed {
        result_relay: 2,
        topic_id: id(1),
        topic_version: 10,
        official_event_id: id(5),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        standing: UNDER_1,
        channel: ClientChannel::Call,
        relayed_on_micros: RELAYED_LATER,
        relayer: id(3),
    }
}

const RESULT_RELAYED_KEYS: &[&str] = &[
    "channel",
    "event_type",
    "official_event_id",
    "official_topic_version",
    "official_version",
    "relayed_on_micros",
    "relayer",
    "result_relay",
    "standing",
    "topic_id",
    "topic_version",
    "wording_version",
];

fn golden_events() -> Vec<(&'static str, R)> {
    vec![
        (
            "client_relay_result_review_relayed",
            R::ResultReviewRelayed(golden_current()),
        ),
        (
            "client_relay_result_review_relayed_under_reconsideration",
            R::ResultReviewRelayed(golden_under_reconsideration()),
        ),
    ]
}

#[test]
fn result_relays_replay_static_canonical_goldens() {
    let expected = [
        include_str!("golden/client_relay_result_review_relayed.canonical.hex"),
        include_str!(
            "golden/client_relay_result_review_relayed_under_reconsideration.canonical.hex"
        ),
    ];
    for ((name, event), expected) in golden_events().into_iter().zip(expected) {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&DomainEvent::ClientRelay(event)),
            expected,
        );
    }
}

#[test]
fn the_domain_event_nests_the_result_relay_under_the_client_relay_key() {
    for (name, event) in golden_events() {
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
    for (name, event) in golden_events() {
        let bytes = canonicalize(&event);
        // The standing map has nested keys of its own; search after the
        // preceding top-level field, not from the map's start.
        let mut after = 0;
        let positions: Vec<usize> = RESULT_RELAYED_KEYS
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
        assert_eq!(
            key_count(&event),
            RESULT_RELAYED_KEYS.len() as u64,
            "{name} key count"
        );
    }
    // The event type is the arm's name and the standing its own map.
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("channel", &ClientChannel::Call);
    encoder.field("event_type", "ResultReviewRelayed");
    encoder.field("official_event_id", &id(5));
    encoder.field("official_topic_version", &7u64);
    encoder.field("official_version", &1u64);
    encoder.field("relayed_on_micros", &RELAYED_LATER);
    encoder.field("relayer", &id(3));
    encoder.field("result_relay", &2u64);
    encoder.field("standing", &UNDER_1);
    encoder.field("topic_id", &id(1));
    encoder.field("topic_version", &10u64);
    encoder.field("wording_version", &1u64);
    encoder.finish_map();
    assert_eq!(
        canonicalize(&golden_under_reconsideration()),
        encoder.finish()
    );
}

#[test]
fn the_three_standings_are_maps_with_a_kind_in_name_order() {
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "Current");
    encoder.finish_map();
    assert_eq!(
        canonicalize(&RelayedOfficialStanding::Current),
        encoder.finish()
    );
    assert_eq!(key_count(&RelayedOfficialStanding::Current), 1);

    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "UnderReconsideration");
    encoder.field("reconsideration", &1u64);
    encoder.field("since_topic_version", &8u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&UNDER_1), encoder.finish());
    assert_eq!(key_count(&UNDER_1), 3);
    let bytes = canonicalize(&UNDER_1);
    let positions: Vec<usize> = ["kind", "reconsideration", "since_topic_version"]
        .iter()
        .map(|key| key_position(bytes.as_bytes(), key).expect("standing key"))
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

    let not_current = RelayedOfficialStanding::NotCurrent {
        agreed_topic_version: 6,
    };
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("agreed_topic_version", &6u64);
    encoder.field("kind", "NotCurrent");
    encoder.finish_map();
    assert_eq!(canonicalize(&not_current), encoder.finish());
    assert_eq!(key_count(&not_current), 2);
    let bytes = canonicalize(&not_current);
    assert!(
        key_position(bytes.as_bytes(), "agreed_topic_version")
            < key_position(bytes.as_bytes(), "kind")
    );
}

#[test]
fn serde_is_externally_tagged_with_the_canonical_payload_keys() -> Result<(), serde_json::Error> {
    for (_, event) in golden_events() {
        let json = serde_json::to_string(&event)?;
        let outer: BTreeMap<String, BTreeMap<String, IgnoredAny>> = serde_json::from_str(&json)?;
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["ResultReviewRelayed"]
        );
        let payload: Vec<&str> = outer["ResultReviewRelayed"]
            .keys()
            .map(String::as_str)
            .collect();
        let canonical: Vec<&str> = RESULT_RELAYED_KEYS
            .iter()
            .copied()
            .filter(|key| *key != "event_type")
            .collect();
        assert_eq!(payload, canonical);
        let round: ClientRelayEvent = serde_json::from_str(&json)?;
        assert_eq!(round, event);
    }
    let current = serde_json::to_string(&R::ResultReviewRelayed(golden_current()))?;
    assert!(
        current.starts_with(r#"{"ResultReviewRelayed":{"#),
        "{current}"
    );
    assert!(current.contains(r#""standing":"Current""#), "{current}");
    let under = serde_json::to_string(&R::ResultReviewRelayed(golden_under_reconsideration()))?;
    assert!(
        under.contains(
            r#""standing":{"UnderReconsideration":{"reconsideration":1,"since_topic_version":8}}"#
        ),
        "{under}"
    );
    // Each standing alone, externally tagged.
    for (standing, text) in [
        (RelayedOfficialStanding::Current, r#""Current""#),
        (
            UNDER_1,
            r#"{"UnderReconsideration":{"reconsideration":1,"since_topic_version":8}}"#,
        ),
        (
            RelayedOfficialStanding::NotCurrent {
                agreed_topic_version: 6,
            },
            r#"{"NotCurrent":{"agreed_topic_version":6}}"#,
        ),
    ] {
        assert_eq!(serde_json::to_string(&standing)?, text);
        assert_eq!(
            serde_json::from_str::<RelayedOfficialStanding>(text)?,
            standing
        );
    }
    Ok(())
}

#[test]
fn topic_id_reads_the_result_relay_arm() {
    let mut relayed = golden_current();
    assert_eq!(R::ResultReviewRelayed(relayed.clone()).topic_id(), id(1));
    relayed.topic_id = id(44);
    assert_eq!(R::ResultReviewRelayed(relayed).topic_id(), id(44));
}

// ── Fixture ──────────────────────────────────────────────────────────────────

/// One topic: owner O and B related, C a member only, E an outsider.
fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: [O, B, C].into(),
        related: [O, B].into(),
        version: 9,
    }
}

/// Official version 1 (agreed at topic version 7), current.
fn official() -> CurrentOfficialFacts {
    CurrentOfficialFacts {
        official_event_id: id(5),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        officialized_on_micros: OFFICIALIZED,
        standing: RelayedOfficialStanding::Current,
    }
}

fn official_with(standing: RelayedOfficialStanding) -> CurrentOfficialFacts {
    CurrentOfficialFacts {
        standing,
        ..official()
    }
}

/// Official version 2 (wording version 2, agreed at topic version 9).
fn official_v2() -> CurrentOfficialFacts {
    CurrentOfficialFacts {
        official_event_id: id(6),
        official_version: 2,
        wording_version: 2,
        official_topic_version: 9,
        officialized_on_micros: OFFICIALIZED + DAY,
        standing: RelayedOfficialStanding::Current,
    }
}

fn relay_command(relayer: Uuid) -> RecordResultReviewRelay {
    RecordResultReviewRelay {
        topic_id: TOPIC,
        relayer,
        official_version: 1,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: RELAYED,
        recorded_at_micros: NOW,
    }
}

fn result_relayed(
    result_relay: u64,
    official_version: u64,
    standing: RelayedOfficialStanding,
) -> ResultReviewRelayed {
    ResultReviewRelayed {
        result_relay,
        topic_id: TOPIC,
        topic_version: 9,
        official_event_id: id(4 + u128::from(official_version)),
        official_version,
        wording_version: official_version,
        official_topic_version: 7,
        standing,
        channel: ClientChannel::Meeting,
        relayed_on_micros: RELAYED,
        relayer: B,
    }
}

fn rr(result_relay: u64, official_version: u64) -> R {
    R::ResultReviewRelayed(result_relayed(
        result_relay,
        official_version,
        RelayedOfficialStanding::Current,
    ))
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

fn opined(statement: u64) -> R {
    R::ClientStatementRecorded(ClientStatementRecorded {
        statement,
        statement_id: id(200 + u128::from(statement)),
        topic_id: TOPIC,
        topic_version: 7,
        kind: ClientStatementKind::Opinion,
        quote: r(300 + u128::from(statement), 1),
        speaker: r(400 + u128::from(statement), 1),
        channel: ClientChannel::Call,
        source_time_micros: RELAYED,
        recorder: C,
        changes: None,
        supersedes: None,
    })
}

fn question_relayed(relay: u64, question: u64) -> R {
    R::ClientQuestionRelayed(ClientQuestionRelayed {
        relay,
        question,
        topic_id: TOPIC,
        topic_version: 7,
        channel: ClientChannel::Call,
        relayed_on_micros: RELAYED,
        relayer: B,
    })
}

fn no_response(number: u64, question: u64, relay: u64) -> R {
    R::ClientNoResponseRecorded(ClientNoResponseRecorded {
        no_response: number,
        question,
        relay,
        topic_id: TOPIC,
        topic_version: 7,
        checked_on_micros: RELAYED,
        reason: r(700 + u128::from(number), 1),
        recorder: C,
    })
}

fn fold(events: &[R]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

/// Two questions, an opinion, a question relay and its no response, then
/// result relays 1 and 2 of official version 1 (the second under
/// reconsideration 1) and result relay 3 of official version 2. Relay
/// version 8.
fn base_events() -> Vec<R> {
    vec![
        posed(1),
        posed(2),
        opined(1),
        rr(1, 1),
        question_relayed(1, 1),
        R::ResultReviewRelayed(result_relayed(2, 1, UNDER_1)),
        no_response(1, 1, 1),
        rr(3, 2),
    ]
}

fn base() -> ClientRelayState {
    fold(&base_events()).expect("in-order relay")
}

// ── Fold ─────────────────────────────────────────────────────────────────────

#[test]
fn the_fold_keeps_result_relays_in_number_order_with_their_event_ids() {
    let state = base();
    assert_eq!(state.version, 8);
    assert_eq!(
        state.result_relays,
        [
            ResultRelayRecord {
                event_id: id(903),
                relayed: result_relayed(1, 1, RelayedOfficialStanding::Current),
            },
            ResultRelayRecord {
                event_id: id(905),
                relayed: result_relayed(2, 1, UNDER_1),
            },
            ResultRelayRecord {
                event_id: id(907),
                relayed: result_relayed(3, 2, RelayedOfficialStanding::Current),
            },
        ]
    );
    assert_eq!(
        state.result_relay(2).map(|record| record.event_id),
        Some(id(905))
    );
    for missing in [0, 4, u64::MAX] {
        assert_eq!(state.result_relay(missing), None, "{missing}");
    }
    assert_eq!(
        state
            .latest_result_relay()
            .map(|record| record.relayed.result_relay),
        Some(3)
    );
    let numbers = |official_version: u64| -> Vec<u64> {
        state
            .result_relays_of(official_version)
            .map(|record| record.relayed.result_relay)
            .collect()
    };
    assert_eq!(numbers(1), [1, 2]);
    assert_eq!(numbers(2), [3]);
    assert_eq!(numbers(3), Vec::<u64>::new());
    // Result relays are neither questions, statements, question relays nor
    // no responses.
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.relays.len(),
            state.no_responses.len()
        ),
        (2, 1, 1, 1)
    );
    // No result relay yet.
    let empty = ClientRelayState::default();
    assert_eq!(empty.latest_result_relay(), None);
    assert_eq!(empty.result_relay(1), None);
    // A result relay may be the stream's first event.
    let first = fold(&[rr(1, 1)]).expect("first event");
    assert_eq!(first.version, 1);
    assert_eq!(first.result_relays.len(), 1);
}

#[test]
fn an_out_of_order_result_relay_leaves_the_state_untouched() {
    let state = base();
    let with = |mutate: fn(&mut ResultReviewRelayed)| {
        let mut relayed = result_relayed(4, 2, RelayedOfficialStanding::Current);
        mutate(&mut relayed);
        R::ResultReviewRelayed(relayed)
    };
    let bad = [
        // A skipped number, a repeated number, number 0.
        rr(5, 2),
        rr(3, 2),
        rr(0, 2),
        // Official version 0, wording version 0.
        with(|relayed| relayed.official_version = 0),
        with(|relayed| relayed.wording_version = 0),
        // Reconsideration 0.
        with(|relayed| {
            relayed.standing = RelayedOfficialStanding::UnderReconsideration {
                reconsideration: 0,
                since_topic_version: 8,
            }
        }),
        // An official version lower than the previous result relay's.
        rr(4, 1),
        // Another topic (entry 1 rule).
        with(|relayed| relayed.topic_id = OTHER),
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
    // A first result relay must be number 1 with positive versions too.
    for event in [
        rr(2, 1),
        rr(1, 0),
        R::ResultReviewRelayed(ResultReviewRelayed {
            wording_version: 0,
            ..result_relayed(1, 1, RelayedOfficialStanding::Current)
        }),
    ] {
        let mut empty = ClientRelayState::default();
        assert_eq!(
            evolve(&mut empty, id(1), &event),
            Err(ClientRelayError::OutOfOrder),
            "{event:?}"
        );
        assert_eq!(empty, ClientRelayState::default());
    }
    // A stream that began with a result relay keeps its topic.
    let mut first = fold(&[rr(1, 1)]).expect("first event");
    let before = first.clone();
    let mut other = ClientQuestionPosed {
        question: 1,
        topic_id: OTHER,
        topic_version: 7,
        author: C,
        body: r(100, 1),
    };
    assert_eq!(
        evolve(&mut first, id(2), &R::ClientQuestionPosed(other.clone())),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(first, before);
    other.topic_id = TOPIC;
    evolve(&mut first, id(2), &R::ClientQuestionPosed(other)).expect("same topic");
    // A version overflow.
    let mut full = ClientRelayState {
        version: u64::MAX,
        ..state.clone()
    };
    let before = full.clone();
    assert_eq!(
        evolve(&mut full, id(1), &rr(4, 2)),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(full, before);
    // The same or a higher official version, in any standing, folds.
    let mut folded = state.clone();
    evolve(&mut folded, id(1), &rr(4, 2)).expect("same version");
    evolve(
        &mut folded,
        id(2),
        &R::ResultReviewRelayed(result_relayed(
            5,
            2,
            RelayedOfficialStanding::NotCurrent {
                agreed_topic_version: 9,
            },
        )),
    )
    .expect("not current");
    evolve(&mut folded, id(3), &rr(6, 3)).expect("higher version");
    assert_eq!(folded.version, state.version + 3);
}

// ── Decisions ────────────────────────────────────────────────────────────────

#[test]
fn the_result_relay_decision_checks_in_its_order() {
    let state = base();
    let facts = facts();
    let current = official_v2();
    // Every later stage fails too: a stale version and standing and a date
    // past the leeway.
    let worst = |mut command: RecordResultReviewRelay| {
        command.official_version = 9;
        command.standing = UNDER_1;
        command.relayed_on_micros = NOW + 2 * DAY;
        command
    };
    // 1. Not a current member of this topic, before the official content.
    for official in [None, Some(&current)] {
        assert_eq!(
            decide_record_result_relay(&facts, &state, official, worst(relay_command(E))),
            Err(ClientRelayError::NotMember)
        );
        let mut command = worst(relay_command(C));
        command.topic_id = OTHER;
        assert_eq!(
            decide_record_result_relay(&facts, &state, official, command),
            Err(ClientRelayError::NotMember)
        );
    }
    // 2. No official content.
    assert_eq!(
        decide_record_result_relay(&facts, &state, None, worst(relay_command(C))),
        Err(ClientRelayError::NoOfficialContent)
    );
    // 3. The previewed official version is not the current one.
    for version in [0, 1, 3, u64::MAX] {
        let mut command = worst(relay_command(C));
        command.official_version = version;
        assert_eq!(
            decide_record_result_relay(&facts, &state, Some(&current), command),
            Err(ClientRelayError::Conflict),
            "version {version}"
        );
    }
    // 4. The previewed standing is not the current one.
    let not_current = |agreed_topic_version: u64| RelayedOfficialStanding::NotCurrent {
        agreed_topic_version,
    };
    let under = |reconsideration: u64, since_topic_version: u64| {
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }
    };
    for (previewed, now) in [
        (RelayedOfficialStanding::Current, under(1, 8)),
        (under(1, 8), RelayedOfficialStanding::Current),
        (under(1, 8), under(2, 8)),
        (under(1, 8), under(1, 9)),
        (not_current(7), RelayedOfficialStanding::Current),
        (RelayedOfficialStanding::Current, not_current(7)),
        (not_current(6), not_current(7)),
        (under(1, 8), not_current(7)),
    ] {
        let mut command = worst(relay_command(C));
        command.official_version = 2;
        command.standing = previewed;
        let official = CurrentOfficialFacts {
            standing: now,
            ..current
        };
        assert_eq!(
            decide_record_result_relay(&facts, &state, Some(&official), command),
            Err(ClientRelayError::Conflict),
            "{previewed:?} against {now:?}"
        );
    }
    // 5. Relayed after the recording time plus the leeway.
    let mut command = relay_command(C);
    command.official_version = 2;
    command.relayed_on_micros = NOW + DAY + 1;
    assert_eq!(
        decide_record_result_relay(&facts, &state, Some(&current), command),
        Err(ClientRelayError::ResultRelayedAfterRecording)
    );
    // 6. Relayed before the day the official version was officialized.
    let mut command = relay_command(C);
    command.official_version = 2;
    command.relayed_on_micros = current.officialized_on_micros - DAY;
    assert_eq!(
        decide_record_result_relay(&facts, &state, Some(&current), command),
        Err(ClientRelayError::RelayedBeforeOfficialization)
    );
    // 7. The next result relay number; the rest from the official facts, at
    // the snapshot's topic version.
    let mut command = relay_command(C);
    command.official_version = 2;
    assert_eq!(
        decide_record_result_relay(&facts, &state, Some(&current), command),
        Ok(ResultReviewRelayed {
            result_relay: 4,
            topic_id: TOPIC,
            topic_version: 9,
            official_event_id: id(6),
            official_version: 2,
            wording_version: 2,
            official_topic_version: 9,
            standing: RelayedOfficialStanding::Current,
            channel: ClientChannel::Email,
            relayed_on_micros: RELAYED,
            relayer: C,
        })
    );
}

#[test]
fn every_standing_previewed_as_it_is_records_that_standing() {
    for standing in [
        RelayedOfficialStanding::Current,
        UNDER_1,
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version: 7,
        },
    ] {
        let mut command = relay_command(O);
        command.standing = standing;
        let event = decide_record_result_relay(
            &facts(),
            &ClientRelayState::default(),
            Some(&official_with(standing)),
            command,
        )
        .expect("matching preview");
        assert_eq!(event.standing, standing);
        assert_eq!(event.result_relay, 1);
    }
}

#[test]
fn the_relay_date_may_lie_one_day_past_the_recording_time_and_not_before_officialization() {
    let state = ClientRelayState::default();
    let at = |relayed_on_micros: i64| {
        let mut command = relay_command(C);
        command.relayed_on_micros = relayed_on_micros;
        decide_record_result_relay(&facts(), &state, Some(&official()), command)
            .map(|event| event.relayed_on_micros)
    };
    assert_eq!(at(NOW + DAY), Ok(NOW + DAY));
    assert_eq!(
        at(NOW + DAY + 1),
        Err(ClientRelayError::ResultRelayedAfterRecording)
    );
    assert_eq!(
        at(NOW + 2 * DAY),
        Err(ClientRelayError::ResultRelayedAfterRecording)
    );
    assert_eq!(at(OFFICIALIZED), Ok(OFFICIALIZED));
    assert_eq!(
        at(OFFICIALIZED - DAY),
        Err(ClientRelayError::RelayedBeforeOfficialization)
    );
    assert_eq!(
        at(OFFICIALIZED - 1),
        Err(ClientRelayError::RelayedBeforeOfficialization)
    );
    // The leeway saturates instead of overflowing.
    let mut command = relay_command(C);
    command.recorded_at_micros = i64::MAX;
    command.relayed_on_micros = i64::MAX;
    assert!(decide_record_result_relay(&facts(), &state, Some(&official()), command).is_ok());
}

#[test]
fn any_member_relays_the_same_official_version_again() {
    let mut state = ClientRelayState::default();
    for (index, relayer) in (0u128..).zip([O, B, C, C]) {
        let event =
            decide_record_result_relay(&facts(), &state, Some(&official()), relay_command(relayer))
                .expect("any member relays");
        assert_eq!(event.relayer, relayer);
        assert_eq!(event.official_version, 1);
        assert_eq!(event.result_relay, state.result_relays.len() as u64 + 1);
        evolve(&mut state, id(50 + index), &R::ResultReviewRelayed(event)).expect("in order");
    }
    assert_eq!(state.result_relays_of(1).count(), 4);
    // The topic version recorded is the snapshot's, whatever it is.
    let mut later = facts();
    later.version = 12;
    assert_eq!(
        decide_record_result_relay(&later, &state, Some(&official()), relay_command(B))
            .map(|event| event.topic_version),
        Ok(12)
    );
}

#[test]
fn question_statement_relay_no_response_and_result_relay_numbers_count_apart() {
    let mut state = base();
    let facts = facts();
    // Two questions, one statement, one relay, one no response and three
    // result relays so far.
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
    assert_eq!(question.question, 3);
    evolve(&mut state, id(81), &R::ClientQuestionPosed(question)).expect("in order");
    let relay = decide_record_relay(
        &facts,
        &state,
        RecordClientQuestionRelayed {
            topic_id: TOPIC,
            relayer: C,
            question: 3,
            channel: ClientChannel::Email,
            relayed_on_micros: RELAYED,
            recorded_at_micros: NOW,
        },
    )
    .expect("relay");
    assert_eq!(relay.relay, 2);
    evolve(&mut state, id(82), &R::ClientQuestionRelayed(relay)).expect("in order");
    let recorded = decide_record_no_response(
        &facts,
        &state,
        RecordClientNoResponse {
            topic_id: TOPIC,
            recorder: O,
            question: 3,
            relay: 2,
            checked_on_micros: RELAYED,
            reason: r(83, 1),
            recorded_at_micros: NOW,
        },
    )
    .expect("no response");
    assert_eq!(recorded.no_response, 2);
    evolve(&mut state, id(84), &R::ClientNoResponseRecorded(recorded)).expect("in order");
    let mut command = relay_command(B);
    command.official_version = 2;
    let result = decide_record_result_relay(&facts, &state, Some(&official_v2()), command)
        .expect("result relay");
    assert_eq!(result.result_relay, 4);
    evolve(&mut state, id(85), &R::ResultReviewRelayed(result)).expect("in order");
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.relays.len(),
            state.no_responses.len(),
            state.result_relays.len()
        ),
        (3, 1, 2, 2, 4)
    );
    assert_eq!(state.version, 12);
}

// ── Currency ─────────────────────────────────────────────────────────────────

#[test]
fn the_currency_follows_the_relay_and_the_current_official_facts_alone() {
    use ResultRelayCurrency::*;
    let under = |reconsideration: u64, since_topic_version: u64| {
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }
    };
    let not_current = RelayedOfficialStanding::NotCurrent {
        agreed_topic_version: 7,
    };
    let relayed_current = result_relayed(1, 1, RelayedOfficialStanding::Current);
    let relayed_under_1 = result_relayed(2, 1, under(1, 8));
    let relayed_not_current = result_relayed(3, 1, not_current);
    for (relayed, now, expected) in [
        // Same version, both current.
        (&relayed_current, RelayedOfficialStanding::Current, Current),
        // Same version, relayed current, reconsideration 1 open now.
        (
            &relayed_current,
            under(1, 8),
            ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 8,
            },
        ),
        // Same version, relayed under reconsideration 1, still open.
        (&relayed_under_1, under(1, 8), Current),
        // Same version, relayed under reconsideration 1, reconsideration 2
        // open now.
        (
            &relayed_under_1,
            under(2, 11),
            ReconsideredSince {
                reconsideration: 2,
                since_topic_version: 11,
            },
        ),
        // Same version, relayed under reconsideration 1, closed with no
        // change needed.
        (&relayed_under_1, RelayedOfficialStanding::Current, Current),
        // Same version, no longer the current agreement now.
        (&relayed_current, not_current, Current),
        (&relayed_under_1, not_current, Current),
        (&relayed_not_current, not_current, Current),
        (
            &relayed_not_current,
            RelayedOfficialStanding::Current,
            Current,
        ),
        (
            &relayed_not_current,
            under(1, 8),
            ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 8,
            },
        ),
    ] {
        assert_eq!(
            result_relay_currency(relayed, &official_with(now)),
            expected,
            "{relayed:?} against {now:?}"
        );
    }
    // Another version replaces it, whatever the current standing.
    for now in [RelayedOfficialStanding::Current, under(1, 8), not_current] {
        for relayed in [&relayed_current, &relayed_under_1, &relayed_not_current] {
            let current = CurrentOfficialFacts {
                standing: now,
                ..official_v2()
            };
            assert_eq!(
                result_relay_currency(relayed, &current),
                Replaced {
                    current_official_version: 2
                },
                "{relayed:?} against {now:?}"
            );
        }
    }
    // Dates, channels, relayers and topic versions never change it.
    let shifted = ResultReviewRelayed {
        relayed_on_micros: i64::MIN,
        topic_version: 1,
        channel: ClientChannel::Other,
        relayer: E,
        ..relayed_current.clone()
    };
    let current = CurrentOfficialFacts {
        officialized_on_micros: i64::MAX,
        ..official()
    };
    assert_eq!(result_relay_currency(&shifted, &current), Current);
}

// ── Other folds ──────────────────────────────────────────────────────────────

#[test]
fn a_result_relay_never_moves_the_decision_official_or_reconsideration_state() {
    for (_, event) in golden_events() {
        let event = DomainEvent::ClientRelay(event);
        let mut official = OfficialState::default();
        agreement::evolve_official(&mut official, &event);
        assert_eq!(official, OfficialState::default());
        let mut decision = DecisionState::default();
        agreement::evolve(&mut decision, &event);
        assert_eq!(decision, DecisionState::default());
        let mut reconsidered = reconsideration::ReconsiderationState::default();
        assert_eq!(
            reconsideration::evolve(&mut reconsidered, id(1), &event),
            Ok(())
        );
        assert_eq!(
            reconsidered,
            reconsideration::ReconsiderationState::default()
        );
    }
}

#[test]
fn the_new_refusals_read_as_the_plan_words_them() {
    for (error, text) in [
        (
            ClientRelayError::NoOfficialContent,
            "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.",
        ),
        (
            ClientRelayError::ResultRelayedAfterRecording,
            "The date the result was relayed cannot be later than today.",
        ),
        (
            ClientRelayError::RelayedBeforeOfficialization,
            "The date the result was relayed cannot be earlier than the day this official version was officialized.",
        ),
    ] {
        assert_eq!(error.to_string(), text, "{error:?}");
        // No identifier reaches a refusal.
        assert!(!text.contains("00000000-"));
    }
}
