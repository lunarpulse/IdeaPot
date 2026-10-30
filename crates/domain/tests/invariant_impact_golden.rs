// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    alignment::AlignmentInvalidated,
    canonicalize,
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    ArtifactImpactRecorded, ArtifactLinkedToTopic, DomainEvent,
};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn invariant_revision_reactions_have_additive_static_goldens() {
    let cause = ChangeCause {
        kind: ChangeCauseKind::InvariantRevised,
        target: ChangeTarget::Invariant { id: id(2) },
        event_id: id(9),
    };
    let cases = [
        (
            DomainEvent::ArtifactLinkedToTopic(ArtifactLinkedToTopic {
                artifact_id: id(3),
                artifact_version: 1,
                topic_id: id(1),
                invariant_ids: vec![id(2), id(4)],
                linked_by: id(8),
            }),
            include_str!("golden/artifact_linked_to_topic.canonical.hex"),
        ),
        (
            DomainEvent::ArtifactImpactRecorded(ArtifactImpactRecorded {
                artifact_id: id(3),
                artifact_version: 1,
                topic_id: id(1),
                invariant_id: id(2),
                cause: cause.clone(),
            }),
            include_str!("golden/artifact_impact_recorded.canonical.hex"),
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
            include_str!("golden/invariant_revised_alignment.canonical.hex"),
        ),
    ];
    for (event, expected) in cases {
        let hex: String = canonicalize(&event)
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hex, expected.trim());
    }
}
