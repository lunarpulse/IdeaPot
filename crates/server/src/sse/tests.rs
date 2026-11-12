// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use axum::{http::HeaderValue, response::IntoResponse};
use ideapot_adapters::cursor::ChaChaCursorToken;
use ideapot_application::{
    canonicalize,
    ports::{realtime::SequencedEvent, WorkbenchSnapshot},
    testkit::{
        identity_stub::DevStubIdentity, notification_reads::NotificationReads,
        realtime_reader_stub::ScriptedRealtimeEventReader,
    },
    Actor, ActorKind, ContentRef, DomainEvent, EventHeader, MaterialAudience, MaterialRegistered,
    RecordedDomainEvent, TopicAccessFacts, TopicAccessSnapshot, Uuid,
};
use tokio_stream::StreamExt;

fn material(position: u64, private: bool) -> SequencedEvent {
    let reference = ContentRef {
        content_id: Uuid::from_u128(900),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(position.into()),
        topic_id: Uuid::from_u128(100),
        title: reference.clone(),
        body: reference,
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        audience: if private {
            MaterialAudience::Registrant
        } else {
            MaterialAudience::TopicMembers
        },
        registered_by: Uuid::from_u128(2),
        attachment: None,
        offline: None,
        connector: None,
    });
    SequencedEvent {
        cursor: LedgerPosition(position),
        stream_version: 1,
        recorded: RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(position.into()),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(2).to_string(),
                },
                recorded_at: 0,
                stream_id: Uuid::from_u128(position.into()),
                payload: canonicalize(&event),
            },
            event,
        },
    }
}

fn fixture(
    events: Vec<SequencedEvent>,
    head: u64,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    fixture_as(events, head, 1)
}

/// Topic 100 with members 1 and 2, subscribed as principal `viewer`.
fn fixture_as(
    events: Vec<SequencedEvent>,
    head: u64,
    viewer: u128,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        Uuid::from_u128(100),
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: Uuid::from_u128(100),
                    members: [Uuid::from_u128(1), Uuid::from_u128(2)].into(),
                    related: Default::default(),
                    version: 1,
                },
                authorization_position: LedgerPosition(head),
            },
            events: events.iter().map(|event| event.recorded.clone()).collect(),
            handles: Default::default(),
            artifact_streams: Default::default(),
        },
    );
    let reader = Arc::new(ScriptedRealtimeEventReader::new(events, head));
    let state = Arc::new(
        SseState::new(
            Arc::new(SseHub::new(1)),
            reader.clone(),
            Arc::new(DevStubIdentity::new(&Uuid::from_u128(viewer).to_string())),
            reads.clone(),
            Arc::new(ChaChaCursorToken::new([7; 32])),
        )
        .with_reconcile_interval(Duration::from_millis(1)),
    );
    (state, reader, reads)
}

fn resume(position: u64) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let token = ChaChaCursorToken::new([7; 32])
        .encode(LedgerPosition(position))
        .unwrap();
    headers.insert(LAST_EVENT_ID, HeaderValue::from_str(&token).unwrap());
    headers
}

async fn next_notification(body: &mut axum::body::BodyDataStream) -> ChangeNotificationWire {
    let bytes = tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("event: change\n"), "{text}");
    let id = text
        .lines()
        .find_map(|line| line.strip_prefix("id: "))
        .unwrap();
    let data = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap();
    let notification: ChangeNotificationWire = serde_json::from_str(data).unwrap();
    assert_eq!(id, notification.cursor);
    assert!(id.parse::<u64>().is_err());
    assert!(!data.contains("title"));
    notification
}

#[tokio::test]
async fn new_connection_starts_at_head_with_resync_and_no_history() {
    let (state, _, _) = fixture(vec![material(1, false)], 1);
    let mut body = subscribe(Extension(state), HeaderMap::new())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let first = next_notification(&mut body).await;
    assert_eq!(first.kind, ChangeKind::Resync);
    assert_eq!(first.topic_id, None);
    assert_eq!(
        ChaChaCursorToken::new([7; 32])
            .decode(&first.cursor)
            .unwrap(),
        LedgerPosition(1)
    );
    assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
        .await
        .is_err());
}

#[tokio::test]
async fn reconnect_rechecks_then_replays_visible_records_only_in_ledger_order() {
    let (state, _, _) = fixture(
        vec![material(1, true), material(2, false), material(4, false)],
        4,
    );
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let first = next_notification(&mut body).await;
    assert_eq!(first.kind, ChangeKind::AccessRecheck);
    assert_eq!(first.topic_id, None);
    for position in [2, 4] {
        let notification = next_notification(&mut body).await;
        assert_eq!(notification.kind, ChangeKind::Material);
        assert_eq!(notification.topic_id, Some(Uuid::from_u128(100)));
        assert_eq!(
            ChaChaCursorToken::new([7; 32])
                .decode(&notification.cursor)
                .unwrap(),
            LedgerPosition(position)
        );
    }
    assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
        .await
        .is_err());
}

/// An online material registered by member 2: registrant-only with a source.
fn online_material(position: u64, failed: bool) -> SequencedEvent {
    let mut sequenced = material(position, true);
    let DomainEvent::MaterialRegistered(event) = &mut sequenced.recorded.event else {
        unreachable!("material fixture")
    };
    let reference = ContentRef {
        content_id: Uuid::from_u128(901),
        version: 1,
    };
    event.original_location = Some(reference.clone());
    event.source_revision = (!failed).then(|| reference.clone());
    event.connector = Some(ideapot_application::ConnectorSource {
        kind: ideapot_application::ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: reference,
        boundary: ideapot_application::SourceBoundary::ConnectionInternal,
        collected_at_micros: 1,
        version: (!failed).then_some(ideapot_application::ConnectorVersion::ETag),
        format: (!failed).then_some(ideapot_application::OnlineFormat::Markdown),
        body_sha256: (!failed).then(|| ideapot_application::ContentDigest::of(b"text")),
        issue: failed.then_some(ideapot_application::ConnectorIssue::NotFound),
        revision: None,
    });
    let stored = sequenced.recorded.event.clone();
    sequenced.recorded.header.payload = canonicalize(&stored);
    sequenced
}

#[tokio::test]
async fn online_material_reaches_only_its_registrant() {
    // Member 1 subscribes; member 2 registered the online materials.
    let (state, _, _) = fixture(
        vec![
            online_material(1, false),
            material(2, false),
            online_material(3, true),
            material(4, false),
        ],
        4,
    );
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::AccessRecheck
    );
    for position in [2, 4] {
        let notification = next_notification(&mut body).await;
        assert_eq!(notification.kind, ChangeKind::Material);
        assert_eq!(
            ChaChaCursorToken::new([7; 32])
                .decode(&notification.cursor)
                .unwrap(),
            LedgerPosition(position)
        );
    }
    assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
        .await
        .is_err());
    // The registrant themself is notified of both.
    let (state, _, _) = fixture_as(
        vec![online_material(1, false), online_material(3, true)],
        3,
        2,
    );
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::AccessRecheck
    );
    for position in [1, 3] {
        let notification = next_notification(&mut body).await;
        assert_eq!(notification.kind, ChangeKind::Material);
        assert_eq!(
            ChaChaCursorToken::new([7; 32])
                .decode(&notification.cursor)
                .unwrap(),
            LedgerPosition(position)
        );
    }
}

/// An online material the registrant recorded because the connection had no
/// usable credentials.
fn credentials_missing(position: u64) -> SequencedEvent {
    let mut sequenced = online_material(position, true);
    let DomainEvent::MaterialRegistered(event) = &mut sequenced.recorded.event else {
        unreachable!("material fixture")
    };
    event.connector.as_mut().expect("online fixture").issue =
        Some(ideapot_application::ConnectorIssue::CredentialsMissing);
    let stored = sequenced.recorded.event.clone();
    sequenced.recorded.header.payload = canonicalize(&stored);
    sequenced
}

#[tokio::test]
async fn a_credentials_missing_material_notifies_only_its_registrant_and_only_with_a_cursor() {
    // Member 1 is not the registrant: only the positive control arrives.
    let (state, _, _) = fixture(vec![credentials_missing(1), material(2, false)], 2);
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::AccessRecheck
    );
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::Material
    );
    assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
        .await
        .is_err());
    // The registrant's frame is a kind and a cursor: no connection, reason or
    // address, whatever the issue.
    let (state, _, _) = fixture_as(vec![credentials_missing(1)], 1, 2);
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let mut frames = String::new();
    while let Ok(Some(Ok(bytes))) =
        tokio::time::timeout(Duration::from_millis(200), body.next()).await
    {
        frames.push_str(std::str::from_utf8(&bytes).unwrap());
    }
    assert!(frames.contains("event: change"), "{frames}");
    assert!(frames.contains("\"kind\":\"material\""), "{frames}");
    for hidden in ["fake-docs", "credentials", "Credentials", "usable", "issue"] {
        assert!(!frames.contains(hidden), "{hidden}: {frames}");
    }
}

#[tokio::test]
async fn invalid_wrong_key_and_future_cursors_recheck_at_head_without_replay() {
    let other_key = ChaChaCursorToken::new([8; 32])
        .encode(LedgerPosition(0))
        .unwrap();
    let future = ChaChaCursorToken::new([7; 32])
        .encode(LedgerPosition(99))
        .unwrap();
    let good = ChaChaCursorToken::new([7; 32])
        .encode(LedgerPosition(0))
        .unwrap();
    let mut damaged = good.into_bytes();
    damaged[0] = if damaged[0] == b'A' { b'B' } else { b'A' };
    for token in [
        "7".to_owned(),
        "broken".to_owned(),
        other_key,
        future,
        String::from_utf8(damaged).unwrap(),
    ] {
        let (state, _, _) = fixture(vec![material(1, false)], 1);
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_str(&token).unwrap());
        let response = subscribe(Extension(state), headers)
            .await
            .unwrap()
            .into_response();
        assert_eq!(response.status(), StatusCode::OK);
        let mut body = response.into_body().into_data_stream();
        let first = next_notification(&mut body).await;
        assert_eq!(first.kind, ChangeKind::AccessRecheck);
        assert_eq!(first.topic_id, None);
        assert_eq!(
            ChaChaCursorToken::new([7; 32])
                .decode(&first.cursor)
                .unwrap(),
            LedgerPosition(1)
        );
        assert!(tokio::time::timeout(Duration::from_millis(10), body.next())
            .await
            .is_err());
    }
}

#[tokio::test]
async fn polling_recovers_external_commit_without_any_doorbell() {
    let (state, reader, _) = fixture(vec![material(1, false)], 0);
    let mut body = subscribe(Extension(state), HeaderMap::new())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(next_notification(&mut body).await.kind, ChangeKind::Resync);
    reader.set_watermark(1);
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::Material
    );
}

#[tokio::test]
async fn member_removal_emits_an_identifier_free_recheck() {
    let mut removal = material(1, false);
    removal.recorded.event =
        DomainEvent::TopicMemberRemoved(ideapot_application::TopicMemberRemoved {
            schema_version: 1,
            topic_id: Uuid::from_u128(100),
            member_id: Uuid::from_u128(1),
        });
    removal.recorded.header.payload = canonicalize(&removal.recorded.event);
    let (state, _, reads) = fixture(vec![removal], 1);
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .remove(&Uuid::from_u128(1));
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    next_notification(&mut body).await;
    let recheck = next_notification(&mut body).await;
    assert_eq!(recheck.kind, ChangeKind::AccessRecheck);
    assert_eq!(recheck.topic_id, None);
}

#[test]
fn ephemeral_frame_no_commit_structural_gate_has_durable_positive_control() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (state, _, _) = fixture(Vec::new(), 0);
        let mut body = subscribe(Extension(state.clone()), HeaderMap::new())
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        assert_eq!(next_notification(&mut body).await.kind, ChangeKind::Resync);
        state.hub.ring(999);
        assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
            .await
            .is_err());
        let (state, _, _) = fixture(vec![material(1, false)], 1);
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        next_notification(&mut body).await;
        assert_eq!(
            next_notification(&mut body).await.kind,
            ChangeKind::Material
        );
    });
}

#[tokio::test]
async fn bounded_replay_delivers_every_page_in_order_and_reads_topic_facts_once_per_page() {
    let count = REPLAY_PAGE_LIMIT + 5;
    let (state, _, reads) = fixture(
        (1..=count as u64)
            .map(|position| material(position, false))
            .collect(),
        count as u64,
    );
    let (first, decisions) = read_notification_page(
        state.reader.as_ref(),
        &state.access,
        Uuid::from_u128(1),
        LedgerPosition::ZERO,
    )
    .await
    .unwrap();
    assert_eq!(first.events.len(), REPLAY_PAGE_LIMIT);
    assert_eq!(decisions.len(), REPLAY_PAGE_LIMIT);
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
    let (second, _) = read_notification_page(
        state.reader.as_ref(),
        &state.access,
        Uuid::from_u128(1),
        first.watermark,
    )
    .await
    .unwrap();
    assert_eq!(second.events.len(), 5);
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    next_notification(&mut body).await;
    let codec = ChaChaCursorToken::new([7; 32]);
    for position in 1..=count as u64 {
        let notification = next_notification(&mut body).await;
        assert_eq!(notification.kind, ChangeKind::Material);
        assert_eq!(
            codec.decode(&notification.cursor).unwrap(),
            LedgerPosition(position)
        );
    }
}

#[tokio::test]
async fn stalled_consumer_is_closed_at_the_send_deadline_and_can_replay_unreceived_events() {
    let (state, _, _) = fixture(vec![material(1, false)], 1);
    let response = subscribe(Extension(state.clone()), resume(0))
        .await
        .unwrap()
        .into_response();
    // Do not poll the body: the one-slot queue holds the initial recheck and
    // the first committed notification cannot be enqueued.
    tokio::time::sleep(SEND_DEADLINE + Duration::from_millis(50)).await;
    let mut body = response.into_body().into_data_stream();
    let first = next_notification(&mut body).await;
    assert_eq!(first.kind, ChangeKind::AccessRecheck);
    assert!(tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .unwrap()
        .is_none());
    let mut headers = HeaderMap::new();
    headers.insert(LAST_EVENT_ID, HeaderValue::from_str(&first.cursor).unwrap());
    let mut resumed = subscribe(Extension(state), headers)
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(
        next_notification(&mut resumed).await.kind,
        ChangeKind::AccessRecheck
    );
    assert_eq!(
        next_notification(&mut resumed).await.kind,
        ChangeKind::Material
    );
}

fn blocked_delivery_fixture(private: bool) -> (Arc<SseState>, Arc<NotificationReads>) {
    let mut sentinel = material(4, false);
    if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
        material.topic_id = Uuid::from_u128(101);
    }
    sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
    let (state, _, reads) = fixture(
        vec![
            material(1, private),
            material(2, private),
            material(3, private),
            sentinel,
        ],
        4,
    );
    let mut snapshot = reads.topics.lock()[&Uuid::from_u128(100)].clone();
    snapshot.access.facts.topic_id = Uuid::from_u128(101);
    reads.topics.lock().insert(Uuid::from_u128(101), snapshot);
    (state, reads)
}

async fn wait_for_blocked_delivery(reads: &NotificationReads) {
    // These tests use Tokio's current-thread runtime and immediately-ready
    // fixture reads. Once both page snapshots have been read, the producer
    // runs until it blocks on the full one-slot queue, without a timing sleep.
    tokio::time::timeout(Duration::from_secs(1), async {
        while reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed)
            < 2
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn revocation_while_delivery_is_blocked_suppresses_first_and_later_page_candidates() {
    let (state, reads) = blocked_delivery_fixture(false);
    let response = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response();
    wait_for_blocked_delivery(&reads).await;
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .remove(&Uuid::from_u128(1));
    let mut body = response.into_body().into_data_stream();
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::AccessRecheck
    );
    // A still-authorized event on another topic is the deterministic fence:
    // no protected candidate, including the first blocked one, may precede it.
    let sentinel = next_notification(&mut body).await;
    assert_eq!(sentinel.kind, ChangeKind::Material);
    assert_eq!(sentinel.topic_id, Some(Uuid::from_u128(101)));
    assert_eq!(
        ChaChaCursorToken::new([7; 32])
            .decode(&sentinel.cursor)
            .unwrap(),
        LedgerPosition(4)
    );
}

#[tokio::test]
async fn share_stop_while_delivery_is_blocked_suppresses_first_and_later_page_candidates() {
    use ideapot_application::{ItemShared, ShareStopped, SharedItem};

    let (state, reads) = blocked_delivery_fixture(true);
    {
        let mut topics = reads.topics.lock();
        let snapshot = topics.get_mut(&Uuid::from_u128(100)).unwrap();
        for position in 1..=3 {
            let mut grant = material(position, true).recorded;
            grant.event = DomainEvent::ItemShared(ItemShared {
                schema_version: 1,
                share_id: Uuid::from_u128(1000 + u128::from(position)),
                topic_id: Uuid::from_u128(100),
                sharer: Uuid::from_u128(2),
                recipients: vec![Uuid::from_u128(1)],
                item: SharedItem::Material {
                    material_id: Uuid::from_u128(position.into()),
                },
            });
            grant.header.payload = canonicalize(&grant.event);
            snapshot.events.push(grant);
        }
    }
    let response = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response();
    wait_for_blocked_delivery(&reads).await;
    {
        let mut topics = reads.topics.lock();
        let snapshot = topics.get_mut(&Uuid::from_u128(100)).unwrap();
        for position in 1..=3 {
            let mut stop = material(position, true).recorded;
            stop.event = DomainEvent::ShareStopped(ShareStopped {
                schema_version: 1,
                share_id: Uuid::from_u128(1000 + u128::from(position)),
                topic_id: Uuid::from_u128(100),
                stopped_by: Uuid::from_u128(2),
            });
            stop.header.payload = canonicalize(&stop.event);
            snapshot.events.push(stop);
        }
    }
    let mut body = response.into_body().into_data_stream();
    assert_eq!(
        next_notification(&mut body).await.kind,
        ChangeKind::AccessRecheck
    );
    let sentinel = next_notification(&mut body).await;
    assert_eq!(sentinel.kind, ChangeKind::Material);
    assert_eq!(sentinel.topic_id, Some(Uuid::from_u128(101)));
    assert_eq!(
        ChaChaCursorToken::new([7; 32])
            .decode(&sentinel.cursor)
            .unwrap(),
        LedgerPosition(4)
    );
}

#[tokio::test]
async fn reserve_distinguishes_deadline_timeout_from_closed_consumer() {
    let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(1);
    tx.reserve().await.unwrap().send(Ok(Event::default()));
    assert_eq!(
        reserve_within(&tx, Duration::from_millis(10)).await.err(),
        Some(Backpressure::Timeout)
    );
    drop(rx);
    assert_eq!(
        reserve_within(&tx, Duration::from_millis(10)).await.err(),
        Some(Backpressure::Closed)
    );
}

/// Session gate that flips on demand: the delivery task must observe the
/// flip and close the connection.
struct FlippingGate(Arc<std::sync::atomic::AtomicBool>);

#[async_trait::async_trait]
impl SessionLifetimePort for FlippingGate {
    async fn session_active(&self, _token: &str) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn gated_fixture(
    events: Vec<SequencedEvent>,
    head: u64,
    active: Arc<std::sync::atomic::AtomicBool>,
) -> (Arc<SseState>, Arc<ScriptedRealtimeEventReader>) {
    let reads = Arc::new(NotificationReads::default());
    reads.topics.lock().insert(
        Uuid::from_u128(100),
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: Uuid::from_u128(100),
                    members: [Uuid::from_u128(1), Uuid::from_u128(2)].into(),
                    related: Default::default(),
                    version: 1,
                },
                authorization_position: LedgerPosition(head),
            },
            events: events.iter().map(|event| event.recorded.clone()).collect(),
            handles: Default::default(),
            artifact_streams: Default::default(),
        },
    );
    let reader = Arc::new(ScriptedRealtimeEventReader::new(events, head));
    let state = Arc::new(
        SseState::new(
            Arc::new(SseHub::new(1)),
            reader.clone(),
            Arc::new(DevStubIdentity::new(&Uuid::from_u128(1).to_string())),
            reads,
            Arc::new(ChaChaCursorToken::new([7; 32])),
        )
        .with_reconcile_interval(Duration::from_millis(1))
        .with_session_lifetime(Arc::new(FlippingGate(active))),
    );
    (state, reader)
}

fn session_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::COOKIE,
        HeaderValue::from_static("ip_session=opaque-token"),
    );
    headers
}

#[tokio::test]
async fn revoked_session_closes_the_open_connection_and_stops_notifications() {
    let active = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (state, reader) = gated_fixture(vec![material(1, false)], 0, Arc::clone(&active));
    let mut body = subscribe(Extension(state), session_headers())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(next_notification(&mut body).await.kind, ChangeKind::Resync);
    // Revoke first; only then publish a new visible event. The delivery
    // task re-validates the session at the top of every loop turn, so the
    // material notification must never reach the revoked session.
    active.store(false, std::sync::atomic::Ordering::SeqCst);
    reader.set_watermark(1);
    assert!(
        matches!(
            tokio::time::timeout(Duration::from_secs(1), body.next()).await,
            Ok(None)
        ),
        "revoked session connection must end"
    );
}

#[tokio::test]
async fn expired_session_token_and_missing_cookie_are_refused_at_subscribe() {
    let active = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (state, _) = gated_fixture(Vec::new(), 0, active);
    assert_eq!(
        subscribe(Extension(state.clone()), session_headers())
            .await
            .err(),
        Some(StatusCode::UNAUTHORIZED)
    );
    let active = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (state, _) = gated_fixture(Vec::new(), 0, active);
    assert_eq!(
        subscribe(Extension(state), HeaderMap::new()).await.err(),
        Some(StatusCode::UNAUTHORIZED)
    );
}

const SESSION: u128 = 400;
const REQUEST: u128 = 500;

fn session_event(position: u64, event: ideapot_application::AiSessionEvent) -> SequencedEvent {
    let mut sequenced = material(position, false);
    sequenced.stream_version = position;
    sequenced.recorded.header.stream_id = Uuid::from_u128(SESSION);
    sequenced.recorded.event = DomainEvent::AiSession(event);
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

/// One request sent from principal 2's private session to principal 1, with its
/// debit and exhaustion, followed by a public material as an ordering fence.
fn request_page() -> Vec<SequencedEvent> {
    use ideapot_application::AiSessionEvent as E;
    let reference = ContentRef {
        content_id: Uuid::from_u128(901),
        version: 1,
    };
    vec![
        session_event(
            1,
            E::ExpertRequestRecorded {
                session_id: Uuid::from_u128(SESSION),
                owner_id: Uuid::from_u128(2),
                request_id: Uuid::from_u128(REQUEST),
                topic_id: Uuid::from_u128(100),
                recipient_id: Uuid::from_u128(1),
                question: reference.clone(),
                reason: reference,
                scope: ideapot_application::ExpertRequestScope::Recipient,
                context_topic_version: 1,
                source_turn_id: Uuid::from_u128(701),
            },
        ),
        session_event(
            2,
            E::ExpertRequestDispatched {
                session_id: Uuid::from_u128(SESSION),
                request_id: Uuid::from_u128(REQUEST),
            },
        ),
        session_event(
            3,
            E::QuestionBudgetDebited {
                session_id: Uuid::from_u128(SESSION),
                used: 4,
            },
        ),
        session_event(
            4,
            E::QuestionBudgetExhausted {
                session_id: Uuid::from_u128(SESSION),
            },
        ),
        material(5, false),
    ]
}

/// Principal 1 is the related recipient of the request in `request_page`.
fn expert_fixture() -> (Arc<SseState>, Arc<NotificationReads>) {
    let (state, _, reads) = fixture(request_page(), 5);
    let reference = ContentRef {
        content_id: Uuid::from_u128(902),
        version: 1,
    };
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .related
        .insert(Uuid::from_u128(1));
    reads.sessions.lock().insert(
        Uuid::from_u128(SESSION),
        (
            ideapot_application::AiSessionState {
                session_id: Uuid::from_u128(SESSION),
                topic_id: Uuid::from_u128(100),
                owner_id: Uuid::from_u128(2),
                title: reference.clone(),
                purpose: reference,
                question_limit: 4,
                questions_used: 4,
                exhausted: true,
                resumed: false,
            },
            4,
        ),
    );
    reads.expert_recipients.lock().insert(
        (Uuid::from_u128(SESSION), Uuid::from_u128(REQUEST)),
        Uuid::from_u128(1),
    );
    (state, reads)
}

/// The notification frame carries exactly these keys and nothing else.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactNotification {
    schema_version: u16,
    kind: ChangeKind,
    topic_id: Option<Uuid>,
    cursor: String,
}

async fn next_exact_notification(body: &mut axum::body::BodyDataStream) -> ExactNotification {
    let bytes = tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    let data = text
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .unwrap();
    serde_json::from_str(data).unwrap()
}

fn decoded(notification: &ExactNotification) -> LedgerPosition {
    ChaChaCursorToken::new([7; 32])
        .decode(&notification.cursor)
        .unwrap()
}

#[tokio::test]
async fn expert_request_dispatch_replays_only_to_the_current_recipient() {
    let (state, _) = expert_fixture();
    let mut body = subscribe(Extension(state), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let recheck = next_exact_notification(&mut body).await;
    assert_eq!(
        (recheck.kind, recheck.topic_id),
        (ChangeKind::AccessRecheck, None)
    );
    // Recorded, debit and exhaustion are not the recipient's to hear about;
    // only the dispatch is, and it names the topic but nothing else.
    let request = next_exact_notification(&mut body).await;
    assert_eq!(request.kind, ChangeKind::ExpertRequest);
    assert_eq!(request.topic_id, Some(Uuid::from_u128(100)));
    assert_eq!(request.schema_version, 1);
    assert_eq!(decoded(&request), LedgerPosition(2));
    let fence = next_exact_notification(&mut body).await;
    assert_eq!(fence.kind, ChangeKind::Material);
    assert_eq!(decoded(&fence), LedgerPosition(5));
}

#[tokio::test]
async fn revoked_recipient_replay_gets_no_expert_request() {
    for revocation in ["no longer related", "requester removed"] {
        let (state, reads) = expert_fixture();
        {
            let mut topics = reads.topics.lock();
            let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
            match revocation {
                "no longer related" => {
                    facts.related.remove(&Uuid::from_u128(1));
                }
                _ => {
                    facts.members.remove(&Uuid::from_u128(2));
                }
            }
        }
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        assert_eq!(
            next_exact_notification(&mut body).await.kind,
            ChangeKind::AccessRecheck,
            "{revocation}"
        );
        // The very next frame is the later public material: the dispatch at
        // position 2 was judged on current facts and skipped.
        let next = next_exact_notification(&mut body).await;
        assert_eq!(next.kind, ChangeKind::Material, "{revocation}");
        assert_eq!(decoded(&next), LedgerPosition(5), "{revocation}");
    }
}

const RESPONDER: u128 = 3;

/// The responder (principal 3) answered principal 2's request in topic 100.
fn answer_event(position: u64) -> SequencedEvent {
    let mut sequenced = material(position, false);
    sequenced.recorded.header.stream_id = Uuid::from_u128(REQUEST);
    sequenced.recorded.event = DomainEvent::ExpertExchange(
        ideapot_application::ExpertExchangeEvent::ExpertAnswerRecorded {
            request_id: Uuid::from_u128(REQUEST),
            topic_id: Uuid::from_u128(100),
            requester_id: Uuid::from_u128(2),
            responder_id: Uuid::from_u128(RESPONDER),
            answer: ContentRef {
                content_id: Uuid::from_u128(903),
                version: 1,
            },
            context_topic_version: 1,
        },
    );
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

/// Members 1, 2 and the related responder 3, subscribed as `viewer`.
fn exchange_fixture(
    events: Vec<SequencedEvent>,
    head: u64,
    viewer: u128,
) -> (Arc<SseState>, Arc<NotificationReads>) {
    let (state, _, reads) = fixture_as(events, head, viewer);
    {
        let mut topics = reads.topics.lock();
        let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
        facts.members.insert(Uuid::from_u128(RESPONDER));
        facts.related.insert(Uuid::from_u128(RESPONDER));
    }
    (state, reads)
}

#[tokio::test]
async fn expert_answer_replays_only_to_requester_and_responder() {
    for viewer in [2, RESPONDER, 1] {
        let (state, _) = exchange_fixture(vec![answer_event(1), material(2, false)], 2, viewer);
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None)
        );
        if viewer != 1 {
            // A party hears one content-free change naming only the topic.
            let answer = next_exact_notification(&mut body).await;
            assert_eq!(answer.kind, ChangeKind::ExpertRequest, "{viewer}");
            assert_eq!(answer.topic_id, Some(Uuid::from_u128(100)), "{viewer}");
            assert_eq!(answer.schema_version, 1);
            assert_eq!(decoded(&answer), LedgerPosition(1));
        }
        // The other member's very next frame is the later public material.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(fence.kind, ChangeKind::Material, "{viewer}");
        assert_eq!(decoded(&fence), LedgerPosition(2), "{viewer}");
    }
}

#[tokio::test]
async fn removed_responder_answer_replay_gets_no_expert_request() {
    for removed in [false, true] {
        let mut removal = material(2, false);
        removal.recorded.event =
            DomainEvent::TopicMemberRemoved(ideapot_application::TopicMemberRemoved {
                schema_version: 1,
                topic_id: Uuid::from_u128(100),
                member_id: Uuid::from_u128(RESPONDER),
            });
        removal.recorded.header.payload = canonicalize(&removal.recorded.event);
        let mut sentinel = material(3, false);
        if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
            material.topic_id = Uuid::from_u128(101);
        }
        sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
        let (state, reads) = exchange_fixture(vec![answer_event(1), removal, sentinel], 3, 2);
        {
            let mut topics = reads.topics.lock();
            if removed {
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.remove(&Uuid::from_u128(RESPONDER));
                facts.related.remove(&Uuid::from_u128(RESPONDER));
            }
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
        }
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        assert_eq!(
            next_exact_notification(&mut body).await.kind,
            ChangeKind::AccessRecheck
        );
        if !removed {
            let answer = next_exact_notification(&mut body).await;
            assert_eq!(answer.kind, ChangeKind::ExpertRequest);
            assert_eq!(decoded(&answer), LedgerPosition(1));
        }
        // Judged on current facts: after the removal the answer is skipped and
        // the requester hears only the ordinary topic change.
        let topic = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&topic), topic.kind, topic.topic_id),
            (
                LedgerPosition(2),
                ChangeKind::Topic,
                Some(Uuid::from_u128(100))
            ),
            "removed: {removed}"
        );
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(3),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "removed: {removed}"
        );
    }
}

/// A personal notification event (settings or read marks) on `person`'s own
/// stream.
fn personal_event(position: u64, person: u128, marks: bool) -> SequencedEvent {
    use ideapot_application::{AttentionItemKey, NotificationDelivery, NotificationEvent};
    let person_id = Uuid::from_u128(person);
    let mut sequenced = material(position, false);
    sequenced.recorded.header.stream_id =
        ideapot_application::notification_preferences_stream_id(person_id);
    sequenced.recorded.event = DomainEvent::Notification(if marks {
        NotificationEvent::AttentionItemsMarkedRead {
            person_id,
            item_keys: vec![AttentionItemKey([7; 32])],
        }
    } else {
        NotificationEvent::NotificationDeliverySet {
            person_id,
            expert_requests: NotificationDelivery::DailySummary,
            changes_affecting_me: NotificationDelivery::Immediate,
        }
    });
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

#[tokio::test]
async fn personal_notification_events_never_notify() {
    // The two personal events belong to members 1 and 2 on their own streams;
    // neither member hears of either, and the very next frame after the access recheck is the later material
    // of another topic.
    for viewer in [1, 2] {
        let mut sentinel = material(3, false);
        if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
            material.topic_id = Uuid::from_u128(101);
        }
        sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
        let events = vec![
            personal_event(1, 1, false),
            personal_event(2, 2, true),
            sentinel,
        ];
        let (state, _, reads) = fixture_as(events, 3, viewer);
        {
            let mut topics = reads.topics.lock();
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
        }
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None)
        );
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(3),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}

/// Principal 2's breadth and depth check on its private session in topic 100:
/// the three events of the one commit, then a public material of topic 101 as
/// the ordering fence.
fn breadth_depth_check_page() -> Vec<SequencedEvent> {
    use ideapot_application::AiSessionEvent as E;
    let request = ContentRef {
        content_id: Uuid::from_u128(904),
        version: 1,
    };
    let result = ContentRef {
        content_id: Uuid::from_u128(905),
        version: 1,
    };
    let mut sentinel = material(4, false);
    if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
        material.topic_id = Uuid::from_u128(101);
    }
    sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
    vec![
        session_event(
            1,
            E::QuestionAnswered {
                session_id: Uuid::from_u128(SESSION),
                owner_id: Uuid::from_u128(2),
                question: request.clone(),
                answer: result.clone(),
            },
        ),
        session_event(
            2,
            E::EvidenceUsed {
                output_id: result,
                purpose: ideapot_application::BREADTH_DEPTH_CHECK_PURPOSE.to_owned(),
                recipient_id: Uuid::from_u128(2),
                model_id: "test-model".into(),
                assembly_version: ideapot_application::BREADTH_DEPTH_ASSEMBLY_VERSION.to_owned(),
                used_content: vec![request],
                used_event_ids: vec![Uuid::from_u128(1)],
                authorization_position: 1,
                excluded_count: 0,
                excluded_reason: String::new(),
                facilitation_mode: None,
            },
        ),
        session_event(
            3,
            E::QuestionBudgetDebited {
                session_id: Uuid::from_u128(SESSION),
                used: 1,
            },
        ),
        sentinel,
    ]
}

#[tokio::test]
async fn breadth_depth_check_replays_only_to_owner() {
    // Principal 1 is a related member of topic 100 — exactly whose perspective
    // a check weighs — and still hears nothing of it.
    for viewer in [2, 1] {
        let (state, _, reads) = fixture_as(breadth_depth_check_page(), 4, viewer);
        let reference = ContentRef {
            content_id: Uuid::from_u128(906),
            version: 1,
        };
        {
            let mut topics = reads.topics.lock();
            topics
                .get_mut(&Uuid::from_u128(100))
                .unwrap()
                .access
                .facts
                .related
                .insert(Uuid::from_u128(1));
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
        }
        reads.sessions.lock().insert(
            Uuid::from_u128(SESSION),
            (
                ideapot_application::AiSessionState {
                    session_id: Uuid::from_u128(SESSION),
                    topic_id: Uuid::from_u128(100),
                    owner_id: Uuid::from_u128(2),
                    title: reference.clone(),
                    purpose: reference,
                    question_limit: 4,
                    questions_used: 1,
                    exhausted: false,
                    resumed: false,
                },
                3,
            ),
        );
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None),
            "viewer {viewer}"
        );
        if viewer == 2 {
            // The owner hears each event of the commit as a content-free
            // `ai_session` change naming only the topic.
            for position in 1..=3 {
                let change = next_exact_notification(&mut body).await;
                assert_eq!(
                    (decoded(&change), change.kind, change.topic_id),
                    (
                        LedgerPosition(position),
                        ChangeKind::AiSession,
                        Some(Uuid::from_u128(100))
                    )
                );
                assert_eq!(change.schema_version, 1);
            }
        }
        // The other member's very next frame is the other topic's material.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(4),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}

/// Principal 2's wording clarification on its private session in topic 100:
/// the four events of the one commit (its last question, so the session is
/// exhausted), then a public material of topic 101 as the ordering fence.
fn wording_clarification_page() -> Vec<SequencedEvent> {
    use ideapot_application::AiSessionEvent as E;
    let request = ContentRef {
        content_id: Uuid::from_u128(907),
        version: 1,
    };
    let result = ContentRef {
        content_id: Uuid::from_u128(908),
        version: 1,
    };
    let wording = ContentRef {
        content_id: Uuid::from_u128(909),
        version: 1,
    };
    vec![
        session_event(
            1,
            E::QuestionAnswered {
                session_id: Uuid::from_u128(SESSION),
                owner_id: Uuid::from_u128(2),
                question: request,
                answer: result.clone(),
            },
        ),
        session_event(
            2,
            E::EvidenceUsed {
                output_id: result,
                purpose: ideapot_application::WORDING_CLARIFICATION_PURPOSE.to_owned(),
                recipient_id: Uuid::from_u128(2),
                model_id: "test-model".into(),
                assembly_version: ideapot_application::WORDING_CLARIFICATION_ASSEMBLY_VERSION
                    .to_owned(),
                used_content: vec![wording],
                used_event_ids: vec![Uuid::from_u128(1)],
                authorization_position: 1,
                excluded_count: 0,
                excluded_reason: "none".into(),
                facilitation_mode: None,
            },
        ),
        session_event(
            3,
            E::QuestionBudgetDebited {
                session_id: Uuid::from_u128(SESSION),
                used: 4,
            },
        ),
        session_event(
            4,
            E::QuestionBudgetExhausted {
                session_id: Uuid::from_u128(SESSION),
            },
        ),
        other_topic_sentinel(5),
    ]
}

#[tokio::test]
async fn wording_clarification_replays_only_to_owner() {
    // Topic 100: the owner 2 and member 1 are related — exactly who states on
    // the clarified wording — and member 3 is not; all three belong to topic
    // 101, whose public material is the fence. Only the owner hears of it.
    for viewer in [2, 1, 3] {
        let (state, _, reads) = fixture_as(wording_clarification_page(), 5, viewer);
        let reference = ContentRef {
            content_id: Uuid::from_u128(910),
            version: 1,
        };
        {
            let mut topics = reads.topics.lock();
            let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
            facts.members.insert(Uuid::from_u128(3));
            facts.related.insert(Uuid::from_u128(1));
            facts.related.insert(Uuid::from_u128(2));
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
        }
        reads.sessions.lock().insert(
            Uuid::from_u128(SESSION),
            (
                ideapot_application::AiSessionState {
                    session_id: Uuid::from_u128(SESSION),
                    topic_id: Uuid::from_u128(100),
                    owner_id: Uuid::from_u128(2),
                    title: reference.clone(),
                    purpose: reference,
                    question_limit: 4,
                    questions_used: 4,
                    exhausted: true,
                    resumed: false,
                },
                4,
            ),
        );
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None),
            "viewer {viewer}"
        );
        if viewer == 2 {
            // The owner hears each event of the commit as a content-free
            // `ai_session` change naming only the topic.
            for position in 1..=4 {
                let change = next_exact_notification(&mut body).await;
                assert_eq!(
                    (decoded(&change), change.kind, change.topic_id),
                    (
                        LedgerPosition(position),
                        ChangeKind::AiSession,
                        Some(Uuid::from_u128(100))
                    )
                );
                assert_eq!(change.schema_version, 1);
            }
        }
        // Every other member's very next frame is the other topic's material:
        // no `ai_session`, `agreement` or other frame reveals the suggestion.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(5),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}

/// Principal 2 adopts proposals of its check as private key questions on its
/// private session in topic 100, then a public material of topic 101 is the
/// ordering fence.
fn key_questions_adopted_page() -> Vec<SequencedEvent> {
    use ideapot_application::{AdoptedKeyQuestion, AiSessionEvent as E};
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let mut sentinel = material(2, false);
    if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
        material.topic_id = Uuid::from_u128(101);
    }
    sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
    vec![
        session_event(
            1,
            E::KeyQuestionsAdopted {
                session_id: Uuid::from_u128(SESSION),
                owner_id: Uuid::from_u128(2),
                set_id: Uuid::from_u128(910),
                source: reference(905),
                topic_version: 1,
                questions: vec![AdoptedKeyQuestion {
                    question_id: Uuid::from_u128(911),
                    proposal: 1,
                    question: reference(912),
                    edited: true,
                    misunderstandings: vec![reference(913)],
                }],
            },
        ),
        sentinel,
    ]
}

#[tokio::test]
async fn key_questions_adopted_replays_only_to_owner() {
    // Principal 1 is a related member of topic 100 and still hears nothing:
    // neither that a set exists nor when it was adopted.
    for viewer in [2, 1] {
        let (state, _, reads) = fixture_as(key_questions_adopted_page(), 2, viewer);
        let reference = ContentRef {
            content_id: Uuid::from_u128(906),
            version: 1,
        };
        {
            let mut topics = reads.topics.lock();
            topics
                .get_mut(&Uuid::from_u128(100))
                .unwrap()
                .access
                .facts
                .related
                .insert(Uuid::from_u128(1));
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
        }
        reads.sessions.lock().insert(
            Uuid::from_u128(SESSION),
            (
                ideapot_application::AiSessionState {
                    session_id: Uuid::from_u128(SESSION),
                    topic_id: Uuid::from_u128(100),
                    owner_id: Uuid::from_u128(2),
                    title: reference.clone(),
                    purpose: reference,
                    question_limit: 4,
                    questions_used: 4,
                    exhausted: true,
                    resumed: false,
                },
                1,
            ),
        );
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None),
            "viewer {viewer}"
        );
        if viewer == 2 {
            // The owner hears the adoption as a content-free `ai_session`
            // change naming only the topic, even with the question limit spent.
            let change = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&change), change.kind, change.topic_id),
                (
                    LedgerPosition(1),
                    ChangeKind::AiSession,
                    Some(Uuid::from_u128(100))
                )
            );
            assert_eq!(change.schema_version, 1);
        }
        // The other member's very next frame is the other topic's material.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(2),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}

/// Principal 2 officialized topic 100's decision that related members 1 and 2
/// agreed to, on the topic's official stream.
fn officialized_event(position: u64) -> SequencedEvent {
    use ideapot_application::{DecisionOfficialized, OfficialAgreement};
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let mut sequenced = material(position, false);
    sequenced.recorded.header.stream_id = ideapot_application::official_stream_id(topic);
    sequenced.recorded.event = DomainEvent::DecisionOfficialized(DecisionOfficialized {
        schema_version: 1,
        official_version: 1,
        decision_id: ideapot_application::agreement::decision_stream_id(topic),
        topic_id: topic,
        wording_version: 1,
        topic_version: 1,
        wording: reference(920),
        conditions: Some(reference(921)),
        uncertainty: None,
        agreements: vec![
            OfficialAgreement {
                member: Uuid::from_u128(1),
                statement_id: Uuid::from_u128(930),
            },
            OfficialAgreement {
                member: Uuid::from_u128(2),
                statement_id: Uuid::from_u128(931),
            },
        ],
        officialized_by: Uuid::from_u128(2),
    });
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

/// A public material of topic 101: the ordering fence after the candidates.
fn other_topic_sentinel(position: u64) -> SequencedEvent {
    let mut sentinel = material(position, false);
    if let DomainEvent::MaterialRegistered(material) = &mut sentinel.recorded.event {
        material.topic_id = Uuid::from_u128(101);
    }
    sentinel.recorded.header.payload = canonicalize(&sentinel.recorded.event);
    sentinel
}

#[tokio::test]
async fn officialization_replays_agreement_to_current_members_only() {
    // Topic 100: related members 1 and 2, non-related member 3. Principal 4
    // belongs only to topic 101, whose public material is the fence.
    for viewer in [1, 2, 3, 4] {
        let (state, _, reads) = fixture_as(
            vec![officialized_event(1), other_topic_sentinel(2)],
            2,
            viewer,
        );
        {
            let mut topics = reads.topics.lock();
            let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
            facts.members.insert(Uuid::from_u128(3));
            facts
                .related
                .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            other.access.facts.members.insert(Uuid::from_u128(4));
            topics.insert(Uuid::from_u128(101), other);
        }
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None),
            "viewer {viewer}"
        );
        if viewer != 4 {
            // Every current member, related or not, hears one content-free
            // existing `agreement` change naming only the topic.
            let agreement = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&agreement), agreement.kind, agreement.topic_id),
                (
                    LedgerPosition(1),
                    ChangeKind::Agreement,
                    Some(Uuid::from_u128(100))
                ),
                "viewer {viewer}"
            );
            assert_eq!(agreement.schema_version, 1);
        }
        // The outsider's very next frame is the other topic's material.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(2),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }

    // Member 1 agreed and was then removed: the same replay is judged on the
    // current facts, so the officialization is skipped for them and only the
    // identifier-free recheck of their removal precedes the fence.
    for viewer in [1, 2] {
        let mut removal = material(2, false);
        removal.recorded.event =
            DomainEvent::TopicMemberRemoved(ideapot_application::TopicMemberRemoved {
                schema_version: 1,
                topic_id: Uuid::from_u128(100),
                member_id: Uuid::from_u128(1),
            });
        removal.recorded.header.payload = canonicalize(&removal.recorded.event);
        let (state, _, reads) = fixture_as(
            vec![officialized_event(1), removal, other_topic_sentinel(3)],
            3,
            viewer,
        );
        {
            let mut topics = reads.topics.lock();
            let mut other = topics[&Uuid::from_u128(100)].clone();
            other.access.facts.topic_id = Uuid::from_u128(101);
            topics.insert(Uuid::from_u128(101), other);
            let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
            facts.members.remove(&Uuid::from_u128(1));
            facts.related.insert(Uuid::from_u128(2));
        }
        let mut body = subscribe(Extension(state), resume(0))
            .await
            .unwrap()
            .into_response()
            .into_body()
            .into_data_stream();
        let recheck = next_exact_notification(&mut body).await;
        assert_eq!(
            (recheck.kind, recheck.topic_id),
            (ChangeKind::AccessRecheck, None),
            "viewer {viewer}"
        );
        if viewer == 2 {
            let agreement = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&agreement), agreement.kind, agreement.topic_id),
                (
                    LedgerPosition(1),
                    ChangeKind::Agreement,
                    Some(Uuid::from_u128(100))
                )
            );
        }
        let removed = next_exact_notification(&mut body).await;
        let expected = if viewer == 1 {
            (LedgerPosition(2), ChangeKind::AccessRecheck, None)
        } else {
            (
                LedgerPosition(2),
                ChangeKind::Topic,
                Some(Uuid::from_u128(100)),
            )
        };
        assert_eq!(
            (decoded(&removed), removed.kind, removed.topic_id),
            expected,
            "viewer {viewer}"
        );
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(3),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}

fn execution_event(position: u64) -> SequencedEvent {
    let mut sequenced = material(position, false);
    sequenced.recorded.header.stream_id =
        ideapot_application::execution_stream_id(Uuid::from_u128(100));
    sequenced.recorded.event = DomainEvent::Execution(
        ideapot_application::ExecutionEvent::ExecutionProgressRecorded(
            ideapot_application::ExecutionProgressRecorded {
                execution_id: Uuid::from_u128(531),
                topic_id: Uuid::from_u128(100),
                recorded_by: Uuid::from_u128(2),
                note: ContentRef {
                    content_id: Uuid::from_u128(532),
                    version: 1,
                },
            },
        ),
    );
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

#[tokio::test]
async fn execution_replays_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2] {
            let (state, _, reads) =
                fixture_as(vec![execution_event(1), other_topic_sentinel(2)], 2, viewer);
            {
                let mut topics = reads.topics.lock();
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    topics
                        .get_mut(&Uuid::from_u128(100))
                        .unwrap()
                        .access
                        .facts
                        .members
                        .remove(&Uuid::from_u128(1));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !removed || viewer == 2 {
                let change = next_exact_notification(&mut body).await;
                assert_eq!(
                    (decoded(&change), change.kind, change.topic_id),
                    (
                        LedgerPosition(1),
                        ChangeKind::Execution,
                        Some(Uuid::from_u128(100))
                    ),
                );
                assert_eq!(change.schema_version, 1);
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(2),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
            );
        }
    }
}

/// Topic 100's context advanced because a decision premise changed; the
/// carrier names only the decision target and the source review event.
fn premise_change_event(position: u64) -> SequencedEvent {
    use ideapot_application::{ChangeCause, ChangeCauseKind, ChangeTarget, TopicContextAdvanced};
    let topic = Uuid::from_u128(100);
    let mut sequenced = material(position, false);
    sequenced.recorded.header.stream_id = topic;
    sequenced.recorded.header.causation_id = Uuid::from_u128(540);
    sequenced.recorded.event = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: topic,
        material_id: None,
        material_version: None,
        cause: Some(ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: ChangeTarget::Decision {
                id: ideapot_application::agreement::decision_stream_id(topic),
            },
            event_id: Uuid::from_u128(540),
        }),
        advanced_by: Uuid::from_u128(2),
    });
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

#[tokio::test]
async fn premise_change_replays_topic_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2] {
            let (state, _, reads) = fixture_as(
                vec![premise_change_event(1), other_topic_sentinel(2)],
                2,
                viewer,
            );
            {
                let mut topics = reads.topics.lock();
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                topics.insert(Uuid::from_u128(101), other);
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.related.insert(Uuid::from_u128(2));
                if removed {
                    facts.members.remove(&Uuid::from_u128(1));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !removed || viewer == 2 {
                // A content-free existing `topic` change naming only the topic,
                // for related and non-related current members alike.
                let change = next_exact_notification(&mut body).await;
                assert_eq!(
                    (decoded(&change), change.kind, change.topic_id),
                    (
                        LedgerPosition(1),
                        ChangeKind::Topic,
                        Some(Uuid::from_u128(100))
                    ),
                    "viewer {viewer}, removed {removed}"
                );
                assert_eq!(change.schema_version, 1);
            }
            // A removed member's very next frame is the other topic's material.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(2),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

/// Topic 100's reconsideration lifecycle on its official stream: opened by a
/// material revision, one "no change needed" confirmation and the closing
/// confirmation's closure, each naming only the topic.
fn reconsideration_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        ChangeCause, ChangeCauseKind, ChangeTarget, NoChangeConfirmation, NoChangeConfirmed,
        ReconsiderationClosed, ReconsiderationEvent, ReconsiderationOpened,
    };
    let topic = Uuid::from_u128(100);
    let reason = ContentRef {
        content_id: Uuid::from_u128(950),
        version: 1,
    };
    let events = [
        ReconsiderationEvent::ReconsiderationOpened(ReconsiderationOpened {
            reconsideration: 1,
            topic_id: topic,
            decision_id: ideapot_application::agreement::decision_stream_id(topic),
            official_version: 1,
            official_event_id: Uuid::from_u128(951),
            agreed_topic_version: 1,
            topic_version: 2,
            causes: vec![ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material {
                    id: Uuid::from_u128(952),
                },
                event_id: Uuid::from_u128(953),
            }],
        }),
        ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
            reconsideration: 1,
            topic_id: topic,
            topic_version: 2,
            member: Uuid::from_u128(1),
            reason: reason.clone(),
        }),
        ReconsiderationEvent::ReconsiderationClosed(ReconsiderationClosed {
            reconsideration: 1,
            topic_id: topic,
            topic_version: 2,
            confirmations: vec![
                NoChangeConfirmation {
                    member: Uuid::from_u128(1),
                    confirmation_id: Uuid::from_u128(2),
                },
                NoChangeConfirmation {
                    member: Uuid::from_u128(2),
                    confirmation_id: Uuid::from_u128(3),
                },
            ],
        }),
    ];
    events
        .into_iter()
        .zip(1u64..)
        .map(|(event, position)| {
            let mut sequenced = material(position, false);
            sequenced.stream_version = position;
            sequenced.recorded.header.stream_id = ideapot_application::official_stream_id(topic);
            sequenced.recorded.event = DomainEvent::Reconsideration(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect()
}

#[tokio::test]
async fn reconsideration_replays_agreement_to_current_members_only() {
    // Topic 100: related members 1 and 2 and non-related member 3; principal
    // 4 belongs only to topic 101, whose public material is the fence. Member
    // 1 is removed in the second pass: the same replay is judged on the
    // current facts, so they hear none of it.
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = reconsideration_page();
            page.push(other_topic_sentinel(4));
            let (state, _, reads) = fixture_as(page, 4, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                    facts.members.remove(&Uuid::from_u128(1));
                    facts.related.remove(&Uuid::from_u128(1));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None),
                "viewer {viewer}, removed {removed}"
            );
            if !matches!((viewer, removed), (4, _) | (1, true)) {
                // Every current member, related or not, hears one content-free
                // existing `agreement` change per event, naming only the topic.
                for position in 1..=3 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Agreement,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // Outsiders' and removed members' very next frame is the fence.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

/// Topic 100's opening batch under story 5.9: a material revision advances
/// the topic with its cause, opens reconsideration 1 of official version 1 on
/// the official stream and requests a judgment on executions 1 (halted) and 2
/// (judgment needed) on the execution stream. The revision's own material
/// event is covered by the material tests; each carrier here names only the
/// topic in its notification.
fn execution_freeze_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        ChangeCause, ChangeCauseKind, ChangeTarget, ExecutionEvent, ExecutionJudgmentRequested,
        JudgmentRequestEffect, ReconsiderationEvent, ReconsiderationOpened, TopicContextAdvanced,
    };
    let topic = Uuid::from_u128(100);
    let cause = ChangeCause {
        kind: ChangeCauseKind::MaterialRevised,
        target: ChangeTarget::Material {
            id: Uuid::from_u128(960),
        },
        event_id: Uuid::from_u128(961),
    };
    let request = |execution: u128, effect| {
        (
            ideapot_application::execution_stream_id(topic),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(execution),
                    topic_id: topic,
                    topic_version: 2,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect,
                },
            )),
        )
    };
    let events = [
        (
            topic,
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: Some(Uuid::from_u128(960)),
                material_version: Some(2),
                cause: Some(cause.clone()),
                advanced_by: Uuid::from_u128(3),
            }),
        ),
        (
            ideapot_application::official_stream_id(topic),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: ideapot_application::agreement::decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(962),
                    agreed_topic_version: 1,
                    topic_version: 2,
                    causes: vec![cause],
                },
            )),
        ),
        request(963, JudgmentRequestEffect::Halted),
        request(964, JudgmentRequestEffect::JudgmentNeeded),
    ];
    let mut stream_versions = std::collections::BTreeMap::<Uuid, u64>::new();
    events
        .into_iter()
        .zip(1u64..)
        .map(|((stream_id, event), position)| {
            let mut sequenced = material(position, false);
            let version = stream_versions.entry(stream_id).or_default();
            *version += 1;
            sequenced.stream_version = *version;
            sequenced.recorded.header.stream_id = stream_id;
            sequenced.recorded.header.causation_id = Uuid::from_u128(961);
            sequenced.recorded.event = event;
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect()
}

#[tokio::test]
async fn execution_freeze_replays_to_current_members_only() {
    // Topic 100: related members 1 and 2 (the judges) and non-related member
    // 3 who caused it; principal 4 belongs only to topic 101, whose public
    // material is the fence. Member 1 is removed in the second pass: the same
    // replay is judged on the current facts, so they hear none of it.
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = execution_freeze_page();
            page.push(other_topic_sentinel(5));
            let (state, _, reads) = fixture_as(page, 5, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                    facts.members.remove(&Uuid::from_u128(1));
                    facts.related.remove(&Uuid::from_u128(1));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None),
                "viewer {viewer}, removed {removed}"
            );
            if !matches!((viewer, removed), (4, _) | (1, true)) {
                // Every current member, judge or not, hears the opening batch
                // as the existing content-free `topic`, `agreement` and one
                // `execution` change per request, naming only the topic.
                for (position, kind) in [
                    (1, ChangeKind::Topic),
                    (2, ChangeKind::Agreement),
                    (3, ChangeKind::Execution),
                    (4, ChangeKind::Execution),
                ] {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (LedgerPosition(position), kind, Some(Uuid::from_u128(100))),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // Outsiders' and removed members' very next frame is the fence.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(5),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

/// Topic 100's participation objection 1 on its objection stream: raised by
/// non-related member 3 (with the objector's own Accept), a related member's
/// judgment and the resolution, each naming only the topic.
fn scope_objection_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        scope_objection_stream_id, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionEvent,
        ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved, ScopeOutcome,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let events = [
        ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
            objection: 1,
            objection_id: Uuid::from_u128(960),
            topic_id: topic,
            topic_version: 1,
            objector: Uuid::from_u128(3),
            impact: reference(961),
            reason: reference(962),
        }),
        ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
            objection: 1,
            topic_id: topic,
            topic_version: 1,
            party: Uuid::from_u128(1),
            judgment: ScopeJudgment::Reject,
            reason: reference(963),
        }),
        ScopeObjectionEvent::ScopeObjectionResolved(ScopeObjectionResolved {
            objection: 1,
            topic_id: topic,
            topic_version: 1,
            outcome: ScopeOutcome::Rejected,
            judgments: vec![ScopeJudgmentRef {
                party: Uuid::from_u128(1),
                judgment_id: Uuid::from_u128(2),
            }],
        }),
    ];
    events
        .into_iter()
        .zip(1u64..)
        .map(|(event, position)| {
            let mut sequenced = material(position, false);
            sequenced.stream_version = position;
            sequenced.recorded.header.stream_id = scope_objection_stream_id(topic);
            sequenced.recorded.event = DomainEvent::ScopeObjection(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect()
}

#[tokio::test]
async fn scope_objection_replays_participation_scope_to_current_members_only() {
    // Topic 100: related members 1 and 2 and non-related member 3 (the
    // objector); principal 4 belongs only to topic 101, whose public material
    // is the fence. The objector is removed in the second pass: the same
    // replay is judged on the current facts, so they hear none of it.
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = scope_objection_page();
            page.push(other_topic_sentinel(4));
            let (state, _, reads) = fixture_as(page, 4, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                    facts.members.remove(&Uuid::from_u128(3));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None),
                "viewer {viewer}, removed {removed}"
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                // Every current member, related or not, hears one content-free
                // `participation_scope` change per event, naming only the topic
                // (exactly the four notification keys).
                for position in 1..=3 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::ParticipationScope,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // Outsiders' and removed members' very next frame is the fence.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[test]
fn participation_scope_change_kind_is_snake_case_on_the_wire() {
    assert_eq!(
        serde_json::to_string(&ChangeKind::ParticipationScope).unwrap(),
        r#""participation_scope""#
    );
}

/// Questions, relay/no-response records, the client's verbatim answer, its
/// correction, what the client said later and a relay of the official result
/// share topic 100's relay stream.
fn client_relay_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        client_relay_stream_id, ClientChannel, ClientNoResponseRecorded, ClientQuestionPosed,
        ClientQuestionRelayed, ClientRelayEvent, ClientStatementCorrected, ClientStatementKind,
        ClientStatementRecorded, RelayedOfficialStanding, ResultReviewRelayed,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let answer = ClientStatementRecorded {
        statement: 1,
        statement_id: Uuid::from_u128(971),
        topic_id: topic,
        topic_version: 1,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: reference(972),
        speaker: reference(973),
        channel: ClientChannel::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: Uuid::from_u128(1),
        changes: None,
        supersedes: None,
    };
    [
        ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
            question: 1,
            topic_id: topic,
            topic_version: 1,
            author: Uuid::from_u128(3),
            body: reference(970),
        }),
        ClientRelayEvent::ClientQuestionRelayed(ClientQuestionRelayed {
            relay: 1,
            question: 1,
            topic_id: topic,
            topic_version: 1,
            channel: ClientChannel::Email,
            relayed_on_micros: 1_762_128_000_000_000,
            relayer: Uuid::from_u128(3),
        }),
        ClientRelayEvent::ClientNoResponseRecorded(ClientNoResponseRecorded {
            no_response: 1,
            question: 1,
            relay: 1,
            topic_id: topic,
            topic_version: 1,
            checked_on_micros: 1_762_732_800_000_000,
            reason: reference(980),
            recorder: Uuid::from_u128(2),
        }),
        ClientRelayEvent::ClientStatementRecorded(answer.clone()),
        ClientRelayEvent::ClientStatementCorrected(ClientStatementCorrected {
            statement: 1,
            statement_id: Uuid::from_u128(971),
            topic_id: topic,
            topic_version: 1,
            version: 2,
            quote: reference(974),
            speaker: reference(975),
            channel: ClientChannel::Call,
            source_time_micros: 1_762_128_000_000_000,
            reason: reference(976),
            corrected_by: Uuid::from_u128(1),
        }),
        ClientRelayEvent::ClientStatementRecorded(ClientStatementRecorded {
            statement: 2,
            statement_id: Uuid::from_u128(977),
            quote: reference(978),
            speaker: reference(979),
            recorder: Uuid::from_u128(2),
            supersedes: Some(1),
            ..answer
        }),
        ClientRelayEvent::ResultReviewRelayed(ResultReviewRelayed {
            result_relay: 1,
            topic_id: topic,
            topic_version: 2,
            official_event_id: Uuid::from_u128(981),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 1,
            standing: RelayedOfficialStanding::UnderReconsideration {
                reconsideration: 1,
                since_topic_version: 2,
            },
            channel: ClientChannel::Meeting,
            relayed_on_micros: 1_762_732_800_000_000,
            relayer: Uuid::from_u128(3),
        }),
    ]
    .into_iter()
    .zip(1u64..)
    .map(|(event, position)| {
        let mut sequenced = material(position, false);
        sequenced.stream_version = position;
        sequenced.recorded.header.stream_id = client_relay_stream_id(topic);
        sequenced.recorded.event = DomainEvent::ClientRelay(event);
        sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
        sequenced
    })
    .collect()
}

#[tokio::test]
async fn client_relay_replays_client_relay_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = client_relay_page();
            page.push(other_topic_sentinel(8));
            let (state, _, reads) = fixture_as(page, 8, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    topics
                        .get_mut(&Uuid::from_u128(100))
                        .unwrap()
                        .access
                        .facts
                        .members
                        .remove(&Uuid::from_u128(3));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=7 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::ClientRelay,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // A positive fence proves removed members and outsiders heard no
            // relay notification, not just that a timeout happened.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(8),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[test]
fn client_relay_change_kind_is_snake_case_on_the_wire() {
    assert_eq!(
        serde_json::to_string(&ChangeKind::ClientRelay).unwrap(),
        r#""client_relay""#
    );
}

/// Topic 100's generated PRD draft, its partial update and the official mark
/// of the update on its one generated-artifact stream, then the topic 101
/// fence at position 4.
fn artifact_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        generated_artifact_stream_id, ArtifactVersionOfficialMarked, DraftGenerated, DraftPart,
        DraftPartsRegenerated, DraftSection, GeneratedArtifactEvent, GeneratedArtifactKind,
        LineageEntry, LineageSource, PartBasis, PartCause, PartCauseKind, DRAFT_SECTIONS,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let lineage = |section| LineageEntry {
        section,
        source: LineageSource::OfficialWording,
        event_id: Uuid::from_u128(1_000),
        content: Some(reference(1_010)),
        source_id: None,
        related_id: None,
        version: Some(1),
        state: None,
        member: None,
        statement: None,
    };
    let basis = |rendered_version| PartBasis {
        rendered_version,
        topic_version: 2,
        official_event_id: Uuid::from_u128(1_000),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 1,
    };
    let events = [
        GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
            topic_id: topic,
            version: 1,
            kind: GeneratedArtifactKind::Prd,
            generated_by: Uuid::from_u128(1),
            generated_topic_version: 2,
            official_event_id: Uuid::from_u128(1_000),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 1,
            body: reference(1_002),
            lineage: vec![lineage(DraftSection::OfficialDecision)],
        }),
        GeneratedArtifactEvent::DraftPartsRegenerated(DraftPartsRegenerated {
            topic_id: topic,
            version: 2,
            base_version: 1,
            kind: GeneratedArtifactKind::Prd,
            regenerated_by: Uuid::from_u128(2),
            generated_topic_version: 2,
            body: reference(1_003),
            parts: DRAFT_SECTIONS
                .iter()
                .map(|section| DraftPart {
                    section: *section,
                    basis: basis(if *section == DraftSection::OpenDissent {
                        2
                    } else {
                        1
                    }),
                    lineage: if *section == DraftSection::OfficialDecision {
                        vec![lineage(*section)]
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
            causes: vec![PartCause {
                section: DraftSection::OpenDissent,
                event_id: None,
                kind: PartCauseKind::InputsChanged,
            }],
        }),
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked {
            topic_id: topic,
            kind: GeneratedArtifactKind::Prd,
            version: 2,
            marked_by: Uuid::from_u128(1),
            marked_topic_version: 2,
        }),
    ];
    let mut page: Vec<SequencedEvent> = (1u64..)
        .zip(events)
        .map(|(position, event)| {
            let mut sequenced = material(position, false);
            sequenced.stream_version = position;
            sequenced.recorded.header.stream_id = generated_artifact_stream_id(topic);
            sequenced.recorded.event = DomainEvent::GeneratedArtifact(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect();
    page.push(other_topic_sentinel(4));
    page
}

/// Topic 100: members 1, 2 and 3; topic 101: members 1, 2, 3 and 4. Member 3
/// leaves topic 100 when `removed`, which is judged on the current facts.
fn artifact_fixture(
    viewer: u128,
    removed: bool,
    head: u64,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    let (state, reader, reads) = fixture_as(artifact_page(), head, viewer);
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .insert(Uuid::from_u128(3));
    set_two_topic_membership(&reads, removed);
    (state, reader, reads)
}

/// The two-topic fixture the artifact, concept and delivery tests share: a
/// second topic (101) whose members include account 4; when `removed`, account
/// 3 also leaves topic 100.
fn set_two_topic_membership(reads: &NotificationReads, removed: bool) {
    let mut topics = reads.topics.lock();
    let mut other = topics[&Uuid::from_u128(100)].clone();
    other.access.facts.topic_id = Uuid::from_u128(101);
    other.access.facts.members.insert(Uuid::from_u128(4));
    topics.insert(Uuid::from_u128(101), other);
    if removed {
        topics
            .get_mut(&Uuid::from_u128(100))
            .unwrap()
            .access
            .facts
            .members
            .remove(&Uuid::from_u128(3));
    }
}

#[tokio::test]
async fn artifact_replays_a_content_free_artifact_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let (state, _, _) = artifact_fixture(viewer, removed, 4);
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    // Exactly the four existing envelope fields are accepted.
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Artifact,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // A positive fence proves outsiders and removed members heard no
            // artifact notification, not just that a timeout happened.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[tokio::test]
async fn artifact_live_delivery_is_judged_on_the_membership_at_delivery() {
    for removed in [false, true] {
        for viewer in [1, 3, 4] {
            let (state, reader, reads) = artifact_fixture(viewer, false, 0);
            let mut body = subscribe(Extension(state), HeaderMap::new())
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            assert_eq!(
                next_exact_notification(&mut body).await.kind,
                ChangeKind::Resync
            );
            // Membership changes after the subscription and before the commit
            // is delivered: the live decision reads the current facts.
            set_two_topic_membership(&reads, removed);
            reader.set_watermark(4);
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Artifact,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                }
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[test]
fn artifact_change_kind_is_snake_case_on_the_wire() {
    assert_eq!(
        serde_json::to_string(&ChangeKind::Artifact).unwrap(),
        r#""artifact""#
    );
}

/// Topic 100's concept stream: a creation that cites a statement and a
/// (possibly private) material, then an added meaning and a correction, then
/// the topic 101 fence at position 4. Nothing a notification could carry
/// (text, term, title, sources) is in the envelope.
fn concept_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource, MeaningAdded,
        MeaningCorrected,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let events = [
        ConceptEvent::ConceptCreated(ConceptCreated {
            topic_id: topic,
            topic_version: 2,
            concept: 1,
            meaning: 1,
            version: 1,
            term: reference(2_001),
            text: reference(2_002),
            author: Uuid::from_u128(1),
            sources: vec![
                ConceptSource::ClientStatement {
                    statement: 1,
                    version: 1,
                },
                ConceptSource::Material {
                    material_id: Uuid::from_u128(2_003),
                    version: 1,
                },
            ],
        }),
        ConceptEvent::MeaningAdded(MeaningAdded {
            topic_id: topic,
            topic_version: 2,
            concept: 1,
            meaning: 2,
            version: 1,
            text: reference(2_004),
            author: Uuid::from_u128(2),
            sources: Vec::new(),
        }),
        ConceptEvent::MeaningCorrected(MeaningCorrected {
            topic_id: topic,
            topic_version: 2,
            concept: 1,
            meaning: 1,
            previous_version: 1,
            version: 2,
            text: reference(2_005),
            reason: reference(2_006),
            author: Uuid::from_u128(2),
            sources: Vec::new(),
        }),
    ];
    let mut page: Vec<SequencedEvent> = events
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let version = index as u64 + 1;
            let mut sequenced = material(version, false);
            sequenced.stream_version = version;
            sequenced.recorded.header.stream_id = concept_stream_id(topic);
            sequenced.recorded.event = DomainEvent::Concept(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect();
    page.push(other_topic_sentinel(4));
    page
}

fn concept_fixture(
    viewer: u128,
    removed: bool,
    head: u64,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    let (state, reader, reads) = fixture_as(concept_page(), head, viewer);
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .insert(Uuid::from_u128(3));
    set_two_topic_membership(&reads, removed);
    (state, reader, reads)
}

#[tokio::test]
async fn concept_replays_a_content_free_notification_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let (state, _, _) = concept_fixture(viewer, removed, 4);
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    // Exactly the four existing envelope fields are accepted.
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Concept,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // A positive fence proves outsiders and removed members heard no
            // concept notification, not just that a timeout happened.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[tokio::test]
async fn concept_live_delivery_is_judged_on_the_membership_at_delivery() {
    for removed in [false, true] {
        for viewer in [1, 3, 4] {
            let (state, reader, reads) = concept_fixture(viewer, false, 0);
            let mut body = subscribe(Extension(state), HeaderMap::new())
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            assert_eq!(
                next_exact_notification(&mut body).await.kind,
                ChangeKind::Resync
            );
            // Membership changes after the subscription and before the commit
            // is delivered: the live decision reads the current facts.
            set_two_topic_membership(&reads, removed);
            reader.set_watermark(4);
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Concept,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                }
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[test]
fn concept_change_kind_is_snake_case_on_the_wire() {
    assert_eq!(
        serde_json::to_string(&ChangeKind::Concept).unwrap(),
        r#""concept""#
    );
}

/// Topic 100's delivery stream: an export and the delivery statement about
/// it, the re-delivery link of a later export, then the topic 101 fence at
/// position 4. Nothing a notification could
/// carry (the target, the purpose, the bundle, a digest, a date, who) is in
/// the envelope. The page is a replay of three notification decisions, which
/// judge only the topic and the current members and never fold the stream, so
/// the link here names export 2 without the page holding that export's own
/// event.
fn delivery_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        delivery_stream_id, DeliveryEvent, ExportInput, ExportedItem, ExportedMeaning,
        HandoffDeliveryConfirmed, HandoffExported, HandoffRedeliveryLinked,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let sha = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
    let events = [
        DeliveryEvent::HandoffExported(HandoffExported {
            export: 1,
            topic_id: topic,
            exported_by: Uuid::from_u128(3),
            topic_version: 2,
            schema_version: 1,
            bundle_sha256: sha.to_owned(),
            bundle: reference(3_001),
            target: reference(3_002),
            purpose: reference(3_003),
            items: vec![ExportedItem::Concept {
                concept: 1,
                meanings: vec![ExportedMeaning {
                    meaning: 1,
                    version: 1,
                }],
            }],
            inputs: vec![ExportInput {
                event_id: Uuid::from_u128(3_004),
                content: Some(reference(3_005)),
            }],
        }),
        DeliveryEvent::HandoffDeliveryConfirmed(HandoffDeliveryConfirmed {
            delivery: 1,
            export: 1,
            export_event_id: Uuid::from_u128(1),
            topic_id: topic,
            bundle_sha256: sha.to_owned(),
            confirmed_by: Uuid::from_u128(2),
            delivered_on_micros: 86_400_000_000,
            topic_version: 2,
        }),
        DeliveryEvent::HandoffRedeliveryLinked(HandoffRedeliveryLinked {
            topic_id: topic,
            topic_version: 2,
            export: 2,
            previous_export: 1,
            previous_bundle_sha256: sha.to_owned(),
            linked_by: Uuid::from_u128(3),
        }),
    ];
    let mut page: Vec<SequencedEvent> = events
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let version = index as u64 + 1;
            let mut sequenced = material(version, false);
            sequenced.stream_version = version;
            sequenced.recorded.header.stream_id = delivery_stream_id(topic);
            sequenced.recorded.event = DomainEvent::Delivery(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect();
    page.push(other_topic_sentinel(4));
    page
}

/// Topic 100: members 1, 2 and 3 (3 exported); topic 101: members 1 to 4.
/// Member 3 leaves topic 100 when `removed`.
fn delivery_fixture(
    viewer: u128,
    removed: bool,
    head: u64,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    let (state, reader, reads) = fixture_as(delivery_page(), head, viewer);
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .insert(Uuid::from_u128(3));
    set_two_topic_membership(&reads, removed);
    (state, reader, reads)
}

#[tokio::test]
async fn delivery_replays_a_content_free_notification_to_current_members_only() {
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let (state, _, _) = delivery_fixture(viewer, removed, 4);
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            // The exporter (3) hears nothing of their own export once removed.
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    // Exactly the four existing envelope fields are accepted.
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Delivery,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // A positive fence proves outsiders and removed members heard no
            // delivery notification, not just that a timeout happened.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[tokio::test]
async fn delivery_live_delivery_is_judged_on_the_membership_at_delivery() {
    for removed in [false, true] {
        for viewer in [1, 3, 4] {
            let (state, reader, reads) = delivery_fixture(viewer, false, 0);
            let mut body = subscribe(Extension(state), HeaderMap::new())
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            assert_eq!(
                next_exact_notification(&mut body).await.kind,
                ChangeKind::Resync
            );
            // Membership changes after the subscription and before the commit
            // is delivered: the live decision reads the current facts.
            set_two_topic_membership(&reads, removed);
            reader.set_watermark(4);
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=3 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Delivery,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                }
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(4),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[test]
fn delivery_change_kind_is_snake_case_on_the_wire() {
    assert_eq!(
        serde_json::to_string(&ChangeKind::Delivery).unwrap(),
        r#""delivery""#
    );
}

/// Topic 100's concept stream: the six relation and link events, then the
/// topic 101 fence at position 7. Nothing a notification could carry (a
/// condition, a reason, a target, a source) is in the envelope.
fn relation_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        concept_stream_id, ConceptEvent, ConceptSource, LinkTarget, MeaningEnd,
        MeaningLinkCorrected, MeaningLinkRecorded, MeaningLinkRetracted, RelationCorrected,
        RelationRecorded, RelationRetracted, RelationType,
    };
    let topic = Uuid::from_u128(100);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let end = |meaning| MeaningEnd {
        concept: 1,
        meaning,
        version: 1,
    };
    let author = Uuid::from_u128(1);
    let link_id = Uuid::from_u128(3_000);
    let events = [
        ConceptEvent::RelationRecorded(RelationRecorded {
            topic_id: topic,
            topic_version: 2,
            relation: 1,
            version: 1,
            from: end(1),
            to: end(2),
            relation_type: RelationType::DependsOn,
            condition: Some(reference(2_001)),
            author,
            sources: vec![ConceptSource::ClientStatement {
                statement: 1,
                version: 1,
            }],
        }),
        ConceptEvent::RelationCorrected(RelationCorrected {
            topic_id: topic,
            topic_version: 2,
            relation: 1,
            previous_version: 1,
            version: 2,
            from: end(1),
            to: end(2),
            relation_type: RelationType::Disputes,
            condition: None,
            reason: reference(2_002),
            author,
            sources: Vec::new(),
        }),
        ConceptEvent::RelationRetracted(RelationRetracted {
            topic_id: topic,
            topic_version: 2,
            relation: 1,
            previous_version: 2,
            reason: reference(2_003),
            author,
        }),
        ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
            topic_id: topic,
            topic_version: 2,
            link_id,
            version: 1,
            meaning: end(1),
            target: LinkTarget::Claim {
                claim_id: Uuid::from_u128(3_001),
                version: 1,
            },
            condition: Some(reference(2_004)),
            author,
            sources: Vec::new(),
        }),
        ConceptEvent::MeaningLinkCorrected(MeaningLinkCorrected {
            topic_id: topic,
            topic_version: 2,
            link_id,
            previous_version: 1,
            version: 2,
            meaning: end(1),
            target: LinkTarget::Decision { wording_version: 1 },
            condition: None,
            reason: reference(2_005),
            author,
            sources: Vec::new(),
        }),
        ConceptEvent::MeaningLinkRetracted(MeaningLinkRetracted {
            topic_id: topic,
            topic_version: 2,
            link_id,
            previous_version: 2,
            reason: reference(2_006),
            author,
        }),
    ];
    let mut page: Vec<SequencedEvent> = events
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let version = index as u64 + 1;
            let mut sequenced = material(version, false);
            sequenced.stream_version = version;
            sequenced.recorded.header.stream_id = concept_stream_id(topic);
            sequenced.recorded.event = DomainEvent::Concept(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect();
    page.push(other_topic_sentinel(7));
    page
}

fn relation_fixture(
    viewer: u128,
    removed: bool,
    head: u64,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    Arc<NotificationReads>,
) {
    let (state, reader, reads) = fixture_as(relation_page(), head, viewer);
    reads
        .topics
        .lock()
        .get_mut(&Uuid::from_u128(100))
        .unwrap()
        .access
        .facts
        .members
        .insert(Uuid::from_u128(3));
    set_two_topic_membership(&reads, removed);
    (state, reader, reads)
}

#[tokio::test]
async fn relation_and_link_events_replay_the_same_content_free_concept_notification_to_current_members_only(
) {
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let (state, _, _) = relation_fixture(viewer, removed, 7);
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None)
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=6 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Concept,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // A positive fence proves outsiders and removed members heard no
            // relation or link notification.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(7),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[tokio::test]
async fn relation_and_link_live_delivery_is_judged_on_the_membership_at_delivery() {
    for removed in [false, true] {
        for viewer in [1, 3, 4] {
            let (state, reader, reads) = relation_fixture(viewer, false, 0);
            let mut body = subscribe(Extension(state), HeaderMap::new())
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            assert_eq!(
                next_exact_notification(&mut body).await.kind,
                ChangeKind::Resync
            );
            set_two_topic_membership(&reads, removed);
            reader.set_watermark(7);
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                for position in 1..=6 {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (
                            LedgerPosition(position),
                            ChangeKind::Concept,
                            Some(Uuid::from_u128(100))
                        ),
                        "viewer {viewer}, removed {removed}"
                    );
                }
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(7),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

/// One marked client answer's batch in topic 100: non-related member 3
/// records statement 1 marking claim 990 and the decision on the relay
/// stream, the topic advances with the client statement cause, official
/// version 1 goes under reconsideration 1 and irreversible execution 993 is
/// halted. Every reaction is caused by the statement event.
fn marked_client_answer_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        agreement::decision_stream_id, client_relay_stream_id, execution_stream_id,
        official_stream_id, ChangeCause, ChangeCauseKind, ChangeTarget, ClientChannel,
        ClientContextTarget, ClientRelayEvent, ClientStatementKind, ClientStatementRecorded,
        ExecutionEvent, ExecutionJudgmentRequested, JudgmentRequestEffect, ReconsiderationEvent,
        ReconsiderationOpened, TopicContextAdvanced,
    };
    let topic = Uuid::from_u128(100);
    let command = Uuid::from_u128(979);
    let statement_event = Uuid::from_u128(980);
    let statement_id = Uuid::from_u128(981);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement { id: statement_id },
        event_id: statement_event,
    };
    let events = [
        (
            client_relay_stream_id(topic),
            statement_event,
            command,
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(
                ClientStatementRecorded {
                    statement: 1,
                    statement_id,
                    topic_id: topic,
                    topic_version: 2,
                    kind: ClientStatementKind::Answer { question: 1 },
                    quote: reference(982),
                    speaker: reference(983),
                    channel: ClientChannel::Meeting,
                    source_time_micros: 1_762_128_000_000_000,
                    recorder: Uuid::from_u128(3),
                    supersedes: None,
                    changes: Some(vec![
                        ClientContextTarget::Claim {
                            id: Uuid::from_u128(990),
                            version: 1,
                        },
                        ClientContextTarget::Decision {
                            id: decision_stream_id(topic),
                            version: 1,
                        },
                    ]),
                },
            )),
        ),
        (
            topic,
            Uuid::from_u128(984),
            statement_event,
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: Uuid::from_u128(3),
            }),
        ),
        (
            official_stream_id(topic),
            Uuid::from_u128(985),
            statement_event,
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(986),
                    agreed_topic_version: 2,
                    topic_version: 3,
                    causes: vec![cause],
                },
            )),
        ),
        (
            execution_stream_id(topic),
            Uuid::from_u128(987),
            statement_event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(993),
                    topic_id: topic,
                    topic_version: 3,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                },
            )),
        ),
    ];
    events
        .into_iter()
        .zip(1u64..)
        .map(|((stream_id, event_id, causation_id, event), position)| {
            let mut sequenced = material(position, false);
            sequenced.stream_version = 1;
            sequenced.recorded.header.stream_id = stream_id;
            sequenced.recorded.header.event_id = event_id;
            sequenced.recorded.header.causation_id = causation_id;
            sequenced.recorded.header.correlation_id = command;
            sequenced.recorded.header.actor.id = Uuid::from_u128(3).to_string();
            sequenced.recorded.event = event;
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect()
}

/// One reacting meaning correction's batch in topic 100: non-related member 3
/// corrects meaning 1 of concept 1 on the concept stream, the topic advances
/// with the concept-correction cause, official version 1 goes under
/// reconsideration 1 and irreversible execution 993 is halted. Every
/// reaction is caused by the correction event.
fn concept_correction_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        agreement::decision_stream_id, concept_stream_id, execution_stream_id, official_stream_id,
        ChangeCause, ChangeCauseKind, ChangeTarget, ConceptEvent, ExecutionEvent,
        ExecutionJudgmentRequested, JudgmentRequestEffect, MeaningCorrected, ReconsiderationEvent,
        ReconsiderationOpened, TopicContextAdvanced,
    };
    let topic = Uuid::from_u128(100);
    let command = Uuid::from_u128(979);
    let correction_event = Uuid::from_u128(980);
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let cause = ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 1,
            meaning: 1,
        },
        event_id: correction_event,
    };
    let events = [
        (
            concept_stream_id(topic),
            correction_event,
            command,
            DomainEvent::Concept(ConceptEvent::MeaningCorrected(MeaningCorrected {
                topic_id: topic,
                topic_version: 2,
                concept: 1,
                meaning: 1,
                previous_version: 1,
                version: 2,
                text: reference(982),
                reason: reference(983),
                author: Uuid::from_u128(3),
                sources: Vec::new(),
            })),
        ),
        (
            topic,
            Uuid::from_u128(984),
            correction_event,
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: topic,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: Uuid::from_u128(3),
            }),
        ),
        (
            official_stream_id(topic),
            Uuid::from_u128(985),
            correction_event,
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: topic,
                    decision_id: decision_stream_id(topic),
                    official_version: 1,
                    official_event_id: Uuid::from_u128(986),
                    agreed_topic_version: 2,
                    topic_version: 3,
                    causes: vec![cause],
                },
            )),
        ),
        (
            execution_stream_id(topic),
            Uuid::from_u128(987),
            correction_event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id: Uuid::from_u128(993),
                    topic_id: topic,
                    topic_version: 3,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                },
            )),
        ),
    ];
    events
        .into_iter()
        .zip(1u64..)
        .map(|((stream_id, event_id, causation_id, event), position)| {
            let mut sequenced = material(position, false);
            sequenced.stream_version = 1;
            sequenced.recorded.header.stream_id = stream_id;
            sequenced.recorded.header.event_id = event_id;
            sequenced.recorded.header.causation_id = causation_id;
            sequenced.recorded.header.correlation_id = command;
            sequenced.recorded.header.actor.id = Uuid::from_u128(3).to_string();
            sequenced.recorded.event = event;
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect()
}

#[tokio::test]
async fn concept_correction_batch_replays_the_concept_kind_then_each_existing_kind_to_current_members_only(
) {
    // The same fence as the marked client answer batch: topic 100 has related
    // members 1 and 2 and non-related member 3 (the corrector); principal 4
    // belongs only to topic 101. The corrector is removed in the second pass:
    // the replay is judged on the current facts, so they hear none of it.
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = concept_correction_page();
            page.push(other_topic_sentinel(5));
            let (state, _, reads) = fixture_as(page, 5, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                    facts.members.remove(&Uuid::from_u128(3));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None),
                "viewer {viewer}, removed {removed}"
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                // Every current member hears the batch as the content-free
                // concept kind, then the existing topic, agreement and
                // execution kinds, one per event, naming only the topic.
                for (position, kind) in [
                    (1, ChangeKind::Concept),
                    (2, ChangeKind::Topic),
                    (3, ChangeKind::Agreement),
                    (4, ChangeKind::Execution),
                ] {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (LedgerPosition(position), kind, Some(Uuid::from_u128(100))),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(5),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}

#[tokio::test]
async fn marked_client_answer_batch_replays_each_existing_kind_to_current_members_only() {
    // Topic 100: related members 1 and 2 and non-related member 3 (the
    // recorder); principal 4 belongs only to topic 101, whose public material
    // is the fence. The recorder is removed in the second pass: the same
    // replay is judged on the current facts, so they hear none of it.
    for removed in [false, true] {
        for viewer in [1, 2, 3, 4] {
            let mut page = marked_client_answer_page();
            page.push(other_topic_sentinel(5));
            let (state, _, reads) = fixture_as(page, 5, viewer);
            {
                let mut topics = reads.topics.lock();
                let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                facts.members.insert(Uuid::from_u128(3));
                facts
                    .related
                    .extend([Uuid::from_u128(1), Uuid::from_u128(2)]);
                let mut other = topics[&Uuid::from_u128(100)].clone();
                other.access.facts.topic_id = Uuid::from_u128(101);
                other.access.facts.members.insert(Uuid::from_u128(4));
                topics.insert(Uuid::from_u128(101), other);
                if removed {
                    let facts = &mut topics.get_mut(&Uuid::from_u128(100)).unwrap().access.facts;
                    facts.members.remove(&Uuid::from_u128(3));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let recheck = next_exact_notification(&mut body).await;
            assert_eq!(
                (recheck.kind, recheck.topic_id),
                (ChangeKind::AccessRecheck, None),
                "viewer {viewer}, removed {removed}"
            );
            if !matches!((viewer, removed), (4, _) | (3, true)) {
                // Every current member, related or not, hears the marked batch
                // as the existing content-free kinds, one per event, naming
                // only the topic (exactly the four notification keys).
                for (position, kind) in [
                    (1, ChangeKind::ClientRelay),
                    (2, ChangeKind::Topic),
                    (3, ChangeKind::Agreement),
                    (4, ChangeKind::Execution),
                ] {
                    let change = next_exact_notification(&mut body).await;
                    assert_eq!(
                        (decoded(&change), change.kind, change.topic_id),
                        (LedgerPosition(position), kind, Some(Uuid::from_u128(100))),
                        "viewer {viewer}, removed {removed}"
                    );
                    assert_eq!(change.schema_version, 1);
                }
            }
            // Outsiders' and removed members' very next frame is the fence.
            let fence = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&fence), fence.kind, fence.topic_id),
                (
                    LedgerPosition(5),
                    ChangeKind::Material,
                    Some(Uuid::from_u128(101))
                ),
                "viewer {viewer}, removed {removed}"
            );
        }
    }
}
