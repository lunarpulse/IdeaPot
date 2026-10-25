#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
// This transport benchmark intentionally measures wall-clock latency; its
// volatile timings never enter domain state, replay, or golden contracts.

//! AC4 convergence-under-loss model.
//!
//! This is a *model* of live delivery + reconnect recovery, not the real
//! transport (the Story 3.5 `DeliveryFaultPort` adapter + delivery FSM build
//! the real wire path). It proves the correctness invariants the real path
//! must preserve:
//!
//! - Live delivery routes every frame through the `DeliveryFaultPort` seam
//!   (drop / delay / reorder). Dropped frames are NOT silently absorbed.
//! - Reconnect recovers the missed gap through an actual `ReplayBatch` whose
//!   `validate_gap_free()` is exercised — the event store *is* the replay
//!   buffer. A committed event omitted from replay surfaces as a detectable
//!   gap, never a silent convergence.
//! - STATE/projection convergence is computed from post-delivery state. The
//!   authoritative cursor set is never force-copied onto a client: a client
//!   only holds cursors it received live or recovered through a validated
//!   replay batch.
//!
//! Timing is measured around the real harness operations (`Instant`), never
//! derived from loop ordinals. Measured timings are volatile and therefore
//! excluded from the deterministic golden contract.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ideapot_application::ports::delivery_fault::{
    DeliveryAttempt, DeliveryFault, DeliveryFaultPort,
};
use ideapot_application::ports::realtime::{ReplayBatch, SequencedEvent};
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent,
};
use ideapot_kernel::{Decimal, Uuid};

const SESSIONS: usize = 3;
const ACTIVE_EDITORS_PER_SESSION: usize = 50;
const OBSERVERS_PER_SESSION: usize = 100;
const CONNECTIONS_PER_SESSION: usize = ACTIVE_EDITORS_PER_SESSION + OBSERVERS_PER_SESSION;
const EVENTS_PER_SESSION: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealtimeTruthReport {
    /// Total live-delivery attempts propagated through the fault seam (>= 10_000).
    pub sample_n: u64,
    pub sessions: usize,
    pub active_editors_per_session: usize,
    pub observers_per_session: usize,
    pub connections_per_server: usize,
    pub events_per_session: usize,
    // Losses injected through the shared `DeliveryFaultPort` seam (deterministic).
    pub dropped_attempts: u64,
    pub delayed_attempts: u64,
    pub reordered_attempts: u64,
    /// Events recovered by a validated replay batch on reconnect.
    pub replayed_events: u64,
    /// Clients still missing a committed event after replay (failed recovery).
    pub recovery_gaps: u64,
    /// Every replay batch (per-client resume + per-session full) validated gap-free.
    pub last_event_id_gap_free: bool,
    /// All clients reconverged to the identical authoritative materialized view
    /// from post-delivery state (never force-copied).
    pub state_converged: bool,
    // Measured operational timings (volatile; intentionally excluded from the golden).
    pub propagation_p95_ms: u64,
    pub propagation_p99_ms: u64,
    pub reconnect_catchup_p95_ms: u64,
}

impl RealtimeTruthReport {
    /// Deterministic contract snapshot — stable values only. Measured timings
    /// are intentionally omitted: they vary by host and must not gate a golden.
    pub fn to_golden_json(&self) -> String {
        format!(
            concat!(
                "{{\"sample_n\":{},\"sessions\":{},",
                "\"active_editors_per_session\":{},\"observers_per_session\":{},",
                "\"connections_per_server\":{},\"events_per_session\":{},",
                "\"dropped_attempts\":{},\"delayed_attempts\":{},",
                "\"reordered_attempts\":{},\"replayed_events\":{},",
                "\"recovery_gaps\":{},\"last_event_id_gap_free\":{},",
                "\"state_converged\":{}}}"
            ),
            self.sample_n,
            self.sessions,
            self.active_editors_per_session,
            self.observers_per_session,
            self.connections_per_server,
            self.events_per_session,
            self.dropped_attempts,
            self.delayed_attempts,
            self.reordered_attempts,
            self.replayed_events,
            self.recovery_gaps,
            self.last_event_id_gap_free,
            self.state_converged,
        )
    }
}

#[derive(Debug)]
struct ClientProjection {
    session: usize,
    delivered: BTreeSet<u64>,
    pending_reorder: Option<u64>,
}

impl ClientProjection {
    fn flush_pending(&mut self) {
        if let Some(cursor) = self.pending_reorder.take() {
            self.delivered.insert(cursor);
        }
    }
}

fn session_stream_id(session: usize) -> Uuid {
    Uuid::from_u128(0x1111_1111_0000_0000 + session as u128)
}

/// Faithful replay (no omissions): dropped / reordered events are recovered by a
/// validated replay batch and clients converge from post-delivery state.
pub fn run_realtime_truth_harness(faults: &dyn DeliveryFaultPort) -> RealtimeTruthReport {
    run_realtime_truth_harness_with(faults, &BTreeSet::new())
}

/// `replay_omissions` are committed cursors a buggy replay reader fails to
/// return, simulating a real recovery gap. Non-empty => the gap must surface in
/// the report (it must never silently converge).
pub fn run_realtime_truth_harness_with(
    faults: &dyn DeliveryFaultPort,
    replay_omissions: &BTreeSet<u64>,
) -> RealtimeTruthReport {
    let connections_per_server = SESSIONS * CONNECTIONS_PER_SESSION;
    let fixture = build_fixture();
    let authoritative = authoritative_per_session();

    let mut clients = Vec::with_capacity(connections_per_server);
    for session in 0..SESSIONS {
        for _ in 0..CONNECTIONS_PER_SESSION {
            clients.push(ClientProjection {
                session,
                delivered: BTreeSet::new(),
                pending_reorder: None,
            });
        }
    }

    let mut propagation_latencies =
        Vec::with_capacity(SESSIONS * EVENTS_PER_SESSION * CONNECTIONS_PER_SESSION);
    let mut dropped_attempts = 0_u64;
    let mut delayed_attempts = 0_u64;
    let mut reordered_attempts = 0_u64;
    let mut ordinal = 0_u64;

    // Live delivery in global cursor order, routed through the fault seam.
    for event in fixture.iter() {
        let cursor = event.cursor.get();
        let session = session_of_cursor(cursor);
        let first_client = session * CONNECTIONS_PER_SESSION;
        let last_client = first_client + CONNECTIONS_PER_SESSION;
        for (offset, client) in clients[first_client..last_client].iter_mut().enumerate() {
            let connection_id = u32::try_from(first_client + offset).unwrap_or(u32::MAX);
            let attempt = DeliveryAttempt {
                ordinal,
                cursor,
                connection_id,
            };
            let started = Instant::now();
            match faults.fault_for(&attempt) {
                DeliveryFault::Pass => {
                    client.flush_pending();
                    client.delivered.insert(cursor);
                }
                DeliveryFault::Drop => {
                    // Lost live; recovered later by reconnect replay.
                    dropped_attempts += 1;
                }
                DeliveryFault::Delay { .. } => {
                    delayed_attempts += 1;
                    client.flush_pending();
                    client.delivered.insert(cursor);
                }
                DeliveryFault::Reorder => {
                    reordered_attempts += 1;
                    client.flush_pending();
                    client.pending_reorder = Some(cursor);
                }
            }
            propagation_latencies.push(started.elapsed().as_millis() as u64);
            ordinal = ordinal.saturating_add(1);
        }
    }
    // A reordered frame held back at the tail is delivered late, not lost.
    for client in &mut clients {
        client.flush_pending();
    }

    // Reconnect / Last-Event-ID resume: recover the missed gap through an actual
    // ReplayBatch, validated gap-free, applied from post-delivery state.
    let mut reconnect_latencies = Vec::with_capacity(clients.len());
    let mut replayed_events = 0_u64;
    let mut all_resume_valid = true;
    for client in &mut clients {
        let watermark = gap_free_watermark(&client.delivered, &authoritative[client.session]);
        let started = Instant::now();
        let batch = build_replay_batch(client.session, watermark, &fixture, replay_omissions);
        match batch.validate_gap_free() {
            Ok(()) => {
                for recovered in &batch.events {
                    if client.delivered.insert(recovered.cursor.get()) {
                        replayed_events += 1;
                    }
                }
            }
            Err(_) => all_resume_valid = false,
        }
        reconnect_latencies.push(started.elapsed().as_millis() as u64);
    }

    // Robust store gap-free proof: each session must replay every committed
    // event from the start without skipping. Independent of any client's live
    // delivery state, so a single omitted committed cursor always reds.
    let mut full_replay_valid = true;
    for session in 0..SESSIONS {
        let batch = build_replay_batch(session, 0, &fixture, replay_omissions);
        if batch.validate_gap_free().is_err() {
            full_replay_valid = false;
        }
    }
    let last_event_id_gap_free = all_resume_valid && full_replay_valid;

    // Convergence is read off post-delivery state. Truth is never copied: a
    // client only converges if it actually received/recovered every cursor.
    let recovery_gaps = clients
        .iter()
        .filter(|client| client.delivered != authoritative[client.session])
        .count() as u64;
    let state_converged = recovery_gaps == 0;

    RealtimeTruthReport {
        sample_n: ordinal,
        sessions: SESSIONS,
        active_editors_per_session: ACTIVE_EDITORS_PER_SESSION,
        observers_per_session: OBSERVERS_PER_SESSION,
        connections_per_server,
        events_per_session: EVENTS_PER_SESSION,
        dropped_attempts,
        delayed_attempts,
        reordered_attempts,
        replayed_events,
        recovery_gaps,
        last_event_id_gap_free,
        state_converged,
        propagation_p95_ms: percentile(&mut propagation_latencies, 95),
        propagation_p99_ms: percentile(&mut propagation_latencies, 99),
        reconnect_catchup_p95_ms: percentile(&mut reconnect_latencies, 95),
    }
}

/// Deterministic fixture: one stream per session, contiguous per-stream
/// `stream_version`, global commit-ordered `cursor`.
fn build_fixture() -> Vec<SequencedEvent> {
    let mut events = Vec::with_capacity(SESSIONS * EVENTS_PER_SESSION);
    for session in 0..SESSIONS {
        let stream_id = session_stream_id(session);
        for version in 1..=EVENTS_PER_SESSION {
            let cursor = (session * EVENTS_PER_SESSION + version) as u64;
            events.push(fixture_event(cursor, stream_id, version as u64));
        }
    }
    events
}

fn fixture_event(cursor: u64, stream_id: Uuid, stream_version: u64) -> SequencedEvent {
    let domain_event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: cursor,
        author_id: "realtime-truth-harness".to_owned(),
        body: format!("event-{cursor}"),
        reputation_score: Decimal::ONE,
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    SequencedEvent {
        cursor: ideapot_application::LedgerPosition(cursor),
        stream_version,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(u128::from(cursor) + 100),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "realtime-truth-harness".to_owned(),
                },
                recorded_at: cursor as i64,
                stream_id,
                payload: canonicalize(&domain_event),
            },
            event: domain_event,
        },
    }
}

fn authoritative_per_session() -> Vec<BTreeSet<u64>> {
    (0..SESSIONS)
        .map(|session| {
            let base = (session * EVENTS_PER_SESSION) as u64;
            (base + 1..=base + EVENTS_PER_SESSION as u64).collect()
        })
        .collect()
}

fn session_of_cursor(cursor: u64) -> usize {
    usize::try_from((cursor.saturating_sub(1)) / EVENTS_PER_SESSION as u64).unwrap_or(0)
}

/// Highest cursor whose entire in-scope prefix is delivered — the gap-free
/// `Last-Event-ID` a reconnecting client resumes from.
fn gap_free_watermark(delivered: &BTreeSet<u64>, session_truth: &BTreeSet<u64>) -> u64 {
    let mut watermark = 0;
    for cursor in session_truth.iter().copied() {
        if delivered.contains(&cursor) {
            watermark = cursor;
        } else {
            break;
        }
    }
    watermark
}

fn build_replay_batch(
    session: usize,
    after_cursor: u64,
    fixture: &[SequencedEvent],
    omissions: &BTreeSet<u64>,
) -> ReplayBatch {
    let stream_id = session_stream_id(session);
    let session_head = EVENTS_PER_SESSION as u64;
    let watermark_cursor = (session * EVENTS_PER_SESSION + EVENTS_PER_SESSION) as u64;
    let before_version = after_cursor.saturating_sub((session * EVENTS_PER_SESSION) as u64);
    let events = fixture
        .iter()
        .filter(|event| {
            event.recorded.header.stream_id == stream_id
                && event.cursor.get() > after_cursor
                && event.cursor.get() <= watermark_cursor
                && !omissions.contains(&event.cursor.get())
        })
        .cloned()
        .collect();
    ReplayBatch {
        after_cursor: ideapot_application::LedgerPosition(after_cursor),
        watermark: ideapot_application::LedgerPosition(watermark_cursor),
        events,
        stream_versions_before: BTreeMap::from([(stream_id, before_version)]),
        stream_versions_at_watermark: BTreeMap::from([(stream_id, session_head)]),
    }
}

fn percentile(values: &mut [u64], percentile: usize) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let rank = percentile.saturating_mul(values.len()).saturating_add(99) / 100;
    values[rank.saturating_sub(1).min(values.len() - 1)]
}
