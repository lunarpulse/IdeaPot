// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Topic-scoped commit guard semantics on the memory fake (AD-2 addendum).
use ideapot_application::testkit::{commit_memory::MemoryCommitPort, determinism_fakes::FakeId};
use ideapot_application::*;
use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};
use std::sync::Arc;

fn batch(
    ids: &FakeId,
    identity: u128,
    stream: Uuid,
    version: u64,
    topic: Option<Uuid>,
    guard: Option<TopicSnapshotGuard>,
) -> CommitBatch {
    let event = match topic {
        Some(topic_id) => {
            let event = TopicContextAdvanced {
                schema_version: 1,
                topic_id,
                material_id: Some(Uuid::from_u128(identity + 100)),
                material_version: Some(1),
                cause: None,
                advanced_by: Uuid::from_u128(1),
            };
            DomainEvent::TopicContextAdvanced(event)
        }
        None => DomainEvent::CommentAdded(CommentAdded {
            comment_id: identity as u64,
            author_id: Uuid::from_u128(1).to_string(),
            body: "guard".into(),
            reputation_score: ideapot_kernel::Decimal::new(1, 0),
            parent_id: None,
            visibility: CommentVisibility::Public,
        }),
    };
    CommitBatch {
        expected_versions: vec![ExpectedStreamVersion {
            stream_id: stream,
            version,
        }],
        topic_guard: guard,
        events: vec![RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: ids.next_event_id(),
                causation_id: Uuid::from_u128(identity),
                correlation_id: Uuid::from_u128(identity),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(1).to_string(),
                },
                recorded_at: 1,
                stream_id: stream,
                payload: canonicalize(&event),
            },
            event,
        }],
        content_writes: vec![],
        attachment_writes: vec![],
        reservation_judged_at_micros: None,
        idempotency: IdempotencyRecord {
            key: IdempotencyKey {
                principal_id: Uuid::from_u128(1),
                command_type: "TopicGuard".into(),
                scope_marker: stream.to_string(),
                key: ids.next_uuid(),
            },
            request_digest: [0; 32],
            result_bytes: vec![],
        },
    }
}

#[tokio::test]
async fn stale_topic_snapshot_conflicts_even_with_matching_versions() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(1, 1);
    let topic = Uuid::from_u128(10);
    let seed = batch(&ids, 1, Uuid::from_u128(20), 0, Some(topic), None);
    let head = store
        .commit(seed)
        .await
        .unwrap()
        .sequence_numbers
        .pop()
        .unwrap();
    // A second attributed event for the topic on a fresh stream: versions all
    // match, but the snapshot taken before the first commit is stale.
    let stale = batch(
        &ids,
        2,
        Uuid::from_u128(21),
        0,
        Some(topic),
        Some(TopicSnapshotGuard {
            topic_id: topic,
            snapshot_position: LedgerPosition(head.0 - 1),
        }),
    );
    assert_eq!(
        store.commit(stale.clone()).await,
        Err(PortError::Conflict),
        "guard must trip on committed topic history after the snapshot"
    );
    assert_eq!(store.event_count(), 1, "conflicting batch must not commit");
    assert!(store
        .lookup_idempotent(&stale.idempotency.key, [0; 32])
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn current_topic_snapshot_and_foreign_topic_commit() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(2, 1);
    let topic = Uuid::from_u128(10);
    let head = store
        .commit(batch(&ids, 1, Uuid::from_u128(20), 0, Some(topic), None))
        .await
        .unwrap()
        .sequence_numbers
        .pop()
        .unwrap();
    store
        .commit(batch(
            &ids,
            2,
            Uuid::from_u128(21),
            0,
            Some(topic),
            Some(TopicSnapshotGuard {
                topic_id: topic,
                snapshot_position: head,
            }),
        ))
        .await
        .expect("current snapshot must commit");
    store
        .commit(batch(
            &ids,
            3,
            Uuid::from_u128(22),
            0,
            Some(topic),
            Some(TopicSnapshotGuard {
                topic_id: Uuid::from_u128(99),
                snapshot_position: LedgerPosition(0),
            }),
        ))
        .await
        .expect("foreign topic guard must ignore this topic's history");
    store
        .commit(batch(&ids, 4, Uuid::from_u128(23), 0, None, None))
        .await
        .expect("unguarded batch must keep the legacy contract");
    assert_eq!(store.event_count(), 4);
}

#[tokio::test]
async fn guard_covers_events_on_the_topic_stream_itself() {
    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(3, 1);
    let topic = Uuid::from_u128(10);
    store
        .commit(batch(&ids, 1, topic, 0, Some(topic), None))
        .await
        .unwrap();
    let guarded = batch(
        &ids,
        2,
        Uuid::from_u128(30),
        0,
        Some(topic),
        Some(TopicSnapshotGuard {
            topic_id: topic,
            snapshot_position: LedgerPosition(0),
        }),
    );
    assert_eq!(
        store.commit(guarded).await,
        Err(PortError::Conflict),
        "events on the topic's own stream after the snapshot must trip the guard"
    );
}
