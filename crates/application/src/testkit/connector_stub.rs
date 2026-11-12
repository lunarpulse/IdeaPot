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

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::connectors_config::{ConnectorAuth, ConnectorsConfig};
use crate::ports::connector::{
    ConnectorCredentialPort, ConnectorFetchPort, ConnectorSecret, CredentialProblem,
    SecretFileName, WebFetchOutcome, WebFetchRequest,
};
use crate::ConnectorIssue;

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
        let mut outcome = self
            .scripts
            .lock()
            .get(&url)
            .cloned()
            .unwrap_or(WebFetchOutcome::Failed(ConnectorIssue::NotFound));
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
