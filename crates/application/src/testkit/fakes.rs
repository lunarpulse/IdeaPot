// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory fake implementations of `LedgerWriterPort` and `LedgerReaderPort`.
//!
//! These fakes simulate the behavioral contract without a real Postgres:
//! - `(stream_id, command_id)` dedup → returns `DuplicateCommand` on repeat
//! - Version-conflict detection → returns `VersionConflict` on mismatch
//! - Optional SSI conflict injection for retry-loop testing
//! - Ordering by `stream_version` (position in per-stream Vec)
//!
//! Hash-chain is NOT computed here; the port interface does not expose
//! `event_hash`/`prev_hash`. Hash correctness is a Pg integration concern.

use crate::PortError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;

use ideapot_kernel::Uuid;

use crate::{
    ports::{
        ledger::{AppendResult, LedgerReaderPort, LedgerWriteError, LedgerWriterPort},
        realtime::{EventScope, ReplayBatch, SequencedEvent},
    },
    EventWithMeta, RecordedDomainEvent,
};

// ── Shared storage ────────────────────────────────────────────────────────────

/// Inner mutable state shared between writer and reader.
struct LedgerStorage {
    /// Per-stream ordered event log; index = stream_version - 1.
    events: HashMap<Uuid, Vec<EventWithMeta>>,
    /// Global commit order for realtime replay.
    global_events: Vec<SequencedEvent>,
    /// Processed (stream_id, command_id) pairs for idempotency.
    processed: HashSet<(Uuid, Uuid)>,
    /// First AppendResult returned for each (stream_id, command_id).
    first_outcomes: HashMap<(Uuid, Uuid), AppendResult>,
    /// Monotonic surrogate sequence counter (simulates Postgres BIGSERIAL).
    next_sequence: i64,
    /// Remaining SSI conflicts to inject before succeeding.
    pending_ssi_conflicts: u32,
    /// Remaining version conflicts to inject before succeeding.
    pending_version_conflicts: u32,
}

impl LedgerStorage {
    fn new() -> Self {
        Self {
            events: HashMap::new(),
            global_events: Vec::new(),
            processed: HashSet::new(),
            first_outcomes: HashMap::new(),
            next_sequence: 1,
            pending_ssi_conflicts: 0,
            pending_version_conflicts: 0,
        }
    }
}

// ── Public fake types ─────────────────────────────────────────────────────────

/// In-memory fake writer — shares storage with `InMemoryLedgerReader`.
#[derive(Clone)]
pub struct InMemoryLedgerWriter {
    storage: Arc<Mutex<LedgerStorage>>,
}

/// In-memory fake reader — shares storage with `InMemoryLedgerWriter`.
#[derive(Clone)]
pub struct InMemoryLedgerReader {
    storage: Arc<Mutex<LedgerStorage>>,
}

/// Injection interface — allows tests to prime the fake with transient failures.
pub trait InjectSsiConflicts {
    /// Schedule N consecutive `SsiConflict` responses before the next success.
    fn inject_ssi_conflicts(&self, count: u32);
}

/// Injection interface for version conflicts.
pub trait InjectVersionConflicts {
    fn inject_version_conflicts(&self, count: u32);
}

impl InjectSsiConflicts for InMemoryLedgerWriter {
    fn inject_ssi_conflicts(&self, count: u32) {
        self.storage.lock().pending_ssi_conflicts = count;
    }
}

impl InjectVersionConflicts for InMemoryLedgerWriter {
    fn inject_version_conflicts(&self, count: u32) {
        self.storage.lock().pending_version_conflicts = count;
    }
}

/// Factory: create a writer/reader pair that share the same in-memory ledger.
pub fn make_in_memory_ledger() -> (InMemoryLedgerWriter, InMemoryLedgerReader) {
    let storage = Arc::new(Mutex::new(LedgerStorage::new()));
    (
        InMemoryLedgerWriter {
            storage: Arc::clone(&storage),
        },
        InMemoryLedgerReader { storage },
    )
}

// ── LedgerWriterPort implementation ──────────────────────────────────────────

#[async_trait]
impl LedgerWriterPort for InMemoryLedgerWriter {
    async fn append(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
        expected_version: u64,
        events: Vec<EventWithMeta>,
    ) -> Result<AppendResult, LedgerWriteError> {
        let mut store = self.storage.lock();

        // In-transaction dedup check (must come before injected conflicts).
        let key = (stream_id, command_id);
        if store.processed.contains(&key) {
            let first_outcome = store
                .first_outcomes
                .get(&key)
                .cloned()
                .unwrap_or(AppendResult {
                    new_version: store
                        .events
                        .get(&stream_id)
                        .map(|v| v.len() as u64)
                        .unwrap_or(0),
                    sequence_numbers: vec![],
                });
            return Err(LedgerWriteError::DuplicateCommand {
                stream_id,
                command_id,
                first_outcome,
            });
        }

        // Inject SSI conflict if scheduled.
        if store.pending_ssi_conflicts > 0 {
            store.pending_ssi_conflicts -= 1;
            return Err(LedgerWriteError::SsiConflict);
        }

        // Inject version conflict if scheduled.
        if store.pending_version_conflicts > 0 {
            store.pending_version_conflicts -= 1;
            let actual = store
                .events
                .get(&stream_id)
                .map(|v| v.len() as u64)
                .unwrap_or(0);
            return Err(LedgerWriteError::VersionConflict {
                expected: expected_version,
                actual,
            });
        }

        // Optimistic concurrency check.
        let current_version = store
            .events
            .get(&stream_id)
            .map(|v| v.len() as u64)
            .unwrap_or(0);
        if current_version != expected_version {
            return Err(LedgerWriteError::VersionConflict {
                expected: expected_version,
                actual: current_version,
            });
        }

        // Assign global sequence numbers and retain both per-stream and global views.
        let mut sequence_numbers = Vec::with_capacity(events.len());
        let mut stream_events_to_append = Vec::with_capacity(events.len());
        for (offset, event) in events.into_iter().enumerate() {
            let sequence_number = store.next_sequence;
            store.next_sequence += 1;
            sequence_numbers.push(sequence_number);

            let cursor = u64::try_from(sequence_number).map_err(|_| {
                LedgerWriteError::StorageError("negative sequence number".to_owned())
            })?;
            let offset = u64::try_from(offset)
                .map_err(|_| LedgerWriteError::StorageError("event offset overflow".to_owned()))?;
            let stream_version = current_version
                .checked_add(offset)
                .and_then(|version| version.checked_add(1))
                .ok_or_else(|| {
                    LedgerWriteError::StorageError("stream version overflow".to_owned())
                })?;
            store.global_events.push(SequencedEvent {
                cursor: crate::LedgerPosition(cursor),
                stream_version,
                recorded: event.recorded.clone(),
            });
            stream_events_to_append.push(event);
        }

        let stream_events = store.events.entry(stream_id).or_default();
        stream_events.extend(stream_events_to_append);
        let new_version = stream_events.len() as u64;

        let result = AppendResult {
            new_version,
            sequence_numbers,
        };

        store.processed.insert(key);
        store.first_outcomes.insert(key, result.clone());

        Ok(result)
    }

    async fn lookup_idempotent(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError> {
        let store = self.storage.lock();
        let key = (stream_id, command_id);
        if store.processed.contains(&key) {
            Ok(store.first_outcomes.get(&key).cloned())
        } else {
            Ok(None)
        }
    }
}

// ── LedgerReaderPort implementation ──────────────────────────────────────────

#[async_trait]
impl LedgerReaderPort for InMemoryLedgerReader {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        let store = self.storage.lock();
        Ok(store
            .events
            .get(&stream_id)
            .map(|events| events.iter().map(|e| e.recorded.clone()).collect())
            .unwrap_or_default())
    }

    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        let store = self.storage.lock();
        let all: Vec<RecordedDomainEvent> = store
            .events
            .get(&stream_id)
            .map(|events| events.iter().map(|e| e.recorded.clone()).collect())
            .unwrap_or_default();
        // stream_version is 1-indexed (first event = version 1).
        // `after_version` means skip events with version <= after_version.
        let skip = after_version as usize;
        Ok(all.into_iter().skip(skip).collect())
    }
    async fn load_events_after_global(
        &self,
        after_cursor: crate::LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        self.read_global(after_cursor, scope).await
    }
}

fn stream_heads(
    events: &[SequencedEvent],
    through_cursor: crate::LedgerPosition,
    scope: &EventScope,
) -> BTreeMap<Uuid, u64> {
    let mut heads = BTreeMap::new();
    for event in events.iter().filter(|event| {
        event.cursor <= through_cursor && scope.includes(event.recorded.header.stream_id)
    }) {
        heads
            .entry(event.recorded.header.stream_id)
            .and_modify(|version: &mut u64| *version = (*version).max(event.stream_version))
            .or_insert(event.stream_version);
    }
    heads
}

impl InMemoryLedgerReader {
    async fn read_global(
        &self,
        after_cursor: crate::LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        let store = self.storage.lock();
        let watermark = store
            .next_sequence
            .checked_sub(1)
            .and_then(|value| u64::try_from(value).ok())
            .map(crate::LedgerPosition)
            .unwrap_or_default();
        let events: Vec<_> = store
            .global_events
            .iter()
            .filter(|event| {
                event.cursor > after_cursor
                    && event.cursor <= watermark
                    && scope.includes(event.recorded.header.stream_id)
            })
            .take(crate::ports::realtime::REPLAY_PAGE_LIMIT)
            .cloned()
            .collect();
        let watermark = if events.len() == crate::ports::realtime::REPLAY_PAGE_LIMIT {
            events.last().expect("full page").cursor
        } else {
            watermark
        };

        Ok(ReplayBatch {
            after_cursor,
            watermark,
            events,
            stream_versions_before: stream_heads(&store.global_events, after_cursor, scope),
            stream_versions_at_watermark: stream_heads(&store.global_events, watermark, scope),
        })
    }
}

impl InMemoryLedgerReader {
    /// Test-only: load the full `EventWithMeta` (including provenance) for a
    /// stream. Not part of `LedgerReaderPort` — the port contract intentionally
    /// exposes only `RecordedDomainEvent`; provenance is a storage-adapter
    /// concern (Pg persists it as event metadata). Tests use this to assert
    /// the comment handler populated `ProvenanceCausation` correctly.
    pub fn load_events_with_meta(&self, stream_id: Uuid) -> Vec<EventWithMeta> {
        let store = self.storage.lock();
        store.events.get(&stream_id).cloned().unwrap_or_default()
    }
}
