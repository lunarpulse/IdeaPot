// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! NotificationPort contract tests — Story 1.5b Task 6.
//!
//! Proves AC1: a notification kind is expressible as data-driven payload
//! (`kind` + structured body) WITHOUT editing the port. `new_kind_without_port_edit`
//! constructs a kind that does not exist in `notification.rs` and sends it
//! through the stub — the compilation itself is the structural proof that
//! `NotificationKind` is an opaque string newtype, not a closed enum.

#![allow(clippy::unwrap_used)]

use ideapot_application::ports::notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationKind, NotificationPayload,
    NotificationPort,
};
use ideapot_application::testkit::notification_stub::StubNotificationPort;

/// Core AC1 proof: a kind defined NOWHERE in `notification.rs` is constructed
/// inline, packaged with a structured body, and round-tripped through the
/// `StubNotificationPort`. If `NotificationKind` were a closed enum this test
/// would fail to compile without editing the port file.
#[tokio::test]
async fn new_kind_without_port_edit() {
    let kind = NotificationKind::new("future_epic_kind_e8_lazy_consensus_passed");
    let body = NotificationBody::new()
        .with_field("round_id", FieldValue::Text("round-42".to_string()))
        .with_field("deadline_ms", FieldValue::Integer(1_700_000_000_000))
        .with_field("eligible", FieldValue::Bool(true));
    let payload = NotificationPayload {
        kind,
        body,
        recipient_id: "actor:alice".to_string(),
    };

    let stub = StubNotificationPort::new();
    let status = stub
        .notify(payload)
        .await
        .expect("stub notify returns Ok with configured status");
    assert_eq!(status, DeliveryStatus::Queued);

    let calls = stub.calls();
    assert_eq!(calls.len(), 1, "exactly one notification recorded");
    let recorded = &calls[0];
    assert_eq!(
        recorded.kind.as_str(),
        "future_epic_kind_e8_lazy_consensus_passed"
    );
    assert_eq!(recorded.recipient_id, "actor:alice");
    // Body round-trip: each field value survives the port call unchanged.
    assert_eq!(
        recorded.body.get("round_id"),
        Some(&FieldValue::Text("round-42".to_string()))
    );
    assert_eq!(
        recorded.body.get("deadline_ms"),
        Some(&FieldValue::Integer(1_700_000_000_000))
    );
    assert_eq!(
        recorded.body.get("eligible"),
        Some(&FieldValue::Bool(true))
    );
    assert!(!recorded.body.is_empty());
}

/// Body construction, field access, exhaustive `FieldValue` match (no wildcard),
/// and the BTreeMap key-ordering invariant (Pattern-1).
#[test]
fn notification_body_builder() {
    // Insert keys out of order — BTreeMap must surface them sorted.
    let body = NotificationBody::new()
        .with_field("zebra", FieldValue::Text("last".to_string()))
        .with_field("alpha", FieldValue::Integer(1))
        .with_field("mango", FieldValue::Bool(false));

    assert!(!body.is_empty());
    assert!(NotificationBody::new().is_empty());

    // Deterministic iteration order (Pattern-1): keys ascending.
    let keys: Vec<&str> = body.fields().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["alpha", "mango", "zebra"]);

    // Exhaustive match on FieldValue — NO wildcard arm. Adding a variant
    // later forces this test (and every exhaustive site) to be updated.
    let mut text_count = 0;
    let mut int_count = 0;
    let mut bool_count = 0;
    for value in body.fields().values() {
        match value {
            FieldValue::Text(_) => text_count += 1,
            FieldValue::Integer(_) => int_count += 1,
            FieldValue::Bool(_) => bool_count += 1,
        }
    }
    assert_eq!((text_count, int_count, bool_count), (1, 1, 1));

    assert_eq!(body.get("alpha"), Some(&FieldValue::Integer(1)));
    assert_eq!(body.get("missing"), None);
}

/// `with_status` configures the returned status; default returns `Queued`.
#[tokio::test]
async fn stub_returns_configurable_status() {
    let payload = NotificationPayload {
        kind: NotificationKind::new("k"),
        body: NotificationBody::new(),
        recipient_id: "x".to_string(),
    };

    let default_stub = StubNotificationPort::new();
    assert_eq!(
        default_stub.notify(payload.clone()).await.unwrap(),
        DeliveryStatus::Queued,
        "default stub returns Queued"
    );

    let confirmed = StubNotificationPort::new().with_status(DeliveryStatus::Confirmed);
    assert_eq!(
        confirmed.notify(payload).await.unwrap(),
        DeliveryStatus::Confirmed,
        "configured stub returns Confirmed"
    );
}

/// All five `DeliveryStatus` variants are pairwise distinct — the FSM states
/// must be distinguishable for the D9 "silence ≠ yes" consent gate.
#[test]
fn delivery_status_values_distinct() {
    let states = [
        DeliveryStatus::Queued,
        DeliveryStatus::Sent,
        DeliveryStatus::Delivered,
        DeliveryStatus::Confirmed,
        DeliveryStatus::Failed,
    ];
    assert_eq!(states.len(), 5, "exactly five delivery-status states");
    for i in 0..states.len() {
        for j in (i + 1)..states.len() {
            assert_ne!(
                states[i], states[j],
                "FSM states must be pairwise distinct"
            );
        }
    }
}

/// `NotificationKind` Display/debug representation is the kind string itself.
#[test]
fn notification_kind_display() {
    let kind = NotificationKind::new("test_kind");
    assert_eq!(kind.to_string(), "test_kind");
    assert_eq!(kind.as_str(), "test_kind");
}

/// Multiple distinct notifications are recorded in call order.
#[tokio::test]
async fn stub_records_multiple_calls() {
    let stub = StubNotificationPort::new();
    for n in 0..3i64 {
        let payload = NotificationPayload {
            kind: NotificationKind::new(format!("kind-{n}")),
            body: NotificationBody::new().with_field("seq", FieldValue::Integer(n)),
            recipient_id: format!("actor:{n}"),
        };
        stub.notify(payload).await.unwrap();
    }

    let calls = stub.calls();
    assert_eq!(calls.len(), 3, "all three calls recorded");
    assert_eq!(calls[0].kind.as_str(), "kind-0");
    assert_eq!(calls[1].kind.as_str(), "kind-1");
    assert_eq!(calls[2].kind.as_str(), "kind-2");
}
