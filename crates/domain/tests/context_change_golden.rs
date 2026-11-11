// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{
    alignment::AlignmentInvalidated,
    canonicalize,
    source::{
        ExtractionIssue, ExtractionState, InputChannel, MaterialAttachment, MaterialRevised,
        PDF_MEDIA_TYPE,
    },
    topic::{ContentRef, TopicContextAdvanced},
    DomainEvent,
};
use ideapot_kernel::blob::{BlobKey, BlobRef};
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
fn context_events_replay_static_canonical_goldens() {
    let cases = [
        (
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: id(2),
                topic_id: id(1),
                version: 4,
                body: r(3),
                reason: r(4),
                revised_by: id(5),
                attachment: None,
                connector: None,
            }),
            include_str!("golden/material_revised.canonical.hex"),
        ),
        (
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: id(2),
                topic_id: id(1),
                version: 2,
                body: r(3),
                reason: r(4),
                revised_by: id(5),
                attachment: Some(MaterialAttachment {
                    channel: InputChannel::Pdf,
                    blob: BlobRef::of(BlobKey(id(7)), b"%PDF-1.7\n%%EOF\n"),
                    media_type: PDF_MEDIA_TYPE.into(),
                    extraction: ExtractionState::Unconfirmed,
                    extraction_issue: Some(ExtractionIssue::PageWithoutText),
                }),
                connector: None,
            }),
            include_str!("golden/material_revised_pdf.canonical.hex"),
        ),
        (
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(1),
                material_id: Some(id(2)),
                material_version: Some(4),
                cause: None,
                advanced_by: id(5),
            }),
            include_str!("golden/topic_context_advanced.canonical.hex"),
        ),
        (
            DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
                schema_version: 1,
                alignment_id: id(6),
                topic_id: id(1),
                member: id(5),
                topic_version: 8,
                material_id: Some(id(2)),
                material_version: Some(4),
                cause: None,
            }),
            include_str!("golden/alignment_invalidated.canonical.hex"),
        ),
    ];
    for (event, expected) in cases.iter() {
        let actual: String = canonicalize(event)
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(actual, expected.trim());
    }
}
