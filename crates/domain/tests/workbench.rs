// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    access::{evolve_topic_access, TopicAccessFacts},
    claim::*,
    source::{
        MaterialAudience, MaterialRegistered, MaterialState, RegisterMaterial, ReviseMaterial,
        SourceError,
    },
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
        proposal_origin: None,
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
fn offline_records_register_without_attachment_and_missing_records_never_revise() {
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
        // A direct record or explanation is corrected as a new version of the
        // same material, with or without its original; a missing record is not.
        let mut state = MaterialState::default();
        ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
        let scan = MaterialAttachment {
            channel: InputChannel::Pdf,
            blob: BlobRef::of(BlobKey(id(9)), b"%PDF-1.4"),
            media_type: PDF_MEDIA_TYPE.into(),
            extraction: ExtractionState::Unconfirmed,
            extraction_issue: None,
        };
        for attachment in [None, Some(scan)] {
            let revised = decide_revise_material(
                &state,
                ReviseMaterial {
                    material_id: id(3),
                    topic_id: id(1),
                    version: 1,
                    body: r(7, 1),
                    reason: r(8, 1),
                    revised_by: id(2),
                    attachment: attachment.clone(),
                    connector: None,
                },
            );
            if kind == OfflineKind::Missing {
                assert_eq!(revised, Err(SourceError::MissingRecordRevision));
            } else {
                let revised = revised.unwrap();
                assert_eq!((revised.version, revised.attachment), (2, attachment));
            }
        }
    }
    assert_eq!(
        SourceError::MissingRecordRevision.to_string(),
        "A missing record cannot be revised; register a new record"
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
    // A scan attached to a correction never downgrades a direct record.
    assert!(!version_is_unconfirmed(
        Some(&unconfirmed_pdf),
        Some(&direct),
        None
    ));
    assert!(version_is_unconfirmed(Some(&pdf), Some(&explanation), None));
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
            revision: None,
            grant: None,
            git: None,
            conversation: None,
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
                    connector: None,
                }
            ),
            Err(SourceError::ConnectorRevision)
        );
    }
}

fn online_state(failed: bool) -> MaterialState {
    let event =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(failed)).unwrap();
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
    state
}

fn fetched_source() -> ideapot_domain::source::ConnectorSource {
    let mut source = online_command(false).connector.unwrap();
    source.revision = Some(r(30, 1));
    source
}

#[test]
fn a_connector_grant_is_never_nil_and_is_omitted_from_stored_json_when_absent() {
    let mut command = online_command(false);
    command.connector.as_mut().unwrap().grant = Some(Uuid::nil());
    assert!(
        ideapot_domain::source::decide(&MaterialState::default(), command).is_err(),
        "a nil grant id is a corrupt source"
    );

    let mut command = online_command(false);
    command.connector.as_mut().unwrap().grant = Some(id(60));
    let granted = ideapot_domain::source::decide(&MaterialState::default(), command).unwrap();
    let json = serde_json::to_string(&granted).unwrap();
    assert!(
        json.contains(&format!("\"grant\":\"{}\"", id(60))),
        "{json}"
    );
    let decoded: MaterialRegistered = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, granted);

    // Recorded before scopes existed: no key, and it still decodes.
    let plain =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(false)).unwrap();
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("grant"), "{json}");
    let decoded: MaterialRegistered = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.connector.unwrap().grant, None);
}

fn online_revision(connector: Option<ideapot_domain::source::ConnectorSource>) -> ReviseMaterial {
    ReviseMaterial {
        material_id: id(3),
        topic_id: id(1),
        version: 1,
        body: r(20, 1),
        reason: r(21, 1),
        revised_by: id(2),
        attachment: None,
        connector,
    }
}

#[test]
fn the_connector_issue_vocabulary_is_closed_with_fixed_tags_and_sentences() {
    use ideapot_domain::source::ConnectorIssue::*;
    let table = [
        (TimedOut, "TimedOut", "The source did not answer in time"),
        (TooLarge, "TooLarge", "The document exceeds the size limit"),
        (
            UnsupportedFormat,
            "UnsupportedFormat",
            "The document is not plain text or Markdown",
        ),
        (AccessDenied, "AccessDenied", "The source denied access"),
        (
            NotFound,
            "NotFound",
            "The source has no document at this address",
        ),
        (
            ProviderError,
            "ProviderError",
            "The source could not be reached or reported an error",
        ),
        (RateLimited, "RateLimited", "The source asked to slow down"),
        (
            InvalidResponse,
            "InvalidResponse",
            "The source sent a response that could not be read",
        ),
        (
            ConnectionNotConfigured,
            "ConnectionNotConfigured",
            "The connection is not configured",
        ),
        (
            CredentialsMissing,
            "CredentialsMissing",
            "The connection has no usable credentials",
        ),
        (
            NotAFile,
            "NotAFile",
            "The path is not a regular file (a directory, symbolic link or submodule)",
        ),
        (
            LfsPointer,
            "LfsPointer",
            "The document is stored in Git LFS, which is not supported",
        ),
    ];
    for (issue, tag, sentence) in table {
        assert_eq!(serde_json::to_value(issue).unwrap(), tag);
        assert_eq!(
            serde_json::from_value::<ideapot_domain::source::ConnectorIssue>(tag.into()).unwrap(),
            issue
        );
        assert_eq!(issue.describe(), sentence);
        let mut encoder = ideapot_kernel::canonical::CanonicalEncoder::new();
        ideapot_kernel::canonical::CanonicalEncode::encode(&issue, &mut encoder);
        let mut by_tag = ideapot_kernel::canonical::CanonicalEncoder::new();
        by_tag.encode_enum_tag(tag);
        assert_eq!(
            encoder.finish().as_bytes(),
            by_tag.finish().as_bytes(),
            "{tag}"
        );
    }
}

#[test]
fn a_stored_connection_not_configured_is_refused_by_decide_and_decode() {
    use ideapot_domain::source::ConnectorIssue;
    let mut command = online_command(true);
    command.connector.as_mut().unwrap().issue = Some(ConnectorIssue::ConnectionNotConfigured);
    assert_eq!(
        ideapot_domain::source::decide(&MaterialState::default(), command.clone()),
        Err(SourceError::InvalidConnectorSource)
    );
    // The same record written by hand fails to decode with the fixed sentence.
    let good =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(true)).unwrap();
    let json = serde_json::to_string(&good).unwrap().replace(
        "\"issue\":\"TimedOut\"",
        "\"issue\":\"ConnectionNotConfigured\"",
    );
    assert!(json.contains("ConnectionNotConfigured"));
    let error = serde_json::from_str::<ideapot_domain::source::MaterialRegistered>(&json)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("an online material record is inconsistent"),
        "{error}"
    );
}

#[test]
fn stored_online_sources_that_fail_the_validator_do_not_decode() {
    use ideapot_domain::source::{MaterialRegistered, MaterialRevised};
    const FIXED: &str = "an online material record is inconsistent";
    let good =
        ideapot_domain::source::decide(&MaterialState::default(), online_command(false)).unwrap();
    let base = serde_json::to_string(&good).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&base).unwrap(),
        good
    );
    for (name, from, to) in [
        (
            "bad connection",
            "\"connection\":\"fake-docs\"",
            "\"connection\":\"Bad Id\"",
        ),
        (
            "members audience",
            "\"audience\":\"Registrant\"",
            "\"audience\":\"TopicMembers\"",
        ),
        (
            "zero collection time",
            "\"collected_at_micros\":1700000000000000",
            "\"collected_at_micros\":0",
        ),
        (
            "success with issue",
            "\"connection\":\"fake-docs\"",
            "\"connection\":\"fake-docs\",\"issue\":\"TimedOut\"",
        ),
        ("no format", "\"format\":\"Markdown\"", "\"format\":null"),
        ("no version", "\"version\":\"ETag\"", "\"version\":null"),
    ] {
        let json = base.replace(from, to);
        assert_ne!(json, base, "{name}: edit applied");
        let error = serde_json::from_str::<MaterialRegistered>(&json)
            .unwrap_err()
            .to_string();
        assert!(error.starts_with(FIXED), "{name}: {error}");
    }
    // A revision's source must be a fetched, attachment-free one.
    let revised = ideapot_domain::source::decide_revise_material(
        &online_state(true),
        online_revision(Some(fetched_source())),
    )
    .unwrap();
    let base = serde_json::to_string(&revised).unwrap();
    assert_eq!(
        serde_json::from_str::<MaterialRevised>(&base).unwrap(),
        revised
    );
    for (name, from, to) in [
        (
            "issue",
            "\"connection\":\"fake-docs\"",
            "\"connection\":\"fake-docs\",\"issue\":\"NotFound\"",
        ),
        ("no format", "\"format\":\"Markdown\"", "\"format\":null"),
        (
            "bad connection",
            "\"connection\":\"fake-docs\"",
            "\"connection\":\"\"",
        ),
        ("no version", "\"version\":\"ETag\"", "\"version\":null"),
    ] {
        let json = base.replace(from, to);
        assert_ne!(json, base, "{name}: edit applied");
        let error = serde_json::from_str::<MaterialRevised>(&json)
            .unwrap_err()
            .to_string();
        assert!(error.starts_with(FIXED), "{name}: {error}");
    }
    // A revision without a source still decodes and omits the key.
    let plain = MaterialRevised {
        connector: None,
        ..revised
    };
    let text = serde_json::to_string(&plain).unwrap();
    assert!(!text.contains("connector"), "{text}");
    assert_eq!(
        serde_json::from_str::<MaterialRevised>(&text).unwrap(),
        plain
    );
}

#[test]
fn only_a_fetched_source_from_the_same_connection_revises_an_online_material() {
    use ideapot_domain::source::{decide_revise_material, ConnectorIssue};
    // The unconfirmed version is replaced by a fetched one.
    let state = online_state(true);
    assert!(state.connector.as_ref().unwrap().issue.is_some());
    let revised = decide_revise_material(&state, online_revision(Some(fetched_source()))).unwrap();
    assert_eq!(revised.version, 2);
    assert!(revised.connector_is_consistent());
    let mut next = state.clone();
    ideapot_domain::source::evolve(&mut next, &DomainEvent::MaterialRevised(revised));
    assert_eq!(next.version, 2);
    assert!(next.connector.as_ref().unwrap().issue.is_none());
    // No source: still the paste-revision refusal.
    assert_eq!(
        decide_revise_material(&state, online_revision(None)),
        Err(SourceError::ConnectorRevision)
    );
    let with = |edit: &dyn Fn(&mut ideapot_domain::source::ConnectorSource)| {
        let mut source = fetched_source();
        edit(&mut source);
        online_revision(Some(source))
    };
    let refused: Vec<(&str, ReviseMaterial)> = vec![
        ("issue", with(&|s| s.issue = Some(ConnectorIssue::TimedOut))),
        ("other connection", with(&|s| s.connection = "other".into())),
        ("no digest", with(&|s| s.body_sha256 = None)),
        ("no version", with(&|s| s.version = None)),
        ("collected at 0", with(&|s| s.collected_at_micros = 0)),
    ];
    for (name, command) in refused {
        assert_eq!(
            decide_revise_material(&state, command),
            Err(SourceError::InvalidConnectorSource),
            "{name}"
        );
    }
    // A non-online material takes no online source.
    let plain = {
        let event = ideapot_domain::source::decide(
            &MaterialState::default(),
            RegisterMaterial {
                original_location: None,
                source_revision: None,
                connector: None,
                ..online_command(false)
            },
        )
        .unwrap();
        let mut state = MaterialState::default();
        ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(event));
        state
    };
    assert_eq!(
        decide_revise_material(&plain, online_revision(Some(fetched_source()))),
        Err(SourceError::ChannelChanged)
    );
    // A fetched-source revision on a withdrawn or foreign material keeps the
    // existing refusals.
    let mut foreign = online_revision(Some(fetched_source()));
    foreign.revised_by = id(99);
    assert_eq!(
        decide_revise_material(&state, foreign),
        Err(SourceError::RevisionDenied)
    );
    let mut stale = online_revision(Some(fetched_source()));
    stale.version = 2;
    assert_eq!(
        decide_revise_material(&state, stale),
        Err(SourceError::VersionMismatch)
    );
}

#[test]
fn a_revision_source_needs_its_own_version_marker_and_a_registration_source_has_none() {
    use ideapot_domain::source::decide_revise_material;
    let state = online_state(true);
    let mut no_marker = fetched_source();
    no_marker.revision = None;
    assert_eq!(
        decide_revise_material(&state, online_revision(Some(no_marker))),
        Err(SourceError::InvalidConnectorSource)
    );
    let mut zero_marker = fetched_source();
    zero_marker.revision = Some(r(30, 0));
    assert_eq!(
        decide_revise_material(&state, online_revision(Some(zero_marker))),
        Err(SourceError::InvalidConnectorSource)
    );
    // A registration keeps its marker in `source_revision`.
    let mut command = online_command(false);
    command.connector.as_mut().unwrap().revision = Some(r(30, 1));
    assert_eq!(
        ideapot_domain::source::decide(&MaterialState::default(), command),
        Err(SourceError::InvalidConnectorSource)
    );
}

fn git_id(digit: char) -> ideapot_domain::source::GitObjectId {
    ideapot_domain::source::GitObjectId::parse(&digit.to_string().repeat(40)).unwrap()
}

/// A Git registration; `failed` is the unconfirmed shape (no pin, an issue).
fn git_command(failed: bool) -> RegisterMaterial {
    use ideapot_domain::source::{
        ConnectorIssue, ConnectorKind, ConnectorVersion, GitPin, GitReference, GitSource,
    };
    let mut command = online_command(failed);
    let source = command.connector.as_mut().unwrap();
    source.kind = ConnectorKind::Git;
    source.version = (!failed).then_some(ConnectorVersion::GitCommit);
    source.issue = failed.then_some(ConnectorIssue::NotAFile);
    source.git = Some(GitSource {
        reference: GitReference::Branch(r(9, 1)),
        pin: (!failed).then(|| GitPin {
            commit: git_id('a'),
            blob: git_id('b'),
            committed_at_micros: 1_699_999_000_000_000,
        }),
    });
    command
}

#[test]
fn a_git_registration_is_consistent_in_both_shapes() {
    for failed in [false, true] {
        let event =
            ideapot_domain::source::decide(&MaterialState::default(), git_command(failed)).unwrap();
        assert_eq!(event.is_unconfirmed(), failed);
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"git\""), "{json}");
        assert_eq!(
            serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
            event
        );
    }
}

fn git_of(command: &mut RegisterMaterial) -> &mut ideapot_domain::source::GitSource {
    command.connector.as_mut().unwrap().git.as_mut().unwrap()
}

#[test]
fn every_git_inconsistency_is_refused_by_decide_and_by_decode() {
    use ideapot_domain::source::{
        ConnectorIssue, ConnectorKind, ConnectorVersion, GitPin, GitReference, SourceBoundary,
    };
    let with = |failed: bool, edit: &dyn Fn(&mut RegisterMaterial)| {
        let mut command = git_command(failed);
        edit(&mut command);
        command
    };
    let cases: Vec<(&str, RegisterMaterial)> = vec![
        (
            "git kind without git",
            with(false, &|c| c.connector.as_mut().unwrap().git = None),
        ),
        (
            "web kind with git",
            with(false, &|c| {
                let connector = c.connector.as_mut().unwrap();
                connector.kind = ConnectorKind::Web;
                connector.version = Some(ConnectorVersion::ETag);
            }),
        ),
        (
            "public web boundary",
            with(false, &|c| {
                c.connector.as_mut().unwrap().boundary = SourceBoundary::PublicWeb
            }),
        ),
        (
            "git with an etag",
            with(false, &|c| {
                c.connector.as_mut().unwrap().version = Some(ConnectorVersion::ETag)
            }),
        ),
        (
            "git with a content digest",
            with(false, &|c| {
                c.connector.as_mut().unwrap().version = Some(ConnectorVersion::ContentDigest)
            }),
        ),
        (
            "git success without a version",
            with(false, &|c| c.connector.as_mut().unwrap().version = None),
        ),
        (
            "web with the git commit version",
            with(false, &|c| {
                let connector = c.connector.as_mut().unwrap();
                connector.kind = ConnectorKind::Web;
                connector.git = None;
            }),
        ),
        (
            "success without a pin",
            with(false, &|c| git_of(c).pin = None),
        ),
        (
            "failure with a pin",
            with(true, &|c| {
                git_of(c).pin = Some(GitPin {
                    commit: git_id('a'),
                    blob: git_id('b'),
                    committed_at_micros: 1,
                })
            }),
        ),
        (
            "pin and issue",
            with(false, &|c| {
                c.connector.as_mut().unwrap().issue = Some(ConnectorIssue::NotAFile)
            }),
        ),
        (
            "pin committed at zero",
            with(false, &|c| {
                git_of(c).pin.as_mut().unwrap().committed_at_micros = 0
            }),
        ),
        (
            "pin committed before the epoch",
            with(false, &|c| {
                git_of(c).pin.as_mut().unwrap().committed_at_micros = -5
            }),
        ),
        (
            "pinned commit reference that differs from the pin",
            with(false, &|c| {
                git_of(c).reference = GitReference::Commit(git_id('c'))
            }),
        ),
        (
            "commit and blob ids of different lengths",
            with(false, &|c| {
                git_of(c).pin.as_mut().unwrap().blob =
                    ideapot_domain::source::GitObjectId::parse(&"b".repeat(64)).unwrap()
            }),
        ),
        (
            "branch name version 0",
            with(false, &|c| {
                git_of(c).reference = GitReference::Branch(r(9, 0))
            }),
        ),
        (
            "tag name version 0",
            with(true, &|c| git_of(c).reference = GitReference::Tag(r(9, 0))),
        ),
        (
            "failure with a revision marker",
            with(true, &|c| c.source_revision = Some(r(7, 1))),
        ),
        (
            "failure with a version",
            with(true, &|c| {
                c.connector.as_mut().unwrap().version = Some(ConnectorVersion::GitCommit)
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
    // The stored form of the same corruption fails to decode, naming no value.
    let good =
        ideapot_domain::source::decide(&MaterialState::default(), git_command(false)).unwrap();
    let json = serde_json::to_string(&good).unwrap();
    let corrupt = [
        json.replace("\"git\":", "\"git_x\":"),
        json.replace("\"kind\":\"Git\"", "\"kind\":\"Web\""),
        json.replace(
            "\"boundary\":\"ConnectionInternal\"",
            "\"boundary\":\"PublicWeb\"",
        ),
        json.replace("\"pin\":{", "\"pin_x\":{"),
    ];
    for stored in corrupt {
        let error = serde_json::from_str::<MaterialRegistered>(&stored).unwrap_err();
        let text = error.to_string();
        assert!(!text.contains(&"a".repeat(40)), "{text}");
    }
}

#[test]
fn a_stored_pinned_commit_reference_must_equal_the_pin_and_ids_share_a_length() {
    use ideapot_domain::source::GitReference;
    let mut command = git_command(false);
    git_of(&mut command).reference = GitReference::Commit(git_id('a'));
    let good = ideapot_domain::source::decide(&MaterialState::default(), command).unwrap();
    let json = serde_json::to_value(&good).unwrap();
    assert_eq!(
        serde_json::from_value::<MaterialRegistered>(json.clone()).unwrap(),
        good
    );
    for (pointer, value) in [
        ("/connector/git/reference/Commit", "c".repeat(40)),
        ("/connector/git/pin/blob", "b".repeat(64)),
    ] {
        let mut stored = json.clone();
        *stored.pointer_mut(pointer).unwrap() = serde_json::Value::String(value);
        assert!(
            serde_json::from_value::<MaterialRegistered>(stored).is_err(),
            "{pointer}"
        );
    }
}

#[test]
fn a_stored_git_object_id_must_be_a_lowercase_full_hex_id() {
    use ideapot_domain::source::GitObjectId;
    for text in [
        "a".repeat(40),
        "0123456789abcdef0123456789abcdef01234567".to_owned(),
        "f".repeat(64),
    ] {
        let id = GitObjectId::parse(&text).unwrap();
        assert_eq!(id.as_str(), text);
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<GitObjectId>(&json).unwrap(), id);
    }
    // A person-typed uppercase id is normalized.
    assert_eq!(
        GitObjectId::parse(&"AbCdEf0123".repeat(4))
            .unwrap()
            .as_str(),
        "abcdef0123".repeat(4)
    );
    for text in [
        String::new(),
        "a".repeat(39),
        "a".repeat(41),
        "a".repeat(63),
        "a".repeat(65),
        "abc1234".to_owned(),
        "g".repeat(40),
        format!("{} ", "a".repeat(39)),
        format!("{}\n", "a".repeat(39)),
        "é".repeat(20),
    ] {
        assert!(GitObjectId::parse(&text).is_none(), "{text:?}");
        let json = serde_json::to_string(&text).unwrap();
        let error = serde_json::from_str::<GitObjectId>(&json).unwrap_err();
        assert!(!error.to_string().contains(&text) || text.is_empty());
    }
    // Stored ids are never uppercase.
    let upper = serde_json::to_string(&"A".repeat(40)).unwrap();
    assert!(serde_json::from_str::<GitObjectId>(&upper).is_err());
}

#[test]
fn a_git_revision_keeps_its_reference_and_a_fetched_pin() {
    use ideapot_domain::source::{decide_revise_material, GitReference, GitSource};
    let registered =
        ideapot_domain::source::decide(&MaterialState::default(), git_command(true)).unwrap();
    let mut state = MaterialState::default();
    ideapot_domain::source::evolve(&mut state, &DomainEvent::MaterialRegistered(registered));
    let mut fetched = git_command(false).connector.unwrap();
    fetched.revision = Some(r(30, 1));
    let revised = decide_revise_material(&state, online_revision(Some(fetched.clone()))).unwrap();
    assert!(revised.connector_is_consistent());

    let mut other_name = fetched.clone();
    other_name.git.as_mut().unwrap().reference = GitReference::Branch(r(10, 1));
    let mut other_kind = fetched.clone();
    other_kind.git.as_mut().unwrap().reference = GitReference::Tag(r(9, 1));
    let mut commit = fetched.clone();
    commit.git.as_mut().unwrap().reference = GitReference::Commit(git_id('a'));
    let mut no_git = fetched.clone();
    no_git.git = None;
    let mut no_pin = fetched.clone();
    no_pin.git = Some(GitSource {
        reference: GitReference::Branch(r(9, 1)),
        pin: None,
    });
    for (name, source) in [
        ("another name", other_name),
        ("another kind", other_kind),
        ("a commit", commit),
        ("no git", no_git),
        ("no pin", no_pin),
    ] {
        assert_eq!(
            decide_revise_material(&state, online_revision(Some(source))),
            Err(SourceError::InvalidConnectorSource),
            "{name}"
        );
    }
    // A web source cannot replace a Git one.
    assert_eq!(
        decide_revise_material(&state, online_revision(Some(fetched_source()))),
        Err(SourceError::InvalidConnectorSource)
    );
}

#[test]
fn git_locations_and_formats_follow_the_fixed_rules() {
    use ideapot_domain::source::{
        git_format_for_path, git_location_body, parse_git_location, OnlineFormat,
    };
    let body = git_location_body("team/handbook", "docs/guide.md");
    assert_eq!(body, "team/handbook:docs/guide.md");
    assert_eq!(
        parse_git_location(&body),
        Some(("team/handbook", "docs/guide.md"))
    );
    for text in [
        "",
        "team/handbook",
        ":docs/a.md",
        "team/handbook:",
        // A corrupt stored location is not read back as a target.
        "handbook:docs/a.md",
        "a/b/c:docs/a.md",
        "team/handbook:../a.md",
        "team/handbook:docs//a.md",
        "team/handbook:docs/a%2fb.md",
    ] {
        assert_eq!(parse_git_location(text), None, "{text:?}");
    }
    for (path, format) in [
        ("a.md", Some(OnlineFormat::Markdown)),
        ("docs/A.MD", Some(OnlineFormat::Markdown)),
        ("docs/a.markdown", Some(OnlineFormat::Markdown)),
        ("docs/a.Markdown", Some(OnlineFormat::Markdown)),
        ("docs/a.txt", Some(OnlineFormat::PlainText)),
        ("docs/a.TXT", Some(OnlineFormat::PlainText)),
        ("docs/diagram.png", None),
        ("docs/a.md.png", None),
        ("docs/md", None),
        ("docs/a.", None),
        ("README", None),
    ] {
        assert_eq!(git_format_for_path(path), format, "{path}");
    }
}

fn opened_state() -> TopicWorkbenchState {
    let mut state = TopicWorkbenchState::default();
    evolve_workbench(
        &mut state,
        &DomainEvent::TopicOpened(decide(OpenTopic {
            topic_id: id(1),
            owner_id: id(2),
            title: r(3, 1),
            purpose: r(4, 1),
        })),
    );
    state
}

fn profile_command(version: u64, product_owner: Uuid, revised_by: Uuid) -> ReviseProfile {
    ReviseProfile {
        topic_id: id(1),
        requirements: r(20, version),
        constraints: r(21, version),
        desired_outputs: r(22, version),
        product_owner,
        reason: r(23 + u128::from(version), 1),
        revised_by,
    }
}

#[test]
fn profile_revisions_are_versioned_and_the_opening_owner_is_the_first_product_owner() {
    let mut state = opened_state();
    assert_eq!(state.product_owner, Some(id(2)));
    assert_eq!(state.profile, None);
    let members: std::collections::BTreeSet<Uuid> = [id(2), id(7)].into_iter().collect();
    // The first revision writes version 1 of all three texts; anything else is stale.
    for stale in [2, 0] {
        assert_eq!(
            decide_profile(&state, &members, profile_command(stale, id(2), id(7))),
            Err(TopicWorkbenchError::ProfileVersion)
        );
    }
    let first = decide_profile(&state, &members, profile_command(1, id(2), id(7))).unwrap();
    evolve_workbench(&mut state, &DomainEvent::TopicProfileRevised(first));
    assert_eq!(state.product_owner, Some(id(2)));
    // The next revision keeps the content ids and advances exactly one version.
    assert_eq!(
        decide_profile(&state, &members, profile_command(1, id(2), id(7))),
        Err(TopicWorkbenchError::ProfileVersion)
    );
    let mut other_content = profile_command(2, id(2), id(7));
    other_content.constraints = r(99, 2);
    assert_eq!(
        decide_profile(&state, &members, other_content),
        Err(TopicWorkbenchError::ProfileVersion)
    );
    let mut no_reason = profile_command(2, id(2), id(7));
    no_reason.reason = r(30, 0);
    assert_eq!(
        decide_profile(&state, &members, no_reason),
        Err(TopicWorkbenchError::InvalidContentReference)
    );
    assert_eq!(
        decide_profile(
            &TopicWorkbenchState::default(),
            &members,
            profile_command(1, id(2), id(7))
        ),
        Err(TopicWorkbenchError::TopicMismatch)
    );
    let second = decide_profile(&state, &members, profile_command(2, id(2), id(7))).unwrap();
    assert_eq!(second.requirements, r(20, 2));
    evolve_workbench(&mut state, &DomainEvent::TopicProfileRevised(second));
    assert_eq!(state.profile.as_ref().unwrap().requirements, r(20, 2));
}

#[test]
fn only_the_current_owner_reassigns_the_product_owner_and_only_to_a_member() {
    let mut state = opened_state();
    let members: std::collections::BTreeSet<Uuid> = [id(2), id(7), id(8)].into_iter().collect();
    // A member who is not the owner cannot hand the ownership to anyone, themselves included.
    for target in [id(7), id(8)] {
        assert_eq!(
            decide_profile(&state, &members, profile_command(1, target, id(7))),
            Err(TopicWorkbenchError::OwnerChangeNotByOwner)
        );
    }
    // The owner cannot name a non-member.
    assert_eq!(
        decide_profile(&state, &members, profile_command(1, id(9), id(2))),
        Err(TopicWorkbenchError::OwnerNotMember)
    );
    // The owner names another member.
    let handed = decide_profile(&state, &members, profile_command(1, id(7), id(2))).unwrap();
    assert_eq!(handed.product_owner, id(7));
    evolve_workbench(&mut state, &DomainEvent::TopicProfileRevised(handed));
    assert_eq!(state.product_owner, Some(id(7)));
    // The former owner is an ordinary member now; the new owner decides.
    assert_eq!(
        decide_profile(&state, &members, profile_command(2, id(8), id(2))),
        Err(TopicWorkbenchError::OwnerChangeNotByOwner)
    );
    assert!(decide_profile(&state, &members, profile_command(2, id(8), id(7))).is_ok());
    // Keeping the owner needs no ownership and no membership of the owner.
    let without_owner: std::collections::BTreeSet<Uuid> = [id(2), id(8)].into_iter().collect();
    assert!(decide_profile(&state, &without_owner, profile_command(2, id(7), id(2))).is_ok());
}
