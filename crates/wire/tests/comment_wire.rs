// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 1.9 wire DTO round-trip tests (AC2 — byte-identical wire representation).
//!
//! These verify that `CommentAnchoredWire`, `CommentAnchorWire`,
//! `TextQuoteSelectorWire`, and `TextPositionSelectorWire` round-trip through
//! `serde_json` without data loss.

use ideapot_wire::{
    CommentAnchorWire, CommentAnchoredWire, TextPositionSelectorWire, TextQuoteSelectorWire,
};
use uuid::Uuid;

fn test_anchor_wire() -> CommentAnchorWire {
    CommentAnchorWire {
        anchor_id: "a1b2c3d4e5f6".to_owned(),
        text_quote: TextQuoteSelectorWire {
            exact: "selected text here".to_owned(),
            prefix: "some prefix context chars ".to_owned(),
            suffix: " some suffix context chars".to_owned(),
        },
        text_position: TextPositionSelectorWire { start: 10, end: 28 },
    }
}

fn test_comment_anchored_wire() -> CommentAnchoredWire {
    CommentAnchoredWire {
        comment_id: Uuid::from_u128(0x2222_0001),
        artifact_id: Uuid::from_u128(0xAAAA_0001),
        author_id: "dev-stub-user".to_owned(),
        body: "This paragraph needs **clarification**.".to_owned(),
        anchor: test_anchor_wire(),
        parent_id: None,
    }
}

#[test]
fn comment_anchored_wire_round_trips() {
    let original = test_comment_anchored_wire();
    let json = serde_json::to_string(&original).expect("serialize should succeed");
    let deserialized: CommentAnchoredWire =
        serde_json::from_str(&json).expect("deserialize should succeed");
    assert_eq!(
        original, deserialized,
        "round-trip must preserve all fields"
    );
}

#[test]
fn comment_anchor_wire_all_selectors_round_trip() {
    let original = test_anchor_wire();
    let json = serde_json::to_string(&original).expect("serialize anchor");
    let deserialized: CommentAnchorWire = serde_json::from_str(&json).expect("deserialize anchor");

    assert_eq!(original, deserialized);
    assert_eq!(original.text_quote.exact, deserialized.text_quote.exact);
    assert_eq!(original.text_quote.prefix, deserialized.text_quote.prefix);
    assert_eq!(original.text_quote.suffix, deserialized.text_quote.suffix);
    assert_eq!(
        original.text_position.start,
        deserialized.text_position.start
    );
    assert_eq!(original.text_position.end, deserialized.text_position.end);
}

#[test]
fn comment_anchored_wire_with_parent_id_round_trips() {
    let mut original = test_comment_anchored_wire();
    original.parent_id = Some(Uuid::from_u128(0x3333_0001));

    let json = serde_json::to_string(&original).expect("serialize");
    let deserialized: CommentAnchoredWire = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(original.parent_id, deserialized.parent_id);
}

#[test]
fn comment_anchored_wire_none_parent_id_omitted() {
    let original = test_comment_anchored_wire();
    assert_eq!(original.parent_id, None);

    let json = serde_json::to_string(&original).expect("serialize");
    // skip_serializing_if omits the field when None.
    assert!(
        !json.contains("\"parent_id\""),
        "None parent_id must be omitted from JSON, got: {json}"
    );

    let deserialized: CommentAnchoredWire = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(deserialized.parent_id, None);
}

#[test]
fn text_quote_selector_wire_serializes_all_fields() {
    let tqs = TextQuoteSelectorWire {
        exact: "the text".to_owned(),
        prefix: "before ".to_owned(),
        suffix: " after".to_owned(),
    };
    let json = serde_json::to_string(&tqs).expect("serialize");
    assert!(json.contains("\"exact\""), "exact field must be present");
    assert!(json.contains("\"prefix\""), "prefix field must be present");
    assert!(json.contains("\"suffix\""), "suffix field must be present");
}
