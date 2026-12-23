// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application artifact command handler — imperative shell (D30).
//!
//! Orchestrates: acquire → decide → assemble headers → append → retry on conflict.
//! The handler is generic over `LedgerWriterPort`, `LedgerReaderPort`, and
//! `AcquisitionPort`. The pure `decide_import`/`decide_reimport` functions live in
//! `ideapot_domain::artifact` and are called here.

use crate::PortError;
use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{Actor, EventHeader, EventId};
use ideapot_kernel::Uuid;

use crate::{
    ports::acquisition::{AcquisitionError, AcquisitionPort, AcquisitionRequest},
    ports::ledger::{AppendResult, LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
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
    pub event_id: EventId,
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
    Read(PortError),
    /// Acquisition error.
    Acquisition(AcquisitionError),
    /// The decide function returned != 1 event. Single-event invariant enforced.
    InvalidEventCount { count: usize },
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
        input.event_id,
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
        input.event_id,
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
    event_id: EventId,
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
            event_id,
            command_id,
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
    event_id: EventId,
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
            event_id,
            command_id,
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
    event_id: EventId,
    command_id: Uuid,
    recorded_at: i64,
    actor: Actor,
    stream_id: Uuid,
) -> Result<Vec<RecordedDomainEvent>, ArtifactCommandError> {
    new_domain_events
        .into_iter()
        .map(|event| {
            let payload = assemble_payload(&event);
            Ok(RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    causation_id: command_id,
                    correlation_id: command_id,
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

/// Explicit administrative association; no inferred content dependencies.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ArtifactLinkRequest {
    pub command_id: Uuid,
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArtifactLinkResult {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub event_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArtifactImpactView {
    pub artifact_id: Uuid,
    pub artifact_version: u32,
    pub topic_id: Uuid,
    pub invariant_id: Uuid,
    pub cause: crate::ChangeCause,
    pub recorded_at: i64,
    pub event_id: Uuid,
}

/// The ports an artifact link reads and commits through.
#[derive(Clone, Copy)]
pub struct ArtifactLinkPorts<'a> {
    pub commit: &'a dyn crate::CommitPort,
    pub reader: &'a dyn LedgerReaderPort,
    pub reads: &'a dyn crate::WorkbenchReadPort,
    pub ids: &'a dyn crate::IdPort,
    pub clock: &'a dyn crate::ClockPort,
}

/// Administrative entry point composed only by the trusted CLI. Principal has
/// no application role claims today: CLI execution supplies admin authority,
/// while topic membership is independently required here.
pub async fn handle_link_artifact(
    ports: &ArtifactLinkPorts<'_>,
    principal: &crate::Principal,
    mut request: ArtifactLinkRequest,
) -> Result<ArtifactLinkResult, super::workbench::WorkbenchError> {
    let ArtifactLinkPorts {
        commit,
        reader,
        reads,
        ids,
        clock,
    } = *ports;
    use super::workbench::WorkbenchError;
    use crate::{
        CommitBatch, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, TopicSnapshotGuard,
    };
    use ideapot_kernel::{
        hashchain::ActorKind,
        sha2::{Digest, Sha256},
    };
    if principal.actor.kind != ActorKind::Human {
        return Err(WorkbenchError::NotFound);
    }
    let owner = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    request.invariant_ids.sort_unstable();
    request.invariant_ids.dedup();
    let snapshot = reads
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !snapshot.access.facts.members.contains(&owner) {
        return Err(WorkbenchError::NotFound);
    }
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ArtifactLink".into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).map_err(|_| WorkbenchError::Unavailable)?)
            .into();
    let _guard = commit.acquire_command_guard(&key).await?;
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        return serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| WorkbenchError::Unavailable);
    }
    if request.invariant_ids.is_empty() {
        return Err(WorkbenchError::Invalid(
            ideapot_wire::MessageCodeWire::InvalidRequest,
        ));
    }
    for id in &request.invariant_ids {
        if !snapshot.events.iter().any(|recorded| {
            matches!(&recorded.event,
            DomainEvent::TopicInvariantProposed(event)
                if event.topic_id == request.topic_id && event.invariant_id == *id)
        }) {
            return Err(WorkbenchError::NotFound);
        }
    }
    let stored = reader.load_events(request.artifact_id).await?;
    let mut state = crate::initial_artifact_state();
    for recorded in &stored {
        crate::artifact_evolve(&mut state, &recorded.event);
    }
    if state.artifact_id != request.artifact_id
        || request.artifact_version == 0
        || request.artifact_version > state.current_version_number
    {
        return Err(WorkbenchError::NotFound);
    }
    let events = ideapot_domain::artifact::decide_link_to_topic(
        &state,
        ideapot_domain::artifact::LinkArtifactToTopic {
            artifact_id: request.artifact_id,
            artifact_version: request.artifact_version,
            topic_id: request.topic_id,
            invariant_ids: request.invariant_ids,
            linked_by: owner,
        },
    )
    .map_err(|_| WorkbenchError::Invalid(ideapot_wire::MessageCodeWire::InvalidRequest))?;
    let mut event_ids = Vec::with_capacity(events.len());
    let events = events
        .into_iter()
        .map(|event| {
            let event_id = ids.next_event_id();
            event_ids.push(event_id);
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    causation_id: request.command_id,
                    correlation_id: request.command_id,
                    actor: principal.actor.clone(),
                    recorded_at: clock.now_micros(),
                    stream_id: request.artifact_id,
                    payload: crate::canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    let result = ArtifactLinkResult {
        artifact_id: request.artifact_id,
        artifact_version: request.artifact_version,
        topic_id: request.topic_id,
        event_ids,
    };
    let receipt = commit
        .commit(CommitBatch {
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: request.topic_id,
                    version: snapshot.access.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id: request.artifact_id,
                    version: stored.len() as u64,
                },
            ],
            topic_guard: Some(TopicSnapshotGuard::for_topic(
                request.topic_id,
                snapshot.access.authorization_position,
            )),
            events,
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&result)
                    .map_err(|_| WorkbenchError::Unavailable)?,
            },
        })
        .await?;
    serde_json::from_slice(&receipt.result_bytes).map_err(|_| WorkbenchError::Unavailable)
}

/// Durable impact facts, reconstructed only within the caller's topic boundary.
pub async fn artifact_impacts(
    reads: &dyn crate::WorkbenchReadPort,
    principal: &crate::Principal,
    topic_id: Uuid,
    invariant_id: Uuid,
) -> Result<Vec<ArtifactImpactView>, super::workbench::WorkbenchError> {
    use super::workbench::WorkbenchError;
    let owner = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    let snapshot = reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !snapshot.access.facts.members.contains(&owner) {
        return Err(WorkbenchError::NotFound);
    }
    Ok(snapshot
        .events
        .iter()
        .filter_map(|recorded| {
            let DomainEvent::ArtifactImpactRecorded(event) = &recorded.event else {
                return None;
            };
            (event.topic_id == topic_id && event.invariant_id == invariant_id).then(|| {
                ArtifactImpactView {
                    artifact_id: event.artifact_id,
                    artifact_version: event.artifact_version,
                    topic_id,
                    invariant_id,
                    cause: event.cause.clone(),
                    recorded_at: recorded.header.recorded_at,
                    event_id: recorded.header.event_id,
                }
            })
        })
        .collect())
}

pub(crate) fn artifact_invariant_impacts(
    snapshot: &crate::WorkbenchSnapshot,
    invariant_id: Uuid,
    cause: &crate::ChangeCause,
) -> Result<Vec<(Uuid, DomainEvent)>, super::workbench::WorkbenchError> {
    let mut reactions = Vec::new();
    for (stream_id, head) in &snapshot.artifact_streams {
        let mut state = crate::initial_artifact_state();
        state.artifact_id = head.artifact_id;
        state.current_version_number = head.current_version;
        for recorded in &snapshot.events {
            if recorded.header.stream_id == *stream_id {
                crate::artifact_evolve(&mut state, &recorded.event);
            }
        }
        state.version = head.stream_version;
        if !state.links.iter().any(|link| {
            link.topic_id == snapshot.access.facts.topic_id
                && link.artifact_version == head.current_version
                && link.invariant_ids.contains(&invariant_id)
        }) {
            continue;
        }
        let events = ideapot_domain::artifact::decide_record_impact(
            &state,
            ideapot_domain::artifact::RecordArtifactImpact {
                artifact_id: head.artifact_id,
                artifact_version: head.current_version,
                topic_id: snapshot.access.facts.topic_id,
                invariant_id,
                cause: cause.clone(),
            },
        )
        .map_err(|_| {
            super::workbench::WorkbenchError::Invalid(ideapot_wire::MessageCodeWire::InvalidRequest)
        })?;
        reactions.extend(events.into_iter().map(|event| (*stream_id, event)));
    }
    Ok(reactions)
}
