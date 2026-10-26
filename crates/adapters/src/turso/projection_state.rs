// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic keyed projection snapshots with generation/checkpoint compare-and-swap.
//!
//! Turso mirror of the PG `projection_state` adapter (entry 7's unified
//! contract): the same version store the reserved 'topic_projection' name
//! rides. Publications serialize on the commit adapter's single-writer
//! barrier and run inside `BEGIN IMMEDIATE` transactions, so the
//! read-compare-write advance is a genuine CAS; any conflict rolls the whole
//! publication (version row included) back.

use async_trait::async_trait;
use ideapot_application::ports::{
    PortError, ProjectionSnapshot, ProjectionStorePort, ProjectionVersion, ProjectionWrite,
};
use ideapot_kernel::LedgerPosition;
use std::{collections::BTreeMap, sync::Arc};
use tokio::sync::Mutex;

use super::commit::{self, TursoCommit};

#[derive(Clone)]
pub struct TursoProjectionStateStore {
    database: Arc<::turso::Database>,
    barrier: Arc<Mutex<()>>,
}

impl TursoProjectionStateStore {
    /// Create exactly one store per commit adapter so publications share its
    /// single-writer barrier with commits; clone it for other writers.
    pub(crate) fn from_commit(commit: &TursoCommit) -> Self {
        Self {
            database: Arc::clone(&commit.database),
            barrier: Arc::clone(&commit.barrier),
        }
    }

    /// Run a whole publication under the barrier in one immediate
    /// transaction; a conflict error rolls everything back.
    async fn publish(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        publication: Publication,
    ) -> Result<(), PortError> {
        // Serialize competing first publications the way PG's unique name row
        // does: the barrier plus the write lock makes ensure+advance atomic.
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Immediate)
            .await
            .map_err(commit::storage_error)?;
        let outcome = async {
            ensure_projection_version_row(&transaction, name).await?;
            advance_projection_version(&transaction, name, expected, next).await?;
            match publication {
                Publication::Incremental(writes) => {
                    for write in writes {
                        match write {
                            ProjectionWrite::Put { key, state } => {
                                commit::execute(
                                    &transaction,
                                    "INSERT INTO projection_state_entries \
                                     (projection_name, state_key, state) VALUES (?, ?, ?) \
                                     ON CONFLICT (projection_name, state_key) \
                                     DO UPDATE SET state = excluded.state",
                                    vec![
                                        commit::T(name.to_string()),
                                        commit::T(key),
                                        commit::B(state),
                                    ],
                                )
                                .await?;
                            }
                            ProjectionWrite::Remove { key } => {
                                commit::execute(
                                    &transaction,
                                    "DELETE FROM projection_state_entries \
                                     WHERE projection_name = ? AND state_key = ?",
                                    vec![commit::T(name.to_string()), commit::T(key)],
                                )
                                .await?;
                            }
                        }
                    }
                }
                Publication::Rebuild(states) => {
                    commit::execute(
                        &transaction,
                        "DELETE FROM projection_state_entries WHERE projection_name = ?",
                        vec![commit::T(name.to_string())],
                    )
                    .await?;
                    for (key, state) in states {
                        commit::execute(
                            &transaction,
                            "INSERT INTO projection_state_entries \
                             (projection_name, state_key, state) VALUES (?, ?, ?)",
                            vec![
                                commit::T(name.to_string()),
                                commit::T(key),
                                commit::B(state),
                            ],
                        )
                        .await?;
                    }
                }
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => transaction.commit().await.map_err(commit::storage_error),
            Err(error) => {
                transaction
                    .rollback()
                    .await
                    .map_err(commit::storage_error)?;
                Err(error)
            }
        }
    }
}

/// The write set of one publication; a rebuild replaces every entry.
enum Publication {
    Incremental(Vec<ProjectionWrite>),
    Rebuild(BTreeMap<String, Vec<u8>>),
}

/// Create the version row for a first publication; existing rows are
/// untouched. Shared by the `ProjectionStorePort` publication path and any
/// turso topic-projection checkpoint that later rides this store.
pub(super) async fn ensure_projection_version_row(
    connection: &::turso::Connection,
    name: &str,
) -> Result<(), PortError> {
    commit::execute(
        connection,
        "INSERT INTO projection_state_versions (projection_name) VALUES (?) \
         ON CONFLICT (projection_name) DO NOTHING",
        vec![commit::T(name.to_string())],
    )
    .await
}

/// Read the published version of `name`; `None` when never published.
pub(super) async fn read_projection_version(
    connection: &::turso::Connection,
    name: &str,
) -> Result<Option<ProjectionVersion>, PortError> {
    let rows = commit::query(
        connection,
        "SELECT generation, checkpoint FROM projection_state_versions WHERE projection_name = ?",
        vec![commit::T(name.to_string())],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    Ok(Some(decode_version(row.integer(0)?, row.integer(1)?)?))
}

fn decode_version(generation: i64, checkpoint: i64) -> Result<ProjectionVersion, PortError> {
    Ok(ProjectionVersion {
        generation: u64::try_from(generation)
            .map_err(|error| PortError::Unavailable(error.to_string()))?,
        checkpoint: LedgerPosition(
            u64::try_from(checkpoint).map_err(|error| PortError::Unavailable(error.to_string()))?,
        ),
    })
}

/// Compare-and-swap the published version. A mismatch fails with
/// `PortError::Conflict` and leaves the stored version untouched; the caller
/// holds the surrounding immediate transaction, so the write lock already
/// serializes the read-compare-write sequence.
pub(super) async fn advance_projection_version(
    connection: &::turso::Connection,
    name: &str,
    expected: ProjectionVersion,
    next: ProjectionVersion,
) -> Result<(), PortError> {
    let current = read_projection_version(connection, name)
        .await?
        .unwrap_or(ProjectionVersion {
            generation: 0,
            checkpoint: LedgerPosition::ZERO,
        });
    if current != expected {
        return Err(PortError::Conflict);
    }
    let generation = i64::try_from(next.generation)
        .map_err(|error| PortError::Unavailable(error.to_string()))?;
    let checkpoint = i64::try_from(next.checkpoint.0)
        .map_err(|error| PortError::Unavailable(error.to_string()))?;
    commit::execute(
        connection,
        "UPDATE projection_state_versions SET generation = ?, checkpoint = ? \
         WHERE projection_name = ?",
        vec![
            commit::I(generation),
            commit::I(checkpoint),
            commit::T(name.to_string()),
        ],
    )
    .await
}

#[async_trait]
impl ProjectionStorePort for TursoProjectionStateStore {
    async fn read(&self, name: &str, keys: &[String]) -> Result<ProjectionSnapshot, PortError> {
        // A deferred transaction keeps the version row and the entry rows on
        // one engine snapshot, including when no requested entry exists.
        let mut connection = super::connect(&self.database)?;
        let transaction = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(commit::storage_error)?;
        let snapshot = match read_projection_version(&transaction, name).await? {
            None => ProjectionSnapshot {
                version: ProjectionVersion {
                    generation: 0,
                    checkpoint: LedgerPosition::ZERO,
                },
                states: BTreeMap::new(),
            },
            Some(version) => {
                let mut states = BTreeMap::new();
                if !keys.is_empty() {
                    let rows = commit::query(
                        &transaction,
                        "SELECT state_key, state FROM projection_state_entries \
                         WHERE projection_name = ?",
                        vec![commit::T(name.to_string())],
                    )
                    .await?;
                    for row in rows {
                        let key = row.text(0)?;
                        if keys.iter().any(|requested| requested == &key) {
                            states.insert(key, row.blob(1)?);
                        }
                    }
                }
                ProjectionSnapshot { version, states }
            }
        };
        transaction.commit().await.map_err(commit::storage_error)?;
        Ok(snapshot)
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
        self.publish(name, expected, next, Publication::Incremental(writes))
            .await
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
        self.publish(name, expected, next, Publication::Rebuild(states))
            .await
    }
}
