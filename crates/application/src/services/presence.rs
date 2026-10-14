// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Single-node presence services.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ideapot_wire::{presence_state, PresenceWire};
use parking_lot::Mutex;

use crate::ports::{
    ClockPort, PresenceBusPort, PresenceEntry, PresenceError, PresencePort, PresenceSnapshot,
};

/// Live single-node presence bus.
///
/// The composition root supplies the transport callback (the server binds it to
/// `SseHub::publish`). Keeping the callback here preserves the inward dependency
/// direction while ensuring production traffic exercises `PresenceBusPort`.
pub struct LocalPresenceBus {
    publish: Arc<dyn Fn(PresenceWire) -> usize + Send + Sync>,
}

impl LocalPresenceBus {
    pub fn new(publish: impl Fn(PresenceWire) -> usize + Send + Sync + 'static) -> Self {
        Self {
            publish: Arc::new(publish),
        }
    }
}

impl PresenceBusPort for LocalPresenceBus {
    fn publish_presence(&self, presence: PresenceWire) -> Result<usize, PresenceError> {
        Ok((self.publish)(presence))
    }
}

/// Default single-node ephemeral presence store.
#[derive(Debug, Default)]
pub struct InMemoryPresence {
    entries: Mutex<HashMap<String, PresenceEntry>>,
}

impl InMemoryPresence {
    /// Return a fresh snapshot whose states are decayed at the injected edge time.
    pub async fn sweep(
        &self,
        clock: &dyn ClockPort,
        region_id: Option<&str>,
    ) -> Result<PresenceSnapshot, PresenceError> {
        let observed_at = clock.now_millis();
        let mut snapshot = self.snapshot_current(region_id, observed_at).await?;
        for entry in &mut snapshot.entries {
            let age_millis = observed_at.saturating_sub(entry.last_heartbeat_at).max(0);
            let age_millis = u64::try_from(age_millis).unwrap_or(u64::MAX);
            entry.reported_state = presence_state(Duration::from_millis(age_millis));
        }
        Ok(snapshot)
    }
}

#[async_trait]
impl PresencePort for InMemoryPresence {
    async fn upsert_heartbeat(&self, entry: PresenceEntry) -> Result<(), PresenceError> {
        if entry.actor.id.is_empty() || entry.actor_name.is_empty() {
            return Err(PresenceError::InvalidHeartbeat(
                "actor id and name must be non-empty".to_owned(),
            ));
        }
        self.entries.lock().insert(entry.actor.id.clone(), entry);
        Ok(())
    }

    async fn snapshot_current(
        &self,
        region_id: Option<&str>,
        observed_at: i64,
    ) -> Result<PresenceSnapshot, PresenceError> {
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
        let mut entries = self.entries.lock();
        let before = entries.len();
        entries.retain(|_, entry| entry.last_heartbeat_at >= stale_before);
        Ok(before.saturating_sub(entries.len()))
    }
}
