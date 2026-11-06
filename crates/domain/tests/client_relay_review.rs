// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client review responses: the event, its outcome and replacement shapes
//! (goldens, the nested canonical shape, key sets and wire shape), the new
//! cause vocabulary, the relay-stream fold and its replacement chain, the
//! record-review decision table with its boundaries, the client review status
//! of an official version, the marked response's cause, and the official,
//! reconsideration and decision folds a response never moves.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{self, decision_stream_id, reconsideration, DecisionState, OfficialState},
    canonicalize,
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    claim::MaterialCitation,
    client_relay::*,
    topic::{ContentRef, TopicContextAdvanced},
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
/// A claim of the topic and the topic-members material the topic may cite.
const CLAIM: Uuid = Uuid::from_u128(20);
const MATERIAL: Uuid = Uuid::from_u128(30);

/// 2025-11-03T00:00:00Z, the goldens' date and result relay 1's date.
const SAID: i64 = 1_762_128_000_000_000;
const DAY: i64 = 86_400_000_000;
/// The recording time of every command below: noon of the day after next.
const NOW: i64 = SAID + 2 * DAY + DAY / 2;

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

// ── Goldens and wire shape ───────────────────────────────────────────────────

fn golden_accepted() -> ClientReviewRecorded {
    ClientReviewRecorded {
        review: 1,
        review_id: id(20),
        topic_id: id(1),
        topic_version: 9,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcome::Accepted,
        quote: r(6, 1),
        speaker: r(7, 1),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID,
        evidence: None,
        replaces: None,
        changes: None,
        recorder: id(4),
    }
}

fn golden_conditional_correction() -> ClientReviewRecorded {
    ClientReviewRecorded {
        review: 2,
        review_id: id(21),
        outcome: ClientReviewOutcome::ConditionallyAccepted {
            conditions: r(8, 1),
        },
        evidence: Some(MaterialCitation {
            material_id: id(30),
            version: 2,
        }),
        replaces: Some(ClientReviewReplaces::Correction {
            review: 1,
            reason: r(9, 1),
        }),
        ..golden_accepted()
    }
}

fn golden_change_request() -> ClientReviewRecorded {
    ClientReviewRecorded {
        review: 3,
        review_id: id(22),
        outcome: ClientReviewOutcome::ChangeRequested,
        replaces: Some(ClientReviewReplaces::LaterResponse { review: 2 }),
        changes: Some(vec![ClientContextTarget::Decision {
            id: decision_stream_id(id(1)),
            version: 1,
        }]),
        recorder: id(3),
        ..golden_accepted()
    }
}

fn review_cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview { id: id(22) },
        event_id: id(40),
    }
}

const REVIEW_KEYS: &[&str] = &[
    "changes",
    "channel",
    "event_type",
    "evidence",
    "official_version",
    "outcome",
    "quote",
    "recorder",
    "replaces",
    "result_relay",
    "review",
    "review_id",
    "source_time_micros",
    "speaker",
    "topic_id",
    "topic_version",
];

/// The keys an encoding carries: every key but the absent `None` fields.
fn present_keys(recorded: &ClientReviewRecorded) -> Vec<&'static str> {
    REVIEW_KEYS
        .iter()
        .copied()
        .filter(|key| match *key {
            "changes" => recorded.changes.is_some(),
            "evidence" => recorded.evidence.is_some(),
            "replaces" => recorded.replaces.is_some(),
            _ => true,
        })
        .collect()
}

fn golden_events() -> Vec<(&'static str, ClientReviewRecorded)> {
    vec![
        ("client_relay_review_recorded_accepted", golden_accepted()),
        (
            "client_relay_review_recorded_conditional_correction",
            golden_conditional_correction(),
        ),
        (
            "client_relay_review_recorded_change_request",
            golden_change_request(),
        ),
    ]
}

#[test]
fn reviews_and_their_context_advance_replay_static_canonical_goldens() {
    let expected = [
        include_str!("golden/client_relay_review_recorded_accepted.canonical.hex"),
        include_str!("golden/client_relay_review_recorded_conditional_correction.canonical.hex"),
        include_str!("golden/client_relay_review_recorded_change_request.canonical.hex"),
    ];
    for ((name, recorded), expected) in golden_events().into_iter().zip(expected) {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&DomainEvent::ClientRelay(R::ClientReviewRecorded(recorded))),
            expected,
        );
    }
    let advanced = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(review_cause()),
        advanced_by: id(3),
    });
    regen_or_assert(
        "topic_context_advanced_client_review.canonical.hex",
        &encode_hex(&advanced),
        include_str!("golden/topic_context_advanced_client_review.canonical.hex"),
    );
}

#[test]
fn the_domain_event_nests_the_review_under_the_client_relay_key() {
    for (name, recorded) in golden_events() {
        let event = R::ClientReviewRecorded(recorded);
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
    for (name, recorded) in golden_events() {
        let bytes = canonicalize(&recorded);
        let keys = present_keys(&recorded);
        // Nested maps have keys of their own; search after the preceding
        // top-level field, not from the map's start.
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
        assert_eq!(key_count(&recorded), keys.len() as u64, "{name} key count");
    }
    // Every key, with every field present.
    let full = golden_change_request();
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("changes", &full.changes);
    encoder.field("channel", &ClientChannel::Meeting);
    encoder.field("event_type", "ClientReviewRecorded");
    encoder.field("evidence", &None::<MaterialCitation>);
    encoder.field("official_version", &1u64);
    encoder.field("outcome", &ClientReviewOutcome::ChangeRequested);
    encoder.field("quote", &r(6, 1));
    encoder.field("recorder", &id(3));
    encoder.field(
        "replaces",
        &ClientReviewReplaces::LaterResponse { review: 2 },
    );
    encoder.field("result_relay", &1u64);
    encoder.field("review", &3u64);
    encoder.field("review_id", &id(22));
    encoder.field("source_time_micros", &SAID);
    encoder.field("speaker", &r(7, 1));
    encoder.field("topic_id", &id(1));
    encoder.field("topic_version", &9u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&full), encoder.finish());
    assert_eq!(present_keys(&golden_conditional_correction()).len(), 15);
}

#[test]
fn the_four_outcomes_and_two_replacements_are_maps_with_a_kind_in_name_order() {
    for (outcome, keys) in [
        (ClientReviewOutcome::Accepted, vec!["kind"]),
        (
            ClientReviewOutcome::ConditionallyAccepted {
                conditions: r(8, 1),
            },
            vec!["conditions", "kind"],
        ),
        (ClientReviewOutcome::NotAccepted, vec!["kind"]),
        (ClientReviewOutcome::ChangeRequested, vec!["kind"]),
    ] {
        assert_eq!(key_count(&outcome), keys.len() as u64, "{outcome:?}");
        let bytes = canonicalize(&outcome);
        let positions: Vec<usize> = keys
            .iter()
            .map(|key| key_position(bytes.as_bytes(), key).expect("outcome key"))
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "NotAccepted");
    encoder.finish_map();
    assert_eq!(
        canonicalize(&ClientReviewOutcome::NotAccepted),
        encoder.finish()
    );
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("conditions", &r(8, 1));
    encoder.field("kind", "ConditionallyAccepted");
    encoder.finish_map();
    assert_eq!(
        canonicalize(&ClientReviewOutcome::ConditionallyAccepted {
            conditions: r(8, 1)
        }),
        encoder.finish()
    );

    let later = ClientReviewReplaces::LaterResponse { review: 2 };
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "LaterResponse");
    encoder.field("review", &2u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&later), encoder.finish());
    assert_eq!(key_count(&later), 2);
    let correction = ClientReviewReplaces::Correction {
        review: 1,
        reason: r(9, 1),
    };
    let mut encoder = CanonicalEncoder::new();
    encoder.begin_map();
    encoder.field("kind", "Correction");
    encoder.field("reason", &r(9, 1));
    encoder.field("review", &1u64);
    encoder.finish_map();
    assert_eq!(canonicalize(&correction), encoder.finish());
    assert_eq!(key_count(&correction), 3);
    assert_eq!(later.review(), 2);
    assert_eq!(correction.review(), 1);

    // Acceptance and marks split the outcomes in two.
    for (outcome, acceptance) in [
        (ClientReviewOutcome::Accepted, true),
        (
            ClientReviewOutcome::ConditionallyAccepted {
                conditions: r(8, 1),
            },
            true,
        ),
        (ClientReviewOutcome::NotAccepted, false),
        (ClientReviewOutcome::ChangeRequested, false),
    ] {
        assert_eq!(outcome.is_acceptance(), acceptance, "{outcome:?}");
        assert_eq!(outcome.allows_context_marks(), !acceptance, "{outcome:?}");
    }
}

#[test]
fn serde_is_externally_tagged_and_writes_every_option() -> Result<(), serde_json::Error> {
    for (_, recorded) in golden_events() {
        let event = R::ClientReviewRecorded(recorded);
        let json = serde_json::to_string(&event)?;
        let outer: BTreeMap<String, BTreeMap<String, IgnoredAny>> = serde_json::from_str(&json)?;
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["ClientReviewRecorded"]
        );
        // Every payload key, `null` included, is a canonical key.
        let payload: Vec<&str> = outer["ClientReviewRecorded"]
            .keys()
            .map(String::as_str)
            .collect();
        let canonical: Vec<&str> = REVIEW_KEYS
            .iter()
            .copied()
            .filter(|key| *key != "event_type")
            .collect();
        assert_eq!(payload, canonical);
        let round: ClientRelayEvent = serde_json::from_str(&json)?;
        assert_eq!(round, event);
    }
    let accepted = serde_json::to_string(&R::ClientReviewRecorded(golden_accepted()))?;
    assert!(
        accepted.starts_with(r#"{"ClientReviewRecorded":{"#),
        "{accepted}"
    );
    for text in [
        r#""outcome":"Accepted""#,
        r#""evidence":null"#,
        r#""replaces":null"#,
        r#""changes":null"#,
    ] {
        assert!(accepted.contains(text), "{accepted} lacks {text}");
    }
    let conditional = serde_json::to_string(&golden_conditional_correction())?;
    let conditions = serde_json::to_string(&r(8, 1))?;
    let reason = serde_json::to_string(&r(9, 1))?;
    assert!(
        conditional.contains(&format!(
            r#""outcome":{{"ConditionallyAccepted":{{"conditions":{conditions}}}}}"#
        )),
        "{conditional}"
    );
    assert!(
        conditional.contains(&format!(
            r#""replaces":{{"Correction":{{"review":1,"reason":{reason}}}}}"#
        )),
        "{conditional}"
    );
    let change = serde_json::to_string(&golden_change_request())?;
    assert!(
        change.contains(r#""replaces":{"LaterResponse":{"review":2}}"#),
        "{change}"
    );
    assert!(
        change.contains(r#""outcome":"ChangeRequested""#),
        "{change}"
    );
    for (outcome, text) in [
        (ClientReviewOutcome::Accepted, r#""Accepted""#),
        (ClientReviewOutcome::NotAccepted, r#""NotAccepted""#),
        (ClientReviewOutcome::ChangeRequested, r#""ChangeRequested""#),
    ] {
        assert_eq!(serde_json::to_string(&outcome)?, text);
        assert_eq!(serde_json::from_str::<ClientReviewOutcome>(text)?, outcome);
    }
    Ok(())
}

#[test]
fn topic_id_reads_the_review_arm() {
    let mut recorded = golden_accepted();
    assert_eq!(R::ClientReviewRecorded(recorded.clone()).topic_id(), id(1));
    recorded.topic_id = id(44);
    assert_eq!(R::ClientReviewRecorded(recorded).topic_id(), id(44));
}

// ── Cause vocabulary ────────────────────────────────────────────────────────

#[test]
fn client_review_cause_tags_are_frozen_and_additive() -> Result<(), serde_json::Error> {
    assert_eq!(
        encode_hex(&ChangeCauseKind::ClientReviewRecorded),
        "01650000000000000014436c69656e745265766965775265636f72646564"
    );
    assert_eq!(
        encode_hex(&ChangeTarget::ClientReview { id: id(2) }),
        "016d000000000000000200000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303200000000000000046b696e6400000000000000160173000000000000000c436c69656e74526576696577"
    );
    // Existing tags keep their bytes.
    assert_eq!(
        encode_hex(&ChangeCauseKind::ClientStatementRecorded),
        "01650000000000000017436c69656e7453746174656d656e745265636f72646564"
    );
    assert_eq!(
        encode_hex(&ChangeCauseKind::PremiseChanged),
        "0165000000000000000e5072656d6973654368616e676564"
    );
    assert_eq!(
        encode_hex(&ChangeTarget::ClientStatement { id: id(2) }),
        "016d000000000000000200000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303200000000000000046b696e6400000000000000190173000000000000000f436c69656e7453746174656d656e74"
    );
    assert_eq!(
        serde_json::to_string(&ChangeCauseKind::ClientReviewRecorded)?,
        r#""ClientReviewRecorded""#
    );
    assert_eq!(
        serde_json::to_string(&ChangeTarget::ClientReview { id: id(2) })?,
        format!(r#"{{"ClientReview":{{"id":"{}"}}}}"#, id(2))
    );
    let cause = review_cause();
    let round: ChangeCause = serde_json::from_str(&serde_json::to_string(&cause)?)?;
    assert_eq!(round, cause);
    Ok(())
}

#[test]
fn valid_context_change_covers_every_kind_and_target() {
    let kinds = [
        ChangeCauseKind::MaterialRevised,
        ChangeCauseKind::MaterialWithdrawn,
        ChangeCauseKind::MaterialAccessLost,
        ChangeCauseKind::ClaimCorrected,
        ChangeCauseKind::InvariantRevised,
        ChangeCauseKind::PremiseChanged,
        ChangeCauseKind::ParticipationScopeAccepted,
        ChangeCauseKind::ClientStatementRecorded,
        ChangeCauseKind::ClientReviewRecorded,
    ];
    let targets = [
        ChangeTarget::Material { id: id(2) },
        ChangeTarget::Claim { id: id(2) },
        ChangeTarget::Invariant { id: id(2) },
        ChangeTarget::Decision { id: id(2) },
        ChangeTarget::ScopeObjection { id: id(2) },
        ChangeTarget::ClientStatement { id: id(2) },
        ChangeTarget::ClientReview { id: id(2) },
    ];
    for kind in kinds {
        for target in targets {
            let cause = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            let nonmaterial = matches!(
                (kind, target),
                (ChangeCauseKind::ClaimCorrected, ChangeTarget::Claim { .. })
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
            );
            let material = matches!(target, ChangeTarget::Material { .. })
                && matches!(
                    kind,
                    ChangeCauseKind::MaterialRevised
                        | ChangeCauseKind::MaterialWithdrawn
                        | ChangeCauseKind::MaterialAccessLost
                );
            let case = format!("{kind:?} {target:?}");
            assert_eq!(
                valid_context_change(None, None, Some(&cause)),
                nonmaterial,
                "{case}"
            );
            assert_eq!(
                valid_context_change(Some(id(2)), Some(2), Some(&cause)),
                material,
                "{case}"
            );
            // A review cause never carries a material id or version.
            if kind == ChangeCauseKind::ClientReviewRecorded {
                for (material_id, version) in
                    [(Some(id(2)), Some(2)), (Some(id(2)), None), (None, Some(2))]
                {
                    assert!(
                        !valid_context_change(material_id, version, Some(&cause)),
                        "{case}"
                    );
                }
            }
        }
    }
}

// ── Fixture ──────────────────────────────────────────────────────────────────

/// One topic at v9: owner O and B related, C a member only, E an outsider.
fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: [O, B, C].into(),
        related: [O, B].into(),
        version: 9,
    }
}

/// The claim CLAIM at v1 and the decision at wording v2.
fn context() -> ClientContextFacts {
    ClientContextFacts {
        claims: vec![(CLAIM, 1)],
        invariants: Vec::new(),
        decision: Some((decision_stream_id(TOPIC), 2)),
    }
}

/// MATERIAL is citable at v2.
fn evidence() -> ReviewEvidenceFacts {
    ReviewEvidenceFacts {
        citable: vec![(MATERIAL, 2)],
    }
}

fn result_relayed(result_relay: u64, official_version: u64, relayed_on_micros: i64) -> R {
    R::ResultReviewRelayed(ResultReviewRelayed {
        result_relay,
        topic_id: TOPIC,
        topic_version: 9,
        official_event_id: id(4 + u128::from(official_version)),
        official_version,
        wording_version: official_version,
        official_topic_version: 7,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros,
        relayer: B,
    })
}

fn reviewed(
    review: u64,
    result_relay: u64,
    official_version: u64,
    outcome: ClientReviewOutcome,
    replaces: Option<ClientReviewReplaces>,
    recorder: Uuid,
) -> ClientReviewRecorded {
    ClientReviewRecorded {
        review,
        review_id: id(500 + u128::from(review)),
        topic_id: TOPIC,
        topic_version: 9,
        result_relay,
        official_version,
        outcome,
        quote: r(600 + u128::from(review), 1),
        speaker: r(700 + u128::from(review), 1),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID,
        evidence: None,
        replaces,
        changes: None,
        recorder,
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
        source_time_micros: SAID,
        recorder: C,
        changes: None,
        supersedes: None,
    })
}

fn fold(events: &[R]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

/// A question, an opinion, result relays 1 and 2 of official version 1 and
/// result relay 3 of official version 2, then response 1 (accepted, by C)
/// to relay 1. Relay version 6.
fn base_events() -> Vec<R> {
    vec![
        posed(1),
        opined(1),
        result_relayed(1, 1, SAID),
        result_relayed(2, 1, SAID),
        result_relayed(3, 2, SAID),
        R::ClientReviewRecorded(reviewed(1, 1, 1, ClientReviewOutcome::Accepted, None, C)),
    ]
}

fn base() -> ClientRelayState {
    fold(&base_events()).expect("in-order relay")
}

fn command(recorder: Uuid) -> RecordClientReview {
    RecordClientReview {
        topic_id: TOPIC,
        review_id: id(50),
        recorder,
        result_relay: 2,
        outcome: ClientReviewOutcome::NotAccepted,
        quote: r(51, 1),
        speaker: r(52, 1),
        channel: ClientChannel::Call,
        source_time_micros: SAID,
        evidence: None,
        replaces: None,
        changes: Vec::new(),
        recorded_at_micros: NOW,
    }
}

fn decide(
    state: &ClientRelayState,
    command: RecordClientReview,
) -> Result<ClientReviewRecorded, ClientRelayError> {
    decide_record_review(&facts(), state, &context(), &evidence(), command)
}

// ── Fold ─────────────────────────────────────────────────────────────────────

#[test]
fn the_fold_keeps_reviews_in_number_order_with_their_event_ids() {
    let state = base();
    assert_eq!(state.version, 6);
    assert_eq!(
        state.reviews,
        [ReviewRecord {
            event_id: id(905),
            recorded: reviewed(1, 1, 1, ClientReviewOutcome::Accepted, None, C),
        }]
    );
    assert_eq!(state.review(1).map(|record| record.event_id), Some(id(905)));
    for missing in [0, 2, u64::MAX] {
        assert_eq!(state.review(missing), None, "{missing}");
    }
    assert_eq!(
        state
            .current_review_of(1)
            .map(|record| record.recorded.review),
        Some(1)
    );
    assert_eq!(state.current_review_of(2), None);
    assert_eq!(state.replacement_of(1), None);
    // Responses are neither questions, statements nor result relays.
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.result_relays.len()
        ),
        (1, 1, 3)
    );
}

#[test]
fn a_replacement_chain_keeps_every_response_and_one_current_per_relay() {
    let mut state = base();
    // Response 2 to relay 2 is independent of relay 1's.
    evolve(
        &mut state,
        id(1),
        &R::ClientReviewRecorded(reviewed(2, 2, 1, ClientReviewOutcome::NotAccepted, None, B)),
    )
    .expect("other relay");
    // The client's later response, then C's correction of it... by C only.
    evolve(
        &mut state,
        id(2),
        &R::ClientReviewRecorded(reviewed(
            3,
            1,
            1,
            ClientReviewOutcome::ChangeRequested,
            Some(ClientReviewReplaces::LaterResponse { review: 1 }),
            O,
        )),
    )
    .expect("later response");
    evolve(
        &mut state,
        id(3),
        &R::ClientReviewRecorded(reviewed(
            4,
            1,
            1,
            ClientReviewOutcome::ConditionallyAccepted {
                conditions: r(800, 1),
            },
            Some(ClientReviewReplaces::Correction {
                review: 3,
                reason: r(801, 1),
            }),
            O,
        )),
    )
    .expect("correction by its recorder");
    let numbers = |relay: u64| -> Vec<u64> {
        state
            .reviews_of(relay)
            .map(|record| record.recorded.review)
            .collect()
    };
    assert_eq!(numbers(1), [1, 3, 4]);
    assert_eq!(numbers(2), [2]);
    assert_eq!(numbers(3), Vec::<u64>::new());
    assert_eq!(
        state
            .current_review_of(1)
            .map(|record| record.recorded.review),
        Some(4)
    );
    assert_eq!(
        state
            .current_review_of(2)
            .map(|record| record.recorded.review),
        Some(2)
    );
    let replacement = |review: u64| {
        state
            .replacement_of(review)
            .map(|record| record.recorded.review)
    };
    assert_eq!(replacement(1), Some(3));
    assert_eq!(replacement(3), Some(4));
    assert_eq!(replacement(4), None);
    assert_eq!(replacement(2), None);
}

#[test]
fn an_out_of_order_review_leaves_the_state_untouched() {
    let state = base();
    let with = |mutate: fn(&mut ClientReviewRecorded)| {
        let mut recorded = reviewed(
            2,
            1,
            1,
            ClientReviewOutcome::NotAccepted,
            Some(ClientReviewReplaces::LaterResponse { review: 1 }),
            B,
        );
        mutate(&mut recorded);
        R::ClientReviewRecorded(recorded)
    };
    let bad = [
        // A skipped number, a repeated number.
        with(|recorded| recorded.review = 3),
        with(|recorded| recorded.review = 1),
        // No such result relay; another relay's official version.
        with(|recorded| recorded.result_relay = 9),
        with(|recorded| recorded.official_version = 2),
        // No replacement while relay 1 has a current response.
        with(|recorded| recorded.replaces = None),
        // A replacement that is not relay 1's current response.
        with(|recorded| {
            recorded.replaces = Some(ClientReviewReplaces::LaterResponse { review: 7 })
        }),
        // A replacement on a relay without responses (relay 2), naming
        // another relay's response.
        with(|recorded| recorded.result_relay = 2),
        // Someone else's correction.
        with(|recorded| {
            recorded.replaces = Some(ClientReviewReplaces::Correction {
                review: 1,
                reason: r(9, 1),
            })
        }),
        // Empty marks; marks on an acceptance.
        with(|recorded| recorded.changes = Some(Vec::new())),
        with(|recorded| {
            recorded.outcome = ClientReviewOutcome::Accepted;
            recorded.changes = Some(vec![ClientContextTarget::Claim {
                id: CLAIM,
                version: 1,
            }]);
        }),
        // Another topic (entry 1 rule).
        with(|recorded| recorded.topic_id = OTHER),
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
    // A response needs a result relay even as the stream's first event.
    let mut empty = ClientRelayState::default();
    assert_eq!(
        evolve(
            &mut empty,
            id(1),
            &R::ClientReviewRecorded(reviewed(1, 1, 1, ClientReviewOutcome::Accepted, None, C))
        ),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(empty, ClientRelayState::default());
    // A version overflow.
    let mut full = ClientRelayState {
        version: u64::MAX,
        ..state.clone()
    };
    let before = full.clone();
    assert_eq!(
        evolve(&mut full, id(1), &with(|_| {})),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(full, before);
    // The recorder's own correction and a marked non-acceptance fold.
    let mut folded = state.clone();
    evolve(
        &mut folded,
        id(1),
        &R::ClientReviewRecorded(ClientReviewRecorded {
            replaces: Some(ClientReviewReplaces::Correction {
                review: 1,
                reason: r(9, 1),
            }),
            recorder: C,
            changes: Some(vec![ClientContextTarget::Claim {
                id: CLAIM,
                version: 1,
            }]),
            ..reviewed(2, 1, 1, ClientReviewOutcome::NotAccepted, None, C)
        }),
    )
    .expect("own correction");
    assert_eq!(folded.version, state.version + 1);
}

// ── Decision ─────────────────────────────────────────────────────────────────

#[test]
fn the_review_decision_checks_in_its_order() {
    let state = base();
    // 1. Not a current member, before every other stage.
    let mut worst = command(E);
    worst.result_relay = 9;
    assert_eq!(decide(&state, worst), Err(ClientRelayError::NotMember));
    let mut other_topic = command(C);
    other_topic.topic_id = OTHER;
    other_topic.result_relay = 9;
    assert_eq!(
        decide(&state, other_topic),
        Err(ClientRelayError::NotMember)
    );

    // 2. No such result relay (also 0), before the replacement.
    for relay in [0, 4, 9] {
        let mut stale = command(C);
        stale.result_relay = relay;
        stale.replaces = Some(ClientReviewReplaces::LaterResponse { review: 9 });
        assert_eq!(
            decide(&state, stale),
            Err(ClientRelayError::NoSuchResultRelay),
            "{relay}"
        );
    }

    // 3. The replacement: not one of this relay's responses (an unknown
    // number, 0, another relay's response) before staleness.
    for review in [0, 9] {
        let mut unknown = command(C);
        unknown.result_relay = 1;
        unknown.replaces = Some(ClientReviewReplaces::Correction {
            review,
            reason: r(53, 1),
        });
        unknown.recorded_at_micros = SAID - 2 * DAY;
        assert_eq!(
            decide(&state, unknown),
            Err(ClientRelayError::NoSuchReview),
            "{review}"
        );
    }
    let mut other_relays = command(C);
    other_relays.replaces = Some(ClientReviewReplaces::LaterResponse { review: 1 });
    assert_eq!(
        decide(&state, other_relays),
        Err(ClientRelayError::NoSuchReview)
    );
    // Without a replacement while the relay has a current response; with one
    // that is no longer current.
    let mut missing = command(O);
    missing.result_relay = 1;
    missing.recorded_at_micros = SAID - 2 * DAY;
    assert_eq!(decide(&state, missing), Err(ClientRelayError::Conflict));
    let mut chained = state.clone();
    evolve(
        &mut chained,
        id(1),
        &R::ClientReviewRecorded(reviewed(
            2,
            1,
            1,
            ClientReviewOutcome::NotAccepted,
            Some(ClientReviewReplaces::LaterResponse { review: 1 }),
            B,
        )),
    )
    .expect("later response");
    let mut stale = command(O);
    stale.result_relay = 1;
    stale.replaces = Some(ClientReviewReplaces::Correction {
        review: 1,
        reason: r(53, 1),
    });
    assert_eq!(decide(&chained, stale), Err(ClientRelayError::Conflict));

    // 4. Only the replaced response's recorder corrects it; anyone records
    // the client's later response.
    let mut correction = command(O);
    correction.result_relay = 1;
    correction.replaces = Some(ClientReviewReplaces::Correction {
        review: 1,
        reason: r(53, 1),
    });
    correction.source_time_micros = NOW + 2 * DAY;
    assert_eq!(
        decide(&state, correction.clone()),
        Err(ClientRelayError::NotTheReviewRecorder)
    );
    correction.recorder = C;
    // 5. The date past the leeway.
    assert_eq!(
        decide(&state, correction.clone()),
        Err(ClientRelayError::SaidAfterRecording)
    );
    // 6. The date before the relay date.
    correction.source_time_micros = SAID - DAY;
    correction.outcome = ClientReviewOutcome::Accepted;
    correction.changes = vec![ClientContextMark::Claim {
        id: CLAIM,
        version: 1,
    }];
    assert_eq!(
        decide(&state, correction.clone()),
        Err(ClientRelayError::ReviewSaidBeforeRelay)
    );
    // 7. Marks on an acceptance.
    correction.source_time_micros = SAID;
    assert_eq!(
        decide(&state, correction.clone()),
        Err(ClientRelayError::ContextMarksNotAllowed)
    );
    correction.outcome = ClientReviewOutcome::ConditionallyAccepted {
        conditions: r(54, 1),
    };
    assert_eq!(
        decide(&state, correction.clone()),
        Err(ClientRelayError::ContextMarksNotAllowed)
    );

    // 8. The marks stage: count, repeats, unknown, stale.
    let mut marked = command(C);
    marked.outcome = ClientReviewOutcome::ChangeRequested;
    marked.evidence = Some(MaterialCitation {
        material_id: id(99),
        version: 1,
    });
    marked.changes = vec![ClientContextMark::Decision { version: 2 }; 9];
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::TooManyContextTargets)
    );
    marked.changes = vec![ClientContextMark::Decision { version: 2 }; 2];
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::DuplicateContextTarget)
    );
    marked.changes = vec![ClientContextMark::Claim {
        id: id(98),
        version: 1,
    }];
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::NoSuchContextTarget)
    );
    marked.changes = vec![ClientContextMark::Decision { version: 1 }];
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::Conflict)
    );
    // 9. The evidence: unknown, then another version.
    marked.changes = vec![ClientContextMark::Decision { version: 2 }];
    marked.quote = r(51, 0);
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::NoSuchEvidence)
    );
    marked.evidence = Some(MaterialCitation {
        material_id: MATERIAL,
        version: 1,
    });
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::Conflict)
    );
    // 10. Every content reference needs a positive version.
    marked.evidence = Some(MaterialCitation {
        material_id: MATERIAL,
        version: 2,
    });
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::InvalidContentReference)
    );
    marked.quote = r(51, 1);
    marked.speaker = r(52, 0);
    assert_eq!(
        decide(&state, marked.clone()),
        Err(ClientRelayError::InvalidContentReference)
    );
    let mut conditions = command(C);
    conditions.outcome = ClientReviewOutcome::ConditionallyAccepted {
        conditions: r(54, 0),
    };
    assert_eq!(
        decide(&state, conditions),
        Err(ClientRelayError::InvalidContentReference)
    );
    let mut reason = command(C);
    reason.result_relay = 1;
    reason.replaces = Some(ClientReviewReplaces::Correction {
        review: 1,
        reason: r(53, 0),
    });
    assert_eq!(
        decide(&state, reason),
        Err(ClientRelayError::InvalidContentReference)
    );

    // 11. The next number; the official version from the relay, the topic
    // version from the facts, the marks normalized.
    marked.speaker = r(52, 1);
    let recorded = decide(&state, marked).expect("recorded");
    assert_eq!(
        recorded,
        ClientReviewRecorded {
            review: 2,
            review_id: id(50),
            topic_id: TOPIC,
            topic_version: 9,
            result_relay: 2,
            official_version: 1,
            outcome: ClientReviewOutcome::ChangeRequested,
            quote: r(51, 1),
            speaker: r(52, 1),
            channel: ClientChannel::Call,
            source_time_micros: SAID,
            evidence: Some(MaterialCitation {
                material_id: MATERIAL,
                version: 2,
            }),
            replaces: None,
            changes: Some(vec![ClientContextTarget::Decision {
                id: decision_stream_id(TOPIC),
                version: 2,
            }]),
            recorder: C,
        }
    );
    // The decision's own folding accepts what it decided.
    let mut folded = state.clone();
    evolve(&mut folded, id(1), &R::ClientReviewRecorded(recorded)).expect("folds");
}

#[test]
fn every_member_records_and_dates_are_bounded_by_the_relay_and_the_leeway() {
    let state = base();
    // Related or not, any current member records a response (D4).
    for recorder in [O, B, C] {
        assert!(decide(&state, command(recorder)).is_ok(), "{recorder}");
    }
    // The relay day is allowed, the day before is not.
    let mut on_relay_day = command(C);
    on_relay_day.source_time_micros = SAID;
    assert!(decide(&state, on_relay_day.clone()).is_ok());
    on_relay_day.source_time_micros = SAID - DAY;
    assert_eq!(
        decide(&state, on_relay_day),
        Err(ClientRelayError::ReviewSaidBeforeRelay)
    );
    // Up to one day past the recording time, not a microsecond more.
    let mut late = command(C);
    late.source_time_micros = NOW + DAY;
    assert!(decide(&state, late.clone()).is_ok());
    late.source_time_micros = NOW + DAY + 1;
    assert_eq!(
        decide(&state, late),
        Err(ClientRelayError::SaidAfterRecording)
    );
}

#[test]
fn chains_relays_and_numbers_stay_independent() {
    let mut state = base();
    // A third response to relay 1: the later response of the later response.
    for (review, recorder) in [(2, B), (3, O)] {
        let mut later = command(recorder);
        later.result_relay = 1;
        later.replaces = Some(ClientReviewReplaces::LaterResponse { review: review - 1 });
        let recorded = decide(&state, later).expect("later response");
        assert_eq!(recorded.review, review);
        evolve(
            &mut state,
            id(1000 + u128::from(review)),
            &R::ClientReviewRecorded(recorded),
        )
        .expect("folds");
    }
    // Relay 2 (the same official version) has no response of its own yet.
    assert_eq!(state.current_review_of(2), None);
    let first = decide(&state, command(C)).expect("relay 2");
    assert_eq!(
        (first.review, first.result_relay, first.replaces),
        (4, 2, None)
    );
    // Question, statement, result relay and review numbers count apart.
    assert_eq!(
        (
            state.questions.len(),
            state.statements.len(),
            state.relays.len(),
            state.no_responses.len(),
            state.result_relays.len(),
            state.reviews.len()
        ),
        (1, 1, 0, 0, 3, 3)
    );
    // After re-officialization (relay 3 of official version 2 exists), a
    // past relay of version 1 still takes a response bound to version 1.
    let mut past = command(C);
    past.result_relay = 1;
    past.replaces = Some(ClientReviewReplaces::LaterResponse { review: 3 });
    let recorded = decide(&state, past).expect("past relay");
    assert_eq!(recorded.official_version, 1);
    let mut current = command(C);
    current.result_relay = 3;
    assert_eq!(
        decide(&state, current)
            .expect("current relay")
            .official_version,
        2
    );
}

// ── Client review status ─────────────────────────────────────────────────────

#[test]
fn the_client_review_status_reads_recorded_responses_alone() {
    let review_of = |state: &ClientRelayState, version: u64| {
        state
            .client_review_for(version)
            .map(|record| record.recorded.review)
    };
    // No response: none, whatever the relays and the current version.
    let relays_only = fold(&base_events()[..5]).expect("relays only");
    for version in [1, 2, 3] {
        assert_eq!(review_of(&relays_only, version), None, "{version}");
    }
    assert_eq!(review_of(&ClientRelayState::default(), 1), None);

    let push = |state: &mut ClientRelayState, recorded: ClientReviewRecorded| {
        let n = state.reviews.len() as u128;
        evolve(state, id(2000 + n), &R::ClientReviewRecorded(recorded)).expect("folds");
    };
    let at = |mut recorded: ClientReviewRecorded, said: i64| {
        recorded.source_time_micros = said;
        recorded
    };
    // Version 1: response 1 to relay 1 (said SAID), response 2 to relay 2
    // said a day later: the later said wins.
    let mut state = base();
    push(
        &mut state,
        at(
            reviewed(2, 2, 1, ClientReviewOutcome::NotAccepted, None, B),
            SAID + DAY,
        ),
    );
    assert_eq!(review_of(&state, 1), Some(2));
    assert_eq!(
        state.version_review(1).map(|record| record.recorded.review),
        Some(2)
    );
    // On the same day, the higher number wins.
    let mut same_day = base();
    push(
        &mut same_day,
        reviewed(2, 2, 1, ClientReviewOutcome::NotAccepted, None, B),
    );
    assert_eq!(review_of(&same_day, 1), Some(2));
    // A replaced response is no candidate, even when said later.
    let mut replaced = base();
    push(
        &mut replaced,
        at(
            reviewed(2, 2, 1, ClientReviewOutcome::NotAccepted, None, B),
            SAID + 2 * DAY,
        ),
    );
    push(
        &mut replaced,
        reviewed(
            3,
            2,
            1,
            ClientReviewOutcome::Accepted,
            Some(ClientReviewReplaces::LaterResponse { review: 2 }),
            B,
        ),
    );
    assert_eq!(review_of(&replaced, 1), Some(3));
    // Version 2 current without its own response: the highest past version.
    assert_eq!(review_of(&state, 2), Some(2));
    assert_eq!(state.version_review(2), None);
    // Version 2's own response wins over every past one.
    push(
        &mut state,
        reviewed(3, 3, 2, ClientReviewOutcome::ChangeRequested, None, O),
    );
    assert_eq!(review_of(&state, 2), Some(3));
    // Version 1 keeps its own response.
    assert_eq!(review_of(&state, 1), Some(2));
    // Version 3 current: version 2 is the highest past version with one.
    assert_eq!(review_of(&state, 3), Some(3));
}

#[test]
fn only_a_marked_review_carries_a_cause() {
    assert_eq!(review_context_cause(id(40), &golden_accepted()), None);
    assert_eq!(
        review_context_cause(id(40), &golden_conditional_correction()),
        None
    );
    assert_eq!(
        review_context_cause(id(40), &golden_change_request()),
        Some(review_cause())
    );
    // An unmarked non-acceptance carries none either.
    let unmarked = ClientReviewRecorded {
        changes: None,
        ..golden_change_request()
    };
    assert_eq!(review_context_cause(id(40), &unmarked), None);
}

// ── Other folds ──────────────────────────────────────────────────────────────

#[test]
fn a_review_never_moves_the_decision_official_or_reconsideration_state() {
    for (_, recorded) in golden_events() {
        let event = DomainEvent::ClientRelay(R::ClientReviewRecorded(recorded));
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
            ClientRelayError::NoSuchResultRelay,
            "There is no such result relay in this topic.",
        ),
        (
            ClientRelayError::NoSuchReview,
            "There is no such client response to this relay.",
        ),
        (
            ClientRelayError::NotTheReviewRecorder,
            "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response.",
        ),
        (
            ClientRelayError::ReviewSaidBeforeRelay,
            "The date the client responded cannot be earlier than the day the result was relayed.",
        ),
        (
            ClientRelayError::ContextMarksNotAllowed,
            "Mark what the client's response changes only when the client did not accept or requested changes.",
        ),
        (
            ClientRelayError::NoSuchEvidence,
            "Choose evidence from this topic's materials that every topic member can see.",
        ),
    ] {
        assert_eq!(error.to_string(), text, "{error:?}");
        assert!(!text.contains("00000000-"));
    }
}
