// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

mod support;

use ideapot_adapters::presence::PgPresence;
use ideapot_application::ports::{PresenceEntry, PresencePort};
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire};
use support::start_pg_and_migrate;

fn entry(actor_id: &str, region: &str, heartbeat: i64) -> PresenceEntry {
    PresenceEntry {
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: actor_id.to_owned(),
        },
        actor_name: "Ada Lovelace".to_owned(),
        region_id: Some(region.to_owned()),
        reported_state: PresenceStateWire::Active,
        last_heartbeat_at: heartbeat,
    }
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_presence_upserts_and_reads_current_region_snapshot() {
    let (_database, pool) = start_pg_and_migrate().await;
    let presence = PgPresence::new(pool);
    presence
        .upsert_heartbeat(entry("member-1", "region-a", 1_000))
        .await
        .expect("upsert");
    presence
        .upsert_heartbeat(entry("member-2", "region-b", 1_000))
        .await
        .expect("upsert");

    let snapshot = presence
        .snapshot_current(Some("region-a"), 1_500)
        .await
        .expect("snapshot");

    assert_eq!(snapshot.observed_at, 1_500);
    assert_eq!(snapshot.entries.len(), 1);
    assert_eq!(snapshot.entries[0].actor.id, "member-1");
    assert_eq!(snapshot.entries[0].actor_name, "Ada Lovelace");
}

#[tokio::test]
#[ignore = "requires DATABASE_URL or Docker when run explicitly"]
async fn pg_presence_expiry_removes_only_old_heartbeats() {
    let (_database, pool) = start_pg_and_migrate().await;
    let presence = PgPresence::new(pool);
    presence
        .upsert_heartbeat(entry("old", "region-a", 1_000))
        .await
        .expect("old upsert");
    presence
        .upsert_heartbeat(entry("fresh", "region-a", 2_000))
        .await
        .expect("fresh upsert");

    assert_eq!(presence.expire_before(1_500).await.expect("expire"), 1);
    let snapshot = presence
        .snapshot_current(None, 2_000)
        .await
        .expect("snapshot");
    assert_eq!(snapshot.entries.len(), 1);
    assert_eq!(snapshot.entries[0].actor.id, "fresh");
}
