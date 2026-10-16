// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Minimal atomic in-memory implementation of the generic commit port.

use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

use async_trait::async_trait;
use ideapot_kernel::Uuid;
use parking_lot::Mutex;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::{
    ports::{
        CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, IdempotencyKey,
        TopicCommitError,
    },
    ContentRef, RecordedDomainEvent,
};

#[derive(Default)]
struct State {
    events: Vec<(i64, RecordedDomainEvent)>,
    content: HashMap<(Uuid, u64), String>,
    idempotency: HashMap<IdempotencyKey, ([u8; 32], CommitReceipt)>,
    versions: HashMap<Uuid, u64>,
}

/// Mutex-serialized in-memory implementation used by application tests.
#[derive(Default)]
pub struct MemoryCommitPort {
    state: Mutex<State>,
    command_guards: Mutex<HashMap<IdempotencyKey, Weak<AsyncMutex<()>>>>,
}

impl CommandExecutionGuard for OwnedMutexGuard<()> {}

impl MemoryCommitPort {
    pub fn events(&self) -> Vec<RecordedDomainEvent> {
        self.state
            .lock()
            .events
            .iter()
            .map(|(_, event)| event.clone())
            .collect()
    }

    pub fn content(&self, reference: &ContentRef) -> Option<String> {
        self.state
            .lock()
            .content
            .get(&(reference.content_id, reference.version))
            .cloned()
    }

    pub fn event_count(&self) -> usize {
        self.state.lock().events.len()
    }
}

#[async_trait]
impl CommitPort for MemoryCommitPort {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, TopicCommitError> {
        let lock = {
            let mut locks = self.command_guards.lock();
            locks.retain(|_, lock| lock.strong_count() > 0);
            if let Some(lock) = locks.get(key).and_then(Weak::upgrade) {
                lock
            } else {
                let lock = Arc::new(AsyncMutex::new(()));
                locks.insert(key.clone(), Arc::downgrade(&lock));
                lock
            }
        };
        Ok(Box::new(lock.lock_owned().await))
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, TopicCommitError> {
        let state = self.state.lock();
        let Some((stored_digest, receipt)) = state.idempotency.get(key) else {
            return Ok(None);
        };
        if stored_digest != &request_digest {
            return Err(TopicCommitError::Conflict);
        }
        Ok(Some(receipt.clone()))
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, TopicCommitError> {
        let mut state = self.state.lock();
        if let Some((stored_digest, receipt)) = state.idempotency.get(&batch.idempotency.key) {
            if stored_digest != &batch.idempotency.request_digest {
                return Err(TopicCommitError::Conflict);
            }
            return Ok(receipt.clone());
        }

        for expected in &batch.expected_versions {
            if state
                .versions
                .get(&expected.stream_id)
                .copied()
                .unwrap_or_default()
                != expected.version
            {
                return Err(TopicCommitError::Conflict);
            }
        }
        if batch.events.iter().any(|event| {
            !batch
                .expected_versions
                .iter()
                .any(|expected| expected.stream_id == event.header.stream_id)
        }) {
            return Err(TopicCommitError::Conflict);
        }
        for write in &batch.content_writes {
            if state
                .content
                .contains_key(&(write.reference.content_id, write.reference.version))
            {
                return Err(TopicCommitError::Conflict);
            }
        }

        let mut sequence_numbers = Vec::with_capacity(batch.events.len());
        let mut cursor_tokens = Vec::with_capacity(batch.events.len());
        for event in batch.events {
            let sequence = state.events.len() as i64 + 1;
            let version = state.versions.entry(event.header.stream_id).or_default();
            *version += 1;
            sequence_numbers.push(sequence);
            cursor_tokens.push(format!("memory:{sequence}"));
            state.events.push((sequence, event));
        }
        for write in batch.content_writes {
            state.content.insert(
                (write.reference.content_id, write.reference.version),
                write.body,
            );
        }
        let receipt = CommitReceipt {
            result_bytes: batch.idempotency.result_bytes,
            sequence_numbers,
            cursor_tokens,
        };
        state.idempotency.insert(
            batch.idempotency.key,
            (batch.idempotency.request_digest, receipt.clone()),
        );
        Ok(receipt)
    }
}
#[async_trait]
impl crate::AccessReadPort for MemoryCommitPort {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, TopicCommitError> {
        Ok(memory_access_snapshots(&self.state.lock())
            .into_iter()
            .find(|snapshot| snapshot.facts.topic_id == topic_id))
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, TopicCommitError> {
        Ok(memory_access_snapshots(&self.state.lock())
            .into_iter()
            .filter(|snapshot| {
                crate::decide_access(
                    principal,
                    ideapot_domain::access::AccessTarget::Topic(&snapshot.facts),
                ) == ideapot_domain::access::AccessDecision::Allow
            })
            .collect())
    }
}

fn memory_access_snapshots(state: &State) -> Vec<crate::TopicAccessSnapshot> {
    let mut topics = HashMap::<Uuid, (ideapot_domain::access::TopicAccessFacts, u64)>::new();
    for (_, recorded) in &state.events {
        let topic_id = recorded.header.stream_id;
        let entry = topics.entry(topic_id).or_insert_with(|| {
            (
                ideapot_domain::access::TopicAccessFacts {
                    topic_id,
                    members: Default::default(),
                    related: Default::default(),
                    version: 0,
                },
                0,
            )
        });
        entry.1 += 1;
        crate::evolve_topic_access(&mut entry.0, &recorded.event, entry.1);
    }
    let authorization_position = state.events.last().map_or(0, |(position, _)| *position);
    let mut snapshots = topics
        .into_iter()
        .filter_map(|(topic_id, (mut facts, _))| {
            let version = state.versions.get(&topic_id).copied().unwrap_or_default();
            facts.version = version;
            (version > 0).then_some(crate::TopicAccessSnapshot {
                facts,
                authorization_position,
            })
        })
        .collect::<Vec<_>>();
    snapshots.sort_by_key(|snapshot| snapshot.facts.topic_id);
    snapshots
}
