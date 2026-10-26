// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Turso legacy ledger append adapter — the artifact/comment write path that
//! still speaks `LedgerWriterPort` (pre-CommitPort commands). Same protocol as
//! the pg adapter: in-transaction `processed_commands` dedup, expected-version
//! check, hash-chained inserts, all inside one `BEGIN IMMEDIATE` under the
//! commit adapter's single-writer barrier.

use super::commit::{execute, query, storage_error, B, I, T};
use ideapot_application::{
    ports::ledger::{AppendResult, LedgerWriteError, LedgerWriterPort},
    ports::PortError,
    EventWithMeta, RecordedDomainEvent,
};
use ideapot_kernel::{
    hashchain::{event_hash, genesis_prev_hash, ActorKind},
    Uuid,
};
use std::sync::Arc;

#[derive(Clone)]
pub struct TursoLedgerWriter {
    database: Arc<::turso::Database>,
    barrier: Arc<tokio::sync::Mutex<()>>,
}

impl TursoLedgerWriter {
    /// Create from the one commit adapter of this database so appends share
    /// its single-writer barrier with commits.
    pub fn new(commit: &super::TursoCommit) -> Self {
        Self {
            database: Arc::clone(&commit.database),
            barrier: Arc::clone(&commit.barrier),
        }
    }
}

/// Map a storage failure to the typed write outcomes. The engine's transient
/// contention signals (0.8.3 exposes no typed variants — matching the recorded
/// strings is the spike-2.1 constraint) read as the retryable `SsiConflict`,
/// the same contract as the pg adapter's serialization-failure mapping.
fn write_error(error: PortError) -> LedgerWriteError {
    match error {
        PortError::Unavailable(message)
            if message.contains("database is locked")
                || message.contains("database snapshot is stale") =>
        {
            LedgerWriteError::SsiConflict
        }
        other => LedgerWriteError::StorageError(other.to_string()),
    }
}

async fn processed_command(
    connection: &::turso::Connection,
    stream_id: Uuid,
    command_id: Uuid,
) -> Result<Option<AppendResult>, LedgerWriteError> {
    let rows = query(
        connection,
        "SELECT pc.sequence_number, e.stream_version \
         FROM processed_commands pc JOIN events e ON e.sequence_number = pc.sequence_number \
         WHERE pc.stream_id = ? AND pc.command_id = ?",
        vec![T(stream_id.to_string()), T(command_id.to_string())],
    )
    .await
    .map_err(write_error)?;
    Ok(rows.first().map(|row| {
        let sequence = row.integer(0).unwrap_or_default();
        let version = row.integer(1).unwrap_or_default();
        AppendResult {
            new_version: u64::try_from(version).unwrap_or_default(),
            sequence_numbers: vec![sequence],
        }
    }))
}

// Stored ledger metadata is open JSON shared with ledger_codec; same scoped
// allow as the commit and ledger readers.
#[allow(clippy::disallowed_types)]
fn build_metadata(
    recorded: &RecordedDomainEvent,
    provenance: Option<&ideapot_wire::ProvenanceCausation>,
) -> Result<String, LedgerWriteError> {
    let event_json = crate::event_wire::domain_event_payload(&recorded.event)
        .map_err(LedgerWriteError::StorageError)?;
    let mut metadata = serde_json::json!({
        "event": event_json,
        "event_id": recorded.header.event_id.to_string(),
        "causation_id": recorded.header.causation_id.to_string(),
        "correlation_id": recorded.header.correlation_id.to_string(),
        "recorded_at_micros": true,
    });
    if let Some(prov) = provenance {
        if !prov.cause_event_ids.is_empty() || prov.originator.is_some() {
            metadata["provenance"] = serde_json::to_value(prov)
                .map_err(|error| LedgerWriteError::StorageError(error.to_string()))?;
        }
    }
    serde_json::to_string(&metadata)
        .map_err(|error| LedgerWriteError::StorageError(error.to_string()))
}

#[async_trait::async_trait]
impl LedgerWriterPort for TursoLedgerWriter {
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
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database).map_err(write_error)?;
        let transaction = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Immediate)
            .await
            .map_err(|error| write_error(storage_error(error)))?;
        let outcome = async {
            if let Some(first_outcome) =
                processed_command(&transaction, stream_id, command_id).await?
            {
                return Err(LedgerWriteError::DuplicateCommand {
                    stream_id,
                    command_id,
                    first_outcome,
                });
            }
            let rows = query(
                &transaction,
                "SELECT stream_version, event_hash FROM events WHERE stream_id = ? \
                 ORDER BY stream_version DESC LIMIT 1",
                vec![T(stream_id.to_string())],
            )
            .await
            .map_err(write_error)?;
            let (current_version, tail_hash) = match rows.first() {
                None => (0, genesis_prev_hash()),
                Some(row) => {
                    let version =
                        u64::try_from(row.integer(0).map_err(write_error)?).map_err(|_| {
                            LedgerWriteError::StorageError("negative stream version".to_owned())
                        })?;
                    let bytes: [u8; 32] = row
                        .blob(1)
                        .map_err(write_error)?
                        .as_slice()
                        .try_into()
                        .map_err(|_| {
                        LedgerWriteError::StorageError("invalid stream tail hash length".to_owned())
                    })?;
                    (version, ideapot_kernel::canonical::Hash::from_bytes(bytes))
                }
            };
            if current_version != expected_version {
                return Err(LedgerWriteError::VersionConflict {
                    expected: expected_version,
                    actual: current_version,
                });
            }
            let mut sequence_numbers = Vec::with_capacity(events.len());
            let mut previous = tail_hash;
            let mut first_sequence: Option<i64> = None;
            for (offset, event_with_meta) in events.iter().enumerate() {
                let recorded = &event_with_meta.recorded;
                let stream_version = expected_version + 1 + offset as u64;
                let current_hash = event_hash(&previous, &recorded.header);
                let metadata = build_metadata(recorded, event_with_meta.provenance.as_ref())?;
                let actor = match recorded.header.actor.kind {
                    ActorKind::Human => "Human",
                    ActorKind::Agent => "Agent",
                    ActorKind::System => "System",
                };
                let rows = query(
                    &transaction,
                    "INSERT INTO events(stream_id,stream_version,schema_version,event_type, \
                     command_id,actor_kind,actor_id,payload,metadata,event_hash,prev_hash, \
                     recorded_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?) RETURNING sequence_number",
                    vec![
                        T(stream_id.to_string()),
                        I(i64::try_from(stream_version).map_err(|_| {
                            LedgerWriteError::StorageError(
                                "stream version exceeds INTEGER".to_owned(),
                            )
                        })?),
                        I(i64::from(recorded.header.schema_version)),
                        T(crate::event_wire::event_type_name(&recorded.event).to_owned()),
                        T(command_id.to_string()),
                        T(actor.to_owned()),
                        T(recorded.header.actor.id.clone()),
                        B(recorded.header.payload.as_bytes().to_vec()),
                        T(metadata),
                        B(current_hash.as_bytes().to_vec()),
                        B(previous.as_bytes().to_vec()),
                        I(recorded.header.recorded_at),
                    ],
                )
                .await
                .map_err(write_error)?;
                let sequence = rows
                    .first()
                    .ok_or_else(|| {
                        LedgerWriteError::StorageError(
                            "no sequence number produced after insert".to_owned(),
                        )
                    })?
                    .integer(0)
                    .map_err(write_error)?;
                if first_sequence.is_none() {
                    first_sequence = Some(sequence);
                }
                sequence_numbers.push(sequence);
                previous = current_hash;
            }
            let first_sequence = first_sequence.ok_or_else(|| {
                LedgerWriteError::StorageError(
                    "no sequence number produced after insert".to_owned(),
                )
            })?;
            execute(
                &transaction,
                "INSERT INTO processed_commands (stream_id, command_id, sequence_number) \
                 VALUES (?, ?, ?)",
                vec![
                    T(stream_id.to_string()),
                    T(command_id.to_string()),
                    I(first_sequence),
                ],
            )
            .await
            .map_err(write_error)?;
            Ok(AppendResult {
                new_version: expected_version + events.len() as u64,
                sequence_numbers,
            })
        }
        .await;
        match outcome {
            Ok(result) => {
                transaction
                    .commit()
                    .await
                    .map_err(|error| write_error(storage_error(error)))?;
                Ok(result)
            }
            Err(error) => {
                transaction.rollback().await.map_err(|rollback| {
                    LedgerWriteError::StorageError(format!(
                        "{error}; rollback also failed: {rollback}"
                    ))
                })?;
                Err(error)
            }
        }
    }

    async fn lookup_idempotent(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError> {
        processed_command(
            &super::connect(&self.database).map_err(write_error)?,
            stream_id,
            command_id,
        )
        .await
    }
}
