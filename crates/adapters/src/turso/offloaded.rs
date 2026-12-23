// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! One pool hop per port call (ticket 12.41).
//!
//! `Offloaded<T>` wraps a Turso adapter and runs each port call as one future
//! polled on the offload runtime's bounded blocking pool: a call is one job per
//! poll, so its statements, its connection open and drop and the `BEGIN`,
//! `COMMIT` and `ROLLBACK` of its transactions all run on a pool thread, and
//! `commit::query` and `commit::execute` step in place instead of hopping again
//! (`offload::in_job`). A call that waits (a busy lock, the single-writer
//! barrier) returns Pending, gives its thread back and is polled again by a new
//! job once woken; at the in-flight bound the caller waits for a slot. A caller
//! that is dropped while its job is queued never has the call polled. A poll
//! that already runs finishes: it issues every statement up to the call's next
//! Pending (a write that started completes, it is not cut between two
//! statements), and the result is discarded. A call dropped while Pending is
//! dropped on the dropping thread, where its transaction is rolled back with
//! its connection, as when any future is dropped between two awaits.
//!
//! Trade-off: a poll holds its pool thread for the whole stretch between two
//! Pendings, so a long call (a replay, an erasure, a read over many topics)
//! occupies one of the 2-16 pool threads for that stretch, where a hop per
//! statement let other calls interleave. Only a call that waits (a lock, the
//! barrier) gives its thread back.
//!
//! Not wrapped: `CommitPort::acquire_command_guard` (it waits on a timer, which
//! the blocking runtime does not drive, and holds no statement).

use std::{future::Future, sync::Arc};

use ideapot_application::{
    checkpoint::{LedgerVerified, StreamCheckpoint},
    ports::{
        ledger::{AppendResult, LedgerWriteError, LedgerWriterPort},
        realtime::{EventScope, ReplayBatch},
        AccessReadPort, AiSessionReadPort, CommandExecutionGuard, CommitPort, ContentEraserPort,
        ContentStorePort, CopyKind, ErasedContent, GoneEvidence, LedgerReaderPort,
        LedgerVerificationReadPort, LedgerVerifyError, PortError, RetainedCopy, RetentionRecords,
        RetentionTrackerPort, StreamCheckpointRead, StreamCheckpointReadError,
        StreamCheckpointReadPort, TopicListPort, WorkbenchReadPort,
    },
    AttachmentReservation, BlobKey, CommitBatch, CommitReceipt, ContentRef, EventWithMeta,
    IdempotencyKey, MaterialAttachment, RecordedDomainEvent,
};
use ideapot_kernel::{LedgerPosition, Uuid};

use super::commit::storage_error;
use crate::offload::Offload;

/// A Turso adapter whose every port call (except the command guard) is one job
/// of the offload runtime's blocking pool; see the module documentation.
pub struct Offloaded<T>(Arc<T>);

impl<T> Offloaded<T> {
    /// Wraps `inner`; clones of the `Arc` share the one adapter.
    pub fn new(inner: Arc<T>) -> Self {
        Self(inner)
    }
}

impl<T: Send + Sync + 'static> Offloaded<T> {
    /// Polls `call(inner)` on the pool until it is ready. The outer error is
    /// the offload's own failure (no runtime, a panic in a poll).
    async fn hop<R, F, Fut>(&self, call: F) -> Result<R, PortError>
    where
        F: FnOnce(Arc<T>) -> Fut,
        Fut: Future<Output = R> + Send + 'static,
        R: Send + 'static,
    {
        let future = call(self.0.clone());
        Offload::shared()
            .map_err(storage_error)?
            .poll_blocking(future)
            .await
            .map_err(storage_error)
    }
}

#[async_trait::async_trait]
impl<T: CommitPort + 'static> CommitPort for Offloaded<T> {
    fn records_restrictions(&self) -> bool {
        self.0.records_restrictions()
    }

    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.0.acquire_command_guard(key).await
    }

    async fn acquire_dispatch_gate(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.0.acquire_dispatch_gate(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        let topic_guard = topic_guard.cloned();
        let expected_versions = expected_versions.to_vec();
        self.hop(move |inner| async move {
            inner
                .verify_snapshot(topic_guard.as_ref(), &expected_versions)
                .await
        })
        .await?
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        let key = key.clone();
        self.hop(move |inner| async move { inner.lookup_idempotent(&key, digest).await })
            .await?
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.hop(move |inner| async move { inner.commit(batch).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: ContentStorePort + 'static> ContentStorePort for Offloaded<T> {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        let reference = reference.clone();
        self.hop(move |inner| async move { inner.get(&reference).await })
            .await?
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.hop(move |inner| async move { inner.attachment(material_id, version).await })
            .await?
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        let reservation = reservation.clone();
        self.hop(move |inner| async move { inner.reserve_attachment(&reservation).await })
            .await?
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.hop(
            move |inner| async move { inner.claim_expired_reservations(now_micros, limit).await },
        )
        .await?
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        let key = *key;
        self.hop(move |inner| async move { inner.finish_reclaim(&key).await })
            .await?
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        let key = *key;
        self.hop(move |inner| async move { inner.reservation(&key).await })
            .await?
    }

    async fn begin_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let key = *key;
        self.hop(move |inner| async move { inner.begin_upload_put(&key).await })
            .await?
    }

    async fn settle_upload_put(&self, key: &BlobKey) -> Result<(), PortError> {
        let key = *key;
        self.hop(move |inner| async move { inner.settle_upload_put(&key).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: ContentEraserPort + 'static> ContentEraserPort for Offloaded<T> {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        let references = references.to_vec();
        self.hop(move |inner| async move { inner.erase(cause_event_id, &references).await })
            .await?
    }

    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        let references = references.to_vec();
        self.hop(move |inner| async move { inner.answer_receipt_bodies(&references).await })
            .await?
    }

    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        let references = references.to_vec();
        self.hop(move |inner| async move { inner.erased(&references).await })
            .await?
    }

    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.hop(move |inner| async move { inner.reserved_uploads(material_id).await })
            .await?
    }

    async fn unsettled_uploads(&self, material_id: Uuid) -> Result<Vec<BlobKey>, PortError> {
        self.hop(move |inner| async move { inner.unsettled_uploads(material_id).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: RetentionTrackerPort + 'static> RetentionTrackerPort for Offloaded<T> {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        let copy = copy.clone();
        self.hop(move |inner| async move { inner.register(&copy).await })
            .await?
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        let label = label.to_owned();
        self.hop(move |inner| async move {
            inner
                .mark_gone(request_event_id, kind, &label, at_micros, evidence)
                .await
        })
        .await?
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        self.hop(move |inner| async move { inner.attest(request_event_id, kind, at_micros).await })
            .await?
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        self.hop(move |inner| async move { inner.load(request_event_id).await })
            .await?
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        self.hop(move |inner| async move { inner.blob_store_binding().await })
            .await?
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        self.hop(move |inner| async move { inner.bind_blob_store(store_id).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: TopicListPort + 'static> TopicListPort for Offloaded<T> {
    async fn list_topics(
        &self,
        principal: Uuid,
    ) -> Result<ideapot_application::ports::topic::TopicListSnapshot, PortError> {
        self.hop(move |inner| async move { inner.list_topics(principal).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: AccessReadPort + 'static> AccessReadPort for Offloaded<T> {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAccessSnapshot>, PortError> {
        self.hop(move |inner| async move { inner.topic_access_snapshot(topic_id).await })
            .await?
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<ideapot_application::TopicAccessSnapshot>, PortError> {
        self.hop(move |inner| async move { inner.topic_access_snapshots(principal).await })
            .await?
    }

    async fn sharing_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        self.hop(move |inner| async move { inner.sharing_administrators().await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: WorkbenchReadPort + 'static> WorkbenchReadPort for Offloaded<T> {
    async fn sharing_policy_administrators(
        &self,
    ) -> Result<ideapot_application::SharingAdministrators, PortError> {
        self.hop(move |inner| async move { inner.sharing_policy_administrators().await })
            .await?
    }

    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::WorkbenchSnapshot>, PortError> {
        self.hop(move |inner| async move { inner.workbench_snapshot(topic_id).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: ideapot_application::ports::NotificationPolicyReadPort + 'static>
    ideapot_application::ports::NotificationPolicyReadPort for Offloaded<T>
{
    async fn notification_policy_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::ports::NotificationPolicySnapshot>, PortError> {
        self.hop(move |inner| async move { inner.notification_policy_snapshot(topic_id).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: AiSessionReadPort + 'static> AiSessionReadPort for Offloaded<T> {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<ideapot_application::AiSessionView>, PortError> {
        self.hop(move |inner| async move { inner.session_content(session_id).await })
            .await?
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.hop(move |inner| async move { inner.session_facts_for_topic(topic_id).await })
            .await?
    }

    async fn topic_content(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<ideapot_application::TopicAiContext>, PortError> {
        self.hop(move |inner| async move { inner.topic_content(topic_id).await })
            .await?
    }

    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<
        Option<(
            ideapot_application::DataProcessingApprovalSet,
            LedgerPosition,
        )>,
        PortError,
    > {
        let (provider, purpose) = (provider.to_owned(), purpose.to_owned());
        self.hop(move |inner| async move {
            inner
                .current_data_processing(topic_id, &provider, &purpose)
                .await
        })
        .await?
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.hop(move |inner| async move {
            inner.expert_request_recipient(session_id, request_id).await
        })
        .await?
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<ideapot_application::ParticipantExpertExchanges, PortError> {
        self.hop(
            move |inner| async move { inner.expert_exchanges_for(topic_id, participant).await },
        )
        .await?
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(ideapot_application::AiSessionState, u64)>, PortError> {
        self.hop(move |inner| async move { inner.session_facts(session_id).await })
            .await?
    }
}

#[async_trait::async_trait]
impl<T: ideapot_application::DataProcessingReadPort + 'static>
    ideapot_application::DataProcessingReadPort for Offloaded<T>
{
    async fn data_processing_keys(
        &self,
        topic_id: Uuid,
    ) -> Result<ideapot_application::DataProcessingKeys, PortError> {
        self.hop(move |inner| async move { inner.data_processing_keys(topic_id).await })
            .await?
    }

    async fn data_processing_history(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        let (provider, purpose) = (provider.to_owned(), purpose.to_owned());
        self.hop(move |inner| async move {
            inner
                .data_processing_history(topic_id, &provider, &purpose)
                .await
        })
        .await?
    }
}

#[async_trait::async_trait]
impl<T: LedgerReaderPort + 'static> LedgerReaderPort for Offloaded<T> {
    async fn load_events(&self, stream_id: Uuid) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.hop(move |inner| async move { inner.load_events(stream_id).await })
            .await?
    }

    async fn load_events_from(
        &self,
        stream_id: Uuid,
        after_version: u64,
    ) -> Result<Vec<RecordedDomainEvent>, PortError> {
        self.hop(move |inner| async move { inner.load_events_from(stream_id, after_version).await })
            .await?
    }

    async fn load_events_after_global(
        &self,
        after_cursor: LedgerPosition,
        scope: &EventScope,
    ) -> Result<ReplayBatch, PortError> {
        let scope = scope.clone();
        self.hop(
            move |inner| async move { inner.load_events_after_global(after_cursor, &scope).await },
        )
        .await?
    }
}

#[async_trait::async_trait]
impl<T: StreamCheckpointReadPort + 'static> StreamCheckpointReadPort for Offloaded<T> {
    async fn read_stream_tails(
        &self,
        cutoff: Option<u64>,
    ) -> Result<StreamCheckpointRead, StreamCheckpointReadError> {
        self.hop(move |inner| async move { inner.read_stream_tails(cutoff).await })
            .await
            .map_err(StreamCheckpointReadError::Storage)?
    }
}

#[async_trait::async_trait]
impl<T: LedgerVerificationReadPort + 'static> LedgerVerificationReadPort for Offloaded<T> {
    async fn verify_against_checkpoint(
        &self,
        checkpoint: &StreamCheckpoint,
    ) -> Result<LedgerVerified, LedgerVerifyError> {
        let checkpoint = checkpoint.clone();
        self.hop(move |inner| async move { inner.verify_against_checkpoint(&checkpoint).await })
            .await
            .map_err(|_| LedgerVerifyError::Unreadable)?
    }
}

#[async_trait::async_trait]
impl<T: LedgerWriterPort + 'static> LedgerWriterPort for Offloaded<T> {
    async fn append(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
        expected_version: u64,
        events: Vec<EventWithMeta>,
    ) -> Result<AppendResult, LedgerWriteError> {
        self.hop(move |inner| async move {
            inner
                .append(stream_id, command_id, expected_version, events)
                .await
        })
        .await
        .map_err(|error| LedgerWriteError::StorageError(error.to_string()))?
    }

    async fn lookup_idempotent(
        &self,
        stream_id: Uuid,
        command_id: Uuid,
    ) -> Result<Option<AppendResult>, LedgerWriteError> {
        self.hop(move |inner| async move { inner.lookup_idempotent(stream_id, command_id).await })
            .await
            .map_err(|error| LedgerWriteError::StorageError(error.to_string()))?
    }
}

// The tests keep their database files in the temp directory.
#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::{offload::HopCount, turso::TursoCommit};

    struct TempDatabase(std::path::PathBuf);

    impl Drop for TempDatabase {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut name = self.0.clone().into_os_string();
                name.push(suffix);
                let _ = std::fs::remove_file(name);
            }
        }
    }

    async fn migrated() -> (TempDatabase, Arc<::turso::Database>) {
        let path = std::env::temp_dir().join(format!("ideapot-offloaded-{}.db", Uuid::new_v4()));
        let guard = TempDatabase(path.clone());
        let database = ::turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
            .build()
            .await
            .expect("open the turso database");
        super::super::migrate(&database)
            .await
            .expect("migrate the database");
        (guard, Arc::new(database))
    }

    /// `load_events_after_global` runs several statements. Unwrapped, each
    /// hops to the pool; wrapped, the call is one hop, nested submissions from
    /// the pool thread included, and gives the same answer.
    #[tokio::test(flavor = "current_thread")]
    async fn a_port_call_is_one_pool_hop_however_many_statements_it_runs() {
        let (_files, database) = migrated().await;
        let ledger = TursoCommit::new(database).ledger();
        let wrapped = Offloaded::new(Arc::new(ledger.clone()));

        let count = HopCount::start();
        let direct = ledger
            .load_events_after_global(LedgerPosition(0), &EventScope::All)
            .await
            .expect("direct read");
        let direct_hops = count.hops();
        drop(count);

        let count = HopCount::start();
        let through = wrapped
            .load_events_after_global(LedgerPosition(0), &EventScope::All)
            .await
            .expect("wrapped read");
        let through_hops = count.hops();
        drop(count);

        assert!(
            direct_hops > 1,
            "the unwrapped call hops once per statement"
        );
        assert_eq!(through_hops, 1, "the wrapped call is one hop");
        assert_eq!(direct.watermark, through.watermark);
        assert_eq!(direct.events.len(), through.events.len());
    }

    /// Writers contending for the single-writer barrier through the wrapper:
    /// each call that finds the barrier taken returns Pending, frees its pool
    /// thread and is polled again once woken. The first binding wins and every
    /// caller reads it back; the binding is persisted.
    #[tokio::test(flavor = "current_thread")]
    async fn contending_write_calls_wait_for_the_barrier_and_all_finish() {
        let (_files, database) = migrated().await;
        let wrapped = Arc::new(Offloaded::new(Arc::new(TursoCommit::new(database))));
        let ids: Vec<Uuid> = (0..32).map(|_| Uuid::new_v4()).collect();
        let calls: Vec<_> = ids
            .iter()
            .map(|id| {
                let (wrapped, id) = (wrapped.clone(), *id);
                tokio::spawn(async move { wrapped.bind_blob_store(id).await })
            })
            .collect();
        let mut bound = Vec::new();
        for call in calls {
            bound.push(call.await.expect("task").expect("bind"));
        }
        let winner = bound[0];
        assert!(ids.contains(&winner));
        assert!(
            bound.iter().all(|id| *id == winner),
            "every caller reads the one binding"
        );
        assert_eq!(
            wrapped.blob_store_binding().await.expect("read"),
            Some(winner)
        );
    }

    /// Many wrapped calls at once, more than the pool has threads, all finish
    /// with the right answer (a call waiting for the barrier holds no thread).
    #[tokio::test(flavor = "current_thread")]
    async fn concurrent_port_calls_all_finish() {
        let (_files, database) = migrated().await;
        let wrapped = Arc::new(Offloaded::new(Arc::new(
            TursoCommit::new(database).ledger(),
        )));
        let calls: Vec<_> = (0..64)
            .map(|_| {
                let wrapped = wrapped.clone();
                tokio::spawn(async move {
                    wrapped
                        .load_events_after_global(LedgerPosition(0), &EventScope::All)
                        .await
                })
            })
            .collect();
        for call in calls {
            let batch = call.await.expect("task").expect("read");
            assert!(batch.events.is_empty());
            assert_eq!(batch.watermark, LedgerPosition(0));
        }
    }
}
