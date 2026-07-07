// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Real-Postgres integration skeleton for the constitution content-addressed store.
//!
//! Tests require Docker (for testcontainers). They are marked `#[ignore]`, matching
//! `pg_ledger.rs`, so the Docker prerequisite is visible without breaking normal CI.
//!
//! Run with:
//!   cargo test -p ideapot-adapters --features pg --test pg_constitution_store -- --ignored
//!
//! Guard A: this file depends on `ideapot_adapters::pg` + `ideapot_application`.
//! It does not import `ideapot-domain` directly.

#![allow(clippy::expect_used)]

use std::str::FromStr;

use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

use ideapot_adapters::pg::constitution_store::make_pg_constitution_store;
use ideapot_application::{
    ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort},
    testkit::conformance::constitution_store::constitution_store_conformance_suite,
    ApprovalPolicy, Constitution, GroundingFormula, LazyConsensusPolicy, VoteBudgetPolicy,
    WeightFormula,
};
use ideapot_kernel::Decimal;

async fn start_pg_and_migrate() -> (
    testcontainers_modules::testcontainers::ContainerAsync<Postgres>,
    sqlx::PgPool,
) {
    let container = Postgres::default()
        .start()
        .await
        .expect("postgres container failed to start");

    let port = container
        .get_host_port_ipv4(5432)
        .await
        .expect("postgres port not exposed");

    let url = format!("postgres://postgres:postgres@localhost:{port}/postgres");
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("pool connect failed");

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations failed");

    (container, pool)
}

/// Run the ConstitutionStorePort conformance suite against the real Postgres adapter.
/// Prerequisite: Docker available.
#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_constitution_store_conformance_suite() {
    let (_container, pool) = start_pg_and_migrate().await;
    let store = make_pg_constitution_store(pool);

    constitution_store_conformance_suite(&store).await;
}

#[tokio::test]
#[ignore = "requires Docker for testcontainers"]
async fn pg_constitution_store_rejects_metadata_only_tamper() {
    let (_container, pool) = start_pg_and_migrate().await;
    let store = make_pg_constitution_store(pool.clone());
    let constitution = non_default_constitution();
    let hash = store
        .put(&constitution)
        .await
        .expect("put non-default constitution before metadata tamper");

    sqlx::query(
        "UPDATE constitution_store \
         SET metadata = jsonb_set( \
             metadata, \
             '{constitution,vote_budget_policy,FixedPerRoundV1,budget}', \
             to_jsonb('999'::text), \
             false \
         ) \
         WHERE constitution_hash = $1",
    )
    .bind(hash.to_string())
    .execute(&pool)
    .await
    .expect("metadata-only tamper update must apply");

    match store.get(hash).await {
        Err(ConstitutionStoreError::IntegrityError(message)) => assert!(
            message.contains("diverges from canonical payload"),
            "unexpected integrity error for metadata tamper: {message}"
        ),
        Err(other) => {
            panic!("metadata-only tamper must fail closed as integrity error, got {other:?}")
        }
        Ok(value) => panic!("metadata-only tamper altered returned constitution to {value:?}"),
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
