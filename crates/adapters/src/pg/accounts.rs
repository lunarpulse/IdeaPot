// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Administrator-managed local accounts with Argon2id password hashes.

use argon2::{
    password_hash::{PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use ideapot_kernel::Uuid;
use sqlx::PgPool;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub account_id: Uuid,
    pub handle: String,
    pub existing: bool,
}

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
    ) -> Result<AccountRecord, Box<dyn std::error::Error + Send + Sync>> {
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
    pub async fn reset_password(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<Uuid, Box<dyn std::error::Error + Send + Sync>> {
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
    ) -> Result<Option<Uuid>, Box<dyn std::error::Error + Send + Sync>> {
        let account = sqlx::query_as::<_, (String, Vec<u8>)>(
            "SELECT account_id, password_hash FROM accounts WHERE handle = $1",
        )
        .bind(handle)
        .fetch_optional(&self.pool)
        .await?
        .map(|(raw, password_hash): (String, Vec<u8>)| {
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>((
                parse_account_id(&raw)?,
                password_hash,
            ))
        })
        .transpose()?;
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || verify_password_blocking(account, password)).await?
    }
}

/// Parse a uuid-valued TEXT column (AD-2/AD-12 canonical lowercase-hyphen form).
fn parse_account_id(raw: &str) -> Result<Uuid, Box<dyn std::error::Error + Send + Sync>> {
    let parsed: Uuid = raw
        .parse()
        .map_err(|_| format!("malformed account_id text (expected canonical UUID): {raw}"))?;
    if parsed.to_string() != raw {
        return Err(format!("malformed account_id text (expected canonical UUID): {raw}").into());
    }
    Ok(parsed)
}

fn verify_password_blocking(
    account: Option<(Uuid, Vec<u8>)>,
    password: String,
) -> Result<Option<Uuid>, Box<dyn std::error::Error + Send + Sync>> {
    // Always pay the dummy hash's one-time initialization cost on this worker,
    // regardless of whether the requested account exists.
    let dummy_hash = dummy_password_hash()?;
    let (account_id, encoded_hash) = match account.as_ref() {
        Some((account_id, encoded_hash)) => (Some(*account_id), encoded_hash.as_slice()),
        None => (None, dummy_hash),
    };
    let parsed = argon2::password_hash::PasswordHash::new(std::str::from_utf8(encoded_hash)?)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let valid = Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok();
    Ok(account_id.filter(|_| valid))
}

fn dummy_password_hash() -> Result<&'static [u8], Box<dyn std::error::Error + Send + Sync>> {
    use std::sync::LazyLock;
    static HASH: LazyLock<Result<Vec<u8>, String>> = LazyLock::new(|| {
        let salt =
            SaltString::encode_b64(b"ideapot-dummy-salt").map_err(|error| error.to_string())?;
        let hash = Argon2::default()
            .hash_password(b"not-a-real-account-password", &salt)
            .map_err(|error| error.to_string())?
            .to_string()
            .into_bytes();
        Ok(hash)
    });
    HASH.as_ref()
        .map(Vec::as_slice)
        .map_err(|error| std::io::Error::other(error.clone()).into())
}

fn password_hash(
    password: &str,
) -> Result<(Vec<u8>, Vec<u8>), Box<dyn std::error::Error + Send + Sync>> {
    let random_salt = Uuid::new_v4();
    let salt = SaltString::encode_b64(random_salt.as_bytes())
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let encoded = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .to_string();
    Ok((salt.as_str().as_bytes().to_vec(), encoded.into_bytes()))
}
