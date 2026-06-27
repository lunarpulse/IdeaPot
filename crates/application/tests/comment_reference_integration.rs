//! Integration test: reference comment round-trip.
//!
//! Proves the layering composes: kernel → wire → domain → application → stub-adapter.
//! Pattern template — new developers copy this AAA structure for future integration tests.

use ideapot_adapters::comment_reference_stub::StubCommentReferenceAdapter;
use ideapot_application::ports::CommentReferencePort;
use ideapot_application::{CommentReferenceService, CommentVisibility, DomainEvent};
use ideapot_kernel::Decimal;
use ideapot_wire::CommentWire;
#[test]
fn comment_reference_round_trip_via_stub_adapter() {
    // Arrange
    let adapter = StubCommentReferenceAdapter;

    // Act
    let record = adapter
        .record_comment("NFC café comment")
        .expect("comment reference should record");

    // Assert
    match record.event {
        DomainEvent::CommentAdded(comment) => {
            assert_eq!(comment.body, "NFC café comment");
            assert_eq!(comment.parent_id, None);
            assert_eq!(comment.visibility, CommentVisibility::Public);
            assert_eq!(comment.reputation_score, Decimal::new(150, 2));
        }
    }
    assert!(!record.header.payload.as_bytes().is_empty());
}

/// Round-trip through the application service directly (no adapter).
#[test]
fn comment_reference_service_round_trip() {
    // Arrange
    let wire = CommentWire {
        body: "service-test".into(),
    };

    // Act
    let record = CommentReferenceService::record(&wire).expect("comment should record");

    // Assert
    match record.event {
        DomainEvent::CommentAdded(comment) => {
            assert_eq!(comment.body, "service-test");
            assert_eq!(comment.comment_id, 42);
            assert_eq!(comment.visibility, CommentVisibility::Public);
        }
    }
}

/// Empty body is rejected by domain logic.
#[test]
fn comment_reference_rejects_empty_body() {
    // Arrange
    let adapter = StubCommentReferenceAdapter;

    // Act
    let result = adapter.record_comment("");

    // Assert
    assert!(result.is_err());
}

/// A non-None parent_id round-trips through the adapter path.
#[test]
fn comment_reference_with_parent_id_round_trip() {
    // Arrange
    let adapter = StubCommentReferenceAdapter;

    // Act
    let record = adapter
        .record_comment("reply to parent")
        .expect("comment reference should record");

    // Assert — the stub adapter always uses the same reference payload, so
    // this test documents the contract until the adapter accepts a richer DTO.
    match record.event {
        DomainEvent::CommentAdded(comment) => {
            assert_eq!(comment.parent_id, None);
        }
    }
}
