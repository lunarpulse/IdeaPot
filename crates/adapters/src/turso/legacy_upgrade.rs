// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-place upgrade of files written by the first Turso adapter (f003219):
//! numeric `metadata.event_id`, idempotency-key envelope ids, the old
//! canonical payload encoding, and the old header hash chain. Uses the same
//! [`crate::legacy_identity`] planner as the PostgreSQL migration, then
//! rewrites `TopicMember` receipts that still hold the numeric id.

// Stored ledger metadata is open JSON shared with ledger_codec; same scoped
// allow as there.
#![allow(clippy::disallowed_types)]

use std::collections::{HashMap, HashSet};

use ideapot_application::{canonicalize, ports::PortError};
use ideapot_kernel::{
    canonical::CanonicalBytes,
    hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader},
    Uuid,
};
use serde_json::Value;

use super::commit::{execute, query, storage_error, B, I, T};
use crate::legacy_identity::{
    legacy_membership_receipt_id, migrate_membership_receipt, plan_legacy_identity, LegacyEventRow,
    ReceiptEvent,
};

fn upgrade_error(message: impl std::fmt::Display) -> PortError {
    storage_error(format!("legacy Turso upgrade: {message}"))
}

fn stored_event_id(metadata: &Value, sequence_number: i64) -> Result<Option<Uuid>, PortError> {
    match metadata.get("event_id") {
        Some(Value::String(raw)) => raw.parse().map(Some).map_err(|_| {
            upgrade_error(format!(
                "malformed event_id at sequence {sequence_number}: {raw}"
            ))
        }),
        _ => Ok(None),
    }
}

fn parse_uuid(column: &str, sequence_number: i64, raw: &str) -> Result<Uuid, PortError> {
    raw.parse().map_err(|_| {
        upgrade_error(format!(
            "malformed {column} at sequence {sequence_number}: {raw}"
        ))
    })
}

fn parse_unsigned<T: TryFrom<i64>>(
    column: &str,
    sequence_number: i64,
    raw: i64,
) -> Result<T, PortError> {
    T::try_from(raw).map_err(|_| {
        upgrade_error(format!(
            "malformed {column} at sequence {sequence_number}: {raw}"
        ))
    })
}

/// Upgrade every legacy row and receipt in ONE `BEGIN IMMEDIATE` transaction;
/// any failure rolls back and leaves the event and receipt rows unchanged
/// (the 0001–0004 DDL `migrate` already applied stays). A file that is
/// already current commits an empty transaction.
pub(super) async fn upgrade(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = super::connect(database)?;
    let transaction = connection
        .transaction_with_behavior(::turso::transaction::TransactionBehavior::Immediate)
        .await
        .map_err(storage_error)?;
    match upgrade_in(&transaction).await {
        Ok(()) => transaction.commit().await.map_err(storage_error),
        Err(error) => {
            transaction.rollback().await.map_err(storage_error)?;
            Err(error)
        }
    }
}

async fn upgrade_in(connection: &::turso::Connection) -> Result<(), PortError> {
    let rows = query(
        connection,
        "SELECT sequence_number,stream_id,stream_version,schema_version,event_type,command_id,\
         actor_kind,actor_id,metadata,recorded_at FROM events ORDER BY stream_id,stream_version",
        vec![],
    )
    .await?;

    let mut inputs = Vec::with_capacity(rows.len());
    for row in &rows {
        let sequence_number = row.integer(0)?;
        let metadata: Value = serde_json::from_str(&row.text(8)?).map_err(upgrade_error)?;
        inputs.push(LegacyEventRow {
            sequence_number,
            stream_id: parse_uuid("stream_id", sequence_number, &row.text(1)?)?,
            stream_version: parse_unsigned("stream_version", sequence_number, row.integer(2)?)?,
            command_id: parse_uuid("command_id", sequence_number, &row.text(5)?)?,
            event_id: stored_event_id(&metadata, sequence_number)?,
            metadata,
            causation_id: None,
            correlation_id: None,
        });
    }
    let affected: HashSet<Uuid> = inputs
        .iter()
        .filter(|input| input.event_id.is_none())
        .map(|input| input.stream_id)
        .collect();

    let mut planned_legacy: HashMap<i64, u64> = HashMap::new();
    if !affected.is_empty() {
        let stream_of: Vec<Uuid> = inputs.iter().map(|input| input.stream_id).collect();
        let planned = plan_legacy_identity(inputs).map_err(upgrade_error)?;
        let mut prev = genesis_prev_hash();
        let mut current_stream: Option<Uuid> = None;
        for ((row, plan), stream_id) in rows.iter().zip(planned).zip(stream_of) {
            if !affected.contains(&stream_id) {
                continue;
            }
            if current_stream != Some(stream_id) {
                current_stream = Some(stream_id);
                prev = genesis_prev_hash();
            }
            if let Some(legacy) = plan.legacy_id {
                planned_legacy.insert(plan.sequence_number, legacy);
            }
            let event_type = row.text(4)?;
            let event = crate::ledger_codec::reconstruct_event(&event_type, &plan.metadata)
                .map_err(upgrade_error)?;
            let payload = canonicalize(&event);
            let kind = match row.text(6)?.as_str() {
                "Human" => ActorKind::Human,
                "Agent" => ActorKind::Agent,
                "System" => ActorKind::System,
                _ => return Err(upgrade_error("invalid actor kind")),
            };
            let header = EventHeader {
                schema_version: parse_unsigned(
                    "schema_version",
                    plan.sequence_number,
                    row.integer(3)?,
                )?,
                event_id: plan.event_id,
                causation_id: plan.causation_id,
                correlation_id: plan.correlation_id,
                actor: Actor {
                    kind,
                    id: row.text(7)?,
                },
                recorded_at: row.integer(9)?,
                stream_id,
                payload: CanonicalBytes::from_storage(payload.as_bytes().to_vec()),
            };
            let current = event_hash(&prev, &header);
            execute(
                connection,
                "UPDATE events SET payload=?,metadata=?,event_hash=?,prev_hash=? WHERE sequence_number=?",
                vec![
                    B(payload.as_bytes().to_vec()),
                    T(serde_json::to_string(&plan.metadata).map_err(upgrade_error)?),
                    B(current.as_bytes().to_vec()),
                    B(prev.as_bytes().to_vec()),
                    I(plan.sequence_number),
                ],
            )
            .await?;
            prev = current;
        }
    }

    let receipts = query(
        connection,
        "SELECT principal_id,scope_marker,idempotency_key,result_bytes,sequence_numbers \
         FROM command_idempotency WHERE command_type='TopicMember'",
        vec![],
    )
    .await?;
    for receipt in receipts {
        let bytes = receipt.blob(3)?;
        if legacy_membership_receipt_id(&bytes)
            .map_err(upgrade_error)?
            .is_none()
        {
            continue;
        }
        let sequences: Vec<i64> = serde_json::from_str(&receipt.text(4)?).map_err(upgrade_error)?;
        let mut committed = Vec::with_capacity(sequences.len());
        for sequence_number in sequences {
            let rows = query(
                connection,
                "SELECT stream_id,stream_version,metadata FROM events WHERE sequence_number=?",
                vec![I(sequence_number)],
            )
            .await?;
            let Some(row) = rows.first() else {
                return Err(upgrade_error(format!(
                    "receipt references missing event at sequence {sequence_number}"
                )));
            };
            let metadata: Value = serde_json::from_str(&row.text(2)?).map_err(upgrade_error)?;
            committed.push(ReceiptEvent {
                event_id: stored_event_id(&metadata, sequence_number)?.ok_or_else(|| {
                    upgrade_error(format!(
                        "receipt event at sequence {sequence_number} has no durable id"
                    ))
                })?,
                stream_id: parse_uuid("stream_id", sequence_number, &row.text(0)?)?,
                stream_version: parse_unsigned("stream_version", sequence_number, row.integer(1)?)?,
                legacy_id: planned_legacy.get(&sequence_number).copied(),
            });
        }
        let (principal_id, scope_marker, idempotency_key) =
            (receipt.text(0)?, receipt.text(1)?, receipt.text(2)?);
        let rewritten = migrate_membership_receipt(&bytes, &committed).map_err(|error| {
            upgrade_error(format!(
                "TopicMember receipt {principal_id}/{scope_marker}/{idempotency_key}: {error}"
            ))
        })?;
        if let Some(rewritten) = rewritten {
            execute(
                connection,
                "UPDATE command_idempotency SET result_bytes=? WHERE principal_id=? \
                 AND command_type='TopicMember' AND scope_marker=? AND idempotency_key=?",
                vec![
                    B(rewritten),
                    T(principal_id),
                    T(scope_marker),
                    T(idempotency_key),
                ],
            )
            .await?;
        }
    }
    Ok(())
}
