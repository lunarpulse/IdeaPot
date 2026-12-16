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
//! ledger. That is the safe direction: the record then only says "restrict
//! this", and a restore that applies it restricts something the ledger never
//! did, never the other way round.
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
use ideapot_domain::recovery::effects_of;

use crate::ports::{
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, IdempotencyKey, PortError,
    RecoveryRecordPort,
};

pub struct RecordingCommitPort<C: ?Sized, R: ?Sized> {
    inner: Arc<C>,
    recorder: Arc<R>,
}

impl<C: ?Sized, R: ?Sized> RecordingCommitPort<C, R> {
    pub fn new(inner: Arc<C>, recorder: Arc<R>) -> Self {
        Self { inner, recorder }
    }
}

#[async_trait]
impl<C, R> CommitPort for RecordingCommitPort<C, R>
where
    C: CommitPort + ?Sized,
    R: RecoveryRecordPort + ?Sized,
{
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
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
        if !effects.is_empty() {
            // Only the error class is surfaced: the store's detail (endpoint,
            // bucket) never reaches a user-facing path. Callers map
            // `PortError::Unavailable` to their retryable refusal.
            self.recorder
                .append(&effects)
                .await
                .map_err(|_| PortError::Unavailable("recovery record unavailable".to_owned()))?;
        }
        self.inner.commit(batch).await
    }

    fn records_restrictions(&self) -> bool {
        true
    }
}
