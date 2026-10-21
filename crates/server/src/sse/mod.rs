// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AD-15: one bounded, ledger-backed notification channel per connection.
use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::Extension,
    http::{HeaderMap, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
};
use ideapot_application::{
    ports::{
        access::NotificationReadPort,
        identity::IdentityPort,
        realtime::{EventScope, REPLAY_PAGE_LIMIT},
        CursorTokenPort,
    },
    services::access::{AccessService, NotificationDecision},
    LedgerPosition, LedgerReaderPort,
};
use ideapot_wire::{ChangeKind, ChangeNotificationWire};
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;

pub const SSE_PATH: &str = "/api/events";
pub const LAST_EVENT_ID: &str = "last-event-id";
const DEFAULT_RECONCILE_INTERVAL: Duration = Duration::from_millis(250);
const SEND_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseSignal {
    DurableDoorbell(u64),
}

#[derive(Debug)]
pub struct SseHub {
    sender: broadcast::Sender<SseSignal>,
}
impl Default for SseHub {
    fn default() -> Self {
        Self::new(1024)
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
}

pub struct SseState {
    hub: Arc<SseHub>,
    reader: Arc<dyn LedgerReaderPort>,
    identity: Arc<dyn IdentityPort>,
    access: AccessService<dyn NotificationReadPort>,
    codec: Arc<dyn CursorTokenPort>,
    reconcile_interval: Duration,
}
impl SseState {
    pub fn new(
        hub: Arc<SseHub>,
        reader: Arc<dyn LedgerReaderPort>,
        identity: Arc<dyn IdentityPort>,
        reads: Arc<dyn NotificationReadPort>,
        codec: Arc<dyn CursorTokenPort>,
    ) -> Self {
        Self {
            hub,
            reader,
            identity,
            access: AccessService::new(reads),
            codec,
            reconcile_interval: DEFAULT_RECONCILE_INTERVAL,
        }
    }
    pub fn with_reconcile_interval(mut self, interval: Duration) -> Self {
        self.reconcile_interval = interval;
        self
    }
}

async fn reserve(
    tx: &mpsc::Sender<Result<Event, Infallible>>,
) -> Result<mpsc::Permit<'_, Result<Event, Infallible>>, ()> {
    tokio::time::timeout(SEND_DEADLINE, tx.reserve())
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}

fn enqueue(
    permit: mpsc::Permit<'_, Result<Event, Infallible>>,
    codec: &dyn CursorTokenPort,
    position: LedgerPosition,
    kind: ChangeKind,
    topic_id: Option<ideapot_kernel::Uuid>,
) -> Result<(), ()> {
    let cursor = codec.encode(position).map_err(|_| ())?;
    let notification = ChangeNotificationWire {
        schema_version: 1,
        kind,
        topic_id,
        cursor,
    };
    let data = serde_json::to_string(&notification).map_err(|_| ())?;
    let event = Event::default()
        .event("change")
        .id(&notification.cursor)
        .data(data);
    permit.send(Ok(event));
    Ok(())
}

pub type NotificationPage = (
    ideapot_application::ports::realtime::ReplayBatch,
    Vec<Option<(NotificationDecision, ideapot_kernel::Uuid)>>,
);

/// Replay and live delivery share this bounded store read and AD-8 decision.
pub async fn read_notification_page(
    reader: &dyn LedgerReaderPort,
    access: &AccessService<dyn NotificationReadPort>,
    principal: ideapot_kernel::Uuid,
    cursor: LedgerPosition,
) -> Result<NotificationPage, ideapot_application::PortError> {
    let page = reader
        .load_events_after_global(cursor, &EventScope::All)
        .await?;
    page.validate_gap_free().map_err(|_| {
        ideapot_application::PortError::Unavailable("replay integrity failure".into())
    })?;
    let decisions = access.notifications(principal, &page.events).await?;
    Ok((page, decisions))
}

pub async fn subscribe(
    Extension(state): Extension<Arc<SseState>>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, StatusCode> {
    let principal = state
        .identity
        .current_principal()
        .await
        .ok_or(StatusCode::UNAUTHORIZED)?;
    // Empty scope reads only the commit-safe head, never historical payloads.
    let head = state
        .reader
        .load_events_after_global(
            LedgerPosition::ZERO,
            &EventScope::Streams(Default::default()),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .watermark;
    let resume = headers.get(LAST_EVENT_ID);
    let start = resume
        .and_then(|header| header.to_str().ok())
        .and_then(|token| state.codec.decode(token).ok())
        .filter(|position| *position <= head)
        .unwrap_or(head);
    let first = if resume.is_some() {
        ChangeKind::AccessRecheck
    } else {
        ChangeKind::Resync
    };
    let mut doorbell = state.hub.subscribe();
    let principal_id = principal
        .actor
        .id
        .parse()
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let (tx, rx) = mpsc::channel(1);
    tokio::spawn(async move {
        let Ok(permit) = reserve(&tx).await else {
            return;
        };
        if enqueue(permit, state.codec.as_ref(), start, first, None).is_err() {
            return;
        }
        let mut cursor = start;
        loop {
            if tx.is_closed() {
                return;
            }
            let Ok((page, decisions)) =
                read_notification_page(state.reader.as_ref(), &state.access, principal_id, cursor)
                    .await
            else {
                return;
            };
            let full = page.events.len() == REPLAY_PAGE_LIMIT;
            for (event, decision) in page.events.iter().zip(decisions) {
                if decision.is_some() {
                    // Capacity must be available before the final authorization
                    // read: a full queue can outlive membership or share grants.
                    let Ok(permit) = reserve(&tx).await else {
                        return;
                    };
                    let Ok(mut fresh) = state
                        .access
                        .notifications(principal_id, std::slice::from_ref(event))
                        .await
                    else {
                        return;
                    };
                    let Some((decision, topic_id)) = fresh.pop().flatten() else {
                        cursor = event.cursor;
                        continue;
                    };
                    let kind = match decision {
                        NotificationDecision::AccessRecheck => ChangeKind::AccessRecheck,
                        NotificationDecision::Topic => ChangeKind::Topic,
                        NotificationDecision::Material => ChangeKind::Material,
                        NotificationDecision::Claim => ChangeKind::Claim,
                        NotificationDecision::Share => ChangeKind::Share,
                        NotificationDecision::AiSession => ChangeKind::AiSession,
                        NotificationDecision::Understanding => ChangeKind::Understanding,
                        NotificationDecision::Agreement => ChangeKind::Agreement,
                        NotificationDecision::None => unreachable!("filtered by AccessService"),
                    };
                    let topic_id = (kind != ChangeKind::AccessRecheck).then_some(topic_id);
                    if enqueue(permit, state.codec.as_ref(), event.cursor, kind, topic_id).is_err()
                    {
                        return;
                    }
                }
                // Never advance past a failed send or a failed authorization read.
                cursor = event.cursor;
            }
            cursor = cursor.max(page.watermark);
            if full {
                continue;
            }
            tokio::select! {
                _ = tx.closed() => return,
                _ = tokio::time::sleep(state.reconcile_interval) => {},
                signal = doorbell.recv() => {
                    if matches!(signal, Err(broadcast::error::RecvError::Closed)) { return; }
                    // A lagged or missed doorbell changes latency only.
                }
            }
        }
    });
    Ok(Sse::new(ReceiverStream::new(rx))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

#[cfg(test)]
mod tests;
