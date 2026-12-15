// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
// Reading and writing the Git golden files is test-side I/O, not domain logic.
#![allow(clippy::disallowed_methods)]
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
                    git: None,
                    conversation: None,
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
                    git: None,
                    conversation: None,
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
                    git: None,
                    conversation: None,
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
                    git: None,
                    conversation: None,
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
                    git: None,
                    conversation: None,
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

fn git_id(digit: char) -> GitObjectId {
    GitObjectId::parse(&digit.to_string().repeat(40)).expect("a valid git object id")
}

fn git_registered(unconfirmed: bool) -> MaterialRegistered {
    MaterialRegistered {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(70),
        title: r(71, 1),
        body: r(72, 1),
        original_location: Some(r(73, 1)),
        source_revision: (!unconfirmed).then(|| r(74, 1)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Git,
            connection: "fake-git".into(),
            provider: r(75, 1),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: (!unconfirmed).then_some(ConnectorVersion::GitCommit),
            format: (!unconfirmed).then_some(OnlineFormat::Markdown),
            body_sha256: (!unconfirmed).then(|| ContentDigest::of(b"# Guide\n")),
            issue: unconfirmed.then_some(ConnectorIssue::NotAFile),
            revision: None,
            grant: Some(id(60)),
            git: Some(GitSource {
                reference: if unconfirmed {
                    GitReference::Tag(r(76, 1))
                } else {
                    GitReference::Branch(r(76, 1))
                },
                pin: (!unconfirmed).then(|| GitPin {
                    commit: git_id('a'),
                    blob: git_id('b'),
                    committed_at_micros: 1_699_999_000_000_000,
                }),
            }),
            conversation: None,
        }),
    }
}

/// The Git goldens are additive: `IDEAPOT_UPDATE_GOLDEN=1` writes a missing
/// file, a plain run only compares.
#[test]
fn git_material_events_have_additive_static_goldens() {
    let cases = [
        (
            "workbench_material_registered_git",
            DomainEvent::MaterialRegistered(git_registered(false)),
        ),
        (
            "workbench_material_registered_git_unconfirmed",
            DomainEvent::MaterialRegistered(git_registered(true)),
        ),
    ];
    let update = std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some();
    for (name, event) in cases {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(format!("{name}.canonical.hex"));
        let rendered = encode_hex(&event);
        if update {
            std::fs::write(&path, format!("{rendered}\n")).expect("write golden vector");
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("missing vector {name} ({error}); run with IDEAPOT_UPDATE_GOLDEN=1")
        });
        assert_eq!(committed.trim(), rendered, "{name}");
    }
}

#[test]
fn git_source_json_round_trips_and_web_json_carries_no_git_key() {
    let git = git_registered(false);
    let json = serde_json::to_string(&git).unwrap();
    assert!(json.contains("\"git\""), "{json}");
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
        git
    );

    let mut web = git_registered(false);
    let source = web.connector.as_mut().unwrap();
    source.kind = ConnectorKind::Web;
    source.version = Some(ConnectorVersion::ETag);
    source.git = None;
    let json = serde_json::to_string(&web).unwrap();
    assert!(!json.contains("\"git\""), "{json}");
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
        web
    );
}

fn slack_registered(
    unit: ConversationUnit,
    boundary: SourceBoundary,
    issue: Option<ConnectorIssue>,
) -> MaterialRegistered {
    let read = issue.is_none();
    MaterialRegistered {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(80),
        title: r(81, 1),
        body: r(82, 1),
        original_location: Some(r(83, 1)),
        source_revision: read.then(|| r(84, 1)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Slack,
            connection: "fake-slack".into(),
            provider: r(85, 1),
            boundary,
            collected_at_micros: 1_700_000_000_000_000,
            version: read.then_some(ConnectorVersion::ContentDigest),
            format: read.then_some(OnlineFormat::Conversation),
            body_sha256: read.then(|| ContentDigest::of(b"Slack conversation in #design")),
            issue,
            revision: None,
            grant: Some(id(60)),
            git: None,
            conversation: Some(ConversationSource {
                unit,
                scope: r(86, 1),
                label: r(87, 1),
                messages: if read { 4 } else { 0 },
                speakers: if read { 3 } else { 0 },
            }),
        }),
    }
}

/// The Slack goldens are additive: `IDEAPOT_UPDATE_GOLDEN=1` writes a missing
/// file, a plain run only compares.
#[test]
fn slack_material_events_have_additive_static_goldens() {
    let cases = [
        (
            "workbench_material_registered_slack_thread",
            slack_registered(
                ConversationUnit::Thread,
                SourceBoundary::PrivateChannel,
                None,
            ),
        ),
        (
            "workbench_material_registered_slack_window",
            slack_registered(
                ConversationUnit::Window,
                SourceBoundary::PublicChannel,
                None,
            ),
        ),
        (
            "workbench_material_registered_slack_unconfirmed",
            slack_registered(
                ConversationUnit::Thread,
                SourceBoundary::PrivateChannel,
                Some(ConnectorIssue::ProviderError),
            ),
        ),
    ];
    let update = std::env::var_os("IDEAPOT_UPDATE_GOLDEN").is_some();
    for (name, event) in cases {
        assert!(event.connector_is_consistent(), "{name}");
        let event = DomainEvent::MaterialRegistered(event);
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(format!("{name}.canonical.hex"));
        let rendered = encode_hex(&event);
        if update {
            std::fs::write(&path, format!("{rendered}\n")).expect("write golden vector");
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("missing vector {name} ({error}); run with IDEAPOT_UPDATE_GOLDEN=1")
        });
        assert_eq!(committed.trim(), rendered, "{name}");
    }
}

#[test]
fn slack_source_json_round_trips_and_other_kinds_carry_no_conversation_key() {
    let slack = slack_registered(
        ConversationUnit::Window,
        SourceBoundary::PublicChannel,
        None,
    );
    let json = serde_json::to_string(&slack).unwrap();
    assert!(json.contains("\"conversation\""), "{json}");
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
        slack
    );
    // A Git source (and so every non-Slack one) stores no conversation key.
    let git = git_registered(false);
    let json = serde_json::to_string(&git).unwrap();
    assert!(!json.contains("\"conversation\""), "{json}");
    assert_eq!(
        serde_json::from_str::<MaterialRegistered>(&json).unwrap(),
        git
    );
}
