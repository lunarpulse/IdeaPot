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
        grant: None,
        git: None,
        conversation: None,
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
            .policy_reads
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
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        0,
        "the decision never reads the workbench history"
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
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed)
            < 2
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        0,
        "the decision never reads the workbench history"
    );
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

/// Session gate whose checks never complete once `stalled` is set (a hung
/// session store).
struct StallingGate(Arc<std::sync::atomic::AtomicBool>);

#[async_trait::async_trait]
impl SessionLifetimePort for StallingGate {
    async fn session_active(&self, _token: &str) -> bool {
        if self.0.load(std::sync::atomic::Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        true
    }
}

/// Records every cursor the delivery task reads from, so a test can wait for
/// a read that can only happen after a frame was enqueued.
struct ReadProbe {
    inner: Arc<ScriptedRealtimeEventReader>,
    reads: tokio::sync::watch::Sender<Vec<LedgerPosition>>,
}

#[async_trait::async_trait]
impl LedgerReaderPort for ReadProbe {
    async fn load_events(
        &self,
        stream_id: Uuid,
    ) -> Result<Vec<RecordedDomainEvent>, ideapot_application::PortError> {
        self.inner.load_events(stream_id).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, ideapot_application::PortError> {
        self.inner.load_events_from(stream_id, after_version).await
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ideapot_application::ports::realtime::ReplayBatch, ideapot_application::PortError>
    {
        self.reads.send_modify(|reads| reads.push(after_cursor));
        self.inner
            .load_events_after_global(after_cursor, scope)
            .await
    }
}

fn gated_fixture(
    events: Vec<SequencedEvent>,
    head: u64,
    active: Arc<std::sync::atomic::AtomicBool>,
) -> (Arc<SseState>, Arc<ScriptedRealtimeEventReader>) {
    let (state, reader, _) = probed_fixture(events, head, Arc::new(FlippingGate(active)));
    (state, reader)
}

fn probed_fixture(
    events: Vec<SequencedEvent>,
    head: u64,
    gate: Arc<dyn SessionLifetimePort>,
) -> (
    Arc<SseState>,
    Arc<ScriptedRealtimeEventReader>,
    tokio::sync::watch::Receiver<Vec<LedgerPosition>>,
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
    let (reads_tx, reads_rx) = tokio::sync::watch::channel(Vec::new());
    let probe = Arc::new(ReadProbe {
        inner: reader.clone(),
        reads: reads_tx,
    });
    let state = Arc::new(
        SseState::new(
            Arc::new(SseHub::new(1)),
            probe,
            Arc::new(DevStubIdentity::new(&Uuid::from_u128(1).to_string())),
            reads,
            Arc::new(ChaChaCursorToken::new([7; 32])),
        )
        .with_reconcile_interval(Duration::from_millis(1))
        .with_session_lifetime(gate),
    );
    (state, reader, reads_rx)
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

/// A frame already queued for delivery (client not yet reading) must not be
/// handed over once the session is revoked: delivery is bound to the live
/// session, not only to the page fetch that produced the frame.
#[tokio::test]
async fn frame_queued_before_revocation_is_not_delivered() {
    let active = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (state, reader, mut reads) = probed_fixture(
        vec![material(1, false)],
        0,
        Arc::new(FlippingGate(Arc::clone(&active))),
    );
    let mut body = subscribe(Extension(state), session_headers())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(next_notification(&mut body).await.kind, ChangeKind::Resync);
    // The material frame (with its topic id) is queued; the client is not
    // reading while the session is revoked.
    reader.set_watermark(1);
    // A read after cursor 1 happens only once the material frame is queued.
    tokio::time::timeout(
        Duration::from_secs(5),
        reads.wait_for(|reads| reads.contains(&LedgerPosition(1))),
    )
    .await
    .unwrap()
    .unwrap();
    active.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(
        matches!(
            tokio::time::timeout(Duration::from_secs(1), body.next()).await,
            Ok(None)
        ),
        "queued frame must not reach a revoked session; stream must end"
    );
}

#[tokio::test]
async fn initial_frame_queued_before_revocation_is_not_delivered() {
    let active = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (state, _, mut reads) =
        probed_fixture(Vec::new(), 0, Arc::new(FlippingGate(Arc::clone(&active))));
    let mut body = subscribe(Extension(state), session_headers())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    // Read 1 is subscribe's head read; read 2 follows the first enqueue.
    tokio::time::timeout(
        Duration::from_secs(5),
        reads.wait_for(|reads| reads.len() >= 2),
    )
    .await
    .unwrap()
    .unwrap();
    active.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(1), body.next()).await,
        Ok(None)
    ));
}

/// A hung session store must end the body (fail closed), not hold it open.
#[tokio::test(start_paused = true)]
async fn stalled_session_check_ends_the_stream() {
    let stalled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (state, _, mut reads) =
        probed_fixture(Vec::new(), 0, Arc::new(StallingGate(Arc::clone(&stalled))));
    let mut body = subscribe(Extension(state), session_headers())
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    reads.wait_for(|reads| reads.len() >= 2).await.unwrap();
    stalled.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(60), body.next()).await,
        Ok(None)
    ));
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

/// Topic 100's connector scope stream: a grant and its revocation, then the
/// topic 101 fence at position 3. The envelope carries only the kind (`topic`)
/// and the topic: never the connection, the scope, a digest or who.
fn connector_scope_page() -> Vec<SequencedEvent> {
    use ideapot_application::{
        connector_scope_stream_id, ConnectorKind, ConnectorScopeEvent, ConnectorScopeGranted,
        ConnectorScopeRevoked,
    };
    let topic = Uuid::from_u128(100);
    let events = [
        ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
            topic_id: topic,
            grant_id: Uuid::from_u128(5_001),
            connection: "fake-docs".to_owned(),
            kind: ConnectorKind::Web,
            scope: ContentRef {
                content_id: Uuid::from_u128(5_002),
                version: 1,
            },
            scope_sha256: ideapot_kernel::blob::ContentDigest::of(b"web-scope-v1"),
            granted_by: Uuid::from_u128(2),
        }),
        ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
            topic_id: topic,
            grant_id: Uuid::from_u128(5_001),
            revoked_by: Uuid::from_u128(2),
        }),
    ];
    let mut page: Vec<SequencedEvent> = events
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let version = index as u64 + 1;
            let mut sequenced = material(version, false);
            sequenced.stream_version = version;
            sequenced.recorded.header.stream_id = connector_scope_stream_id(topic);
            sequenced.recorded.event = DomainEvent::ConnectorScope(event);
            sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
            sequenced
        })
        .collect();
    page.push(other_topic_sentinel(3));
    page
}

#[tokio::test]
async fn connector_scope_replays_a_topic_notification_to_current_members_only() {
    for viewer in [1, 2, 4] {
        let (state, _, reads) = fixture_as(connector_scope_page(), 3, viewer);
        set_two_topic_membership(&reads, false);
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
        // Viewer 4 is not a member of topic 100 and hears no scope change.
        if viewer != 4 {
            for position in 1..=2 {
                let change = next_exact_notification(&mut body).await;
                assert_eq!(
                    (decoded(&change), change.kind, change.topic_id),
                    (
                        LedgerPosition(position),
                        ChangeKind::Topic,
                        Some(Uuid::from_u128(100))
                    ),
                    "viewer {viewer}"
                );
            }
        }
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

// ---- Ticket 13.12: the policy snapshot decides exactly as the full history did.

/// The pre-13.12 algorithm, kept only as a test oracle: per event, the whole
/// workbench history of the event's topic yields the materials and the folded
/// shares, and the one domain decision function judges the event. It uses
/// neither `NotificationPolicySnapshot` nor `notification_policy_snapshot`.
fn full_history_oracle(
    reads: &NotificationReads,
    principal: Uuid,
    events: &[SequencedEvent],
) -> Vec<Option<(NotificationDecision, Uuid)>> {
    use ideapot_application::{
        notification_decision, notification_topic, SessionNotificationFacts,
    };
    events
        .iter()
        .map(|sequenced| {
            let recorded = &sequenced.recorded;
            let (topic_id, session) = if let DomainEvent::AiSession(event) = &recorded.event {
                let session_id = recorded.header.stream_id;
                let (state, _) = reads.sessions.lock().get(&session_id).cloned()?;
                let expert_recipient = match event {
                    ideapot_application::AiSessionEvent::ExpertRequestDispatched {
                        request_id,
                        ..
                    } => reads
                        .expert_recipients
                        .lock()
                        .get(&(session_id, *request_id))
                        .copied(),
                    _ => None,
                };
                (
                    state.topic_id,
                    Some(SessionNotificationFacts {
                        owner: state.owner_id,
                        expert_recipient,
                    }),
                )
            } else {
                (notification_topic(&recorded.event)?, None)
            };
            let workbench = reads.topics.lock().get(&topic_id).cloned()?;
            let shares = AccessService::<dyn NotificationReadPort>::sharing_states(&workbench);
            let materials: Vec<_> = workbench
                .events
                .iter()
                .filter_map(|history| match &history.event {
                    DomainEvent::MaterialRegistered(material) => Some(material),
                    _ => None,
                })
                .collect();
            let decision = notification_decision(
                principal,
                &recorded.event,
                &workbench.access.facts,
                &materials,
                &shares,
                session,
            );
            (decision != NotificationDecision::None).then_some((decision, topic_id))
        })
        .collect()
}

/// The frame kind an oracle decision stands for, written out independently of
/// the delivery loop's own mapping.
fn oracle_kind(decision: NotificationDecision) -> ChangeKind {
    match decision {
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
        NotificationDecision::ParticipationScope => ChangeKind::ParticipationScope,
        NotificationDecision::ClientRelay => ChangeKind::ClientRelay,
        NotificationDecision::Artifact => ChangeKind::Artifact,
        NotificationDecision::Concept => ChangeKind::Concept,
        NotificationDecision::Delivery => ChangeKind::Delivery,
        NotificationDecision::None => unreachable!("the oracle keeps only judged events"),
    }
}

/// Re-numbers a combined history as one gap-free ledger starting at 1, with
/// gap-free stream versions.
fn renumbered(events: Vec<SequencedEvent>) -> Vec<SequencedEvent> {
    let mut versions = std::collections::BTreeMap::<Uuid, u64>::new();
    events
        .into_iter()
        .enumerate()
        .map(|(index, mut event)| {
            event.cursor = LedgerPosition(index as u64 + 1);
            let version = versions.entry(event.recorded.header.stream_id).or_default();
            *version += 1;
            event.stream_version = *version;
            event
        })
        .collect()
}

/// A topic-100 fact built from the plain material template.
fn world_fact(event: DomainEvent) -> SequencedEvent {
    let mut sequenced = material(1, false);
    sequenced.recorded.header.stream_id = Uuid::from_u128(8000);
    sequenced.recorded.event = event;
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

fn with_material_id(mut sequenced: SequencedEvent, id: u128) -> SequencedEvent {
    let DomainEvent::MaterialRegistered(event) = &mut sequenced.recorded.event else {
        unreachable!("material fixture")
    };
    event.material_id = Uuid::from_u128(id);
    sequenced.recorded.header.payload = canonicalize(&sequenced.recorded.event);
    sequenced
}

const PUBLIC_MATERIAL: u128 = 5001;
const PRIVATE_MATERIAL: u128 = 5002;
const ONLINE_MATERIAL: u128 = 5003;
const MISSING_CREDENTIALS_MATERIAL: u128 = 5004;
const SHARE_PRIVATE: u128 = 6001;
const SHARE_INSIGHT: u128 = 6002;
const SHARE_SUMMARY: u128 = 6003;

/// Every notification kind's source on one ledger of topic 100 (and the other
/// topics the page fixtures name): all the page fixtures plus the kinds they
/// do not reach. Members are 1-4 (4 is removed in state B), related 1 and 3;
/// the shares are 2 to 1 (a registrant-only material) and 4 to 1 (an insight).
fn world_events() -> Vec<SequencedEvent> {
    use ideapot_application::{
        AlignmentOutcome, AlignmentRecorded, ClaimRecorded, ContributionForm, DerivativeInput,
        EpistemicState, ItemShared, MaterialAccessLost, MaterialRevised, MaterialWithdrawn,
        ObjectionRaised, ShareStopped, SharedItem, StanceAudience, StancePosition, StanceRecorded,
        TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved,
    };
    let topic = Uuid::from_u128(100);
    let reference = ContentRef {
        content_id: Uuid::from_u128(906),
        version: 1,
    };
    let share = |share_id: u128, sharer: u128, item: SharedItem| {
        world_fact(DomainEvent::ItemShared(ItemShared {
            schema_version: 1,
            share_id: Uuid::from_u128(share_id),
            topic_id: topic,
            sharer: Uuid::from_u128(sharer),
            recipients: vec![Uuid::from_u128(1)],
            item,
        }))
    };
    let mut events = Vec::new();
    for page in [
        request_page(),
        breadth_depth_check_page(),
        wording_clarification_page(),
        key_questions_adopted_page(),
        reconsideration_page(),
        execution_freeze_page(),
        scope_objection_page(),
        client_relay_page(),
        artifact_page(),
        concept_page(),
        delivery_page(),
        relation_page(),
        marked_client_answer_page(),
        concept_correction_page(),
    ] {
        events.extend(page);
    }
    events.extend([
        officialized_event(1),
        execution_event(1),
        premise_change_event(1),
        answer_event(1),
        personal_event(1, 1, false),
        personal_event(1, 2, true),
        other_topic_sentinel(1),
        with_material_id(material(1, false), PUBLIC_MATERIAL),
        with_material_id(material(1, true), PRIVATE_MATERIAL),
        with_material_id(online_material(1, false), ONLINE_MATERIAL),
        with_material_id(credentials_missing(1), MISSING_CREDENTIALS_MATERIAL),
        world_fact(DomainEvent::TopicMemberAdmitted(TopicMemberAdmitted {
            schema_version: 1,
            topic_id: topic,
            member_id: Uuid::from_u128(3),
        })),
        world_fact(DomainEvent::TopicMemberRelated(TopicMemberRelated {
            schema_version: 1,
            topic_id: topic,
            member_id: Uuid::from_u128(3),
            reason: reference.clone(),
        })),
        world_fact(DomainEvent::ClaimRecorded(ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id: Uuid::from_u128(7001),
            topic_id: topic,
            body: reference.clone(),
            form: ContributionForm::Claim,
            state: EpistemicState::VerifiedFact,
            evidence: Vec::new(),
            condition: None,
            scope: None,
            review_result: None,
            contributor: Uuid::from_u128(2),
            interprets: None,
        })),
        world_fact(DomainEvent::ObjectionRaised(ObjectionRaised {
            schema_version: 1,
            objection_id: Uuid::from_u128(7002),
            topic_id: topic,
            claim_id: Uuid::from_u128(7001),
            claim_version: 1,
            cited_evidence: None,
            reason: reference.clone(),
            raised_by: Uuid::from_u128(3),
        })),
        world_fact(DomainEvent::AlignmentRecorded(AlignmentRecorded {
            schema_version: 1,
            alignment_id: Uuid::from_u128(7003),
            topic_id: topic,
            member: Uuid::from_u128(2),
            topic_version: 1,
            answers: Vec::new(),
            reason: reference.clone(),
            outcome: AlignmentOutcome::Aligned,
            personal: None,
        })),
        world_fact(DomainEvent::StanceRecorded(StanceRecorded {
            schema_version: 1,
            stance_id: Uuid::from_u128(7004),
            topic_id: topic,
            member: Uuid::from_u128(1),
            topic_version: 1,
            position: StancePosition::Support,
            reason: reference.clone(),
            audience: StanceAudience::TopicMembers,
        })),
        world_fact(DomainEvent::StanceRecorded(StanceRecorded {
            schema_version: 1,
            stance_id: Uuid::from_u128(7005),
            topic_id: topic,
            member: Uuid::from_u128(1),
            topic_version: 1,
            position: StancePosition::Oppose,
            reason: reference.clone(),
            audience: StanceAudience::Holder,
        })),
        // A private revision, a withdrawal and a lost access of materials.
        world_fact(DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: Uuid::from_u128(PRIVATE_MATERIAL),
            topic_id: topic,
            version: 2,
            body: reference.clone(),
            reason: reference.clone(),
            revised_by: Uuid::from_u128(2),
            attachment: None,
            connector: None,
        })),
        world_fact(DomainEvent::MaterialRevised(MaterialRevised {
            schema_version: 1,
            material_id: Uuid::from_u128(PUBLIC_MATERIAL),
            topic_id: topic,
            version: 2,
            body: reference.clone(),
            reason: reference.clone(),
            revised_by: Uuid::from_u128(2),
            attachment: None,
            connector: None,
        })),
        share(
            SHARE_PRIVATE,
            2,
            SharedItem::Material {
                material_id: Uuid::from_u128(PRIVATE_MATERIAL),
            },
        ),
        share(
            SHARE_INSIGHT,
            4,
            SharedItem::Insight {
                session_id: Uuid::from_u128(SESSION),
                insight_id: Uuid::from_u128(7006),
                body: reference.clone(),
            },
        ),
        share(
            SHARE_SUMMARY,
            2,
            SharedItem::Summary {
                session_id: Uuid::from_u128(SESSION),
                summary_id: Uuid::from_u128(7007),
                output: reference.clone(),
                inputs: vec![DerivativeInput::Material {
                    material_id: Uuid::from_u128(PRIVATE_MATERIAL),
                    version: 1,
                }],
            },
        ),
        world_fact(DomainEvent::ShareStopped(ShareStopped {
            schema_version: 1,
            share_id: Uuid::from_u128(SHARE_PRIVATE),
            topic_id: topic,
            stopped_by: Uuid::from_u128(2),
        })),
        world_fact(DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
            schema_version: 1,
            material_id: Uuid::from_u128(PRIVATE_MATERIAL),
            topic_id: topic,
            withdrawn_by: Uuid::from_u128(2),
            reason: reference.clone(),
        })),
        world_fact(DomainEvent::MaterialAccessLost(MaterialAccessLost {
            schema_version: 1,
            material_id: Uuid::from_u128(PUBLIC_MATERIAL),
            topic_id: topic,
            reported_by: Uuid::from_u128(2),
            reason: reference.clone(),
        })),
        world_fact(DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
            schema_version: 1,
            topic_id: topic,
            member_id: Uuid::from_u128(4),
        })),
        // Controls: a comment is never judged; a registration of another topic.
        world_fact(DomainEvent::CommentAdded(
            ideapot_application::CommentAdded {
                comment_id: 1,
                author_id: Uuid::from_u128(2).to_string(),
                body: "control".into(),
                reputation_score: ideapot_kernel::Decimal::new(100, 0),
                parent_id: None,
                visibility: ideapot_application::CommentVisibility::Public,
            },
        )),
    ]);
    renumbered(events)
}

/// The world as principal `viewer` sees it. State A is the ledger before the
/// removal of member 4 and the stop of the 2-to-1 share; state B is after it
/// (the history gains both and the facts lose member 4).
fn world_state(
    events: &[SequencedEvent],
    after_revocation: bool,
    viewer: u128,
) -> (Arc<SseState>, Arc<NotificationReads>) {
    let head = events.len() as u64;
    let (state, _, reads) = fixture_as(events.to_vec(), head, viewer);
    let topic = Uuid::from_u128(100);
    let history: Vec<RecordedDomainEvent> = events
        .iter()
        .filter(|event| {
            ideapot_application::notification_topic(&event.recorded.event) == Some(topic)
        })
        .filter(|event| {
            after_revocation
                || !matches!(
                    event.recorded.event,
                    DomainEvent::TopicMemberRemoved(_) | DomainEvent::ShareStopped(_)
                )
        })
        .map(|event| event.recorded.clone())
        .collect();
    let mut members: std::collections::BTreeSet<Uuid> =
        [1, 2, 3, 4].into_iter().map(Uuid::from_u128).collect();
    if after_revocation {
        members.remove(&Uuid::from_u128(4));
    }
    let base = WorkbenchSnapshot {
        access: TopicAccessSnapshot {
            facts: TopicAccessFacts {
                topic_id: topic,
                members,
                related: [1, 3].into_iter().map(Uuid::from_u128).collect(),
                version: 1,
            },
            authorization_position: LedgerPosition(head),
        },
        events: history,
        handles: Default::default(),
        artifact_streams: Default::default(),
    };
    {
        let mut topics = reads.topics.lock();
        topics.clear();
        topics.insert(topic, base.clone());
        // Every other topic the page fixtures name judges the same facts.
        for event in events {
            if let Some(other) = ideapot_application::notification_topic(&event.recorded.event) {
                let mut clone = base.clone();
                clone.access.facts.topic_id = other;
                topics.entry(other).or_insert(clone);
            }
        }
    }
    reads.sessions.lock().insert(
        Uuid::from_u128(SESSION),
        (
            ideapot_application::AiSessionState {
                session_id: Uuid::from_u128(SESSION),
                topic_id: topic,
                owner_id: Uuid::from_u128(2),
                title: ContentRef {
                    content_id: Uuid::from_u128(902),
                    version: 1,
                },
                purpose: ContentRef {
                    content_id: Uuid::from_u128(902),
                    version: 1,
                },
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

/// Every judged page of the delivery path, concatenated.
async fn judged_pages(
    state: &SseState,
    principal: Uuid,
) -> (
    Vec<SequencedEvent>,
    Vec<Option<(NotificationDecision, Uuid)>>,
) {
    let mut cursor = LedgerPosition::ZERO;
    let mut events = Vec::new();
    let mut decisions = Vec::new();
    loop {
        let (page, page_decisions) =
            read_notification_page(state.reader.as_ref(), &state.access, principal, cursor)
                .await
                .unwrap();
        if page.events.is_empty() {
            return (events, decisions);
        }
        cursor = page.watermark;
        events.extend(page.events);
        decisions.extend(page_decisions);
    }
}

#[tokio::test]
async fn policy_snapshot_decisions_match_the_full_history_oracle_for_every_kind_and_viewer() {
    let events = world_events();
    let mut kinds = std::collections::BTreeSet::new();
    for after_revocation in [false, true] {
        for viewer in 1..=5 {
            let (state, reads) = world_state(&events, after_revocation, viewer);
            let principal = Uuid::from_u128(viewer);
            let (judged, decisions) = judged_pages(&state, principal).await;
            assert_eq!(judged.len(), events.len());
            let oracle = full_history_oracle(&reads, principal, &judged);
            for (index, (new, old)) in decisions.iter().zip(&oracle).enumerate() {
                assert_eq!(
                    new, old,
                    "viewer {viewer}, revoked {after_revocation}, event {index}: {:?}",
                    judged[index].recorded.event
                );
            }
            kinds.extend(
                oracle
                    .iter()
                    .flatten()
                    .map(|(decision, _)| format!("{decision:?}")),
            );
            assert_eq!(
                reads
                    .workbench_reads
                    .load(std::sync::atomic::Ordering::Relaxed),
                0
            );
        }
    }
    // The comparison is not vacuous: every notification kind is judged for
    // somebody in one of the two states.
    assert_eq!(
        kinds,
        [
            "AccessRecheck",
            "Topic",
            "Material",
            "Claim",
            "Share",
            "AiSession",
            "ExpertRequest",
            "Understanding",
            "Agreement",
            "Execution",
            "ParticipationScope",
            "ClientRelay",
            "Artifact",
            "Concept",
            "Delivery",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    );
}

#[tokio::test]
async fn delivered_frames_match_the_full_history_oracle_for_every_viewer_before_and_after_revocation(
) {
    let events = world_events();
    let codec = ChaChaCursorToken::new([7; 32]);
    let mut delivered_any = false;
    for after_revocation in [false, true] {
        for viewer in 1..=5 {
            let (state, reads) = world_state(&events, after_revocation, viewer);
            let principal = Uuid::from_u128(viewer);
            let mut expected = vec![(ChangeKind::AccessRecheck, None, LedgerPosition::ZERO)];
            for (event, decision) in events
                .iter()
                .zip(full_history_oracle(&reads, principal, &events))
            {
                if let Some((decision, topic_id)) = decision {
                    let kind = oracle_kind(decision);
                    expected.push((
                        kind.clone(),
                        (kind != ChangeKind::AccessRecheck).then_some(topic_id),
                        event.cursor,
                    ));
                }
            }
            let mut body = subscribe(Extension(state), resume(0))
                .await
                .unwrap()
                .into_response()
                .into_body()
                .into_data_stream();
            let mut frames = Vec::new();
            while let Ok(Some(chunk)) =
                tokio::time::timeout(Duration::from_millis(300), body.next()).await
            {
                let bytes = chunk.unwrap();
                let text = std::str::from_utf8(&bytes).unwrap();
                let data = text
                    .lines()
                    .find_map(|line| line.strip_prefix("data: "))
                    .unwrap();
                let frame: ChangeNotificationWire = serde_json::from_str(data).unwrap();
                frames.push((
                    frame.kind,
                    frame.topic_id,
                    codec.decode(&frame.cursor).unwrap(),
                ));
            }
            // The opening recheck carries the resume cursor, not a record's.
            assert_eq!(
                frames.first().map(|frame| (frame.0.clone(), frame.1)),
                Some((ChangeKind::AccessRecheck, None))
            );
            assert_eq!(
                frames[1..],
                expected[1..],
                "viewer {viewer}, revoked {after_revocation}"
            );
            delivered_any |= frames.len() > 1;
        }
    }
    assert!(delivered_any, "the frame comparison saw delivered frames");
}

#[tokio::test]
async fn notification_page_reads_one_policy_snapshot_per_topic_and_never_the_workbench_history() {
    let (state, reads) = blocked_delivery_fixture(false);
    let (page, decisions) = read_notification_page(
        state.reader.as_ref(),
        &state.access,
        Uuid::from_u128(1),
        LedgerPosition::ZERO,
    )
    .await
    .unwrap();
    // Topics 100 and 101 are mixed on one page of four events.
    assert_eq!(page.events.len(), 4);
    assert_eq!(decisions.iter().flatten().count(), 4);
    assert_eq!(
        reads
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[tokio::test]
async fn live_delivery_rechecks_each_candidate_with_one_policy_snapshot_and_never_the_workbench_history(
) {
    let candidates = 3;
    let (state, _, reads) = fixture(
        (1..=candidates)
            .map(|position| material(position, false))
            .collect(),
        candidates,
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
    for _ in 0..candidates {
        assert_eq!(
            next_notification(&mut body).await.kind,
            ChangeKind::Material
        );
    }
    // One read for the page, then one fresh read per candidate after its
    // queue slot was reserved.
    assert_eq!(
        reads
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        1 + candidates as usize
    );
    assert_eq!(
        reads
            .workbench_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
}

#[tokio::test]
async fn policy_snapshot_failure_closes_the_connection_and_replay_still_delivers_the_event() {
    let (state, _, reads) = fixture(vec![material(1, false)], 1);
    // The opening recheck needs no policy read; the first candidate's page
    // read is the first one and it fails.
    reads
        .policy_failure
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let mut body = subscribe(Extension(state.clone()), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let recheck = next_notification(&mut body).await;
    assert_eq!(recheck.kind, ChangeKind::AccessRecheck);
    // The body ends without the material: fail closed, no cursor advance.
    assert!(tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .unwrap()
        .is_none());
    assert!(
        reads
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed)
            >= 1
    );
    reads
        .policy_failure
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let mut headers = HeaderMap::new();
    headers.insert(
        LAST_EVENT_ID,
        HeaderValue::from_str(&recheck.cursor).unwrap(),
    );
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
    let replayed = next_notification(&mut resumed).await;
    assert_eq!(replayed.kind, ChangeKind::Material);
    assert_eq!(
        ChaChaCursorToken::new([7; 32])
            .decode(&replayed.cursor)
            .unwrap(),
        LedgerPosition(1)
    );
}

#[tokio::test]
async fn candidate_recheck_failure_closes_the_connection_without_delivering_it_and_replay_delivers_it(
) {
    let (state, _, reads) = fixture(vec![material(1, false), material(2, false)], 2);
    // Read 1 is the page's and succeeds; read 2 is the first candidate's fresh
    // read after its queue slot was reserved, and every later read fails too.
    reads
        .policy_failure_from_read
        .store(2, std::sync::atomic::Ordering::Relaxed);
    let mut body = subscribe(Extension(state.clone()), resume(0))
        .await
        .unwrap()
        .into_response()
        .into_body()
        .into_data_stream();
    let recheck = next_notification(&mut body).await;
    assert_eq!(recheck.kind, ChangeKind::AccessRecheck);
    // The candidate was judged visible by the page read, yet nothing reaches
    // the queue: the failed fresh read closes the connection.
    assert!(tokio::time::timeout(Duration::from_secs(1), body.next())
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        reads
            .policy_reads
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    reads
        .policy_failure_from_read
        .store(0, std::sync::atomic::Ordering::Relaxed);
    let mut headers = HeaderMap::new();
    headers.insert(
        LAST_EVENT_ID,
        HeaderValue::from_str(&recheck.cursor).unwrap(),
    );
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
    let codec = ChaChaCursorToken::new([7; 32]);
    for position in 1..=2 {
        let replayed = next_notification(&mut resumed).await;
        assert_eq!(replayed.kind, ChangeKind::Material);
        assert_eq!(
            codec.decode(&replayed.cursor).unwrap(),
            LedgerPosition(position)
        );
    }
}

/// An observation of the tracked Git document registered at position 1 by
/// member 2, recorded when only the reviewed commit's state changed or when
/// a newer text was found.
fn git_observation(
    position: u64,
    reviewed: ideapot_application::ReviewedAtSource,
) -> SequencedEvent {
    use ideapot_application::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, GitObjectId, GitPin,
        GitReference, GitSource, MaterialUpstreamChanged, OnlineFormat, SourceBoundary,
    };
    let reference = ContentRef {
        content_id: Uuid::from_u128(910),
        version: 1,
    };
    let id = |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("full id");
    let event = DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
        schema_version: 1,
        material_id: Uuid::from_u128(1),
        topic_id: Uuid::from_u128(100),
        observed_by: Uuid::from_u128(2),
        compared_version: 1,
        body: reference.clone(),
        connector: ConnectorSource {
            kind: ConnectorKind::Git,
            connection: "fake-git".into(),
            provider: reference.clone(),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: position as i64,
            version: Some(ConnectorVersion::GitCommit),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(ContentDigest::of(b"text")),
            issue: None,
            revision: Some(reference.clone()),
            grant: Some(Uuid::from_u128(902)),
            git: Some(GitSource {
                reference: GitReference::Branch(reference),
                pin: Some(GitPin {
                    commit: id("b"),
                    blob: id("c"),
                    committed_at_micros: 1,
                }),
            }),
            conversation: None,
        },
        reviewed_at_source: Some(reviewed),
    });
    let mut sequenced = online_material(position, false);
    sequenced.stream_version = position;
    sequenced.recorded.header.stream_id = Uuid::from_u128(1);
    sequenced.recorded.header.payload = canonicalize(&event);
    sequenced.recorded.event = event;
    sequenced
}

/// The tracked Git document member 2 registers: the history
/// [`git_observation`] continues, on the same connection, scope and pin.
fn git_material(position: u64) -> SequencedEvent {
    use ideapot_application::{ConnectorVersion, GitObjectId, GitPin, GitReference, GitSource};
    let mut sequenced = online_material(position, false);
    let DomainEvent::MaterialRegistered(event) = &mut sequenced.recorded.event else {
        unreachable!("material fixture")
    };
    let reference = ContentRef {
        content_id: Uuid::from_u128(910),
        version: 1,
    };
    let id = |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("full id");
    let connector = event.connector.as_mut().expect("online fixture");
    connector.kind = ideapot_application::ConnectorKind::Git;
    connector.connection = "fake-git".into();
    connector.version = Some(ConnectorVersion::GitCommit);
    connector.grant = Some(Uuid::from_u128(902));
    connector.git = Some(GitSource {
        reference: GitReference::Branch(reference),
        pin: Some(GitPin {
            commit: id("b"),
            blob: id("c"),
            committed_at_micros: 1,
        }),
    });
    let stored = sequenced.recorded.event.clone();
    sequenced.recorded.header.payload = canonicalize(&stored);
    sequenced
}

#[tokio::test]
async fn a_git_observation_notifies_only_its_registrant_once_each_even_for_a_status_only_change() {
    use ideapot_application::ReviewedAtSource::{Reachable, Unavailable};
    let events = || {
        vec![
            git_material(1),
            git_observation(2, Unavailable),
            git_observation(3, Reachable),
        ]
    };
    // The registrant is told of the registration and of each observation.
    let (state, _, _) = fixture_as(events(), 3, 2);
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
    for position in [1, 2, 3] {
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
    // Another member of the topic is told of none of them.
    let (state, _, _) = fixture_as(events(), 3, 1);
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
    assert!(tokio::time::timeout(Duration::from_millis(20), body.next())
        .await
        .is_err());
}

/// The facts connector attention items are made of, on the ledger of a shared
/// online material: no new notification kind and no new recipient. The
/// registrant hears of the registration, the observation, the loss and its
/// restoration; the member it is shared with hears of the share, the loss and
/// the restoration; another member hears of none of them.
#[tokio::test]
async fn connector_changes_reach_exactly_the_viewers_the_existing_rules_name() {
    use ideapot_application::{
        ItemShared, MaterialAccessLost, MaterialAccessRestored, ReviewedAtSource, SharedItem,
    };
    let topic = Uuid::from_u128(100);
    let material_id = Uuid::from_u128(1);
    let reason = ContentRef {
        content_id: Uuid::from_u128(906),
        version: 1,
    };
    let page = || {
        renumbered(vec![
            git_material(1),
            world_fact(DomainEvent::ItemShared(ItemShared {
                schema_version: 1,
                share_id: Uuid::from_u128(6_100),
                topic_id: topic,
                sharer: Uuid::from_u128(2),
                recipients: vec![Uuid::from_u128(3)],
                item: SharedItem::Material { material_id },
            })),
            git_observation(3, ReviewedAtSource::Unavailable),
            world_fact(DomainEvent::MaterialAccessLost(MaterialAccessLost {
                schema_version: 1,
                material_id,
                topic_id: topic,
                reported_by: Uuid::from_u128(2),
                reason: reason.clone(),
            })),
            world_fact(DomainEvent::MaterialAccessRestored(
                MaterialAccessRestored {
                    schema_version: 1,
                    material_id,
                    topic_id: topic,
                    restored_by: Uuid::from_u128(2),
                },
            )),
            other_topic_sentinel(6),
        ])
    };
    // What each member is told, by position: the registrant everything, the
    // member the copy is shared with the registration it can now see, the
    // share and the loss pair.
    let expected: [(u128, Vec<(u64, ChangeKind)>); 3] = [
        (
            2,
            vec![
                (1, ChangeKind::Material),
                (2, ChangeKind::Share),
                (3, ChangeKind::Material),
                (4, ChangeKind::Material),
                (5, ChangeKind::Material),
            ],
        ),
        (
            3,
            vec![
                (1, ChangeKind::Material),
                (2, ChangeKind::Share),
                (4, ChangeKind::Material),
                (5, ChangeKind::Material),
            ],
        ),
        (1, Vec::new()),
    ];
    for (viewer, told) in expected {
        let (state, _, reads) = fixture_as(page(), 6, viewer);
        reads
            .topics
            .lock()
            .get_mut(&topic)
            .unwrap()
            .access
            .facts
            .members
            .insert(Uuid::from_u128(3));
        set_two_topic_membership(&reads, false);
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
        for (position, kind) in told {
            let change = next_exact_notification(&mut body).await;
            assert_eq!(
                (decoded(&change), change.kind, change.topic_id),
                (LedgerPosition(position), kind, Some(topic)),
                "viewer {viewer}"
            );
        }
        // The fence proves nothing was skipped by timing alone.
        let fence = next_exact_notification(&mut body).await;
        assert_eq!(
            (decoded(&fence), fence.kind, fence.topic_id),
            (
                LedgerPosition(6),
                ChangeKind::Material,
                Some(Uuid::from_u128(101))
            ),
            "viewer {viewer}"
        );
    }
}
