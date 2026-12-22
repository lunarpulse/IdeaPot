// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Turso account and session adapters; the same Argon2id/SHA-256 rules as the
//! pg backend over the shared `accounts`/`auth_sessions` tables.

use super::commit::{begin_immediate, execute, query, storage_error, B, I, T};
use crate::auth::{
    parse_account_id, password_hash, verify_password_blocking, AccountError, AccountRecord,
    AccountStore, SessionStore,
};
use ideapot_application::ports::PortError;
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    Uuid,
};
use rand::{rngs::OsRng, RngCore};
use std::sync::Arc;

pub struct TursoAccounts {
    database: Arc<::turso::Database>,
}

impl TursoAccounts {
    pub fn new(database: Arc<::turso::Database>) -> Self {
        Self { database }
    }
}

/// unix epoch microseconds from the engine's wall clock (matches the pg
/// adapters' `now()`/`to_timestamp` storage convention).
const NOW_MICROS: &str = "CAST((julianday('now') - 2440587.5)*86400000000 AS INTEGER)";

#[async_trait::async_trait]
impl AccountStore for TursoAccounts {
    async fn create(&self, handle: &str, password: &str) -> Result<AccountRecord, AccountError> {
        let mut connection = super::connect(&self.database)?;
        if let Some(row) = query(
            &connection,
            "SELECT account_id, handle FROM accounts WHERE handle = ?",
            vec![T(handle.to_owned())],
        )
        .await?
        .first()
        {
            return Ok(AccountRecord {
                account_id: parse_account_id(&row.text(0)?)?,
                handle: handle.to_owned(),
                existing: true,
            });
        }

        let account_id = Uuid::now_v7();
        let password = password.to_owned();
        let (salt, encoded_hash) =
            tokio::task::spawn_blocking(move || password_hash(&password)).await??;
        // INSERT OR IGNORE keeps the create-existing-account race resolved by
        // the re-select below, exactly like the pg adapter's ON CONFLICT path.
        let transaction = begin_immediate(&mut connection).await?;
        let outcome: Result<AccountRecord, AccountError> = async {
            execute(
                &transaction,
                &format!(
                    "INSERT OR IGNORE INTO accounts \
                     (account_id, handle, password_salt, password_hash, created_at) \
                     VALUES (?, ?, ?, ?, {NOW_MICROS})"
                ),
                vec![
                    T(account_id.to_string()),
                    T(handle.to_owned()),
                    B(salt),
                    B(encoded_hash),
                ],
            )
            .await?;
            let inserted = query(
                &transaction,
                "SELECT account_id FROM accounts WHERE handle = ?",
                vec![T(handle.to_owned())],
            )
            .await?
            .first()
            .ok_or_else(|| storage_error("inserted account is missing"))?
            .text(0)?;
            Ok(AccountRecord {
                account_id: parse_account_id(&inserted)?,
                handle: handle.to_owned(),
                existing: inserted != account_id.to_string(),
            })
        }
        .await;
        match outcome {
            Ok(record) => {
                transaction.commit().await.map_err(storage_error)?;
                Ok(record)
            }
            Err(error) => {
                transaction.rollback().await.map_err(storage_error)?;
                Err(error.to_string().into())
            }
        }
    }

    async fn reset_password(&self, handle: &str, password: &str) -> Result<Uuid, AccountError> {
        let connection = super::connect(&self.database)?;
        let password = password.to_owned();
        let (salt, encoded_hash) =
            tokio::task::spawn_blocking(move || password_hash(&password)).await??;
        let rows = query(
            &connection,
            "UPDATE accounts SET password_salt = ?, password_hash = ? \
             WHERE handle = ? RETURNING account_id",
            vec![B(salt), B(encoded_hash), T(handle.to_owned())],
        )
        .await?;
        let account_id = rows
            .first()
            .ok_or_else(|| format!("account not found: {handle}"))?
            .text(0)?;
        parse_account_id(&account_id)
    }

    async fn verify_password(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<Option<Uuid>, AccountError> {
        let connection = super::connect(&self.database)?;
        let account = query(
            &connection,
            "SELECT account_id, password_hash FROM accounts WHERE handle = ?",
            vec![T(handle.to_owned())],
        )
        .await?
        .first()
        .map(|row| Ok::<_, AccountError>((parse_account_id(&row.text(0)?)?, row.blob(1)?)))
        .transpose()?;
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || verify_password_blocking(account, password)).await?
    }

    async fn account_id(&self, handle: &str) -> Result<Option<Uuid>, AccountError> {
        let connection = super::connect(&self.database)?;
        query(
            &connection,
            "SELECT account_id FROM accounts WHERE handle = ?",
            vec![T(handle.to_owned())],
        )
        .await?
        .first()
        .map(|row| parse_account_id(&row.text(0)?))
        .transpose()
    }

    async fn handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError> {
        let connection = super::connect(&self.database)?;
        query(
            &connection,
            "SELECT handle FROM accounts WHERE account_id = ?",
            vec![T(account_id.to_string())],
        )
        .await?
        .first()
        .map(|row| Ok::<_, AccountError>(row.text(0)?))
        .transpose()
    }
}

pub struct TursoSessions {
    database: Arc<::turso::Database>,
}

impl TursoSessions {
    pub fn new(database: Arc<::turso::Database>) -> Self {
        Self { database }
    }
}

#[async_trait::async_trait]
impl SessionStore for TursoSessions {
    async fn issue(&self, account_id: Uuid, expires_at_micros: i64) -> Result<String, PortError> {
        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = hex::encode(raw);
        let digest = Sha256::digest(raw);
        execute(
            &super::connect(&self.database)?,
            &format!(
                "INSERT INTO auth_sessions(session_hash, account_id, expires_at, created_at) \
                 VALUES (?, ?, ?, {NOW_MICROS})"
            ),
            vec![
                B(digest.as_slice().to_vec()),
                T(account_id.to_string()),
                I(expires_at_micros),
            ],
        )
        .await?;
        Ok(token)
    }

    async fn resolve(&self, token: &str, now_micros: i64) -> Result<Option<Uuid>, PortError> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(None);
        };
        if raw.len() != 32 {
            return Ok(None);
        }
        let digest = Sha256::digest(&raw);
        let stored = query(
            &super::connect(&self.database)?,
            "SELECT account_id FROM auth_sessions \
             WHERE session_hash = ? AND revoked_at IS NULL AND expires_at > ?",
            vec![B(digest.as_slice().to_vec()), I(now_micros)],
        )
        .await?
        .first()
        .map(|row| row.text(0))
        .transpose()?;
        let Some(raw) = stored else {
            return Ok(None);
        };
        let parsed: Uuid = raw
            .parse()
            .map_err(|_| storage_error("malformed account_id text (expected canonical UUID)"))?;
        if parsed.to_string() != raw {
            return Err(storage_error(
                "malformed account_id text (expected canonical UUID)",
            ));
        }
        Ok(Some(parsed))
    }

    async fn live_until(&self, token: &str, now_micros: i64) -> Result<Option<i64>, PortError> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(None);
        };
        if raw.len() != 32 {
            return Ok(None);
        }
        let digest = Sha256::digest(&raw);
        query(
            &super::connect(&self.database)?,
            "SELECT expires_at FROM auth_sessions \
             WHERE session_hash = ? AND revoked_at IS NULL AND expires_at > ?",
            vec![B(digest.as_slice().to_vec()), I(now_micros)],
        )
        .await?
        .first()
        .map(|row| row.integer(0))
        .transpose()
    }

    async fn revoke(&self, token: &str) -> Result<bool, PortError> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(false);
        };
        if raw.len() != 32 {
            return Ok(false);
        }
        let digest = Sha256::digest(&raw);
        let revoked = query(
            &super::connect(&self.database)?,
            &format!(
                "UPDATE auth_sessions SET revoked_at = {NOW_MICROS} \
                 WHERE session_hash = ? AND revoked_at IS NULL RETURNING 1"
            ),
            vec![B(digest.as_slice().to_vec())],
        )
        .await?;
        Ok(!revoked.is_empty())
    }
}
