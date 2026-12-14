// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{canonicalize, claim::*, source::*, topic::*, DomainEvent};
use ideapot_kernel::blob::{BlobKey, BlobRef, ContentDigest};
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

fn encode_hex(event: &DomainEvent) -> String {
    canonicalize(event)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn workbench_events_replay_static_canonical_goldens() {
    let cases = [
        (
            "workbench_topic_purpose_revised",
            DomainEvent::TopicPurposeRevised(TopicPurposeRevised {
                schema_version: 1,
                topic_id: id(1),
                purpose: r(3, 2),
                reason: r(4, 1),
                revised_by: id(2),
            }),
            include_str!("golden/workbench_topic_purpose_revised.canonical.hex"),
        ),
        (
            "workbench_topic_invariant_proposed",
            DomainEvent::TopicInvariantProposed(TopicInvariantProposed {
                schema_version: 1,
                topic_id: id(1),
                invariant_id: id(5),
                statement: r(6, 1),
                source: r(7, 1),
                applicability: r(8, 1),
                proposed_by: id(2),
            }),
            include_str!("golden/workbench_topic_invariant_proposed.canonical.hex"),
        ),
        (
            "workbench_topic_invariant_revised",
            DomainEvent::TopicInvariantRevised(TopicInvariantRevised {
                schema_version: 1,
                topic_id: id(1),
                invariant_id: id(5),
                statement: r(6, 1),
                source: r(7, 1),
                applicability: r(8, 1),
                reason: r(4, 1),
                revised_by: id(2),
            }),
            include_str!("golden/workbench_topic_invariant_revised.canonical.hex"),
        ),
        (
            "workbench_material_registered",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(9),
                title: r(10, 1),
                body: r(11, 1),
                original_location: Some(r(12, 1)),
                source_revision: Some(r(13, 1)),
                authored_at_micros: Some(-15),
                audience: MaterialAudience::Registrant,
                registered_by: id(2),
                attachment: None,
                offline: None,
                connector: None,
            }),
            include_str!("golden/workbench_material_registered.canonical.hex"),
        ),
        (
            "workbench_material_registered_pdf",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(19),
                title: r(20, 1),
                body: r(21, 1),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(2),
                attachment: Some(MaterialAttachment {
                    channel: InputChannel::Pdf,
                    blob: BlobRef::of(BlobKey(id(22)), b"%PDF-1.4\n%%EOF\n"),
                    media_type: PDF_MEDIA_TYPE.into(),
                    extraction: ExtractionState::Unconfirmed,
                    extraction_issue: None,
                }),
                offline: None,
                connector: None,
            }),
            include_str!("golden/workbench_material_registered_pdf.canonical.hex"),
        ),
        (
            "workbench_material_registered_docx",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(23),
                title: r(24, 1),
                body: r(25, 1),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(2),
                attachment: Some(MaterialAttachment {
                    channel: InputChannel::Docx,
                    blob: BlobRef::of(BlobKey(id(26)), b"PK\x03\x04docx"),
                    media_type: DOCX_MEDIA_TYPE.into(),
                    extraction: ExtractionState::Extracted,
                    extraction_issue: None,
                }),
                offline: None,
                connector: None,
            }),
            include_str!("golden/workbench_material_registered_docx.canonical.hex"),
        ),
        (
            "workbench_material_registered_image",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(27),
                title: r(28, 1),
                body: r(29, 1),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(2),
                attachment: Some(MaterialAttachment {
                    channel: InputChannel::Image,
                    blob: BlobRef::of(BlobKey(id(30)), b"\x89PNG\r\n\x1a\nimage"),
                    media_type: PNG_MEDIA_TYPE.into(),
                    extraction: ExtractionState::Unconfirmed,
                    extraction_issue: Some(ExtractionIssue::ContributorInterpretation),
                }),
                offline: None,
                connector: None,
            }),
            include_str!("golden/workbench_material_registered_image.canonical.hex"),
        ),
        (
            "workbench_material_registered_offline",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(31),
                title: r(32, 1),
                body: r(33, 1),
                original_location: None,
                source_revision: None,
                authored_at_micros: Some(1_700_000_000_000_000),
                audience: MaterialAudience::TopicMembers,
                registered_by: id(2),
                attachment: None,
                offline: Some(OfflineRecord {
                    kind: OfflineKind::Missing,
                    participation_context: r(34, 1),
                }),
                connector: None,
            }),
            include_str!("golden/workbench_material_registered_offline.canonical.hex"),
        ),
        (
            "workbench_material_registered_web",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(35),
                title: r(36, 1),
                body: r(37, 1),
                original_location: Some(r(38, 1)),
                source_revision: Some(r(39, 1)),
                authored_at_micros: None,
                audience: MaterialAudience::Registrant,
                registered_by: id(2),
                attachment: None,
                offline: None,
                connector: Some(ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-docs".into(),
                    provider: r(40, 1),
                    boundary: SourceBoundary::ConnectionInternal,
                    collected_at_micros: 1_700_000_000_000_000,
                    version: Some(ConnectorVersion::ETag),
                    format: Some(OnlineFormat::Markdown),
                    body_sha256: Some(ContentDigest::of(b"# Tracer\n")),
                    issue: None,
                    revision: None,
                    grant: None,
                }),
            }),
            include_str!("golden/workbench_material_registered_web.canonical.hex"),
        ),
        (
            "workbench_material_registered_web_granted",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(35),
                title: r(36, 1),
                body: r(37, 1),
                original_location: Some(r(38, 1)),
                source_revision: Some(r(39, 1)),
                authored_at_micros: None,
                audience: MaterialAudience::Registrant,
                registered_by: id(2),
                attachment: None,
                offline: None,
                connector: Some(ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-docs".into(),
                    provider: r(40, 1),
                    boundary: SourceBoundary::ConnectionInternal,
                    collected_at_micros: 1_700_000_000_000_000,
                    version: Some(ConnectorVersion::ETag),
                    format: Some(OnlineFormat::Markdown),
                    body_sha256: Some(ContentDigest::of(b"# Tracer\n")),
                    issue: None,
                    revision: None,
                    grant: Some(id(60)),
                }),
            }),
            include_str!("golden/workbench_material_registered_web_granted.canonical.hex"),
        ),
        (
            "workbench_material_registered_web_unconfirmed",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(41),
                title: r(42, 1),
                body: r(43, 1),
                original_location: Some(r(44, 1)),
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::Registrant,
                registered_by: id(2),
                attachment: None,
                offline: None,
                connector: Some(ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-public".into(),
                    provider: r(45, 1),
                    boundary: SourceBoundary::PublicWeb,
                    collected_at_micros: 1_700_000_000_000_001,
                    version: None,
                    format: None,
                    body_sha256: None,
                    issue: Some(ConnectorIssue::NotFound),
                    revision: None,
                    grant: None,
                }),
            }),
            include_str!("golden/workbench_material_registered_web_unconfirmed.canonical.hex"),
        ),
        (
            "workbench_material_registered_web_credentials_missing",
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                topic_id: id(1),
                material_id: id(41),
                title: r(42, 1),
                body: r(43, 1),
                original_location: Some(r(44, 1)),
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::Registrant,
                registered_by: id(2),
                attachment: None,
                offline: None,
                connector: Some(ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-auth-docs".into(),
                    provider: r(45, 1),
                    boundary: SourceBoundary::ConnectionInternal,
                    collected_at_micros: 1_700_000_000_000_001,
                    version: None,
                    format: None,
                    body_sha256: None,
                    issue: Some(ConnectorIssue::CredentialsMissing),
                    revision: None,
                    grant: None,
                }),
            }),
            include_str!(
                "golden/workbench_material_registered_web_credentials_missing.canonical.hex"
            ),
        ),
        (
            "material_revised_web",
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: id(9),
                topic_id: id(1),
                version: 2,
                body: r(50, 1),
                reason: r(51, 1),
                revised_by: id(2),
                attachment: None,
                connector: Some(ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-docs".into(),
                    provider: r(52, 1),
                    boundary: SourceBoundary::ConnectionInternal,
                    collected_at_micros: 1_700_000_100_000_000,
                    version: Some(ConnectorVersion::ContentDigest),
                    format: Some(OnlineFormat::PlainText),
                    body_sha256: Some(ContentDigest::of(b"again\n")),
                    issue: None,
                    revision: Some(r(53, 1)),
                    grant: None,
                }),
            }),
            include_str!("golden/material_revised_web.canonical.hex"),
        ),
        (
            "workbench_claim_recorded",
            DomainEvent::ClaimRecorded(ClaimRecorded {
                proposal_origin: None,
                schema_version: 1,
                topic_id: id(1),
                claim_id: id(14),
                body: r(15, 1),
                form: ContributionForm::Insight,
                state: EpistemicState::ConditionalAssumption,
                evidence: vec![MaterialCitation {
                    material_id: id(9),
                    version: 1,
                }],
                condition: Some(r(16, 1)),
                scope: None,
                review_result: None,
                contributor: id(2),
                interprets: None,
            }),
            include_str!("golden/workbench_claim_recorded.canonical.hex"),
        ),
        (
            "workbench_claim_reviewed",
            DomainEvent::ClaimReviewed(ClaimReviewed {
                schema_version: 1,
                topic_id: id(1),
                claim_id: id(14),
                state: EpistemicState::VerifiedFact,
                evidence: vec![MaterialCitation {
                    material_id: id(9),
                    version: 1,
                }],
                condition: Some(r(16, 2)),
                result: r(17, 1),
                reviewer: id(2),
                interprets: None,
            }),
            include_str!("golden/workbench_claim_reviewed.canonical.hex"),
        ),
        (
            "workbench_claim_related",
            DomainEvent::ClaimRelated(ClaimRelated {
                schema_version: 1,
                topic_id: id(1),
                claim_id: id(14),
                related_claim_id: id(18),
                kind: RelationKind::Disputes,
                recorded_by: id(2),
            }),
            include_str!("golden/workbench_claim_related.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        let actual = encode_hex(&event);
        assert_eq!(
            actual,
            expected.trim(),
            "canonical golden mismatch for {name}"
        );
    }
}

#[test]
fn existing_material_events_keep_their_stored_json_without_a_connector_key() {
    let event = MaterialRegistered {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(9),
        title: r(10, 1),
        body: r(11, 1),
        original_location: Some(r(12, 1)),
        source_revision: Some(r(13, 1)),
        authored_at_micros: Some(-15),
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: None,
    };
    let json = serde_json::to_string(&event).unwrap();
    assert!(!json.contains("connector"), "{json}");
    let decoded: MaterialRegistered = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}
