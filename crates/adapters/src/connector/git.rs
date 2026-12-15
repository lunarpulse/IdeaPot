// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded Git fetcher behind `ConnectorFetchPort::fetch_git`.
//!
//! Two GitHub-REST-shaped reads per document: `commits/{ref}` resolves the
//! requested branch, tag or commit to one commit id, then
//! `contents/{path}?ref={id}` reads the file at exactly that commit, so the
//! two answers cannot disagree when a branch moves in between. Both run in
//! one `git.timeout_ms` deadline, body reads included.
//!
//! Tracking a branch (`track`) is up to four reads in one such deadline, all
//! pinned to immutable commit ids so a branch that moves in between cannot
//! mix answers: the branch head, the latest commit reachable from it that
//! changed the path (`commits?sha={head}&path={path}&per_page=1`), that
//! commit's document (read exactly as above), and the `compare` status of the
//! reviewed commit against the head. Only the compare `status` is ever read;
//! its file and commit lists, messages and authors are not deserialized.
//! That last read answers "gone" where the others answer "not found": a
//! 404 or 422 or a status saying the reviewed commit is not an ancestor
//! means it is gone from the branch. Any other failure, an unknown status,
//! a malformed answer or a time-out fails the whole read like every other
//! one, so an unsettled state is never taken for a settled one.
//!
//! The client is the web fetcher's guarded one (guard resolver, no proxy, no
//! compression) and follows no redirect at all: a 3xx is an invalid response
//! and its `Location` is never read. Every URL segment (repository, ref name,
//! path) is percent-encoded by the URL builder.
//!
//! A file is accepted only if the answer is what was asked for: a JSON object
//! (an array is a directory), `type` `file`, the requested path byte for byte
//! (a host that follows a symbolic link answers with the target's path), a
//! size within budget, base64 content of exactly that size, and the git blob
//! id of the decoded bytes equal to the reported one. Everything else is a
//! closed [`ConnectorIssue`] before any body is decoded or kept.
//!
//! A `bearer` connection's secret arrives with the request, is sent as a
//! sensitive `Authorization` header to the connection's API only, never over
//! `http` unless the connection allows it, and a 2xx that carries it back in
//! a header or body is an invalid response kept nowhere.
//!
//! Failures are closed values: no status, header, address or body text leaves
//! this module, and nothing here logs.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use ideapot_application::connectors_config::{
    ApiBase, ConnectorsConfig, GitConnection, NetworkPolicy,
};
use ideapot_application::input_budget::GitBudget;
use ideapot_application::{
    git_path_is_valid, ConnectorIssue, ConnectorSecret, GitAt, GitDocument, GitFetchOutcome,
    GitFetchRequest, GitObjectId, GitTrackOutcome, GitTrackRequest, GitTracked, ReviewedAtSource,
};
use ideapot_wire::connector::git_ref_name_is_valid;
use reqwest::header::{HeaderMap, AUTHORIZATION, CONTENT_ENCODING};
use reqwest::{Client, StatusCode, Url};
use serde::de::IgnoredAny;
use serde::Deserialize;
use sha2::Digest;

use super::auth;
use super::web::{build_client, malformed_head, refused_by_guard, Guard, NameLookup, SystemLookup};

/// What the host sends in a file's place when the file lives in Git LFS.
const LFS_HEADER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";
/// A pointer is a few short lines; anything longer is a real document.
const LFS_POINTER_MAX_BYTES: usize = 1024;
/// JSON around the base64 content: names, urls and the commit's own fields.
const ENVELOPE_ALLOWANCE: u64 = 64 * 1024;

/// Why a read stopped before it produced a document.
enum Stop {
    Refused,
    Failed(ConnectorIssue),
}

impl From<ConnectorIssue> for Stop {
    fn from(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

/// Reads Git documents for the configured Git connections.
pub struct GitFetcher {
    config: ConnectorsConfig,
    clients: BTreeMap<String, Client>,
}

impl GitFetcher {
    /// One guarded client per configured Git connection.
    pub fn new(config: ConnectorsConfig) -> Result<Self, String> {
        Self::build(config, Arc::new(SystemLookup), Guard::operational)
    }

    fn build(
        config: ConnectorsConfig,
        names: Arc<dyn NameLookup>,
        guard: impl Fn(NetworkPolicy) -> Guard,
    ) -> Result<Self, String> {
        let mut clients = BTreeMap::new();
        for connection in config.git_connections() {
            let guard = guard(connection.network);
            clients.insert(
                connection.id.clone(),
                build_client(guard, names.clone(), "application/vnd.github+json")?,
            );
        }
        Ok(Self { config, clients })
    }

    /// Reads one document. A request that is not inside the operator's
    /// configuration and the topic's grants is refused before any request.
    pub async fn fetch(&self, request: GitFetchRequest<'_>) -> GitFetchOutcome {
        let Some(client) = self.clients.get(&request.connection.id) else {
            return GitFetchOutcome::Refused;
        };
        // The connection must be the configured one: a look-alike value is
        // refused, never trusted.
        if self.config.git(&request.connection.id) != Some(request.connection) {
            return GitFetchOutcome::Refused;
        }
        let repository = request.repository.as_str();
        if let GitAt::Branch(name) | GitAt::Tag(name) = request.at {
            if !git_ref_name_is_valid(name) {
                return GitFetchOutcome::Refused;
            }
        }
        if !request.connection.allows_repository(repository)
            || !git_path_is_valid(request.path)
            || !request
                .permitted
                .permits(&request.connection.id, repository, request.path)
        {
            return GitFetchOutcome::Refused;
        }
        let limit = Duration::from_millis(request.budget.timeout_ms);
        let read = tokio::time::timeout(limit, run(client, request)).await;
        match read {
            Ok(Ok(document)) => GitFetchOutcome::Fetched(document),
            Ok(Err(Stop::Refused)) => GitFetchOutcome::Refused,
            Ok(Err(Stop::Failed(issue))) => GitFetchOutcome::Failed(issue),
            Err(_) => GitFetchOutcome::Failed(ConnectorIssue::TimedOut),
        }
    }

    /// Reads a tracked branch: its head, the latest commit that changed the
    /// path with that commit's document, and whether the reviewed commit is
    /// still part of the branch. A request that is not inside the operator's
    /// configuration and the topic's grants is refused before any request.
    pub async fn track(&self, request: GitTrackRequest<'_>) -> GitTrackOutcome {
        let Some(client) = self.clients.get(&request.connection.id) else {
            return GitTrackOutcome::Refused;
        };
        if self.config.git(&request.connection.id) != Some(request.connection) {
            return GitTrackOutcome::Refused;
        }
        let repository = request.repository.as_str();
        if !git_ref_name_is_valid(request.branch)
            || !request.connection.allows_repository(repository)
            || !git_path_is_valid(request.path)
            || !request
                .permitted
                .permits(&request.connection.id, repository, request.path)
        {
            return GitTrackOutcome::Refused;
        }
        let deadline =
            tokio::time::Instant::now() + Duration::from_millis(request.budget.timeout_ms);
        let session = Session::new(
            client,
            request.connection,
            request.credential,
            request.forbidden,
            request.budget,
        );
        let found = tokio::time::timeout_at(deadline, read_latest(&session, &request)).await;
        let (head, latest) = match found {
            Ok(Ok(found)) => found,
            Ok(Err(Stop::Refused)) => return GitTrackOutcome::Refused,
            Ok(Err(Stop::Failed(issue))) => return GitTrackOutcome::Failed(issue),
            Err(_) => return GitTrackOutcome::Failed(ConnectorIssue::TimedOut),
        };
        let reviewed = if *request.reviewed == head {
            ReviewedAtSource::Reachable
        } else {
            let status = reviewed_status(&session, &request, &head);
            match tokio::time::timeout_at(deadline, status).await {
                Ok(Ok(status)) => status,
                Ok(Err(Stop::Refused)) => return GitTrackOutcome::Refused,
                Ok(Err(Stop::Failed(issue))) => return GitTrackOutcome::Failed(issue),
                // An unsettled state must not pass for a settled one: the
                // document alone is never reported.
                Err(_) => return GitTrackOutcome::Failed(ConnectorIssue::TimedOut),
            }
        };
        GitTrackOutcome::Tracked(GitTracked {
            head,
            latest,
            reviewed,
        })
    }
}

/// One connection's way of asking: the client plus what every response is
/// judged against.
struct Session<'a> {
    client: &'a Client,
    connection: &'a GitConnection,
    credential: Option<&'a ConnectorSecret>,
    /// Every credential the fetch has read: none may come back in any
    /// response header or body.
    forbidden: &'a [&'a ConnectorSecret],
    /// The most response bytes read.
    limit: u64,
}

impl<'a> Session<'a> {
    fn new(
        client: &'a Client,
        connection: &'a GitConnection,
        credential: Option<&'a ConnectorSecret>,
        forbidden: &'a [&'a ConnectorSecret],
        budget: &GitBudget,
    ) -> Self {
        Self {
            client,
            connection,
            credential,
            forbidden,
            limit: budget
                .max_bytes
                .saturating_mul(2)
                .saturating_add(ENVELOPE_ALLOWANCE),
        }
    }
}

async fn run(client: &Client, request: GitFetchRequest<'_>) -> Result<GitDocument, Stop> {
    let GitFetchRequest {
        connection,
        repository,
        path,
        at,
        budget,
        credential,
        forbidden,
        ..
    } = request;
    let session = Session::new(client, connection, credential, forbidden, budget);

    let commit_url = match at {
        GitAt::Branch(name) => {
            reference_url(&connection.api_base, repository.as_str(), "heads", name)
        }
        GitAt::Tag(name) => reference_url(&connection.api_base, repository.as_str(), "tags", name),
        GitAt::Commit(id) => endpoint(
            &connection.api_base,
            repository.as_str(),
            &["commits", id.as_str()],
        ),
    }
    .ok_or(Stop::Refused)?;
    let commit_body = session.get(commit_url, Endpoint::Commits).await?;
    let (commit, committed_at_micros) = resolve_commit(&commit_body, at)?;
    // The provider chose this id and it goes into the next address: one that
    // carries a credential is never sent.
    if session.carries_secret_field(commit.as_str()) {
        return Err(ConnectorIssue::InvalidResponse.into());
    }

    let mut contents_url = endpoint(&connection.api_base, repository.as_str(), &["contents"])
        .and_then(|url| with_path(url, path))
        .ok_or(Stop::Refused)?;
    contents_url
        .query_pairs_mut()
        .append_pair("ref", commit.as_str());
    let contents_body = session.get(contents_url, Endpoint::Contents).await?;
    let (blob, bytes) = read_file(&contents_body, path, budget, commit.as_str().len())?;
    if session.carries_secret(&bytes) {
        return Err(ConnectorIssue::InvalidResponse.into());
    }
    Ok(GitDocument {
        commit,
        blob,
        committed_at_micros,
        bytes,
    })
}

/// The branch head, the latest commit at or before it that changed the path,
/// and that commit's document.
async fn read_latest(
    session: &Session<'_>,
    request: &GitTrackRequest<'_>,
) -> Result<(GitObjectId, GitDocument), Stop> {
    let connection = request.connection;
    let repository = request.repository.as_str();
    let head_url = reference_url(&connection.api_base, repository, "heads", request.branch)
        .ok_or(Stop::Refused)?;
    let head_body = session.get(head_url, Endpoint::Commits).await?;
    let (head, _) = resolve_commit(&head_body, GitAt::Branch(request.branch))?;
    // Provider-chosen ids go into the next addresses: one that carries a
    // credential is never sent.
    if session.carries_secret_field(head.as_str()) {
        return Err(ConnectorIssue::InvalidResponse.into());
    }

    let mut history_url =
        endpoint(&connection.api_base, repository, &["commits"]).ok_or(Stop::Refused)?;
    history_url
        .query_pairs_mut()
        .append_pair("sha", head.as_str())
        .append_pair("path", request.path)
        .append_pair("per_page", "1");
    let history_body = session.get(history_url, Endpoint::Commits).await?;
    let (latest, committed_at_micros) = newest_commit(&history_body, head.as_str().len())?;
    if session.carries_secret_field(latest.as_str()) {
        return Err(ConnectorIssue::InvalidResponse.into());
    }

    let mut contents_url = endpoint(&connection.api_base, repository, &["contents"])
        .and_then(|url| with_path(url, request.path))
        .ok_or(Stop::Refused)?;
    contents_url
        .query_pairs_mut()
        .append_pair("ref", latest.as_str());
    let contents_body = session.get(contents_url, Endpoint::Contents).await?;
    let (blob, bytes) = read_file(
        &contents_body,
        request.path,
        request.budget,
        latest.as_str().len(),
    )?;
    if session.carries_secret(&bytes) {
        return Err(ConnectorIssue::InvalidResponse.into());
    }
    Ok((
        head,
        GitDocument {
            commit: latest,
            blob,
            committed_at_micros,
            bytes,
        },
    ))
}

/// Whether the reviewed commit is the head or one of its ancestors, from the
/// compare status alone. Only a 404 or 422 (the host does not know the commit)
/// and the statuses `behind` and `diverged` mean it is gone; any other
/// failure, a malformed answer or an undefined status fails the whole read,
/// so an unsettled state is never taken for a settled one.
async fn reviewed_status(
    session: &Session<'_>,
    request: &GitTrackRequest<'_>,
    head: &GitObjectId,
) -> Result<ReviewedAtSource, Stop> {
    let range = format!("{}...{}", request.reviewed.as_str(), head.as_str());
    let url = endpoint(
        &request.connection.api_base,
        request.repository.as_str(),
        &["compare", &range],
    )
    .ok_or(Stop::Refused)?;
    match session.get(url, Endpoint::Compare).await {
        Ok(body) => compare_status(&body).ok_or(ConnectorIssue::InvalidResponse.into()),
        // The head read succeeded in this pass, so the repository is
        // reachable and it is the reviewed commit the host does not know.
        Err(Stop::Failed(ConnectorIssue::NotFound)) => Ok(ReviewedAtSource::Unavailable),
        Err(stop) => Err(stop),
    }
}

/// `base...head` with the base being the reviewed commit: `ahead` and
/// `identical` mean it is an ancestor of the head, `behind` and `diverged`
/// that it is not. Nothing else of the answer is read.
fn compare_status(body: &[u8]) -> Option<ReviewedAtSource> {
    #[derive(Deserialize)]
    struct Compare {
        status: String,
    }
    let compare: Compare = serde_json::from_slice(body).ok()?;
    match compare.status.as_str() {
        "identical" | "ahead" => Some(ReviewedAtSource::Reachable),
        "behind" | "diverged" => Some(ReviewedAtSource::Unavailable),
        _ => None,
    }
}

/// `{api_base}/repos/{owner}/{name}/{segments…}` with every segment encoded;
/// `None` if the base cannot take path segments.
fn endpoint(base: &ApiBase, repository: &str, segments: &[&str]) -> Option<Url> {
    let mut url = Url::parse(base.as_str()).ok()?;
    {
        let mut parts = url.path_segments_mut().ok()?;
        parts.pop_if_empty().push("repos");
        parts.extend(repository.split('/'));
        parts.extend(segments);
    }
    Some(url)
}

/// `commits/{kind}/{name…}`: a name's own `/` separates segments (the host
/// reads `feature/x` as two), each encoded. An empty, `.` or `..` segment is
/// refused because the URL builder would drop or merge it.
fn reference_url(base: &ApiBase, repository: &str, kind: &str, name: &str) -> Option<Url> {
    if name.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return None;
    }
    let mut segments = vec!["commits", kind];
    segments.extend(name.split('/'));
    endpoint(base, repository, &segments)
}

/// Appends the file path's segments (already validated: none empty, `.` or
/// `..`).
fn with_path(mut url: Url, path: &str) -> Option<Url> {
    url.path_segments_mut().ok()?.extend(path.split('/'));
    Some(url)
}

impl Session<'_> {
    /// The credential in use and every earlier one.
    fn secrets(&self) -> impl Iterator<Item = &ConnectorSecret> {
        self.credential
            .into_iter()
            .chain(self.forbidden.iter().copied())
    }

    fn carries_secret(&self, bytes: &[u8]) -> bool {
        self.secrets().any(|secret| secret.appears_in(bytes))
    }

    fn carries_secret_field(&self, field: &str) -> bool {
        self.secrets().any(|secret| secret.appears_in_field(field))
    }

    /// The body of a 200 answer within the limit; `endpoint` says what a
    /// 404, 410 or 422 means.
    async fn get(&self, url: Url, endpoint: Endpoint) -> Result<Vec<u8>, Stop> {
        let plain_http = url.scheme() == "http";
        let mut builder = self.client.get(url);
        if let Some(secret) = self.credential {
            if plain_http && !self.connection.allow_http_credentials {
                return Err(Stop::Refused);
            }
            let header = auth::bearer(secret).ok_or(ConnectorIssue::CredentialsMissing)?;
            builder = builder.header(AUTHORIZATION, header);
        }
        let mut response = match builder.send().await {
            Ok(response) => response,
            Err(error) if refused_by_guard(&error) => return Err(Stop::Refused),
            Err(error) if error.is_timeout() => return Err(ConnectorIssue::TimedOut.into()),
            Err(error) if malformed_head(&error) => {
                return Err(ConnectorIssue::InvalidResponse.into())
            }
            Err(_) => return Err(ConnectorIssue::ProviderError.into()),
        };
        let status = response.status();
        if status != StatusCode::OK {
            return Err(status_issue(status, response.headers(), endpoint).into());
        }
        if encoded(response.headers()) {
            return Err(ConnectorIssue::InvalidResponse.into());
        }
        // Declared size first: nothing is read for an answer that announces
        // more than the budget allows.
        if response
            .content_length()
            .is_some_and(|length| length > self.limit)
        {
            return Err(ConnectorIssue::TooLarge.into());
        }
        let mut body: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if (body.len() as u64).saturating_add(chunk.len() as u64) > self.limit {
                        return Err(ConnectorIssue::TooLarge.into());
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(error) if error.is_timeout() => return Err(ConnectorIssue::TimedOut.into()),
                // The head arrived and the body broke: a truncated answer,
                // not an unreachable host.
                Err(_) => return Err(ConnectorIssue::InvalidResponse.into()),
            }
        }
        if self.carries_secret(&body)
            || self
                .secrets()
                .any(|secret| echoed_in(secret, response.headers()))
        {
            return Err(ConnectorIssue::InvalidResponse.into());
        }
        Ok(body)
    }
}

/// Whether any response header carries the secret in any of its forms.
fn echoed_in(secret: &ConnectorSecret, headers: &HeaderMap) -> bool {
    headers.values().any(|value| {
        secret.appears_in(value.as_bytes())
            || std::str::from_utf8(value.as_bytes()).is_ok_and(|text| secret.appears_in_field(text))
    })
}

/// Every `Content-Encoding` value must be `identity`: nothing is decoded.
fn encoded(headers: &HeaderMap) -> bool {
    headers.get_all(CONTENT_ENCODING).iter().any(|value| {
        value
            .to_str()
            .map_or(true, |text| !text.trim().eq_ignore_ascii_case("identity"))
    })
}

/// What a read asks, which decides what the "not there" statuses mean.
#[derive(Clone, Copy)]
enum Endpoint {
    Contents,
    /// A 422 is a ref that does not exist.
    Commits,
    /// Only a 404 or 422 is a commit the host does not know; a 410 is not an
    /// answer about the commit.
    Compare,
}

/// The 11.2 status table plus the two Git lines: a 403 that says the quota is
/// spent is a rate limit, and a 422 on a commits or compare read is a ref that
/// does not exist. The quota header only classifies; it is not kept.
fn status_issue(status: StatusCode, headers: &HeaderMap, endpoint: Endpoint) -> ConnectorIssue {
    match status {
        // The host moved the resource. Following it would leave the
        // connection's repository list.
        status if status.is_redirection() => ConnectorIssue::InvalidResponse,
        StatusCode::FORBIDDEN
            if headers
                .get("x-ratelimit-remaining")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.trim() == "0") =>
        {
            ConnectorIssue::RateLimited
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ConnectorIssue::AccessDenied,
        StatusCode::GONE if matches!(endpoint, Endpoint::Compare) => ConnectorIssue::ProviderError,
        StatusCode::NOT_FOUND | StatusCode::GONE => ConnectorIssue::NotFound,
        StatusCode::UNPROCESSABLE_ENTITY
            if matches!(endpoint, Endpoint::Commits | Endpoint::Compare) =>
        {
            ConnectorIssue::NotFound
        }
        StatusCode::TOO_MANY_REQUESTS => ConnectorIssue::RateLimited,
        // A 2xx that is not the answer (204, 206, ...) cannot be read.
        status if status.is_success() => ConnectorIssue::InvalidResponse,
        _ => ConnectorIssue::ProviderError,
    }
}

#[derive(Deserialize)]
struct CommitAnswer {
    sha: String,
    commit: CommitDetail,
}

#[derive(Deserialize)]
struct CommitDetail {
    committer: Committer,
}

#[derive(Deserialize)]
struct Committer {
    date: String,
}

/// The commit a ref resolved to and its committer time, in microseconds
/// since the epoch. A commit read must resolve to the requested id itself.
fn resolve_commit(body: &[u8], at: GitAt<'_>) -> Result<(GitObjectId, i64), Stop> {
    let invalid = || Stop::Failed(ConnectorIssue::InvalidResponse);
    let answer: CommitAnswer = serde_json::from_slice(body).map_err(|_| invalid())?;
    let (commit, committed_at) = commit_fields(&answer)?;
    if let GitAt::Commit(requested) = at {
        if *requested != commit {
            return Err(invalid());
        }
    }
    Ok((commit, committed_at))
}

/// The first commit of a path-history answer: the most recent one that
/// changed the path. An empty list means nothing at the head ever had that
/// path. Its id is of the object format the head has.
fn newest_commit(body: &[u8], id_len: usize) -> Result<(GitObjectId, i64), Stop> {
    let invalid = || Stop::Failed(ConnectorIssue::InvalidResponse);
    let answers: Vec<CommitAnswer> = serde_json::from_slice(body).map_err(|_| invalid())?;
    let first = answers.first().ok_or(ConnectorIssue::NotFound)?;
    let (commit, committed_at) = commit_fields(first)?;
    if commit.as_str().len() != id_len {
        return Err(invalid());
    }
    Ok((commit, committed_at))
}

fn commit_fields(answer: &CommitAnswer) -> Result<(GitObjectId, i64), Stop> {
    let invalid = || Stop::Failed(ConnectorIssue::InvalidResponse);
    let commit = GitObjectId::parse(&answer.sha)
        .filter(|id| id.as_str() == answer.sha)
        .ok_or_else(invalid)?;
    let committed_at = parse_rfc3339_micros(&answer.commit.committer.date)
        .filter(|micros| *micros > 0)
        .ok_or_else(invalid)?;
    Ok((commit, committed_at))
}

/// The file entry of a contents answer. Only `type` and `path` are required
/// before the entry is judged; the rest is read when they say it is a file.
#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    size: Option<u64>,
    sha: Option<String>,
    encoding: Option<String>,
    content: Option<String>,
}

/// The blob id and bytes of the requested file, or why the answer is not
/// that file.
fn read_file(
    body: &[u8],
    path: &str,
    budget: &GitBudget,
    id_len: usize,
) -> Result<(GitObjectId, Vec<u8>), Stop> {
    let invalid = || Stop::Failed(ConnectorIssue::InvalidResponse);
    // A directory is an array; no entry of it is read.
    if body.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'[') {
        serde_json::from_slice::<Vec<IgnoredAny>>(body).map_err(|_| invalid())?;
        return Err(ConnectorIssue::NotAFile.into());
    }
    let entry: Entry = serde_json::from_slice(body).map_err(|_| invalid())?;
    // A symbolic link, a submodule, or a host that followed a link and
    // answered with another path: whatever the answer carries is not the
    // requested file and is never decoded.
    if entry.kind != "file" || entry.path != path {
        return Err(ConnectorIssue::NotAFile.into());
    }
    let size = entry.size.ok_or_else(invalid)?;
    if size > budget.max_bytes {
        return Err(ConnectorIssue::TooLarge.into());
    }
    if entry.encoding.as_deref() != Some("base64") {
        return Err(invalid());
    }
    let reported = entry
        .sha
        .as_deref()
        .and_then(GitObjectId::parse)
        .filter(|id| Some(id.as_str()) == entry.sha.as_deref())
        // One object-id algorithm per pin: the blob's id is as long as the
        // commit's.
        .filter(|id| id.as_str().len() == id_len)
        .ok_or_else(invalid)?;
    let content = entry.content.ok_or_else(invalid)?;
    // The host wraps its base64 in newlines; nothing else is tolerated.
    let compact: Vec<u8> = content.bytes().filter(|byte| *byte != b'\n').collect();
    if compact.len() as u64 != size.div_ceil(3).saturating_mul(4) {
        return Err(invalid());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&compact)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 != size || blob_id(&bytes, id_len) != reported.as_str() {
        return Err(invalid());
    }
    if bytes.len() <= LFS_POINTER_MAX_BYTES && bytes.starts_with(LFS_HEADER) {
        return Err(ConnectorIssue::LfsPointer.into());
    }
    Ok((reported, bytes))
}

/// The git object id of a blob: the hash of `blob {len}\0` and the bytes,
/// SHA-256 for a 64-character id and SHA-1 otherwise.
fn blob_id(bytes: &[u8], id_len: usize) -> String {
    fn hash<D: Digest>(bytes: &[u8]) -> String {
        let mut digest = D::new();
        digest.update(format!("blob {}\0", bytes.len()).as_bytes());
        digest.update(bytes);
        hex::encode(digest.finalize())
    }
    if id_len == 64 {
        hash::<sha2::Sha256>(bytes)
    } else {
        hash::<sha1::Sha1>(bytes)
    }
}

/// Days from 1970-01-01 to a proleptic Gregorian date (Hinnant's civil
/// algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Microseconds since the epoch of a strict RFC 3339 timestamp,
/// `YYYY-MM-DDTHH:MM:SS[.fraction](Z|±HH:MM)` with upper-case `T` and `Z`; a
/// fraction is cut to microseconds. A field out of range (month 13, day 30
/// of February, hour 24, second 60, offset past 23:59) is `None`.
fn parse_rfc3339_micros(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = bytes.get(from..to)?;
        digits.iter().all(u8::is_ascii_digit).then(|| {
            digits
                .iter()
                .fold(0, |acc, d| acc * 10 + i64::from(d - b'0'))
        })
    };
    let separator = |at: usize, expected: u8| (bytes.get(at) == Some(&expected)).then_some(());
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    separator(4, b'-')?;
    separator(7, b'-')?;
    separator(10, b'T')?;
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    separator(13, b':')?;
    separator(16, b':')?;
    if year < 1
        || !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let mut at = 19;
    let mut fraction = 0i64;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return None;
        }
        let kept = &bytes[start..at.min(start + 6)];
        fraction = kept.iter().fold(0, |acc, d| acc * 10 + i64::from(d - b'0'));
        for _ in kept.len()..6 {
            fraction *= 10;
        }
    }
    let offset_seconds = match bytes.get(at)? {
        b'Z' if at + 1 == bytes.len() => 0,
        sign @ (b'+' | b'-') if at + 6 == bytes.len() => {
            let (offset_hour, offset_minute) = (number(at + 1, at + 3)?, number(at + 4, at + 6)?);
            separator(at + 3, b':')?;
            if offset_hour > 23 || offset_minute > 59 {
                return None;
            }
            let seconds = offset_hour * 3600 + offset_minute * 60;
            if *sign == b'+' {
                seconds
            } else {
                -seconds
            }
        }
        _ => return None,
    };
    let local = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    Some((local - offset_seconds) * 1_000_000 + fraction)
}

/// Fixture constructors for the adapter tests: names resolve through a
/// script instead of DNS and loopback is permitted so in-process listeners
/// can serve. Every other address still meets the connection's real policy.
#[cfg(feature = "connector-fake")]
impl GitFetcher {
    /// Every name resolves to loopback.
    pub fn for_loopback_fixture(config: ConnectorsConfig) -> Result<Self, String> {
        Self::with_fixture_resolver(config, |_| {
            Some(vec![std::net::IpAddr::from([127, 0, 0, 1])])
        })
    }

    /// Names resolve through `resolver` (`None` is an unresolvable name).
    pub fn with_fixture_resolver(
        config: ConnectorsConfig,
        resolver: impl Fn(&str) -> Option<Vec<std::net::IpAddr>> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::build(
            config,
            Arc::new(super::web::Script(resolver)),
            Guard::loopback_fixture,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_strict_and_exact() {
        for (text, micros) in [
            ("2026-11-01T09:00:00Z", Some(1_793_523_600_000_000)),
            ("1970-01-01T00:00:01Z", Some(1_000_000)),
            ("2024-02-29T23:59:59Z", Some(1_709_251_199_000_000)),
            ("2000-03-01T00:00:00Z", Some(951_868_800_000_000)),
            ("2026-12-15T10:30:00+09:00", Some(1_797_298_200_000_000)),
            ("2026-12-15T01:30:00.5-00:00", Some(1_797_298_200_500_000)),
            // A fraction is cut to microseconds, not rounded.
            ("1970-01-01T00:00:00.1234567Z", Some(123_456)),
            ("1970-01-01T00:00:00.000001Z", Some(1)),
            ("1970-01-01T00:00:00+23:59", Some(-86_340_000_000)),
        ] {
            assert_eq!(parse_rfc3339_micros(text), micros, "{text}");
        }
        for text in [
            "",
            "2026-11-01",
            "2026-11-01T09:00:00",
            "2026-11-01 09:00:00Z",
            "2026-11-01t09:00:00Z",
            "2026-11-01T09:00:00z",
            "2026-13-01T09:00:00Z",
            "2026-00-01T09:00:00Z",
            "2026-11-00T09:00:00Z",
            "2026-11-31T09:00:00Z",
            "2026-02-29T09:00:00Z",
            "1900-02-29T09:00:00Z",
            "0000-01-01T00:00:00Z",
            "2026-11-01T24:00:00Z",
            "2026-11-01T09:60:00Z",
            "2026-11-01T09:00:60Z",
            "2026-11-01T09:00:00.Z",
            "2026-11-01T09:00:00+0900",
            "2026-11-01T09:00:00+24:00",
            "2026-11-01T09:00:00+09:60",
            "2026-11-01T09:00:00Zjunk",
            "2026-11-01T09:00:00+09:00x",
            "+026-11-01T09:00:00Z",
            "2026-11-01T09:00:00.12a4Z",
            "２０２６-11-01T09:00:00Z",
        ] {
            assert_eq!(parse_rfc3339_micros(text), None, "{text}");
        }
        // A leap day exists in 2000 and 2024.
        assert!(parse_rfc3339_micros("2000-02-29T00:00:00Z").is_some());
        assert!(parse_rfc3339_micros("2024-02-29T00:00:00Z").is_some());
    }

    #[test]
    fn blob_ids_match_git() {
        // `git hash-object` of the empty blob and of `hello\n`.
        assert_eq!(blob_id(b"", 40), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(
            blob_id(b"hello\n", 40),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        // `git hash-object` in a SHA-256 repository.
        assert_eq!(
            blob_id(b"", 64),
            "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813"
        );
        assert_eq!(blob_id(b"hello\n", 64).len(), 64);
    }

    #[test]
    fn statuses_map_to_the_closed_vocabulary() {
        let none = HeaderMap::new();
        let mut spent = HeaderMap::new();
        spent.insert("x-ratelimit-remaining", "0".parse().unwrap());
        let mut left = HeaderMap::new();
        left.insert("x-ratelimit-remaining", "12".parse().unwrap());
        let code = |status: u16| StatusCode::from_u16(status).unwrap();
        use Endpoint::{Commits, Compare, Contents};
        for (status, headers, endpoint, issue) in [
            (301, &none, Commits, ConnectorIssue::InvalidResponse),
            (302, &none, Contents, ConnectorIssue::InvalidResponse),
            (304, &none, Contents, ConnectorIssue::InvalidResponse),
            (401, &none, Commits, ConnectorIssue::AccessDenied),
            (401, &none, Compare, ConnectorIssue::AccessDenied),
            (403, &none, Commits, ConnectorIssue::AccessDenied),
            (403, &left, Commits, ConnectorIssue::AccessDenied),
            (403, &spent, Commits, ConnectorIssue::RateLimited),
            (404, &none, Contents, ConnectorIssue::NotFound),
            (404, &none, Compare, ConnectorIssue::NotFound),
            (410, &none, Contents, ConnectorIssue::NotFound),
            (410, &none, Compare, ConnectorIssue::ProviderError),
            (422, &none, Commits, ConnectorIssue::NotFound),
            (422, &none, Compare, ConnectorIssue::NotFound),
            (422, &none, Contents, ConnectorIssue::ProviderError),
            (429, &none, Contents, ConnectorIssue::RateLimited),
            (429, &none, Compare, ConnectorIssue::RateLimited),
            (204, &none, Contents, ConnectorIssue::InvalidResponse),
            (500, &none, Commits, ConnectorIssue::ProviderError),
            (500, &none, Compare, ConnectorIssue::ProviderError),
            (503, &spent, Contents, ConnectorIssue::ProviderError),
        ] {
            assert_eq!(
                status_issue(code(status), headers, endpoint),
                issue,
                "{status}"
            );
        }
    }

    fn budget() -> GitBudget {
        GitBudget {
            max_bytes: 1024,
            max_chars: 1000,
            timeout_ms: 1000,
        }
    }

    fn entry(path: &str, kind: &str, bytes: &[u8], sha: &str) -> String {
        let content = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!(
            r#"{{"type":"{kind}","path":"{path}","size":{},"sha":"{sha}","encoding":"base64","content":"{content}"}}"#,
            bytes.len()
        )
    }

    #[test]
    fn a_file_answer_is_accepted_only_when_it_is_the_requested_file() {
        let bytes = b"hello\n";
        let sha = blob_id(bytes, 40);
        let ok = |body: &str| read_file(body.as_bytes(), "docs/a.md", &budget(), 40);
        let (blob, got) = ok(&entry("docs/a.md", "file", bytes, &sha)).ok().unwrap();
        assert_eq!((blob.as_str(), got.as_slice()), (sha.as_str(), &bytes[..]));
        let issue = |body: &str| match ok(body) {
            Err(Stop::Failed(issue)) => issue,
            _ => panic!("expected a failure"),
        };
        assert_eq!(
            issue(&entry("docs/b.md", "file", bytes, &sha)),
            ConnectorIssue::NotAFile
        );
        assert_eq!(
            issue(&entry("docs/a.md", "symlink", bytes, &sha)),
            ConnectorIssue::NotAFile
        );
        assert_eq!(issue("[]"), ConnectorIssue::NotAFile);
        assert_eq!(
            issue(&entry("docs/a.md", "file", bytes, &"0".repeat(40))),
            ConnectorIssue::InvalidResponse
        );
        assert_eq!(
            issue(&entry("docs/a.md", "file", bytes, &sha.to_uppercase())),
            ConnectorIssue::InvalidResponse
        );
        assert_eq!(issue("{"), ConnectorIssue::InvalidResponse);
    }

    #[test]
    fn a_pointer_is_not_the_document() {
        let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:abc\nsize 9\n";
        let sha = blob_id(pointer, 40);
        let body = entry("docs/big.md", "file", pointer, &sha);
        assert!(matches!(
            read_file(body.as_bytes(), "docs/big.md", &budget(), 40),
            Err(Stop::Failed(ConnectorIssue::LfsPointer))
        ));
        // The header alone does not make a long document a pointer.
        let mut long = LFS_HEADER.to_vec();
        long.resize(LFS_POINTER_MAX_BYTES + 1, b'x');
        let body = entry("docs/big.md", "file", &long, &blob_id(&long, 40));
        let roomy = GitBudget {
            max_bytes: 4096,
            ..budget()
        };
        assert!(read_file(body.as_bytes(), "docs/big.md", &roomy, 40).is_ok());
    }
}
