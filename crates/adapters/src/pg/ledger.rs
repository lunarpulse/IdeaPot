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
use sqlx::postgres::{PgPool, PgRow};
use sqlx::Row;
use std::collections::BTreeMap;
use std::str::FromStr;
use tracing::instrument;

use crate::event_wire::{domain_event_payload, event_type_name};

use ideapot_application::{
    ports::{
        ledger::{AppendResult, LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
        persistence::PortError,
        realtime::{EventScope, ReplayBatch, SequencedEvent},
    },
    AnchorReceiptRecorded, ApprovalPolicy, ArtifactImported, ArtifactVersionCreated, CommentAdded,
    CommentAnchored, Constitution, ConstitutionAmended, ConstitutionGenesis, DomainEvent,
    EventWithMeta, FrozenPolicyInputs, GroundingFormula, LazyConsensusPolicy, PolicySlice,
    RecordedDomainEvent, RoundOpened, TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved,
    TopicOpened, VoteBudgetPolicy, WeightFormula,
};
use ideapot_kernel::LedgerPosition;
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
#[derive(Clone)]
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
/// Advisory-lock key pair for the global ledger commit-safe barrier.
///
/// Both `PgLedgerWriter::append` (before BIGSERIAL sequence allocation) and
/// `load_events_after_global` (before watermark snapshot, held through the
/// replay read) acquire `pg_advisory_xact_lock` on this key pair. This is
/// the in-scope correctness protocol: it serializes sequence allocation
/// against replay so a lower BIGSERIAL sequence cannot commit after the
/// reader derived its watermark.
///
/// The transaction-snapshot `xmin` captured during replay records the MVCC
/// horizon at which the watermark was taken — protocol evidence — but is
/// **not** standalone proof of safety; the advisory barrier is the mechanism
/// that blocks concurrent writers.
pub const PG_ADVISORY_LEDGER_NS: i32 = 0x1DEA;
pub const PG_ADVISORY_LEDGER_BARRIER: i32 = 1;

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

        // Acquire the global advisory commit-safe barrier before durable
        // sequence allocation. The replay reader holds this same
        // transaction-scoped lock while it derives its watermark and reads
        // the replay batch, so our INSERT cannot interleave with a
        // watermark query — the reader's MAX(sequence_number) is always
        // taken from a state where every allocated sequence is committed.
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                LedgerWriteError::StorageError(format!("acquire advisory barrier: {e}"))
            })?;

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
            let metadata =
                build_metadata(recorded, provenance).map_err(LedgerWriteError::StorageError)?;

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
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        load_events_from_pool(&self.pool, stream_id, None).await
    }

    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        load_events_from_pool(&self.pool, stream_id, Some(after_version)).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        let after_cursor_sql = i64::try_from(after_cursor)
            .map_err(|_| PortError::Unavailable("cursor exceeds BIGINT".to_owned()))?;
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|error| read_database_error(error, "begin replay"))?;

        // Acquire the global advisory commit-safe barrier before deriving
        // the watermark and hold it through the entire replay read. This
        // replaces the historic `LOCK TABLE events IN SHARE MODE`: the
        // advisory lock serializes only participants (writers + replay
        // readers) rather than blocking all table access, while still
        // preventing a lower BIGSERIAL sequence from committing after the
        // watermark was derived.
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "acquire advisory replay barrier"))?;

        let watermark_row = sqlx::query(
            "WITH snapshot_boundary AS MATERIALIZED ( \
                 SELECT pg_current_snapshot() AS snapshot \
             ) \
             SELECT pg_snapshot_xmin(snapshot)::text AS snapshot_xmin, \
                    (SELECT COALESCE(MAX(sequence_number), 0)::bigint FROM events) AS watermark \
             FROM snapshot_boundary",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| read_database_error(error, "derive commit-safe watermark"))?;
        let snapshot_xmin: String = watermark_row.get("snapshot_xmin");
        tracing::debug!(
            snapshot_xmin = %snapshot_xmin,
            "replay watermark derived under advisory barrier (xmin is protocol evidence, not standalone safety proof)"
        );
        let mut watermark_sql: i64 = watermark_row.get("watermark");

        let stream_ids = match scope {
            EventScope::All => None,
            EventScope::Streams(stream_ids) => Some(stream_ids.iter().copied().collect::<Vec<_>>()),
        };

        let event_rows = match stream_ids.as_deref() {
            Some([]) => Vec::new(),
            Some(stream_ids) => sqlx::query(
                "SELECT sequence_number, stream_id, stream_version, schema_version, event_type, \
                        actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events \
                 WHERE sequence_number > $1 AND sequence_number <= $2 \
                   AND stream_id = ANY($3) \
                 ORDER BY sequence_number ASC LIMIT $4",
            )
            .bind(after_cursor_sql)
            .bind(watermark_sql)
            .bind(stream_ids)
            .bind(ideapot_application::ports::realtime::REPLAY_PAGE_LIMIT as i64)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "load scoped global replay"))?,
            None => sqlx::query(
                "SELECT sequence_number, stream_id, stream_version, schema_version, event_type, \
                        actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events \
                 WHERE sequence_number > $1 AND sequence_number <= $2 \
                 ORDER BY sequence_number ASC LIMIT $3",
            )
            .bind(after_cursor_sql)
            .bind(watermark_sql)
            .bind(ideapot_application::ports::realtime::REPLAY_PAGE_LIMIT as i64)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "load global replay"))?,
        };
        if event_rows.len() == ideapot_application::ports::realtime::REPLAY_PAGE_LIMIT {
            watermark_sql = event_rows.last().expect("full page").get("sequence_number");
        }
        let watermark = LedgerPosition::try_from(watermark_sql)
            .map_err(|_| PortError::Unavailable("negative replay watermark".to_owned()))?;

        let head_rows = match stream_ids.as_deref() {
            Some([]) => Vec::new(),
            Some(stream_ids) => sqlx::query(
                "SELECT stream_id, \
                        MAX(stream_version) FILTER (WHERE sequence_number <= $1)::bigint \
                            AS before_version, \
                        MAX(stream_version) FILTER (WHERE sequence_number <= $2)::bigint \
                            AS watermark_version \
                 FROM events \
                 WHERE sequence_number <= $2 AND stream_id = ANY($3) \
                 GROUP BY stream_id",
            )
            .bind(after_cursor_sql)
            .bind(watermark_sql)
            .bind(stream_ids)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "load scoped replay heads"))?,
            None => sqlx::query(
                "WITH changed_streams AS MATERIALIZED ( \
                     SELECT DISTINCT stream_id FROM events \
                     WHERE sequence_number > $1 AND sequence_number <= $2 \
                 ) \
                 SELECT e.stream_id, \
                        MAX(e.stream_version) FILTER (WHERE e.sequence_number <= $1)::bigint \
                            AS before_version, \
                        MAX(e.stream_version)::bigint AS watermark_version \
                 FROM changed_streams \
                 JOIN events e USING (stream_id) \
                 WHERE e.sequence_number <= $2 \
                 GROUP BY e.stream_id",
            )
            .bind(after_cursor_sql)
            .bind(watermark_sql)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "load replay heads"))?,
        };

        // All reads complete under the advisory barrier; release it.
        transaction
            .commit()
            .await
            .map_err(|error| read_database_error(error, "commit replay transaction"))?;

        let mut events = Vec::with_capacity(event_rows.len());
        for row in &event_rows {
            let cursor_sql: i64 = row.get("sequence_number");
            let stream_version_sql: i64 = row.get("stream_version");
            events.push(SequencedEvent {
                cursor: LedgerPosition::try_from(cursor_sql).map_err(|_| {
                    PortError::Unavailable("negative event sequence number".to_owned())
                })?,
                stream_version: u64::try_from(stream_version_sql)
                    .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?,
                recorded: decode_recorded_row(row)
                    .map_err(|error| PortError::Unavailable(error.to_string()))?,
            });
        }

        let mut stream_versions_before = BTreeMap::new();
        let mut stream_versions_at_watermark = BTreeMap::new();
        for row in &head_rows {
            let stream_id: Uuid = row.get("stream_id");
            if let Some(version) = row.get::<Option<i64>, _>("before_version") {
                stream_versions_before.insert(
                    stream_id,
                    u64::try_from(version).map_err(|_| {
                        PortError::Unavailable("negative prior stream version".to_owned())
                    })?,
                );
            }
            if let Some(version) = row.get::<Option<i64>, _>("watermark_version") {
                stream_versions_at_watermark.insert(
                    stream_id,
                    u64::try_from(version).map_err(|_| {
                        PortError::Unavailable("negative watermark stream version".to_owned())
                    })?,
                );
            }
        }

        Ok(ReplayBatch {
            after_cursor,
            watermark,
            events,
            stream_versions_before,
            stream_versions_at_watermark,
        })
    }
}

fn read_database_error(error: sqlx::Error, operation: &str) -> PortError {
    if error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42501")
    {
        PortError::Denied
    } else {
        PortError::Unavailable(format!("{operation}: {error}"))
    }
}

async fn load_events_from_pool(
    pool: &PgPool,
    stream_id: Uuid,
    after_version: Option<u64>,
) -> Result<Vec<RecordedDomainEvent>, PortError> {
    let rows = if let Some(after) = after_version {
        sqlx::query(
            "SELECT stream_id, stream_version, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_hash, prev_hash, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id = $1 AND stream_version > $2 \
             ORDER BY stream_version ASC",
        )
        .bind(stream_id)
        .bind(
            i64::try_from(after)
                .map_err(|_| PortError::Unavailable("stream version exceeds BIGINT".to_owned()))?,
        )
        .fetch_all(pool)
        .await
        .map_err(|e| read_database_error(e, "load_events_from"))?
    } else {
        sqlx::query(
            "SELECT stream_id, stream_version, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_hash, prev_hash, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id = $1 \
             ORDER BY stream_version ASC",
        )
        .bind(stream_id)
        .fetch_all(pool)
        .await
        .map_err(|e| read_database_error(e, "load_events"))?
    };

    rows.iter().map(decode_recorded_row).collect()
}

pub(super) fn decode_recorded_row(row: &PgRow) -> Result<RecordedDomainEvent, PortError> {
    let event_type: String = row.get("event_type");
    let actor_kind_raw: String = row.get("actor_kind");
    let actor_id: String = row.get("actor_id");
    let payload_bytes: Vec<u8> = row.get("payload");
    let metadata: serde_json::Value = row.get("metadata");
    let schema_version: i32 = row.get("schema_version");
    let schema_version = u32::try_from(schema_version)
        .map_err(|_| PortError::Unavailable(format!("negative schema version for {event_type}")))?;
    let stream_version_sql: i64 = row.get("stream_version");

    // Metadata is non-authoritative: reconstruct the typed event, then verify
    // its canonical bytes against the hash-bound payload column.
    let domain_event = reconstruct_event(&event_type, &metadata).map_err(|error| {
        PortError::Unavailable(format!("event reconstruction ({event_type}): {error}"))
    })?;
    let payload = CanonicalBytes::from_storage(payload_bytes);
    verify_reconstructed_event_payload(&event_type, &domain_event, &payload).map_err(|error| {
        PortError::Unavailable(format!("event payload integrity ({event_type}): {error}"))
    })?;
    let event_id = match metadata.get("event_id") {
        None | Some(serde_json::Value::Null) => {
            // Legacy rows (pre-Story-3.1) store no metadata.event_id.
            // Fall back to the historic stream_version so those rows
            // remain readable without a migration.
            u64::try_from(stream_version_sql).map_err(|_| {
                PortError::Unavailable(format!(
                    "negative stream version for legacy event_id ({event_type})"
                ))
            })?
        }
        Some(value) => value.as_u64().ok_or_else(|| {
            // event_id is present but malformed (not a u64) — real
            // corruption, preserve the failure.
            PortError::Unavailable(format!(
                "metadata event_id malformed for {event_type}: {value}"
            ))
        })?,
    };

    Ok(RecordedDomainEvent {
        header: EventHeader {
            schema_version,
            event_id,
            actor: Actor {
                kind: parse_actor_kind(&actor_kind_raw),
                id: actor_id,
            },
            recorded_at: if metadata["recorded_at_micros"] == true {
                row.get("recorded_at_micros")
            } else {
                row.get("recorded_at_millis")
            },
            stream_id: row.get("stream_id"),
            payload,
        },
        event: domain_event,
    })
}

// ── Private helpers ───────────────────────────────────────────────────────────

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
    for pair in bytes.as_chunks::<2>().0 {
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
    recorded: &RecordedDomainEvent,
    provenance: Option<&ProvenanceCausation>,
) -> Result<serde_json::Value, String> {
    let event_json = domain_event_payload(&recorded.event)?;

    let mut metadata = serde_json::json!({
        "event": event_json,
        "event_id": recorded.header.event_id,
    });
    if let Some(prov) = provenance {
        if !prov.cause_event_ids.is_empty() || prov.originator.is_some() {
            let prov_json = serde_json::to_value(prov)
                .map_err(|e| format!("serialize provenance metadata: {e}"))?;
            metadata["provenance"] = prov_json;
        }
    }
    Ok(metadata)
}

/// Reconstruct the `DomainEvent` of an `events` row selecting `event_type` and `metadata`.
pub(super) fn reconstruct_row_event(row: &PgRow) -> Result<DomainEvent, PortError> {
    let event_type: String = row.get("event_type");
    let metadata: serde_json::Value = row.get("metadata");
    reconstruct_event(&event_type, &metadata).map_err(PortError::Unavailable)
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
        "AiSession" => {
            let event: ideapot_application::AiSessionEvent =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("AiSession deserialize: {e}"))?;
            Ok(DomainEvent::AiSession(event))
        }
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
        "DataProcessingApproved" => {
            let approval: ideapot_application::DataProcessingApproved =
                serde_json::from_value(event_json.clone())
                    .map_err(|e| format!("DataProcessingApproved deserialize: {e}"))?;
            Ok(DomainEvent::DataProcessingApproved(approval))
        }
        "RoundOpened" => Ok(DomainEvent::RoundOpened(round_opened_from_json(
            event_json,
        )?)),
        "TopicOpened" => serde_json::from_value::<TopicOpened>(event_json.clone())
            .map(DomainEvent::TopicOpened)
            .map_err(|error| format!("TopicOpened deserialize: {error}")),
        "TopicMemberAdmitted" => serde_json::from_value::<TopicMemberAdmitted>(event_json.clone())
            .map(DomainEvent::TopicMemberAdmitted)
            .map_err(|error| format!("TopicMemberAdmitted deserialize: {error}")),
        "TopicMemberRemoved" => serde_json::from_value::<TopicMemberRemoved>(event_json.clone())
            .map(DomainEvent::TopicMemberRemoved)
            .map_err(|error| format!("TopicMemberRemoved deserialize: {error}")),
        "TopicMemberRelated" => serde_json::from_value::<TopicMemberRelated>(event_json.clone())
            .map(DomainEvent::TopicMemberRelated)
            .map_err(|error| format!("TopicMemberRelated deserialize: {error}")),
        "TopicKeyQuestionPosed" => {
            serde_json::from_value::<ideapot_application::TopicKeyQuestionPosed>(event_json.clone())
                .map(DomainEvent::TopicKeyQuestionPosed)
                .map_err(|error| error.to_string())
        }
        "AlignmentRecorded" => {
            serde_json::from_value::<ideapot_application::AlignmentRecorded>(event_json.clone())
                .map(DomainEvent::AlignmentRecorded)
                .map_err(|error| error.to_string())
        }
        "AlignmentInvalidated" => {
            serde_json::from_value::<ideapot_application::AlignmentInvalidated>(event_json.clone())
                .map(DomainEvent::AlignmentInvalidated)
                .map_err(|error| error.to_string())
        }
        "TopicContextAdvanced" => {
            serde_json::from_value::<ideapot_application::TopicContextAdvanced>(event_json.clone())
                .map(DomainEvent::TopicContextAdvanced)
                .map_err(|error| error.to_string())
        }
        "MaterialRevised" => {
            serde_json::from_value::<ideapot_application::MaterialRevised>(event_json.clone())
                .map(DomainEvent::MaterialRevised)
                .map_err(|error| error.to_string())
        }
        "StanceRecorded" => {
            serde_json::from_value::<ideapot_application::StanceRecorded>(event_json.clone())
                .map(DomainEvent::StanceRecorded)
                .map_err(|error| error.to_string())
        }
        "DecisionProposed" => {
            serde_json::from_value::<ideapot_application::DecisionProposed>(event_json.clone())
                .map(DomainEvent::DecisionProposed)
                .map_err(|error| error.to_string())
        }
        "DecisionRevised" => {
            serde_json::from_value::<ideapot_application::DecisionRevised>(event_json.clone())
                .map(DomainEvent::DecisionRevised)
                .map_err(|error| error.to_string())
        }
        "DecisionStatementRecorded" => serde_json::from_value::<
            ideapot_application::DecisionStatementRecorded,
        >(event_json.clone())
        .map(DomainEvent::DecisionStatementRecorded)
        .map_err(|error| error.to_string()),
        "TopicPurposeRevised" => {
            serde_json::from_value::<ideapot_application::TopicPurposeRevised>(event_json.clone())
                .map(DomainEvent::TopicPurposeRevised)
                .map_err(|error| error.to_string())
        }
        "TopicInvariantProposed" => serde_json::from_value::<
            ideapot_application::TopicInvariantProposed,
        >(event_json.clone())
        .map(DomainEvent::TopicInvariantProposed)
        .map_err(|error| error.to_string()),
        "TopicInvariantRevised" => {
            serde_json::from_value::<ideapot_application::TopicInvariantRevised>(event_json.clone())
                .map(DomainEvent::TopicInvariantRevised)
                .map_err(|error| error.to_string())
        }
        "MaterialRegistered" => {
            serde_json::from_value::<ideapot_application::MaterialRegistered>(event_json.clone())
                .map(DomainEvent::MaterialRegistered)
                .map_err(|error| error.to_string())
        }
        "ItemShared" => {
            serde_json::from_value::<ideapot_application::ItemShared>(event_json.clone())
                .map(DomainEvent::ItemShared)
                .map_err(|error| error.to_string())
        }
        "ShareStopped" => {
            serde_json::from_value::<ideapot_application::ShareStopped>(event_json.clone())
                .map(DomainEvent::ShareStopped)
                .map_err(|error| error.to_string())
        }
        "ClaimRecorded" => {
            serde_json::from_value::<ideapot_application::ClaimRecorded>(event_json.clone())
                .map(DomainEvent::ClaimRecorded)
                .map_err(|error| error.to_string())
        }
        "ClaimReviewed" => {
            serde_json::from_value::<ideapot_application::ClaimReviewed>(event_json.clone())
                .map(DomainEvent::ClaimReviewed)
                .map_err(|error| error.to_string())
        }
        "ClaimRelated" => {
            serde_json::from_value::<ideapot_application::ClaimRelated>(event_json.clone())
                .map(DomainEvent::ClaimRelated)
                .map_err(|error| error.to_string())
        }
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
