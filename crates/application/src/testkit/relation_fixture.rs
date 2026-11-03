// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Fixture relation of a topic member, committed directly to the in-memory
//! ledger for access tests.

use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    Uuid,
};

use super::commit_memory::MemoryCommitPort;
use crate::{
    canonicalize, CommitBatch, CommitPort, ContentRef, ContentWrite, DomainEvent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, RecordedDomainEvent,
    TopicMemberRelated, WorkbenchReadPort,
};

/// Relates `member` to `topic` with a fixture batch recorded by `owner`.
pub async fn relate_member(store: &MemoryCommitPort, owner: Uuid, topic: Uuid, member: Uuid) {
    let version = store
        .workbench_snapshot(topic)
        .await
        .expect("snapshot")
        .expect("topic")
        .access
        .facts
        .version;
    let reference = ContentRef {
        content_id: Uuid::now_v7(),
        version: 1,
    };
    let event = DomainEvent::TopicMemberRelated(TopicMemberRelated {
        schema_version: 1,
        topic_id: topic,
        member_id: member,
        reason: reference.clone(),
    });
    store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: topic,
                version,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: Uuid::from_u128(9000 + u128::from(version)),
                    causation_id: Uuid::from_u128(0xdead),
                    correlation_id: Uuid::from_u128(0xdead),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: owner.to_string(),
                    },
                    recorded_at: 1_700_000_000_000,
                    stream_id: topic,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![ContentWrite {
                reference,
                body: "Decision participant".into(),
            }],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: owner,
                    command_type: "FixtureRelation".into(),
                    scope_marker: topic.to_string(),
                    key: Uuid::now_v7(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("relate fixture member");
}
