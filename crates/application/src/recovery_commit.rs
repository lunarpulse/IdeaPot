// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery-record commit hook (13.18).
//!
//! [`RecordingCommitPort`] decorates a [`CommitPort`]. Before a batch that
//! contains restricting events reaches the inner commit, the effects of those
//! events are appended to the recovery record and the append must be confirmed
//! (verified read-back) first. If the append fails, the inner commit is never
//! called, so the restriction is not applied: the command fails closed and the
//! person is told nothing was changed.
//!
//! # Ordering and its safe direction
//!
//! The record is written BEFORE the commit. A crash or a failed commit after a
//! confirmed append leaves an effect in the record with no event in the
//! ledger. For a restriction that only narrows access that is the safe
//! direction: the record then only says "restrict this", and a restore that
//! applies it restricts something the ledger never did, never the other way
//! round.
//!
//! # Deletion requests: the outcome is a second fact
//!
//! A deletion request is the one effect a restore makes irreversible (it
//! erases the stored text and file bytes), so for it "the effect is in the
//! record" is not "the request was accepted". After the inner commit returns,
//! a batch that carries a deletion effect appends one content-free outcome per
//! deletion effect, in this order: effect → inner commit → outcome.
//!
//! | The inner commit | Outcome appended |
//! |---|---|
//! | `Ok` | `RequestAccepted` |
//! | an error, and the ledger holds the batch's idempotency receipt | `RequestAccepted` (the commit landed although its result was lost or refused) |
//! | `Conflict`, `NotFound`, `Denied`, and the ledger holds no receipt | `RequestRejected` (nothing was applied) |
//! | any other error, or the receipt lookup itself fails (the result is unknown) | none |
//!
//! After an error the hook asks the inner port for the batch's idempotency
//! receipt, which the ledger writes in the same transaction as the events: a
//! receipt is the ledger's own proof that the request was accepted, so an
//! error never turns into a refusal for a commit that landed (a retry that
//! conflicts with a cancelled first attempt that committed late). Only the
//! presence of the receipt proves anything: its absence proves a refusal only
//! after an error that says nothing was applied.
//!
//! No outcome is written either when the inline hook's future is dropped
//! before the commit returned (a cancelled command) or when the outcome append
//! itself fails: the request stays UNPROVEN. A restore neither erases nor opens on an
//! unproven request; `recovery-resolve` settles it from the live ledger. The
//! commit's own result is returned unchanged: a failed outcome append never
//! turns an accepted commit into an error. Only batches that carry a deletion
//! effect write outcomes; the other kinds only restrict and keep the
//! over-restricting direction above.
//!
//! # Where the outcome is written
//!
//! By default the outcome is appended before `commit` returns, which a short
//! lived process (a CLI command) and every test rely on. A long running
//! server uses [`RecordingCommitPort::with_detached_outcomes`]: the outcome
//! step (the receipt lookup after an error and the append) runs as a task of
//! its own after the inner commit, so the answer, and the stored text's
//! removal that follows a deletion request, are not held back by the record
//! store's round trips between the ledger commit and the answer. A task lost
//! with the process leaves the request unproven, like a failed append.
//! [`RecordingCommitPort::settled`] waits for the outcome tasks started so
//! far.
//!
//! In that mode a deletion batch's inner commit and its outcome step run in
//! ONE task that the caller only waits on (the append of the effect before it
//! stays with the caller). A caller dropped once the append is confirmed can
//! therefore never separate a started commit from its outcome: the task
//! finishes the commit, hands the result to the caller if it still waits, and
//! writes the outcome. This matters for an inner port that finishes its commit
//! off the caller's thread (the Turso offload runs a call as a pool job that
//! completes whether or not the caller is polled again): were the commit
//! awaited by the caller and the outcome task spawned afterwards, a caller
//! dropped between the two would leave a committed request with an
//! idempotency receipt, which a retry returns without re-entering the hook,
//! and no outcome ever. Cancelling the caller before the append is confirmed
//! still stops the command; after it, a deletion commit runs to its end.
//!
//! # Retries
//!
//! A command retried with the same idempotency key after such a failure runs
//! the whole decision again and may append the same effects a second time.
//! Duplicates are allowed: replay dedupes on the cause event id, and applying
//! a restriction twice is idempotent. Batches without restricting events
//! never touch the record, so it being down does not block them.

use std::sync::Arc;

use async_trait::async_trait;
use ideapot_domain::recovery::{effects_of, EffectKind, RecoveryEffect};
use parking_lot::Mutex;
use tokio::task::JoinHandle;

use crate::ports::{
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, IdempotencyKey, PortError,
    RecoveryRecordPort,
};

pub struct RecordingCommitPort<C: ?Sized, R: ?Sized> {
    inner: Arc<C>,
    recorder: Arc<R>,
    detached: bool,
    pending: Mutex<Vec<JoinHandle<()>>>,
}

impl<C: ?Sized, R: ?Sized> RecordingCommitPort<C, R> {
    pub fn new(inner: Arc<C>, recorder: Arc<R>) -> Self {
        Self {
            inner,
            recorder,
            detached: false,
            pending: Mutex::new(Vec::new()),
        }
    }

    /// Writes deletion outcomes from a task of their own (needs a Tokio
    /// runtime when a deletion request commits); see the module docs.
    #[must_use]
    pub fn with_detached_outcomes(mut self) -> Self {
        self.detached = true;
        self
    }

    /// Waits for every outcome task started so far.
    pub async fn settled(&self) {
        let handles = std::mem::take(&mut *self.pending.lock());
        for handle in handles {
            let _ = handle.await;
        }
    }
}

/// What an inner commit error settles: `Some(true)` when the ledger holds the
/// batch's idempotency receipt (the commit landed), `Some(false)` when it holds
/// none and the error says nothing was applied, `None` otherwise.
async fn refused_or_landed<C: CommitPort + ?Sized>(
    inner: &C,
    error: &PortError,
    key: &IdempotencyKey,
    request_digest: [u8; 32],
) -> Option<bool> {
    match inner.lookup_idempotent(key, request_digest).await {
        Ok(Some(_)) => Some(true),
        Ok(None) => matches!(
            error,
            PortError::Conflict | PortError::NotFound | PortError::Denied
        )
        .then_some(false),
        Err(_) => None,
    }
}

/// The batch a deletion outcome is written for.
struct Settling {
    key: IdempotencyKey,
    request_digest: [u8; 32],
    intents: Vec<RecoveryEffect>,
}

/// Appends the outcome of one commit (see the module docs). Never fails: a
/// failed append leaves the request unproven and only logs counts.
async fn record_outcome<C, R>(
    inner: &C,
    recorder: &R,
    committed: Result<(), PortError>,
    settling: Settling,
) where
    C: CommitPort + ?Sized,
    R: RecoveryRecordPort + ?Sized,
{
    let accepted = match &committed {
        Ok(()) => Some(true),
        Err(error) => refused_or_landed(inner, error, &settling.key, settling.request_digest).await,
    };
    let outcomes: Vec<RecoveryEffect> = match accepted {
        Some(true) => settling
            .intents
            .iter()
            .map(RecoveryEffect::accepted_for)
            .collect(),
        Some(false) => settling
            .intents
            .iter()
            .map(RecoveryEffect::rejected_for)
            .collect(),
        // The outcome is unknown: the request stays unproven.
        None => Vec::new(),
    };
    if !outcomes.is_empty() && recorder.append(&outcomes).await.is_err() {
        tracing::warn!(
            deletion_requests = settling.intents.len(),
            "recovery record outcome not written; the request stays unproven"
        );
    }
}

#[async_trait]
impl<C, R> CommitPort for RecordingCommitPort<C, R>
where
    C: CommitPort + ?Sized + 'static,
    R: RecoveryRecordPort + ?Sized + 'static,
{
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }

    async fn acquire_dispatch_gate(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_dispatch_gate(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&crate::TopicSnapshotGuard>,
        expected_versions: &[crate::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, crate::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let effects = effects_of(&batch.events);
        let intents: Vec<RecoveryEffect> = effects
            .iter()
            .filter(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
            .cloned()
            .collect();
        let settling = (!intents.is_empty()).then(|| Settling {
            key: batch.idempotency.key.clone(),
            request_digest: batch.idempotency.request_digest,
            intents,
        });
        if !effects.is_empty() {
            // Only the error class is surfaced: the store's detail (endpoint,
            // bucket) never reaches a user-facing path. Callers map
            // `PortError::Unavailable` to their retryable refusal.
            self.recorder
                .append(&effects)
                .await
                .map_err(|_| PortError::Unavailable("recovery record unavailable".to_owned()))?;
        }
        let Some(settling) = settling else {
            return self.inner.commit(batch).await;
        };
        if self.detached {
            let inner = Arc::clone(&self.inner);
            let recorder = Arc::clone(&self.recorder);
            let (answer, answered) = tokio::sync::oneshot::channel();
            let task = tokio::spawn(async move {
                let result = inner.commit(batch).await;
                let committed = result.as_ref().map(|_| ()).map_err(Clone::clone);
                // The caller may be gone; the outcome is written regardless.
                let _ = answer.send(result);
                record_outcome(&*inner, &*recorder, committed, settling).await;
            });
            {
                let mut pending = self.pending.lock();
                pending.retain(|handle| !handle.is_finished());
                pending.push(task);
            }
            return answered.await.unwrap_or_else(|_| {
                Err(PortError::Unavailable(
                    "deletion commit task did not finish".to_owned(),
                ))
            });
        }
        let result = self.inner.commit(batch).await;
        let committed = result.as_ref().map(|_| ()).map_err(Clone::clone);
        record_outcome(&*self.inner, &*self.recorder, committed, settling).await;
        result
    }

    fn records_restrictions(&self) -> bool {
        true
    }
}
