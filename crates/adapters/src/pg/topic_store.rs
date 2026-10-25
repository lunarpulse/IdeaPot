// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic commit adapter for OpenTopic events and versioned content.

use super::cursor::ChaChaCursorToken;
use ideapot_application::ports::CursorTokenPort;
use ideapot_application::TopicAccessFacts;
use ideapot_application::{
    ports::{
        AccessReadPort, AiSessionReadPort, CommandExecutionGuard, CommitPort, ContentStorePort,
        PortError, TopicAccessSnapshot,
    },
    AiSessionEvent, AiSessionState, ContentRef, DataProcessingApproved, EventId,
};
use ideapot_kernel::{hashchain::ActorKind, LedgerPosition, Uuid};
use serde::Deserialize;
use sqlx::{postgres::PgRow, types::Json, PgConnection, PgPool, Row};
use std::collections::BTreeSet;

use super::ledger::{PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS};

#[derive(Clone)]
pub struct PgTopicStore {
    pool: PgPool,
    cursor: ChaChaCursorToken,
}

impl PgTopicStore {
    pub fn new(pool: PgPool, cursor_key: [u8; 32]) -> Self {
        Self {
            pool,
            cursor: ChaChaCursorToken::new(cursor_key),
        }
    }

    pub fn from_env(pool: PgPool) -> Result<Self, Box<dyn std::error::Error>> {
        let encoded = std::env::var("CURSOR_KEY")?;
        let bytes = hex::decode(encoded)?;
        let cursor_key: [u8; 32] = bytes
            .try_into()
            .map_err(|_| "CURSOR_KEY must contain exactly 32 bytes encoded as hex")?;
        Ok(Self::new(pool, cursor_key))
    }

    fn cursor_token(&self, position: i64) -> Result<String, PortError> {
        self.cursor
            .encode(LedgerPosition::try_from(position).map_err(storage_error)?)
    }
    fn receipt(
        result_bytes: Vec<u8>,
        sequence_numbers: Vec<i64>,
        cursor_tokens: Vec<String>,
    ) -> Result<ideapot_application::CommitReceipt, PortError> {
        Ok(ideapot_application::CommitReceipt {
            result_bytes,
            sequence_numbers: sequence_numbers
                .into_iter()
                .map(LedgerPosition::try_from)
                .collect::<Result<Vec<_>, _>>()
                .map_err(storage_error)?,
            cursor_tokens,
        })
    }

    fn decode_receipt(
        &self,
        row: Option<PgRow>,
        request_digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, PortError> {
        let Some(row) = row else { return Ok(None) };
        let stored_digest: Vec<u8> = row.get("request_digest");
        if stored_digest.as_slice() != request_digest.as_slice() {
            return Err(PortError::Conflict);
        }
        Ok(Some(Self::receipt(
            row.get("result_bytes"),
            row.get("sequence_numbers"),
            row.get("cursor_tokens"),
        )?))
    }
}

struct PgCommandExecutionGuard {
    _connection: PgConnection,
}

impl CommandExecutionGuard for PgCommandExecutionGuard {}

#[async_trait::async_trait]
impl CommitPort for PgTopicStore {
    #[tracing::instrument(skip(self, key), fields(command_type = %key.command_type, topic_id = %key.scope_marker))]
    async fn acquire_command_guard(
        &self,
        key: &ideapot_application::IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        // Detach the lock connection from the pool while it waits and is held.
        // Dropping the connection ends the PostgreSQL session and releases the
        // advisory lock, including on cancellation.
        let mut connection = self.pool.acquire().await.map_err(database_error)?.detach();
        sqlx::query(
            "SELECT pg_advisory_lock(hashtextextended( \
                 jsonb_build_array($1::text, $2::text, $3::text, $4::text, $5::text)::text, 0))",
        )
        .bind("ideapot:command-execution")
        .bind(key.principal_id.to_string())
        .bind(&key.command_type)
        .bind(&key.scope_marker)
        .bind(key.key.to_string())
        .execute(&mut connection)
        .await
        .map_err(database_error)?;
        Ok(Box::new(PgCommandExecutionGuard {
            _connection: connection,
        }))
    }
    async fn lookup_idempotent(
        &self,
        key: &ideapot_application::IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<ideapot_application::CommitReceipt>, PortError> {
        let row = sqlx::query(
            "SELECT request_digest, result_bytes, sequence_numbers, cursor_tokens \
             FROM command_idempotency \
             WHERE principal_id = $1 AND command_type = $2 \
               AND scope_marker = $3 AND idempotency_key = $4",
        )
        .bind(key.principal_id.to_string())
        .bind(&key.command_type)
        .bind(&key.scope_marker)
        .bind(key.key.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        self.decode_receipt(row, request_digest)
    }

    #[tracing::instrument(
        skip(self, batch),
        fields(
            streams = batch.expected_versions.len(),
            events = batch.events.len(),
            conflict = tracing::field::Empty,
        )
    )]
    async fn commit(
        &self,
        batch: ideapot_application::CommitBatch,
    ) -> Result<ideapot_application::CommitReceipt, PortError> {
        use std::collections::HashMap;

        use ideapot_application::DomainEvent;
        use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash};

        let mut tx = self.pool.begin().await.map_err(database_error)?;
        // Use READ COMMITTED so statements after acquiring the ordering barrier
        // see commits made by a request we waited behind.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;

        let duplicate = sqlx::query(
            "SELECT request_digest, result_bytes, sequence_numbers, cursor_tokens \
             FROM command_idempotency \
             WHERE principal_id = $1 AND command_type = $2 \
               AND scope_marker = $3 AND idempotency_key = $4",
        )
        .bind(batch.idempotency.key.principal_id.to_string())
        .bind(&batch.idempotency.key.command_type)
        .bind(&batch.idempotency.key.scope_marker)
        .bind(batch.idempotency.key.key.to_string())
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?;
        if let Some(receipt) = self.decode_receipt(duplicate, batch.idempotency.request_digest)? {
            tx.rollback().await.map_err(database_error)?;
            return Ok(receipt);
        }

        let mut expected = HashMap::with_capacity(batch.expected_versions.len());
        for version in &batch.expected_versions {
            if expected
                .insert(version.stream_id, version.version)
                .is_some()
            {
                return Err(storage_error("duplicate expected stream"));
            }
        }
        if batch
            .events
            .iter()
            .any(|event| !expected.contains_key(&event.header.stream_id))
        {
            return Err(storage_error("event stream has no expected version"));
        }
        let mut content_references =
            std::collections::HashSet::with_capacity(batch.content_writes.len());
        for write in &batch.content_writes {
            if !content_references.insert((write.reference.content_id, write.reference.version)) {
                return Err(storage_error("duplicate content reference in batch"));
            }
        }
        let mut versions = HashMap::with_capacity(expected.len());
        let mut tails = HashMap::with_capacity(expected.len());
        for (stream_id, expected_version) in &expected {
            let current: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = $1",
            )
            .bind(stream_id.to_string())
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
            let actual = u64::try_from(current).map_err(storage_error)?;
            if actual != *expected_version {
                tracing::Span::current().record("conflict", true);
                return Err(PortError::Conflict);
            }
            let tail = if actual == 0 {
                genesis_prev_hash()
            } else {
                let bytes: Vec<u8> = sqlx::query_scalar(
                    "SELECT event_hash FROM events WHERE stream_id = $1 \
                     ORDER BY stream_version DESC LIMIT 1",
                )
                .bind(stream_id.to_string())
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
                let mut hash = [0_u8; 32];
                if bytes.len() != hash.len() {
                    return Err(PortError::Unavailable(
                        "invalid stream tail hash length".to_owned(),
                    ));
                }
                hash.copy_from_slice(&bytes);
                ideapot_kernel::canonical::Hash::from_bytes(hash)
            };
            versions.insert(*stream_id, actual);
            tails.insert(*stream_id, tail);
        }
        for write in &batch.content_writes {
            sqlx::query("INSERT INTO topic_content(content_id, version, body) VALUES ($1, $2, $3)")
                .bind(write.reference.content_id.to_string())
                .bind(i64::try_from(write.reference.version).map_err(storage_error)?)
                .bind(&write.body)
                .execute(&mut *tx)
                .await
                .map_err(content_insert_error)?;
        }

        let mut sequence_numbers = Vec::with_capacity(batch.events.len());
        for event in &batch.events {
            let stream_id = event.header.stream_id;
            let stream_version = versions
                .get_mut(&stream_id)
                .ok_or_else(|| storage_error("event stream has no expected version"))?;
            *stream_version += 1;
            let previous_hash = tails
                .get(&stream_id)
                .copied()
                .ok_or_else(|| storage_error("event stream has no expected tail"))?;
            let current_hash = event_hash(&previous_hash, &event.header);
            tails.insert(stream_id, current_hash);
            let metadata = serde_json::json!({
                "event": crate::event_wire::domain_event_payload(&event.event)
                    .map_err(PortError::Unavailable)?,
                "event_id": event.header.event_id.to_string(),
                "causation_id": event.header.causation_id.to_string(),
                "correlation_id": event.header.correlation_id.to_string(),
                "recorded_at_micros": true,
            });
            let row = sqlx::query(
                "INSERT INTO events \
                 (stream_id, stream_version, schema_version, event_type, command_id, \
                  event_id, causation_id, correlation_id, \
                  actor_kind, actor_id, payload, metadata, event_hash, prev_hash, recorded_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                         to_timestamp($15::numeric / 1000000.0)) \
                 RETURNING sequence_number",
            )
            .bind(stream_id.to_string())
            .bind(i64::try_from(*stream_version).map_err(storage_error)?)
            .bind(i32::try_from(event.header.schema_version).map_err(storage_error)?)
            .bind(crate::event_wire::event_type_name(&event.event))
            .bind(batch.idempotency.key.key)
            .bind(event.header.event_id.to_string())
            .bind(event.header.causation_id.to_string())
            .bind(event.header.correlation_id.to_string())
            .bind(actor_kind_name(&event.header.actor.kind))
            .bind(&event.header.actor.id)
            .bind(event.header.payload.as_bytes())
            .bind(metadata)
            .bind(current_hash.as_bytes().as_slice())
            .bind(previous_hash.as_bytes().as_slice())
            .bind(event.header.recorded_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
            let position: i64 = row.get("sequence_number");
            LedgerPosition::try_from(position).map_err(storage_error)?;
            sequence_numbers.push(position);
            project_workbench_event(&mut tx, &event.event, stream_id, position).await?;

            if let DomainEvent::TopicOpened(opened) = &event.event {
                sqlx::query(
                    "INSERT INTO topic_list_projection \
                     (topic_id, owner_id, title_content_id, title_version, \
                      purpose_content_id, purpose_version, ledger_position) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(opened.topic_id.to_string())
                .bind(opened.owner_id.to_string())
                .bind(opened.title.content_id.to_string())
                .bind(i64::try_from(opened.title.version).map_err(storage_error)?)
                .bind(opened.purpose.content_id.to_string())
                .bind(i64::try_from(opened.purpose.version).map_err(storage_error)?)
                .bind(position)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
                sqlx::query(
                    "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                     VALUES ($1, $2, $3)",
                )
                .bind(opened.topic_id.to_string())
                .bind(opened.owner_id.to_string())
                .bind(position)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            }
            match &event.event {
                DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                    session_id,
                    topic_id,
                    owner_id,
                    title,
                    purpose,
                    question_limit,
                }) => {
                    sqlx::query(
                        "INSERT INTO ai_session_projection \
                         (session_id, topic_id, owner_id, title_content_id, title_version, \
                          purpose_content_id, purpose_version, question_limit, ledger_position) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                    )
                    .bind(session_id.to_string())
                    .bind(topic_id.to_string())
                    .bind(owner_id.to_string())
                    .bind(title.content_id.to_string())
                    .bind(i64::try_from(title.version).map_err(storage_error)?)
                    .bind(purpose.content_id.to_string())
                    .bind(i64::try_from(purpose.version).map_err(storage_error)?)
                    .bind(i32::try_from(*question_limit).map_err(storage_error)?)
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                DomainEvent::AiSession(session_event) => {
                    update_ai_session_projection(&mut tx, session_event, position).await?;
                }
                DomainEvent::DataProcessingApproved(approval) => {
                    sqlx::query(
                        "INSERT INTO data_processing_approval \
                         (approval_id, provider, model_id, purpose, store_responses, hosted_tools, \
                          approver_id, approved_topic_ids, ledger_position) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                    )
                    .bind(event.header.stream_id.to_string())
                    .bind(&approval.provider)
                    .bind(&approval.model_id)
                    .bind(&approval.purpose)
                    .bind(approval.store_responses)
                    .bind(Json(&approval.hosted_tools))
                    .bind(approval.approver_id.to_string())
                    .bind(
                        approval
                            .approved_topic_ids
                            .iter()
                            .map(|id| id.to_string())
                            .collect::<Vec<_>>(),
                    )
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                DomainEvent::TopicMemberAdmitted(event) => {
                    sqlx::query(
                        "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                         VALUES ($1, $2, $3) ON CONFLICT (topic_id, member_id) \
                         DO UPDATE SET ledger_position = EXCLUDED.ledger_position",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                DomainEvent::TopicMemberRemoved(event) => {
                    sqlx::query(
                        "DELETE FROM topic_member_projection WHERE topic_id = $1 AND member_id = $2",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                    sqlx::query(
                        "DELETE FROM topic_related_projection WHERE topic_id = $1 AND member_id = $2",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                DomainEvent::TopicMemberRelated(event) => {
                    sqlx::query(
                        "INSERT INTO topic_related_projection \
                         (topic_id, member_id, reason_content_id, reason_version, ledger_position) \
                         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (topic_id, member_id) \
                         DO UPDATE SET reason_content_id = EXCLUDED.reason_content_id, \
                         reason_version = EXCLUDED.reason_version, ledger_position = EXCLUDED.ledger_position",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .bind(event.reason.content_id.to_string())
                    .bind(i64::try_from(event.reason.version).map_err(storage_error)?)
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                DomainEvent::TopicOpened(_)
                | DomainEvent::TopicPurposeRevised(_)
                | DomainEvent::TopicInvariantProposed(_)
                | DomainEvent::TopicInvariantRevised(_)
                | DomainEvent::TopicKeyQuestionPosed(_)
                | DomainEvent::AlignmentRecorded(_)
                | DomainEvent::AlignmentInvalidated(_)
                | DomainEvent::TopicContextAdvanced(_)
                | DomainEvent::MaterialRevised(_)
                | DomainEvent::StanceRecorded(_)
                | DomainEvent::DecisionProposed(_)
                | DomainEvent::DecisionRevised(_)
                | DomainEvent::DecisionStatementRecorded(_)
                | DomainEvent::MaterialRegistered(_)
                | DomainEvent::ItemShared(_)
                | DomainEvent::ShareStopped(_)
                | DomainEvent::ClaimRecorded(_)
                | DomainEvent::ClaimReviewed(_)
                | DomainEvent::ClaimRelated(_)
                | DomainEvent::AnchorReceiptRecorded(_)
                | DomainEvent::ArtifactImported(_)
                | DomainEvent::ArtifactVersionCreated(_)
                | DomainEvent::CommentAdded(_)
                | DomainEvent::CommentAnchored(_)
                | DomainEvent::ConstitutionAmended(_)
                | DomainEvent::ConstitutionGenesis(_)
                | DomainEvent::RoundOpened(_) => {}
            }
            if matches!(
                &event.event,
                DomainEvent::TopicOpened(_)
                    | DomainEvent::TopicMemberAdmitted(_)
                    | DomainEvent::TopicMemberRemoved(_)
                    | DomainEvent::TopicMemberRelated(_)
                    | DomainEvent::TopicPurposeRevised(_)
                    | DomainEvent::TopicInvariantProposed(_)
                    | DomainEvent::TopicInvariantRevised(_)
                    | DomainEvent::TopicKeyQuestionPosed(_)
                    | DomainEvent::TopicContextAdvanced(_)
            ) {
                sqlx::query(
                    "INSERT INTO topic_access_version_projection \
                     (topic_id, stream_version, ledger_position) VALUES ($1, $2, $3) \
                     ON CONFLICT (topic_id) DO UPDATE SET \
                     stream_version = EXCLUDED.stream_version, \
                     ledger_position = EXCLUDED.ledger_position",
                )
                .bind(stream_id.to_string())
                .bind(i64::try_from(*stream_version).map_err(storage_error)?)
                .bind(position)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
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
        .bind(batch.idempotency.key.principal_id.to_string())
        .bind(&batch.idempotency.key.command_type)
        .bind(&batch.idempotency.key.scope_marker)
        .bind(batch.idempotency.key.key.to_string())
        .bind(batch.idempotency.request_digest.as_slice())
        .bind(&batch.idempotency.result_bytes)
        .bind(&sequence_numbers)
        .bind(&cursor_tokens)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;

        tx.commit().await.map_err(database_error)?;
        Self::receipt(
            batch.idempotency.result_bytes,
            sequence_numbers,
            cursor_tokens,
        )
    }
}

#[async_trait::async_trait]
impl ContentStorePort for PgTopicStore {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        let version = i64::try_from(reference.version).map_err(storage_error)?;
        sqlx::query_scalar::<_, String>(
            "SELECT body FROM topic_content WHERE content_id = $1 AND version = $2",
        )
        .bind(reference.content_id.to_string())
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)
    }
}

#[async_trait::async_trait]
impl AiSessionReadPort for PgTopicStore {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<ideapot_application::AiSessionView>, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let row = sqlx::query(
            "SELECT p.*, COALESCE((SELECT MAX(stream_version) FROM events WHERE stream_id = p.session_id), 0) AS stream_version \
             FROM ai_session_projection p WHERE p.session_id = $1",
        ).bind(session_id.to_string()).fetch_optional(&mut *tx).await.map_err(database_error)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let version: i64 = row.get("stream_version");
        let state = session_state(&row)?;
        let authorization_position: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        let events = sqlx::query("SELECT metadata FROM events WHERE stream_id = $1 AND event_type = 'AiSession' ORDER BY stream_version")
            .bind(session_id.to_string()).fetch_all(&mut *tx).await.map_err(database_error)?;
        let mut turns = Vec::new();
        let mut insights = Vec::new();
        let mut summaries = Vec::new();
        for row in events {
            let metadata: Json<AiSessionEventMetadata> = row.get("metadata");
            match metadata.0.event {
                AiSessionEvent::QuestionAnswered {
                    question, answer, ..
                } => {
                    let question_text = snapshot_content(&mut tx, &question).await?;
                    let answer_text = snapshot_content(&mut tx, &answer).await?;
                    turns.push(ideapot_application::SessionTurn {
                        question: question_text,
                        answer: answer_text,
                        question_ref: question,
                        answer_ref: answer,
                        event_id: metadata.0.event_id,
                    });
                }
                AiSessionEvent::InsightRecorded {
                    insight_id, body, ..
                } => {
                    insights.push(ideapot_application::ports::ai_session::SessionInsight {
                        insight_id,
                        body,
                    });
                }
                AiSessionEvent::SummaryComposed {
                    summary_id,
                    turns,
                    materials,
                    output,
                    ..
                } => {
                    summaries.push(ideapot_application::ports::ai_session::SessionSummary {
                        summary_id,
                        turns,
                        materials,
                        output,
                    });
                }
                AiSessionEvent::SessionOpened { .. }
                | AiSessionEvent::QuestionBudgetDebited { .. }
                | AiSessionEvent::QuestionBudgetExhausted { .. }
                | AiSessionEvent::QuestionLimitRaised { .. }
                | AiSessionEvent::AiSessionResumed { .. }
                | AiSessionEvent::EvidenceUsed { .. } => {}
            }
        }
        tx.commit().await.map_err(database_error)?;
        Ok(Some(ideapot_application::AiSessionView {
            state,
            version: u64::try_from(version).map_err(storage_error)?,
            authorization_position: LedgerPosition::try_from(authorization_position)
                .map_err(storage_error)?,
            turns,
            insights,
            summaries,
        }))
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        sqlx::query_as::<_, (String, String)>(
            "SELECT session_id, owner_id FROM ai_session_projection WHERE topic_id = $1 ORDER BY session_id",
        )
        .bind(topic_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|(session, owner)| {
            Ok((
                super::ledger::parse_canonical_uuid("session_id", &session)?,
                super::ledger::parse_canonical_uuid("owner_id", &owner)?,
            ))
        })
         .collect()
    }

    async fn topic_content(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAiContext>, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let Some(row) = sqlx::query("SELECT title_content_id, title_version, purpose_content_id, purpose_version FROM topic_list_projection WHERE topic_id = $1")
            .bind(topic_id.to_string()).fetch_optional(&mut *tx).await.map_err(database_error)? else { return Ok(None) };
        let title = ContentRef {
            content_id: get_uuid(&row, "title_content_id")?,
            version: u64::try_from(row.get::<i64, _>("title_version")).map_err(storage_error)?,
        };
        let purpose = ContentRef {
            content_id: get_uuid(&row, "purpose_content_id")?,
            version: u64::try_from(row.get::<i64, _>("purpose_version")).map_err(storage_error)?,
        };
        let title_text = sqlx::query_scalar(
            "SELECT body FROM topic_content WHERE content_id = $1 AND version = $2",
        )
        .bind(title.content_id.to_string())
        .bind(i64::try_from(title.version).map_err(storage_error)?)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        let purpose_text = sqlx::query_scalar(
            "SELECT body FROM topic_content WHERE content_id = $1 AND version = $2",
        )
        .bind(purpose.content_id.to_string())
        .bind(i64::try_from(purpose.version).map_err(storage_error)?)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        let reflected_position: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(Some(ideapot_application::TopicAiContext {
            topic_id,
            reflected_position: LedgerPosition::try_from(reflected_position)
                .map_err(storage_error)?,
            title,
            purpose,
            title_text,
            purpose_text,
        }))
    }
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(DataProcessingApproved, LedgerPosition)>, PortError> {
        let row = sqlx::query(
            "SELECT a.provider, a.model_id, a.purpose, a.store_responses, a.hosted_tools, \
                    a.approver_id, a.approved_topic_ids, \
                    COALESCE((SELECT MAX(sequence_number) FROM events), 0) \
                        AS authorization_position \
             FROM data_processing_approval a \
             ORDER BY a.ledger_position DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        row.map(|row| {
            let hosted_tools: Json<Vec<String>> = row.get("hosted_tools");
            Ok((
                DataProcessingApproved {
                    provider: row.get("provider"),
                    model_id: row.get("model_id"),
                    purpose: row.get("purpose"),
                    store_responses: row.get("store_responses"),
                    hosted_tools: hosted_tools.0,
                    approver_id: get_uuid(&row, "approver_id")?,
                    approved_topic_ids: row
                        .get::<Vec<String>, _>("approved_topic_ids")
                        .into_iter()
                        .map(|raw| super::ledger::parse_canonical_uuid("approved_topic_ids", &raw))
                        .collect::<Result<Vec<_>, _>>()?,
                },
                LedgerPosition::try_from(row.get::<i64, _>("authorization_position"))
                    .map_err(storage_error)?,
            ))
        })
        .transpose()
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        let Some(row) = session_row(&self.pool, session_id).await? else {
            return Ok(None);
        };
        let state = session_state(&row)?;
        let version: i64 = row.get("stream_version");
        Ok(Some((
            state,
            u64::try_from(version).map_err(storage_error)?,
        )))
    }
}

async fn snapshot_content(
    connection: &mut PgConnection,
    reference: &ContentRef,
) -> Result<String, PortError> {
    sqlx::query_scalar("SELECT body FROM topic_content WHERE content_id = $1 AND version = $2")
        .bind(reference.content_id.to_string())
        .bind(i64::try_from(reference.version).map_err(storage_error)?)
        .fetch_optional(connection)
        .await
        .map_err(database_error)?
        .ok_or_else(|| storage_error("missing session content"))
}

async fn session_row(pool: &PgPool, session_id: Uuid) -> Result<Option<PgRow>, PortError> {
    sqlx::query(
        "SELECT p.*, COALESCE((SELECT MAX(stream_version) FROM events WHERE stream_id = p.session_id), 0) AS stream_version \
         FROM ai_session_projection p WHERE p.session_id = $1",
    )
    .bind(session_id.to_string())
    .fetch_optional(pool)
    .await
    .map_err(database_error)
}

fn session_state(row: &PgRow) -> Result<AiSessionState, PortError> {
    Ok(AiSessionState {
        session_id: get_uuid(row, "session_id")?,
        topic_id: get_uuid(row, "topic_id")?,
        owner_id: get_uuid(row, "owner_id")?,
        title: ContentRef {
            content_id: get_uuid(row, "title_content_id")?,
            version: u64::try_from(row.get::<i64, _>("title_version")).map_err(storage_error)?,
        },
        purpose: ContentRef {
            content_id: get_uuid(row, "purpose_content_id")?,
            version: u64::try_from(row.get::<i64, _>("purpose_version")).map_err(storage_error)?,
        },
        question_limit: u32::try_from(row.get::<i32, _>("question_limit"))
            .map_err(storage_error)?,
        questions_used: u32::try_from(row.get::<i32, _>("questions_used"))
            .map_err(storage_error)?,
        exhausted: row.get("exhausted"),
        resumed: row.get("resumed"),
    })
}

async fn update_ai_session_projection(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &AiSessionEvent,
    position: i64,
) -> Result<(), PortError> {
    match event {
        AiSessionEvent::QuestionBudgetDebited { session_id, used } => sqlx::query("UPDATE ai_session_projection SET questions_used = $2, resumed = FALSE, ledger_position = $3 WHERE session_id = $1").bind(session_id.to_string()).bind(i32::try_from(*used).map_err(storage_error)?).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionBudgetExhausted { session_id } => sqlx::query("UPDATE ai_session_projection SET exhausted = TRUE, resumed = FALSE, ledger_position = $2 WHERE session_id = $1").bind(session_id.to_string()).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionLimitRaised { session_id, new_limit } => sqlx::query("UPDATE ai_session_projection SET question_limit = $2, ledger_position = $3 WHERE session_id = $1").bind(session_id.to_string()).bind(i32::try_from(*new_limit).map_err(storage_error)?).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::AiSessionResumed { session_id, .. } => sqlx::query("UPDATE ai_session_projection SET exhausted = FALSE, resumed = TRUE, ledger_position = $2 WHERE session_id = $1").bind(session_id.to_string()).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionAnswered { .. } | AiSessionEvent::EvidenceUsed { .. }
        | AiSessionEvent::InsightRecorded { .. } | AiSessionEvent::SummaryComposed { .. }
        | AiSessionEvent::SessionOpened { .. } => return Ok(()),
    };
    Ok(())
}

#[derive(Deserialize)]
struct AiSessionEventMetadata {
    event: AiSessionEvent,
    event_id: EventId,
}

#[derive(Deserialize)]
struct TopicEventMetadata<T> {
    event: T,
}

impl PgTopicStore {
    #[tracing::instrument(skip(self))]
    async fn begin_topic_projection_read(
        &self,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        // Refresh the snapshot after the barrier wait for consistent catch-up.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let checkpoint: i64 = sqlx::query_scalar(
            "SELECT ledger_position FROM topic_projection_checkpoint WHERE singleton = TRUE",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        let head: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        let rows = sqlx::query(
            "SELECT sequence_number, stream_id, stream_version, event_type, metadata FROM events \
             WHERE sequence_number > $1 AND sequence_number <= $2 AND event_type IN \
             ('TopicOpened', 'TopicMemberAdmitted', 'TopicMemberRemoved', 'TopicMemberRelated', \
              'TopicPurposeRevised', 'TopicInvariantProposed', 'TopicInvariantRevised', \
              'MaterialRegistered', 'ClaimRecorded', 'ClaimReviewed', 'ClaimRelated', \
              'ItemShared', 'ShareStopped', 'TopicKeyQuestionPosed', \
              'AlignmentRecorded', 'StanceRecorded', 'DecisionProposed', \
              'AlignmentInvalidated', 'TopicContextAdvanced', 'MaterialRevised', \
              'DecisionRevised', 'DecisionStatementRecorded') \
             ORDER BY sequence_number",
        )
        .bind(checkpoint)
        .bind(head)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        for row in rows {
            let position: i64 = row.get("sequence_number");
            let event_type: String = row.get("event_type");
            let stream_id: Uuid = get_uuid(&row, "stream_id")?;
            let stream_version: i64 = row.get("stream_version");
            let event = super::ledger::reconstruct_row_event(&row)?;
            project_workbench_event(&mut tx, &event, stream_id, position).await?;
            match event_type.as_str() {
                "TopicOpened" => {
                    let event = row
                        .get::<Json<TopicEventMetadata<ideapot_application::TopicOpened>>, _>(
                            "metadata",
                        )
                        .0
                        .event;
                    sqlx::query(
                        "INSERT INTO topic_list_projection \
                         (topic_id, owner_id, title_content_id, title_version, \
                          purpose_content_id, purpose_version, ledger_position) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (topic_id) DO NOTHING",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.owner_id.to_string())
                    .bind(event.title.content_id.to_string())
                    .bind(i64::try_from(event.title.version).map_err(storage_error)?)
                    .bind(event.purpose.content_id.to_string())
                    .bind(i64::try_from(event.purpose.version).map_err(storage_error)?)
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                    sqlx::query(
                        "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                         VALUES ($1, $2, $3) ON CONFLICT (topic_id, member_id) DO NOTHING",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.owner_id.to_string())
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                "TopicMemberAdmitted" => {
                    let event = row
                        .get::<Json<TopicEventMetadata<ideapot_application::TopicMemberAdmitted>>, _>(
                            "metadata",
                        )
                        .0
                        .event;
                    sqlx::query(
                        "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                         VALUES ($1, $2, $3) ON CONFLICT (topic_id, member_id) \
                         DO UPDATE SET ledger_position = EXCLUDED.ledger_position",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                "TopicMemberRemoved" => {
                    let event = row
                        .get::<Json<TopicEventMetadata<ideapot_application::TopicMemberRemoved>>, _>(
                            "metadata",
                        )
                        .0
                        .event;
                    sqlx::query(
                        "DELETE FROM topic_member_projection WHERE topic_id = $1 AND member_id = $2",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                    sqlx::query(
                        "DELETE FROM topic_related_projection WHERE topic_id = $1 AND member_id = $2",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                "TopicMemberRelated" => {
                    let event = row
                        .get::<Json<TopicEventMetadata<ideapot_application::TopicMemberRelated>>, _>(
                            "metadata",
                        )
                        .0
                        .event;
                    sqlx::query(
                        "INSERT INTO topic_related_projection \
                         (topic_id, member_id, reason_content_id, reason_version, ledger_position) \
                         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (topic_id, member_id) \
                         DO UPDATE SET reason_content_id = EXCLUDED.reason_content_id, \
                         reason_version = EXCLUDED.reason_version, ledger_position = EXCLUDED.ledger_position",
                    )
                    .bind(event.topic_id.to_string())
                    .bind(event.member_id.to_string())
                    .bind(event.reason.content_id.to_string())
                    .bind(i64::try_from(event.reason.version).map_err(storage_error)?)
                    .bind(position)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
                }
                "TopicPurposeRevised"
                | "TopicInvariantProposed"
                | "TopicInvariantRevised"
                | "TopicKeyQuestionPosed"
                | "AlignmentRecorded"
                | "AlignmentInvalidated"
                | "TopicContextAdvanced"
                | "MaterialRevised"
                | "StanceRecorded"
                | "DecisionProposed"
                | "DecisionRevised"
                | "DecisionStatementRecorded"
                | "MaterialRegistered"
                | "ClaimRecorded"
                | "ClaimReviewed"
                | "ItemShared"
                | "ShareStopped"
                | "ClaimRelated" => {}
                unexpected => {
                    return Err(storage_error(format!(
                        "unexpected topic event: {unexpected}"
                    )))
                }
            }
            if matches!(
                event_type.as_str(),
                "TopicOpened"
                    | "TopicMemberAdmitted"
                    | "TopicMemberRemoved"
                    | "TopicMemberRelated"
                    | "TopicPurposeRevised"
                    | "TopicInvariantProposed"
                    | "TopicInvariantRevised"
                    | "TopicKeyQuestionPosed"
                    | "TopicContextAdvanced"
            ) {
                sqlx::query(
                    "INSERT INTO topic_access_version_projection \
                     (topic_id, stream_version, ledger_position) VALUES ($1, $2, $3) \
                     ON CONFLICT (topic_id) DO UPDATE SET \
                     stream_version = EXCLUDED.stream_version, \
                     ledger_position = EXCLUDED.ledger_position",
                )
                .bind(stream_id.to_string())
                .bind(stream_version)
                .bind(position)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            }
        }
        sqlx::query(
            "UPDATE topic_projection_checkpoint SET ledger_position = $1 WHERE singleton = TRUE",
        )
        .bind(head)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        Ok(tx)
    }
}

#[async_trait::async_trait]
impl ideapot_application::ports::TopicListPort for PgTopicStore {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<ideapot_application::ports::topic::TopicListSnapshot, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let position: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        let position = LedgerPosition::try_from(position).map_err(storage_error)?;
        // This only narrows candidates. The application applies AD-8 to the
        // facts paired with each metadata item before returning any of them.
        let rows = sqlx::query(
            "SELECT t.topic_id, c.body AS title, t.title_version, t.ledger_position AS item_position, \
             ARRAY(SELECT member_id FROM topic_member_projection WHERE topic_id = t.topic_id) AS members, \
             ARRAY(SELECT member_id FROM topic_related_projection WHERE topic_id = t.topic_id) AS related, \
             (SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = t.topic_id) AS topic_version, \
             (SELECT COALESCE(MAX(sequence_number), 0) FROM events) AS authorization_position \
             FROM topic_list_projection t \
             JOIN topic_content c ON c.content_id = t.title_content_id AND c.version = t.title_version \
             WHERE EXISTS (SELECT 1 FROM topic_member_projection m WHERE m.topic_id = t.topic_id AND m.member_id = $1) \
             ORDER BY t.ledger_position",
        ).bind(principal.to_string()).fetch_all(&mut *tx).await.map_err(database_error)?;
        let mut list = Vec::with_capacity(rows.len());
        for row in rows {
            let title = row.get("title");
            let version =
                u64::try_from(row.get::<i64, _>("title_version")).map_err(storage_error)?;
            let item_position = row.get("item_position");
            let access = access_snapshot_from_row(row)?;
            let item = ideapot_application::TopicListItem {
                topic_id: access.facts.topic_id,
                title,
                version,
                cursor: self.cursor_token(item_position)?,
            };
            list.push((item, access));
        }
        tx.commit().await.map_err(database_error)?;
        Ok((list, position))
    }
}

#[async_trait::async_trait]
impl AccessReadPort for PgTopicStore {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let row = sqlx::query(
            "SELECT t.topic_id, \
                    COALESCE(array_agg(DISTINCT m.member_id) FILTER (WHERE m.member_id IS NOT NULL), ARRAY[]::text[]) AS members, \
                    COALESCE(array_agg(DISTINCT r.member_id) FILTER (WHERE r.member_id IS NOT NULL), ARRAY[]::text[]) AS related, \
                    (SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = t.topic_id) AS topic_version, \
                    (SELECT COALESCE(MAX(sequence_number), 0) FROM events) AS authorization_position \
             FROM topic_list_projection t \
             LEFT JOIN topic_member_projection m ON m.topic_id = t.topic_id \
             LEFT JOIN topic_related_projection r ON r.topic_id = t.topic_id \
             WHERE t.topic_id = $1 \
             GROUP BY t.topic_id",
        )
        .bind(topic_id.to_string())
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?;
        let snapshot = row.map(access_snapshot_from_row).transpose()?;
        tx.commit().await.map_err(database_error)?;
        Ok(snapshot)
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let rows = sqlx::query(
            "SELECT t.topic_id, \
                    COALESCE(array_agg(DISTINCT m.member_id) FILTER (WHERE m.member_id IS NOT NULL), ARRAY[]::text[]) AS members, \
                    COALESCE(array_agg(DISTINCT r.member_id) FILTER (WHERE r.member_id IS NOT NULL), ARRAY[]::text[]) AS related, \
                    (SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = t.topic_id) AS topic_version, \
                    (SELECT COALESCE(MAX(sequence_number), 0) FROM events) AS authorization_position \
             FROM topic_list_projection t \
             LEFT JOIN topic_member_projection m ON m.topic_id = t.topic_id \
             LEFT JOIN topic_related_projection r ON r.topic_id = t.topic_id \
             WHERE EXISTS (SELECT 1 FROM topic_member_projection candidate \
                           WHERE candidate.topic_id = t.topic_id AND candidate.member_id = $1) \
             GROUP BY t.topic_id \
             ORDER BY t.topic_id",
        )
        .bind(principal.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let snapshots = rows
            .into_iter()
            .map(access_snapshot_from_row)
            .collect::<Result<_, _>>()?;
        tx.commit().await.map_err(database_error)?;
        Ok(snapshots)
    }
}

#[async_trait::async_trait]
impl ideapot_application::ports::WorkbenchReadPort for PgTopicStore {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::WorkbenchSnapshot>, PortError> {
        // The ledger barrier excludes commits throughout this metadata snapshot.
        let mut tx = self.begin_topic_projection_read().await?;
        let row = sqlx::query(
            "SELECT t.topic_id, \
             ARRAY(SELECT member_id FROM topic_member_projection WHERE topic_id = t.topic_id) AS members, \
             ARRAY(SELECT member_id FROM topic_related_projection WHERE topic_id = t.topic_id) AS related, \
             (SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = t.topic_id) AS topic_version, \
             (SELECT COALESCE(MAX(sequence_number), 0) FROM events) AS authorization_position \
             FROM topic_list_projection t WHERE t.topic_id = $1",
        ).bind(topic_id.to_string()).fetch_optional(&mut *tx).await.map_err(database_error)?;
        let Some(row) = row else { return Ok(None) };
        let access = access_snapshot_from_row(row)?;
        let rows = sqlx::query(
            "SELECT e.*, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000)::bigint AS recorded_at_millis, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events e WHERE e.stream_id = $1 OR e.stream_id IN \
             (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = $1) \
             ORDER BY e.sequence_number",
        )
        .bind(topic_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let events = rows
            .iter()
            .map(super::ledger::decode_recorded_row)
            .collect::<Result<Vec<_>, _>>()?;
        let mut account_ids = access.facts.members.clone();
        account_ids.extend(
            events
                .iter()
                .filter_map(|event| event.header.actor.id.parse::<Uuid>().ok()),
        );
        let handles = sqlx::query_as::<_, (String, String)>(
            "SELECT account_id, handle FROM accounts WHERE account_id = ANY($1)",
        )
        .bind(
            account_ids
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>(),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|(raw, handle)| {
            super::ledger::parse_canonical_uuid("account_id", &raw).map(|id| (id, handle))
        })
        .collect::<Result<_, _>>()?;
        tx.commit().await.map_err(database_error)?;
        Ok(Some(ideapot_application::ports::WorkbenchSnapshot {
            access,
            events,
            handles,
        }))
    }
}

async fn project_workbench_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &ideapot_application::DomainEvent,
    stream_id: Uuid,
    position: i64,
) -> Result<(), PortError> {
    use ideapot_application::DomainEvent;
    let topic_id =
        match event {
            DomainEvent::TopicOpened(event) => event.topic_id,
            DomainEvent::TopicMemberAdmitted(event) => event.topic_id,
            DomainEvent::TopicMemberRemoved(event) => event.topic_id,
            DomainEvent::TopicMemberRelated(event) => event.topic_id,
            DomainEvent::TopicPurposeRevised(event) => {
                sqlx::query(
                "UPDATE topic_list_projection SET purpose_content_id = $2, purpose_version = $3 \
                 WHERE topic_id = $1 AND purpose_version < $3",
            ).bind(event.topic_id.to_string()).bind(event.purpose.content_id.to_string())
                .bind(i64::try_from(event.purpose.version).map_err(storage_error)?)
                .execute(&mut **tx).await.map_err(database_error)?;
                event.topic_id
            }
            DomainEvent::TopicInvariantProposed(event) => event.topic_id,
            DomainEvent::TopicInvariantRevised(event) => event.topic_id,
            DomainEvent::TopicKeyQuestionPosed(event) => event.topic_id,
            DomainEvent::AlignmentRecorded(event) => event.topic_id,
            DomainEvent::AlignmentInvalidated(event) => event.topic_id,
            DomainEvent::TopicContextAdvanced(event) => event.topic_id,
            DomainEvent::MaterialRevised(event) => event.topic_id,
            DomainEvent::StanceRecorded(event) => event.topic_id,
            DomainEvent::DecisionProposed(event) => event.topic_id,
            DomainEvent::DecisionRevised(event) => event.topic_id,
            DomainEvent::DecisionStatementRecorded(event) => event.topic_id,
            DomainEvent::MaterialRegistered(event) => event.topic_id,
            DomainEvent::ItemShared(event) => event.topic_id,
            DomainEvent::ShareStopped(event) => event.topic_id,
            DomainEvent::ClaimRecorded(event) => event.topic_id,
            DomainEvent::ClaimReviewed(event) => event.topic_id,
            DomainEvent::ClaimRelated(event) => event.topic_id,
            DomainEvent::AiSession(_)
            | DomainEvent::AnchorReceiptRecorded(_)
            | DomainEvent::ArtifactImported(_)
            | DomainEvent::ArtifactVersionCreated(_)
            | DomainEvent::CommentAdded(_)
            | DomainEvent::CommentAnchored(_)
            | DomainEvent::ConstitutionAmended(_)
            | DomainEvent::ConstitutionGenesis(_)
            | DomainEvent::DataProcessingApproved(_)
            | DomainEvent::RoundOpened(_) => return Ok(()),
        };
    sqlx::query(
        "INSERT INTO topic_workbench_stream_projection(stream_id, topic_id, ledger_position) \
         VALUES ($1, $2, $3) ON CONFLICT (stream_id) DO UPDATE SET \
         ledger_position = GREATEST(topic_workbench_stream_projection.ledger_position, EXCLUDED.ledger_position)",
    ).bind(stream_id.to_string()).bind(topic_id.to_string()).bind(position)
        .execute(&mut **tx).await.map_err(database_error)?;
    Ok(())
}

fn access_snapshot_from_row(row: sqlx::postgres::PgRow) -> Result<TopicAccessSnapshot, PortError> {
    use sqlx::Row;
    let topic_id: Uuid = get_uuid(&row, "topic_id")?;
    let members: Vec<Uuid> = row
        .get::<Vec<String>, _>("members")
        .into_iter()
        .map(|raw| super::ledger::parse_canonical_uuid("member_id", &raw))
        .collect::<Result<Vec<_>, _>>()?;
    let related: Vec<Uuid> = row
        .get::<Vec<String>, _>("related")
        .into_iter()
        .map(|raw| super::ledger::parse_canonical_uuid("related member_id", &raw))
        .collect::<Result<Vec<_>, _>>()?;
    let topic_version: i64 = row.get("topic_version");
    Ok(TopicAccessSnapshot {
        facts: TopicAccessFacts {
            topic_id,
            members: members.into_iter().collect::<BTreeSet<_>>(),
            related: related.into_iter().collect::<BTreeSet<_>>(),
            version: u64::try_from(topic_version).map_err(storage_error)?,
        },
        authorization_position: LedgerPosition::try_from(
            row.get::<i64, _>("authorization_position"),
        )
        .map_err(storage_error)?,
    })
}

fn actor_kind_name(kind: &ActorKind) -> &'static str {
    match kind {
        ActorKind::Agent => "Agent",
        ActorKind::Human => "Human",
        ActorKind::System => "System",
    }
}

fn storage_error(error: impl std::fmt::Display) -> PortError {
    PortError::Unavailable(error.to_string())
}

/// Read a uuid-valued TEXT column (AD-2/AD-12 canonical lowercase-hyphen form).
fn get_uuid(row: &PgRow, column: &str) -> Result<Uuid, PortError> {
    let raw = row
        .try_get::<String, _>(column)
        .map_err(|error| storage_error(format!("{column} column: {error}")))?;
    super::ledger::parse_canonical_uuid(column, &raw)
}

fn database_error(error: sqlx::Error) -> PortError {
    if error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42501")
    {
        PortError::Denied
    } else {
        storage_error(error)
    }
}

fn content_insert_error(error: sqlx::Error) -> PortError {
    if error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("23505")
    {
        tracing::Span::current().record("conflict", true);
        PortError::Conflict
    } else {
        database_error(error)
    }
}
