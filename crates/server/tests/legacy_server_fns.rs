// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The previous-generation `/session` screen's server functions (P7, D32) are
//! not registered: the runtime's registration list has none of them, and a
//! request to what their path would be gets the response of any other path
//! that is not registered.
#![cfg(feature = "server")]

use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    Principal,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::app_state::{init_app_state, AppState};
use std::sync::Arc;
use tower::ServiceExt;

/// The functions only the previous-generation screen used.
const LEGACY: [&str; 5] = [
    "load_artifact",
    "import_artifact",
    "post_comment",
    "load_comments",
    "preview_comment",
];

/// Dioxus appends a decimal hash to an implicit server function's name.
fn registered(name: &str) -> Vec<&'static str> {
    let prefix = format!("/api/{name}");
    dioxus::server::inventory::iter::<dioxus::server::ServerFunction>
        .into_iter()
        .map(|route| route.path())
        .filter(|path| {
            path.strip_prefix(prefix.as_str())
                .is_some_and(|suffix| suffix.bytes().all(|byte| byte.is_ascii_digit()))
        })
        .collect()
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

async fn post(router: &Router, who: &Principal, path: &str, body: &str) -> (StatusCode, Vec<u8>) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .extension(who.clone())
        .body(Body::from(body.to_owned()))
        .expect("request");
    let response = with_request_principal(Some(who.clone()), router.clone().oneshot(request))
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
}
impl PublicDirectory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("ideapot-legacy-fns-{}", Uuid::now_v7()));
        std::fs::DirBuilder::new()
            .create(&path)
            .expect("public directory");
        std::env::set_var("DIOXUS_PUBLIC_PATH", &path);
        Self { path }
    }
}
impl Drop for PublicDirectory {
    fn drop(&mut self) {
        std::env::remove_var("DIOXUS_PUBLIC_PATH");
        std::fs::remove_dir(&self.path).expect("remove public directory");
    }
}

#[test]
fn no_previous_generation_server_function_is_registered_and_their_paths_answer_like_any_unknown_path(
) {
    // Product functions are registered, so the empty result below means
    // something.
    for control in ["open_topic", "list_topics_reflected", "ask_topic_ai"] {
        assert_eq!(registered(control).len(), 1, "{control} is registered once");
    }
    for name in LEGACY {
        assert_eq!(registered(name), Vec::<&str>::new(), "{name} is registered");
    }

    let _public = PublicDirectory::new();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let who = Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(20).to_string(),
                },
            };
            let store = Arc::new(MemoryCommitPort::default());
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
                clock_port: Arc::new(FakeClock::new(1_700_000_000_000)),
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
            let body = r#"{"artifact_id":"a","file_path":"/etc/hostname","body":"x"}"#;
            // A path no function was ever registered under: the reference.
            let unknown = post(&router, &who, "/api/never_registered_fn4242", body).await;
            for name in LEGACY {
                for suffix in ["", "4242", "9999999999999999999"] {
                    let path = format!("/api/{name}{suffix}");
                    assert_eq!(post(&router, &who, &path, body).await, unknown, "{path}");
                }
            }
        });
}
