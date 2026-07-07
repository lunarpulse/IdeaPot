// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Deterministic anchoring adapter tests — Story 2.3 Task 6.
//!
//! Live Rekor/network anchoring is intentionally out of scope here. These tests
//! pin the local deterministic adapter used by anchoring chaos tests.

#![allow(clippy::expect_used)]

use ideapot_adapters::anchoring::DeterministicAnchoring;
use ideapot_application::ports::anchoring::{AnchorRequest, AnchoringPort};
use ideapot_kernel::canonical::Hash;

#[tokio::test]
async fn deterministic_anchoring_returns_stable_receipt_for_same_target_hash_and_chain() {
    let anchoring = DeterministicAnchoring::default();
    let request = AnchorRequest {
        target_hash: Hash::from_bytes([0xAB; 32]),
        anchor_kind: "rekor:testnet".to_owned(),
    };

    let first = anchoring
        .anchor(request.clone())
        .await
        .expect("deterministic anchoring adapter returns a receipt");
    let second = anchoring
        .anchor(request.clone())
        .await
        .expect("same target hash and chain remains anchorable");

    assert_eq!(
        first, second,
        "same target hash and chain must produce a stable deterministic receipt"
    );
    assert_eq!(first.target_hash, request.target_hash);
    assert_eq!(first.anchor_kind, request.anchor_kind);
    assert_eq!(
        first.receipt,
        format!("{}:{}", request.anchor_kind, request.target_hash).into_bytes(),
        "the deterministic receipt bytes are the outcome that gets event-sourced"
    );
    assert_eq!(
        anchoring.requests(),
        vec![request.clone(), request],
        "the deterministic fake records every external anchoring request for chaos assertions"
    );
}

#[test]
fn deterministic_anchoring_records_requests_without_claiming_meta_loop() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime for anchoring two-pole test");

    rt.block_on(async {
        let anchoring = DeterministicAnchoring::default();
        let request = AnchorRequest {
            target_hash: Hash::from_bytes([0xCD; 32]),
            anchor_kind: "rekor:testnet".to_owned(),
        };

        let first = anchoring
            .anchor(request.clone())
            .await
            .expect("real deterministic anchoring adapter returns a receipt");
        let second = anchoring
            .anchor(request.clone())
            .await
            .expect("same target hash and anchor kind remains anchorable");

        assert_eq!(first, second, "GREEN pole: real adapter is deterministic");
        assert_eq!(
            anchoring.requests(),
            vec![request.clone(), request],
            "RED pole target: a mutant adapter that fails to record requests loses meta-loop evidence",
        );
    });
}
