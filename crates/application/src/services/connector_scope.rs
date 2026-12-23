// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Per-topic connector scopes (epic 11, tickets 11.4, 11.7 and 11.9): the
//! CLI-only commands that allow and withdraw one scope of a configured
//! connection for a topic (a web origin with a path prefix, a Git repository
//! with a path prefix, or a Slack channel), and the member-readable list of
//! the active scopes.
//!
//! Trust boundary: only a sharing administrator who is also a member of the
//! topic may grant or revoke (`Denied` for a non-administrator and for a
//! principal that is not a person, `NotFound` for a non-member and a missing
//! topic). Order of a command: person check, input validation against the
//! operator's connection configuration, request digest, command guard and the
//! one member snapshot, administrator check, idempotent replay, scope stream
//! read (every active scope body is read back and verified), domain decision,
//! one atomic commit. The administrator check comes before the replay lookup,
//! so a receipt is never served to someone who may no longer write.
//!
//! The commit expects the workspace policy stream and the topic's scope stream
//! at the versions that were read, so a designation revoked or a scope granted
//! in between is a `Conflict` with nothing written. The scope stream is not the
//! topic stream: neither command moves the topic version.
//!
//! The scope body is a content record (AD-4); the event carries its reference
//! and SHA-256. A stored body that is missing, does not parse or does not match
//! its digest makes every read and command `Unavailable`; nothing is skipped.

use super::sharing_policy::load_policy;
use super::topic_command::{length_prefixed, member_snapshot, topic_command_key};
use super::workbench::{content, WorkbenchError};
use crate::connectors_config::{Connection, ConnectorsConfig};
use crate::ports::connector::PermittedWebScopes;
use crate::sharing_policy::workspace_policy_stream_id;
use crate::{
    AccessReadPort, AccessService, ActorKind, ClockPort, CommitBatch, CommitPort, ConnectorKind,
    ContentDigest, ContentRef, ContentStorePort, DomainEvent, EventHeader, ExpectedStreamVersion,
    IdPort, IdempotencyRecord, LedgerReaderPort, PortError, Principal, RecordedDomainEvent,
    TopicSnapshotGuard, Uuid, WorkbenchReadPort,
};
use ideapot_domain::connector::{
    connector_scope_stream_id, decide_grant, decide_revoke, ChannelScope, ChannelScopeError,
    ConnectorScopeEvent, ConnectorScopeState, GitScope, GitScopeError, GrantConnectorScope,
    GrantDecision, RevokeConnectorScope, ScopeRefusal, WebScope, WebScopeError,
    MAX_PATH_PREFIX_CHARS,
};
use ideapot_domain::source::SourceBoundary;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::connector::{ConnectorScopeWire, ConnectorScopesWire};

const SERVICE: &str = "connector_scope";
const GRANT: &str = "GrantConnectorScope";
const REVOKE: &str = "RevokeConnectorScope";

const GRANT_DIGEST_TAG: &[u8] = b"connector-scope-grant-v1";
const REVOKE_DIGEST_TAG: &[u8] = b"connector-scope-revoke-v1";

/// The receipt byte of each outcome.
const RECEIPT_GRANTED: u8 = 0;
const RECEIPT_ALREADY_GRANTED: u8 = 1;
const RECEIPT_REVOKED: u8 = 2;

pub const SCOPE_CHOOSE_CONNECTION: &str = "Choose a configured connection.";
pub const SCOPE_ENTER_ORIGIN: &str = "Enter an origin such as https://docs.example.com.";
pub const SCOPE_ORIGIN_NOT_ALLOWED: &str = "This origin is not allowed for the connection.";
pub const SCOPE_PREFIX_NOT_ABSOLUTE: &str = "Enter a path prefix that starts with /.";
pub const SCOPE_PREFIX_CHARACTERS: &str =
    "The path prefix cannot contain %, ?, #, \\, spaces or control characters.";
pub const SCOPE_PREFIX_SEGMENTS: &str = "The path prefix cannot contain . or .. segments or //.";
pub const SCOPE_PREFIX_TOO_LONG: &str = "The path prefix is too long (512 characters at most).";
pub const SCOPE_ENTER_REPOSITORY: &str = "Enter a repository such as owner/name.";
pub const SCOPE_REPOSITORY_NOT_ALLOWED: &str = "This repository is not allowed for the connection.";
pub const SCOPE_GIT_NEEDS_REPOSITORY: &str = "A Git connection needs --repository, not --origin.";
pub const SCOPE_WEB_NEEDS_ORIGIN: &str = "A web connection needs --origin, not --repository.";
pub const SCOPE_GIT_PREFIX_CHARACTERS: &str =
    "The path prefix cannot contain %, ?, #, \\, :, spaces or control characters.";
pub const SCOPE_LIMIT_REACHED: &str =
    "This topic already has 64 connector scopes. Revoke one first.";
pub const SCOPE_NONE_ACTIVE: &str = "No active connector scope matches.";
pub const SCOPE_ENTER_CHANNEL: &str = "Enter a Slack channel ID such as C0123ABCD.";
pub const SCOPE_DIRECT_NOT_ALLOWED: &str = "Direct messages cannot be allowed.";
pub const SCOPE_CHANNEL_NO_PREFIX: &str = "A channel scope takes no path prefix.";
pub const SCOPE_WEB_NOT_CHANNEL: &str = "A web connection needs --origin, not --channel.";
pub const SCOPE_GIT_NOT_CHANNEL: &str = "A Git connection needs --repository, not --channel.";
pub const SCOPE_SLACK_NEEDS_CHANNEL: &str =
    "A Slack connection needs --channel, not --origin or --repository.";
/// What the scope list says for a channel grant: whether a channel is public
/// is observed when it is read, so no boundary is configured to show.
pub const SCOPE_CHANNEL_BOUNDARY: &str = "Public or private channel";

// The sentence above says 64 and 512; keep them in step with the domain.
const _: () = assert!(ideapot_domain::connector::MAX_ACTIVE_SCOPES == 64);
const _: () = assert!(MAX_PATH_PREFIX_CHARS == 512);

/// Why a scope command or read failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectorScopeError {
    /// A non-member, a missing topic or an unreadable principal id.
    NotFound,
    /// Not a sharing administrator, or not a person.
    Denied,
    /// A prior command id with another request, or state that moved during
    /// the command.
    Conflict,
    /// Storage failed, or a stored scope is corrupt.
    Unavailable,
    /// The input is refused with one of the fixed sentences.
    Invalid(String),
}

impl core::fmt::Display for ConnectorScopeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotFound => f.write_str("not found"),
            Self::Denied => f.write_str("request denied"),
            Self::Conflict => f.write_str("command conflicts with prior state"),
            Self::Unavailable => f.write_str("connector scopes unavailable"),
            Self::Invalid(sentence) => f.write_str(sentence),
        }
    }
}

impl std::error::Error for ConnectorScopeError {}

impl From<PortError> for ConnectorScopeError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::Conflict => Self::Conflict,
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Unavailable(_) => Self::Unavailable,
        }
    }
}

impl From<WorkbenchError> for ConnectorScopeError {
    fn from(error: WorkbenchError) -> Self {
        match error {
            WorkbenchError::NotFound => Self::NotFound,
            WorkbenchError::Conflict => Self::Conflict,
            WorkbenchError::Unavailable => Self::Unavailable,
            WorkbenchError::Invalid(code) => Self::Invalid(ideapot_wire::refusal_token(code)),
        }
    }
}

impl ConnectorScopeError {
    /// The closed value the shared command telemetry labels it with.
    fn telemetry(&self) -> WorkbenchError {
        match self {
            Self::NotFound | Self::Denied => WorkbenchError::NotFound,
            Self::Conflict => WorkbenchError::Conflict,
            Self::Unavailable => WorkbenchError::Unavailable,
            Self::Invalid(_) => {
                WorkbenchError::Invalid(ideapot_wire::MessageCodeWire::InvalidRequest)
            }
        }
    }
}

/// What a successful command did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorScopeOutcome {
    /// One `ConnectorScopeGranted` was recorded.
    Granted,
    /// The same scope was already active; nothing was recorded.
    AlreadyGranted,
    /// One `ConnectorScopeRevoked` was recorded.
    Revoked,
}

impl ConnectorScopeOutcome {
    fn byte(self) -> u8 {
        match self {
            Self::Granted => RECEIPT_GRANTED,
            Self::AlreadyGranted => RECEIPT_ALREADY_GRANTED,
            Self::Revoked => RECEIPT_REVOKED,
        }
    }

    fn from_receipt(bytes: &[u8]) -> Result<Self, ConnectorScopeError> {
        match bytes {
            [RECEIPT_GRANTED] => Ok(Self::Granted),
            [RECEIPT_ALREADY_GRANTED] => Ok(Self::AlreadyGranted),
            [RECEIPT_REVOKED] => Ok(Self::Revoked),
            _ => Err(ConnectorScopeError::Unavailable),
        }
    }
}

/// The ports a scope command reads and commits through.
#[derive(Clone, Copy)]
pub struct ConnectorScopeCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ledger: &'a dyn LedgerReaderPort,
    pub content: &'a dyn ContentStorePort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// What a scope names inside its connection: a web origin, a Git repository
/// or a Slack channel id, as a person typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeTarget {
    Origin(String),
    Repository(String),
    Channel(String),
}

/// One scope to allow or withdraw. `path_prefix` `None` means `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorScopeRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub connection: String,
    pub target: ScopeTarget,
    pub path_prefix: Option<String>,
}

/// A request resolved against the configuration: its normalized, valid scope.
enum ResolvedScope {
    Web(WebScope),
    Git(GitScope),
    Channel(ChannelScope),
}

impl ResolvedScope {
    fn kind(&self) -> ConnectorKind {
        match self {
            Self::Web(_) => ConnectorKind::Web,
            Self::Git(_) => ConnectorKind::Git,
            Self::Channel(_) => ConnectorKind::Slack,
        }
    }

    fn to_body(&self) -> String {
        match self {
            Self::Web(scope) => scope.to_body(),
            Self::Git(scope) => scope.to_body(),
            Self::Channel(scope) => scope.to_body(),
        }
    }

    fn digest(&self) -> ContentDigest {
        match self {
            Self::Web(scope) => scope.digest(),
            Self::Git(scope) => scope.digest(),
            Self::Channel(scope) => scope.digest(),
        }
    }
}

fn invalid(sentence: &str) -> ConnectorScopeError {
    ConnectorScopeError::Invalid(sentence.into())
}

/// The scope a request names, checked against the operator's configuration:
/// the connection exists and the origin is one of its allowed origins. The
/// CLI runs this before it opens a backend.
pub fn check_connector_scope_request(
    config: &ConnectorsConfig,
    request: &ConnectorScopeRequest,
) -> Result<(), ConnectorScopeError> {
    resolve(config, request).map(|_| ())
}

fn resolve(
    config: &ConnectorsConfig,
    request: &ConnectorScopeRequest,
) -> Result<ResolvedScope, ConnectorScopeError> {
    let connection = config
        .connection(&request.connection)
        .ok_or_else(|| invalid(SCOPE_CHOOSE_CONNECTION))?;
    match (connection, &request.target) {
        (Connection::Web(connection), ScopeTarget::Origin(origin)) => {
            // The origin goes through the configuration's own parser first
            // (IDN hosts become punycode), so any origin the configuration
            // accepts can be granted; the domain scope then only sees the
            // canonical text.
            let origin = crate::connectors_config::normalize_origin(origin)
                .ok_or_else(|| invalid(SCOPE_ENTER_ORIGIN))?;
            let scope =
                WebScope::new(&origin, request.path_prefix.as_deref()).map_err(|problem| {
                    match problem {
                        WebScopeError::Origin => invalid(SCOPE_ENTER_ORIGIN),
                        WebScopeError::PrefixNotAbsolute => invalid(SCOPE_PREFIX_NOT_ABSOLUTE),
                        WebScopeError::PrefixTooLong => invalid(SCOPE_PREFIX_TOO_LONG),
                        WebScopeError::PrefixCharacters => invalid(SCOPE_PREFIX_CHARACTERS),
                        WebScopeError::PrefixSegments => invalid(SCOPE_PREFIX_SEGMENTS),
                        WebScopeError::Body => ConnectorScopeError::Unavailable,
                    }
                })?;
            if !connection
                .origin_texts()
                .iter()
                .any(|allowed| allowed == scope.origin())
            {
                return Err(invalid(SCOPE_ORIGIN_NOT_ALLOWED));
            }
            Ok(ResolvedScope::Web(scope))
        }
        (Connection::Git(connection), ScopeTarget::Repository(repository)) => {
            let scope =
                GitScope::new(repository, request.path_prefix.as_deref()).map_err(|problem| {
                    match problem {
                        GitScopeError::Repository => invalid(SCOPE_ENTER_REPOSITORY),
                        GitScopeError::PrefixNotAbsolute => invalid(SCOPE_PREFIX_NOT_ABSOLUTE),
                        GitScopeError::PrefixTooLong => invalid(SCOPE_PREFIX_TOO_LONG),
                        GitScopeError::PrefixCharacters => invalid(SCOPE_GIT_PREFIX_CHARACTERS),
                        GitScopeError::PrefixSegments => invalid(SCOPE_PREFIX_SEGMENTS),
                        GitScopeError::Body => ConnectorScopeError::Unavailable,
                    }
                })?;
            if !connection.allows_repository(scope.repository()) {
                return Err(invalid(SCOPE_REPOSITORY_NOT_ALLOWED));
            }
            Ok(ResolvedScope::Git(scope))
        }
        (Connection::Slack(_), ScopeTarget::Channel(channel)) => {
            let scope = ChannelScope::new(channel).map_err(|problem| match problem {
                ChannelScopeError::Channel => invalid(SCOPE_ENTER_CHANNEL),
                ChannelScopeError::DirectConversation => invalid(SCOPE_DIRECT_NOT_ALLOWED),
                ChannelScopeError::Body => ConnectorScopeError::Unavailable,
            })?;
            if request.path_prefix.is_some() {
                return Err(invalid(SCOPE_CHANNEL_NO_PREFIX));
            }
            Ok(ResolvedScope::Channel(scope))
        }
        (Connection::Git(_), ScopeTarget::Origin(_)) => Err(invalid(SCOPE_GIT_NEEDS_REPOSITORY)),
        (Connection::Web(_), ScopeTarget::Repository(_)) => Err(invalid(SCOPE_WEB_NEEDS_ORIGIN)),
        (Connection::Web(_), ScopeTarget::Channel(_)) => Err(invalid(SCOPE_WEB_NOT_CHANNEL)),
        (Connection::Git(_), ScopeTarget::Channel(_)) => Err(invalid(SCOPE_GIT_NOT_CHANNEL)),
        (Connection::Slack(_), ScopeTarget::Origin(_) | ScopeTarget::Repository(_)) => {
            Err(invalid(SCOPE_SLACK_NEEDS_CHANNEL))
        }
    }
}

/// The person behind a scope command or read.
fn person(principal: &Principal) -> Result<Uuid, ConnectorScopeError> {
    if principal.actor.kind != ActorKind::Human {
        return Err(ConnectorScopeError::Denied);
    }
    principal
        .actor
        .id
        .parse()
        .map_err(|_| ConnectorScopeError::NotFound)
}

/// The digest of a scope command. A Git repository takes the origin's place
/// as `git:{repository}` and a channel as `slack:{channel}` (with an empty
/// prefix); no origin starts with either, so the kinds never collide.
fn request_digest(tag: &[u8], topic_id: Uuid, connection: &str, scope: &ResolvedScope) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(tag);
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, connection);
    match scope {
        ResolvedScope::Web(scope) => {
            length_prefixed(&mut hasher, scope.origin());
            length_prefixed(&mut hasher, scope.path_prefix());
        }
        ResolvedScope::Git(scope) => {
            length_prefixed(&mut hasher, &format!("git:{}", scope.repository()));
            length_prefixed(&mut hasher, scope.path_prefix());
        }
        ResolvedScope::Channel(scope) => {
            length_prefixed(&mut hasher, &format!("slack:{}", scope.channel()));
            length_prefixed(&mut hasher, "");
        }
    }
    hasher.finalize().into()
}

/// The scope of one active grant, by kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActiveScope {
    Web(WebScope),
    Git(GitScope),
    Channel(ChannelScope),
}

/// A topic's scope stream folded, with every active body verified.
pub(crate) struct LoadedScopes {
    pub(crate) state: ConnectorScopeState,
    /// Events in the stream: the version a commit expects.
    pub(crate) version: u64,
    /// Active grants in the order they were granted, each with its scope.
    pub(crate) active: Vec<(Uuid, String, ActiveScope)>,
}

impl LoadedScopes {
    /// The active grants as a fetch is judged against them.
    pub(crate) fn permitted(&self) -> PermittedWebScopes {
        let mut permitted = PermittedWebScopes::none();
        for (grant_id, connection, scope) in &self.active {
            if let ActiveScope::Web(scope) = scope {
                permitted.insert(connection, *grant_id, scope.clone());
            }
        }
        permitted
    }
}

pub(crate) async fn load_scopes(
    ledger: &dyn LedgerReaderPort,
    content: &dyn ContentStorePort,
    topic_id: Uuid,
) -> Result<LoadedScopes, ConnectorScopeError> {
    let events = ledger
        .load_events(connector_scope_stream_id(topic_id))
        .await?;
    let version = u64::try_from(events.len()).map_err(|_| ConnectorScopeError::Unavailable)?;
    let mut state = ConnectorScopeState::new(topic_id);
    let mut granted = Vec::new();
    for recorded in &events {
        let DomainEvent::ConnectorScope(event) = &recorded.event else {
            return Err(ConnectorScopeError::Unavailable);
        };
        state
            .apply(event)
            .map_err(|_| ConnectorScopeError::Unavailable)?;
        if let ConnectorScopeEvent::ConnectorScopeGranted(event) = event {
            granted.push(event.grant_id);
        }
    }
    let mut active = Vec::with_capacity(state.active_count());
    for grant_id in granted {
        let Some(grant) = state.grant(grant_id) else {
            continue;
        };
        let body = content
            .get(&grant.scope)
            .await?
            .ok_or(ConnectorScopeError::Unavailable)?;
        if ContentDigest::of(body.as_bytes()) != grant.scope_sha256 {
            return Err(ConnectorScopeError::Unavailable);
        }
        let scope = match grant.kind {
            ConnectorKind::Web => ActiveScope::Web(
                WebScope::parse_body(&body).map_err(|_| ConnectorScopeError::Unavailable)?,
            ),
            ConnectorKind::Git => ActiveScope::Git(
                GitScope::parse_body(&body).map_err(|_| ConnectorScopeError::Unavailable)?,
            ),
            ConnectorKind::Slack => ActiveScope::Channel(
                ChannelScope::parse_body(&body).map_err(|_| ConnectorScopeError::Unavailable)?,
            ),
        };
        active.push((grant_id, grant.connection.clone(), scope));
    }
    Ok(LoadedScopes {
        state,
        version,
        active,
    })
}

#[derive(Clone, Copy)]
enum Change {
    Grant,
    Revoke,
}

/// Allows a scope of a configured connection for a topic. CLI only; see the
/// module documentation for the order of checks.
pub async fn grant_connector_scope(
    ports: &ConnectorScopeCommandPorts<'_>,
    config: &ConnectorsConfig,
    principal: &Principal,
    request: ConnectorScopeRequest,
) -> Result<ConnectorScopeOutcome, ConnectorScopeError> {
    change(ports, config, principal, request, Change::Grant).await
}

/// Withdraws the active grant of a scope. CLI only.
pub async fn revoke_connector_scope(
    ports: &ConnectorScopeCommandPorts<'_>,
    config: &ConnectorsConfig,
    principal: &Principal,
    request: ConnectorScopeRequest,
) -> Result<ConnectorScopeOutcome, ConnectorScopeError> {
    change(ports, config, principal, request, Change::Revoke).await
}

async fn change(
    ports: &ConnectorScopeCommandPorts<'_>,
    config: &ConnectorsConfig,
    principal: &Principal,
    request: ConnectorScopeRequest,
    kind: Change,
) -> Result<ConnectorScopeOutcome, ConnectorScopeError> {
    let command_type = match kind {
        Change::Grant => GRANT,
        Change::Revoke => REVOKE,
    };
    let topic_id = request.topic_id;
    // The telemetry wrapper speaks the workbench's error type; the caller
    // gets the real error back.
    let mut failure = None;
    let result = super::observe::command(SERVICE, command_type, topic_id, async {
        change_inner(ports, config, principal, request, kind)
            .await
            .map_err(|error| {
                let label = error.telemetry();
                failure = Some(error);
                label
            })
    })
    .await;
    result.map_err(|_| failure.unwrap_or(ConnectorScopeError::Unavailable))
}

async fn change_inner(
    ports: &ConnectorScopeCommandPorts<'_>,
    config: &ConnectorsConfig,
    principal: &Principal,
    request: ConnectorScopeRequest,
    kind: Change,
) -> Result<(ConnectorScopeOutcome, bool), ConnectorScopeError> {
    let actor = person(principal)?;
    let scope = resolve(config, &request)?;
    let topic_id = request.topic_id;
    let (command_type, tag) = match kind {
        Change::Grant => (GRANT, GRANT_DIGEST_TAG),
        Change::Revoke => (REVOKE, REVOKE_DIGEST_TAG),
    };
    let digest = request_digest(tag, topic_id, &request.connection, &scope);
    let key = topic_command_key(actor, command_type, topic_id, request.command_id);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, actor).await?;

    let workspace_stream = workspace_policy_stream_id();
    let (policy, policy_version) = load_policy(ports.ledger, workspace_stream)
        .await
        .map_err(|_| ConnectorScopeError::Unavailable)?;
    if !policy.admins.contains(&actor) {
        return Err(ConnectorScopeError::Denied);
    }
    // Authorized above: a receipt is served only to a current administrator
    // who is a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            ConnectorScopeOutcome::from_receipt(&stored.result_bytes)?,
            true,
        ));
    }

    let loaded = load_scopes(ports.ledger, ports.content, topic_id).await?;
    let scope_stream = connector_scope_stream_id(topic_id);
    let scope_sha256 = scope.digest();
    let mut writes = Vec::new();
    let (event, outcome) = match kind {
        Change::Grant => {
            let reference: ContentRef = content(&mut writes, ports.ids, scope.to_body());
            let decision = decide_grant(
                &loaded.state,
                GrantConnectorScope {
                    topic_id,
                    grant_id: ports.ids.next_uuid(),
                    connection: request.connection,
                    kind: scope.kind(),
                    scope: reference,
                    scope_sha256,
                    granted_by: actor,
                },
            )
            .map_err(refusal)?;
            match decision {
                GrantDecision::Granted(event) => (Some(event), ConnectorScopeOutcome::Granted),
                GrantDecision::AlreadyGranted { .. } => {
                    writes.clear();
                    (None, ConnectorScopeOutcome::AlreadyGranted)
                }
            }
        }
        Change::Revoke => {
            let event = decide_revoke(
                &loaded.state,
                RevokeConnectorScope {
                    topic_id,
                    connection: request.connection,
                    scope_sha256,
                    revoked_by: actor,
                },
            )
            .map_err(refusal)?;
            (Some(event), ConnectorScopeOutcome::Revoked)
        }
    };
    let command_id = request.command_id;
    let events = event
        .map(|event| {
            let event = DomainEvent::ConnectorScope(event);
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: ports.ids.next_event_id(),
                    causation_id: command_id,
                    correlation_id: command_id,
                    actor: principal.actor.clone(),
                    recorded_at: ports.clock.now_micros(),
                    stream_id: scope_stream,
                    payload: crate::canonicalize(&event),
                },
                event,
            }
        })
        .into_iter()
        .collect();
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: workspace_stream,
                    version: policy_version,
                },
                ExpectedStreamVersion {
                    stream_id: scope_stream,
                    version: loaded.version,
                },
            ],
            topic_guard: Some(TopicSnapshotGuard::for_topic(
                topic_id,
                snapshot.access.authorization_position,
            )),
            events,
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: vec![outcome.byte()],
            },
        })
        .await?;
    Ok((outcome, false))
}

fn refusal(refusal: ScopeRefusal) -> ConnectorScopeError {
    match refusal {
        ScopeRefusal::LimitReached => invalid(SCOPE_LIMIT_REACHED),
        ScopeRefusal::NoActiveScope => invalid(SCOPE_NONE_ACTIVE),
        ScopeRefusal::GrantIdReused => ConnectorScopeError::Conflict,
        ScopeRefusal::WrongTopic => ConnectorScopeError::Unavailable,
    }
}

/// The active connector scopes of a topic, for its members only (a
/// non-member and a missing topic are the same `not found`). No grant id,
/// administrator or digest is in the answer.
pub async fn read_connector_scopes(
    ledger: &dyn LedgerReaderPort,
    access: &dyn AccessReadPort,
    content: &dyn ContentStorePort,
    config: &ConnectorsConfig,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<ConnectorScopesWire, ConnectorScopeError> {
    let viewer = person(principal)?;
    authorize(access, viewer, topic_id).await?;
    let loaded = load_scopes(ledger, content, topic_id).await?;
    // A viewer removed while the bodies were read gets nothing.
    authorize(access, viewer, topic_id).await?;
    let scopes = loaded
        .active
        .iter()
        .map(|(_, connection, scope)| {
            // A grant stays tied to the kind it was made for: a connection
            // that is now of another kind or gone reads as not configured.
            let (source, boundary) = match (config.connection(connection), scope) {
                (Some(Connection::Web(configured)), ActiveScope::Web(_)) => (
                    configured.label.clone(),
                    configured.boundary.describe().to_owned(),
                ),
                (Some(Connection::Git(configured)), ActiveScope::Git(_)) => (
                    configured.label.clone(),
                    SourceBoundary::ConnectionInternal.describe().to_owned(),
                ),
                (Some(Connection::Slack(configured)), ActiveScope::Channel(_)) => {
                    (configured.label.clone(), SCOPE_CHANNEL_BOUNDARY.to_owned())
                }
                _ => (connection.clone(), "Not configured".to_owned()),
            };
            let allowed = match scope {
                ActiveScope::Web(scope) => format!("{}{}", scope.origin(), scope.path_prefix()),
                ActiveScope::Git(scope) => {
                    format!("{}:{}", scope.repository(), scope.path_prefix())
                }
                ActiveScope::Channel(scope) => format!("Channel {}", scope.channel()),
            };
            ConnectorScopeWire {
                source,
                boundary,
                allowed,
            }
        })
        .collect();
    Ok(ConnectorScopesWire { scopes })
}

async fn authorize(
    access: &dyn AccessReadPort,
    viewer: Uuid,
    topic_id: Uuid,
) -> Result<(), ConnectorScopeError> {
    let snapshot = access
        .topic_access_snapshot(topic_id)
        .await?
        .ok_or(ConnectorScopeError::NotFound)?;
    if AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot).allowed {
        Ok(())
    } else {
        Err(ConnectorScopeError::NotFound)
    }
}
