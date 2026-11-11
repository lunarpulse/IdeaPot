// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stub ConnectorFetchPort: scripted outcomes per requested address and the
//! call log every test asserts against (the oracle for "no port call").
//!
//! It never touches the network. An address without a script fails as
//! `NotFound`, like an unknown document on a real source. A test can hang an
//! async hook on the fetch to change the world while the fetch is in flight.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::connectors_config::ConnectorsConfig;
use crate::ports::connector::{ConnectorFetchPort, WebFetchOutcome, WebFetchRequest};
use crate::ConnectorIssue;

type Hook = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

pub struct StubConnectorFetch {
    config: ConnectorsConfig,
    scripts: Mutex<BTreeMap<String, WebFetchOutcome>>,
    calls: Mutex<Vec<String>>,
    hook: Mutex<Option<Hook>>,
}

impl StubConnectorFetch {
    pub fn new(config: ConnectorsConfig) -> Self {
        Self {
            config,
            scripts: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(Vec::new()),
            hook: Mutex::new(None),
        }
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

    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome {
        let url = request.address.request_url().to_owned();
        let outcome = self
            .scripts
            .lock()
            .get(&url)
            .cloned()
            .unwrap_or(WebFetchOutcome::Failed(ConnectorIssue::NotFound));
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
