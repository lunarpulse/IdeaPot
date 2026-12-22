// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Account and session storage shared by the pg and turso backends.
//!
//! The auth platform is not one of AD-12's persistence ports, but the server
//! and the CLI must reach the same accounts and sessions on either backend,
//! so the adapters crate owns the two small contracts here and every adapter
//! family implements them.

use ideapot_application::ports::PortError;
use ideapot_kernel::Uuid;

/// Account administration failures carry the storage's own error detail.
pub type AccountError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub account_id: Uuid,
    pub handle: String,
    pub existing: bool,
}

/// Administrator-managed local accounts with Argon2id password hashes.
#[async_trait::async_trait]
pub trait AccountStore: Send + Sync {
    /// Create an account, leaving an existing account untouched.
    async fn create(&self, handle: &str, password: &str) -> Result<AccountRecord, AccountError>;
    /// Replace the password for an existing account.
    async fn reset_password(&self, handle: &str, password: &str) -> Result<Uuid, AccountError>;
    /// Verify a password and return its account id. Missing handles take the
    /// same Argon2id verification path as existing handles.
    async fn verify_password(
        &self,
        handle: &str,
        password: &str,
    ) -> Result<Option<Uuid>, AccountError>;
    /// Resolve an existing handle to its account id without a password.
    async fn account_id(&self, handle: &str) -> Result<Option<Uuid>, AccountError>;
    /// Resolve an account id to its handle (read-only inverse of `account_id`).
    async fn handle(&self, account_id: Uuid) -> Result<Option<String>, AccountError>;
}

/// Server-side sessions. Only SHA-256 token digests are persisted.
#[async_trait::async_trait]
pub trait SessionStore: Send + Sync {
    /// Issue an opaque 256-bit session token with the given absolute expiry.
    async fn issue(&self, account_id: Uuid, expires_at_micros: i64) -> Result<String, PortError>;
    /// Resolve a live session token to its account. Malformed tokens fail closed.
    async fn resolve(&self, token: &str, now_micros: i64) -> Result<Option<Uuid>, PortError>;
    /// Absolute expiry of a session that is live (not revoked, not expired) at
    /// `now_micros`; `None` otherwise. Lets a caller that waited on this read
    /// compare the expiry with the clock at the moment it acts.
    async fn live_until(&self, token: &str, now_micros: i64) -> Result<Option<i64>, PortError>;
    /// Revoke a session without exposing or storing its bearer token.
    async fn revoke(&self, token: &str) -> Result<bool, PortError>;
}

/// Parse a uuid-valued TEXT column (AD-2/AD-12 canonical lowercase-hyphen form).
#[cfg(any(feature = "pg", feature = "turso"))]
pub(crate) fn parse_account_id(raw: &str) -> Result<Uuid, AccountError> {
    let parsed: Uuid = raw
        .parse()
        .map_err(|_| format!("malformed account_id text (expected canonical UUID): {raw}"))?;
    if parsed.to_string() != raw {
        return Err(format!("malformed account_id text (expected canonical UUID): {raw}").into());
    }
    Ok(parsed)
}

#[cfg(any(feature = "pg", feature = "turso"))]
pub(crate) fn verify_password_blocking(
    account: Option<(Uuid, Vec<u8>)>,
    password: String,
) -> Result<Option<Uuid>, AccountError> {
    use argon2::PasswordVerifier;
    // Always pay the dummy hash's one-time initialization cost on this worker,
    // regardless of whether the requested account exists.
    let dummy_hash = dummy_password_hash()?;
    let (account_id, encoded_hash) = match account.as_ref() {
        Some((account_id, encoded_hash)) => (Some(*account_id), encoded_hash.as_slice()),
        None => (None, dummy_hash),
    };
    let parsed = argon2::password_hash::PasswordHash::new(std::str::from_utf8(encoded_hash)?)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let valid = argon2::Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok();
    Ok(account_id.filter(|_| valid))
}

#[cfg(any(feature = "pg", feature = "turso"))]
pub(crate) fn dummy_password_hash() -> Result<&'static [u8], AccountError> {
    use argon2::password_hash::PasswordHasher;
    use std::sync::LazyLock;
    static HASH: LazyLock<Result<Vec<u8>, String>> = LazyLock::new(|| {
        let salt = argon2::password_hash::SaltString::encode_b64(b"ideapot-dummy-salt")
            .map_err(|error| error.to_string())?;
        let hash = argon2::Argon2::default()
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

#[cfg(any(feature = "pg", feature = "turso"))]
pub(crate) fn password_hash(password: &str) -> Result<(Vec<u8>, Vec<u8>), AccountError> {
    use argon2::password_hash::PasswordHasher;
    let random_salt = Uuid::new_v4();
    let salt = argon2::password_hash::SaltString::encode_b64(random_salt.as_bytes())
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let encoded = argon2::Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .to_string();
    Ok((salt.as_str().as_bytes().to_vec(), encoded.into_bytes()))
}
