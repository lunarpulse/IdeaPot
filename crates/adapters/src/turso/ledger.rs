// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::commit::{query, storage_error, Cell, Row, I, T};
use ideapot_application::{
    checkpoint::{LedgerRowComparison, LedgerSnapshotFacts, LedgerVerified, StreamCheckpoint},
    ports::{
        realtime::{EventScope, ReplayBatch, SequencedEvent, REPLAY_PAGE_LIMIT},
        LedgerReaderPort, LedgerVerificationReadPort, LedgerVerifyError, PortError,
        StreamCheckpointRead, StreamCheckpointReadError, StreamCheckpointReadPort,
    },
    RecordedDomainEvent,
};
use ideapot_kernel::{
    canonical::CanonicalBytes,
    hashchain::{Actor, ActorKind, EventHeader},
    LedgerPosition, Uuid,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct TursoLedger {
    database: Arc<::turso::Database>,
    barrier: Arc<Mutex<()>>,
}
impl TursoLedger {
    pub fn new(commit: &super::TursoCommit) -> Self {
        Self {
            database: commit.database.clone(),
            barrier: commit.barrier.clone(),
        }
    }
}
const COLUMNS: &str = "sequence_number,stream_id,stream_version,schema_version,event_type,actor_kind,actor_id,payload,metadata,recorded_at";
// Stored ledger metadata is open JSON shared with ledger_codec; same scoped allow as there.
#[allow(clippy::disallowed_types)]
pub(super) fn decode(row: &Row) -> Result<RecordedDomainEvent, PortError> {
    let event_type = row.text(4)?;
    let metadata = serde_json::from_str(&row.text(8)?).map_err(storage_error)?;
    let event =
        crate::ledger_codec::reconstruct_event(&event_type, &metadata).map_err(storage_error)?;
    let payload = CanonicalBytes::from_storage(row.blob(7)?);
    crate::ledger_codec::verify_reconstructed_event_payload(&event_type, &event, &payload)
        .map_err(storage_error)?;
    let event_id = metadata
        .get("event_id")
        .and_then(serde_json::Value::as_str)
        .and_then(|raw| raw.parse().ok())
        .ok_or_else(|| storage_error("invalid event id"))?;
    let envelope_id = |field: &str| {
        metadata
            .get(field)
            .and_then(serde_json::Value::as_str)
            .and_then(|raw| raw.parse().ok())
            .ok_or_else(|| storage_error("invalid causation envelope id"))
    };
    let causation_id = envelope_id("causation_id")?;
    let correlation_id = envelope_id("correlation_id")?;
    let kind = match row.text(5)?.as_str() {
        "Human" => ActorKind::Human,
        "Agent" => ActorKind::Agent,
        "System" => ActorKind::System,
        _ => return Err(storage_error("invalid actor kind")),
    };
    Ok(RecordedDomainEvent {
        header: EventHeader {
            schema_version: u32::try_from(row.integer(3)?).map_err(storage_error)?,
            event_id,
            causation_id,
            correlation_id,
            actor: Actor {
                kind,
                id: row.text(6)?,
            },
            recorded_at: row.integer(9)?,
            stream_id: row.text(1)?.parse().map_err(storage_error)?,
            payload,
        },
        event,
    })
}
fn scope_clause(scope: &EventScope, params: &mut Vec<Cell>) -> String {
    match scope {
        EventScope::All => String::new(),
        EventScope::Streams(ids) => {
            params.extend(ids.iter().map(|id| T(id.to_string())));
            format!(" AND stream_id IN ({})", vec!["?"; ids.len()].join(","))
        }
    }
}
#[async_trait::async_trait]
impl LedgerReaderPort for TursoLedger {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.load_events_from(stream_id, 0).await
    }
    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        let connection = super::connect(&self.database)?;
        let rows = query(&connection, &format!("SELECT {COLUMNS} FROM events WHERE stream_id=? AND stream_version>? ORDER BY stream_version"), vec![T(stream_id.to_string()), I(i64::try_from(after_version).map_err(storage_error)?)]).await?;
        rows.iter().map(decode).collect()
    }
    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        // Every adapter writer shares this barrier. Keep it until watermark,
        // page, and stream heads are read; no later commit can leak into one
        // component of the replay snapshot. This is not a multiprocess lock.
        let _barrier = self.barrier.lock().await;
        let connection = super::connect(&self.database)?;
        let after = i64::try_from(after_cursor).map_err(storage_error)?;
        let mut watermark = query(
            &connection,
            "SELECT COALESCE(MAX(sequence_number),0) FROM events",
            vec![],
        )
        .await?[0]
            .integer(0)?;
        // Like the PG reader, an empty scope needs no event/head query.
        if matches!(scope, EventScope::Streams(ids) if ids.is_empty()) {
            return Ok(ReplayBatch {
                after_cursor,
                watermark: LedgerPosition::try_from(watermark).map_err(storage_error)?,
                events: Vec::new(),
                stream_versions_before: BTreeMap::new(),
                stream_versions_at_watermark: BTreeMap::new(),
            });
        }
        let mut params = vec![I(after), I(watermark)];
        let filter = scope_clause(scope, &mut params);
        params.push(I(REPLAY_PAGE_LIMIT as i64));
        let rows = query(&connection, &format!("SELECT {COLUMNS} FROM events WHERE sequence_number>? AND sequence_number<=?{filter} ORDER BY sequence_number LIMIT ?"), params).await?;
        if rows.len() == REPLAY_PAGE_LIMIT {
            watermark = rows.last().expect("full page").integer(0)?;
        }
        let events = rows
            .iter()
            .map(|row| {
                Ok(SequencedEvent {
                    cursor: LedgerPosition::try_from(row.integer(0)?).map_err(storage_error)?,
                    stream_version: u64::try_from(row.integer(2)?).map_err(storage_error)?,
                    recorded: decode(row)?,
                })
            })
            .collect::<Result<Vec<_>, PortError>>()?;
        let changed: BTreeSet<_> = events
            .iter()
            .map(|event| event.recorded.header.stream_id)
            .collect();
        let mut params = vec![I(after), I(watermark)];
        let filter = scope_clause(scope, &mut params);
        let heads = query(&connection, &format!("SELECT stream_id,MAX(CASE WHEN sequence_number<=? THEN stream_version ELSE 0 END),MAX(stream_version) FROM events WHERE sequence_number<=?{filter} GROUP BY stream_id"), params).await?;
        let mut before = BTreeMap::new();
        let mut at = BTreeMap::new();
        for row in heads {
            let stream = row.text(0)?.parse().map_err(storage_error)?;
            if matches!(scope, EventScope::All) && !changed.contains(&stream) {
                continue;
            }
            let prior = u64::try_from(row.integer(1)?).map_err(storage_error)?;
            if prior > 0 {
                before.insert(stream, prior);
            }
            at.insert(
                stream,
                u64::try_from(row.integer(2)?).map_err(storage_error)?,
            );
        }
        Ok(ReplayBatch {
            after_cursor,
            watermark: LedgerPosition::try_from(watermark).map_err(storage_error)?,
            events,
            stream_versions_before: before,
            stream_versions_at_watermark: at,
        })
    }
}
#[async_trait::async_trait]
impl StreamCheckpointReadPort for TursoLedger {
    async fn read_stream_tails(
        &self,
        cutoff: Option<u64>,
    ) -> Result<StreamCheckpointRead, StreamCheckpointReadError> {
        use StreamCheckpointReadError::{NotACommitBoundary, Storage};
        let cutoff = cutoff
            .map(i64::try_from)
            .transpose()
            .map_err(|_| NotACommitBoundary)?;
        // The mutex orders this read after in-process writers; the explicit
        // read transaction is what pins one snapshot across processes.
        let _barrier = self.barrier.lock().await;
        let mut connection = super::connect(&self.database).map_err(Storage)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(|e| Storage(storage_error(e)))?;
        let outcome = checkpoint_rows(&read, cutoff).await;
        read.rollback()
            .await
            .map_err(|e| Storage(storage_error(e)))?;
        let (position, rows) = outcome?;
        let mut tails = rows
            .iter()
            .map(|row| {
                // Only the canonical lowercase hyphenated spelling is a stored
                // stream id; anything else is row corruption, reported without
                // echoing the text.
                let raw = row.text(0)?;
                let id: Uuid = raw
                    .parse()
                    .ok()
                    .filter(|id: &Uuid| id.hyphenated().to_string() == raw)
                    .ok_or_else(|| storage_error("corrupt stream tail row"))?;
                crate::ledger_codec::checkpoint_stream_tail(id, row.integer(1)?, &row.blob(2)?)
            })
            .collect::<Result<Vec<_>, PortError>>()
            .map_err(Storage)?;
        tails.sort_by_key(|tail| *tail.stream_id.as_bytes());
        Ok(StreamCheckpointRead {
            position: u64::try_from(position).map_err(|_| NotACommitBoundary)?,
            tails,
        })
    }
}

#[async_trait::async_trait]
impl LedgerVerificationReadPort for TursoLedger {
    async fn verify_against_checkpoint(
        &self,
        checkpoint: &StreamCheckpoint,
    ) -> Result<LedgerVerified, LedgerVerifyError> {
        // In-process writers first; the read transaction pins one snapshot
        // for readers in other processes.
        let _barrier = self.barrier.lock().await;
        let mut connection =
            super::connect(&self.database).map_err(|_| LedgerVerifyError::Unreadable)?;
        let read = connection
            .transaction_with_behavior(::turso::transaction::TransactionBehavior::Deferred)
            .await
            .map_err(|_| LedgerVerifyError::Unreadable)?;
        let outcome = Box::pin(verify_snapshot(&read, checkpoint)).await;
        let released = read.rollback().await;
        let verified = outcome?;
        released.map_err(|_| LedgerVerifyError::Unreadable)?;
        Ok(verified)
    }
}

// Never echoes the storage error: a verification report carries no storage text.
fn unreadable(_: PortError) -> LedgerVerifyError {
    LedgerVerifyError::Unreadable
}

async fn verify_snapshot(
    connection: &::turso::Connection,
    checkpoint: &StreamCheckpoint,
) -> Result<LedgerVerified, LedgerVerifyError> {
    let cutoff = i64::try_from(checkpoint.cutoff()).map_err(|_| LedgerVerifyError::Unreadable)?;
    let observed = query(
        connection,
        "SELECT COALESCE(MAX(sequence_number),0) FROM events",
        vec![],
    )
    .await
    .map_err(unreadable)?
    .first()
    .ok_or(LedgerVerifyError::Unreadable)?
    .integer(0)
    .map_err(unreadable)?;
    let cutoff_is_boundary = if cutoff == 0 {
        true
    } else {
        let own = query(
            connection,
            "SELECT command_id FROM events WHERE sequence_number=?",
            vec![I(cutoff)],
        )
        .await
        .map_err(unreadable)?;
        let next = query(
            connection,
            "SELECT command_id FROM events WHERE sequence_number>? ORDER BY sequence_number LIMIT 1",
            vec![I(cutoff)],
        )
        .await
        .map_err(unreadable)?;
        // Same predicate as the checkpoint tail read.
        let own = own
            .first()
            .map(|row| row.text(0))
            .transpose()
            .map_err(unreadable)?;
        let next = next
            .first()
            .map(|row| row.text(0))
            .transpose()
            .map_err(unreadable)?;
        crate::ledger_codec::is_commit_boundary(own.as_deref(), next.as_deref())
    };

    let mut comparison = LedgerRowComparison::new(checkpoint);
    // Binary text order is the signed inventory's UUID byte order. The first
    // page has no lower bound: a malformed first row must be met, not skipped.
    let mut cursor: Option<(String, i64)> = None;
    let columns = format!("SELECT {COLUMNS},prev_hash,event_hash FROM events");
    let limit = crate::ledger_codec::VERIFY_PAGE_ROWS;
    let first_sql = format!("{columns} ORDER BY stream_id,sequence_number LIMIT {limit}");
    let next_sql = format!(
        "{columns} WHERE stream_id>? OR (stream_id=? AND sequence_number>?) \
         ORDER BY stream_id,sequence_number LIMIT {limit}"
    );
    loop {
        let rows = match &cursor {
            None => query(connection, &first_sql, vec![]).await,
            Some((stream, sequence)) => {
                let after = vec![T(stream.clone()), T(stream.clone()), I(*sequence)];
                query(connection, &next_sql, after).await
            }
        }
        .map_err(unreadable)?;
        for row in &rows {
            let sequence = row.integer(0).map_err(unreadable)?;
            let stream = row.text(1).map_err(unreadable)?;
            let version = row.integer(2).map_err(unreadable)?;
            // Coordinates first: a row that cannot be located is never decoded.
            let at = crate::ledger_codec::LedgerRowCoordinates::parse(sequence, &stream, version)
                .ok_or(LedgerVerifyError::Unreadable)?;
            let header = decode(row).ok().map(|recorded| recorded.header);
            // Not the declared 32-byte blob: chain evidence that cannot link,
            // reported at the row's own coordinates.
            let prev_hash = row.blob(10).unwrap_or_default();
            let stored_hash = row.blob(11).unwrap_or_default();
            comparison
                .push(&crate::ledger_codec::ledger_row_facts(
                    at,
                    header.as_ref(),
                    &prev_hash,
                    &stored_hash,
                ))
                .map_err(LedgerVerifyError::Mismatch)?;
            cursor = Some((stream, sequence));
        }
        if rows.len() < crate::ledger_codec::VERIFY_PAGE_ROWS {
            break;
        }
    }
    comparison
        .finish(LedgerSnapshotFacts {
            observed_through: u64::try_from(observed).map_err(|_| LedgerVerifyError::Unreadable)?,
            cutoff_is_boundary,
        })
        .map_err(LedgerVerifyError::Mismatch)
}

async fn checkpoint_rows(
    connection: &::turso::Connection,
    cutoff: Option<i64>,
) -> Result<(i64, Vec<Row>), StreamCheckpointReadError> {
    use StreamCheckpointReadError::{NotACommitBoundary, Storage};
    let latest = query(
        connection,
        "SELECT COALESCE(MAX(sequence_number),0) FROM events",
        vec![],
    )
    .await
    .map_err(Storage)?[0]
        .integer(0)
        .map_err(Storage)?;
    let position = cutoff.unwrap_or(latest);
    if cutoff.is_some() && position != 0 {
        if position > latest {
            return Err(NotACommitBoundary);
        }
        let own = query(
            connection,
            "SELECT command_id FROM events WHERE sequence_number=?",
            vec![I(position)],
        )
        .await
        .map_err(Storage)?;
        let next = query(
            connection,
            "SELECT command_id FROM events WHERE sequence_number>? ORDER BY sequence_number LIMIT 1",
            vec![I(position)],
        )
        .await
        .map_err(Storage)?;
        // A batch shares one command id; equal ids cannot be told apart from a
        // batch, so the position is not proven to be a boundary. The
        // successor's id is decoded only for an own row, as a missing own row
        // ends the check.
        let own = own
            .first()
            .map(|row| row.text(0))
            .transpose()
            .map_err(Storage)?;
        let next = match (&own, next.first()) {
            (Some(_), Some(next)) => Some(next.text(0).map_err(Storage)?),
            _ => None,
        };
        if !crate::ledger_codec::is_commit_boundary(own.as_deref(), next.as_deref()) {
            return Err(NotACommitBoundary);
        }
    }
    let rows = query(
        connection,
        "SELECT e.stream_id,e.stream_version,e.event_hash FROM events e \
         JOIN (SELECT stream_id,MAX(sequence_number) AS last FROM events \
               WHERE sequence_number<=? GROUP BY stream_id) m \
           ON e.sequence_number=m.last",
        vec![I(position)],
    )
    .await
    .map_err(Storage)?;
    Ok((position, rows))
}
