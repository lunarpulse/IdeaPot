// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Additive goldens for decision premises and the `PremiseChanged` carriers.
//! Events without premises keep their existing golden bytes (agreement_golden).
use ideapot_domain::{
    agreement::{decision_stream_id, DecisionProposed, DecisionRevised},
    alignment::AlignmentInvalidated,
    canonicalize,
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    topic::{ContentRef, TopicContextAdvanced},
    DomainEvent,
};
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
fn proposed(premises: Option<Vec<Uuid>>) -> DecisionProposed {
    DecisionProposed {
        schema_version: 1,
        decision_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        wording: r(3, 1),
        conditions: Some(r(4, 2)),
        uncertainty: None,
        proposed_by: id(5),
        premises,
    }
}
fn revised(premises: Option<Vec<Uuid>>) -> DecisionRevised {
    DecisionRevised {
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
        premises,
    }
}
fn premise_cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::PremiseChanged,
        target: ChangeTarget::Decision {
            id: decision_stream_id(id(1)),
        },
        event_id: id(9),
    }
}

#[test]
fn premise_events_have_additive_static_goldens() {
    let cases = [
        (
            "agreement_decision_proposed_premises",
            DomainEvent::DecisionProposed(proposed(Some(vec![id(13), id(14)]))),
            include_str!("golden/agreement_decision_proposed_premises.canonical.hex"),
        ),
        (
            "agreement_decision_revised_premises",
            DomainEvent::DecisionRevised(revised(Some(vec![id(14), id(15)]))),
            include_str!("golden/agreement_decision_revised_premises.canonical.hex"),
        ),
        (
            "premise_changed_topic",
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(1),
                material_id: None,
                material_version: None,
                cause: Some(premise_cause()),
                advanced_by: id(8),
            }),
            include_str!("golden/premise_changed_topic.canonical.hex"),
        ),
        (
            "premise_changed_alignment",
            DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
                schema_version: 1,
                alignment_id: id(11),
                topic_id: id(1),
                member: id(8),
                topic_version: 4,
                material_id: None,
                material_version: None,
                cause: Some(premise_cause()),
            }),
            include_str!("golden/premise_changed_alignment.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        assert_eq!(
            encode_hex(&event),
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
}

#[test]
fn absent_premises_keep_the_existing_decision_goldens() {
    assert_eq!(
        encode_hex(&DomainEvent::DecisionProposed(proposed(None))),
        include_str!("golden/agreement_decision_proposed.canonical.hex").trim()
    );
    assert_eq!(
        encode_hex(&DomainEvent::DecisionRevised(revised(None))),
        include_str!("golden/agreement_decision_revised.canonical.hex").trim()
    );
}

#[test]
fn premise_canonical_keys_sit_in_name_order() {
    let premises = Some(vec![id(13)]);
    let proposal = canonicalize(&proposed(premises.clone()));
    let keys = |bytes: &[u8], names: &[&str]| -> Vec<usize> {
        names
            .iter()
            .map(|name| {
                bytes
                    .windows(name.len())
                    .position(|window| window == name.as_bytes())
                    .unwrap_or(usize::MAX)
            })
            .collect()
    };
    let order = keys(
        proposal.as_bytes(),
        &[
            "conditions",
            "decision_id",
            "premises",
            "proposed_by",
            "schema_version",
        ],
    );
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    let mut revision = revised(premises);
    revision.conditions = Some(r(4, 2));
    let revision = canonicalize(&revision);
    let order = keys(
        revision.as_bytes(),
        &[
            "conditions",
            "decision_id",
            "premises",
            "reason",
            "revised_by",
        ],
    );
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
}

#[test]
fn premise_serde_is_additive_and_cause_variants_are_externally_tagged(
) -> Result<(), serde_json::Error> {
    let without = serde_json::to_string(&proposed(None))?;
    assert!(!without.contains("premises"));
    let decoded: DecisionProposed = serde_json::from_str(&without)?;
    assert_eq!(decoded, proposed(None));
    assert_eq!(serde_json::to_string(&decoded)?, without);

    let with = serde_json::to_string(&revised(Some(vec![id(14), id(15)])))?;
    assert!(with.contains(&format!(r#""premises":["{}","{}"]"#, id(14), id(15))));
    let decoded: DecisionRevised = serde_json::from_str(&with)?;
    assert_eq!(decoded.premises, Some(vec![id(14), id(15)]));
    let old: DecisionRevised = serde_json::from_str(&serde_json::to_string(&revised(None))?)?;
    assert_eq!(old.premises, None);

    assert_eq!(
        serde_json::to_string(&ChangeCauseKind::PremiseChanged)?,
        r#""PremiseChanged""#
    );
    assert_eq!(
        serde_json::to_string(&ChangeTarget::Decision { id: id(2) })?,
        format!(r#"{{"Decision":{{"id":"{}"}}}}"#, id(2))
    );
    let cause = premise_cause();
    let round: ChangeCause = serde_json::from_str(&serde_json::to_string(&cause)?)?;
    assert_eq!(round, cause);
    Ok(())
}

#[test]
fn premise_cause_tags_are_frozen() {
    assert_eq!(
        encode_hex(&ChangeCauseKind::PremiseChanged),
        "0165000000000000000e5072656d6973654368616e676564"
    );
}
