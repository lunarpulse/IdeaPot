#[cfg(feature = "server")]
pub mod attachments;

#[cfg(feature = "server")]
pub mod auth;

#[cfg(feature = "server")]
pub mod changefeed;

#[cfg(feature = "server")]
pub mod connectors;

#[cfg(feature = "server")]
pub mod locale;

#[cfg(feature = "server")]
pub mod realtime_truth;

#[cfg(feature = "server")]
pub mod sse;

#[cfg(feature = "otel")]
pub mod otel;

#[cfg(feature = "server")]
use dioxus::server::{DioxusRouterExt, ServeConfig};
#[cfg(feature = "server")]
use ideapot_web::app::App;
#[cfg(feature = "server")]
use std::sync::Arc;

#[cfg(feature = "server")]
use axum::{
    extract::Extension,
    middleware,
    routing::{get, post},
    Router,
};

/// Liveness probe path; unauthenticated.
pub const HEALTH_PATH: &str = "/health";
/// Prometheus scrape path (`otel` feature); unauthenticated.
pub const METRICS_PATH: &str = "/metrics";

#[cfg(feature = "server")]
async fn health() -> &'static str {
    "ok"
}

/// The deletion pass's blob store: absence counts only from the store the
/// ledger is bound to, read live so a later bind counts without a restart
/// (8.37). `main` composes the runtime's eraser through this.
#[cfg(feature = "server")]
pub fn deletion_blob_eraser(
    blob_identity: Arc<dyn ideapot_application::BlobStoreIdentityPort>,
    retention: Arc<dyn ideapot_application::RetentionTrackerPort>,
) -> Arc<dyn ideapot_application::BlobEraserPort> {
    Arc::new(ideapot_application::BoundBlobEraser::live(
        blob_identity,
        retention,
    ))
}

/// Operational routes that bypass the auth/Origin layers.
#[cfg(feature = "server")]
fn operational_routes() -> Router {
    let router = Router::new().route(HEALTH_PATH, get(health));
    #[cfg(feature = "otel")]
    let router = router.route(METRICS_PATH, get(otel::metrics));
    router
}

/// Build the server [`Router`] over an explicitly-injected [`sse::SseState`].
///
/// There is deliberately no zero-argument router helper: the production
/// composition root (`main`) must construct a real Postgres-backed ledger and
/// inject it, never silently fall back to an in-memory fake.
#[cfg(feature = "server")]
pub fn app_router_with_state(state: Arc<sse::SseState>) -> Router {
    Router::new()
        .route(sse::SSE_PATH, get(sse::subscribe))
        .layer(Extension(state))
        .serve_dioxus_application(ServeConfig::new(), App)
        .merge(operational_routes())
}

/// Production router with cookie-session authentication and Origin checks.
/// `/health` and `/metrics` are merged after the auth layer so they bypass it.
#[cfg(feature = "server")]
pub fn app_router_with_auth_state(
    state: Arc<sse::SseState>,
    auth_state: auth::AuthState,
) -> Router {
    let router = Router::new()
        .route(sse::SSE_PATH, get(sse::subscribe))
        .route("/api/login", post(auth::login))
        .route(ideapot_wire::LOCALE_PATH, post(locale::set_locale))
        .route("/api/logout", post(auth::logout))
        .route(attachments::UPLOAD_PATH, post(attachments::upload))
        .route(attachments::ORIGINAL_PATH, get(attachments::original))
        .with_state(auth_state.clone())
        .serve_dioxus_application(ServeConfig::new(), App)
        .layer(middleware::from_fn_with_state(
            auth_state,
            auth::authenticate_request,
        ))
        .layer(middleware::from_fn(locale::html_lang))
        .merge(operational_routes())
        .layer(Extension(state));
    #[cfg(feature = "otel")]
    let router = router.layer(middleware::from_fn(otel::observe_request));
    router
}
