// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay: goldens and wire shape, the stream id, the pose and
//! record-answer decision tables and the relay-stream fold.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{decision_stream_id, official_stream_id},
    canonicalize,
    client_relay::*,
    execution::execution_stream_id,
    topic::{scope_objection::scope_objection_stream_id, ContentRef},
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::de::IgnoredAny;
use std::collections::{BTreeMap, BTreeSet};

const TOPIC: Uuid = Uuid::from_u128(1);
/// The topic owner, a related member.
const O: Uuid = Uuid::from_u128(11);
/// A related member.
const B: Uuid = Uuid::from_u128(12);
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);

/// 2025-11-03T00:00:00Z, the golden's source date.
const SAID: i64 = 1_762_128_000_000_000;
const DAY: i64 = 86_400_000_000;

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

/// One topic: owner O and B related, C a member only, E an outsider.
struct Fx {
    facts: TopicAccessFacts,
    state: ClientRelayState,
    next: u128,
}

impl Fx {
    fn new() -> Self {
        Self {
            facts: TopicAccessFacts {
                topic_id: TOPIC,
                members: [O, B, C].into(),
                related: [O, B].into(),
                version: 7,
            },
            state: ClientRelayState::default(),
            next: 1000,
        }
    }

    fn fresh(&mut self) -> Uuid {
        self.next += 1;
        id(self.next)
    }

    fn apply(&mut self, event: &ClientRelayEvent) {
        let event_id = self.fresh();
        evolve(&mut self.state, event_id, event).expect("in-order relay event");
    }

    fn pose_command(&mut self, author: Uuid) -> PoseClientQuestion {
        PoseClientQuestion {
            topic_id: TOPIC,
            author,
            body: ContentRef {
                content_id: self.fresh(),
                version: 1,
            },
        }
    }

    fn pose(&mut self, author: Uuid) -> Result<u64, ClientRelayError> {
        let command = self.pose_command(author);
        let posed = decide_pose(&self.facts, &self.state, command)?;
        let number = posed.question;
        self.apply(&ClientRelayEvent::ClientQuestionPosed(posed));
        Ok(number)
    }

    fn answer_command(&mut self, recorder: Uuid, question: u64) -> RecordClientAnswer {
        RecordClientAnswer {
            topic_id: TOPIC,
            statement_id: self.fresh(),
            recorder,
            question,
            quote: ContentRef {
                content_id: self.fresh(),
                version: 1,
            },
            speaker: ContentRef {
                content_id: self.fresh(),
                version: 1,
            },
            channel: ClientChannel::Meeting,
            source_time_micros: SAID,
            recorded_at_micros: SAID + DAY,
            changes: Vec::new(),
        }
    }

    fn answer(&mut self, recorder: Uuid, question: u64) -> Result<u64, ClientRelayError> {
        let command = self.answer_command(recorder, question);
        let recorded = decide_record_answer(
            &self.facts,
            &self.state,
            &ClientContextFacts::default(),
            command,
        )?;
        let number = recorded.statement;
        self.apply(&ClientRelayEvent::ClientStatementRecorded(recorded));
        Ok(number)
    }
}

// ── Goldens and wire shape ───────────────────────────────────────────────────

fn golden_posed() -> ClientQuestionPosed {
    ClientQuestionPosed {
        question: 1,
        topic_id: id(1),
        topic_version: 7,
        author: id(3),
        body: r(5, 1),
    }
}

fn golden_recorded() -> ClientStatementRecorded {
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

fn golden_events() -> Vec<(&'static str, DomainEvent, &'static str)> {
    vec![
        (
            "client_relay_question_posed",
            DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(golden_posed())),
            include_str!("golden/client_relay_question_posed.canonical.hex"),
        ),
        (
            "client_relay_statement_recorded",
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(golden_recorded())),
            include_str!("golden/client_relay_statement_recorded.canonical.hex"),
        ),
    ]
}

#[test]
fn client_relay_events_replay_static_canonical_goldens() {
    for (name, event, expected) in golden_events() {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&event),
            expected,
        );
    }
}

#[test]
fn the_domain_event_nests_the_client_relay_event_under_its_own_key() {
    for (name, event, _) in golden_events() {
        let DomainEvent::ClientRelay(inner) = &event else {
            panic!("client relay golden {name}");
        };
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("ClientRelay", inner);
        encoder.finish_map();
        assert_eq!(
            canonicalize(&event),
            encoder.finish(),
            "nested canonical shape for {name}"
        );
        assert_eq!(inner.topic_id(), id(1));
    }
}

#[test]
fn topic_id_reads_every_arm() {
    let mut posed = golden_posed();
    posed.topic_id = id(40);
    let mut recorded = golden_recorded();
    recorded.topic_id = id(41);
    assert_eq!(
        ClientRelayEvent::ClientQuestionPosed(posed).topic_id(),
        id(40)
    );
    assert_eq!(
        ClientRelayEvent::ClientStatementRecorded(recorded).topic_id(),
        id(41)
    );
}

const POSED_KEYS: &[&str] = &[
    "author",
    "body",
    "event_type",
    "question",
    "topic_id",
    "topic_version",
];

const RECORDED_KEYS: &[&str] = &[
    "channel",
    "event_type",
    "kind",
    "quote",
    "recorder",
    "source_time_micros",
    "speaker",
    "statement",
    "statement_id",
    "topic_id",
    "topic_version",
];

#[test]
fn canonical_keys_sit_in_name_order_with_the_event_type() {
    for ((name, event, _), keys) in golden_events().into_iter().zip([POSED_KEYS, RECORDED_KEYS]) {
        let DomainEvent::ClientRelay(inner) = &event else {
            panic!("client relay golden {name}");
        };
        let bytes = canonicalize(inner);
        let positions: Vec<usize> = keys
            .iter()
            .map(|key| {
                // Length-prefixed keys: the 8-byte big-endian length then the name.
                let mut needle = (key.len() as u64).to_be_bytes().to_vec();
                needle.extend_from_slice(key.as_bytes());
                bytes
                    .as_bytes()
                    .windows(needle.len())
                    .position(|window| window == needle.as_slice())
                    .unwrap_or(usize::MAX)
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
fn the_statement_kind_and_channel_encode_like_the_other_tagged_vocabularies() {
    // `kind` is a map of the tag and its fields, the `ChangeTarget` shape.
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "Answer");
    encoder.field("question", &1u64);
    encoder.finish_map();
    assert_eq!(
        canonicalize(&ClientStatementKind::Answer { question: 1 }),
        encoder.finish()
    );
    assert_eq!(
        encode_hex(&ClientStatementKind::Answer { question: 1 }),
        "016d000000000000000200000000000000046b696e64000000000000001001730000000000000006416e7377657200000000000000087175657374696f6e000000000000000b0175000000000000000131"
    );
    let tags = [
        (ClientChannel::Meeting, "016500000000000000074d656574696e67"),
        (ClientChannel::Call, "0165000000000000000443616c6c"),
        (ClientChannel::Email, "01650000000000000005456d61696c"),
        (ClientChannel::Message, "016500000000000000074d657373616765"),
        (ClientChannel::Other, "016500000000000000054f74686572"),
    ];
    for (channel, hex) in tags {
        assert_eq!(encode_hex(&channel), hex, "{channel:?}");
    }
}

#[test]
fn serde_is_externally_tagged_with_the_canonical_payload_keys() -> Result<(), serde_json::Error> {
    let arms = ["ClientQuestionPosed", "ClientStatementRecorded"];
    for (((_, event, _), keys), arm) in golden_events()
        .into_iter()
        .zip([POSED_KEYS, RECORDED_KEYS])
        .zip(arms)
    {
        let DomainEvent::ClientRelay(inner) = event else {
            panic!("client relay golden");
        };
        let json = serde_json::to_string(&inner)?;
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
        assert!(!json.contains("schema_version"), "{arm}");
        let round: ClientRelayEvent = serde_json::from_str(&json)?;
        assert_eq!(round, inner);
    }
    assert_eq!(
        serde_json::to_string(&ClientStatementKind::Answer { question: 1 })?,
        r#"{"Answer":{"question":1}}"#
    );
    assert_eq!(serde_json::to_string(&ClientChannel::Email)?, r#""Email""#);
    let recorded =
        serde_json::to_string(&ClientRelayEvent::ClientStatementRecorded(golden_recorded()))?;
    assert!(recorded.contains(r#""kind":{"Answer":{"question":1}}"#));
    assert!(recorded.contains(r#""channel":"Email""#));
    Ok(())
}

#[test]
fn the_relay_stream_is_frozen_and_apart_from_every_other_topic_stream() {
    let stream = client_relay_stream_id(TOPIC);
    assert_eq!(stream.to_string(), "96c0eed2-332d-59a6-a52a-9a782fae2356");
    assert_eq!(stream, client_relay_stream_id(TOPIC));
    assert_ne!(stream, client_relay_stream_id(id(2)));
    for other in [
        TOPIC,
        decision_stream_id(TOPIC),
        official_stream_id(TOPIC),
        execution_stream_id(TOPIC),
        scope_objection_stream_id(TOPIC),
    ] {
        assert_ne!(stream, other);
    }
}

// ── Pose ────────────────────────────────────────────────────────────────────

#[test]
fn posing_keeps_the_question_at_the_snapshot_topic_version() {
    let fx = Fx::new();
    let posed = decide_pose(
        &fx.facts,
        &fx.state,
        PoseClientQuestion {
            topic_id: TOPIC,
            author: C,
            body: r(5, 1),
        },
    );
    assert_eq!(
        posed,
        Ok(ClientQuestionPosed {
            question: 1,
            topic_id: TOPIC,
            topic_version: 7,
            author: C,
            body: r(5, 1),
        })
    );
}

#[test]
fn pose_checks_membership_then_references_then_numbers() {
    let mut fx = Fx::new();
    let bad = |mut command: PoseClientQuestion| {
        command.body.version = 0;
        command
    };
    // 1. Not a current member, or another topic's facts, before the reference.
    let command = bad(fx.pose_command(E));
    assert_eq!(
        decide_pose(&fx.facts, &fx.state, command),
        Err(ClientRelayError::NotMember)
    );
    let mut command = bad(fx.pose_command(C));
    command.topic_id = id(2);
    assert_eq!(
        decide_pose(&fx.facts, &fx.state, command),
        Err(ClientRelayError::NotMember)
    );
    // 2. The reference needs a positive version.
    let command = bad(fx.pose_command(C));
    assert_eq!(
        decide_pose(&fx.facts, &fx.state, command),
        Err(ClientRelayError::InvalidContentReference)
    );
    // 3. Numbers follow the stream; every current member may pose, related
    // or not.
    assert_eq!(fx.pose(C), Ok(1));
    assert_eq!(fx.pose(O), Ok(2));
    assert_eq!(fx.pose(B), Ok(3));
    assert_eq!(fx.state.version, 3);
    assert_eq!(fx.state.question(2).map(|q| q.posed.author), Some(O));
    // A topic version change only moves the next question's context.
    fx.facts.version = 9;
    let command = fx.pose_command(C);
    let posed = decide_pose(&fx.facts, &fx.state, command).expect("pose");
    assert_eq!((posed.question, posed.topic_version), (4, 9));
}

// ── Record answer ────────────────────────────────────────────────────────────

#[test]
fn recording_an_answer_records_the_statement_at_the_snapshot_topic_version() {
    let mut fx = Fx::new();
    assert_eq!(fx.pose(C), Ok(1));
    let recorded = decide_record_answer(
        &fx.facts,
        &fx.state,
        &ClientContextFacts::default(),
        RecordClientAnswer {
            topic_id: TOPIC,
            statement_id: id(2),
            recorder: O,
            question: 1,
            quote: r(6, 1),
            speaker: r(7, 1),
            channel: ClientChannel::Email,
            source_time_micros: SAID,
            recorded_at_micros: SAID + DAY,
            changes: Vec::new(),
        },
    );
    assert_eq!(
        recorded,
        Ok(ClientStatementRecorded {
            statement: 1,
            statement_id: id(2),
            topic_id: TOPIC,
            topic_version: 7,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: r(6, 1),
            speaker: r(7, 1),
            channel: ClientChannel::Email,
            source_time_micros: SAID,
            recorder: O,
            changes: None,
            supersedes: None,
        })
    );
}

#[test]
fn record_answer_checks_membership_question_date_references_then_numbers() {
    let mut fx = Fx::new();
    // Everything wrong at once: each step must win over the later ones.
    let worst = |mut command: RecordClientAnswer| {
        command.source_time_micros = command.recorded_at_micros + DAY + 1;
        command.quote.version = 0;
        command.speaker.version = 0;
        command
    };
    // 1. Not a current member, or another topic's facts.
    let command = worst(fx.answer_command(E, 1));
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::NotMember)
    );
    let mut command = worst(fx.answer_command(C, 1));
    command.topic_id = id(2);
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::NotMember)
    );
    // 2. No such question: none kept yet, number 0 or past the last.
    let command = worst(fx.answer_command(C, 1));
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::NoSuchQuestion)
    );
    assert_eq!(fx.pose(C), Ok(1));
    for question in [0, 2, 9, u64::MAX] {
        let command = worst(fx.answer_command(C, question));
        assert_eq!(
            decide_record_answer(
                &fx.facts,
                &fx.state,
                &ClientContextFacts::default(),
                command
            ),
            Err(ClientRelayError::NoSuchQuestion),
            "question {question}"
        );
    }
    // 3. Said after recording, past the one-day leeway.
    let command = worst(fx.answer_command(C, 1));
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::SaidAfterRecording)
    );
    // 4. References need a positive version, quote and speaker alike.
    let mut command = fx.answer_command(C, 1);
    command.quote.version = 0;
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::InvalidContentReference)
    );
    let mut command = fx.answer_command(C, 1);
    command.speaker.version = 0;
    assert_eq!(
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command
        ),
        Err(ClientRelayError::InvalidContentReference)
    );
    // 5. Numbers follow the stream; any current member answers any question.
    assert_eq!(fx.answer(B, 1), Ok(1));
    assert_eq!(fx.answer(O, 1), Ok(2));
}

#[test]
fn the_date_boundary_allows_one_day_after_recording_and_no_more() {
    let mut fx = Fx::new();
    assert_eq!(fx.pose(C), Ok(1));
    let now = SAID;
    let at = |fx: &mut Fx, source_time_micros: i64| {
        let mut command = fx.answer_command(O, 1);
        command.recorded_at_micros = now;
        command.source_time_micros = source_time_micros;
        decide_record_answer(
            &fx.facts,
            &fx.state,
            &ClientContextFacts::default(),
            command,
        )
        .map(|recorded| recorded.statement)
    };
    assert_eq!(
        at(&mut fx, now + DAY + 1),
        Err(ClientRelayError::SaidAfterRecording)
    );
    assert_eq!(at(&mut fx, now + DAY), Ok(1));
    assert_eq!(at(&mut fx, now), Ok(1));
    assert_eq!(at(&mut fx, i64::MIN), Ok(1));
    assert_eq!(SOURCE_TIME_LEEWAY_MICROS, DAY);
    // The leeway saturates instead of overflowing.
    let mut command = fx.answer_command(O, 1);
    command.recorded_at_micros = i64::MAX;
    command.source_time_micros = i64::MAX;
    assert!(decide_record_answer(
        &fx.facts,
        &fx.state,
        &ClientContextFacts::default(),
        command
    )
    .is_ok());
}

#[test]
fn question_and_statement_numbers_count_apart() {
    let mut fx = Fx::new();
    assert_eq!(fx.pose(C), Ok(1));
    assert_eq!(fx.pose(C), Ok(2));
    assert_eq!(fx.answer(O, 2), Ok(1));
    assert_eq!(fx.answer(C, 1), Ok(2));
    assert_eq!(fx.pose(B), Ok(3));
    assert_eq!(fx.answer(B, 2), Ok(3));
    assert_eq!(fx.state.version, 6);
    assert_eq!(fx.state.questions.len(), 3);
    assert_eq!(fx.state.statements.len(), 3);
    let answers = |question: u64| -> Vec<u64> {
        fx.state
            .answers_to(question)
            .map(|record| record.recorded.statement)
            .collect()
    };
    assert_eq!(answers(1), vec![2]);
    assert_eq!(answers(2), vec![1, 3]);
    assert!(answers(3).is_empty());
    assert!(answers(4).is_empty());
}

// ── Stream fold ─────────────────────────────────────────────────────────────

fn posed(question: u64, topic_id: Uuid) -> ClientRelayEvent {
    ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
        question,
        topic_id,
        topic_version: 7,
        author: C,
        body: r(100 + u128::from(question), 1),
    })
}

fn recorded(statement: u64, question: u64, topic_id: Uuid) -> ClientRelayEvent {
    ClientRelayEvent::ClientStatementRecorded(ClientStatementRecorded {
        statement,
        statement_id: id(200 + u128::from(statement)),
        topic_id,
        topic_version: 7,
        kind: ClientStatementKind::Answer { question },
        quote: r(300 + u128::from(statement), 1),
        speaker: r(400 + u128::from(statement), 1),
        channel: ClientChannel::Call,
        source_time_micros: SAID,
        recorder: O,
        changes: None,
        supersedes: None,
    })
}

fn fold(events: &[ClientRelayEvent]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

#[test]
fn the_fold_counts_the_stream_version_and_keeps_event_ids() {
    let state = fold(&[
        posed(1, TOPIC),
        recorded(1, 1, TOPIC),
        posed(2, TOPIC),
        recorded(2, 1, TOPIC),
    ])
    .expect("in order");
    assert_eq!(state.version, 4);
    let first = state.question(1).expect("first");
    assert_eq!(first.event_id, id(900));
    assert_eq!(first.posed.question, 1);
    assert_eq!(state.question(2).map(|q| q.event_id), Some(id(902)));
    assert!(state.question(0).is_none());
    assert!(state.question(3).is_none());
    let answers: Vec<(Uuid, u64)> = state
        .answers_to(1)
        .map(|record| (record.event_id, record.recorded.statement))
        .collect();
    assert_eq!(answers, vec![(id(901), 1), (id(903), 2)]);
    assert_eq!(state.answers_to(2).count(), 0);
}

#[test]
fn the_fold_rejects_every_ordering_violation() {
    let violations: [&[ClientRelayEvent]; 7] = [
        // A question number gap or repeat.
        &[posed(2, TOPIC)],
        &[posed(1, TOPIC), posed(1, TOPIC)],
        // A statement number gap or repeat.
        &[posed(1, TOPIC), recorded(2, 1, TOPIC)],
        &[
            posed(1, TOPIC),
            recorded(1, 1, TOPIC),
            recorded(1, 1, TOPIC),
        ],
        // Another topic on this stream.
        &[posed(1, TOPIC), posed(2, id(2))],
        &[posed(1, TOPIC), recorded(1, 1, id(2))],
        // An answer to a question that does not exist.
        &[posed(1, TOPIC), recorded(1, 2, TOPIC)],
    ];
    for events in violations {
        assert_eq!(
            fold(events),
            Err(ClientRelayError::OutOfOrder),
            "{events:?}"
        );
    }
    assert_eq!(
        fold(&[recorded(1, 1, TOPIC)]),
        Err(ClientRelayError::OutOfOrder)
    );
    // A version overflow.
    let mut state = ClientRelayState {
        version: u64::MAX,
        ..ClientRelayState::default()
    };
    assert_eq!(
        evolve(&mut state, id(1), &posed(1, TOPIC)),
        Err(ClientRelayError::OutOfOrder)
    );
    assert!(state.questions.is_empty());
    // A failed event leaves the state untouched.
    let mut state = fold(&[posed(1, TOPIC)]).expect("posed");
    let before = state.clone();
    assert_eq!(
        evolve(&mut state, id(1), &posed(3, TOPIC)),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(
        evolve(&mut state, id(1), &recorded(1, 5, TOPIC)),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(state, before);
}

#[test]
fn errors_have_their_fixed_wording() {
    let cases = [
        (
            ClientRelayError::NotMember,
            "Only a current topic member can record client questions and answers.",
        ),
        (
            ClientRelayError::NoSuchQuestion,
            "There is no such client question in this topic.",
        ),
        (
            ClientRelayError::SaidAfterRecording,
            "The date the client said it cannot be later than today.",
        ),
        (
            ClientRelayError::InvalidContentReference,
            "Client relay content references require a positive version.",
        ),
        (
            ClientRelayError::Conflict,
            "Conflict: the topic or the client relay has changed.",
        ),
        (
            ClientRelayError::OutOfOrder,
            "The client relay record is out of order.",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
    // Messages never carry identifiers.
    let all: BTreeSet<String> = cases.iter().map(|(error, _)| error.to_string()).collect();
    assert_eq!(all.len(), cases.len());
    assert!(all.iter().all(|text| !text.contains('-')));
}
