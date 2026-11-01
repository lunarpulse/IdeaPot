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
                personal: None,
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

#[test]
fn alignment_recorded_with_private_key_questions_replays_static_canonical_golden() {
    let event = DomainEvent::AlignmentRecorded(AlignmentRecorded {
        schema_version: 1,
        alignment_id: id(8),
        topic_id: id(1),
        member: id(2),
        topic_version: 7,
        answers: vec![KeyQuestionAnswer {
            question_id: id(5),
            answer: Some(r(9, 1)),
            meaning_unclear: false,
        }],
        reason: r(11, 1),
        outcome: AlignmentOutcome::Aligned,
        personal: Some(PersonalKeyQuestions {
            session_id: id(20),
            set_id: id(21),
            answers: vec![
                PersonalKeyQuestionAnswer {
                    question_id: id(22),
                    question: r(23, 1),
                    answer: Some(r(24, 1)),
                    misunderstandings: vec![
                        MarkedMisunderstanding {
                            misunderstanding: r(25, 1),
                            mark: MisunderstandingMark::Understood,
                        },
                        MarkedMisunderstanding {
                            misunderstanding: r(26, 1),
                            mark: MisunderstandingMark::Disagree,
                        },
                    ],
                },
                PersonalKeyQuestionAnswer {
                    question_id: id(27),
                    question: r(28, 1),
                    answer: None,
                    misunderstandings: vec![MarkedMisunderstanding {
                        misunderstanding: r(29, 1),
                        mark: MisunderstandingMark::Unmarked,
                    }],
                },
            ],
        }),
    });
    assert_eq!(
        encode_hex(&event),
        include_str!("golden/understanding_alignment_recorded_personal.canonical.hex").trim(),
        "canonical golden mismatch for understanding_alignment_recorded_personal"
    );
}

#[test]
fn misunderstanding_mark_tags_are_frozen_and_absent_personal_changes_nothing() {
    for (mark, tag) in [
        (MisunderstandingMark::Unmarked, "Unmarked"),
        (MisunderstandingMark::Understood, "Understood"),
        (MisunderstandingMark::Disagree, "Disagree"),
    ] {
        let mut expected = String::from("0165");
        expected.push_str(&format!("{:016x}", tag.len()));
        expected.extend(tag.bytes().map(|b| format!("{b:02x}")));
        assert_eq!(encode_hex(&mark), expected);
    }
    // A record without a private set encodes exactly as it did before 4.9:
    // `None` omits the key, so the ledger bytes and hashes cannot move.
    let mut with_none = AlignmentRecorded {
        schema_version: 1,
        alignment_id: id(8),
        topic_id: id(1),
        member: id(2),
        topic_version: 7,
        answers: vec![],
        reason: r(11, 1),
        outcome: AlignmentOutcome::Held,
        personal: None,
    };
    let without = encode_hex(&with_none);
    assert!(!without.contains(
        &"personal"
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    ));
    with_none.personal = Some(PersonalKeyQuestions {
        session_id: id(20),
        set_id: id(21),
        answers: vec![],
    });
    assert_ne!(encode_hex(&with_none), without);
}
