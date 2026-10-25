// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Server-side sessions. Only SHA-256 token digests are persisted.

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

    /// Issue an opaque 256-bit session token with the given absolute expiry.
    pub async fn issue(
        &self,
        account_id: Uuid,
        expires_at_micros: i64,
    ) -> Result<String, sqlx::Error> {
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
        .await?;
        Ok(token)
    }

    /// Resolve a live session token to its account. Malformed tokens fail closed.
    pub async fn resolve(&self, token: &str, now_micros: i64) -> Result<Option<Uuid>, sqlx::Error> {
        let Ok(raw) = hex::decode(token) else {
            return Ok(None);
        };
        if raw.len() != 32 {
            return Ok(None);
        }
        let digest = Sha256::digest(&raw);
        sqlx::query_scalar::<_, String>(
            "SELECT account_id FROM auth_sessions \
             WHERE session_hash = $1 AND revoked_at IS NULL \
             AND expires_at > to_timestamp($2::double precision / 1000000.0)",
        )
        .bind(digest.as_slice())
        .bind(now_micros)
        .fetch_optional(&self.pool)
        .await?
        .map(|raw| {
            let parsed: Uuid = raw.parse().map_err(|e| {
                sqlx::Error::Configuration(
                    format!("malformed account_id text (expected canonical UUID): {e}").into(),
                )
            })?;
            if parsed.to_string() != raw {
                return Err(sqlx::Error::Configuration(
                    "malformed account_id text (expected canonical UUID)".into(),
                ));
            }
            Ok(parsed)
        })
        .transpose()
    }

    /// Revoke a session without exposing or storing its bearer token.
    pub async fn revoke(&self, token: &str) -> Result<bool, sqlx::Error> {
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
        .await?;
        Ok(result.rows_affected() == 1)
    }
}
