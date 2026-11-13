// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Administrator-managed local accounts with Argon2id password hashes.

use crate::auth::{
    parse_account_id, password_hash, verify_password_blocking, AccountError, AccountRecord,
    AccountStore,
};
use ideapot_kernel::Uuid;
use sqlx::PgPool;

/// PostgreSQL account administration. Plaintext passwords are never persisted.
pub struct PgAccounts {
    pool: PgPool,
}

impl PgAccounts {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Create an account, leaving an existing account untouched.
    pub async fn create(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<AccountRecord, AccountError> {
        if let Some(account_id) =
            sqlx::query_scalar::<_, String>("SELECT account_id FROM accounts WHERE handle = $1")
                .bind(handle)
                .fetch_optional(&self.pool)
                .await?
                .map(|raw| parse_account_id(&raw))
                .transpose()?
        {
            return Ok(AccountRecord {
                account_id,
                handle: handle.to_owned(),
                existing: true,
            });
        }

        let account_id = Uuid::now_v7();
        let password = password.to_owned();
        let (salt, encoded_hash) =
            tokio::task::spawn_blocking(move || password_hash(&password)).await??;
        let inserted = sqlx::query_scalar::<_, String>(
            "INSERT INTO accounts(account_id, handle, password_salt, password_hash) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (handle) DO NOTHING RETURNING account_id",
        )
        .bind(account_id.to_string())
        .bind(handle)
        .bind(salt)
        .bind(encoded_hash)
        .fetch_optional(&self.pool)
        .await?;

        let (account_id, existing) = match inserted {
            Some(account_id) => (parse_account_id(&account_id)?, false),
            None => {
                let id = sqlx::query_scalar::<_, String>(
                    "SELECT account_id FROM accounts WHERE handle = $1",
                )
                .bind(handle)
                .fetch_one(&self.pool)
                .await?;
                (parse_account_id(&id)?, true)
            }
        };
        Ok(AccountRecord {
            account_id,
            handle: handle.to_owned(),
            existing,
        })
    }

    /// Replace the password for an existing account.
    pub async fn reset_password(&self, handle: &str, password: &str) -> Result<Uuid, AccountError> {
        let password = password.to_owned();
        let (salt, encoded_hash) =
            tokio::task::spawn_blocking(move || password_hash(&password)).await??;
        let account_id = sqlx::query_scalar::<_, String>(
            "UPDATE accounts SET password_salt = $2, password_hash = $3 \
             WHERE handle = $1 RETURNING account_id",
        )
        .bind(handle)
        .bind(salt)
        .bind(encoded_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| format!("account not found: {handle}"))?;
        parse_account_id(&account_id)
    }

    /// Verify a password and return its account id. Missing handles take the
    /// same Argon2id verification path as existing handles.
    pub async fn verify_password(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<Option<Uuid>, AccountError> {
        let account = sqlx::query_as::<_, (String, Vec<u8>)>(
            "SELECT account_id, password_hash FROM accounts WHERE handle = $1",
        )
        .bind(handle)
        .fetch_optional(&self.pool)
        .await?
        .map(|(raw, password_hash): (String, Vec<u8>)| {
            Ok::<_, AccountError>((parse_account_id(&raw)?, password_hash))
        })
        .transpose()?;
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || verify_password_blocking(account, password)).await?
    }

    /// Resolve an existing handle to its account id without a password.
    pub async fn account_id(&self, handle: &str) -> Result<Option<Uuid>, AccountError> {
        sqlx::query_scalar::<_, String>("SELECT account_id FROM accounts WHERE handle = $1")
            .bind(handle)
            .fetch_optional(&self.pool)
            .await?
            .map(|raw| parse_account_id(&raw))
            .transpose()
    }

    /// Resolve an account id to its handle.
    pub async fn handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError> {
        Ok(
            sqlx::query_scalar::<_, String>("SELECT handle FROM accounts WHERE account_id = $1")
                .bind(account_id.to_string())
                .fetch_optional(&self.pool)
                .await?,
        )
    }
}

#[async_trait::async_trait]
impl AccountStore for PgAccounts {
    async fn create(&self, handle: &str, password: &str) -> Result<AccountRecord, AccountError> {
        PgAccounts::create(self, handle, password).await
    }
    async fn reset_password(&self, handle: &str, password: &str) -> Result<Uuid, AccountError> {
        PgAccounts::reset_password(self, handle, password).await
    }
    async fn verify_password(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<Option<Uuid>, AccountError> {
        PgAccounts::verify_password(self, handle, password).await
    }
    async fn account_id(&self, handle: &str) -> Result<Option<Uuid>, AccountError> {
        PgAccounts::account_id(self, handle).await
    }
    async fn handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError> {
        PgAccounts::handle(self, account_id).await
    }
}
