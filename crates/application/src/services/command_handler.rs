// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application command handler — imperative shell (D30 Functional Core / Imperative Shell).
//!
//! Orchestrates: load → decide → assemble headers → append → retry on conflict.
//!
//! The handler is generic over `LedgerWriterPort` and `LedgerReaderPort`.
//! All external effects (I/O, Postgres) are performed through those ports.
//! The pure `decide`/`evolve` functions in `domain::substrate` are called here.
//!
//! Pattern-3: `event_id` and `recorded_at` are caller-supplied parameters.
//! For 1.3a tests, callers pass hardcoded fixture values.
//! For 1.3b, `IdPort`/`ClockPort` inject them at the composition root.

use crate::PortError;
use ideapot_kernel::canonical::CanonicalBytes;
use ideapot_kernel::hashchain::{Actor, EventHeader, EventId};

use crate::{
    ports::ledger::{AppendResult, LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
    EventWithMeta, RecordedDomainEvent,
};
use ideapot_domain::substrate::{decide, evolve, initial_state, AddComment};
use ideapot_domain::DomainEvent;

// ── Command input ─────────────────────────────────────────────────────────────

/// All parameters needed to handle one `AddComment` command.
pub struct CommandInput {
    pub command: AddComment,
    pub actor: Actor,
    /// Edge-minted (UUIDv7 via `IdPort`) durable id for this single event.
    pub event_id: EventId,
    /// Unix millis timestamp supplied by the edge (never generated here).
    pub recorded_at: i64,
}

// ── Handler result ────────────────────────────────────────────────────────────

/// Successful command result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    pub new_version: u64,
    pub sequence_numbers: Vec<i64>,
}

/// Command-level error (wraps port errors at the handler boundary).
#[derive(Debug)]
pub enum CommandError {
    /// Domain validation rejected the command.
    Domain(ideapot_domain::DomainError),
    /// SSI conflict survived all retry attempts (≤3).
    Conflict,
    /// Storage error that cannot be retried.
    Storage(String),
    /// Read error.
    Read(PortError),
    /// The decide function returned != 1 event. Single-event invariant enforced.
    InvalidEventCount { count: usize },
}

impl core::fmt::Display for CommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Domain(e) => write!(f, "domain error: {e}"),
            Self::Conflict => write!(f, "serialization conflict after max retries"),
            Self::Storage(msg) => write!(f, "storage error: {msg}"),
            Self::Read(e) => write!(f, "read error: {e}"),
            Self::InvalidEventCount { count } => {
                write!(f, "decide returned {count} events; exactly 1 expected")
            }
        }
    }
}

impl std::error::Error for CommandError {}

impl From<ideapot_domain::DomainError> for CommandError {
    fn from(e: ideapot_domain::DomainError) -> Self {
        Self::Domain(e)
    }
}

// ── Handler ───────────────────────────────────────────────────────────────────

const MAX_ATTEMPTS: u32 = 3;

/// Handle one `AddComment` command with ≤3 retry attempts on SSI/version conflicts.
///
/// Retry contract (Pattern-4, Port-Signature Discipline):
/// - On `SsiConflict` or `VersionConflict`: reload state, re-run `decide()` on
///   fresh state. A blind retry on stale state is a correctness violation.
/// - On `DuplicateCommand`: return first outcome (no error, no new event).
/// - After 3 failed attempts: return `CommandError::Conflict`.
pub async fn handle_command(
    writer: &dyn LedgerWriterPort,
    reader: &dyn LedgerReaderPort,
    input: CommandInput,
) -> Result<CommandResult, CommandError> {
    let stream_id = input.command.stream_id;
    let command_id = input.command.command_id;
    let actor = input.actor;
    let event_id = input.event_id;
    let recorded_at = input.recorded_at;
    // Clone the command once to avoid partial-move issues in the retry loop.
    let cmd = input.command;

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            tracing::info!(
                attempt,
                stream_id = %stream_id,
                "command handler retrying after conflict"
            );
        }

        // Step 0 — idempotency pre-check (Pattern-4).
        match writer.lookup_idempotent(stream_id, command_id).await {
            Ok(Some(first_outcome)) => {
                tracing::debug!(
                    stream_id = %stream_id,
                    command_id = %command_id,
                    "duplicate command — returning first outcome"
                );
                return Ok(CommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
            Ok(None) => {}
            Err(LedgerWriteError::SsiConflict) => {
                tracing::warn!(
                    attempt,
                    stream_id = %stream_id,
                    "SSI 40001 conflict on idempotency check — will retry"
                );
                continue;
            }
            Err(LedgerWriteError::VersionConflict { expected, actual }) => {
                tracing::warn!(
                    attempt,
                    stream_id = %stream_id,
                    expected,
                    actual,
                    "version conflict on idempotency check — will retry"
                );
                continue;
            }
            Err(LedgerWriteError::StorageError(msg)) => {
                return Err(CommandError::Storage(msg));
            }
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                tracing::debug!(
                    stream_id = %stream_id,
                    command_id = %command_id,
                    "duplicate command — returning first outcome"
                );
                return Ok(CommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }
        }

        // Step 1 — load current events and fold to current state.
        let stored_events = reader
            .load_events(stream_id)
            .await
            .map_err(CommandError::Read)?;

        let mut state = initial_state();
        for event in &stored_events {
            evolve(&mut state, &event.event);
        }

        // Step 2 — pure decide: validate and produce new events.
        let new_domain_events = decide(&state, cmd.clone()).map_err(CommandError::Domain)?;

        // Single-event invariant enforced for Story 1.3a.
        if new_domain_events.len() != 1 {
            return Err(CommandError::InvalidEventCount {
                count: new_domain_events.len(),
            });
        }

        // Step 3 — assemble RecordedDomainEvent headers.
        // The `event_id` is edge-minted (durable UUIDv7). The Postgres
        // `sequence_number` is the DB surrogate PK (assigned at write time).
        let expected_version = state.version;
        let recorded: Vec<RecordedDomainEvent> = new_domain_events
            .into_iter()
            .map(|event| {
                let payload = assemble_payload(&event);
                RecordedDomainEvent {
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
                }
            })
            .collect();

        // Step 4 — append via the write port.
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
                return Ok(CommandResult {
                    new_version,
                    sequence_numbers,
                });
            }

            // Idempotent re-delivery — return first outcome.
            Err(LedgerWriteError::DuplicateCommand { first_outcome, .. }) => {
                tracing::debug!(
                    stream_id = %stream_id,
                    command_id = %command_id,
                    "duplicate command — returning first outcome"
                );
                return Ok(CommandResult {
                    new_version: first_outcome.new_version,
                    sequence_numbers: first_outcome.sequence_numbers,
                });
            }

            // Transient conflicts — reload fresh state and retry.
            Err(LedgerWriteError::SsiConflict) => {
                tracing::warn!(
                    attempt,
                    stream_id = %stream_id,
                    "SSI 40001 conflict — will retry with fresh state"
                );
                // Loop continues; state reloaded at top of next iteration.
            }
            Err(LedgerWriteError::VersionConflict { expected, actual }) => {
                tracing::warn!(
                    attempt,
                    stream_id = %stream_id,
                    expected,
                    actual,
                    "version conflict — will retry with fresh state"
                );
                // Loop continues; state reloaded at top of next iteration.
            }

            Err(LedgerWriteError::StorageError(msg)) => {
                return Err(CommandError::Storage(msg));
            }
        }
    }

    // All attempts exhausted.
    Err(CommandError::Conflict)
}

// ── Internal helpers ──────────────────────────────────────────────────────────

/// Canonicalize the event payload for the EventHeader.
/// The hash-chain links (event_hash, prev_hash) are computed by the Pg adapter
/// at write time — NOT here. The header's `payload` is the canonical encoding
/// of the domain event, which is the preimage for hashing.
fn assemble_payload(event: &DomainEvent) -> CanonicalBytes {
    use ideapot_domain::canonicalize;
    canonicalize(event)
}
