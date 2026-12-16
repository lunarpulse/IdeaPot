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
use std::collections::{BTreeMap, HashMap};
use tracing::instrument;

use crate::event_wire::{domain_event_payload, event_type_name};
use crate::ledger_codec::{
    ledger_row_facts, reconstruct_event, verify_reconstructed_event_payload, LedgerRowCoordinates,
    VERIFY_PAGE_ROWS,
};

use ideapot_application::{
    checkpoint::{LedgerRowComparison, LedgerSnapshotFacts, LedgerVerified, StreamCheckpoint},
    ports::{
        ledger::{
            AppendResult, LedgerReaderPort, LedgerVerificationReadPort, LedgerVerifyError,
            LedgerWriteError, LedgerWriterPort, StreamCheckpointRead, StreamCheckpointReadError,
            StreamCheckpointReadPort,
        },
        persistence::PortError,
        realtime::{EventScope, ReplayBatch, SequencedEvent},
    },
    EventWithMeta, RecordedDomainEvent,
};
use ideapot_kernel::LedgerPosition;
use ideapot_kernel::{
    canonical::{CanonicalBytes, Hash},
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

/// Bind form for uuid-valued TEXT columns (AD-2/AD-12: canonical lowercase-hyphen).
pub(super) fn uuid_text(id: Uuid) -> String {
    id.to_string()
}

/// Strictly parse a uuid-valued TEXT column (AD-2/AD-12: canonical
/// lowercase-hyphen form). Storage-sourced text MUST already be canonical;
/// uppercase, unhyphenated, braced, and URN forms are corrupt and rejected
/// rather than silently normalized.
pub(super) fn parse_canonical_uuid(column: &str, raw: &str) -> Result<Uuid, PortError> {
    let invalid = || {
        PortError::Unavailable(format!(
            "malformed {column} identity (expected canonical UUID text): {raw}"
        ))
    };
    let parsed: Uuid = raw.parse().map_err(|_| invalid())?;
    if parsed.to_string() != raw {
        return Err(invalid());
    }
    Ok(parsed)
}

/// Parse a uuid-valued TEXT column back into [`Uuid`].
pub(super) fn parse_uuid(column: &str, raw: String) -> Result<Uuid, PortError> {
    parse_canonical_uuid(column, &raw)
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
        .bind(uuid_text(stream_id))
        .bind(uuid_text(command_id))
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
        .bind(uuid_text(stream_id))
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
            .bind(uuid_text(stream_id))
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
                  event_id, causation_id, correlation_id, \
                  actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                         to_timestamp($15::numeric / 1000.0)) \
                 RETURNING sequence_number",
            )
            .bind(uuid_text(stream_id))
            .bind(stream_version as i64)
            .bind(recorded.header.schema_version as i32)
            .bind(event_type)
            .bind(uuid_text(command_id))
            .bind(recorded.header.event_id.to_string())
            .bind(recorded.header.causation_id.to_string())
            .bind(recorded.header.correlation_id.to_string())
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
        .bind(uuid_text(stream_id))
        .bind(uuid_text(command_id))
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
        .bind(uuid_text(stream_id))
        .bind(uuid_text(command_id))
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
                        event_id, causation_id, correlation_id, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events \
                 WHERE sequence_number > $1 AND sequence_number <= $2 \
                   AND stream_id = ANY($3) \
                 ORDER BY sequence_number ASC LIMIT $4",
            )
            .bind(after_cursor_sql)
            .bind(watermark_sql)
            .bind(
                stream_ids
                    .iter()
                    .map(|id| uuid_text(*id))
                    .collect::<Vec<_>>(),
            )
            .bind(ideapot_application::ports::realtime::REPLAY_PAGE_LIMIT as i64)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|error| read_database_error(error, "load scoped global replay"))?,
            None => sqlx::query(
                "SELECT sequence_number, stream_id, stream_version, schema_version, event_type, \
                        actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
                        event_id, causation_id, correlation_id, \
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
            .bind(
                stream_ids
                    .iter()
                    .map(|id| uuid_text(*id))
                    .collect::<Vec<_>>(),
            )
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
                recorded: decode_recorded_row(row)?,
            });
        }

        let mut stream_versions_before = BTreeMap::new();
        let mut stream_versions_at_watermark = BTreeMap::new();
        for row in &head_rows {
            let stream_id = parse_uuid("stream_id", row.get("stream_id"))?;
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

#[async_trait]
impl StreamCheckpointReadPort for PgLedgerReader {
    async fn read_stream_tails(
        &self,
        cutoff: Option<u64>,
    ) -> Result<StreamCheckpointRead, StreamCheckpointReadError> {
        use StreamCheckpointReadError::{NotACommitBoundary, Storage};
        let cutoff = cutoff
            .map(i64::try_from)
            .transpose()
            .map_err(|_| NotACommitBoundary)?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| Storage(read_database_error(e, "begin checkpoint read")))?;
        // Same lock as every writer: no batch is half-committed while the
        // watermark, boundary check and rows are read in this transaction.
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(|e| Storage(read_database_error(e, "acquire checkpoint barrier")))?;
        let latest: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0)::bigint FROM events")
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| Storage(read_database_error(e, "read checkpoint watermark")))?;
        let position = cutoff.unwrap_or(latest);
        if cutoff.is_some() && position != 0 {
            if position > latest {
                return Err(NotACommitBoundary);
            }
            let own: Option<String> = sqlx::query_scalar(
                "SELECT command_id::text FROM events WHERE sequence_number = $1",
            )
            .bind(position)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| Storage(read_database_error(e, "read checkpoint boundary")))?;
            let next: Option<String> = sqlx::query_scalar(
                "SELECT command_id::text FROM events WHERE sequence_number > $1 \
                 ORDER BY sequence_number LIMIT 1",
            )
            .bind(position)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| Storage(read_database_error(e, "read checkpoint successor")))?;
            // A batch shares one command id; equal ids cannot be told apart
            // from a batch, so the position is not proven to be a boundary.
            match own {
                Some(own) if next.as_deref() != Some(own.as_str()) => {}
                _ => return Err(NotACommitBoundary),
            }
        }
        let rows = sqlx::query(
            "SELECT DISTINCT ON (stream_id) stream_id::text AS stream_id, stream_version, \
                    event_hash \
             FROM events WHERE sequence_number <= $1 \
             ORDER BY stream_id, sequence_number DESC",
        )
        .bind(position)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| Storage(read_database_error(e, "read checkpoint tails")))?;
        tx.commit()
            .await
            .map_err(|e| Storage(read_database_error(e, "end checkpoint read")))?;
        let mut tails = rows
            .iter()
            .map(|row| {
                let id = parse_uuid("stream_id", row.get("stream_id"))?;
                let hash: Vec<u8> = row.get("event_hash");
                crate::ledger_codec::checkpoint_stream_tail(id, row.get("stream_version"), &hash)
            })
            .collect::<Result<Vec<_>, PortError>>()
            .map_err(Storage)?;
        tails.sort_by_key(|tail| *tail.stream_id.as_bytes());
        Ok(StreamCheckpointRead {
            position: u64::try_from(position).map_err(|_| NotACommitBoundary)?,
            tails,
        })
    }
}

#[async_trait]
impl LedgerVerificationReadPort for PgLedgerReader {
    async fn verify_against_checkpoint(
        &self,
        checkpoint: &StreamCheckpoint,
    ) -> Result<LedgerVerified, LedgerVerifyError> {
        Box::pin(verify_snapshot(&self.pool, checkpoint)).await
    }
}

// Never echoes the database error: a verification report carries no storage text.
fn unreadable(_: sqlx::Error) -> LedgerVerifyError {
    LedgerVerifyError::Unreadable
}

/// One read-only REPEATABLE READ snapshot: head, boundary and every row page
/// come from it, so a concurrent batch is seen entirely or not at all. Writers
/// are serialized by the ledger barrier lock until they commit, so the
/// snapshot is always a prefix of the commit order.
async fn verify_snapshot(
    pool: &PgPool,
    checkpoint: &StreamCheckpoint,
) -> Result<LedgerVerified, LedgerVerifyError> {
    let cutoff = i64::try_from(checkpoint.cutoff()).map_err(|_| LedgerVerifyError::Unreadable)?;
    let mut tx = pool.begin().await.map_err(unreadable)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(unreadable)?;
    let observed: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0)::bigint FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(unreadable)?;
    let cutoff_is_boundary = if cutoff == 0 {
        true
    } else {
        let own: Option<String> =
            sqlx::query_scalar("SELECT command_id::text FROM events WHERE sequence_number = $1")
                .bind(cutoff)
                .fetch_optional(&mut *tx)
                .await
                .map_err(unreadable)?;
        let next: Option<String> = sqlx::query_scalar(
            "SELECT command_id::text FROM events WHERE sequence_number > $1 \
             ORDER BY sequence_number LIMIT 1",
        )
        .bind(cutoff)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unreadable)?;
        // Same predicate as the checkpoint tail read.
        matches!(own, Some(own) if next.as_deref() != Some(own.as_str()))
    };

    let mut comparison = LedgerRowComparison::new(checkpoint);
    // One ordered pass inside the snapshot, read through a cursor in fixed-size
    // pages: the sort happens once, with no per-page rescan and no synthetic
    // lower bound a malformed first row could fall below. Raw byte order of the
    // canonical UUID text is the signed inventory's order; the "C" collation
    // keeps it independent of the database locale.
    sqlx::query(
        "DECLARE ledger_verification NO SCROLL CURSOR FOR \
         SELECT sequence_number, stream_id::text AS stream_id, stream_version, \
                schema_version, event_type, actor_kind, actor_id, \
                payload, metadata, event_hash, prev_hash, \
                event_id, causation_id, correlation_id, \
                (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
         FROM events \
         ORDER BY stream_id::text COLLATE \"C\", sequence_number",
    )
    .execute(&mut *tx)
    .await
    .map_err(unreadable)?;
    let fetch = format!("FETCH FORWARD {VERIFY_PAGE_ROWS} FROM ledger_verification");
    loop {
        let rows = sqlx::query(sqlx::AssertSqlSafe(fetch.clone()))
            .fetch_all(&mut *tx)
            .await
            .map_err(unreadable)?;
        for row in &rows {
            let sequence: i64 = row.try_get("sequence_number").map_err(unreadable)?;
            let stream: String = row.try_get("stream_id").map_err(unreadable)?;
            let version: i64 = row.try_get("stream_version").map_err(unreadable)?;
            // Coordinates first: a row that cannot be located is never decoded.
            let at = LedgerRowCoordinates::parse(sequence, &stream, version)
                .ok_or(LedgerVerifyError::Unreadable)?;
            // Not the declared 32-byte value: chain evidence that cannot link,
            // reported at the row's own coordinates.
            let prev_hash: Vec<u8> = row.try_get("prev_hash").unwrap_or_default();
            let stored_hash: Vec<u8> = row.try_get("event_hash").unwrap_or_default();
            let header = verification_header(row);
            comparison
                .push(&ledger_row_facts(
                    at,
                    header.as_ref(),
                    &prev_hash,
                    &stored_hash,
                ))
                .map_err(LedgerVerifyError::Mismatch)?;
        }
        if rows.len() < VERIFY_PAGE_ROWS {
            break;
        }
    }
    tx.rollback().await.map_err(unreadable)?;
    comparison
        .finish(LedgerSnapshotFacts {
            observed_through: u64::try_from(observed).map_err(|_| LedgerVerifyError::Unreadable)?,
            cutoff_is_boundary,
        })
        .map_err(LedgerVerifyError::Mismatch)
}

/// The header the writer hashed, or `None` when the content columns do not
/// reconstruct it. Every read is fallible: stored JSON deeper than the decoder
/// allows is a row that does not reconstruct, not a panic. Unlike the replay
/// decode, an unknown actor kind is corruption here, not a Human.
fn verification_header(row: &PgRow) -> Option<EventHeader> {
    let event_type: String = row.try_get("event_type").ok()?;
    let kind = match row.try_get::<String, _>("actor_kind").ok()?.as_str() {
        "Agent" => ActorKind::Agent,
        "Human" => ActorKind::Human,
        "System" => ActorKind::System,
        _ => return None,
    };
    let metadata: serde_json::Value = row.try_get("metadata").ok()?;
    let event = reconstruct_event(&event_type, &metadata).ok()?;
    let payload = CanonicalBytes::from_storage(row.try_get("payload").ok()?);
    verify_reconstructed_event_payload(&event_type, &event, &payload).ok()?;
    let identity = |column: &str| -> Option<Uuid> {
        let raw: Option<String> = row.try_get(column).ok()?;
        parse_canonical_uuid(column, raw.as_deref()?).ok()
    };
    let recorded_at = if metadata["recorded_at_micros"] == true {
        row.try_get("recorded_at_micros").ok()?
    } else {
        row.try_get("recorded_at_millis").ok()?
    };
    Some(EventHeader {
        schema_version: u32::try_from(row.try_get::<i32, _>("schema_version").ok()?).ok()?,
        event_id: identity("event_id")?,
        causation_id: identity("causation_id")?,
        correlation_id: identity("correlation_id")?,
        actor: Actor {
            kind,
            id: row.try_get("actor_id").ok()?,
        },
        recorded_at,
        stream_id: parse_canonical_uuid("stream_id", &row.try_get::<String, _>("stream_id").ok()?)
            .ok()?,
        payload,
    })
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
                    event_id, causation_id, correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id = $1 AND stream_version > $2 \
             ORDER BY stream_version ASC",
        )
        .bind(uuid_text(stream_id))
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
                    event_id, causation_id, correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id = $1 \
             ORDER BY stream_version ASC",
        )
        .bind(uuid_text(stream_id))
        .fetch_all(pool)
        .await
        .map_err(|e| read_database_error(e, "load_events"))?
    };

    rows.iter().map(decode_recorded_row).collect()
}

pub(crate) fn decode_recorded_row(row: &PgRow) -> Result<RecordedDomainEvent, PortError> {
    let event_type: String = row.get("event_type");
    let actor_kind_raw: String = row.get("actor_kind");
    let actor_id: String = row.get("actor_id");
    let payload_bytes: Vec<u8> = row.get("payload");
    let metadata: serde_json::Value = row.get("metadata");
    let schema_version: i32 = row.get("schema_version");
    let schema_version = u32::try_from(schema_version)
        .map_err(|_| PortError::Unavailable(format!("negative schema version for {event_type}")))?;

    // Metadata is non-authoritative: reconstruct the typed event, then verify
    // its canonical bytes against the hash-bound payload column.
    let domain_event = reconstruct_event(&event_type, &metadata).map_err(|error| {
        PortError::Unavailable(format!("event reconstruction ({event_type}): {error}"))
    })?;
    let payload = CanonicalBytes::from_storage(payload_bytes);
    verify_reconstructed_event_payload(&event_type, &domain_event, &payload).map_err(|error| {
        PortError::Unavailable(format!("event payload integrity ({event_type}): {error}"))
    })?;
    // Identity columns are authoritative post-0013; a NULL or unparsable id is
    // real corruption (the one-shot migration backfills every legacy row).
    let parse_id = |column: &str, raw: Option<&str>| -> Result<Uuid, PortError> {
        let raw = raw.ok_or_else(|| {
            PortError::Unavailable(format!("missing {column} identity column ({event_type})"))
        })?;
        parse_canonical_uuid(column, raw).map_err(|_| {
            PortError::Unavailable(format!("malformed {column} identity ({event_type}): {raw}"))
        })
    };
    let event_id = parse_id("event_id", row.get("event_id"))?;
    let causation_id = parse_id("causation_id", row.get("causation_id"))?;
    let correlation_id = parse_id("correlation_id", row.get("correlation_id"))?;

    Ok(RecordedDomainEvent {
        header: EventHeader {
            schema_version,
            event_id,
            causation_id,
            correlation_id,
            actor: Actor {
                kind: parse_actor_kind(&actor_kind_raw),
                id: actor_id,
            },
            recorded_at: if metadata["recorded_at_micros"] == true {
                row.get("recorded_at_micros")
            } else {
                row.get("recorded_at_millis")
            },
            stream_id: parse_uuid("stream_id", row.get("stream_id"))?,
            payload,
        },
        event: domain_event,
    })
}

/// Per-stream hash-chain state accumulated across one rebuild window. Rows
/// are folded strictly in global sequence order; a stream's first in-window
/// row is anchored to its true predecessor (see [`anchor`]) before the row
/// decodes, so consecutive rows of a stream always link, including across
/// the window boundary.
#[derive(Default)]
pub(super) struct ProjectionRebuildChain {
    streams: HashMap<Uuid, (u64, Hash)>,
}
impl ProjectionRebuildChain {
    /// Seed the expected predecessor for a stream's FIRST row inside the
    /// replay window (story 2.7 patch pass). Without an anchor, that row's
    /// stored `prev_hash` would only ever be checked against itself — a
    /// self-consistent rewrite of `prev_hash` + `event_hash` would fold.
    /// Version 1 anchors to `genesis_prev_hash()`; a later version anchors
    /// to the actual stored predecessor row's `event_hash`.
    pub(super) fn anchor(&mut self, stream_id: Uuid, previous_version: u64, previous_hash: Hash) {
        self.streams
            .insert(stream_id, (previous_version, previous_hash));
    }
}

/// Decode an `events` row for a projection rebuild (story 2.7): everything
/// [`decode_recorded_row`] verifies — the metadata-reconstructed event must
/// canonicalize to the hash-bound `payload` bytes — plus the stored chain
/// columns. The row's own `event_hash` must equal `event_hash(prev_hash,
/// header)`, and a stream's consecutive rows inside the window must link. A
/// divergent or tampered row is rejected loudly, never silently skipped
/// (retro action 3 / audit #5).
pub(super) fn decode_rebuild_row(
    row: &PgRow,
    chain: &mut ProjectionRebuildChain,
) -> Result<RecordedDomainEvent, PortError> {
    let recorded = decode_recorded_row(row)?;
    let event_type: String = row.get("event_type");
    let sequence: i64 = row.get("sequence_number");
    let stream_version = u64::try_from(row.get::<i64, _>("stream_version"))
        .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?;
    let parse_hash = |column: &str, bytes: &[u8]| -> Result<Hash, PortError> {
        let mut raw = [0_u8; 32];
        if bytes.len() != raw.len() {
            return Err(PortError::Unavailable(format!(
                "event hash chain integrity ({event_type}) at sequence {sequence}: \
                 {column} must be exactly 32 bytes"
            )));
        }
        raw.copy_from_slice(bytes);
        Ok(Hash::from_bytes(raw))
    };
    let stored_event_hash = parse_hash("event_hash", row.get("event_hash"))?;
    let prev_hash = parse_hash("prev_hash", row.get("prev_hash"))?;
    if event_hash(&prev_hash, &recorded.header) != stored_event_hash {
        return Err(PortError::Unavailable(format!(
            "event hash chain integrity ({event_type}) at sequence {sequence}: \
             stored event_hash does not match hash(prev_hash, header)"
        )));
    }
    if let Some(&(previous_version, previous_hash)) = chain.streams.get(&recorded.header.stream_id)
    {
        if stream_version != previous_version + 1 || prev_hash != previous_hash {
            return Err(PortError::Unavailable(format!(
                "event hash chain integrity ({event_type}) at sequence {sequence}: \
                 prev_hash does not link the preceding event of the stream"
            )));
        }
    }
    chain.streams.insert(
        recorded.header.stream_id,
        (stream_version, stored_event_hash),
    );
    Ok(recorded)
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
        // Debug/reconstruction copies; the event_id/causation_id/
        // correlation_id columns are authoritative.
        "event_id": recorded.header.event_id.to_string(),
        "causation_id": recorded.header.causation_id.to_string(),
        "correlation_id": recorded.header.correlation_id.to_string(),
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

#[cfg(test)]
mod canonical_uuid_tests {
    use super::parse_canonical_uuid;
    use ideapot_application::ports::PortError;

    #[test]
    fn accepts_canonical_lowercase_hyphen_uuid_text() {
        let raw = "67e55044-10b1-426f-9247-bb680e5fe0c8";
        let parsed = parse_canonical_uuid("stream_id", raw).expect("canonical text must parse");
        assert_eq!(parsed.to_string(), raw);
    }

    #[test]
    fn rejects_noncanonical_stored_uuid_text() {
        for raw in [
            // Uppercase hex.
            "F9168C5E-CEB2-4FAA-B6BF-329BF39FA1E4",
            // Mixed case.
            "F9168C5E-CEB2-4faa-B6BF-329BF39FA1E4",
            // Unhyphenated (simple) form.
            "67e5504410b1426f9247bb680e5fe0c8",
            // Braced form.
            "{67e55044-10b1-426f-9247-bb680e5fe0c8}",
            // URN form.
            "urn:uuid:67e55044-10b1-426f-9247-bb680e5fe0c8",
        ] {
            match parse_canonical_uuid("stream_id", raw) {
                Err(PortError::Unavailable(message)) => {
                    assert!(message.contains("stream_id"), "{message}");
                }
                other => panic!("expected Unavailable for {raw:?}, got {other:?}"),
            }
        }
    }
}
