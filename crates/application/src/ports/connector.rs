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

use async_trait::async_trait;

use crate::connectors_config::{CheckedAddress, ConnectorsConfig, WebConnection};
use crate::input_budget::WebBudget;
use crate::{ConnectorIssue, OnlineFormat};

/// One document fetch inside the web budget.
#[derive(Debug, Clone, Copy)]
pub struct WebFetchRequest<'a> {
    pub connection: &'a WebConnection,
    pub address: &'a CheckedAddress,
    pub budget: &'a WebBudget,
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

#[async_trait]
pub trait ConnectorFetchPort: Send + Sync {
    /// The operator's validated connections.
    fn config(&self) -> &ConnectorsConfig;

    /// Fetches one document. Never fails with an error value: every refusal
    /// and failure is an outcome.
    async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome;
}
