// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Cookie-session authentication and write-origin enforcement.

use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Form, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    Json,
};
use ideapot_adapters::auth::{AccountStore, SessionStore};
use ideapot_application::{with_request_principal, Actor, ActorKind, ClockPort, Principal};
use ideapot_wire::{ErrorCodeWire, ErrorEnvelopeWire, LoginRequestWire, WIRE_SCHEMA_VERSION};

pub(crate) const SESSION_COOKIE: &str = "ip_session";
const SESSION_TTL_MICROS: i64 = 12 * 60 * 60 * 1_000_000;

#[derive(Clone)]
pub struct AuthState {
    accounts: Arc<dyn AccountStore>,
    sessions: Arc<dyn SessionStore>,
    clock: Arc<dyn ClockPort>,
    cookie_secure: bool,
}

impl AuthState {
    pub fn new(
        accounts: Arc<dyn AccountStore>,
        sessions: Arc<dyn SessionStore>,
        clock: Arc<dyn ClockPort>,
        cookie_secure: bool,
    ) -> Self {
        Self {
            accounts,
            sessions,
            clock,
            cookie_secure,
        }
    }

    pub(crate) fn cookie_secure(&self) -> bool {
        self.cookie_secure
    }
}

pub async fn login(
    State(auth): State<AuthState>,
    Form(request): Form<LoginRequestWire>,
) -> Result<(HeaderMap, Redirect), StatusCode> {
    let account_id = auth
        .accounts
        .verify_password(&request.handle, &request.password)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let Some(account_id) = account_id else {
        return Ok(return_invalid_credentials());
    };
    let expiry = auth.clock.now_micros().saturating_add(SESSION_TTL_MICROS);
    let token = auth
        .sessions
        .issue(account_id, expiry)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let secure = if auth.cookie_secure { "; Secure" } else { "" };
    let cookie = format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=43200{secure}"
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    );
    Ok((headers, Redirect::to("/")))
}

fn return_invalid_credentials() -> (HeaderMap, Redirect) {
    (HeaderMap::new(), Redirect::to("/login?error=invalid"))
}
pub async fn logout(
    State(auth): State<AuthState>,
    headers: HeaderMap,
) -> Result<(HeaderMap, Redirect), StatusCode> {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        auth.sessions
            .revoke(token)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    }
    let secure = if auth.cookie_secure { "; Secure" } else { "" };
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}"
        ))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    );
    Ok((response_headers, Redirect::to("/login")))
}

pub async fn authenticate_request(
    State(auth): State<AuthState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    if is_write(request.method()) && !origin_matches_host(request.headers()) {
        return (
            StatusCode::FORBIDDEN,
            Json(ErrorEnvelopeWire {
                schema_version: WIRE_SCHEMA_VERSION,
                code: ErrorCodeWire::Denied,
                message: "write Origin does not match request Host".to_owned(),
            }),
        )
            .into_response();
    }
    let principal = match cookie_value(request.headers(), SESSION_COOKIE) {
        Some(token) => match auth.sessions.resolve(token, auth.clock.now_micros()).await {
            Ok(Some(account_id)) => Some(Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: account_id.to_string(),
                },
            }),
            Ok(None) | Err(_) => None,
        },
        None => None,
    };
    if principal.is_none() && is_protected_path(request.uri().path()) {
        if matches!(request.method(), &Method::GET | &Method::HEAD)
            && !request.uri().path().starts_with("/api/")
        {
            return Redirect::to("/login").into_response();
        }
        // The JSON body matches the client-side error payload contract, so
        // the Dioxus client rebuilds a ServerFnError instead of treating the
        // empty-body 401 as a transient (decoding) refresh failure.
        return (
            StatusCode::UNAUTHORIZED,
            Json(UnauthenticatedWire {
                message: "unauthenticated",
                code: 401,
            }),
        )
            .into_response();
    }
    if let Some(principal) = principal.as_ref() {
        request.extensions_mut().insert(principal.clone());
    }
    with_request_principal(principal, next.run(request)).await
}

fn is_protected_path(path: &str) -> bool {
    path == "/"
        || path.starts_with("/session/")
        || path.starts_with("/topic/")
        || (path.starts_with("/api/")
            && path != "/api/login"
            && path != "/api/logout"
            && path != ideapot_wire::LOCALE_PATH)
        || path == crate::sse::SSE_PATH
}

fn is_write(method: &Method) -> bool {
    matches!(
        method,
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    )
}
/// Body of the 401 response for protected API paths. Field names follow the
/// client's `ErrorPayload` (`message`, numeric `code`), not the versioned
/// wire envelope, on purpose.
#[derive(serde::Serialize)]
struct UnauthenticatedWire {
    message: &'static str,
    code: u16,
}

/// Session lifetime gate for SSE delivery tasks: a token is active only
/// while it still resolves against the session store at the current time.
#[async_trait::async_trait]
impl crate::sse::SessionLifetimePort for AuthState {
    async fn session_active(&self, token: &str) -> bool {
        self.sessions
            .resolve(token, self.clock.now_micros())
            .await
            .unwrap_or(None)
            .is_some()
    }
}

fn origin_matches_host(headers: &HeaderMap) -> bool {
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    ["http://", "https://"].iter().any(|scheme| {
        origin.strip_prefix(scheme).is_some_and(|authority| {
            !authority.is_empty() && !authority.contains('/') && authority == host
        })
    })
}

pub(crate) fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

#[cfg(test)]
mod tests {
    #[test]
    fn protected_pages_and_server_functions_require_a_session() {
        assert!(is_protected_path("/"));
        assert!(is_protected_path("/session/topic"));
        assert!(is_protected_path("/api/open_topic"));
        assert!(is_protected_path(crate::sse::SSE_PATH));
        assert!(!is_protected_path("/login"));
        assert!(!is_protected_path("/api/login"));
        assert!(!is_protected_path("/api/logout"));
        assert!(!is_protected_path("/api/locale"));
        assert!(is_protected_path("/api/locale/other"));
        assert!(!is_protected_path("/_dioxus/app.js"));
    }

    use super::*;
    use ideapot_application::testkit::determinism_fakes::FakeClock;

    #[test]
    fn writes_require_origin_matching_request_host() {
        let mut headers = HeaderMap::new();
        assert!(!origin_matches_host(&headers));

        headers.insert(header::HOST, HeaderValue::from_static("example.test:8080"));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://example.test:8080"),
        );
        assert!(origin_matches_host(&headers));

        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://attacker.test:8080"),
        );
        assert!(!origin_matches_host(&headers));
    }

    #[test]
    fn every_mutating_http_method_is_origin_protected() {
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            assert!(is_write(&method));
        }
        for method in [Method::GET, Method::HEAD, Method::OPTIONS] {
            assert!(!is_write(&method));
        }
    }

    #[test]
    fn reads_only_the_named_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("other=first; ip_session=opaque-token; last=value"),
        );
        assert_eq!(cookie_value(&headers, SESSION_COOKIE), Some("opaque-token"));
        assert_eq!(cookie_value(&headers, "absent"), None);
    }

    #[tokio::test]
    async fn mismatched_or_missing_origin_returns_denied_without_running_write() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        use tower::ServiceExt;

        async fn write(
            axum::extract::Extension(calls): axum::extract::Extension<Arc<AtomicUsize>>,
        ) -> StatusCode {
            calls.fetch_add(1, Ordering::SeqCst);
            StatusCode::NO_CONTENT
        }

        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@localhost/unused")
            .expect("lazy pool");
        let auth = AuthState::new(
            Arc::new(ideapot_adapters::pg::accounts::PgAccounts::new(
                pool.clone(),
            )),
            Arc::new(ideapot_adapters::pg::sessions::PgSessions::new(
                pool.clone(),
            )),
            Arc::new(FakeClock::new(0)),
            false,
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let app = axum::Router::new()
            .route("/", axum::routing::post(write))
            .layer(axum::Extension(Arc::clone(&calls)))
            .layer(axum::middleware::from_fn_with_state(
                auth,
                authenticate_request,
            ));

        for origin in [Some("http://attacker.test"), None] {
            let mut request = axum::http::Request::builder()
                .method(Method::POST)
                .uri("/")
                .header(header::HOST, "example.test");
            if let Some(origin) = origin {
                request = request.header(header::ORIGIN, origin);
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).expect("request"))
                .await
                .expect("router response");
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            let body = axum::body::to_bytes(response.into_body(), 1_024)
                .await
                .expect("error body");
            let envelope: ErrorEnvelopeWire =
                serde_json::from_slice(&body).expect("versioned error envelope");
            assert_eq!(envelope.schema_version, WIRE_SCHEMA_VERSION);
            assert_eq!(envelope.code, ErrorCodeWire::Denied);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn unauthenticated_api_error_carries_the_client_error_payload_shape() {
        use tower::ServiceExt;

        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@localhost/unused")
            .expect("lazy pool");
        let auth = AuthState::new(
            Arc::new(ideapot_adapters::pg::accounts::PgAccounts::new(
                pool.clone(),
            )),
            Arc::new(ideapot_adapters::pg::sessions::PgSessions::new(
                pool.clone(),
            )),
            Arc::new(FakeClock::new(0)),
            false,
        );
        let app = axum::Router::new().layer(axum::middleware::from_fn_with_state(
            auth,
            authenticate_request,
        ));
        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method(Method::GET)
                    .uri("/api/topic_list")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("router response");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let body = axum::body::to_bytes(response.into_body(), 1_024)
            .await
            .expect("error body");
        // The Dioxus client rebuilds a ServerFnError from exactly these
        // fields; anything else reads as a transient decoding failure.
        #[derive(serde::Deserialize)]
        struct ErrorPayloadProbe {
            message: String,
            code: u16,
        }
        let payload: ErrorPayloadProbe =
            serde_json::from_slice(&body).expect("client error payload shape");
        assert_eq!(payload.message, "unauthenticated");
        assert_eq!(payload.code, 401);
    }
}
