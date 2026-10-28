// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Local development backend; runtime composition supports shared-file processes.
mod accounts;
mod commit;
mod ledger;
mod ledger_writer;
mod legacy_upgrade;
mod projection_state;
mod topic_store;
pub use accounts::{TursoAccounts, TursoSessions};
pub use commit::TursoCommit;
use ideapot_application::ports::{workbench_topic_of, PortError};
pub use ledger::TursoLedger;
pub use ledger_writer::TursoLedgerWriter;
pub use projection_state::TursoProjectionStateStore;
use std::sync::Arc;
use std::time::Duration;
pub use topic_store::TursoTopicStore;

pub fn connect(database: &::turso::Database) -> Result<::turso::Connection, PortError> {
    let connection = database.connect().map_err(commit::storage_error)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(commit::storage_error)?;
    Ok(connection)
}

/// Apply DDL outside transactions (BEGIN CONCURRENT rejects DDL).
pub async fn migrate(database: &::turso::Database) -> Result<(), PortError> {
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0001_commit_ledger.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0002_topic_workbench.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0003_projection_state.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0004_dev_runtime.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0005_material_attachment.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0006_attachment_reservation.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    // Files written by the first adapter (f003219) still carry numeric event
    // ids and the old payload/hash encoding; upgrade them atomically before
    // the attribution backfill reads `events` through the current codec.
    legacy_upgrade::upgrade(database).await?;
    backfill_topic_attribution(database).await?;
    Ok(())
}

/// Open the shared development database file. The registered e2e suite drives
/// the CLI as a separate process while the server serves, so the dev runtime
/// opts into the engine's WAL multiprocess coordination: the default WAL mode
/// refuses a second process's open outright, while this mode gives readers
/// cross-process visibility and serializes writers through the shared WAL
/// locks plus the connect-time busy timeout. Every process that opens the dev
/// database must use this constructor — mixing modes can read stale state.
pub async fn open_dev_database(path: &str) -> Result<Arc<::turso::Database>, PortError> {
    // WAL and shared-memory sidecars must use the same pathname in every
    // process, including callers that reach the database through a symlink.
    let canonical = match std::fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Create without truncation before resolving a new database.
            // The OS also follows a dangling file symlink to its new target.
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)
                .map_err(commit::storage_error)?;
            std::fs::canonicalize(path).map_err(commit::storage_error)?
        }
        Err(error) => return Err(commit::storage_error(error)),
    };
    let path = canonical
        .to_str()
        .ok_or_else(|| commit::storage_error("database path is not UTF-8"))?;
    let database = ::turso::Builder::new_local(path)
        .experimental_multiprocess_wal(true)
        .build()
        .await
        .map_err(commit::storage_error)?;
    Ok(Arc::new(database))
}

/// Backfill stream → workbench topic attribution for databases populated
/// before 0002 created the table. The membership rule (`workbench_topic_of`)
/// is a typed match over more than twenty event variants whose topic ids
/// live inside the stored JSON payload, so it cannot be fully expressed in
/// portable SQL; instead replay stored events in ledger order and apply the
/// same first-wins / MAX-position upsert the commit path uses. The result is
/// derived purely from `events`, so reruns (and runs on already-backfilled
/// databases) are idempotent and never reassign a topic.
// Stored ledger metadata is open JSON shared with ledger_codec; same scoped
// allow as there.
#[allow(clippy::disallowed_types)]
async fn backfill_topic_attribution(database: &::turso::Database) -> Result<(), PortError> {
    let connection = connect(database)?;
    let rows = commit::query(
        &connection,
        "SELECT sequence_number,stream_id,event_type,metadata FROM events ORDER BY sequence_number",
        vec![],
    )
    .await?;
    for row in rows {
        let metadata: serde_json::Value =
            serde_json::from_str(&row.text(3)?).map_err(commit::storage_error)?;
        let event = crate::ledger_codec::reconstruct_event(&row.text(2)?, &metadata)
            .map_err(commit::storage_error)?;
        let Some(topic_id) = workbench_topic_of(&event) else {
            continue;
        };
        commit::execute(
            &connection,
            "INSERT INTO topic_workbench_stream_projection(stream_id,topic_id,ledger_position) VALUES (?,?,?) \
             ON CONFLICT(stream_id) DO UPDATE SET ledger_position = MAX(topic_workbench_stream_projection.ledger_position, excluded.ledger_position)",
            vec![
                commit::T(row.text(1)?),
                commit::T(topic_id.to_string()),
                commit::I(row.integer(0)?),
            ],
        )
        .await?;
    }
    Ok(())
}
