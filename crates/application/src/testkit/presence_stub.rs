// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use parking_lot::Mutex;

use crate::ports::{PresenceEntry, PresenceError, PresencePort, PresenceSnapshot};

#[derive(Debug, Default)]
pub struct ScriptedPresence {
    entries: Mutex<HashMap<String, PresenceEntry>>,
    errors: Mutex<VecDeque<PresenceError>>,
    upsert_calls: AtomicUsize,
    snapshot_calls: AtomicUsize,
    expire_calls: AtomicUsize,
}

impl ScriptedPresence {
    pub fn push_error(&self, error: PresenceError) {
        self.errors.lock().push_back(error);
    }

    pub fn upsert_calls(&self) -> usize {
        self.upsert_calls.load(Ordering::SeqCst)
    }

    pub fn snapshot_calls(&self) -> usize {
        self.snapshot_calls.load(Ordering::SeqCst)
    }

    pub fn expire_calls(&self) -> usize {
        self.expire_calls.load(Ordering::SeqCst)
    }

    fn next_error(&self) -> Option<PresenceError> {
        self.errors.lock().pop_front()
    }
}

#[async_trait]
impl PresencePort for ScriptedPresence {
    async fn upsert_heartbeat(&self, entry: PresenceEntry) -> Result<(), PresenceError> {
        self.upsert_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.next_error() {
            return Err(error);
        }
        self.entries.lock().insert(entry.actor.id.clone(), entry);
        Ok(())
    }

    async fn snapshot_current(
        &self,
        region_id: Option<&str>,
        observed_at: i64,
    ) -> Result<PresenceSnapshot, PresenceError> {
        self.snapshot_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.next_error() {
            return Err(error);
        }
        let entries = self
            .entries
            .lock()
            .values()
            .filter(|entry| {
                region_id.is_none_or(|region| entry.region_id.as_deref() == Some(region))
            })
            .cloned()
            .collect();
        Ok(PresenceSnapshot {
            entries,
            observed_at,
        })
    }

    async fn expire_before(&self, stale_before: i64) -> Result<usize, PresenceError> {
        self.expire_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.next_error() {
            return Err(error);
        }
        let mut entries = self.entries.lock();
        let before = entries.len();
        entries.retain(|_, entry| entry.last_heartbeat_at >= stale_before);
        Ok(before.saturating_sub(entries.len()))
    }
}
