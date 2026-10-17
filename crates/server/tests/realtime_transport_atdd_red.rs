// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ATDD P1 acceptance scenarios — Story 3.1 real-time projection transport.
//!
//! These scenarios were RED before the transport spine existed. They remain
//! default-off behind `atdd_red` as executable acceptance contracts.

#![cfg(feature = "atdd_red")]
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Extension;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::IntoResponse;
use ideapot_application::ports::delivery_fault::DeliveryFault;
use ideapot_application::ports::realtime::SequencedEvent;
use ideapot_application::services::artifact_handler::{
    handle_import_artifact, ArtifactCommandInput,
};
use ideapot_application::testkit::acquisition_stub::AcquisitionStub;
use ideapot_application::testkit::delivery_fault_stub::ScriptedDeliveryFaultPort;
use ideapot_application::testkit::determinism_fakes::{FakeClock, FakeId};
use ideapot_application::testkit::fakes::{make_in_memory_ledger, InMemoryLedgerReader};
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::testkit::realtime_reader_stub::ScriptedRealtimeEventReader;
use ideapot_application::testkit::render_stub::StubContentRenderPort;
use ideapot_application::{
    canonicalize, compute_span_anchors, AcquisitionRequest, Actor, ActorKind, CommentAdded,
    CommentVisibility, DomainEvent, EventHeader, RecordedDomainEvent, SourceKind, Uuid,
};
use ideapot_kernel::{canonical::Hash, Decimal};
use ideapot_server::realtime_truth::run_realtime_truth_harness;
use ideapot_server::sse::{subscribe, SseHub, SseState, LAST_EVENT_ID};
use ideapot_web::app_state::{init_app_state, AppState};
use ideapot_web::routes::{post_comment, TextPositionPayload, TextQuotePayload};
use ideapot_wire::SseFrame;

fn sequenced(cursor: u64, stream_id: Uuid, stream_version: u64) -> SequencedEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: cursor,
        author_id: "atdd-member".to_owned(),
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
                event_id: cursor + 100,
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "atdd-member".to_owned(),
                },
                recorded_at: cursor as i64,
                stream_id,
                payload: canonicalize(&event),
            },
            event,
        },
    }
}

async fn sse_text(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1_024)
        .await
        .expect("finite SSE response should render");
    String::from_utf8(bytes.to_vec()).expect("SSE must be UTF-8")
}

async fn initialize_post_comment_state() -> (Arc<SseHub>, InMemoryLedgerReader, String, String) {
    let artifact_id = Uuid::from_u128(301);
    let markdown = "# Transport ATDD\n\nShared document body.";
    let (ledger_writer, ledger_reader) = make_in_memory_ledger();
    let acquisition = AcquisitionStub::with_body_and_hash(markdown, Hash::from_bytes([3; 32]));

    handle_import_artifact(
        &ledger_writer,
        &ledger_reader,
        &acquisition,
        ArtifactCommandInput {
            stream_id: artifact_id,
            command_id: Uuid::from_u128(302),
            artifact_id,
            actor: Actor {
                kind: ActorKind::Human,
                id: "atdd-member".to_owned(),
            },
            event_id_start: 1,
            recorded_at: 0,
            source: AcquisitionRequest {
                source_kind: SourceKind::LocalFile,
                uri: "memory://transport-atdd.md".to_owned(),
            },
        },
    )
    .await
    .expect("fixture artifact should append");

    let anchor_id = compute_span_anchors(markdown)
        .first()
        .expect("fixture markdown should have an anchor")
        .anchor_id
        .clone();
    let hub = Arc::new(SseHub::default());
    let doorbell_hub = Arc::downgrade(&hub);
    init_app_state(AppState {
        ledger_writer: Box::new(ledger_writer),
        ledger_reader: Box::new(ledger_reader.clone()),
        renderer: Box::new(StubContentRenderPort::new()),
        acquisition: Box::new(acquisition),
        id_port: Box::new(FakeId::new(2, 1_000)),
        clock_port: Box::new(FakeClock::new(1_700_000_000)),
        identity: Box::new(DevStubIdentity::new("atdd-member")),
        durable_doorbell: Arc::new(move |cursor| {
            if let Some(hub) = doorbell_hub.upgrade() {
                let _ = hub.ring(cursor);
            }
        }),
    });

    (hub, ledger_reader, artifact_id.to_string(), anchor_id)
}

#[test]
fn p1_ac1_posted_comment_reaches_sse_as_a_durable_frame() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let (hub, ledger_reader, artifact_id, anchor_id) = initialize_post_comment_state().await;
        let state = Arc::new(SseState::new(
            Arc::clone(&hub),
            Arc::new(ledger_reader.clone()),
        ));
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("1"));
        let response = subscribe(Extension(Arc::clone(&state)), headers)
            .await
            .expect("subscription should open before the comment is posted")
            .into_response();

        post_comment(
            artifact_id,
            "Other member's durable comment".to_owned(),
            anchor_id,
            TextQuotePayload {
                exact: "Shared document body.".to_owned(),
                prefix: "# Transport ATDD\n\n".to_owned(),
                suffix: String::new(),
            },
            TextPositionPayload { start: 0, end: 21 },
            None,
        )
        .await
        .expect("POST command should commit");

        drop(state);
        drop(hub);
        drop(ledger_reader);
        let text = sse_text(response).await;
        let encoded = text
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .expect("durable SSE frame should have data");
        let frame: SseFrame = serde_json::from_str(encoded).expect("SSE payload should be a frame");

        assert!(text.contains("id: 2\n"), "{text}");
        let SseFrame::Durable(frame) = frame else {
            panic!("comment must be delivered as a durable frame");
        };
        assert_eq!(frame.cursor, 2);
        assert_eq!(frame.event.event_id, 2);
        assert_eq!(
            frame.event.payload["body"],
            serde_json::Value::String("Other member's durable comment".to_owned())
        );
    });
}

#[test]
fn p1_ac2_last_event_id_replays_only_the_committed_gap() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let stream = Uuid::from_u128(303);
        let reader = Arc::new(ScriptedRealtimeEventReader::new(
            vec![sequenced(2, stream, 1), sequenced(4, stream, 2)],
            4,
        ));
        let state = Arc::new(SseState::new(Arc::new(SseHub::default()), reader.clone()));
        let mut headers = HeaderMap::new();
        headers.insert(LAST_EVENT_ID, HeaderValue::from_static("2"));
        let response = subscribe(Extension(Arc::clone(&state)), headers)
            .await
            .expect("valid Last-Event-ID should open replay")
            .into_response();

        drop(state);
        drop(reader);
        let text = sse_text(response).await;

        assert!(text.contains("id: 4\n"), "{text}");
        assert!(!text.contains("id: 2\n"), "{text}");
        assert!(!text.contains("id: 3\n"), "{text}");
        assert!(text.contains(r#""cursor":4"#), "{text}");
        assert!(text.contains(r#""event_id":104"#), "{text}");
    });
}

#[test]
fn p1_ac3_reconcile_recovers_when_no_doorbell_arrives() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        let stream = Uuid::from_u128(304);
        let reader = Arc::new(ScriptedRealtimeEventReader::new(
            vec![sequenced(2, stream, 1), sequenced(4, stream, 2)],
            2,
        ));
        let state = Arc::new(SseState::new_with_reconcile_interval(
            Arc::new(SseHub::default()),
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
        let body = tokio::spawn(sse_text(response));
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(state);
        drop(reader);
        let text = body.await.expect("body task should complete");

        assert!(text.contains("id: 4\n"), "{text}");
        assert!(text.contains(r#""event_id":104"#), "{text}");
    });
}

#[test]
fn p1_ac4_state_converges_within_realtime_budgets_under_loss() {
    let mut script = vec![DeliveryFault::Pass; 2_000];
    for index in (19..script.len()).step_by(20) {
        script[index] = DeliveryFault::Delay { millis: 350 };
    }
    for index in (36..script.len()).step_by(37) {
        script[index] = DeliveryFault::Reorder;
    }
    script[1_999] = DeliveryFault::Drop;
    let report = run_realtime_truth_harness(&ScriptedDeliveryFaultPort::new(script));

    assert!(report.sample_n >= 10_000);
    assert_eq!(report.sessions, 3);
    assert_eq!(report.active_editors_per_session, 50);
    assert_eq!(report.observers_per_session, 100);
    assert!(report.connections_per_server <= 500);
    assert!(report.propagation_p95_ms <= 500);
    assert!(report.propagation_p99_ms <= 1_000);
    assert!(report.reconnect_catchup_p95_ms <= 2_000);
    assert!(report.dropped_attempts.saturating_mul(1_000) < report.sample_n);
    assert!(report.last_event_id_gap_free);
    assert!(report.state_converged);
}
