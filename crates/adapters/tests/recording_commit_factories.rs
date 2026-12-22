// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The two commit-hook factories of `recovery_s3` differ in where a deletion
//! request's outcome is written (8.15): `recording_commit_inline_over` (the
//! CLI's `recording_commit`) writes it before `commit` returns,
//! `recording_commit_over` (the server) from a task of its own.
//!
//! The record port here holds the append that carries only commit outcomes (the
//! effect itself is appended before the commit) until the test releases it, so the two are
//! told apart by what is pending, never by a sleep, a timeout or a clock.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{future::Future, pin::pin, sync::Arc, task::Poll};

use async_trait::async_trait;
use ideapot_adapters::recovery_s3::{recording_commit_inline_over, recording_commit_over};
use ideapot_application::{
    canonicalize,
    ports::{ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord},
    recovery::{EffectKind, RecordHead, RecoveryEffect, Segment},
    testkit::{commit_memory::MemoryCommitPort, recovery_memory::MemoryRecoveryRecord},
    Actor, ActorKind, CommitBatch, DomainEvent, EventHeader, MaterialDeletionRequested,
    RecordedDomainEvent, RecoveryRecordError, RecoveryRecordPort, Uuid,
};
use tokio::sync::Notify;

/// The memory record, except that an append of commit outcomes waits for `release`.
struct HeldOutcome {
    record: Arc<MemoryRecoveryRecord>,
    /// Signalled when the outcome append has arrived and is held.
    entered: Notify,
    /// Lets the held outcome append continue.
    release: Notify,
    /// Signalled after the outcome append reached the record.
    done: Notify,
}

impl HeldOutcome {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            record: Arc::new(MemoryRecoveryRecord::default()),
            entered: Notify::new(),
            release: Notify::new(),
            done: Notify::new(),
        })
    }

    fn kinds(&self) -> Vec<EffectKind> {
        self.record
            .appended_effects()
            .iter()
            .map(|effect| effect.kind)
            .collect()
    }
}

#[async_trait]
impl RecoveryRecordPort for HeldOutcome {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        self.record.init(installation_id).await
    }

    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        let outcome = effects.iter().all(|effect| effect.kind.is_outcome());

        if outcome {
            self.entered.notify_one();
            self.release.notified().await;
        }
        let head = self.record.append(effects).await;
        if outcome {
            self.done.notify_one();
        }
        head
    }

    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        self.record.head().await
    }

    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        self.record.read_all().await
    }
}

/// A batch that requests the deletion of `material` and the id of its event.
fn deletion_batch(material: Uuid) -> (CommitBatch, Uuid) {
    let topic = Uuid::from_u128(0x7001);
    let owner = Uuid::from_u128(0xa11ce);
    let event = DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: topic,
        material_id: material,
        material_version: 1,
        requested_by: owner,
    });
    let event_id = Uuid::from_u128(0xe1);
    let batch = CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: material,
            version: 0,
        }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
                recorded_at: 1,
                stream_id: material,
                payload: canonicalize(&event),
            },
            event,
        }],
        content_writes: vec![],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: owner,
                command_type: "Fixture".into(),
                scope_marker: material.to_string(),
                key: Uuid::from_u128(0xf1),
            },
            request_digest: [0; 32],
            result_bytes: vec![],
        },
    };
    (batch, event_id)
}

/// One poll of `future`: its output when it is ready, `None` when pending.
async fn poll_once<F: Future>(future: &mut std::pin::Pin<&mut F>) -> Option<F::Output> {
    std::future::poll_fn(|cx| {
        Poll::Ready(match future.as_mut().poll(cx) {
            Poll::Ready(output) => Some(output),
            Poll::Pending => None,
        })
    })
    .await
}

async fn initialised_record() -> Arc<HeldOutcome> {
    let record = HeldOutcome::new();
    record.init(Uuid::from_u128(0x1815)).await.unwrap();
    record
}

#[tokio::test]
async fn the_inline_factory_waits_for_the_outcome_write() {
    let record = initialised_record().await;
    let ledger = Arc::new(MemoryCommitPort::default());
    let commit = recording_commit_inline_over(ledger.clone(), record.clone())
        .await
        .unwrap();
    let (batch, cause) = deletion_batch(Uuid::from_u128(0x7101));

    let mut pending = pin!(commit.commit(batch));
    tokio::select! {
        biased;
        _ = &mut pending => panic!("the commit returned while its outcome write was held"),
        () = record.entered.notified() => {}
    }
    assert_eq!(
        record.kinds(),
        [EffectKind::MaterialDeletionRequested],
        "the outcome is not in the record while its write is held"
    );
    assert_eq!(ledger.event_count(), 1, "the ledger commit itself is done");
    assert!(
        poll_once(&mut pending).await.is_none(),
        "the inline factory's commit stays pending until the outcome write finishes"
    );

    record.release.notify_one();
    pending.await.unwrap();
    assert_eq!(
        record.kinds(),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted
        ]
    );
    let outcome = record.record.appended_effects()[1].clone();
    assert_eq!(
        (outcome.kind, outcome.cause_event_id),
        (EffectKind::RequestAccepted, cause)
    );
}

#[tokio::test]
async fn the_detached_factory_returns_while_the_outcome_write_is_held() {
    let record = initialised_record().await;
    let ledger = Arc::new(MemoryCommitPort::default());
    let commit = recording_commit_over(ledger.clone(), record.clone())
        .await
        .unwrap();
    let (batch, cause) = deletion_batch(Uuid::from_u128(0x7102));

    // The commit and its outcome step run in one task the caller waits on. The
    // answer arrives although the task is held in the outcome write: nothing
    // releases it until both the answer and the held write have been seen.
    let (receipt, ()) = tokio::join!(commit.commit(batch), record.entered.notified());
    assert!(receipt.is_ok(), "the commit succeeded");
    assert_eq!(
        record.kinds(),
        [EffectKind::MaterialDeletionRequested],
        "no outcome is in the record while its write is held"
    );

    record.release.notify_one();
    record.done.notified().await;
    assert_eq!(
        record.kinds(),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted
        ]
    );
    let outcome = record.record.appended_effects()[1].clone();
    assert_eq!(
        (outcome.kind, outcome.cause_event_id),
        (EffectKind::RequestAccepted, cause)
    );
}
