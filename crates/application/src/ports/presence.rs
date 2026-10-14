// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ephemeral presence storage and broadcast seams (D21/D45).
//!
//! Presence is intentionally plain wire-facing data. These contracts expose no
//! domain events and therefore cannot feed the durable ledger append path.

use async_trait::async_trait;
use ideapot_wire::{ActorWire, PresenceStateWire, PresenceWire};

/// One member's latest ephemeral heartbeat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceEntry {
    pub actor: ActorWire,
    pub actor_name: String,
    pub region_id: Option<String>,
    pub reported_state: PresenceStateWire,
    pub last_heartbeat_at: i64,
}

/// A fresh point-in-time read from the ephemeral presence store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceSnapshot {
    pub entries: Vec<PresenceEntry>,
    pub observed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceError {
    Closed,
    InvalidHeartbeat(String),
    Storage(String),
}

impl core::fmt::Display for PresenceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Closed => write!(f, "presence channel closed"),
            Self::InvalidHeartbeat(message) => write!(f, "invalid presence heartbeat: {message}"),
            Self::Storage(message) => write!(f, "presence storage error: {message}"),
        }
    }
}

impl std::error::Error for PresenceError {}

/// Ephemeral presence storage. No method accepts or returns a `DomainEvent`.
#[async_trait]
pub trait PresencePort: Send + Sync {
    async fn upsert_heartbeat(&self, entry: PresenceEntry) -> Result<(), PresenceError>;

    async fn snapshot_current(
        &self,
        region_id: Option<&str>,
        observed_at: i64,
    ) -> Result<PresenceSnapshot, PresenceError>;

    async fn expire_before(&self, stale_before: i64) -> Result<usize, PresenceError>;
}

/// Broadcast seam for live presence traffic. Implementations remain ephemeral.
pub trait PresenceBusPort: Send + Sync {
    fn publish_presence(&self, presence: PresenceWire) -> Result<usize, PresenceError>;
}
