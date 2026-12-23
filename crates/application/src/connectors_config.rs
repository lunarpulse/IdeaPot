// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned operator configuration of the online sources (epic 11) and the
//! pure address check every fetch starts with. No I/O: the composition root
//! reads `IDEAPOT_CONNECTORS_CONFIG` and hands the text to
//! [`ConnectorsConfig::parse`].
//!
//! ```json
//! { "version": 4, "basis": "fixture", "connections": [
//!   { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
//!     "boundary": "connection_internal", "network": "private",
//!     "origins": ["http://connector-fake:8090"],
//!     "auth": { "scheme": "none" } } ] }
//! ```
//!
//! Every connection names how it authenticates: `{"scheme":"none"}` or
//! `{"scheme":"bearer","secret_file":"<name>"}`. The name is a file inside
//! the operator's `IDEAPOT_CONNECTOR_SECRETS_DIR`; the value never appears
//! here. A `bearer` connection with an `http` origin needs an explicit
//! `"allow_http_credentials": true` (test fakes only).
//!
//! An origin is scheme, host and port exactly; its host is a domain name
//! (never an IP literal) and carries no path, userinfo, query or fragment.
//! A `git` connection names an `api_base` (a GitHub REST compatible host,
//! `http`/`https`, a domain name, a path that is empty or like `/api/v3`)
//! and 1 to 64 exact `owner/name` repositories; it has no boundary (its
//! documents are always connection-internal) and no origins.
//! A `slack` connection names an `api_origin` (an origin like any other:
//! domain name, no path; `https://slack.com` for the real service) and a
//! `workspace_url` (an https origin used only to show permalinks, never
//! fetched). It authenticates with a bearer secret file and has no boundary:
//! whether a channel is public is observed when it is read.
//!
//! The config holds no secret and a parse error never echoes the file's text.

use crate::ports::connector::SecretFileName;
use ideapot_domain::connector::git_repository_is_valid;
use ideapot_domain::source::{connection_id_is_valid, ConnectorKind, SourceBoundary};
use ideapot_wire::connector::ONLINE_ADDRESS_MAX_CHARS;
use ideapot_wire::{MessageCodeWire, RefusalFieldWire};
use serde::Deserialize;
use url::{Host, Url};

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 4;
const MAX_CONNECTIONS: usize = 32;
const MAX_ORIGINS: usize = 32;
const MAX_REPOSITORIES: usize = 64;
const MAX_LABEL_CHARS: usize = 80;
/// The longest `Location` value a redirect hop may carry.
const MAX_LOCATION_BYTES: usize = 8192;

/// Which special-purpose addresses a connection may resolve to. Loopback,
/// link-local, metadata and the other shared refusals apply to both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkPolicy {
    /// Public addresses only.
    Public,
    /// Public addresses plus RFC 1918 and unique-local ranges.
    Private,
}

/// One allowed origin: scheme, domain host and port, normalized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    scheme: &'static str,
    host: String,
    port: u16,
    text: String,
}

impl Origin {
    /// The origin a URL belongs to; `None` for a non-http(s) scheme or an IP
    /// literal or missing host.
    fn of(url: &Url) -> Option<Self> {
        let scheme = match url.scheme() {
            "http" => "http",
            "https" => "https",
            _ => return None,
        };
        let Some(Host::Domain(host)) = url.host() else {
            return None;
        };
        let port = url.port_or_known_default()?;
        let default = if scheme == "https" { 443 } else { 80 };
        let host = host.to_owned();
        let text = if port == default {
            format!("{scheme}://{host}")
        } else {
            format!("{scheme}://{host}:{port}")
        };
        Some(Self {
            scheme,
            host,
            port,
            text,
        })
    }

    /// `scheme://host[:port]` with the default port left out.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// How a connection authenticates. Holds a secret file's name, never a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectorAuth {
    /// No credentials: nothing is read and no authorization is sent.
    None,
    /// `Authorization: Bearer <secret>`, the secret read per fetch from the
    /// file of this name.
    Bearer { secret_file: SecretFileName },
}

/// One operator-configured web connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConnection {
    pub id: String,
    pub label: String,
    pub boundary: SourceBoundary,
    pub network: NetworkPolicy,
    pub origins: Vec<Origin>,
    pub auth: ConnectorAuth,
    /// Credentials may go to this connection's `http` origins (test fakes).
    pub allow_http_credentials: bool,
}

impl WebConnection {
    fn allows(&self, origin: &Origin) -> bool {
        self.origins.iter().any(|allowed| allowed == origin)
    }

    /// The allowed origins as shown to members.
    pub fn origin_texts(&self) -> Vec<String> {
        self.origins
            .iter()
            .map(|origin| origin.text.clone())
            .collect()
    }
}

/// The API endpoint of a Git host: an origin plus an optional path such as
/// `/api/v3`, normalized (lowercase host, default port left out, no trailing
/// `/`). Holds no credential and no query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiBase {
    origin: Origin,
    path: String,
    text: String,
}

impl ApiBase {
    pub fn scheme(&self) -> &str {
        self.origin.scheme
    }

    pub fn host(&self) -> &str {
        &self.origin.host
    }

    pub fn port(&self) -> u16 {
        self.origin.port
    }

    /// Empty, or `/` followed by segments, never ending in `/`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `scheme://host[:port][/path]`.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// One allowed repository, `owner/name`, exactly as the host spells it (case
/// matters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRepository(String);

impl GitRepository {
    /// `None` unless `text` is two segments of `[A-Za-z0-9._-]{1,100}`, neither
    /// of them `.` or `..`.
    pub fn parse(text: &str) -> Option<Self> {
        git_repository_is_valid(text).then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One operator-configured Git connection. Its boundary is always
/// connection-internal, so none is configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitConnection {
    pub id: String,
    pub label: String,
    pub network: NetworkPolicy,
    pub api_base: ApiBase,
    pub repositories: Vec<GitRepository>,
    pub auth: ConnectorAuth,
    /// Credentials may go to this connection's `http` API (test fakes).
    pub allow_http_credentials: bool,
}

impl GitConnection {
    /// Whether the operator allows exactly this repository (case matters).
    pub fn allows_repository(&self, repository: &str) -> bool {
        self.repositories
            .iter()
            .any(|allowed| allowed.as_str() == repository)
    }

    /// The allowed repositories in the operator's order.
    pub fn repository_texts(&self) -> Vec<String> {
        self.repositories
            .iter()
            .map(|repository| repository.0.clone())
            .collect()
    }
}

/// One operator-configured Slack connection. Its boundary is observed per
/// channel when it is read, so none is configured; it always has a bearer
/// credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlackConnection {
    pub id: String,
    pub label: String,
    pub network: NetworkPolicy,
    /// Where `POST /api/{method}` goes.
    pub api_origin: Origin,
    /// The workspace's own address; permalinks are shown under it and it is
    /// never requested.
    pub workspace_url: Origin,
    pub auth: ConnectorAuth,
    /// Credentials may go to this connection's `http` API (test fakes).
    pub allow_http_credentials: bool,
}

/// One operator-configured connection of any kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Web(WebConnection),
    Git(GitConnection),
    Slack(SlackConnection),
}

impl Connection {
    pub fn id(&self) -> &str {
        match self {
            Self::Web(connection) => &connection.id,
            Self::Git(connection) => &connection.id,
            Self::Slack(connection) => &connection.id,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Web(connection) => &connection.label,
            Self::Git(connection) => &connection.label,
            Self::Slack(connection) => &connection.label,
        }
    }

    pub fn network(&self) -> NetworkPolicy {
        match self {
            Self::Web(connection) => connection.network,
            Self::Git(connection) => connection.network,
            Self::Slack(connection) => connection.network,
        }
    }

    pub fn auth(&self) -> &ConnectorAuth {
        match self {
            Self::Web(connection) => &connection.auth,
            Self::Git(connection) => &connection.auth,
            Self::Slack(connection) => &connection.auth,
        }
    }

    pub fn kind(&self) -> ConnectorKind {
        match self {
            Self::Web(_) => ConnectorKind::Web,
            Self::Git(_) => ConnectorKind::Git,
            Self::Slack(_) => ConnectorKind::Slack,
        }
    }
}

/// The validated connections of a deployment (possibly none).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectorsConfig {
    connections: Vec<Connection>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    version: u32,
    basis: String,
    connections: Vec<RawConnection>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RawConnection {
    Web(RawWebConnection),
    Git(RawGitConnection),
    Slack(RawSlackConnection),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWebConnection {
    id: String,
    label: String,
    boundary: RawBoundary,
    network: RawNetwork,
    origins: Vec<String>,
    auth: RawAuth,
    #[serde(default)]
    allow_http_credentials: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGitConnection {
    id: String,
    label: String,
    network: RawNetwork,
    api_base: String,
    repositories: Vec<String>,
    auth: RawAuth,
    #[serde(default)]
    allow_http_credentials: bool,
    /// Declared only to refuse them with a fixed sentence that names the
    /// connection: a Git connection has no boundary and no origins.
    #[serde(default, deserialize_with = "is_present")]
    boundary: bool,
    #[serde(default, deserialize_with = "is_present")]
    origins: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSlackConnection {
    id: String,
    label: String,
    network: RawNetwork,
    api_origin: String,
    workspace_url: String,
    auth: RawAuth,
    #[serde(default)]
    allow_http_credentials: bool,
}

fn is_present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    serde::de::IgnoredAny::deserialize(deserializer).map(|_| true)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAuth {
    scheme: String,
    #[serde(default)]
    secret_file: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawBoundary {
    PublicWeb,
    ConnectionInternal,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawNetwork {
    Public,
    Private,
}

fn fail(reason: &str) -> String {
    format!("connectors config: {reason}")
}

impl From<RawNetwork> for NetworkPolicy {
    fn from(raw: RawNetwork) -> Self {
        match raw {
            RawNetwork::Public => Self::Public,
            RawNetwork::Private => Self::Private,
        }
    }
}

/// The id and label every connection needs; the id is unique across kinds.
fn check_identity(index: usize, id: &str, label: &str, known: &[Connection]) -> Result<(), String> {
    if !connection_id_is_valid(id) {
        return Err(fail(&format!("connections[{index}].id is not a valid id")));
    }
    if known.iter().any(|connection| connection.id() == id) {
        return Err(fail(&format!("connections[{index}].id is not unique")));
    }
    let label_chars = label.chars().count();
    if label.trim() != label
        || label_chars == 0
        || label_chars > MAX_LABEL_CHARS
        || label.chars().any(char::is_control)
    {
        return Err(fail(&format!("connections[{index}].label is not valid")));
    }
    Ok(())
}

/// The auth of one connection. Errors name the connection id only, never a
/// name or a value. `plain_http` is whether any address the credential could
/// travel to is `http`.
fn parse_auth(
    id: &str,
    auth: &RawAuth,
    allow_http_credentials: bool,
    plain_http: bool,
) -> Result<ConnectorAuth, String> {
    match (auth.scheme.as_str(), &auth.secret_file) {
        ("none", None) => Ok(ConnectorAuth::None),
        ("bearer", Some(name)) => {
            let secret_file = SecretFileName::new(name)
                .ok_or_else(|| fail(&format!("connector {id}: invalid secret file name")))?;
            if !allow_http_credentials && plain_http {
                return Err(fail(&format!(
                    "connector {id}: credentials over http need allow_http_credentials"
                )));
            }
            Ok(ConnectorAuth::Bearer { secret_file })
        }
        ("bearer", None) => Err(fail(&format!("connector {id}: invalid secret file name"))),
        _ => Err(fail(&format!("connector {id}: unsupported auth scheme"))),
    }
}

fn parse_web(
    index: usize,
    connection: RawWebConnection,
    known: &[Connection],
) -> Result<WebConnection, String> {
    check_identity(index, &connection.id, &connection.label, known)?;
    if connection.origins.is_empty() || connection.origins.len() > MAX_ORIGINS {
        return Err(fail(&format!(
            "connections[{index}].origins needs 1 to {MAX_ORIGINS} entries"
        )));
    }
    let mut origins: Vec<Origin> = Vec::with_capacity(connection.origins.len());
    for (position, text) in connection.origins.iter().enumerate() {
        let origin = parse_origin(text).ok_or_else(|| {
            fail(&format!(
                "connections[{index}].origins[{position}] is not a valid origin"
            ))
        })?;
        if origins.contains(&origin) {
            return Err(fail(&format!(
                "connections[{index}].origins[{position}] repeats an origin"
            )));
        }
        origins.push(origin);
    }
    let auth = parse_auth(
        &connection.id,
        &connection.auth,
        connection.allow_http_credentials,
        origins.iter().any(|origin| origin.scheme == "http"),
    )?;
    Ok(WebConnection {
        id: connection.id,
        label: connection.label,
        boundary: match connection.boundary {
            RawBoundary::PublicWeb => SourceBoundary::PublicWeb,
            RawBoundary::ConnectionInternal => SourceBoundary::ConnectionInternal,
        },
        network: connection.network.into(),
        origins,
        auth,
        allow_http_credentials: connection.allow_http_credentials,
    })
}

fn parse_git(
    index: usize,
    connection: RawGitConnection,
    known: &[Connection],
) -> Result<GitConnection, String> {
    check_identity(index, &connection.id, &connection.label, known)?;
    let id = &connection.id;
    if connection.boundary || connection.origins {
        return Err(fail(&format!(
            "connector {id}: git connections take no boundary or origins"
        )));
    }
    let api_base = parse_api_base(&connection.api_base)
        .ok_or_else(|| fail(&format!("connector {id}: invalid api_base")))?;
    if connection.repositories.is_empty() || connection.repositories.len() > MAX_REPOSITORIES {
        return Err(fail(&format!(
            "connections[{index}].repositories needs 1 to {MAX_REPOSITORIES} entries"
        )));
    }
    let mut repositories: Vec<GitRepository> = Vec::with_capacity(connection.repositories.len());
    for text in &connection.repositories {
        let repository = GitRepository::parse(text)
            .filter(|repository| !repositories.contains(repository))
            .ok_or_else(|| fail(&format!("connector {id}: invalid repository")))?;
        repositories.push(repository);
    }
    let auth = parse_auth(
        id,
        &connection.auth,
        connection.allow_http_credentials,
        api_base.scheme() == "http",
    )?;
    Ok(GitConnection {
        id: connection.id,
        label: connection.label,
        network: connection.network.into(),
        api_base,
        repositories,
        auth,
        allow_http_credentials: connection.allow_http_credentials,
    })
}

fn parse_slack(
    index: usize,
    connection: RawSlackConnection,
    known: &[Connection],
) -> Result<SlackConnection, String> {
    check_identity(index, &connection.id, &connection.label, known)?;
    let id = &connection.id;
    let api_origin = parse_origin(&connection.api_origin)
        .ok_or_else(|| fail(&format!("connector {id}: invalid api_origin")))?;
    // The workspace address only appears in permalinks members read; a plain
    // http one would show a link that sends their session over the wire.
    let workspace_url = parse_origin(&connection.workspace_url)
        .filter(|origin| origin.scheme == "https")
        .ok_or_else(|| fail(&format!("connector {id}: invalid workspace_url")))?;
    if connection.auth.scheme == "none" {
        return Err(fail(&format!(
            "connector {id}: a Slack connection needs a bearer credential"
        )));
    }
    let auth = parse_auth(
        id,
        &connection.auth,
        connection.allow_http_credentials,
        api_origin.scheme == "http",
    )?;
    Ok(SlackConnection {
        id: connection.id,
        label: connection.label,
        network: connection.network.into(),
        api_origin,
        workspace_url,
        auth,
        allow_http_credentials: connection.allow_http_credentials,
    })
}

impl ConnectorsConfig {
    /// A deployment without online sources.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Parses and validates a config document. Errors name the offending key,
    /// never a value.
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: RawConfig = serde_json::from_str(text).map_err(|error| {
            fail(&format!(
                "not a valid config document (line {}, column {})",
                error.line(),
                error.column()
            ))
        })?;
        if raw.version != SUPPORTED_VERSION {
            return Err(fail(&format!(
                "unsupported version {} (expected {SUPPORTED_VERSION})",
                raw.version
            )));
        }
        if raw.basis.trim().is_empty() {
            return Err(fail("basis is required"));
        }
        if raw.connections.len() > MAX_CONNECTIONS {
            return Err(fail("too many connections"));
        }
        let mut connections: Vec<Connection> = Vec::with_capacity(raw.connections.len());
        for (index, connection) in raw.connections.into_iter().enumerate() {
            let connection = match connection {
                RawConnection::Web(web) => Connection::Web(parse_web(index, web, &connections)?),
                RawConnection::Git(git) => Connection::Git(parse_git(index, git, &connections)?),
                RawConnection::Slack(slack) => {
                    Connection::Slack(parse_slack(index, slack, &connections)?)
                }
            };
            connections.push(connection);
        }
        Ok(Self { connections })
    }

    /// Every connection in the operator's order.
    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    /// The web connections in the operator's order.
    pub fn web_connections(&self) -> impl Iterator<Item = &WebConnection> {
        self.connections
            .iter()
            .filter_map(|connection| match connection {
                Connection::Web(web) => Some(web),
                Connection::Git(_) | Connection::Slack(_) => None,
            })
    }

    /// The Git connections in the operator's order.
    pub fn git_connections(&self) -> impl Iterator<Item = &GitConnection> {
        self.connections
            .iter()
            .filter_map(|connection| match connection {
                Connection::Git(git) => Some(git),
                Connection::Web(_) | Connection::Slack(_) => None,
            })
    }

    /// The Slack connections in the operator's order.
    pub fn slack_connections(&self) -> impl Iterator<Item = &SlackConnection> {
        self.connections
            .iter()
            .filter_map(|connection| match connection {
                Connection::Slack(slack) => Some(slack),
                Connection::Web(_) | Connection::Git(_) => None,
            })
    }

    /// The connection of any kind with this id.
    pub fn connection(&self, id: &str) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id() == id)
    }

    /// The web connection with this id; `None` for a Git connection's id.
    pub fn web(&self, id: &str) -> Option<&WebConnection> {
        self.web_connections()
            .find(|connection| connection.id == id)
    }

    /// The Git connection with this id; `None` for a web connection's id.
    pub fn git(&self, id: &str) -> Option<&GitConnection> {
        self.git_connections()
            .find(|connection| connection.id == id)
    }

    /// The Slack connection with this id; `None` for another kind's id.
    pub fn slack(&self, id: &str) -> Option<&SlackConnection> {
        self.slack_connections()
            .find(|connection| connection.id == id)
    }
}

/// An API base as the operator writes it: http(s), a domain-name host, a path
/// that is empty or `/x[/y]` without a trailing `/` or an empty or dot
/// segment, no userinfo, query or fragment.
fn parse_api_base(text: &str) -> Option<ApiBase> {
    if text.chars().any(char::is_control) || text.contains(['?', '#', '@']) || text.ends_with('/') {
        return None;
    }
    let url = Url::parse(text).ok()?;
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let origin = Origin::of(&url)?;
    if origin.host.ends_with('.') || origin.host.contains("..") {
        return None;
    }
    // Parsing resolves dot segments and encodes odd characters; a path that
    // changed is not the path the operator meant.
    let written = text.split_once("://")?.1;
    let raw_path = written.find('/').map_or("", |at| &written[at..]);
    let path = if url.path() == "/" { "" } else { url.path() };
    if raw_path != path || path.contains("//") {
        return None;
    }
    let text = format!("{}{path}", origin.text);
    Some(ApiBase {
        origin,
        path: path.to_owned(),
        text,
    })
}

/// An origin as the operator writes it: http(s), a domain-name host, no path
/// beyond `/`, no userinfo, query or fragment.
fn parse_origin(text: &str) -> Option<Origin> {
    if text.chars().any(char::is_control) || text.contains(['?', '#', '@']) {
        return None;
    }
    let url = Url::parse(text).ok()?;
    if url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    // A host with a trailing dot or a repeated dot never matches a request.
    let origin = Origin::of(&url)?;
    if origin.host.ends_with('.') || origin.host.contains("..") {
        return None;
    }
    // `http://host` and `http://host/` are the same origin; any longer path
    // (`/docs`) was refused above.
    let trimmed = text.trim_end_matches('/');
    (trimmed.len() + 1 >= text.len()).then_some(origin)
}

/// Why a raw address is refused. Each value is one fixed sentence; none of
/// them reveals whether an unlisted target exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressProblem {
    Empty,
    Control,
    TooLong,
    NotAbsolute,
    UserInfo,
    Query,
    NotAllowed,
}

impl AddressProblem {
    /// The code a member's screen words.
    pub fn code(self) -> MessageCodeWire {
        let field = RefusalFieldWire::OnlineAddress;
        match self {
            Self::Empty => MessageCodeWire::Required { field },
            Self::Control => MessageCodeWire::ControlCharacters { field },
            Self::TooLong => MessageCodeWire::TooLong {
                field,
                limit: ONLINE_ADDRESS_MAX_CHARS as u64,
            },
            Self::NotAbsolute => MessageCodeWire::OnlineAddressNotAbsolute,
            Self::UserInfo => MessageCodeWire::OnlineAddressUserinfo,
            Self::Query => MessageCodeWire::OnlineAddressQuery,
            Self::NotAllowed => MessageCodeWire::OnlineAddressNotAllowed,
        }
    }
}

/// An address inside a connection's allowed origins, normalized: lowercase
/// host, punycode IDN, default port and dot segments removed, fragment
/// dropped. Only [`check_address`] and [`check_redirect`] build one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedAddress {
    url: String,
    /// The raw text this address came from carried an encoded dot, slash or
    /// backslash in its path (`%2e`, `%2f`, `%5c`, any case). URL
    /// normalization resolves such dot segments away, so the evidence is kept
    /// here for web scope matching.
    encoded_bypass: bool,
}

impl CheckedAddress {
    /// The URL to request: never a query or a fragment.
    pub fn request_url(&self) -> &str {
        &self.url
    }

    /// The URL shown to members and recorded; the same one.
    pub fn display(&self) -> &str {
        &self.url
    }

    /// The raw path of the member's address (or of the redirect `Location`
    /// this one came from) hid a dot or separator behind an encoding.
    pub fn encoded_path_bypass(&self) -> bool {
        self.encoded_bypass
    }

    /// The normalized origin text and the still percent-encoded path of this
    /// address: what a web scope is matched against. `None` only for a URL
    /// that has no http(s) domain origin, which no checked address is.
    pub fn origin_and_path(&self) -> Option<(String, String)> {
        let url = Url::parse(&self.url).ok()?;
        let origin = Origin::of(&url)?;
        Some((origin.text, url.path().to_owned()))
    }
}

fn checked(
    connection: &WebConnection,
    mut url: Url,
    encoded_bypass: bool,
) -> Option<CheckedAddress> {
    let origin = Origin::of(&url)?;
    if !connection.allows(&origin) || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if url.query().is_some() {
        return None;
    }
    url.set_fragment(None);
    Some(CheckedAddress {
        url: url.as_str().to_owned(),
        encoded_bypass,
    })
}

/// Whether the path part of a raw address or `Location` carries `%2e`, `%2f`
/// or `%5c` in any case. Looks at the text as written: parsing has already
/// resolved encoded dot segments by the time a URL exists.
fn raw_path_has_encoded_bypass(raw: &str) -> bool {
    let end = raw.find(['?', '#']).unwrap_or(raw.len());
    let raw = &raw[..end];
    fn after_authority(rest: &str) -> &str {
        &rest[rest.find('/').unwrap_or(rest.len())..]
    }
    let path = match raw.find("://") {
        Some(at) if !raw[..at].contains('/') => after_authority(&raw[at + 3..]),
        _ => match raw.strip_prefix("//") {
            Some(rest) => after_authority(rest),
            None => raw,
        },
    };
    path.as_bytes().windows(3).any(|window| {
        window[0] == b'%'
            && matches!(
                (window[1], window[2].to_ascii_lowercase()),
                (b'2', b'f' | b'e') | (b'5', b'c')
            )
    })
}

/// A member's address after every check that needs no connection: a full
/// http(s) URL without userinfo or query, with the fragment dropped and the
/// rest normalized (lowercase host, punycode, default port and dot segments
/// removed). It is not yet inside any connection's allowed origins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedAddress {
    url: Url,
    encoded_bypass: bool,
}

impl NormalizedAddress {
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }
}

/// Normalizes a member's raw address without any network access or
/// connection.
///
/// Order: control characters in what was typed (before trimming), empty, too
/// long, not an absolute URL, a non-http(s) scheme (`NotAllowed`), userinfo,
/// query.
pub fn normalize_address(raw: &str) -> Result<NormalizedAddress, AddressProblem> {
    if ideapot_wire::client_text_has_controls(raw, false) {
        return Err(AddressProblem::Control);
    }
    let text = raw.trim();
    if text.is_empty() {
        return Err(AddressProblem::Empty);
    }
    if text.chars().count() > ONLINE_ADDRESS_MAX_CHARS {
        return Err(AddressProblem::TooLong);
    }
    let mut url = Url::parse(text).map_err(|_| AddressProblem::NotAbsolute)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AddressProblem::NotAllowed);
    }
    if url.host().is_none() {
        return Err(AddressProblem::NotAbsolute);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AddressProblem::UserInfo);
    }
    if url.query().is_some() {
        return Err(AddressProblem::Query);
    }
    url.set_fragment(None);
    Ok(NormalizedAddress {
        url,
        encoded_bypass: raw_path_has_encoded_bypass(text),
    })
}

/// Checks a normalized address against the connection's allowed origins
/// (scheme, host and port exactly). Anything else, including an IP literal,
/// is `NotAllowed`.
pub fn admit(
    connection: &WebConnection,
    address: NormalizedAddress,
) -> Result<CheckedAddress, AddressProblem> {
    checked(connection, address.url, address.encoded_bypass).ok_or(AddressProblem::NotAllowed)
}

/// [`normalize_address`] then [`admit`].
pub fn check_address(
    connection: &WebConnection,
    raw: &str,
) -> Result<CheckedAddress, AddressProblem> {
    admit(connection, normalize_address(raw)?)
}

/// Resolves a `Location` header against the address just requested and
/// checks the hop exactly like a member's address: a hop with a query,
/// userinfo or an origin outside the connection is refused (`None`).
pub fn check_redirect(
    connection: &WebConnection,
    from: &CheckedAddress,
    location: &str,
) -> Option<CheckedAddress> {
    if location.len() > MAX_LOCATION_BYTES || location.chars().any(char::is_control) {
        return None;
    }
    let base = Url::parse(from.request_url()).ok()?;
    let target = base.join(location.trim()).ok()?;
    checked(
        connection,
        target,
        raw_path_has_encoded_bypass(location.trim()),
    )
}

/// An origin as the operator's configuration reads it (IDN hosts become
/// punycode, the default port is left out): the one parser the configuration
/// and a scope grant's `--origin` share. `None` for anything it refuses.
pub fn normalize_origin(text: &str) -> Option<String> {
    parse_origin(text).map(|origin| origin.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
        "boundary": "connection_internal", "network": "private",
        "origins": ["http://connector-fake:8090"], "auth": {"scheme": "none"} },
      { "id": "fake-public", "kind": "web", "label": "Fake public web",
        "boundary": "public_web", "network": "public",
        "origins": ["https://Docs.Example.test/", "http://public-web.connector-fake.test:8090"],
        "auth": {"scheme": "none"} } ] }"#;

    fn config() -> ConnectorsConfig {
        ConnectorsConfig::parse(CONFIG).unwrap()
    }

    #[test]
    fn config_parses_and_normalizes_origins() {
        let config = config();
        assert_eq!(config.connections().len(), 2);
        let docs = config.web("fake-docs").unwrap();
        assert_eq!(docs.label, "Fake team docs");
        assert_eq!(docs.boundary, SourceBoundary::ConnectionInternal);
        assert_eq!(docs.network, NetworkPolicy::Private);
        assert_eq!(docs.origin_texts(), ["http://connector-fake:8090"]);
        assert_eq!(
            config.web("fake-public").unwrap().origin_texts(),
            [
                "https://docs.example.test",
                "http://public-web.connector-fake.test:8090"
            ]
        );
        assert!(config.web("missing").is_none());
        assert!(ConnectorsConfig::empty().connections().is_empty());
    }

    #[test]
    fn invalid_configs_are_refused_without_echoing_values() {
        let secret = "SECRET-VALUE-9f3";
        let one = |connection: &str| {
            format!(r#"{{"version":4,"basis":"b","connections":[{connection}]}}"#)
        };
        let good = r#""id":"a","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["http://a.test"],"auth":{"scheme":"none"}"#;
        let with = |from: &str, to: &str| one(&format!("{{{}}}", good.replace(from, to)));
        let cases = vec![
            "not json".to_owned(),
            r#"{"version":1,"basis":"b","connections":[]}"#.into(),
            r#"{"version":5,"basis":"b","connections":[]}"#.into(),
            r#"{"version":3,"basis":"b","connections":[]}"#.into(),
            r#"{"version":2,"basis":"b","connections":[]}"#.into(),
            r#"{"version":4,"basis":" ","connections":[]}"#.into(),
            r#"{"version":4,"basis":"b","connections":[],"extra":1}"#.into(),
            one(&format!("{{{good},\"token\":\"{secret}\"}}")),
            with(r#""id":"a""#, r#""id":"A""#),
            with(r#""id":"a""#, r#""id":"a/b""#),
            with(r#""id":"a""#, r#""id":"-a""#),
            with(r#""id":"a""#, r#""id":"""#),
            with(r#""kind":"web""#, r#""kind":"git""#),
            with(r#""label":"L""#, r#""label":"""#),
            with(r#""label":"L""#, r#""label":" L""#),
            with(
                r#""label":"L""#,
                &format!(r#""label":"{}""#, "x".repeat(81)),
            ),
            with(r#""label":"L""#, r#""label":"a\u0007""#),
            with(r#""boundary":"public_web""#, r#""boundary":"other""#),
            with(r#""network":"public""#, r#""network":"both""#),
            with(r#"["http://a.test"]"#, "[]"),
            with(r#"["http://a.test"]"#, r#"["ftp://a.test"]"#),
            with(r#"["http://a.test"]"#, r#"["file:///etc"]"#),
            with(r#"["http://a.test"]"#, r#"["http://127.0.0.1"]"#),
            with(r#"["http://a.test"]"#, r#"["http://[::1]:80"]"#),
            with(r#"["http://a.test"]"#, r#"["http://0x7f.1"]"#),
            with(r#"["http://a.test"]"#, r#"["http://a.test/docs"]"#),
            with(r#"["http://a.test"]"#, r#"["http://a.test/?q=1"]"#),
            with(r#"["http://a.test"]"#, r#"["http://a.test/#f"]"#),
            with(r#"["http://a.test"]"#, r#"["http://u:p@a.test"]"#),
            with(r#"["http://a.test"]"#, r#"["http://a.test."]"#),
            with(r#"["http://a.test"]"#, r#"["a.test"]"#),
            with(
                r#"["http://a.test"]"#,
                r#"["http://a.test","http://A.test/"]"#,
            ),
        ];
        for text in cases {
            let error = ConnectorsConfig::parse(&text).unwrap_err();
            assert!(error.starts_with("connectors config: "), "{text}: {error}");
            assert!(!error.contains(secret), "{error}");
            assert!(!error.contains("a.test"), "{error}");
        }
        // Duplicate ids and too many connections.
        let dup = format!(r#"{{"version":4,"basis":"b","connections":[{{{good}}},{{{good}}}]}}"#);
        assert!(ConnectorsConfig::parse(&dup).is_err());
        let many = (0..33)
            .map(|index| {
                format!(
                    r#"{{"id":"c{index}","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["http://a.test"],"auth":{{"scheme":"none"}}}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        assert!(ConnectorsConfig::parse(&format!(
            r#"{{"version":4,"basis":"b","connections":[{many}]}}"#
        ))
        .is_err());
        let origins = (0..33)
            .map(|index| format!(r#""http://h{index}.test""#))
            .collect::<Vec<_>>()
            .join(",");
        assert!(
            ConnectorsConfig::parse(&with(r#"["http://a.test"]"#, &format!("[{origins}]")))
                .is_err()
        );
        assert!(ConnectorsConfig::parse(r#"{"version":4,"basis":"b","connections":[]}"#).is_ok());
    }

    fn with_auth(origin: &str, auth: &str, extra: &str) -> String {
        format!(
            r#"{{"version":4,"basis":"b","connections":[{{"id":"conn-1","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["{origin}"]{auth}{extra}}}]}}"#
        )
    }

    #[test]
    fn auth_is_required_and_names_a_secret_file_without_a_value() {
        // A bearer connection over https needs nothing else.
        let ok = ConnectorsConfig::parse(&with_auth(
            "https://a.test",
            r#","auth":{"scheme":"bearer","secret_file":"docs-token"}"#,
            "",
        ))
        .unwrap();
        assert_eq!(
            ok.web("conn-1").unwrap().auth,
            ConnectorAuth::Bearer {
                secret_file: SecretFileName::new("docs-token").unwrap()
            }
        );
        // Over http it needs the explicit flag.
        let http = |extra: &str| {
            with_auth(
                "http://a.test",
                r#","auth":{"scheme":"bearer","secret_file":"docs-token"}"#,
                extra,
            )
        };
        assert!(ConnectorsConfig::parse(&http(r#","allow_http_credentials":true"#)).is_ok());
        for refused in [http(""), http(r#","allow_http_credentials":false"#)] {
            assert_eq!(
                ConnectorsConfig::parse(&refused).unwrap_err(),
                "connectors config: connector conn-1: credentials over http need allow_http_credentials"
            );
        }
        // No credentials over http is the normal case.
        let none = with_auth("http://a.test", r#","auth":{"scheme":"none"}"#, "");
        assert_eq!(
            ConnectorsConfig::parse(&none)
                .unwrap()
                .web("conn-1")
                .unwrap()
                .auth,
            ConnectorAuth::None
        );
        let name = "connectors config: connector conn-1: invalid secret file name";
        let scheme = "connectors config: connector conn-1: unsupported auth scheme";
        for (auth, expected) in [
            (r#","auth":{"scheme":"bearer","secret_file":"../x"}"#, name),
            (r#","auth":{"scheme":"bearer","secret_file":"a/b"}"#, name),
            (r#","auth":{"scheme":"bearer","secret_file":"A"}"#, name),
            (r#","auth":{"scheme":"bearer","secret_file":""}"#, name),
            (
                r#","auth":{"scheme":"bearer","secret_file":".hidden"}"#,
                name,
            ),
            (r#","auth":{"scheme":"bearer"}"#, name),
            (r#","auth":{"scheme":"basic","secret_file":"x"}"#, scheme),
            (r#","auth":{"scheme":"oauth_client_credentials"}"#, scheme),
            (r#","auth":{"scheme":"NONE"}"#, scheme),
            (r#","auth":{"scheme":"none","secret_file":"x"}"#, scheme),
        ] {
            assert_eq!(
                ConnectorsConfig::parse(&with_auth("https://a.test", auth, "")).unwrap_err(),
                expected,
                "{auth}"
            );
        }
        // A missing `auth`, an unknown key inside it and a version 1 file
        // are refused as invalid documents.
        for text in [
            with_auth("https://a.test", "", ""),
            with_auth(
                "https://a.test",
                r#","auth":{"scheme":"none","token":"abc"}"#,
                "",
            ),
        ] {
            let error = ConnectorsConfig::parse(&text).unwrap_err();
            assert!(error.starts_with("connectors config: not a valid config document"));
            assert!(!error.contains("abc"));
        }
    }

    fn address(raw: &str) -> Result<String, AddressProblem> {
        let config = config();
        check_address(config.web("fake-docs").unwrap(), raw)
            .map(|checked| checked.request_url().to_owned())
    }

    #[test]
    fn addresses_are_normalized_inside_the_allowed_origin() {
        let docs = "http://connector-fake:8090";
        assert_eq!(
            address("http://connector-fake:8090/docs/tracer.md"),
            Ok(format!("{docs}/docs/tracer.md"))
        );
        assert_eq!(
            address("  http://CONNECTOR-fake:8090/docs/tracer.md  "),
            Ok(format!("{docs}/docs/tracer.md"))
        );
        assert_eq!(
            address("http://connector-fake:8090/a/../docs/./x.md"),
            Ok(format!("{docs}/docs/x.md"))
        );
        assert_eq!(
            address("http://connector-fake:8090/docs/%2e%2e/x.md"),
            Ok(format!("{docs}/x.md"))
        );
        assert_eq!(
            address("http://connector-fake:8090/x.md#frag"),
            Ok(format!("{docs}/x.md"))
        );
        assert_eq!(
            address("http://connector-fake:8090"),
            Ok(format!("{docs}/"))
        );
        let config = config();
        let public = config.web("fake-public").unwrap();
        let checked = check_address(public, "https://docs.example.test:443/a.md").unwrap();
        assert_eq!(checked.request_url(), "https://docs.example.test/a.md");
        // IDN hosts become punycode and then must match an origin exactly.
        assert_eq!(
            check_address(public, "https://dòcs.example.test/a.md"),
            Err(AddressProblem::NotAllowed)
        );
    }

    #[test]
    fn addresses_are_refused_with_their_own_code() {
        use AddressProblem::*;
        let cases = [
            ("", Empty),
            ("   ", Empty),
            ("http://connector-fake:8090/\u{7}x", Control),
            (" http://connector-fake:8090/x\n", Control),
            ("\u{0085}http://connector-fake:8090/x", Control),
            ("docs/tracer.md", NotAbsolute),
            ("/docs/tracer.md", NotAbsolute),
            ("//connector-fake:8090/x", NotAbsolute),
            ("http://", NotAbsolute),
            ("http://u@connector-fake:8090/x", UserInfo),
            ("http://u:p@connector-fake:8090/x", UserInfo),
            ("http://connector-fake:8090/x?a=1", Query),
            ("http://connector-fake:8090/x?", Query),
            ("ftp://connector-fake:8090/x", NotAllowed),
            ("file:///etc/passwd", NotAllowed),
            ("javascript:alert(1)", NotAllowed),
            ("http://connector-fake:8091/x", NotAllowed),
            ("https://connector-fake:8090/x", NotAllowed),
            ("http://connector-fake/x", NotAllowed),
            ("http://connector-fake.:8090/x", NotAllowed),
            ("http://other.test:8090/x", NotAllowed),
            ("http://127.0.0.1:8090/x", NotAllowed),
            ("http://[::1]:8090/x", NotAllowed),
            ("http://169.254.169.254/latest/meta-data/", NotAllowed),
            ("http://connector-fake:8090@evil.test/x", UserInfo),
            ("http://evil.test\\@connector-fake:8090/x", NotAllowed),
            ("http://connector-fake:8090.evil.test/x", NotAbsolute),
        ];
        for (raw, expected) in cases {
            assert_eq!(address(raw), Err(expected), "{raw:?}");
        }
        let long = format!("http://connector-fake:8090/{}", "a".repeat(2048));
        assert_eq!(address(&long), Err(TooLong));
        let exact = format!("http://connector-fake:8090/{}", "a".repeat(2048 - 27));
        assert_eq!(exact.chars().count(), 2048);
        assert!(address(&exact).is_ok());
        let codes = [
            Empty,
            Control,
            TooLong,
            NotAbsolute,
            UserInfo,
            Query,
            NotAllowed,
        ]
        .map(AddressProblem::code);
        for (index, code) in codes.iter().enumerate() {
            assert!(!codes[index + 1..].contains(code), "{code:?} is shared");
        }
    }

    #[test]
    fn redirect_hops_stay_inside_the_connection_and_a_query_hop_is_refused() {
        let config = config();
        let docs = config.web("fake-docs").unwrap();
        let from = check_address(docs, "http://connector-fake:8090/docs/a.md").unwrap();
        let hop = |location: &str| check_redirect(docs, &from, location);
        assert_eq!(
            hop("/docs/b.md").unwrap().request_url(),
            "http://connector-fake:8090/docs/b.md"
        );
        assert_eq!(
            hop("c.md").unwrap().request_url(),
            "http://connector-fake:8090/docs/c.md"
        );
        // A fragment is dropped; a query is refused like a member's own.
        assert_eq!(
            hop("/docs/b.md#x").unwrap().request_url(),
            "http://connector-fake:8090/docs/b.md"
        );
        assert!(hop("/docs/b.md?lang=en").is_none());
        assert!(hop("/docs/b.md?").is_none());
        for refused in [
            "http://app-e2e:8080/",
            "http://169.254.169.254/latest/meta-data/",
            "http://127.0.0.1:8090/",
            "http://[::1]:8090/",
            "http://connector-fake:8091/",
            "https://connector-fake:8090/docs/b.md",
            "http://u:p@connector-fake:8090/docs/b.md",
            "ftp://connector-fake:8090/docs/b.md",
            "file:///etc/passwd",
            "http://public-web.connector-fake.test:8090/docs/tracer.md",
            "//evil.test/x",
            "http://connector-fake:8090/\u{7}x",
        ] {
            assert!(hop(refused).is_none(), "{refused}");
        }
        assert!(hop(&format!("/{}", "a".repeat(9000))).is_none());
    }

    const GIT: &str = r#"{ "id": "fake-git", "kind": "git", "label": "Fake Git host",
        "network": "private", "api_base": "http://git.connector-fake.test:8092/api/v3",
        "repositories": ["team/handbook", "team/locked"],
        "auth": { "scheme": "bearer", "secret_file": "fake-git-token" },
        "allow_http_credentials": true }"#;

    const WEB_DOCS: &str = r#"{"id":"docs","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["http://a.test"],"auth":{"scheme":"none"}}"#;

    fn one(connection: &str) -> String {
        format!(r#"{{"version":4,"basis":"b","connections":[{connection}]}}"#)
    }

    #[test]
    fn a_git_connection_parses_beside_a_web_one_and_ids_are_unique_across_kinds() {
        let config = ConnectorsConfig::parse(&one(&format!("{GIT},{WEB_DOCS}"))).unwrap();
        assert_eq!(config.connections().len(), 2);
        let git = config.git("fake-git").unwrap();
        assert_eq!(git.label, "Fake Git host");
        assert_eq!(git.network, NetworkPolicy::Private);
        assert_eq!(
            git.api_base.as_str(),
            "http://git.connector-fake.test:8092/api/v3"
        );
        assert_eq!(git.api_base.scheme(), "http");
        assert_eq!(git.api_base.host(), "git.connector-fake.test");
        assert_eq!(git.api_base.port(), 8092);
        assert_eq!(git.api_base.path(), "/api/v3");
        assert_eq!(git.repository_texts(), ["team/handbook", "team/locked"]);
        assert!(git.allows_repository("team/handbook"));
        assert!(!git.allows_repository("Team/handbook"));
        assert!(!git.allows_repository("team/ungranted"));
        assert_eq!(
            git.auth,
            ConnectorAuth::Bearer {
                secret_file: SecretFileName::new("fake-git-token").unwrap()
            }
        );
        // Each accessor answers for its own kind only.
        assert!(config.web("fake-git").is_none());
        assert!(config.git("docs").is_none());
        assert_eq!(config.web_connections().count(), 1);
        assert_eq!(config.git_connections().count(), 1);
        let docs = config.connection("docs").unwrap();
        assert_eq!(docs.kind(), ConnectorKind::Web);
        assert_eq!(docs.id(), "docs");
        assert_eq!(docs.auth(), &ConnectorAuth::None);
        assert_eq!(docs.network(), NetworkPolicy::Public);
        let git = config.connection("fake-git").unwrap();
        assert_eq!(git.kind(), ConnectorKind::Git);
        assert_eq!(git.label(), "Fake Git host");
        // One id across kinds.
        let same_kind = one(&format!("{GIT},{GIT}"));
        let other_kind = one(&format!(
            "{GIT},{}",
            WEB_DOCS.replace(r#""id":"docs""#, r#""id":"fake-git""#)
        ));
        for text in [same_kind, other_kind] {
            assert_eq!(
                ConnectorsConfig::parse(&text).unwrap_err(),
                "connectors config: connections[1].id is not unique"
            );
        }
    }

    #[test]
    fn a_version_two_file_is_refused_with_the_supported_version() {
        assert_eq!(
            ConnectorsConfig::parse(r#"{"version":2,"basis":"b","connections":[]}"#).unwrap_err(),
            "connectors config: unsupported version 2 (expected 4)"
        );
    }

    #[test]
    fn api_bases_follow_the_fixed_rules() {
        let with = |api_base: &str| {
            one(&GIT.replace("http://git.connector-fake.test:8092/api/v3", api_base))
        };
        for (written, normalized) in [
            ("https://git.example.test", "https://git.example.test"),
            ("https://Git.Example.test:443", "https://git.example.test"),
            (
                "https://git.example.test/api/v3",
                "https://git.example.test/api/v3",
            ),
            (
                "http://git.example.test:8092/x/y",
                "http://git.example.test:8092/x/y",
            ),
        ] {
            let config = ConnectorsConfig::parse(&with(written)).unwrap();
            assert_eq!(
                config.git("fake-git").unwrap().api_base.as_str(),
                normalized,
                "{written}"
            );
        }
        for refused in [
            "",
            "git.example.test",
            "ftp://git.example.test",
            "file:///etc",
            "https://127.0.0.1",
            "https://[::1]:8443",
            "https://0x7f.1",
            "https://u:p@git.example.test",
            "https://u@git.example.test",
            "https://git.example.test/",
            "https://git.example.test/api/",
            "https://git.example.test?x=1",
            "https://git.example.test/api?x=1",
            "https://git.example.test#f",
            "https://git.example.test/a/../b",
            "https://git.example.test/a/./b",
            "https://git.example.test//a",
            "https://git.example.test/a//b",
            "https://git.example.test/a b",
            "https://git.example.test/%2e%2e/b",
            "https://git.example.test.",
            "https://git.example.test/\\u0007",
        ] {
            assert_eq!(
                ConnectorsConfig::parse(&with(refused)).unwrap_err(),
                "connectors config: connector fake-git: invalid api_base",
                "{refused:?}"
            );
        }
    }

    #[test]
    fn repositories_are_one_to_sixty_four_unique_exact_names() {
        let with = |repositories: &str| {
            one(&GIT.replace(r#"["team/handbook", "team/locked"]"#, repositories))
        };
        assert!(ConnectorsConfig::parse(&with(r#"["a/b","A/b"]"#)).is_ok());
        let many = |count: usize| {
            let names: Vec<String> = (0..count).map(|index| format!("\"o/r{index}\"")).collect();
            with(&format!("[{}]", names.join(",")))
        };
        assert!(ConnectorsConfig::parse(&many(64)).is_ok());
        let count = "connectors config: connections[0].repositories needs 1 to 64 entries";
        assert_eq!(ConnectorsConfig::parse(&many(65)).unwrap_err(), count);
        assert_eq!(ConnectorsConfig::parse(&with("[]")).unwrap_err(), count);
        for refused in [
            r#"[""]"#,
            r#"["team"]"#,
            r#"["team/"]"#,
            r#"["/handbook"]"#,
            r#"["team/handbook/x"]"#,
            r#"["./handbook"]"#,
            r#"["team/.."]"#,
            r#"["te am/handbook"]"#,
            r#"["team/hand%62ook"]"#,
            r#"["team/hand:book"]"#,
            r#"["a/b","a/b"]"#,
        ] {
            assert_eq!(
                ConnectorsConfig::parse(&with(refused)).unwrap_err(),
                "connectors config: connector fake-git: invalid repository",
                "{refused}"
            );
        }
    }

    #[test]
    fn git_connections_take_no_boundary_or_origins_and_no_unknown_keys() {
        for extra in [
            r#","boundary":"public_web""#,
            r#","boundary":null"#,
            r#","origins":["http://a.test"]"#,
            r#","origins":[]"#,
        ] {
            let text = one(&GIT.replace("true }", &format!("true{extra} }}")));
            assert_eq!(
                ConnectorsConfig::parse(&text).unwrap_err(),
                "connectors config: connector fake-git: git connections take no boundary or origins",
                "{extra}"
            );
        }
        let text = one(&GIT.replace("true }", r#"true,"token":"SECRET-VALUE-9f3" }"#));
        let error = ConnectorsConfig::parse(&text).unwrap_err();
        assert!(error.starts_with("connectors config: not a valid config document"));
        assert!(!error.contains("SECRET"), "{error}");
        // A web connection still refuses the Git keys.
        let web = WEB_DOCS.replace(r#""none"}"#, r#""none"},"repositories":["a/b"]"#);
        assert!(ConnectorsConfig::parse(&one(&web)).is_err());
        // An unknown kind and a missing kind are refused.
        for text in [
            GIT.replace(r#""kind": "git""#, r#""kind": "teams""#),
            GIT.replace(r#""kind": "git","#, ""),
        ] {
            assert!(ConnectorsConfig::parse(&one(&text)).is_err());
        }
    }

    #[test]
    fn git_credentials_follow_the_web_rules() {
        let without_flag = GIT.replace(",\n        \"allow_http_credentials\": true", "");
        assert!(!without_flag.contains("allow_http"));
        assert_eq!(
            ConnectorsConfig::parse(&one(&without_flag)).unwrap_err(),
            "connectors config: connector fake-git: credentials over http need allow_http_credentials"
        );
        let https = without_flag.replace(
            "http://git.connector-fake.test:8092",
            "https://git.example.test",
        );
        assert!(ConnectorsConfig::parse(&one(&https)).is_ok());
        let none = https.replace(
            r#"{ "scheme": "bearer", "secret_file": "fake-git-token" }"#,
            r#"{ "scheme": "none" }"#,
        );
        assert_eq!(
            ConnectorsConfig::parse(&one(&none))
                .unwrap()
                .git("fake-git")
                .unwrap()
                .auth,
            ConnectorAuth::None
        );
        let bad = https.replace("fake-git-token", "../x");
        assert_eq!(
            ConnectorsConfig::parse(&one(&bad)).unwrap_err(),
            "connectors config: connector fake-git: invalid secret file name"
        );
        let scheme = https.replace(r#""scheme": "bearer""#, r#""scheme": "basic""#);
        assert_eq!(
            ConnectorsConfig::parse(&one(&scheme)).unwrap_err(),
            "connectors config: connector fake-git: unsupported auth scheme"
        );
    }

    const SLACK: &str = r#"{ "id": "fake-slack", "kind": "slack", "label": "Fake Slack",
        "network": "private", "api_origin": "http://slack.connector-fake.test:8093",
        "workspace_url": "https://fake-workspace.slack.test",
        "auth": { "scheme": "bearer", "secret_file": "fake-slack-token" },
        "allow_http_credentials": true }"#;

    #[test]
    fn a_slack_connection_parses_beside_the_other_kinds() {
        let config = ConnectorsConfig::parse(&one(&format!("{GIT},{SLACK},{WEB_DOCS}"))).unwrap();
        assert_eq!(config.connections().len(), 3);
        let slack = config.slack("fake-slack").unwrap();
        assert_eq!(slack.label, "Fake Slack");
        assert_eq!(slack.network, NetworkPolicy::Private);
        assert_eq!(
            slack.api_origin.as_str(),
            "http://slack.connector-fake.test:8093"
        );
        assert_eq!(
            slack.workspace_url.as_str(),
            "https://fake-workspace.slack.test"
        );
        assert!(slack.allow_http_credentials);
        assert_eq!(
            slack.auth,
            ConnectorAuth::Bearer {
                secret_file: SecretFileName::new("fake-slack-token").unwrap()
            }
        );
        assert!(config.web("fake-slack").is_none());
        assert!(config.git("fake-slack").is_none());
        assert!(config.slack("fake-git").is_none());
        assert_eq!(config.slack_connections().count(), 1);
        assert_eq!(config.web_connections().count(), 1);
        assert_eq!(config.git_connections().count(), 1);
        let connection = config.connection("fake-slack").unwrap();
        assert_eq!(connection.kind(), ConnectorKind::Slack);
        assert_eq!(connection.id(), "fake-slack");
        assert_eq!(connection.label(), "Fake Slack");
        assert_eq!(connection.network(), NetworkPolicy::Private);
        assert_eq!(connection.auth(), &slack.auth);
        // The real service: an https origin and no flag.
        let real = SLACK
            .replace(
                "http://slack.connector-fake.test:8093",
                "https://Slack.com/",
            )
            .replace(",\n        \"allow_http_credentials\": true", "");
        assert_eq!(
            ConnectorsConfig::parse(&one(&real))
                .unwrap()
                .slack("fake-slack")
                .unwrap()
                .api_origin
                .as_str(),
            "https://slack.com"
        );
        // One id across kinds.
        assert_eq!(
            ConnectorsConfig::parse(&one(&format!("{SLACK},{SLACK}"))).unwrap_err(),
            "connectors config: connections[1].id is not unique"
        );
    }

    #[test]
    fn a_slack_connection_follows_the_fixed_rules() {
        let refused = |text: String, reason: &str| {
            assert_eq!(
                ConnectorsConfig::parse(&one(&text)).unwrap_err(),
                format!("connectors config: {reason}"),
                "{text}"
            );
        };
        // The auth must be a bearer credential, whatever else is right.
        refused(
            SLACK.replace(
                r#"{ "scheme": "bearer", "secret_file": "fake-slack-token" }"#,
                r#"{ "scheme": "none" }"#,
            ),
            "connector fake-slack: a Slack connection needs a bearer credential",
        );
        for origin in [
            "",
            "slack.com",
            "ftp://slack.com",
            "https://127.0.0.1",
            "https://[::1]",
            "https://slack.com/api",
            "https://slack.com?x=1",
            "https://u:p@slack.com",
            "https://slack.com.",
        ] {
            refused(
                SLACK.replace("http://slack.connector-fake.test:8093", origin),
                "connector fake-slack: invalid api_origin",
            );
        }
        for url in [
            "",
            "http://fake-workspace.slack.test",
            "https://fake-workspace.slack.test/team",
            "https://127.0.0.1",
            "fake-workspace.slack.test",
        ] {
            refused(
                SLACK.replace("https://fake-workspace.slack.test", url),
                "connector fake-slack: invalid workspace_url",
            );
        }
        refused(
            SLACK.replace(",\n        \"allow_http_credentials\": true", ""),
            "connector fake-slack: credentials over http need allow_http_credentials",
        );
        refused(
            SLACK.replace("fake-slack-token", "../x"),
            "connector fake-slack: invalid secret file name",
        );
        refused(
            SLACK.replace(r#""scheme": "bearer""#, r#""scheme": "basic""#),
            "connector fake-slack: unsupported auth scheme",
        );
        // A Slack connection has no boundary, origins or other keys, and a
        // parse error never echoes a value.
        for extra in [
            r#","boundary":"public_web""#,
            r#","origins":["http://a.test"]"#,
            r#","token":"SECRET-VALUE-9f3""#,
        ] {
            let error =
                ConnectorsConfig::parse(&one(&SLACK.replace("true }", &format!("true{extra} }}"))))
                    .unwrap_err();
            assert!(error.starts_with("connectors config: not a valid config document"));
            assert!(!error.contains("SECRET"), "{error}");
        }
        for missing in [r#""api_origin""#, r#""workspace_url""#] {
            let text = SLACK
                .lines()
                .filter(|line| !line.contains(missing))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(ConnectorsConfig::parse(&one(&text)).is_err(), "{missing}");
        }
    }

    #[test]
    fn a_version_three_file_is_refused_with_the_supported_version() {
        assert_eq!(
            ConnectorsConfig::parse(r#"{"version":3,"basis":"b","connections":[]}"#).unwrap_err(),
            "connectors config: unsupported version 3 (expected 4)"
        );
    }
}
