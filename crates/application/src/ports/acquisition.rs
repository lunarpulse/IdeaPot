// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! AcquisitionPort — driven port for reading source content into the application.
//!
//! Artifact import only: the `LocalFileAdapter` behind the `local_fs` feature
//! reads a local file. External sources (online documents, Git, chat) are not
//! acquired here; they go through `ConnectorFetchPort` (epic 11) and are
//! registered as materials.
//!
//! The port is intentionally async because future adapters (git, network mounts)
//! perform I/O. The v1 `LocalFileAdapter` implementation is synchronous underneath
//! but still exposed via `async_trait` for uniform composition.

use std::collections::BTreeMap;

use async_trait::async_trait;

use ideapot_domain::artifact::SourceKind;
use ideapot_kernel::canonical::Hash;

/// Request to acquire content from a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquisitionRequest {
    pub source_kind: SourceKind,
    pub uri: String,
}

/// Content successfully acquired from a source, ready for the artifact import flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquiredContent {
    pub raw_bytes: Vec<u8>,
    pub content_hash: Hash,
    pub metadata: BTreeMap<String, String>,
    pub markdown_body: String,
}

/// Acquisition-level errors, distinct from domain or ledger errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcquisitionError {
    NotFound(String),
    ReadError(String),
    InvalidFormat(String),
}

impl core::fmt::Display for AcquisitionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotFound(path) => write!(f, "source not found: {path}"),
            Self::ReadError(msg) => write!(f, "read error: {msg}"),
            Self::InvalidFormat(msg) => write!(f, "invalid format: {msg}"),
        }
    }
}

impl std::error::Error for AcquisitionError {}

/// Driven port for acquiring content from an external source.
#[async_trait]
pub trait AcquisitionPort: Send + Sync {
    async fn acquire(
        &self,
        source: AcquisitionRequest,
    ) -> Result<AcquiredContent, AcquisitionError>;
}
