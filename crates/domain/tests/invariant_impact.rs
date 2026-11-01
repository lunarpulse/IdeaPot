// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{notification_decision, notification_topic, NotificationDecision, TopicAccessFacts},
    alignment::{
        self, AlignmentError, AlignmentOutcome, AlignmentRecorded, AlignmentState,
        InvalidateAlignment,
    },
    artifact::{self, LinkArtifactToTopic, RecordArtifactImpact, ReimportArtifact},
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    topic::ContentRef,
    DomainError, DomainEvent,
};
use ideapot_kernel::{canonical::Hash, Uuid};
use std::collections::BTreeSet;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::InvariantRevised,
        target: ChangeTarget::Invariant { id: id(2) },
        event_id: id(9),
    }
}
fn link() -> LinkArtifactToTopic {
    LinkArtifactToTopic {
        artifact_id: id(3),
        artifact_version: 1,
        topic_id: id(1),
        invariant_ids: vec![id(2)],
        linked_by: id(8),
    }
}
fn impact() -> RecordArtifactImpact {
    RecordArtifactImpact {
        artifact_id: id(3),
        artifact_version: 1,
        topic_id: id(1),
        invariant_id: id(2),
        cause: cause(),
    }
}
fn imported() -> artifact::ArtifactState {
    let mut state = artifact::initial_state();
    let mut event = ideapot_domain::reference_artifact_imported();
    event.artifact_id = id(3);
    artifact::evolve(&mut state, &DomainEvent::ArtifactImported(event));
    state
}
fn fold(state: &mut artifact::ArtifactState, events: &[DomainEvent]) {
    for event in events {
        artifact::evolve(state, event);
    }
}

#[test]
fn context_causes_accept_only_their_exact_target_and_material_fields() {
    let kinds = [
        ChangeCauseKind::MaterialRevised,
        ChangeCauseKind::MaterialWithdrawn,
        ChangeCauseKind::MaterialAccessLost,
        ChangeCauseKind::ClaimCorrected,
        ChangeCauseKind::InvariantRevised,
    ];
    for kind in kinds {
        for target in [
            ChangeTarget::Material { id: id(2) },
            ChangeTarget::Claim { id: id(2) },
            ChangeTarget::Invariant { id: id(2) },
        ] {
            let c = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            let material = matches!(
                kind,
                ChangeCauseKind::MaterialRevised
                    | ChangeCauseKind::MaterialWithdrawn
                    | ChangeCauseKind::MaterialAccessLost
            ) && matches!(target, ChangeTarget::Material { .. });
            let nonmaterial = matches!(
                (kind, target),
                (ChangeCauseKind::ClaimCorrected, ChangeTarget::Claim { .. })
                    | (
                        ChangeCauseKind::InvariantRevised,
                        ChangeTarget::Invariant { .. }
                    )
            );
            assert_eq!(valid_context_change(None, None, Some(&c)), nonmaterial);
            assert_eq!(
                valid_context_change(Some(id(2)), Some(2), Some(&c)),
                material
            );
            assert!(!valid_context_change(Some(id(2)), None, Some(&c)));
            assert!(!valid_context_change(None, Some(2), Some(&c)));
            assert!(!valid_context_change(Some(id(99)), Some(2), Some(&c)));
            assert_eq!(
                valid_context_change(Some(id(2)), Some(1), Some(&c)),
                material && kind != ChangeCauseKind::MaterialRevised
            );
            assert!(!valid_context_change(Some(id(2)), Some(0), Some(&c)));
        }
    }
    assert!(valid_context_change(Some(id(2)), Some(2), None));
    assert!(!valid_context_change(Some(id(2)), Some(1), None));
}

#[test]
fn invariant_invalidation_uses_exactly_the_revision_topic_version() -> Result<(), AlignmentError> {
    let mut state = AlignmentState::default();
    alignment::evolve(
        &mut state,
        &DomainEvent::AlignmentRecorded(AlignmentRecorded {
            schema_version: 1,
            alignment_id: id(11),
            topic_id: id(1),
            member: id(8),
            topic_version: 7,
            answers: vec![],
            reason: ContentRef {
                content_id: id(12),
                version: 1,
            },
            outcome: AlignmentOutcome::Aligned,
            personal: None,
        }),
    );
    let command = InvalidateAlignment {
        alignment_id: id(11),
        topic_id: id(1),
        member: id(8),
        topic_version: 8,
        material_id: None,
        material_version: None,
        cause: Some(cause()),
    };
    assert_eq!(
        alignment::decide_invalidate_alignment(
            &state,
            InvalidateAlignment {
                topic_version: 9,
                ..command.clone()
            }
        ),
        Err(AlignmentError::InvalidVersion)
    );
    let event = alignment::decide_invalidate_alignment(&state, command.clone())?;
    assert_eq!(event.topic_version, 8);
    assert_eq!(event.cause, Some(cause()));
    alignment::evolve(&mut state, &DomainEvent::AlignmentInvalidated(event));
    assert_eq!(
        alignment::decide_invalidate_alignment(&state, command),
        Err(AlignmentError::AlreadyInvalidated)
    );
    Ok(())
}

#[test]
fn links_are_additive_version_specific_and_multi_topic() -> Result<(), DomainError> {
    let mut state = imported();
    assert!(artifact::decide_link_to_topic(&artifact::initial_state(), link()).is_err());
    for command in [
        LinkArtifactToTopic {
            artifact_id: id(99),
            ..link()
        },
        LinkArtifactToTopic {
            artifact_version: 0,
            ..link()
        },
        LinkArtifactToTopic {
            artifact_version: 2,
            ..link()
        },
        LinkArtifactToTopic {
            invariant_ids: vec![],
            ..link()
        },
        LinkArtifactToTopic {
            invariant_ids: vec![id(2), id(2)],
            ..link()
        },
    ] {
        assert!(artifact::decide_link_to_topic(&state, command).is_err());
    }
    let events = artifact::decide_link_to_topic(&state, link())?;
    fold(&mut state, &events);
    assert!(artifact::decide_link_to_topic(&state, link())?.is_empty());
    let events = artifact::decide_link_to_topic(
        &state,
        LinkArtifactToTopic {
            invariant_ids: vec![id(2), id(4)],
            ..link()
        },
    )?;
    assert!(
        matches!(&events[..], [DomainEvent::ArtifactLinkedToTopic(e)] if e.invariant_ids == vec![id(4)])
    );
    fold(&mut state, &events);
    let events = artifact::decide_link_to_topic(
        &state,
        LinkArtifactToTopic {
            topic_id: id(20),
            invariant_ids: vec![id(21)],
            ..link()
        },
    )?;
    fold(&mut state, &events);
    assert_eq!(state.links.len(), 3);
    assert_eq!(state.version, 4);
    assert_eq!(state.current_version_number, 1);
    Ok(())
}

#[test]
fn impacts_require_a_prior_matching_link_and_revision_and_are_idempotent() -> Result<(), DomainError>
{
    let mut state = imported();
    assert!(artifact::decide_record_impact(&state, impact()).is_err());
    let events = artifact::decide_link_to_topic(&state, link())?;
    fold(&mut state, &events);
    for command in [
        RecordArtifactImpact {
            artifact_id: id(99),
            ..impact()
        },
        RecordArtifactImpact {
            artifact_version: 0,
            ..impact()
        },
        RecordArtifactImpact {
            artifact_version: 2,
            ..impact()
        },
        RecordArtifactImpact {
            topic_id: id(99),
            ..impact()
        },
        RecordArtifactImpact {
            invariant_id: id(99),
            ..impact()
        },
        RecordArtifactImpact {
            cause: ChangeCause {
                kind: ChangeCauseKind::ClaimCorrected,
                target: ChangeTarget::Claim { id: id(2) },
                ..cause()
            },
            ..impact()
        },
        RecordArtifactImpact {
            cause: ChangeCause {
                target: ChangeTarget::Material { id: id(2) },
                ..cause()
            },
            ..impact()
        },
    ] {
        assert!(artifact::decide_record_impact(&state, command).is_err());
    }
    let original = state.clone();
    let events = artifact::decide_record_impact(&state, impact())?;
    fold(&mut state, &events);
    assert_eq!(state.version, original.version + 1);
    assert_eq!(
        state.current_version_number,
        original.current_version_number
    );
    assert_eq!(state.content_hash, original.content_hash);
    assert_eq!(state.span_anchors, original.span_anchors);
    assert!(artifact::decide_record_impact(&state, impact())?.is_empty());
    assert_eq!(
        artifact::decide_record_impact(
            &state,
            RecordArtifactImpact {
                cause: ChangeCause {
                    event_id: id(10),
                    ..cause()
                },
                ..impact()
            }
        )?
        .len(),
        1
    );
    Ok(())
}

#[test]
fn new_business_version_does_not_inherit_links_or_impacts() -> Result<(), DomainError> {
    let mut state = imported();
    let events = artifact::decide_link_to_topic(&state, link())?;
    fold(&mut state, &events);
    let events = artifact::decide_record_impact(&state, impact())?;
    fold(&mut state, &events);
    let mut source_ref = ideapot_domain::reference_artifact_imported().source_ref;
    source_ref.content_hash = Hash::from_bytes([0x42; 32]);
    let events = artifact::decide_reimport(
        &state,
        ReimportArtifact {
            stream_id: id(3),
            command_id: id(30),
            artifact_id: id(3),
            markdown_body: "# Updated".into(),
            metadata: Default::default(),
            source_ref,
        },
    )?;
    fold(&mut state, &events);
    assert_eq!(state.version, 4);
    assert_eq!(state.current_version_number, 2);
    assert_eq!(state.impacts.len(), 1);
    assert!(artifact::decide_record_impact(&state, impact()).is_err());
    assert!(artifact::decide_record_impact(
        &state,
        RecordArtifactImpact {
            artifact_version: 2,
            ..impact()
        }
    )
    .is_err());
    let events = artifact::decide_link_to_topic(
        &state,
        LinkArtifactToTopic {
            artifact_version: 2,
            ..link()
        },
    )?;
    fold(&mut state, &events);
    assert_eq!(
        artifact::decide_record_impact(
            &state,
            RecordArtifactImpact {
                artifact_version: 2,
                ..impact()
            }
        )?
        .len(),
        1
    );
    Ok(())
}

#[test]
fn artifact_notifications_are_content_free_topic_member_hints() -> Result<(), DomainError> {
    let mut state = imported();
    let mut events = artifact::decide_link_to_topic(&state, link())?;
    fold(&mut state, &events);
    events.extend(artifact::decide_record_impact(&state, impact())?);
    let topic = TopicAccessFacts {
        topic_id: id(1),
        members: BTreeSet::from([id(8)]),
        related: BTreeSet::new(),
        version: 7,
    };
    let other = TopicAccessFacts {
        topic_id: id(99),
        ..topic.clone()
    };
    for event in events {
        assert_eq!(notification_topic(&event), Some(id(1)));
        assert_eq!(
            notification_decision(id(8), &event, &topic, &[], &[], None),
            NotificationDecision::Topic
        );
        assert_eq!(
            notification_decision(id(9), &event, &topic, &[], &[], None),
            NotificationDecision::None
        );
        assert_eq!(
            notification_decision(id(8), &event, &other, &[], &[], None),
            NotificationDecision::None
        );
    }
    Ok(())
}
