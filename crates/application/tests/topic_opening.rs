// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! OpenTopic handler behavior with the application testkit commit port.

#![allow(clippy::unwrap_used)]

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use ideapot_application::{
    canonicalize, decide_open_topic, handle_open_topic,
    ports::{
        ClockPort, CommitBatch, CommitPort, ContentWrite, ExpectedStreamVersion, IdPort,
        IdempotencyKey, IdempotencyRecord, PortError,
    },
    testkit::commit_memory::MemoryCommitPort,
    Actor, ActorKind, ContentRef, DomainEvent, OpenTopic, OpenTopicError, OpenTopicRequest,
    Principal, RecordedDomainEvent,
};
use ideapot_kernel::{hashchain::EventHeader, Uuid};

struct SequentialIds(AtomicU64);
impl IdPort for SequentialIds {
    fn next_event_id(&self) -> ideapot_kernel::hashchain::EventId {
        // Deterministic v7-shaped fixture id: fixed 48-bit timestamp + counter.
        Uuid::from_u128(
            0x018f_1cd1_5f65_7000_8000_0000_0000_0000
                | u128::from(self.0.fetch_add(1, Ordering::SeqCst)),
        )
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(self.0.fetch_add(1, Ordering::SeqCst) as u128 + 100)
    }
}

struct FixedClock;
impl ClockPort for FixedClock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}

fn principal(account_id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: account_id.to_string(),
        },
    }
}
fn request(command_id: Uuid, title: &str, purpose: &str) -> OpenTopicRequest {
    OpenTopicRequest {
        command_id,
        title: title.to_owned(),
        purpose: purpose.to_owned(),
    }
}

#[tokio::test]
async fn identical_command_returns_original_result_without_minting_ids_or_new_stream() {
    let commit = MemoryCommitPort::default();
    let ids = SequentialIds(AtomicU64::new(1));
    let clock = FixedClock;
    let owner = principal(Uuid::from_u128(1));
    let command_id = Uuid::from_u128(2);
    let first = handle_open_topic(
        &commit,
        &ids,
        &clock,
        &owner,
        request(command_id, "Title", "Purpose"),
    )
    .await
    .unwrap();
    let before = ids.0.load(Ordering::SeqCst);
    let second = handle_open_topic(
        &commit,
        &ids,
        &clock,
        &owner,
        request(command_id, "Title", "Purpose"),
    )
    .await
    .unwrap();
    assert_eq!(second, first);
    assert_eq!(ids.0.load(Ordering::SeqCst), before);
    assert_eq!(commit.event_count(), 1);
}

#[tokio::test]
async fn same_command_with_changed_digest_is_conflict_without_another_stream() {
    let commit = MemoryCommitPort::default();
    let ids = SequentialIds(AtomicU64::new(1));
    let clock = FixedClock;
    let owner = principal(Uuid::from_u128(1));
    let command_id = Uuid::from_u128(2);
    handle_open_topic(
        &commit,
        &ids,
        &clock,
        &owner,
        request(command_id, "Title", "Purpose"),
    )
    .await
    .unwrap();
    let before = ids.0.load(Ordering::SeqCst);
    let changed = handle_open_topic(
        &commit,
        &ids,
        &clock,
        &owner,
        request(command_id, "Changed", "Purpose"),
    )
    .await;
    assert_eq!(changed, Err(OpenTopicError::Conflict));
    assert_eq!(ids.0.load(Ordering::SeqCst), before);
    assert_eq!(commit.event_count(), 1);
}

#[tokio::test]
async fn malformed_principal_is_rejected_before_lookup_commit_or_id_generation() {
    let commit = MemoryCommitPort::default();
    let ids = SequentialIds(AtomicU64::new(1));
    let clock = FixedClock;
    let unauthenticated = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: "not-an-account-uuid".to_owned(),
        },
    };
    let result = handle_open_topic(
        &commit,
        &ids,
        &clock,
        &unauthenticated,
        request(Uuid::from_u128(2), "Title", "Purpose"),
    )
    .await;
    assert_eq!(result, Err(OpenTopicError::Unauthenticated));
    assert_eq!(ids.0.load(Ordering::SeqCst), 1);
    assert!(commit.events().is_empty());
}

#[tokio::test]
async fn version_mismatch_rejects_multi_stream_batch_without_partial_commit() {
    let commit = MemoryCommitPort::default();
    let owner_id = Uuid::from_u128(9);
    let principal = principal(owner_id);
    let first_stream = Uuid::from_u128(10);
    let second_stream = Uuid::from_u128(11);
    let title = ContentRef {
        content_id: Uuid::from_u128(21),
        version: 1,
    };
    let purpose = ContentRef {
        content_id: Uuid::from_u128(22),
        version: 1,
    };
    let events = [first_stream, second_stream]
        .into_iter()
        .enumerate()
        .map(|(index, stream_id)| {
            let event = DomainEvent::TopicOpened(decide_open_topic(OpenTopic {
                topic_id: stream_id,
                owner_id,
                title: title.clone(),
                purpose: purpose.clone(),
            }));
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(index as u128 + 1),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: principal.actor.clone(),
                    recorded_at: 1,
                    stream_id,
                    payload: canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    let error = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: first_stream,
                    version: 0,
                },
                ExpectedStreamVersion {
                    stream_id: second_stream,
                    version: 1,
                },
            ],
            events,
            content_writes: vec![
                ContentWrite {
                    reference: title.clone(),
                    body: "title".to_owned(),
                },
                ContentWrite {
                    reference: purpose.clone(),
                    body: "purpose".to_owned(),
                },
            ],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner_id,
                    command_type: "MultiStreamTest".to_owned(),
                    scope_marker: "test".to_owned(),
                    key: Uuid::from_u128(12),
                },
                request_digest: [1; 32],
                result_bytes: vec![1],
            },
        })
        .await;
    assert_eq!(error, Err(PortError::Conflict));
    assert!(commit.events().is_empty());
    assert!(commit.content(&title).is_none());
    assert!(commit.content(&purpose).is_none());
}

#[tokio::test]
async fn concurrent_double_submit_commits_one_topic_and_returns_one_result() {
    let commit = Arc::new(MemoryCommitPort::default());
    let ids = Arc::new(SequentialIds(AtomicU64::new(1)));
    let clock = FixedClock;
    let owner = principal(Uuid::from_u128(1));
    let command = request(Uuid::from_u128(77), "Title", "Purpose");
    let (left, right) = tokio::join!(
        handle_open_topic(&*commit, &*ids, &clock, &owner, command.clone()),
        handle_open_topic(&*commit, &*ids, &clock, &owner, command),
    );
    let left = left.unwrap();
    let right = right.unwrap();
    assert_eq!(left, right);
    assert_eq!(commit.event_count(), 1);
}
