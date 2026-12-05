// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{notification_decision, notification_topic, NotificationDecision, TopicAccessFacts},
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    claim::*,
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn reference(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}
fn claim() -> ClaimState {
    ClaimState {
        claim: Some(ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id: id(2),
            topic_id: id(1),
            body: reference(3),
            form: ContributionForm::Claim,
            state: EpistemicState::Uncertainty,
            evidence: vec![MaterialCitation {
                material_id: id(4),
                version: 2,
            }],
            condition: None,
            scope: None,
            review_result: None,
            contributor: id(5),
            interprets: None,
        }),
        relations: vec![],
    }
}
fn raised() -> ObjectionRaised {
    ObjectionRaised {
        schema_version: 1,
        objection_id: id(6),
        topic_id: id(1),
        claim_id: id(2),
        claim_version: 1,
        cited_evidence: Some(MaterialCitation {
            material_id: id(4),
            version: 2,
        }),
        reason: reference(7),
        raised_by: id(5),
    }
}
fn reviewing() -> ObjectionState {
    let mut state = ObjectionState::default();
    evolve_objection(&mut state, &DomainEvent::ObjectionRaised(raised()));
    state
}
fn resolution(status: ObjectionStatus) -> ObjectionResolved {
    ObjectionResolved {
        schema_version: 1,
        objection_id: id(6),
        topic_id: id(1),
        claim_id: id(2),
        status,
        resolved_by: id(8),
        known_reason: None,
        review_event_id: (status == ObjectionStatus::Accepted).then(|| id(9)),
    }
}

#[test]
fn raising_requires_the_target_claim_and_current_citation_reference() {
    let state = claim();
    assert_eq!(decide_raise_objection(&state, raised()), Ok(raised()));
    for (command, error) in [
        (
            ObjectionRaised {
                claim_id: id(99),
                ..raised()
            },
            ObjectionError::NotFound,
        ),
        (
            ObjectionRaised {
                topic_id: id(99),
                ..raised()
            },
            ObjectionError::TopicMismatch,
        ),
        (
            ObjectionRaised {
                claim_version: 0,
                ..raised()
            },
            ObjectionError::InvalidReference,
        ),
        (
            ObjectionRaised {
                reason: ContentRef {
                    version: 0,
                    ..reference(7)
                },
                ..raised()
            },
            ObjectionError::InvalidReference,
        ),
        (
            ObjectionRaised {
                cited_evidence: Some(MaterialCitation {
                    material_id: id(4),
                    version: 0,
                }),
                ..raised()
            },
            ObjectionError::InvalidReference,
        ),
        (
            ObjectionRaised {
                cited_evidence: Some(MaterialCitation {
                    material_id: id(4),
                    version: 1,
                }),
                ..raised()
            },
            ObjectionError::CitationNotOnClaim,
        ),
    ] {
        assert_eq!(decide_raise_objection(&state, command), Err(error));
    }
    assert_eq!(
        decide_raise_objection(&ClaimState::default(), raised()),
        Err(ObjectionError::NotFound)
    );
    assert!(decide_raise_objection(
        &state,
        ObjectionRaised {
            cited_evidence: None,
            ..raised()
        }
    )
    .is_ok());
    assert!(decide_raise_objection(
        &state,
        ObjectionRaised {
            objection_id: id(10),
            ..raised()
        }
    )
    .is_ok());
}

#[test]
fn maintaining_is_explicit_once_per_member_and_does_not_resolve_or_change_claim() {
    let mut state = reviewing();
    let position = ObjectionPositionMaintained {
        schema_version: 1,
        objection_id: id(6),
        topic_id: id(1),
        claim_id: id(2),
        member: id(8),
        known_reason: None,
    };
    assert!(state.positions.is_empty());
    let event = decide_maintain_objection(&state, position.clone()).unwrap();
    let original = claim();
    let mut claim_state = original.clone();
    evolve(
        &mut claim_state,
        &DomainEvent::ObjectionPositionMaintained(event.clone()),
    );
    evolve_objection(&mut state, &DomainEvent::ObjectionPositionMaintained(event));
    assert_eq!(claim_state, original);
    assert_eq!(state.status, ObjectionStatus::Reviewing);
    assert_eq!(state.positions, vec![position.clone()]);
    assert_eq!(
        decide_maintain_objection(&state, position.clone()),
        Err(ObjectionError::DuplicatePosition)
    );
    let other = ObjectionPositionMaintained {
        member: id(11),
        known_reason: Some(reference(12)),
        ..position.clone()
    };
    assert!(decide_maintain_objection(&state, other).is_ok());
    assert_eq!(
        decide_maintain_objection(
            &state,
            ObjectionPositionMaintained {
                member: id(11),
                known_reason: Some(ContentRef {
                    version: 0,
                    ..reference(12)
                }),
                ..position.clone()
            }
        ),
        Err(ObjectionError::InvalidReference)
    );
    assert_eq!(
        decide_maintain_objection(
            &state,
            ObjectionPositionMaintained {
                objection_id: id(99),
                ..position
            }
        ),
        Err(ObjectionError::NotFound)
    );
}

#[test]
fn unresolved_retains_history_and_can_be_accepted_or_rejected_but_terminal_states_cannot_reopen() {
    for terminal in [ObjectionStatus::Accepted, ObjectionStatus::Rejected] {
        let mut state = reviewing();
        let unresolved =
            decide_resolve_objection(&state, resolution(ObjectionStatus::Unresolved)).unwrap();
        evolve_objection(
            &mut state,
            &DomainEvent::ObjectionResolved(unresolved.clone()),
        );
        assert_eq!(state.status, ObjectionStatus::Unresolved);
        assert_eq!(
            decide_resolve_objection(&state, resolution(ObjectionStatus::Unresolved)),
            Err(ObjectionError::InvalidResolution)
        );
        assert!(state.positions.is_empty());
        let final_event = decide_resolve_objection(&state, resolution(terminal)).unwrap();
        evolve_objection(
            &mut state,
            &DomainEvent::ObjectionResolved(final_event.clone()),
        );
        assert_eq!(state.status, terminal);
        assert_eq!(state.resolutions, vec![unresolved, final_event]);
        for status in [
            ObjectionStatus::Accepted,
            ObjectionStatus::Unresolved,
            ObjectionStatus::Rejected,
        ] {
            assert_eq!(
                decide_resolve_objection(&state, resolution(status)),
                Err(ObjectionError::AlreadyResolved)
            );
        }
    }
}

#[test]
fn acceptance_alone_requires_a_review_link_and_fold_ignores_other_objections() {
    let mut state = reviewing();
    for command in [
        resolution(ObjectionStatus::Reviewing),
        ObjectionResolved {
            review_event_id: None,
            ..resolution(ObjectionStatus::Accepted)
        },
        ObjectionResolved {
            review_event_id: Some(id(9)),
            ..resolution(ObjectionStatus::Rejected)
        },
        ObjectionResolved {
            review_event_id: Some(id(9)),
            ..resolution(ObjectionStatus::Unresolved)
        },
    ] {
        assert_eq!(
            decide_resolve_objection(&state, command),
            Err(ObjectionError::InvalidResolution)
        );
    }
    assert_eq!(
        decide_resolve_objection(
            &state,
            ObjectionResolved {
                known_reason: Some(ContentRef {
                    version: 0,
                    ..reference(12)
                }),
                ..resolution(ObjectionStatus::Accepted)
            }
        ),
        Err(ObjectionError::InvalidReference)
    );
    assert_eq!(
        decide_resolve_objection(
            &ObjectionState::default(),
            resolution(ObjectionStatus::Rejected)
        ),
        Err(ObjectionError::NotFound)
    );
    let before = state.clone();
    evolve_objection(
        &mut state,
        &DomainEvent::ObjectionResolved(ObjectionResolved {
            objection_id: id(99),
            ..resolution(ObjectionStatus::Rejected)
        }),
    );
    evolve_objection(
        &mut state,
        &DomainEvent::ObjectionRaised(ObjectionRaised {
            objection_id: id(99),
            ..raised()
        }),
    );
    assert_eq!(state, before);
}

#[test]
fn claim_corrections_require_claim_target_and_absent_material_fields() {
    for kind in [
        ChangeCauseKind::MaterialRevised,
        ChangeCauseKind::MaterialWithdrawn,
        ChangeCauseKind::MaterialAccessLost,
        ChangeCauseKind::ClaimCorrected,
    ] {
        for target in [
            ChangeTarget::Claim { id: id(2) },
            ChangeTarget::Material { id: id(4) },
            ChangeTarget::Invariant { id: id(3) },
        ] {
            let cause = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            assert_eq!(
                valid_context_change(None, None, Some(&cause)),
                kind == ChangeCauseKind::ClaimCorrected
                    && matches!(target, ChangeTarget::Claim { .. })
            );
            assert_eq!(
                valid_context_change(Some(id(4)), Some(2), Some(&cause)),
                kind != ChangeCauseKind::ClaimCorrected
                    && matches!(target, ChangeTarget::Material { .. })
            );
            if kind == ChangeCauseKind::ClaimCorrected {
                assert!(!valid_context_change(Some(id(4)), None, Some(&cause)));
                assert!(!valid_context_change(None, Some(2), Some(&cause)));
            }
        }
    }
    assert!(valid_context_change(Some(id(4)), Some(2), None));
    assert!(!valid_context_change(None, None, None));
}

#[test]
fn all_objection_facts_notify_members_as_claim_changes_without_exposing_content() {
    let facts = TopicAccessFacts {
        topic_id: id(1),
        members: [id(5), id(8)].into_iter().collect(),
        related: Default::default(),
        version: 1,
    };
    let events = [
        DomainEvent::ObjectionRaised(raised()),
        DomainEvent::ObjectionPositionMaintained(ObjectionPositionMaintained {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            member: id(8),
            known_reason: None,
        }),
        DomainEvent::ObjectionResolved(resolution(ObjectionStatus::Accepted)),
    ];
    for event in events {
        assert_eq!(notification_topic(&event), Some(id(1)));
        for (viewer, expected) in [
            (id(5), NotificationDecision::Claim),
            (id(8), NotificationDecision::Claim),
            (id(99), NotificationDecision::None),
        ] {
            assert_eq!(
                notification_decision(viewer, &event, &facts, &[], &[], None),
                expected
            );
        }
    }
}

#[test]
fn correction_reactions_are_decided_by_topic_and_alignment_owners() {
    use ideapot_domain::{alignment, topic};
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClaimCorrected,
        target: ChangeTarget::Claim { id: id(2) },
        event_id: id(9),
    };
    let topic_state = topic::TopicWorkbenchState {
        topic_id: Some(id(1)),
        ..Default::default()
    };
    let advance = topic::AdvanceTopicContext {
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(cause.clone()),
        advanced_by: id(8),
    };
    let advanced = topic::decide_advance_context(&topic_state, advance.clone()).unwrap();
    assert_eq!(advanced.cause, Some(cause.clone()));
    let alignment_state = alignment::AlignmentState {
        alignment: Some(alignment::AlignmentRecorded {
            schema_version: 1,
            alignment_id: id(11),
            topic_id: id(1),
            member: id(8),
            topic_version: 1,
            answers: vec![],
            reason: reference(12),
            outcome: alignment::AlignmentOutcome::Aligned,
            personal: None,
        }),
        invalidated: None,
    };
    let invalidate = alignment::InvalidateAlignment {
        alignment_id: id(11),
        topic_id: id(1),
        member: id(8),
        topic_version: 2,
        material_id: None,
        material_version: None,
        cause: Some(cause.clone()),
    };
    let invalidated =
        alignment::decide_invalidate_alignment(&alignment_state, invalidate.clone()).unwrap();
    assert_eq!(invalidated.cause, Some(cause.clone()));
    for (material_id, material_version, bad_cause) in [
        (Some(id(4)), None, cause.clone()),
        (None, Some(1), cause.clone()),
        (Some(id(4)), Some(1), cause.clone()),
        (
            None,
            None,
            ChangeCause {
                target: ChangeTarget::Material { id: id(4) },
                ..cause.clone()
            },
        ),
        (
            None,
            None,
            ChangeCause {
                kind: ChangeCauseKind::MaterialWithdrawn,
                ..cause
            },
        ),
    ] {
        assert_eq!(
            topic::decide_advance_context(
                &topic_state,
                topic::AdvanceTopicContext {
                    material_id,
                    material_version,
                    cause: Some(bad_cause.clone()),
                    ..advance.clone()
                }
            ),
            Err(topic::TopicWorkbenchError::InvalidContentReference)
        );
        assert_eq!(
            alignment::decide_invalidate_alignment(
                &alignment_state,
                alignment::InvalidateAlignment {
                    material_id,
                    material_version,
                    cause: Some(bad_cause),
                    ..invalidate.clone()
                }
            ),
            Err(alignment::AlignmentError::InvalidVersion)
        );
    }
}
