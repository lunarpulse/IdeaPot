// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{alignment::*, canonicalize, stance::*, topic::*, DomainEvent};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}

fn encode_hex<T: ideapot_kernel::canonical::CanonicalEncode>(value: &T) -> String {
    canonicalize(value)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn understanding_events_replay_static_canonical_goldens() {
    let cases = [
        (
            "understanding_topic_key_question_posed",
            DomainEvent::TopicKeyQuestionPosed(TopicKeyQuestionPosed {
                schema_version: 1,
                topic_id: id(1),
                question_id: id(5),
                question: r(6, 1),
                posed_by: id(2),
            }),
            include_str!("golden/understanding_topic_key_question_posed.canonical.hex"),
        ),
        (
            "understanding_alignment_recorded",
            DomainEvent::AlignmentRecorded(AlignmentRecorded {
                schema_version: 1,
                alignment_id: id(8),
                topic_id: id(1),
                member: id(2),
                topic_version: 7,
                answers: vec![
                    KeyQuestionAnswer {
                        question_id: id(5),
                        answer: Some(r(9, 1)),
                        meaning_unclear: false,
                    },
                    KeyQuestionAnswer {
                        question_id: id(10),
                        answer: None,
                        meaning_unclear: true,
                    },
                ],
                reason: r(11, 1),
                outcome: AlignmentOutcome::Held,
            }),
            include_str!("golden/understanding_alignment_recorded.canonical.hex"),
        ),
        (
            "understanding_stance_recorded",
            DomainEvent::StanceRecorded(StanceRecorded {
                schema_version: 1,
                stance_id: id(12),
                topic_id: id(1),
                member: id(2),
                topic_version: 7,
                position: StancePosition::Oppose,
                reason: r(13, 1),
                audience: StanceAudience::TopicMembers,
            }),
            include_str!("golden/understanding_stance_recorded.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        let actual = encode_hex(&event);
        assert_eq!(
            actual,
            expected.trim(),
            "canonical golden mismatch for {name}"
        );
    }
}

#[test]
fn understanding_enum_tags_are_frozen() {
    for (actual, expected) in [
        (
            encode_hex(&AlignmentOutcome::Aligned),
            "01650000000000000007416c69676e6564",
        ),
        (
            encode_hex(&AlignmentOutcome::Held),
            "0165000000000000000448656c64",
        ),
        (
            encode_hex(&StancePosition::Support),
            "01650000000000000007537570706f7274",
        ),
        (
            encode_hex(&StancePosition::Oppose),
            "016500000000000000064f70706f7365",
        ),
        (
            encode_hex(&StancePosition::Undecided),
            "01650000000000000009556e64656369646564",
        ),
        (
            encode_hex(&StanceAudience::TopicMembers),
            "0165000000000000000c546f7069634d656d62657273",
        ),
        (
            encode_hex(&StanceAudience::Holder),
            "01650000000000000006486f6c646572",
        ),
    ] {
        assert_eq!(actual, expected);
    }
}
