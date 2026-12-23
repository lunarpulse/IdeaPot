// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_application::{
    ports::{
        validate_label, Attestation, CommandExecutionGuard, CommitPort, ContentEraserPort,
        ContentStorePort, CopyKind, CursorTokenPort, ErasedContent, Gone, GoneEvidence, PortError,
        RetainedCopy, RetentionRecords, RetentionTrackerPort,
    },
    AttachmentReservation, BlobKey, BlobRef, CommitBatch, CommitReceipt, ContentDigest, ContentRef,
    ExtractionIssue, ExtractionState, IdempotencyKey, InputChannel, MaterialAttachment,
    ReservationState, TopicSnapshotGuardScope,
};
use ideapot_kernel::{
    canonical::Hash,
    hashchain::{event_hash, genesis_prev_hash, ActorKind},
    LedgerPosition, Uuid,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Weak},
};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::offload::{in_job, Offload};

pub(crate) fn storage_error(error: impl std::fmt::Display) -> PortError {
    PortError::Unavailable(error.to_string())
}

// The engine's dynamic value representation is confined to this boundary.
pub(crate) enum Cell {
    Integer(i64),
    Text(String),
    Blob(Vec<u8>),
    Null,
}
pub(crate) use Cell::{Blob as B, Integer as I, Text as T};
impl Cell {
    fn into_value(self) -> ::turso::Value {
        match self {
            Self::Integer(v) => ::turso::Value::Integer(v),
            Self::Text(v) => ::turso::Value::Text(v),
            Self::Blob(v) => ::turso::Value::Blob(v),
            Self::Null => ::turso::Value::Null,
        }
    }
}
pub(crate) struct Row(::turso::Row);
impl Row {
    pub(crate) fn integer(&self, index: usize) -> Result<i64, PortError> {
        match self.0.get_value(index).map_err(storage_error)? {
            ::turso::Value::Integer(v) => Ok(v),
            _ => Err(storage_error("expected integer")),
        }
    }
    pub(crate) fn text(&self, index: usize) -> Result<String, PortError> {
        match self.0.get_value(index).map_err(storage_error)? {
            ::turso::Value::Text(v) => Ok(v),
            _ => Err(storage_error("expected text")),
        }
    }
    pub(crate) fn blob(&self, index: usize) -> Result<Vec<u8>, PortError> {
        match self.0.get_value(index).map_err(storage_error)? {
            ::turso::Value::Blob(v) => Ok(v),
            _ => Err(storage_error("expected blob")),
        }
    }
    pub(crate) fn optional_integer(&self, index: usize) -> Result<Option<i64>, PortError> {
        match self.0.get_value(index).map_err(storage_error)? {
            ::turso::Value::Integer(v) => Ok(Some(v)),
            ::turso::Value::Null => Ok(None),
            _ => Err(storage_error("expected integer or null")),
        }
    }
    pub(crate) fn optional_text(&self, index: usize) -> Result<Option<String>, PortError> {
        match self.0.get_value(index).map_err(storage_error)? {
            ::turso::Value::Text(v) => Ok(Some(v)),
            ::turso::Value::Null => Ok(None),
            _ => Err(storage_error("expected text or null")),
        }
    }
}
/// Runs the statement on the offload runtime's bounded blocking pool (one poll
/// per job, a Pending statement holds no thread), not on the caller's thread.
/// A caller beyond the pool's in-flight bound waits for a slot; a dropped
/// caller's queued job never runs. Inside a port call that already runs on the
/// pool (`Offloaded`) the statement steps right there, without another hop.
pub(crate) async fn query(
    connection: &::turso::Connection,
    sql: &str,
    params: Vec<Cell>,
) -> Result<Vec<Row>, PortError> {
    if in_job() {
        return step_query(connection, sql, params).await;
    }
    let (connection, sql) = (connection.clone(), sql.to_owned());
    Offload::shared()
        .map_err(storage_error)?
        .poll_blocking(async move { step_query(&connection, &sql, params).await })
        .await
        .map_err(storage_error)?
}
async fn step_query(
    connection: &::turso::Connection,
    sql: &str,
    params: Vec<Cell>,
) -> Result<Vec<Row>, PortError> {
    let mut statement = connection.prepare(sql).await.map_err(storage_error)?;
    let mut rows = statement
        .query(params.into_iter().map(Cell::into_value).collect::<Vec<_>>())
        .await
        .map_err(storage_error)?;
    let mut result = Vec::new();
    while let Some(row) = rows.next().await.map_err(storage_error)? {
        result.push(Row(row));
    }
    Ok(result)
}
/// The ledger's highest sequence number, as one statement. The aggregate is
/// not wrapped in `COALESCE`: the engine then seeks the last row of the
/// `sequence_number` key instead of scanning the table. An empty ledger answers
/// NULL, which `ledger_head` reads as 0.
pub(super) const LEDGER_HEAD_SQL: &str = "SELECT MAX(sequence_number) FROM events";
/// The head of the ledger: 0 when it has no events, else the highest sequence
/// number. Every Turso adapter read of the head goes through here.
pub(super) async fn ledger_head(connection: &::turso::Connection) -> Result<i64, PortError> {
    Ok(query(connection, LEDGER_HEAD_SQL, vec![]).await?[0]
        .optional_integer(0)?
        .unwrap_or(0))
}
/// Runs the statement on the offload runtime like [`query`].
pub(crate) async fn execute(
    connection: &::turso::Connection,
    sql: &str,
    params: Vec<Cell>,
) -> Result<(), PortError> {
    if in_job() {
        return step_execute(connection, sql, params).await;
    }
    let (connection, sql) = (connection.clone(), sql.to_owned());
    Offload::shared()
        .map_err(storage_error)?
        .poll_blocking(async move { step_execute(&connection, &sql, params).await })
        .await
        .map_err(storage_error)?
}
async fn step_execute(
    connection: &::turso::Connection,
    sql: &str,
    params: Vec<Cell>,
) -> Result<(), PortError> {
    connection
        .execute(
            sql,
            params.into_iter().map(Cell::into_value).collect::<Vec<_>>(),
        )
        .await
        .map_err(storage_error)?;
    Ok(())
}
/// How command execution is serialized. The single-process composition
/// (conformance, tracer, single-process tools) shares one address space, so a
/// process-local keyed mutex is exact. The shared dev runtime serves the CLI
/// and the server from separate processes on one database file, where the
/// guard must be an OS lock: without it, a duplicate arriving through the
/// other process can pass its lookup, read state the original already
/// revised, and answer a conflict instead of replaying the receipt.
#[derive(Clone)]
enum CommandLocking {
    ProcessLocal(Arc<Mutex<HashMap<IdempotencyKey, Weak<Mutex<()>>>>>),
    /// OS locks on one of a fixed fan-out of lock files beside the database.
    /// Hashing to a bounded pool keeps the dev tree free of per-command
    /// files; unrelated keys may share a file and merely serialize. A guard
    /// held while another is taken must come from a different file family,
    /// or a shared file would deadlock its holder.
    SharedFiles(std::path::PathBuf),
}

struct CommandGuard {
    _guard: OwnedMutexGuard<()>,
}
impl CommandExecutionGuard for CommandGuard {}

struct FileCommandGuard {
    // Closing the descriptor releases its OS lock, including on cancellation.
    _file: std::fs::File,
}
impl CommandExecutionGuard for FileCommandGuard {}

#[derive(Clone)]
pub struct TursoCommit {
    pub(crate) database: Arc<::turso::Database>,
    pub(crate) barrier: Arc<Mutex<()>>,
    locking: CommandLocking,
    /// Runtime receipt cursors use the shared opaque codec (CURSOR_KEY) so
    /// server consumers (reflected-read minimums, SSE `Last-Event-ID`) can
    /// decode them; `None` keeps the conformance `turso:{position}` token.
    cursor: Option<Arc<dyn CursorTokenPort>>,
    /// Longest wait for a shared lock file before the acquisition fails.
    lock_deadline: std::time::Duration,
}

/// Default bound on a shared-file lock wait. Far above the longest legitimate
/// hold: a command guard kept across three sequential 60-second model calls.
const LOCK_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const LOCK_POLL: std::time::Duration = std::time::Duration::from_millis(10);
impl TursoCommit {
    /// Create exactly one commit adapter per database; clone it for other writers.
    pub fn new(database: Arc<::turso::Database>) -> Self {
        Self {
            database,
            barrier: Arc::new(Mutex::new(())),
            locking: CommandLocking::ProcessLocal(Arc::new(Mutex::new(HashMap::new()))),
            cursor: None,
            lock_deadline: LOCK_DEADLINE,
        }
    }
    /// Bound shared lock-file waits by `deadline` instead of the default five
    /// minutes. Has no effect on process-local locking.
    pub fn with_lock_deadline(mut self, deadline: std::time::Duration) -> Self {
        self.lock_deadline = deadline;
        self
    }
    /// Create the shared dev-runtime adapter for a database opened with
    /// [`super::open_dev_database`]. Command execution guards become OS file
    /// locks beside the database file, so the CLI and the server serialize
    /// duplicate commands across processes just like the pg advisory lock.
    #[allow(clippy::disallowed_methods)] // adapter-side lock directory setup
    pub fn new_dev(
        database: Arc<::turso::Database>,
        database_path: &str,
    ) -> Result<Self, PortError> {
        let mut directory = std::fs::canonicalize(database_path)
            .map_err(storage_error)?
            .into_os_string();
        directory.push(".locks");
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).map_err(storage_error)?;
        Ok(Self {
            locking: CommandLocking::SharedFiles(directory),
            ..Self::new(database)
        })
    }
    /// Encode runtime receipt cursors with the shared codec; the exact
    /// encoded tokens are persisted, so an idempotent replay returns the
    /// identical receipt.
    pub fn with_cursor_codec(mut self, codec: Arc<dyn CursorTokenPort>) -> Self {
        self.cursor = Some(codec);
        self
    }
    pub fn ledger(&self) -> super::TursoLedger {
        super::TursoLedger::new(self)
    }
    pub fn projections(&self) -> super::TursoProjectionStateStore {
        super::TursoProjectionStateStore::from_commit(self)
    }
}
fn key_params(key: &IdempotencyKey) -> Vec<Cell> {
    vec![
        T(key.principal_id.to_string()),
        T(key.command_type.clone()),
        T(key.scope_marker.clone()),
        T(key.key.to_string()),
    ]
}
async fn lookup(
    connection: &::turso::Connection,
    key: &IdempotencyKey,
    digest: [u8; 32],
) -> Result<Option<CommitReceipt>, PortError> {
    let rows = query(connection, "SELECT request_digest,result_bytes,sequence_numbers,cursor_tokens FROM command_idempotency WHERE principal_id=? AND command_type=? AND scope_marker=? AND idempotency_key=?", key_params(key)).await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row.blob(0)?.as_slice() != digest {
        return Err(PortError::Conflict);
    }
    let positions: Vec<i64> = serde_json::from_str(&row.text(2)?).map_err(storage_error)?;
    Ok(Some(CommitReceipt {
        result_bytes: row.blob(1)?,
        sequence_numbers: positions
            .into_iter()
            .map(LedgerPosition::try_from)
            .collect::<Result<_, _>>()
            .map_err(storage_error)?,
        cursor_tokens: serde_json::from_str(&row.text(3)?).map_err(storage_error)?,
    }))
}

#[async_trait::async_trait]
impl CommitPort for TursoCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        match &self.locking {
            CommandLocking::ProcessLocal(guards) => {
                let lock = {
                    let mut guards = guards.lock().await;
                    guards.retain(|_, lock| lock.strong_count() > 0);
                    if let Some(lock) = guards.get(key).and_then(Weak::upgrade) {
                        lock
                    } else {
                        let lock = Arc::new(Mutex::new(()));
                        guards.insert(key.clone(), Arc::downgrade(&lock));
                        lock
                    }
                };
                Ok(Box::new(CommandGuard {
                    _guard: lock.lock_owned().await,
                }))
            }
            CommandLocking::SharedFiles(directory) => {
                let file = file_command_guard(directory, "cmd", key, self.lock_deadline).await?;
                Ok(Box::new(FileCommandGuard { _file: file }))
            }
        }
    }
    /// The caller already holds a command guard, so the gate has lock files of
    /// its own; process-local guards are one lock per key already.
    async fn acquire_dispatch_gate(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        match &self.locking {
            CommandLocking::ProcessLocal(_) => self.acquire_command_guard(key).await,
            CommandLocking::SharedFiles(directory) => {
                let file =
                    file_command_guard(directory, "dispatch", key, self.lock_deadline).await?;
                Ok(Box::new(FileCommandGuard { _file: file }))
            }
        }
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        // The single-writer barrier every adapter writer takes (commit, ledger
        // append, erasure), held by the returned guard: no write lands between
        // these reads and the drop of the guard. An owned guard, so it may be
        // released from any thread (the `Offloaded` pool thread included).
        let hold = Arc::clone(&self.barrier).lock_owned().await;
        let connection = super::connect(&self.database)?;
        for expected in expected_versions {
            let rows = query(
                &connection,
                "SELECT stream_version FROM events WHERE stream_id=? \
                 ORDER BY stream_version DESC LIMIT 1",
                vec![T(expected.stream_id.to_string())],
            )
            .await?;
            let actual = match rows.first() {
                None => 0,
                Some(row) => u64::try_from(row.integer(0)?).map_err(storage_error)?,
            };
            if actual != expected.version {
                return Err(PortError::Conflict);
            }
        }
        if let Some(guard) = topic_guard {
            if guard_tripped(&connection, guard).await? {
                return Err(PortError::Conflict);
            }
        }
        Ok(Box::new(CommandGuard { _guard: hold }))
    }
    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        lookup(&super::connect(&self.database)?, key, digest).await
    }
    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = commit_batch(&transaction, batch, self.cursor.as_deref()).await;
        settle(transaction, outcome).await
    }
}
/// Open a write transaction that takes the database write lock at once.
pub(crate) async fn begin_immediate(
    connection: &mut ::turso::Connection,
) -> Result<::turso::transaction::Transaction<'_>, PortError> {
    connection
        .transaction_with_behavior(::turso::transaction::TransactionBehavior::Immediate)
        .await
        .map_err(storage_error)
}

/// The stored body of a content reference, or `None` when there is none.
pub(crate) async fn stored_body(
    connection: &::turso::Connection,
    reference: &ContentRef,
) -> Result<Option<String>, PortError> {
    let rows = query(
        connection,
        "SELECT body FROM topic_content WHERE content_id=? AND version=?",
        vec![
            T(reference.content_id.to_string()),
            I(i64::try_from(reference.version).map_err(storage_error)?),
        ],
    )
    .await?;
    rows.first().map(|row| row.text(0)).transpose()
}

/// Commit a successful outcome, roll back a failed one.
async fn settle<T>(
    transaction: ::turso::transaction::Transaction<'_>,
    outcome: Result<T, PortError>,
) -> Result<T, PortError> {
    match outcome {
        Ok(value) => {
            transaction.commit().await.map_err(storage_error)?;
            Ok(value)
        }
        Err(error) => {
            transaction.rollback().await.map_err(storage_error)?;
            Err(error)
        }
    }
}
/// Poll a nonblocking OS lock without handing ownership to a background task.
/// Cancellation while waiting closes the file immediately; cancellation after
/// acquisition drops the returned guard and releases the lock. No database
/// transaction is held: the guard spans lookup/decision/commit, whose separate
/// transaction remains free to acquire its own WAL locks. Lock files must not
/// be removed while any process uses the database (unlinking splits ownership).
/// The wait ends with `Unavailable` naming the family and file once `deadline`
/// has passed; the detail is logged because callers map the error generically.
async fn file_command_guard(
    directory: &std::path::Path,
    family: &str,
    key: &IdempotencyKey,
    deadline: std::time::Duration,
) -> Result<std::fs::File, PortError> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(key.principal_id.as_bytes());
    hasher.update([0]);
    hasher.update(key.command_type.as_bytes());
    hasher.update([0]);
    hasher.update(key.scope_marker.as_bytes());
    hasher.update([0]);
    hasher.update(key.key.as_bytes());
    // Fixed fan-out: the first digest byte selects one of 256 lock files.
    let digest = hasher.finalize();
    let name = format!("{family}-{:02x}.lock", digest[0]);
    let path = directory.join(&name);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(storage_error)?;
    let expiry = tokio::time::Instant::now() + deadline;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => {
                let left = expiry.saturating_duration_since(tokio::time::Instant::now());
                if left.is_zero() {
                    tracing::warn!(
                        family,
                        lock_file = %name,
                        deadline_ms = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
                        "shared lock wait timed out"
                    );
                    return Err(PortError::Unavailable(format!(
                        "Turso {family} lock {name} timed out after {deadline:?}"
                    )));
                }
                tokio::time::sleep(LOCK_POLL.min(left)).await;
            }
            Err(std::fs::TryLockError::Error(error)) => return Err(storage_error(error)),
        }
    }
}

/// Whether an event committed after the guard's snapshot trips it: the one
/// evaluation the commit and the dispatch recheck share.
async fn guard_tripped(
    connection: &::turso::Connection,
    guard: &ideapot_application::TopicSnapshotGuard,
) -> Result<bool, PortError> {
    let snapshot_position = i64::try_from(guard.snapshot_position.0).map_err(storage_error)?;
    let tripped = match &guard.scope {
        TopicSnapshotGuardScope::All => {
            let rows = query(
                connection,
                "SELECT sequence_number FROM events WHERE sequence_number > ? \
                 AND (stream_id = ? OR stream_id IN \
                      (SELECT stream_id FROM topic_workbench_stream_projection \
                       WHERE topic_id = ?) OR stream_id IN \
                      (SELECT stream_id FROM events WHERE event_type = 'ArtifactLinkedToTopic' \
                       AND json_extract(metadata, '$.event.topic_id') = ?)) \
                 ORDER BY sequence_number LIMIT 1",
                vec![
                    I(snapshot_position),
                    T(guard.topic_id.to_string()),
                    T(guard.topic_id.to_string()),
                    T(guard.topic_id.to_string()),
                ],
            )
            .await?;
            !rows.is_empty()
        }
        TopicSnapshotGuardScope::MaterialGrants { .. } => {
            let rows = query(
                connection,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type,\
                        actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE sequence_number > ? AND event_type = 'ItemShared' \
                 ORDER BY sequence_number",
                vec![I(snapshot_position)],
            )
            .await?;
            let mut matched = false;
            for row in rows {
                // Decode checks the reconstructed metadata event against
                // the canonical, hash-bound payload before matching.
                let record = super::ledger::decode(&row)?;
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
            !query(
                connection,
                "SELECT sequence_number FROM events WHERE sequence_number > ? \
                 AND event_type IN ('DataProcessingApprovalSet', \
                                    'DataProcessingApprovalRevoked') \
                 AND json_extract(metadata, '$.event.topic_id') = ? \
                 AND json_extract(metadata, '$.event.provider') = ? \
                 AND json_extract(metadata, '$.event.purpose') = ? \
                 ORDER BY sequence_number LIMIT 1",
                vec![
                    I(approved),
                    T(guard.topic_id.to_string()),
                    T(provider.clone()),
                    T(purpose.clone()),
                ],
            )
            .await?
            .is_empty()
        }
        _ => false,
    };
    let deletion_tripped = match guard.deletion_position {
        Some(requested) if !guard.deletion_roots.is_empty() => {
            let requested = i64::try_from(requested.0).map_err(storage_error)?;
            let rows = query(
                connection,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type,\
                        actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE sequence_number > ? \
                 AND event_type = 'MaterialDeletionRequested' \
                 AND json_extract(metadata, '$.event.topic_id') = ? \
                 ORDER BY sequence_number",
                vec![I(requested), T(guard.topic_id.to_string())],
            )
            .await?;
            let mut matched = false;
            for row in rows {
                // Decode checks the reconstructed metadata event against
                // the canonical, hash-bound payload before matching.
                let record = super::ledger::decode(&row)?;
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
            let rows = query(
                connection,
                "SELECT sequence_number,stream_id,stream_version,schema_version,event_type,\
                        actor_kind,actor_id,payload,metadata,recorded_at \
                 FROM events WHERE sequence_number > ? \
                 AND event_type IN ('ClaimRecorded', 'ClaimReviewed') \
                 AND json_extract(metadata, '$.event.topic_id') = ? \
                 ORDER BY sequence_number",
                vec![I(cited), T(guard.topic_id.to_string())],
            )
            .await?;
            let mut matched = false;
            for row in rows {
                // Decode checks the reconstructed metadata event against
                // the canonical, hash-bound payload before matching.
                let record = super::ledger::decode(&row)?;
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

async fn commit_batch(
    connection: &::turso::Connection,
    batch: CommitBatch,
    cursor: Option<&dyn CursorTokenPort>,
) -> Result<CommitReceipt, PortError> {
    if let Some(receipt) = lookup(
        connection,
        &batch.idempotency.key,
        batch.idempotency.request_digest,
    )
    .await?
    {
        return Ok(receipt);
    }
    let mut versions = HashMap::with_capacity(batch.expected_versions.len());
    for expected in &batch.expected_versions {
        if versions
            .insert(expected.stream_id, expected.version)
            .is_some()
        {
            return Err(storage_error("duplicate expected stream"));
        }
    }
    if batch
        .events
        .iter()
        .any(|event| !versions.contains_key(&event.header.stream_id))
    {
        return Err(storage_error("event stream has no expected version"));
    }
    let mut references = HashSet::with_capacity(batch.content_writes.len());
    for write in &batch.content_writes {
        if !references.insert((write.reference.content_id, write.reference.version)) {
            return Err(storage_error("duplicate content reference"));
        }
    }
    let mut material_versions = HashSet::with_capacity(batch.attachment_writes.len());
    for write in &batch.attachment_writes {
        if !material_versions.insert((write.material_id, write.version)) {
            return Err(storage_error("duplicate attachment material version"));
        }
    }
    let mut tails = HashMap::with_capacity(versions.len());
    for (&stream, &expected) in &versions {
        let rows = query(connection, "SELECT stream_version,event_hash FROM events WHERE stream_id=? ORDER BY stream_version DESC LIMIT 1", vec![T(stream.to_string())]).await?;
        let (actual, tail) = match rows.first() {
            None => (0, genesis_prev_hash()),
            Some(row) => (
                u64::try_from(row.integer(0)?).map_err(storage_error)?,
                Hash::from_bytes(
                    row.blob(1)?
                        .try_into()
                        .map_err(|_| storage_error("invalid stream tail hash length"))?,
                ),
            ),
        };
        if actual != expected {
            return Err(PortError::Conflict);
        }
        tails.insert(stream, tail);
    }
    // Check the requested scope after expected versions and before writes,
    // inside the immediate transaction under the single-writer barrier.
    if let Some(guard) = &batch.topic_guard {
        if guard_tripped(connection, guard).await? {
            return Err(PortError::Conflict);
        }
    }
    for write in &batch.content_writes {
        let params = || -> Result<Vec<Cell>, PortError> {
            Ok(vec![
                T(write.reference.content_id.to_string()),
                I(i64::try_from(write.reference.version).map_err(storage_error)?),
            ])
        };
        if !query(
            connection,
            "SELECT 1 FROM topic_content WHERE content_id=? AND version=?",
            params()?,
        )
        .await?
        .is_empty()
        {
            return Err(PortError::Conflict);
        }
        // An erased reference is never written again.
        if !query(
            connection,
            "SELECT 1 FROM content_erasure WHERE content_id=? AND version=?",
            params()?,
        )
        .await?
        .is_empty()
        {
            return Err(PortError::Conflict);
        }
    }
    for write in &batch.attachment_writes {
        if !query(
            connection,
            "SELECT 1 FROM material_attachment WHERE material_id=? AND version=?",
            vec![
                T(write.material_id.to_string()),
                I(i64::try_from(write.version).map_err(storage_error)?),
            ],
        )
        .await?
        .is_empty()
        {
            return Err(PortError::Conflict);
        }
    }
    // AD-12: each attachment's reservation turns committed in this IMMEDIATE
    // transaction, which serializes it with the cleanup claim: a row is
    // committed only while still reserved and unexpired at the batch time.
    if !batch.attachment_writes.is_empty() {
        let judged_at = batch
            .reservation_judged_at_micros
            .ok_or(PortError::Conflict)?;
        for write in &batch.attachment_writes {
            let reservation = vec![
                T(write.attachment.blob.key.0.to_string()),
                I(judged_at),
                T(batch.idempotency.key.principal_id.to_string()),
                T(write.topic_id.to_string()),
                T(write.material_id.to_string()),
            ];
            if query(
                connection,
                "SELECT 1 FROM attachment_reservation WHERE blob_key=? AND state='reserved' \
                 AND expires_at_micros>? AND principal_id=? AND topic_id=? \
                 AND (target_material_id IS NULL OR target_material_id=?)",
                reservation,
            )
            .await?
            .is_empty()
            {
                return Err(PortError::Conflict);
            }
            execute(
                connection,
                "UPDATE attachment_reservation SET state='committed', material_id=? \
                 WHERE blob_key=? AND state='reserved'",
                vec![
                    T(write.material_id.to_string()),
                    T(write.attachment.blob.key.0.to_string()),
                ],
            )
            .await?;
        }
    }
    for write in &batch.content_writes {
        execute(
            connection,
            "INSERT INTO topic_content(content_id,version,body) VALUES (?,?,?)",
            vec![
                T(write.reference.content_id.to_string()),
                I(i64::try_from(write.reference.version).map_err(storage_error)?),
                T(write.body.clone()),
            ],
        )
        .await?;
    }
    for write in &batch.attachment_writes {
        let blob = &write.attachment.blob;
        execute(
            connection,
            "INSERT INTO material_attachment(material_id,version,topic_id,blob_key,digest,size_bytes,media_type,channel,extraction,extraction_issue) VALUES (?,?,?,?,?,?,?,?,?,?)",
            vec![
                T(write.material_id.to_string()),
                I(i64::try_from(write.version).map_err(storage_error)?),
                T(write.topic_id.to_string()),
                T(blob.key.0.to_string()),
                T(blob.digest.to_string()),
                I(i64::try_from(blob.size_bytes).map_err(storage_error)?),
                T(write.attachment.media_type.clone()),
                T(channel_name(write.attachment.channel).to_owned()),
                T(extraction_name(write.attachment.extraction).to_owned()),
                write
                    .attachment
                    .extraction_issue
                    .map_or(Cell::Null, |issue| T(issue_name(issue).to_owned())),
            ],
        )
        .await?;
    }
    let mut positions = Vec::with_capacity(batch.events.len());
    for event in &batch.events {
        let stream = event.header.stream_id;
        let version = versions.get_mut(&stream).expect("validated stream");
        *version = version
            .checked_add(1)
            .ok_or_else(|| storage_error("stream version overflow"))?;
        let previous = tails[&stream];
        let hash = event_hash(&previous, &event.header);
        tails.insert(stream, hash);
        let metadata = serde_json::json!({"event": crate::event_wire::domain_event_payload(&event.event).map_err(storage_error)?, "event_id": event.header.event_id.to_string(), "causation_id": event.header.causation_id.to_string(), "correlation_id": event.header.correlation_id.to_string(), "recorded_at_micros": true});
        let actor = match event.header.actor.kind {
            ActorKind::Human => "Human",
            ActorKind::Agent => "Agent",
            ActorKind::System => "System",
        };
        let rows = query(connection, "INSERT INTO events(stream_id,stream_version,schema_version,event_type,command_id,actor_kind,actor_id,payload,metadata,event_hash,prev_hash,recorded_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?) RETURNING sequence_number", vec![T(stream.to_string()), I(i64::try_from(*version).map_err(storage_error)?), I(i64::from(event.header.schema_version)), T(crate::event_wire::event_type_name(&event.event).to_owned()), T(batch.idempotency.key.key.to_string()), T(actor.to_owned()), T(event.header.actor.id.clone()), B(event.header.payload.as_bytes().to_vec()), T(metadata.to_string()), B(hash.as_bytes().to_vec()), B(previous.as_bytes().to_vec()), I(event.header.recorded_at)]).await?;
        let position = rows
            .first()
            .ok_or_else(|| storage_error("missing inserted position"))?
            .integer(0)?;
        positions.push(position);
        // A deletion request refuses every later revision commit of an upload
        // reserved for the requested material: the flip shares this IMMEDIATE
        // transaction with the commit transition and the cleanup claim.
        if let ideapot_application::DomainEvent::MaterialDeletionRequested(requested) = &event.event
        {
            execute(
                connection,
                "UPDATE attachment_reservation SET state='reclaiming' \
                 WHERE target_material_id=? AND topic_id=? AND state='reserved'",
                vec![
                    T(requested.material_id.to_string()),
                    T(requested.topic_id.to_string()),
                ],
            )
            .await?;
        }
        // Fold the topic·access·AI projection family with the same rules as
        // the pg adapter's commit path (story 2.7), including the stream →
        // workbench topic attribution: the shared helper decides membership
        // and the first attribution of a stream wins (the conflict update
        // only advances ledger_position, never topic_id).
        super::topic_store::apply_topic_projection(
            connection,
            &event.event,
            stream,
            *version,
            position,
        )
        .await?;
    }
    let tokens: Vec<String> = positions
        .iter()
        .map(|position| match cursor {
            Some(codec) => {
                codec.encode(LedgerPosition::try_from(*position).map_err(storage_error)?)
            }
            None => Ok(format!("turso:{position}")),
        })
        .collect::<Result<_, _>>()?;
    let mut params = key_params(&batch.idempotency.key);
    params.extend([
        B(batch.idempotency.request_digest.to_vec()),
        B(batch.idempotency.result_bytes.clone()),
        T(serde_json::to_string(&positions).map_err(storage_error)?),
        T(serde_json::to_string(&tokens).map_err(storage_error)?),
    ]);
    execute(connection, "INSERT INTO command_idempotency(principal_id,command_type,scope_marker,idempotency_key,request_digest,result_bytes,sequence_numbers,cursor_tokens) VALUES (?,?,?,?,?,?,?,?)", params).await?;
    Ok(CommitReceipt {
        result_bytes: batch.idempotency.result_bytes,
        sequence_numbers: positions
            .into_iter()
            .map(LedgerPosition::try_from)
            .collect::<Result<_, _>>()
            .map_err(storage_error)?,
        cursor_tokens: tokens,
    })
}
#[async_trait::async_trait]
impl ContentEraserPort for TursoCommit {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            // Attributed before anything is removed: a receipt whose output
            // cannot be named fails the call with nothing changed.
            let inline = super::answer_receipts::inline_answer_receipts(&transaction).await?;
            for reference in references {
                let version = i64::try_from(reference.version).map_err(storage_error)?;
                execute(
                    &transaction,
                    "DELETE FROM topic_content WHERE content_id=? AND version=?",
                    vec![T(reference.content_id.to_string()), I(version)],
                )
                .await?;
                execute(
                    &transaction,
                    "INSERT INTO content_erasure(content_id,version,cause_event_id) VALUES (?,?,?) \
                     ON CONFLICT(content_id,version) DO NOTHING",
                    vec![
                        T(reference.content_id.to_string()),
                        I(version),
                        T(cause_event_id.to_string()),
                    ],
                )
                .await?;
            }
            // The receipts that still hold the text of an erased output become
            // their reference-only form in the same transaction.
            for receipt in inline
                .iter()
                .filter(|receipt| references.contains(&receipt.output))
            {
                receipt.rewrite(&transaction).await?;
            }
            Ok(())
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        let _barrier = self.barrier.lock().await;
        let connection = super::connect(&self.database)?;
        let inline = super::answer_receipts::inline_answer_receipts(&connection).await?;
        Ok(references
            .iter()
            .filter(|reference| inline.iter().any(|receipt| &receipt.output == *reference))
            .cloned()
            .collect())
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        let connection = super::connect(&self.database)?;
        let mut found = Vec::new();
        for reference in references {
            let rows = query(
                &connection,
                "SELECT cause_event_id FROM content_erasure WHERE content_id=? AND version=?",
                vec![
                    T(reference.content_id.to_string()),
                    I(i64::try_from(reference.version).map_err(storage_error)?),
                ],
            )
            .await?;
            if let Some(row) = rows.first() {
                found.push(ErasedContent {
                    reference: reference.clone(),
                    cause_event_id: super::topic_store::canonical_uuid(
                        "cause_event_id",
                        &row.text(0)?,
                    )?,
                });
            }
        }
        Ok(found)
    }

    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        let connection = super::connect(&self.database)?;
        let rows = query(
            &connection,
            "SELECT blob_key,principal_id,topic_id,state,reserved_at_micros,expires_at_micros,\
                    target_material_id \
             FROM attachment_reservation WHERE target_material_id=? AND state<>'committed' \
             ORDER BY reserved_at_micros,blob_key",
            vec![T(material_id.to_string())],
        )
        .await?;
        rows.iter().map(reservation_row).collect()
    }

    async fn unsettled_uploads(&self, material_id: Uuid) -> Result<Vec<BlobKey>, PortError> {
        let connection = super::connect(&self.database)?;
        query(
            &connection,
            "SELECT r.blob_key FROM attachment_reservation r \
             JOIN attachment_put_unsettled u ON u.blob_key=r.blob_key \
             WHERE r.target_material_id=? AND r.state<>'committed' ORDER BY r.blob_key",
            vec![T(material_id.to_string())],
        )
        .await?
        .iter()
        .map(|row| super::topic_store::canonical_uuid("blob_key", &row.text(0)?).map(BlobKey))
        .collect()
    }
}

const RETAINED_COPY_SELECT: &str = "SELECT request_event_id,kind,label,registered_at,retain_until,\
     gone_at,gone_evidence FROM deletion_retained_copy";

fn copy_kind(raw: &str) -> Result<CopyKind, PortError> {
    CopyKind::parse(raw).ok_or_else(|| storage_error("unknown copy kind"))
}

fn retained_copy(row: &Row) -> Result<RetainedCopy, PortError> {
    let gone = match (row.optional_integer(5)?, row.optional_text(6)?) {
        (Some(at_micros), Some(evidence)) => Some(Gone {
            at_micros,
            evidence: GoneEvidence::parse(&evidence)
                .ok_or_else(|| storage_error("unknown gone_evidence"))?,
        }),
        (None, None) => None,
        _ => return Err(storage_error("gone_at and gone_evidence disagree")),
    };
    Ok(RetainedCopy {
        request_event_id: super::topic_store::canonical_uuid("request_event_id", &row.text(0)?)?,
        kind: copy_kind(&row.text(1)?)?,
        label: row.text(2)?,
        registered_at_micros: row.integer(3)?,
        retain_until_micros: row.optional_integer(4)?,
        gone,
    })
}

fn attestation(request_event_id: Uuid, row: &Row) -> Result<Attestation, PortError> {
    Ok(Attestation {
        request_event_id,
        kind: copy_kind(&row.text(0)?)?,
        attested_at_micros: row.integer(1)?,
    })
}

async fn select_copy(
    connection: &::turso::Connection,
    request_event_id: Uuid,
    kind: CopyKind,
    label: &str,
) -> Result<Option<RetainedCopy>, PortError> {
    let rows = query(
        connection,
        &format!("{RETAINED_COPY_SELECT} WHERE request_event_id=? AND kind=? AND label=?"),
        vec![
            T(request_event_id.to_string()),
            T(kind.as_str().to_owned()),
            T(label.to_owned()),
        ],
    )
    .await?;
    rows.first().map(retained_copy).transpose()
}

#[async_trait::async_trait]
impl RetentionTrackerPort for TursoCommit {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        if !validate_label(&copy.label) {
            return Err(storage_error("copy label is not valid"));
        }
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            if let Some(stored) =
                select_copy(&transaction, copy.request_event_id, copy.kind, &copy.label).await?
            {
                return Ok(stored);
            }
            execute(
                &transaction,
                "INSERT INTO deletion_retained_copy(request_event_id,kind,label,registered_at,\
                 retain_until) VALUES (?,?,?,?,?) \
                 ON CONFLICT(request_event_id,kind,label) DO NOTHING",
                vec![
                    T(copy.request_event_id.to_string()),
                    T(copy.kind.as_str().to_owned()),
                    T(copy.label.clone()),
                    I(copy.registered_at_micros),
                    copy.retain_until_micros.map_or(Cell::Null, I),
                ],
            )
            .await?;
            // A new label ends the validity of the statement of its kind.
            execute(
                &transaction,
                "DELETE FROM deletion_inventory_attestation WHERE request_event_id=? AND kind=?",
                vec![
                    T(copy.request_event_id.to_string()),
                    T(copy.kind.as_str().to_owned()),
                ],
            )
            .await?;
            select_copy(&transaction, copy.request_event_id, copy.kind, &copy.label)
                .await?
                .ok_or_else(|| storage_error("registered copy is not readable"))
        }
        .await;
        settle(transaction, outcome).await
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
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            execute(
                &transaction,
                "UPDATE deletion_retained_copy SET gone_at=?, gone_evidence=? \
                 WHERE request_event_id=? AND kind=? AND label=? AND gone_at IS NULL",
                vec![
                    I(at_micros),
                    T(evidence.as_str().to_owned()),
                    T(request_event_id.to_string()),
                    T(kind.as_str().to_owned()),
                    T(label.to_owned()),
                ],
            )
            .await?;
            select_copy(&transaction, request_event_id, kind, label).await
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            execute(
                &transaction,
                "INSERT INTO deletion_inventory_attestation(request_event_id,kind,attested_at) \
                 VALUES (?,?,?) ON CONFLICT(request_event_id,kind) DO NOTHING",
                vec![
                    T(request_event_id.to_string()),
                    T(kind.as_str().to_owned()),
                    I(at_micros),
                ],
            )
            .await?;
            execute(
                &transaction,
                "UPDATE deletion_inventory_attestation SET attested_at=? \
                 WHERE request_event_id=? AND kind=? AND attested_at<?",
                vec![
                    I(at_micros),
                    T(request_event_id.to_string()),
                    T(kind.as_str().to_owned()),
                    I(at_micros),
                ],
            )
            .await
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        // Under the write barrier both reads happen between writes, so the
        // copies and the statements belong to one state of the store.
        let _barrier = self.barrier.lock().await;
        let connection = super::connect(&self.database)?;
        let attestations = query(
            &connection,
            "SELECT kind,attested_at FROM deletion_inventory_attestation \
             WHERE request_event_id=? ORDER BY kind",
            vec![T(request_event_id.to_string())],
        )
        .await?
        .iter()
        .map(|row| attestation(request_event_id, row))
        .collect::<Result<_, _>>()?;
        let copies = query(
            &connection,
            &format!("{RETAINED_COPY_SELECT} WHERE request_event_id=? ORDER BY kind,label"),
            vec![T(request_event_id.to_string())],
        )
        .await?
        .iter()
        .map(retained_copy)
        .collect::<Result<_, _>>()?;
        Ok(RetentionRecords {
            copies,
            attestations,
        })
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        let connection = super::connect(&self.database)?;
        select_binding(&connection).await
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            execute(
                &transaction,
                "INSERT INTO blob_store_binding(singleton,store_id) \
                 SELECT 1,? WHERE NOT EXISTS (SELECT 1 FROM blob_store_binding)",
                vec![T(store_id.to_string())],
            )
            .await?;
            select_binding(&transaction)
                .await?
                .ok_or_else(|| storage_error("blob store binding is not readable"))
        }
        .await;
        settle(transaction, outcome).await
    }
}

/// The id of the blob store the ledger is bound to, if any.
async fn select_binding(connection: &::turso::Connection) -> Result<Option<Uuid>, PortError> {
    let rows = query(
        connection,
        "SELECT store_id FROM blob_store_binding WHERE singleton=1",
        vec![],
    )
    .await?;
    rows.first()
        .map(|row| super::topic_store::canonical_uuid("store_id", &row.text(0)?))
        .transpose()
}

#[async_trait::async_trait]
impl ContentStorePort for TursoCommit {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        stored_body(&super::connect(&self.database)?, reference).await
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        let rows = query(
            &super::connect(&self.database)?,
            "SELECT blob_key,digest,size_bytes,media_type,channel,extraction,extraction_issue \
             FROM material_attachment WHERE material_id=? AND version=?",
            vec![
                T(material_id.to_string()),
                I(i64::try_from(version).map_err(storage_error)?),
            ],
        )
        .await?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let blob_key = super::topic_store::canonical_uuid("blob_key", &row.text(0)?)?;
        Ok(Some(MaterialAttachment {
            channel: parse_channel(&row.text(4)?)?,
            blob: BlobRef {
                key: BlobKey(blob_key),
                digest: ContentDigest::parse(&row.text(1)?).map_err(storage_error)?,
                size_bytes: u64::try_from(row.integer(2)?).map_err(storage_error)?,
            },
            media_type: row.text(3)?,
            extraction: parse_extraction(&row.text(5)?)?,
            extraction_issue: row
                .optional_text(6)?
                .as_deref()
                .map(parse_issue)
                .transpose()?,
        }))
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        if reservation.state != ReservationState::Reserved {
            return Err(storage_error("a new reservation must be reserved"));
        }
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            if !query(
                &transaction,
                "SELECT 1 FROM attachment_reservation WHERE blob_key=?",
                vec![T(reservation.key.0.to_string())],
            )
            .await?
            .is_empty()
            {
                return Err(PortError::Conflict);
            }
            execute(
                &transaction,
                "INSERT INTO attachment_reservation(blob_key,principal_id,topic_id,state,reserved_at_micros,expires_at_micros,target_material_id) VALUES (?,?,?,'reserved',?,?,?)",
                vec![
                    T(reservation.key.0.to_string()),
                    T(reservation.principal_id.to_string()),
                    T(reservation.topic_id.to_string()),
                    I(reservation.reserved_at_micros),
                    I(reservation.expires_at_micros),
                    reservation
                        .target_material_id
                        .map_or(Cell::Null, |target| T(target.to_string())),
                ],
            )
            .await
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            let limit = i64::from(limit);
            let mut claimed = query(
                &transaction,
                "SELECT blob_key,principal_id,topic_id,state,reserved_at_micros,expires_at_micros,\
                        target_material_id \
                 FROM attachment_reservation WHERE state='reclaiming' \
                 ORDER BY expires_at_micros, blob_key LIMIT ?",
                vec![I(limit)],
            )
            .await?
            .iter()
            .map(reservation_row)
            .collect::<Result<Vec<_>, _>>()?;
            let remaining = limit - i64::try_from(claimed.len()).map_err(storage_error)?;
            if remaining > 0 {
                let expired = query(
                    &transaction,
                    "SELECT blob_key,principal_id,topic_id,state,reserved_at_micros,expires_at_micros,\
                            target_material_id \
                     FROM attachment_reservation WHERE state='reserved' AND expires_at_micros<=? \
                     ORDER BY expires_at_micros, blob_key LIMIT ?",
                    vec![I(now_micros), I(remaining)],
                )
                .await?
                .iter()
                .map(reservation_row)
                .collect::<Result<Vec<_>, _>>()?;
                for mut reservation in expired {
                    execute(
                        &transaction,
                        "UPDATE attachment_reservation SET state='reclaiming' \
                         WHERE blob_key=? AND state='reserved' AND expires_at_micros<=?",
                        vec![T(reservation.key.0.to_string()), I(now_micros)],
                    )
                    .await?;
                    reservation.state = ReservationState::Reclaiming;
                    claimed.push(reservation);
                }
            }
            Ok(claimed)
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn begin_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            if query(
                &transaction,
                "SELECT 1 FROM attachment_reservation WHERE blob_key=?",
                vec![T(key.0.to_string())],
            )
            .await?
            .is_empty()
            {
                return Err(PortError::Conflict);
            }
            execute(
                &transaction,
                "INSERT INTO attachment_put_unsettled(blob_key) VALUES (?) \
                 ON CONFLICT(blob_key) DO NOTHING",
                vec![T(key.0.to_string())],
            )
            .await
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn settle_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = execute(
            &transaction,
            "DELETE FROM attachment_put_unsettled WHERE blob_key=?",
            vec![T(key.0.to_string())],
        )
        .await;
        settle(transaction, outcome).await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database)?;
        let transaction = begin_immediate(&mut connection).await?;
        let outcome = async {
            if query(
                &transaction,
                "SELECT 1 FROM attachment_reservation \
                 WHERE blob_key=? AND state IN ('reclaiming','reclaimed')",
                vec![T(key.0.to_string())],
            )
            .await?
            .is_empty()
            {
                return Err(PortError::Conflict);
            }
            execute(
                &transaction,
                "UPDATE attachment_reservation SET state='reclaimed' WHERE blob_key=?",
                vec![T(key.0.to_string())],
            )
            .await
        }
        .await;
        settle(transaction, outcome).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        query(
            &super::connect(&self.database)?,
            "SELECT blob_key,principal_id,topic_id,state,reserved_at_micros,expires_at_micros,\
                    target_material_id \
             FROM attachment_reservation WHERE blob_key=?",
            vec![T(key.0.to_string())],
        )
        .await?
        .first()
        .map(reservation_row)
        .transpose()
    }
}

fn reservation_row(row: &Row) -> Result<AttachmentReservation, PortError> {
    use super::topic_store::canonical_uuid;
    Ok(AttachmentReservation {
        key: BlobKey(canonical_uuid("blob_key", &row.text(0)?)?),
        principal_id: canonical_uuid("principal_id", &row.text(1)?)?,
        topic_id: canonical_uuid("topic_id", &row.text(2)?)?,
        state: match row.text(3)?.as_str() {
            "reserved" => ReservationState::Reserved,
            "committed" => ReservationState::Committed,
            "reclaiming" => ReservationState::Reclaiming,
            "reclaimed" => ReservationState::Reclaimed,
            other => {
                return Err(storage_error(format!(
                    "unknown reservation state {other:?}"
                )))
            }
        },
        reserved_at_micros: row.integer(4)?,
        expires_at_micros: row.integer(5)?,
        target_material_id: row
            .optional_text(6)?
            .map(|raw| canonical_uuid("target_material_id", &raw))
            .transpose()?,
    })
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

#[cfg(test)]
mod ledger_head_tests {
    use super::{execute, ledger_head, query, Uuid, B, I, LEDGER_HEAD_SQL, T};

    struct Fixture {
        database: ::turso::Database,
        path: std::path::PathBuf,
    }
    impl Drop for Fixture {
        #[allow(clippy::disallowed_methods)] // test fixture removes its temporary database files
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut name = self.path.clone().into_os_string();
                name.push(suffix);
                let _ = std::fs::remove_file(name);
            }
        }
    }

    async fn migrated() -> Fixture {
        let path = std::env::temp_dir().join(format!("ideapot-ledger-head-{}.db", Uuid::new_v4()));
        let database = ::turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
            .build()
            .await
            .expect("open turso ledger-head database");
        crate::turso::migrate(&database)
            .await
            .expect("turso ledger-head migrations");
        Fixture { database, path }
    }

    async fn append(connection: &::turso::Connection, sequence_number: i64) {
        execute(
            connection,
            "INSERT INTO events(sequence_number,stream_id,stream_version,schema_version,\
             event_type,command_id,actor_kind,actor_id,payload,metadata,event_hash,prev_hash,\
             recorded_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
            vec![
                I(sequence_number),
                T(Uuid::new_v4().to_string()),
                I(1),
                I(1),
                T("HeadProbe".to_owned()),
                T(Uuid::new_v4().to_string()),
                T("Human".to_owned()),
                T("head-probe".to_owned()),
                B(vec![0]),
                T("{}".to_owned()),
                B(vec![1; 32]),
                B(vec![0; 32]),
                I(0),
            ],
        )
        .await
        .expect("insert event");
    }

    #[tokio::test]
    async fn head_of_an_empty_ledger_is_zero() {
        let fixture = migrated().await;
        let connection = crate::turso::connect(&fixture.database).expect("connect");
        assert_eq!(ledger_head(&connection).await.expect("head"), 0);
    }

    #[tokio::test]
    async fn head_is_the_highest_sequence_number() {
        let fixture = migrated().await;
        let connection = crate::turso::connect(&fixture.database).expect("connect");
        // Gaps keep the highest sequence number apart from the row count.
        for sequence_number in [2, 5, 9] {
            append(&connection, sequence_number).await;
        }
        assert_eq!(ledger_head(&connection).await.expect("head"), 9);
    }

    #[tokio::test]
    async fn head_statement_does_not_scan_the_events_table() {
        let fixture = migrated().await;
        let connection = crate::turso::connect(&fixture.database).expect("connect");
        let plan = query(&connection, &format!("EXPLAIN {LEDGER_HEAD_SQL}"), vec![])
            .await
            .expect("explain");
        // (address, opcode, jump target `p2`) of every instruction.
        let program: Vec<(i64, String, i64)> = plan
            .iter()
            .map(|row| {
                (
                    row.integer(0).expect("address"),
                    row.text(1).expect("opcode"),
                    row.integer(3).expect("p2"),
                )
            })
            .collect();
        let opcodes: Vec<&str> = program.iter().map(|(_, op, _)| op.as_str()).collect();
        assert!(
            !opcodes
                .iter()
                .any(|opcode| *opcode == "Rewind" || *opcode == "Next"),
            "the head statement scans the events table: {opcodes:?}"
        );
        // The engine's seek of the last row of the rowid key.
        assert!(
            opcodes.contains(&"Last"),
            "the head statement does not seek the last row: {opcodes:?}"
        );
        // `Last` also starts a backward traversal (`Prev`), and a plan that
        // falls through from the aggregate step into it reads every row in
        // reverse. A one-row aggregate jumps straight from `AggStep` to
        // `AggFinal`.
        let step = program
            .iter()
            .position(|(_, op, _)| op == "AggStep")
            .expect("AggStep");
        let finish = program
            .iter()
            .find(|(_, op, _)| op == "AggFinal")
            .expect("AggFinal")
            .0;
        let after_step = &program[step + 1];
        assert!(
            after_step.1 == "Goto" && after_step.2 == finish,
            "the aggregate step falls through into a traversal instead of jumping to the \
             final: {opcodes:?}"
        );
    }
}
