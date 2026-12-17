// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Turso topic store: the topic·access·AI projection family and its read
//! ports, mirroring the pg `topic_store` (story 2.7's fold shape) over the
//! turso engine. The commit path folds projections inside the commit
//! transaction; every read catches the `topic_projection` checkpoint up to the
//! ledger head through a hash-verified replay under the shared single-writer
//! barrier plus `BEGIN IMMEDIATE`, so projections can never lag the events a
//! read observes — the same contract the pg adapter enforces with its advisory
//! ledger barrier.

use super::commit::{execute, query, storage_error, Cell, Row, I, T};
use super::projection_state::{
    advance_projection_version, ensure_projection_version_row, read_projection_version,
};
use crate::cursor::ChaChaCursorToken;
use ideapot_application::{
    ports::{
        ai_session::{erased_turn_text, TurnSlot},
        workbench_topic_of, AccessReadPort, AiSessionReadPort, CursorTokenPort, PortError,
        ProjectionVersion, TopicListPort, WorkbenchReadPort, TOPIC_PROJECTION_NAME,
    },
    AiSessionEvent, AiSessionState, AiSessionView, ContentRef, DataProcessingApprovalSet,
    DomainEvent, SessionInsight, SessionSummary, SessionTurn, TopicAccessFacts,
    TopicAccessSnapshot, TopicAiContext, TopicListItem,
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash},
    LedgerPosition, Uuid,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone)]
pub struct TursoTopicStore {
    commit: super::TursoCommit,
    cursor: ChaChaCursorToken,
}

impl TursoTopicStore {
    /// Create exactly one store per commit adapter so reads share its
    /// single-writer barrier with commits; clone it for other readers.
    pub fn new(commit: super::TursoCommit) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            commit,
            cursor: ChaChaCursorToken::from_env()?,
        })
    }

    fn cursor_token(&self, position: i64) -> Result<String, PortError> {
        self.cursor
            .encode(LedgerPosition::try_from(position).map_err(storage_error)?)
    }

    /// Catch the topic projection family up to the ledger head before a
    /// read: the replay is hash-verified (story 2.7's chain rules) and runs
    /// under the shared single-writer barrier inside `BEGIN IMMEDIATE`, so it
    /// serializes against in-process commits and cross-process writers (the
    /// engine's WAL coordination plus the connect-time busy timeout). A
    /// caught-up database skips the write path with two plain reads.
    async fn catch_up_topic_projections(&self) -> Result<(), PortError> {
        {
            let connection = super::connect(&self.commit.database)?;
            if let Some(current) =
                read_projection_version(&connection, TOPIC_PROJECTION_NAME).await?
            {
                let head = ledger_head(&connection).await?;
                if current.checkpoint.0 >= u64::try_from(head).map_err(storage_error)? {
                    return Ok(());
                }
            }
        }
        let _barrier = self.commit.barrier.lock().await;
        let mut connection = super::connect(&self.commit.database)?;
        let transaction = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Immediate)
            .await
            .map_err(storage_error)?;
        let outcome = replay_topic_projection(&transaction).await;
        match outcome {
            Ok(()) => transaction.commit().await.map_err(storage_error),
            Err(error) => {
                transaction.rollback().await.map_err(storage_error)?;
                Err(error)
            }
        }
    }
}

/// Replay hash-verified ledger rows after the projection checkpoint into the
/// topic·access·AI projections and advance the checkpoint, all inside the
/// caller's immediate transaction.
async fn replay_topic_projection(connection: &::turso::Connection) -> Result<(), PortError> {
    ensure_projection_version_row(connection, TOPIC_PROJECTION_NAME).await?;
    let current = read_projection_version(connection, TOPIC_PROJECTION_NAME)
        .await?
        .unwrap_or(ProjectionVersion {
            generation: 0,
            checkpoint: LedgerPosition::ZERO,
        });
    let head = ledger_head(connection).await?;
    let rows = query(
        connection,
        "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
         actor_kind,actor_id,payload,metadata,recorded_at,event_hash,prev_hash \
         FROM events WHERE sequence_number > ? AND sequence_number <= ? \
         ORDER BY sequence_number",
        vec![
            I(i64::try_from(current.checkpoint.0).map_err(storage_error)?),
            I(head),
        ],
    )
    .await?;
    // Anchor every stream at its first row inside the replay window
    // (story 2.7 patch pass): version 1 links genesis, a later version
    // links the actual stored predecessor's event_hash.
    let mut chain = ProjectionRebuildChain::default();
    let mut first_in_window: HashMap<Uuid, (i64, i64)> = HashMap::new();
    for row in &rows {
        let stream_id = canonical_uuid("stream_id", &row.text(1)?)?;
        first_in_window
            .entry(stream_id)
            .or_insert((row.integer(0)?, row.integer(2)?));
    }
    for (stream_id, (sequence, stored_version)) in first_in_window {
        let version = u64::try_from(stored_version)
            .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?;
        if version == 0 {
            return Err(PortError::Unavailable(format!(
                "event hash chain integrity at sequence {sequence}: \
                 stream version must be positive"
            )));
        }
        if version == 1 {
            chain.anchor(stream_id, 0, genesis_prev_hash());
            continue;
        }
        let predecessor = query(
            connection,
            "SELECT event_hash FROM events WHERE stream_id = ? AND stream_version = ?",
            vec![T(stream_id.to_string()), I(stored_version - 1)],
        )
        .await?
        .first()
        .ok_or_else(|| {
            PortError::Unavailable(format!(
                "event hash chain integrity at sequence {sequence}: \
                 no stored predecessor at stream version {}",
                version - 1
            ))
        })?
        .blob(0)?;
        let raw: [u8; 32] = predecessor.as_slice().try_into().map_err(|_| {
            PortError::Unavailable(format!(
                "event hash chain integrity at sequence {sequence}: \
                 predecessor event_hash must be exactly 32 bytes"
            ))
        })?;
        chain.anchor(stream_id, version - 1, Hash::from_bytes(raw));
    }
    for row in &rows {
        let position = row.integer(0)?;
        let stream_version = u64::try_from(row.integer(2)?)
            .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?;
        let recorded = decode_rebuild_row(row, &mut chain)?;
        apply_topic_projection(
            connection,
            &recorded.event,
            recorded.header.stream_id,
            stream_version,
            position,
        )
        .await?;
    }
    advance_projection_version(
        connection,
        TOPIC_PROJECTION_NAME,
        current,
        ProjectionVersion {
            generation: current.generation,
            checkpoint: LedgerPosition::try_from(head).map_err(storage_error)?,
        },
    )
    .await?;
    Ok(())
}

async fn ledger_head(connection: &::turso::Connection) -> Result<i64, PortError> {
    query(
        connection,
        "SELECT COALESCE(MAX(sequence_number), 0) FROM events",
        vec![],
    )
    .await?[0]
        .integer(0)
}

/// Strictly parse a uuid-valued TEXT column (AD-2/AD-12 canonical
/// lowercase-hyphen form); anything else is corruption, not input.
pub(super) fn canonical_uuid(column: &str, raw: &str) -> Result<Uuid, PortError> {
    let invalid = || {
        PortError::Unavailable(format!(
            "malformed {column} identity (expected canonical UUID text): {raw}"
        ))
    };
    let parsed: Uuid = raw.parse().map_err(|_| invalid())?;
    if parsed.to_string() != raw {
        return Err(invalid());
    }
    Ok(parsed)
}

// ── projection fold (shared by the commit path and the verified replay) ─────

/// Fold one event into the disposable topic·access·AI projections (Q1=C: one
/// projection family behind one `ProjectionStorePort` checkpoint). Mirrors the
/// pg fold so the two backends can never produce different projection state.
/// Every statement is idempotent, so replaying from the checkpoint refolds
/// safely.
pub(super) async fn apply_topic_projection(
    connection: &::turso::Connection,
    event: &DomainEvent,
    stream_id: Uuid,
    stream_version: u64,
    position: i64,
) -> Result<(), PortError> {
    use ideapot_application::DomainEvent;

    project_workbench_event(connection, event, stream_id, position).await?;
    match event {
        DomainEvent::TopicOpened(opened) => {
            execute(
                connection,
                "INSERT INTO topic_list_projection \
                 (topic_id, owner_id, title_content_id, title_version, \
                  purpose_content_id, purpose_version, ledger_position) \
                 VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT (topic_id) DO NOTHING",
                vec![
                    T(opened.topic_id.to_string()),
                    T(opened.owner_id.to_string()),
                    T(opened.title.content_id.to_string()),
                    I(i64::try_from(opened.title.version).map_err(storage_error)?),
                    T(opened.purpose.content_id.to_string()),
                    I(i64::try_from(opened.purpose.version).map_err(storage_error)?),
                    I(position),
                ],
            )
            .await?;
            execute(
                connection,
                "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                 VALUES (?, ?, ?) ON CONFLICT (topic_id, member_id) DO NOTHING",
                vec![
                    T(opened.topic_id.to_string()),
                    T(opened.owner_id.to_string()),
                    I(position),
                ],
            )
            .await?;
        }
        DomainEvent::TopicMemberAdmitted(event) => {
            execute(
                connection,
                "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                 VALUES (?, ?, ?) ON CONFLICT (topic_id, member_id) \
                 DO UPDATE SET ledger_position = excluded.ledger_position",
                vec![
                    T(event.topic_id.to_string()),
                    T(event.member_id.to_string()),
                    I(position),
                ],
            )
            .await?;
        }
        DomainEvent::TopicMemberRemoved(event) => {
            execute(
                connection,
                "DELETE FROM topic_member_projection WHERE topic_id = ? AND member_id = ?",
                vec![
                    T(event.topic_id.to_string()),
                    T(event.member_id.to_string()),
                ],
            )
            .await?;
            execute(
                connection,
                "DELETE FROM topic_related_projection WHERE topic_id = ? AND member_id = ?",
                vec![
                    T(event.topic_id.to_string()),
                    T(event.member_id.to_string()),
                ],
            )
            .await?;
        }
        DomainEvent::TopicMemberRelated(event) => {
            execute(
                connection,
                "INSERT INTO topic_related_projection \
                 (topic_id, member_id, reason_content_id, reason_version, ledger_position) \
                 VALUES (?, ?, ?, ?, ?) ON CONFLICT (topic_id, member_id) \
                 DO UPDATE SET reason_content_id = excluded.reason_content_id, \
                 reason_version = excluded.reason_version, \
                 ledger_position = excluded.ledger_position",
                vec![
                    T(event.topic_id.to_string()),
                    T(event.member_id.to_string()),
                    T(event.reason.content_id.to_string()),
                    I(i64::try_from(event.reason.version).map_err(storage_error)?),
                    I(position),
                ],
            )
            .await?;
        }
        DomainEvent::AiSession(AiSessionEvent::SessionOpened {
            session_id,
            topic_id,
            owner_id,
            title,
            purpose,
            question_limit,
        }) => {
            execute(
                connection,
                "INSERT INTO ai_session_projection \
                 (session_id, topic_id, owner_id, title_content_id, title_version, \
                  purpose_content_id, purpose_version, question_limit, ledger_position) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (session_id) DO NOTHING",
                vec![
                    T(session_id.to_string()),
                    T(topic_id.to_string()),
                    T(owner_id.to_string()),
                    T(title.content_id.to_string()),
                    I(i64::try_from(title.version).map_err(storage_error)?),
                    T(purpose.content_id.to_string()),
                    I(i64::try_from(purpose.version).map_err(storage_error)?),
                    I(i64::from(*question_limit)),
                    I(position),
                ],
            )
            .await?;
        }
        DomainEvent::AiSession(session_event) => {
            update_ai_session_projection(connection, session_event, position).await?;
        }
        DomainEvent::DataProcessingApproved(approval) => {
            let hosted_tools =
                serde_json::to_string(&approval.hosted_tools).map_err(storage_error)?;
            let approved_topic_ids = serde_json::to_string(
                &approval
                    .approved_topic_ids
                    .iter()
                    .map(Uuid::to_string)
                    .collect::<Vec<_>>(),
            )
            .map_err(storage_error)?;
            execute(
                connection,
                "INSERT INTO data_processing_approval \
                 (approval_id, provider, model_id, purpose, store_responses, hosted_tools, \
                  approver_id, approved_topic_ids, ledger_position) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (approval_id) DO NOTHING",
                vec![
                    T(stream_id.to_string()),
                    T(approval.provider.clone()),
                    T(approval.model_id.clone()),
                    T(approval.purpose.clone()),
                    I(i64::from(approval.store_responses)),
                    T(hosted_tools),
                    T(approval.approver_id.to_string()),
                    T(approved_topic_ids),
                    I(position),
                ],
            )
            .await?;
            // Cutover fold: an earlier list-shaped approval restarts the keyed
            // approvals from its own list; position-guarded like the keyed arms.
            execute(
                connection,
                "DELETE FROM data_processing_key_approval WHERE ledger_position < ?",
                vec![I(position)],
            )
            .await?;
            let hosted_tools =
                serde_json::to_string(&approval.hosted_tools).map_err(storage_error)?;
            for topic_id in &approval.approved_topic_ids {
                execute(
                    connection,
                    "INSERT INTO data_processing_key_approval \
                     (topic_id, provider, purpose, model_id, store_responses, hosted_tools, \
                      approver_id, version, ledger_position) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?) \
                     ON CONFLICT (topic_id, provider, purpose) DO NOTHING",
                    vec![
                        T(topic_id.to_string()),
                        T(approval.provider.clone()),
                        T(approval.purpose.clone()),
                        T(approval.model_id.clone()),
                        I(i64::from(approval.store_responses)),
                        T(hosted_tools.clone()),
                        T(approval.approver_id.to_string()),
                        I(position),
                    ],
                )
                .await?;
            }
        }
        DomainEvent::DataProcessingApprovalSet(approval) => {
            let existing = query(
                connection,
                "SELECT version, ledger_position FROM data_processing_key_approval \
                 WHERE topic_id = ? AND provider = ? AND purpose = ?",
                vec![
                    T(approval.topic_id.to_string()),
                    T(approval.provider.clone()),
                    T(approval.purpose.clone()),
                ],
            )
            .await?;
            let hosted_tools =
                serde_json::to_string(&approval.hosted_tools).map_err(storage_error)?;
            let flag = |value: Option<bool>| value.map_or(Cell::Null, |v| I(i64::from(v)));
            let text = |value: &Option<String>| value.clone().map_or(Cell::Null, T);
            match existing.first() {
                // Already folded: a refold from an earlier checkpoint.
                Some(row) if row.integer(1)? >= position => {}
                Some(row) => {
                    execute(
                        connection,
                        "UPDATE data_processing_key_approval SET model_id = ?, \
                         store_responses = ?, hosted_tools = ?, approver_id = ?, \
                         training_use_excluded = ?, abuse_log_retention_accepted = ?, \
                         abuse_log_note = ?, subprocessors_reviewed_on = ?, revoked_by = NULL, \
                         version = ?, ledger_position = ? \
                         WHERE topic_id = ? AND provider = ? AND purpose = ?",
                        vec![
                            T(approval.model_id.clone()),
                            I(i64::from(approval.store_responses)),
                            T(hosted_tools),
                            T(approval.approver_id.to_string()),
                            flag(approval.criteria.training_use_excluded),
                            flag(approval.criteria.abuse_log_retention_accepted),
                            text(&approval.criteria.abuse_log_note),
                            text(&approval.criteria.subprocessors_reviewed_on),
                            I(row.integer(0)? + 1),
                            I(position),
                            T(approval.topic_id.to_string()),
                            T(approval.provider.clone()),
                            T(approval.purpose.clone()),
                        ],
                    )
                    .await?;
                }
                None => {
                    execute(
                        connection,
                        "INSERT INTO data_processing_key_approval \
                         (topic_id, provider, purpose, model_id, store_responses, hosted_tools, \
                          approver_id, training_use_excluded, abuse_log_retention_accepted, \
                          abuse_log_note, subprocessors_reviewed_on, revoked_by, version, \
                          ledger_position) \
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 1, ?)",
                        vec![
                            T(approval.topic_id.to_string()),
                            T(approval.provider.clone()),
                            T(approval.purpose.clone()),
                            T(approval.model_id.clone()),
                            I(i64::from(approval.store_responses)),
                            T(hosted_tools),
                            T(approval.approver_id.to_string()),
                            flag(approval.criteria.training_use_excluded),
                            flag(approval.criteria.abuse_log_retention_accepted),
                            text(&approval.criteria.abuse_log_note),
                            text(&approval.criteria.subprocessors_reviewed_on),
                            I(position),
                        ],
                    )
                    .await?;
                }
            }
        }
        DomainEvent::DataProcessingApprovalRevoked(revoked) => {
            let existing = query(
                connection,
                "SELECT version, ledger_position FROM data_processing_key_approval \
                 WHERE topic_id = ? AND provider = ? AND purpose = ?",
                vec![
                    T(revoked.topic_id.to_string()),
                    T(revoked.provider.clone()),
                    T(revoked.purpose.clone()),
                ],
            )
            .await?;
            if let Some(row) = existing.first() {
                if row.integer(1)? < position {
                    execute(
                        connection,
                        "UPDATE data_processing_key_approval SET revoked_by = ?, version = ?, \
                         ledger_position = ? \
                         WHERE topic_id = ? AND provider = ? AND purpose = ?",
                        vec![
                            T(revoked.revoked_by.to_string()),
                            I(row.integer(0)? + 1),
                            I(position),
                            T(revoked.topic_id.to_string()),
                            T(revoked.provider.clone()),
                            T(revoked.purpose.clone()),
                        ],
                    )
                    .await?;
                }
            }
        }
        DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicInvariantProposed(_)
        | DomainEvent::TopicInvariantRevised(_)
        | DomainEvent::TopicKeyQuestionPosed(_)
        | DomainEvent::AlignmentRecorded(_)
        | DomainEvent::AlignmentInvalidated(_)
        | DomainEvent::TopicContextAdvanced(_)
        | DomainEvent::MaterialRevised(_)
        | DomainEvent::MaterialWithdrawn(_)
        | DomainEvent::MaterialDeletionRequested(_)
        | DomainEvent::MaterialAccessLost(_)
        | DomainEvent::MaterialUpstreamChanged(_)
        | DomainEvent::MaterialAccessRestored(_)
        | DomainEvent::StanceRecorded(_)
        | DomainEvent::DecisionProposed(_)
        | DomainEvent::DecisionRevised(_)
        | DomainEvent::DecisionStatementRecorded(_)
        | DomainEvent::DecisionOfficialized(_)
        | DomainEvent::MaterialRegistered(_)
        | DomainEvent::ItemShared(_)
        | DomainEvent::ShareStopped(_)
        | DomainEvent::ClaimRecorded(_)
        | DomainEvent::ClaimReviewed(_)
        | DomainEvent::ClaimRelated(_)
        | DomainEvent::ObjectionRaised(_)
        | DomainEvent::ObjectionPositionMaintained(_)
        | DomainEvent::ObjectionResolved(_)
        | DomainEvent::AnchorReceiptRecorded(_)
        | DomainEvent::ArtifactImported(_)
        | DomainEvent::ArtifactVersionCreated(_)
        | DomainEvent::ArtifactLinkedToTopic(_)
        | DomainEvent::ArtifactImpactRecorded(_)
        | DomainEvent::CommentAdded(_)
        | DomainEvent::CommentAnchored(_)
        | DomainEvent::ConstitutionAmended(_)
        | DomainEvent::ConstitutionGenesis(_)
        | DomainEvent::SharingAdminDesignated(_)
        | DomainEvent::SharingAdminRevoked(_)
        | DomainEvent::SharingDefaultSet(_)
        | DomainEvent::ExpertExchange(_)
        | DomainEvent::Notification(_)
        | DomainEvent::Execution(_)
        | DomainEvent::Reconsideration(_)
        | DomainEvent::ScopeObjection(_)
        | DomainEvent::ClientRelay(_)
        | DomainEvent::GeneratedArtifact(_)
        | DomainEvent::Concept(_)
        | DomainEvent::Delivery(_)
        | DomainEvent::ConnectorScope(_)
        | DomainEvent::RoundOpened(_) => {}
    }
    if matches!(
        event,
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
        execute(
            connection,
            "INSERT INTO topic_access_version_projection \
             (topic_id, stream_version, ledger_position) VALUES (?, ?, ?) \
             ON CONFLICT (topic_id) DO UPDATE SET \
             stream_version = excluded.stream_version, \
             ledger_position = excluded.ledger_position",
            vec![
                T(stream_id.to_string()),
                I(i64::try_from(stream_version).map_err(storage_error)?),
                I(position),
            ],
        )
        .await?;
    }
    Ok(())
}

/// Stream → workbench topic attribution with the pg rule: the shared helper
/// decides membership and the first attribution of a stream wins (the conflict
/// update only advances ledger_position, never topic_id).
async fn project_workbench_event(
    connection: &::turso::Connection,
    event: &DomainEvent,
    stream_id: Uuid,
    position: i64,
) -> Result<(), PortError> {
    use ideapot_application::DomainEvent;
    // Artifact links are multi-topic facts, discovered directly from the ledger.
    if matches!(
        event,
        DomainEvent::ArtifactLinkedToTopic(_) | DomainEvent::ArtifactImpactRecorded(_)
    ) {
        return Ok(());
    }

    let Some(topic_id) = workbench_topic_of(event) else {
        return Ok(());
    };
    if let DomainEvent::TopicPurposeRevised(event) = event {
        execute(
            connection,
            "UPDATE topic_list_projection SET purpose_content_id = ?, purpose_version = ? \
             WHERE topic_id = ? AND purpose_version < ?",
            vec![
                T(event.purpose.content_id.to_string()),
                I(i64::try_from(event.purpose.version).map_err(storage_error)?),
                T(event.topic_id.to_string()),
                I(i64::try_from(event.purpose.version).map_err(storage_error)?),
            ],
        )
        .await?;
    }
    execute(
        connection,
        "INSERT INTO topic_workbench_stream_projection(stream_id, topic_id, ledger_position) \
         VALUES (?, ?, ?) ON CONFLICT (stream_id) DO UPDATE SET \
         ledger_position = MAX(topic_workbench_stream_projection.ledger_position, \
                               excluded.ledger_position)",
        vec![
            T(stream_id.to_string()),
            T(topic_id.to_string()),
            I(position),
        ],
    )
    .await?;
    Ok(())
}

async fn update_ai_session_projection(
    connection: &::turso::Connection,
    event: &AiSessionEvent,
    position: i64,
) -> Result<(), PortError> {
    match event {
        AiSessionEvent::QuestionBudgetDebited { session_id, used } => {
            execute(
                connection,
                "UPDATE ai_session_projection SET questions_used = ?, resumed = 0, \
                 ledger_position = ? WHERE session_id = ?",
                vec![I(i64::from(*used)), I(position), T(session_id.to_string())],
            )
            .await?;
        }
        AiSessionEvent::ModelCallAdmitted(admitted) => {
            execute(
                connection,
                "UPDATE ai_session_projection SET questions_used = ?, resumed = 0, \
                 ledger_position = ? WHERE session_id = ?",
                vec![
                    I(i64::from(admitted.used)),
                    I(position),
                    T(admitted.session_id.to_string()),
                ],
            )
            .await?;
        }
        AiSessionEvent::QuestionBudgetExhausted { session_id } => {
            execute(
                connection,
                "UPDATE ai_session_projection SET exhausted = 1, resumed = 0, \
                 ledger_position = ? WHERE session_id = ?",
                vec![I(position), T(session_id.to_string())],
            )
            .await?;
        }
        AiSessionEvent::QuestionLimitRaised {
            session_id,
            new_limit,
        } => {
            execute(
                connection,
                "UPDATE ai_session_projection SET question_limit = ?, ledger_position = ? \
                 WHERE session_id = ?",
                vec![
                    I(i64::from(*new_limit)),
                    I(position),
                    T(session_id.to_string()),
                ],
            )
            .await?;
        }
        AiSessionEvent::AiSessionResumed { session_id, .. } => {
            execute(
                connection,
                "UPDATE ai_session_projection SET exhausted = 0, resumed = 1, \
                 ledger_position = ? WHERE session_id = ?",
                vec![I(position), T(session_id.to_string())],
            )
            .await?;
        }
        AiSessionEvent::QuestionAnswered { .. }
        | AiSessionEvent::EvidenceUsed { .. }
        | AiSessionEvent::InsightRecorded { .. }
        | AiSessionEvent::SummaryComposed { .. }
        | AiSessionEvent::ExpertRequestRecorded { .. }
        | AiSessionEvent::ExpertRequestDispatched { .. }
        | AiSessionEvent::KeyQuestionsAdopted { .. }
        | AiSessionEvent::ModelCallOutputRecorded { .. }
        | AiSessionEvent::AutomaticRun(_)
        | AiSessionEvent::SessionOpened { .. } => {}
    }
    Ok(())
}

// ── hash-verified replay decode ─────────────────────────────────────────────

/// Per-stream hash-chain state accumulated across one rebuild window (the
/// story 2.7 patch-pass rule, mirroring the pg adapter).
#[derive(Default)]
struct ProjectionRebuildChain {
    streams: HashMap<Uuid, (u64, Hash)>,
}

impl ProjectionRebuildChain {
    /// Seed the expected predecessor for a stream's FIRST row inside the
    /// replay window: version 1 anchors to genesis, a later version anchors
    /// to the actual stored predecessor row's `event_hash`.
    fn anchor(&mut self, stream_id: Uuid, previous_version: u64, previous_hash: Hash) {
        self.streams
            .insert(stream_id, (previous_version, previous_hash));
    }
}

/// Decode an `events` row for a projection replay: everything the ledger
/// reader verifies, plus the stored chain columns — `event_hash` must equal
/// `event_hash(prev_hash, header)` and consecutive rows of a stream inside
/// the window must link. A divergent or tampered row is rejected loudly.
fn decode_rebuild_row(
    row: &Row,
    chain: &mut ProjectionRebuildChain,
) -> Result<ideapot_application::RecordedDomainEvent, PortError> {
    let recorded = super::ledger::decode(row)?;
    let event_type = row.text(4)?;
    let sequence = row.integer(0)?;
    let stream_version = u64::try_from(row.integer(2)?)
        .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?;
    let parse_hash = |column: &str, bytes: &[u8]| -> Result<Hash, PortError> {
        let mut raw = [0_u8; 32];
        if bytes.len() != raw.len() {
            return Err(PortError::Unavailable(format!(
                "event hash chain integrity ({event_type}) at sequence {sequence}: \
                 {column} must be exactly 32 bytes"
            )));
        }
        raw.copy_from_slice(bytes);
        Ok(Hash::from_bytes(raw))
    };
    let stored_event_hash = parse_hash("event_hash", &row.blob(10)?)?;
    let prev_hash = parse_hash("prev_hash", &row.blob(11)?)?;
    if event_hash(&prev_hash, &recorded.header) != stored_event_hash {
        return Err(PortError::Unavailable(format!(
            "event hash chain integrity ({event_type}) at sequence {sequence}: \
             stored event_hash does not match hash(prev_hash, header)"
        )));
    }
    if let Some(&(previous_version, previous_hash)) = chain.streams.get(&recorded.header.stream_id)
    {
        if stream_version != previous_version + 1 || prev_hash != previous_hash {
            return Err(PortError::Unavailable(format!(
                "event hash chain integrity ({event_type}) at sequence {sequence}: \
                 prev_hash does not link the preceding event of the stream"
            )));
        }
    }
    chain.streams.insert(
        recorded.header.stream_id,
        (stream_version, stored_event_hash),
    );
    Ok(recorded)
}

// ── shared read helpers ─────────────────────────────────────────────────────

async fn snapshot_content(
    connection: &::turso::Connection,
    reference: &ContentRef,
) -> Result<String, PortError> {
    query(
        connection,
        "SELECT body FROM topic_content WHERE content_id = ? AND version = ?",
        vec![
            T(reference.content_id.to_string()),
            I(i64::try_from(reference.version).map_err(storage_error)?),
        ],
    )
    .await?
    .first()
    .map(|row| row.text(0))
    .transpose()?
    .ok_or_else(|| storage_error("missing session content"))
}

/// A turn's question or answer: the stored body, or for a reference with an
/// erasure record the text a reader gets of an erased output. A body that is
/// missing without a record stays an error.
async fn snapshot_turn_text(
    connection: &::turso::Connection,
    reference: &ContentRef,
    slot: TurnSlot,
) -> Result<String, PortError> {
    let version = i64::try_from(reference.version).map_err(storage_error)?;
    let bodies = query(
        connection,
        "SELECT body FROM topic_content WHERE content_id = ? AND version = ?",
        vec![T(reference.content_id.to_string()), I(version)],
    )
    .await?;
    if let Some(row) = bodies.first() {
        return row.text(0);
    }
    let erased = query(
        connection,
        "SELECT 1 FROM content_erasure WHERE content_id = ? AND version = ?",
        vec![T(reference.content_id.to_string()), I(version)],
    )
    .await?;
    if erased.is_empty() {
        Err(storage_error("missing session content"))
    } else {
        Ok(erased_turn_text(slot))
    }
}

/// The projection row plus the session's stream version.
async fn session_row(
    connection: &::turso::Connection,
    session_id: Uuid,
) -> Result<Option<(AiSessionState, u64)>, PortError> {
    let row = query(
        connection,
        "SELECT session_id, topic_id, owner_id, title_content_id, title_version, \
                purpose_content_id, purpose_version, question_limit, questions_used, \
                exhausted, resumed, \
                COALESCE((SELECT MAX(stream_version) FROM events WHERE stream_id = ?), 0) \
         FROM ai_session_projection WHERE session_id = ?",
        vec![T(session_id.to_string()), T(session_id.to_string())],
    )
    .await?
    .into_iter()
    .next();
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some((
        AiSessionState {
            session_id: canonical_uuid("session_id", &row.text(0)?)?,
            topic_id: canonical_uuid("topic_id", &row.text(1)?)?,
            owner_id: canonical_uuid("owner_id", &row.text(2)?)?,
            title: ContentRef {
                content_id: canonical_uuid("title_content_id", &row.text(3)?)?,
                version: u64::try_from(row.integer(4)?).map_err(storage_error)?,
            },
            purpose: ContentRef {
                content_id: canonical_uuid("purpose_content_id", &row.text(5)?)?,
                version: u64::try_from(row.integer(6)?).map_err(storage_error)?,
            },
            question_limit: u32::try_from(row.integer(7)?).map_err(storage_error)?,
            questions_used: u32::try_from(row.integer(8)?).map_err(storage_error)?,
            exhausted: row.integer(9)? != 0,
            resumed: row.integer(10)? != 0,
        },
        u64::try_from(row.integer(11)?).map_err(storage_error)?,
    )))
}

/// Members, related members, topic version and authorization position for one
/// topic row of the topic list projection.
async fn access_snapshot(
    connection: &::turso::Connection,
    topic_id: Uuid,
    authorization_position: i64,
) -> Result<TopicAccessSnapshot, PortError> {
    let members = uuid_column(
        connection,
        "SELECT member_id FROM topic_member_projection WHERE topic_id = ? ORDER BY member_id",
        topic_id,
    )
    .await?;
    let related = uuid_column(
        connection,
        "SELECT member_id FROM topic_related_projection WHERE topic_id = ? ORDER BY member_id",
        topic_id,
    )
    .await?;
    let topic_version = stream_version(connection, topic_id).await?;
    Ok(TopicAccessSnapshot {
        facts: TopicAccessFacts {
            topic_id,
            members: members.into_iter().collect::<BTreeSet<_>>(),
            related: related.into_iter().collect::<BTreeSet<_>>(),
            version: topic_version,
        },
        authorization_position: LedgerPosition::try_from(authorization_position)
            .map_err(storage_error)?,
    })
}

async fn uuid_column(
    connection: &::turso::Connection,
    sql: &str,
    id: Uuid,
) -> Result<Vec<Uuid>, PortError> {
    query(connection, sql, vec![T(id.to_string())])
        .await?
        .iter()
        .map(|row| canonical_uuid("member_id", &row.text(0)?))
        .collect()
}

async fn stream_version(
    connection: &::turso::Connection,
    topic_id: Uuid,
) -> Result<u64, PortError> {
    u64::try_from(
        query(
            connection,
            "SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = ?",
            vec![T(topic_id.to_string())],
        )
        .await?[0]
            .integer(0)?,
    )
    .map_err(storage_error)
}

async fn topic_ids_of_member(
    connection: &::turso::Connection,
    principal: Uuid,
) -> Result<Vec<Uuid>, PortError> {
    uuid_column(
        connection,
        "SELECT topic_id FROM topic_member_projection WHERE member_id = ? ORDER BY topic_id",
        principal,
    )
    .await
}

// ── read ports ──────────────────────────────────────────────────────────────

#[async_trait::async_trait]
impl TopicListPort for TursoTopicStore {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<ideapot_application::ports::topic::TopicListSnapshot, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let authorization_position = ledger_head(&read).await?;
            let rows = query(
                &read,
                "SELECT topic_id, title_content_id, title_version, ledger_position \
                 FROM topic_list_projection \
                 WHERE EXISTS (SELECT 1 FROM topic_member_projection m \
                               WHERE m.topic_id = topic_list_projection.topic_id \
                                 AND m.member_id = ?) \
                 ORDER BY ledger_position",
                vec![T(principal.to_string())],
            )
            .await?;
            let mut list = Vec::with_capacity(rows.len());
            for row in &rows {
                let topic_id = canonical_uuid("topic_id", &row.text(0)?)?;
                let title_content_id = canonical_uuid("title_content_id", &row.text(1)?)?;
                let title_version = u64::try_from(row.integer(2)?).map_err(storage_error)?;
                let item_position = row.integer(3)?;
                let title = query(
                    &read,
                    "SELECT body FROM topic_content WHERE content_id = ? AND version = ?",
                    vec![
                        T(title_content_id.to_string()),
                        I(i64::try_from(title_version).map_err(storage_error)?),
                    ],
                )
                .await?
                .first()
                .ok_or_else(|| storage_error("missing topic title content"))?
                .text(0)?;
                let access = access_snapshot(&read, topic_id, authorization_position).await?;
                list.push((
                    TopicListItem {
                        topic_id,
                        title,
                        cursor: self.cursor_token(item_position)?,
                    },
                    access,
                ));
            }
            Ok((
                list,
                LedgerPosition::try_from(authorization_position).map_err(storage_error)?,
            ))
        }
        .await;
        finish_read(read, outcome).await
    }
}

#[async_trait::async_trait]
impl AccessReadPort for TursoTopicStore {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let exists = !query(
                &read,
                "SELECT 1 FROM topic_list_projection WHERE topic_id = ?",
                vec![T(topic_id.to_string())],
            )
            .await?
            .is_empty();
            if !exists {
                return Ok(None);
            }
            let authorization_position = ledger_head(&read).await?;
            Ok(Some(
                access_snapshot(&read, topic_id, authorization_position).await?,
            ))
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let authorization_position = ledger_head(&read).await?;
            let mut snapshots = Vec::new();
            for topic_id in topic_ids_of_member(&read, principal).await? {
                snapshots.push(access_snapshot(&read, topic_id, authorization_position).await?);
            }
            Ok(snapshots)
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn sharing_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        use ideapot_application::ports::LedgerReaderPort;
        let events = self
            .commit
            .ledger()
            .load_events(ideapot_application::sharing_policy::workspace_policy_stream_id())
            .await?;
        Ok(ideapot_application::SharingAdministrators::from_events(
            &events,
        ))
    }
}

#[async_trait::async_trait]
impl WorkbenchReadPort for TursoTopicStore {
    async fn sharing_policy_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        <Self as AccessReadPort>::sharing_administrators(self).await
    }

    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::WorkbenchSnapshot>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let exists = !query(
                &read,
                "SELECT 1 FROM topic_list_projection WHERE topic_id = ?",
                vec![T(topic_id.to_string())],
            )
            .await?
            .is_empty();
            if !exists {
                return Ok(None);
            }
            let authorization_position = ledger_head(&read).await?;
            let access = access_snapshot(&read, topic_id, authorization_position).await?;
            let rows = query(
                &read,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
                 actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE stream_id = ? OR stream_id IN \
                 (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = ?) \
                 OR stream_id IN (SELECT stream_id FROM events WHERE event_type = 'ArtifactLinkedToTopic' \
                     AND json_extract(metadata, '$.event.topic_id') = ?) \
                 ORDER BY sequence_number",
                vec![
                    T(topic_id.to_string()),
                    T(topic_id.to_string()),
                    T(topic_id.to_string()),
                ],
            )
            .await?;
            let mut events = rows
                .iter()
                .map(super::ledger::decode)
                .collect::<Result<Vec<_>, _>>()?;
            let artifact_streams = ideapot_application::ports::workbench::topic_artifact_snapshot(
                topic_id, &mut events,
            );
            let mut account_ids = access.facts.members.clone();
            account_ids.extend(
                events
                    .iter()
                    .filter_map(|event| event.header.actor.id.parse::<Uuid>().ok()),
            );
            let handles = if account_ids.is_empty() {
                BTreeMap::new()
            } else {
                let placeholders = vec!["?"; account_ids.len()].join(",");
                query(
                    &read,
                    &format!(
                        "SELECT account_id, handle FROM accounts WHERE account_id IN ({placeholders})"
                    ),
                    account_ids
                        .iter()
                        .map(|id| T(id.to_string()))
                        .collect(),
                )
                .await?
                .iter()
                .map(|row| {
                    Ok((
                        canonical_uuid("account_id", &row.text(0)?)?,
                        row.text(1)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>, PortError>>()?
            };
            Ok(Some(ideapot_application::ports::WorkbenchSnapshot {
                access,
                events,
                handles,
                artifact_streams,
            }))
        }
        .await;
        finish_read(read, outcome).await
    }
}

#[async_trait::async_trait]
impl ideapot_application::ports::NotificationPolicyReadPort for TursoTopicStore {
    async fn notification_policy_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::NotificationPolicySnapshot>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let exists = !query(
                &read,
                "SELECT 1 FROM topic_list_projection WHERE topic_id = ?",
                vec![T(topic_id.to_string())],
            )
            .await?
            .is_empty();
            if !exists {
                return Ok(None);
            }
            let authorization_position = ledger_head(&read).await?;
            let access = access_snapshot(&read, topic_id, authorization_position).await?;
            let mut parameters = vec![T(topic_id.to_string()), T(topic_id.to_string())];
            parameters.extend(
                crate::event_wire::NOTIFICATION_POLICY_EVENT_TYPES
                    .iter()
                    .map(|name| T((*name).to_owned())),
            );
            parameters.push(T(topic_id.to_string()));
            // Same candidate streams as the workbench read; the correlated
            // NOT EXISTS drops the artifact streams linked to this topic.
            let rows = query(
                &read,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
                 actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE (stream_id = ? OR stream_id IN \
                 (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = ?)) \
                 AND event_type IN (?,?,?) \
                 AND NOT EXISTS (SELECT 1 FROM events l WHERE l.stream_id = events.stream_id \
                     AND l.event_type = 'ArtifactLinkedToTopic' \
                     AND json_extract(l.metadata, '$.event.topic_id') = ?) \
                 ORDER BY sequence_number",
                parameters,
            )
            .await?;
            let events = rows
                .iter()
                .map(super::ledger::decode)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(
                ideapot_application::ports::NotificationPolicySnapshot::from_events(
                    access, &events,
                ),
            ))
        }
        .await;
        finish_read(read, outcome).await
    }
}

#[async_trait::async_trait]
impl AiSessionReadPort for TursoTopicStore {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let Some((state, version)) = session_row(&read, session_id).await? else {
                return Ok(None);
            };
            let authorization_position = ledger_head(&read).await?;
            // Story 2.7: the AI view is reconstructed exclusively from
            // verified recorded rows — the shared decode re-canonicalizes the
            // metadata event and matches it against the hash-bound payload.
            let rows = query(
                &read,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
                 actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE stream_id = ? AND event_type = 'AiSession' \
                 ORDER BY stream_version",
                vec![T(session_id.to_string())],
            )
            .await?;
            let mut turns = Vec::new();
            let mut insights = Vec::new();
            let mut summaries = Vec::new();
            let mut expert_requests = Vec::new();
            let mut provenance = BTreeMap::new();
            let mut key_question_sets = Vec::new();
            let mut automatic_runs =
                ideapot_application::ports::automatic_questions::AutomaticRunsFold::default();
            for row in &rows {
                let recorded = super::ledger::decode(row)?;
                let ideapot_application::DomainEvent::AiSession(event) = recorded.event else {
                    return Err(storage_error(
                        "AiSession stream holds a non-AiSession event",
                    ));
                };
                let event_id = recorded.header.event_id;
                let command_id = recorded.header.causation_id;
                let recorded_at = recorded.header.recorded_at;
                match event {
                    AiSessionEvent::QuestionAnswered {
                        question, answer, ..
                    } => {
                        let question_text =
                            snapshot_turn_text(&read, &question, TurnSlot::Question).await?;
                        let answer_text =
                            snapshot_turn_text(&read, &answer, TurnSlot::Answer).await?;
                        turns.push(SessionTurn {
                            question: question_text,
                            answer: answer_text,
                            question_ref: question,
                            answer_ref: answer,
                            event_id,
                            provenance: None,
                        });
                    }
                    AiSessionEvent::InsightRecorded {
                        insight_id, body, ..
                    } => {
                        insights.push(SessionInsight { insight_id, body });
                    }
                    AiSessionEvent::SummaryComposed {
                        summary_id,
                        turns,
                        materials,
                        output,
                        ..
                    } => {
                        summaries.push(SessionSummary {
                            summary_id,
                            turns,
                            materials,
                            output,
                            provenance: None,
                        });
                    }
                    AiSessionEvent::EvidenceUsed {
                        output_id,
                        used_content,
                        used_event_ids,
                        facilitation_mode,
                        purpose,
                        ..
                    } => {
                        provenance.insert(
                            (output_id.content_id, output_id.version),
                            ideapot_application::SessionProvenance {
                                command_id,
                                output_id,
                                used_content,
                                used_event_ids,
                                facilitation_mode,
                                purpose,
                            },
                        );
                    }
                    event @ (AiSessionEvent::ExpertRequestRecorded { .. }
                    | AiSessionEvent::ExpertRequestDispatched { .. }) => {
                        ideapot_application::fold_expert_request(
                            &mut expert_requests,
                            &event,
                            event_id,
                            command_id,
                            recorded_at,
                        )?;
                    }
                    event @ AiSessionEvent::KeyQuestionsAdopted { .. } => {
                        ideapot_application::fold_key_question_set(
                            &mut key_question_sets,
                            &event,
                            event_id,
                            recorded_at,
                        )?;
                    }
                    event @ AiSessionEvent::AutomaticRun(_) => automatic_runs.apply(&event)?,
                    AiSessionEvent::SessionOpened { .. }
                    | AiSessionEvent::QuestionBudgetDebited { .. }
                    | AiSessionEvent::ModelCallAdmitted(_)
                    | AiSessionEvent::ModelCallOutputRecorded { .. }
                    | AiSessionEvent::QuestionBudgetExhausted { .. }
                    | AiSessionEvent::QuestionLimitRaised { .. }
                    | AiSessionEvent::AiSessionResumed { .. } => {}
                }
            }
            for request in &mut expert_requests {
                request.question = snapshot_content(&read, &request.question_ref).await?;
                request.reason = snapshot_content(&read, &request.reason_ref).await?;
            }
            for set in &mut key_question_sets {
                for question in &mut set.questions {
                    question.question = snapshot_content(&read, &question.question_ref).await?;
                    for (reference, text) in &mut question.misunderstandings {
                        *text = snapshot_content(&read, reference).await?;
                    }
                }
            }
            for turn in &mut turns {
                turn.provenance =
                    provenance.remove(&(turn.answer_ref.content_id, turn.answer_ref.version));
            }
            for summary in &mut summaries {
                summary.provenance =
                    provenance.remove(&(summary.output.content_id, summary.output.version));
            }
            let breadth_depth_checks = ideapot_application::split_breadth_depth_checks(&mut turns);
            let wording_clarifications =
                ideapot_application::split_wording_clarifications(&mut turns);
            let claim_drafts = ideapot_application::split_claim_drafts(&mut turns);
            let automatic_question_outputs =
                ideapot_application::ports::ai_session::split_automatic_question_outputs(
                    &mut turns,
                );
            let automatic_step_outputs =
                ideapot_application::ports::ai_session::split_automatic_step_outputs(&mut turns);
            let mut automatic_answers = BTreeMap::new();
            for reference in automatic_runs.recorded_answer_refs() {
                let body = snapshot_content(&read, &reference).await?;
                automatic_answers.insert((reference.content_id, reference.version), body);
            }
            let automatic_runs =
                automatic_runs.into_views(&automatic_question_outputs, &automatic_answers);
            Ok(Some(AiSessionView {
                state,
                version,
                authorization_position: LedgerPosition::try_from(authorization_position)
                    .map_err(storage_error)?,
                turns,
                breadth_depth_checks,
                wording_clarifications,
                claim_drafts,
                automatic_runs,
                automatic_question_outputs,
                automatic_step_outputs,
                insights,
                summaries,
                key_question_sets,
                expert_requests,
            }))
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            query(
                &read,
                "SELECT session_id, owner_id FROM ai_session_projection WHERE topic_id = ? \
                 ORDER BY session_id",
                vec![T(topic_id.to_string())],
            )
            .await?
            .iter()
            .map(|row| {
                Ok((
                    canonical_uuid("session_id", &row.text(0)?)?,
                    canonical_uuid("owner_id", &row.text(1)?)?,
                ))
            })
            .collect()
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let row = query(
                &read,
                "SELECT title_content_id, title_version, purpose_content_id, purpose_version \
                 FROM topic_list_projection WHERE topic_id = ?",
                vec![T(topic_id.to_string())],
            )
            .await?
            .into_iter()
            .next();
            let Some(row) = row else {
                return Ok(None);
            };
            let title = ContentRef {
                content_id: canonical_uuid("title_content_id", &row.text(0)?)?,
                version: u64::try_from(row.integer(1)?).map_err(storage_error)?,
            };
            let purpose = ContentRef {
                content_id: canonical_uuid("purpose_content_id", &row.text(2)?)?,
                version: u64::try_from(row.integer(3)?).map_err(storage_error)?,
            };
            let title_text = snapshot_content(&read, &title).await?;
            let purpose_text = snapshot_content(&read, &purpose).await?;
            let reflected_position = ledger_head(&read).await?;
            Ok(Some(TopicAiContext {
                topic_id,
                reflected_position: LedgerPosition::try_from(reflected_position)
                    .map_err(storage_error)?,
                title,
                purpose,
                title_text,
                purpose_text,
            }))
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let row = query(
                &read,
                &format!(
                    "SELECT {KEY_COLUMNS} FROM data_processing_key_approval \
                     WHERE topic_id = ? AND provider = ? AND purpose = ? \
                       AND revoked_by IS NULL"
                ),
                vec![
                    T(topic_id.to_string()),
                    T(provider.to_owned()),
                    T(purpose.to_owned()),
                ],
            )
            .await?
            .into_iter()
            .next();
            let Some(row) = row else {
                return Ok(None);
            };
            let authorization_position = ledger_head(&read).await?;
            Ok(Some((
                key_state_from_row(topic_id, &row)?.approval,
                LedgerPosition::try_from(authorization_position).map_err(storage_error)?,
            )))
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            for row in &session_event_rows(&read, session_id).await? {
                if let DomainEvent::AiSession(AiSessionEvent::ExpertRequestRecorded {
                    request_id: recorded_request,
                    recipient_id,
                    ..
                }) = super::ledger::decode(row)?.event
                {
                    if recorded_request == request_id {
                        return Ok(Some(recipient_id));
                    }
                }
            }
            Ok(None)
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let sessions = query(
                &read,
                "SELECT session_id, owner_id FROM ai_session_projection WHERE topic_id = ? \
                 ORDER BY session_id",
                vec![T(topic_id.to_string())],
            )
            .await?;
            let mut entries = Vec::new();
            for session in &sessions {
                let session_id = canonical_uuid("session_id", &session.text(0)?)?;
                let requester_id = canonical_uuid("owner_id", &session.text(1)?)?;
                let mut folded = Vec::new();
                for row in &session_event_rows(&read, session_id).await? {
                    let recorded = super::ledger::decode(row)?;
                    if let DomainEvent::AiSession(
                        event @ (AiSessionEvent::ExpertRequestRecorded { .. }
                        | AiSessionEvent::ExpertRequestDispatched { .. }),
                    ) = &recorded.event
                    {
                        ideapot_application::fold_expert_request(
                            &mut folded,
                            event,
                            recorded.header.event_id,
                            recorded.header.causation_id,
                            recorded.header.recorded_at,
                        )?;
                    }
                }
                for mut request in folded {
                    if request.status != ideapot_application::ExpertRequestStatus::Pending
                        || (requester_id != participant && request.recipient_id != participant)
                    {
                        continue;
                    }
                    request.question = snapshot_content(&read, &request.question_ref).await?;
                    request.reason = snapshot_content(&read, &request.reason_ref).await?;
                    let mut exchange =
                        ideapot_application::ExpertExchangeRecord::open(request.request_id);
                    for row in &exchange_event_rows(&read, request.request_id).await? {
                        let recorded = super::ledger::decode(row)?;
                        if let DomainEvent::ExpertExchange(event) = &recorded.event {
                            ideapot_application::fold_expert_exchange(
                                &mut exchange,
                                event,
                                recorded.header.event_id,
                                recorded.header.recorded_at,
                            )?;
                        }
                    }
                    let (answer_ref, note_ref) = exchange.body_refs();
                    let (answer_ref, note_ref) = (answer_ref.cloned(), note_ref.cloned());
                    if let Some(reference) = answer_ref {
                        exchange.answer = Some(snapshot_content(&read, &reference).await?);
                    }
                    if let Some(reference) = note_ref {
                        exchange.note = Some(snapshot_content(&read, &reference).await?);
                    }
                    entries.push(ideapot_application::ExpertExchangeEntry {
                        session_id,
                        requester_id,
                        topic_id,
                        request,
                        exchange,
                    });
                }
            }
            entries.sort_by(|a, b| {
                (b.request.dispatched_at_micros, b.request.request_id)
                    .cmp(&(a.request.dispatched_at_micros, a.request.request_id))
            });
            let position = ledger_head(&read).await?;
            Ok(ideapot_application::ParticipantExpertExchanges {
                entries,
                position: LedgerPosition::try_from(position).map_err(storage_error)?,
            })
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = session_row(&read, session_id).await;
        finish_read(read, outcome).await
    }
}

/// One session stream's `AiSession` rows in stream order, undecoded.
/// Columns `key_state_from_row` reads, in order.
const KEY_COLUMNS: &str = "provider, purpose, model_id, store_responses, hosted_tools, \
     approver_id, training_use_excluded, abuse_log_retention_accepted, abuse_log_note, \
     subprocessors_reviewed_on, revoked_by, version, ledger_position";

fn key_state_from_row(
    topic_id: Uuid,
    row: &Row,
) -> Result<ideapot_application::ApprovalKeyState, PortError> {
    let flag = |index: usize| -> Result<Option<bool>, PortError> {
        Ok(row.optional_integer(index)?.map(|value| value != 0))
    };
    let hosted_tools: Vec<String> = serde_json::from_str(&row.text(4)?).map_err(storage_error)?;
    Ok(ideapot_application::ApprovalKeyState {
        version: u64::try_from(row.integer(11)?).map_err(storage_error)?,
        approval: DataProcessingApprovalSet {
            topic_id,
            provider: row.text(0)?,
            model_id: row.text(2)?,
            purpose: row.text(1)?,
            store_responses: row.integer(3)? != 0,
            hosted_tools,
            approver_id: canonical_uuid("approver_id", &row.text(5)?)?,
            criteria: ideapot_application::ApprovalCriteria {
                training_use_excluded: flag(6)?,
                abuse_log_retention_accepted: flag(7)?,
                abuse_log_note: row.optional_text(8)?,
                subprocessors_reviewed_on: row.optional_text(9)?,
            },
        },
        revoked_by: row
            .optional_text(10)?
            .map(|raw| canonical_uuid("revoked_by", &raw))
            .transpose()?,
        position: LedgerPosition::try_from(row.integer(12)?).map_err(storage_error)?,
    })
}

#[async_trait::async_trait]
impl ideapot_application::DataProcessingReadPort for TursoTopicStore {
    async fn data_processing_keys(
        &self,
        topic_id: Uuid,
    ) -> Result<ideapot_application::DataProcessingKeys, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let rows = query(
                &read,
                &format!(
                    "SELECT {KEY_COLUMNS} FROM data_processing_key_approval \
                     WHERE topic_id = ? ORDER BY provider, purpose"
                ),
                vec![T(topic_id.to_string())],
            )
            .await?;
            let head = ledger_head(&read).await?;
            Ok(ideapot_application::DataProcessingKeys {
                keys: rows
                    .iter()
                    .map(|row| key_state_from_row(topic_id, row))
                    .collect::<Result<Vec<_>, _>>()?,
                position: LedgerPosition::try_from(head).map_err(storage_error)?,
            })
        }
        .await;
        finish_read(read, outcome).await
    }

    async fn data_processing_history(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Vec<ideapot_application::RecordedDomainEvent>, PortError> {
        self.catch_up_topic_projections().await?;
        let mut connection = super::connect(&self.commit.database)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(storage_error)?;
        let outcome = async {
            let rows = query(
                &read,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
                 actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events \
                 WHERE event_type IN ('DataProcessingApprovalSet', 'DataProcessingApprovalRevoked') \
                   AND json_extract(metadata, '$.event.topic_id') = ? \
                   AND json_extract(metadata, '$.event.provider') = ? \
                   AND json_extract(metadata, '$.event.purpose') = ? \
                 ORDER BY sequence_number",
                vec![
                    T(topic_id.to_string()),
                    T(provider.to_owned()),
                    T(purpose.to_owned()),
                ],
            )
            .await?;
            rows.iter()
                .map(super::ledger::decode)
                .collect::<Result<Vec<_>, _>>()
        }
        .await;
        finish_read(read, outcome).await
    }
}

async fn session_event_rows(
    read: &::turso::Connection,
    session_id: Uuid,
) -> Result<Vec<Row>, PortError> {
    query(
        read,
        "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
         actor_kind,actor_id,payload,metadata,recorded_at \
         FROM events WHERE stream_id = ? AND event_type = 'AiSession' \
         ORDER BY stream_version",
        vec![T(session_id.to_string())],
    )
    .await
}

async fn exchange_event_rows(
    read: &::turso::Connection,
    request_id: Uuid,
) -> Result<Vec<Row>, PortError> {
    query(
        read,
        "SELECT sequence_number,stream_id,stream_version,schema_version,event_type, \
         actor_kind,actor_id,payload,metadata,recorded_at \
         FROM events WHERE stream_id = ? AND event_type = 'ExpertExchange' \
         ORDER BY stream_version",
        vec![T(request_id.to_string())],
    )
    .await
}

/// Close the read scope: a deferred transaction's commit publishes nothing,
/// but its result decides whether the scope ends cleanly or rolls back.
async fn finish_read<T>(
    read: ::turso::transaction::Transaction<'_>,
    outcome: Result<T, PortError>,
) -> Result<T, PortError> {
    match outcome {
        Ok(value) => {
            read.commit().await.map_err(storage_error)?;
            Ok(value)
        }
        Err(error) => {
            read.rollback().await.map_err(storage_error)?;
            Err(error)
        }
    }
}
