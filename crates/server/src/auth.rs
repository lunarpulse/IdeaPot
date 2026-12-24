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
use ideapot_wire::{
    ErrorEnvelopeWire, LoginRequestWire, MessageCodeWire, SignedInWire, WIRE_SCHEMA_VERSION,
};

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
                code: MessageCodeWire::Denied,
            }),
        )
            .into_response();
    }
    let account_id = match cookie_value(request.headers(), SESSION_COOKIE) {
        Some(token) => match auth.sessions.resolve(token, auth.clock.now_micros()).await {
            Ok(Some(account_id)) => Some(account_id),
            Ok(None) | Err(_) => None,
        },
        None => None,
    };
    let principal = account_id.map(|account_id| Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: account_id.to_string(),
        },
    });
    if principal.is_none() && is_protected_path(request.uri().path()) {
        if matches!(request.method(), &Method::GET | &Method::HEAD)
            && !request.uri().path().starts_with("/api/")
        {
            return Redirect::to("/login").into_response();
        }
        // Attachment routes speak the one HTTP error envelope.
        if is_attachment_path(request.uri().path()) {
            return (
                StatusCode::UNAUTHORIZED,
                Json(ErrorEnvelopeWire {
                    schema_version: WIRE_SCHEMA_VERSION,
                    code: MessageCodeWire::Unauthenticated,
                }),
            )
                .into_response();
        }
        // The JSON body matches the client-side error payload contract, so
        // the Dioxus client rebuilds a ServerFnError instead of treating the
        // empty-body 401 as a transient (decoding) refresh failure.
        return (
            StatusCode::UNAUTHORIZED,
            Json(UnauthenticatedWire {
                message: "Unauthenticated",
                code: 401,
                details: ideapot_wire::refusal_details(MessageCodeWire::Unauthenticated),
            }),
        )
            .into_response();
    }
    if let Some(principal) = principal.as_ref() {
        request.extensions_mut().insert(principal.clone());
    }
    // A page rendered for a signed-in person names them (`SignedInWire`), so no
    // shared cache may keep it, whatever its status (a 404 page is cacheable
    // by default). Signed-out pages carry no one's identity and are left as
    // the router made them.
    let mut personalized = false;
    if let Some(account_id) = account_id {
        // The shell names the person on HTML pages only; API calls and assets
        // never pay for the lookup. A failed lookup leaves the handle empty and
        // logs nothing that could carry an id or token.
        if is_html_page_request(request.method(), request.uri().path(), request.headers()) {
            let handle = auth.accounts.handle(account_id).await.ok().flatten();
            request.extensions_mut().insert(SignedInWire { handle });
            personalized = true;
        }
    }
    let mut response = with_request_principal(principal, next.run(request)).await;
    if personalized {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
    }
    response
}

/// The attachment routes (`UPLOAD_PATH`, `ORIGINAL_PATH`), which answer with
/// `ErrorEnvelopeWire` rather than the server-function error payload.
fn is_attachment_path(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    match segments.as_slice() {
        ["", "api", "topics", topic, "attachments"] => !topic.is_empty(),
        ["", "api", "topics", topic, "materials", material, "original"] => {
            !topic.is_empty() && !material.is_empty()
        }
        _ => false,
    }
}

fn is_protected_path(path: &str) -> bool {
    path == "/"
        || path.starts_with("/session/")
        || path.starts_with("/topic/")
        || path.starts_with("/topics/")
        || (path.starts_with("/api/")
            && path != "/api/login"
            && path != "/api/logout"
            && path != ideapot_wire::LOCALE_PATH)
        || path == crate::sse::SSE_PATH
}

/// A browser page navigation: a read of a non-API path that accepts HTML.
fn is_html_page_request(method: &Method, path: &str, headers: &HeaderMap) -> bool {
    matches!(method, &Method::GET | &Method::HEAD)
        && !path.starts_with("/api/")
        && headers
            .get_all(header::ACCEPT)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(|value| value.contains("text/html"))
}

fn is_write(method: &Method) -> bool {
    matches!(
        method,
        &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    )
}
/// Body of the 401 response for protected API paths. Field names follow the
/// client's `ErrorPayload` (`message`, numeric `code`, `details`), not the
/// versioned wire envelope, on purpose; `details` carries the refusal code the
/// screen words, and `message` only its name.
#[derive(serde::Serialize)]
struct UnauthenticatedWire {
    message: &'static str,
    code: u16,
    details: ErrorDetails,
}

/// The JSON payload the client carries as a server error's details.
#[allow(clippy::disallowed_types)]
type ErrorDetails = serde_json::Value;

/// Session lifetime gate for SSE delivery tasks: a token is active only
/// while it still resolves against the session store at the current time.
#[async_trait::async_trait]
impl crate::sse::SessionLifetimePort for AuthState {
    async fn session_active(&self, token: &str) -> bool {
        // The store read may wait (pool checkout) past the expiry it returns,
        // so the expiry is compared with the clock after the read completes.
        match self
            .sessions
            .live_until(token, self.clock.now_micros())
            .await
        {
            Ok(Some(expires_at)) => self.clock.now_micros() < expires_at,
            _ => false,
        }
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
        assert!(is_protected_path("/topic/x"));
        assert!(is_protected_path("/topics/x/impact"));
        assert!(!is_protected_path("/topics-elsewhere"));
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
            assert_eq!(envelope.code, MessageCodeWire::Denied);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn unauthenticated_attachment_routes_answer_the_error_envelope() {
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
        for (method, uri) in [
            (Method::POST, "/api/topics/t1/attachments"),
            (Method::GET, "/api/topics/t1/materials/m1/original"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method(method)
                        .uri(uri)
                        .header(header::HOST, "example.test")
                        .header(header::ORIGIN, "http://example.test")
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("router response");
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{uri}");
            let body = axum::body::to_bytes(response.into_body(), 1_024)
                .await
                .expect("error body");
            let envelope: ErrorEnvelopeWire =
                serde_json::from_slice(&body).expect("versioned error envelope");
            assert_eq!(envelope.schema_version, WIRE_SCHEMA_VERSION);
            assert_eq!(envelope.code, MessageCodeWire::Unauthenticated);
        }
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
        assert_eq!(payload.message, "Unauthenticated");
        assert_eq!(payload.code, 401);
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    use ideapot_adapters::auth::{AccountError, AccountRecord};
    use ideapot_application::{testkit::determinism_fakes::FakeClock, PortError};
    use ideapot_kernel::Uuid;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    const TOKEN: &str = "live-token";

    fn account() -> Uuid {
        Uuid::from_u128(7)
    }

    /// `lookup_fails` makes the handle read return an error; otherwise it names
    /// the one known account. `calls` counts the handle reads.
    struct FakeAccounts {
        lookup_fails: bool,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl AccountStore for FakeAccounts {
        async fn create(&self, _: &str, _: &str) -> Result<AccountRecord, AccountError> {
            Err("unused".into())
        }
        async fn reset_password(&self, _: &str, _: &str) -> Result<Uuid, AccountError> {
            Err("unused".into())
        }
        async fn verify_password(&self, _: &str, _: &str) -> Result<Option<Uuid>, AccountError> {
            Err("unused".into())
        }
        async fn account_id(&self, _: &str) -> Result<Option<Uuid>, AccountError> {
            Err("unused".into())
        }
        async fn handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.lookup_fails {
                return Err("storage detail that must not leak".into());
            }
            Ok((account_id == account()).then(|| "tracer_owner".to_owned()))
        }
    }

    struct FakeSessions;

    #[async_trait::async_trait]
    impl SessionStore for FakeSessions {
        async fn issue(&self, _: Uuid, _: i64) -> Result<String, PortError> {
            Ok(TOKEN.to_owned())
        }
        async fn resolve(&self, token: &str, _: i64) -> Result<Option<Uuid>, PortError> {
            Ok((token == TOKEN).then(account))
        }
        async fn live_until(&self, token: &str, _: i64) -> Result<Option<i64>, PortError> {
            Ok((token == TOKEN).then_some(i64::MAX))
        }
        async fn revoke(&self, _: &str) -> Result<bool, PortError> {
            Ok(true)
        }
    }

    /// A session store whose read "waits" until the clock has passed the
    /// session's expiry, like a pool checkout that outlasts the session.
    struct SlowSessions {
        clock: Arc<FakeClock>,
        expires_at_micros: i64,
        wait_until_millis: i64,
    }

    #[async_trait::async_trait]
    impl SessionStore for SlowSessions {
        async fn issue(&self, _: Uuid, _: i64) -> Result<String, PortError> {
            Ok(TOKEN.to_owned())
        }
        async fn resolve(&self, _: &str, _: i64) -> Result<Option<Uuid>, PortError> {
            Ok(Some(account()))
        }
        async fn live_until(&self, _: &str, _: i64) -> Result<Option<i64>, PortError> {
            self.clock.set_time(self.wait_until_millis);
            Ok(Some(self.expires_at_micros))
        }
        async fn revoke(&self, _: &str) -> Result<bool, PortError> {
            Ok(true)
        }
    }

    async fn session_active_after_read(wait_until_millis: i64) -> bool {
        use crate::sse::SessionLifetimePort;
        let clock = Arc::new(FakeClock::new(0));
        let auth = AuthState::new(
            Arc::new(FakeAccounts {
                lookup_fails: false,
                calls: Arc::new(AtomicUsize::new(0)),
            }),
            Arc::new(SlowSessions {
                clock: Arc::clone(&clock),
                expires_at_micros: 1_000_000,
                wait_until_millis,
            }),
            clock,
            false,
        );
        auth.session_active(TOKEN).await
    }

    #[tokio::test]
    async fn session_that_expires_while_the_store_read_waits_is_not_active() {
        // Live at the sampled time (0), but the read returns after expiry.
        assert!(!session_active_after_read(1_000).await);
        assert!(!session_active_after_read(2_000).await);
        // Control: the read returns before expiry.
        assert!(session_active_after_read(999).await);
    }

    /// The downstream handler reports what the middleware left in the request
    /// extensions: `none`, `signed-in:` + the handle (or `-`). An address that
    /// contains `no-such` answers 404, like an unknown page.
    async fn observe(request: Request<Body>) -> (StatusCode, String) {
        let status = if request.uri().path().contains("no-such") {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::OK
        };
        let body = match request.extensions().get::<SignedInWire>() {
            None => "none".to_owned(),
            Some(SignedInWire { handle }) => {
                format!("signed-in:{}", handle.as_deref().unwrap_or("-"))
            }
        };
        (status, body)
    }

    struct Seen {
        status: StatusCode,
        body: String,
        handle_calls: usize,
        cache_control: Option<String>,
    }

    async fn probe(
        lookup_fails: bool,
        method: Method,
        uri: &str,
        accept: Option<&str>,
        cookie: Option<&str>,
    ) -> Seen {
        let calls = Arc::new(AtomicUsize::new(0));
        let auth = AuthState::new(
            Arc::new(FakeAccounts {
                lookup_fails,
                calls: Arc::clone(&calls),
            }),
            Arc::new(FakeSessions),
            Arc::new(FakeClock::new(0)),
            false,
        );
        let app = axum::Router::new()
            .fallback(axum::routing::any(observe))
            .layer(axum::middleware::from_fn_with_state(
                auth,
                authenticate_request,
            ));
        let mut request = axum::http::Request::builder().method(method).uri(uri);
        if let Some(accept) = accept {
            request = request.header(header::ACCEPT, accept);
        }
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        // Writes are same-origin, as a browser sends them.
        request = request
            .header(header::HOST, "example.test")
            .header(header::ORIGIN, "http://example.test");
        let response = app
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("router response");
        let status = response.status();
        let cache_control = response
            .headers()
            .get(header::CACHE_CONTROL)
            .map(|value| value.to_str().expect("ascii").to_owned());
        let body = axum::body::to_bytes(response.into_body(), 1_024)
            .await
            .expect("body");
        Seen {
            status,
            body: String::from_utf8(body.to_vec()).expect("utf8"),
            handle_calls: calls.load(Ordering::SeqCst),
            cache_control,
        }
    }

    async fn observed(
        lookup_fails: bool,
        uri: &str,
        accept: Option<&str>,
        cookie: Option<&str>,
    ) -> String {
        let seen = probe(lookup_fails, Method::GET, uri, accept, cookie).await;
        assert_eq!(seen.status, StatusCode::OK, "{uri}");
        seen.body
    }

    const HTML: Option<&str> = Some("text/html,application/xhtml+xml");
    const SESSION: Option<&str> = Some("ip_session=live-token");

    #[tokio::test]
    async fn a_session_on_an_html_page_request_carries_the_handle() {
        assert_eq!(
            observed(false, "/login", HTML, SESSION).await,
            "signed-in:tracer_owner"
        );
    }

    #[tokio::test]
    async fn api_calls_and_assets_never_look_up_the_handle() {
        // Positive control: the same session and lookup do name the person on a
        // page, with exactly one lookup.
        let page = probe(false, Method::GET, "/login", HTML, SESSION).await;
        assert_eq!(page.body, "signed-in:tracer_owner");
        assert_eq!(page.handle_calls, 1);
        for (what, seen) in [
            (
                "an /api/ path is not a page",
                probe(false, Method::GET, "/api/x", HTML, SESSION).await,
            ),
            (
                "a server-function write",
                probe(false, Method::POST, "/api/x", HTML, SESSION).await,
            ),
            (
                "an asset request does not accept HTML",
                probe(false, Method::GET, "/assets/app.js", Some("*/*"), SESSION).await,
            ),
            (
                "a request with no Accept",
                probe(false, Method::GET, "/assets/app.js", None, SESSION).await,
            ),
            (
                "a HEAD that does not accept HTML",
                probe(false, Method::HEAD, "/assets/app.js", Some("*/*"), SESSION).await,
            ),
            (
                "a non-GET page address",
                probe(false, Method::POST, "/login", HTML, SESSION).await,
            ),
        ] {
            assert_eq!(seen.handle_calls, 0, "{what}");
            assert!(seen.body == "none" || seen.body.is_empty(), "{what}");
        }
        // A HEAD that does accept HTML is a page request: it looks the handle up once.
        let head = probe(false, Method::HEAD, "/login", HTML, SESSION).await;
        assert_eq!(head.handle_calls, 1);
    }

    #[tokio::test]
    async fn a_failed_lookup_leaves_the_handle_empty() {
        assert_eq!(observed(true, "/login", HTML, SESSION).await, "signed-in:-");
    }

    #[tokio::test]
    async fn no_session_means_no_identity() {
        let none = probe(false, Method::GET, "/login", HTML, None).await;
        assert_eq!(none.body, "none");
        assert_eq!(none.handle_calls, 0);
        let stale = probe(
            false,
            Method::GET,
            "/login",
            HTML,
            Some("ip_session=stale-token"),
        )
        .await;
        assert_eq!(stale.body, "none");
        assert_eq!(stale.handle_calls, 0);
    }

    #[tokio::test]
    async fn a_page_rendered_for_a_signed_in_person_is_not_cacheable() {
        let private = Some("private, no-store".to_owned());
        // The sign-in page, a home page and an unknown address (a 404, cacheable
        // by default) all name the person, so all are private.
        for uri in ["/login", "/", "/no-such-page"] {
            let seen = probe(false, Method::GET, uri, HTML, SESSION).await;
            assert_eq!(seen.cache_control, private, "{uri}");
        }
        let missing = probe(false, Method::GET, "/no-such-page", HTML, SESSION).await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND);
        // API answers and assets get no header from the shell's rule.
        for (uri, accept) in [("/api/x", HTML), ("/assets/app.js", Some("*/*"))] {
            let seen = probe(false, Method::GET, uri, accept, SESSION).await;
            assert_eq!(seen.cache_control, None, "{uri}");
        }
        // A signed-out page carries no one's identity: the rule leaves it as the
        // router made it (here: no header).
        for uri in ["/login", "/no-such-page"] {
            let seen = probe(false, Method::GET, uri, HTML, None).await;
            assert_eq!(seen.cache_control, None, "{uri}");
        }
    }
}
