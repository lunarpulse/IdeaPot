// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{access::*, agreement::*, alignment::*, source::*, topic::*, DomainEvent};
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;
fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}
fn material() -> MaterialRegistered {
    MaterialRegistered {
        schema_version: 1,
        material_id: id(2),
        topic_id: id(1),
        title: r(3),
        body: r(4),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(5),
        attachment: None,
        offline: None,
        connector: None,
    }
}
fn revision() -> ReviseMaterial {
    ReviseMaterial {
        material_id: id(2),
        topic_id: id(1),
        version: 1,
        body: r(6),
        reason: r(7),
        revised_by: id(5),
        attachment: None,
        connector: None,
    }
}
#[test]
fn revisions_preserve_registration_and_enforce_actor_version_and_reason() -> Result<(), SourceError>
{
    let mut state = MaterialState::default();
    assert_eq!(
        decide_revise_material(&state, revision()),
        Err(SourceError::NotRegistered)
    );
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(material()));
    for (command, expected) in [
        (
            ReviseMaterial {
                revised_by: id(99),
                ..revision()
            },
            SourceError::RevisionDenied,
        ),
        (
            ReviseMaterial {
                version: 0,
                ..revision()
            },
            SourceError::VersionMismatch,
        ),
        (
            ReviseMaterial {
                version: 2,
                ..revision()
            },
            SourceError::VersionMismatch,
        ),
        (
            ReviseMaterial {
                reason: ContentRef { version: 0, ..r(7) },
                ..revision()
            },
            SourceError::InvalidContentReference,
        ),
        (
            ReviseMaterial {
                body: ContentRef { version: 0, ..r(6) },
                ..revision()
            },
            SourceError::InvalidContentReference,
        ),
        (
            ReviseMaterial {
                topic_id: id(99),
                ..revision()
            },
            SourceError::NotRegistered,
        ),
    ] {
        assert_eq!(decide_revise_material(&state, command), Err(expected));
    }
    let event = decide_revise_material(&state, revision())?;
    assert_eq!(event.version, 2);
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRevised(event));
    assert_eq!(state.material, Some(material()));
    assert_eq!(state.body, Some(r(6)));
    assert_eq!(state.version, 2);
    let mut private = material();
    private.audience = MaterialAudience::Registrant;
    ideapot_domain::source::evolve(
        &mut state,
        &DomainEvent::MaterialRegistered(private.clone()),
    );
    let event = decide_revise_material(&state, revision())?;
    assert_eq!(event.version, 2);
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRevised(event));
    assert_eq!(state.material, Some(private));
    assert_eq!(state.body, Some(r(6)));
    assert_eq!(state.version, 2);
    assert_eq!(
        decide_revise_material(
            &state,
            ReviseMaterial {
                revised_by: id(99),
                version: 2,
                ..revision()
            }
        ),
        Err(SourceError::RevisionDenied)
    );
    Ok(())
}
fn original(channel: InputChannel, key: u128, bytes: &[u8]) -> MaterialAttachment {
    MaterialAttachment {
        channel,
        blob: ideapot_kernel::blob::BlobRef::of(ideapot_kernel::blob::BlobKey(id(key)), bytes),
        media_type: channel.media_types()[0].into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    }
}
#[test]
fn non_markdown_revisions_keep_the_channel_and_track_the_current_original(
) -> Result<(), SourceError> {
    let first = original(InputChannel::Pdf, 20, b"%PDF-1.7 v1");
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(
        &mut state,
        &DomainEvent::MaterialRegistered(MaterialRegistered {
            attachment: Some(first.clone()),
            ..material()
        }),
    );
    assert_eq!(state.attachment, Some(first));
    let second = MaterialAttachment {
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::PageWithoutText),
        ..original(InputChannel::Pdf, 21, b"%PDF-1.7 v2")
    };
    for (attachment, expected) in [
        (None, SourceError::ChannelChanged),
        (
            Some(original(InputChannel::Docx, 22, b"PK\x03\x04")),
            SourceError::ChannelChanged,
        ),
        (
            Some(MaterialAttachment {
                media_type: "text/markdown".into(),
                ..second.clone()
            }),
            SourceError::InvalidAttachment,
        ),
        (
            Some(MaterialAttachment {
                extraction: ExtractionState::Extracted,
                ..second.clone()
            }),
            SourceError::InvalidAttachment,
        ),
    ] {
        assert_eq!(
            decide_revise_material(
                &state,
                ReviseMaterial {
                    attachment,
                    ..revision()
                }
            ),
            Err(expected)
        );
    }
    let event = decide_revise_material(
        &state,
        ReviseMaterial {
            attachment: Some(second.clone()),
            ..revision()
        },
    )?;
    assert_eq!(event.attachment.as_ref(), Some(&second));
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRevised(event));
    assert_eq!(state.attachment, Some(second));
    assert_eq!(state.version, 2);
    // A Markdown material never takes an original on revision.
    let mut markdown = MaterialState::default();
    ideapot_domain::source::evolve(&mut markdown, &DomainEvent::MaterialRegistered(material()));
    assert_eq!(
        decide_revise_material(
            &markdown,
            ReviseMaterial {
                attachment: Some(original(InputChannel::Pdf, 23, b"%PDF-")),
                ..revision()
            }
        ),
        Err(SourceError::ChannelChanged)
    );
    let plain = decide_revise_material(&markdown, revision())?;
    assert!(serde_json::to_value(&plain)
        .map_err(|_| SourceError::InvalidAttachment)?
        .get("attachment")
        .is_none());
    Ok(())
}
fn image(key: u128, media_type: &str) -> MaterialAttachment {
    MaterialAttachment {
        channel: InputChannel::Image,
        blob: ideapot_kernel::blob::BlobRef::of(ideapot_kernel::blob::BlobKey(id(key)), b"image"),
        media_type: media_type.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::ContributorInterpretation),
    }
}
#[test]
fn image_revisions_keep_the_channel_and_stay_contributor_interpretations() -> Result<(), SourceError>
{
    use ideapot_domain::source::{JPEG_MEDIA_TYPE, PNG_MEDIA_TYPE};
    let first = image(30, PNG_MEDIA_TYPE);
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(
        &mut state,
        &DomainEvent::MaterialRegistered(MaterialRegistered {
            attachment: Some(first),
            ..material()
        }),
    );
    let next = image(31, JPEG_MEDIA_TYPE);
    for (attachment, expected) in [
        (None, SourceError::ChannelChanged),
        (
            Some(original(InputChannel::Pdf, 32, b"%PDF-1.7")),
            SourceError::ChannelChanged,
        ),
        (
            Some(MaterialAttachment {
                extraction: ExtractionState::Extracted,
                extraction_issue: None,
                ..next.clone()
            }),
            SourceError::InvalidAttachment,
        ),
        (
            Some(MaterialAttachment {
                extraction_issue: Some(ExtractionIssue::ReadFailed),
                ..next.clone()
            }),
            SourceError::InvalidAttachment,
        ),
        (
            Some(MaterialAttachment {
                media_type: "image/gif".into(),
                ..next.clone()
            }),
            SourceError::InvalidAttachment,
        ),
    ] {
        assert_eq!(
            decide_revise_material(
                &state,
                ReviseMaterial {
                    attachment,
                    ..revision()
                }
            ),
            Err(expected)
        );
    }
    let event = decide_revise_material(
        &state,
        ReviseMaterial {
            attachment: Some(next.clone()),
            ..revision()
        },
    )?;
    assert_eq!(event.attachment.as_ref(), Some(&next));
    assert!(next.is_unconfirmed());
    Ok(())
}
fn alignment() -> AlignmentRecorded {
    AlignmentRecorded {
        schema_version: 1,
        alignment_id: id(8),
        topic_id: id(1),
        member: id(5),
        topic_version: 7,
        answers: vec![],
        reason: r(9),
        outcome: AlignmentOutcome::Aligned,
        personal: None,
    }
}
fn invalidation() -> InvalidateAlignment {
    InvalidateAlignment {
        alignment_id: id(8),
        topic_id: id(1),
        member: id(5),
        topic_version: 8,
        material_id: Some(id(2)),
        material_version: Some(2),
        cause: None,
    }
}
#[test]
fn invalidation_is_scoped_once_and_preserves_alignment() -> Result<(), AlignmentError> {
    let mut state = AlignmentState::default();
    assert_eq!(
        decide_invalidate_alignment(&state, invalidation()),
        Err(AlignmentError::NotRecorded)
    );
    ideapot_domain::alignment::evolve(&mut state, &DomainEvent::AlignmentRecorded(alignment()));
    for command in [
        InvalidateAlignment {
            topic_id: id(99),
            ..invalidation()
        },
        InvalidateAlignment {
            member: id(99),
            ..invalidation()
        },
        InvalidateAlignment {
            alignment_id: id(99),
            ..invalidation()
        },
    ] {
        assert_eq!(
            decide_invalidate_alignment(&state, command),
            Err(AlignmentError::TargetMismatch)
        );
    }
    for command in [
        InvalidateAlignment {
            topic_version: 9,
            ..invalidation()
        },
        InvalidateAlignment {
            material_version: Some(1),
            ..invalidation()
        },
    ] {
        assert_eq!(
            decide_invalidate_alignment(&state, command),
            Err(AlignmentError::InvalidVersion)
        );
    }
    let event = decide_invalidate_alignment(&state, invalidation())?;
    ideapot_domain::alignment::evolve(
        &mut state,
        &DomainEvent::AlignmentInvalidated(event.clone()),
    );
    assert_eq!(state.alignment, Some(alignment()));
    assert_eq!(state.invalidated, Some(event));
    assert_eq!(
        decide_invalidate_alignment(&state, invalidation()),
        Err(AlignmentError::AlreadyInvalidated)
    );
    Ok(())
}
fn statement(member: u128, topic_version: u64) -> DecisionStatementRecorded {
    DecisionStatementRecorded {
        schema_version: 1,
        statement_id: id(10),
        decision_id: id(11),
        topic_id: id(1),
        member: id(member),
        wording_version: 1,
        topic_version,
        position: DecisionPosition::Agree,
        reason: r(12),
        audience: StatementAudience::Holder,
    }
}
#[test]
fn consensus_requires_current_context_and_respects_reason_priority() {
    let related: BTreeSet<_> = [id(5), id(6)].into();
    let old = [statement(5, 7), statement(6, 7)];
    let tally = consensus(&related, Some(1), 8, &old);
    assert_eq!((tally.agree, tally.not_stated), (0, 2));
    assert_eq!(
        tally.outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::StatementsNotCurrent)
    );
    assert_eq!(
        consensus(&related, None, 8, &old).outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::NoDecision)
    );
    assert_eq!(
        consensus(&[id(5)].into(), Some(1), 8, &old).outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::TooFewRelatedMembers)
    );
    let mut statements = old.to_vec();
    statements.push(statement(5, 8));
    let tally = consensus(&related, Some(1), 8, &statements);
    assert_eq!((tally.agree, tally.not_stated), (1, 1));
    statements.push(statement(6, 8));
    assert_eq!(
        consensus(&related, Some(1), 8, &statements).outcome,
        ConsensusOutcome::Consensus
    );
    assert_eq!(
        consensus(&related, Some(1), 8, &[]).outcome,
        ConsensusOutcome::NotConsensus(ConsensusBlockReason::AgreementMissing)
    );
}
#[test]
fn context_notification_and_access_version_are_scoped_and_private() {
    let mut facts = TopicAccessFacts {
        topic_id: id(1),
        version: 7,
        members: [id(5), id(6)].into(),
        related: BTreeSet::new(),
    };
    let context = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: Some(id(2)),
        material_version: Some(2),
        cause: None,
        advanced_by: id(5),
    });
    evolve_topic_access(&mut facts, &context, 8);
    assert_eq!(facts.version, 8);
    let invalidated = DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
        schema_version: 1,
        alignment_id: id(8),
        topic_id: id(1),
        member: id(5),
        topic_version: 8,
        material_id: Some(id(2)),
        material_version: Some(2),
        cause: None,
    });
    for (principal, expected) in [
        (id(5), NotificationDecision::Understanding),
        (id(6), NotificationDecision::None),
        (id(99), NotificationDecision::None),
    ] {
        assert_eq!(
            notification_decision(principal, &invalidated, &facts, &[], &[], None),
            expected
        );
    }
    assert_eq!(
        notification_decision(id(6), &context, &facts, &[], &[], None),
        NotificationDecision::Topic
    );
    let revised = DomainEvent::MaterialRevised(MaterialRevised {
        schema_version: 1,
        material_id: id(2),
        topic_id: id(1),
        version: 2,
        body: r(6),
        reason: r(7),
        revised_by: id(5),
        attachment: None,
        connector: None,
    });
    assert_eq!(
        notification_decision(id(6), &revised, &facts, &[&material()], &[], None),
        NotificationDecision::Material
    );
    assert_eq!(
        notification_decision(id(99), &revised, &facts, &[&material()], &[], None),
        NotificationDecision::None
    );
}

#[test]
fn advance_context_rejects_missing_topics_and_unrevised_materials(
) -> Result<(), TopicWorkbenchError> {
    let command = AdvanceTopicContext {
        topic_id: id(1),
        material_id: Some(id(2)),
        material_version: Some(2),
        cause: None,
        advanced_by: id(5),
    };
    assert_eq!(
        decide_advance_context(&TopicWorkbenchState::default(), command.clone()),
        Err(TopicWorkbenchError::TopicMismatch)
    );
    let state = TopicWorkbenchState {
        topic_id: Some(id(1)),
        ..TopicWorkbenchState::default()
    };
    assert_eq!(
        decide_advance_context(
            &state,
            AdvanceTopicContext {
                material_version: Some(1),
                ..command.clone()
            }
        ),
        Err(TopicWorkbenchError::InvalidContentReference)
    );
    let event = decide_advance_context(&state, command)?;
    assert_eq!(
        (event.topic_id, event.material_version, event.schema_version),
        (id(1), Some(2), 1)
    );
    Ok(())
}

#[test]
fn material_lineage_visibility_is_independent_of_content_and_material_versions() {
    let facts = TopicAccessFacts {
        topic_id: id(1),
        version: 8,
        members: [id(5), id(6)].into(),
        related: BTreeSet::new(),
    };
    let mut material = material();
    material.body.version = 9;
    let input = ideapot_domain::sharing::DerivativeInput::Material {
        material_id: id(2),
        version: 3,
    };
    assert!(derivative_inputs_visible(
        id(6),
        &facts,
        id(5),
        &[input],
        &[&material],
        &[]
    ));
    let invalid = ideapot_domain::sharing::DerivativeInput::Material {
        material_id: id(2),
        version: 0,
    };
    assert!(!derivative_inputs_visible(
        id(6),
        &facts,
        id(5),
        &[invalid],
        &[&material],
        &[]
    ));
}

#[test]
fn withdrawals_cover_all_versions_and_access_loss_is_once_per_reporter() -> Result<(), SourceError>
{
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(material()));
    let withdrawal = WithdrawMaterial {
        material_id: id(2),
        topic_id: id(1),
        withdrawn_by: id(5),
        reason: r(7),
    };
    assert_eq!(
        decide_withdraw_material(
            &state,
            WithdrawMaterial {
                withdrawn_by: id(6),
                ..withdrawal.clone()
            }
        ),
        Err(SourceError::WithdrawalDenied)
    );
    assert_eq!(
        decide_withdraw_material(
            &state,
            WithdrawMaterial {
                reason: ContentRef { version: 0, ..r(7) },
                ..withdrawal.clone()
            }
        ),
        Err(SourceError::InvalidContentReference)
    );
    let report = ReportMaterialAccessLost {
        material_id: id(2),
        topic_id: id(1),
        reported_by: id(6),
        reason: r(7),
    };
    let event = decide_report_access_lost(&state, report.clone())?;
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialAccessLost(event));
    assert_eq!(
        decide_report_access_lost(&state, report),
        Err(SourceError::AccessLossAlreadyRecorded)
    );
    assert!(decide_report_access_lost(
        &state,
        ReportMaterialAccessLost {
            material_id: id(2),
            topic_id: id(1),
            reported_by: id(5),
            reason: r(7)
        }
    )
    .is_ok());
    let event = decide_withdraw_material(&state, withdrawal.clone())?;
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialWithdrawn(event));
    assert!(state.withdrawn);
    assert_eq!(state.version, 1);
    assert_eq!(
        decide_revise_material(&state, revision()),
        Err(SourceError::Withdrawn)
    );
    assert_eq!(
        decide_withdraw_material(&state, withdrawal),
        Err(SourceError::Withdrawn)
    );
    Ok(())
}

#[test]
fn causes_allow_withdrawal_at_v1_and_validate_the_material_target() {
    use ideapot_domain::cause::*;
    let cause = ChangeCause {
        kind: ChangeCauseKind::MaterialWithdrawn,
        target: ChangeTarget::Material { id: id(2) },
        event_id: id(99),
    };
    assert!(valid_context_change(Some(id(2)), Some(1), Some(&cause)));
    assert!(!valid_context_change(Some(id(3)), Some(1), Some(&cause)));
    assert!(!valid_context_change(Some(id(2)), Some(0), Some(&cause)));
    assert!(!valid_context_change(Some(id(2)), Some(1), None));
    assert!(!valid_context_change(
        Some(id(2)),
        Some(1),
        Some(&ChangeCause {
            kind: ChangeCauseKind::MaterialRevised,
            ..cause
        })
    ));
}
