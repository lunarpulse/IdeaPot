// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! ConnectorFetchPort — the one way the application reads an external online
//! source (epic 11). Distinct from `AcquisitionPort`, which only imports
//! local artifacts.
//!
//! The application has already normalized the address and checked it against
//! the connection's allowed origins; the adapter defends the network itself
//! (resolved addresses, redirects, formats, sizes, time). Every outcome is a
//! closed value: no error text, status, header or address crosses this port,
//! so none can reach a log, a span or a member.
//!
//! A connection's secret is operator-owned and travels only as a
//! [`ConnectorSecret`]: a value that cannot be displayed, serialized, cloned
//! or compared by `==`, whose `Debug` is redacted, and that is read from the
//! [`ConnectorCredentialPort`] once per fetch and dropped with the request.

use async_trait::async_trait;

use crate::connectors_config::{
    CheckedAddress, ConnectorsConfig, GitConnection, GitRepository, SlackConnection, WebConnection,
};
use crate::input_budget::{ConversationBudget, GitBudget, WebBudget};
use crate::services::connector_scope::{
    load_scopes, ActiveScope, ConnectorScopeError, LoadedScopes,
};
use crate::{
    ConnectorIssue, ConversationScope, GitObjectId, OnlineFormat, ReviewedAtSource, SourceBoundary,
    Uuid,
};
use ideapot_domain::connector::{ChannelScope, GitScope, WebScope};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// The longest secret file the operator may install, in bytes.
pub const MAX_SECRET_BYTES: usize = 8192;

/// Why a connection's secret file cannot be used. A closed vocabulary: no
/// path, no I/O error text and nothing of the file's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialProblem {
    NotFound,
    OutsideDirectory,
    NotRegularFile,
    PermissionsTooOpen,
    Empty,
    TooLarge,
    InvalidCharacters,
    Unreadable,
}

impl CredentialProblem {
    /// The operator-facing reason (`connectors check`); members only ever see
    /// `ConnectorIssue::CredentialsMissing`.
    pub fn describe(self) -> &'static str {
        match self {
            Self::NotFound => "file not found",
            Self::OutsideDirectory => "outside the secrets directory",
            Self::NotRegularFile => "not a regular file",
            Self::PermissionsTooOpen => "permissions too open (allow owner and group read only)",
            Self::Empty => "empty",
            Self::TooLarge => "larger than 8192 bytes",
            Self::InvalidCharacters => "contains characters other than visible ASCII",
            Self::Unreadable => "cannot be read",
        }
    }
}

/// An operator-owned connection secret. It has no `Display`, `Serialize`,
/// `Deserialize`, `Clone`, `PartialEq` or `Hash`: misuse does not compile.
/// `Debug` is redacted. The value is exposed in exactly one place, the
/// adapter's authorization-header assembly.
pub struct ConnectorSecret(Box<str>);

impl ConnectorSecret {
    /// The only constructor: 1 to [`MAX_SECRET_BYTES`] bytes of visible ASCII
    /// (0x21..=0x7E), so the value can neither inject a header nor hide in
    /// whitespace.
    pub fn new(value: String) -> Result<Self, CredentialProblem> {
        if value.is_empty() {
            return Err(CredentialProblem::Empty);
        }
        if value.len() > MAX_SECRET_BYTES {
            return Err(CredentialProblem::TooLarge);
        }
        if !value.bytes().all(|byte| (0x21..=0x7E).contains(&byte)) {
            return Err(CredentialProblem::InvalidCharacters);
        }
        Ok(Self(value.into_boxed_str()))
    }

    /// The value, for the authorization header only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether two reads returned the same value (rotation detection).
    pub fn same_value(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    /// Whether the secret's bytes occur verbatim in `haystack` (echo
    /// detection in a document body). The value itself does not leave this
    /// type.
    pub fn appears_in(&self, haystack: &[u8]) -> bool {
        contains(haystack, self.0.as_bytes())
    }

    /// Whether `field` (an address, a redirect target) carries the secret in
    /// any of the forms [`secret_forms`] lists, also after percent-decoding
    /// to a fixed point (at most [`MAX_DECODE_ROUNDS`] rounds, so a doubly or
    /// triply encoded reflection is seen).
    pub fn appears_in_field(&self, field: &str) -> bool {
        let forms = secret_forms(&self.0);
        let mut view = field.as_bytes().to_vec();
        for _ in 0..=MAX_DECODE_ROUNDS {
            if forms.iter().any(|form| contains(&view, form.as_bytes())) {
                return true;
            }
            let next = percent_decode(&view);
            if next == view {
                return false;
            }
            view = next;
        }
        false
    }
}

/// Percent-decoding rounds a field is put through when looking for the
/// secret.
const MAX_DECODE_ROUNDS: usize = 4;

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn percent_decode(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let pair = std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = pair {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

fn base64(bytes: &[u8], url_safe: bool) -> String {
    let alphabet: &[u8; 64] = if url_safe {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let block = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for index in 0..=chunk.len() {
            out.push(char::from(
                alphabet[(block >> (18 - 6 * index) & 63) as usize],
            ));
        }
    }
    out
}

fn base32(bytes: &[u8], upper: bool, padded: bool) -> String {
    let alphabet: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    for chunk in bytes.chunks(5) {
        let mut block = [0u8; 5];
        block[..chunk.len()].copy_from_slice(chunk);
        let value = block
            .iter()
            .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        let symbols = (chunk.len() * 8).div_ceil(5);
        for index in 0..8 {
            if index < symbols {
                out.push(char::from(
                    alphabet[((value >> (35 - 5 * index)) & 31) as usize],
                ));
            } else if padded {
                out.push('=');
            }
        }
    }
    if upper {
        out
    } else {
        out.to_ascii_lowercase()
    }
}

/// An encoded form shorter than this is too ambiguous to look for (a one-byte
/// secret's hex or base64 would match almost any address); only the plain
/// secret itself is always looked for.
const MIN_ENCODED_FORM: usize = 8;

/// Every form a secret could take in a short structured field or a stored
/// text: the plain value; hex (lower and upper, plain and `:`/`-`/space
/// delimited); percent-encoded (both cases); base32 (both cases, unpadded and
/// padded); base64 in both alphabets, whole and at each of three byte
/// alignments reduced to the characters the secret alone determines. Encoded
/// forms shorter than [`MIN_ENCODED_FORM`] characters are left out, so a
/// very short secret is only looked for verbatim. The one enumeration the
/// echo guards and the tests share.
pub fn secret_forms(secret: &str) -> Vec<String> {
    let bytes = secret.as_bytes();
    let hex = |upper: bool, separator: &str| -> String {
        bytes
            .iter()
            .map(|byte| {
                if upper {
                    format!("{byte:02X}")
                } else {
                    format!("{byte:02x}")
                }
            })
            .collect::<Vec<_>>()
            .join(separator)
    };
    let mut encoded: Vec<String> = Vec::new();
    for upper in [false, true] {
        for separator in ["", ":", "-", " "] {
            encoded.push(hex(upper, separator));
        }
        encoded.push(
            bytes
                .iter()
                .map(|byte| {
                    if upper {
                        format!("%{byte:02X}")
                    } else {
                        format!("%{byte:02x}")
                    }
                })
                .collect(),
        );
        for padded in [false, true] {
            encoded.push(base32(bytes, upper, padded));
        }
    }
    for url_safe in [false, true] {
        encoded.push(base64(bytes, url_safe));
        for offset in 0..3usize {
            let mut shifted = vec![b'.'; offset];
            shifted.extend_from_slice(bytes);
            let text = base64(&shifted, url_safe);
            encoded.push(text[(offset * 8).div_ceil(6)..(shifted.len() * 8) / 6].to_owned());
        }
    }
    let mut forms = vec![secret.to_owned()];
    forms.extend(
        encoded
            .into_iter()
            .filter(|form| form.trim_end_matches('=').len() >= MIN_ENCODED_FORM),
    );
    forms.sort();
    forms.dedup();
    forms
}

impl std::fmt::Debug for ConnectorSecret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConnectorSecret([redacted])")
    }
}

/// The name of a secret file inside the operator's secrets directory:
/// `^[a-z0-9][a-z0-9._-]{0,63}$`. Never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFileName(String);

impl SecretFileName {
    pub fn new(name: &str) -> Option<Self> {
        let mut bytes = name.bytes();
        let first = bytes.next()?;
        let valid = (first.is_ascii_lowercase() || first.is_ascii_digit())
            && name.len() <= 64
            && bytes.all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_' | b'-')
            });
        valid.then(|| Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Reads an operator-installed secret. Every call reads the current file:
/// nothing is cached, so a replaced file reaches the next fetch.
#[async_trait]
pub trait ConnectorCredentialPort: Send + Sync {
    async fn read(&self, name: &SecretFileName) -> Result<ConnectorSecret, CredentialProblem>;
}

/// The active scope grants of one topic that a fetch is judged against, per
/// connection (11.4). Built only from verified scope bodies. This is the one
/// place a web scope decision is made: the service checks the member's
/// address with it before any request, and the adapter checks every redirect
/// hop again, so a redirect out of a grant (even on the same origin) is as
/// refused as an address that was never granted. It never widens a
/// connection: an address must already be a `CheckedAddress` of that
/// connection's allowed origins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermittedWebScopes {
    scopes: BTreeMap<String, Vec<(Uuid, WebScope)>>,
}

impl PermittedWebScopes {
    /// No grant at all: nothing is permitted.
    pub fn none() -> Self {
        Self::default()
    }

    /// Adds one active grant of `connection`.
    pub fn insert(&mut self, connection: &str, grant_id: Uuid, scope: WebScope) {
        self.scopes
            .entry(connection.to_owned())
            .or_default()
            .push((grant_id, scope));
    }

    /// Every origin of `connection` with the path prefix `/` under one grant
    /// id: a fixture that lets a fetch through that is not about scopes.
    pub fn whole_connection(connection: &WebConnection, grant_id: Uuid) -> Self {
        let mut permitted = Self::none();
        for origin in connection.origin_texts() {
            if let Ok(scope) = WebScope::new(&origin, None) {
                permitted.insert(&connection.id, grant_id, scope);
            }
        }
        permitted
    }

    /// The grants of `connection`, in the order they were granted.
    pub fn grants(&self, connection: &str) -> &[(Uuid, WebScope)] {
        self.scopes.get(connection).map_or(&[], Vec::as_slice)
    }

    /// The grant that permits `address` on `connection`: the one with the
    /// longest path prefix, the smallest grant id among equals; `None` when
    /// no active grant of the connection covers it.
    pub fn permits(&self, connection: &str, address: &CheckedAddress) -> Option<Uuid> {
        let (origin, path) = address.origin_and_path()?;
        self.grants(connection)
            .iter()
            .filter(|(_, scope)| {
                // The raw address hid a dot or separator behind an encoding
                // that URL normalization has since resolved: only a whole
                // origin (`/`) is wide enough to permit it.
                (!address.encoded_path_bypass() || scope.path_prefix() == "/")
                    && scope.permits(&origin, &path)
            })
            .min_by_key(|(grant_id, scope)| (Reverse(scope.path_prefix().len()), *grant_id))
            .map(|(grant_id, _)| *grant_id)
    }
}

/// A topic's active Git grants: the one place that decides whether a read of
/// `(connection, repository, path)` is inside what an administrator allowed.
/// Checked before any request is made; the operator's repository list is the
/// other half of the intersection and is judged against the configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermittedGitScopes {
    scopes: BTreeMap<String, Vec<(Uuid, GitScope)>>,
}

impl PermittedGitScopes {
    /// No grant at all: nothing is permitted.
    pub fn none() -> Self {
        Self::default()
    }

    /// The topic's active Git grants and the version of its scope stream they
    /// were read at (what a commit that relies on them expects). Every active
    /// scope body is read back and verified; a corrupt one fails the load.
    pub async fn load(
        ledger: &dyn crate::LedgerReaderPort,
        content: &dyn crate::ContentStorePort,
        topic_id: Uuid,
    ) -> Result<(Self, u64), ConnectorScopeError> {
        let loaded = load_scopes(ledger, content, topic_id).await?;
        Ok((Self::from_loaded(&loaded), loaded.version))
    }

    /// The Git grants among the loaded scopes, in the order they were granted.
    pub(crate) fn from_loaded(loaded: &LoadedScopes) -> Self {
        let mut permitted = Self::none();
        for (grant_id, connection, scope) in &loaded.active {
            if let ActiveScope::Git(scope) = scope {
                permitted.insert(connection, *grant_id, scope.clone());
            }
        }
        permitted
    }

    /// Adds one active grant of `connection`.
    pub fn insert(&mut self, connection: &str, grant_id: Uuid, scope: GitScope) {
        self.scopes
            .entry(connection.to_owned())
            .or_default()
            .push((grant_id, scope));
    }

    /// Every allowed repository of `connection` with the path prefix `/`
    /// under one grant id: a fixture that lets a read through that is not
    /// about scopes.
    pub fn whole_repositories(connection: &GitConnection, grant_id: Uuid) -> Self {
        let mut permitted = Self::none();
        for repository in connection.repository_texts() {
            if let Ok(scope) = GitScope::new(&repository, None) {
                permitted.insert(&connection.id, grant_id, scope);
            }
        }
        permitted
    }

    /// The grants of `connection`, in the order they were granted.
    pub fn grants(&self, connection: &str) -> &[(Uuid, GitScope)] {
        self.scopes.get(connection).map_or(&[], Vec::as_slice)
    }

    /// The grant that permits `path` of `repository` on `connection`: the one
    /// with the longest path prefix, the smallest grant id among equals;
    /// `None` when no active grant of the connection covers it.
    pub fn grant_for(&self, connection: &str, repository: &str, path: &str) -> Option<Uuid> {
        self.grants(connection)
            .iter()
            .filter(|(_, scope)| scope.permits(repository, path))
            .min_by_key(|(grant_id, scope)| (Reverse(scope.path_prefix().len()), *grant_id))
            .map(|(grant_id, _)| *grant_id)
    }

    /// Whether an active grant of `connection` covers `path` of `repository`.
    pub fn permits(&self, connection: &str, repository: &str, path: &str) -> bool {
        self.grant_for(connection, repository, path).is_some()
    }
}

/// A topic's active channel grants: the one place that decides whether a
/// read of `(connection, channel)` is inside what an administrator allowed.
/// Checked before any request is made. A channel id is granted by name, so
/// there is no wildcard and no longest-match: the grant is the one that names
/// the channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermittedChannelScopes {
    scopes: BTreeMap<String, Vec<(Uuid, ChannelScope)>>,
}

impl PermittedChannelScopes {
    /// No grant at all: nothing is permitted.
    pub fn none() -> Self {
        Self::default()
    }

    /// The topic's active channel grants and the version of its scope stream
    /// they were read at (what a commit that relies on them expects). Every
    /// active scope body is read back and verified; a corrupt one fails the
    /// load.
    pub async fn load(
        ledger: &dyn crate::LedgerReaderPort,
        content: &dyn crate::ContentStorePort,
        topic_id: Uuid,
    ) -> Result<(Self, u64), ConnectorScopeError> {
        let loaded = load_scopes(ledger, content, topic_id).await?;
        Ok((Self::from_loaded(&loaded), loaded.version))
    }

    /// The channel grants among the loaded scopes, in the order they were
    /// granted.
    pub(crate) fn from_loaded(loaded: &LoadedScopes) -> Self {
        let mut permitted = Self::none();
        for (grant_id, connection, scope) in &loaded.active {
            if let ActiveScope::Channel(scope) = scope {
                permitted.insert(connection, *grant_id, scope.clone());
            }
        }
        permitted
    }

    /// Adds one active grant of `connection`.
    pub fn insert(&mut self, connection: &str, grant_id: Uuid, scope: ChannelScope) {
        self.scopes
            .entry(connection.to_owned())
            .or_default()
            .push((grant_id, scope));
    }

    /// The grants of `connection`, in the order they were granted.
    pub fn grants(&self, connection: &str) -> &[(Uuid, ChannelScope)] {
        self.scopes.get(connection).map_or(&[], Vec::as_slice)
    }

    /// The grant that names `channel` on `connection`, the smallest grant id
    /// if a corrupt stream holds several; `None` when no active grant of the
    /// connection names it.
    pub fn grant_for(&self, connection: &str, channel: &str) -> Option<Uuid> {
        self.grants(connection)
            .iter()
            .filter(|(_, scope)| scope.permits(channel))
            .map(|(grant_id, _)| *grant_id)
            .min()
    }

    /// Whether an active grant of `connection` names `channel`.
    pub fn permits(&self, connection: &str, channel: &str) -> bool {
        self.grant_for(connection, channel).is_some()
    }
}

/// One document fetch inside the web budget. It may carry the connection's
/// secret; `Debug` only (a secret-bearing request cannot be serialized).
#[derive(Debug)]
pub struct WebFetchRequest<'a> {
    pub connection: &'a WebConnection,
    pub address: &'a CheckedAddress,
    pub budget: &'a WebBudget,
    /// Present only for a connection that authenticates; sent only to that
    /// connection's allowed origins.
    pub credential: Option<&'a ConnectorSecret>,
    /// Every credential this fetch has read (the earlier value after a
    /// rotation retry, besides `credential`): none of them may appear in any
    /// request address, so a provider-chosen redirect cannot carry one.
    pub forbidden: &'a [&'a ConnectorSecret],
    /// The topic's active scope grants: this request, and every redirect hop
    /// of it, must be inside one (the adapter re-checks each hop).
    pub permitted: &'a PermittedWebScopes,
}

/// A fetched document, before normalization. The bytes are within
/// `budget.max_bytes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedBody {
    /// Where the document came from after redirects: query and fragment
    /// removed.
    pub final_address: String,
    pub format: OnlineFormat,
    pub bytes: Vec<u8>,
    /// The `ETag` response header as sent (validated by the application).
    pub etag: Option<String>,
}

impl FetchedBody {
    /// Whether the response carries any of `secrets` back: verbatim in the
    /// body (transformed body echoes are not detected), in any encoded form in
    /// the `ETag` or the final address. Such a document is not kept (a wrongly
    /// allowed endpoint that reflects its request headers).
    pub fn echoes(&self, secrets: &[&ConnectorSecret]) -> bool {
        secrets.iter().any(|secret| {
            secret.appears_in(&self.bytes)
                || secret.appears_in_field(&self.final_address)
                || self
                    .etag
                    .as_deref()
                    .is_some_and(|etag| secret.appears_in_field(etag))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebFetchOutcome {
    Fetched(FetchedBody),
    /// The source did not give a document; this is the member-visible
    /// reason and may be recorded as an unconfirmed material.
    Failed(ConnectorIssue),
    /// The address, a redirect hop or a resolved network address is not
    /// allowed. Never recorded and never an unconfirmed material.
    Refused,
}

/// What a Git read is pinned from: the name of a branch or tag, or a full
/// commit id. A name is resolved to a commit first; an id must resolve to
/// itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitAt<'a> {
    Branch(&'a str),
    Tag(&'a str),
    Commit(&'a GitObjectId),
}

/// One Git document read inside the Git budget: the ref is resolved to a
/// commit, then the file is read at that commit. It may carry the
/// connection's secret; `Debug` only (a secret-bearing request cannot be
/// serialized).
#[derive(Debug)]
pub struct GitFetchRequest<'a> {
    pub connection: &'a GitConnection,
    pub repository: &'a GitRepository,
    /// A path that already passed `git_path_is_valid`.
    pub path: &'a str,
    pub at: GitAt<'a>,
    pub budget: &'a GitBudget,
    /// Present only for a connection that authenticates.
    pub credential: Option<&'a ConnectorSecret>,
    /// Every credential this read has used (the earlier value after a
    /// rotation retry, besides `credential`): none may come back in any
    /// response header or body, or in the commit id the provider names.
    pub forbidden: &'a [&'a ConnectorSecret],
    /// The topic's active Git grants: the adapter judges the read against
    /// them again, next to the connection's repository list.
    pub permitted: &'a PermittedGitScopes,
}

/// A regular file read at a pinned commit, before normalization. The bytes
/// are within `budget.max_bytes`, their git blob id equals `blob`, and they
/// are not a Git LFS pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitDocument {
    pub commit: GitObjectId,
    pub blob: GitObjectId,
    pub committed_at_micros: i64,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitFetchOutcome {
    Fetched(GitDocument),
    /// The host did not give a document; this is the member-visible reason
    /// and may be recorded as an unconfirmed material.
    Failed(ConnectorIssue),
    /// The connection, repository, path or a resolved network address is not
    /// allowed. Never recorded and never an unconfirmed material.
    Refused,
}

/// One branch-tracking Git read inside the Git budget: the branch head, the
/// latest commit that changed `path` at that head, that commit's document and
/// whether the reviewed commit is still part of the branch. Debug only, like
/// [`GitFetchRequest`].
#[derive(Debug)]
pub struct GitTrackRequest<'a> {
    pub connection: &'a GitConnection,
    pub repository: &'a GitRepository,
    /// A path that already passed `git_path_is_valid`.
    pub path: &'a str,
    pub branch: &'a str,
    /// The commit the member reviewed.
    pub reviewed: &'a GitObjectId,
    pub budget: &'a GitBudget,
    /// Present only for a connection that authenticates.
    pub credential: Option<&'a ConnectorSecret>,
    /// The topic's active Git grants, judged again by the adapter.
    pub permitted: &'a PermittedGitScopes,
    /// Every credential this read has used besides `credential`: none may
    /// come back in any response header or body.
    pub forbidden: &'a [&'a ConnectorSecret],
}

/// What one tracking read found. All reads are pinned to `head` and to
/// `latest.commit`, so a branch that moves in between cannot mix answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitTracked {
    pub head: GitObjectId,
    /// The document at the most recent commit reachable from `head` that
    /// changed the path (its `commit` is that path-history commit).
    pub latest: GitDocument,
    /// `Reachable` when the reviewed commit is `head` or its ancestor,
    /// `Unavailable` when the host does not know it or says it is not an
    /// ancestor. An answer that settles neither is a failed read instead.
    pub reviewed: ReviewedAtSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitTrackOutcome {
    Tracked(GitTracked),
    /// The host did not give the document; the member-visible reason.
    Failed(ConnectorIssue),
    /// The connection, repository, path or a resolved network address is not
    /// allowed.
    Refused,
}

/// Who wrote a message, as the provider displays them. A name only: the
/// provider's user, bot and team identifiers never cross this port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeakerName {
    Member(String),
    /// An application or integration posting under its own name.
    App(String),
    /// The provider named no one, or the name could not be looked up.
    Unknown,
}

/// One message of a fetched conversation. No user, bot, team, e-mail,
/// reaction or file-content field exists: the type cannot carry them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedMessage {
    pub speaker: SpeakerName,
    /// The message's own timestamp.
    pub posted_at_micros: i64,
    pub permalink: String,
    /// The text with the provider's notation resolved to names.
    pub text: String,
    pub edited: bool,
    /// Only a tombstone is left of it.
    pub deleted: bool,
    /// Replies in the message's thread; only a time window shows them.
    pub reply_count: u32,
    /// Attached files, counted and never read.
    pub files: u32,
}

/// A conversation range read from the provider, before rendering. Messages
/// are in the order the provider gave them; the renderer orders them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedConversation {
    pub channel_name: String,
    /// What the provider said about the channel's openness when it was read.
    pub boundary: SourceBoundary,
    pub messages: Vec<FetchedMessage>,
    /// Join, leave and similar notices the adapter left out, counted.
    pub system_messages_omitted: u32,
}

/// One conversation read inside the conversation budget. It may carry the
/// connection's secret; `Debug` only (a secret-bearing request cannot be
/// serialized).
#[derive(Debug)]
pub struct ConversationFetchRequest<'a> {
    pub connection: &'a SlackConnection,
    pub scope: &'a ConversationScope,
    pub budget: &'a ConversationBudget,
    /// Present only for a connection that authenticates.
    pub credential: Option<&'a ConnectorSecret>,
    /// The topic's active channel grants: the adapter judges the read against
    /// them again.
    pub permitted: &'a PermittedChannelScopes,
    /// Every credential this read has used (the earlier value after a
    /// rotation retry, besides `credential`): none may come back in any
    /// response header or body.
    pub forbidden: &'a [&'a ConnectorSecret],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationFetchOutcome {
    Fetched(FetchedConversation),
    /// The provider did not give the conversation; this is the member-visible
    /// reason and may be recorded as an unconfirmed material.
    Failed(ConnectorIssue),
    /// The connection, channel or a resolved network address is not allowed.
    /// Never recorded and never an unconfirmed material.
    Refused,
    /// A thread read was asked for a reply, not a thread's first message.
    /// Never recorded and never an unconfirmed material: the member is told
    /// to link the first message.
    NotFirstMessage,
}

#[async_trait]
pub trait ConnectorFetchPort: Send + Sync {
    /// The operator's validated connections.
    fn config(&self) -> &ConnectorsConfig;

    /// Where the connections' secrets are read from.
    fn credentials(&self) -> &dyn ConnectorCredentialPort;

    /// Fetches one document. Never fails with an error value: every refusal
    /// and failure is an outcome.
    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome;

    /// Reads one Git document at the commit its ref names. Never fails with
    /// an error value: every refusal and failure is an outcome.
    async fn fetch_git(&self, request: GitFetchRequest<'_>) -> GitFetchOutcome;

    /// Reads the tracked branch's head, the latest commit that changed the
    /// path and its document, and whether the reviewed commit is still
    /// reachable from the head. Never fails with an error value: every
    /// refusal and failure is an outcome.
    async fn track_git(&self, request: GitTrackRequest<'_>) -> GitTrackOutcome;

    /// Reads one thread or time window of an allowed channel. Never fails
    /// with an error value: every refusal and failure is an outcome.
    async fn fetch_conversation(
        &self,
        request: ConversationFetchRequest<'_>,
    ) -> ConversationFetchOutcome;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `$type` implements `$trait`, decided at compile time by an
    /// inherent const that shadows the blanket trait const exactly when the
    /// bound holds.
    macro_rules! implements {
        ($type:ty, $($bound:tt)+) => {{
            // Unused unless the bound-gated inherent const is absent, which
            // is the answer this probe exists to give.
            #[allow(dead_code)]
            trait Absent {
                const IMPLEMENTED: bool = false;
            }
            impl<T: ?Sized> Absent for T {}
            struct Probe<T: ?Sized>(std::marker::PhantomData<T>);
            // Unused for a type that does not meet the bound.
            #[allow(dead_code)]
            impl<T: ?Sized + $($bound)+> Probe<T> {
                const IMPLEMENTED: bool = true;
            }
            <Probe<$type>>::IMPLEMENTED
        }};
    }

    #[test]
    fn debug_is_redacted_and_misuse_does_not_compile() {
        let secret = ConnectorSecret::new("ideapot-planted-abc".into()).unwrap();
        assert_eq!(format!("{secret:?}"), "ConnectorSecret([redacted])");
        assert_eq!(format!("{secret:#?}"), "ConnectorSecret([redacted])");
        // Positive control: the probe sees implementations that exist.
        assert!(implements!(String, std::fmt::Display));
        assert!(implements!(String, Clone));
        assert!(implements!(String, PartialEq));
        assert!(implements!(String, std::hash::Hash));
        assert!(implements!(String, serde::Serialize));
        assert!(implements!(String, serde::de::DeserializeOwned));
        assert!(implements!(ConnectorSecret, std::fmt::Debug));
        assert!(!implements!(ConnectorSecret, std::fmt::Display));
        assert!(!implements!(ConnectorSecret, Clone));
        assert!(!implements!(ConnectorSecret, PartialEq));
        assert!(!implements!(ConnectorSecret, std::hash::Hash));
        assert!(!implements!(ConnectorSecret, serde::Serialize));
        assert!(!implements!(ConnectorSecret, serde::de::DeserializeOwned));
        // A request that carries a secret has `Debug` but no serialization.
        assert!(implements!(WebFetchRequest<'static>, std::fmt::Debug));
        assert!(!implements!(WebFetchRequest<'static>, serde::Serialize));
    }

    #[test]
    fn the_constructor_enforces_size_and_visible_ascii() {
        let largest = "a".repeat(MAX_SECRET_BYTES);
        assert!(ConnectorSecret::new(largest.clone()).is_ok());
        assert_eq!(
            ConnectorSecret::new(format!("{largest}a")).unwrap_err(),
            CredentialProblem::TooLarge
        );
        assert_eq!(
            ConnectorSecret::new(String::new()).unwrap_err(),
            CredentialProblem::Empty
        );
        for bad in [
            "a b",
            "a\tb",
            "a\nb",
            "a\rb",
            "caf\u{e9}",
            "a\u{7f}",
            " ",
            "a\0",
        ] {
            assert_eq!(
                ConnectorSecret::new(bad.into()).unwrap_err(),
                CredentialProblem::InvalidCharacters,
                "{bad:?}"
            );
        }
        assert!(ConnectorSecret::new("!~".into()).is_ok());
    }

    #[test]
    fn comparison_and_echo_detection_do_not_expose_the_value() {
        let a = ConnectorSecret::new("tokA".into()).unwrap();
        let same = ConnectorSecret::new("tokA".into()).unwrap();
        let other = ConnectorSecret::new("tokB".into()).unwrap();
        assert!(a.same_value(&same));
        assert!(!a.same_value(&other));
        assert!(a.appears_in(b"xx tokA yy"));
        assert!(a.appears_in(b"tokA"));
        assert!(!a.appears_in(b"tok"));
        assert!(!a.appears_in(b"tokB tokC"));
        assert!(!a.appears_in(b""));
    }

    #[test]
    fn file_names_follow_the_closed_rule() {
        for good in ["a", "0", "fake-auth-docs-token", "a.b_c-d", &"a".repeat(64)] {
            assert_eq!(SecretFileName::new(good).unwrap().as_str(), good);
        }
        for bad in [
            "",
            ".a",
            "-a",
            "_a",
            "A",
            "a/b",
            "../x",
            "a\\b",
            "a b",
            "a\0",
            "é",
            &"a".repeat(65),
        ] {
            assert!(SecretFileName::new(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn every_problem_has_one_fixed_sentence_without_text_from_the_system() {
        let problems = [
            CredentialProblem::NotFound,
            CredentialProblem::OutsideDirectory,
            CredentialProblem::NotRegularFile,
            CredentialProblem::PermissionsTooOpen,
            CredentialProblem::Empty,
            CredentialProblem::TooLarge,
            CredentialProblem::InvalidCharacters,
            CredentialProblem::Unreadable,
        ];
        let sentences: std::collections::BTreeSet<_> =
            problems.iter().map(|problem| problem.describe()).collect();
        assert_eq!(sentences.len(), problems.len());
    }

    /// Independently written samples of one secret (`tokenABCD1234`), made with
    /// other tools, not derived from `secret_forms`.
    #[test]
    fn hand_written_encodings_of_a_secret_are_found_in_a_field() {
        let secret = ConnectorSecret::new("tokenABCD1234".into()).unwrap();
        let samples = [
            // hex, upper and lower
            "746f6b656e4142434431323334",
            "746F6B656E4142434431323334",
            // delimited hex
            "74:6f:6b:65:6e:41:42:43:44:31:32:33:34",
            "74-6F-6B-65-6E-41-42-43-44-31-32-33-34",
            "74 6f 6b 65 6e 41 42 43 44 31 32 33 34",
            // base32, upper, lower, padded and not
            "ORXWWZLOIFBEGRBRGIZTI===",
            "ORXWWZLOIFBEGRBRGIZTI",
            "orxwwzloifbegrbrgizti===",
            "orxwwzloifbegrbrgizti",
            // base64 (and its URL-safe twin, identical here)
            "dG9rZW5BQkNEMTIzNA==",
            "dG9rZW5BQkNEMTIzNA",
            // percent, once, twice and three times
            "%74%6f%6b%65%6e%41%42%43%44%31%32%33%34",
            "%2574%256f%256b%2565%256e%2541%2542%2543%2544%2531%2532%2533%2534",
            "%252574%25256f%25256b%252565%25256e%252541%252542%252543%252544%252531%252532%252533%252534",
            // the secret itself inside a path or query
            "tokenABCD1234",
        ];
        for sample in samples {
            for field in [
                format!("/docs/{sample}"),
                format!("https://a.test/x?k={sample}&y=1"),
                format!("\"{sample}\""),
            ] {
                assert!(secret.appears_in_field(&field), "{field}");
            }
        }
        // Near misses and unrelated text are not reflections.
        for field in [
            "/docs/746f6b656e414243443132333",
            "/docs/746f6b656e41424344313233ZZ",
            "/docs/ORXWWZLOIFBEGRBRGIZT",
            "%2574%256f%256b",
            "https://a.test/docs/tokenABCD123",
            "https://a.test/docs/plain.md",
        ] {
            assert!(!secret.appears_in_field(field), "{field}");
        }
    }

    #[test]
    fn short_secrets_are_only_looked_for_verbatim_and_innocent_fields_pass() {
        for value in ["Z", "zq", "k9", "x"] {
            let secret = ConnectorSecret::new(value.into()).unwrap();
            // Only the plain value is a form: no one-character base64 or
            // two-character hex fragments.
            assert_eq!(secret_forms(value), vec![value.to_owned()], "{value}");
            for field in [
                "https://b.test/doc",
                "https://a.example/path/page.md?x=1",
                "\"v1\"",
                "https://a.test:8080/docs/70-61",
            ] {
                if !field.contains(value) {
                    assert!(!secret.appears_in_field(field), "{value} {field}");
                }
            }
            assert!(secret.appears_in_field(&format!("/docs/{value}")));
        }
        // A mid-length secret keeps its complete encodings but not tiny
        // alignment fragments.
        let forms = secret_forms("abcdef");
        assert!(forms.contains(&"616263646566".to_owned()));
        assert!(forms.iter().all(|form| form == "abcdef" || form.len() >= 8));
    }
}
