// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AD-15: one bounded, ledger-backed notification channel per connection.
use std::{
    convert::Infallible,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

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
use tokio_stream::Stream;

pub const SSE_PATH: &str = "/api/events";
pub const LAST_EVENT_ID: &str = "last-event-id";
/// Revocable session context for one SSE connection. The delivery task
/// re-validates the session token on every loop turn so an expired or
/// revoked session cannot keep receiving notifications (epic retro seam 1).
#[async_trait::async_trait]
pub trait SessionLifetimePort: Send + Sync {
    /// Whether the session token is still active. A storage failure must
    /// read as revoked: the safe direction is to close the connection.
    async fn session_active(&self, token: &str) -> bool;
}

type Frame = Result<Event, Infallible>;
type SessionCheck = Pin<Box<dyn Future<Output = bool> + Send>>;

/// Frame queue consumer that re-validates the session after a frame is
/// dequeued and before it is handed to the client. A frame queued while the
/// session was live is dropped, and the stream ends, once the session is no
/// longer active: no topic id or notification outlives its session.
struct SessionBoundStream {
    rx: mpsc::Receiver<Frame>,
    session: Option<(Arc<dyn SessionLifetimePort>, String)>,
    held: Option<Frame>,
    check: Option<SessionCheck>,
    ended: bool,
}

impl Stream for SessionBoundStream {
    type Item = Frame;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Frame>> {
        let this = &mut *self;
        loop {
            if this.ended {
                return Poll::Ready(None);
            }
            if let Some(check) = this.check.as_mut() {
                let Poll::Ready(active) = check.as_mut().poll(cx) else {
                    return Poll::Pending;
                };
                this.check = None;
                let frame = this.held.take();
                if active {
                    return Poll::Ready(frame);
                }
                tracing::info!("sse session expired or revoked before delivery");
                this.ended = true;
                this.rx.close();
                return Poll::Ready(None);
            }
            match this.rx.poll_recv(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(None),
                Poll::Ready(Some(frame)) => match &this.session {
                    None => return Poll::Ready(Some(frame)),
                    Some((lifetime, token)) => {
                        let lifetime = Arc::clone(lifetime);
                        let token = token.clone();
                        this.held = Some(frame);
                        // A stalled store must not keep the body open: fail closed.
                        this.check = Some(Box::pin(async move {
                            tokio::time::timeout(
                                SESSION_CHECK_DEADLINE,
                                lifetime.session_active(&token),
                            )
                            .await
                            .unwrap_or(false)
                        }));
                    }
                },
            }
        }
    }
}

const DEFAULT_RECONCILE_INTERVAL: Duration = Duration::from_millis(250);
const SEND_DEADLINE: Duration = Duration::from_secs(5);
const SESSION_CHECK_DEADLINE: Duration = Duration::from_secs(5);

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
    session_lifetime: Option<Arc<dyn SessionLifetimePort>>,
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
            session_lifetime: None,
        }
    }
    pub fn with_session_lifetime(mut self, session_lifetime: Arc<dyn SessionLifetimePort>) -> Self {
        self.session_lifetime = Some(session_lifetime);
        self
    }
    pub fn with_reconcile_interval(mut self, interval: Duration) -> Self {
        self.reconcile_interval = interval;
        self
    }
}

/// Why a delivery slot could not be reserved. Either way the connection
/// ends; the distinction only feeds telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backpressure {
    /// The consumer did not drain the queue within the send deadline.
    Timeout,
    /// The consumer went away (receiver dropped).
    Closed,
}

impl Backpressure {
    fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Closed => "closed",
        }
    }
}

#[cfg(feature = "otel")]
mod instruments {
    use opentelemetry::{
        global,
        metrics::{Counter, UpDownCounter},
    };
    use std::sync::LazyLock;

    pub(super) struct SseInstruments {
        pub(super) backpressure: Counter<u64>,
        pub(super) connections: UpDownCounter<i64>,
    }

    /// Resolved on first use, after `init_observability` set the global
    /// meter provider (before that, the global provider is a no-op).
    pub(super) static INSTRUMENTS: LazyLock<SseInstruments> = LazyLock::new(|| {
        let meter = global::meter(crate::otel::SERVICE_NAME);
        SseInstruments {
            backpressure: meter
                .u64_counter("sse.backpressure")
                .with_description("SSE deliveries that could not reserve a queue slot")
                .build(),
            connections: meter
                .i64_up_down_counter("sse.connections")
                .with_description("Open SSE connections")
                .build(),
        }
    });
}

/// Marks one open SSE connection for its lifetime (span events + gauge).
struct ConnectionLifetime;

impl ConnectionLifetime {
    fn open() -> Self {
        tracing::info!("sse connected");
        #[cfg(feature = "otel")]
        instruments::INSTRUMENTS.connections.add(1, &[]);
        Self
    }
}

impl Drop for ConnectionLifetime {
    fn drop(&mut self) {
        #[cfg(feature = "otel")]
        instruments::INSTRUMENTS.connections.add(-1, &[]);
        tracing::info!("sse disconnected");
    }
}

async fn reserve(
    tx: &mpsc::Sender<Result<Event, Infallible>>,
) -> Result<mpsc::Permit<'_, Result<Event, Infallible>>, Backpressure> {
    reserve_within(tx, SEND_DEADLINE).await
}

async fn reserve_within(
    tx: &mpsc::Sender<Result<Event, Infallible>>,
    deadline: Duration,
) -> Result<mpsc::Permit<'_, Result<Event, Infallible>>, Backpressure> {
    let reserved = tokio::time::timeout(deadline, tx.reserve())
        .await
        .map_err(|_| Backpressure::Timeout)
        .and_then(|reserved| reserved.map_err(|_| Backpressure::Closed));
    if let Err(reason) = reserved {
        tracing::info!(reason = reason.as_str(), "sse backpressure");
        #[cfg(feature = "otel")]
        instruments::INSTRUMENTS.backpressure.add(
            1,
            &[opentelemetry::KeyValue::new("reason", reason.as_str())],
        );
    }
    reserved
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

/// Replay and live delivery share this bounded store read and AD-8 decision;
/// the decision reads one notification policy snapshot per topic, never the
/// topic's workbench history.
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
    let session_token = if state.session_lifetime.is_some() {
        crate::auth::cookie_value(&headers, crate::auth::SESSION_COOKIE).map(str::to_owned)
    } else {
        None
    };
    if state.session_lifetime.is_some() && session_token.is_none() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if let (Some(lifetime), Some(token)) = (&state.session_lifetime, &session_token) {
        if !lifetime.session_active(token).await {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }
    let session = state.session_lifetime.clone().zip(session_token.clone());
    let (tx, rx) = mpsc::channel(1);
    let span = tracing::info_span!("sse.connection", principal_id = %principal_id);
    tokio::spawn(tracing::Instrument::instrument(
        async move {
            let _lifetime = ConnectionLifetime::open();
            let Ok(permit) = reserve(&tx).await else {
                return;
            };
            if enqueue(permit, state.codec.as_ref(), start, first, None).is_err() {
                return;
            }
            let mut cursor = start;
            let session_lifetime = state.session_lifetime.clone();
            let session_token = session_token.clone();
            loop {
                if let (Some(lifetime), Some(token)) = (&session_lifetime, &session_token) {
                    // The principal was resolved once at subscribe; the session
                    // it came from must outlive every delivered notification.
                    if !lifetime.session_active(token).await {
                        tracing::info!("sse session expired or revoked");
                        return;
                    }
                }
                if tx.is_closed() {
                    return;
                }
                let Ok((page, decisions)) = read_notification_page(
                    state.reader.as_ref(),
                    &state.access,
                    principal_id,
                    cursor,
                )
                .await
                else {
                    return;
                };
                let full = page.events.len() == REPLAY_PAGE_LIMIT;
                for (event, decision) in page.events.iter().zip(decisions) {
                    if decision.is_some() {
                        // Capacity must be available before the final authorization
                        // read (a fresh policy snapshot): a full queue can outlive
                        // membership or share grants.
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
                            NotificationDecision::ExpertRequest => ChangeKind::ExpertRequest,
                            NotificationDecision::Understanding => ChangeKind::Understanding,
                            NotificationDecision::Agreement => ChangeKind::Agreement,
                            NotificationDecision::Execution => ChangeKind::Execution,
                            NotificationDecision::ParticipationScope => {
                                ChangeKind::ParticipationScope
                            }
                            NotificationDecision::ClientRelay => ChangeKind::ClientRelay,
                            NotificationDecision::Artifact => ChangeKind::Artifact,
                            NotificationDecision::Concept => ChangeKind::Concept,
                            NotificationDecision::Delivery => ChangeKind::Delivery,
                            NotificationDecision::None => unreachable!("filtered by AccessService"),
                        };
                        let topic_id = (kind != ChangeKind::AccessRecheck).then_some(topic_id);
                        if enqueue(permit, state.codec.as_ref(), event.cursor, kind, topic_id)
                            .is_err()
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
        },
        span,
    ));
    Ok(Sse::new(SessionBoundStream {
        rx,
        session,
        held: None,
        check: None,
        ended: false,
    })
    .keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

#[cfg(test)]
mod tests;
