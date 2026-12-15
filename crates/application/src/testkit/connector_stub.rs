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
    ConnectorCredentialPort, ConnectorFetchPort, ConnectorSecret, CredentialProblem,
    SecretFileName, WebFetchOutcome, WebFetchRequest,
};
use crate::{ConnectorIssue, Uuid};

type Hook = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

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
        let seen = match (&value, &*self.accepted.lock()) {
            (None, _) => Presented::Missing,
            (Some(value), Some(accepted)) if judged && !accepted.contains(value) => {
                Presented::Rejected
            }
            _ => Presented::Accepted,
        };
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
    use crate::{
        canonicalize, Actor, ActorKind, CommitBatch, ConnectorKind, ConnectorScopeEvent,
        ConnectorScopeGranted, ConnectorScopeState, ContentRef, ContentWrite, DomainEvent,
        EventHeader, ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
        WebScope,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};

    let scope = WebScope::new(origin, Some(path_prefix)).expect("seed_connector_scope: scope");
    let body = scope.to_body();
    let scope_sha256 = scope.digest();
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
            kind: ConnectorKind::Web,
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
