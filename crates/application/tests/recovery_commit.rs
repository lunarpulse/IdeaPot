// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery-record commit hook (13.18): restricting commands are recorded
//! before they commit, fail closed when the record is down, and unrelated
//! commands never depend on the record. A deletion request (8.14) also gets
//! the outcome of its commit recorded after it: accepted on success, rejected
//! on a definite refusal, nothing when the result is unknown or the future is
//! dropped.

#![allow(clippy::unwrap_used)]

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    conformance::persistence::CommitStage,
    determinism_fakes::{FakeClock, FakeId},
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_domain::recovery::{EffectKind, RecordHead, RecoveryEffect, Segment};
use parking_lot::Mutex;
use tokio::sync::Notify;

/// Wraps the memory record and notes how many ledger events existed at the
/// moment each append arrived. It can refuse an append that holds only commit
/// outcomes, and, once armed, hold the append of a deletion request open until
/// it is released.
struct Inspecting {
    record: Arc<MemoryRecoveryRecord>,
    ledger: Arc<MemoryCommitPort>,
    ledger_len_at_append: Mutex<Vec<usize>>,
    refuse_outcomes: AtomicBool,
    hold_deletion_request: AtomicBool,
    entered: Notify,
    release: Notify,
}

#[async_trait]
impl RecoveryRecordPort for Inspecting {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        self.record.init(installation_id).await
    }
    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        if self.refuse_outcomes.load(Ordering::SeqCst)
            && effects.iter().all(|effect| effect.kind.is_outcome())
        {
            return Err(RecoveryRecordError::Unavailable("down".into()));
        }
        self.ledger_len_at_append
            .lock()
            .push(self.ledger.event_count());
        if self.hold_deletion_request.load(Ordering::SeqCst)
            && effects
                .iter()
                .any(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
        {
            self.entered.notify_one();
            self.release.notified().await;
        }
        self.record.append(effects).await
    }
    async fn head(&self) -> Result<Option<RecordHead>, RecoveryRecordError> {
        self.record.head().await
    }
    async fn read_all(&self) -> Result<Vec<Segment>, RecoveryRecordError> {
        self.record.read_all().await
    }
}

struct World {
    ledger: Arc<MemoryCommitPort>,
    record: Arc<MemoryRecoveryRecord>,
    inspecting: Arc<Inspecting>,
    commit: RecordingCommitPort<MemoryCommitPort, Inspecting>,
    ids: FakeId,
    clock: FakeClock,
    owner: Principal,
    topic: Uuid,
    member: Uuid,
}

impl World {
    async fn new() -> Self {
        let ledger = Arc::new(MemoryCommitPort::default());
        let record = Arc::new(MemoryRecoveryRecord::default());
        record.init(Uuid::from_u128(0x1318)).await.unwrap();
        let inspecting = Arc::new(Inspecting {
            record: record.clone(),
            ledger: ledger.clone(),
            ledger_len_at_append: Mutex::new(Vec::new()),
            refuse_outcomes: AtomicBool::new(false),
            hold_deletion_request: AtomicBool::new(false),
            entered: Notify::new(),
            release: Notify::new(),
        });
        let commit = RecordingCommitPort::new(ledger.clone(), inspecting.clone());
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let owner = Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: Uuid::from_u128(0xa11ce).to_string(),
            },
        };
        let topic = handle_open_topic(
            &commit,
            &ids,
            &clock,
            &owner,
            OpenTopicRequest {
                command_id: Uuid::from_u128(0xc0),
                title: "Title".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        Self {
            ledger,
            record,
            inspecting,
            commit,
            ids,
            clock,
            owner,
            topic,
            member: Uuid::from_u128(0xb0b),
        }
    }

    async fn membership(
        &self,
        command: u128,
        action: MembershipAction,
    ) -> Result<MembershipResult, MembershipError> {
        handle_membership(
            &self.commit,
            self.ledger.clone(),
            &self.ids,
            &self.clock,
            &self.owner,
            MembershipRequest {
                command_id: Uuid::from_u128(command),
                topic_id: self.topic,
                member_id: self.member,
                action,
            },
        )
        .await
    }
}

#[tokio::test]
async fn removal_is_recorded_before_it_commits_with_the_committed_event_id() {
    let w = World::new().await;
    w.membership(1, MembershipAction::Admit).await.unwrap();
    let before = w.ledger.event_count();
    let removed = w.membership(2, MembershipAction::Remove).await.unwrap();

    assert_eq!(*w.inspecting.ledger_len_at_append.lock(), vec![before]);
    assert_eq!(w.ledger.event_count(), before + 1);
    let effects = w.record.appended_effects();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].kind, EffectKind::TopicMemberRemoved);
    assert_eq!(effects[0].topic_id, Some(w.topic));
    assert_eq!(effects[0].member_id, Some(w.member));
    assert_eq!(effects[0].cause_event_id, removed.event_id);
    let committed = w.ledger.events().pop().unwrap();
    assert_eq!(committed.header.event_id, effects[0].cause_event_id);
}

#[tokio::test]
async fn recorder_failure_refuses_the_command_and_changes_nothing() {
    let w = World::new().await;
    w.membership(1, MembershipAction::Admit).await.unwrap();
    let before = w.ledger.event_count();
    w.record
        .fail_next_appends(1, RecoveryRecordError::Unavailable("down".into()));

    assert_eq!(
        w.membership(2, MembershipAction::Remove).await,
        Err(MembershipError::Unavailable)
    );
    assert_eq!(w.ledger.event_count(), before);
    assert!(w.record.appended_effects().is_empty());

    // The same command succeeds once the record is back.
    w.membership(2, MembershipAction::Remove).await.unwrap();
    assert_eq!(w.ledger.event_count(), before + 1);
    assert_eq!(w.record.appended_effects().len(), 1);
}

#[tokio::test]
async fn commit_failing_after_a_confirmed_append_leaves_the_effect_without_an_event() {
    let w = World::new().await;
    w.membership(1, MembershipAction::Admit).await.unwrap();
    let before = w.ledger.event_count();
    w.ledger.fail_next_commit_at(CommitStage::TransactionCommit);

    assert_eq!(
        w.membership(2, MembershipAction::Remove).await,
        Err(MembershipError::Unavailable)
    );
    // Safe direction: restriction recorded, event absent.
    assert_eq!(w.ledger.event_count(), before);
    let effects = w.record.appended_effects();
    assert_eq!(effects.len(), 1);
    assert!(w
        .ledger
        .events()
        .iter()
        .all(|e| e.header.event_id != effects[0].cause_event_id));
}

#[tokio::test]
async fn non_restricting_commands_never_touch_the_record() {
    let w = World::new().await;
    w.record
        .fail_next_appends(10, RecoveryRecordError::Unavailable("down".into()));
    w.record.fail_head();
    let before = w.ledger.event_count();

    w.membership(
        1,
        MembershipAction::Relate {
            reason: "knows the subject".into(),
        },
    )
    .await
    .ok();
    w.membership(2, MembershipAction::Admit).await.unwrap();

    assert_eq!(w.ledger.event_count(), before + 1);
    assert!(w.inspecting.ledger_len_at_append.lock().is_empty());
    assert!(w.record.appended_effects().is_empty());
}

/// A batch that requests the deletion of `material` (a stream at version
/// `expected`) and the id of its request event.
fn deletion_batch(w: &World, material: Uuid, expected: u64, command: u128) -> (CommitBatch, Uuid) {
    let event = DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: w.topic,
        material_id: material,
        material_version: 1,
        requested_by: Uuid::from_u128(0xa11ce),
    });
    let event_id = w.ids.next_event_id();
    let batch = CommitBatch {
        topic_guard: None,
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: material,
            version: expected,
        }],
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: w.owner.actor.clone(),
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
                key: Uuid::from_u128(command),
            },
            request_digest: [0; 32],
            result_bytes: vec![],
        },
    };
    (batch, event_id)
}

fn kinds(w: &World) -> Vec<EffectKind> {
    w.record
        .appended_effects()
        .iter()
        .map(|effect| effect.kind)
        .collect()
}

#[tokio::test]
async fn a_committed_deletion_request_is_followed_by_the_receipt_of_its_commit() {
    let w = World::new().await;
    let material = Uuid::from_u128(0x7001);
    let (batch, cause) = deletion_batch(&w, material, 0, 0xf1);
    let before = w.ledger.event_count();

    w.commit.commit(batch).await.unwrap();

    assert_eq!(
        kinds(&w),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted
        ]
    );
    let effects = w.record.appended_effects();
    assert!(effects.iter().all(|effect| effect.cause_event_id == cause));
    // The effect arrives before the commit, the receipt after it.
    assert_eq!(
        *w.inspecting.ledger_len_at_append.lock(),
        vec![before, before + 1]
    );
    assert_eq!(w.ledger.event_count(), before + 1);
    // Two segments, one per append, genesis first.
    assert_eq!(w.record.segments().len(), 3);
}

/// A deletion request waiting on the record (12.38, matrix row 3) holds nothing
/// that another command, an idempotency lookup or another key's guard needs.
#[tokio::test]
async fn a_deletion_request_waiting_on_the_record_holds_nothing_other_commands_need() {
    let w = World::new().await;
    let material = Uuid::from_u128(0x7003);
    let (batch, cause) = deletion_batch(&w, material, 0, 0xf3);
    let before = w.ledger.event_count();
    w.inspecting
        .hold_deletion_request
        .store(true, Ordering::SeqCst);

    let held = w.commit.commit(batch);
    tokio::pin!(held);
    tokio::select! {
        biased;
        _ = w.inspecting.entered.notified() => {}
        result = &mut held => panic!("the held append returned: {result:?}"),
    }

    let other = IdempotencyKey {
        principal_id: Uuid::from_u128(0xa11ce),
        command_type: "Fixture".into(),
        scope_marker: "other".into(),
        key: Uuid::from_u128(0xf4),
    };
    let independent = async {
        w.membership(1, MembershipAction::Admit).await.unwrap();
        assert!(w
            .commit
            .lookup_idempotent(&other, [0; 32])
            .await
            .unwrap()
            .is_none());
        drop(w.commit.acquire_command_guard(&other).await.unwrap());
    };
    tokio::time::timeout(Duration::from_secs(5), independent)
        .await
        .expect(
            "an independent request must finish while the deletion request waits on the record",
        );

    // The held request has not committed: only the independent command did.
    assert_eq!(w.ledger.event_count(), before + 1);
    assert!(w
        .ledger
        .events()
        .iter()
        .all(|event| event.header.event_id != cause));

    w.inspecting.release.notify_one();
    held.await.unwrap();

    let effects = w.record.appended_effects();
    assert_eq!(
        effects
            .iter()
            .filter(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
            .count(),
        1
    );
    assert!(effects.iter().all(|effect| effect.cause_event_id == cause));
    assert_eq!(
        w.ledger
            .events()
            .iter()
            .filter(|event| event.header.event_id == cause)
            .count(),
        1
    );
    // The effect arrived before the request's event existed; its receipt after
    // both the independent command's event and its own.
    assert_eq!(
        *w.inspecting.ledger_len_at_append.lock(),
        vec![before, before + 2]
    );
}

#[tokio::test]
async fn a_refused_deletion_request_is_followed_by_the_receipt_of_its_refusal() {
    let w = World::new().await;
    let material = Uuid::from_u128(0x7002);
    // The stream is empty; the batch expects it at version 5.
    let (batch, cause) = deletion_batch(&w, material, 5, 0xf2);
    let before = w.ledger.event_count();

    assert_eq!(w.commit.commit(batch).await, Err(PortError::Conflict));

    assert_eq!(
        kinds(&w),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestRejected
        ]
    );
    assert!(w
        .record
        .appended_effects()
        .iter()
        .all(|effect| effect.cause_event_id == cause));
    assert_eq!(w.ledger.event_count(), before);
}

#[tokio::test]
async fn a_deletion_request_whose_commit_result_is_unknown_gets_no_receipt() {
    let w = World::new().await;
    let (batch, _) = deletion_batch(&w, Uuid::from_u128(0x7003), 0, 0xf3);
    let before = w.ledger.event_count();
    w.ledger.fail_next_commit_at(CommitStage::TransactionCommit);

    assert!(matches!(
        w.commit.commit(batch).await,
        Err(PortError::Unavailable(_))
    ));

    assert_eq!(kinds(&w), [EffectKind::MaterialDeletionRequested]);
    assert_eq!(w.ledger.event_count(), before);
}

#[tokio::test]
async fn a_cancelled_deletion_request_gets_no_receipt() {
    let w = World::new().await;
    let (batch, _) = deletion_batch(&w, Uuid::from_u128(0x7004), 0, 0xf4);
    let before = w.ledger.event_count();
    let hold = w.ledger.hold_next_commit_at(CommitStage::TransactionCommit);
    {
        let cancelled = w.commit.commit(batch);
        tokio::pin!(cancelled);
        tokio::select! {
            _ = &mut cancelled => panic!("the held commit must not return"),
            () = hold.wait_held() => {}
        }
        // The future is dropped here, inside the inner commit.
    }
    hold.release();

    assert_eq!(kinds(&w), [EffectKind::MaterialDeletionRequested]);
    assert_eq!(w.ledger.event_count(), before);
}

#[tokio::test]
async fn a_receipt_that_cannot_be_written_never_turns_a_commit_into_an_error() {
    let w = World::new().await;
    let (batch, cause) = deletion_batch(&w, Uuid::from_u128(0x7005), 0, 0xf5);
    let before = w.ledger.event_count();
    w.inspecting.refuse_outcomes.store(true, Ordering::SeqCst);

    let receipt = w.commit.commit(batch).await;

    assert!(receipt.is_ok(), "{receipt:?}");
    assert_eq!(w.ledger.event_count(), before + 1);
    assert_eq!(kinds(&w), [EffectKind::MaterialDeletionRequested]);
    assert_eq!(w.record.appended_effects()[0].cause_event_id, cause);
}

#[tokio::test]
async fn two_effects_in_one_batch_make_one_segment_in_event_order() {
    let w = World::new().await;
    let stream = Uuid::from_u128(0x5757);
    let events: Vec<RecordedDomainEvent> = [Uuid::from_u128(0xd1), Uuid::from_u128(0xd2)]
        .into_iter()
        .map(|member_id| {
            let event = DomainEvent::TopicMemberRemoved(TopicMemberRemoved {
                schema_version: 1,
                topic_id: stream,
                member_id,
            });
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: w.ids.next_event_id(),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: w.owner.actor.clone(),
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    let ids: Vec<Uuid> = events.iter().map(|e| e.header.event_id).collect();
    w.commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: 0,
            }],
            events,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: Uuid::from_u128(0xa11ce),
                    command_type: "Fixture".into(),
                    scope_marker: stream.to_string(),
                    key: Uuid::from_u128(0xf1),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .unwrap();

    let segments = w.record.segments();
    // Genesis, then exactly one segment for the batch.
    assert_eq!(segments.len(), 2);
    let causes: Vec<Uuid> = segments[1]
        .effects
        .iter()
        .map(|e| e.cause_event_id)
        .collect();
    assert_eq!(causes, ids);
}

/// An inner port whose commit reports `error`, after landing the batch in the
/// ledger or not: the result is lost, or the commit is refused.
struct Reporting {
    ledger: Arc<MemoryCommitPort>,
    land: bool,
    error: PortError,
}

#[async_trait]
impl CommitPort for Reporting {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.ledger.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.ledger
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.ledger.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        if self.land {
            self.ledger.commit(batch).await?;
        }
        Err(self.error.clone())
    }
}

/// The outcome kinds the hook writes after `error`, with the batch landed in
/// the ledger or not.
async fn outcomes_after(land: bool, error: PortError, command: u128) -> Vec<EffectKind> {
    let w = World::new().await;
    let (batch, _) = deletion_batch(&w, Uuid::from_u128(0x7100 + command), 0, command);
    let inner = Arc::new(Reporting {
        ledger: w.ledger.clone(),
        land,
        error: error.clone(),
    });
    let hook = RecordingCommitPort::new(inner, w.inspecting.clone());

    assert_eq!(hook.commit(batch).await, Err(error));

    kinds(&w)
        .into_iter()
        .filter(|kind| kind.is_outcome())
        .collect()
}

#[tokio::test]
async fn an_error_after_the_commit_landed_is_an_acceptance_not_a_refusal() {
    // The ledger holds the batch's receipt: whatever the commit reported
    // (a lost result, or a conflict with a first attempt that committed
    // late), the request was accepted.
    for (command, error) in [
        (0xe1, PortError::Unavailable("lost".into())),
        (0xe2, PortError::Conflict),
    ] {
        assert_eq!(
            outcomes_after(true, error, command).await,
            [EffectKind::RequestAccepted]
        );
    }
}

#[tokio::test]
async fn a_refusal_that_applied_nothing_is_a_rejection_for_every_refusing_class() {
    for (command, error) in [
        (0xe3, PortError::Conflict),
        (0xe4, PortError::NotFound),
        (0xe5, PortError::Denied),
    ] {
        assert_eq!(
            outcomes_after(false, error, command).await,
            [EffectKind::RequestRejected]
        );
    }
}

#[tokio::test]
async fn an_unavailable_commit_that_left_no_receipt_stays_unproven() {
    assert_eq!(
        outcomes_after(false, PortError::Unavailable("down".into()), 0xe6).await,
        Vec::<EffectKind>::new()
    );
}

#[tokio::test]
async fn detached_outcomes_are_written_by_a_task_the_caller_can_wait_for() {
    let w = World::new().await;
    let hook =
        RecordingCommitPort::new(w.ledger.clone(), w.inspecting.clone()).with_detached_outcomes();
    let (accepted, cause) = deletion_batch(&w, Uuid::from_u128(0x7200), 0, 0xd1);

    hook.commit(accepted).await.unwrap();
    hook.settled().await;

    assert_eq!(
        kinds(&w),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted
        ]
    );
    assert!(w
        .record
        .appended_effects()
        .iter()
        .all(|effect| effect.cause_event_id == cause));

    // The same rules as inline: a refusal that applied nothing is a rejection.
    let (refused, _) = deletion_batch(&w, Uuid::from_u128(0x7201), 5, 0xd2);
    assert_eq!(hook.commit(refused).await, Err(PortError::Conflict));
    hook.settled().await;
    assert_eq!(
        kinds(&w)[2..],
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestRejected
        ]
    );
}

/// An inner port that finishes its commit as a job of its own, as the Turso
/// offload does: the job completes whether or not the caller is polled again.
struct JobCommit {
    ledger: Arc<MemoryCommitPort>,
    job_done: Arc<Notify>,
}

#[async_trait]
impl CommitPort for JobCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.ledger.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
        expected_versions: &[ideapot_application::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
        self.ledger
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.ledger.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let ledger = self.ledger.clone();
        let job_done = self.job_done.clone();
        tokio::spawn(async move {
            let result = ledger.commit(batch).await;
            job_done.notify_one();
            result
        })
        .await
        .map_err(|_| PortError::Unavailable("job lost".into()))?
    }
}

#[tokio::test]
async fn a_caller_dropped_after_the_commit_job_finished_still_gets_its_outcome() {
    let w = World::new().await;
    let job_done = Arc::new(Notify::new());
    let inner = Arc::new(JobCommit {
        ledger: w.ledger.clone(),
        job_done: job_done.clone(),
    });
    let hook = RecordingCommitPort::new(inner, w.inspecting.clone()).with_detached_outcomes();
    let (batch, cause) = deletion_batch(&w, Uuid::from_u128(0x7300), 0, 0xd3);

    {
        let mut caller = std::pin::pin!(hook.commit(batch));
        tokio::select! {
            biased;
            () = job_done.notified() => {}
            _ = &mut caller => panic!("the commit returned before its job was observed"),
        }
        // The job has committed; the caller is dropped before it is polled
        // again, so before it could hand the commit to an outcome task.
    }
    hook.settled().await;

    assert_eq!(w.ledger.event_count(), 2, "the commit landed");
    assert_eq!(
        kinds(&w),
        [
            EffectKind::MaterialDeletionRequested,
            EffectKind::RequestAccepted
        ],
        "a committed deletion request is never left without its outcome"
    );
    assert!(w
        .record
        .appended_effects()
        .iter()
        .all(|effect| effect.cause_event_id == cause));
}
