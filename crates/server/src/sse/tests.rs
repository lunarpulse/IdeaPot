use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::Extension;
use axum::http::{header::CONTENT_TYPE, HeaderMap, HeaderValue};
use axum::response::IntoResponse;
use ideapot_application::ports::realtime::{EventScope, SequencedEvent};
use ideapot_application::ports::PresencePort;
use ideapot_application::services::authorization_filter::AllowAllAuthorizationFilter;
use ideapot_application::services::presence::LocalPresenceBus;
use ideapot_application::testkit::authorization_filter_stub::ScriptedAuthorizationFilter;
use ideapot_application::testkit::determinism_fakes::FakeClock;
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::testkit::presence_stub::ScriptedPresence;
use ideapot_application::testkit::realtime_reader_stub::ScriptedRealtimeEventReader;
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent,
};
use ideapot_kernel::Decimal;
use ideapot_wire::{
    ActorKindWire, ActorWire, DurableFrame, EphemeralFrame, PresenceStateWire, PresenceWire,
    RecordedEventWire, SseFrame, WIRE_SCHEMA_VERSION,
};

use super::{
    encode_frame, ephemeral_frame_has_no_commit_path, parse_last_event_id, post_presence,
    snapshot_presence_frames, subscribe, PresenceHeartbeatRequest, SseHub, SseSignal, SseState,
    LAST_EVENT_ID, SSE_PATH,
};

fn recorded_event(event_id: u64) -> RecordedEventWire {
    RecordedEventWire {
        event_id,
        stream_id: ideapot_kernel::Uuid::from_u128(31),
        schema_version: WIRE_SCHEMA_VERSION,
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: "member-1".to_owned(),
        },
        recorded_at: 1_700_000_000,
        kind: "CommentAdded".to_owned(),
        payload: serde_json::json!({"body": "hello"}),
        provenance_causation: None,
        cost: None,
        source_capability: None,
    }
}

fn recorded_domain_event() -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: 9,
        author_id: "member-1".to_owned(),
        body: "hello".to_owned(),
        reputation_score: Decimal::ONE,
        parent_id: None,
        visibility: CommentVisibility::Public,
    });
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: WIRE_SCHEMA_VERSION,
            event_id: 9,
            actor: Actor {
                kind: ActorKind::Human,
                id: "member-1".to_owned(),
            },
            recorded_at: 1_700_000_000,
            stream_id: ideapot_kernel::Uuid::from_u128(31),
            payload: canonicalize(&event),
        },
        event,
    }
}

fn sequenced(cursor: u64, stream_version: u64) -> SequencedEvent {
    let mut recorded = recorded_domain_event();
    recorded.header.event_id = cursor + 100;
    recorded.header.recorded_at = cursor as i64;
    SequencedEvent {
        cursor: ideapot_kernel::LedgerPosition(cursor),
        stream_version,
        recorded,
    }
}

fn state(events: Vec<SequencedEvent>, watermark: u64) -> Arc<SseState> {
    Arc::new(SseState::new(
        Arc::new(SseHub::new(4)),
        Arc::new(ScriptedRealtimeEventReader::new(events, watermark)),
    ))
}

#[test]
fn durable_frame_sets_cursor_as_sse_id() {
    let encoded = encode_frame(&SseFrame::Durable(DurableFrame::new(41, recorded_event(9))))
        .expect("durable frame should encode");

    assert_eq!(encoded.id.as_deref(), Some("41"));
    let decoded: SseFrame = serde_json::from_str(&encoded.data).expect("valid frame JSON");
    assert!(matches!(decoded, SseFrame::Durable(_)));
}

#[test]
fn ephemeral_frame_omits_sse_id() {
    let encoded = encode_frame(&SseFrame::Ephemeral(EphemeralFrame::Presence(
        PresenceWire {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "member-1".to_owned(),
            },
            actor_name: "Ada Lovelace".to_owned(),
            state: PresenceStateWire::Viewing,
            region_id: None,
        },
    )))
    .expect("ephemeral frame should encode");

    assert_eq!(encoded.id, None);
}

#[test]
fn hub_fans_out_to_all_connected_subscribers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let hub = SseHub::new(4);
        let mut first = hub.subscribe();
        let mut second = hub.subscribe();
        let frame = SseFrame::Durable(DurableFrame::new(41, recorded_event(9)));
        let signal = SseSignal::DurableDoorbell(41);

        assert_eq!(hub.publish(frame.clone()), 2);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), first.recv())
                .await
                .expect("first subscriber should receive promptly")
                .expect("first subscription should remain open"),
            signal
        );
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), second.recv())
                .await
                .expect("second subscriber should receive promptly")
                .expect("second subscription should remain open"),
            signal
        );
    });
}

#[test]
fn recorded_event_is_translated_and_published_with_global_cursor() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let hub = SseHub::new(4);
        let mut receiver = hub.subscribe();

        assert_eq!(
            hub.publish_recorded(41, &recorded_domain_event())
                .expect("recorded event should translate"),
            1
        );
        let frame = receiver
            .recv()
            .await
            .expect("subscriber should receive the durable frame");
        assert_eq!(frame, SseSignal::DurableDoorbell(41));
    });
}

#[test]
fn route_contract_is_event_stream_at_single_path() {
    assert_eq!(SSE_PATH, "/api/events");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let state = state(Vec::new(), 0);
        let response = subscribe(Extension(state), HeaderMap::new())
            .await
            .expect("subscription should open")
            .into_response();
        assert_eq!(
            response
                .headers()
                .get(CONTENT_TYPE)
                .expect("SSE response should declare a content type"),
            "text/event-stream"
        );
    });
}

#[test]
fn last_event_id_replays_exactly_the_committed_gap() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let state = state(vec![sequenced(2, 1), sequenced(4, 2)], 4);
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("2"));
        let response = subscribe(Extension(Arc::clone(&state)), headers)
            .await
            .expect("valid Last-Event-ID should open replay")
            .into_response();
        drop(state);

        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1_024)
            .await
            .expect("finite replay response should render");
        let text = String::from_utf8(bytes.to_vec()).expect("SSE must be UTF-8");
        assert!(text.contains("id: 4\n"), "{text}");
        assert!(!text.contains("id: 2\n"), "{text}");
        assert!(!text.contains("id: 3\n"), "{text}");
        assert!(text.contains(r#""cursor":4"#), "{text}");
        assert!(text.contains(r#""event_id":104"#), "{text}");
    });
}

#[test]
fn malformed_last_event_id_is_rejected_without_fabricating_a_cursor() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("not-a-cursor"));
        let error = match subscribe(Extension(state(Vec::new(), 0)), headers).await {
            Ok(_) => panic!("malformed cursor must fail closed"),
            Err(error) => error,
        };
        assert_eq!(error, axum::http::StatusCode::BAD_REQUEST);
    });
}

#[test]
fn durable_live_frame_is_only_a_doorbell_and_store_replay_is_truth() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let reader = Arc::new(ScriptedRealtimeEventReader::new(
            vec![sequenced(2, 1), sequenced(4, 2)],
            2,
        ));
        let state = Arc::new(SseState::new(Arc::new(SseHub::new(4)), reader.clone()));
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("2"));
        let response = subscribe(Extension(Arc::clone(&state)), headers)
            .await
            .expect("subscription should open")
            .into_response();

        reader.set_watermark(4);
        assert_eq!(state.hub().ring(4), 1);
        drop(state);
        drop(reader);

        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1_024)
            .await
            .expect("finite response should render");
        let text = String::from_utf8(bytes.to_vec()).expect("SSE must be UTF-8");
        assert!(text.contains(r#""event_id":104"#), "{text}");
    });
}

#[test]
fn last_event_id_respects_postgres_bigint_bounds() {
    let mut headers = HeaderMap::new();
    headers.insert(
        LAST_EVENT_ID,
        HeaderValue::from_str(&i64::MAX.to_string()).expect("valid header"),
    );
    assert_eq!(parse_last_event_id(&headers), Ok(i64::MAX as u64));

    headers.insert(
        LAST_EVENT_ID,
        HeaderValue::from_str(&(u64::try_from(i64::MAX).unwrap() + 1).to_string())
            .expect("valid header"),
    );
    assert_eq!(
        parse_last_event_id(&headers),
        Err(axum::http::StatusCode::BAD_REQUEST)
    );
    headers.insert(
        LAST_EVENT_ID,
        HeaderValue::from_str(&u64::MAX.to_string()).expect("valid header"),
    );
    assert_eq!(
        parse_last_event_id(&headers),
        Err(axum::http::StatusCode::BAD_REQUEST)
    );
}

#[test]
fn periodic_reconcile_recovers_a_missed_doorbell() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let reader = Arc::new(ScriptedRealtimeEventReader::new(
            vec![sequenced(2, 1), sequenced(4, 2)],
            2,
        ));
        let state = Arc::new(SseState::new_with_reconcile_interval(
            Arc::new(SseHub::new(4)),
            reader.clone(),
            Duration::from_millis(1),
        ));
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("2"));
        let response = subscribe(Extension(Arc::clone(&state)), headers)
            .await
            .expect("subscription should open")
            .into_response();

        reader.set_watermark(4);
        let body = tokio::spawn(async move {
            axum::body::to_bytes(response.into_body(), 64 * 1_024)
                .await
                .expect("finite response should render")
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(state);
        drop(reader);

        let bytes = body.await.expect("body task should complete");
        let text = String::from_utf8(bytes.to_vec()).expect("SSE must be UTF-8");
        assert!(text.contains("id: 4\n"), "{text}");
        assert!(text.contains(r#""event_id":104"#), "{text}");
    });
}

#[test]
fn every_subscription_resolves_and_applies_authorized_scope() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let filter = Arc::new(ScriptedAuthorizationFilter::allow(EventScope::Streams(
            BTreeSet::new(),
        )));
        let state = Arc::new(SseState::new_with_authorization(
            Arc::new(SseHub::new(4)),
            Arc::new(ScriptedRealtimeEventReader::new(vec![sequenced(2, 1)], 2)),
            Arc::new(DevStubIdentity::new("member-1")),
            filter.clone(),
        ));

        let response = subscribe(Extension(state), HeaderMap::new())
            .await
            .expect("authorized subscription should open")
            .into_response();
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1_024)
            .await
            .expect("finite response should render");
        let text = String::from_utf8(bytes.to_vec()).expect("SSE must be UTF-8");

        assert_eq!(filter.calls(), 1);
        assert!(!text.contains(r#""cursor":2"#), "{text}");
    });
}

#[test]
fn unauthenticated_subscription_fails_before_scope_or_store_read() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let result = subscribe(
            Extension(Arc::new(SseState::new_with_authorization(
                Arc::new(SseHub::new(4)),
                Arc::new(ScriptedRealtimeEventReader::new(vec![sequenced(2, 1)], 2)),
                Arc::new(DevStubIdentity::unauthenticated()),
                Arc::new(AllowAllAuthorizationFilter),
            ))),
            HeaderMap::new(),
        )
        .await;
        match result {
            Ok(_) => panic!("unauthenticated subscription must fail closed"),
            Err(status) => assert_eq!(status, axum::http::StatusCode::UNAUTHORIZED),
        }
    });
}

#[test]
fn stale_last_event_id_returns_terminal_no_content() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        // watermark (4) precedes the client's cursor (5): the Last-Event-ID
        // points past the commit-safe frontier and cannot be honored. The
        // stream must fail closed with a terminal 204 — never silently clamp.
        let state = state(Vec::new(), 4);
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("5"));
        let error = match subscribe(Extension(state), headers).await {
            Ok(_) => panic!("stale cursor must fail closed, not open a stream"),
            Err(error) => error,
        };
        assert_eq!(error, axum::http::StatusCode::NO_CONTENT);
    });
}

#[test]
fn integrity_failure_returns_internal_server_error_not_no_content() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        // A broken per-stream chain (stream_version jumps 1 → 3, skipping 2)
        // is an integrity failure, not a stale cursor. It must surface as 500,
        // distinct from the terminal 204 used for stale bounds.
        let state = state(vec![sequenced(2, 1), sequenced(4, 3)], 4);
        let error = match subscribe(Extension(state), HeaderMap::new()).await {
            Ok(_) => panic!("integrity failure must not open a stream"),
            Err(error) => error,
        };
        assert_eq!(error, axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    });
}

fn presence_enabled_state(
    hub: Arc<SseHub>,
    presence: Arc<ScriptedPresence>,
    now_millis: i64,
) -> Arc<SseState> {
    let bus_hub = Arc::clone(&hub);
    let bus = Arc::new(LocalPresenceBus::new(move |presence| {
        bus_hub.publish(SseFrame::Ephemeral(EphemeralFrame::Presence(presence)))
    }));
    Arc::new(SseState::new_with_presence(
        hub,
        Arc::new(ScriptedRealtimeEventReader::new(Vec::new(), 0)),
        Arc::new(DevStubIdentity::new("member-1")),
        Arc::new(AllowAllAuthorizationFilter),
        presence,
        bus,
        Arc::new(FakeClock::new(now_millis)),
    ))
}

#[tokio::test]
async fn subscription_sends_fresh_presence_snapshot_without_resume_id() {
    let presence = Arc::new(ScriptedPresence::default());
    presence
        .upsert_heartbeat(ideapot_application::ports::PresenceEntry {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "member-1".to_owned(),
            },
            actor_name: "Ada Lovelace".to_owned(),
            region_id: Some("region-a".to_owned()),
            reported_state: PresenceStateWire::Viewing,
            last_heartbeat_at: 1_000,
        })
        .await
        .expect("presence fixture");
    let state = presence_enabled_state(Arc::new(SseHub::new(4)), presence.clone(), 31_000);
    let mut headers = HeaderMap::new();
    headers.insert(LAST_EVENT_ID, HeaderValue::from_static("0"));
    let response = subscribe(Extension(Arc::clone(&state)), headers)
        .await
        .expect("subscription")
        .into_response();

    drop(state);
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1_024)
        .await
        .expect("finite presence snapshot");
    let text = String::from_utf8(bytes.to_vec()).expect("SSE UTF-8");

    assert_eq!(presence.snapshot_calls(), 1);
    assert!(!text.contains("id: "), "{text}");
    assert!(text.contains(r#""frame_type":"ephemeral""#), "{text}");
    assert!(text.contains(r#""state":"away""#), "{text}");
    assert!(text.contains(r#""actor_name":"Ada Lovelace""#), "{text}");
}

#[tokio::test]
async fn heartbeat_post_upserts_then_broadcasts_without_a_cursor() {
    let hub = Arc::new(SseHub::new(4));
    let mut receiver = hub.subscribe();
    let presence = Arc::new(ScriptedPresence::default());
    let state = presence_enabled_state(Arc::clone(&hub), presence.clone(), 5_000);

    let status = post_presence(
        Extension(state),
        axum::Json(PresenceHeartbeatRequest {
            actor_name: "Ada Lovelace".to_owned(),
            region_id: Some("region-a".to_owned()),
            state: PresenceStateWire::Active,
        }),
    )
    .await
    .expect("fire-and-forget heartbeat");

    assert_eq!(status, axum::http::StatusCode::NO_CONTENT);
    assert_eq!(presence.upsert_calls(), 1);
    let signal = receiver.recv().await.expect("presence broadcast");
    let SseSignal::Ephemeral(EphemeralFrame::Presence(frame)) = signal else {
        panic!("heartbeat must use the ephemeral presence rail");
    };
    assert_eq!(frame.actor_name, "Ada Lovelace");
    assert_eq!(frame.region_id.as_deref(), Some("region-a"));
}

#[tokio::test]
async fn unauthenticated_presence_heartbeat_is_rejected_without_side_effects() {
    let hub = Arc::new(SseHub::new(4));
    let mut receiver = hub.subscribe();
    let presence = Arc::new(ScriptedPresence::default());
    let bus_hub = Arc::clone(&hub);
    let bus = Arc::new(LocalPresenceBus::new(move |presence| {
        bus_hub.publish(SseFrame::Ephemeral(EphemeralFrame::Presence(presence)))
    }));
    let state = Arc::new(SseState::new_with_presence(
        hub,
        Arc::new(ScriptedRealtimeEventReader::new(Vec::new(), 0)),
        Arc::new(DevStubIdentity::unauthenticated()),
        Arc::new(AllowAllAuthorizationFilter),
        presence.clone(),
        bus,
        Arc::new(FakeClock::new(5_000)),
    ));

    let result = post_presence(
        Extension(state),
        axum::Json(PresenceHeartbeatRequest {
            actor_name: "Unauthenticated".to_owned(),
            region_id: None,
            state: PresenceStateWire::Active,
        }),
    )
    .await;

    assert_eq!(result, Err(axum::http::StatusCode::UNAUTHORIZED));
    assert_eq!(presence.upsert_calls(), 0);
    assert!(receiver.try_recv().is_err());
}

#[test]
fn ephemeral_frame_no_commit_structural_gate_has_durable_positive_control() {
    let frames = snapshot_presence_frames(ideapot_application::ports::PresenceSnapshot {
        entries: vec![ideapot_application::ports::PresenceEntry {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "member-1".to_owned(),
            },
            actor_name: "Ada Lovelace".to_owned(),
            region_id: None,
            reported_state: PresenceStateWire::Active,
            last_heartbeat_at: 0,
        }],
        observed_at: 121_000,
    });

    assert_eq!(frames.len(), 1);
    assert!(frames.iter().all(ephemeral_frame_has_no_commit_path));
    let durable = SseFrame::Durable(DurableFrame::new(41, recorded_event(9)));
    assert!(
        !ephemeral_frame_has_no_commit_path(&durable),
        "the durable positive control must retain its resumable commit cursor"
    );
}
