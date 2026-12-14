// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Versioned operator configuration of the online sources (epic 11) and the
//! pure address check every fetch starts with. No I/O: the composition root
//! reads `IDEAPOT_CONNECTORS_CONFIG` and hands the text to
//! [`ConnectorsConfig::parse`].
//!
//! ```json
//! { "version": 2, "basis": "fixture", "connections": [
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
//! The config holds no secret and a parse error never echoes the file's text.

use crate::ports::connector::SecretFileName;
use ideapot_domain::source::{connection_id_is_valid, SourceBoundary};
use ideapot_wire::connector::{
    ONLINE_ADDRESS_CONTROL, ONLINE_ADDRESS_EMPTY, ONLINE_ADDRESS_MAX_CHARS,
    ONLINE_ADDRESS_NOT_ABSOLUTE, ONLINE_ADDRESS_NOT_ALLOWED, ONLINE_ADDRESS_QUERY,
    ONLINE_ADDRESS_TOO_LONG, ONLINE_ADDRESS_USERINFO,
};
use serde::Deserialize;
use url::{Host, Url};

/// Highest config version this build understands.
pub const SUPPORTED_VERSION: u32 = 2;
const MAX_CONNECTIONS: usize = 32;
const MAX_ORIGINS: usize = 32;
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

/// The validated connections of a deployment (possibly none).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectorsConfig {
    connections: Vec<WebConnection>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    version: u32,
    basis: String,
    connections: Vec<RawConnection>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConnection {
    id: String,
    kind: RawKind,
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
struct RawAuth {
    scheme: String,
    #[serde(default)]
    secret_file: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawKind {
    Web,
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
        let mut connections: Vec<WebConnection> = Vec::with_capacity(raw.connections.len());
        for (index, connection) in raw.connections.into_iter().enumerate() {
            let RawKind::Web = connection.kind;
            if !connection_id_is_valid(&connection.id) {
                return Err(fail(&format!("connections[{index}].id is not a valid id")));
            }
            if connections.iter().any(|known| known.id == connection.id) {
                return Err(fail(&format!("connections[{index}].id is not unique")));
            }
            let label_chars = connection.label.chars().count();
            if connection.label.trim() != connection.label
                || label_chars == 0
                || label_chars > MAX_LABEL_CHARS
                || connection.label.chars().any(char::is_control)
            {
                return Err(fail(&format!("connections[{index}].label is not valid")));
            }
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
            // Errors name the connection id only, never a name or a value.
            let auth = match (
                connection.auth.scheme.as_str(),
                &connection.auth.secret_file,
            ) {
                ("none", None) => ConnectorAuth::None,
                ("bearer", Some(name)) => {
                    let secret_file = SecretFileName::new(name).ok_or_else(|| {
                        fail(&format!(
                            "connector {}: invalid secret file name",
                            connection.id
                        ))
                    })?;
                    if !connection.allow_http_credentials
                        && origins.iter().any(|origin| origin.scheme == "http")
                    {
                        return Err(fail(&format!(
                            "connector {}: credentials over http need allow_http_credentials",
                            connection.id
                        )));
                    }
                    ConnectorAuth::Bearer { secret_file }
                }
                ("bearer", None) => {
                    return Err(fail(&format!(
                        "connector {}: invalid secret file name",
                        connection.id
                    )))
                }
                _ => {
                    return Err(fail(&format!(
                        "connector {}: unsupported auth scheme",
                        connection.id
                    )))
                }
            };
            connections.push(WebConnection {
                id: connection.id,
                label: connection.label,
                boundary: match connection.boundary {
                    RawBoundary::PublicWeb => SourceBoundary::PublicWeb,
                    RawBoundary::ConnectionInternal => SourceBoundary::ConnectionInternal,
                },
                network: match connection.network {
                    RawNetwork::Public => NetworkPolicy::Public,
                    RawNetwork::Private => NetworkPolicy::Private,
                },
                origins,
                auth,
                allow_http_credentials: connection.allow_http_credentials,
            });
        }
        Ok(Self { connections })
    }

    /// The connections in the operator's order.
    pub fn connections(&self) -> &[WebConnection] {
        &self.connections
    }

    /// The connection with this id.
    pub fn web(&self, id: &str) -> Option<&WebConnection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }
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
    /// The sentence a member sees.
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => ONLINE_ADDRESS_EMPTY,
            Self::Control => ONLINE_ADDRESS_CONTROL,
            Self::TooLong => ONLINE_ADDRESS_TOO_LONG,
            Self::NotAbsolute => ONLINE_ADDRESS_NOT_ABSOLUTE,
            Self::UserInfo => ONLINE_ADDRESS_USERINFO,
            Self::Query => ONLINE_ADDRESS_QUERY,
            Self::NotAllowed => ONLINE_ADDRESS_NOT_ALLOWED,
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

    const CONFIG: &str = r#"{ "version": 2, "basis": "fixture", "connections": [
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
            format!(r#"{{"version":2,"basis":"b","connections":[{connection}]}}"#)
        };
        let good = r#""id":"a","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["http://a.test"],"auth":{"scheme":"none"}"#;
        let with = |from: &str, to: &str| one(&format!("{{{}}}", good.replace(from, to)));
        let cases = vec![
            "not json".to_owned(),
            r#"{"version":1,"basis":"b","connections":[]}"#.into(),
            r#"{"version":3,"basis":"b","connections":[]}"#.into(),
            r#"{"version":2,"basis":" ","connections":[]}"#.into(),
            r#"{"version":2,"basis":"b","connections":[],"extra":1}"#.into(),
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
        let dup = format!(r#"{{"version":2,"basis":"b","connections":[{{{good}}},{{{good}}}]}}"#);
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
            r#"{{"version":2,"basis":"b","connections":[{many}]}}"#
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
        assert!(ConnectorsConfig::parse(r#"{"version":2,"basis":"b","connections":[]}"#).is_ok());
    }

    fn with_auth(origin: &str, auth: &str, extra: &str) -> String {
        format!(
            r#"{{"version":2,"basis":"b","connections":[{{"id":"conn-1","kind":"web","label":"L","boundary":"public_web","network":"public","origins":["{origin}"]{auth}{extra}}}]}}"#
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
    fn addresses_are_refused_with_their_own_sentence() {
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
        let messages: std::collections::BTreeSet<_> = [
            Empty,
            Control,
            TooLong,
            NotAbsolute,
            UserInfo,
            Query,
            NotAllowed,
        ]
        .map(AddressProblem::message)
        .into();
        assert_eq!(messages.len(), 7);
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
}
