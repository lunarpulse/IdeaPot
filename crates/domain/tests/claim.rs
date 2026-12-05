// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The server-internal AI draft lineage of a recorded claim.
use ideapot_domain::{
    canonicalize,
    claim::{
        decide_record, ClaimError, ClaimRecorded, ClaimState, ContributionForm, EpistemicState,
        RecordClaim,
    },
    topic::ContentRef,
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

fn record(origin: Option<ContentRef>) -> RecordClaim {
    RecordClaim {
        claim_id: id(3),
        topic_id: id(1),
        body: r(4, 1),
        form: ContributionForm::Opinion,
        state: EpistemicState::Uncertainty,
        evidence: vec![],
        condition: None,
        scope: None,
        review_result: None,
        contributor: id(2),
        interprets: Vec::new(),
        proposal_origin: origin,
    }
}

/// The position of a length-prefixed canonical map key in the bytes.
fn key_position(bytes: &[u8], name: &str) -> Option<usize> {
    let mut needle = (name.len() as u64).to_be_bytes().to_vec();
    needle.extend_from_slice(name.as_bytes());
    bytes
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
}

#[test]
fn origin_is_copied_from_the_command_and_zero_version_is_invalid() {
    let plain = decide_record(&ClaimState::default(), record(None)).unwrap();
    assert_eq!(plain.proposal_origin, None);
    let adopted = decide_record(&ClaimState::default(), record(Some(r(9, 2)))).unwrap();
    assert_eq!(adopted.proposal_origin, Some(r(9, 2)));
    assert_eq!(
        decide_record(&ClaimState::default(), record(Some(r(9, 0)))),
        Err(ClaimError::InvalidContentReference)
    );
}

#[test]
fn absent_origin_keeps_canonical_and_serde_bytes_and_present_origin_is_encoded() {
    let plain = decide_record(&ClaimState::default(), record(None)).unwrap();
    let adopted = decide_record(&ClaimState::default(), record(Some(r(9, 2)))).unwrap();

    assert_eq!(
        key_position(canonicalize(&plain).as_bytes(), "proposal_origin"),
        None
    );
    let adopted_bytes = canonicalize(&adopted);
    assert!(key_position(adopted_bytes.as_bytes(), "proposal_origin").is_some());
    assert_ne!(canonicalize(&plain).as_bytes(), adopted_bytes.as_bytes());

    let plain_json = serde_json::to_string(&plain).unwrap();
    assert!(!plain_json.contains("proposal_origin"));
    assert_eq!(
        serde_json::from_str::<ClaimRecorded>(&plain_json).unwrap(),
        plain
    );
    let adopted_json = serde_json::to_string(&adopted).unwrap();
    assert!(adopted_json.contains("proposal_origin"));
    assert_eq!(
        serde_json::from_str::<ClaimRecorded>(&adopted_json).unwrap(),
        adopted
    );
}
