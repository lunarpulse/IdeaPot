// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded web fetcher behind `ConnectorFetchPort`.
//!
//! One `reqwest` client per connection, each with: no proxy, no cookie jar,
//! no automatic redirects, no body decoding (`Accept-Encoding: identity`), no
//! connection reuse, and a guard resolver. The guard resolves a name itself
//! and hands the connector only addresses that all passed the connection's
//! network policy, so a name that resolves to even one blocked address is
//! refused before any connection and a later re-resolution can never swap an
//! address in (DNS rebinding). Hosts given as IP literals bypass resolvers,
//! so they are checked against the same table before the request.
//!
//! Redirects are followed by hand: every hop is checked again against the
//! connection's allowed origins by the application's pure check, then against
//! the network policy when its name is resolved; more than `max_redirects`
//! hops is an invalid response. The whole fetch (redirects and body) runs
//! inside `web.timeout_ms`; the body is bounded by `Content-Length` and by
//! the bytes actually received.
//!
//! Failures are closed values: no status, header, address or body text
//! leaves this module, and nothing here logs.

use std::collections::BTreeMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ideapot_application::connectors_config::{
    check_redirect, CheckedAddress, ConnectorsConfig, NetworkPolicy,
};
use ideapot_application::input_budget::WebBudget;
use ideapot_application::{
    ConnectorFetchPort, ConnectorIssue, FetchedBody, OnlineFormat, WebFetchOutcome, WebFetchRequest,
};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_ENCODING, CONTENT_ENCODING};
use reqwest::{redirect, Client, StatusCode, Url};

use super::address::ip_allowed;

/// A name resolved to at least one address the policy refuses.
#[derive(Debug)]
struct BlockedAddress;

impl std::fmt::Display for BlockedAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("address not allowed")
    }
}

impl std::error::Error for BlockedAddress {}

/// The name could not be resolved at all.
#[derive(Debug)]
struct Unresolved;

impl std::fmt::Display for Unresolved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("name not resolved")
    }
}

impl std::error::Error for Unresolved {}

type Lookup = Pin<Box<dyn Future<Output = Option<Vec<IpAddr>>> + Send>>;

/// How names become addresses; the system resolver in operation, a script in
/// the adapter tests.
trait NameLookup: Send + Sync {
    fn lookup(&self, host: &str) -> Lookup;
}

struct SystemLookup;

impl NameLookup for SystemLookup {
    fn lookup(&self, host: &str) -> Lookup {
        let host = host.to_owned();
        Box::pin(async move {
            let found = tokio::net::lookup_host((host.as_str(), 0)).await.ok()?;
            Some(found.map(|address| address.ip()).collect())
        })
    }
}

/// What the guard accepts: the connection's network policy, plus (fake
/// sources only) loopback for in-process fixtures.
#[derive(Clone, Copy)]
struct Guard {
    policy: NetworkPolicy,
    #[cfg(feature = "connector-fake")]
    allow_loopback: bool,
}

impl Guard {
    fn operational(policy: NetworkPolicy) -> Self {
        Self {
            policy,
            #[cfg(feature = "connector-fake")]
            allow_loopback: false,
        }
    }

    fn permits(self, ip: IpAddr) -> bool {
        #[cfg(feature = "connector-fake")]
        if self.allow_loopback && ip.is_loopback() {
            return true;
        }
        ip_allowed(ip, self.policy)
    }
}

struct GuardResolver {
    guard: Guard,
    names: Arc<dyn NameLookup>,
}

impl Resolve for GuardResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let guard = self.guard;
        let lookup = self.names.lookup(name.as_str());
        Box::pin(async move {
            let found = lookup
                .await
                .filter(|found| !found.is_empty())
                .ok_or_else(|| Box::new(Unresolved) as Box<dyn std::error::Error + Send + Sync>)?;
            if !found.iter().all(|ip| guard.permits(*ip)) {
                return Err(Box::new(BlockedAddress) as Box<dyn std::error::Error + Send + Sync>);
            }
            let addresses: Addrs = Box::new(
                found
                    .into_iter()
                    .map(|ip| SocketAddr::new(ip, 0))
                    .collect::<Vec<_>>()
                    .into_iter(),
            );
            Ok(addresses)
        })
    }
}

/// The source answered with something that is not a readable HTTP response
/// head (hyper's own parse predicates; no error text is read).
fn malformed_head(error: &reqwest::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if let Some(hyper) = cause.downcast_ref::<hyper::Error>() {
            return hyper.is_parse() || hyper.is_parse_status() || hyper.is_parse_too_large();
        }
        source = cause.source();
    }
    false
}

/// The reqwest error says the guard refused the name.
fn refused_by_guard(error: &reqwest::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if cause.is::<BlockedAddress>() {
            return true;
        }
        source = cause.source();
    }
    false
}

/// Fetches online documents for the configured web connections.
pub struct WebFetcher {
    config: ConnectorsConfig,
    clients: BTreeMap<String, (Client, Guard)>,
}

fn build_client(guard: Guard, names: Arc<dyn NameLookup>) -> Result<Client, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("text/markdown, text/plain;q=0.9"),
    );
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .user_agent("IdeaPot-connector/1")
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(10))
        .dns_resolver(Arc::new(GuardResolver { guard, names }))
        .build()
        .map_err(|_| "connectors: the web client could not be built".to_owned())
}

impl WebFetcher {
    /// One guarded client per configured connection.
    pub fn new(config: ConnectorsConfig) -> Result<Self, String> {
        Self::build(config, Arc::new(SystemLookup), Guard::operational)
    }

    fn build(
        config: ConnectorsConfig,
        names: Arc<dyn NameLookup>,
        guard: impl Fn(NetworkPolicy) -> Guard,
    ) -> Result<Self, String> {
        let mut clients = BTreeMap::new();
        for connection in config.connections() {
            let guard = guard(connection.network);
            clients.insert(
                connection.id.clone(),
                (build_client(guard, names.clone())?, guard),
            );
        }
        Ok(Self { config, clients })
    }

    async fn run(
        &self,
        client: &Client,
        guard: Guard,
        request: WebFetchRequest<'_>,
    ) -> WebFetchOutcome {
        let WebFetchRequest {
            connection,
            address,
            budget,
        } = request;
        let mut current = address.clone();
        let mut redirects = 0u32;
        loop {
            let Ok(url) = Url::parse(current.request_url()) else {
                return WebFetchOutcome::Refused;
            };
            if !matches!(url.scheme(), "http" | "https") {
                return WebFetchOutcome::Refused;
            }
            // Names go through the guard resolver; IP literals do not, so
            // they meet the same table here. (Url parsing has already turned
            // every numeric spelling into the canonical dotted or bracketed
            // form.)
            let literal = url
                .host_str()
                .map(|host| host.trim_start_matches('[').trim_end_matches(']'))
                .and_then(|host| host.parse::<IpAddr>().ok());
            if literal.is_some_and(|ip| !guard.permits(ip)) {
                return WebFetchOutcome::Refused;
            }
            let response = match client.get(url).send().await {
                Ok(response) => response,
                Err(error) if refused_by_guard(&error) => return WebFetchOutcome::Refused,
                Err(error) if error.is_timeout() => {
                    return WebFetchOutcome::Failed(ConnectorIssue::TimedOut)
                }
                Err(error) if malformed_head(&error) => {
                    return WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
                }
                Err(_) => return WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
            };
            let status = response.status();
            if matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            ) {
                redirects += 1;
                if redirects > budget.max_redirects {
                    return WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse);
                }
                let Some(location) = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                else {
                    return WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse);
                };
                let Some(next) = check_redirect(connection, &current, location) else {
                    return WebFetchOutcome::Refused;
                };
                current = next;
                continue;
            }
            return match status {
                StatusCode::OK => read_body(response, &current, budget).await,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    WebFetchOutcome::Failed(ConnectorIssue::AccessDenied)
                }
                StatusCode::NOT_FOUND | StatusCode::GONE => {
                    WebFetchOutcome::Failed(ConnectorIssue::NotFound)
                }
                StatusCode::TOO_MANY_REQUESTS => {
                    WebFetchOutcome::Failed(ConnectorIssue::RateLimited)
                }
                // A 2xx that is not a document (204, 206, ...) is a response
                // that cannot be read; every other status (5xx, other 4xx,
                // 1xx, a 3xx that is no redirect) is the source's error.
                status if status.is_success() => {
                    WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
                }
                _ => WebFetchOutcome::Failed(ConnectorIssue::ProviderError),
            };
        }
    }
}

/// `text/markdown` or `text/plain` with at most a UTF-8 or US-ASCII charset
/// (any case, optionally quoted) and no other parameter.
fn format_of(headers: &HeaderMap) -> Option<OnlineFormat> {
    let value = headers
        .get(reqwest::header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .to_ascii_lowercase();
    let mut parts = value.split(';');
    let format = match parts.next()?.trim() {
        "text/markdown" => OnlineFormat::Markdown,
        "text/plain" => OnlineFormat::PlainText,
        _ => return None,
    };
    for parameter in parts {
        let (name, value) = parameter.split_once('=')?;
        let value = value.trim().trim_matches('"');
        if name.trim() != "charset" || !matches!(value, "utf-8" | "us-ascii") {
            return None;
        }
    }
    Some(format)
}

/// Every `Content-Encoding` value must be `identity`: nothing is decoded.
fn encoded(headers: &HeaderMap) -> bool {
    headers.get_all(CONTENT_ENCODING).iter().any(|value| {
        value
            .to_str()
            .map_or(true, |text| !text.trim().eq_ignore_ascii_case("identity"))
    })
}

async fn read_body(
    mut response: reqwest::Response,
    address: &CheckedAddress,
    budget: &WebBudget,
) -> WebFetchOutcome {
    if encoded(response.headers()) {
        return WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse);
    }
    let Some(format) = format_of(response.headers()) else {
        return WebFetchOutcome::Failed(ConnectorIssue::UnsupportedFormat);
    };
    // Declared size first: nothing is read for a document that announces more
    // than the budget.
    if response
        .content_length()
        .is_some_and(|length| length > budget.max_bytes)
    {
        return WebFetchOutcome::Failed(ConnectorIssue::TooLarge);
    }
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if (bytes.len() as u64).saturating_add(chunk.len() as u64) > budget.max_bytes {
                    return WebFetchOutcome::Failed(ConnectorIssue::TooLarge);
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(error) if error.is_timeout() => {
                return WebFetchOutcome::Failed(ConnectorIssue::TimedOut)
            }
            // The headers arrived and the body ended early or broke: a
            // truncated body, not an unreachable source.
            Err(_) => return WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse),
        }
    }
    WebFetchOutcome::Fetched(FetchedBody {
        final_address: address.display().to_owned(),
        format,
        bytes,
        etag,
    })
}

#[async_trait]
impl ConnectorFetchPort for WebFetcher {
    fn config(&self) -> &ConnectorsConfig {
        &self.config
    }

    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome {
        let Some((client, guard)) = self.clients.get(&request.connection.id) else {
            return WebFetchOutcome::Refused;
        };
        // The connection must be the configured one: a request carrying a
        // look-alike connection value is refused, never trusted.
        if self.config.web(&request.connection.id) != Some(request.connection) {
            return WebFetchOutcome::Refused;
        }
        let limit = Duration::from_millis(request.budget.timeout_ms);
        match tokio::time::timeout(limit, self.run(client, *guard, request)).await {
            Ok(outcome) => outcome,
            Err(_) => WebFetchOutcome::Failed(ConnectorIssue::TimedOut),
        }
    }
}

/// Fixture constructors for the adapter tests and the test-kit's fake
/// sources: names resolve through a script instead of DNS, and loopback
/// addresses are permitted so in-process listeners can serve documents.
/// Every other address still meets the connection's real policy.
#[cfg(feature = "connector-fake")]
impl WebFetcher {
    /// Every name resolves to loopback.
    pub fn for_loopback_fixture(config: ConnectorsConfig) -> Result<Self, String> {
        Self::with_fixture_resolver(config, |_| Some(vec![IpAddr::from([127, 0, 0, 1])]))
    }

    /// Names resolve through `resolver` (`None` is an unresolvable name).
    pub fn with_fixture_resolver(
        config: ConnectorsConfig,
        resolver: impl Fn(&str) -> Option<Vec<IpAddr>> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        struct Script<F>(F);
        impl<F: Fn(&str) -> Option<Vec<IpAddr>> + Send + Sync> NameLookup for Script<F> {
            fn lookup(&self, host: &str) -> Lookup {
                let found = (self.0)(host);
                Box::pin(async move { found })
            }
        }
        Self::build(config, Arc::new(Script(resolver)), |policy| Guard {
            policy,
            allow_loopback: true,
        })
    }
}
