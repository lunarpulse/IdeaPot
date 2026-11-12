// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Display-language choice: the `POST /api/locale` form handler and the
//! middleware that writes `<html lang>` into HTML responses. The locale only
//! selects UI text; nothing here touches the session, authorization or any
//! stored content.

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes},
    extract::{Form, Request, State},
    http::{header, HeaderMap, HeaderValue},
    middleware::Next,
    response::{Redirect, Response},
};
use ideapot_wire::{LocaleChoiceWire, UiLocale, LOCALE_COOKIE};
use tokio_stream::Stream;

use crate::auth::AuthState;

const COOKIE_MAX_AGE_SECONDS: u64 = 31_536_000;
const RETURN_TO_MAX_BYTES: usize = 2048;
/// A response whose head holds no `<html` open tag within this many bytes is
/// passed through unchanged.
const HEAD_SCAN_LIMIT: usize = 64 * 1024;

/// A same-origin absolute path; anything else is replaced by `/`.
fn safe_return_to(return_to: &str) -> &str {
    let acceptable = return_to.starts_with('/')
        && !return_to.starts_with("//")
        && return_to.len() <= RETURN_TO_MAX_BYTES
        && !return_to.contains('\\')
        && !return_to.chars().any(char::is_control);
    if acceptable {
        return_to
    } else {
        "/"
    }
}

/// `"en"` and `"ko"` are the only values that change the cookie.
fn chosen_locale(value: &str) -> Option<UiLocale> {
    matches!(value, "en" | "ko").then(|| UiLocale::parse(value))
}

pub async fn set_locale(
    State(auth): State<AuthState>,
    Form(choice): Form<LocaleChoiceWire>,
) -> (HeaderMap, Redirect) {
    let mut headers = HeaderMap::new();
    if let Some(locale) = chosen_locale(&choice.locale) {
        let secure = if auth.cookie_secure() { "; Secure" } else { "" };
        let cookie = format!(
            "{LOCALE_COOKIE}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={COOKIE_MAX_AGE_SECONDS}{secure}",
            locale.tag()
        );
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            headers.insert(header::SET_COOKIE, value);
        }
    }
    (headers, Redirect::to(safe_return_to(&choice.return_to)))
}

/// Writes the request's locale into the first `<html` open tag of `text/html`
/// responses (the static `index.html` of the Dioxus build has none or a fixed
/// one).
pub async fn html_lang(request: Request, next: Next) -> Response {
    let lang = UiLocale::from_cookie_fields(
        request
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok()),
    )
    .tag();
    let response = next.run(request).await;
    let is_html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("text/html")
        });
    // A compressed body cannot be rewritten in place.
    if !is_html || response.headers().contains_key(header::CONTENT_ENCODING) {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    let stream = LangRewrite {
        inner: Box::pin(body.into_data_stream()),
        lang,
        buffer: Vec::new(),
        passthrough: false,
        finished: false,
    };
    Response::from_parts(parts, Body::from_stream(stream))
}

enum Rewrite {
    /// The open tag is not complete in the buffer yet.
    Incomplete,
    Done(Vec<u8>),
}

fn find_ascii_ci(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
        .map(|offset| from + offset)
}

/// End of the open tag that starts at `start`, honoring quoted attribute values.
fn tag_end(buffer: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, &byte) in buffer.get(start..)?.iter().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

enum Root {
    Found(usize),
    /// More input is needed (or the root tag does not exist yet).
    Incomplete,
}

fn tag_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'>' || byte == b'/'
}

/// The offset of the first `<html` open tag that is real markup: comments and
/// the raw text of `<script>`/`<style>` before it are skipped, so a `<html`
/// inside them is never taken for the root.
fn find_root_tag(buffer: &[u8]) -> Root {
    const OPEN: &[u8] = b"<html";
    let mut at = 0;
    'scan: while let Some(offset) = buffer[at..].iter().position(|byte| *byte == b'<') {
        let start = at + offset;
        let rest = &buffer[start..];
        if rest.starts_with(b"<!--") {
            match find_ascii_ci(buffer, b"-->", start + 4) {
                Some(end) => {
                    at = end + 3;
                    continue 'scan;
                }
                None => return Root::Incomplete,
            }
        }
        for (open, close) in [
            (b"<script".as_slice(), b"</script".as_slice()),
            (b"<style".as_slice(), b"</style".as_slice()),
        ] {
            if rest.len() >= open.len() && rest[..open.len()].eq_ignore_ascii_case(open) {
                match rest.get(open.len()) {
                    None => return Root::Incomplete,
                    Some(next) if tag_delimiter(*next) => {
                        let Some(closing) = find_ascii_ci(buffer, close, start + open.len()) else {
                            return Root::Incomplete;
                        };
                        let Some(gt) = buffer[closing..].iter().position(|byte| *byte == b'>')
                        else {
                            return Root::Incomplete;
                        };
                        at = closing + gt + 1;
                        continue 'scan;
                    }
                    Some(_) => {}
                }
            }
        }
        if rest.len() >= OPEN.len() && rest[..OPEN.len()].eq_ignore_ascii_case(OPEN) {
            match rest.get(OPEN.len()) {
                None => return Root::Incomplete,
                Some(next) if tag_delimiter(*next) => return Root::Found(start),
                Some(_) => {}
            }
        }
        at = start + 1;
    }
    Root::Incomplete
}

/// The first `<html` open tag with `lang` set (inserted, or its value replaced).
fn rewrite_first_html_tag(buffer: &[u8], lang: &str) -> Rewrite {
    const OPEN: &[u8] = b"<html";
    let Root::Found(start) = find_root_tag(buffer) else {
        return Rewrite::Incomplete;
    };
    let attributes_start = start + OPEN.len();
    let Some(end) = tag_end(buffer, attributes_start) else {
        return Rewrite::Incomplete;
    };
    let attributes = &buffer[attributes_start..end];
    let mut out = Vec::with_capacity(buffer.len() + 16);
    out.extend_from_slice(&buffer[..attributes_start]);
    match existing_lang_value(attributes) {
        Some((value_start, value_end)) => {
            out.extend_from_slice(&attributes[..value_start]);
            out.extend_from_slice(format!("\"{lang}\"").as_bytes());
            out.extend_from_slice(&attributes[value_end..]);
        }
        None => {
            out.extend_from_slice(format!(" lang=\"{lang}\"").as_bytes());
            out.extend_from_slice(attributes);
        }
    }
    out.extend_from_slice(&buffer[end..]);
    Rewrite::Done(out)
}

/// Byte range of the value (with its quotes) of a ` lang=` attribute.
fn existing_lang_value(attributes: &[u8]) -> Option<(usize, usize)> {
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < attributes.len() {
        let byte = attributes[index];
        match quote {
            Some(open) => {
                if byte == open {
                    quote = None;
                }
            }
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte.is_ascii_whitespace() => {
                let name_start = index + 1;
                if attributes
                    .get(name_start..name_start + 5)
                    .is_some_and(|name| name.eq_ignore_ascii_case(b"lang="))
                {
                    let value_start = name_start + 5;
                    let value_end = match attributes.get(value_start) {
                        Some(&open @ (b'"' | b'\'')) => attributes[value_start + 1..]
                            .iter()
                            .position(|&byte| byte == open)
                            .map_or(attributes.len(), |close| value_start + 1 + close + 1),
                        _ => attributes[value_start..]
                            .iter()
                            .position(|byte| byte.is_ascii_whitespace() || *byte == b'/')
                            .map_or(attributes.len(), |stop| value_start + stop),
                    };
                    return Some((value_start, value_end));
                }
            }
            None => {}
        }
        index += 1;
    }
    None
}

struct LangRewrite {
    inner: Pin<Box<dyn Stream<Item = Result<Bytes, axum::Error>> + Send>>,
    lang: &'static str,
    buffer: Vec<u8>,
    /// The tag is written (or given up on): bytes flow through untouched.
    passthrough: bool,
    finished: bool,
}

impl Stream for LangRewrite {
    type Item = Result<Bytes, axum::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = &mut *self;
        if this.finished {
            return Poll::Ready(None);
        }
        loop {
            if this.passthrough {
                return this.inner.as_mut().poll_next(cx);
            }
            match this.inner.as_mut().poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(Err(error))) => {
                    this.passthrough = true;
                    return Poll::Ready(Some(Err(error)));
                }
                Poll::Ready(Some(Ok(chunk))) => {
                    this.buffer.extend_from_slice(&chunk);
                    match rewrite_first_html_tag(&this.buffer, this.lang) {
                        Rewrite::Done(bytes) => {
                            this.passthrough = true;
                            this.buffer = Vec::new();
                            return Poll::Ready(Some(Ok(Bytes::from(bytes))));
                        }
                        Rewrite::Incomplete if this.buffer.len() > HEAD_SCAN_LIMIT => {
                            this.passthrough = true;
                            let bytes = std::mem::take(&mut this.buffer);
                            return Poll::Ready(Some(Ok(Bytes::from(bytes))));
                        }
                        Rewrite::Incomplete => {}
                    }
                }
                Poll::Ready(None) => {
                    this.finished = true;
                    if this.buffer.is_empty() {
                        return Poll::Ready(None);
                    }
                    let bytes = std::mem::take(&mut this.buffer);
                    return Poll::Ready(Some(Ok(Bytes::from(bytes))));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Method, StatusCode};
    use ideapot_application::testkit::determinism_fakes::FakeClock;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn rewritten(buffer: &str, lang: &str) -> Option<String> {
        match rewrite_first_html_tag(buffer.as_bytes(), lang) {
            Rewrite::Incomplete => None,
            Rewrite::Done(bytes) => Some(String::from_utf8(bytes).expect("utf8")),
        }
    }

    #[test]
    fn return_to_accepts_only_same_origin_paths() {
        for accepted in ["/", "/login", "/topic/abc?x=1#y", "/a/b"] {
            assert_eq!(safe_return_to(accepted), accepted);
        }
        let long = format!("/{}", "a".repeat(RETURN_TO_MAX_BYTES));
        for rejected in [
            "",
            "//evil",
            "https://x",
            "http://x/",
            "/\\x",
            "/a\\b",
            "/a\nb",
            "/a\rb",
            "/a\u{0}b",
            "login",
            long.as_str(),
        ] {
            assert_eq!(safe_return_to(rejected), "/", "{rejected:?}");
        }
        let limit = format!("/{}", "a".repeat(RETURN_TO_MAX_BYTES - 1));
        assert_eq!(safe_return_to(&limit), limit);
    }

    #[test]
    fn only_en_and_ko_are_chosen() {
        assert_eq!(chosen_locale("ko"), Some(UiLocale::Ko));
        assert_eq!(chosen_locale("en"), Some(UiLocale::En));
        for other in ["fr", "", "KO", "ko;x", "xx"] {
            assert_eq!(chosen_locale(other), None, "{other:?}");
        }
    }

    #[test]
    fn lang_is_inserted_or_replaced_in_the_first_open_tag_only() {
        assert_eq!(
            rewritten("<!DOCTYPE html><html><head></head>", "ko").as_deref(),
            Some("<!DOCTYPE html><html lang=\"ko\"><head></head>")
        );
        assert_eq!(
            rewritten("<html class=\"a>b\" data-x='1'><body>", "ko").as_deref(),
            Some("<html lang=\"ko\" class=\"a>b\" data-x='1'><body>")
        );
        assert_eq!(
            rewritten("<html lang=\"en\" class=\"x\"><body>", "ko").as_deref(),
            Some("<html lang=\"ko\" class=\"x\"><body>")
        );
        assert_eq!(
            rewritten("<HTML LANG='fr'><body>", "en").as_deref(),
            Some("<HTML LANG=\"en\"><body>")
        );
        // `data-lang` is not `lang`.
        assert_eq!(
            rewritten("<html data-lang=\"x\"><body>", "ko").as_deref(),
            Some("<html lang=\"ko\" data-lang=\"x\"><body>")
        );
        // A second `<html` stays untouched.
        assert_eq!(
            rewritten("<html><body><html lang=\"xx\">", "ko").as_deref(),
            Some("<html lang=\"ko\"><body><html lang=\"xx\">")
        );
        // Not an `<html` tag.
        assert_eq!(
            rewritten("<htmlx><html>", "ko").as_deref(),
            Some("<htmlx><html lang=\"ko\">")
        );
        // Incomplete tag or no tag.
        assert_eq!(rewritten("<html class=\"a", "ko"), None);
        assert_eq!(rewritten("<htm", "ko"), None);
        assert_eq!(rewritten("<html", "ko"), None);
        assert_eq!(rewritten("<p>no tag</p>", "ko"), None);
    }

    async fn html_response(chunks: Vec<&'static str>, cookie: Option<&str>) -> (Response, String) {
        async fn handler(
            axum::extract::Extension(chunks): axum::extract::Extension<Arc<Vec<&'static str>>>,
        ) -> Response {
            let stream = tokio_stream::iter(
                chunks
                    .iter()
                    .map(|chunk| Ok::<_, std::convert::Infallible>(Bytes::from(*chunk)))
                    .collect::<Vec<_>>(),
            );
            let mut response = Response::new(Body::from_stream(stream));
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            response
                .headers_mut()
                .insert(header::CONTENT_LENGTH, HeaderValue::from_static("1"));
            response
        }
        let app = axum::Router::new()
            .route("/", axum::routing::get(handler))
            .layer(axum::Extension(Arc::new(chunks)))
            .layer(axum::middleware::from_fn(html_lang));
        let mut request = axum::http::Request::builder().method(Method::GET).uri("/");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let response = app
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("response");
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, 1 << 20).await.expect("body");
        (
            Response::from_parts(parts, Body::empty()),
            String::from_utf8(bytes.to_vec()).expect("utf8"),
        )
    }

    #[tokio::test]
    async fn html_gets_the_cookie_locale_across_chunk_boundaries() {
        let chunks = vec!["<!DOCTYPE html><ht", "ml cla", "ss=\"x\"><head>", "</head>"];
        let (response, body) = html_response(chunks, Some("a=b; ip_locale=ko")).await;
        assert_eq!(
            body,
            "<!DOCTYPE html><html lang=\"ko\" class=\"x\"><head></head>"
        );
        assert!(response.headers().get(header::CONTENT_LENGTH).is_none());

        let (_, body) = html_response(vec!["<html>x"], None).await;
        assert_eq!(body, "<html lang=\"en\">x");
        let (_, body) = html_response(vec!["<html>x"], Some("ip_locale=xx")).await;
        assert_eq!(body, "<html lang=\"en\">x");
    }

    #[tokio::test]
    async fn html_without_an_open_tag_is_unchanged() {
        let (_, body) = html_response(vec!["<p>frag", "ment</p>"], Some("ip_locale=ko")).await;
        assert_eq!(body, "<p>fragment</p>");
    }

    #[tokio::test]
    async fn non_html_responses_are_untouched() {
        let app = axum::Router::new()
            .route(
                "/",
                axum::routing::get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json")],
                        "<html><p>{}</p>",
                    )
                }),
            )
            .layer(axum::middleware::from_fn(html_lang));
        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .header(header::COOKIE, "ip_locale=ko")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok()),
            Some("15")
        );
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        assert_eq!(&body[..], b"<html><p>{}</p>");
    }

    /// The body chunks and extra headers of a served response.
    type ServedPlan = (Vec<Vec<u8>>, Vec<(header::HeaderName, &'static str)>);

    /// Serves `chunks` as one HTML response with `response_headers`, through the
    /// middleware, for a request carrying one `Cookie` field per entry of `cookies`.
    async fn serve(
        chunks: Vec<Vec<u8>>,
        response_headers: Vec<(header::HeaderName, &'static str)>,
        cookies: &[&str],
    ) -> (HeaderMap, Vec<u8>) {
        async fn handler(
            axum::extract::Extension(plan): axum::extract::Extension<Arc<ServedPlan>>,
        ) -> Response {
            let stream = tokio_stream::iter(
                plan.0
                    .iter()
                    .map(|chunk| Ok::<_, std::convert::Infallible>(Bytes::from(chunk.clone())))
                    .collect::<Vec<_>>(),
            );
            let mut response = Response::new(Body::from_stream(stream));
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            for (name, value) in &plan.1 {
                response
                    .headers_mut()
                    .insert(name.clone(), HeaderValue::from_static(value));
            }
            response
        }
        let app = axum::Router::new()
            .route("/", axum::routing::get(handler))
            .layer(axum::Extension(Arc::new((chunks, response_headers))))
            .layer(axum::middleware::from_fn(html_lang));
        let mut request = axum::http::Request::builder().method(Method::GET).uri("/");
        for cookie in cookies {
            request = request.header(header::COOKIE, *cookie);
        }
        let response = app
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("response");
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, 1 << 22).await.expect("body");
        (parts.headers, bytes.to_vec())
    }

    #[tokio::test]
    async fn the_locale_cookie_in_a_later_cookie_field_is_honored() {
        // The session and the locale arrive as separate `Cookie` fields.
        let (_, body) = serve(
            vec![b"<html>x".to_vec()],
            Vec::new(),
            &["ip_session=opaque", "ip_locale=ko"],
        )
        .await;
        assert_eq!(
            String::from_utf8(body).expect("utf8"),
            "<html lang=\"ko\">x"
        );
    }

    #[test]
    fn a_commented_script_or_style_html_tag_is_not_the_root() {
        assert_eq!(
            rewritten("<!-- <html> --><html lang=\"en\"><body>", "ko").as_deref(),
            Some("<!-- <html> --><html lang=\"ko\"><body>")
        );
        assert_eq!(
            rewritten("<script>var a = '<html>';</script><html>", "ko").as_deref(),
            Some("<script>var a = '<html>';</script><html lang=\"ko\">")
        );
        assert_eq!(
            rewritten("<STYLE>/* <html> */</STYLE ><html>", "ko").as_deref(),
            Some("<STYLE>/* <html> */</STYLE ><html lang=\"ko\">")
        );
        // Unterminated comment or raw text: the root is not known yet.
        assert_eq!(rewritten("<!-- <html> ", "ko"), None);
        assert_eq!(rewritten("<script><html>", "ko"), None);
        // `<scripture>` is not a script tag.
        assert_eq!(
            rewritten("<scripture><html>", "ko").as_deref(),
            Some("<scripture><html lang=\"ko\">")
        );
    }

    #[tokio::test]
    async fn a_comment_split_across_chunks_hides_its_html_tag() {
        let chunks = vec![
            b"<!-- see <ht".to_vec(),
            b"ml> in the do".to_vec(),
            b"cs --><!DOCTYPE html><h".to_vec(),
            b"tml class=\"a\"><body>".to_vec(),
        ];
        let (_, body) = serve(chunks, Vec::new(), &["ip_locale=ko"]).await;
        assert_eq!(
            String::from_utf8(body).expect("utf8"),
            "<!-- see <html> in the docs --><!DOCTYPE html><html lang=\"ko\" class=\"a\"><body>"
        );
    }

    #[tokio::test]
    async fn an_encoded_body_is_passed_through_with_its_headers() {
        let encoded = vec![0x1f, 0x8b, 0x08, 0x00, b'<', b'h', b't', b'm', b'l', b'>'];
        let (headers, body) = serve(
            vec![encoded.clone()],
            vec![
                (header::CONTENT_ENCODING, "gzip"),
                (header::CONTENT_LENGTH, "10"),
            ],
            &["ip_locale=ko"],
        )
        .await;
        assert_eq!(body, encoded);
        assert_eq!(
            headers.get(header::CONTENT_ENCODING).expect("encoding"),
            "gzip"
        );
        assert_eq!(headers.get(header::CONTENT_LENGTH).expect("length"), "10");
    }

    #[tokio::test]
    async fn the_scan_limit_bounds_where_the_root_tag_is_rewritten() {
        let filler = |length: usize| b"x".repeat(length);
        let tag = b"<html>";
        // The tag completes within the scan: rewritten, even when it straddles
        // the limit (the first chunk ends exactly at it, still incomplete).
        let mut head = filler(HEAD_SCAN_LIMIT - 3);
        head.extend_from_slice(b"<ht");
        let (_, body) = serve(
            vec![head.clone(), b"ml>x".to_vec()],
            Vec::new(),
            &["ip_locale=ko"],
        )
        .await;
        let mut expected = head;
        expected.extend_from_slice(b"ml lang=\"ko\">x");
        assert_eq!(body, expected);
        // The scan gave up (the first chunk is incomplete and past the limit):
        // the bytes after it are never rewritten.
        let beyond = filler(HEAD_SCAN_LIMIT + 1);
        let (_, body) = serve(
            vec![beyond.clone(), tag.to_vec()],
            Vec::new(),
            &["ip_locale=ko"],
        )
        .await;
        let mut unchanged = beyond;
        unchanged.extend_from_slice(tag);
        assert_eq!(body, unchanged);
    }

    fn router(cookie_secure: bool) -> axum::Router {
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
            cookie_secure,
        );
        axum::Router::new()
            .route(ideapot_wire::LOCALE_PATH, axum::routing::post(set_locale))
            .with_state(auth.clone())
            .layer(axum::middleware::from_fn_with_state(
                auth,
                crate::auth::authenticate_request,
            ))
    }

    async fn post_choice(
        app: &axum::Router,
        body: &str,
        origin: Option<&str>,
    ) -> axum::response::Response {
        let mut request = axum::http::Request::builder()
            .method(Method::POST)
            .uri(ideapot_wire::LOCALE_PATH)
            .header(header::HOST, "example.test")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        app.clone()
            .oneshot(request.body(Body::from(body.to_owned())).expect("request"))
            .await
            .expect("response")
    }

    fn location(response: &axum::response::Response) -> &str {
        response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .expect("location")
    }

    #[tokio::test]
    async fn choosing_a_locale_sets_only_the_locale_cookie_and_redirects() {
        let app = router(false);
        let response = post_choice(
            &app,
            "locale=ko&return_to=%2Flogin",
            Some("http://example.test"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&response), "/login");
        let cookies: Vec<_> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().expect("cookie").to_owned())
            .collect();
        assert_eq!(
            cookies,
            vec!["ip_locale=ko; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000".to_owned()]
        );

        let secure = post_choice(
            &router(true),
            "locale=en&return_to=%2F",
            Some("http://example.test"),
        )
        .await;
        assert_eq!(
            secure
                .headers()
                .get(header::SET_COOKIE)
                .and_then(|value| value.to_str().ok()),
            Some("ip_locale=en; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000; Secure")
        );
    }

    #[tokio::test]
    async fn an_invalid_choice_changes_no_cookie_and_an_unsafe_return_is_replaced() {
        let app = router(false);
        let invalid = post_choice(
            &app,
            "locale=fr&return_to=%2Flogin",
            Some("http://example.test"),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::SEE_OTHER);
        assert_eq!(location(&invalid), "/login");
        assert!(invalid.headers().get(header::SET_COOKIE).is_none());

        for unsafe_target in [
            "%2F%2Fevil.test",
            "https%3A%2F%2Fx.test",
            "%2F%5Cx",
            "%2Fa%0Ab",
        ] {
            let response = post_choice(
                &app,
                &format!("locale=ko&return_to={unsafe_target}"),
                Some("http://example.test"),
            )
            .await;
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            assert_eq!(location(&response), "/", "{unsafe_target}");
            assert!(response.headers().get(header::SET_COOKIE).is_some());
        }
    }

    #[tokio::test]
    async fn a_mismatched_or_missing_origin_is_denied_without_a_cookie() {
        let app = router(false);
        for origin in [Some("http://attacker.test"), None] {
            let response = post_choice(&app, "locale=ko&return_to=%2F", origin).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            assert!(response.headers().get(header::SET_COOKIE).is_none());
        }
    }
}
