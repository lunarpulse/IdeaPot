// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The credentialed web connection against in-process fake sources: the real
//! `WebFetcher` with the real `FileCredentialStore`. The bearer value reaches
//! only the connection's allowed origins (every hop is re-checked), a
//! response that reflects it is invalid, an atomic file rotation under
//! concurrent fetches never presents a partial value, and neither the value
//! nor any of its forms reaches a log or span at TRACE level from any
//! target — with `reqwest` and `hyper` events captured as the positive
//! control.

use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ideapot_adapters::connector::fake::{DocumentSpec, FakeSource};
use ideapot_adapters::connector::{FileCredentialStore, WebFetcher};
use ideapot_application::connectors_config::{check_address, ConnectorsConfig, WebConnection};
use ideapot_application::input_budget::WebBudget;
use ideapot_application::{
    ConnectorFetchPort, ConnectorIssue, ConnectorSecret, PermittedWebScopes, SecretFileName,
    WebFetchOutcome, WebFetchRequest,
};
use tracing_subscriber::fmt::format::FmtSpan;

const FILE: &str = "fake-auth-docs-token";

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

fn planted() -> String {
    format!(
        "ideapot-planted-{}",
        ideapot_application::Uuid::new_v4().simple()
    )
}

fn markdown(body: &str) -> DocumentSpec {
    DocumentSpec {
        body: body.to_owned(),
        etag: Some("\"v1\"".to_owned()),
        ..DocumentSpec::default()
    }
}

fn redirect(to: &str) -> DocumentSpec {
    DocumentSpec {
        status: 302,
        location: Some(to.to_owned()),
        content_type: None,
        ..DocumentSpec::default()
    }
}

/// Serves `router` on loopback from a runtime of its own, so a test that
/// captures its own thread's logs captures only the client side.
fn serve_elsewhere(router: axum::Router) -> u16 {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            sender.send(listener.local_addr().unwrap().port()).unwrap();
            let _ = axum::serve(listener, router).await;
        });
    });
    receiver.recv().unwrap()
}

struct SecretsDir(PathBuf);

impl SecretsDir {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ideapot-credentials-it-{}",
            ideapot_application::Uuid::new_v4()
        ));
        tokio::fs::create_dir_all(&path).await.unwrap();
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .await
            .unwrap();
        Self(path)
    }

    /// Installs `value` the way an operator rotates: a new file in the same
    /// directory, then an atomic rename over the old one.
    async fn install(&self, value: &str) {
        install_in(&self.0, value).await;
    }

    fn path(&self) -> &Path {
        &self.0
    }

    async fn remove(self) {
        let _ = tokio::fs::remove_dir_all(&self.0).await;
    }
}

async fn install_in(dir: &Path, value: &str) {
    use std::os::unix::fs::PermissionsExt;
    let staged = dir.join(format!(
        ".staged-{}",
        ideapot_application::Uuid::new_v4().simple()
    ));
    tokio::fs::write(&staged, format!("{value}\n"))
        .await
        .unwrap();
    tokio::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))
        .await
        .unwrap();
    tokio::fs::rename(&staged, dir.join(FILE)).await.unwrap();
}

struct Lab {
    docs: FakeSource,
    outside: FakeSource,
    port: u16,
    outside_port: u16,
    config: ConnectorsConfig,
    secrets: SecretsDir,
}

/// `fake-auth-docs` (bearer, two allowed names on one fake server) and a
/// second fake server that is no allowed origin.
async fn lab() -> Lab {
    let docs = FakeSource::new();
    let outside = FakeSource::new();
    let port = serve_elsewhere(docs.documents_router());
    let outside_port = serve_elsewhere(outside.documents_router());
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 4, "basis": "fixture", "connections": [
          {{ "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
             "boundary": "connection_internal", "network": "private",
             "origins": ["http://auth-docs.connector-fake.test:{port}",
                         "http://auth-mirror.connector-fake.test:{port}"],
             "auth": {{"scheme": "bearer", "secret_file": "{FILE}"}},
             "allow_http_credentials": true }} ] }}"#
    ))
    .unwrap();
    Lab {
        docs,
        outside,
        port,
        outside_port,
        config,
        secrets: SecretsDir::new().await,
    }
}

impl Lab {
    async fn fetcher(&self) -> WebFetcher {
        let store = FileCredentialStore::open(&self.config, self.secrets.path().to_str())
            .await
            .unwrap();
        WebFetcher::with_fixture_resolver(self.config.clone(), |_| {
            Some(vec![IpAddr::from([127, 0, 0, 1])])
        })
        .unwrap()
        .with_credentials(store)
    }

    fn url(&self, name: &str, path: &str) -> String {
        format!("http://{name}.connector-fake.test:{}{path}", self.port)
    }

    /// Reads the secret file and fetches `address` with it, as the service
    /// does.
    async fn fetch(&self, fetcher: &WebFetcher, address: &str) -> WebFetchOutcome {
        let name = SecretFileName::new(FILE).unwrap();
        let secret = fetcher.credentials().read(&name).await.ok();
        self.fetch_with(fetcher, address, secret.as_ref()).await
    }

    async fn fetch_with(
        &self,
        fetcher: &WebFetcher,
        address: &str,
        credential: Option<&ConnectorSecret>,
    ) -> WebFetchOutcome {
        let connection = self.config.web("fake-auth-docs").unwrap();
        let checked = check_address(connection, address).expect("address inside the origins");
        fetcher
            .fetch_web(WebFetchRequest {
                connection,
                address: &checked,
                budget: &budget(),
                credential,
                forbidden: &[],
                permitted: &permit(connection),
            })
            .await
    }
}

fn header(docs: &FakeSource, path: &str, name: &str) -> Option<String> {
    docs.last_request_headers(path)
        .into_iter()
        .find(|(header, _)| header == name)
        .map(|(_, value)| value)
}

// ── The header ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_bearer_value_is_sent_to_the_allowed_origin_and_only_there() {
    let lab = lab().await;
    let token = planted();
    lab.secrets.install(&token).await;
    let fetcher = lab.fetcher().await;
    lab.docs.put("/docs/a.md", markdown("# A\n"));
    let outcome = lab
        .fetch(&fetcher, &lab.url("auth-docs", "/docs/a.md"))
        .await;
    assert!(
        matches!(outcome, WebFetchOutcome::Fetched(_)),
        "{outcome:?}"
    );
    assert_eq!(
        header(&lab.docs, "/docs/a.md", "authorization"),
        Some(format!("Bearer {token}"))
    );
    assert_eq!(lab.docs.hits("/docs/a.md"), 1);
    // The value is never in the URL: the request line carries no query and
    // the path is the document's.
    assert_eq!(
        header(&lab.docs, "/docs/a.md", "host").as_deref(),
        Some(format!("auth-docs.connector-fake.test:{}", lab.port).as_str())
    );

    // A redirect to the connection's other allowed origin carries it again
    // (the hop passed the origin re-check).
    lab.docs.put(
        "/docs/to-mirror.md",
        redirect(&lab.url("auth-mirror", "/docs/a.md")),
    );
    let outcome = lab
        .fetch(&fetcher, &lab.url("auth-docs", "/docs/to-mirror.md"))
        .await;
    assert!(
        matches!(outcome, WebFetchOutcome::Fetched(_)),
        "{outcome:?}"
    );
    assert_eq!(
        header(&lab.docs, "/docs/to-mirror.md", "authorization"),
        Some(format!("Bearer {token}"))
    );
    assert_eq!(
        header(&lab.docs, "/docs/a.md", "authorization"),
        Some(format!("Bearer {token}"))
    );

    // A redirect out of the allowed origins is refused and the target gets
    // no request at all (so no header).
    lab.outside.put("/leak.md", markdown("# Leak\n"));
    lab.docs.put(
        "/docs/to-outside.md",
        redirect(&format!(
            "http://auth-docs.connector-fake.test:{}/leak.md",
            lab.outside_port
        )),
    );
    let outcome = lab
        .fetch(&fetcher, &lab.url("auth-docs", "/docs/to-outside.md"))
        .await;
    assert_eq!(outcome, WebFetchOutcome::Refused);
    assert_eq!(lab.outside.hits("/leak.md"), 0);
    assert!(lab.outside.last_request_headers("/leak.md").is_empty());
    // Another scheme or host out of the connection is refused the same way.
    for target in [
        format!("https://auth-docs.connector-fake.test:{}/leak.md", lab.port),
        format!("http://evil.test:{}/leak.md", lab.outside_port),
        format!("http://127.0.0.1:{}/leak.md", lab.outside_port),
    ] {
        lab.docs.put("/docs/hop.md", redirect(&target));
        assert_eq!(
            lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/hop.md"))
                .await,
            WebFetchOutcome::Refused,
            "{target}"
        );
    }
    assert_eq!(lab.outside.hits("/leak.md"), 0);
    lab.secrets.remove().await;
}

#[tokio::test]
async fn a_credentialed_request_carries_no_value_in_its_debug_text() {
    let lab = lab().await;
    let token = planted();
    lab.secrets.install(&token).await;
    let fetcher = lab.fetcher().await;
    let name = SecretFileName::new(FILE).unwrap();
    let secret = fetcher.credentials().read(&name).await.unwrap();
    let connection = lab.config.web("fake-auth-docs").unwrap();
    let checked = check_address(connection, &lab.url("auth-docs", "/docs/a.md")).unwrap();
    let request = WebFetchRequest {
        connection,
        address: &checked,
        budget: &budget(),
        credential: Some(&secret),
        forbidden: &[],
        permitted: &permit(connection),
    };
    let text = format!("{request:?} {secret:?}");
    assert!(text.contains("ConnectorSecret([redacted])"), "{text}");
    assert!(!text.contains(&token));
    // The secret's name appears in the connection's debug text; its value
    // never could.
    assert!(text.contains(FILE), "{text}");
    lab.secrets.remove().await;
}

#[tokio::test]
async fn the_provider_decides_and_a_missing_or_wrong_value_is_access_denied() {
    let lab = lab().await;
    let (a, b) = (planted(), planted());
    lab.secrets.install(&a).await;
    let fetcher = lab.fetcher().await;
    lab.docs.put(
        "/docs/secret.md",
        DocumentSpec {
            accept_bearer: Some(vec![b.clone()]),
            ..markdown("# Secret\n")
        },
    );
    let address = lab.url("auth-docs", "/docs/secret.md");
    // The wrong value.
    assert_eq!(
        lab.fetch(&fetcher, &address).await,
        WebFetchOutcome::Failed(ConnectorIssue::AccessDenied)
    );
    // No credential at all.
    assert_eq!(
        lab.fetch_with(&fetcher, &address, None).await,
        WebFetchOutcome::Failed(ConnectorIssue::AccessDenied)
    );
    assert_eq!(lab.docs.auth_stats("/docs/secret.md"), (0, 1, 1, 0));
    // After the operator rotates the file, the next fetch succeeds.
    lab.secrets.install(&b).await;
    assert!(matches!(
        lab.fetch(&fetcher, &address).await,
        WebFetchOutcome::Fetched(_)
    ));
    assert_eq!(lab.docs.auth_stats("/docs/secret.md"), (1, 1, 1, 0));
    lab.secrets.remove().await;
}

// ── Echo ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_provider_that_reflects_the_value_never_hands_it_back() {
    let lab = lab().await;
    let token = planted();
    lab.secrets.install(&token).await;
    let fetcher = lab.fetcher().await;
    // A 401 that reflects the token in its body, `WWW-Authenticate` and
    // `Set-Cookie`: a closed denial.
    lab.docs.put(
        "/docs/denied.md",
        DocumentSpec {
            accept_bearer: Some(vec!["not-the-token".to_owned()]),
            echo_authorization: true,
            ..markdown("# Denied\n")
        },
    );
    let outcome = lab
        .fetch(&fetcher, &lab.url("auth-docs", "/docs/denied.md"))
        .await;
    assert_eq!(
        outcome,
        WebFetchOutcome::Failed(ConnectorIssue::AccessDenied)
    );
    assert!(!format!("{outcome:?}").contains(&token));
    assert_eq!(lab.docs.auth_stats("/docs/denied.md"), (0, 1, 0, 0));
    // A 200 whose body and `ETag` reflect it is not a document.
    lab.docs.put(
        "/docs/echo.md",
        DocumentSpec {
            accept_bearer: Some(vec![token.clone()]),
            echo_authorization: true,
            ..markdown("# Echo\n")
        },
    );
    let outcome = lab
        .fetch(&fetcher, &lab.url("auth-docs", "/docs/echo.md"))
        .await;
    assert_eq!(
        outcome,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
    assert!(!format!("{outcome:?}").contains(&token));
    // The control: the same document without the echo is fetched.
    lab.docs.put(
        "/docs/echo.md",
        DocumentSpec {
            accept_bearer: Some(vec![token.clone()]),
            ..markdown("# Echo\n")
        },
    );
    assert!(matches!(
        lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/echo.md"))
            .await,
        WebFetchOutcome::Fetched(_)
    ));
    // The ETag alone reflecting it is enough.
    lab.docs.put(
        "/docs/etag.md",
        DocumentSpec {
            etag: Some(format!("\"{token}\"")),
            body: "# Etag\n".to_owned(),
            ..DocumentSpec::default()
        },
    );
    assert_eq!(
        lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/etag.md"))
            .await,
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
    lab.secrets.remove().await;
}

// ── Rotation under load ────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_atomic_rotation_under_concurrent_fetches_never_presents_a_partial_value() {
    let lab = lab().await;
    let (a, b) = (planted(), planted());
    lab.secrets.install(&a).await;
    let fetcher = Arc::new(lab.fetcher().await);
    lab.docs.put(
        "/docs/rotate.md",
        DocumentSpec {
            accept_bearer: Some(vec![a.clone(), b.clone()]),
            ..markdown("# Rotate\n")
        },
    );
    let address = lab.url("auth-docs", "/docs/rotate.md");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (dir, stop) = (lab.secrets.path().to_path_buf(), stop.clone());
        let (a, b) = (a.clone(), b.clone());
        tokio::spawn(async move {
            let mut flip = false;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                install_in(&dir, if flip { &a } else { &b }).await;
                flip = !flip;
            }
        })
    };
    let mut tasks = tokio::task::JoinSet::new();
    let (workers, rounds) = (8usize, 10usize);
    for _ in 0..workers {
        let fetcher = fetcher.clone();
        let address = address.clone();
        let config = lab.config.clone();
        tasks.spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..rounds {
                let name = SecretFileName::new(FILE).unwrap();
                let secret = fetcher.credentials().read(&name).await.unwrap();
                let value = secret.expose().to_owned();
                let connection = config.web("fake-auth-docs").unwrap();
                let checked = check_address(connection, &address).unwrap();
                let outcome = fetcher
                    .fetch_web(WebFetchRequest {
                        connection,
                        address: &checked,
                        budget: &budget(),
                        credential: Some(&secret),
                        forbidden: &[],
                        permitted: &permit(connection),
                    })
                    .await;
                assert!(
                    matches!(outcome, WebFetchOutcome::Fetched(_)),
                    "{outcome:?}"
                );
                seen.push(value);
            }
            seen
        });
    }
    let mut read = Vec::new();
    while let Some(done) = tasks.join_next().await {
        read.extend(done.unwrap());
    }
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writer.await.unwrap();
    assert_eq!(read.len(), workers * rounds);
    assert!(read.iter().all(|value| value == &a || value == &b));
    // The provider saw only complete values: every request was accepted.
    assert_eq!(
        lab.docs.auth_stats("/docs/rotate.md"),
        ((workers * rounds) as u64, 0, 0, 0)
    );
    lab.secrets.remove().await;
}

// ── Logs and spans ─────────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Sink {
    type Writer = Sink;

    fn make_writer(&'a self) -> Sink {
        self.clone()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn trace_logs_and_spans_of_every_target_never_hold_the_value() {
    let lab = lab().await;
    let (a, b) = (planted(), planted());
    lab.secrets.install(&a).await;
    let fetcher = lab.fetcher().await;
    lab.docs.put(
        "/docs/ok.md",
        DocumentSpec {
            accept_bearer: Some(vec![a.clone()]),
            ..markdown("# Ok\n")
        },
    );
    lab.docs.put(
        "/docs/denied.md",
        DocumentSpec {
            accept_bearer: Some(vec![b.clone()]),
            echo_authorization: true,
            ..markdown("# Denied\n")
        },
    );
    lab.docs.put(
        "/docs/echo.md",
        DocumentSpec {
            accept_bearer: Some(vec![a.clone()]),
            echo_authorization: true,
            ..markdown("# Echo\n")
        },
    );
    lab.docs.put(
        "/docs/hop.md",
        redirect(&format!(
            "http://auth-docs.connector-fake.test:{}/leak.md",
            lab.outside_port
        )),
    );
    let sink = Sink::default();
    // The only test of this binary that installs a subscriber: global, so
    // the `log` records `reqwest` writes are bridged to it as well.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(sink.clone())
        .with_ansi(false)
        .with_target(true)
        .with_span_events(FmtSpan::FULL)
        .try_init()
        .expect("the only global subscriber of this test binary");
    // Every credentialed path: success, denial with a reflecting provider,
    // a reflecting success, a refused redirect and a wrong secret.
    let mut outcomes = Vec::new();
    for path in [
        "/docs/ok.md",
        "/docs/denied.md",
        "/docs/echo.md",
        "/docs/hop.md",
    ] {
        outcomes.push(lab.fetch(&fetcher, &lab.url("auth-docs", path)).await);
    }
    assert!(matches!(outcomes[0], WebFetchOutcome::Fetched(_)));
    assert_eq!(
        outcomes[1],
        WebFetchOutcome::Failed(ConnectorIssue::AccessDenied)
    );
    assert_eq!(
        outcomes[2],
        WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
    );
    assert_eq!(outcomes[3], WebFetchOutcome::Refused);
    let logs = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
    // The positive control: the capture saw the HTTP client (`reqwest`'s
    // bridged records) and the connection machinery (`hyper-util`) at TRACE.
    assert!(logs.contains("reqwest"), "reqwest events were captured");
    assert!(logs.contains("hyper_util"), "hyper events were captured");
    assert!(!logs.is_empty());
    for secret in [&a, &b] {
        for form in ideapot_application::secret_forms(secret) {
            assert!(!logs.contains(&form), "a form of a secret is in the logs");
        }
    }
    // The connector code itself makes no span or event.
    assert!(
        !logs.contains("ideapot_adapters"),
        "the connector adapter must not log or span"
    );
    // The provider really received the value (the test is not vacuous).
    assert_eq!(
        header(&lab.docs, "/docs/ok.md", "authorization"),
        Some(format!("Bearer {a}"))
    );
    lab.secrets.remove().await;
}

// ── The fake provider's controls ───────────────────────────────────────────

#[tokio::test]
async fn the_fake_judges_after_its_hold_and_reports_counts_without_tokens() {
    let docs = FakeSource::new();
    let port = serve_elsewhere(docs.documents_router());
    let control_port = serve_elsewhere(docs.control_router());
    let client = reqwest::Client::new();
    let (a, b) = (planted(), planted());
    let control = format!("http://127.0.0.1:{control_port}/__control");
    let document = format!("http://127.0.0.1:{port}/docs/held.md");
    let put = |accept: &str, hold_ms: u64| {
        let client = client.clone();
        let url = format!("{control}/documents/docs/held.md");
        let body = format!(
            r##"{{"body":"# Held\n","etag":"\"v1\"","accept_bearer":["{accept}"],"hold_ms":{hold_ms},"echo_authorization":true}}"##
        );
        async move {
            let response = client
                .put(url)
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 204);
        }
    };
    let counts = || {
        let client = client.clone();
        let url = format!("{control}/auth/docs/held.md");
        async move {
            let text = client.get(url).send().await.unwrap().text().await.unwrap();
            text
        }
    };
    put(&a, 400).await;
    // The first request waits at the fake; the document then changes to
    // accept only `b`: the held request is judged against the new document.
    let held = {
        let (client, document, token) = (client.clone(), document.clone(), a.clone());
        tokio::spawn(async move {
            client
                .get(document)
                .header("authorization", format!("Bearer {token}"))
                .send()
                .await
                .unwrap()
                .status()
        })
    };
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(
        counts().await,
        r#"{"accepted":0,"rejected":0,"missing":0,"pending":1}"#
    );
    put(&b, 0).await;
    assert_eq!(held.await.unwrap(), 401);
    assert_eq!(
        counts().await,
        r#"{"accepted":0,"rejected":1,"missing":0,"pending":0}"#
    );
    // Accepted, and a request without any credential.
    let accepted = client
        .get(&document)
        .header("authorization", format!("Bearer {b}"))
        .send()
        .await
        .unwrap();
    assert_eq!(accepted.status(), 200);
    let missing = client.get(&document).send().await.unwrap();
    assert_eq!(missing.status(), 401);
    // The counts never carry a token, though the provider reflects tokens in
    // its responses (the misbehavior the connector must survive).
    let text = counts().await;
    assert_eq!(
        text,
        r#"{"accepted":1,"rejected":1,"missing":1,"pending":0}"#
    );
    assert!(!text.contains(&a) && !text.contains(&b));
    assert!(accepted.text().await.unwrap().contains(&b));
    // The hit counter is the entry-1 one: every request counts.
    assert_eq!(docs.hits("/docs/held.md"), 3);
}

// ── Provider-chosen redirects and reflections in short fields ─────────────

#[tokio::test]
async fn a_redirect_that_carries_the_token_is_never_requested() {
    let lab = lab().await;
    let token = planted();
    lab.secrets.install(&token).await;
    let fetcher = lab.fetcher().await;
    lab.docs.put("/docs/target.md", markdown("# Target\n"));
    let forms = ideapot_application::secret_forms(&token);
    assert!(forms.len() >= 10);
    for (index, form) in forms.iter().enumerate() {
        // Same-origin hops whose path (raw or percent-decoded) holds the
        // token in one of its forms; the hop itself must get no request.
        let hop = format!("/docs/{form}");
        let encoded: String = form
            .bytes()
            .map(|byte| format!("%{byte:02X}"))
            .collect::<String>();
        for (location, requested) in [
            (format!("{}{hop}", lab.url("auth-docs", "")), hop.clone()),
            (
                format!("{}/docs/{encoded}", lab.url("auth-docs", "")),
                format!("/docs/{form}"),
            ),
        ] {
            let start = format!("/docs/start-{index}.md");
            lab.docs.put(&start, redirect(&location));
            lab.docs.put(&requested, markdown("# Hop\n"));
            let outcome = lab.fetch(&fetcher, &lab.url("auth-docs", &start)).await;
            assert_eq!(
                outcome,
                WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
                "{form}"
            );
            assert_eq!(lab.docs.hits(&requested), 0, "no request to the hop {form}");
        }
    }
    // A near miss is an ordinary hop.
    let mut near = token.clone();
    near.replace_range(token.len() / 2..token.len() / 2 + 1, "~");
    lab.docs.put(&format!("/docs/{near}"), markdown("# Near\n"));
    lab.docs.put(
        "/docs/start-near.md",
        redirect(&lab.url("auth-docs", &format!("/docs/{near}"))),
    );
    assert!(matches!(
        lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/start-near.md"))
            .await,
        WebFetchOutcome::Fetched(_)
    ));
    lab.secrets.remove().await;
}

#[tokio::test]
async fn encoded_reflections_in_the_etag_are_invalid_and_near_misses_are_not() {
    let lab = lab().await;
    let token = planted();
    lab.secrets.install(&token).await;
    let fetcher = lab.fetcher().await;
    for form in ideapot_application::secret_forms(&token) {
        lab.docs.put(
            "/docs/etag.md",
            DocumentSpec {
                etag: Some(format!("\"{form}\"")),
                body: "# Etag\n".to_owned(),
                ..DocumentSpec::default()
            },
        );
        assert_eq!(
            lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/etag.md"))
                .await,
            WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
            "{form}"
        );
        let mut near = form.clone();
        near.replace_range(form.len() / 2..form.len() / 2 + 1, "~");
        lab.docs.put(
            "/docs/etag.md",
            DocumentSpec {
                etag: Some(format!("\"{near}\"")),
                body: "# Etag\n".to_owned(),
                ..DocumentSpec::default()
            },
        );
        assert!(
            matches!(
                lab.fetch(&fetcher, &lab.url("auth-docs", "/docs/etag.md"))
                    .await,
                WebFetchOutcome::Fetched(_)
            ),
            "{near}"
        );
    }
    lab.secrets.remove().await;
}

#[tokio::test]
async fn a_credential_in_the_initial_address_is_a_refusal_and_an_old_value_is_never_a_hop() {
    let lab = lab().await;
    let (a, b) = (planted(), planted());
    lab.secrets.install(&b).await;
    let fetcher = lab.fetcher().await;
    let name = SecretFileName::new(FILE).unwrap();
    let current = fetcher.credentials().read(&name).await.unwrap();
    let old = ConnectorSecret::new(a.clone()).unwrap();
    let connection = lab.config.web("fake-auth-docs").unwrap();
    for form in ideapot_application::secret_forms(&b) {
        // The member's own address carrying the current credential: refused
        // (not recordable), with no request.
        let path = format!("/docs/{form}");
        lab.docs.put(&path, markdown("# Own\n"));
        assert_eq!(
            send_with(
                connection,
                &fetcher,
                &current,
                lab.url("auth-docs", &path),
                &[]
            )
            .await,
            WebFetchOutcome::Refused,
            "{form}"
        );
        assert_eq!(lab.docs.hits(&path), 0);
    }
    // After a rotation the previous value is forbidden in every hop: the
    // provider redirects the retry to a path that carries it.
    for form in ideapot_application::secret_forms(&a) {
        let hop = format!("/docs/{form}");
        lab.docs.put(&hop, markdown("# Old\n"));
        lab.docs
            .put("/docs/rotated.md", redirect(&lab.url("auth-docs", &hop)));
        assert_eq!(
            send_with(
                connection,
                &fetcher,
                &current,
                lab.url("auth-docs", "/docs/rotated.md"),
                &[&old, &current]
            )
            .await,
            WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
            "{form}"
        );
        assert_eq!(lab.docs.hits(&hop), 0, "no request carried the old value");
        // The control: without the old value forbidden the hop is requested.
        let allowed = send_with(
            connection,
            &fetcher,
            &current,
            lab.url("auth-docs", "/docs/rotated.md"),
            &[],
        )
        .await;
        // (A space cannot be a served path, so that form has no control.)
        assert!(
            form.contains(' ') || matches!(allowed, WebFetchOutcome::Fetched(_)),
            "{form}"
        );
        lab.docs.put(&hop, markdown("# Old\n"));
    }
    lab.secrets.remove().await;
}

async fn send_with(
    connection: &ideapot_application::connectors_config::WebConnection,
    fetcher: &WebFetcher,
    current: &ConnectorSecret,
    address: String,
    forbidden: &[&ConnectorSecret],
) -> WebFetchOutcome {
    let checked = check_address(connection, &address).unwrap();
    fetcher
        .fetch_web(WebFetchRequest {
            connection,
            address: &checked,
            budget: &budget(),
            credential: Some(current),
            forbidden,
            permitted: &permit(connection),
        })
        .await
}
