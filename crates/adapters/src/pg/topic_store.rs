// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic commit adapter for OpenTopic events and versioned content.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use ideapot_application::{
    ports::{CommitPort, ContentStorePort, TopicCommitError},
    ContentRef,
};
use ideapot_kernel::{hashchain::ActorKind, Uuid};
use rand::{rngs::OsRng, RngCore};
use serde::Deserialize;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

use super::ledger::{PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS};

pub struct PgTopicStore {
    pool: PgPool,
    cursor_key: [u8; 32],
}

impl PgTopicStore {
    pub fn new(pool: PgPool, cursor_key: [u8; 32]) -> Self {
        Self { pool, cursor_key }
    }

    pub fn from_env(pool: PgPool) -> Result<Self, Box<dyn std::error::Error>> {
        let encoded = std::env::var("CURSOR_KEY")?;
        let bytes = hex::decode(encoded)?;
        let cursor_key: [u8; 32] = bytes
            .try_into()
            .map_err(|_| "CURSOR_KEY must contain exactly 32 bytes encoded as hex")?;
        Ok(Self::new(pool, cursor_key))
    }

    fn cursor_token(&self, position: i64) -> Result<String, TopicCommitError> {
        let cipher = ChaCha20Poly1305::new((&self.cursor_key).into());
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce), position.to_be_bytes().as_slice())
            .map_err(|_| TopicCommitError::Storage("cursor encryption failed".to_owned()))?;
        let mut token = Vec::with_capacity(nonce.len() + ciphertext.len());
        token.extend_from_slice(&nonce);
        token.extend_from_slice(&ciphertext);
        Ok(URL_SAFE_NO_PAD.encode(token))
    }
    fn receipt(
        result_bytes: Vec<u8>,
        sequence_numbers: Vec<i64>,
        cursor_tokens: Vec<String>,
    ) -> ideapot_application::CommitReceipt {
        ideapot_application::CommitReceipt {
            result_bytes,
            sequence_numbers,
            cursor_tokens,
        }
    }

    fn decode_receipt(
        &self,
        row: Option<PgRow>,
        request_digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, TopicCommitError> {
        let Some(row) = row else { return Ok(None) };
        let stored_digest: Vec<u8> = row.get("request_digest");
        if stored_digest.as_slice() != request_digest.as_slice() {
            return Err(TopicCommitError::Conflict);
        }
        Ok(Some(Self::receipt(
            row.get("result_bytes"),
            row.get("sequence_numbers"),
            row.get("cursor_tokens"),
        )))
    }
}

#[async_trait::async_trait]
impl CommitPort for PgTopicStore {
    async fn lookup_idempotent(
        &self,
        key: &ideapot_application::IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, TopicCommitError> {
        let row = sqlx::query(
            "SELECT request_digest, result_bytes, sequence_numbers, cursor_tokens \
             FROM command_idempotency \
             WHERE principal_id = $1 AND command_type = $2 \
               AND scope_marker = $3 AND idempotency_key = $4",
        )
        .bind(key.principal_id)
        .bind(&key.command_type)
        .bind(&key.scope_marker)
        .bind(key.key)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_error)?;
        self.decode_receipt(row, request_digest)
    }

    async fn commit(
        &self,
        batch: ideapot_application::CommitBatch,
    ) -> Result<ideapot_application::CommitReceipt, TopicCommitError> {
        use std::collections::HashMap;

        use ideapot_application::DomainEvent;
        use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash};

        let mut tx = self.pool.begin().await.map_err(storage_error)?;
        // Use READ COMMITTED so statements after acquiring the ordering barrier
        // see commits made by a request we waited behind.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;

        let duplicate = sqlx::query(
            "SELECT request_digest, result_bytes, sequence_numbers, cursor_tokens \
             FROM command_idempotency \
             WHERE principal_id = $1 AND command_type = $2 \
               AND scope_marker = $3 AND idempotency_key = $4",
        )
        .bind(batch.idempotency.key.principal_id)
        .bind(&batch.idempotency.key.command_type)
        .bind(&batch.idempotency.key.scope_marker)
        .bind(batch.idempotency.key.key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage_error)?;
        if let Some(receipt) = self.decode_receipt(duplicate, batch.idempotency.request_digest)? {
            tx.rollback().await.map_err(storage_error)?;
            return Ok(receipt);
        }

        let mut expected = HashMap::with_capacity(batch.expected_versions.len());
        for version in &batch.expected_versions {
            if expected
                .insert(version.stream_id, version.version)
                .is_some()
            {
                return Err(TopicCommitError::Conflict);
            }
        }
        let mut versions = HashMap::with_capacity(expected.len());
        let mut tails = HashMap::with_capacity(expected.len());
        for (stream_id, expected_version) in &expected {
            let current: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = $1",
            )
            .bind(stream_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;
            let actual = u64::try_from(current).map_err(storage_error)?;
            if actual != *expected_version {
                return Err(TopicCommitError::Conflict);
            }
            let tail = if actual == 0 {
                genesis_prev_hash()
            } else {
                let bytes: Vec<u8> = sqlx::query_scalar(
                    "SELECT event_hash FROM events WHERE stream_id = $1 \
                     ORDER BY stream_version DESC LIMIT 1",
                )
                .bind(stream_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(storage_error)?;
                let mut hash = [0_u8; 32];
                if bytes.len() != hash.len() {
                    return Err(TopicCommitError::Storage(
                        "invalid stream tail hash length".to_owned(),
                    ));
                }
                hash.copy_from_slice(&bytes);
                ideapot_kernel::canonical::Hash::from_bytes(hash)
            };
            versions.insert(*stream_id, actual);
            tails.insert(*stream_id, tail);
        }
        if batch
            .events
            .iter()
            .any(|event| !expected.contains_key(&event.header.stream_id))
        {
            return Err(TopicCommitError::Conflict);
        }
        for write in &batch.content_writes {
            sqlx::query("INSERT INTO topic_content(content_id, version, body) VALUES ($1, $2, $3)")
                .bind(write.reference.content_id)
                .bind(i64::try_from(write.reference.version).map_err(storage_error)?)
                .bind(&write.body)
                .execute(&mut *tx)
                .await
                .map_err(storage_error)?;
        }

        let mut sequence_numbers = Vec::with_capacity(batch.events.len());
        for event in &batch.events {
            let stream_id = event.header.stream_id;
            let stream_version = versions
                .get_mut(&stream_id)
                .ok_or(TopicCommitError::Conflict)?;
            *stream_version += 1;
            let previous_hash = tails
                .get(&stream_id)
                .copied()
                .ok_or(TopicCommitError::Conflict)?;
            let current_hash = event_hash(&previous_hash, &event.header);
            tails.insert(stream_id, current_hash);
            let metadata = serde_json::json!({
                "event": crate::event_wire::domain_event_payload(&event.event)
                    .map_err(TopicCommitError::Storage)?,
                "event_id": event.header.event_id,
                "causation_id": batch.idempotency.key.key,
                "correlation_id": batch.idempotency.key.key,
                "recorded_at_micros": true,
            });
            let row = sqlx::query(
                "INSERT INTO events \
                 (stream_id, stream_version, schema_version, event_type, command_id, \
                  actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                         to_timestamp($12::numeric / 1000000.0)) \
                 RETURNING sequence_number",
            )
            .bind(stream_id)
            .bind(i64::try_from(*stream_version).map_err(storage_error)?)
            .bind(i32::try_from(event.header.schema_version).map_err(storage_error)?)
            .bind(crate::event_wire::event_type_name(&event.event))
            .bind(batch.idempotency.key.key)
            .bind(actor_kind_name(&event.header.actor.kind))
            .bind(&event.header.actor.id)
            .bind(event.header.payload.as_bytes())
            .bind(metadata)
            .bind(current_hash.as_bytes().as_slice())
            .bind(previous_hash.as_bytes().as_slice())
            .bind(event.header.recorded_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;
            let position: i64 = row.get("sequence_number");
            sequence_numbers.push(position);

            if let DomainEvent::TopicOpened(opened) = &event.event {
                sqlx::query(
                    "INSERT INTO topic_list_projection \
                     (topic_id, owner_id, title_content_id, title_version, \
                      purpose_content_id, purpose_version, ledger_position) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(opened.topic_id)
                .bind(opened.owner_id)
                .bind(opened.title.content_id)
                .bind(i64::try_from(opened.title.version).map_err(storage_error)?)
                .bind(opened.purpose.content_id)
                .bind(i64::try_from(opened.purpose.version).map_err(storage_error)?)
                .bind(position)
                .execute(&mut *tx)
                .await
                .map_err(storage_error)?;
            }
        }
        let cursor_tokens = sequence_numbers
            .iter()
            .map(|position| self.cursor_token(*position))
            .collect::<Result<Vec<_>, _>>()?;

        sqlx::query(
            "INSERT INTO command_idempotency \
             (principal_id, command_type, scope_marker, idempotency_key, \
              request_digest, result_bytes, sequence_numbers, cursor_tokens) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(batch.idempotency.key.principal_id)
        .bind(&batch.idempotency.key.command_type)
        .bind(&batch.idempotency.key.scope_marker)
        .bind(batch.idempotency.key.key)
        .bind(batch.idempotency.request_digest.as_slice())
        .bind(&batch.idempotency.result_bytes)
        .bind(&sequence_numbers)
        .bind(&cursor_tokens)
        .execute(&mut *tx)
        .await
        .map_err(storage_error)?;

        tx.commit().await.map_err(storage_error)?;
        Ok(Self::receipt(
            batch.idempotency.result_bytes,
            sequence_numbers,
            cursor_tokens,
        ))
    }
}

#[async_trait::async_trait]
impl ContentStorePort for PgTopicStore {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, TopicCommitError> {
        let version = i64::try_from(reference.version).map_err(storage_error)?;
        sqlx::query_scalar::<_, String>(
            "SELECT body FROM topic_content WHERE content_id = $1 AND version = $2",
        )
        .bind(reference.content_id)
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_error)
    }
}

#[async_trait::async_trait]
impl ideapot_application::ports::TopicListPort for PgTopicStore {
    async fn list_owned(
        &self,
        principal_id: Uuid,
    ) -> Result<Vec<ideapot_application::TopicListItem>, TopicCommitError> {
        let mut tx = self.pool.begin().await.map_err(storage_error)?;
        // Refresh the snapshot after the barrier wait for consistent catch-up.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        let checkpoint: i64 = sqlx::query_scalar(
            "SELECT ledger_position FROM topic_projection_checkpoint WHERE singleton = TRUE",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(storage_error)?;
        let head: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;
        let rows = sqlx::query(
            "SELECT sequence_number, metadata FROM events \
             WHERE sequence_number > $1 AND sequence_number <= $2 AND event_type = 'TopicOpened' \
             ORDER BY sequence_number",
        )
        .bind(checkpoint)
        .bind(head)
        .fetch_all(&mut *tx)
        .await
        .map_err(storage_error)?;
        for row in rows {
            let position: i64 = row.get("sequence_number");
            let metadata: Json<TopicEventMetadata> = row.get("metadata");
            let event = metadata.0.event;
            sqlx::query(
                "INSERT INTO topic_list_projection \
                 (topic_id, owner_id, title_content_id, title_version, \
                  purpose_content_id, purpose_version, ledger_position) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (topic_id) DO NOTHING",
            )
            .bind(event.topic_id)
            .bind(event.owner_id)
            .bind(event.title.content_id)
            .bind(i64::try_from(event.title.version).map_err(storage_error)?)
            .bind(event.purpose.content_id)
            .bind(i64::try_from(event.purpose.version).map_err(storage_error)?)
            .bind(position)
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;
        }
        sqlx::query(
            "UPDATE topic_projection_checkpoint SET ledger_position = $1 WHERE singleton = TRUE",
        )
        .bind(head)
        .execute(&mut *tx)
        .await
        .map_err(storage_error)?;

        let topics = sqlx::query(
            "SELECT topic_id, title_content_id, title_version, ledger_position \
             FROM topic_list_projection WHERE owner_id = $1 ORDER BY ledger_position",
        )
        .bind(principal_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(storage_error)?;
        let mut list = Vec::with_capacity(topics.len());
        for topic in topics {
            let topic_id: Uuid = topic.get("topic_id");
            let title_content_id: Uuid = topic.get("title_content_id");
            let title_version: i64 = topic.get("title_version");
            let title = sqlx::query_scalar::<_, String>(
                "SELECT body FROM topic_content WHERE content_id = $1 AND version = $2",
            )
            .bind(title_content_id)
            .bind(title_version)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;
            let position: i64 = topic.get("ledger_position");
            list.push(ideapot_application::TopicListItem {
                topic_id,
                title,
                version: 1,
                cursor: self.cursor_token(position)?,
            });
        }
        tx.commit().await.map_err(storage_error)?;
        Ok(list)
    }
}

#[derive(Deserialize)]
struct TopicEventMetadata {
    event: ideapot_application::TopicOpened,
}

fn actor_kind_name(kind: &ActorKind) -> &'static str {
    match kind {
        ActorKind::Agent => "Agent",
        ActorKind::Human => "Human",
        ActorKind::System => "System",
    }
}

fn storage_error(error: impl std::fmt::Display) -> TopicCommitError {
    TopicCommitError::Storage(error.to_string())
}
