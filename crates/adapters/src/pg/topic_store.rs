// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Atomic commit adapter for OpenTopic events and versioned content.

use crate::cursor::ChaChaCursorToken;
use ideapot_application::ports::CursorTokenPort;
use ideapot_application::TopicAccessFacts;
use ideapot_application::{
    ports::{
        ai_session::{erased_turn_text, TurnSlot},
        validate_label, AccessReadPort, AiSessionReadPort, Attestation, CommandExecutionGuard,
        CommitPort, ContentEraserPort, ContentStorePort, CopyKind, ErasedContent, Gone,
        GoneEvidence, PortError, RetainedCopy, RetentionRecords, RetentionTrackerPort,
        TopicAccessSnapshot,
    },
    AiSessionEvent, AiSessionState, AttachmentReservation, BlobKey, BlobRef, ContentDigest,
    ContentRef, DataProcessingApprovalSet, ExtractionIssue, ExtractionState, InputChannel,
    MaterialAttachment, ReservationState, TopicSnapshotGuardScope,
};
use ideapot_kernel::{hashchain::ActorKind, LedgerPosition, Uuid};
use sqlx::{
    pool::PoolConnection,
    postgres::{PgPoolOptions, PgRow},
    types::Json,
    PgConnection, PgPool, Postgres, Row,
};
use std::collections::{BTreeSet, HashMap};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::ledger::{PG_ADVISORY_LEDGER_BARRIER, PG_ADVISORY_LEDGER_NS};

/// `application_name` of every command-guard session, so operators and tests
/// can see them in `pg_stat_activity`.
pub const PG_COMMAND_GUARD_APPLICATION_NAME: &str = "ideapot-command-guard";
/// Environment variable that sets the number of command-guard sessions a store
/// may hold open at once.
pub const PG_COMMAND_GUARD_CONNECTIONS_ENV: &str = "IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS";
const COMMAND_GUARD_LIMIT_MAX: u32 = 1000;
const COMMAND_GUARD_LIMIT_ERROR: &str =
    "IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS must be an integer from 1 to 1000";
const CURSOR_KEY_ERROR: &str = "CURSOR_KEY must be a 32-byte hexadecimal secret";

/// The guard-session limit: `raw` (the environment value) when present and
/// valid, otherwise the main pool's `max_connections` times four, kept within
/// 1..=1000. A present but invalid value is an error, never a silent default.
fn command_guard_limit(
    raw: Option<&str>,
    main_max_connections: u32,
) -> Result<NonZeroU32, &'static str> {
    match raw {
        None | Some("") => {
            let default = main_max_connections
                .max(1)
                .saturating_mul(4)
                .min(COMMAND_GUARD_LIMIT_MAX);
            NonZeroU32::new(default).ok_or(COMMAND_GUARD_LIMIT_ERROR)
        }
        Some(value) => value
            .parse::<u32>()
            .ok()
            .filter(|limit| (1..=COMMAND_GUARD_LIMIT_MAX).contains(limit))
            .and_then(NonZeroU32::new)
            .ok_or(COMMAND_GUARD_LIMIT_ERROR),
    }
}

/// The limit `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS` selects for a main pool of
/// `main_max_connections`; the error is the fixed sentence.
fn configured_command_guard_limit(
    main_max_connections: u32,
) -> Result<NonZeroU32, Box<dyn std::error::Error>> {
    let configured = match std::env::var(PG_COMMAND_GUARD_CONNECTIONS_ENV) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => return Err(COMMAND_GUARD_LIMIT_ERROR.into()),
    };
    Ok(command_guard_limit(
        configured.as_deref(),
        main_max_connections,
    )?)
}

/// Refuses an invalid `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS` for start-up paths
/// that open a PostgreSQL pool without building a store (for example
/// migration), so every PostgreSQL entry point rejects the same values.
pub fn validate_command_guard_connections_env() -> Result<(), Box<dyn std::error::Error>> {
    configured_command_guard_limit(1).map(|_| ())
}

/// One session stream's `AiSession` rows, with the columns `decode_recorded_row`
/// needs to verify them, in stream order.
const SESSION_EVENTS_QUERY: &str = "SELECT stream_id, stream_version, schema_version, \
     event_type, actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
     event_id, causation_id, correlation_id, \
     (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
     (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
     FROM events WHERE stream_id = $1 AND event_type = 'AiSession' \
     ORDER BY stream_version";

const EXCHANGE_EVENTS_QUERY: &str = "SELECT stream_id, stream_version, schema_version, \
     event_type, actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
     event_id, causation_id, correlation_id, \
     (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
     (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
     FROM events WHERE stream_id = $1 AND event_type = 'ExpertExchange' \
     ORDER BY stream_version";

#[derive(Clone)]
pub struct PgTopicStore {
    pool: PgPool,
    /// Dedicated pool the guard sessions are opened from, sized to the limit.
    command_guards: PgPool,
    /// One permit per allowed guard backend; the authoritative bound.
    guard_slots: Arc<Semaphore>,
    /// Pool and permits of the model dispatch gates, sized like the command
    /// guards but never shared with them.
    dispatch_gates: PgPool,
    dispatch_slots: Arc<Semaphore>,
    cursor: ChaChaCursorToken,
}

impl PgTopicStore {
    /// A store whose guard limit is the default: four times the main pool's
    /// `max_connections`, within 1..=1000.
    pub fn new(pool: PgPool, cursor_key: [u8; 32]) -> Self {
        let limit = command_guard_limit(None, pool.options().get_max_connections())
            .unwrap_or(NonZeroU32::MIN);
        Self::with_command_guard_limit(pool, cursor_key, limit)
    }

    /// A store that opens at most `limit` command-guard sessions at once. The
    /// guard pool is lazy and runs no maintenance task, so this is safe to
    /// call outside a Tokio runtime.
    pub fn with_command_guard_limit(pool: PgPool, cursor_key: [u8; 32], limit: NonZeroU32) -> Self {
        let options = (*pool.connect_options())
            .clone()
            .application_name(PG_COMMAND_GUARD_APPLICATION_NAME)
            .options([("client_connection_check_interval", "1000")]);
        let guard_pool = || {
            PgPoolOptions::new()
                .max_connections(limit.get())
                .min_connections(0)
                .idle_timeout(None)
                .max_lifetime(None)
                .acquire_timeout(pool.options().get_acquire_timeout())
                .connect_lazy_with(options.clone())
        };
        let command_guards = guard_pool();
        let dispatch_gates = guard_pool();
        Self {
            pool,
            command_guards,
            guard_slots: Arc::new(Semaphore::new(limit.get() as usize)),
            dispatch_gates,
            dispatch_slots: Arc::new(Semaphore::new(limit.get() as usize)),
            cursor: ChaChaCursorToken::new(cursor_key),
        }
    }

    /// Reads `CURSOR_KEY` and `IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS`. Both
    /// errors are fixed sentences; neither echoes the configured value.
    pub fn from_env(pool: PgPool) -> Result<Self, Box<dyn std::error::Error>> {
        let cursor_key: [u8; 32] = std::env::var("CURSOR_KEY")
            .ok()
            .and_then(|encoded| hex::decode(encoded).ok())
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(CURSOR_KEY_ERROR)?;
        let limit = configured_command_guard_limit(pool.options().get_max_connections())?;
        let store = Self::with_command_guard_limit(pool, cursor_key, limit);
        tracing::info!(
            command_guard_connections = store.command_guard_limit_value(),
            "command guard pool configured"
        );
        Ok(store)
    }

    /// The number of command-guard sessions this store may hold open at once.
    pub fn command_guard_limit_value(&self) -> u32 {
        self.command_guards.options().get_max_connections()
    }

    /// The guard slots not currently held. A slot comes back only after its
    /// backend is confirmed gone, so this equals the limit exactly when no guard
    /// session or backend exit confirmation is outstanding.
    pub fn command_guard_slots_available(&self) -> usize {
        self.guard_slots.available_permits()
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

/// One dedicated session that owns the advisory lock, and the slot it uses.
///
/// The slot (a semaphore permit) is the authoritative bound on guard backends.
/// It is not released when the client closes the connection but only after the
/// PostgreSQL backend is confirmed gone: a backend that was waiting for the lock
/// when its client vanished can linger until `client_connection_check_interval`
/// notices, and releasing the slot earlier would let a replacement connect
/// beside it and exceed the limit. Dropping the session (a finished command, an
/// error, or a cancelled wait) closes the connection, which releases the lock,
/// and a task confirms the backend exit before returning the slot.
struct GuardSession {
    connection: Option<PoolConnection<Postgres>>,
    permit: Option<OwnedSemaphorePermit>,
    /// The backend's process id, known once the first query has answered.
    backend_pid: Option<i32>,
    main: PgPool,
    limit: u32,
}

impl Drop for GuardSession {
    fn drop(&mut self) {
        let (Some(connection), Some(permit)) = (self.connection.take(), self.permit.take()) else {
            return;
        };
        let (main, limit, backend_pid) = (self.main.clone(), self.limit, self.backend_pid);
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    confirm_backend_exit(connection, backend_pid, &main, limit).await;
                    drop(permit);
                });
            }
            // No runtime to confirm on: close and release at once.
            Err(_) => {
                drop(connection);
                drop(permit);
            }
        }
    }
}

const BACKEND_EXIT_POLL: Duration = Duration::from_millis(20);
const BACKEND_EXIT_CAP: Duration = Duration::from_secs(5);
/// How long to hold a slot whose backend pid is unknown (the wait was cancelled
/// before the pid query answered): longer than the one-second connection check.
const BACKEND_EXIT_UNKNOWN_PID_GRACE: Duration = Duration::from_secs(2);

/// Closes `connection` and returns once its backend no longer appears in
/// `pg_stat_activity` (queried through the main pool), or after a hard cap.
/// Matching on the pid alone keeps this independent of the role's visibility of
/// other sessions' columns; a recycled pid only makes the wait longer.
async fn confirm_backend_exit(
    mut connection: PoolConnection<Postgres>,
    backend_pid: Option<i32>,
    main: &PgPool,
    limit: u32,
) {
    let deadline = tokio::time::Instant::now() + BACKEND_EXIT_CAP;
    let backend_pid = match backend_pid {
        Some(pid) => Some(pid),
        // Cancelled before the pid was read: the session is idle, ask it now.
        None => tokio::time::timeout(
            BACKEND_EXIT_UNKNOWN_PID_GRACE,
            query_backend_pid(&mut connection),
        )
        .await
        .ok()
        .and_then(Result::ok),
    };
    // `close_on_drop` is set, so dropping the connection closes the session.
    drop(connection);
    let Some(pid) = backend_pid else {
        tokio::time::sleep(BACKEND_EXIT_UNKNOWN_PID_GRACE).await;
        tracing::warn!(limit, "command guard backend termination not confirmed");
        return;
    };
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            tracing::warn!(limit, "command guard backend termination not confirmed");
            return;
        }
        let present = tokio::time::timeout(
            remaining,
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1)",
            )
            .bind(pid)
            .fetch_one(main),
        )
        .await;
        if matches!(present, Ok(Ok(false))) {
            return;
        }
        tokio::time::sleep(BACKEND_EXIT_POLL).await;
    }
}

async fn query_backend_pid(connection: &mut PoolConnection<Postgres>) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
        .fetch_one(&mut **connection)
        .await
}

struct PgCommandExecutionGuard {
    _session: GuardSession,
}

impl CommandExecutionGuard for PgCommandExecutionGuard {}

/// The open transaction that holds the ledger barrier shared. Dropping it
/// (the provider entered, an error, a cancelled call) rolls the transaction
/// back, which releases the lock.
struct PgSnapshotHold {
    _tx: sqlx::Transaction<'static, Postgres>,
}

impl CommandExecutionGuard for PgSnapshotHold {}

impl PgTopicStore {
    /// Takes the advisory lock of `key` on a session opened from `pool`, one
    /// permit of `slots` held for the session's life.
    async fn acquire_guard(
        &self,
        key: &ideapot_application::IdempotencyKey,
        pool: &PgPool,
        slots: &Arc<Semaphore>,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        // A slot bounds the guard backends; a full store waits (FIFO) up to the
        // main pool's acquire timeout, then refuses through the existing
        // `Unavailable` mapping. The session comes from the dedicated pool.
        // `close_on_drop` is set before any lock query: a session that holds or
        // awaits the advisory lock must never return to the pool, because the
        // lock is re-entrant within a session and a reused session would let
        // two commands with the same key through.
        let waited = tokio::time::Instant::now();
        let limit = self.command_guard_limit_value();
        let acquire_timeout = self.pool.options().get_acquire_timeout();
        let permit =
            match tokio::time::timeout(acquire_timeout, Arc::clone(slots).acquire_owned()).await {
                Ok(Ok(permit)) => permit,
                Ok(Err(_closed)) => return Err(database_error(sqlx::Error::PoolClosed)),
                Err(_elapsed) => {
                    tracing::Span::current()
                        .record("guard_wait_ms", waited.elapsed().as_millis() as u64);
                    tracing::warn!(limit, "command guard pool exhausted");
                    return Err(database_error(sqlx::Error::PoolTimedOut));
                }
            };
        let acquired = pool.acquire().await;
        tracing::Span::current().record("guard_wait_ms", waited.elapsed().as_millis() as u64);
        let mut connection = acquired.map_err(|error| {
            if matches!(error, sqlx::Error::PoolTimedOut) {
                tracing::warn!(limit, "command guard pool exhausted");
            }
            database_error(error)
        })?;
        connection.close_on_drop();
        // From here the session owns the slot: any drop, including a cancelled
        // wait, closes the connection and confirms the backend's exit first.
        let mut session = GuardSession {
            connection: Some(connection),
            permit: Some(permit),
            backend_pid: None,
            main: self.pool.clone(),
            limit,
        };
        if let Some(connection) = session.connection.as_mut() {
            session.backend_pid = Some(
                query_backend_pid(connection)
                    .await
                    .map_err(database_error)?,
            );
        }
        if let Some(connection) = session.connection.as_mut() {
            sqlx::query(
                "SELECT pg_advisory_lock(hashtextextended( \
                     jsonb_build_array($1::text, $2::text, $3::text, $4::text, $5::text)::text, 0))",
            )
            .bind("ideapot:command-execution")
            .bind(key.principal_id.to_string())
            .bind(&key.command_type)
            .bind(&key.scope_marker)
            .bind(key.key.to_string())
            .execute(&mut **connection)
            .await
            .map_err(database_error)?;
        }
        Ok(Box::new(PgCommandExecutionGuard { _session: session }))
    }
}

/// Whether an event committed after the guard's snapshot trips it: the one
/// evaluation the commit and the dispatch recheck share.
async fn guard_tripped(
    connection: &mut sqlx::PgConnection,
    guard: &ideapot_application::TopicSnapshotGuard,
) -> Result<bool, PortError> {
    let snapshot_position = i64::try_from(guard.snapshot_position.0).map_err(storage_error)?;
    let tripped = match &guard.scope {
        TopicSnapshotGuardScope::All => {
            let row: Option<i64> = sqlx::query_scalar(
                "SELECT e.sequence_number FROM events e \
                 WHERE e.sequence_number > $2 \
                   AND (e.stream_id = $1 OR e.stream_id IN \
                        (SELECT stream_id FROM topic_workbench_stream_projection \
                         WHERE topic_id = $1) OR e.stream_id IN \
                        (SELECT stream_id FROM events WHERE event_type = 'ArtifactLinkedToTopic' \
                         AND metadata->'event'->>'topic_id' = $1)) \
                 ORDER BY e.sequence_number LIMIT 1",
            )
            .bind(guard.topic_id.to_string())
            .bind(snapshot_position)
            .fetch_optional(&mut *connection)
            .await
            .map_err(database_error)?;
            row.is_some()
        }
        TopicSnapshotGuardScope::MaterialGrants { .. } => {
            let rows = sqlx::query(
                "SELECT stream_id, schema_version, event_type, actor_kind, actor_id, \
                        payload, metadata, event_id, causation_id, correlation_id, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events WHERE sequence_number > $1 AND event_type = 'ItemShared' \
                 ORDER BY sequence_number",
            )
            .bind(snapshot_position)
            .fetch_all(&mut *connection)
            .await
            .map_err(database_error)?;
            let mut matched = false;
            for row in rows {
                // Never trust metadata without checking its canonical
                // event against the hash-bound payload.
                let record = super::ledger::decode_recorded_row(&row)?;
                if guard.matches_material_grant(&record.event) {
                    matched = true;
                    break;
                }
            }
            matched
        }
        TopicSnapshotGuardScope::ApprovalOnly => false,
    };
    let approval_tripped = match (guard.approval_position, &guard.approval_key) {
        (Some(approved), Some((provider, purpose))) => {
            let approved = i64::try_from(approved.0).map_err(storage_error)?;
            let row: Option<i64> = sqlx::query_scalar(
                "SELECT sequence_number FROM events \
                 WHERE sequence_number > $1 \
                   AND event_type IN ('DataProcessingApprovalSet', \
                                      'DataProcessingApprovalRevoked') \
                   AND metadata->'event'->>'topic_id' = $2 \
                   AND metadata->'event'->>'provider' = $3 \
                   AND metadata->'event'->>'purpose' = $4 \
                 ORDER BY sequence_number LIMIT 1",
            )
            .bind(approved)
            .bind(guard.topic_id.to_string())
            .bind(provider)
            .bind(purpose)
            .fetch_optional(&mut *connection)
            .await
            .map_err(database_error)?;
            row.is_some()
        }
        _ => false,
    };
    let deletion_tripped = match guard.deletion_position {
        Some(requested) if !guard.deletion_roots.is_empty() => {
            let requested = i64::try_from(requested.0).map_err(storage_error)?;
            let rows = sqlx::query(
                "SELECT stream_id, schema_version, event_type, actor_kind, actor_id, \
                        payload, metadata, event_id, causation_id, correlation_id, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events WHERE sequence_number > $1 \
                   AND event_type = 'MaterialDeletionRequested' \
                   AND metadata->'event'->>'topic_id' = $2 \
                 ORDER BY sequence_number",
            )
            .bind(requested)
            .bind(guard.topic_id.to_string())
            .fetch_all(&mut *connection)
            .await
            .map_err(database_error)?;
            let mut matched = false;
            for row in rows {
                // Never trust metadata without checking its canonical
                // event against the hash-bound payload.
                let record = super::ledger::decode_recorded_row(&row)?;
                if guard.matches_deletion_request(&record.event) {
                    matched = true;
                    break;
                }
            }
            matched
        }
        _ => false,
    };
    let citation_tripped = match guard.citation_position {
        Some(cited) if !guard.cited_statements.is_empty() => {
            let cited = i64::try_from(cited.0).map_err(storage_error)?;
            let rows = sqlx::query(
                "SELECT stream_id, schema_version, event_type, actor_kind, actor_id, \
                        payload, metadata, event_id, causation_id, correlation_id, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                        (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
                 FROM events WHERE sequence_number > $1 \
                   AND event_type IN ('ClaimRecorded', 'ClaimReviewed') \
                   AND metadata->'event'->>'topic_id' = $2 \
                 ORDER BY sequence_number",
            )
            .bind(cited)
            .bind(guard.topic_id.to_string())
            .fetch_all(&mut *connection)
            .await
            .map_err(database_error)?;
            let mut matched = false;
            for row in rows {
                // Never trust metadata without checking its canonical
                // event against the hash-bound payload.
                let record = super::ledger::decode_recorded_row(&row)?;
                if guard.matches_statement_citation(&record.event) {
                    matched = true;
                    break;
                }
            }
            matched
        }
        _ => false,
    };
    Ok(tripped || approval_tripped || deletion_tripped || citation_tripped)
}

#[async_trait::async_trait]
impl CommitPort for PgTopicStore {
    #[tracing::instrument(
        skip(self, key),
        fields(
            command_type = %key.command_type,
            topic_id = %key.scope_marker,
            guard_wait_ms = tracing::field::Empty,
        )
    )]
    async fn acquire_command_guard(
        &self,
        key: &ideapot_application::IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.acquire_guard(key, &self.command_guards, &self.guard_slots)
            .await
    }
    async fn acquire_dispatch_gate(
        &self,
        key: &ideapot_application::IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        // A pool and slots of their own: the caller usually holds a command
        // guard slot already, so taking the gate from the same bounded pool
        // could wait on itself.
        self.acquire_guard(key, &self.dispatch_gates, &self.dispatch_slots)
            .await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        // The ledger barrier a commit takes exclusively, taken here shared
        // inside one transaction that the returned guard keeps open: no commit
        // lands between these reads and the drop of the guard. READ COMMITTED,
        // so the reads after the lock see every commit the lock waited behind.
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        for expected in expected_versions {
            let current: i64 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = $1",
            )
            .bind(expected.stream_id.to_string())
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
            if u64::try_from(current).map_err(storage_error)? != expected.version {
                return Err(PortError::Conflict);
            }
        }
        if let Some(guard) = topic_guard {
            if guard_tripped(&mut tx, guard).await? {
                return Err(PortError::Conflict);
            }
        }
        Ok(Box::new(PgSnapshotHold { _tx: tx }))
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
        let mut attachment_versions =
            std::collections::HashSet::with_capacity(batch.attachment_writes.len());
        for write in &batch.attachment_writes {
            if !attachment_versions.insert((write.material_id, write.version)) {
                return Err(storage_error(
                    "duplicate attachment material version in batch",
                ));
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
        // Check the requested scope after expected versions and before writes,
        // while holding the ledger ordering barrier.
        if let Some(guard) = &batch.topic_guard {
            if guard_tripped(&mut tx, guard).await? {
                tracing::Span::current().record("conflict", true);
                return Err(PortError::Conflict);
            }
        }
        // AD-12: each attachment's reservation turns committed in this
        // transaction. The conditional update is mutually exclusive with the
        // cleanup claim (`state = 'reserved' AND expires_at_micros <= now`):
        // whichever updates the row first wins, the other matches no row.
        if !batch.attachment_writes.is_empty() {
            let Some(judged_at) = batch.reservation_judged_at_micros else {
                tracing::Span::current().record("conflict", true);
                return Err(PortError::Conflict);
            };
            for write in &batch.attachment_writes {
                let updated = sqlx::query(
                    "UPDATE attachment_reservation \
                     SET state = 'committed', material_id = $5 \
                     WHERE blob_key = $1 AND state = 'reserved' AND expires_at_micros > $2 \
                       AND principal_id = $3 AND topic_id = $4 \
                       AND (target_material_id IS NULL OR target_material_id = $5)",
                )
                .bind(write.attachment.blob.key.0.to_string())
                .bind(judged_at)
                .bind(batch.idempotency.key.principal_id.to_string())
                .bind(write.topic_id.to_string())
                .bind(write.material_id.to_string())
                .execute(&mut *tx)
                .await
                .map_err(database_error)?
                .rows_affected();
                if updated != 1 {
                    tracing::Span::current().record("conflict", true);
                    return Err(PortError::Conflict);
                }
            }
        }
        for write in &batch.content_writes {
            // An erased reference is never written again.
            let erased = sqlx::query_scalar::<_, i32>(
                "SELECT 1 FROM content_erasure WHERE content_id = $1 AND version = $2",
            )
            .bind(write.reference.content_id.to_string())
            .bind(i64::try_from(write.reference.version).map_err(storage_error)?)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database_error)?;
            if erased.is_some() {
                tracing::Span::current().record("conflict", true);
                return Err(PortError::Conflict);
            }
            sqlx::query("INSERT INTO topic_content(content_id, version, body) VALUES ($1, $2, $3)")
                .bind(write.reference.content_id.to_string())
                .bind(i64::try_from(write.reference.version).map_err(storage_error)?)
                .bind(&write.body)
                .execute(&mut *tx)
                .await
                .map_err(content_insert_error)?;
        }
        for write in &batch.attachment_writes {
            let blob = &write.attachment.blob;
            sqlx::query(
                "INSERT INTO material_attachment \
                 (material_id, version, topic_id, blob_key, digest, size_bytes, media_type, \
                  channel, extraction, extraction_issue) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(write.material_id.to_string())
            .bind(i64::try_from(write.version).map_err(storage_error)?)
            .bind(write.topic_id.to_string())
            .bind(blob.key.0.to_string())
            .bind(blob.digest.to_string())
            .bind(i64::try_from(blob.size_bytes).map_err(storage_error)?)
            .bind(&write.attachment.media_type)
            .bind(channel_name(write.attachment.channel))
            .bind(extraction_name(write.attachment.extraction))
            .bind(write.attachment.extraction_issue.map(issue_name))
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
            // A deletion request refuses every later revision commit of an
            // upload reserved for the requested material. The conditional
            // update is mutually exclusive with the commit transition and
            // the cleanup claim: whichever updates the row first wins.
            if let ideapot_application::DomainEvent::MaterialDeletionRequested(requested) =
                &event.event
            {
                sqlx::query(
                    "UPDATE attachment_reservation SET state = 'reclaiming' \
                     WHERE target_material_id = $1 AND topic_id = $2 AND state = 'reserved'",
                )
                .bind(requested.material_id.to_string())
                .bind(requested.topic_id.to_string())
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            }
            apply_topic_projection(&mut tx, &event.event, stream_id, *stream_version, position)
                .await?;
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
impl ContentEraserPort for PgTopicStore {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        // An erase and a commit of one reference are serialized by the ledger
        // barrier, so a commit that checked the tombstone cannot insert after
        // the eraser's delete.
        sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        // Attributed before anything is removed: a receipt whose output
        // cannot be named fails the call with nothing changed.
        let inline = super::answer_receipts::inline_answer_receipts(&mut tx)
            .await
            .map_err(PortError::Unavailable)?;
        for reference in references {
            let version = i64::try_from(reference.version).map_err(storage_error)?;
            sqlx::query("DELETE FROM topic_content WHERE content_id = $1 AND version = $2")
                .bind(reference.content_id.to_string())
                .bind(version)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            sqlx::query(
                "INSERT INTO content_erasure(content_id, version, cause_event_id) \
                 VALUES ($1, $2, $3) ON CONFLICT (content_id, version) DO NOTHING",
            )
            .bind(reference.content_id.to_string())
            .bind(version)
            .bind(cause_event_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        // The receipts that still hold the text of an erased output become
        // their reference-only form in the same transaction.
        for receipt in inline
            .iter()
            .filter(|receipt| references.contains(&receipt.output))
        {
            receipt
                .rewrite(&mut tx)
                .await
                .map_err(PortError::Unavailable)?;
        }
        tx.commit().await.map_err(database_error)
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        let mut connection = self.pool.acquire().await.map_err(database_error)?;
        let inline = super::answer_receipts::inline_answer_receipts(&mut connection)
            .await
            .map_err(PortError::Unavailable)?;
        Ok(references
            .iter()
            .filter(|reference| inline.iter().any(|receipt| &receipt.output == *reference))
            .cloned()
            .collect())
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        let mut found = Vec::new();
        for reference in references {
            let cause = sqlx::query_scalar::<_, String>(
                "SELECT cause_event_id FROM content_erasure WHERE content_id = $1 AND version = $2",
            )
            .bind(reference.content_id.to_string())
            .bind(i64::try_from(reference.version).map_err(storage_error)?)
            .fetch_optional(&self.pool)
            .await
            .map_err(database_error)?;
            if let Some(cause) = cause {
                found.push(ErasedContent {
                    reference: reference.clone(),
                    cause_event_id: super::ledger::parse_canonical_uuid("cause_event_id", &cause)?,
                });
            }
        }
        Ok(found)
    }

    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        sqlx::query(
            "SELECT blob_key, principal_id, topic_id, state, reserved_at_micros, \
                    expires_at_micros, target_material_id \
             FROM attachment_reservation \
             WHERE target_material_id = $1 AND state <> 'committed' \
             ORDER BY reserved_at_micros, blob_key",
        )
        .bind(material_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?
        .iter()
        .map(reservation_row)
        .collect()
    }

    async fn unsettled_uploads(&self, material_id: Uuid) -> Result<Vec<BlobKey>, PortError> {
        sqlx::query_scalar::<_, String>(
            "SELECT r.blob_key FROM attachment_reservation r \
             JOIN attachment_put_unsettled u ON u.blob_key = r.blob_key \
             WHERE r.target_material_id = $1 AND r.state <> 'committed' \
             ORDER BY r.blob_key",
        )
        .bind(material_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?
        .iter()
        .map(|key| super::ledger::parse_canonical_uuid("blob_key", key).map(BlobKey))
        .collect()
    }
}

fn column<'r, T>(row: &'r PgRow, name: &str) -> Result<T, PortError>
where
    T: sqlx::Decode<'r, Postgres> + sqlx::Type<Postgres>,
{
    row.try_get::<T, _>(name)
        .map_err(|error| storage_error(format!("{name} column: {error}")))
}

fn copy_kind(row: &PgRow) -> Result<CopyKind, PortError> {
    CopyKind::parse(&column::<String>(row, "kind")?)
        .ok_or_else(|| storage_error("unknown copy kind"))
}

/// The columns of one retained-copy row, as a literal so a query built from it
/// stays a static string.
macro_rules! retained_copy_select {
    () => {
        "SELECT request_event_id, kind, label, registered_at, retain_until, gone_at, \
         gone_evidence FROM deletion_retained_copy"
    };
}

fn retained_copy(row: &PgRow) -> Result<RetainedCopy, PortError> {
    let gone = match (
        column::<Option<i64>>(row, "gone_at")?,
        column::<Option<String>>(row, "gone_evidence")?,
    ) {
        (Some(at_micros), Some(evidence)) => Some(Gone {
            at_micros,
            evidence: GoneEvidence::parse(&evidence)
                .ok_or_else(|| storage_error("unknown gone_evidence"))?,
        }),
        (None, None) => None,
        _ => return Err(storage_error("gone_at and gone_evidence disagree")),
    };
    Ok(RetainedCopy {
        request_event_id: get_uuid(row, "request_event_id")?,
        kind: copy_kind(row)?,
        label: column(row, "label")?,
        registered_at_micros: column(row, "registered_at")?,
        retain_until_micros: column(row, "retain_until")?,
        gone,
    })
}

fn attestation(row: &PgRow) -> Result<Attestation, PortError> {
    Ok(Attestation {
        request_event_id: get_uuid(row, "request_event_id")?,
        kind: copy_kind(row)?,
        attested_at_micros: column(row, "attested_at")?,
    })
}

/// Key of the advisory lock that serializes the inventory changes of one
/// (request, kind): a registration and an attestation never interleave.
fn inventory_lock_key(request_event_id: Uuid, kind: CopyKind) -> String {
    format!("deletion-inventory:{request_event_id}:{}", kind.as_str())
}

async fn lock_inventory(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    request_event_id: Uuid,
    kind: CopyKind,
) -> Result<(), PortError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(inventory_lock_key(request_event_id, kind))
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    Ok(())
}

#[async_trait::async_trait]
impl RetentionTrackerPort for PgTopicStore {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        if !validate_label(&copy.label) {
            return Err(storage_error("copy label is not valid"));
        }
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        lock_inventory(&mut tx, copy.request_event_id, copy.kind).await?;
        let inserted = sqlx::query(
            "INSERT INTO deletion_retained_copy \
             (request_event_id, kind, label, registered_at, retain_until) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (request_event_id, kind, label) DO NOTHING",
        )
        .bind(copy.request_event_id.to_string())
        .bind(copy.kind.as_str())
        .bind(&copy.label)
        .bind(copy.registered_at_micros)
        .bind(copy.retain_until_micros)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?
        .rows_affected();
        if inserted == 1 {
            // A new label ends the validity of the statement of its kind in
            // the same transaction as the insert.
            sqlx::query(
                "DELETE FROM deletion_inventory_attestation \
                 WHERE request_event_id = $1 AND kind = $2",
            )
            .bind(copy.request_event_id.to_string())
            .bind(copy.kind.as_str())
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        let row = sqlx::query(concat!(
            retained_copy_select!(),
            " WHERE request_event_id = $1 AND kind = $2 AND label = $3"
        ))
        .bind(copy.request_event_id.to_string())
        .bind(copy.kind.as_str())
        .bind(&copy.label)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        retained_copy(&row)
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        if !validate_label(label) {
            return Err(storage_error("copy label is not valid"));
        }
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query(
            "UPDATE deletion_retained_copy SET gone_at = $4, gone_evidence = $5 \
             WHERE request_event_id = $1 AND kind = $2 AND label = $3 AND gone_at IS NULL",
        )
        .bind(request_event_id.to_string())
        .bind(kind.as_str())
        .bind(label)
        .bind(at_micros)
        .bind(evidence.as_str())
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        let row = sqlx::query(concat!(
            retained_copy_select!(),
            " WHERE request_event_id = $1 AND kind = $2 AND label = $3"
        ))
        .bind(request_event_id.to_string())
        .bind(kind.as_str())
        .bind(label)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        row.as_ref().map(retained_copy).transpose()
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        lock_inventory(&mut tx, request_event_id, kind).await?;
        sqlx::query(
            "INSERT INTO deletion_inventory_attestation (request_event_id, kind, attested_at) \
             VALUES ($1, $2, $3) \
             ON CONFLICT (request_event_id, kind) DO UPDATE \
             SET attested_at = GREATEST(deletion_inventory_attestation.attested_at, \
                                        EXCLUDED.attested_at)",
        )
        .bind(request_event_id.to_string())
        .bind(kind.as_str())
        .bind(at_micros)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(())
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        // One snapshot for both reads, so the read order does not matter: the
        // store invalidates a statement when it inserts a new label.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let attestations = sqlx::query(
            "SELECT request_event_id, kind, attested_at FROM deletion_inventory_attestation \
             WHERE request_event_id = $1 ORDER BY kind",
        )
        .bind(request_event_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let copies = sqlx::query(concat!(
            retained_copy_select!(),
            " WHERE request_event_id = $1 ORDER BY kind, label COLLATE \"C\""
        ))
        .bind(request_event_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(RetentionRecords {
            copies: copies.iter().map(retained_copy).collect::<Result<_, _>>()?,
            attestations: attestations
                .iter()
                .map(attestation)
                .collect::<Result<_, _>>()?,
        })
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        let stored = sqlx::query_scalar::<_, String>(
            "SELECT store_id FROM blob_store_binding WHERE singleton",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        stored
            .map(|raw| super::ledger::parse_canonical_uuid("store_id", &raw))
            .transpose()
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query(
            "INSERT INTO blob_store_binding (singleton, store_id) VALUES (TRUE, $1) \
             ON CONFLICT (singleton) DO NOTHING",
        )
        .bind(store_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        let stored = sqlx::query_scalar::<_, String>(
            "SELECT store_id FROM blob_store_binding WHERE singleton",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        super::ledger::parse_canonical_uuid("store_id", &stored)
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

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        let Some(row) = sqlx::query(
            "SELECT blob_key, digest, size_bytes, media_type, channel, extraction, \
                    extraction_issue \
             FROM material_attachment WHERE material_id = $1 AND version = $2",
        )
        .bind(material_id.to_string())
        .bind(i64::try_from(version).map_err(storage_error)?)
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?
        else {
            return Ok(None);
        };
        let column = |name: &str| -> Result<String, PortError> {
            row.try_get::<String, _>(name)
                .map_err(|error| storage_error(format!("{name} column: {error}")))
        };
        let size_bytes: i64 = row
            .try_get("size_bytes")
            .map_err(|error| storage_error(format!("size_bytes column: {error}")))?;
        let extraction_issue: Option<String> = row
            .try_get("extraction_issue")
            .map_err(|error| storage_error(format!("extraction_issue column: {error}")))?;
        Ok(Some(MaterialAttachment {
            channel: parse_channel(&column("channel")?)?,
            blob: BlobRef {
                key: BlobKey(get_uuid(&row, "blob_key")?),
                digest: ContentDigest::parse(&column("digest")?).map_err(storage_error)?,
                size_bytes: u64::try_from(size_bytes).map_err(storage_error)?,
            },
            media_type: column("media_type")?,
            extraction: parse_extraction(&column("extraction")?)?,
            extraction_issue: extraction_issue.as_deref().map(parse_issue).transpose()?,
        }))
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        if reservation.state != ReservationState::Reserved {
            return Err(storage_error("a new reservation must be reserved"));
        }
        sqlx::query(
            "INSERT INTO attachment_reservation \
             (blob_key, principal_id, topic_id, state, reserved_at_micros, expires_at_micros, \
              target_material_id) \
             VALUES ($1, $2, $3, 'reserved', $4, $5, $6)",
        )
        .bind(reservation.key.0.to_string())
        .bind(reservation.principal_id.to_string())
        .bind(reservation.topic_id.to_string())
        .bind(reservation.reserved_at_micros)
        .bind(reservation.expires_at_micros)
        .bind(
            reservation
                .target_material_id
                .map(|target| target.to_string()),
        )
        .execute(&self.pool)
        .await
        .map_err(content_insert_error)?;
        Ok(())
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        let limit = i64::from(limit);
        let mut claimed = sqlx::query(
            "SELECT blob_key, principal_id, topic_id, state, reserved_at_micros, \
                    expires_at_micros, target_material_id \
             FROM attachment_reservation WHERE state = 'reclaiming' \
             ORDER BY expires_at_micros, blob_key LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?
        .iter()
        .map(reservation_row)
        .collect::<Result<Vec<_>, _>>()?;
        let remaining = limit - i64::try_from(claimed.len()).map_err(storage_error)?;
        if remaining > 0 {
            // Rows a registration commit holds are skipped, never waited on;
            // the outer conditions are re-checked against the locked row.
            let mut fresh = sqlx::query(
                "UPDATE attachment_reservation SET state = 'reclaiming' \
                 WHERE blob_key IN ( \
                     SELECT blob_key FROM attachment_reservation \
                     WHERE state = 'reserved' AND expires_at_micros <= $1 \
                     ORDER BY expires_at_micros, blob_key LIMIT $2 \
                     FOR UPDATE SKIP LOCKED) \
                   AND state = 'reserved' AND expires_at_micros <= $1 \
                 RETURNING blob_key, principal_id, topic_id, state, reserved_at_micros, \
                           expires_at_micros, target_material_id",
            )
            .bind(now_micros)
            .bind(remaining)
            .fetch_all(&self.pool)
            .await
            .map_err(database_error)?
            .iter()
            .map(reservation_row)
            .collect::<Result<Vec<_>, _>>()?;
            fresh.sort_by_key(|reservation| (reservation.expires_at_micros, reservation.key.0));
            claimed.append(&mut fresh);
        }
        Ok(claimed)
    }

    async fn begin_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let recorded = sqlx::query(
            "INSERT INTO attachment_put_unsettled (blob_key) \
             SELECT blob_key FROM attachment_reservation WHERE blob_key = $1 \
             ON CONFLICT (blob_key) DO UPDATE SET blob_key = EXCLUDED.blob_key",
        )
        .bind(key.0.to_string())
        .execute(&self.pool)
        .await
        .map_err(database_error)?
        .rows_affected();
        if recorded == 1 {
            Ok(())
        } else {
            Err(PortError::Conflict)
        }
    }

    async fn settle_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        sqlx::query("DELETE FROM attachment_put_unsettled WHERE blob_key = $1")
            .bind(key.0.to_string())
            .execute(&self.pool)
            .await
            .map_err(database_error)?;
        Ok(())
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        let updated = sqlx::query(
            "UPDATE attachment_reservation SET state = 'reclaimed' \
             WHERE blob_key = $1 AND state IN ('reclaiming', 'reclaimed')",
        )
        .bind(key.0.to_string())
        .execute(&self.pool)
        .await
        .map_err(database_error)?
        .rows_affected();
        if updated == 1 {
            Ok(())
        } else {
            Err(PortError::Conflict)
        }
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        sqlx::query(
            "SELECT blob_key, principal_id, topic_id, state, reserved_at_micros, \
                    expires_at_micros, target_material_id \
             FROM attachment_reservation WHERE blob_key = $1",
        )
        .bind(key.0.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?
        .as_ref()
        .map(reservation_row)
        .transpose()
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
        // Story 2.7: the AI view is reconstructed exclusively from verified
        // recorded rows — `decode_recorded_row` re-canonicalizes the metadata
        // event and matches it against the hash-bound payload before use.
        let events = sqlx::query(
            "SELECT stream_id, stream_version, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_hash, prev_hash, \
                    event_id, causation_id, correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE stream_id = $1 AND event_type = 'AiSession' \
             ORDER BY stream_version",
        )
        .bind(session_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let mut turns = Vec::new();
        let mut insights = Vec::new();
        let mut summaries = Vec::new();
        let mut expert_requests = Vec::new();
        let mut key_question_sets = Vec::new();
        let mut automatic_runs =
            ideapot_application::ports::automatic_questions::AutomaticRunsFold::default();
        let mut provenance = std::collections::BTreeMap::new();
        for row in events {
            let recorded = super::ledger::decode_recorded_row(&row)?;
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
                        snapshot_turn_text(&mut tx, &question, TurnSlot::Question).await?;
                    let answer_text =
                        snapshot_turn_text(&mut tx, &answer, TurnSlot::Answer).await?;
                    turns.push(ideapot_application::SessionTurn {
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
            request.question = snapshot_content(&mut tx, &request.question_ref).await?;
            request.reason = snapshot_content(&mut tx, &request.reason_ref).await?;
        }
        for set in &mut key_question_sets {
            for question in &mut set.questions {
                question.question = snapshot_content(&mut tx, &question.question_ref).await?;
                for (reference, text) in &mut question.misunderstandings {
                    *text = snapshot_content(&mut tx, reference).await?;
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
        let wording_clarifications = ideapot_application::split_wording_clarifications(&mut turns);
        let claim_drafts = ideapot_application::split_claim_drafts(&mut turns);
        let automatic_question_outputs =
            ideapot_application::ports::ai_session::split_automatic_question_outputs(&mut turns);
        let automatic_step_outputs =
            ideapot_application::ports::ai_session::split_automatic_step_outputs(&mut turns);
        let mut automatic_answers = std::collections::BTreeMap::new();
        for reference in automatic_runs.recorded_answer_refs() {
            let body = snapshot_content(&mut tx, &reference).await?;
            automatic_answers.insert((reference.content_id, reference.version), body);
        }
        let automatic_runs =
            automatic_runs.into_views(&automatic_question_outputs, &automatic_answers);
        tx.commit().await.map_err(database_error)?;
        Ok(Some(ideapot_application::AiSessionView {
            state,
            version: u64::try_from(version).map_err(storage_error)?,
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
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        let row = sqlx::query(
            "SELECT a.model_id, a.store_responses, a.hosted_tools, a.approver_id, \
                    a.training_use_excluded, a.abuse_log_retention_accepted, \
                    a.abuse_log_note, a.subprocessors_reviewed_on, \
                    COALESCE((SELECT MAX(sequence_number) FROM events), 0) \
                        AS authorization_position \
             FROM data_processing_key_approval a \
             WHERE a.topic_id = $1 AND a.provider = $2 AND a.purpose = $3 \
               AND a.revoked_by IS NULL",
        )
        .bind(topic_id.to_string())
        .bind(provider)
        .bind(purpose)
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        row.map(|row| {
            let hosted_tools: Json<Vec<String>> = row.get("hosted_tools");
            Ok((
                DataProcessingApprovalSet {
                    topic_id,
                    provider: provider.to_owned(),
                    model_id: row.get("model_id"),
                    purpose: purpose.to_owned(),
                    store_responses: row.get("store_responses"),
                    hosted_tools: hosted_tools.0,
                    approver_id: get_uuid(&row, "approver_id")?,
                    criteria: criteria_from_row(&row),
                },
                LedgerPosition::try_from(row.get::<i64, _>("authorization_position"))
                    .map_err(storage_error)?,
            ))
        })
        .transpose()
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        let rows = sqlx::query(SESSION_EVENTS_QUERY)
            .bind(session_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(database_error)?;
        for row in rows {
            let recorded = super::ledger::decode_recorded_row(&row)?;
            if let ideapot_application::DomainEvent::AiSession(
                AiSessionEvent::ExpertRequestRecorded {
                    request_id: recorded_request,
                    recipient_id,
                    ..
                },
            ) = recorded.event
            {
                if recorded_request == request_id {
                    return Ok(Some(recipient_id));
                }
            }
        }
        Ok(None)
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let sessions = sqlx::query_as::<_, (String, String)>(
            "SELECT session_id, owner_id FROM ai_session_projection WHERE topic_id = $1 \
             ORDER BY session_id",
        )
        .bind(topic_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let mut entries = Vec::new();
        for (session, owner) in sessions {
            let session_id = super::ledger::parse_canonical_uuid("session_id", &session)?;
            let requester_id = super::ledger::parse_canonical_uuid("owner_id", &owner)?;
            let rows = sqlx::query(SESSION_EVENTS_QUERY)
                .bind(&session)
                .fetch_all(&mut *tx)
                .await
                .map_err(database_error)?;
            let mut folded = Vec::new();
            for row in rows {
                let recorded = super::ledger::decode_recorded_row(&row)?;
                if let ideapot_application::DomainEvent::AiSession(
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
                request.question = snapshot_content(&mut tx, &request.question_ref).await?;
                request.reason = snapshot_content(&mut tx, &request.reason_ref).await?;
                let mut exchange =
                    ideapot_application::ExpertExchangeRecord::open(request.request_id);
                let exchange_rows = sqlx::query(EXCHANGE_EVENTS_QUERY)
                    .bind(request.request_id.to_string())
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(database_error)?;
                for row in exchange_rows {
                    let recorded = super::ledger::decode_recorded_row(&row)?;
                    if let ideapot_application::DomainEvent::ExpertExchange(event) = &recorded.event
                    {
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
                    exchange.answer = Some(snapshot_content(&mut tx, &reference).await?);
                }
                if let Some(reference) = note_ref {
                    exchange.note = Some(snapshot_content(&mut tx, &reference).await?);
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
        let position: i64 =
            sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(ideapot_application::ParticipantExpertExchanges {
            entries,
            position: LedgerPosition::try_from(position).map_err(storage_error)?,
        })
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

/// The stored body of a content reference, or `None` when there is none.
async fn stored_body(
    connection: &mut PgConnection,
    reference: &ContentRef,
) -> Result<Option<String>, PortError> {
    sqlx::query_scalar("SELECT body FROM topic_content WHERE content_id = $1 AND version = $2")
        .bind(reference.content_id.to_string())
        .bind(i64::try_from(reference.version).map_err(storage_error)?)
        .fetch_optional(connection)
        .await
        .map_err(database_error)
}

async fn snapshot_content(
    connection: &mut PgConnection,
    reference: &ContentRef,
) -> Result<String, PortError> {
    stored_body(connection, reference)
        .await?
        .ok_or_else(|| storage_error("missing session content"))
}

/// A turn's question or answer: the stored body, or for a reference with an
/// erasure record the text a reader gets of an erased output. A body that is
/// missing without a record stays an error.
async fn snapshot_turn_text(
    connection: &mut PgConnection,
    reference: &ContentRef,
    slot: TurnSlot,
) -> Result<String, PortError> {
    let version = i64::try_from(reference.version).map_err(storage_error)?;
    let body = stored_body(&mut *connection, reference).await?;
    if let Some(body) = body {
        return Ok(body);
    }
    let erased = sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM content_erasure WHERE content_id = $1 AND version = $2",
    )
    .bind(reference.content_id.to_string())
    .bind(version)
    .fetch_optional(&mut *connection)
    .await
    .map_err(database_error)?;
    if erased.is_some() {
        Ok(erased_turn_text(slot))
    } else {
        Err(storage_error("missing session content"))
    }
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
        AiSessionEvent::ModelCallAdmitted(admitted) => sqlx::query("UPDATE ai_session_projection SET questions_used = $2, resumed = FALSE, ledger_position = $3 WHERE session_id = $1").bind(admitted.session_id.to_string()).bind(i32::try_from(admitted.used).map_err(storage_error)?).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionBudgetExhausted { session_id } => sqlx::query("UPDATE ai_session_projection SET exhausted = TRUE, resumed = FALSE, ledger_position = $2 WHERE session_id = $1").bind(session_id.to_string()).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionLimitRaised { session_id, new_limit } => sqlx::query("UPDATE ai_session_projection SET question_limit = $2, ledger_position = $3 WHERE session_id = $1").bind(session_id.to_string()).bind(i32::try_from(*new_limit).map_err(storage_error)?).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::AiSessionResumed { session_id, .. } => sqlx::query("UPDATE ai_session_projection SET exhausted = FALSE, resumed = TRUE, ledger_position = $2 WHERE session_id = $1").bind(session_id.to_string()).bind(position).execute(&mut **tx).await.map_err(database_error)?,
        AiSessionEvent::QuestionAnswered { .. } | AiSessionEvent::EvidenceUsed { .. }
        | AiSessionEvent::InsightRecorded { .. } | AiSessionEvent::SummaryComposed { .. }
        | AiSessionEvent::ExpertRequestRecorded { .. }
        | AiSessionEvent::ExpertRequestDispatched { .. }
        | AiSessionEvent::KeyQuestionsAdopted { .. }
        | AiSessionEvent::ModelCallOutputRecorded { .. }
        | AiSessionEvent::AutomaticRun(_)
        | AiSessionEvent::SessionOpened { .. } => return Ok(()),
    };
    Ok(())
}

/// Fold one event into the disposable topic·access·AI projections (Q1=C: one
/// projection family behind one `ProjectionStorePort` checkpoint). Shared by
/// the commit path and the hash-verified rebuild so the two can never produce
/// different projection state. Every statement is idempotent, so resetting the
/// checkpoint refolds safely.
async fn apply_topic_projection(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &ideapot_application::DomainEvent,
    stream_id: Uuid,
    stream_version: u64,
    position: i64,
) -> Result<(), PortError> {
    use ideapot_application::DomainEvent;

    project_workbench_event(tx, event, stream_id, position).await?;
    match event {
        DomainEvent::TopicOpened(opened) => {
            sqlx::query(
                "INSERT INTO topic_list_projection \
                 (topic_id, owner_id, title_content_id, title_version, \
                  purpose_content_id, purpose_version, ledger_position) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (topic_id) DO NOTHING",
            )
            .bind(opened.topic_id.to_string())
            .bind(opened.owner_id.to_string())
            .bind(opened.title.content_id.to_string())
            .bind(i64::try_from(opened.title.version).map_err(storage_error)?)
            .bind(opened.purpose.content_id.to_string())
            .bind(i64::try_from(opened.purpose.version).map_err(storage_error)?)
            .bind(position)
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
            sqlx::query(
                "INSERT INTO topic_member_projection (topic_id, member_id, ledger_position) \
                 VALUES ($1, $2, $3) ON CONFLICT (topic_id, member_id) DO NOTHING",
            )
            .bind(opened.topic_id.to_string())
            .bind(opened.owner_id.to_string())
            .bind(position)
            .execute(&mut **tx)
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
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
        DomainEvent::TopicMemberRemoved(event) => {
            sqlx::query(
                "DELETE FROM topic_member_projection WHERE topic_id = $1 AND member_id = $2",
            )
            .bind(event.topic_id.to_string())
            .bind(event.member_id.to_string())
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
            sqlx::query(
                "DELETE FROM topic_related_projection WHERE topic_id = $1 AND member_id = $2",
            )
            .bind(event.topic_id.to_string())
            .bind(event.member_id.to_string())
            .execute(&mut **tx)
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
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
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
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
                 ON CONFLICT (session_id) DO NOTHING",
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
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
        DomainEvent::AiSession(session_event) => {
            update_ai_session_projection(tx, session_event, position).await?;
        }
        DomainEvent::DataProcessingApproved(approval) => {
            sqlx::query(
                "INSERT INTO data_processing_approval \
                 (approval_id, provider, model_id, purpose, store_responses, hosted_tools, \
                  approver_id, approved_topic_ids, ledger_position) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
                 ON CONFLICT (approval_id) DO NOTHING",
            )
            .bind(stream_id.to_string())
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
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
            // Cutover fold: an earlier list-shaped approval restarts the keyed
            // approvals from its own list. Statements are position-guarded so
            // a refold from an earlier checkpoint cannot count an event twice.
            sqlx::query("DELETE FROM data_processing_key_approval WHERE ledger_position < $1")
                .bind(position)
                .execute(&mut **tx)
                .await
                .map_err(database_error)?;
            for topic_id in &approval.approved_topic_ids {
                sqlx::query(
                    "INSERT INTO data_processing_key_approval \
                     (topic_id, provider, purpose, model_id, store_responses, hosted_tools, \
                      approver_id, version, ledger_position) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8) \
                     ON CONFLICT (topic_id, provider, purpose) DO NOTHING",
                )
                .bind(topic_id.to_string())
                .bind(&approval.provider)
                .bind(&approval.purpose)
                .bind(&approval.model_id)
                .bind(approval.store_responses)
                .bind(Json(&approval.hosted_tools))
                .bind(approval.approver_id.to_string())
                .bind(position)
                .execute(&mut **tx)
                .await
                .map_err(database_error)?;
            }
        }
        DomainEvent::DataProcessingApprovalSet(approval) => {
            sqlx::query(
                "INSERT INTO data_processing_key_approval \
                 (topic_id, provider, purpose, model_id, store_responses, hosted_tools, \
                  approver_id, training_use_excluded, abuse_log_retention_accepted, \
                  abuse_log_note, subprocessors_reviewed_on, revoked_by, version, \
                  ledger_position) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NULL, 1, $12) \
                 ON CONFLICT (topic_id, provider, purpose) DO UPDATE SET \
                    model_id = EXCLUDED.model_id, \
                    store_responses = EXCLUDED.store_responses, \
                    hosted_tools = EXCLUDED.hosted_tools, \
                    approver_id = EXCLUDED.approver_id, \
                    training_use_excluded = EXCLUDED.training_use_excluded, \
                    abuse_log_retention_accepted = EXCLUDED.abuse_log_retention_accepted, \
                    abuse_log_note = EXCLUDED.abuse_log_note, \
                    subprocessors_reviewed_on = EXCLUDED.subprocessors_reviewed_on, \
                    revoked_by = NULL, \
                    version = data_processing_key_approval.version + 1, \
                    ledger_position = EXCLUDED.ledger_position \
                 WHERE data_processing_key_approval.ledger_position < EXCLUDED.ledger_position",
            )
            .bind(approval.topic_id.to_string())
            .bind(&approval.provider)
            .bind(&approval.purpose)
            .bind(&approval.model_id)
            .bind(approval.store_responses)
            .bind(Json(&approval.hosted_tools))
            .bind(approval.approver_id.to_string())
            .bind(approval.criteria.training_use_excluded)
            .bind(approval.criteria.abuse_log_retention_accepted)
            .bind(&approval.criteria.abuse_log_note)
            .bind(&approval.criteria.subprocessors_reviewed_on)
            .bind(position)
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
        DomainEvent::DataProcessingApprovalRevoked(revoked) => {
            sqlx::query(
                "UPDATE data_processing_key_approval \
                 SET revoked_by = $4, version = version + 1, ledger_position = $5 \
                 WHERE topic_id = $1 AND provider = $2 AND purpose = $3 \
                   AND ledger_position < $5",
            )
            .bind(revoked.topic_id.to_string())
            .bind(&revoked.provider)
            .bind(&revoked.purpose)
            .bind(revoked.revoked_by.to_string())
            .bind(position)
            .execute(&mut **tx)
            .await
            .map_err(database_error)?;
        }
        DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicProfileRevised(_)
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
            | DomainEvent::TopicProfileRevised(_)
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
        .bind(i64::try_from(stream_version).map_err(storage_error)?)
        .bind(position)
        .execute(&mut **tx)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

impl PgTopicStore {
    /// Open the transaction a topic·access·AI projection read runs its
    /// queries in. A caught-up projection is read under the ledger barrier in
    /// shared mode inside a `READ ONLY` transaction, so such reads neither
    /// write nor wait on each other; otherwise that transaction is rolled back
    /// and a new one catches the projection up under the exclusive barrier.
    /// One transaction holds the barrier in one mode only (no upgrade).
    #[tracing::instrument(skip(self))]
    async fn begin_topic_projection_read(
        &self,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, PortError> {
        if let Some(tx) = self.begin_caught_up_topic_projection_read().await? {
            return Ok(tx);
        }
        self.begin_topic_projection_catch_up().await
    }

    /// The shared barrier keeps every writer out — all of them take it
    /// exclusively before allocating a sequence — so the checkpoint and
    /// `MAX(sequence_number)` read here, and the caller's queries after them,
    /// see one committed ledger state (the watermark invariant documented at
    /// `PG_ADVISORY_LEDGER_NS`). `None` when the projection lags the ledger
    /// or has no version row yet; this transaction is then rolled back.
    async fn begin_caught_up_topic_projection_read(
        &self,
    ) -> Result<Option<sqlx::Transaction<'_, sqlx::Postgres>>, PortError> {
        let mut tx = self.pool.begin().await.map_err(database_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED, READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1, $2)")
            .bind(PG_ADVISORY_LEDGER_NS)
            .bind(PG_ADVISORY_LEDGER_BARRIER)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        let current = super::projection_state::find_projection_version(
            &mut tx,
            ideapot_application::TOPIC_PROJECTION_NAME,
        )
        .await?;
        let head: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        let head = LedgerPosition::try_from(head).map_err(storage_error)?;
        if current.is_some_and(|current| current.checkpoint >= head) {
            return Ok(Some(tx));
        }
        tx.rollback().await.map_err(database_error)?;
        Ok(None)
    }

    async fn begin_topic_projection_catch_up(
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
        // Q1=C: the topic·access·AI projection family rides the unified
        // `ProjectionStorePort` version/checkpoint contract; the fold below is
        // its incremental publication.
        super::projection_state::ensure_projection_version_row(
            &mut tx,
            ideapot_application::TOPIC_PROJECTION_NAME,
        )
        .await?;
        let current = super::projection_state::read_projection_version(
            &mut tx,
            ideapot_application::TOPIC_PROJECTION_NAME,
        )
        .await?;
        let head: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        let rows = sqlx::query(
            "SELECT sequence_number, stream_id, stream_version, schema_version, event_type, \
                    actor_kind, actor_id, payload, metadata, event_hash, prev_hash, \
                    event_id, causation_id, correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events WHERE sequence_number > $1 AND sequence_number <= $2 \
             ORDER BY sequence_number",
        )
        .bind(i64::try_from(current.checkpoint).map_err(storage_error)?)
        .bind(head)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        // Story 2.7 patch pass: anchor every stream at its first row inside
        // the replay window, or a self-consistent rewrite of that row's
        // prev_hash + event_hash would fold unchecked. Version 1 must link
        // to genesis_prev_hash(); a later version must link the ACTUAL
        // stored predecessor's event_hash (one indexed query per anchored
        // stream, never per row).
        let mut chain = super::ledger::ProjectionRebuildChain::default();
        let mut first_in_window: HashMap<Uuid, (i64, i64)> = HashMap::new();
        for row in &rows {
            let stream_id: &str = row.get("stream_id");
            let stream_id = Uuid::parse_str(stream_id).map_err(|_| {
                PortError::Unavailable("malformed stream_id identity (rebuild)".to_owned())
            })?;
            let sequence: i64 = row.get("sequence_number");
            first_in_window
                .entry(stream_id)
                .or_insert((sequence, row.get("stream_version")));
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
                chain.anchor(stream_id, 0, ideapot_kernel::hashchain::genesis_prev_hash());
                continue;
            }
            let predecessor: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT event_hash FROM events WHERE stream_id = $1 AND stream_version = $2",
            )
            .bind(stream_id.to_string())
            .bind(stored_version - 1)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database_error)?;
            let bytes = predecessor.ok_or_else(|| {
                PortError::Unavailable(format!(
                    "event hash chain integrity at sequence {sequence}: \
                     no stored predecessor at stream version {}",
                    version - 1
                ))
            })?;
            if bytes.len() != 32 {
                return Err(PortError::Unavailable(format!(
                    "event hash chain integrity at sequence {sequence}: \
                     predecessor event_hash must be exactly 32 bytes"
                )));
            }
            let mut raw = [0_u8; 32];
            raw.copy_from_slice(&bytes);
            chain.anchor(
                stream_id,
                version - 1,
                ideapot_kernel::canonical::Hash::from_bytes(raw),
            );
        }
        for row in rows {
            let position: i64 = row.get("sequence_number");
            let stream_version = u64::try_from(row.get::<i64, _>("stream_version"))
                .map_err(|_| PortError::Unavailable("negative stream version".to_owned()))?;
            let recorded = super::ledger::decode_rebuild_row(&row, &mut chain)?;
            apply_topic_projection(
                &mut tx,
                &recorded.event,
                recorded.header.stream_id,
                stream_version,
                position,
            )
            .await?;
        }
        super::projection_state::advance_projection_version(
            &mut tx,
            ideapot_application::TOPIC_PROJECTION_NAME,
            current,
            ideapot_application::ports::ProjectionVersion {
                generation: current.generation,
                checkpoint: LedgerPosition::try_from(head).map_err(storage_error)?,
            },
        )
        .await?;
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
            "SELECT t.topic_id, c.body AS title, t.ledger_position AS item_position, \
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
            let item_position = row.get("item_position");
            let access = access_snapshot_from_row(row)?;
            let item = ideapot_application::TopicListItem {
                topic_id: access.facts.topic_id,
                title,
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

    async fn sharing_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        use ideapot_application::ports::LedgerReaderPort;
        let events = super::ledger::PgLedgerReader::new(self.pool.clone())
            .load_events(ideapot_application::sharing_policy::workspace_policy_stream_id())
            .await?;
        Ok(ideapot_application::SharingAdministrators::from_events(
            &events,
        ))
    }
}

#[async_trait::async_trait]
impl ideapot_application::ports::WorkbenchReadPort for PgTopicStore {
    async fn sharing_policy_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        <Self as AccessReadPort>::sharing_administrators(self).await
    }

    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::WorkbenchSnapshot>, PortError> {
        // The ledger barrier excludes commits throughout this metadata snapshot.
        let mut tx = self.begin_topic_projection_read().await?;
        let Some(access) = read_topic_access_row(&mut tx, topic_id).await? else {
            return Ok(None);
        };
        let rows = sqlx::query(
            "SELECT e.*, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000)::bigint AS recorded_at_millis, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events e WHERE e.stream_id = $1 OR e.stream_id IN \
             (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = $1) \
             OR e.stream_id IN (SELECT stream_id FROM events \
                 WHERE event_type = 'ArtifactLinkedToTopic' AND metadata->'event'->>'topic_id' = $1) \
             ORDER BY e.sequence_number",
        )
        .bind(topic_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let mut events = rows
            .iter()
            .map(super::ledger::decode_recorded_row)
            .collect::<Result<Vec<_>, _>>()?;
        let artifact_streams =
            ideapot_application::ports::workbench::topic_artifact_snapshot(topic_id, &mut events);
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
            artifact_streams,
        }))
    }
}

/// The workbench and notification-policy reads share this one access-fact
/// statement so both see the same membership facts.
async fn read_topic_access_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    topic_id: Uuid,
) -> Result<Option<TopicAccessSnapshot>, PortError> {
    sqlx::query(
        "SELECT t.topic_id, \
         ARRAY(SELECT member_id FROM topic_member_projection WHERE topic_id = t.topic_id) AS members, \
         ARRAY(SELECT member_id FROM topic_related_projection WHERE topic_id = t.topic_id) AS related, \
         (SELECT COALESCE(MAX(stream_version), 0) FROM events WHERE stream_id = t.topic_id) AS topic_version, \
         (SELECT COALESCE(MAX(sequence_number), 0) FROM events) AS authorization_position \
         FROM topic_list_projection t WHERE t.topic_id = $1",
    )
    .bind(topic_id.to_string())
    .fetch_optional(&mut **tx)
    .await
    .map_err(database_error)?
    .map(access_snapshot_from_row)
    .transpose()
}

#[async_trait::async_trait]
impl ideapot_application::ports::NotificationPolicyReadPort for PgTopicStore {
    async fn notification_policy_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::NotificationPolicySnapshot>, PortError> {
        // Same barrier and candidate streams as the workbench read, but only
        // registrations and share transitions are selected and decoded.
        let mut tx = self.begin_topic_projection_read().await?;
        let Some(access) = read_topic_access_row(&mut tx, topic_id).await? else {
            return Ok(None);
        };
        // The correlated NOT EXISTS is solved per candidate stream by
        // `idx_events_stream_id`; it drops the streams the workbench read
        // treats as artifact streams of this topic.
        let rows = sqlx::query(
            "SELECT e.*, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000)::bigint AS recorded_at_millis, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events e WHERE (e.stream_id = $1 OR e.stream_id IN \
             (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = $1)) \
             AND e.event_type = ANY($2) \
             AND NOT EXISTS (SELECT 1 FROM events l WHERE l.stream_id = e.stream_id \
                 AND l.event_type = 'ArtifactLinkedToTopic' \
                 AND l.metadata->'event'->>'topic_id' = $1) \
             ORDER BY e.sequence_number",
        )
        .bind(topic_id.to_string())
        .bind(
            crate::event_wire::NOTIFICATION_POLICY_EVENT_TYPES
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>(),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let events = rows
            .iter()
            .map(super::ledger::decode_recorded_row)
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit().await.map_err(database_error)?;
        Ok(Some(
            ideapot_application::ports::NotificationPolicySnapshot::from_events(access, &events),
        ))
    }
}

async fn project_workbench_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &ideapot_application::DomainEvent,
    stream_id: Uuid,
    position: i64,
) -> Result<(), PortError> {
    use ideapot_application::DomainEvent;
    // Artifact attribution is per-link and multi-topic, not first-stream-wins.
    // Discover it from ledger facts without changing the ordinary projection schema.
    if matches!(
        event,
        DomainEvent::ArtifactLinkedToTopic(_) | DomainEvent::ArtifactImpactRecorded(_)
    ) {
        return Ok(());
    }
    let topic_id = match ideapot_application::ports::workbench_topic_of(event) {
        Some(topic_id) => {
            if let DomainEvent::TopicPurposeRevised(event) = event {
                sqlx::query(
                "UPDATE topic_list_projection SET purpose_content_id = $2, purpose_version = $3 \
                 WHERE topic_id = $1 AND purpose_version < $3",
            ).bind(event.topic_id.to_string()).bind(event.purpose.content_id.to_string())
                .bind(i64::try_from(event.purpose.version).map_err(storage_error)?)
                .execute(&mut **tx).await.map_err(database_error)?;
            }
            topic_id
        }
        None => return Ok(()),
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

fn channel_name(channel: InputChannel) -> &'static str {
    match channel {
        InputChannel::Pdf => "Pdf",
        InputChannel::Docx => "Docx",
        InputChannel::Image => "Image",
    }
}

fn parse_channel(text: &str) -> Result<InputChannel, PortError> {
    match text {
        "Pdf" => Ok(InputChannel::Pdf),
        "Docx" => Ok(InputChannel::Docx),
        "Image" => Ok(InputChannel::Image),
        other => Err(storage_error(format!(
            "unknown attachment channel {other:?}"
        ))),
    }
}

fn extraction_name(extraction: ExtractionState) -> &'static str {
    match extraction {
        ExtractionState::Unconfirmed => "Unconfirmed",
        ExtractionState::Extracted => "Extracted",
    }
}

fn parse_extraction(text: &str) -> Result<ExtractionState, PortError> {
    match text {
        "Unconfirmed" => Ok(ExtractionState::Unconfirmed),
        "Extracted" => Ok(ExtractionState::Extracted),
        other => Err(storage_error(format!(
            "unknown attachment extraction {other:?}"
        ))),
    }
}

fn issue_name(issue: ExtractionIssue) -> &'static str {
    match issue {
        ExtractionIssue::ReadFailed => "ReadFailed",
        ExtractionIssue::Encrypted => "Encrypted",
        ExtractionIssue::PageWithoutText => "PageWithoutText",
        ExtractionIssue::UnreadableText => "UnreadableText",
        ExtractionIssue::NoText => "NoText",
        ExtractionIssue::LimitExceeded => "LimitExceeded",
        ExtractionIssue::TimedOut => "TimedOut",
        ExtractionIssue::ContributorInterpretation => "ContributorInterpretation",
    }
}

fn parse_issue(text: &str) -> Result<ExtractionIssue, PortError> {
    match text {
        "ReadFailed" => Ok(ExtractionIssue::ReadFailed),
        "Encrypted" => Ok(ExtractionIssue::Encrypted),
        "PageWithoutText" => Ok(ExtractionIssue::PageWithoutText),
        "UnreadableText" => Ok(ExtractionIssue::UnreadableText),
        "NoText" => Ok(ExtractionIssue::NoText),
        "LimitExceeded" => Ok(ExtractionIssue::LimitExceeded),
        "TimedOut" => Ok(ExtractionIssue::TimedOut),
        "ContributorInterpretation" => Ok(ExtractionIssue::ContributorInterpretation),
        other => Err(storage_error(format!(
            "unknown attachment extraction issue {other:?}"
        ))),
    }
}

fn parse_reservation_state(text: &str) -> Result<ReservationState, PortError> {
    match text {
        "reserved" => Ok(ReservationState::Reserved),
        "committed" => Ok(ReservationState::Committed),
        "reclaiming" => Ok(ReservationState::Reclaiming),
        "reclaimed" => Ok(ReservationState::Reclaimed),
        other => Err(storage_error(format!(
            "unknown reservation state {other:?}"
        ))),
    }
}

fn reservation_row(row: &PgRow) -> Result<AttachmentReservation, PortError> {
    let integer = |name: &str| -> Result<i64, PortError> {
        row.try_get::<i64, _>(name)
            .map_err(|error| storage_error(format!("{name} column: {error}")))
    };
    let state = row
        .try_get::<String, _>("state")
        .map_err(|error| storage_error(format!("state column: {error}")))?;
    Ok(AttachmentReservation {
        key: BlobKey(get_uuid(row, "blob_key")?),
        principal_id: get_uuid(row, "principal_id")?,
        topic_id: get_uuid(row, "topic_id")?,
        state: parse_reservation_state(&state)?,
        reserved_at_micros: integer("reserved_at_micros")?,
        expires_at_micros: integer("expires_at_micros")?,
        target_material_id: row
            .try_get::<Option<String>, _>("target_material_id")
            .map_err(|error| storage_error(format!("target_material_id column: {error}")))?
            .map(|raw| super::ledger::parse_canonical_uuid("target_material_id", &raw))
            .transpose()?,
    })
}

/// Read a uuid-valued TEXT column (AD-2/AD-12 canonical lowercase-hyphen form).
fn criteria_from_row(row: &PgRow) -> ideapot_application::ApprovalCriteria {
    ideapot_application::ApprovalCriteria {
        training_use_excluded: row.get("training_use_excluded"),
        abuse_log_retention_accepted: row.get("abuse_log_retention_accepted"),
        abuse_log_note: row.get("abuse_log_note"),
        subprocessors_reviewed_on: row.get("subprocessors_reviewed_on"),
    }
}

fn key_state_from_row(
    topic_id: Uuid,
    row: &PgRow,
) -> Result<ideapot_application::ApprovalKeyState, PortError> {
    let hosted_tools: Json<Vec<String>> = row.get("hosted_tools");
    let revoked_by = row
        .get::<Option<String>, _>("revoked_by")
        .map(|raw| super::ledger::parse_canonical_uuid("revoked_by", &raw))
        .transpose()?;
    Ok(ideapot_application::ApprovalKeyState {
        version: u64::try_from(row.get::<i64, _>("version")).map_err(storage_error)?,
        approval: DataProcessingApprovalSet {
            topic_id,
            provider: row.get("provider"),
            model_id: row.get("model_id"),
            purpose: row.get("purpose"),
            store_responses: row.get("store_responses"),
            hosted_tools: hosted_tools.0,
            approver_id: get_uuid(row, "approver_id")?,
            criteria: criteria_from_row(row),
        },
        revoked_by,
        position: LedgerPosition::try_from(row.get::<i64, _>("ledger_position"))
            .map_err(storage_error)?,
    })
}

#[async_trait::async_trait]
impl ideapot_application::DataProcessingReadPort for PgTopicStore {
    async fn data_processing_keys(
        &self,
        topic_id: Uuid,
    ) -> Result<ideapot_application::DataProcessingKeys, PortError> {
        // The shared ledger barrier keeps the rows and the head one snapshot.
        let mut tx = self.begin_topic_projection_read().await?;
        let rows = sqlx::query(
            "SELECT provider, purpose, model_id, store_responses, hosted_tools, approver_id, \
                    training_use_excluded, abuse_log_retention_accepted, abuse_log_note, \
                    subprocessors_reviewed_on, revoked_by, version, ledger_position \
             FROM data_processing_key_approval WHERE topic_id = $1 \
             ORDER BY provider, purpose",
        )
        .bind(topic_id.to_string())
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        let head: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence_number), 0) FROM events")
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(ideapot_application::DataProcessingKeys {
            keys: rows
                .iter()
                .map(|row| key_state_from_row(topic_id, row))
                .collect::<Result<Vec<_>, _>>()?,
            position: LedgerPosition::try_from(head).map_err(storage_error)?,
        })
    }

    async fn data_processing_history(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Vec<ideapot_application::RecordedDomainEvent>, PortError> {
        let mut tx = self.begin_topic_projection_read().await?;
        let rows = sqlx::query(
            "SELECT stream_id, schema_version, event_type, actor_kind, actor_id, \
                    payload, metadata, event_id, causation_id, correlation_id, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000)::bigint AS recorded_at_millis, \
                    (EXTRACT(EPOCH FROM recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events \
             WHERE event_type IN ('DataProcessingApprovalSet', 'DataProcessingApprovalRevoked') \
               AND metadata->'event'->>'topic_id' = $1 \
               AND metadata->'event'->>'provider' = $2 \
               AND metadata->'event'->>'purpose' = $3 \
             ORDER BY sequence_number",
        )
        .bind(topic_id.to_string())
        .bind(provider)
        .bind(purpose)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        rows.iter()
            .map(super::ledger::decode_recorded_row)
            .collect()
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    const ERROR: &str = "IDEAPOT_PG_COMMAND_GUARD_CONNECTIONS must be an integer from 1 to 1000";

    #[test]
    fn guard_limit_parses_configured_values_and_defaults() {
        let limit = |raw: Option<&str>, main: u32| command_guard_limit(raw, main).map(|n| n.get());
        assert_eq!(limit(Some("1"), 5), Ok(1));
        assert_eq!(limit(Some("1000"), 5), Ok(1000));
        assert_eq!(limit(Some("7"), 300), Ok(7));
        for invalid in [
            "0",
            "1001",
            "-1",
            "abc",
            " 3",
            "3 ",
            "1.5",
            "+",
            "4294967296",
        ] {
            assert_eq!(limit(Some(invalid), 5), Err(ERROR), "{invalid:?}");
        }
        for (main, default) in [(0, 4), (1, 4), (5, 20), (300, 1000), (u32::MAX, 1000)] {
            assert_eq!(limit(None, main), Ok(default), "unset, main {main}");
            assert_eq!(limit(Some(""), main), Ok(default), "empty, main {main}");
        }
    }

    #[test]
    fn store_builds_outside_a_runtime_with_the_default_limit() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        let pool = runtime.block_on(async {
            sqlx::postgres::PgPoolOptions::new()
                .max_connections(5)
                .connect_lazy("postgres://u@127.0.0.1:1/x")
                .expect("lazy pool")
        });
        // No Tokio runtime is entered here: building the store must not spawn.
        let store = PgTopicStore::new(pool, [7; 32]);
        assert_eq!(store.command_guard_limit_value(), 20);
        drop(store);
        drop(runtime);
    }
}
