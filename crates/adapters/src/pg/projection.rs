// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Postgres disposable-projection store adapter.
//!
//! Projection tables are a CACHE of the event ledger (D20): drop and rebuild
//! from events must produce a byte-identical `CommentThreadSummary`. This adapter
//! backs the `comment_thread_summaries` table (`migrations/0002_projections.sql`).
//! The storage-only `rebuilt_at` column is deliberately NOT read back into the
//! domain `CommentThreadSummary`, so a rebuild is byte-identical regardless of
//! wall-clock — the property the drop→rebuild gate asserts.

#![allow(clippy::disallowed_types)]

use std::collections::BTreeSet;

use async_trait::async_trait;
use sqlx::postgres::PgPool;
use sqlx::Row;

use ideapot_application::{
    ports::projection::{
        ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
    },
    projections::CommentThreadSummary,
};
use ideapot_kernel::Uuid;

pub struct PgProjectionStore {
    pool: PgPool,
}

impl PgProjectionStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub fn make_pg_projection_store(pool: PgPool) -> PgProjectionStore {
    PgProjectionStore::new(pool)
}

fn row_to_summary(
    row: &sqlx::postgres::PgRow,
) -> Result<CommentThreadSummary, ProjectionReadError> {
    let stream_id_text: String = row
        .try_get::<String, _>("stream_id")
        .map_err(|e| ProjectionReadError::StorageError(format!("stream_id column: {e}")))?;
    let stream_id: Uuid = super::ledger::parse_canonical_uuid("stream_id", &stream_id_text)
        .map_err(|e| ProjectionReadError::StorageError(e.to_string()))?;
    let comment_count: i64 = row
        .try_get("comment_count")
        .map_err(|e| ProjectionReadError::StorageError(format!("comment_count column: {e}")))?;
    let last_recorded_at: Option<i64> = row
        .try_get("last_recorded_at")
        .map_err(|e| ProjectionReadError::StorageError(format!("last_recorded_at column: {e}")))?;
    let author_ids: Vec<String> = row
        .try_get("author_ids")
        .map_err(|e| ProjectionReadError::StorageError(format!("author_ids column: {e}")))?;
    let reducer_version: i32 = row
        .try_get("reducer_version")
        .map_err(|e| ProjectionReadError::StorageError(format!("reducer_version column: {e}")))?;

    Ok(CommentThreadSummary {
        stream_id,
        // Stored as BIGINT; counts are non-negative by construction.
        comment_count: comment_count as u64,
        last_recorded_at,
        // TEXT[] is written sorted; BTreeSet re-establishes the canonical order regardless.
        author_ids: author_ids.into_iter().collect::<BTreeSet<String>>(),
        reducer_version: reducer_version as u32,
    })
}

#[async_trait]
impl ProjectionWriterPort for PgProjectionStore {
    async fn upsert_comment_thread_summary(
        &self,
        summary: &CommentThreadSummary,
    ) -> Result<(), ProjectionWriteError> {
        // BTreeSet iterates in sorted order → deterministic TEXT[] payload.
        let author_ids: Vec<String> = summary.author_ids.iter().cloned().collect();
        sqlx::query(
            "INSERT INTO comment_thread_summaries \
             (stream_id, comment_count, last_recorded_at, author_ids, reducer_version, rebuilt_at) \
             VALUES ($1, $2, $3, $4, $5, NOW()) \
             ON CONFLICT (stream_id) DO UPDATE SET \
                 comment_count = EXCLUDED.comment_count, \
                 last_recorded_at = EXCLUDED.last_recorded_at, \
                 author_ids = EXCLUDED.author_ids, \
                 reducer_version = EXCLUDED.reducer_version, \
                 rebuilt_at = EXCLUDED.rebuilt_at",
        )
        .bind(summary.stream_id.to_string())
        .bind(summary.comment_count as i64)
        .bind(summary.last_recorded_at)
        .bind(&author_ids)
        .bind(summary.reducer_version as i32)
        .execute(&self.pool)
        .await
        .map_err(|e| ProjectionWriteError::StorageError(format!("upsert summary: {e}")))?;
        Ok(())
    }

    async fn drop_all_projections(&self) -> Result<(), ProjectionWriteError> {
        // Clear the cache for a deterministic rebuild from the ledger (D20).
        sqlx::query("DELETE FROM comment_thread_summaries")
            .execute(&self.pool)
            .await
            .map_err(|e| ProjectionWriteError::StorageError(format!("drop projections: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl ProjectionReaderPort for PgProjectionStore {
    async fn load_comment_thread_summary(
        &self,
        stream_id: Uuid,
    ) -> Result<Option<CommentThreadSummary>, ProjectionReadError> {
        let row = sqlx::query(
            "SELECT stream_id, comment_count, last_recorded_at, author_ids, reducer_version \
             FROM comment_thread_summaries WHERE stream_id = $1",
        )
        .bind(stream_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| ProjectionReadError::StorageError(format!("select summary: {e}")))?;

        match row {
            Some(row) => Ok(Some(row_to_summary(&row)?)),
            None => Ok(None),
        }
    }

    async fn load_all_comment_thread_summaries(
        &self,
    ) -> Result<Vec<CommentThreadSummary>, ProjectionReadError> {
        // ORDER BY stream_id → deterministic ordering, matching the in-memory fake.
        let rows = sqlx::query(
            "SELECT stream_id, comment_count, last_recorded_at, author_ids, reducer_version \
             FROM comment_thread_summaries ORDER BY stream_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ProjectionReadError::StorageError(format!("select all summaries: {e}")))?;

        rows.iter().map(row_to_summary).collect()
    }
}
