use std::sync::Arc;
use std::time::Duration;

use axum::extract::Extension;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::Event;
use dioxus::fullstack::ServerEvents;
use ideapot_adapters::event_wire::recorded_event_to_wire;
use ideapot_application::ports::{
    authorization_filter::AuthorizationFilterPort,
    identity::IdentityPort,
    realtime::{EventScope, RealtimeEventReaderPort, ReplayGapError},
};
use ideapot_application::services::authorization_filter::AllowAllAuthorizationFilter;
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::RecordedDomainEvent;
use ideapot_wire::{DurableFrame, EphemeralFrame, SseFrame};
use tokio::sync::broadcast;

pub const SSE_PATH: &str = "/api/events";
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

pub struct SseState {
    hub: Arc<SseHub>,
    reader: Arc<dyn RealtimeEventReaderPort>,
    identity: Arc<dyn IdentityPort>,
    authorization_filter: Arc<dyn AuthorizationFilterPort>,
    reconcile_interval: Duration,
}

impl SseState {
    pub fn new(hub: Arc<SseHub>, reader: Arc<dyn RealtimeEventReaderPort>) -> Self {
        Self::new_with_authorization(
            hub,
            reader,
            Arc::new(DevStubIdentity::new("member")),
            Arc::new(AllowAllAuthorizationFilter),
        )
    }

    pub fn new_with_authorization(
        hub: Arc<SseHub>,
        reader: Arc<dyn RealtimeEventReaderPort>,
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
        reader: Arc<dyn RealtimeEventReaderPort>,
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
        reader: Arc<dyn RealtimeEventReaderPort>,
        identity: Arc<dyn IdentityPort>,
        authorization_filter: Arc<dyn AuthorizationFilterPort>,
        reconcile_interval: Duration,
    ) -> Self {
        Self {
            hub,
            reader,
            identity,
            authorization_filter,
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
    reader: &dyn RealtimeEventReaderPort,
    after_cursor: u64,
    scope: &EventScope,
) -> Result<Vec<SseFrame>, StatusCode> {
    let batch = reader
        .load_events_after_global(after_cursor, scope)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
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
                .map(|wire| SseFrame::Durable(DurableFrame::new(event.cursor, wire)))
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
    let initial_frames = replay_frames(state.reader.as_ref(), after_cursor, &scope).await?;
    let reconcile_interval = state.reconcile_interval;
    let reader = Arc::clone(&state.reader);

    Ok(ServerEvents::new(move |tx| async move {
        let mut last_cursor = after_cursor;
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
