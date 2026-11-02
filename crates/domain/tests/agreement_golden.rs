// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{agreement::*, canonicalize, topic::ContentRef, DomainEvent};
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
fn agreement_events_replay_static_canonical_goldens() {
    let cases = [
        (
            "agreement_decision_proposed",
            DomainEvent::DecisionProposed(DecisionProposed {
                schema_version: 1,
                decision_id: id(2),
                topic_id: id(1),
                topic_version: 7,
                wording: r(3, 1),
                conditions: Some(r(4, 2)),
                uncertainty: None,
                proposed_by: id(5),
                premises: None,
            }),
            include_str!("golden/agreement_decision_proposed.canonical.hex"),
        ),
        (
            "agreement_decision_revised",
            DomainEvent::DecisionRevised(DecisionRevised {
                schema_version: 1,
                decision_id: id(2),
                topic_id: id(1),
                topic_version: 8,
                wording_version: 2,
                wording: r(6, 1),
                conditions: None,
                uncertainty: Some(r(7, 1)),
                reason: r(8, 1),
                revised_by: id(5),
                premises: None,
            }),
            include_str!("golden/agreement_decision_revised.canonical.hex"),
        ),
        (
            "agreement_decision_statement_recorded",
            DomainEvent::DecisionStatementRecorded(DecisionStatementRecorded {
                schema_version: 1,
                statement_id: id(9),
                decision_id: id(2),
                topic_id: id(1),
                member: id(5),
                wording_version: 2,
                topic_version: 8,
                position: DecisionPosition::Dissent,
                reason: r(10, 1),
                audience: StatementAudience::RelatedMembers,
            }),
            include_str!("golden/agreement_decision_statement_recorded.canonical.hex"),
        ),
        (
            "agreement_decision_officialized",
            DomainEvent::DecisionOfficialized(DecisionOfficialized {
                schema_version: 1,
                official_version: 1,
                decision_id: id(2),
                topic_id: id(1),
                wording_version: 2,
                topic_version: 8,
                wording: r(6, 1),
                conditions: Some(r(4, 2)),
                uncertainty: None,
                agreements: vec![
                    OfficialAgreement {
                        member: id(5),
                        statement_id: id(9),
                    },
                    OfficialAgreement {
                        member: id(11),
                        statement_id: id(12),
                    },
                ],
                officialized_by: id(11),
            }),
            include_str!("golden/agreement_decision_officialized.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        let actual = encode_hex(&event);
        regen_or_assert(&format!("{name}.canonical.hex"), &actual, expected);
    }
}

fn regen_or_assert(file: &str, actual: &str, expected: &str) {
    assert_eq!(
        actual,
        expected.trim(),
        "canonical golden mismatch for {file}"
    );
}

#[test]
fn agreement_enum_tags_are_frozen() {
    for (actual, expected) in [
        (
            encode_hex(&DecisionPosition::Agree),
            "016500000000000000054167726565",
        ),
        (
            encode_hex(&DecisionPosition::Dissent),
            "0165000000000000000744697373656e74",
        ),
        (
            encode_hex(&DecisionPosition::Hold),
            "01650000000000000004486f6c64",
        ),
        (
            encode_hex(&StatementAudience::Holder),
            "01650000000000000006486f6c646572",
        ),
        (
            encode_hex(&StatementAudience::RelatedMembers),
            "0165000000000000000e52656c617465644d656d62657273",
        ),
    ] {
        assert_eq!(actual, expected);
    }
}
