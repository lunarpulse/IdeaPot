// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Shared, serialized PostgreSQL migration entry point.

use sqlx::{migrate::Migrator, PgPool};

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");
const MIGRATION_LOCK: i64 = 0x4944_4541_504f_5401;

/// Apply all repository migrations while holding a database-wide advisory lock.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut connection = pool
        .acquire()
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK)
        .execute(&mut *connection)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute)?;
    let result = MIGRATOR.run(&mut *connection).await;
    let unlock = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(MIGRATION_LOCK)
        .execute(&mut *connection)
        .await
        .map_err(sqlx::migrate::MigrateError::Execute);
    result?;
    unlock?;
    Ok(())
}
