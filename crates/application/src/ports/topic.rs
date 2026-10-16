// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Tracer topic commit and versioned content-store ports.

use async_trait::async_trait;
use ideapot_kernel::Uuid;

use crate::{ContentRef, RecordedDomainEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentWrite {
    pub reference: ContentRef,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TopicOpenResult {
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub version: u64,
    pub cursor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TopicListItem {
    pub topic_id: Uuid,
    pub title: String,
    pub version: u64,
    pub cursor: String,
}

/// Candidate-body lookup for topic IDs already authorized by AccessService.
#[async_trait]
pub trait TopicListPort: Send + Sync {
    async fn list_topics(&self, topic_ids: &[Uuid])
        -> Result<Vec<TopicListItem>, TopicCommitError>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedStreamVersion {
    pub stream_id: Uuid,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKey {
    pub principal_id: Uuid,
    pub command_type: String,
    pub scope_marker: String,
    pub key: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyRecord {
    pub key: IdempotencyKey,
    pub request_digest: [u8; 32],
    pub result_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitBatch {
    /// Expected versions for every stream read or written by the command.
    pub expected_versions: Vec<ExpectedStreamVersion>,
    pub events: Vec<RecordedDomainEvent>,
    pub content_writes: Vec<ContentWrite>,
    pub idempotency: IdempotencyRecord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReceipt {
    pub result_bytes: Vec<u8>,
    pub sequence_numbers: Vec<i64>,
    /// Opaque tokens for the committed event positions.
    pub cursor_tokens: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopicCommitError {
    Conflict,
    Storage(String),
}

impl core::fmt::Display for TopicCommitError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Conflict => f.write_str("command conflicts with prior state"),
            Self::Storage(_) => f.write_str("topic storage unavailable"),
        }
    }
}

impl std::error::Error for TopicCommitError {}

/// Opaque RAII token for a command identity lock.
///
/// Dropping the token releases the lock. Implementations must not return until
/// the identity is exclusively held across the caller's idempotency lookup,
/// external work, and commit.
pub trait CommandExecutionGuard: Send {}

/// Atomic, generic batch commit of expected versions, events, content, and
/// idempotency. A version mismatch rejects the complete batch.
#[async_trait]
pub trait CommitPort: Send + Sync {
    /// Exclusively holds this scoped command identity until the returned token
    /// is dropped. Used for commands whose external work must be deduplicated.
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, TopicCommitError>;

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, TopicCommitError>;

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, TopicCommitError>;
}

/// Version-aware text content read port. Writes enter through `CommitPort` so
/// topic bodies and their event commit share one transaction boundary.
#[async_trait]
pub trait ContentStorePort: Send + Sync {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, TopicCommitError>;
}
