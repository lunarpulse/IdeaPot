// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    alignment::AlignmentInvalidated,
    canonicalize,
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    claim::{
        MaterialCitation, ObjectionPositionMaintained, ObjectionRaised, ObjectionResolved,
        ObjectionStatus,
    },
    topic::{ContentRef, TopicContextAdvanced},
    DomainEvent,
};
use ideapot_kernel::Uuid;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

#[test]
fn objection_events_and_claim_correction_reactions_have_additive_static_goldens() {
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClaimCorrected,
        target: ChangeTarget::Claim { id: id(2) },
        event_id: id(9),
    };
    let cases = [
        (
            DomainEvent::ObjectionRaised(ObjectionRaised {
                schema_version: 1,
                objection_id: id(6),
                topic_id: id(1),
                claim_id: id(2),
                claim_version: 3,
                cited_evidence: Some(MaterialCitation {
                    material_id: id(4),
                    version: 2,
                }),
                reason: r(7),
                raised_by: id(5),
            }),
            include_str!("golden/objection_raised.canonical.hex"),
        ),
        (
            DomainEvent::ObjectionPositionMaintained(ObjectionPositionMaintained {
                schema_version: 1,
                objection_id: id(6),
                topic_id: id(1),
                claim_id: id(2),
                member: id(8),
                known_reason: Some(r(10)),
            }),
            include_str!("golden/objection_position_maintained.canonical.hex"),
        ),
        (
            DomainEvent::ObjectionResolved(ObjectionResolved {
                schema_version: 1,
                objection_id: id(6),
                topic_id: id(1),
                claim_id: id(2),
                status: ObjectionStatus::Accepted,
                resolved_by: id(8),
                known_reason: None,
                review_event_id: Some(id(9)),
            }),
            include_str!("golden/objection_resolved.canonical.hex"),
        ),
        (
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(1),
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: id(8),
            }),
            include_str!("golden/claim_corrected_topic.canonical.hex"),
        ),
        (
            DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
                schema_version: 1,
                alignment_id: id(11),
                topic_id: id(1),
                member: id(8),
                topic_version: 4,
                material_id: None,
                material_version: None,
                cause: Some(cause),
            }),
            include_str!("golden/claim_corrected_alignment.canonical.hex"),
        ),
    ];
    for (event, expected) in cases {
        let hex: String = canonicalize(&event)
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, expected.trim());
    }
}
