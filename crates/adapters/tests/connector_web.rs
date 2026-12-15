// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded web fetcher against in-process fake sources: formats, size and
//! time budgets, status mapping, redirects (inside, outside, to metadata, too
//! many) and every address refusal, each asserted by the fake sources' own
//! hit counters so a refusal that still reached the network cannot pass.

use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use ideapot_adapters::connector::fake::{DocumentSpec, FakeSource};
use ideapot_adapters::connector::WebFetcher;
use ideapot_application::connectors_config::{check_address, ConnectorsConfig, WebConnection};
use ideapot_application::input_budget::WebBudget;
use ideapot_application::{
    ConnectorFetchPort, ConnectorIssue, OnlineFormat, PermittedWebScopes, WebFetchOutcome,
    WebFetchRequest,
};

const FIXTURE: &str = include_str!("../../../e2e/fixtures/connector-web.json");
/// What `/docs/tracer.md` serves, exactly as the fixture stores it.
const TRACER_BODY: &str =
    "# Pilot rollout notes\r\n\r\nThe pilot starts with two teams.\r\nEach team reports weekly.\r\n";

fn budget() -> WebBudget {
    WebBudget {
        max_bytes: 1_048_576,
        max_chars: 200_000,
        timeout_ms: 3_000,
        max_redirects: 3,
    }
}

/// Every origin of the connection under one grant: the fetches that are not
/// about scopes.
fn permit(connection: &WebConnection) -> PermittedWebScopes {
    PermittedWebScopes::whole_connection(connection, ideapot_application::Uuid::from_u128(1))
}

struct Lab {
    docs: FakeSource,
    port: u16,
    config: ConnectorsConfig,
    lookups: Arc<Mutex<Vec<String>>>,
}

/// A fake source on a loopback port; `fake-docs` (private network) allows
/// `http://connector-fake:{port}` and `fake-public` (public network) allows
/// `http://public-web.connector-fake.test:{port}`.
async fn lab() -> Lab {
    let docs = FakeSource::from_fixture(FIXTURE).expect("fixture");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = docs.documents_router();
    tokio::spawn(async move {
        let _ = axum_serve(listener, router).await;
    });
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "fake-docs", "kind": "web", "label": "Fake team docs",
             "boundary": "connection_internal", "network": "private",
             "auth": {{"scheme": "none"}}, "origins": ["http://connector-fake:{port}"] }},
          {{ "id": "fake-public", "kind": "web", "label": "Fake public web",
             "boundary": "public_web", "network": "public",
             "auth": {{"scheme": "none"}}, "origins": ["http://public-web.connector-fake.test:{port}"] }} ] }}"#
    ))
    .unwrap();
    Lab {
        docs,
        port,
        config,
        lookups: Arc::new(Mutex::new(Vec::new())),
    }
}

async fn axum_serve(listener: tokio::net::TcpListener, router: axum::Router) {
    axum::serve(listener, router).await.unwrap();
}

impl Lab {
    /// A fetcher whose names resolve through `resolver` (every lookup is
    /// recorded) and that permits loopback only for these fixtures.
    fn fetcher(
        &self,
        resolver: impl Fn(&str) -> Option<Vec<IpAddr>> + Send + Sync + 'static,
    ) -> WebFetcher {
        let lookups = self.lookups.clone();
        WebFetcher::with_fixture_resolver(self.config.clone(), move |host| {
            lookups.lock().unwrap().push(host.to_owned());
            resolver(host)
        })
        .unwrap()
    }

    fn loopback(&self) -> WebFetcher {
        self.fetcher(|_| Some(vec![IpAddr::from([127, 0, 0, 1])]))
    }

    fn url(&self, path: &str) -> String {
        format!("http://connector-fake:{}{path}", self.port)
    }

    async fn fetch(
        &self,
        fetcher: &WebFetcher,
        connection: &str,
        address: &str,
    ) -> WebFetchOutcome {
        self.fetch_within(fetcher, connection, address, &budget())
            .await
    }

    async fn fetch_within(
        &self,
        fetcher: &WebFetcher,
        connection: &str,
        address: &str,
        budget: &WebBudget,
    ) -> WebFetchOutcome {
        let connection = self.config.web(connection).unwrap();
        let checked = check_address(connection, address).expect("address inside the origin");
        fetcher
            .fetch_web(WebFetchRequest {
                connection,
                address: &checked,
                budget,
                credential: None,
                forbidden: &[],
                permitted: &permit(connection),
            })
            .await
    }
}

fn fetched(outcome: WebFetchOutcome) -> ideapot_application::FetchedBody {
    match outcome {
        WebFetchOutcome::Fetched(body) => body,
        other => panic!("expected a fetched document, got {other:?}"),
    }
}

#[tokio::test]
async fn an_etag_document_is_fetched_with_its_marker_and_format() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let body = fetched(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/tracer.md"))
            .await,
    );
    assert_eq!(body.bytes, TRACER_BODY.as_bytes());
    assert_eq!(body.etag.as_deref(), Some("\"tracer-v1\""));
    assert_eq!(body.format, OnlineFormat::Markdown);
    assert_eq!(body.final_address, lab.url("/docs/tracer.md"));
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 1);
    // The request carries no credential, cookie or referrer, takes no
    // compression and names the connector.
    let headers = lab.docs.last_request_headers("/docs/tracer.md");
    let has = |name: &str| headers.iter().any(|(key, _)| key == name);
    for forbidden in ["authorization", "cookie", "referer", "proxy-authorization"] {
        assert!(!has(forbidden), "{forbidden}");
    }
    let value = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(value("accept-encoding"), Some("identity"));
    assert_eq!(value("user-agent"), Some("IdeaPot-connector/1"));
    assert_eq!(value("accept"), Some("text/markdown, text/plain;q=0.9"));
}

#[tokio::test]
async fn a_document_without_an_etag_has_none_and_plain_text_is_plain_text() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let body = fetched(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/plain.txt"))
            .await,
    );
    assert_eq!(body.etag, None);
    assert_eq!(body.format, OnlineFormat::PlainText);
    assert_eq!(
        body.bytes,
        b"Pilot checklist\nShip the onboarding guide first.\n"
    );
}

#[tokio::test]
async fn a_redirect_inside_the_origin_is_followed_and_a_query_redirect_is_refused() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let body = fetched(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/redirect-inside"))
            .await,
    );
    assert_eq!(body.final_address, lab.url("/docs/tracer.md"));
    assert_eq!(lab.docs.hits("/docs/redirect-inside"), 1);
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 1);
    lab.docs.put(
        "/docs/redirect-query",
        DocumentSpec {
            status: 302,
            location: Some("/docs/tracer.md?lang=en&token=SECRET#frag".into()),
            ..DocumentSpec::default()
        },
    );
    // A redirect with a query is refused like any other address outside the
    // allowed ones, and its target gets no request.
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/redirect-query"))
            .await,
        WebFetchOutcome::Refused
    );
    assert_eq!(lab.docs.hits("/docs/redirect-query"), 1);
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 1);
}

#[tokio::test]
async fn a_redirect_outside_the_origins_is_refused_and_its_target_gets_no_request() {
    let lab = lab().await;
    // A second listener stands for the forbidden target; it must stay unhit.
    let other = FakeSource::from_fixture(FIXTURE).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other_port = listener.local_addr().unwrap().port();
    let router = other.documents_router();
    tokio::spawn(async move { axum_serve(listener, router).await });
    let fetcher = lab.loopback();
    for (path, location) in [
        (
            "/docs/out-port",
            format!("http://connector-fake:{other_port}/docs/tracer.md"),
        ),
        (
            "/docs/out-host",
            format!("http://app-e2e:{other_port}/docs/tracer.md"),
        ),
        (
            "/docs/out-scheme",
            format!("https://connector-fake:{}/docs/tracer.md", lab.port),
        ),
        (
            "/docs/out-literal",
            format!("http://127.0.0.1:{other_port}/docs/tracer.md"),
        ),
        (
            "/docs/out-v6",
            format!("http://[::1]:{other_port}/docs/tracer.md"),
        ),
        (
            "/docs/out-metadata",
            "http://169.254.169.254/latest/meta-data/".to_owned(),
        ),
        (
            "/docs/out-userinfo",
            format!("http://u:p@connector-fake:{}/docs/tracer.md", lab.port),
        ),
        (
            "/docs/out-ftp",
            "ftp://connector-fake/docs/tracer.md".to_owned(),
        ),
        ("/docs/out-file", "file:///etc/passwd".to_owned()),
        (
            "/docs/out-public",
            format!(
                "http://public-web.connector-fake.test:{}/docs/tracer.md",
                lab.port
            ),
        ),
    ] {
        lab.docs.put(
            path,
            DocumentSpec {
                status: 302,
                location: Some(location),
                ..DocumentSpec::default()
            },
        );
        assert_eq!(
            lab.fetch(&fetcher, "fake-docs", &lab.url(path)).await,
            WebFetchOutcome::Refused,
            "{path}"
        );
    }
    assert_eq!(
        other.hits("/docs/tracer.md"),
        0,
        "no request reached the forbidden target"
    );
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 0);
    // Names that are not allowed (or are literals) were never even resolved.
    let looked_up = lab.lookups.lock().unwrap().clone();
    for never in [
        "app-e2e",
        "169.254.169.254",
        "127.0.0.1",
        "::1",
        "ftp",
        "public-web.connector-fake.test",
    ] {
        assert!(
            !looked_up.iter().any(|host| host == never),
            "{never}: {looked_up:?}"
        );
    }
    // The shipped fixture's own redirect documents behave the same.
    for path in [
        "/docs/redirect-outside",
        "/docs/redirect-metadata",
        "/docs/redirect-public",
    ] {
        assert_eq!(
            lab.fetch(&fetcher, "fake-docs", &lab.url(path)).await,
            WebFetchOutcome::Refused,
            "{path}"
        );
    }
}

#[tokio::test]
async fn too_many_redirects_is_an_invalid_response_and_the_limit_itself_is_allowed() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    for (from, to) in [
        ("/docs/r1", "/docs/r2"),
        ("/docs/r2", "/docs/r3"),
        ("/docs/r3", "/docs/tracer.md"),
        ("/docs/s1", "/docs/r1"),
    ] {
        lab.docs.put(
            from,
            DocumentSpec {
                status: 302,
                location: Some(to.into()),
                ..DocumentSpec::default()
            },
        );
    }
    // r1 -> r2 -> r3 -> tracer: three redirects, the limit.
    assert!(matches!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/r1")).await,
        WebFetchOutcome::Fetched(_)
    ));
    // s1 -> r1 -> r2 -> r3 -> tracer: four.
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/s1")).await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
    // A loop never ends either.
    lab.docs.put(
        "/docs/loop",
        DocumentSpec {
            status: 302,
            location: Some("/docs/loop".into()),
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/loop"))
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
    assert_eq!(lab.docs.hits("/docs/loop"), 4);
    // A redirect without a usable Location is an invalid response too.
    lab.docs.put(
        "/docs/no-location",
        DocumentSpec {
            status: 302,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/no-location"))
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
}

#[tokio::test]
async fn statuses_map_to_closed_reasons() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    for (status, expected) in [
        (401, ConnectorIssue::AccessDenied),
        (403, ConnectorIssue::AccessDenied),
        (404, ConnectorIssue::NotFound),
        (410, ConnectorIssue::NotFound),
        (429, ConnectorIssue::RateLimited),
        (500, ConnectorIssue::ProviderError),
        (502, ConnectorIssue::ProviderError),
        (503, ConnectorIssue::ProviderError),
        (204, ConnectorIssue::InvalidResponse),
        (206, ConnectorIssue::InvalidResponse),
        // Every other non-2xx, non-redirect status is the source's error.
        (300, ConnectorIssue::ProviderError),
        (304, ConnectorIssue::ProviderError),
        (400, ConnectorIssue::ProviderError),
        (418, ConnectorIssue::ProviderError),
    ] {
        let path = format!("/docs/status-{status}");
        lab.docs.put(
            &path,
            DocumentSpec {
                status,
                body: "PROVIDER-ERROR-BODY".into(),
                ..DocumentSpec::default()
            },
        );
        assert_eq!(
            lab.fetch(&fetcher, "fake-docs", &lab.url(&path)).await,
            WebFetchOutcome::Failed(expected),
            "{status}"
        );
    }
    // A path the source does not hold is a 404 too.
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/missing.md"))
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::NotFound)
    );
}

#[tokio::test]
async fn only_markdown_and_plain_text_in_utf8_are_accepted() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let put = |name: &str, content_type: Option<&str>, encoding: Option<&str>| {
        let path = format!("/docs/{name}");
        lab.docs.put(
            &path,
            DocumentSpec {
                content_type: content_type.map(str::to_owned),
                content_encoding: encoding.map(str::to_owned),
                body: "# Text\n".into(),
                ..DocumentSpec::default()
            },
        );
        path
    };
    for (name, content_type, expected) in [
        ("md-bare", Some("text/markdown"), true),
        ("md-utf8", Some("text/markdown; charset=utf-8"), true),
        ("md-upper", Some("TEXT/Markdown; Charset=UTF-8"), true),
        ("md-quoted", Some("text/markdown; charset=\"utf-8\""), true),
        ("plain-ascii", Some("text/plain; charset=us-ascii"), true),
        ("plain-bare", Some("text/plain"), true),
        ("html", Some("text/html; charset=utf-8"), false),
        ("json", Some("application/json"), false),
        ("pdf", Some("application/pdf"), false),
        ("octet", Some("application/octet-stream"), false),
        ("latin1", Some("text/plain; charset=iso-8859-1"), false),
        ("utf16", Some("text/plain; charset=utf-16"), false),
        ("md-latin1", Some("text/markdown; charset=latin1"), false),
        ("other-param", Some("text/plain; format=flowed"), false),
        ("prefix", Some("text/plainx"), false),
        ("missing", None, false),
    ] {
        let path = put(name, content_type, None);
        let outcome = lab.fetch(&fetcher, "fake-docs", &lab.url(&path)).await;
        if expected {
            assert!(
                matches!(outcome, WebFetchOutcome::Fetched(_)),
                "{name}: {outcome:?}"
            );
        } else {
            assert_eq!(
                outcome,
                WebFetchOutcome::Failed(ConnectorIssue::UnsupportedFormat),
                "{name}"
            );
        }
    }
    // Compression is never decoded: anything but identity is invalid.
    for (name, encoding, expected) in [
        ("enc-identity", "identity", true),
        ("enc-identity-upper", "Identity", true),
        ("enc-gzip", "gzip", false),
        ("enc-br", "br", false),
        ("enc-deflate", "deflate", false),
        ("enc-multi", "identity, gzip", false),
    ] {
        let path = put(name, Some("text/markdown"), Some(encoding));
        let outcome = lab.fetch(&fetcher, "fake-docs", &lab.url(&path)).await;
        if expected {
            assert!(
                matches!(outcome, WebFetchOutcome::Fetched(_)),
                "{name}: {outcome:?}"
            );
        } else {
            assert_eq!(
                outcome,
                WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
                "{name}"
            );
        }
    }
}

#[tokio::test]
async fn the_size_limit_holds_for_a_declared_length_and_for_a_chunked_body() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let small = WebBudget {
        max_bytes: 100_000,
        ..budget()
    };
    // A declared length over the limit: the body is not read to the end.
    let huge: u64 = 48 * 1024 * 1024;
    lab.docs.put(
        "/docs/huge.md",
        DocumentSpec {
            size_bytes: huge,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch_within(&fetcher, "fake-docs", &lab.url("/docs/huge.md"), &small)
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::TooLarge)
    );
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        lab.docs.bytes_sent("/docs/huge.md") < huge / 2,
        "the client stopped reading: {} of {huge} bytes were pulled",
        lab.docs.bytes_sent("/docs/huge.md")
    );
    // Exactly at the limit is accepted, one byte more is not (declared).
    lab.docs.put(
        "/docs/exact.md",
        DocumentSpec {
            size_bytes: 100_000,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        fetched(
            lab.fetch_within(&fetcher, "fake-docs", &lab.url("/docs/exact.md"), &small)
                .await
        )
        .bytes
        .len(),
        100_000
    );
    lab.docs.put(
        "/docs/over.md",
        DocumentSpec {
            size_bytes: 100_001,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch_within(&fetcher, "fake-docs", &lab.url("/docs/over.md"), &small)
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::TooLarge)
    );
    // No Content-Length: the accumulated bytes are counted.
    lab.docs.put(
        "/docs/chunked-over.md",
        DocumentSpec {
            size_bytes: 400_000,
            chunked: true,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch_within(
            &fetcher,
            "fake-docs",
            &lab.url("/docs/chunked-over.md"),
            &small
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::TooLarge)
    );
    lab.docs.put(
        "/docs/chunked-exact.md",
        DocumentSpec {
            size_bytes: 100_000,
            chunked: true,
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        fetched(
            lab.fetch_within(
                &fetcher,
                "fake-docs",
                &lab.url("/docs/chunked-exact.md"),
                &small
            )
            .await
        )
        .bytes
        .len(),
        100_000
    );
}

#[tokio::test]
async fn a_slow_source_times_out_including_the_body_and_redirect_time() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let quick = WebBudget {
        timeout_ms: 400,
        ..budget()
    };
    lab.docs.put(
        "/docs/slow.md",
        DocumentSpec {
            delay_ms: 1_500,
            body: "late".into(),
            ..DocumentSpec::default()
        },
    );
    let started = tokio::time::Instant::now();
    assert_eq!(
        lab.fetch_within(&fetcher, "fake-docs", &lab.url("/docs/slow.md"), &quick)
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::TimedOut)
    );
    assert!(started.elapsed() < std::time::Duration::from_millis(1_200));
    // Two redirects of 250 ms each exceed 400 ms in total although neither
    // alone does.
    for (from, to) in [("/docs/t1", "/docs/t2"), ("/docs/t2", "/docs/t3")] {
        lab.docs.put(
            from,
            DocumentSpec {
                status: 302,
                location: Some(to.into()),
                delay_ms: 250,
                ..DocumentSpec::default()
            },
        );
    }
    lab.docs.put(
        "/docs/t3",
        DocumentSpec {
            delay_ms: 250,
            body: "end".into(),
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch_within(&fetcher, "fake-docs", &lab.url("/docs/t1"), &quick)
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::TimedOut)
    );
    // Within the budget the same chain succeeds.
    assert!(matches!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/t1")).await,
        WebFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn any_blocked_resolved_address_refuses_the_whole_name_before_a_connection() {
    let lab = lab().await;
    let public_url = format!(
        "http://public-web.connector-fake.test:{}/docs/tracer.md",
        lab.port
    );
    let v4 = |a, b, c, d| IpAddr::from([a, b, c, d]);
    let cases: Vec<(&str, Vec<IpAddr>)> = vec![
        // The public policy refuses a private answer on its own ...
        ("private only", vec![v4(10, 0, 0, 1)]),
        ("192.168", vec![v4(192, 168, 1, 5)]),
        ("172.16", vec![v4(172, 16, 0, 9)]),
        // ... and a mixed answer where one address is fine and one is not.
        (
            "private then loopback",
            vec![v4(10, 0, 0, 1), v4(127, 0, 0, 1)],
        ),
        (
            "loopback then metadata",
            vec![v4(127, 0, 0, 1), v4(169, 254, 169, 254)],
        ),
        (
            "metadata last",
            vec![v4(127, 0, 0, 1), v4(127, 0, 0, 1), v4(169, 254, 169, 254)],
        ),
        (
            "link-local v6",
            vec![v4(127, 0, 0, 1), "fe80::1".parse().unwrap()],
        ),
        (
            "mapped metadata",
            vec![v4(127, 0, 0, 1), "::ffff:169.254.169.254".parse().unwrap()],
        ),
        ("cgnat", vec![v4(127, 0, 0, 1), v4(100, 64, 0, 1)]),
        ("unspecified", vec![v4(0, 0, 0, 0)]),
        (
            "azure wire server",
            vec![v4(127, 0, 0, 1), v4(168, 63, 129, 16)],
        ),
    ];
    for (name, answers) in cases {
        let fetcher = lab.fetcher(move |_| Some(answers.clone()));
        assert_eq!(
            lab.fetch(&fetcher, "fake-public", &public_url).await,
            WebFetchOutcome::Refused,
            "{name}"
        );
    }
    // The private policy still refuses loopback-class answers that are not
    // the fixture's own loopback: metadata and link-local mixed in.
    let private_url = lab.url("/docs/tracer.md");
    for (name, answers) in [
        ("metadata", vec![v4(169, 254, 169, 254)]),
        (
            "loopback ok, metadata",
            vec![v4(127, 0, 0, 1), v4(169, 254, 169, 254)],
        ),
        (
            "v6 link-local",
            vec![v4(127, 0, 0, 1), "fe80::1".parse().unwrap()],
        ),
        ("multicast", vec![v4(224, 0, 0, 1)]),
    ] {
        let fetcher = lab.fetcher(move |_| Some(answers.clone()));
        assert_eq!(
            lab.fetch(&fetcher, "fake-docs", &private_url).await,
            WebFetchOutcome::Refused,
            "private {name}"
        );
    }
    assert_eq!(
        lab.docs.hits("/docs/tracer.md"),
        0,
        "no refused answer led to a request"
    );
    // A name that does not resolve is the source being unreachable.
    let fetcher = lab.fetcher(|_| None);
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &private_url).await,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError)
    );
    let fetcher = lab.fetcher(|_| Some(Vec::new()));
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &private_url).await,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError)
    );
    // A clean answer connects (the fixture's loopback stands for it).
    let fetcher = lab.loopback();
    assert!(matches!(
        lab.fetch(&fetcher, "fake-docs", &private_url).await,
        WebFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_redirect_target_that_resolves_to_a_blocked_address_is_refused_without_a_request() {
    let lab = lab().await;
    // Both names are allowed origins of one public connection; the second
    // name resolves to a private address.
    let port = lab.port;
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "two-names", "kind": "web", "label": "Two names",
             "boundary": "public_web", "network": "public",
             "auth": {{"scheme": "none"}}, "origins": ["http://first.docs.test:{port}", "http://second.docs.test:{port}"] }} ] }}"#
    ))
    .unwrap();
    let fetcher = WebFetcher::with_fixture_resolver(config.clone(), |host| match host {
        "first.docs.test" => Some(vec![IpAddr::from([127, 0, 0, 1])]),
        "second.docs.test" => Some(vec![IpAddr::from([10, 1, 2, 3])]),
        _ => None,
    })
    .unwrap();
    lab.docs.put(
        "/docs/to-second",
        DocumentSpec {
            status: 302,
            location: Some(format!("http://second.docs.test:{port}/docs/tracer.md")),
            ..DocumentSpec::default()
        },
    );
    let connection = config.web("two-names").unwrap();
    let checked = check_address(
        connection,
        &format!("http://first.docs.test:{port}/docs/to-second"),
    )
    .unwrap();
    let outcome = fetcher
        .fetch_web(WebFetchRequest {
            connection,
            address: &checked,
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &permit(connection),
        })
        .await;
    assert_eq!(outcome, WebFetchOutcome::Refused);
    assert_eq!(lab.docs.hits("/docs/to-second"), 1);
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 0);
}

#[tokio::test]
async fn the_operational_guard_refuses_loopback_names_and_literals() {
    // No fixture allowance here: `localhost` really resolves to loopback.
    let docs = FakeSource::from_fixture(FIXTURE).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = docs.documents_router();
    tokio::spawn(async move { axum_serve(listener, router).await });
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "local", "kind": "web", "label": "Local", "boundary": "connection_internal",
             "network": "private", "auth": {{"scheme": "none"}}, "origins": ["http://localhost:{port}"] }} ] }}"#
    ))
    .unwrap();
    let fetcher = WebFetcher::new(
        config.clone(),
        ideapot_adapters::connector::FileCredentialStore::unconfigured(),
    )
    .unwrap();
    let connection = config.web("local").unwrap();
    let checked = check_address(
        connection,
        &format!("http://localhost:{port}/docs/tracer.md"),
    )
    .unwrap();
    let outcome = fetcher
        .fetch_web(WebFetchRequest {
            connection,
            address: &checked,
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &permit(connection),
        })
        .await;
    assert_eq!(outcome, WebFetchOutcome::Refused);
    assert_eq!(docs.hits("/docs/tracer.md"), 0);
}

#[tokio::test]
async fn a_connection_that_is_not_the_configured_one_is_refused() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    // A look-alike connection with a widened policy must not be trusted.
    let mut forged = lab.config.web("fake-public").unwrap().clone();
    forged.network = ideapot_application::connectors_config::NetworkPolicy::Private;
    let checked = check_address(
        &forged,
        &format!(
            "http://public-web.connector-fake.test:{}/docs/tracer.md",
            lab.port
        ),
    )
    .unwrap();
    assert_eq!(
        fetcher
            .fetch_web(WebFetchRequest {
                connection: &forged,
                address: &checked,
                budget: &budget(),
                credential: None,
                forbidden: &[],
                permitted: &permit(&forged),
            })
            .await,
        WebFetchOutcome::Refused
    );
    let mut unknown = forged.clone();
    unknown.id = "other".into();
    assert_eq!(
        fetcher
            .fetch_web(WebFetchRequest {
                connection: &unknown,
                address: &checked,
                budget: &budget(),
                credential: None,
                forbidden: &[],
                permitted: &permit(&unknown),
            })
            .await,
        WebFetchOutcome::Refused
    );
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 0);
}

#[tokio::test]
async fn the_control_api_drives_the_fake_and_counts_hits() {
    // The same routers the compose service serves, over real sockets.
    let docs = FakeSource::from_fixture(FIXTURE).unwrap();
    let doc_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let control_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let doc_port = doc_listener.local_addr().unwrap().port();
    let control_port = control_listener.local_addr().unwrap().port();
    let source = docs.clone();
    tokio::spawn(async move { source.serve(doc_listener, control_listener).await });
    let client = reqwest::Client::new();
    let control = format!("http://127.0.0.1:{control_port}/__control");
    let page = format!("http://127.0.0.1:{doc_port}/docs/unique-1.md");
    // Unknown path: 0 hits; a request counts even when the answer is 404.
    let hits = |path: &str| {
        let client = client.clone();
        let url = format!("{control}/hits{path}");
        async move { client.get(url).send().await.unwrap().text().await.unwrap() }
    };
    assert_eq!(hits("/docs/unique-1.md").await, r#"{"hits":0}"#);
    assert_eq!(client.get(&page).send().await.unwrap().status(), 404);
    assert_eq!(hits("/docs/unique-1.md").await, r#"{"hits":1}"#);
    // PUT stores (omitted keys take their defaults), GET serves it.
    let put = client
        .put(format!("{control}/documents/docs/unique-1.md"))
        .json(&serde_json::json!({"body": "Hello\r\n", "etag": "\"u1\""}))
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), 204);
    let served = client.get(&page).send().await.unwrap();
    assert_eq!(served.status(), 200);
    assert_eq!(
        served.headers()["content-type"],
        "text/markdown; charset=utf-8"
    );
    assert_eq!(served.headers()["etag"], "\"u1\"");
    assert_eq!(served.text().await.unwrap(), "Hello\r\n");
    assert_eq!(hits("/docs/unique-1.md").await, r#"{"hits":2}"#);
    // null removes a header; invalid specs are refused; DELETE removes.
    client
        .put(format!("{control}/documents/docs/unique-1.md"))
        .json(&serde_json::json!({"content_type": null, "etag": null, "location": null}))
        .send()
        .await
        .unwrap();
    let served = client.get(&page).send().await.unwrap();
    assert!(served.headers().get("content-type").is_none());
    assert!(served.headers().get("etag").is_none());
    for bad in [
        serde_json::json!({"status": 99}),
        serde_json::json!({"unknown": 1}),
        serde_json::json!({"etag": "a\nb"}),
    ] {
        let response = client
            .put(format!("{control}/documents/docs/unique-1.md"))
            .json(&bad)
            .send()
            .await
            .unwrap();
        assert!(response.status().is_client_error(), "{bad}");
    }
    assert_eq!(
        client
            .delete(format!("{control}/documents/docs/unique-1.md"))
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(client.get(&page).send().await.unwrap().status(), 404);
    // The control routes are not served on the documents port.
    let leaked = client
        .get(format!(
            "http://127.0.0.1:{doc_port}/__control/hits/docs/unique-1.md"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(leaked.status(), 404);
    // The shipped fixture serves its documents.
    let tracer = client
        .get(format!("http://127.0.0.1:{doc_port}/docs/tracer.md"))
        .send()
        .await
        .unwrap();
    assert_eq!(tracer.headers()["etag"], "\"tracer-v1\"");
    assert_eq!(tracer.text().await.unwrap(), TRACER_BODY);
}

/// A raw TCP source: answers every connection with `reply` (read first, so
/// the request is consumed) and closes it. Returns its port.
async fn raw_source(reply: &'static [u8]) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buffer = [0u8; 2048];
                let _ = socket.read(&mut buffer).await;
                let _ = socket.write_all(reply).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    port
}

/// A fetcher for one private connection whose origin is `origin` on `port`.
fn single(scheme: &str, port: u16) -> (WebFetcher, ConnectorsConfig) {
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "raw", "kind": "web", "label": "Raw", "boundary": "connection_internal",
             "network": "private", "auth": {{"scheme": "none"}}, "origins": ["{scheme}://connector-fake:{port}"] }} ] }}"#
    ))
    .unwrap();
    let fetcher = WebFetcher::with_fixture_resolver(config.clone(), |_| {
        Some(vec![IpAddr::from([127, 0, 0, 1])])
    })
    .unwrap();
    (fetcher, config)
}

async fn fetch_raw(
    fetcher: &WebFetcher,
    config: &ConnectorsConfig,
    address: &str,
) -> WebFetchOutcome {
    let connection = config.web("raw").unwrap();
    let checked = check_address(connection, address).expect("address inside the origin");
    fetcher
        .fetch_web(WebFetchRequest {
            connection,
            address: &checked,
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &permit(connection),
        })
        .await
}

#[tokio::test]
async fn unreachable_dropped_truncated_and_broken_responses_follow_the_common_table() {
    // Connection refused: a port nobody listens on.
    let closed = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let (fetcher, config) = single("http", closed);
    assert_eq!(
        fetch_raw(
            &fetcher,
            &config,
            &format!("http://connector-fake:{closed}/a.md")
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
        "connection refused"
    );
    // The source accepts and hangs up before any answer.
    let port = raw_source(b"").await;
    let (fetcher, config) = single("http", port);
    assert_eq!(
        fetch_raw(
            &fetcher,
            &config,
            &format!("http://connector-fake:{port}/a.md")
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
        "dropped before the response"
    );
    // A response that is not HTTP at all.
    let port = raw_source(b"this is not http\r\n\r\n").await;
    let (fetcher, config) = single("http", port);
    assert_eq!(
        fetch_raw(
            &fetcher,
            &config,
            &format!("http://connector-fake:{port}/a.md")
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
        "broken response head"
    );
    // The answer announces a longer body than it sends: a truncated body.
    let port = raw_source(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 100\r\n\r\nshort",
    )
    .await;
    let (fetcher, config) = single("http", port);
    assert_eq!(
        fetch_raw(
            &fetcher,
            &config,
            &format!("http://connector-fake:{port}/a.md")
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
        "truncated body"
    );
    // A TLS origin whose server speaks plain text: the handshake fails.
    let port = raw_source(b"HTTP/1.1 200 OK\r\n\r\n").await;
    let (fetcher, config) = single("https", port);
    assert_eq!(
        fetch_raw(
            &fetcher,
            &config,
            &format!("https://connector-fake:{port}/a.md")
        )
        .await,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
        "TLS failure"
    );
    // Bytes that are not UTF-8 reach the application unchanged; it names
    // them an invalid response (see its normalization).
    let lab = lab().await;
    lab.docs.put(
        "/docs/latin1.md",
        DocumentSpec {
            body_base64: Some("Y2Fm6Q==".into()),
            ..DocumentSpec::default()
        },
    );
    let fetcher = lab.loopback();
    let body = fetched(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/latin1.md"))
            .await,
    );
    assert_eq!(body.bytes, b"caf\xe9");
}

/// Provider text planted in the body, a header and a redirect `Location`
/// query never reaches an outcome (closed values only) or a log or span.
#[tokio::test]
async fn planted_provider_text_reaches_no_outcome_log_or_span() {
    const MARKER: &str = "PROVIDER-SECRET-MARKER-31337";
    let capture = ideapot_application::testkit::log_capture::LogCapture::start();
    // Positive control: the capture sees an event emitted on this thread.
    tracing::info!(control = "capture-is-live");
    assert!(
        capture.text().contains("capture-is-live"),
        "{}",
        capture.text()
    );
    let lab = lab().await;
    let fetcher = lab.loopback();
    for status in [401u16, 403, 404, 410, 418, 429, 500, 503] {
        let path = format!("/docs/marked-{status}");
        lab.docs.put(
            &path,
            DocumentSpec {
                status,
                body: format!("{MARKER} body"),
                headers: [
                    ("x-provider-note".to_owned(), format!("{MARKER} header")),
                    ("www-authenticate".to_owned(), format!("Bearer {MARKER}")),
                ]
                .into(),
                ..DocumentSpec::default()
            },
        );
        let outcome = lab.fetch(&fetcher, "fake-docs", &lab.url(&path)).await;
        assert!(matches!(outcome, WebFetchOutcome::Failed(_)), "{status}");
        assert!(!format!("{outcome:?}").contains(MARKER), "{status}");
    }
    // A redirect whose Location query carries the marker is refused and its
    // target is never requested.
    lab.docs.put(
        "/docs/marked-redirect",
        DocumentSpec {
            status: 302,
            location: Some(format!("/docs/tracer.md?token={MARKER}")),
            ..DocumentSpec::default()
        },
    );
    let hits_before = lab.docs.hits("/docs/tracer.md");
    let outcome = lab
        .fetch(&fetcher, "fake-docs", &lab.url("/docs/marked-redirect"))
        .await;
    assert_eq!(outcome, WebFetchOutcome::Refused);
    assert_eq!(lab.docs.hits("/docs/tracer.md"), hits_before);
    // A marked body of a document that is not text, and one that is too long.
    lab.docs.put(
        "/docs/marked-image",
        DocumentSpec {
            content_type: Some("image/png".into()),
            body: MARKER.into(),
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch(&fetcher, "fake-docs", &lab.url("/docs/marked-image"))
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::UnsupportedFormat)
    );
    // A status reason phrase carrying the marker (raw HTTP/1.1 head).
    let port =
        raw_source(b"HTTP/1.1 503 PROVIDER-SECRET-MARKER-31337\r\nContent-Length: 0\r\n\r\n").await;
    let (raw, raw_config) = single("http", port);
    let phrased = fetch_raw(
        &raw,
        &raw_config,
        &format!("http://connector-fake:{port}/a.md"),
    )
    .await;
    assert_eq!(
        phrased,
        WebFetchOutcome::Failed(ConnectorIssue::ProviderError)
    );
    assert!(!format!("{phrased:?}").contains(MARKER));
    assert!(
        !capture.text().contains(MARKER),
        "no log or span carries provider text: {}",
        capture.text()
    );
}

#[tokio::test]
async fn a_redirect_out_of_the_grant_is_refused_even_on_the_same_origin() {
    let lab = lab().await;
    let fetcher = lab.loopback();
    let connection = lab.config.web("fake-docs").unwrap();
    let origin = format!("http://connector-fake:{}", lab.port);
    let mut permitted = PermittedWebScopes::none();
    permitted.insert(
        "fake-docs",
        ideapot_application::Uuid::from_u128(7),
        ideapot_application::WebScope::new(&origin, Some("/docs/scoped/")).unwrap(),
    );
    let redirect = |location: &str| DocumentSpec {
        status: 302,
        location: Some(location.into()),
        ..DocumentSpec::default()
    };
    lab.docs.put(
        "/docs/scoped/ok.md",
        DocumentSpec {
            body: "# Scoped\n".into(),
            etag: Some("\"s1\"".into()),
            ..DocumentSpec::default()
        },
    );
    lab.docs
        .put("/docs/scoped/inside", redirect("/docs/scoped/ok.md"));
    lab.docs
        .put("/docs/scoped/out", redirect("/docs/tracer.md"));
    lab.docs
        .put("/docs/scoped/sibling", redirect("/docs/scopedX/ok.md"));
    lab.docs
        .put("/docs/scoped/two-hops", redirect("/docs/scoped/out"));
    let fetch = |path: &str| {
        let checked = check_address(connection, &lab.url(path)).unwrap();
        let fetcher = &fetcher;
        let permitted = &permitted;
        async move {
            fetcher
                .fetch_web(WebFetchRequest {
                    connection,
                    address: &checked,
                    budget: &budget(),
                    credential: None,
                    forbidden: &[],
                    permitted,
                })
                .await
        }
    };

    // The control: a hop that stays inside the grant is followed.
    let body = fetched(fetch("/docs/scoped/inside").await);
    assert_eq!(body.final_address, lab.url("/docs/scoped/ok.md"));
    assert_eq!(lab.docs.hits("/docs/scoped/ok.md"), 1);

    // A hop to the same origin but outside the grant is refused and its
    // target is never requested; so is a hop later in the chain.
    for (path, target) in [
        ("/docs/scoped/out", "/docs/tracer.md"),
        ("/docs/scoped/sibling", "/docs/scopedX/ok.md"),
        ("/docs/scoped/two-hops", "/docs/tracer.md"),
    ] {
        assert_eq!(fetch(path).await, WebFetchOutcome::Refused, "{path}");
        assert_eq!(lab.docs.hits(target), 0, "{target} was requested");
    }
    // The first hop is judged too: an address outside the grant is never requested.
    assert_eq!(fetch("/docs/tracer.md").await, WebFetchOutcome::Refused);
    assert_eq!(lab.docs.hits("/docs/tracer.md"), 0);
}
