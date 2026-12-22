// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The deletion-outcome handoff through the Turso port offload (12.41): a
//! deletion request whose ledger commit landed always gets its outcome, however
//! early its caller is dropped. The commit runs as a job of the offload pool
//! that finishes whether or not the caller is polled again; the recording hook
//! keeps the commit and the outcome step under one task, so no drop can
//! separate them.

#![allow(
    clippy::expect_used,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

use std::sync::Arc;

use ideapot_adapters::turso::{migrate, Offloaded, TursoCommit};
use ideapot_application::{
    canonicalize,
    ports::{CommitPort, PortError, RecoveryRecordPort},
    recovery::EffectKind,
    testkit::recovery_memory::MemoryRecoveryRecord,
    Actor, ActorKind, CommitBatch, DomainEvent, EventHeader, ExpectedStreamVersion, IdempotencyKey,
    IdempotencyRecord, MaterialDeletionRequested, RecordedDomainEvent, RecordingCommitPort, Uuid,
};

fn deletion_batch(topic: Uuid, material: Uuid) -> CommitBatch {
    let event = DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: topic,
        material_id: material,
        material_version: 1,
        requested_by: Uuid::from_u128(0xa11ce),
    });
    CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: material,
            version: 0,
        }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::new_v4(),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(0xa11ce).to_string(),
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
                principal_id: Uuid::from_u128(0xa11ce),
                command_type: "Fixture".into(),
                scope_marker: material.to_string(),
                key: Uuid::new_v4(),
            },
            request_digest: [0; 32],
            result_bytes: vec![],
        },
    }
}

/// Callers dropped after every number of scheduler turns, so some are dropped
/// while the commit job is queued, some while it runs and some after it
/// finished but before the caller was polled again. Whenever the ledger holds
/// the request, the record holds its outcome.
#[tokio::test(flavor = "current_thread")]
async fn a_landed_deletion_request_always_gets_its_outcome_whenever_its_caller_is_dropped() {
    let path = std::env::temp_dir().join(format!("ideapot-handoff-{}.db", Uuid::new_v4()));
    let database = Arc::new(
        turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
            .build()
            .await
            .expect("open turso database"),
    );
    migrate(&database).await.expect("turso migrations");
    let commit = TursoCommit::new(database);
    let ledger = Arc::new(Offloaded::new(Arc::new(commit)));
    let record = Arc::new(MemoryRecoveryRecord::default());
    record.init(Uuid::from_u128(0x1241)).await.expect("init");
    let hook =
        Arc::new(RecordingCommitPort::new(ledger.clone(), record.clone()).with_detached_outcomes());

    let mut landed = 0;
    for turns in 0..40 {
        let batch = deletion_batch(Uuid::new_v4(), Uuid::new_v4());
        let (key, digest, cause) = (
            batch.idempotency.key.clone(),
            batch.idempotency.request_digest,
            batch.events[0].header.event_id,
        );
        let caller = {
            let hook = hook.clone();
            tokio::spawn(async move { hook.commit(batch).await })
        };
        for _ in 0..turns {
            tokio::task::yield_now().await;
        }
        caller.abort();
        let _ = caller.await;
        hook.settled().await;
        // The commit is a pool job that may still be running: wait for it to
        // land or never to have started, then judge.
        let mut receipt = None;
        for _ in 0..200 {
            receipt = ledger
                .lookup_idempotent(&key, digest)
                .await
                .expect("lookup");
            if receipt.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        hook.settled().await;
        let outcomes: Vec<_> = record
            .appended_effects()
            .into_iter()
            .filter(|effect| effect.cause_event_id == cause && effect.kind.is_outcome())
            .map(|effect| effect.kind)
            .collect();
        if receipt.is_some() {
            landed += 1;
            assert_eq!(
                outcomes,
                [EffectKind::RequestAccepted],
                "the request landed (dropped after {turns} turns) without its outcome"
            );
        } else {
            assert!(outcomes.is_empty(), "an outcome without a landed request");
        }
    }
    assert!(landed > 0, "no iteration let the commit land");

    for suffix in ["", "-wal", "-shm", "-log"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Writers contending for one stream through the wrapper: the commits are
/// serialised by the single-writer barrier, so exactly one batch against the
/// version they all read lands, the others are refused with `Conflict` and
/// leave no event and no receipt behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn contending_commits_on_one_stream_land_exactly_one_and_leave_no_partial_write() {
    let path = std::env::temp_dir().join(format!("ideapot-contend-{}.db", Uuid::new_v4()));
    let database = Arc::new(
        turso::Builder::new_local(path.to_str().expect("utf-8 temp path"))
            .build()
            .await
            .expect("open turso database"),
    );
    migrate(&database).await.expect("turso migrations");
    let commit = TursoCommit::new(database);
    let reader = commit.ledger();
    let wrapped = Arc::new(Offloaded::new(Arc::new(commit)));
    let (topic, material) = (Uuid::new_v4(), Uuid::new_v4());

    let batches: Vec<CommitBatch> = (0..16).map(|_| deletion_batch(topic, material)).collect();
    let keys: Vec<_> = batches
        .iter()
        .map(|batch| {
            (
                batch.idempotency.key.clone(),
                batch.idempotency.request_digest,
            )
        })
        .collect();
    let calls: Vec<_> = batches
        .into_iter()
        .map(|batch| {
            let wrapped = wrapped.clone();
            tokio::spawn(async move { wrapped.commit(batch).await })
        })
        .collect();
    let mut won = Vec::new();
    for (index, call) in calls.into_iter().enumerate() {
        match call.await.expect("task") {
            Ok(_) => won.push(index),
            Err(error) => assert_eq!(error, PortError::Conflict, "caller {index}"),
        }
    }
    assert_eq!(won.len(), 1, "exactly one batch against version 0 lands");

    let ledger = ideapot_application::ports::LedgerReaderPort::load_events_after_global(
        &reader,
        ideapot_application::LedgerPosition(0),
        &ideapot_application::ports::realtime::EventScope::All,
    )
    .await
    .expect("read the ledger");
    assert_eq!(ledger.events.len(), 1, "no event of a refused batch landed");
    for (index, (key, digest)) in keys.iter().enumerate() {
        let receipt = wrapped
            .lookup_idempotent(key, *digest)
            .await
            .expect("lookup");
        assert_eq!(receipt.is_some(), won.contains(&index), "caller {index}");
    }

    for suffix in ["", "-wal", "-shm", "-log"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
