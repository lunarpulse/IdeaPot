// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    canonicalize,
    execution::{
        ExecutionCompleted, ExecutionEvent, ExecutionJudgment, ExecutionJudgmentHeld,
        ExecutionJudgmentStated, ExecutionProgressRecorded, ExecutionRegistered, HeldStatement,
        Reversibility,
    },
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn encode_hex(event: &impl CanonicalEncode) -> String {
    let mut encoder = CanonicalEncoder::new();
    event.encode(&mut encoder);
    encoder
        .finish()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn content(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn stated(conditions: Option<ContentRef>) -> ExecutionEvent {
    ExecutionEvent::ExecutionJudgmentStated(ExecutionJudgmentStated {
        execution_id: id(21),
        topic_id: id(2),
        topic_version: 9,
        round: 1,
        judge: id(3),
        judgment: ExecutionJudgment::Restrict,
        reason: content(11),
        conditions,
        review_condition: content(13),
    })
}

fn every_event() -> Vec<(&'static str, ExecutionEvent, &'static str)> {
    vec![
        (
            "execution_registered",
            ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
                execution_id: id(21),
                number: 1,
                topic_id: id(2),
                topic_version: 9,
                registered_by: id(3),
                name: content(7),
                description: content(8),
                assignee: id(22),
                official_version: 1,
                official_event_id: id(23),
                reversibility: Reversibility::Unclassified,
            }),
            include_str!("golden/execution_registered.canonical.hex"),
        ),
        (
            "execution_progress_recorded",
            ExecutionEvent::ExecutionProgressRecorded(ExecutionProgressRecorded {
                execution_id: id(21),
                topic_id: id(2),
                recorded_by: id(22),
                note: content(9),
            }),
            include_str!("golden/execution_progress_recorded.canonical.hex"),
        ),
        (
            "execution_completed",
            ExecutionEvent::ExecutionCompleted(ExecutionCompleted {
                execution_id: id(21),
                topic_id: id(2),
                completed_by: id(22),
                note: content(10),
            }),
            include_str!("golden/execution_completed.canonical.hex"),
        ),
        (
            "execution_judgment_stated",
            stated(Some(content(12))),
            include_str!("golden/execution_judgment_stated.canonical.hex"),
        ),
        (
            "execution_judgment_held",
            ExecutionEvent::ExecutionJudgmentHeld(ExecutionJudgmentHeld {
                execution_id: id(21),
                topic_id: id(2),
                topic_version: 9,
                round: 1,
                judgment: ExecutionJudgment::Restrict,
                statements: vec![
                    HeldStatement {
                        judge: id(3),
                        statement_id: id(24),
                    },
                    HeldStatement {
                        judge: id(22),
                        statement_id: id(25),
                    },
                ],
            }),
            include_str!("golden/execution_judgment_held.canonical.hex"),
        ),
    ]
}

#[test]
fn every_execution_event_replays_a_static_canonical_golden() {
    for (name, event, expected) in every_event() {
        assert_eq!(
            encode_hex(&event),
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
}

#[test]
fn a_statement_without_conditions_encodes_differently_from_one_with_conditions() {
    assert_ne!(
        encode_hex(&stated(None)),
        encode_hex(&stated(Some(content(12))))
    );
}

#[test]
fn the_domain_event_nests_the_execution_event_under_its_own_key() {
    for (name, event, _) in every_event() {
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("Execution", &event);
        encoder.finish_map();
        assert_eq!(
            canonicalize(&DomainEvent::Execution(event)),
            encoder.finish(),
            "nested canonical shape for {name}"
        );
    }
}

#[test]
fn execution_enum_tags_are_frozen() {
    for (actual, expected) in [
        (
            encode_hex(&Reversibility::Reversible),
            "0165000000000000000a52657665727369626c65",
        ),
        (
            encode_hex(&Reversibility::Irreversible),
            "0165000000000000000c497272657665727369626c65",
        ),
        (
            encode_hex(&Reversibility::Unclassified),
            "0165000000000000000c556e636c6173736966696564",
        ),
        (
            encode_hex(&ExecutionJudgment::Maintain),
            "016500000000000000084d61696e7461696e",
        ),
        (
            encode_hex(&ExecutionJudgment::Restrict),
            "016500000000000000085265737472696374",
        ),
        (
            encode_hex(&ExecutionJudgment::Stop),
            "0165000000000000000453746f70",
        ),
        (
            encode_hex(&ExecutionJudgment::Resume),
            "01650000000000000006526573756d65",
        ),
    ] {
        assert_eq!(actual, expected);
    }
}
