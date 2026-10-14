// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use ideapot_application::ports::{PresenceEntry, PresencePort};
use ideapot_application::services::presence::InMemoryPresence;
use ideapot_application::testkit::determinism_fakes::FakeClock;
use ideapot_application::testkit::presence_stub::ScriptedPresence;
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire};

fn entry(
    actor_id: &str,
    region_id: &str,
    state: PresenceStateWire,
    heartbeat: i64,
) -> PresenceEntry {
    PresenceEntry {
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: actor_id.to_owned(),
        },
        actor_name: actor_id.to_owned(),
        region_id: Some(region_id.to_owned()),
        reported_state: state,
        last_heartbeat_at: heartbeat,
    }
}

#[tokio::test]
async fn scripted_presence_records_calls_and_filters_snapshots() {
    let presence = ScriptedPresence::default();
    presence
        .upsert_heartbeat(entry("Ada", "region-a", PresenceStateWire::Active, 1_000))
        .await
        .expect("scripted upsert should succeed");
    presence
        .upsert_heartbeat(entry("Lin", "region-b", PresenceStateWire::Viewing, 1_000))
        .await
        .expect("scripted upsert should succeed");

    let snapshot = presence
        .snapshot_current(Some("region-a"), 1_500)
        .await
        .expect("scripted snapshot should succeed");

    assert_eq!(snapshot.entries.len(), 1);
    assert_eq!(snapshot.entries[0].actor_name, "Ada");
    assert_eq!(presence.upsert_calls(), 2);
    assert_eq!(presence.snapshot_calls(), 1);
}

#[tokio::test]
async fn in_memory_sweep_uses_shared_decay_law() {
    let presence = InMemoryPresence::default();
    presence
        .upsert_heartbeat(entry(
            "Ada",
            "region-a",
            PresenceStateWire::Active,
            1_000_000,
        ))
        .await
        .expect("in-memory upsert should succeed");
    let clock = FakeClock::new(1_121_000);

    let snapshot = presence
        .sweep(&clock, Some("region-a"))
        .await
        .expect("sweep should succeed");

    assert_eq!(snapshot.entries.len(), 1);
    assert_eq!(
        snapshot.entries[0].reported_state,
        PresenceStateWire::StaleGone
    );
}
