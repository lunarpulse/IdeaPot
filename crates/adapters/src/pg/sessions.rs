// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-side sessions. Only SHA-256 token digests are persisted.

use crate::auth::SessionStore;
use ideapot_application::ports::PortError;
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    Uuid,
};
use rand::{rngs::OsRng, RngCore};
use sqlx::PgPool;

pub struct PgSessions {
    pool: PgPool,
}

impl PgSessions {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn storage_error(error: sqlx::Error) -> PortError {
        PortError::Unavailable(error.to_string())
    }
}

#[async_trait::async_trait]
impl SessionStore for PgSessions {
    /// Issue an opaque 256-bit session token with the given absolute expiry.
    async fn issue(&self, account_id: Uuid, expires_at_micros: i64) -> Result<String, PortError> {
        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = hex::encode(raw);
        let digest = Sha256::digest(raw);
        sqlx::query(
            "INSERT INTO auth_sessions(session_hash, account_id, expires_at) \
             VALUES ($1, $2, to_timestamp($3::double precision / 1000000.0))",
        )
        .bind(digest.as_slice())
        .bind(account_id.to_string())
        .bind(expires_at_micros)
        .execute(&self.pool)
        .await
        .map_err(Self::storage_error)?;
        Ok(token)
    }

    /// Resolve a live session token to its account. Malformed tokens fail closed.
    async fn resolve(&self, token: &str, now_micros: i64) -> Result<Option<Uuid>, PortError> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(None);
        };
        if raw.len() != 32 {
            return Ok(None);
        }
        let digest = Sha256::digest(&raw);
        let stored = sqlx::query_scalar::<_, String>(
            "SELECT account_id FROM auth_sessions \
             WHERE session_hash = $1 AND revoked_at IS NULL \
             AND expires_at > to_timestamp($2::double precision / 1000000.0)",
        )
        .bind(digest.as_slice())
        .bind(now_micros)
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::storage_error)?;
        let Some(raw) = stored else {
            return Ok(None);
        };
        let parsed: Uuid = raw.parse().map_err(|_| {
            PortError::Unavailable("malformed account_id text (expected canonical UUID)".into())
        })?;
        if parsed.to_string() != raw {
            return Err(PortError::Unavailable(
                "malformed account_id text (expected canonical UUID)".into(),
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
        sqlx::query_scalar::<_, i64>(
            "SELECT (EXTRACT(EPOCH FROM expires_at) * 1000000)::bigint FROM auth_sessions \
             WHERE session_hash = $1 AND revoked_at IS NULL \
             AND expires_at > to_timestamp($2::double precision / 1000000.0)",
        )
        .bind(digest.as_slice())
        .bind(now_micros)
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::storage_error)
    }

    /// Revoke a session without exposing or storing its bearer token.
    async fn revoke(&self, token: &str) -> Result<bool, PortError> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(false);
        };
        if raw.len() != 32 {
            return Ok(false);
        }
        let digest = Sha256::digest(&raw);
        let result = sqlx::query(
            "UPDATE auth_sessions SET revoked_at = now() \
             WHERE session_hash = $1 AND revoked_at IS NULL",
        )
        .bind(digest.as_slice())
        .execute(&self.pool)
        .await
        .map_err(Self::storage_error)?;
        Ok(result.rows_affected() == 1)
    }
}
