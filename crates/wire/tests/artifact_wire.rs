use std::collections::BTreeMap;

use ideapot_wire::{
    ArtifactImportedWire, ArtifactVersionCreatedWire, BlockTypeWire, SourceKindWire, SourceRefWire,
    SpanAnchorWire,
};
use uuid::Uuid;

fn sample_source_ref() -> SourceRefWire {
    SourceRefWire {
        kind: SourceKindWire::LocalFile,
        uri: "/tmp/doc.md".to_owned(),
        content_hash: "abcd".to_owned(),
    }
}

fn sample_span_anchors() -> Vec<SpanAnchorWire> {
    vec![
        SpanAnchorWire {
            anchor_id: "a1b2c3".to_owned(),
            block_type: BlockTypeWire::Heading { level: 1 },
            content_preview: "Title".to_owned(),
            offset: 0,
        },
        SpanAnchorWire {
            anchor_id: "d4e5f6".to_owned(),
            block_type: BlockTypeWire::Paragraph,
            content_preview: "Body text".to_owned(),
            offset: 12,
        },
    ]
}

#[test]
fn artifact_imported_wire_round_trips() {
    let mut metadata = BTreeMap::new();
    metadata.insert("title".to_owned(), "My Doc".to_owned());

    let original = ArtifactImportedWire {
        artifact_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
        content_hash: "deadbeef".to_owned(),
        markdown_body: "# Hello".to_owned(),
        metadata,
        source_ref: sample_source_ref(),
        span_anchors: sample_span_anchors(),
        title: Some("My Doc".to_owned()),
        version_number: 1,
    };

    let json = serde_json::to_string(&original).expect("serialize");
    let round_tripped: ArtifactImportedWire = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(original, round_tripped);
}

#[test]
fn artifact_version_created_wire_round_trips() {
    let mut metadata = BTreeMap::new();
    metadata.insert("title".to_owned(), "My Doc".to_owned());
    metadata.insert("status".to_owned(), "draft".to_owned());

    let original = ArtifactVersionCreatedWire {
        artifact_id: Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888),
        content_hash: "cafebabe".to_owned(),
        markdown_body: "# Hello\n\nUpdated.".to_owned(),
        metadata,
        source_ref: sample_source_ref(),
        span_anchors: sample_span_anchors(),
        title: Some("My Doc".to_owned()),
        version_number: 2,
    };

    let json = serde_json::to_string(&original).expect("serialize");
    let round_tripped: ArtifactVersionCreatedWire =
        serde_json::from_str(&json).expect("deserialize");
    assert_eq!(original, round_tripped);
}

#[test]
fn block_type_heading_wire_round_trips() {
    let original = BlockTypeWire::Heading { level: 2 };
    let json = serde_json::to_string(&original).expect("serialize");
    let round_tripped: BlockTypeWire = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(original, round_tripped);
    assert!(json.contains("\"kind\""));
    assert!(json.contains("\"level\""));
}
