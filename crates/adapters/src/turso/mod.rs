// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Local development backend; runtime composition supports shared-file processes.
mod accounts;
mod answer_receipts;
pub(crate) mod commit;
mod ledger;
mod ledger_writer;
mod legacy_upgrade;
mod offloaded;
mod projection_state;
mod topic_store;
pub use accounts::{TursoAccounts, TursoSessions};
pub use commit::TursoCommit;
use ideapot_application::ports::{workbench_topic_of, PortError};
pub use ledger::TursoLedger;
pub use ledger_writer::TursoLedgerWriter;
pub use offloaded::Offloaded;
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
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0008_data_processing_keys.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0009_content_erasure.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0010_deletion_retention.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0012_blob_store_binding.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    connect(database)?
        .execute_batch(include_str!(
            "../../../../migrations-turso/0014_events_event_type_index.sql"
        ))
        .await
        .map_err(commit::storage_error)?;
    reservation_target(database).await?;
    upload_put_unsettled(database).await?;
    seed_data_processing_keys(database).await?;
    version_material_attachment(database).await?;
    // Files written by the first adapter (f003219) still carry numeric event
    // ids and the old payload/hash encoding; upgrade them atomically before
    // the attribution backfill reads `events` through the current codec.
    legacy_upgrade::upgrade(database).await?;
    // Receipts of private questions and share summaries that an earlier
    // release stored with their answer inline (8.24); they name their output
    // from the events the upgrade above has just made readable.
    answer_receipts::convert(database).await?;
    backfill_topic_attribution(database).await?;
    Ok(())
}

/// Cutover from the earlier list-shaped approval: the LAST list (the one the
/// earlier code honoured) seeds each listed topic as version 1 of its key;
/// earlier lists stay ledger history and grant nothing. Mirrors PG 0019. It
/// only seeds an empty key table: any key row means the cutover already ran
/// or keyed approvals exist, and rerunning never touches them.
async fn seed_data_processing_keys(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = connect(database)?;
    let transaction = commit::begin_immediate(&mut connection).await?;
    let outcome = async {
        if !commit::query(
            &transaction,
            "SELECT 1 FROM data_processing_key_approval LIMIT 1",
            vec![],
        )
        .await?
        .is_empty()
        {
            return Ok(());
        }
        let rows = commit::query(
            &transaction,
            "SELECT provider, purpose, model_id, store_responses, hosted_tools, approver_id, \
                    approved_topic_ids, ledger_position \
             FROM data_processing_approval ORDER BY ledger_position DESC LIMIT 1",
            vec![],
        )
        .await?;
        let Some(row) = rows.first() else {
            return Ok(());
        };
        let topics: Vec<String> =
            serde_json::from_str(&row.text(6)?).map_err(commit::storage_error)?;
        for topic_id in topics {
            commit::execute(
                &transaction,
                "INSERT INTO data_processing_key_approval \
                 (topic_id, provider, purpose, model_id, store_responses, hosted_tools, \
                  approver_id, version, ledger_position) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?) \
                 ON CONFLICT (topic_id, provider, purpose) DO NOTHING",
                vec![
                    commit::T(topic_id),
                    commit::T(row.text(0)?),
                    commit::T(row.text(1)?),
                    commit::T(row.text(2)?),
                    commit::I(row.integer(3)?),
                    commit::T(row.text(4)?),
                    commit::T(row.text(5)?),
                    commit::I(row.integer(7)?),
                ],
            )
            .await?;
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

/// Apply 0007 (the `(material_id, version)` rebuild of `material_attachment`)
/// once: the table rebuild is not re-runnable, so it runs only while the
/// table lacks the `version` column, and the check and the rebuild share one
/// IMMEDIATE transaction so concurrent openers apply it exactly once and a
/// failure leaves the 0005 table and its rows unchanged.
async fn version_material_attachment(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = connect(database)?;
    let transaction = commit::begin_immediate(&mut connection).await?;
    let outcome = async {
        let columns = commit::query(
            &transaction,
            "PRAGMA table_info(material_attachment)",
            vec![],
        )
        .await?;
        for column in &columns {
            if column.text(1)? == "version" {
                return Ok(());
            }
        }
        transaction
            .execute_batch(include_str!(
                "../../../../migrations-turso/0007_material_attachment_version.sql"
            ))
            .await
            .map_err(commit::storage_error)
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

/// Apply 0011 (the `target_material_id` column of `attachment_reservation`)
/// once: adding a column is not re-runnable, so it runs only while the table
/// lacks the column, and the check and the change share one IMMEDIATE
/// transaction so concurrent openers apply it exactly once.
async fn reservation_target(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = connect(database)?;
    let transaction = commit::begin_immediate(&mut connection).await?;
    let outcome = async {
        let columns = commit::query(
            &transaction,
            "PRAGMA table_info(attachment_reservation)",
            vec![],
        )
        .await?;
        for column in &columns {
            if column.text(1)? == "target_material_id" {
                return Ok(());
            }
        }
        transaction
            .execute_batch(include_str!(
                "../../../../migrations-turso/0011_reservation_target.sql"
            ))
            .await
            .map_err(commit::storage_error)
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

/// Runs `0013_upload_put_unsettled.sql` once: the file backfills markers, so a
/// second run would mark settled uploads again.
async fn upload_put_unsettled(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = connect(database)?;
    let transaction = commit::begin_immediate(&mut connection).await?;
    let outcome = async {
        let columns = commit::query(
            &transaction,
            "PRAGMA table_info(attachment_put_unsettled)",
            vec![],
        )
        .await?;
        if !columns.is_empty() {
            return Ok(());
        }
        transaction
            .execute_batch(include_str!(
                "../../../../migrations-turso/0013_upload_put_unsettled.sql"
            ))
            .await
            .map_err(commit::storage_error)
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

/// Open an existing development database for reading only, in the same
/// multiprocess WAL mode as [`open_dev_database`]. The engine opens it
/// read-only without the create flag, so a file that disappears or is renamed
/// away before the open is an error and no empty database is left behind.
pub async fn open_existing_database_read_only(
    path: &str,
) -> Result<Arc<::turso::Database>, PortError> {
    let canonical = std::fs::canonicalize(path).map_err(commit::storage_error)?;
    let path = canonical
        .to_str()
        .ok_or_else(|| commit::storage_error("database path is not UTF-8"))?;
    let database = ::turso::Builder::new_local(path)
        .experimental_multiprocess_wal(true)
        .read_only(true)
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
        if matches!(
            &event,
            ideapot_application::DomainEvent::ArtifactLinkedToTopic(_)
                | ideapot_application::DomainEvent::ArtifactImpactRecorded(_)
        ) {
            continue;
        }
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
