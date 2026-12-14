// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery-record commit hook (13.18): restricting commands are recorded
//! before they commit, fail closed when the record is down, and unrelated
//! commands never depend on the record.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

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

/// Wraps the memory record and notes how many ledger events existed at the
/// moment each append arrived.
struct Inspecting {
    record: Arc<MemoryRecoveryRecord>,
    ledger: Arc<MemoryCommitPort>,
    ledger_len_at_append: Mutex<Vec<usize>>,
}

#[async_trait]
impl RecoveryRecordPort for Inspecting {
    async fn init(&self, installation_id: Uuid) -> Result<RecordHead, RecoveryRecordError> {
        self.record.init(installation_id).await
    }
    async fn append(&self, effects: &[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError> {
        self.ledger_len_at_append
            .lock()
            .push(self.ledger.event_count());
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
