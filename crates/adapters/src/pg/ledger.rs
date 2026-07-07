// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Postgres implementations of `LedgerWriterPort` and `LedgerReaderPort`.
//!
//! Critical paths:
//! - `append()`: SERIALIZABLE transaction, in-transaction dedup, version check,
//!   hash-chain computation, INSERT into events + processed_commands.
//! - `load_events()`: ORDER BY stream_version ASC (NEVER recorded_at).
//!
//! Architecture: depends on `application` (ports) + `kernel` (hash-chain,
//! canonical) + `wire`. NEVER directly on `domain` (Guard A).
//! Domain types reach this adapter through `ideapot_application` re-exports.

#![allow(clippy::disallowed_types)]
#![allow(clippy::disallowed_methods)]

use async_trait::async_trait;
use sqlx::postgres::PgPool;
use sqlx::Row;
use std::str::FromStr;
use tracing::instrument;

use ideapot_application::{
    ports::ledger::{
        AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
    },
    AnchorReceiptRecorded, ApprovalPolicy, ArtifactImported, ArtifactVersionCreated, CommentAdded,
    CommentAnchored, Constitution, ConstitutionAmended, ConstitutionGenesis, DomainEvent,
    EventWithMeta, FrozenPolicyInputs, GroundingFormula, LazyConsensusPolicy, PolicySlice,
    RecordedDomainEvent, RoundOpened, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::{
    canonical::CanonicalBytes,
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Decimal, Uuid,
};
use ideapot_wire::ProvenanceCausation;

// ── Adapter structs ───────────────────────────────────────────────────────────

/// Postgres write adapter — implements `LedgerWriterPort`.
pub struct PgLedgerWriter {
    pool: PgPool,
}

/// Postgres read adapter — implements `LedgerReaderPort`.
pub struct PgLedgerReader {
    pool: PgPool,
}

impl PgLedgerWriter {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PgLedgerReader {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Create a matched writer/reader pair from a single pool.
pub fn make_pg_ledger(pool: PgPool) -> (PgLedgerWriter, PgLedgerReader) {
    (
        PgLedgerWriter { pool: pool.clone() },
        PgLedgerReader { pool },
    )
}

// ── SSI error code ────────────────────────────────────────────────────────────

/// Postgres serialization failure SQLSTATE code.
const PG_SERIALIZATION_FAILURE: &str = "40001";

fn is_ssi_conflict(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db_err) => db_err.code().as_deref() == Some(PG_SERIALIZATION_FAILURE),
        _ => false,
    }
}

/// Postgres unique-violation SQLSTATE code.
const PG_UNIQUE_VIOLATION: &str = "23505";
const MAX_ANCHOR_RECEIPT_HEX_CHARS: usize = 16 * 1024;

fn is_unique_violation(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db_err) => db_err.code().as_deref() == Some(PG_UNIQUE_VIOLATION),
        _ => false,
    }
}

// ── LedgerWriterPort ─────────────────────────────────────────────────────────

#[async_trait]
impl LedgerWriterPort for PgLedgerWriter {
    #[instrument(skip(self, events), fields(stream_id = %stream_id, command_id = %command_id))]
    async fn append(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
        expected_version: u64,
        events: Vec<EventWithMeta>,
    ) -> Result<AppendResult, LedgerWriteError> {
        if events.is_empty() {
            return Ok(AppendResult {
                new_version: expected_version,
                sequence_numbers: vec![],
            });
        }

        // Begin SERIALIZABLE transaction.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| LedgerWriteError::StorageError(format!("begin transaction: {e}")))?;

        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut *tx)
            .await
            .map_err(|e| LedgerWriteError::StorageError(format!("set serializable: {e}")))?;

        // Step 1 — In-transaction dedup check (Pattern-4).
        let dup_row = sqlx::query(
            "SELECT pc.sequence_number, e.stream_version \
             FROM processed_commands pc \
             JOIN events e ON e.sequence_number = pc.sequence_number \
             WHERE pc.stream_id = $1 AND pc.command_id = $2",
        )
        .bind(stream_id)
        .bind(command_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| {
            if is_ssi_conflict(&e) {
                LedgerWriteError::SsiConflict
            } else {
                LedgerWriteError::StorageError(format!("dedup check: {e}"))
            }
        })?;

        if let Some(row) = dup_row {
            // Already processed — return DuplicateCommand with the original outcome.
            let _ = tx.rollback().await;
            let seq: i64 = row.get("sequence_number");
            let stream_version: i64 = row.get("stream_version");
            let first_outcome = AppendResult {
                new_version: stream_version as u64,
                sequence_numbers: vec![seq],
            };
            return Err(LedgerWriteError::DuplicateCommand {
                stream_id,
                command_id,
                first_outcome,
            });
        }

        // Step 2 — Optimistic concurrency check: verify current stream_version.
        let version_row = sqlx::query(
            "SELECT COALESCE(MAX(stream_version), 0) AS current_version \
             FROM events WHERE stream_id = $1",
        )
        .bind(stream_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| {
            if is_ssi_conflict(&e) {
                LedgerWriteError::SsiConflict
            } else {
                LedgerWriteError::StorageError(format!("version check: {e}"))
            }
        })?;

        let current_version: i64 = version_row.get("current_version");
        let current_version = current_version as u64;

        if current_version != expected_version {
            let _ = tx.rollback().await;
            return Err(LedgerWriteError::VersionConflict {
                expected: expected_version,
                actual: current_version,
            });
        }

        // Step 3 — Load the tail hash for chain linking.
        let tail_hash = if current_version == 0 {
            genesis_prev_hash()
        } else {
            let hash_row = sqlx::query(
                "SELECT event_hash FROM events \
                 WHERE stream_id = $1 ORDER BY stream_version DESC LIMIT 1",
            )
            .bind(stream_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| {
                if is_ssi_conflict(&e) {
                    LedgerWriteError::SsiConflict
                } else {
                    LedgerWriteError::StorageError(format!("tail hash fetch: {e}"))
                }
            })?;

            let hash_bytes: Vec<u8> = hash_row.get("event_hash");
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&hash_bytes[..32.min(hash_bytes.len())]);
            ideapot_kernel::canonical::Hash::from_bytes(arr)
        };

        // Step 4 — Insert events with hash-chain links.
        let mut sequence_numbers = Vec::with_capacity(events.len());
        let mut prev = tail_hash;
        let mut first_seq: Option<i64> = None;

        for (offset, event_with_meta) in events.iter().enumerate() {
            let recorded = &event_with_meta.recorded;
            let provenance = event_with_meta.provenance.as_ref();
            let stream_version = expected_version + 1 + offset as u64;

            // Compute hash-chain link (Pattern-2).
            // Hash is computed over the EventHeader (which includes payload bytes).
            let this_hash = event_hash(&prev, &recorded.header);
            let event_hash_bytes = this_hash.as_bytes().to_vec();
            let prev_hash_bytes = prev.as_bytes().to_vec();

            let event_type = event_type_name(&recorded.event);
            let payload_bytes = recorded.header.payload.as_bytes().to_vec();
            let actor_kind_str = actor_kind_str(&recorded.header.actor.kind);
            let metadata = build_metadata(&recorded.event, provenance)
                .map_err(LedgerWriteError::StorageError)?;

            let row = sqlx::query(
                "INSERT INTO events \
                 (stream_id, stream_version, schema_version, event_type, command_id, \
                  actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                         to_timestamp($12::numeric / 1000.0)) \
                 RETURNING sequence_number",
            )
            .bind(stream_id)
            .bind(stream_version as i64)
            .bind(recorded.header.schema_version as i32)
            .bind(event_type)
            .bind(command_id)
            .bind(actor_kind_str)
            .bind(&recorded.header.actor.id)
            .bind(payload_bytes)
            .bind(metadata)
            .bind(event_hash_bytes)
            .bind(prev_hash_bytes)
            .bind(recorded.header.recorded_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| {
                if is_ssi_conflict(&e) {
                    LedgerWriteError::SsiConflict
                } else if is_unique_violation(&e) {
                    LedgerWriteError::VersionConflict {
                        expected: expected_version,
                        actual: expected_version,
                    }
                } else {
                    LedgerWriteError::StorageError(format!("insert event {offset}: {e}"))
                }
            })?;

            let seq: i64 = row.get("sequence_number");
            if first_seq.is_none() {
                first_seq = Some(seq);
            }
            sequence_numbers.push(seq);
            prev = this_hash;
        }

        // Step 5 — Insert into processed_commands (idempotency record).
        let first_sequence = first_seq.ok_or_else(|| {
            LedgerWriteError::StorageError("no sequence number produced after insert".into())
        })?;
        sqlx::query(
            "INSERT INTO processed_commands (stream_id, command_id, sequence_number) \
             VALUES ($1, $2, $3)",
        )
        .bind(stream_id)
        .bind(command_id)
        .bind(first_sequence)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if is_ssi_conflict(&e) {
                LedgerWriteError::SsiConflict
            } else if is_unique_violation(&e) {
                // TOCTOU race: concurrent delivery committed between our dedup
                // check and this INSERT. Trigger retry — next attempt's
                // lookup_idempotent will catch it.
                LedgerWriteError::SsiConflict
            } else {
                LedgerWriteError::StorageError(format!("insert processed_command: {e}"))
            }
        })?;

        // Step 6 — Commit.
        tx.commit().await.map_err(|e| {
            if is_ssi_conflict(&e) {
                LedgerWriteError::SsiConflict
            } else {
                LedgerWriteError::StorageError(format!("commit: {e}"))
            }
        })?;

        let new_version = expected_version + events.len() as u64;
        Ok(AppendResult {
            new_version,
            sequence_numbers,
        })
    }

    async fn lookup_idempotent(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError> {
        let row = sqlx::query(
            "SELECT pc.sequence_number, e.stream_version \
             FROM processed_commands pc \
             JOIN events e ON e.sequence_number = pc.sequence_number \
             WHERE pc.stream_id = $1 AND pc.command_id = $2",
        )
        .bind(stream_id)
        .bind(command_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| LedgerWriteError::StorageError(format!("lookup_idempotent: {e}")))?;

        Ok(row.map(|r| {
            let seq: i64 = r.get("sequence_number");
            let sv: i64 = r.get("stream_version");
            AppendResult {
                new_version: sv as u64,
                sequence_numbers: vec![seq],
            }
        }))
    }
}

// ── LedgerReaderPort ──────────────────────────────────────────────────────────

#[async_trait]
impl LedgerReaderPort for PgLedgerReader {
    async fn load_events(
        &self,
        stream_id: Uuid,
    ) -> Result<Vec<RecordedDomainEvent>, LedgerReadError> {
        load_events_from_pool(&self.pool, stream_id, None).await
    }

    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, LedgerReadError> {
        load_events_from_pool(&self.pool, stream_id, Some(after_version)).await
    }
}

async fn load_events_from_pool(
    pool: &PgPool,
    stream_id: Uuid,
    after_version: Option<u64>,
) -> Result<Vec<RecordedDomainEvent>, LedgerReadError> {
    let rows = if let Some(after) = after_version {
        sqlx::query(
            "SELECT stream_version, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_hash, prev_hash, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis \
             FROM events WHERE stream_id = $1 AND stream_version > $2 \
             ORDER BY stream_version ASC",
        )
        .bind(stream_id)
        .bind(after as i64)
        .fetch_all(pool)
        .await
        .map_err(|e| LedgerReadError::StorageError(format!("load_events_from: {e}")))?
    } else {
        sqlx::query(
            "SELECT stream_version, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_hash, prev_hash, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis \
             FROM events WHERE stream_id = $1 \
             ORDER BY stream_version ASC",
        )
        .bind(stream_id)
        .fetch_all(pool)
        .await
        .map_err(|e| LedgerReadError::StorageError(format!("load_events: {e}")))?
    };

    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let event_type: String = row.get("event_type");
        let actor_kind_str: String = row.get("actor_kind");
        let actor_id: String = row.get("actor_id");
        let payload_bytes: Vec<u8> = row.get("payload");
        let metadata: serde_json::Value = row.get("metadata");
        let schema_version: i32 = row.get("schema_version");

        // Reconstruct domain event from metadata JSON (event_type discriminates),
        // then fail closed unless that reconstruction re-canonicalizes to the
        // stored payload bytes. Metadata is non-authoritative.
        let domain_event = reconstruct_event(&event_type, &metadata).map_err(|e| {
            LedgerReadError::StorageError(format!("event reconstruction ({event_type}): {e}"))
        })?;

        let actor_kind = parse_actor_kind(&actor_kind_str);
        let payload = CanonicalBytes::from_storage(payload_bytes);
        verify_reconstructed_event_payload(&event_type, &domain_event, &payload).map_err(|e| {
            LedgerReadError::StorageError(format!("event payload integrity ({event_type}): {e}"))
        })?;

        // event_id is not stored as a separate column; derive it from stream_version
        // for the port interface (Pattern-3). recorded_at is restored from the DB column.
        let stream_version: i64 = row.get("stream_version");
        let recorded_at: i64 = row.get("recorded_at_millis");

        let recorded = RecordedDomainEvent {
            header: EventHeader {
                schema_version: schema_version as u32,
                event_id: stream_version as u64,
                actor: Actor {
                    kind: actor_kind,
                    id: actor_id,
                },
                recorded_at,
                stream_id,
                payload,
            },
            event: domain_event,
        };
        result.push(recorded);
    }
    Ok(result)
}

// ── Private helpers ───────────────────────────────────────────────────────────

fn event_type_name(event: &DomainEvent) -> &'static str {
    match event {
        DomainEvent::AnchorReceiptRecorded(_) => "AnchorReceiptRecorded",
        DomainEvent::CommentAdded(_) => "CommentAdded",
        DomainEvent::ArtifactImported(_) => "ArtifactImported",
        DomainEvent::ArtifactVersionCreated(_) => "ArtifactVersionCreated",
        DomainEvent::CommentAnchored(_) => "CommentAnchored",
        DomainEvent::ConstitutionAmended(_) => "ConstitutionAmended",
        DomainEvent::ConstitutionGenesis(_) => "ConstitutionGenesis",
        DomainEvent::RoundOpened(_) => "RoundOpened",
    }
}

fn actor_kind_str(kind: &ActorKind) -> &'static str {
    match kind {
        ActorKind::Agent => "Agent",
        ActorKind::Human => "Human",
        ActorKind::System => "System",
    }
}

fn parse_actor_kind(s: &str) -> ActorKind {
    match s {
        "Agent" => ActorKind::Agent,
        "System" => ActorKind::System,
        _ => ActorKind::Human,
    }
}

fn anchor_receipt_recorded_to_json(event: &AnchorReceiptRecorded) -> serde_json::Value {
    serde_json::json!({
        "anchor_kind": event.anchor_kind,
        "receipt": fixed_bytes_to_hex(&event.receipt),
        "target_hash": event.target_hash.to_string(),
    })
}

fn constitution_genesis_to_json(event: &ConstitutionGenesis) -> serde_json::Value {
    serde_json::json!({
        "constitution_hash": event.constitution_hash.to_string(),
        "min_reducer_version": event.min_reducer_version,
        "public_key": fixed_bytes_to_hex(&event.public_key),
        "signature": fixed_bytes_to_hex(&event.signature),
    })
}

fn constitution_amended_to_json(event: &ConstitutionAmended) -> serde_json::Value {
    serde_json::json!({
        "constitution": constitution_to_json(&event.constitution),
        "min_reducer_version": event.min_reducer_version,
        "new_constitution_hash": event.new_constitution_hash.to_string(),
        "parent_constitution_hash": event.parent_constitution_hash.to_string(),
    })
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

fn policy_slice_to_json(slice: &PolicySlice) -> serde_json::Value {
    serde_json::json!({
        "constitution": constitution_to_json(&slice.constitution),
        "interpreter_version": slice.interpreter_version,
    })
}

fn frozen_policy_inputs_to_json(inputs: &FrozenPolicyInputs) -> serde_json::Value {
    serde_json::json!({
        "blast_radius": decimal_to_json(&inputs.blast_radius),
    })
}

fn round_opened_to_json(round: &RoundOpened) -> serde_json::Value {
    serde_json::json!({
        "constitution_version": round.constitution_version.to_string(),
        "frozen_inputs": frozen_policy_inputs_to_json(&round.frozen_inputs),
        "policy_slice": policy_slice_to_json(&round.policy_slice),
        "round_id": round.round_id,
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

fn anchor_receipt_recorded_from_json(
    value: &serde_json::Value,
) -> Result<AnchorReceiptRecorded, String> {
    Ok(AnchorReceiptRecorded {
        anchor_kind: parse_string_field(value, "anchor_kind")?,
        receipt: parse_bounded_bytes_field(value, "receipt", MAX_ANCHOR_RECEIPT_HEX_CHARS)?,
        target_hash: parse_hash_field(value, "target_hash")?,
    })
}

fn constitution_genesis_from_json(
    value: &serde_json::Value,
) -> Result<ConstitutionGenesis, String> {
    Ok(ConstitutionGenesis {
        constitution_hash: parse_hash_field(value, "constitution_hash")?,
        min_reducer_version: parse_u32_field(value, "min_reducer_version")?,
        public_key: parse_fixed_bytes_field(value, "public_key")?,
        signature: parse_fixed_bytes_field(value, "signature")?,
    })
}

fn constitution_amended_from_json(
    value: &serde_json::Value,
) -> Result<ConstitutionAmended, String> {
    Ok(ConstitutionAmended {
        constitution: constitution_from_json(required_field(value, "constitution")?)?,
        min_reducer_version: parse_u32_field(value, "min_reducer_version")?,
        new_constitution_hash: parse_hash_field(value, "new_constitution_hash")?,
        parent_constitution_hash: parse_hash_field(value, "parent_constitution_hash")?,
    })
}

fn round_opened_from_json(value: &serde_json::Value) -> Result<RoundOpened, String> {
    Ok(RoundOpened {
        constitution_version: parse_hash_field(value, "constitution_version")?,
        frozen_inputs: frozen_policy_inputs_from_json(required_field(value, "frozen_inputs")?)?,
        policy_slice: policy_slice_from_json(required_field(value, "policy_slice")?)?,
        round_id: parse_uuid_field(value, "round_id")?,
    })
}

fn policy_slice_from_json(value: &serde_json::Value) -> Result<PolicySlice, String> {
    Ok(PolicySlice {
        constitution: constitution_from_json(required_field(value, "constitution")?)?,
        interpreter_version: parse_u32_field(value, "interpreter_version")?,
    })
}

fn frozen_policy_inputs_from_json(value: &serde_json::Value) -> Result<FrozenPolicyInputs, String> {
    Ok(FrozenPolicyInputs {
        blast_radius: parse_decimal_field(value, "blast_radius")?,
    })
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

fn parse_string_field(value: &serde_json::Value, field: &str) -> Result<String, String> {
    required_field(value, field)?
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("{field} must be string"))
}

fn parse_bounded_bytes_field(
    value: &serde_json::Value,
    field: &str,
    max_hex_chars: usize,
) -> Result<Vec<u8>, String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be hex string"))?;
    bytes_from_hex(raw, max_hex_chars)
}

fn parse_hash_field(
    value: &serde_json::Value,
    field: &str,
) -> Result<ideapot_kernel::canonical::Hash, String> {
    serde_json::from_value(required_field(value, field)?.clone())
        .map_err(|e| format!("{field} hash deserialize: {e}"))
}

fn parse_uuid_field(value: &serde_json::Value, field: &str) -> Result<Uuid, String> {
    serde_json::from_value(required_field(value, field)?.clone())
        .map_err(|e| format!("{field} uuid deserialize: {e}"))
}

fn parse_u32_field(value: &serde_json::Value, field: &str) -> Result<u32, String> {
    let raw = required_field(value, field)?
        .as_u64()
        .ok_or_else(|| format!("{field} must be u32"))?;
    u32::try_from(raw).map_err(|_| format!("{field} exceeds u32"))
}

fn parse_decimal_field(value: &serde_json::Value, field: &str) -> Result<Decimal, String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be decimal string"))?;
    Decimal::from_str(raw).map_err(|e| format!("{field} decimal parse: {e}"))
}

fn parse_fixed_bytes_field<const N: usize>(
    value: &serde_json::Value,
    field: &str,
) -> Result<[u8; N], String> {
    let raw = required_field(value, field)?
        .as_str()
        .ok_or_else(|| format!("{field} must be hex string"))?;
    fixed_bytes_from_hex(raw)
}

fn fixed_bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn bytes_from_hex(raw: &str, max_hex_chars: usize) -> Result<Vec<u8>, String> {
    let bytes = raw.as_bytes();
    if bytes.len() > max_hex_chars {
        return Err(format!(
            "hex string too long: got {} chars, max {max_hex_chars}",
            bytes.len()
        ));
    }
    if !bytes.len().is_multiple_of(2) {
        return Err(format!("expected even hex chars, got {}", bytes.len()));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn fixed_bytes_from_hex<const N: usize>(raw: &str) -> Result<[u8; N], String> {
    let bytes = raw.as_bytes();
    if bytes.len() != N * 2 {
        return Err(format!("expected {} hex chars, got {}", N * 2, bytes.len()));
    }
    let mut out = [0_u8; N];
    for index in 0..N {
        let high = hex_nibble(bytes[index * 2])?;
        let low = hex_nibble(bytes[index * 2 + 1])?;
        out[index] = (high << 4) | low;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex byte: {byte}")),
    }
}

/// Store a JSON representation in metadata for event reconstruction on read.
/// The canonical bytes in `payload` remain authoritative; read-side
/// reconstruction must re-canonicalize and match them before returning an event.
///
/// `provenance` (Story 1.9) is embedded under a `"provenance"` key when
/// non-empty. This is the first real population of `ProvenanceCausation` —
/// the comment handler is the only caller that passes `Some`; the artifact
/// handler passes `None` (backward-compatible).
fn build_metadata(
    event: &DomainEvent,
    provenance: Option<&ProvenanceCausation>,
) -> Result<serde_json::Value, String> {
    let event_json = match event {
        DomainEvent::AnchorReceiptRecorded(ar) => Ok(anchor_receipt_recorded_to_json(ar)),
        DomainEvent::CommentAdded(ca) => serde_json::to_value(ca),
        DomainEvent::ArtifactImported(ai) => serde_json::to_value(ai),
        DomainEvent::ArtifactVersionCreated(av) => serde_json::to_value(av),
        DomainEvent::CommentAnchored(ca) => serde_json::to_value(ca),
        DomainEvent::ConstitutionAmended(ca) => Ok(constitution_amended_to_json(ca)),
        DomainEvent::ConstitutionGenesis(cg) => Ok(constitution_genesis_to_json(cg)),
        DomainEvent::RoundOpened(ro) => Ok(round_opened_to_json(ro)),
    }
    .map_err(|e| format!("serialize {} metadata: {e}", event_type_name(event)))?;

    let mut metadata = serde_json::json!({ "event": event_json });
    if let Some(prov) = provenance {
        if !prov.cause_event_ids.is_empty() || prov.originator.is_some() {
            let prov_json = serde_json::to_value(prov)
                .map_err(|e| format!("serialize provenance metadata: {e}"))?;
            metadata["provenance"] = prov_json;
        }
    }
    Ok(metadata)
}

/// Reconstruct a `DomainEvent` from the stored event_type and metadata JSON.
fn reconstruct_event(
    event_type: &str,
    metadata: &serde_json::Value,
) -> Result<DomainEvent, String> {
    let event_json = metadata
        .get("event")
        .ok_or("metadata missing 'event' field")?;
    match event_type {
        "AnchorReceiptRecorded" => Ok(DomainEvent::AnchorReceiptRecorded(
            anchor_receipt_recorded_from_json(event_json)?,
        )),
        "CommentAdded" => {
            let ca: CommentAdded = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("CommentAdded deserialize: {e}"))?;
            Ok(DomainEvent::CommentAdded(ca))
        }
        "ArtifactImported" => {
            let ai: ArtifactImported = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("ArtifactImported deserialize: {e}"))?;
            Ok(DomainEvent::ArtifactImported(ai))
        }
        "ArtifactVersionCreated" => {
            let av: ArtifactVersionCreated = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("ArtifactVersionCreated deserialize: {e}"))?;
            Ok(DomainEvent::ArtifactVersionCreated(av))
        }
        "CommentAnchored" => {
            let ca: CommentAnchored = serde_json::from_value(event_json.clone())
                .map_err(|e| format!("CommentAnchored deserialize: {e}"))?;
            Ok(DomainEvent::CommentAnchored(ca))
        }
        "ConstitutionAmended" => Ok(DomainEvent::ConstitutionAmended(
            constitution_amended_from_json(event_json)?,
        )),
        "ConstitutionGenesis" => Ok(DomainEvent::ConstitutionGenesis(
            constitution_genesis_from_json(event_json)?,
        )),
        "RoundOpened" => Ok(DomainEvent::RoundOpened(round_opened_from_json(
            event_json,
        )?)),
        other => Err(format!("unknown event_type: {other}")),
    }
}

fn verify_reconstructed_event_payload(
    event_type: &str,
    event: &DomainEvent,
    payload: &CanonicalBytes,
) -> Result<(), String> {
    let reconstructed_payload = ideapot_application::canonicalize(event);
    if reconstructed_payload.as_bytes() == payload.as_bytes() {
        Ok(())
    } else {
        Err(format!(
            "{event_type} metadata diverges from stored canonical payload"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_receipt_hex_decode_is_bounded() {
        let too_long_receipt = "00".repeat((MAX_ANCHOR_RECEIPT_HEX_CHARS / 2) + 1);
        let metadata = serde_json::json!({
            "event": {
                "anchor_kind": "rekor",
                "receipt": too_long_receipt,
                "target_hash": ideapot_kernel::canonical::Hash::from_bytes([0x11; 32]),
            }
        });

        let error = reconstruct_event("AnchorReceiptRecorded", &metadata)
            .expect_err("oversized anchor receipt hex must be rejected before allocation");
        assert!(
            error.contains("hex string too long"),
            "unexpected oversized receipt error: {error}"
        );
    }

    #[test]
    fn reconstructed_event_must_match_stored_payload() {
        let event = DomainEvent::AnchorReceiptRecorded(AnchorReceiptRecorded {
            anchor_kind: "rekor".to_owned(),
            receipt: vec![0x01, 0x02],
            target_hash: ideapot_kernel::canonical::Hash::from_bytes([0x22; 32]),
        });
        let mismatched_payload = CanonicalBytes::from_storage(vec![0x00]);

        let error = verify_reconstructed_event_payload(
            "AnchorReceiptRecorded",
            &event,
            &mismatched_payload,
        )
        .expect_err("metadata-derived event must not diverge from stored payload");
        assert!(
            error.contains("metadata diverges from stored canonical payload"),
            "unexpected payload mismatch error: {error}"
        );
    }
}
