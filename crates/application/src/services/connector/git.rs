// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Git documents (epic 11): the allowed sources, a no-write preview of one
//! document read at the commit a reference names, the command that registers
//! it as a registrant-only material, and the Git half of Import again.
//!
//! The order of `register_git_document` is the web registration's with the
//! Git target in place of an address: person check, input validation that
//! needs no port, idempotency key and digest, command guard and one member
//! snapshot (`not found` for a non-member or a missing topic), idempotent
//! replay (served only after that authorization, with no read), then the
//! target decision (the connection, its repository list, the path syntax and
//! the topic's Git grants read at one scope-stream version: every reason is
//! the one fixed refusal, before any request), format by extension, admission,
//! credential, the read, expectation (the commit the reference resolves to now
//! and the text's SHA-256 must both be what the member previewed), domain
//! decision and one atomic commit that expects the topic and scope streams at
//! the versions read. The material records the permitting grant.
//!
//! No repository, path, reference, status, header or body is logged, put in a
//! span or put in an error sentence; a refusal and a failure are closed
//! values with fixed sentences.
use super::digest::{git_register_digest, GitExpectation};
use super::normalize::normalize_text;
use super::{
    authorize, commit_registration, credentialed, receipt, revise_imported, scopes,
    unconfirmed_import, ConnectorPorts, ImportContext, Judged, Read, Registration, SERVICE,
};
use crate::connectors_config::{GitConnection, GitRepository};
use crate::input_budget::{input_budget, GitBudget};
use crate::ports::connector::{
    ConnectorFetchPort, ConnectorSecret, GitAt, GitDocument, GitFetchOutcome, GitFetchRequest,
    GitTrackOutcome, GitTrackRequest, PermittedGitScopes,
};
use crate::services::observe;
use crate::services::topic_command::{member_snapshot, person, raw_line, topic_command_key};
use crate::services::workbench::{content, domain_error, WorkbenchError};
use crate::{
    git_format_for_path, git_location_body, git_path_is_valid, parse_git_location, ConnectorIssue,
    ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, ContentRef, DomainEvent,
    GitObjectId, GitPin, GitReference, GitSource, OnlineFormat, Principal, ReviewedAtSource,
    SourceBoundary, Uuid,
};
use async_trait::async_trait;
use ideapot_domain::connector::connector_scope_stream_id;
use ideapot_wire::connector::{
    git_ref_name_is_valid, online_refetch_failed, GitDocumentPreviewRequestWire,
    GitDocumentPreviewWire, GitDocumentRegisterWire, GitExpectationWire, GitRefKindWire,
    GitRepositoryWire, GitSourceWire, GitSourcesWire, ImportOnlineMaterialAgainWire,
    OnlineMaterialReceiptWire, GIT_CHOOSE_REPOSITORY, GIT_CHOOSE_SOURCE, GIT_MAX_PATH_CHARS,
    GIT_NOT_ALLOWED, GIT_NOT_HUMAN, GIT_PATH_CONTROL, GIT_PATH_EMPTY, GIT_PATH_TOO_LONG,
    GIT_PREVIEW_FIRST, GIT_REF_COMMIT_INVALID, GIT_REF_CONTROL, GIT_REF_EMPTY,
    GIT_REF_NAME_INVALID, ONLINE_CHANGED, ONLINE_IMPORT_AGAIN_REASON, ONLINE_NOW_FETCHABLE,
    ONLINE_TITLE_CONTROL, ONLINE_TITLE_EMPTY, ONLINE_TITLE_MAX_CHARS, ONLINE_TITLE_TOO_LONG,
};

const SOURCES: &str = "GitSources";
const PREVIEW: &str = "PreviewGitDocument";
const REGISTER: &str = "RegisterGitDocument";

fn invalid(sentence: &str) -> WorkbenchError {
    WorkbenchError::Invalid(sentence.into())
}

/// The one refusal of a connection, repository or path outside what the
/// operator and the topic allow, whether or not the target exists.
fn not_allowed() -> WorkbenchError {
    invalid(GIT_NOT_ALLOWED)
}

impl Judged for GitFetchOutcome {
    fn denied(&self) -> bool {
        matches!(self, Self::Failed(ConnectorIssue::AccessDenied))
    }

    fn failed(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

/// The reference a member named, validated.
enum Requested {
    Branch(String),
    Tag(String),
    Commit(GitObjectId),
}

impl Requested {
    /// Control characters are judged before trimming, then emptiness, then
    /// the kind's own syntax; a commit is the full id only.
    fn parse(kind: GitRefKindWire, raw: &str) -> Result<Self, WorkbenchError> {
        if ideapot_wire::client_text_has_controls(raw, false) {
            return Err(invalid(GIT_REF_CONTROL));
        }
        let text = raw.trim();
        if text.is_empty() {
            return Err(invalid(GIT_REF_EMPTY));
        }
        let name = |text: &str| {
            git_ref_name_is_valid(text)
                .then(|| text.to_owned())
                .ok_or_else(|| invalid(GIT_REF_NAME_INVALID))
        };
        match kind {
            GitRefKindWire::Branch => name(text).map(Self::Branch),
            GitRefKindWire::Tag => name(text).map(Self::Tag),
            GitRefKindWire::Commit => GitObjectId::parse(text)
                .map(Self::Commit)
                .ok_or_else(|| invalid(GIT_REF_COMMIT_INVALID)),
        }
    }

    /// A reference read back from storage: a name that no longer satisfies
    /// the syntax is a corrupt record.
    fn stored(reference: &GitReference, branch: Option<String>) -> Option<Self> {
        match (reference, branch) {
            (GitReference::Branch(_), Some(name)) => {
                git_ref_name_is_valid(&name).then_some(Self::Branch(name))
            }
            (GitReference::Tag(_), Some(name)) => {
                git_ref_name_is_valid(&name).then_some(Self::Tag(name))
            }
            (GitReference::Commit(commit), _) => Some(Self::Commit(commit.clone())),
            _ => None,
        }
    }

    fn at(&self) -> GitAt<'_> {
        match self {
            Self::Branch(name) => GitAt::Branch(name),
            Self::Tag(name) => GitAt::Tag(name),
            Self::Commit(commit) => GitAt::Commit(commit),
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Branch(name) | Self::Tag(name) => name,
            Self::Commit(commit) => commit.as_str(),
        }
    }

    fn kind(&self) -> GitRefKindWire {
        match self {
            Self::Branch(_) => GitRefKindWire::Branch,
            Self::Tag(_) => GitRefKindWire::Tag,
            Self::Commit(_) => GitRefKindWire::Commit,
        }
    }

    /// The kind byte of the request digest.
    fn digest_kind(&self) -> u8 {
        match self {
            Self::Branch(_) => 0x00,
            Self::Tag(_) => 0x01,
            Self::Commit(_) => 0x02,
        }
    }

    /// Only a branch is tracked for later versions.
    fn tracked(&self) -> bool {
        matches!(self, Self::Branch(_))
    }
}

/// An allowed target: a configured Git connection, one of its repositories
/// and a path inside an active grant.
struct Target<'a> {
    connection: &'a GitConnection,
    repository: &'a GitRepository,
    path: &'a str,
    /// The grant that permits the path.
    grant: Uuid,
}

/// The target decision, for an authorized member only. An unknown connection
/// id (or a web one), a repository outside the connection's list, a path
/// that breaks the syntax and a path outside every active grant are the same
/// refusal.
fn resolve<'a>(
    fetch: &'a dyn ConnectorFetchPort,
    permitted: &PermittedGitScopes,
    connection: &str,
    repository: &str,
    path: &'a str,
) -> Result<Target<'a>, WorkbenchError> {
    let connection = fetch.config().git(connection).ok_or_else(not_allowed)?;
    let repository = connection
        .repositories
        .iter()
        .find(|allowed| allowed.as_str() == repository)
        .ok_or_else(not_allowed)?;
    if !git_path_is_valid(path) {
        return Err(not_allowed());
    }
    let grant = permitted
        .grant_for(&connection.id, repository.as_str(), path)
        .ok_or_else(not_allowed)?;
    Ok(Target {
        connection,
        repository,
        path,
        grant,
    })
}

/// A document read and normalized.
pub(super) struct GitFetched {
    pub(super) text: String,
    pub(super) sha256: ContentDigest,
    pub(super) format: OnlineFormat,
    pub(super) size_bytes: u64,
    pub(super) chars: u64,
    pub(super) commit: GitObjectId,
    pub(super) blob: GitObjectId,
    pub(super) committed_at_micros: i64,
}

/// Why a document is not available right now.
enum GitAttempt {
    Fetched(GitFetched),
    Failed(ConnectorIssue),
}

struct GitRead<'a> {
    fetch: &'a dyn ConnectorFetchPort,
    target: &'a Target<'a>,
    requested: &'a Requested,
    permitted: &'a PermittedGitScopes,
    budget: &'a GitBudget,
}

#[async_trait]
impl Read for GitRead<'_> {
    type Outcome = GitFetchOutcome;

    async fn read(
        &self,
        credential: Option<&ConnectorSecret>,
        forbidden: &[&ConnectorSecret],
        timeout_ms: u64,
    ) -> GitFetchOutcome {
        // The member's own target must not carry a credential in any form: a
        // policy refusal before any request, so it is never echoed or recorded.
        let own = [
            self.target.repository.as_str(),
            self.target.path,
            self.requested.text(),
        ];
        if forbidden
            .iter()
            .any(|secret| own.iter().any(|field| secret.appears_in_field(field)))
        {
            return GitFetchOutcome::Refused;
        }
        let budget = GitBudget {
            timeout_ms,
            ..self.budget.clone()
        };
        let outcome = self
            .fetch
            .fetch_git(GitFetchRequest {
                connection: self.target.connection,
                repository: self.target.repository,
                path: self.target.path,
                at: self.requested.at(),
                budget: &budget,
                credential,
                forbidden,
                permitted: self.permitted,
            })
            .await;
        match outcome {
            GitFetchOutcome::Fetched(document)
                if forbidden.iter().any(|secret| {
                    secret.appears_in(&document.bytes)
                        || secret.appears_in_field(document.commit.as_str())
                        || secret.appears_in_field(document.blob.as_str())
                }) =>
            {
                GitFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
            }
            outcome => outcome,
        }
    }
}

/// One read inside the Git budget, then normalization. The format is the
/// path extension's, decided before any admission, credential or request. A
/// refusal is an error and never a [`GitAttempt`]; a failure is a
/// recordable reason.
async fn read_document(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    target: &Target<'_>,
    requested: &Requested,
    permitted: &PermittedGitScopes,
) -> Result<GitAttempt, WorkbenchError> {
    let Some(format) = git_format_for_path(target.path) else {
        return Ok(GitAttempt::Failed(ConnectorIssue::UnsupportedFormat));
    };
    let budget = &input_budget().git;
    let read = GitRead {
        fetch: ports.fetch,
        target,
        requested,
        permitted,
        budget,
    };
    let outcome = credentialed(
        ports,
        member,
        &target.connection.id,
        &target.connection.auth,
        budget.timeout_ms,
        &read,
    )
    .await?;
    match outcome {
        GitFetchOutcome::Refused => Err(not_allowed()),
        GitFetchOutcome::Failed(issue) => Ok(GitAttempt::Failed(issue)),
        GitFetchOutcome::Fetched(document) => Ok(normalized(document, format, budget)),
    }
}

/// A document read, normalized; a text the budget or the format refuses is a
/// recordable failure.
fn normalized(document: GitDocument, format: OnlineFormat, budget: &GitBudget) -> GitAttempt {
    match normalize_text(&document.bytes, budget.max_chars) {
        Ok(text) => {
            let chars = text.chars().count() as u64;
            let size_bytes = document.bytes.len() as u64;
            let sha256 = ContentDigest::of(text.as_bytes());
            GitAttempt::Fetched(GitFetched {
                text,
                sha256,
                format,
                size_bytes,
                chars,
                commit: document.commit,
                blob: document.blob,
                committed_at_micros: document.committed_at_micros,
            })
        }
        Err(issue) => GitAttempt::Failed(issue),
    }
}

impl Judged for GitTrackOutcome {
    fn denied(&self) -> bool {
        matches!(self, Self::Failed(ConnectorIssue::AccessDenied))
    }

    fn failed(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

struct GitTrackRead<'a> {
    fetch: &'a dyn ConnectorFetchPort,
    target: &'a Target<'a>,
    branch: &'a str,
    reviewed: &'a GitObjectId,
    permitted: &'a PermittedGitScopes,
    budget: &'a GitBudget,
}

#[async_trait]
impl Read for GitTrackRead<'_> {
    type Outcome = GitTrackOutcome;

    async fn read(
        &self,
        credential: Option<&ConnectorSecret>,
        forbidden: &[&ConnectorSecret],
        timeout_ms: u64,
    ) -> GitTrackOutcome {
        // The stored target must not carry a credential in any form: a policy
        // refusal before any request, so it is never echoed or recorded.
        let own = [
            self.target.repository.as_str(),
            self.target.path,
            self.branch,
            self.reviewed.as_str(),
        ];
        if forbidden
            .iter()
            .any(|secret| own.iter().any(|field| secret.appears_in_field(field)))
        {
            return GitTrackOutcome::Refused;
        }
        let budget = GitBudget {
            timeout_ms,
            ..self.budget.clone()
        };
        let outcome = self
            .fetch
            .track_git(GitTrackRequest {
                connection: self.target.connection,
                repository: self.target.repository,
                path: self.target.path,
                branch: self.branch,
                reviewed: self.reviewed,
                budget: &budget,
                credential,
                permitted: self.permitted,
                forbidden,
            })
            .await;
        match outcome {
            GitTrackOutcome::Tracked(tracked)
                if forbidden.iter().any(|secret| {
                    secret.appears_in(&tracked.latest.bytes)
                        || secret.appears_in_field(tracked.latest.commit.as_str())
                        || secret.appears_in_field(tracked.latest.blob.as_str())
                        || secret.appears_in_field(tracked.head.as_str())
                }) =>
            {
                GitTrackOutcome::Failed(ConnectorIssue::InvalidResponse)
            }
            outcome => outcome,
        }
    }
}

/// What a refresh of a tracked Git document found.
pub(super) enum Tracking {
    /// The connection is no longer in the operator's configuration.
    NotConfigured,
    Failed(ConnectorIssue),
    Found(Box<Tracked>),
}

/// The latest document of the tracked path and the reviewed commit's state.
pub(super) struct Tracked {
    pub(super) document: GitFetched,
    /// Whether the reviewed commit is still on the branch, as the host said.
    pub(super) reviewed: ReviewedAtSource,
    /// The grant that permits the path now.
    pub(super) grant: Uuid,
}

/// One tracking read of the branch a Git document was registered on, against
/// the commit the topic reviewed. `location` is the stored original location.
/// A stored record that does not parse is `Unavailable`; the target is judged
/// against the Git grants and the operator's list like any Git read.
pub(super) async fn track(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    current: &ConnectorSource,
    location: &str,
    permitted: &PermittedGitScopes,
) -> Result<Tracking, WorkbenchError> {
    let (repository, path) = parse_git_location(location).ok_or(WorkbenchError::Unavailable)?;
    let git = current.git.as_ref().ok_or(WorkbenchError::Unavailable)?;
    let GitReference::Branch(name) = &git.reference else {
        return Err(WorkbenchError::Unavailable);
    };
    let branch = ports
        .content
        .get(name)
        .await?
        .filter(|name| git_ref_name_is_valid(name))
        .ok_or(WorkbenchError::Unavailable)?;
    let reviewed = &git.pin.as_ref().ok_or(WorkbenchError::Unavailable)?.commit;
    if ports.fetch.config().git(&current.connection).is_none() {
        return Ok(Tracking::NotConfigured);
    }
    let target = resolve(
        ports.fetch,
        permitted,
        &current.connection,
        repository,
        path,
    )?;
    let Some(format) = git_format_for_path(path) else {
        return Ok(Tracking::Failed(ConnectorIssue::UnsupportedFormat));
    };
    let budget = &input_budget().git;
    let read = GitTrackRead {
        fetch: ports.fetch,
        target: &target,
        branch: &branch,
        reviewed,
        permitted,
        budget,
    };
    let outcome = credentialed(
        ports,
        member,
        &target.connection.id,
        &target.connection.auth,
        budget.timeout_ms,
        &read,
    )
    .await?;
    match outcome {
        GitTrackOutcome::Refused => Err(not_allowed()),
        GitTrackOutcome::Failed(issue) => Ok(Tracking::Failed(issue)),
        GitTrackOutcome::Tracked(tracked) => Ok(match normalized(tracked.latest, format, budget) {
            GitAttempt::Fetched(document) => Tracking::Found(Box::new(Tracked {
                document,
                reviewed: tracked.reviewed,
                grant: target.grant,
            })),
            GitAttempt::Failed(issue) => Tracking::Failed(issue),
        }),
    }
}

/// The connection, repository and path fields every Git command starts with,
/// as far as the browser can judge them without the operator's configuration.
fn chosen<'a>(
    connection: &str,
    repository: &str,
    path: &'a str,
) -> Result<&'a str, WorkbenchError> {
    if connection.is_empty() {
        return Err(invalid(GIT_CHOOSE_SOURCE));
    }
    if repository.trim().is_empty() {
        return Err(invalid(GIT_CHOOSE_REPOSITORY));
    }
    raw_line(
        path,
        GIT_MAX_PATH_CHARS,
        [GIT_PATH_EMPTY, GIT_PATH_CONTROL, GIT_PATH_TOO_LONG],
    )
}

/// The Git connections a member of the topic may read from: only those with
/// at least one repository the connection's configuration lists and an active
/// Git grant of this topic names, each repository with the path prefixes the
/// grants allow. A non-member and a missing topic are the same `not found`.
pub async fn git_sources(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<GitSourcesWire, WorkbenchError> {
    observe::command(SERVICE, SOURCES, topic_id, async {
        let principal_id = person(principal, GIT_NOT_HUMAN)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        // A member removed while the bodies were read gets nothing.
        authorize(ports, principal_id, topic_id).await?;
        let permitted = PermittedGitScopes::from_loaded(&loaded);
        let sources = ports
            .fetch
            .config()
            .git_connections()
            .filter_map(|connection| {
                let repositories: Vec<GitRepositoryWire> = connection
                    .repositories
                    .iter()
                    .filter_map(|repository| {
                        let allowed_prefixes: Vec<String> = permitted
                            .grants(&connection.id)
                            .iter()
                            .filter(|(_, scope)| scope.repository() == repository.as_str())
                            .map(|(_, scope)| scope.path_prefix().to_owned())
                            .collect();
                        (!allowed_prefixes.is_empty()).then(|| GitRepositoryWire {
                            repository: repository.as_str().to_owned(),
                            allowed_prefixes,
                        })
                    })
                    .collect();
                (!repositories.is_empty()).then(|| GitSourceWire {
                    connection: connection.id.clone(),
                    label: connection.label.clone(),
                    repositories,
                })
            })
            .collect();
        Ok((GitSourcesWire { sources }, false))
    })
    .await
}

/// Reads and shows what registering would store. Writes nothing and records
/// nothing; a failed read is an `unconfirmed` preview, never an empty
/// document.
pub async fn preview_git_document(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: GitDocumentPreviewRequestWire,
) -> Result<GitDocumentPreviewWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(SERVICE, PREVIEW, topic_id, async {
        let principal_id = person(principal, GIT_NOT_HUMAN)?;
        let path = chosen(&request.connection, &request.repository, &request.path)?;
        let requested = Requested::parse(request.ref_kind, &request.reference)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        let permitted = PermittedGitScopes::from_loaded(&loaded);
        let target = resolve(
            ports.fetch,
            &permitted,
            &request.connection,
            &request.repository,
            path,
        )?;
        let attempted = read_document(ports, principal_id, &target, &requested, &permitted).await?;
        // A scope granted or revoked meanwhile is judged again: what was read
        // is dropped unless it is still inside the grants.
        let moved = ports
            .ledger
            .load_events_from(connector_scope_stream_id(topic_id), loaded.version)
            .await?;
        if !moved.is_empty() {
            let now = PermittedGitScopes::from_loaded(&scopes(ports, topic_id).await?);
            if now
                .grant_for(&target.connection.id, target.repository.as_str(), path)
                .is_none()
            {
                return Err(not_allowed());
            }
        }
        // Last: a member removed during the read or the reload must not
        // receive what it read (nothing of it, read or unconfirmed).
        authorize(ports, principal_id, topic_id).await?;
        let collected_at_micros = ports.clock.now_micros();
        let source = target.connection.label.clone();
        let boundary: String = SourceBoundary::ConnectionInternal.describe().into();
        let preview = match attempted {
            GitAttempt::Fetched(document) => GitDocumentPreviewWire::Fetched {
                repository: target.repository.as_str().to_owned(),
                path: path.to_owned(),
                ref_kind: requested.kind(),
                reference: requested.text().to_owned(),
                tracked: requested.tracked(),
                commit: document.commit.as_str().to_owned(),
                committed_at_micros: document.committed_at_micros,
                blob: document.blob.as_str().to_owned(),
                source,
                boundary,
                collected_at_micros,
                sha256: document.sha256.to_string(),
                format: document.format.describe().into(),
                size_bytes: document.size_bytes,
                chars: document.chars,
                body: document.text,
            },
            GitAttempt::Failed(issue) => GitDocumentPreviewWire::Unconfirmed {
                repository: target.repository.as_str().to_owned(),
                path: path.to_owned(),
                ref_kind: requested.kind(),
                reference: requested.text().to_owned(),
                source,
                boundary,
                collected_at_micros,
                reason: issue.describe().into(),
            },
        };
        Ok((preview, false))
    })
    .await
}

/// Registers the previewed document, or an unconfirmed material when the
/// read still fails and the member asked for that.
pub async fn register_git_document(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: GitDocumentRegisterWire,
) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        REGISTER,
        topic_id,
        register_inner(ports, principal, request),
    )
    .await
}

async fn register_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: GitDocumentRegisterWire,
) -> Result<(OnlineMaterialReceiptWire, bool), WorkbenchError> {
    let principal_id = person(principal, GIT_NOT_HUMAN)?;
    let path = chosen(&request.connection, &request.repository, &request.path)?;
    let requested = Requested::parse(request.ref_kind, &request.reference)?;
    let title = raw_line(
        &request.title,
        ONLINE_TITLE_MAX_CHARS,
        [
            ONLINE_TITLE_EMPTY,
            ONLINE_TITLE_CONTROL,
            ONLINE_TITLE_TOO_LONG,
        ],
    )?;
    let expectation = match &request.expectation {
        GitExpectationWire::Fetched { sha256, commit } => {
            match (ContentDigest::parse(sha256), GitObjectId::parse(commit)) {
                (Ok(sha256), Some(commit)) => GitExpectation::Fetched { sha256, commit },
                _ => return Err(invalid(GIT_PREVIEW_FIRST)),
            }
        }
        GitExpectationWire::Unconfirmed => GitExpectation::Unconfirmed,
    };
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, REGISTER, topic_id, request.command_id);
    let digest = git_register_digest(
        topic_id,
        [&request.connection, &request.repository, path],
        (requested.digest_kind(), requested.text()),
        title,
        &expectation,
    );
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    // The scope decision: after replay, before admission, credentials and
    // any request. The commit expects the scope stream at this version, so a
    // grant or revocation in between is a `Conflict` with nothing written.
    let loaded = scopes(ports, topic_id).await?;
    let permitted = PermittedGitScopes::from_loaded(&loaded);
    let target = resolve(
        ports.fetch,
        &permitted,
        &request.connection,
        &request.repository,
        path,
    )?;
    let attempted = read_document(ports, principal_id, &target, &requested, &permitted).await?;
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(6);
    let title = content(&mut writes, ports.ids, title.to_owned());
    let (body, revision, version, format, body_sha256, issue, pin) = match (expectation, attempted)
    {
        (GitExpectation::Fetched { sha256, commit }, GitAttempt::Fetched(document)) => {
            // The reference may now resolve to another commit even when the
            // document is the same: what was reviewed is the pinned commit.
            if document.sha256 != sha256 || document.commit != commit {
                return Err(invalid(ONLINE_CHANGED));
            }
            let revision = content(&mut writes, ports.ids, document.commit.as_str().to_owned());
            let pin = GitPin {
                commit: document.commit,
                blob: document.blob,
                committed_at_micros: document.committed_at_micros,
            };
            (
                content(&mut writes, ports.ids, document.text),
                Some(revision),
                Some(ConnectorVersion::GitCommit),
                Some(document.format),
                Some(document.sha256),
                None,
                Some(pin),
            )
        }
        (GitExpectation::Fetched { .. }, GitAttempt::Failed(issue)) => {
            return Err(invalid(&online_refetch_failed(issue.describe())));
        }
        (GitExpectation::Unconfirmed, GitAttempt::Fetched(_)) => {
            return Err(invalid(ONLINE_NOW_FETCHABLE));
        }
        (GitExpectation::Unconfirmed, GitAttempt::Failed(issue)) => (
            content(&mut writes, ports.ids, String::new()),
            None,
            None,
            None,
            None,
            Some(issue),
            None,
        ),
    };
    let reference = match &requested {
        Requested::Branch(name) => {
            GitReference::Branch(content(&mut writes, ports.ids, name.clone()))
        }
        Requested::Tag(name) => GitReference::Tag(content(&mut writes, ports.ids, name.clone())),
        Requested::Commit(commit) => GitReference::Commit(commit.clone()),
    };
    let original_location = content(
        &mut writes,
        ports.ids,
        git_location_body(target.repository.as_str(), target.path),
    );
    let provider = content(&mut writes, ports.ids, target.connection.label.clone());
    let material_id = ports.ids.next_uuid();
    let event = ideapot_domain::source::decide(
        &ideapot_domain::source::MaterialState::default(),
        ideapot_domain::source::RegisterMaterial {
            material_id,
            topic_id,
            title,
            body,
            original_location: Some(original_location),
            source_revision: revision,
            authored_at_micros: None,
            audience: crate::MaterialAudience::Registrant,
            registered_by: principal_id,
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Git,
                connection: target.connection.id.clone(),
                provider,
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros,
                version,
                format,
                body_sha256,
                issue,
                revision: None,
                grant: Some(target.grant),
                git: Some(GitSource { reference, pin }),
                conversation: None,
            }),
        },
    )
    .map_err(domain_error)?;
    let receipt = commit_registration(
        ports,
        Registration {
            principal,
            key,
            digest,
            topic_id,
            topic_version: snapshot.access.facts.version,
            scope_version: loaded.version,
            material_id,
            event: DomainEvent::MaterialRegistered(event),
            writes,
        },
    )
    .await?;
    Ok((receipt, false))
}

/// The Git half of Import again, after the material's own refusals: the
/// stored location is parsed (a record that does not parse is `Unavailable`),
/// judged against the Git grants and the operator's list, then read again at
/// the stored reference (a branch at its head now). Only a successful read
/// changes anything: a new version with an issue-free Git source that keeps
/// the reference's stored content.
pub(super) async fn import_again(
    context: ImportContext<'_, '_>,
    location: Option<&ContentRef>,
    current: &ConnectorSource,
    permitted: &PermittedGitScopes,
) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
    let ports = context.ports;
    let text = match location {
        Some(location) => ports.content.get(location).await?,
        None => None,
    }
    .ok_or(WorkbenchError::Unavailable)?;
    let (repository, path) = parse_git_location(&text).ok_or(WorkbenchError::Unavailable)?;
    let git = current.git.as_ref().ok_or(WorkbenchError::Unavailable)?;
    let name = match &git.reference {
        GitReference::Branch(name) | GitReference::Tag(name) => Some(
            ports
                .content
                .get(name)
                .await?
                .ok_or(WorkbenchError::Unavailable)?,
        ),
        GitReference::Commit(_) => None,
    };
    let requested = Requested::stored(&git.reference, name).ok_or(WorkbenchError::Unavailable)?;
    if ports.fetch.config().git(&current.connection).is_none() {
        return Ok(unconfirmed_import(ConnectorIssue::ConnectionNotConfigured));
    }
    let target = resolve(
        ports.fetch,
        permitted,
        &current.connection,
        repository,
        path,
    )?;
    let fetched =
        match read_document(ports, context.principal_id, &target, &requested, permitted).await? {
            GitAttempt::Failed(issue) => return Ok(unconfirmed_import(issue)),
            GitAttempt::Fetched(fetched) => fetched,
        };
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(4);
    let body = content(&mut writes, ports.ids, fetched.text);
    let marker = content(&mut writes, ports.ids, fetched.commit.as_str().to_owned());
    let reason = content(
        &mut writes,
        ports.ids,
        ONLINE_IMPORT_AGAIN_REASON.to_owned(),
    );
    let provider = content(&mut writes, ports.ids, target.connection.label.clone());
    let connector = ConnectorSource {
        kind: ConnectorKind::Git,
        connection: target.connection.id.clone(),
        provider,
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros,
        version: Some(ConnectorVersion::GitCommit),
        format: Some(fetched.format),
        body_sha256: Some(fetched.sha256),
        issue: None,
        revision: Some(marker),
        grant: Some(target.grant),
        git: Some(GitSource {
            reference: git.reference.clone(),
            pin: Some(GitPin {
                commit: fetched.commit,
                blob: fetched.blob,
                committed_at_micros: fetched.committed_at_micros,
            }),
        }),
        conversation: None,
    };
    revise_imported(context, writes, body, reason, connector).await
}
