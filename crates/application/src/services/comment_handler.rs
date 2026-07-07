// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application comment command handler — imperative shell (D30).
//!
//! Orchestrates the cross-aggregate comment flow:
//! 1. Load the **artifact** stream → fold to `ArtifactState` → validate the
//!    `anchor_id` exists in `state.span_anchors` (`DomainError::InvalidAnchor`).
//!    This is the FIRST cross-aggregate reference in the codebase — the comment
//!    aggregate never imports the artifact aggregate (architecture.md line 569:
//!    cross-boundary references go by ID + a shared value/ VO only), so the
//!    handler performs the validation that `comment::decide` cannot.
//! 2. Load the **comment** stream → fold to `CommentState` → `comment::decide`.
//! 3. Assemble `RecordedDomainEvent`, wrap in `EventWithMeta` with
//!    `ProvenanceCausation` (originator + latest artifact event_id), append to
//!    the comment stream.
//!
//! This is the FIRST real population of the wire envelope's `ProvenanceCausation`
//! field (Story 1.5a reserved it; Story 1.9 fills it). The artifact handler
//! continues to pass `provenance: None` (backward-compatible).

use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{Actor, EventHeader, EventId};
use ideapot_kernel::Uuid;

use crate::{
    artifact_evolve, comment_evolve, initial_artifact_state, initial_comment_state,
    ports::ledger::{
        AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
    },
    AnchorComment, DomainError, DomainEvent, EventWithMeta, RecordedDomainEvent, Span,
};

use ideapot_wire::{ActorKindWire, ActorWire, ProvenanceCausation};

// ── Command input ─────────────────────────────────────────────────────────────

/// All parameters needed to handle one `AnchorComment` command.
///
/// The comment body, anchor, and optional `parent_id` are passed as separate
/// arguments to `handle_anchor_comment` (mirrors the artifact handler's loose
/// `cmd` construction). `artifact_id` is NOT carried here — the handler derives
/// it from the loaded `ArtifactState` after validating the anchor.
#[derive(Debug, Clone)]
pub struct CommentCommandInput {
    /// The artifact stream — loaded for anchor validation + provenance cause.
    pub artifact_stream_id: Uuid,
    /// The comment's own stream (separate from the artifact stream).
    pub comment_stream_id: Uuid,
    /// Idempotency key.
    pub command_id: Uuid,
    /// Edge-minted via `IdPort`.
    pub comment_id: Uuid,
    pub recorded_at: i64,
    pub event_id_start: EventId,
    pub actor: Actor,
}

// ── Handler result ────────────────────────────────────────────────────────────

/// Successful comment command result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentCommandResult {
    pub new_version: u64,
    pub sequence_numbers: Vec<i64>,
}

/// Command-level error for comment anchoring.
#[derive(Debug)]
pub enum CommentCommandError {
    /// The artifact stream is empty — no artifact exists to comment on.
    ArtifactNotFound,
    /// Domain validation rejected the command (empty body, duplicate id, or
    /// an anchor_id absent from the artifact's `span_anchors`).
    Domain(DomainError),
    /// SSI conflict survived all retry attempts (≤3).
    Conflict,
    /// Storage error that cannot be retried.
    Storage(String),
    /// Read error.
    Read(LedgerReadError),
    /// The decide function returned != 1 event. Single-event invariant enforced.
    InvalidEventCount { count: usize },
    /// Domain-minted event_id overflowed when adding the batch offset.
    EventIdOverflow {
        event_id_start: EventId,
        offset: usize,
    },
}

impl core::fmt::Display for CommentCommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ArtifactNotFound => {
                write!(f, "artifact stream is empty — no artifact to comment on")
            }
            Self::Domain(e) => write!(f, "domain error: {e}"),
            Self::Conflict => write!(f, "serialization conflict after max retries"),
            Self::Storage(msg) => write!(f, "storage error: {msg}"),
            Self::Read(e) => write!(f, "read error: {e}"),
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

impl std::error::Error for CommentCommandError {}

impl From<DomainError> for CommentCommandError {
    fn from(e: DomainError) -> Self {
        Self::Domain(e)
    }
}

// ── Handler ───────────────────────────────────────────────────────────────────

const MAX_ATTEMPTS: u32 = 3;

/// Handle one `AnchorComment` command with ≤3 retry attempts on conflicts.
///
/// Contract:
/// - The artifact stream is loaded ONCE per attempt for anchor validation +
///   provenance cause. If the stream is empty → `ArtifactNotFound`.
/// - On `SsiConflict` or `VersionConflict`: reload both streams and re-run
///   `decide()` on fresh state.
/// - On `DuplicateCommand`: return the first outcome.
pub async fn handle_anchor_comment(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    input: CommentCommandInput,
    body: String,
    anchor: Span,
    parent_id: Option<Uuid>,
) -> Result<CommentCommandResult, CommentCommandError> {
    let comment_stream_id = input.comment_stream_id;
    let command_id = input.command_id;

    // Step 0 — idempotency pre-check (Pattern-4).
    match writer
        .lookup_idempotent(comment_stream_id, command_id)
        .await
    {
        Ok(Some(first_outcome)) => {
            return Ok(CommentCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Ok(None) => {}
        Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
            return Ok(CommentCommandResult {
                new_version: first_outcome.new_version,
                sequence_numbers: first_outcome.sequence_numbers,
            });
        }
        Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {
            // Pre-check conflict — continue; the retry loop folds fresh state.
        }
        Err(LedgerWriteError::StorageError(msg)) => {
            return Err(CommentCommandError::Storage(msg));
        }
    }

    run_decide_append(writer, reader, input, body, anchor, parent_id).await
}

// ── Internal helpers ──────────────────────────────────────────────────────────

async fn run_decide_append(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    input: CommentCommandInput,
    body: String,
    anchor: Span,
    parent_id: Option<Uuid>,
) -> Result<CommentCommandResult, CommentCommandError> {
    let artifact_stream_id = input.artifact_stream_id;
    let comment_stream_id = input.comment_stream_id;
    let command_id = input.command_id;

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            tracing::info!(
                attempt,
                comment_stream_id = %comment_stream_id,
                "comment handler retrying after conflict"
            );
        }

        // Step 1 — load the ARTIFACT stream, fold to ArtifactState, validate anchor.
        // This is the cross-aggregate validation the pure `comment::decide`
        // cannot perform (the comment aggregate does not import the artifact
        // aggregate — architecture.md line 569).
        let artifact_events = reader
            .load_events(artifact_stream_id)
            .await
            .map_err(CommentCommandError::Read)?;

        let mut artifact_state = initial_artifact_state();
        for event in &artifact_events {
            artifact_evolve(&mut artifact_state, &event.event);
        }
        if artifact_state.version == 0 {
            return Err(CommentCommandError::ArtifactNotFound);
        }
        let artifact_id = artifact_state.artifact_id;

        let anchor_exists = artifact_state
            .span_anchors
            .iter()
            .any(|a| a.anchor_id == anchor.anchor_id);
        if !anchor_exists {
            return Err(CommentCommandError::Domain(DomainError::InvalidAnchor(
                anchor.anchor_id.clone(),
            )));
        }

        // The latest artifact event_id on the artifact stream is the provenance
        // cause (the most recent ArtifactImported or ArtifactVersionCreated).
        let cause_event_id = artifact_events
            .iter()
            .rev()
            .find(|e| {
                matches!(
                    e.event,
                    DomainEvent::ArtifactImported(_) | DomainEvent::ArtifactVersionCreated(_)
                )
            })
            .map(|e| e.header.event_id)
            .unwrap_or(0);

        // Step 2 — load the COMMENT stream, fold to CommentState.
        let comment_events = reader
            .load_events(comment_stream_id)
            .await
            .map_err(CommentCommandError::Read)?;

        let mut comment_state = initial_comment_state();
        for event in &comment_events {
            comment_evolve(&mut comment_state, &event.event);
        }

        // Step 3 — pure decide on the comment aggregate.
        let cmd = AnchorComment {
            stream_id: comment_stream_id,
            command_id,
            comment_id: input.comment_id,
            artifact_id,
            author_id: input.actor.id.clone(),
            body: body.clone(),
            anchor: anchor.clone(),
            parent_id,
        };
        let new_domain_events = ideapot_domain::comment::decide(&comment_state, cmd)
            .map_err(CommentCommandError::Domain)?;

        if new_domain_events.len() != 1 {
            return Err(CommentCommandError::InvalidEventCount {
                count: new_domain_events.len(),
            });
        }

        // Step 4 — assemble RecordedDomainEvent + EventWithMeta (with provenance).
        let expected_version = comment_state.version;
        let recorded = assemble_recorded_events(
            new_domain_events,
            input.event_id_start,
            input.recorded_at,
            input.actor.clone(),
            comment_stream_id,
        )?;

        let provenance = ProvenanceCausation {
            cause_event_ids: vec![cause_event_id],
            originator: Some(ActorWire {
                kind: actor_kind_to_wire(&input.actor.kind),
                id: input.actor.id.clone(),
            }),
        };
        let events_with_meta: Vec<EventWithMeta> = recorded
            .into_iter()
            .map(|r| EventWithMeta {
                recorded: r,
                provenance: Some(provenance.clone()),
            })
            .collect();

        // Step 5 — append to the comment stream.
        match writer
            .append(
                comment_stream_id,
                command_id,
                expected_version,
                events_with_meta,
            )
            .await
        {
            Ok(AppendResult {
                new_version,
                sequence_numbers,
            }) => {
                return Ok(CommentCommandResult {
                    new_version,
                    sequence_numbers,
                });
            }
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                return Ok(CommentCommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
            Err(LedgerWriteError::SsiConflict) | Err(LedgerWriteError::VersionConflict { .. }) => {
                // Loop continues; both streams reload on the next iteration.
            }
            Err(LedgerWriteError::StorageError(msg)) => {
                return Err(CommentCommandError::Storage(msg));
            }
        }
    }

    Err(CommentCommandError::Conflict)
}

fn assemble_recorded_events(
    new_domain_events: Vec<DomainEvent>,
    event_id_start: EventId,
    recorded_at: i64,
    actor: Actor,
    stream_id: Uuid,
) -> Result<Vec<RecordedDomainEvent>, CommentCommandError> {
    new_domain_events
        .into_iter()
        .enumerate()
        .map(|(offset, event)| {
            let event_id = event_id_start.checked_add(offset as u64).ok_or(
                CommentCommandError::EventIdOverflow {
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

fn actor_kind_to_wire(kind: &ideapot_kernel::hashchain::ActorKind) -> ActorKindWire {
    use ideapot_kernel::hashchain::ActorKind;
    match kind {
        ActorKind::Human => ActorKindWire::Human,
        ActorKind::Agent => ActorKindWire::Agent,
        ActorKind::System => ActorKindWire::System,
    }
}
