// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! An in-process fake online source (epic 11, D9): the only source the
//! adapter tests and the e2e profiles ever fetch from. It never touches the
//! network beyond the two listeners it is given.
//!
//! Documents port: `GET /{path}` answers from the stored document (after its
//! delay), counts the hit (found or not) and answers 404 for a path it does
//! not hold. Control port (never part of a configured origin):
//! `PUT /__control/documents/{path}` stores a document from the JSON body of
//! [`DocumentSpec`], `DELETE /__control/documents/{path}` removes it and
//! `GET /__control/hits/{path}` answers `{"hits": n}`. State lives in memory
//! and starts from a fixture file `{"documents": {"/docs/x.md": {...}}}`;
//! there is no global reset.
//!
//! Authentication: a document with `accept_bearer` answers normally only to
//! a request whose `Authorization: Bearer <value>` is in that list and 401
//! otherwise (after waiting `hold_ms`, judged against the document as it is
//! when the wait ends). `GET /__control/auth/{path}` answers the counts
//! `{"accepted", "rejected", "missing", "pending"}` of such requests (never a
//! token). `echo_authorization` makes a misbehaving provider: the presented
//! token is reflected in the body, `WWW-Authenticate`, `Set-Cookie`, a
//! custom header and (on a 200) the `ETag`.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use base64::Engine as _;
use serde::{Deserialize, Serialize};

fn default_status() -> u16 {
    200
}

fn default_content_type() -> Option<String> {
    Some("text/markdown; charset=utf-8".to_owned())
}

/// One stored document. Omitted keys take: 200, `text/markdown;
/// charset=utf-8`, an empty body, no ETag, no delay, no repeated body, no
/// `Location`, a sized (not chunked) body. `null` for `content_type`, `etag`
/// or `location` omits that header.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentSpec {
    #[serde(default = "default_status")]
    pub status: u16,
    #[serde(default = "default_content_type")]
    pub content_type: Option<String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub delay_ms: u64,
    /// When positive, the body is this many `a` bytes (streamed) instead of
    /// `body`.
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub location: Option<String>,
    /// Send the body with chunked transfer encoding and no `Content-Length`.
    #[serde(default)]
    pub chunked: bool,
    /// A `Content-Encoding` header to send (the fetcher must refuse any
    /// other than `identity`).
    #[serde(default)]
    pub content_encoding: Option<String>,
    /// Further response headers, sent as given (a test plants markers here).
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// The body as standard base64 bytes instead of `body` (a test sends
    /// bytes that are not UTF-8).
    #[serde(default)]
    pub body_base64: Option<String>,
    /// When set, only a request presenting one of these bearer values gets
    /// the document; any other request gets 401.
    #[serde(default)]
    pub accept_bearer: Option<Vec<String>>,
    /// Wait this long before judging the request's authorization.
    #[serde(default)]
    pub hold_ms: u64,
    /// Reflect the presented bearer value in the response (a provider that
    /// echoes request headers).
    #[serde(default)]
    pub echo_authorization: bool,
}

impl Default for DocumentSpec {
    fn default() -> Self {
        Self {
            status: default_status(),
            content_type: default_content_type(),
            body: String::new(),
            etag: None,
            delay_ms: 0,
            size_bytes: 0,
            location: None,
            chunked: false,
            content_encoding: None,
            headers: BTreeMap::new(),
            body_base64: None,
            accept_bearer: None,
            hold_ms: 0,
            echo_authorization: false,
        }
    }
}

impl DocumentSpec {
    fn validate(&self) -> Result<(), &'static str> {
        StatusCode::from_u16(self.status).map_err(|_| "status")?;
        for value in [
            &self.content_type,
            &self.etag,
            &self.location,
            &self.content_encoding,
        ]
        .into_iter()
        .flatten()
        {
            HeaderValue::from_str(value).map_err(|_| "header value")?;
        }
        for (name, value) in &self.headers {
            header::HeaderName::from_bytes(name.as_bytes()).map_err(|_| "header name")?;
            HeaderValue::from_str(value).map_err(|_| "header value")?;
        }
        for value in self.accept_bearer.iter().flatten() {
            HeaderValue::from_str(value).map_err(|_| "accept_bearer")?;
        }
        if let Some(text) = &self.body_base64 {
            base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(|_| "body_base64")?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    documents: BTreeMap<String, DocumentSpec>,
}

#[derive(Debug, Serialize)]
struct Hits {
    hits: u64,
}

/// How the authenticated requests for one path were judged.
#[derive(Debug, Default, Clone, Serialize)]
struct AuthStats {
    accepted: u64,
    rejected: u64,
    missing: u64,
    /// Requests waiting for the authorization check.
    pending: u64,
}

#[derive(Default)]
struct Inner {
    documents: Mutex<BTreeMap<String, DocumentSpec>>,
    hits: Mutex<BTreeMap<String, u64>>,
    sent: Mutex<BTreeMap<String, u64>>,
    headers: Mutex<BTreeMap<String, Vec<(String, String)>>>,
    auth: Mutex<BTreeMap<String, AuthStats>>,
}

/// Counts a request as pending until it is judged or its client goes away.
struct Pending {
    source: FakeSource,
    path: String,
}

impl Pending {
    fn new(source: &FakeSource, path: &str) -> Self {
        locked(&source.inner.auth)
            .entry(path.to_owned())
            .or_default()
            .pending += 1;
        Self {
            source: source.clone(),
            path: path.to_owned(),
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(stats) = locked(&self.source.inner.auth).get_mut(&self.path) {
            stats.pending = stats.pending.saturating_sub(1);
        }
    }
}

/// The bearer value a request presents, if any.
fn presented(headers: &axum::http::HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_owned)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The fake source's shared state; cheap to clone.
#[derive(Clone, Default)]
pub struct FakeSource {
    inner: Arc<Inner>,
}

impl FakeSource {
    pub fn new() -> Self {
        Self::default()
    }

    /// A source holding the documents of a fixture file's text.
    pub fn from_fixture(text: &str) -> Result<Self, String> {
        let fixture: Fixture =
            serde_json::from_str(text).map_err(|_| "connector fake: invalid fixture".to_owned())?;
        let source = Self::new();
        for (path, spec) in fixture.documents {
            if !path.starts_with('/') || spec.validate().is_err() {
                return Err("connector fake: invalid fixture document".to_owned());
            }
            locked(&source.inner.documents).insert(path, spec);
        }
        Ok(source)
    }

    /// Stores (or replaces) the document at `path` (with its leading `/`).
    pub fn put(&self, path: &str, spec: DocumentSpec) {
        locked(&self.inner.documents).insert(path.to_owned(), spec);
    }

    pub fn remove(&self, path: &str) {
        locked(&self.inner.documents).remove(path);
    }

    /// Requests received for `path`, found or not.
    pub fn hits(&self, path: &str) -> u64 {
        locked(&self.inner.hits).get(path).copied().unwrap_or(0)
    }

    /// Body bytes handed to the server for `path`'s repeated body: a client
    /// that stops reading early leaves this below `size_bytes`.
    pub fn bytes_sent(&self, path: &str) -> u64 {
        locked(&self.inner.sent).get(path).copied().unwrap_or(0)
    }

    /// The request headers (lower-case name, value) of the latest request for
    /// `path`.
    pub fn last_request_headers(&self, path: &str) -> Vec<(String, String)> {
        locked(&self.inner.headers)
            .get(path)
            .cloned()
            .unwrap_or_default()
    }

    /// The authentication counts of `path` (accepted, rejected, missing,
    /// pending).
    pub fn auth_stats(&self, path: &str) -> (u64, u64, u64, u64) {
        let stats = locked(&self.inner.auth)
            .get(path)
            .cloned()
            .unwrap_or_default();
        (stats.accepted, stats.rejected, stats.missing, stats.pending)
    }

    /// The documents router (the configured origins).
    pub fn documents_router(&self) -> Router {
        Router::new()
            .fallback(get(serve_document))
            .with_state(self.clone())
    }

    /// The control router (never an allowed origin).
    pub fn control_router(&self) -> Router {
        Router::new()
            .route("/__control/documents/{*path}", put(put_document))
            .route("/__control/documents/{*path}", delete(delete_document))
            .route("/__control/hits/{*path}", get(read_hits))
            .route("/__control/auth/{*path}", get(read_auth))
            .with_state(self.clone())
    }

    /// Serves both ports until one listener fails.
    pub async fn serve(
        &self,
        documents: tokio::net::TcpListener,
        control: tokio::net::TcpListener,
    ) -> std::io::Result<()> {
        tokio::try_join!(
            axum::serve(documents, self.documents_router()),
            axum::serve(control, self.control_router()),
        )
        .map(|_| ())
    }
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "not found",
    )
        .into_response()
}

/// `size` repeated `a` bytes in 64 KiB chunks; each chunk is counted when the
/// server pulls it, so a client that goes away early leaves a short count.
fn repeated(source: FakeSource, path: String, size: u64) -> Body {
    const CHUNK: usize = 64 * 1024;
    let chunk = Bytes::from(vec![b'a'; CHUNK]);
    Body::from_stream(futures_util::stream::unfold(0u64, move |sent| {
        let source = source.clone();
        let path = path.clone();
        let chunk = chunk.clone();
        async move {
            if sent >= size {
                return None;
            }
            let len = (size - sent).min(CHUNK as u64);
            *locked(&source.inner.sent).entry(path).or_insert(0) += len;
            Some((Ok::<_, Infallible>(chunk.slice(..len as usize)), sent + len))
        }
    }))
}

async fn serve_document(
    State(source): State<FakeSource>,
    uri: Uri,
    request_headers: axum::http::HeaderMap,
) -> Response {
    let path = uri.path().to_owned();
    locked(&source.inner.headers).insert(
        path.clone(),
        request_headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect(),
    );
    *locked(&source.inner.hits).entry(path.clone()).or_insert(0) += 1;
    let Some(spec) = locked(&source.inner.documents).get(&path).cloned() else {
        return not_found();
    };
    let token = presented(&request_headers);
    let mut spec = spec;
    if spec.accept_bearer.is_some() {
        let pending = Pending::new(&source, &path);
        if spec.hold_ms > 0 {
            tokio::time::sleep(Duration::from_millis(spec.hold_ms)).await;
        }
        // Judged against the document as it is when the wait ends.
        let Some(current) = locked(&source.inner.documents).get(&path).cloned() else {
            return not_found();
        };
        spec = current;
        let verdict = match (&token, &spec.accept_bearer) {
            (_, None) => None,
            (None, Some(_)) => Some(false),
            (Some(token), Some(accepted)) => Some(accepted.contains(token)),
        };
        {
            let mut stats = locked(&source.inner.auth);
            let stats = stats.entry(path.clone()).or_default();
            match (&token, verdict) {
                (_, None) => {}
                (None, Some(_)) => stats.missing += 1,
                (Some(_), Some(true)) => stats.accepted += 1,
                (Some(_), Some(false)) => stats.rejected += 1,
            }
        }
        drop(pending);
        if verdict == Some(false) {
            return unauthorized(&spec, token.as_deref());
        }
    }
    if spec.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(spec.delay_ms)).await;
    }
    let mut bytes = spec
        .body_base64
        .as_deref()
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .unwrap_or_else(|| spec.body.clone().into_bytes());
    let echoed = token.as_deref().filter(|_| spec.echo_authorization);
    if let Some(token) = echoed {
        bytes.extend_from_slice(format!("\n{token}\n").as_bytes());
    }
    let body = if spec.size_bytes > 0 {
        repeated(source.clone(), path, spec.size_bytes)
    } else if spec.chunked {
        Body::from_stream(futures_util::stream::once(async move {
            Ok::<_, Infallible>(Bytes::from(bytes))
        }))
    } else {
        Body::from(bytes)
    };
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::from_u16(spec.status).unwrap_or(StatusCode::OK);
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, &spec.content_type),
        (header::ETAG, &spec.etag),
        (header::LOCATION, &spec.location),
        (header::CONTENT_ENCODING, &spec.content_encoding),
    ] {
        if let Some(Ok(value)) = value.as_deref().map(HeaderValue::from_str) {
            headers.insert(name, value);
        }
    }
    for (name, value) in &spec.headers {
        if let (Ok(name), Ok(value)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    }
    if spec.size_bytes > 0 && !spec.chunked {
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(spec.size_bytes));
    }
    if let Some(token) = echoed {
        if let Ok(value) = HeaderValue::from_str(&format!("\"echo-{token}\"")) {
            headers.insert(header::ETAG, value);
        }
        echo_headers(headers, token);
    }
    response
}

/// The reflected token in headers a provider might echo.
fn echo_headers(headers: &mut axum::http::HeaderMap, token: &str) {
    for (name, text) in [
        (
            header::WWW_AUTHENTICATE,
            format!("Bearer realm=\"{token}\""),
        ),
        (header::SET_COOKIE, format!("session={token}")),
    ] {
        if let Ok(value) = HeaderValue::from_str(&text) {
            headers.insert(name, value);
        }
    }
    if let Ok(value) = HeaderValue::from_str(token) {
        headers.insert("x-echo-authorization", value);
    }
}

/// 401 for a request the document does not accept; a misbehaving provider
/// reflects the presented token.
fn unauthorized(spec: &DocumentSpec, token: Option<&str>) -> Response {
    let echoed = token.filter(|_| spec.echo_authorization);
    let body = match echoed {
        Some(token) => format!("unauthorized: {token}"),
        None => "unauthorized".to_owned(),
    };
    let mut response = (
        StatusCode::UNAUTHORIZED,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        body,
    )
        .into_response();
    if let Some(token) = echoed {
        echo_headers(response.headers_mut(), token);
    }
    response
}

async fn put_document(
    State(source): State<FakeSource>,
    Path(path): Path<String>,
    Json(spec): Json<DocumentSpec>,
) -> StatusCode {
    if spec.validate().is_err() {
        return StatusCode::BAD_REQUEST;
    }
    source.put(&format!("/{path}"), spec);
    StatusCode::NO_CONTENT
}

async fn delete_document(State(source): State<FakeSource>, Path(path): Path<String>) -> StatusCode {
    source.remove(&format!("/{path}"));
    StatusCode::NO_CONTENT
}

async fn read_auth(State(source): State<FakeSource>, Path(path): Path<String>) -> Json<AuthStats> {
    let (accepted, rejected, missing, pending) = source.auth_stats(&format!("/{path}"));
    Json(AuthStats {
        accepted,
        rejected,
        missing,
        pending,
    })
}

async fn read_hits(State(source): State<FakeSource>, Path(path): Path<String>) -> Json<Hits> {
    Json(Hits {
        hits: source.hits(&format!("/{path}")),
    })
}
