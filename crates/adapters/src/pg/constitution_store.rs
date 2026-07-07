// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Postgres content-addressed constitution store adapter.
//! JSON metadata is a reconstruction aid only; `get` validates it against the
//! stored canonical payload bytes before returning any Constitution.

#![allow(clippy::disallowed_types)]

use std::str::FromStr;

use async_trait::async_trait;
use sqlx::postgres::PgPool;
use sqlx::Row;

use ideapot_application::{
    constitution_version,
    ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort},
    ApprovalPolicy, Constitution, GroundingFormula, LazyConsensusPolicy, VoteBudgetPolicy,
    WeightFormula,
};
use ideapot_kernel::canonical::{sha256, CanonicalBytes, Hash};
use ideapot_kernel::Decimal;

pub struct PgConstitutionStore {
    pool: PgPool,
}

impl PgConstitutionStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub fn make_pg_constitution_store(pool: PgPool) -> PgConstitutionStore {
    PgConstitutionStore::new(pool)
}

#[async_trait]
impl ConstitutionStorePort for PgConstitutionStore {
    async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError> {
        let row = sqlx::query(
            "SELECT payload, metadata FROM constitution_store WHERE constitution_hash = $1",
        )
        .bind(hash.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ConstitutionStoreError::StorageError(format!("select constitution: {e}")))?;

        let Some(row) = row else {
            return Err(ConstitutionStoreError::Missing(hash));
        };

        let payload: Vec<u8> = row
            .try_get("payload")
            .map_err(|e| ConstitutionStoreError::StorageError(format!("payload column: {e}")))?;
        let stored_bytes = CanonicalBytes::from_storage(payload);
        let stored_hash = sha256(&stored_bytes);
        if stored_hash != hash {
            return Err(ConstitutionStoreError::IntegrityError(format!(
                "stored payload hash mismatch: expected {hash}, got {stored_hash}"
            )));
        }

        let metadata: serde_json::Value = row
            .try_get("metadata")
            .map_err(|e| ConstitutionStoreError::StorageError(format!("metadata column: {e}")))?;
        let reconstructed =
            constitution_from_json(required_field(&metadata, "constitution").map_err(|e| {
                ConstitutionStoreError::IntegrityError(format!("metadata constitution: {e}"))
            })?)
            .map_err(|e| {
                ConstitutionStoreError::IntegrityError(format!("metadata constitution: {e}"))
            })?;
        let reconstructed_payload = ideapot_application::canonicalize(&reconstructed);
        if reconstructed_payload.as_bytes() != stored_bytes.as_bytes() {
            return Err(ConstitutionStoreError::IntegrityError(format!(
                "metadata constitution diverges from canonical payload for {hash}"
            )));
        }
        let reconstructed_hash = constitution_version(&reconstructed);
        if reconstructed_hash != hash {
            return Err(ConstitutionStoreError::IntegrityError(format!(
                "metadata constitution hash mismatch: expected {hash}, got {reconstructed_hash}"
            )));
        }
        Ok(reconstructed)
    }

    async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError> {
        let hash = constitution_version(constitution);
        let payload = ideapot_application::canonicalize(constitution);
        let metadata = serde_json::json!({ "constitution": constitution_to_json(constitution) });
        sqlx::query(
            "INSERT INTO constitution_store (constitution_hash, payload, metadata) \
             VALUES ($1, $2, $3) ON CONFLICT (constitution_hash) DO NOTHING",
        )
        .bind(hash.to_string())
        .bind(payload.as_bytes())
        .bind(metadata)
        .execute(&self.pool)
        .await
        .map_err(|e| ConstitutionStoreError::StorageError(format!("insert constitution: {e}")))?;
        Ok(hash)
    }
}

fn constitution_to_json(constitution: &Constitution) -> serde_json::Value {
    serde_json::json!({
        "approval_policy": approval_policy_to_json(&constitution.approval_policy),
        "grounding_formula": grounding_formula_to_json(&constitution.grounding_formula),
        "lazy_consensus_policy": lazy_consensus_policy_to_json(&constitution.lazy_consensus_policy),
        "vote_budget_policy": vote_budget_policy_to_json(&constitution.vote_budget_policy),
        "weight_formula": weight_formula_to_json(&constitution.weight_formula),
    })
}

fn weight_formula_to_json(formula: &WeightFormula) -> serde_json::Value {
    match formula {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => serde_json::json!({
            "LinearV1": {
                "w_evidence": decimal_to_json(w_evidence),
                "w_expertise": decimal_to_json(w_expertise),
                "w_intensity": decimal_to_json(w_intensity),
                "w_relevance": decimal_to_json(w_relevance),
            }
        }),
    }
}

fn grounding_formula_to_json(formula: &GroundingFormula) -> serde_json::Value {
    match formula {
        GroundingFormula::StepV1 { required_strength } => serde_json::json!({
            "StepV1": { "required_strength": decimal_to_json(required_strength) }
        }),
    }
}

fn approval_policy_to_json(policy: &ApprovalPolicy) -> serde_json::Value {
    match policy {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => serde_json::json!({
            "ConsentV1": {
                "quorum": decimal_to_json(quorum),
                "supermajority_fallback": decimal_to_json(supermajority_fallback),
                "threshold": decimal_to_json(threshold),
            }
        }),
    }
}

fn lazy_consensus_policy_to_json(policy: &LazyConsensusPolicy) -> serde_json::Value {
    match policy {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => serde_json::json!({
            "OpportunityBasedV1": {
                "active_window_ms": decimal_to_json(active_window_ms),
                "backstop_window_ms": decimal_to_json(backstop_window_ms),
            }
        }),
    }
}

fn vote_budget_policy_to_json(policy: &VoteBudgetPolicy) -> serde_json::Value {
    match policy {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => serde_json::json!({
            "FixedPerRoundV1": { "budget": decimal_to_json(budget) }
        }),
    }
}

fn decimal_to_json(value: &Decimal) -> serde_json::Value {
    serde_json::Value::String(value.normalize().to_string())
}

fn constitution_from_json(value: &serde_json::Value) -> Result<Constitution, String> {
    Ok(Constitution {
        approval_policy: approval_policy_from_json(required_field(value, "approval_policy")?)?,
        grounding_formula: grounding_formula_from_json(required_field(
            value,
            "grounding_formula",
        )?)?,
        lazy_consensus_policy: lazy_consensus_policy_from_json(required_field(
            value,
            "lazy_consensus_policy",
        )?)?,
        vote_budget_policy: vote_budget_policy_from_json(required_field(
            value,
            "vote_budget_policy",
        )?)?,
        weight_formula: weight_formula_from_json(required_field(value, "weight_formula")?)?,
    })
}

fn weight_formula_from_json(value: &serde_json::Value) -> Result<WeightFormula, String> {
    let fields = required_field(value, "LinearV1")?;
    Ok(WeightFormula::LinearV1 {
        w_evidence: parse_decimal_field(fields, "w_evidence")?,
        w_expertise: parse_decimal_field(fields, "w_expertise")?,
        w_intensity: parse_decimal_field(fields, "w_intensity")?,
        w_relevance: parse_decimal_field(fields, "w_relevance")?,
    })
}

fn grounding_formula_from_json(value: &serde_json::Value) -> Result<GroundingFormula, String> {
    let fields = required_field(value, "StepV1")?;
    Ok(GroundingFormula::StepV1 {
        required_strength: parse_decimal_field(fields, "required_strength")?,
    })
}

fn approval_policy_from_json(value: &serde_json::Value) -> Result<ApprovalPolicy, String> {
    let fields = required_field(value, "ConsentV1")?;
    Ok(ApprovalPolicy::ConsentV1 {
        quorum: parse_decimal_field(fields, "quorum")?,
        supermajority_fallback: parse_decimal_field(fields, "supermajority_fallback")?,
        threshold: parse_decimal_field(fields, "threshold")?,
    })
}

fn lazy_consensus_policy_from_json(
    value: &serde_json::Value,
) -> Result<LazyConsensusPolicy, String> {
    let fields = required_field(value, "OpportunityBasedV1")?;
    Ok(LazyConsensusPolicy::OpportunityBasedV1 {
        active_window_ms: parse_decimal_field(fields, "active_window_ms")?,
        backstop_window_ms: parse_decimal_field(fields, "backstop_window_ms")?,
    })
}

fn vote_budget_policy_from_json(value: &serde_json::Value) -> Result<VoteBudgetPolicy, String> {
    let fields = required_field(value, "FixedPerRoundV1")?;
    Ok(VoteBudgetPolicy::FixedPerRoundV1 {
        budget: parse_decimal_field(fields, "budget")?,
    })
}

fn required_field<'a>(
    value: &'a serde_json::Value,
    field: &str,
) -> Result<&'a serde_json::Value, String> {
    value
        .get(field)
        .ok_or_else(|| format!("metadata missing '{field}' field"))
}

fn parse_decimal_field(value: &serde_json::Value, field: &str) -> Result<Decimal, String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be decimal string"))?;
    Decimal::from_str(raw).map_err(|e| format!("{field} decimal parse: {e}"))
}
