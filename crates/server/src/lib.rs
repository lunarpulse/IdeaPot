#[cfg(feature = "server")]
pub mod changefeed;

#[cfg(feature = "server")]
pub mod realtime_truth;

#[cfg(feature = "server")]
pub mod sse;

#[cfg(feature = "server")]
use dioxus::server::{DioxusRouterExt, ServeConfig};
#[cfg(feature = "server")]
use ideapot_web::app::App;
#[cfg(feature = "server")]
use std::sync::Arc;

#[cfg(feature = "server")]
use axum::{
    extract::Extension,
    routing::{get, post},
    Router,
};

/// Build the server [`Router`] over an explicitly-injected [`sse::SseState`].
///
/// There is deliberately no zero-argument router helper: the production
/// composition root (`main`) must construct a real Postgres-backed ledger and
/// inject it, never silently fall back to an in-memory fake.
#[cfg(feature = "server")]
pub fn app_router_with_state(state: Arc<sse::SseState>) -> Router {
    Router::new()
        .route(sse::SSE_PATH, get(sse::subscribe))
        .route(sse::PRESENCE_PATH, post(sse::post_presence))
        .layer(Extension(state))
        .serve_dioxus_application(ServeConfig::new(), App)
}
