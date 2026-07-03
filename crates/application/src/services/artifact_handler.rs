// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application artifact command handler — imperative shell (D30).
//!
//! Orchestrates: acquire → decide → assemble headers → append → retry on conflict.
//! The handler is generic over `LedgerWriterPort`, `LedgerReaderPort`, and
//! `AcquisitionPort`. The pure `decide_import`/`decide_reimport` functions live in
//! `ideapot_domain::artifact` and are called here.

use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{Actor, EventHeader, EventId};
use ideapot_kernel::Uuid;

use crate::{
    ports::acquisition::{AcquisitionError, AcquisitionPort, AcquisitionRequest},
    ports::ledger::{
        AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
    },
    AcquisitionError as AcqError, DomainError, DomainEvent, EventWithMeta, ImportArtifact,
    RecordedDomainEvent, ReimportArtifact, SourceRef,
};

// ── Command input ─────────────────────────────────────────────────────────────

/// All parameters needed to handle one artifact import/reimport command.
#[derive(Debug, Clone)]
pub struct ArtifactCommandInput {
    pub stream_id: Uuid,
    pub command_id: Uuid,
    pub artifact_id: Uuid,
    pub actor: Actor,
    pub event_id_start: EventId,
    pub recorded_at: i64,
    pub source: AcquisitionRequest,
}

// ── Handler result ────────────────────────────────────────────────────────────

/// Successful artifact command result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactCommandResult {
    pub new_version: u64,
    pub sequence_numbers: Vec<i64>,
}

/// Command-level error for artifact import/reimport.
#[derive(Debug)]
pub enum ArtifactCommandError {
    /// Domain validation rejected the command.
    Domain(DomainError),
    /// SSI conflict survived all retry attempts (≤3).
    Conflict,
    /// Storage error that cannot be retried.
    Storage(String),
    /// Read error.
    Read(LedgerReadError),
    /// Acquisition error.
    Acquisition(AcquisitionError),
    /// The decide function returned != 1 event. Single-event invariant enforced.
    InvalidEventCount { count: usize },
    /// Domain-minted event_id overflowed when adding the batch offset.
    EventIdOverflow {
        event_id_start: EventId,
        offset: usize,
    },
}

impl core::fmt::Display for ArtifactCommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Domain(e) => write!(f, "domain error: {e}"),
            Self::Conflict => write!(f, "serialization conflict after max retries"),
            Self::Storage(msg) => write!(f, "storage error: {msg}"),
            Self::Read(e) => write!(f, "read error: {e}"),
            Self::Acquisition(e) => write!(f, "acquisition error: {e}"),
            Self::InvalidEventCount { count } => {
                write!(f, "decide returned {count} events; exactly 1 expected")
            }
            Self::EventIdOverflow {
                event_id_start,
                offset,
            } => write!(
                f,
                "event_id overflow: event_id_start {event_id_start} + offset {offset}"
            ),
        }
    }
}

impl std::error::Error for ArtifactCommandError {}

impl From<DomainError> for ArtifactCommandError {
    fn from(e: DomainError) -> Self {
        Self::Domain(e)
    }
}

impl From<AcqError> for ArtifactCommandError {
    fn from(e: AcqError) -> Self {
        Self::Acquisition(e)
    }
}

// ── Handler ───────────────────────────────────────────────────────────────────

const MAX_ATTEMPTS: u32 = 3;

/// Handle one artifact import command with ≤3 retry attempts on conflicts.
///
/// Contract:
/// - Acquisition happens once per command (before any retry loop).
/// - On `SsiConflict` or `VersionConflict`: reload state and rerun `decide()` on
///   fresh state.
/// - On `DuplicateCommand`: return the first outcome.
pub async fn handle_import_artifact(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    acquisition: &dyn AcquisitionPort,
    input: ArtifactCommandInput,
) -> Result<ArtifactCommandResult, ArtifactCommandError> {
    let stream_id = input.stream_id;
    let command_id = input.command_id;

    // Step 0 — idempotency pre-check (Pattern-4).
    match writer.lookup_idempotent(stream_id, command_id).await {
        Ok(Some(first_outcome)) => {
            return Ok(ArtifactCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Ok(None) => {}
        Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
            return Ok(ArtifactCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {
            // Pre-check conflict — continue to acquire and retry loop will fold fresh state.
        }
        Err(LedgerWriteError::StorageError(msg)) => return Err(ArtifactCommandError::Storage(msg)),
    }

    // Step 1 — acquire content from the source.
    let acquired = acquisition
        .acquire(input.source.clone())
        .await
        .map_err(ArtifactCommandError::Acquisition)?;

    let cmd = ImportArtifact {
        stream_id: input.stream_id,
        command_id: input.command_id,
        artifact_id: input.artifact_id,
        markdown_body: acquired.markdown_body,
        metadata: acquired.metadata,
        source_ref: SourceRef {
            kind: input.source.source_kind,
            uri: input.source.uri,
            content_hash: acquired.content_hash,
        },
    };

    run_decide_append(
        writer,
        reader,
        input.actor,
        input.event_id_start,
        input.recorded_at,
        cmd,
    )
    .await
}

/// Handle one artifact re-import command with ≤3 retry attempts on conflicts.
///
/// Same contract as `handle_import_artifact` but emits `ArtifactVersionCreated`.
pub async fn handle_reimport_artifact(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    acquisition: &dyn AcquisitionPort,
    input: ArtifactCommandInput,
) -> Result<ArtifactCommandResult, ArtifactCommandError> {
    let stream_id = input.stream_id;
    let command_id = input.command_id;

    match writer.lookup_idempotent(stream_id, command_id).await {
        Ok(Some(first_outcome)) => {
            return Ok(ArtifactCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Ok(None) => {}
        Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
            return Ok(ArtifactCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {}
        Err(LedgerWriteError::StorageError(msg)) => return Err(ArtifactCommandError::Storage(msg)),
    }

    let acquired = acquisition
        .acquire(input.source.clone())
        .await
        .map_err(ArtifactCommandError::Acquisition)?;

    let cmd = ReimportArtifact {
        stream_id: input.stream_id,
        command_id: input.command_id,
        artifact_id: input.artifact_id,
        markdown_body: acquired.markdown_body,
        metadata: acquired.metadata,
        source_ref: SourceRef {
            kind: input.source.source_kind,
            uri: input.source.uri,
            content_hash: acquired.content_hash,
        },
    };

    run_reimport_decide_append(
        writer,
        reader,
        input.actor,
        input.event_id_start,
        input.recorded_at,
        cmd,
    )
    .await
}

// ── Internal helpers ──────────────────────────────────────────────────────────

async fn run_decide_append(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    actor: Actor,
    event_id_start: EventId,
    recorded_at: i64,
    cmd: ImportArtifact,
) -> Result<ArtifactCommandResult, ArtifactCommandError> {
    let stream_id = cmd.stream_id;
    let command_id = cmd.command_id;

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            tracing::info!(
                attempt,
                stream_id = %stream_id,
                "artifact import handler retrying after conflict"
            );
        }

        let stored_events = reader
            .load_events(stream_id)
            .await
            .map_err(ArtifactCommandError::Read)?;

        let mut state = crate::initial_artifact_state();
        for event in &stored_events {
            crate::artifact_evolve(&mut state, &event.event);
        }

        let new_domain_events = ideapot_domain::artifact::decide_import(&state, cmd.clone())
            .map_err(ArtifactCommandError::Domain)?;

        if new_domain_events.len() != 1 {
            return Err(ArtifactCommandError::InvalidEventCount {
                count: new_domain_events.len(),
            });
        }

        let expected_version = state.version;
        let recorded = assemble_recorded_events(
            new_domain_events,
            event_id_start,
            recorded_at,
            actor.clone(),
            stream_id,
        )?;

        match writer
            .append(
                stream_id,
                command_id,
                expected_version,
                recorded.into_iter().map(EventWithMeta::from).collect(),
            )
            .await
        {
            Ok(AppendResult {
                new_version,
                sequence_numbers,
            }) => {
                return Ok(ArtifactCommandResult {
                    new_version,
                    sequence_numbers,
                });
            }
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                return Ok(ArtifactCommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
            Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {
                // Loop continues; state is reloaded on the next iteration.
            }
            Err(LedgerWriteError::StorageError(msg)) => {
                return Err(ArtifactCommandError::Storage(msg));
            }
        }
    }

    Err(ArtifactCommandError::Conflict)
}

async fn run_reimport_decide_append(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    actor: Actor,
    event_id_start: EventId,
    recorded_at: i64,
    cmd: ReimportArtifact,
) -> Result<ArtifactCommandResult, ArtifactCommandError> {
    let stream_id = cmd.stream_id;
    let command_id = cmd.command_id;

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            tracing::info!(
                attempt,
                stream_id = %stream_id,
                "artifact reimport handler retrying after conflict"
            );
        }

        let stored_events = reader
            .load_events(stream_id)
            .await
            .map_err(ArtifactCommandError::Read)?;

        let mut state = crate::initial_artifact_state();
        for event in &stored_events {
            crate::artifact_evolve(&mut state, &event.event);
        }

        let new_domain_events = ideapot_domain::artifact::decide_reimport(&state, cmd.clone())
            .map_err(ArtifactCommandError::Domain)?;

        if new_domain_events.len() != 1 {
            return Err(ArtifactCommandError::InvalidEventCount {
                count: new_domain_events.len(),
            });
        }

        let expected_version = state.version;
        let recorded = assemble_recorded_events(
            new_domain_events,
            event_id_start,
            recorded_at,
            actor.clone(),
            stream_id,
        )?;

        match writer
            .append(
                stream_id,
                command_id,
                expected_version,
                recorded.into_iter().map(EventWithMeta::from).collect(),
            )
            .await
        {
            Ok(AppendResult {
                new_version,
                sequence_numbers,
            }) => {
                return Ok(ArtifactCommandResult {
                    new_version,
                    sequence_numbers,
                });
            }
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                return Ok(ArtifactCommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
            Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {}
            Err(LedgerWriteError::StorageError(msg)) => {
                return Err(ArtifactCommandError::Storage(msg));
            }
        }
    }

    Err(ArtifactCommandError::Conflict)
}

fn assemble_recorded_events(
    new_domain_events: Vec<DomainEvent>,
    event_id_start: EventId,
    recorded_at: i64,
    actor: Actor,
    stream_id: Uuid,
) -> Result<Vec<RecordedDomainEvent>, ArtifactCommandError> {
    new_domain_events
        .into_iter()
        .enumerate()
        .map(|(offset, event)| {
            let event_id = event_id_start.checked_add(offset as u64).ok_or(
                ArtifactCommandError::EventIdOverflow {
                    event_id_start,
                    offset,
                },
            )?;
            let payload = assemble_payload(&event);
            Ok(RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    actor: actor.clone(),
                    recorded_at,
                    stream_id,
                    payload,
                },
                event,
            })
        })
        .collect()
}

fn assemble_payload(event: &DomainEvent) -> CanonicalBytes {
    crate::canonicalize(event)
}
