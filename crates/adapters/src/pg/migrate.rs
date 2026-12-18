// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared, serialized PostgreSQL migration entry point.

use ideapot_application::{canonicalize, DomainEvent};
use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader};
use ideapot_kernel::Uuid;
use sqlx::Connection;
use sqlx::Row;
use sqlx::{migrate::Migrator, PgPool};
use std::collections::HashMap;

use super::ledger::{PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS};
use crate::ledger_codec::reconstruct_event;
use crate::legacy_identity::{
    legacy_membership_receipt_id, migrate_membership_receipt, plan_legacy_identity, LegacyEventRow,
    ReceiptEvent,
};

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");
const MIGRATION_LOCK: i64 = 0x4944_4541_504f_5401;

/// Apply all repository migrations while holding a database-wide advisory lock.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut connection = pool
        .acquire()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK)
        .execute(&mut *connection)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    let result = MIGRATOR.run(&mut *connection).await;
    if result.is_ok() {
        // One-shot durable-identity backfill (story 2.2) under the same lock.
        let backfill = match migrate_durable_identity(&mut connection).await {
            // Then the receipts of private questions and share summaries that
            // an earlier release stored with their answer inline (8.24).
            Ok(()) => migrate_answer_receipts(&mut connection).await,
            failed => failed,
        };
        if let Err(error) = backfill {
            let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
                .bind(MIGRATION_LOCK)
                .execute(&mut *connection)
                .await;
            return Err(error);
        }
    }
    let unlock = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(MIGRATION_LOCK)
        .execute(&mut *connection)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute);
    result?;
    unlock?;
    Ok(())
}

/// Highest migration version this build embeds (`migrations/`).
pub fn embedded_migrations_max() -> i64 {
    MIGRATOR
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// Number of migrations this build embeds.
pub fn embedded_migrations_count() -> usize {
    MIGRATOR.iter().count()
}

/// What a live database holds, as far as a rollback compatibility check
/// needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbState {
    /// Highest successfully applied migration version (0 when none).
    pub migrations_applied_max: i64,
    /// Number of successfully applied migrations.
    pub migrations_applied_count: i64,
    /// Highest `schema_version` over the ledger events (0 when there are none).
    pub ledger_event_schema_max: i64,
}

/// Reads [`DbState`] without migrating, writing or taking the migration
/// advisory lock: one read-only transaction.
pub async fn read_db_state(pool: &PgPool) -> Result<DbState, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SET TRANSACTION READ ONLY")
        .execute(&mut *transaction)
        .await?;
    let migrations = sqlx::query(
        "SELECT COALESCE(MAX(version), 0)::BIGINT AS max_version, COUNT(*)::BIGINT AS applied \
         FROM _sqlx_migrations WHERE success = true",
    )
    .fetch_one(&mut *transaction)
    .await?;
    let ledger =
        sqlx::query("SELECT COALESCE(MAX(schema_version), 0)::BIGINT AS max_schema FROM events")
            .fetch_one(&mut *transaction)
            .await?;
    transaction.rollback().await?;
    Ok(DbState {
        migrations_applied_max: migrations.get("max_version"),
        migrations_applied_count: migrations.get("applied"),
        ledger_event_schema_max: ledger.get("max_schema"),
    })
}

fn migration_error(message: String) -> sqlx::migrate::MigrateError {
    sqlx::migrate::MigrateError::Execute(sqlx::Error::Configuration(message.into()))
}

fn parse_uuid(
    column: &str,
    sequence_number: i64,
    raw: &str,
) -> Result<Uuid, sqlx::migrate::MigrateError> {
    raw.parse::<Uuid>().map_err(|_| {
        migration_error(format!(
            "malformed {column} at sequence {sequence_number}: {raw}"
        ))
    })
}

/// One-shot, idempotent data migration for durable event identity (0013).
///
/// Pass 1 (only when rows with a NULL `event_id` exist):
/// 1. every row of every affected stream is handed to the shared
///    [`plan_legacy_identity`] planner, which maps each legacy u64 id
///    (metadata.event_id, else stream_version) to its deterministic v5 UUID
///    (position-disambiguated when it repeats within a stream), fills the
///    envelope (column → metadata → `command_id`), and resolves embedded
///    legacy `used_event_ids` against the ORIGINAL event's stream — an
///    ambiguous or unresolvable reference fails the whole migration;
/// 2. each legacy payload is re-encoded under the current canonical encoding
///    from the planned metadata;
/// 3. the whole per-stream hash chain is recomputed under the new header
///    encoding and the metadata copies are updated to the text form.
///
/// Pass 2 (always): pre-patch `TopicMember` receipts whose stored
/// `MembershipResult.event_id` is still numeric are rewritten to the durable
/// UUID of the one event they committed, after checking that event really
/// carried that legacy id; current receipts are left untouched.
///
/// Both passes plus constraint installation run in ONE transaction guarded by
/// the writers' ledger advisory barrier (`PG_ADVISORY_LEDGER_NS` /
/// `PG_ADVISORY_LEDGER_BARRIER`), so appends cannot interleave with the chain
/// rewrite and an interrupted run rolls back cleanly and can simply be rerun.
/// The NOT NULL/UNIQUE finalization always runs so fresh databases and reruns
/// end with the identity constraints installed.
#[allow(clippy::disallowed_types)] // metadata JSON is the storage format here
async fn migrate_durable_identity(
    connection: &mut sqlx::PgConnection,
) -> Result<(), sqlx::migrate::MigrateError> {
    let mut tx = connection
        .begin()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

    // Writers (PgLedgerWriter::append, PgTopicStore::commit) serialize on this
    // transaction-scoped ledger barrier, not on MIGRATION_LOCK. Hold it for
    // the whole backfill so no append can interleave between our tail read and
    // the chain rewrite, and no replay observes a half-rewritten chain. It is
    // released automatically when the transaction commits or rolls back.
    sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
        .bind(PG_ADVISORY_LEDGER_NS)
        .bind(PG_ADVISORY_LEDGER_BARRIER)
        .execute(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

    // sequence_number → legacy id of every row planned in this run.
    let mut planned_legacy: HashMap<i64, u64> = HashMap::new();

    let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events WHERE event_id IS NULL")
        .fetch_one(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

    if pending > 0 {
        let rows = sqlx::query(
            "SELECT sequence_number, stream_id, stream_version, schema_version, event_type, \
                    command_id, actor_kind, actor_id, metadata, event_id, causation_id, \
                    correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id IN \
                 (SELECT DISTINCT stream_id FROM events WHERE event_id IS NULL) \
             ORDER BY stream_id, stream_version ASC",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

        let mut inputs = Vec::with_capacity(rows.len());
        for row in &rows {
            let sequence_number: i64 = row.get("sequence_number");
            let optional = |column: &str| -> Result<Option<Uuid>, sqlx::migrate::MigrateError> {
                row.get::<Option<String>, _>(column)
                    .map(|raw| parse_uuid(column, sequence_number, &raw))
                    .transpose()
            };
            inputs.push(LegacyEventRow {
                sequence_number,
                stream_id: parse_uuid(
                    "stream_id",
                    sequence_number,
                    &row.get::<String, _>("stream_id"),
                )?,
                stream_version: u64::try_from(row.get::<i64, _>("stream_version")).map_err(
                    |_| {
                        migration_error(format!(
                            "negative stream version at sequence {sequence_number}"
                        ))
                    },
                )?,
                command_id: parse_uuid(
                    "command_id",
                    sequence_number,
                    &row.get::<String, _>("command_id"),
                )?,
                metadata: row.get("metadata"),
                event_id: optional("event_id")?,
                causation_id: optional("causation_id")?,
                correlation_id: optional("correlation_id")?,
            });
        }
        let stream_of: Vec<Uuid> = inputs.iter().map(|input| input.stream_id).collect();
        let planned = plan_legacy_identity(inputs).map_err(migration_error)?;

        let mut prev = genesis_prev_hash();
        let mut current_stream: Option<Uuid> = None;
        for ((row, plan), stream_id) in rows.iter().zip(planned).zip(stream_of) {
            if current_stream != Some(stream_id) {
                current_stream = Some(stream_id);
                prev = genesis_prev_hash();
            }
            let sequence_number = plan.sequence_number;
            if let Some(legacy) = plan.legacy_id {
                planned_legacy.insert(sequence_number, legacy);
            }
            let metadata = plan.metadata;
            let event_type: String = row.get("event_type");

            // Regenerate the canonical payload under the current encoding:
            // legacy rows predate both the hyphenated-text UUID encoding and
            // the EventId UUID type. Rebuild the event from the planned
            // metadata JSON and re-canonicalize, mirroring the read path.
            let event: DomainEvent =
                reconstruct_event(&event_type, &metadata).map_err(migration_error)?;
            let payload = canonicalize(&event);

            let actor_kind: String = row.get("actor_kind");
            let actor_id: String = row.get("actor_id");
            let schema_version: i32 = row.get("schema_version");
            let kind = match actor_kind.as_str() {
                "Agent" => ActorKind::Agent,
                "System" => ActorKind::System,
                _ => ActorKind::Human,
            };
            let recorded_at: i64 =
                if metadata.get("recorded_at_micros") == Some(&serde_json::Value::Bool(true)) {
                    row.get("recorded_at_micros")
                } else {
                    row.get("recorded_at_millis")
                };
            let header = EventHeader {
                schema_version: u32::try_from(schema_version).map_err(|_| {
                    migration_error(format!(
                        "negative schema version at sequence {sequence_number}"
                    ))
                })?,
                event_id: plan.event_id,
                causation_id: plan.causation_id,
                correlation_id: plan.correlation_id,
                actor: Actor { kind, id: actor_id },
                recorded_at,
                stream_id,
                payload: CanonicalBytes::from_storage(payload.as_bytes().to_vec()),
            };
            let current = event_hash(&prev, &header);

            sqlx::query(
                "UPDATE events SET event_id = $1, causation_id = $2, correlation_id = $3, \
                        event_hash = $4, prev_hash = $5, payload = $6, metadata = $7 \
                 WHERE sequence_number = $8",
            )
            .bind(plan.event_id.to_string())
            .bind(plan.causation_id.to_string())
            .bind(plan.correlation_id.to_string())
            .bind(current.as_bytes().as_slice())
            .bind(prev.as_bytes().as_slice())
            .bind(payload.as_bytes())
            .bind(metadata)
            .bind(sequence_number)
            .execute(&mut *tx)
            .await
            .map_err(sqlx::migrate::MigrateError::Execute)?;

            prev = current;
        }
    }

    migrate_membership_receipts(&mut tx, &planned_legacy).await?;

    // Constraint finalization always runs — including on fresh databases with
    // zero pending rows — so the identity columns are authoritative everywhere.
    sqlx::query(
        "ALTER TABLE events ALTER COLUMN event_id SET NOT NULL, \
                ALTER COLUMN causation_id SET NOT NULL, \
                ALTER COLUMN correlation_id SET NOT NULL",
    )
    .execute(&mut *tx)
    .await
    .map_err(sqlx::migrate::MigrateError::Execute)?;
    sqlx::query("CREATE UNIQUE INDEX IF NOT EXISTS idx_events_event_id ON events (event_id)")
        .execute(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

    tx.commit()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    Ok(())
}

/// Rewrites every `AskQuestion` and `ComposeSummary` receipt that holds its
/// answer inline into the reference-only form a new command writes, in one
/// transaction: the output reference comes from the one `QuestionAnswered` or
/// `SummaryComposed` event the receipt committed, and a receipt for which that
/// is not exactly one event fails the migration, naming its command type, scope
/// and key. Receipts already in the new form are not selected, so a rerun, and
/// a database without any inline receipt, change nothing.
async fn migrate_answer_receipts(
    connection: &mut sqlx::PgConnection,
) -> Result<(), sqlx::migrate::MigrateError> {
    let mut tx = connection
        .begin()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    let receipts = super::answer_receipts::inline_answer_receipts(&mut tx)
        .await
        .map_err(migration_error)?;
    for receipt in &receipts {
        receipt.rewrite(&mut tx).await.map_err(migration_error)?;
    }
    tx.commit()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    Ok(())
}

/// Rewrite pre-patch numeric `TopicMember` receipts (see
/// [`migrate_membership_receipt`]). Runs on every migration; current receipts
/// cost one JSON parse each and are never rewritten.
async fn migrate_membership_receipts(
    tx: &mut sqlx::PgConnection,
    planned_legacy: &HashMap<i64, u64>,
) -> Result<(), sqlx::migrate::MigrateError> {
    let receipts = sqlx::query(
        "SELECT principal_id, scope_marker, idempotency_key, result_bytes, sequence_numbers \
         FROM command_idempotency WHERE command_type = 'TopicMember'",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(sqlx::migrate::MigrateError::Execute)?;
    for receipt in receipts {
        let bytes: Vec<u8> = receipt.get("result_bytes");
        if legacy_membership_receipt_id(&bytes)
            .map_err(migration_error)?
            .is_none()
        {
            continue;
        }
        let sequences: Vec<i64> = receipt.get("sequence_numbers");
        let committed = sqlx::query(
            "SELECT sequence_number, event_id, stream_id, stream_version FROM events \
             WHERE sequence_number = ANY($1) ORDER BY sequence_number",
        )
        .bind(&sequences)
        .fetch_all(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?
        .iter()
        .map(|row| {
            let sequence_number: i64 = row.get("sequence_number");
            let event_id: Option<String> = row.get("event_id");
            let event_id = event_id.ok_or_else(|| {
                migration_error(format!(
                    "receipt event at sequence {sequence_number} has no durable id"
                ))
            })?;
            Ok(ReceiptEvent {
                event_id: parse_uuid("event_id", sequence_number, &event_id)?,
                stream_id: parse_uuid(
                    "stream_id",
                    sequence_number,
                    &row.get::<String, _>("stream_id"),
                )?,
                stream_version: u64::try_from(row.get::<i64, _>("stream_version")).map_err(
                    |_| {
                        migration_error(format!(
                            "negative stream version at sequence {sequence_number}"
                        ))
                    },
                )?,
                legacy_id: planned_legacy.get(&sequence_number).copied(),
            })
        })
        .collect::<Result<Vec<_>, sqlx::migrate::MigrateError>>()?;
        let principal_id: String = receipt.get("principal_id");
        let scope_marker: String = receipt.get("scope_marker");
        let idempotency_key: String = receipt.get("idempotency_key");
        let rewritten = migrate_membership_receipt(&bytes, &committed).map_err(|error| {
            migration_error(format!(
                "TopicMember receipt {principal_id}/{scope_marker}/{idempotency_key}: {error}"
            ))
        })?;
        if let Some(rewritten) = rewritten {
            sqlx::query(
                "UPDATE command_idempotency SET result_bytes = $1 \
                 WHERE principal_id = $2 AND command_type = 'TopicMember' \
                   AND scope_marker = $3 AND idempotency_key = $4",
            )
            .bind(rewritten)
            .bind(principal_id)
            .bind(scope_marker)
            .bind(idempotency_key)
            .execute(&mut *tx)
            .await
            .map_err(sqlx::migrate::MigrateError::Execute)?;
        }
    }
    Ok(())
}
