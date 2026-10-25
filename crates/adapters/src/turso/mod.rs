// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Single-process local development backend. Construct readers from the commit
//! adapter so every participant shares the same commit-safe ordering barrier.
mod commit;
mod ledger;
pub use commit::TursoCommit;
use ideapot_application::ports::PortError;
pub use ledger::TursoLedger;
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
    Ok(())
}
