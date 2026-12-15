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
//! connection's allowed origins by the application's pure check and against
//! the topic's scope grants (`WebFetchRequest::permitted`; a hop outside every
//! grant is refused even on the same origin), then against
//! the network policy when its name is resolved; more than `max_redirects`
//! hops is an invalid response. The whole fetch (redirects and body) runs
//! inside `web.timeout_ms`; the body is bounded by `Content-Length` and by
//! the bytes actually received.
//!
//! A `bearer` connection's secret arrives with the request (the application
//! reads the file once per fetch). It is sent as a sensitive `Authorization`
//! header on every hop that passed the origin re-check, so a redirect out of
//! the connection never carries it, never over `http` unless the connection
//! allows it, and never in a URL. A 200 whose body, `ETag` or final address
//! contains the secret is an invalid response and is kept nowhere.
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
    ConnectorCredentialPort, ConnectorFetchPort, ConnectorIssue, ConversationFetchOutcome,
    ConversationFetchRequest, FetchedBody, GitFetchOutcome, GitFetchRequest, GitTrackOutcome,
    GitTrackRequest, OnlineFormat, WebFetchOutcome, WebFetchRequest,
};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING,
};
use reqwest::{redirect, Client, StatusCode, Url};

use super::address::ip_allowed;
use super::auth;
use super::credential::FileCredentialStore;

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

pub(super) type Lookup = Pin<Box<dyn Future<Output = Option<Vec<IpAddr>>> + Send>>;

/// How names become addresses; the system resolver in operation, a script in
/// the adapter tests.
pub(super) trait NameLookup: Send + Sync {
    fn lookup(&self, host: &str) -> Lookup;
}

pub(super) struct SystemLookup;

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
pub(super) struct Guard {
    policy: NetworkPolicy,
    #[cfg(feature = "connector-fake")]
    allow_loopback: bool,
}

impl Guard {
    pub(super) fn operational(policy: NetworkPolicy) -> Self {
        Self {
            policy,
            #[cfg(feature = "connector-fake")]
            allow_loopback: false,
        }
    }

    /// The guard of an in-process fixture: loopback is permitted.
    #[cfg(feature = "connector-fake")]
    pub(super) fn loopback_fixture(policy: NetworkPolicy) -> Self {
        Self {
            policy,
            allow_loopback: true,
        }
    }

    pub(super) fn permits(self, ip: IpAddr) -> bool {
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
pub(super) fn malformed_head(error: &reqwest::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if let Some(hyper) = cause.downcast_ref::<hyper::Error>() {
            // `is_parse` covers every parse kind (invalid head, status, head
            // too large); the narrower predicates need hyper's server feature,
            // which a build without the fake source does not enable.
            return hyper.is_parse();
        }
        source = cause.source();
    }
    false
}

/// The reqwest error says the guard refused the name.
pub(super) fn refused_by_guard(error: &reqwest::Error) -> bool {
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
    credentials: FileCredentialStore,
}

/// A client that follows no redirect, takes no proxy and no compression, and
/// resolves names only through the guard.
pub(super) fn build_client(
    guard: Guard,
    names: Arc<dyn NameLookup>,
    accept: &'static str,
) -> Result<Client, String> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static(accept));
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
        .map_err(|_| "connectors: the client could not be built".to_owned())
}

impl WebFetcher {
    /// One guarded client per configured connection, reading secrets from
    /// `credentials`.
    pub fn new(config: ConnectorsConfig, credentials: FileCredentialStore) -> Result<Self, String> {
        Self::build(
            config,
            credentials,
            Arc::new(SystemLookup),
            Guard::operational,
        )
    }

    fn build(
        config: ConnectorsConfig,
        credentials: FileCredentialStore,
        names: Arc<dyn NameLookup>,
        guard: impl Fn(NetworkPolicy) -> Guard,
    ) -> Result<Self, String> {
        let mut clients = BTreeMap::new();
        for connection in config.web_connections() {
            let guard = guard(connection.network);
            clients.insert(
                connection.id.clone(),
                (
                    build_client(guard, names.clone(), "text/markdown, text/plain;q=0.9")?,
                    guard,
                ),
            );
        }
        Ok(Self {
            config,
            clients,
            credentials,
        })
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
            credential,
            forbidden,
            permitted,
        } = request;
        let mut current = address.clone();
        let mut redirects = 0u32;
        loop {
            // Every hop, the first included, must be inside one of the
            // topic's grants: a redirect out of a grant, even on the same
            // origin, is refused before its target is requested.
            if permitted.permits(&connection.id, &current).is_none() {
                return WebFetchOutcome::Refused;
            }
            let Ok(url) = Url::parse(current.request_url()) else {
                return WebFetchOutcome::Refused;
            };
            if !matches!(url.scheme(), "http" | "https") {
                return WebFetchOutcome::Refused;
            }
            // An address that carries any credential of this fetch in any form
            // is never requested: the token would travel in the request line.
            // The member's own address is a policy refusal (nothing is
            // recorded or shown); a provider-chosen redirect hop is an invalid
            // response.
            if credential
                .into_iter()
                .chain(forbidden.iter().copied())
                .any(|secret| secret.appears_in_field(current.request_url()))
            {
                return if redirects == 0 {
                    WebFetchOutcome::Refused
                } else {
                    WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
                };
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
            let mut builder = client.get(url);
            if let Some(secret) = credential {
                // Only a hop that passed the origin check gets here. Never
                // over `http` unless the operator allowed it for this
                // connection (config validation already requires that).
                if current.request_url().starts_with("http://")
                    && !connection.allow_http_credentials
                {
                    return WebFetchOutcome::Refused;
                }
                let Some(header) = auth::bearer(secret) else {
                    return WebFetchOutcome::Failed(ConnectorIssue::CredentialsMissing);
                };
                builder = builder.header(AUTHORIZATION, header);
            }
            let response = match builder.send().await {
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
                StatusCode::OK => {
                    let outcome = read_body(response, &current, budget).await;
                    match (outcome, credential) {
                        (WebFetchOutcome::Fetched(body), Some(secret))
                            if body.echoes(&[secret]) =>
                        {
                            WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
                        }
                        (outcome, _) => outcome,
                    }
                }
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

    fn credentials(&self) -> &dyn ConnectorCredentialPort {
        &self.credentials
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

    /// A web fetcher serves no Git connection: the composite routes Git
    /// reads to the Git fetcher.
    async fn fetch_git(&self, _request: GitFetchRequest<'_>) -> GitFetchOutcome {
        GitFetchOutcome::Refused
    }

    async fn track_git(&self, _request: GitTrackRequest<'_>) -> GitTrackOutcome {
        GitTrackOutcome::Refused
    }

    /// A web fetcher serves no Slack connection either.
    async fn fetch_conversation(
        &self,
        _request: ConversationFetchRequest<'_>,
    ) -> ConversationFetchOutcome {
        ConversationFetchOutcome::Refused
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
        Self::build(
            config,
            FileCredentialStore::unconfigured(),
            Arc::new(Script(resolver)),
            Guard::loopback_fixture,
        )
    }

    /// The same fetcher reading secrets from `credentials`.
    pub fn with_credentials(mut self, credentials: FileCredentialStore) -> Self {
        self.credentials = credentials;
        self
    }
}

/// A name lookup answered by a function: the fixtures' stand-in for DNS.
#[cfg(feature = "connector-fake")]
pub(super) struct Script<F>(pub(super) F);

#[cfg(feature = "connector-fake")]
impl<F: Fn(&str) -> Option<Vec<IpAddr>> + Send + Sync> NameLookup for Script<F> {
    fn lookup(&self, host: &str) -> Lookup {
        let found = (self.0)(host);
        Box::pin(async move { found })
    }
}

#[cfg(all(test, feature = "connector-fake"))]
mod tests {
    use super::*;
    use ideapot_application::connectors_config::check_address;
    use ideapot_application::ConnectorSecret;

    fn budget() -> WebBudget {
        WebBudget {
            max_bytes: 1_048_576,
            max_chars: 200_000,
            timeout_ms: 3_000,
            max_redirects: 3,
        }
    }

    /// The runtime `http` guard, reached directly because the config parser
    /// refuses such a connection first: a bearer connection with an `http`
    /// origin and no `allow_http_credentials` is refused before any request.
    /// Nothing listens on the port, so a request that was made would come
    /// back as a provider error instead.
    #[tokio::test]
    async fn credentials_never_go_over_http_unless_the_connection_allows_it() {
        let config = ConnectorsConfig::parse(
            r#"{"version":4,"basis":"b","connections":[{"id":"c1","kind":"web","label":"L",
            "boundary":"connection_internal","network":"private","origins":["http://auth.test:1"],
            "auth":{"scheme":"bearer","secret_file":"tok"},"allow_http_credentials":true}]}"#,
        )
        .unwrap();
        let fetcher = WebFetcher::for_loopback_fixture(config.clone()).unwrap();
        let (client, guard) = fetcher.clients.get("c1").unwrap();
        let allowed = config.web("c1").unwrap().clone();
        let mut forbidden = allowed.clone();
        forbidden.allow_http_credentials = false;
        let secret = ConnectorSecret::new("tokA".into()).unwrap();
        let run = |connection: &ideapot_application::connectors_config::WebConnection| {
            let address = check_address(connection, "http://auth.test:1/x").unwrap();
            let budget = budget();
            let permitted = ideapot_application::PermittedWebScopes::whole_connection(
                connection,
                ideapot_application::Uuid::from_u128(1),
            );
            let (client, guard) = (client.clone(), *guard);
            let fetcher = &fetcher;
            let connection = connection.clone();
            let secret = &secret;
            async move {
                fetcher
                    .run(
                        &client,
                        guard,
                        WebFetchRequest {
                            connection: &connection,
                            address: &address,
                            budget: &budget,
                            credential: Some(secret),
                            forbidden: &[],
                            permitted: &permitted,
                        },
                    )
                    .await
            }
        };
        assert_eq!(run(&forbidden).await, WebFetchOutcome::Refused);
        // The control: with the flag the request is attempted (and fails to
        // connect), so the refusal above came from the guard.
        assert_eq!(
            run(&allowed).await,
            WebFetchOutcome::Failed(ConnectorIssue::ProviderError)
        );
    }
}
