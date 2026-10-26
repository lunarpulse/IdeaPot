//! Story 10.1: unauthenticated `/health` and `/metrics` operational routes,
//! on both the test router and the production (auth-layered) router.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use ideapot_application::testkit::fakes::make_in_memory_ledger;
use tower::ServiceExt;

fn sse_state() -> Arc<ideapot_server::sse::SseState> {
    let (_, reader) = make_in_memory_ledger();
    Arc::new(ideapot_server::sse::SseState::new(
        Arc::new(ideapot_server::sse::SseHub::default()),
        Arc::new(reader),
        Arc::new(
            ideapot_application::testkit::identity_stub::DevStubIdentity::new(
                "00000000-0000-0000-0000-000000000001",
            ),
        ),
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default()),
        Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
    ))
}

async fn get(router: axum::Router, path: &str) -> axum::response::Response {
    router
        .oneshot(
            Request::builder()
                .uri(path)
                .body(Body::empty())
                .expect("request should build"),
        )
        .await
        .expect("router is infallible")
}

/// `/metrics` exists only with the `otel` feature; `/health` always.
#[cfg(feature = "otel")]
const OPERATIONAL_PATHS: &[&str] = &[ideapot_server::HEALTH_PATH, ideapot_server::METRICS_PATH];
#[cfg(not(feature = "otel"))]
const OPERATIONAL_PATHS: &[&str] = &[ideapot_server::HEALTH_PATH];

async fn assert_operational_routes(router: axum::Router) {
    let health = get(router.clone(), ideapot_server::HEALTH_PATH).await;
    assert_eq!(health.status(), StatusCode::OK);

    #[cfg(feature = "otel")]
    {
        let metrics = get(router, ideapot_server::METRICS_PATH).await;
        assert_eq!(metrics.status(), StatusCode::OK);
        let content_type = metrics
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        assert!(
            content_type.starts_with("text/plain; version=0.0.4"),
            "Prometheus text exposition expected, got {content_type:?}"
        );
    }
}

// The router needs a real temporary public directory in this integration test.
#[allow(clippy::disallowed_methods)]
#[test]
fn health_and_metrics_answer_without_a_session() {
    let public_path =
        std::env::temp_dir().join(format!("ideapot-server-ops-{}", std::process::id()));
    std::fs::create_dir_all(&public_path).expect("temporary public directory should exist");
    std::env::set_var("DIOXUS_PUBLIC_PATH", &public_path);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime should build");

    runtime.block_on(async {
        assert_operational_routes(ideapot_server::app_router_with_state(sse_state())).await;

        // Production router: the auth/Origin layer must not see these routes.
        // The pool is lazy and never connects; with a long acquire timeout a
        // session lookup would hang on the refused port instead of answering.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_secs(3600))
            .connect_lazy("postgres://unused@127.0.0.1:1/unused")
            .expect("lazy pool should build");
        let auth_state = ideapot_server::auth::AuthState::new(
            Arc::new(ideapot_adapters::pg::accounts::PgAccounts::new(
                pool.clone(),
            )),
            Arc::new(ideapot_adapters::pg::sessions::PgSessions::new(
                pool.clone(),
            )),
            Arc::new(ideapot_adapters::determinism::SystemClock::default()),
            false,
        );
        let router = ideapot_server::app_router_with_auth_state(sse_state(), auth_state);
        assert_operational_routes(router.clone()).await;

        for &path in OPERATIONAL_PATHS {
            // A bogus session cookie would force the auth layer into the pool.
            let with_cookie = Request::builder()
                .uri(path)
                .header(header::COOKIE, "ip_session=bogus-session-token")
                .body(Body::empty())
                .expect("request should build");
            let response =
                tokio::time::timeout(Duration::from_secs(5), router.clone().oneshot(with_cookie))
                    .await
                    .expect("operational route must not consult the session store")
                    .expect("router is infallible");
            assert_eq!(response.status(), StatusCode::OK, "{path} with cookie");

            // Origin-less write: the auth layer would answer 403; the merged
            // GET-only route answers 405 instead.
            let write = Request::builder()
                .method("POST")
                .uri(path)
                .body(Body::empty())
                .expect("request should build");
            let response = router
                .clone()
                .oneshot(write)
                .await
                .expect("router is infallible");
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{path} write must bypass the Origin check"
            );
        }
    });

    std::env::remove_var("DIOXUS_PUBLIC_PATH");
    std::fs::remove_dir(public_path).expect("temporary public directory should be removable");
}
