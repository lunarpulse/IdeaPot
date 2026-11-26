// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic keyed projection snapshots with generation/checkpoint compare-and-swap.

use std::collections::BTreeMap;

use async_trait::async_trait;
use ideapot_application::ports::{
    PortError, ProjectionSnapshot, ProjectionStorePort, ProjectionVersion, ProjectionWrite,
};
use ideapot_kernel::LedgerPosition;
use sqlx::{postgres::PgRow, PgPool, Postgres, Row, Transaction};

#[derive(Clone)]
pub struct PgProjectionStateStore {
    pool: PgPool,
}

impl PgProjectionStateStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn compare_and_swap(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
    ) -> Result<Transaction<'_, Postgres>, PortError> {
        let mut tx = self.pool.begin().await.map_err(storage_error)?;
        // The unique name also serializes competing first publications. If CAS
        // fails, rollback removes this initial row along with every other write.
        ensure_projection_version_row(&mut tx, name).await?;
        advance_projection_version(&mut tx, name, expected, next).await?;
        Ok(tx)
    }
}

/// Create the version row for a first publication; existing rows are untouched.
/// Shared by the `ProjectionStorePort` publication path and the topic·access·AI
/// projection family's checkpoint (story 2.7, Q1=C): both ride the same
/// version/checkpoint compare-and-swap contract.
pub(super) async fn ensure_projection_version_row(
    tx: &mut Transaction<'_, Postgres>,
    name: &str,
) -> Result<(), PortError> {
    sqlx::query(
        "INSERT INTO projection_state_versions (projection_name) VALUES ($1) \
         ON CONFLICT (projection_name) DO NOTHING",
    )
    .bind(name)
    .execute(&mut **tx)
    .await
    .map_err(storage_error)?;
    Ok(())
}

/// Read the published version of `name`; the row must already exist.
pub(super) async fn read_projection_version(
    tx: &mut Transaction<'_, Postgres>,
    name: &str,
) -> Result<ProjectionVersion, PortError> {
    let row = sqlx::query(PROJECTION_VERSION_QUERY)
        .bind(name)
        .fetch_one(&mut **tx)
        .await
        .map_err(storage_error)?;
    projection_version_from_row(&row)
}

/// Read the published version of `name` without writing; `None` when the
/// row does not exist yet.
pub(super) async fn find_projection_version(
    tx: &mut Transaction<'_, Postgres>,
    name: &str,
) -> Result<Option<ProjectionVersion>, PortError> {
    sqlx::query(PROJECTION_VERSION_QUERY)
        .bind(name)
        .fetch_optional(&mut **tx)
        .await
        .map_err(storage_error)?
        .as_ref()
        .map(projection_version_from_row)
        .transpose()
}

const PROJECTION_VERSION_QUERY: &str = "SELECT generation::text AS generation, checkpoint \
     FROM projection_state_versions WHERE projection_name = $1";

fn projection_version_from_row(row: &PgRow) -> Result<ProjectionVersion, PortError> {
    let generation: String = row.try_get("generation").map_err(storage_error)?;
    let checkpoint: i64 = row.try_get("checkpoint").map_err(storage_error)?;
    Ok(ProjectionVersion {
        generation: generation
            .parse()
            .map_err(|error: std::num::ParseIntError| PortError::Unavailable(error.to_string()))?,
        checkpoint: LedgerPosition::try_from(checkpoint)
            .map_err(|error| PortError::Unavailable(error.to_string()))?,
    })
}

/// Compare-and-swap the published version. A mismatch fails with
/// `PortError::Conflict` and leaves the stored version untouched.
pub(super) async fn advance_projection_version(
    tx: &mut Transaction<'_, Postgres>,
    name: &str,
    expected: ProjectionVersion,
    next: ProjectionVersion,
) -> Result<(), PortError> {
    let expected_checkpoint = i64::try_from(expected.checkpoint)
        .map_err(|error| PortError::Unavailable(error.to_string()))?;
    let next_checkpoint = i64::try_from(next.checkpoint)
        .map_err(|error| PortError::Unavailable(error.to_string()))?;
    let updated = sqlx::query(
        "UPDATE projection_state_versions SET generation = $2::text::numeric, checkpoint = $3 \
         WHERE projection_name = $1 AND generation = $4::text::numeric AND checkpoint = $5",
    )
    .bind(name)
    .bind(next.generation.to_string())
    .bind(next_checkpoint)
    .bind(expected.generation.to_string())
    .bind(expected_checkpoint)
    .execute(&mut **tx)
    .await
    .map_err(storage_error)?;
    if updated.rows_affected() != 1 {
        return Err(PortError::Conflict);
    }
    Ok(())
}

#[async_trait]
impl ProjectionStorePort for PgProjectionStateStore {
    async fn read(&self, name: &str, keys: &[String]) -> Result<ProjectionSnapshot, PortError> {
        // One statement supplies both metadata and requested entries from the
        // same MVCC snapshot, including when no requested entry exists.
        let rows = sqlx::query(
            "SELECT versions.generation::text AS generation, versions.checkpoint, \
                    entries.state_key, entries.state \
             FROM projection_state_versions AS versions \
             LEFT JOIN projection_state_entries AS entries \
               ON entries.projection_name = versions.projection_name \
              AND entries.state_key = ANY($2) \
             WHERE versions.projection_name = $1",
        )
        .bind(name)
        .bind(keys)
        .fetch_all(&self.pool)
        .await
        .map_err(storage_error)?;
        let Some(first) = rows.first() else {
            return Ok(ProjectionSnapshot {
                version: ProjectionVersion {
                    generation: 0,
                    checkpoint: LedgerPosition::ZERO,
                },
                states: BTreeMap::new(),
            });
        };
        let generation: String = first.try_get("generation").map_err(storage_error)?;
        let checkpoint: i64 = first.try_get("checkpoint").map_err(storage_error)?;
        let version = ProjectionVersion {
            generation: generation
                .parse()
                .map_err(|error: std::num::ParseIntError| {
                    PortError::Unavailable(error.to_string())
                })?,
            checkpoint: LedgerPosition::try_from(checkpoint)
                .map_err(|error| PortError::Unavailable(error.to_string()))?,
        };
        let mut states = BTreeMap::new();
        for row in rows {
            if let Some(key) = row
                .try_get::<Option<String>, _>("state_key")
                .map_err(storage_error)?
            {
                states.insert(key, row.try_get("state").map_err(storage_error)?);
            }
        }
        Ok(ProjectionSnapshot { version, states })
    }

    async fn publish_incremental(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        writes: Vec<ProjectionWrite>,
    ) -> Result<(), PortError> {
        if next.generation != expected.generation || next.checkpoint <= expected.checkpoint {
            return Err(PortError::Conflict);
        }
        let mut tx = self.compare_and_swap(name, expected, next).await?;
        for write in writes {
            match write {
                ProjectionWrite::Put { key, state } => {
                    sqlx::query(
                        "INSERT INTO projection_state_entries (projection_name, state_key, state) \
                         VALUES ($1, $2, $3) ON CONFLICT (projection_name, state_key) \
                         DO UPDATE SET state = EXCLUDED.state",
                    )
                    .bind(name)
                    .bind(key)
                    .bind(state)
                    .execute(&mut *tx)
                    .await
                    .map_err(storage_error)?;
                }
                ProjectionWrite::Remove { key } => {
                    sqlx::query(
                        "DELETE FROM projection_state_entries \
                         WHERE projection_name = $1 AND state_key = $2",
                    )
                    .bind(name)
                    .bind(key)
                    .execute(&mut *tx)
                    .await
                    .map_err(storage_error)?;
                }
            }
        }
        tx.commit().await.map_err(storage_error)
    }

    async fn publish_rebuild(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        states: BTreeMap<String, Vec<u8>>,
    ) -> Result<(), PortError> {
        if expected.generation.checked_add(1) != Some(next.generation)
            || next.checkpoint < expected.checkpoint
        {
            return Err(PortError::Conflict);
        }
        let mut tx = self.compare_and_swap(name, expected, next).await?;
        sqlx::query("DELETE FROM projection_state_entries WHERE projection_name = $1")
            .bind(name)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        for (key, state) in states {
            sqlx::query(
                "INSERT INTO projection_state_entries (projection_name, state_key, state) \
                 VALUES ($1, $2, $3)",
            )
            .bind(name)
            .bind(key)
            .bind(state)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        }
        tx.commit().await.map_err(storage_error)
    }
}

fn storage_error(error: sqlx::Error) -> PortError {
    if error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42501")
    {
        PortError::Denied
    } else {
        PortError::Unavailable(error.to_string())
    }
}
