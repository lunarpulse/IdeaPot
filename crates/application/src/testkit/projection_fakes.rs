// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory fake implementations of projection reader/writer ports.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;

use ideapot_kernel::Uuid;

use crate::{
    ports::projection::{
        ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
    },
    projections::CommentThreadSummary,
};

#[derive(Default)]
struct ProjectionStorage {
    comment_thread_summaries: HashMap<Uuid, CommentThreadSummary>,
}

#[derive(Clone)]
pub struct InMemoryProjectionWriter {
    storage: Arc<Mutex<ProjectionStorage>>,
}

#[derive(Clone)]
pub struct InMemoryProjectionReader {
    storage: Arc<Mutex<ProjectionStorage>>,
}

/// Factory: create a writer/reader pair that share one in-memory projection store.
pub fn make_in_memory_projection() -> (InMemoryProjectionWriter, InMemoryProjectionReader) {
    let storage = Arc::new(Mutex::new(ProjectionStorage::default()));
    (
        InMemoryProjectionWriter {
            storage: Arc::clone(&storage),
        },
        InMemoryProjectionReader { storage },
    )
}

#[async_trait]
impl ProjectionWriterPort for InMemoryProjectionWriter {
    async fn upsert_comment_thread_summary(
        &self,
        summary: &CommentThreadSummary,
    ) -> Result<(), ProjectionWriteError> {
        self.storage
            .lock()
            .comment_thread_summaries
            .insert(summary.stream_id, summary.clone());
        Ok(())
    }

    async fn drop_all_projections(&self) -> Result<(), ProjectionWriteError> {
        self.storage.lock().comment_thread_summaries.clear();
        Ok(())
    }
}

#[async_trait]
impl ProjectionReaderPort for InMemoryProjectionReader {
    async fn load_comment_thread_summary(
        &self,
        stream_id: Uuid,
    ) -> Result<Option<CommentThreadSummary>, ProjectionReadError> {
        Ok(self
            .storage
            .lock()
            .comment_thread_summaries
            .get(&stream_id)
            .cloned())
    }

    async fn load_all_comment_thread_summaries(
        &self,
    ) -> Result<Vec<CommentThreadSummary>, ProjectionReadError> {
        let mut summaries: Vec<_> = self
            .storage
            .lock()
            .comment_thread_summaries
            .values()
            .cloned()
            .collect();
        summaries.sort_by_key(|summary| summary.stream_id);
        Ok(summaries)
    }
}
