// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Online-source adapters (epic 11): the guarded web and Git fetchers and,
//! for the test-kit and adapter tests only, in-process fake sources.
//!
//! Nothing here logs, traces or formats an address, header, status, body or
//! secret.

pub mod address;
pub mod auth;
pub mod credential;
pub mod git;
pub mod web;

#[cfg(feature = "connector-fake")]
pub mod fake;
#[cfg(feature = "connector-fake")]
pub mod fake_git;

use async_trait::async_trait;
use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::{
    ConnectorCredentialPort, ConnectorFetchPort, GitFetchOutcome, GitFetchRequest, GitTrackOutcome,
    GitTrackRequest, WebFetchOutcome, WebFetchRequest,
};

pub use credential::FileCredentialStore;
pub use git::GitFetcher;
pub use web::WebFetcher;

/// The one fetcher a deployment composes: web reads go to the web fetcher,
/// Git reads to the Git fetcher. Both judge their own connections; the
/// secrets come from the web fetcher's store.
pub struct ConnectorFetcher {
    web: WebFetcher,
    git: GitFetcher,
}

impl ConnectorFetcher {
    pub fn new(web: WebFetcher, git: GitFetcher) -> Self {
        Self { web, git }
    }
}

#[async_trait]
impl ConnectorFetchPort for ConnectorFetcher {
    fn config(&self) -> &ConnectorsConfig {
        self.web.config()
    }

    fn credentials(&self) -> &dyn ConnectorCredentialPort {
        self.web.credentials()
    }

    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome {
        self.web.fetch_web(request).await
    }

    async fn fetch_git(&self, request: GitFetchRequest<'_>) -> GitFetchOutcome {
        self.git.fetch(request).await
    }

    async fn track_git(&self, request: GitTrackRequest<'_>) -> GitTrackOutcome {
        self.git.track(request).await
    }
}
