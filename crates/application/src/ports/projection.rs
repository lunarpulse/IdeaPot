// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Projection read/write port traits — disposable read-model cache boundary.

use async_trait::async_trait;
use ideapot_kernel::Uuid;

use crate::projections::CommentThreadSummary;

/// Typed write-path outcomes for projection storage.
#[derive(Debug)]
pub enum ProjectionWriteError {
    StorageError(String),
}

impl core::fmt::Display for ProjectionWriteError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StorageError(msg) => write!(f, "projection storage write error: {msg}"),
        }
    }
}

impl std::error::Error for ProjectionWriteError {}

/// Typed read-path outcomes for projection storage.
#[derive(Debug)]
pub enum ProjectionReadError {
    StorageError(String),
}

impl core::fmt::Display for ProjectionReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StorageError(msg) => write!(f, "projection storage read error: {msg}"),
        }
    }
}

impl std::error::Error for ProjectionReadError {}

#[async_trait]
pub trait ProjectionWriterPort: Send + Sync {
    /// Write or replace a comment thread summary projection.
    async fn upsert_comment_thread_summary(
        &self,
        summary: &CommentThreadSummary,
    ) -> Result<(), ProjectionWriteError>;

    /// Drop all projection data for a deterministic rebuild.
    async fn drop_all_projections(&self) -> Result<(), ProjectionWriteError>;
}

#[async_trait]
pub trait ProjectionReaderPort: Send + Sync {
    /// Load the comment thread summary for a given stream.
    async fn load_comment_thread_summary(
        &self,
        stream_id: Uuid,
    ) -> Result<Option<CommentThreadSummary>, ProjectionReadError>;

    /// Load all comment thread summaries sorted deterministically by `stream_id`.
    async fn load_all_comment_thread_summaries(
        &self,
    ) -> Result<Vec<CommentThreadSummary>, ProjectionReadError>;
}
