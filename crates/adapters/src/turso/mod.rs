// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Single-process local development backend. Construct readers from the commit
mod commit;
mod ledger;
mod projection_state;
pub use commit::TursoCommit;
use ideapot_application::ports::{workbench_topic_of, PortError};
pub use ledger::TursoLedger;
pub use projection_state::TursoProjectionStateStore;
use std::time::Duration;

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
    backfill_topic_attribution(database).await?;
    Ok(())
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
