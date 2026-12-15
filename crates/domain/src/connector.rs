// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Per-topic connector scope grants (epic 11, ticket 11.4).
//!
//! A sharing administrator who is also a topic member allows a *scope* of one
//! configured connection for one topic: for the web, an origin plus a path
//! prefix; for Git, a repository plus a path prefix; for Slack, one channel.
//! The grant and its revocation are ledger facts of one stream per topic
//! ([`connector_scope_stream_id`]); the scope text itself is a content body
//! (AD-4) and the event carries its reference and its SHA-256, which is what
//! comparison, de-duplication and revocation use. A scope never widens
//! what the operator's connection configuration allows: the application
//! intersects the two.
//!
//! Everything here is pure. The origin rules in [`normalize_web_origin`]
//! mirror `connectors_config::parse_origin` of the application crate, which
//! the domain cannot depend on; [`WEB_ORIGIN_VECTORS`] is the list both sides
//! test against so the two cannot drift apart.

use std::collections::BTreeMap;

use ideapot_kernel::blob::ContentDigest;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::sharing_policy::workspace_policy_stream_id;
use crate::source::ConnectorKind;
use crate::topic::ContentRef;

/// Dedicated namespace of the per-topic scope streams, distinct from every
/// other stream namespace.
pub const CONNECTOR_SCOPE_NAMESPACE: Uuid =
    Uuid::from_u128(0x7c3e_91a4_5d28_5b6f_a1c0_636f_6e6e_3150);

/// Most active grants one topic may hold.
pub const MAX_ACTIVE_SCOPES: usize = 64;
/// Most characters of a web path prefix.
pub const MAX_PATH_PREFIX_CHARS: usize = 512;
/// First line of a web scope body.
pub const WEB_SCOPE_HEADER: &str = "web-scope-v1";
/// First line of a Git scope body.
pub const GIT_SCOPE_HEADER: &str = "git-scope-v1";
/// First line of a channel scope body.
pub const CHANNEL_SCOPE_HEADER: &str = "channel-scope-v1";
/// Most characters of the path of a Git document.
pub const MAX_GIT_PATH_CHARS: usize = 1024;

/// The one scope stream of a topic: never the topic stream itself and never
/// the workspace policy stream.
pub fn connector_scope_stream_id(topic_id: Uuid) -> Uuid {
    let mut bytes = *Uuid::new_v5(&CONNECTOR_SCOPE_NAMESPACE, topic_id.as_bytes()).as_bytes();
    let mut stream_id = Uuid::from_bytes(bytes);
    // Resolve either reserved-ID collision deterministically without allocating.
    while stream_id == topic_id || stream_id == workspace_policy_stream_id() {
        bytes[15] = bytes[15].wrapping_add(1);
        stream_id = Uuid::from_bytes(bytes);
    }
    stream_id
}

/// A sharing administrator allowed one scope of a connection for a topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorScopeGranted {
    pub topic_id: Uuid,
    pub grant_id: Uuid,
    /// The operator's connection id.
    pub connection: String,
    pub kind: ConnectorKind,
    /// The scope body: [`WebScope::to_body`] for the web, [`GitScope::to_body`]
    /// for Git, [`ChannelScope::to_body`] for Slack; `kind` says which.
    pub scope: ContentRef,
    /// SHA-256 of the scope body's UTF-8 bytes.
    pub scope_sha256: ContentDigest,
    pub granted_by: Uuid,
}

impl CanonicalEncode for ConnectorScopeGranted {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("connection", self.connection.as_str());
        enc.field("event_type", "ConnectorScopeGranted");
        enc.field("grant_id", &self.grant_id);
        enc.field("granted_by", &self.granted_by);
        enc.field("kind", &self.kind);
        enc.field("scope", &self.scope);
        enc.field("scope_sha256", &self.scope_sha256);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// A sharing administrator withdrew one grant. Existing material keeps its
/// recorded versions; only new use of the scope stops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorScopeRevoked {
    pub topic_id: Uuid,
    pub grant_id: Uuid,
    pub revoked_by: Uuid,
}

impl CanonicalEncode for ConnectorScopeRevoked {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ConnectorScopeRevoked");
        enc.field("grant_id", &self.grant_id);
        enc.field("revoked_by", &self.revoked_by);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorScopeEvent {
    ConnectorScopeGranted(ConnectorScopeGranted),
    ConnectorScopeRevoked(ConnectorScopeRevoked),
}

impl ConnectorScopeEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ConnectorScopeGranted(event) => event.topic_id,
            Self::ConnectorScopeRevoked(event) => event.topic_id,
        }
    }
}

impl CanonicalEncode for ConnectorScopeEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ConnectorScopeGranted(event) => event.encode(enc),
            Self::ConnectorScopeRevoked(event) => event.encode(enc),
        }
    }
}

// ---------------------------------------------------------------------------
// Web scope
// ---------------------------------------------------------------------------

/// Why a web scope's origin, path prefix or body is refused. Each value maps
/// to one fixed sentence in the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebScopeError {
    /// Not an http(s) origin with a domain host and no userinfo, path, query
    /// or fragment.
    Origin,
    /// The path prefix does not start with `/`.
    PrefixNotAbsolute,
    /// The path prefix is longer than [`MAX_PATH_PREFIX_CHARS`].
    PrefixTooLong,
    /// The path prefix has `%`, `?`, `#`, `\`, whitespace or a control character.
    PrefixCharacters,
    /// The path prefix has a `.` or `..` segment or `//`.
    PrefixSegments,
    /// The stored body is not `web-scope-v1\n{origin}\n{path_prefix}` of a
    /// canonical origin and a valid prefix.
    Body,
}

/// A web scope: one exact origin and a path prefix. Built only through
/// [`WebScope::new`] or [`WebScope::parse_body`], so its parts are always
/// normalized and valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebScope {
    origin: String,
    path_prefix: String,
}

impl WebScope {
    /// A scope from an origin as a person writes it and an optional prefix
    /// (`None` means `/`).
    pub fn new(origin: &str, path_prefix: Option<&str>) -> Result<Self, WebScopeError> {
        let origin = normalize_web_origin(origin).ok_or(WebScopeError::Origin)?;
        let path_prefix = path_prefix.unwrap_or("/");
        check_path_prefix(path_prefix)?;
        Ok(Self {
            origin,
            path_prefix: path_prefix.to_owned(),
        })
    }

    /// Reads a stored body. Anything but the exact canonical form is `Body`.
    pub fn parse_body(body: &str) -> Result<Self, WebScopeError> {
        let mut lines = body.split('\n');
        let (Some(WEB_SCOPE_HEADER), Some(origin), Some(prefix), None) =
            (lines.next(), lines.next(), lines.next(), lines.next())
        else {
            return Err(WebScopeError::Body);
        };
        let scope = Self::new(origin, Some(prefix)).map_err(|_| WebScopeError::Body)?;
        // Only the canonical origin text round-trips.
        (scope.origin == origin)
            .then_some(scope)
            .ok_or(WebScopeError::Body)
    }

    /// `web-scope-v1\n{origin}\n{path_prefix}`, no trailing newline.
    pub fn to_body(&self) -> String {
        format!("{WEB_SCOPE_HEADER}\n{}\n{}", self.origin, self.path_prefix)
    }

    /// SHA-256 of the body's UTF-8 bytes: the `scope_sha256` of the event.
    pub fn digest(&self) -> ContentDigest {
        ContentDigest::of(self.to_body().as_bytes())
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn path_prefix(&self) -> &str {
        &self.path_prefix
    }

    /// Whether a request to `origin` (normalized, as [`normalize_web_origin`]
    /// returns it) and `path` (the URL's path as it will be requested, still
    /// percent-encoded) is inside this scope. Case-sensitive. A prefix other
    /// than `/` refuses any path that hides a separator or dot behind an
    /// encoding (`%2F`, `%5C`, `%2E`, any case) and any that encodes a
    /// control character; what remains is percent-decoded (invalid UTF-8 is
    /// not permitted) before it is compared, so a prefix written in Unicode
    /// permits the encoded form a URL carries.
    pub fn permits(&self, origin: &str, path: &str) -> bool {
        if origin != self.origin {
            return false;
        }
        if self.path_prefix == "/" {
            return true;
        }
        if has_encoded_bypass(path) {
            return false;
        }
        let Some(decoded) = percent_decode_path(path) else {
            return false;
        };
        path_prefix_permits(&self.path_prefix, &decoded)
    }
}

/// Whether `path` (decoded, starting with `/`) is inside `prefix` (starting
/// with `/`): the prefix is `/`, or the path is the prefix, or it starts
/// with the prefix and the prefix ends with `/` or the next character is `/`
/// (so `/docs` permits `/docs/a` and never `/docsX`). The one rule of the
/// web and Git scopes; callers refuse encoded or malformed paths first.
pub fn path_prefix_permits(prefix: &str, path: &str) -> bool {
    if prefix == "/" {
        return true;
    }
    match path.strip_prefix(prefix) {
        Some(rest) => rest.is_empty() || prefix.ends_with('/') || rest.starts_with('/'),
        None => false,
    }
}

fn has_encoded_bypass(path: &str) -> bool {
    path.as_bytes().windows(3).any(|window| {
        window[0] == b'%'
            && matches!(
                (window[1], window[2].to_ascii_lowercase()),
                (b'2', b'f' | b'e') | (b'5', b'c')
            )
    })
}

/// The path with every `%XX` replaced by its byte; `None` for an encoded or
/// literal control character or for bytes that are not UTF-8.
fn percent_decode_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = match (bytes[at], bytes.get(at + 1), bytes.get(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                let digit = |c: &u8| (*c as char).to_digit(16);
                match (digit(high), digit(low)) {
                    (Some(high), Some(low)) => {
                        at += 2;
                        (high * 16 + low) as u8
                    }
                    _ => b'%',
                }
            }
            (byte, _, _) => byte,
        };
        if byte < 0x20 || byte == 0x7f {
            return None;
        }
        out.push(byte);
        at += 1;
    }
    String::from_utf8(out).ok()
}

fn check_path_prefix(prefix: &str) -> Result<(), WebScopeError> {
    if !prefix.starts_with('/') {
        return Err(WebScopeError::PrefixNotAbsolute);
    }
    if prefix.chars().count() > MAX_PATH_PREFIX_CHARS {
        return Err(WebScopeError::PrefixTooLong);
    }
    if prefix
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '%' | '?' | '#' | '\\'))
    {
        return Err(WebScopeError::PrefixCharacters);
    }
    if prefix.contains("//")
        || prefix
            .split('/')
            .any(|segment| matches!(segment, "." | ".."))
    {
        return Err(WebScopeError::PrefixSegments);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Git scope
// ---------------------------------------------------------------------------

/// Why a Git scope's repository, path prefix or body is refused. Each value
/// maps to one fixed sentence in the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitScopeError {
    /// Not `owner/name` of two segments of `[A-Za-z0-9._-]{1,100}`, neither
    /// of them `.` or `..`.
    Repository,
    /// The path prefix does not start with `/`.
    PrefixNotAbsolute,
    /// The path prefix is longer than [`MAX_PATH_PREFIX_CHARS`].
    PrefixTooLong,
    /// The path prefix has `%`, `?`, `#`, `\`, `:`, whitespace or a control
    /// character.
    PrefixCharacters,
    /// The path prefix has a `.` or `..` segment or `//`.
    PrefixSegments,
    /// The stored body is not `git-scope-v1\n{owner/name}\n{path_prefix}` of
    /// a valid repository and prefix.
    Body,
}

/// Whether `text` is `owner/name`: exactly two segments, each of
/// `[A-Za-z0-9._-]{1,100}` and neither `.` nor `..`. Case matters.
pub fn git_repository_is_valid(text: &str) -> bool {
    let mut segments = text.split('/');
    let (Some(owner), Some(name), None) = (segments.next(), segments.next(), segments.next())
    else {
        return false;
    };
    [owner, name].into_iter().all(|segment| {
        (1..=100).contains(&segment.len())
            && !matches!(segment, "." | "..")
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
}

/// Whether `path` is a path inside a repository as it is requested: not
/// empty, at most [`MAX_GIT_PATH_CHARS`] characters, no leading or trailing
/// `/`, no empty, `.` or `..` segment and none of `\`, `%`, `?`, `#`, `:`,
/// whitespace or control characters. Percent encodings are refused outright,
/// so a path never hides a separator or a dot.
pub fn git_path_is_valid(path: &str) -> bool {
    !path.is_empty()
        && path.chars().count() <= MAX_GIT_PATH_CHARS
        && !path.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '\\' | '%' | '?' | '#' | ':')
        })
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

/// A Git scope: one exact repository and a path prefix. Built only through
/// [`GitScope::new`] or [`GitScope::parse_body`], so its parts are always
/// valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitScope {
    repository: String,
    path_prefix: String,
}

impl GitScope {
    /// A scope from a repository and an optional prefix (`None` means `/`).
    pub fn new(repository: &str, path_prefix: Option<&str>) -> Result<Self, GitScopeError> {
        if !git_repository_is_valid(repository) {
            return Err(GitScopeError::Repository);
        }
        let path_prefix = path_prefix.unwrap_or("/");
        check_path_prefix(path_prefix).map_err(|error| match error {
            WebScopeError::PrefixNotAbsolute => GitScopeError::PrefixNotAbsolute,
            WebScopeError::PrefixTooLong => GitScopeError::PrefixTooLong,
            WebScopeError::PrefixSegments => GitScopeError::PrefixSegments,
            _ => GitScopeError::PrefixCharacters,
        })?;
        // A path never holds `:`, so a prefix with one could not permit any.
        if path_prefix.contains(':') {
            return Err(GitScopeError::PrefixCharacters);
        }
        Ok(Self {
            repository: repository.to_owned(),
            path_prefix: path_prefix.to_owned(),
        })
    }

    /// Reads a stored body. Anything but the exact canonical form is `Body`.
    pub fn parse_body(body: &str) -> Result<Self, GitScopeError> {
        let mut lines = body.split('\n');
        let (Some(GIT_SCOPE_HEADER), Some(repository), Some(prefix), None) =
            (lines.next(), lines.next(), lines.next(), lines.next())
        else {
            return Err(GitScopeError::Body);
        };
        Self::new(repository, Some(prefix)).map_err(|_| GitScopeError::Body)
    }

    /// `git-scope-v1\n{owner/name}\n{path_prefix}`, no trailing newline.
    pub fn to_body(&self) -> String {
        format!(
            "{GIT_SCOPE_HEADER}\n{}\n{}",
            self.repository, self.path_prefix
        )
    }

    /// SHA-256 of the body's UTF-8 bytes: the `scope_sha256` of the event.
    pub fn digest(&self) -> ContentDigest {
        ContentDigest::of(self.to_body().as_bytes())
    }

    pub fn repository(&self) -> &str {
        &self.repository
    }

    pub fn path_prefix(&self) -> &str {
        &self.path_prefix
    }

    /// Whether `path` (as [`git_path_is_valid`] defines it) in `repository`
    /// is inside this scope. The repository must match exactly, case
    /// included; a path that breaks the path syntax is never permitted.
    pub fn permits(&self, repository: &str, path: &str) -> bool {
        repository == self.repository
            && git_path_is_valid(path)
            && path_prefix_permits(&self.path_prefix, &format!("/{path}"))
    }
}

// ---------------------------------------------------------------------------
// Channel scope
// ---------------------------------------------------------------------------

/// Why a channel scope's channel id or body is refused. Each value maps to
/// one fixed sentence in the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelScopeError {
    /// Not `[CG]` followed by 8 to 20 of `[A-Z0-9]`.
    Channel,
    /// A direct-message id (`D…`): conversations of that kind are never
    /// imported, so no scope may name one.
    DirectConversation,
    /// The stored body is not `channel-scope-v1\n{channel id}` of a valid id.
    Body,
}

/// Whether `id` is a public or private channel id: `[CG]` followed by 8 to
/// 20 of `[A-Z0-9]`. Case matters.
pub fn slack_channel_id_is_valid(id: &str) -> bool {
    let bytes = id.as_bytes();
    matches!(bytes.first(), Some(b'C' | b'G'))
        && (9..=21).contains(&bytes.len())
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Whether `id` names a direct message by its prefix, valid syntax or not.
pub fn slack_channel_id_is_direct(id: &str) -> bool {
    id.starts_with('D')
}

/// A channel scope: one exact channel id, no wildcard. Built only through
/// [`ChannelScope::new`] or [`ChannelScope::parse_body`], so the id is
/// always valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelScope {
    channel: String,
}

impl ChannelScope {
    pub fn new(channel: &str) -> Result<Self, ChannelScopeError> {
        if slack_channel_id_is_direct(channel) {
            return Err(ChannelScopeError::DirectConversation);
        }
        if !slack_channel_id_is_valid(channel) {
            return Err(ChannelScopeError::Channel);
        }
        Ok(Self {
            channel: channel.to_owned(),
        })
    }

    /// Reads a stored body. Anything but the exact canonical form is `Body`.
    pub fn parse_body(body: &str) -> Result<Self, ChannelScopeError> {
        let mut lines = body.split('\n');
        let (Some(CHANNEL_SCOPE_HEADER), Some(channel), None) =
            (lines.next(), lines.next(), lines.next())
        else {
            return Err(ChannelScopeError::Body);
        };
        Self::new(channel).map_err(|_| ChannelScopeError::Body)
    }

    /// `channel-scope-v1\n{channel id}`, no trailing newline.
    pub fn to_body(&self) -> String {
        format!("{CHANNEL_SCOPE_HEADER}\n{}", self.channel)
    }

    /// SHA-256 of the body's UTF-8 bytes: the `scope_sha256` of the event.
    pub fn digest(&self) -> ContentDigest {
        ContentDigest::of(self.to_body().as_bytes())
    }

    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// Whether `channel` is exactly this scope's channel.
    pub fn permits(&self, channel: &str) -> bool {
        self.channel == channel
    }
}

/// The normalized origin of a person-written one: scheme and host lowercase,
/// the scheme's default port left out, one trailing `/` dropped; `None` for
/// anything else. Stricter than the application's URL parser in two harmless
/// ways: a non-ASCII host must already be punycode and port `0` is refused;
/// on every input both accept they return the same text.
pub fn normalize_web_origin(text: &str) -> Option<String> {
    if text.chars().any(|c| c.is_control() || c.is_whitespace())
        || text.contains(['?', '#', '@', '\\'])
    {
        return None;
    }
    let (scheme, rest) = text.split_once("://")?;
    let (scheme, default_port) = if scheme.eq_ignore_ascii_case("http") {
        ("http", 80)
    } else if scheme.eq_ignore_ascii_case("https") {
        ("https", 443)
    } else {
        return None;
    };
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    let host = host.to_ascii_lowercase();
    if !host_is_domain(&host) {
        return None;
    }
    let port = match port {
        None => default_port,
        Some(digits) => {
            if digits.is_empty() || digits.len() > 5 || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            match digits.parse::<u16>() {
                Ok(0) | Err(_) => return None,
                Ok(port) => port,
            }
        }
    };
    Some(if port == default_port {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}:{port}")
    })
}

/// A lowercase ASCII domain name, never an IP literal in any spelling a URL
/// parser would read as an address.
fn host_is_domain(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let mut last = "";
    for label in host.split('.') {
        let valid = !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !valid {
            return false;
        }
        last = label;
    }
    let numeric = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()));
    !numeric
}

/// Shared with the application's `connectors_config` tests: each pair is a
/// person-written origin and what both parsers must make of it (`None` =
/// refused). Only inputs on which the two agree belong here.
pub const WEB_ORIGIN_VECTORS: &[(&str, Option<&str>)] = &[
    (
        "http://connector-fake:8090",
        Some("http://connector-fake:8090"),
    ),
    ("https://docs.example.com", Some("https://docs.example.com")),
    (
        "https://docs.example.com/",
        Some("https://docs.example.com"),
    ),
    (
        "HTTPS://Docs.Example.COM:443",
        Some("https://docs.example.com"),
    ),
    (
        "http://docs.example.com:80/",
        Some("http://docs.example.com"),
    ),
    (
        "https://docs.example.com:8443",
        Some("https://docs.example.com:8443"),
    ),
    ("https://docs.example.com/docs", None),
    ("https://docs.example.com//", None),
    ("https://docs.example.com?x=1", None),
    ("https://docs.example.com/#a", None),
    ("https://user:pass@docs.example.com", None),
    ("ftp://docs.example.com", None),
    ("https://127.0.0.1", None),
    ("https://[::1]", None),
    ("https://docs.example.com.", None),
    ("https://docs..example.com", None),
    ("docs.example.com", None),
    ("", None),
];

// ---------------------------------------------------------------------------
// State and decisions
// ---------------------------------------------------------------------------

/// One grant that has not been revoked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveScopeGrant {
    pub grant_id: Uuid,
    pub connection: String,
    pub kind: ConnectorKind,
    pub scope: ContentRef,
    pub scope_sha256: ContentDigest,
}

/// An event no honest writer produces. A reader that sees one fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeContradiction {
    /// An event of another topic in this topic's scope stream.
    WrongTopic,
    /// A grant id granted twice (also after its revocation).
    GrantReused,
    /// A revocation of a grant that is not active.
    UnknownGrant,
}

/// Fold of one topic's scope stream in ledger order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorScopeState {
    topic_id: Uuid,
    active: BTreeMap<Uuid, ActiveScopeGrant>,
    /// Every grant ever made (also after its revocation): its connection and
    /// scope digest, which is what a material's grant is compared by.
    granted: BTreeMap<Uuid, (String, ContentDigest)>,
}

impl ConnectorScopeState {
    pub fn new(topic_id: Uuid) -> Self {
        Self {
            topic_id,
            active: BTreeMap::new(),
            granted: BTreeMap::new(),
        }
    }

    pub fn topic_id(&self) -> Uuid {
        self.topic_id
    }

    /// Applies one event; a contradiction leaves the state unchanged.
    pub fn apply(&mut self, event: &ConnectorScopeEvent) -> Result<(), ScopeContradiction> {
        if event.topic_id() != self.topic_id {
            return Err(ScopeContradiction::WrongTopic);
        }
        match event {
            ConnectorScopeEvent::ConnectorScopeGranted(granted) => {
                if self.granted.contains_key(&granted.grant_id) {
                    return Err(ScopeContradiction::GrantReused);
                }
                self.granted.insert(
                    granted.grant_id,
                    (granted.connection.clone(), granted.scope_sha256),
                );
                self.active.insert(
                    granted.grant_id,
                    ActiveScopeGrant {
                        grant_id: granted.grant_id,
                        connection: granted.connection.clone(),
                        kind: granted.kind,
                        scope: granted.scope.clone(),
                        scope_sha256: granted.scope_sha256,
                    },
                );
            }
            ConnectorScopeEvent::ConnectorScopeRevoked(revoked) => {
                if self.active.remove(&revoked.grant_id).is_none() {
                    return Err(ScopeContradiction::UnknownGrant);
                }
            }
        }
        Ok(())
    }

    /// Applies a ledger event of any kind; only scope events count.
    pub fn apply_domain(&mut self, event: &crate::DomainEvent) -> Result<(), ScopeContradiction> {
        match event {
            crate::DomainEvent::ConnectorScope(event) => self.apply(event),
            _ => Ok(()),
        }
    }

    /// Active grants in grant-id order.
    pub fn active(&self) -> impl Iterator<Item = &ActiveScopeGrant> {
        self.active.values()
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn grant(&self, grant_id: Uuid) -> Option<&ActiveScopeGrant> {
        self.active.get(&grant_id)
    }

    /// The active grant of this connection with this scope digest (the
    /// smallest grant id if a corrupt stream holds several).
    pub fn active_with(
        &self,
        connection: &str,
        scope_sha256: &ContentDigest,
    ) -> Option<&ActiveScopeGrant> {
        self.active
            .values()
            .find(|grant| grant.connection == connection && grant.scope_sha256 == *scope_sha256)
    }

    /// Whether a material fetched for `connection` under `grant_id` is still
    /// inside an active grant: that grant itself, or an active grant of the
    /// same connection and the same scope digest (a regrant of the same
    /// scope closes the mark; a narrower one does not). A grant this stream
    /// never made is not.
    pub fn same_scope_is_active(&self, connection: &str, grant_id: Uuid) -> bool {
        let Some((granted_connection, scope_sha256)) = self.granted.get(&grant_id) else {
            return false;
        };
        granted_connection == connection && self.active_with(connection, scope_sha256).is_some()
    }
}

/// A request to allow one resolved scope for a topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantConnectorScope {
    pub topic_id: Uuid,
    pub grant_id: Uuid,
    pub connection: String,
    pub kind: ConnectorKind,
    pub scope: ContentRef,
    pub scope_sha256: ContentDigest,
    pub granted_by: Uuid,
}

/// A request to withdraw the active grant of one resolved scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeConnectorScope {
    pub topic_id: Uuid,
    pub connection: String,
    pub scope_sha256: ContentDigest,
    pub revoked_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantDecision {
    Granted(ConnectorScopeEvent),
    /// The same scope is already active: nothing to record.
    AlreadyGranted {
        grant_id: Uuid,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeRefusal {
    /// The command names another topic than the state's.
    WrongTopic,
    /// The new grant id was used before.
    GrantIdReused,
    /// The topic already holds [`MAX_ACTIVE_SCOPES`] active grants.
    LimitReached,
    /// No active grant matches the scope to revoke.
    NoActiveScope,
}

/// Allows a scope: an already active `(connection, digest)` records nothing.
pub fn decide_grant(
    state: &ConnectorScopeState,
    command: GrantConnectorScope,
) -> Result<GrantDecision, ScopeRefusal> {
    if command.topic_id != state.topic_id {
        return Err(ScopeRefusal::WrongTopic);
    }
    if let Some(active) = state.active_with(&command.connection, &command.scope_sha256) {
        return Ok(GrantDecision::AlreadyGranted {
            grant_id: active.grant_id,
        });
    }
    if state.granted.contains_key(&command.grant_id) {
        return Err(ScopeRefusal::GrantIdReused);
    }
    if state.active.len() >= MAX_ACTIVE_SCOPES {
        return Err(ScopeRefusal::LimitReached);
    }
    Ok(GrantDecision::Granted(
        ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
            topic_id: command.topic_id,
            grant_id: command.grant_id,
            connection: command.connection,
            kind: command.kind,
            scope: command.scope,
            scope_sha256: command.scope_sha256,
            granted_by: command.granted_by,
        }),
    ))
}

/// Withdraws the active grant of `(connection, digest)`.
pub fn decide_revoke(
    state: &ConnectorScopeState,
    command: RevokeConnectorScope,
) -> Result<ConnectorScopeEvent, ScopeRefusal> {
    if command.topic_id != state.topic_id {
        return Err(ScopeRefusal::WrongTopic);
    }
    let grant = state
        .active_with(&command.connection, &command.scope_sha256)
        .ok_or(ScopeRefusal::NoActiveScope)?;
    Ok(ConnectorScopeEvent::ConnectorScopeRevoked(
        ConnectorScopeRevoked {
            topic_id: command.topic_id,
            grant_id: grant.grant_id,
            revoked_by: command.revoked_by,
        },
    ))
}
