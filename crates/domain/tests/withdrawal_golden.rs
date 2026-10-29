// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    alignment::AlignmentInvalidated, canonicalize, cause::*, source::*, topic::*, DomainEvent,
};
use ideapot_kernel::Uuid;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn reason() -> ContentRef {
    ContentRef {
        content_id: id(7),
        version: 1,
    }
}
#[test]
fn withdrawal_access_loss_and_caused_context_have_stable_bytes() {
    let cause = ChangeCause {
        kind: ChangeCauseKind::MaterialWithdrawn,
        target: ChangeTarget::Material { id: id(2) },
        event_id: id(9),
    };
    let fixtures = [
        (
            DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                schema_version: 1,
                material_id: id(2),
                topic_id: id(1),
                withdrawn_by: id(5),
                reason: reason(),
            }),
            include_str!("golden/material_withdrawn.canonical.hex"),
        ),
        (
            DomainEvent::MaterialAccessLost(MaterialAccessLost {
                schema_version: 1,
                material_id: id(2),
                topic_id: id(1),
                reported_by: id(6),
                reason: reason(),
            }),
            include_str!("golden/material_access_lost.canonical.hex"),
        ),
        (
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(1),
                advanced_by: id(5),
                material_id: Some(id(2)),
                material_version: Some(1),
                cause: Some(cause.clone()),
            }),
            include_str!("golden/topic_context_withdrawn.canonical.hex"),
        ),
        (
            DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
                schema_version: 1,
                alignment_id: id(8),
                topic_id: id(1),
                member: id(6),
                topic_version: 4,
                material_id: Some(id(2)),
                material_version: Some(1),
                cause: Some(cause),
            }),
            include_str!("golden/alignment_withdrawn.canonical.hex"),
        ),
    ];
    for (event, golden) in fixtures {
        let actual: String = canonicalize(&event)
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(actual, golden.trim());
    }
}
#[test]
fn old_context_json_decodes_without_cause_and_optional_fields_can_be_absent(
) -> Result<(), serde_json::Error> {
    let old = format!(
        r#"{{"schema_version":1,"topic_id":"{}","advanced_by":"{}","material_id":"{}","material_version":2}}"#,
        id(1),
        id(5),
        id(2)
    );
    let event: TopicContextAdvanced = serde_json::from_str(&old)?;
    assert_eq!(event.material_id, Some(id(2)));
    assert_eq!(event.material_version, Some(2));
    assert_eq!(event.cause, None);
    let minimal = format!(
        r#"{{"schema_version":1,"topic_id":"{}","advanced_by":"{}"}}"#,
        id(1),
        id(5)
    );
    let event: TopicContextAdvanced = serde_json::from_str(&minimal)?;
    assert_eq!(event.material_id, None);
    assert_eq!(event.material_version, None);
    assert_eq!(serde_json::to_string(&event)?, minimal);
    let old = format!(
        r#"{{"schema_version":1,"alignment_id":"{}","topic_id":"{}","member":"{}","topic_version":4,"material_id":"{}","material_version":2}}"#,
        id(8),
        id(1),
        id(6),
        id(2)
    );
    let event: AlignmentInvalidated = serde_json::from_str(&old)?;
    assert_eq!(event.cause, None);
    assert_eq!(event.material_version, Some(2));
    Ok(())
}
