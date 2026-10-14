// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! PostgreSQL UNLOGGED presence adapter.

use async_trait::async_trait;
use ideapot_application::ports::{PresenceEntry, PresenceError, PresencePort, PresenceSnapshot};
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire};
use sqlx::{PgPool, Row};

pub struct PgPresence {
    pool: PgPool,
}

impl PgPresence {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn actor_kind_name(kind: ActorKindWire) -> &'static str {
    match kind {
        ActorKindWire::Human => "human",
        ActorKindWire::Agent => "agent",
        ActorKindWire::System => "system",
    }
}

fn parse_actor_kind(value: &str) -> Result<ActorKindWire, PresenceError> {
    match value {
        "human" => Ok(ActorKindWire::Human),
        "agent" => Ok(ActorKindWire::Agent),
        "system" => Ok(ActorKindWire::System),
        other => Err(PresenceError::Storage(format!(
            "unknown stored actor kind: {other}"
        ))),
    }
}

fn presence_state_name(state: PresenceStateWire) -> &'static str {
    match state {
        PresenceStateWire::Viewing => "viewing",
        PresenceStateWire::Active => "active",
        PresenceStateWire::AiGenerating => "ai_generating",
        PresenceStateWire::Away => "away",
        PresenceStateWire::StaleGone => "stale_gone",
    }
}

fn parse_presence_state(value: &str) -> Result<PresenceStateWire, PresenceError> {
    match value {
        "viewing" => Ok(PresenceStateWire::Viewing),
        "active" => Ok(PresenceStateWire::Active),
        "ai_generating" => Ok(PresenceStateWire::AiGenerating),
        "away" => Ok(PresenceStateWire::Away),
        "stale_gone" => Ok(PresenceStateWire::StaleGone),
        other => Err(PresenceError::Storage(format!(
            "unknown stored presence state: {other}"
        ))),
    }
}

fn entry_from_row(row: &sqlx::postgres::PgRow) -> Result<PresenceEntry, PresenceError> {
    let actor_kind: String = row
        .try_get("actor_kind")
        .map_err(|error| PresenceError::Storage(format!("decode actor_kind: {error}")))?;
    let state: String = row
        .try_get("presence_state")
        .map_err(|error| PresenceError::Storage(format!("decode presence_state: {error}")))?;
    Ok(PresenceEntry {
        actor: ActorWire {
            kind: parse_actor_kind(&actor_kind)?,
            id: row
                .try_get("actor_id")
                .map_err(|error| PresenceError::Storage(format!("decode actor_id: {error}")))?,
        },
        actor_name: row
            .try_get("actor_name")
            .map_err(|error| PresenceError::Storage(format!("decode actor_name: {error}")))?,
        region_id: row
            .try_get("region_id")
            .map_err(|error| PresenceError::Storage(format!("decode region_id: {error}")))?,
        reported_state: parse_presence_state(&state)?,
        last_heartbeat_at: row.try_get("last_heartbeat_at").map_err(|error| {
            PresenceError::Storage(format!("decode last_heartbeat_at: {error}"))
        })?,
    })
}

#[async_trait]
impl PresencePort for PgPresence {
    async fn upsert_heartbeat(&self, entry: PresenceEntry) -> Result<(), PresenceError> {
        sqlx::query(
            "INSERT INTO member_presence \
             (actor_id, actor_kind, actor_name, region_id, presence_state, last_heartbeat_at) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (actor_kind, actor_id) DO UPDATE SET \
             actor_name = EXCLUDED.actor_name, region_id = EXCLUDED.region_id, \
             presence_state = EXCLUDED.presence_state, \
             last_heartbeat_at = EXCLUDED.last_heartbeat_at",
        )
        .bind(&entry.actor.id)
        .bind(actor_kind_name(entry.actor.kind))
        .bind(&entry.actor_name)
        .bind(&entry.region_id)
        .bind(presence_state_name(entry.reported_state))
        .bind(entry.last_heartbeat_at)
        .execute(&self.pool)
        .await
        .map_err(|error| PresenceError::Storage(format!("upsert heartbeat: {error}")))?;
        Ok(())
    }

    async fn snapshot_current(
        &self,
        region_id: Option<&str>,
        observed_at: i64,
    ) -> Result<PresenceSnapshot, PresenceError> {
        let rows = if let Some(region_id) = region_id {
            sqlx::query(
                "SELECT actor_id, actor_kind, actor_name, region_id, presence_state, \
                 last_heartbeat_at FROM member_presence WHERE region_id = $1 \
                 ORDER BY actor_kind, actor_id",
            )
            .bind(region_id)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT actor_id, actor_kind, actor_name, region_id, presence_state, \
                 last_heartbeat_at FROM member_presence ORDER BY actor_kind, actor_id",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|error| PresenceError::Storage(format!("snapshot presence: {error}")))?;

        let entries = rows
            .iter()
            .map(entry_from_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PresenceSnapshot {
            entries,
            observed_at,
        })
    }

    async fn expire_before(&self, stale_before: i64) -> Result<usize, PresenceError> {
        let result = sqlx::query("DELETE FROM member_presence WHERE last_heartbeat_at < $1")
            .bind(stale_before)
            .execute(&self.pool)
            .await
            .map_err(|error| PresenceError::Storage(format!("expire presence: {error}")))?;
        usize::try_from(result.rows_affected())
            .map_err(|_| PresenceError::Storage("expired row count does not fit usize".to_owned()))
    }
}
