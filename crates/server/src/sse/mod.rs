use std::sync::Arc;
use std::time::Duration;

use axum::extract::Extension;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::Event;
use axum::Json;
use dioxus::fullstack::ServerEvents;
use ideapot_adapters::event_wire::recorded_event_to_wire;
use ideapot_application::ports::{
    authorization_filter::AuthorizationFilterPort,
    identity::IdentityPort,
    realtime::{EventScope, ReplayGapError},
    ClockPort, PresenceBusPort, PresenceEntry, PresencePort, PresenceSnapshot,
};
use ideapot_application::services::authorization_filter::AllowAllAuthorizationFilter;
use ideapot_application::services::presence::{InMemoryPresence, LocalPresenceBus};
use ideapot_application::testkit::determinism_fakes::FakeClock;
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::{ActorKind, RecordedDomainEvent};
use ideapot_application::{LedgerPosition, LedgerReaderPort, PortError};
use ideapot_wire::{
    presence_state, ActorKindWire, ActorWire, DurableFrame, EphemeralFrame, PresenceStateWire,
    PresenceWire, SseFrame,
};
use serde::Deserialize;
use tokio::sync::broadcast;

pub const SSE_PATH: &str = "/api/events";
pub const PRESENCE_PATH: &str = "/api/presence";
pub const LAST_EVENT_ID: &str = "last-event-id";

const DEFAULT_CHANNEL_CAPACITY: usize = 1_024;
const DEFAULT_RECONCILE_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseSignal {
    DurableDoorbell(u64),
    Ephemeral(EphemeralFrame),
}

#[derive(Debug)]
pub struct SseHub {
    sender: broadcast::Sender<SseSignal>,
}

impl Default for SseHub {
    fn default() -> Self {
        Self::new(DEFAULT_CHANNEL_CAPACITY)
    }
}

impl SseHub {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(1));
        Self { sender }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SseSignal> {
        self.sender.subscribe()
    }

    pub fn ring(&self, cursor: u64) -> usize {
        self.sender
            .send(SseSignal::DurableDoorbell(cursor))
            .unwrap_or_default()
    }

    pub fn publish(&self, frame: SseFrame) -> usize {
        match frame {
            SseFrame::Durable(durable) => self.ring(durable.cursor),
            SseFrame::Ephemeral(ephemeral) => self
                .sender
                .send(SseSignal::Ephemeral(ephemeral))
                .unwrap_or_default(),
        }
    }

    pub fn publish_recorded(
        &self,
        cursor: u64,
        recorded: &RecordedDomainEvent,
    ) -> Result<usize, String> {
        let event = recorded_event_to_wire(recorded)?;
        Ok(self.publish(SseFrame::Durable(DurableFrame::new(cursor, event))))
    }
}

struct PresenceRuntime {
    presence: Arc<dyn PresencePort>,
    bus: Arc<dyn PresenceBusPort>,
    clock: Arc<dyn ClockPort>,
}

pub struct SseState {
    hub: Arc<SseHub>,
    reader: Arc<dyn LedgerReaderPort>,
    identity: Arc<dyn IdentityPort>,
    authorization_filter: Arc<dyn AuthorizationFilterPort>,
    presence: Arc<dyn PresencePort>,
    presence_bus: Arc<dyn PresenceBusPort>,
    clock: Arc<dyn ClockPort>,
    reconcile_interval: Duration,
}

impl SseState {
    pub fn new(hub: Arc<SseHub>, reader: Arc<dyn LedgerReaderPort>) -> Self {
        Self::new_with_authorization(
            hub,
            reader,
            Arc::new(DevStubIdentity::new("member")),
            Arc::new(AllowAllAuthorizationFilter),
        )
    }

    pub fn new_with_authorization(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        identity: Arc<dyn IdentityPort>,
        authorization_filter: Arc<dyn AuthorizationFilterPort>,
    ) -> Self {
        Self::new_full(
            hub,
            reader,
            identity,
            authorization_filter,
            DEFAULT_RECONCILE_INTERVAL,
        )
    }

    pub fn new_with_reconcile_interval(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        reconcile_interval: Duration,
    ) -> Self {
        Self::new_full(
            hub,
            reader,
            Arc::new(DevStubIdentity::new("member")),
            Arc::new(AllowAllAuthorizationFilter),
            reconcile_interval,
        )
    }

    fn new_full(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        identity: Arc<dyn IdentityPort>,
        authorization_filter: Arc<dyn AuthorizationFilterPort>,
        reconcile_interval: Duration,
    ) -> Self {
        let presence: Arc<dyn PresencePort> = Arc::new(InMemoryPresence::default());
        let bus_hub = Arc::clone(&hub);
        let presence_bus: Arc<dyn PresenceBusPort> =
            Arc::new(LocalPresenceBus::new(move |presence| {
                bus_hub.publish(SseFrame::Ephemeral(EphemeralFrame::Presence(presence)))
            }));
        Self::new_full_with_presence(
            hub,
            reader,
            identity,
            authorization_filter,
            PresenceRuntime {
                presence,
                bus: presence_bus,
                clock: Arc::new(FakeClock::new(0)),
            },
            reconcile_interval,
        )
    }

    pub fn new_with_presence(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        identity: Arc<dyn IdentityPort>,
        authorization_filter: Arc<dyn AuthorizationFilterPort>,
        presence: Arc<dyn PresencePort>,
        presence_bus: Arc<dyn PresenceBusPort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self::new_full_with_presence(
            hub,
            reader,
            identity,
            authorization_filter,
            PresenceRuntime {
                presence,
                bus: presence_bus,
                clock,
            },
            DEFAULT_RECONCILE_INTERVAL,
        )
    }

    fn new_full_with_presence(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        identity: Arc<dyn IdentityPort>,
        authorization_filter: Arc<dyn AuthorizationFilterPort>,
        presence_runtime: PresenceRuntime,
        reconcile_interval: Duration,
    ) -> Self {
        Self {
            hub,
            reader,
            identity,
            authorization_filter,
            presence: presence_runtime.presence,
            presence_bus: presence_runtime.bus,
            clock: presence_runtime.clock,
            reconcile_interval,
        }
    }

    pub fn hub(&self) -> &Arc<SseHub> {
        &self.hub
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EncodedFrame {
    id: Option<String>,
    data: String,
}

fn encode_frame(frame: &SseFrame) -> Result<EncodedFrame, serde_json::Error> {
    let id = match frame {
        SseFrame::Durable(durable) => Some(durable.cursor.to_string()),
        SseFrame::Ephemeral(_) => None,
    };

    Ok(EncodedFrame {
        id,
        data: serde_json::to_string(frame)?,
    })
}

/// Structural transport fact: an ephemeral frame has no resumable SSE id.
pub fn ephemeral_frame_has_no_commit_path(frame: &SseFrame) -> bool {
    matches!(frame, SseFrame::Ephemeral(_))
        && encode_frame(frame).is_ok_and(|encoded| encoded.id.is_none())
}

/// Convert a fresh store snapshot into non-resumable frames using the shared law.
pub fn snapshot_presence_frames(snapshot: PresenceSnapshot) -> Vec<SseFrame> {
    snapshot
        .entries
        .into_iter()
        .map(|entry| {
            let age_millis = snapshot
                .observed_at
                .saturating_sub(entry.last_heartbeat_at)
                .max(0);
            let age_millis = u64::try_from(age_millis).unwrap_or(u64::MAX);
            SseFrame::Ephemeral(EphemeralFrame::Presence(PresenceWire {
                actor: entry.actor,
                actor_name: entry.actor_name,
                state: presence_state(Duration::from_millis(age_millis)),
                region_id: entry.region_id,
            }))
        })
        .collect()
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct PresenceHeartbeatRequest {
    pub actor_name: String,
    pub region_id: Option<String>,
    pub state: PresenceStateWire,
}

/// Accept a fire-and-forget heartbeat and publish it only on the ephemeral rail.
pub async fn post_presence(
    Extension(state): Extension<Arc<SseState>>,
    Json(request): Json<PresenceHeartbeatRequest>,
) -> Result<StatusCode, StatusCode> {
    let principal = state
        .identity
        .current_principal()
        .await
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let actor_kind = match principal.actor.kind {
        ActorKind::Human => ActorKindWire::Human,
        ActorKind::Agent => ActorKindWire::Agent,
        ActorKind::System => ActorKindWire::System,
    };
    let actor = ActorWire {
        kind: actor_kind,
        id: principal.actor.id,
    };
    let heartbeat_at = state.clock.now_millis();
    state
        .presence
        .upsert_heartbeat(PresenceEntry {
            actor: actor.clone(),
            actor_name: request.actor_name.clone(),
            region_id: request.region_id.clone(),
            reported_state: request.state,
            last_heartbeat_at: heartbeat_at,
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    state
        .presence_bus
        .publish_presence(PresenceWire {
            actor,
            actor_name: request.actor_name,
            state: request.state,
            region_id: request.region_id,
        })
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(StatusCode::NO_CONTENT)
}

fn event_from_frame(frame: &SseFrame) -> Result<Event, serde_json::Error> {
    let encoded = encode_frame(frame)?;
    let mut event = Event::default().data(encoded.data);
    if let Some(id) = encoded.id {
        event = event.id(id);
    }
    Ok(event)
}

fn parse_last_event_id(headers: &HeaderMap) -> Result<u64, StatusCode> {
    let Some(value) = headers.get(LAST_EVENT_ID) else {
        return Ok(0);
    };
    let cursor = value
        .to_str()
        .ok()
        .and_then(|raw| raw.parse::<u64>().ok())
        .ok_or(StatusCode::BAD_REQUEST)?;
    i64::try_from(cursor).map_err(|_| StatusCode::BAD_REQUEST)?;
    Ok(cursor)
}

/// Read and validate durable frames from the event store. Doorbells trigger this
/// pull but never supply events; the store remains the sole replay truth.
pub async fn replay_frames(
    reader: &dyn LedgerReaderPort,
    after_cursor: u64,
    scope: &EventScope,
) -> Result<Vec<SseFrame>, StatusCode> {
    let batch = reader
        .load_events_after_global(LedgerPosition(after_cursor), scope)
        .await
        .map_err(|error| match error {
            PortError::Conflict => StatusCode::CONFLICT,
            PortError::NotFound => StatusCode::NOT_FOUND,
            PortError::Unavailable(_) => StatusCode::INTERNAL_SERVER_ERROR,
            PortError::Denied => StatusCode::FORBIDDEN,
        })?;
    // Persistence permits cursors beyond head, but delivery must retain its
    // terminal reset behavior for a resume cursor the current feed cannot honor.
    if batch.watermark < LedgerPosition(after_cursor) {
        return Err(StatusCode::NO_CONTENT);
    }
    batch
        .validate_gap_free()
        .map_err(|gap_error| match gap_error {
            // A stale Last-Event-ID points past the current commit-safe watermark:
            // the client's cursor cannot be honored. Fail closed with a terminal
            // 204 so the native EventSource stops retrying and the client resets
            // rather than silently clamping onto a feed it cannot trust.
            ReplayGapError::InvalidBounds { .. } => StatusCode::NO_CONTENT,
            // Integrity failures (broken per-stream chain, out-of-bounds cursor)
            // are not repairable by a transient reconnect and must not advance the
            // cursor; surface them as a server error.
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
    batch
        .events
        .iter()
        .map(|event| {
            recorded_event_to_wire(&event.recorded)
                .map(|wire| SseFrame::Durable(DurableFrame::new(event.cursor.get(), wire)))
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// Subscribe to the durable SSE transport endpoint.
pub async fn subscribe(
    Extension(state): Extension<Arc<SseState>>,
    headers: HeaderMap,
) -> Result<ServerEvents<SseFrame>, StatusCode> {
    let after_cursor = parse_last_event_id(&headers)?;
    let principal = state
        .identity
        .current_principal()
        .await
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let scope = state
        .authorization_filter
        .resolve_scope(&principal)
        .await
        .map_err(|_| StatusCode::FORBIDDEN)?;
    // Subscribe before the store read. Live frames published during replay stay
    // buffered; the cursor filter below removes overlap without opening a gap.
    let mut receiver = state.hub.subscribe();
    let presence_snapshot = state
        .presence
        .snapshot_current(None, state.clock.now_millis())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let initial_presence_frames = snapshot_presence_frames(presence_snapshot);
    let initial_frames = replay_frames(state.reader.as_ref(), after_cursor, &scope).await?;
    let reconcile_interval = state.reconcile_interval;
    let reader = Arc::clone(&state.reader);

    Ok(ServerEvents::new(move |tx| async move {
        let mut last_cursor = after_cursor;
        for frame in initial_presence_frames {
            let Ok(event) = event_from_frame(&frame) else {
                return;
            };
            if tx.unbounded_send(event).is_err() {
                return;
            }
        }
        for frame in initial_frames {
            let SseFrame::Durable(durable) = &frame else {
                continue;
            };
            last_cursor = durable.cursor;
            let Ok(event) = event_from_frame(&frame) else {
                return;
            };
            if tx.unbounded_send(event).is_err() {
                return;
            }
        }

        loop {
            match tokio::time::timeout(reconcile_interval, receiver.recv()).await {
                Ok(Ok(SseSignal::Ephemeral(ephemeral))) => {
                    let frame = SseFrame::Ephemeral(ephemeral);
                    let Ok(event) = event_from_frame(&frame) else {
                        break;
                    };
                    if tx.unbounded_send(event).is_err() {
                        break;
                    }
                    continue;
                }
                Ok(Ok(SseSignal::DurableDoorbell(_))) | Err(_) => {}
                Ok(Err(broadcast::error::RecvError::Lagged(_)))
                | Ok(Err(broadcast::error::RecvError::Closed)) => break,
            }

            let Ok(frames) = replay_frames(reader.as_ref(), last_cursor, &scope).await else {
                break;
            };
            for frame in frames {
                let SseFrame::Durable(durable) = &frame else {
                    continue;
                };
                last_cursor = durable.cursor;
                let Ok(event) = event_from_frame(&frame) else {
                    return;
                };
                if tx.unbounded_send(event).is_err() {
                    return;
                }
            }
        }
    }))
}

#[cfg(test)]
mod tests;
