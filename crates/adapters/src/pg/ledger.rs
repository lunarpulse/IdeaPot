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
use tracing::instrument;

use ideapot_application::{
    ports::ledger::{
        AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
    },
    ArtifactImported, ArtifactVersionCreated, CommentAdded, CommentAnchored, DomainEvent,
    EventWithMeta, RecordedDomainEvent,
};
use ideapot_kernel::{
    canonical::CanonicalBytes,
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Uuid,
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

        // Reconstruct domain event from metadata JSON (event_type discriminates).
        let domain_event = reconstruct_event(&event_type, &metadata).map_err(|e| {
            LedgerReadError::StorageError(format!("event reconstruction ({event_type}): {e}"))
        })?;

        let actor_kind = parse_actor_kind(&actor_kind_str);
        let payload = CanonicalBytes::from_storage(payload_bytes);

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
        DomainEvent::CommentAdded(_) => "CommentAdded",
        DomainEvent::ArtifactImported(_) => "ArtifactImported",
        DomainEvent::ArtifactVersionCreated(_) => "ArtifactVersionCreated",
        DomainEvent::CommentAnchored(_) => "CommentAnchored",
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

/// Store a JSON representation in metadata for event reconstruction on read.
/// The canonical bytes in `payload` are for hash verification only.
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
        DomainEvent::CommentAdded(ca) => serde_json::to_value(ca),
        DomainEvent::ArtifactImported(ai) => serde_json::to_value(ai),
        DomainEvent::ArtifactVersionCreated(av) => serde_json::to_value(av),
        DomainEvent::CommentAnchored(ca) => serde_json::to_value(ca),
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
        other => Err(format!("unknown event_type: {other}")),
    }
}
