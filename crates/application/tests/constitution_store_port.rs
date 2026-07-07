// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::{collections::HashMap, str::FromStr, sync::Arc};

use async_trait::async_trait;
use ideapot_application::{
    ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort},
    testkit::conformance::constitution_store::constitution_store_conformance_suite,
    Constitution,
};
use ideapot_domain::{
    constitution_version, default_constitution_0, ApprovalPolicy, GroundingFormula,
    LazyConsensusPolicy, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::{canonical::Hash, Decimal};
use parking_lot::Mutex;

#[tokio::test]
async fn in_memory_constitution_store_satisfies_content_addressed_contract() {
    let store = InMemoryConstitutionStore::new();

    constitution_store_conformance_suite(&store).await;
}

#[tokio::test]
async fn conformance_suite_rejects_mismatched_content_mutant() {
    let store = MismatchedContentConstitutionStore::new();

    let result = tokio::spawn(async move {
        constitution_store_conformance_suite(&store).await;
    })
    .await;

    assert!(
        result.is_err(),
        "constitution store conformance suite must fail a mutant that returns content not addressed by the requested hash"
    );
}

#[tokio::test]
async fn faulting_constitution_store_surfaces_storage_error_without_misclassifying_as_missing() {
    let store = FaultingConstitutionStore;
    let seed = default_constitution_0();
    let seed_hash = constitution_version(&seed);

    match store.get(seed_hash).await {
        Err(ConstitutionStoreError::StorageError(message)) => assert_eq!(
            message, "injected constitution-store read failure",
            "infrastructure failures must surface as StorageError, not Missing"
        ),
        Err(ConstitutionStoreError::Missing(hash)) => panic!(
            "storage failure for present-looking hash {hash} was misclassified as typed Missing"
        ),
        Ok(value) => panic!("faulting store unexpectedly returned {value:?}"),
        Err(ConstitutionStoreError::IntegrityError(message)) => {
            panic!("storage failure was misclassified as integrity failure: {message}")
        }
    }

    match store.put(&seed).await {
        Err(ConstitutionStoreError::StorageError(message)) => assert_eq!(
            message, "injected constitution-store write failure",
            "write-path infrastructure failures must surface as StorageError"
        ),
        Err(ConstitutionStoreError::Missing(hash)) => {
            panic!("write failure was misclassified as Missing for hash {hash}")
        }
        Err(ConstitutionStoreError::IntegrityError(message)) => {
            panic!("write failure was misclassified as integrity failure: {message}")
        }
        Ok(hash) => panic!("faulting store unexpectedly stored constitution as {hash}"),
    }
}

#[derive(Clone, Default)]
struct InMemoryConstitutionStore {
    entries: Arc<Mutex<HashMap<Hash, Constitution>>>,
}

impl InMemoryConstitutionStore {
    fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ConstitutionStorePort for InMemoryConstitutionStore {
    async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError> {
        let hash = constitution_version(constitution);
        self.entries
            .lock()
            .entry(hash)
            .or_insert_with(|| constitution.clone());
        Ok(hash)
    }

    async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError> {
        self.entries
            .lock()
            .get(&hash)
            .cloned()
            .ok_or(ConstitutionStoreError::Missing(hash))
    }
}

#[derive(Clone, Default)]
struct MismatchedContentConstitutionStore {
    entries: Arc<Mutex<HashMap<Hash, Constitution>>>,
}

impl MismatchedContentConstitutionStore {
    fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ConstitutionStorePort for MismatchedContentConstitutionStore {
    async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError> {
        let hash = constitution_version(constitution);
        self.entries.lock().insert(hash, constitution.clone());
        Ok(hash)
    }

    async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError> {
        if self.entries.lock().contains_key(&hash) {
            Ok(non_default_constitution())
        } else {
            Err(ConstitutionStoreError::Missing(hash))
        }
    }
}

struct FaultingConstitutionStore;

#[async_trait]
impl ConstitutionStorePort for FaultingConstitutionStore {
    async fn put(&self, _constitution: &Constitution) -> Result<Hash, ConstitutionStoreError> {
        Err(ConstitutionStoreError::StorageError(
            "injected constitution-store write failure".to_owned(),
        ))
    }

    async fn get(&self, _hash: Hash) -> Result<Constitution, ConstitutionStoreError> {
        Err(ConstitutionStoreError::StorageError(
            "injected constitution-store read failure".to_owned(),
        ))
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
