// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AnchoringPort application tests — Story 2.3 Task 6.
//!
//! Anchoring is a separate event-sourced FSM: facts are valid before anchoring,
//! receipts are recorded as facts, and replay must consume the recorded receipt
//! without calling the external anchoring seam.

#![allow(clippy::expect_used)]

use ideapot_adapters::anchoring::FailingAnchoring;
use ideapot_application::{
    ports::anchoring::{AnchorRequest, AnchoringError},
    services::anchoring::{record_anchor_receipt, replay_anchor_receipts},
    testkit::panic_adapters::PanicAnchoring,
    AnchorReceiptRecorded, DomainEvent,
};
use ideapot_kernel::canonical::Hash;

#[tokio::test]
async fn anchoring_failure_surfaces_typed_error_and_records_no_fake_receipt() {
    let request = test_request();
    let anchoring = FailingAnchoring::new("rekor unavailable");

    let result = record_anchor_receipt(&anchoring, request).await;

    match result {
        Err(AnchoringError::Unavailable(message)) => assert_eq!(
            message, "rekor unavailable",
            "the caller must see the typed anchoring failure reason"
        ),
        Ok(DomainEvent::AnchorReceiptRecorded(recorded)) => {
            panic!("anchoring failure must not silently record a fake receipt: {recorded:?}")
        }
        Ok(other) => panic!("anchoring failure must not record any domain event: {other:?}"),
        Err(other) => panic!("expected AnchoringError::Unavailable, got {other:?}"),
    }
}

#[test]
fn replaying_recorded_anchor_receipts_uses_fact_without_calling_anchoring_port() {
    let recorded = test_recorded_fact();
    let events = vec![DomainEvent::AnchorReceiptRecorded(recorded.clone())];
    let panic_anchoring = PanicAnchoring;

    let replayed = replay_anchor_receipts(&events, &panic_anchoring)
        .expect("replay consumes recorded anchor receipts without dialing the port");

    assert_eq!(
        replayed,
        vec![recorded],
        "replay must return the event-sourced receipt fact verbatim"
    );
}

fn test_request() -> AnchorRequest {
    AnchorRequest {
        target_hash: Hash::from_bytes([0xAB; 32]),
        anchor_kind: "rekor:testnet".to_owned(),
    }
}

fn test_recorded_fact() -> AnchorReceiptRecorded {
    AnchorReceiptRecorded {
        target_hash: test_request().target_hash,
        anchor_kind: "rekor:testnet".to_owned(),
        receipt: b"rekor:testnet:abababababababababababababababababababababababababababababababab"
            .to_vec(),
    }
}
