// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared, serialized PostgreSQL migration entry point.

use ideapot_application::{canonicalize, DomainEvent};
use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader};
use ideapot_kernel::Uuid;
use sqlx::Connection;
use sqlx::Row;
use sqlx::{migrate::Migrator, PgPool};
use std::collections::HashSet;

use super::ledger::{PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS};
use crate::ledger_codec::reconstruct_event;

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");
const MIGRATION_LOCK: i64 = 0x4944_4541_504f_5401;

/// Dedicated v5 namespace for the legacy u64 → UUID mapping so mapped ids can
/// never collide with `Uuid::now_v7()` production ids or other namespaces.
const LEGACY_EVENT_ID_NAMESPACE: Uuid = Uuid::from_u128(0x6f9c_21d4_3b87_4e15_9a30_5c62_8e0f_1a7d);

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
        let backfill = migrate_durable_identity(&mut connection).await;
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

fn migration_error(message: String) -> sqlx::migrate::MigrateError {
    sqlx::migrate::MigrateError::Execute(sqlx::Error::Configuration(message.into()))
}

/// Deterministic v5 mapping for a legacy u64 event id: never collides with
/// production UUIDv7 ids and is stable across reruns.
pub fn legacy_event_uuid(stream_id: Uuid, legacy: u64) -> Uuid {
    Uuid::new_v5(
        &LEGACY_EVENT_ID_NAMESPACE,
        format!("{stream_id}:{legacy}").as_bytes(),
    )
}

/// Disambiguated mapping for legacy ids that repeat within one stream (possible
/// pre-patch: the old schema only enforced uniqueness of (stream_id,
/// stream_version)). The row's authoritative stream position is folded into the
/// v5 input so every row still gets a distinct, deterministic, restart-stable
/// UUID instead of failing at unique-index creation.
pub fn legacy_event_uuid_at_position(stream_id: Uuid, legacy: u64, stream_version: u64) -> Uuid {
    Uuid::new_v5(
        &LEGACY_EVENT_ID_NAMESPACE,
        format!("{stream_id}:{legacy}:{stream_version}").as_bytes(),
    )
}

/// Rewrite legacy numeric `used_event_ids` references (pre-patch `EventId =
/// u64`) to their mapped UUID text form anywhere they appear in the stored
/// event JSON (e.g. `AiSessionEvent::EvidenceUsed`, nested
/// `ComposeSummary.generation`).
#[allow(clippy::disallowed_types)] // metadata JSON is the storage format here
fn migrate_legacy_event_references(event_json: Option<&mut serde_json::Value>, stream_id: Uuid) {
    let Some(event_json) = event_json else {
        return;
    };
    let serde_json::Value::Object(fields) = event_json else {
        return;
    };
    for (key, value) in fields.iter_mut() {
        if key == "used_event_ids" {
            if let serde_json::Value::Array(items) = value {
                for item in items.iter_mut() {
                    if let Some(legacy) = item.as_u64() {
                        *item = serde_json::Value::String(
                            legacy_event_uuid(stream_id, legacy).to_string(),
                        );
                    }
                }
            }
        } else {
            migrate_legacy_event_references(Some(value), stream_id);
        }
    }
}

/// One-shot, idempotent data migration for durable event identity (0013).
///
/// For every stream that still has rows with a NULL `event_id`:
/// 1. map each legacy u64 id (metadata.event_id, else stream_version) to a
///    deterministic v5 UUID and fill `causation_id`/`correlation_id` with the
///    row's `command_id`; legacy ids repeated within a stream are
///    disambiguated by stream position
///    ([`legacy_event_uuid_at_position`]);
/// 2. re-encode each legacy payload under the current canonical encoding
///    (pre-patch payloads canonicalized UUIDs numerically and stored
///    `used_event_ids` as JSON numbers): the event is reconstructed from the
///    migrated metadata JSON, embedded legacy event-id references are mapped,
///    and canonical payload bytes + metadata are regenerated;
/// 3. recompute the whole per-stream hash chain under the new header encoding;
/// 4. update the metadata copies to the text form.
///
/// The entire backfill plus constraint installation runs in ONE transaction
/// guarded by the writers' ledger advisory barrier (`PG_ADVISORY_LEDGER_NS` /
/// `PG_ADVISORY_LEDGER_BARRIER`), so appends cannot interleave with the chain
/// rewrite and an interrupted run rolls back cleanly and can simply be rerun.
///
/// The data-backfill loop is skipped when no rows are pending, but the
/// NOT NULL/UNIQUE finalization always runs so fresh databases and reruns end
/// with the identity constraints installed.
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

    let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events WHERE event_id IS NULL")
        .fetch_one(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;

    if pending > 0 {
        // Preflight legacy ids that repeat within one stream so mapping is
        // collision-free by construction; ambiguity must never be discovered
        // only at unique-index creation. Only well-formed numeric metadata
        // ids participate; malformed ones keep falling back to stream_version
        // here and fail loudly in the validation loop below.
        let repeated: HashSet<(Uuid, u64)> = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT stream_id, legacy_id, COUNT(*) FROM ( \
                    SELECT stream_id, \
                        CASE WHEN jsonb_typeof(metadata->'event_id') = 'number' \
                                  AND (metadata->>'event_id') ~ '^[0-9]+$' \
                             THEN (metadata->>'event_id')::bigint \
                             ELSE stream_version END AS legacy_id \
                    FROM events WHERE event_id IS NULL) mapped \
             GROUP BY stream_id, legacy_id HAVING COUNT(*) > 1",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?
        .into_iter()
        .map(|(stream, legacy, _count)| {
            let stream = stream.parse().map_err(|_| {
                migration_error(format!("malformed stream_id text in events: {stream}"))
            })?;
            u64::try_from(legacy).map_or_else(
                |_| {
                    Err(migration_error(format!(
                        "legacy id out of u64 range in stream {stream}"
                    )))
                },
                |legacy| Ok((stream, legacy)),
            )
        })
        .collect::<Result<HashSet<_>, _>>()?;

        let affected = sqlx::query_scalar(
            "SELECT DISTINCT stream_id FROM events WHERE event_id IS NULL ORDER BY stream_id",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?
        .into_iter()
        .map(|stream: String| {
            stream.parse::<Uuid>().map_err(|_| {
                migration_error(format!("malformed stream_id text in events: {stream}"))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

        for stream_id in affected {
            let rows = sqlx::query(
                "SELECT sequence_number, stream_version, schema_version, event_type, command_id, \
                        actor_kind, actor_id, payload, metadata, event_id, causation_id, correlation_id, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events WHERE stream_id = $1 ORDER BY stream_version ASC",
            )
            .bind(stream_id.to_string())
            .fetch_all(&mut *tx)
            .await
            .map_err(sqlx::migrate::MigrateError::Execute)?;

            let mut prev = genesis_prev_hash();
            for row in &rows {
                let sequence_number: i64 = row.get("sequence_number");
                let stream_version: i64 = row.get("stream_version");
                let command_id: Uuid = row
                    .get::<String, _>("command_id")
                    .parse()
                    .map_err(|_| migration_error("malformed command_id text in events".into()))?;
                let mut metadata: serde_json::Value = row.get("metadata");
                let event_type: String = row.get("event_type");

                let event_id: Option<String> = row.get("event_id");
                let causation_id: Option<String> = row.get("causation_id");
                let correlation_id: Option<String> = row.get("correlation_id");

                // Legacy id resolution: metadata.event_id when numeric, else the
                // historic stream_version. Malformed metadata fails loudly.
                let legacy = match metadata.get("event_id") {
                    None | Some(serde_json::Value::Null) => {
                        u64::try_from(stream_version).map_err(|_| {
                            migration_error(format!(
                                "negative stream version at sequence {sequence_number}"
                            ))
                        })?
                    }
                    Some(value) => value.as_u64().ok_or_else(|| {
                        migration_error(format!(
                            "metadata event_id is not numeric at sequence {sequence_number}: {value}"
                        ))
                    })?,
                };

                let parse_existing =
                    |column: &str, raw: String| -> Result<Uuid, sqlx::migrate::MigrateError> {
                        raw.parse::<Uuid>().map_err(|_| {
                            migration_error(format!(
                                "malformed {column} at sequence {sequence_number}: {raw}"
                            ))
                        })
                    };
                let event_id = match event_id {
                    Some(raw) => parse_existing("event_id", raw)?,
                    None => {
                        if repeated.contains(&(stream_id, legacy)) {
                            legacy_event_uuid_at_position(
                                stream_id,
                                legacy,
                                u64::try_from(stream_version).map_err(|_| {
                                    migration_error(format!(
                                        "negative stream version at sequence {sequence_number}"
                                    ))
                                })?,
                            )
                        } else {
                            legacy_event_uuid(stream_id, legacy)
                        }
                    }
                };
                let causation_id = match causation_id {
                    Some(raw) => parse_existing("causation_id", raw)?,
                    None => command_id,
                };
                let correlation_id = match correlation_id {
                    Some(raw) => parse_existing("correlation_id", raw)?,
                    None => command_id,
                };

                // Regenerate the canonical payload under the current encoding:
                // legacy rows predate both the hyphenated-text UUID encoding
                // and the EventId UUID type (numeric used_event_ids). Rebuild
                // the event from the migrated metadata JSON and re-canonicalize,
                // exactly mirroring the read path's verification.
                migrate_legacy_event_references(
                    metadata.get_mut("event").map(|value| &mut *value),
                    stream_id,
                );
                metadata["event_id"] = serde_json::Value::String(event_id.to_string());
                metadata["causation_id"] = serde_json::Value::String(causation_id.to_string());
                metadata["correlation_id"] = serde_json::Value::String(correlation_id.to_string());
                let event: DomainEvent =
                    reconstruct_event(&event_type, &metadata).map_err(migration_error)?;
                let payload = canonicalize(&event);

                // Rebuild the header exactly as the read path does, then recompute
                // the chain link under the new encoding.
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
                    event_id,
                    causation_id,
                    correlation_id,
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
                .bind(event_id.to_string())
                .bind(causation_id.to_string())
                .bind(correlation_id.to_string())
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
    }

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
