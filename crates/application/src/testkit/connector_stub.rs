// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stub ConnectorFetchPort: scripted outcomes per requested address and the
//! call log every test asserts against (the oracle for "no port call").
//!
//! It never touches the network. An address without a script fails as
//! `NotFound`, like an unknown document on a real source. A test can hang an
//! async hook on the fetch to change the world while the fetch is in flight.
//!
//! It is also the credential store and the provider's authentication: secret
//! files are scripted values (replace, delete, break) whose reads are
//! counted, and a connection can accept only a set of bearer values, so the
//! stub answers `AccessDenied` for any other presented value and records how
//! often a value was accepted, rejected or missing.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::connectors_config::{ConnectorAuth, ConnectorsConfig};
use crate::ports::connector::{
    ConnectorCredentialPort, ConnectorFetchPort, ConnectorSecret, ConversationFetchOutcome,
    ConversationFetchRequest, CredentialProblem, GitAt, GitFetchOutcome, GitFetchRequest,
    GitTrackOutcome, GitTrackRequest, SecretFileName, SpeakerName, WebFetchOutcome,
    WebFetchRequest,
};
use crate::{ConnectorIssue, GitObjectId, Uuid};

type Hook = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// `(repository, path, reference)` of one scripted Git read.
type GitKey = (String, String, String);

fn git_key(repository: &str, path: &str, at: &str) -> GitKey {
    (repository.to_owned(), path.to_owned(), at.to_owned())
}

/// One Git read that reached the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCall {
    pub repository: String,
    pub path: String,
    /// `branch:{name}`, `tag:{name}` or `commit:{sha}`.
    pub at: String,
    /// Whether the read ended with a document or an issue only the `contents`
    /// request can find.
    pub reached_contents: bool,
}

/// One tracking read that reached the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitTrackCall {
    pub repository: String,
    pub path: String,
    pub branch: String,
    /// The commit the read was asked about.
    pub reviewed: String,
}

/// How many requests of each kind the tracking reads would have sent a real
/// host. A scripted failure is counted as far as it can be told from its
/// issue: every read asks for the head, only a read that found a document (or
/// an issue only the `contents` request finds) went on through the path
/// history, the comparison (skipped when the head is the reviewed commit)
/// and the contents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GitTrackHits {
    pub head: usize,
    pub history: usize,
    pub compare: usize,
    pub contents: usize,
}

/// One conversation read that reached the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationCall {
    pub channel: String,
    /// The range's scope body (`slack-thread-v1\n…` or `slack-window-v1\n…`).
    pub scope: String,
}

/// How many requests of each Slack method the reads would have sent a real
/// workspace, as far as a scripted outcome tells: every read asks for the
/// channel (`info`); only a read that found a conversation went on to the
/// thread's `replies` or the window's `history` and looked up each distinct
/// named speaker once (`users`). A failure is counted as `info` only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConversationHits {
    pub info: usize,
    pub replies: usize,
    pub history: usize,
    pub users: usize,
}

/// A valid git object id derived from `seed`: 40 hexadecimal digits.
///
/// # Panics
/// Never: every `u64` formats to a valid id.
pub fn stub_git_id(seed: u64) -> GitObjectId {
    GitObjectId::parse(&format!("{seed:040x}")).expect("stub_git_id: valid id")
}

/// What the provider saw in one request's `Authorization`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presented {
    Accepted,
    Rejected,
    /// No credential was sent.
    Missing,
}

/// The scripted secret files and the log of reads.
#[derive(Default)]
pub struct StubCredentials {
    files: Mutex<BTreeMap<String, Result<String, CredentialProblem>>>,
    reads: Mutex<Vec<String>>,
    /// Milliseconds each read takes (a slow volume), per call number.
    delays: Mutex<Vec<u64>>,
}

#[async_trait]
impl ConnectorCredentialPort for StubCredentials {
    async fn read(&self, name: &SecretFileName) -> Result<ConnectorSecret, CredentialProblem> {
        let call = {
            let mut reads = self.reads.lock();
            reads.push(name.as_str().to_owned());
            reads.len() - 1
        };
        let delay = self.delays.lock().get(call).copied().unwrap_or(0);
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        let file = self.files.lock().get(name.as_str()).cloned();
        match file {
            None => Err(CredentialProblem::NotFound),
            Some(Err(problem)) => Err(problem),
            Some(Ok(value)) => ConnectorSecret::new(value),
        }
    }
}

pub struct StubConnectorFetch {
    config: ConnectorsConfig,
    scripts: Mutex<BTreeMap<String, WebFetchOutcome>>,
    sequences: Mutex<BTreeMap<String, VecDeque<WebFetchOutcome>>>,
    calls: Mutex<Vec<String>>,
    hook: Mutex<Option<Hook>>,
    credentials: StubCredentials,
    /// `Some`: the provider accepts only these bearer values.
    accepted: Mutex<Option<Vec<String>>>,
    presented: Mutex<Vec<(Presented, Option<String>)>>,
    timeouts: Mutex<Vec<u64>>,
    echo: Mutex<bool>,
    git_scripts: Mutex<BTreeMap<GitKey, GitFetchOutcome>>,
    git_sequences: Mutex<BTreeMap<GitKey, VecDeque<GitFetchOutcome>>>,
    git_calls: Mutex<Vec<GitCall>>,
    git_forbidden: Mutex<Vec<Vec<String>>>,
    track_scripts: Mutex<BTreeMap<GitKey, GitTrackOutcome>>,
    track_sequences: Mutex<BTreeMap<GitKey, VecDeque<GitTrackOutcome>>>,
    track_calls: Mutex<Vec<GitTrackCall>>,
    track_hits: Mutex<GitTrackHits>,
    conversation_scripts: Mutex<BTreeMap<String, ConversationFetchOutcome>>,
    conversation_sequences: Mutex<BTreeMap<String, VecDeque<ConversationFetchOutcome>>>,
    conversation_calls: Mutex<Vec<ConversationCall>>,
    conversation_hits: Mutex<ConversationHits>,
    conversation_forbidden: Mutex<Vec<Vec<String>>>,
}

impl StubConnectorFetch {
    pub fn new(config: ConnectorsConfig) -> Self {
        Self {
            config,
            scripts: Mutex::new(BTreeMap::new()),
            sequences: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(Vec::new()),
            hook: Mutex::new(None),
            credentials: StubCredentials::default(),
            accepted: Mutex::new(None),
            presented: Mutex::new(Vec::new()),
            git_scripts: Mutex::new(BTreeMap::new()),
            git_sequences: Mutex::new(BTreeMap::new()),
            git_calls: Mutex::new(Vec::new()),
            git_forbidden: Mutex::new(Vec::new()),
            track_scripts: Mutex::new(BTreeMap::new()),
            track_sequences: Mutex::new(BTreeMap::new()),
            track_calls: Mutex::new(Vec::new()),
            track_hits: Mutex::new(GitTrackHits::default()),
            conversation_scripts: Mutex::new(BTreeMap::new()),
            conversation_sequences: Mutex::new(BTreeMap::new()),
            conversation_calls: Mutex::new(Vec::new()),
            conversation_hits: Mutex::new(ConversationHits::default()),
            conversation_forbidden: Mutex::new(Vec::new()),
            timeouts: Mutex::new(Vec::new()),
            echo: Mutex::new(false),
        }
    }

    /// Installs (or replaces) the secret file `name`.
    pub fn set_secret(&self, name: &str, value: &str) {
        self.credentials
            .files
            .lock()
            .insert(name.to_owned(), Ok(value.to_owned()));
    }

    /// Deletes the secret file `name`.
    pub fn remove_secret(&self, name: &str) {
        self.credentials.files.lock().remove(name);
    }

    /// Makes reading the secret file `name` fail with `problem`.
    pub fn break_secret(&self, name: &str, problem: CredentialProblem) {
        self.credentials
            .files
            .lock()
            .insert(name.to_owned(), Err(problem));
    }

    /// The provider accepts only these bearer values from now on.
    pub fn accept_only(&self, values: &[&str]) {
        *self.accepted.lock() = Some(values.iter().map(|value| (*value).to_owned()).collect());
    }

    /// An accepted request is answered with a body, tag and address that
    /// carry the presented secret back.
    pub fn echo_secret(&self, on: bool) {
        *self.echo.lock() = on;
    }

    /// How long each successive read takes (milliseconds; later reads take 0).
    pub fn slow_reads(&self, delays_ms: &[u64]) {
        *self.credentials.delays.lock() = delays_ms.to_vec();
    }

    /// The name of every secret file read, in order.
    pub fn credential_reads(&self) -> Vec<String> {
        self.credentials.reads.lock().clone()
    }

    /// What the provider saw per request, with the presented value (a
    /// scripted test double: real code never keeps it).
    pub fn presented(&self) -> Vec<(Presented, Option<String>)> {
        self.presented.lock().clone()
    }

    /// The forbidden credential values each Git read was given, in order (a
    /// scripted test double: real code never keeps them).
    pub fn git_forbidden(&self) -> Vec<Vec<String>> {
        self.git_forbidden.lock().clone()
    }

    /// The time limit (`timeout_ms`) each fetch was given, in order.
    pub fn timeouts(&self) -> Vec<u64> {
        self.timeouts.lock().clone()
    }

    /// How many requests were `(accepted, rejected, missing)`.
    pub fn auth_counts(&self) -> (usize, usize, usize) {
        let presented = self.presented.lock();
        let count = |kind| presented.iter().filter(|(seen, _)| *seen == kind).count();
        (
            count(Presented::Accepted),
            count(Presented::Rejected),
            count(Presented::Missing),
        )
    }

    /// The outcome of every later fetch of `request_url` (the normalized
    /// address a member's request reaches the port with).
    pub fn script(&self, request_url: &str, outcome: WebFetchOutcome) {
        self.scripts.lock().insert(request_url.to_owned(), outcome);
    }

    /// The outcomes of the next fetches of `request_url`, one per call in
    /// order; the last one answers every later call. A sequence takes
    /// precedence over a plain [`script`](Self::script).
    pub fn script_sequence(&self, request_url: &str, outcomes: Vec<WebFetchOutcome>) {
        self.sequences
            .lock()
            .insert(request_url.to_owned(), outcomes.into());
    }

    /// Runs `hook` after each fetch is judged and before it returns.
    pub fn on_fetch(&self, hook: Hook) {
        *self.hook.lock() = Some(hook);
    }

    /// The request URL of every fetch, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().clone()
    }

    /// What the provider saw of one presented value: only a connection that
    /// authenticates (`judged`) is held to the accepted set.
    fn present(&self, judged: bool, value: Option<&str>) -> Presented {
        match (value, &*self.accepted.lock()) {
            (None, _) => Presented::Missing,
            (Some(value), Some(accepted))
                if judged && !accepted.iter().any(|allowed| allowed == value) =>
            {
                Presented::Rejected
            }
            _ => Presented::Accepted,
        }
    }

    /// The outcome of every later Git read of `path` in `repository` at the
    /// reference `at`, spelled `branch:{name}`, `tag:{name}` or
    /// `commit:{sha}`. A read without a script fails as `NotFound`.
    pub fn script_git(&self, repository: &str, path: &str, at: &str, outcome: GitFetchOutcome) {
        self.git_scripts
            .lock()
            .insert(git_key(repository, path, at), outcome);
    }

    /// The outcomes of the next Git reads of one target, one per call in
    /// order; the last one answers every later call. A sequence takes
    /// precedence over a plain [`script_git`](Self::script_git).
    pub fn script_git_sequence(
        &self,
        repository: &str,
        path: &str,
        at: &str,
        outcomes: Vec<GitFetchOutcome>,
    ) {
        self.git_sequences
            .lock()
            .insert(git_key(repository, path, at), outcomes.into());
    }

    /// The outcome of every later tracking read of `path` in `repository` on
    /// `branch`. A read without a script fails as `NotFound`.
    pub fn script_git_track(
        &self,
        repository: &str,
        path: &str,
        branch: &str,
        outcome: GitTrackOutcome,
    ) {
        self.track_scripts
            .lock()
            .insert(git_key(repository, path, branch), outcome);
    }

    /// The outcomes of the next tracking reads of one target, one per call in
    /// order; the last one answers every later call. A sequence takes
    /// precedence over a plain [`script_git_track`](Self::script_git_track).
    pub fn script_git_track_sequence(
        &self,
        repository: &str,
        path: &str,
        branch: &str,
        outcomes: Vec<GitTrackOutcome>,
    ) {
        self.track_sequences
            .lock()
            .insert(git_key(repository, path, branch), outcomes.into());
    }

    /// The outcome of every later read of the conversation range whose scope
    /// body is `scope_body` ([`crate::ConversationScope::to_body`]). A read
    /// without a script fails as `NotFound`.
    pub fn script_conversation(&self, scope_body: &str, outcome: ConversationFetchOutcome) {
        self.conversation_scripts
            .lock()
            .insert(scope_body.to_owned(), outcome);
    }

    /// The outcomes of the next reads of one range, one per call in order;
    /// the last one answers every later call. A sequence takes precedence over
    /// a plain [`script_conversation`](Self::script_conversation).
    pub fn script_conversation_sequence(
        &self,
        scope_body: &str,
        outcomes: Vec<ConversationFetchOutcome>,
    ) {
        self.conversation_sequences
            .lock()
            .insert(scope_body.to_owned(), outcomes.into());
    }

    /// Every conversation read that reached the port, in order.
    pub fn conversation_calls(&self) -> Vec<ConversationCall> {
        self.conversation_calls.lock().clone()
    }

    /// The requests of each Slack method the conversation reads would have
    /// sent.
    pub fn conversation_hits(&self) -> ConversationHits {
        *self.conversation_hits.lock()
    }

    /// The forbidden credential values each conversation read was given, in
    /// order (a scripted test double: real code never keeps them).
    pub fn conversation_forbidden(&self) -> Vec<Vec<String>> {
        self.conversation_forbidden.lock().clone()
    }

    /// Every tracking read that reached the port, in order.
    pub fn git_track_calls(&self) -> Vec<GitTrackCall> {
        self.track_calls.lock().clone()
    }

    /// The requests of each kind the tracking reads would have sent.
    pub fn git_track_hits(&self) -> GitTrackHits {
        *self.track_hits.lock()
    }

    /// Every Git read that reached the port, in order.
    pub fn git_calls(&self) -> Vec<GitCall> {
        self.git_calls.lock().clone()
    }

    /// How many `commits` requests a real host would have seen: one per read
    /// that reached the port.
    pub fn git_commit_hits(&self) -> usize {
        self.git_calls.lock().len()
    }

    /// How many reads went on to the `contents` request: those that ended with
    /// a document or an issue only that request can find.
    pub fn git_content_hits(&self) -> usize {
        self.git_calls
            .lock()
            .iter()
            .filter(|call| call.reached_contents)
            .count()
    }
}

#[async_trait]
impl ConnectorFetchPort for StubConnectorFetch {
    fn config(&self) -> &ConnectorsConfig {
        &self.config
    }

    fn credentials(&self) -> &dyn ConnectorCredentialPort {
        &self.credentials
    }

    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome {
        let url = request.address.request_url().to_owned();
        let sequenced = {
            let mut sequences = self.sequences.lock();
            sequences.get_mut(&url).and_then(|queue| {
                if queue.len() > 1 {
                    queue.pop_front()
                } else {
                    queue.front().cloned()
                }
            })
        };
        let mut outcome = sequenced.unwrap_or_else(|| {
            self.scripts
                .lock()
                .get(&url)
                .cloned()
                .unwrap_or(WebFetchOutcome::Failed(ConnectorIssue::NotFound))
        });
        self.timeouts.lock().push(request.budget.timeout_ms);
        let value = request.credential.map(|secret| secret.expose().to_owned());
        // Only a connection that authenticates is held to the accepted set.
        let judged = matches!(request.connection.auth, ConnectorAuth::Bearer { .. });
        let seen = self.present(judged, value.as_deref());
        self.presented.lock().push((seen, value.clone()));
        if judged && self.accepted.lock().is_some() && seen != Presented::Accepted {
            outcome = WebFetchOutcome::Failed(ConnectorIssue::AccessDenied);
        } else if let (WebFetchOutcome::Fetched(body), Some(value), true) =
            (&mut outcome, &value, *self.echo.lock())
        {
            body.bytes.extend_from_slice(value.as_bytes());
        }
        self.calls.lock().push(url);
        let pending = self.hook.lock().as_ref().map(|hook| hook());
        if let Some(pending) = pending {
            pending.await;
        }
        outcome
    }

    async fn fetch_git(&self, request: GitFetchRequest<'_>) -> GitFetchOutcome {
        let at = match request.at {
            GitAt::Branch(name) => format!("branch:{name}"),
            GitAt::Tag(name) => format!("tag:{name}"),
            GitAt::Commit(commit) => format!("commit:{}", commit.as_str()),
        };
        let key = git_key(request.repository.as_str(), request.path, &at);
        let sequenced = {
            let mut sequences = self.git_sequences.lock();
            sequences.get_mut(&key).and_then(|queue| {
                if queue.len() > 1 {
                    queue.pop_front()
                } else {
                    queue.front().cloned()
                }
            })
        };
        let mut outcome = sequenced.unwrap_or_else(|| {
            self.git_scripts
                .lock()
                .get(&key)
                .cloned()
                .unwrap_or(GitFetchOutcome::Failed(ConnectorIssue::NotFound))
        });
        self.timeouts.lock().push(request.budget.timeout_ms);
        self.git_forbidden.lock().push(
            request
                .forbidden
                .iter()
                .map(|secret| secret.expose().to_owned())
                .collect(),
        );
        let value = request.credential.map(|secret| secret.expose().to_owned());
        let judged = matches!(request.connection.auth, ConnectorAuth::Bearer { .. });
        let seen = self.present(judged, value.as_deref());
        self.presented.lock().push((seen, value.clone()));
        if judged && self.accepted.lock().is_some() && seen != Presented::Accepted {
            outcome = GitFetchOutcome::Failed(ConnectorIssue::AccessDenied);
        } else if let (GitFetchOutcome::Fetched(document), Some(value), true) =
            (&mut outcome, &value, *self.echo.lock())
        {
            document.bytes.extend_from_slice(value.as_bytes());
        }
        let reached_contents = matches!(
            outcome,
            GitFetchOutcome::Fetched(_)
                | GitFetchOutcome::Failed(
                    ConnectorIssue::NotAFile
                        | ConnectorIssue::LfsPointer
                        | ConnectorIssue::TooLarge
                )
        );
        self.git_calls.lock().push(GitCall {
            repository: key.0,
            path: key.1,
            at,
            reached_contents,
        });
        let pending = self.hook.lock().as_ref().map(|hook| hook());
        if let Some(pending) = pending {
            pending.await;
        }
        outcome
    }

    async fn track_git(&self, request: GitTrackRequest<'_>) -> GitTrackOutcome {
        let key = git_key(request.repository.as_str(), request.path, request.branch);
        let sequenced = {
            let mut sequences = self.track_sequences.lock();
            sequences.get_mut(&key).and_then(|queue| {
                if queue.len() > 1 {
                    queue.pop_front()
                } else {
                    queue.front().cloned()
                }
            })
        };
        let mut outcome = sequenced.unwrap_or_else(|| {
            self.track_scripts
                .lock()
                .get(&key)
                .cloned()
                .unwrap_or(GitTrackOutcome::Failed(ConnectorIssue::NotFound))
        });
        self.timeouts.lock().push(request.budget.timeout_ms);
        self.git_forbidden.lock().push(
            request
                .forbidden
                .iter()
                .map(|secret| secret.expose().to_owned())
                .collect(),
        );
        let value = request.credential.map(|secret| secret.expose().to_owned());
        let judged = matches!(request.connection.auth, ConnectorAuth::Bearer { .. });
        let seen = self.present(judged, value.as_deref());
        self.presented.lock().push((seen, value.clone()));
        if judged && self.accepted.lock().is_some() && seen != Presented::Accepted {
            outcome = GitTrackOutcome::Failed(ConnectorIssue::AccessDenied);
        } else if let (GitTrackOutcome::Tracked(tracked), Some(value), true) =
            (&mut outcome, &value, *self.echo.lock())
        {
            tracked.latest.bytes.extend_from_slice(value.as_bytes());
        }
        {
            let mut hits = self.track_hits.lock();
            hits.head += 1;
            match &outcome {
                GitTrackOutcome::Tracked(tracked) => {
                    hits.history += 1;
                    hits.compare += usize::from(tracked.head != *request.reviewed);
                    hits.contents += 1;
                }
                GitTrackOutcome::Failed(
                    ConnectorIssue::NotAFile
                    | ConnectorIssue::LfsPointer
                    | ConnectorIssue::TooLarge,
                ) => {
                    hits.history += 1;
                    hits.compare += 1;
                    hits.contents += 1;
                }
                _ => {}
            }
        }
        self.track_calls.lock().push(GitTrackCall {
            repository: key.0,
            path: key.1,
            branch: key.2,
            reviewed: request.reviewed.as_str().to_owned(),
        });
        let pending = self.hook.lock().as_ref().map(|hook| hook());
        if let Some(pending) = pending {
            pending.await;
        }
        outcome
    }

    async fn fetch_conversation(
        &self,
        request: ConversationFetchRequest<'_>,
    ) -> ConversationFetchOutcome {
        self.conversation(request).await
    }
}

impl StubConnectorFetch {
    async fn conversation(
        &self,
        request: ConversationFetchRequest<'_>,
    ) -> ConversationFetchOutcome {
        let body = request.scope.to_body();
        let sequenced = {
            let mut sequences = self.conversation_sequences.lock();
            sequences.get_mut(&body).and_then(|queue| {
                if queue.len() > 1 {
                    queue.pop_front()
                } else {
                    queue.front().cloned()
                }
            })
        };
        let mut outcome = sequenced.unwrap_or_else(|| {
            self.conversation_scripts
                .lock()
                .get(&body)
                .cloned()
                .unwrap_or(ConversationFetchOutcome::Failed(ConnectorIssue::NotFound))
        });
        self.timeouts.lock().push(request.budget.timeout_ms);
        self.conversation_forbidden.lock().push(
            request
                .forbidden
                .iter()
                .map(|secret| secret.expose().to_owned())
                .collect(),
        );
        let value = request.credential.map(|secret| secret.expose().to_owned());
        let judged = matches!(request.connection.auth, ConnectorAuth::Bearer { .. });
        let seen = self.present(judged, value.as_deref());
        self.presented.lock().push((seen, value.clone()));
        if judged && self.accepted.lock().is_some() && seen != Presented::Accepted {
            outcome = ConversationFetchOutcome::Failed(ConnectorIssue::AccessDenied);
        } else if let (ConversationFetchOutcome::Fetched(fetched), Some(value), true) =
            (&mut outcome, &value, *self.echo.lock())
        {
            if let Some(message) = fetched.messages.first_mut() {
                message.text.push_str(value);
            }
        }
        {
            let mut hits = self.conversation_hits.lock();
            hits.info += 1;
            if let ConversationFetchOutcome::Fetched(fetched) = &outcome {
                match request.scope {
                    crate::ConversationScope::Thread { .. } => hits.replies += 1,
                    crate::ConversationScope::Window { .. } => hits.history += 1,
                }
                let mut named: Vec<&SpeakerName> = Vec::new();
                for message in &fetched.messages {
                    if message.speaker != SpeakerName::Unknown && !named.contains(&&message.speaker)
                    {
                        named.push(&message.speaker);
                    }
                }
                hits.users += named.len();
            }
        }
        self.conversation_calls.lock().push(ConversationCall {
            channel: request.scope.channel().to_owned(),
            scope: body,
        });
        let pending = self.hook.lock().as_ref().map(|hook| hook());
        if let Some(pending) = pending {
            pending.await;
        }
        outcome
    }
}

/// An admission whose limits never refuse, for tests that are not about
/// admission.
pub fn open_admission() -> crate::ConnectorAdmission {
    crate::ConnectorAdmission::new(&crate::input_budget::ConnectorBudget {
        max_concurrent: u32::MAX,
        max_concurrent_per_connection: u32::MAX,
        max_concurrent_per_member: u32::MAX,
        member_fetches_per_window: u32::MAX,
        member_window_ms: 1,
    })
}

/// The administrator account `seed_connector_scope` records its grants for.
pub const SEED_SCOPE_ADMIN: Uuid = Uuid::from_u128(0x5eed_5c0e);

/// Allows one web scope of `connection` for `topic_id` straight through the
/// commit port: the same `ConnectorScopeGranted` event, scope body and
/// stream the CLI's grant records, without the administrator and membership
/// set-up of that path (tests of fetching are not about who may grant).
/// Returns the id of the grant that is active for this exact scope; when one
/// already is, nothing is written. Every id is derived from the arguments,
/// so the call takes nothing from a test's id counter.
///
/// # Panics
/// When the scope is invalid or the store refuses the commit.
pub async fn seed_connector_scope(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    connection: &str,
    origin: &str,
    path_prefix: &str,
) -> Uuid {
    let scope =
        crate::WebScope::new(origin, Some(path_prefix)).expect("seed_connector_scope: scope");
    seed_scope_body(
        commit,
        ledger,
        topic_id,
        connection,
        crate::ConnectorKind::Web,
        scope.to_body(),
        scope.digest(),
    )
    .await
}

/// [`seed_connector_scope`] for one Git scope: the `git-scope-v1` body of
/// `repository` and `path_prefix`, granted with kind Git.
///
/// # Panics
/// When the scope is invalid or the store refuses the commit.
pub async fn seed_git_scope(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    connection: &str,
    repository: &str,
    path_prefix: &str,
) -> Uuid {
    let scope = crate::GitScope::new(repository, Some(path_prefix)).expect("seed_git_scope: scope");
    seed_scope_body(
        commit,
        ledger,
        topic_id,
        connection,
        crate::ConnectorKind::Git,
        scope.to_body(),
        scope.digest(),
    )
    .await
}

/// [`seed_connector_scope`] for one Slack channel: the `channel-scope-v1`
/// body of `channel`, granted with kind Slack.
///
/// # Panics
/// When the channel is invalid or the store refuses the commit.
pub async fn seed_channel_scope(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    connection: &str,
    channel: &str,
) -> Uuid {
    let scope = crate::ChannelScope::new(channel).expect("seed_channel_scope: scope");
    seed_scope_body(
        commit,
        ledger,
        topic_id,
        connection,
        crate::ConnectorKind::Slack,
        scope.to_body(),
        scope.digest(),
    )
    .await
}

async fn seed_scope_body(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    connection: &str,
    kind: crate::ConnectorKind,
    body: String,
    scope_sha256: crate::ContentDigest,
) -> Uuid {
    use crate::{
        canonicalize, Actor, ActorKind, CommitBatch, ConnectorScopeEvent, ConnectorScopeGranted,
        ConnectorScopeState, ContentRef, ContentWrite, DomainEvent, EventHeader,
        ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};

    let stream = crate::connector_scope_stream_id(topic_id);
    let events = ledger
        .load_events(stream)
        .await
        .expect("seed_connector_scope: read");
    let mut state = ConnectorScopeState::new(topic_id);
    for recorded in &events {
        state
            .apply_domain(&recorded.event)
            .expect("seed_connector_scope: stream");
    }
    if let Some(active) = state.active_with(connection, &scope_sha256) {
        return active.grant_id;
    }
    let version = events.len() as u64;
    let derive = |tag: &str| {
        let mut hasher = Sha256::new();
        hasher.update(tag.as_bytes());
        hasher.update(topic_id.as_bytes());
        hasher.update(version.to_be_bytes());
        hasher.update(connection.as_bytes());
        hasher.update([0]);
        hasher.update(body.as_bytes());
        let digest = hasher.finalize();
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        Uuid::from_bytes(bytes)
    };
    let grant_id = derive("grant");
    let reference = ContentRef {
        content_id: derive("content"),
        version: 1,
    };
    let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
        ConnectorScopeGranted {
            topic_id,
            grant_id,
            connection: connection.to_owned(),
            kind,
            scope: reference.clone(),
            scope_sha256,
            granted_by: SEED_SCOPE_ADMIN,
        },
    ));
    commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: derive("event"),
                    causation_id: grant_id,
                    correlation_id: grant_id,
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: SEED_SCOPE_ADMIN.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite { reference, body }],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: SEED_SCOPE_ADMIN,
                    command_type: "SeedConnectorScope".into(),
                    scope_marker: topic_id.to_string(),
                    key: grant_id,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("seed_connector_scope: commit");
    grant_id
}

/// Registers one fetched web material of `registrant` straight through the
/// commit port, under a scope grant it seeds for the fake connection: the
/// `MaterialRegistered` event a successful online import records (registrant
/// audience, an active grant, a confirmed fetch), without the fetch, so a test
/// can cite it in a claim and then judge what derives from it. Content ids
/// derive from `material_id`. Returns the grant the material was fetched under.
///
/// # Panics
/// When the store refuses a commit.
pub async fn seed_connector_material(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    material_id: Uuid,
    registrant: Uuid,
    title: &str,
    body: &str,
) -> Uuid {
    use crate::{
        canonicalize, Actor, ActorKind, CommitBatch, ConnectorKind, ConnectorSource,
        ConnectorVersion, ContentDigest, ContentRef, ContentWrite, DomainEvent, EventHeader,
        ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, MaterialAudience,
        MaterialRegistered, OnlineFormat, RecordedDomainEvent, SourceBoundary,
    };

    let grant = seed_connector_scope(
        commit,
        ledger,
        topic_id,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x5eed_0000_0000_0000_0000 | (material_id.as_u128() << 8) | n),
        version: 1,
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id,
        topic_id,
        title: reference(0),
        body: reference(1),
        original_location: Some(reference(2)),
        source_revision: Some(reference(3)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: registrant,
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(4),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::ETag),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(ContentDigest::of(body.as_bytes())),
            issue: None,
            revision: None,
            grant: Some(grant),
            git: None,
            conversation: None,
        }),
    });
    let write = |n: u128, text: &str| ContentWrite {
        reference: reference(n),
        body: text.to_owned(),
    };
    commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material_id,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0x5eed_0001_0000_0000_0000 | material_id.as_u128()),
                    causation_id: material_id,
                    correlation_id: material_id,
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: registrant.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: material_id,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![
                write(0, title),
                write(1, body),
                write(2, "http://connector-fake:8090/docs/tracer.md"),
                write(3, "\"v1\""),
                write(4, "Fake team docs"),
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: registrant,
                    command_type: "SeedConnectorMaterial".into(),
                    scope_marker: material_id.to_string(),
                    key: material_id,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("seed_connector_material: commit");
    grant
}

/// [`seed_connector_material`] for a Git document: a confirmed Git
/// registration of `registrant` for the connection `fake-git`, `team/handbook`
/// at `docs/guide.md` on branch `main`, pinned at commit `aaaa…`, under a Git
/// grant it seeds for `team/handbook` with prefix `/docs/`. Returns the grant.
///
/// # Panics
/// When the store refuses a commit.
pub async fn seed_git_material(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    material_id: Uuid,
    registrant: Uuid,
    title: &str,
    body: &str,
) -> Uuid {
    use crate::{
        canonicalize, Actor, ActorKind, CommitBatch, ConnectorKind, ConnectorSource,
        ConnectorVersion, ContentDigest, ContentRef, ContentWrite, DomainEvent, EventHeader,
        ExpectedStreamVersion, GitObjectId, GitPin, GitReference, GitSource, IdempotencyKey,
        IdempotencyRecord, MaterialAudience, MaterialRegistered, OnlineFormat, RecordedDomainEvent,
        SourceBoundary,
    };

    let grant = seed_git_scope(
        commit,
        ledger,
        topic_id,
        "fake-git",
        "team/handbook",
        "/docs/",
    )
    .await;
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x5eed_0000_0000_0000_0000 | (material_id.as_u128() << 8) | n),
        version: 1,
    };
    let object =
        |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("seed_git_material: id");
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id,
        topic_id,
        title: reference(0),
        body: reference(1),
        original_location: Some(reference(2)),
        source_revision: Some(reference(3)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: registrant,
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Git,
            connection: "fake-git".into(),
            provider: reference(4),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::GitCommit),
            format: Some(OnlineFormat::Markdown),
            body_sha256: Some(ContentDigest::of(body.as_bytes())),
            issue: None,
            revision: None,
            grant: Some(grant),
            git: Some(GitSource {
                reference: GitReference::Branch(reference(5)),
                pin: Some(GitPin {
                    commit: object("a"),
                    blob: object("b"),
                    committed_at_micros: 1_699_999_000_000_000,
                }),
            }),
            conversation: None,
        }),
    });
    let write = |n: u128, text: &str| ContentWrite {
        reference: reference(n),
        body: text.to_owned(),
    };
    commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material_id,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0x5eed_0001_0000_0000_0000 | material_id.as_u128()),
                    causation_id: material_id,
                    correlation_id: material_id,
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: registrant.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: material_id,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![
                write(0, title),
                write(1, body),
                write(2, "team/handbook:docs/guide.md"),
                write(3, &"a".repeat(40)),
                write(4, "Fake Git host"),
                write(5, "main"),
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: registrant,
                    command_type: "SeedGitMaterial".into(),
                    scope_marker: material_id.to_string(),
                    key: material_id,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("seed_git_material: commit");
    grant
}

/// The channel and thread [`seed_slack_material`] registers.
pub const SEED_SLACK_CHANNEL: &str = "C0ABCDEFGH";
pub const SEED_SLACK_THREAD_ROOT: &str = "1762765920.000100";

/// [`seed_connector_material`] for a Slack conversation: a confirmed thread
/// registration of `registrant` for the connection `fake-slack` (4 messages
/// from 3 speakers in the private channel [`SEED_SLACK_CHANNEL`]), under a
/// channel grant it seeds. `body` is the stored transcript. Returns the grant.
///
/// # Panics
/// When the store refuses a commit.
pub async fn seed_slack_material(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    material_id: Uuid,
    registrant: Uuid,
    title: &str,
    body: &str,
) -> Uuid {
    seed_slack_material_in(
        commit,
        ledger,
        topic_id,
        material_id,
        registrant,
        (title, body),
        SEED_SLACK_CHANNEL,
    )
    .await
}

/// [`seed_slack_material`] whose stored scope body names `scope_channel`
/// instead of the channel the seeded grant names: a record that contradicts
/// its own grant. `texts` is the title and the stored transcript.
///
/// # Panics
/// When the store refuses a commit.
pub async fn seed_slack_material_in(
    commit: &dyn crate::CommitPort,
    ledger: &dyn crate::LedgerReaderPort,
    topic_id: Uuid,
    material_id: Uuid,
    registrant: Uuid,
    texts: (&str, &str),
    scope_channel: &str,
) -> Uuid {
    use crate::{
        canonicalize, Actor, ActorKind, CommitBatch, ConnectorKind, ConnectorSource,
        ConnectorVersion, ContentDigest, ContentRef, ContentWrite, ConversationScope,
        ConversationSource, ConversationUnit, DomainEvent, EventHeader, ExpectedStreamVersion,
        IdempotencyKey, IdempotencyRecord, MaterialAudience, MaterialRegistered, OnlineFormat,
        RecordedDomainEvent, SourceBoundary,
    };

    let (title, body) = texts;
    let grant =
        seed_channel_scope(commit, ledger, topic_id, "fake-slack", SEED_SLACK_CHANNEL).await;
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(0x5eed_0000_0000_0000_0000 | (material_id.as_u128() << 8) | n),
        version: 1,
    };
    let digest = ContentDigest::of(body.as_bytes());
    let scope = ConversationScope::Thread {
        channel: scope_channel.into(),
        root: SEED_SLACK_THREAD_ROOT.into(),
    };
    let event = DomainEvent::MaterialRegistered(MaterialRegistered {
        schema_version: 1,
        material_id,
        topic_id,
        title: reference(0),
        body: reference(1),
        original_location: Some(reference(2)),
        source_revision: Some(reference(3)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: registrant,
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Slack,
            connection: "fake-slack".into(),
            provider: reference(4),
            boundary: SourceBoundary::PrivateChannel,
            collected_at_micros: 1_700_000_000_000_000,
            version: Some(ConnectorVersion::ContentDigest),
            format: Some(OnlineFormat::Conversation),
            body_sha256: Some(digest),
            issue: None,
            revision: None,
            grant: Some(grant),
            git: None,
            conversation: Some(ConversationSource {
                unit: ConversationUnit::Thread,
                scope: reference(5),
                label: reference(6),
                messages: 4,
                speakers: 3,
            }),
        }),
    });
    let write = |n: u128, text: &str| ContentWrite {
        reference: reference(n),
        body: text.to_owned(),
    };
    commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: material_id,
                version: 0,
            }],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(0x5eed_0001_0000_0000_0000 | material_id.as_u128()),
                    causation_id: material_id,
                    correlation_id: material_id,
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: registrant.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: material_id,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![
                write(0, title),
                write(1, body),
                write(
                    2,
                    &format!(
                        "https://fake-workspace.slack.test/archives/{scope_channel}/p1762765920000100"
                    ),
                ),
                write(3, &format!("sha256:{digest}")),
                write(4, "Fake Slack"),
                write(5, &scope.to_body()),
                write(6, "Thread started 2025-11-10 09:12 UTC"),
            ],
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: registrant,
                    command_type: "SeedSlackMaterial".into(),
                    scope_marker: material_id.to_string(),
                    key: material_id,
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("seed_slack_material: commit");
    grant
}
