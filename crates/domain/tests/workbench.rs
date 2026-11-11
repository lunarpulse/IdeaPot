// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{evolve_topic_access, TopicAccessFacts},
    claim::*,
    source::{MaterialAudience, MaterialState, RegisterMaterial, SourceError},
    topic::*,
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
fn record(state: EpistemicState) -> RecordClaim {
    RecordClaim {
        claim_id: id(3),
        topic_id: id(1),
        body: r(4, 1),
        form: ContributionForm::Opinion,
        state,
        evidence: vec![],
        condition: None,
        scope: None,
        review_result: None,
        contributor: id(2),
        interprets: Vec::new(),
    }
}
fn recorded(state: EpistemicState) -> ClaimState {
    let mut command = record(state);
    command.condition = Some(r(5, 1));
    command.evidence = vec![MaterialCitation {
        material_id: id(6),
        version: 1,
    }];
    command.review_result = Some(r(7, 1));
    let event = decide_record(&ClaimState::default(), command).unwrap();
    let mut state = ClaimState::default();
    evolve(&mut state, &DomainEvent::ClaimRecorded(event));
    state
}
fn review(state: EpistemicState) -> ReviewClaim {
    ReviewClaim {
        claim_id: id(3),
        topic_id: id(1),
        state,
        evidence: vec![MaterialCitation {
            material_id: id(6),
            version: 1,
        }],
        condition: None,
        result: r(7, 1),
        reviewer: id(8),
        interprets: None,
    }
}
#[test]
fn verified_claims_require_evidence_and_result_and_conditional_requires_condition() {
    assert_eq!(
        decide_record(&ClaimState::default(), record(EpistemicState::VerifiedFact)),
        Err(ClaimError::EvidenceRequired)
    );
    let mut command = record(EpistemicState::VerifiedFact);
    command.evidence.push(MaterialCitation {
        material_id: id(6),
        version: 1,
    });
    assert_eq!(
        decide_record(&ClaimState::default(), command.clone()),
        Err(ClaimError::ReviewResultRequired)
    );
    command.review_result = Some(r(7, 1));
    assert!(decide_record(&ClaimState::default(), command).is_ok());
    assert_eq!(
        decide_record(
            &ClaimState::default(),
            record(EpistemicState::ConditionalAssumption)
        ),
        Err(ClaimError::ConditionRequired)
    );
    assert!(decide_record(&ClaimState::default(), record(EpistemicState::IfPremise)).is_ok());
    assert!(decide_record(&ClaimState::default(), record(EpistemicState::Uncertainty)).is_ok());
}
#[test]
fn review_preserves_condition_and_requires_valid_transition_and_evidence() {
    let hypothetical = recorded(EpistemicState::IfPremise);
    assert_eq!(
        decide_review(&hypothetical, review(EpistemicState::VerifiedFact)),
        Err(ClaimError::IfPremiseCannotBeVerified)
    );
    let mut verification = review(EpistemicState::VerifiedFact);
    verification.condition = Some(r(9, 1));
    assert_eq!(
        decide_review(&hypothetical, verification),
        Err(ClaimError::IfPremiseCannotBeVerified)
    );
    let no_condition = ClaimState {
        claim: Some(
            decide_record(&ClaimState::default(), record(EpistemicState::Uncertainty)).unwrap(),
        ),
        relations: vec![],
    };
    assert_eq!(
        decide_review(&no_condition, review(EpistemicState::ConditionalAssumption)),
        Err(ClaimError::ConditionRequired)
    );
    let mut state = recorded(EpistemicState::ConditionalAssumption);
    let mut command = review(EpistemicState::VerifiedFact);
    command.evidence.clear();
    assert_eq!(
        decide_review(&state, command),
        Err(ClaimError::EvidenceRequired)
    );
    let event = decide_review(&state, review(EpistemicState::VerifiedFact)).unwrap();
    evolve(&mut state, &DomainEvent::ClaimReviewed(event));
    let claim = state.claim.unwrap();
    assert_eq!(claim.state, EpistemicState::VerifiedFact);
    assert_eq!(claim.condition, Some(r(5, 1)));
    assert_eq!(claim.contributor, id(2));
}
#[test]
fn conditionless_claims_can_be_reviewed_as_conditional_only_with_a_condition() {
    for initial in [EpistemicState::Uncertainty, EpistemicState::IfPremise] {
        let original = decide_record(&ClaimState::default(), record(initial)).unwrap();
        let mut state = ClaimState::default();
        evolve(&mut state, &DomainEvent::ClaimRecorded(original.clone()));
        let mut command = review(EpistemicState::ConditionalAssumption);
        assert_eq!(
            decide_review(&state, command.clone()),
            Err(ClaimError::ConditionRequired)
        );
        command.condition = Some(r(9, 0));
        assert_eq!(
            decide_review(&state, command.clone()),
            Err(ClaimError::InvalidContentReference)
        );
        command.condition = Some(r(9, 1));
        let event = decide_review(&state, command).unwrap();
        assert_eq!(event.condition, Some(r(9, 1)));
        evolve(&mut state, &DomainEvent::ClaimReviewed(event));
        let claim = state.claim.unwrap();
        assert_eq!(claim.state, EpistemicState::ConditionalAssumption);
        assert_eq!(claim.condition, Some(r(9, 1)));
        assert_eq!(original.condition, None);
    }
}

#[test]
fn review_replaces_condition_without_rewriting_historical_events() {
    let original = decide_record(
        &ClaimState::default(),
        RecordClaim {
            condition: Some(r(5, 1)),
            ..record(EpistemicState::ConditionalAssumption)
        },
    )
    .unwrap();
    let mut state = ClaimState::default();
    evolve(&mut state, &DomainEvent::ClaimRecorded(original.clone()));
    let mut command = review(EpistemicState::ConditionalAssumption);
    command.condition = Some(r(9, 1));
    let replacement = decide_review(&state, command).unwrap();
    evolve(&mut state, &DomainEvent::ClaimReviewed(replacement.clone()));
    let preservation =
        decide_review(&state, review(EpistemicState::ConditionalAssumption)).unwrap();
    assert_eq!(preservation.condition, None);
    evolve(&mut state, &DomainEvent::ClaimReviewed(preservation));
    assert_eq!(state.claim.as_ref().unwrap().condition, Some(r(9, 1)));
    assert_eq!(original.condition, Some(r(5, 1)));
    assert_eq!(replacement.condition, Some(r(9, 1)));

    let mut replayed = ClaimState::default();
    evolve(&mut replayed, &DomainEvent::ClaimRecorded(original));
    assert_eq!(replayed.claim.as_ref().unwrap().condition, Some(r(5, 1)));
    evolve(&mut replayed, &DomainEvent::ClaimReviewed(replacement));
    assert_eq!(replayed, state);
}
#[test]
fn relations_are_directed_typed_same_topic_nonself_and_unique() {
    let mut from = recorded(EpistemicState::Uncertainty);
    let mut to = recorded(EpistemicState::IfPremise);
    to.claim.as_mut().unwrap().claim_id = id(9);
    let relation = RelateClaim {
        claim_id: id(3),
        topic_id: id(1),
        related_claim_id: id(9),
        kind: RelationKind::DependsOn,
        recorded_by: id(2),
    };
    let mut self_relation = relation.clone();
    self_relation.related_claim_id = id(3);
    assert_eq!(
        decide_relate(&from, &from, self_relation),
        Err(ClaimError::SelfRelation)
    );
    let event = decide_relate(&from, &to, relation.clone()).unwrap();
    evolve(&mut from, &DomainEvent::ClaimRelated(event));
    assert_eq!(
        decide_relate(&from, &to, relation.clone()),
        Err(ClaimError::DuplicateRelation)
    );
    let mut dispute = relation.clone();
    dispute.kind = RelationKind::Disputes;
    assert!(decide_relate(&from, &to, dispute).is_ok());
    let reverse = RelateClaim {
        claim_id: id(9),
        related_claim_id: id(3),
        ..relation.clone()
    };
    assert!(decide_relate(&to, &from, reverse).is_ok());
    to.claim.as_mut().unwrap().topic_id = id(10);
    assert_eq!(
        decide_relate(&from, &to, relation),
        Err(ClaimError::TopicMismatch)
    );
}
#[test]
fn purpose_advances_same_content_and_all_topic_events_advance_access_head() {
    let mut state = TopicWorkbenchState::default();
    let opened = DomainEvent::TopicOpened(decide(OpenTopic {
        topic_id: id(1),
        owner_id: id(2),
        title: r(3, 1),
        purpose: r(4, 1),
    }));
    evolve_workbench(&mut state, &opened);
    let command = RevisePurpose {
        topic_id: id(1),
        purpose: r(4, 2),
        reason: r(5, 1),
        revised_by: id(2),
    };
    for purpose in [r(6, 2), r(4, 1), r(4, 3)] {
        assert_eq!(
            decide_purpose(
                &state,
                RevisePurpose {
                    purpose,
                    ..command.clone()
                }
            ),
            Err(TopicWorkbenchError::PurposeVersion)
        );
    }
    assert_eq!(
        decide_purpose(
            &state,
            RevisePurpose {
                reason: r(5, 0),
                ..command.clone()
            }
        ),
        Err(TopicWorkbenchError::InvalidContentReference)
    );
    let revised = DomainEvent::TopicPurposeRevised(decide_purpose(&state, command).unwrap());
    evolve_workbench(&mut state, &revised);
    assert_eq!(state.purpose, Some(r(4, 2)));
    let proposed = ProposeInvariant {
        topic_id: id(1),
        invariant_id: id(6),
        statement: r(7, 1),
        source: r(8, 1),
        applicability: r(9, 1),
        proposed_by: id(2),
    };
    let proposed_event = DomainEvent::TopicInvariantProposed(
        decide_propose_invariant(&state, proposed.clone()).unwrap(),
    );
    evolve_workbench(&mut state, &proposed_event);
    assert_eq!(
        decide_propose_invariant(&state, proposed),
        Err(TopicWorkbenchError::InvariantExists)
    );
    let revision = ReviseInvariant {
        topic_id: id(1),
        invariant_id: id(6),
        statement: r(7, 2),
        source: r(8, 1),
        applicability: r(9, 1),
        reason: r(10, 0),
        revised_by: id(2),
    };
    assert_eq!(
        decide_revise_invariant(&state, revision.clone()),
        Err(TopicWorkbenchError::InvalidContentReference)
    );
    let revised_event = DomainEvent::TopicInvariantRevised(
        decide_revise_invariant(
            &state,
            ReviseInvariant {
                reason: r(10, 1),
                ..revision
            },
        )
        .unwrap(),
    );
    evolve_workbench(&mut state, &revised_event);
    assert_eq!(state.invariants[&id(6)].statement, r(7, 2));
    let mut facts = TopicAccessFacts {
        topic_id: id(1),
        members: Default::default(),
        related: Default::default(),
        version: 0,
    };
    for (index, event) in [opened, revised, proposed_event, revised_event]
        .iter()
        .enumerate()
    {
        evolve_topic_access(&mut facts, event, index as u64 + 1);
        assert_eq!(facts.version, index as u64 + 1);
    }
    assert_eq!(facts.members, [id(2)].into_iter().collect());
}
#[test]
fn material_registration_is_single_and_replays_provenance_and_explicit_audience() {
    let command = RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: None,
    };
    let event = ideapot_domain::source::decide(&MaterialState::default(), command.clone()).unwrap();
    assert_eq!(event.audience, MaterialAudience::Registrant);
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
    assert_eq!(
        ideapot_domain::source::decide(&state, command.clone()),
        Err(SourceError::AlreadyRegistered)
    );
    assert_eq!(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                body: r(5, 0),
                ..command
            }
        ),
        Err(SourceError::InvalidContentReference)
    );
}
#[test]
fn pdf_attachment_registration_validates_channel_size_and_omits_absent_key() {
    use ideapot_domain::source::{
        ExtractionState, InputChannel, MaterialAttachment, PDF_MEDIA_TYPE,
    };
    use ideapot_kernel::blob::{BlobKey, BlobRef};
    let attachment = MaterialAttachment {
        channel: InputChannel::Pdf,
        blob: BlobRef::of(BlobKey(id(6)), b"%PDF-1.7\n"),
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: None,
    };
    let command = RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(2),
        attachment: Some(attachment.clone()),
        offline: None,
        connector: None,
    };
    let event = ideapot_domain::source::decide(&MaterialState::default(), command.clone()).unwrap();
    assert_eq!(event.attachment.as_ref(), Some(&attachment));
    assert!(event.is_unconfirmed());
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["attachment"]["channel"], "Pdf");
    assert_eq!(
        json["attachment"]["blob"]["digest"],
        attachment.blob.digest.to_string()
    );
    let markdown = ideapot_domain::source::decide(
        &MaterialState::default(),
        RegisterMaterial {
            attachment: None,
            ..command.clone()
        },
    )
    .unwrap();
    assert!(!markdown.is_unconfirmed());
    assert!(serde_json::to_value(&markdown)
        .unwrap()
        .get("attachment")
        .is_none());
    for invalid in [
        MaterialAttachment {
            media_type: "text/markdown".into(),
            ..attachment.clone()
        },
        MaterialAttachment {
            blob: BlobRef::of(BlobKey(id(6)), b""),
            ..attachment.clone()
        },
        MaterialAttachment {
            media_type: ideapot_domain::source::DOCX_MEDIA_TYPE.into(),
            ..attachment.clone()
        },
        MaterialAttachment {
            extraction: ExtractionState::Extracted,
            extraction_issue: Some(ideapot_domain::source::ExtractionIssue::ReadFailed),
            ..attachment.clone()
        },
    ] {
        assert_eq!(
            ideapot_domain::source::decide(
                &MaterialState::default(),
                RegisterMaterial {
                    attachment: Some(invalid),
                    ..command.clone()
                }
            ),
            Err(SourceError::InvalidAttachment)
        );
    }
}
#[test]
fn docx_and_extracted_attachments_register_and_issues_stay_optional_keys() {
    use ideapot_domain::source::{
        ExtractionIssue, ExtractionState, InputChannel, MaterialAttachment, DOCX_MEDIA_TYPE,
    };
    use ideapot_kernel::blob::{BlobKey, BlobRef};
    let docx = MaterialAttachment {
        channel: InputChannel::Docx,
        blob: BlobRef::of(BlobKey(id(6)), b"PK\x03\x04"),
        media_type: DOCX_MEDIA_TYPE.into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    };
    let command = RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(2),
        attachment: Some(docx.clone()),
        offline: None,
        connector: None,
    };
    let event = ideapot_domain::source::decide(&MaterialState::default(), command.clone()).unwrap();
    assert!(!event.is_unconfirmed());
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["attachment"]["channel"], "Docx");
    assert_eq!(json["attachment"]["extraction"], "Extracted");
    assert!(json["attachment"].get("extraction_issue").is_none());
    let unconfirmed = MaterialAttachment {
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::NoText),
        ..docx.clone()
    };
    let event = ideapot_domain::source::decide(
        &MaterialState::default(),
        RegisterMaterial {
            attachment: Some(unconfirmed),
            ..command.clone()
        },
    )
    .unwrap();
    assert!(event.is_unconfirmed());
    assert_eq!(
        serde_json::to_value(&event).unwrap()["attachment"]["extraction_issue"],
        "NoText"
    );
    assert_eq!(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                attachment: Some(MaterialAttachment {
                    media_type: ideapot_domain::source::PDF_MEDIA_TYPE.into(),
                    ..docx
                }),
                ..command
            }
        ),
        Err(SourceError::InvalidAttachment)
    );
}
#[test]
fn image_attachments_register_only_as_contributor_interpretations() {
    use ideapot_domain::source::{
        ExtractionIssue, ExtractionState, InputChannel, MaterialAttachment, IMAGE_MEDIA_TYPES,
        PDF_MEDIA_TYPE,
    };
    use ideapot_kernel::blob::{BlobKey, BlobRef};
    let image = |media_type: &str| MaterialAttachment {
        channel: InputChannel::Image,
        blob: BlobRef::of(BlobKey(id(6)), b"\x89PNG\r\n\x1a\n"),
        media_type: media_type.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: Some(ExtractionIssue::ContributorInterpretation),
    };
    let command = |attachment: MaterialAttachment| RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: MaterialAudience::TopicMembers,
        registered_by: id(2),
        attachment: Some(attachment),
        offline: None,
        connector: None,
    };
    for media_type in IMAGE_MEDIA_TYPES {
        let event =
            ideapot_domain::source::decide(&MaterialState::default(), command(image(media_type)))
                .unwrap();
        assert!(event.is_unconfirmed());
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["attachment"]["channel"], "Image");
        assert_eq!(json["attachment"]["media_type"], *media_type);
        assert_eq!(
            json["attachment"]["extraction_issue"],
            "ContributorInterpretation"
        );
    }
    assert_eq!(
        ExtractionIssue::ContributorInterpretation.describe(),
        "Interpretation entered by a contributor; not verified"
    );
    let png = image(IMAGE_MEDIA_TYPES[0]);
    for invalid in [
        // Never extracted, never without the contributor reason.
        MaterialAttachment {
            extraction: ExtractionState::Extracted,
            extraction_issue: None,
            ..png.clone()
        },
        MaterialAttachment {
            extraction_issue: None,
            ..png.clone()
        },
        MaterialAttachment {
            extraction_issue: Some(ExtractionIssue::ReadFailed),
            ..png.clone()
        },
        // Only PNG, JPEG and WebP.
        image("image/gif"),
        image("image/svg+xml"),
        image(PDF_MEDIA_TYPE),
        // The contributor reason belongs to images only.
        MaterialAttachment {
            channel: InputChannel::Pdf,
            media_type: PDF_MEDIA_TYPE.into(),
            ..png.clone()
        },
    ] {
        assert_eq!(
            ideapot_domain::source::decide(&MaterialState::default(), command(invalid)),
            Err(SourceError::InvalidAttachment)
        );
    }
}
#[test]
fn original_kinds_follow_extension_and_signature() {
    use ideapot_domain::source::{
        original_kind, signature_media_type, InputChannel, DOCX_MEDIA_TYPE, JPEG_MEDIA_TYPE,
        PDF_MEDIA_TYPE, PNG_MEDIA_TYPE, WEBP_MEDIA_TYPE,
    };
    for (name, expected) in [
        ("a.pdf", Some((InputChannel::Pdf, PDF_MEDIA_TYPE))),
        ("a.DOCX", Some((InputChannel::Docx, DOCX_MEDIA_TYPE))),
        ("sign.PNG", Some((InputChannel::Image, PNG_MEDIA_TYPE))),
        ("photo.jpg", Some((InputChannel::Image, JPEG_MEDIA_TYPE))),
        ("photo.jpeg", Some((InputChannel::Image, JPEG_MEDIA_TYPE))),
        ("board.webp", Some((InputChannel::Image, WEBP_MEDIA_TYPE))),
        ("anim.gif", None),
        ("vector.svg", None),
        ("photo.heic", None),
        ("notes.md", None),
        ("png", None),
    ] {
        assert_eq!(original_kind(name), expected, "{name}");
    }
    for (bytes, expected) in [
        (&b"%PDF-1.7"[..], Some(PDF_MEDIA_TYPE)),
        (b"PK\x03\x04rest", Some(DOCX_MEDIA_TYPE)),
        (b"\x89PNG\r\n\x1a\nIHDR", Some(PNG_MEDIA_TYPE)),
        (b"\xFF\xD8\xFF\xE0", Some(JPEG_MEDIA_TYPE)),
        (b"RIFF\x24\x00\x00\x00WEBPVP8 ", Some(WEBP_MEDIA_TYPE)),
        (b"RIFF\x24\x00\x00\x00WAVEfmt ", None),
        (b"RIFF", None),
        (b"\x89PNG\r\n", None),
        (b"GIF89a", None),
        (b"<svg xmlns", None),
        (b"", None),
    ] {
        assert_eq!(signature_media_type(bytes), expected, "{bytes:?}");
    }
}
#[test]
fn offline_records_register_without_attachment_and_never_revise() {
    use ideapot_domain::source::{
        decide_revise_material, version_is_unconfirmed, ExtractionState, InputChannel,
        MaterialAttachment, OfflineKind, OfflineRecord, ReviseMaterial, PDF_MEDIA_TYPE,
    };
    use ideapot_kernel::blob::{BlobKey, BlobRef};
    let command = |kind: OfflineKind| RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: None,
        source_revision: None,
        authored_at_micros: Some(1_700_000_000_000_000),
        audience: MaterialAudience::TopicMembers,
        registered_by: id(2),
        attachment: None,
        offline: Some(OfflineRecord {
            kind,
            participation_context: r(6, 1),
        }),
        connector: None,
    };
    // Only a direct record (with a quote) is citable evidence.
    for (kind, unconfirmed, tag) in [
        (OfflineKind::Record, false, "Record"),
        (OfflineKind::Explanation, true, "Explanation"),
        (OfflineKind::Missing, true, "Missing"),
    ] {
        let event =
            ideapot_domain::source::decide(&MaterialState::default(), command(kind)).unwrap();
        assert_eq!(event.is_unconfirmed(), unconfirmed, "{tag}");
        assert_eq!(kind.is_unconfirmed(), unconfirmed, "{tag}");
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["offline"]["kind"], tag);
        assert!(json.get("attachment").is_none());
        // An offline record is never revised; a new record is registered.
        let mut state = MaterialState::default();
        ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
        assert_eq!(
            decide_revise_material(
                &state,
                ReviseMaterial {
                    material_id: id(3),
                    topic_id: id(1),
                    version: 1,
                    body: r(7, 1),
                    reason: r(8, 1),
                    revised_by: id(2),
                    attachment: None,
                }
            ),
            Err(SourceError::OfflineRevision)
        );
    }
    assert_eq!(
        SourceError::OfflineRevision.to_string(),
        "Offline records cannot be revised; register a new record"
    );
    // A Markdown registration keeps no offline key in its stored JSON.
    let markdown = ideapot_domain::source::decide(
        &MaterialState::default(),
        RegisterMaterial {
            offline: None,
            ..command(OfflineKind::Record)
        },
    )
    .unwrap();
    assert!(serde_json::to_value(&markdown)
        .unwrap()
        .get("offline")
        .is_none());
    // An offline record carries no file.
    let pdf = MaterialAttachment {
        channel: InputChannel::Pdf,
        blob: BlobRef::of(BlobKey(id(9)), b"%PDF-1.4"),
        media_type: PDF_MEDIA_TYPE.into(),
        extraction: ExtractionState::Extracted,
        extraction_issue: None,
    };
    assert_eq!(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                attachment: Some(pdf.clone()),
                ..command(OfflineKind::Record)
            }
        ),
        Err(SourceError::InvalidOfflineRecord)
    );
    assert_eq!(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                offline: Some(OfflineRecord {
                    kind: OfflineKind::Missing,
                    participation_context: r(6, 0),
                }),
                ..command(OfflineKind::Missing)
            }
        ),
        Err(SourceError::InvalidContentReference)
    );
    // The one version-level judgment covers attachments and offline kinds.
    let unconfirmed_pdf = MaterialAttachment {
        extraction: ExtractionState::Unconfirmed,
        ..pdf.clone()
    };
    let explanation = OfflineRecord {
        kind: OfflineKind::Explanation,
        participation_context: r(6, 1),
    };
    let direct = OfflineRecord {
        kind: OfflineKind::Record,
        ..explanation.clone()
    };
    assert!(!version_is_unconfirmed(None, None, None));
    assert!(!version_is_unconfirmed(Some(&pdf), None, None));
    assert!(version_is_unconfirmed(Some(&unconfirmed_pdf), None, None));
    assert!(!version_is_unconfirmed(None, Some(&direct), None));
    assert!(version_is_unconfirmed(None, Some(&explanation), None));
}

fn online_command(failed: bool) -> RegisterMaterial {
    use ideapot_domain::source::{
        ConnectorIssue, ConnectorKind, ConnectorSource, ConnectorVersion, OnlineFormat,
        SourceBoundary,
    };
    use ideapot_kernel::blob::ContentDigest;
    RegisterMaterial {
        material_id: id(3),
        topic_id: id(1),
        title: r(4, 1),
        body: r(5, 1),
        original_location: Some(r(6, 1)),
        source_revision: (!failed).then(|| r(7, 1)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: r(8, 1),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: (!failed).then_some(ConnectorVersion::ETag),
            format: (!failed).then_some(OnlineFormat::Markdown),
            body_sha256: (!failed).then(|| ContentDigest::of(b"body")),
            issue: failed.then_some(ConnectorIssue::TimedOut),
        }),
    }
}

#[test]
fn online_material_registers_registrant_only_and_unconfirmed_follows_the_issue() {
    use ideapot_domain::source::version_is_unconfirmed;
    let ok =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(false)).unwrap();
    assert!(!ok.is_unconfirmed());
    assert!(ok.connector_is_consistent());
    let failed =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(true)).unwrap();
    assert!(failed.is_unconfirmed());
    assert!(version_is_unconfirmed(
        None,
        None,
        failed.connector.as_ref()
    ));
    assert!(!version_is_unconfirmed(None, None, ok.connector.as_ref()));
    let json = serde_json::to_value(&ok).unwrap();
    assert_eq!(json["connector"]["connection"], "fake-docs");
    assert!(json["connector"].get("issue").is_none());
    let back: ideapot_domain::source::MaterialRegistered = serde_json::from_value(json).unwrap();
    assert_eq!(back, ok);
    // An event stored before connectors existed decodes with `connector` None.
    let mut legacy = serde_json::to_value(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                original_location: None,
                source_revision: None,
                connector: None,
                ..online_command(false)
            },
        )
        .unwrap(),
    )
    .unwrap();
    assert!(legacy.get("connector").is_none());
    legacy.as_object_mut().unwrap().remove("connector");
    let old: ideapot_domain::source::MaterialRegistered = serde_json::from_value(legacy).unwrap();
    assert!(old.connector.is_none());
}

#[test]
fn every_inconsistent_online_source_is_refused() {
    use ideapot_domain::source::{
        ConnectorIssue, ConnectorVersion, MaterialAttachment, OfflineKind, OfflineRecord,
    };
    use ideapot_kernel::blob::ContentDigest;
    let ok = online_command(false);
    let failed = online_command(true);
    let with = |base: &RegisterMaterial, edit: &dyn Fn(&mut RegisterMaterial)| {
        let mut command = base.clone();
        edit(&mut command);
        command
    };
    let cases: Vec<(&str, RegisterMaterial)> = vec![
        (
            "members audience",
            with(&ok, &|c| c.audience = MaterialAudience::TopicMembers),
        ),
        (
            "no original location",
            with(&ok, &|c| c.original_location = None),
        ),
        (
            "authored time",
            with(&ok, &|c| c.authored_at_micros = Some(1)),
        ),
        (
            "offline",
            with(&ok, &|c| {
                c.offline = Some(OfflineRecord {
                    kind: OfflineKind::Record,
                    participation_context: r(9, 1),
                })
            }),
        ),
        (
            "empty connection",
            with(&ok, &|c| c.connector.as_mut().unwrap().connection.clear()),
        ),
        (
            "upper connection",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().connection = "Fake".into()
            }),
        ),
        (
            "leading hyphen",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().connection = "-a".into()
            }),
        ),
        (
            "trailing hyphen",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().connection = "a-".into()
            }),
        ),
        (
            "long connection",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().connection = "a".repeat(41)
            }),
        ),
        (
            "slash connection",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().connection = "a/b".into()
            }),
        ),
        (
            "provider version 0",
            with(&ok, &|c| c.connector.as_mut().unwrap().provider = r(8, 0)),
        ),
        (
            "collected at 0",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().collected_at_micros = 0
            }),
        ),
        (
            "success without digest",
            with(&ok, &|c| c.connector.as_mut().unwrap().body_sha256 = None),
        ),
        (
            "success without version",
            with(&ok, &|c| c.connector.as_mut().unwrap().version = None),
        ),
        (
            "success without format",
            with(&ok, &|c| c.connector.as_mut().unwrap().format = None),
        ),
        (
            "success without revision",
            with(&ok, &|c| c.source_revision = None),
        ),
        (
            "success with issue",
            with(&ok, &|c| {
                c.connector.as_mut().unwrap().issue = Some(ConnectorIssue::NotFound)
            }),
        ),
        (
            "failure with digest",
            with(&failed, &|c| {
                c.connector.as_mut().unwrap().body_sha256 = Some(ContentDigest::of(b"x"))
            }),
        ),
        (
            "failure with version",
            with(&failed, &|c| {
                c.connector.as_mut().unwrap().version = Some(ConnectorVersion::ETag)
            }),
        ),
        (
            "failure with revision",
            with(&failed, &|c| c.source_revision = Some(r(7, 1))),
        ),
        (
            "failure with format",
            with(&failed, &|c| {
                c.connector.as_mut().unwrap().format =
                    Some(ideapot_domain::source::OnlineFormat::PlainText)
            }),
        ),
    ];
    for (name, command) in cases {
        assert_eq!(
            ideapot_domain::source::decide(&MaterialState::default(), command),
            Err(SourceError::InvalidConnectorSource),
            "{name}"
        );
    }
    // An attachment is refused whatever the attachment validator says.
    let attachment = MaterialAttachment {
        channel: ideapot_domain::source::InputChannel::Pdf,
        blob: ideapot_kernel::blob::BlobRef::of(ideapot_kernel::blob::BlobKey(id(50)), b"%PDF-1.4"),
        media_type: ideapot_domain::source::PDF_MEDIA_TYPE.into(),
        extraction: ideapot_domain::source::ExtractionState::Extracted,
        extraction_issue: None,
    };
    assert_eq!(
        ideapot_domain::source::decide(
            &MaterialState::default(),
            with(&ok, &|c| c.attachment = Some(attachment.clone()))
        ),
        Err(SourceError::InvalidConnectorSource)
    );
}

#[test]
fn online_material_cannot_be_revised() {
    use ideapot_domain::source::{decide_revise_material, ReviseMaterial};
    for failed in [false, true] {
        let event =
            ideapot_domain::source::decide(&MaterialState::default(), online_command(failed))
                .unwrap();
        let mut state = MaterialState::default();
        ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
        assert_eq!(
            decide_revise_material(
                &state,
                ReviseMaterial {
                    material_id: id(3),
                    topic_id: id(1),
                    version: 1,
                    body: r(20, 1),
                    reason: r(21, 1),
                    revised_by: id(2),
                    attachment: None,
                }
            ),
            Err(SourceError::ConnectorRevision)
        );
    }
}
