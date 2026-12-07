// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Work mode is presentation, never a command or read authorization input.
#![cfg(feature = "server")]

use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use ideapot_application::{
    handle_membership, handle_open_topic,
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    MembershipAction, MembershipRequest, OpenTopicRequest, Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::app_state::{init_app_state, AppState};
use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};
use serde::Serialize;
use std::sync::Arc;
use tower::ServiceExt;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn sse_state() -> Arc<ideapot_server::sse::SseState> {
    let (_, reader) = make_in_memory_ledger();
    Arc::new(ideapot_server::sse::SseState::new(
        Arc::new(ideapot_server::sse::SseHub::default()),
        Arc::new(reader),
        Arc::new(RequestIdentity),
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default()),
        Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
    ))
}

#[derive(Serialize)]
struct Submit<'a> {
    request: &'a WorkbenchCommandWire,
}
#[derive(Serialize)]
struct Read {
    topic_id: String,
    minimum: Option<String>,
}

/// Dioxus hashes implicit server paths. Resolve the registered transport,
/// rather than reimplementing its build-specific hash.
fn endpoint(prefix: &str) -> &'static str {
    let mut routes = dioxus::server::inventory::iter::<dioxus::server::ServerFunction>
        .into_iter()
        .filter(|route| {
            route
                .path()
                .strip_prefix(prefix)
                .is_some_and(|suffix| suffix.bytes().all(|byte| byte.is_ascii_digit()))
        });
    let path = routes.next().expect("registered endpoint").path();
    assert!(routes.next().is_none(), "one exact endpoint for {prefix}");
    path
}

async fn post(
    router: &Router,
    who: Uuid,
    path: &str,
    cookie: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        // Production authentication supplies both the task-local principal
        // and this extension; Dioxus dispatch may cross a task boundary.
        .extension(actor(who));
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    let response = with_request_principal(
        Some(actor(who)),
        router
            .clone()
            .oneshot(request.body(Body::from(body)).expect("request")),
    )
    .await
    .expect("infallible router");
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, body.to_vec())
}

struct PublicDirectory {
    path: std::path::PathBuf,
    previous: Option<std::ffi::OsString>,
}
impl PublicDirectory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("ideapot-work-mode-{}", Uuid::now_v7()));
        std::fs::DirBuilder::new()
            .create(&path)
            .expect("public directory");
        let previous = std::env::var_os("DIOXUS_PUBLIC_PATH");
        std::env::set_var("DIOXUS_PUBLIC_PATH", &path);
        Self { path, previous }
    }
}
impl Drop for PublicDirectory {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            std::env::set_var("DIOXUS_PUBLIC_PATH", previous);
        } else {
            std::env::remove_var("DIOXUS_PUBLIC_PATH");
        }
        std::fs::remove_dir(&self.path).expect("remove public directory");
    }
}

#[test]
fn work_mode_cookies_never_change_member_commands_or_outsider_refusals() {
    let _public = PublicDirectory::new();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let owner = Uuid::from_u128(20);
            let member = Uuid::from_u128(21);
            let outsider = Uuid::from_u128(22);
            let store = Arc::new(MemoryCommitPort::default());
            store.set_handle(owner, "owner");
            store.set_handle(member, "member");
            let ids = FakeId::new(100, 1000);
            let clock = Arc::new(FakeClock::new(1_700_000_000_000));
            let topic = handle_open_topic(
                store.as_ref(),
                &ids,
                clock.as_ref(),
                &actor(owner),
                OpenTopicRequest {
                    command_id: Uuid::now_v7(),
                    title: "Mode-independent access".into(),
                    purpose: "Read and contribute".into(),
                },
            )
            .await
            .expect("open topic")
            .topic_id;
            handle_membership(
                store.as_ref(),
                store.clone(),
                &ids,
                clock.as_ref(),
                &actor(owner),
                MembershipRequest {
                    command_id: Uuid::now_v7(),
                    topic_id: topic,
                    member_id: member,
                    action: MembershipAction::Admit,
                },
            )
            .await
            .expect("admit member");
            let (writer, reader) = make_in_memory_ledger();
            init_app_state(AppState {
                ledger_writer: Box::new(writer),
                ledger_reader: Box::new(reader),
                renderer: Box::new(StubContentRenderPort::new()),
                acquisition: Box::new(AcquisitionStub::with_error(
                    ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                        "unused".into(),
                    ),
                )),
                id_port: Box::new(FakeId::new(500, 5000)),
                clock_port: clock,
                identity: Box::new(RequestIdentity),
                cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
                topic_commit: Some(store.clone()),
                topic_content: Some(store.clone()),
                blob_store: Some(Arc::new(
                    ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                )),
                topic_access: Some(store.clone()),
                topic_list: None,
                workbench_read: Some(store),
                data_processing_read: None,
                ai_session_read: None,
                ai_model: None,
                ai_model_id: None,
                ai_question_limit: None,
                ai_context_input_budget: None,
                ai_stage_hook: None,
                durable_doorbell: Arc::new(|_| {}),
                extraction: Some(Arc::new(
                    ideapot_application::testkit::extraction_stub::StubExtractionPort::new(),
                )),
                connector: None,
            });
            let router = ideapot_server::app_router_with_state(sse_state());
            let submit_path = endpoint("/api/submit_workbench");
            let read_path = endpoint("/api/read_topic_workbench_reflected");
            // The same registered read succeeds for a member, so an outsider's
            // equal refusals cannot accidentally be four equal missing routes.
            let (status, body) = post(
                &router,
                member,
                read_path,
                None,
                serde_json::to_vec(&Read {
                    topic_id: topic.to_string(),
                    minimum: None,
                })
                .expect("read JSON"),
            )
            .await;
            assert_eq!(
                status,
                StatusCode::OK,
                "member read: {}",
                String::from_utf8_lossy(&body)
            );
            let _: ideapot_wire::ReflectedReadWire<ideapot_wire::workbench::TopicWorkbenchWire> =
                serde_json::from_slice(&body).expect("member reflected read");
            let mut command_refusal = None;
            let mut read_refusal = None;
            let mut statements = Vec::new();
            for (index, cookie) in [
                None,
                Some("ip_work_mode=full"),
                Some("ip_work_mode=simple"),
                Some("ip_work_mode=bogus"),
            ]
            .into_iter()
            .enumerate()
            {
                let statement = format!("Invariant for cookie {index}");
                let request = WorkbenchCommandWire {
                    command_id: Uuid::now_v7(),
                    topic_id: topic,
                    action: WorkbenchActionWire::ProposeInvariant {
                        statement: statement.clone(),
                        source: "Member contribution".into(),
                        applicability: "This topic".into(),
                    },
                };
                let body = serde_json::to_vec(&Submit { request: &request }).expect("submit JSON");
                let (status, bytes) = post(&router, member, submit_path, cookie, body).await;
                assert_eq!(
                    status,
                    StatusCode::OK,
                    "member cookie {cookie:?}: {}",
                    String::from_utf8_lossy(&bytes)
                );
                let _: WorkbenchResultWire = serde_json::from_slice(&bytes).expect("member result");
                statements.push(statement);
                let outsider_request = WorkbenchCommandWire {
                    command_id: Uuid::now_v7(),
                    ..request
                };
                let refused = post(
                    &router,
                    outsider,
                    submit_path,
                    cookie,
                    serde_json::to_vec(&Submit {
                        request: &outsider_request,
                    })
                    .expect("submit JSON"),
                )
                .await;
                assert!(
                    !refused.0.is_success(),
                    "outsider cannot submit: {refused:?}"
                );
                if let Some(first) = &command_refusal {
                    assert_eq!(&refused, first, "cookie {cookie:?}");
                } else {
                    command_refusal = Some(refused);
                }
                let refused = post(
                    &router,
                    outsider,
                    read_path,
                    cookie,
                    serde_json::to_vec(&Read {
                        topic_id: topic.to_string(),
                        minimum: None,
                    })
                    .expect("read JSON"),
                )
                .await;
                assert!(!refused.0.is_success(), "outsider cannot read: {refused:?}");
                if let Some(first) = &read_refusal {
                    assert_eq!(&refused, first, "cookie {cookie:?}");
                } else {
                    read_refusal = Some(refused);
                }
            }
            let read = with_request_principal(
                Some(actor(owner)),
                ideapot_web::workbench::read_topic_workbench(topic.to_string()),
            )
            .await
            .expect("owner read");
            assert_eq!(read.invariants.len(), 4);
            for statement in statements {
                assert!(read
                    .invariants
                    .iter()
                    .any(|invariant| invariant.statement == statement));
            }
        });
}
