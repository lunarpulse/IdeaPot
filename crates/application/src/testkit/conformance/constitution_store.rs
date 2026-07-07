// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ConstitutionStorePort conformance suite (Story 2.3 Task 4).
//!
//! Portable scenarios every content-addressed constitution store must satisfy:
//! - `put` returns `constitution_version(&constitution)`.
//! - duplicate `put` of identical content is idempotent and returns the same hash.
//! - `get(hash)` is a point lookup returning the exact stored constitution.
//! - absent hashes surface typed `ConstitutionStoreError::Missing`.
//! - callers can convert `Missing` to absence before invoking the existing
//!   fail-closed domain resolver, whose panic-on-miss contract prevents fallback
//!   to any ambient "current" constitution.

use std::{collections::HashMap, str::FromStr};

use ideapot_domain::{
    constitution_version, default_constitution_0, resolve_constitution, ApprovalPolicy,
    GroundingFormula, LazyConsensusPolicy, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::{canonical::Hash, Decimal};

use crate::{
    ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort},
    Constitution,
};

/// Run the reusable ConstitutionStorePort conformance scenarios.
///
/// The suite is intentionally narrow: it proves content-addressing and miss
/// semantics only. Signing, anchoring, descent, command authorization, and xtask
/// gates are covered elsewhere.
pub async fn constitution_store_conformance_suite<S>(store: &S)
where
    S: ConstitutionStorePort,
{
    scenario_put_returns_content_hash_and_get_round_trips(store).await;
    scenario_non_default_constitution_round_trips_without_version_drift(store).await;
    scenario_duplicate_put_is_idempotent(store).await;
    scenario_missing_hash_is_typed_and_can_drive_fail_closed_resolver(store).await;
}

async fn scenario_put_returns_content_hash_and_get_round_trips<S>(store: &S)
where
    S: ConstitutionStorePort,
{
    let constitution = default_constitution_0();
    let expected_hash = constitution_version(&constitution);

    let stored_hash = store
        .put(&constitution)
        .await
        .expect("put default constitution must succeed");
    assert_eq!(
        stored_hash, expected_hash,
        "put must key content by constitution_version(canonical Constitution), not by row id or caller-supplied id"
    );

    let fetched = store
        .get(stored_hash)
        .await
        .expect("freshly stored constitution must be retrievable by its content hash");
    assert_eq!(
        fetched, constitution,
        "get(hash) must return the exact stored constitution value, not an ambient current constitution"
    );
}

async fn scenario_non_default_constitution_round_trips_without_version_drift<S>(store: &S)
where
    S: ConstitutionStorePort,
{
    let constitution = non_default_constitution();
    let expected_hash = constitution_version(&constitution);

    let stored_hash = store
        .put(&constitution)
        .await
        .expect("put non-default constitution must succeed");
    assert_eq!(
        stored_hash, expected_hash,
        "put must key non-default content by constitution_version without normalizing it to the seed constitution"
    );

    let fetched = store
        .get(stored_hash)
        .await
        .expect("freshly stored non-default constitution must be retrievable by its content hash");
    assert_eq!(
        fetched, constitution,
        "get(hash) must round-trip non-default decimal policy values exactly"
    );
    assert_eq!(
        constitution_version(&fetched),
        stored_hash,
        "stored and fetched non-default constitution must not drift from its content hash"
    );
}

async fn scenario_duplicate_put_is_idempotent<S>(store: &S)
where
    S: ConstitutionStorePort,
{
    let constitution = default_constitution_0();
    let first_hash = store
        .put(&constitution)
        .await
        .expect("first put must succeed");
    let second_hash = store
        .put(&constitution)
        .await
        .expect("duplicate put of identical content must succeed");

    assert_eq!(
        second_hash, first_hash,
        "duplicate put of identical constitution content must be idempotent and return the original content hash"
    );

    let fetched = store
        .get(first_hash)
        .await
        .expect("idempotently stored constitution must remain retrievable");
    assert_eq!(
        fetched, constitution,
        "idempotent duplicate writes must not corrupt or replace the stored constitution"
    );
}

async fn scenario_missing_hash_is_typed_and_can_drive_fail_closed_resolver<S>(store: &S)
where
    S: ConstitutionStorePort,
{
    let absent_hash = hash_not_equal_to_default_seed();
    let miss = store
        .get(absent_hash)
        .await
        .expect_err("absent constitution hash must not resolve to any fallback/current value");

    assert_missing_hash(miss, absent_hash);

    let absent_lookup: Option<Constitution> = match store.get(absent_hash).await {
        Err(ConstitutionStoreError::Missing(hash)) if hash == absent_hash => None,
        Err(other) => panic!("expected typed Missing for absent hash, got {other:?}"),
        Ok(value) => panic!("absent hash resolved unexpectedly to {value:?}"),
    };
    assert!(
        absent_lookup.is_none(),
        "typed Missing must be convertible to absence for fail-closed callers"
    );

    let empty_store = HashMap::<Hash, Constitution>::new();
    let panic_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = resolve_constitution(&empty_store, absent_hash);
    }));
    assert!(
        panic_result.is_err(),
        "a Missing-as-absence path must still trip the domain CAS-miss panic instead of falling back to current"
    );
}

fn assert_missing_hash(error: ConstitutionStoreError, expected_hash: Hash) {
    match error {
        ConstitutionStoreError::Missing(hash) => assert_eq!(
            hash, expected_hash,
            "Missing must identify the exact absent content hash so callers cannot accidentally substitute another constitution"
        ),
        ConstitutionStoreError::StorageError(message) => panic!(
            "absent content hash is a domain miss, not an infrastructure failure: {message}"
        ),
        ConstitutionStoreError::IntegrityError(message) => panic!(
            "absent content hash is a domain miss, not an integrity failure: {message}"
        ),
    }
}

fn non_default_constitution() -> Constitution {
    Constitution {
        approval_policy: ApprovalPolicy::ConsentV1 {
            threshold: decimal("0.67"),
            quorum: decimal("0.42"),
            supermajority_fallback: decimal("0.81"),
        },
        grounding_formula: GroundingFormula::StepV1 {
            required_strength: decimal("0.73"),
        },
        lazy_consensus_policy: LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms: decimal("90000"),
            backstop_window_ms: decimal("3600000"),
        },
        vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
            budget: decimal("17"),
        },
        weight_formula: WeightFormula::LinearV1 {
            w_evidence: decimal("1.25"),
            w_intensity: decimal("0.75"),
            w_relevance: decimal("1.50"),
            w_expertise: decimal("0.50"),
        },
    }
}

fn decimal(raw: &str) -> Decimal {
    Decimal::from_str(raw).expect("test decimal literal must parse")
}

fn hash_not_equal_to_default_seed() -> Hash {
    let default_hash = constitution_version(&default_constitution_0());
    let mut bytes = *default_hash.as_bytes();
    bytes[0] ^= 0xA5;
    Hash::from_bytes(bytes)
}
