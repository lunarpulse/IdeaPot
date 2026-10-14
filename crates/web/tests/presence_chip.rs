// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use core::time::Duration;

use dioxus::prelude::VirtualDom;
use ideapot_web::components::presence_chip::{
    announcement_for_transition, conflict_announcement_priority, decayed_client_state,
    upsert_client_presence, AnnouncementPriority, ClientPresence, PresenceAnnouncements,
    PresenceAnnouncementsProps, PresenceChip, PresenceChipProps,
};
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire, PresenceWire};

fn presence(state: PresenceStateWire) -> PresenceWire {
    PresenceWire {
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: "member-1".to_owned(),
        },
        actor_name: "Ada Lovelace".to_owned(),
        state,
        region_id: Some("region-a".to_owned()),
    }
}

#[test]
fn silence_decay_never_upgrades_server_state_or_keeps_stale_fresh() {
    assert_eq!(
        decayed_client_state(PresenceStateWire::Active, Duration::from_secs(30), false),
        PresenceStateWire::Away
    );
    assert_eq!(
        decayed_client_state(PresenceStateWire::Away, Duration::ZERO, false),
        PresenceStateWire::Away
    );
    assert_eq!(
        decayed_client_state(PresenceStateWire::Active, Duration::ZERO, true),
        PresenceStateWire::Away
    );
    assert_eq!(
        decayed_client_state(PresenceStateWire::Viewing, Duration::from_secs(121), false,),
        PresenceStateWire::StaleGone
    );
}

#[test]
fn announcement_floor_ignores_cursor_movement() {
    assert_eq!(
        announcement_for_transition(None, PresenceStateWire::Viewing),
        Some(AnnouncementPriority::Polite)
    );
    assert_eq!(
        announcement_for_transition(Some(PresenceStateWire::Viewing), PresenceStateWire::Active,),
        None
    );
    assert_eq!(
        announcement_for_transition(Some(PresenceStateWire::Away), PresenceStateWire::StaleGone),
        Some(AnnouncementPriority::Polite)
    );
}

#[test]
fn client_presence_upsert_coalesces_movement_and_preserves_latest_heartbeat() {
    let mut entries = Vec::<ClientPresence>::new();
    assert_eq!(
        upsert_client_presence(&mut entries, presence(PresenceStateWire::Viewing), 1_000),
        Some(AnnouncementPriority::Polite)
    );
    assert_eq!(
        upsert_client_presence(&mut entries, presence(PresenceStateWire::Active), 2_000),
        None,
        "viewing-to-active movement is decorative"
    );
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].received_at_millis, 2_000);
    assert_eq!(entries[0].presence.state, PresenceStateWire::Active);
}

#[test]
fn announcement_surfaces_pin_polite_and_assertive_aria_channels() {
    assert_eq!(
        conflict_announcement_priority(),
        AnnouncementPriority::Assertive
    );
    let mut vdom = VirtualDom::new_with_props(
        PresenceAnnouncements,
        PresenceAnnouncementsProps {
            polite: "Ada joined".to_owned(),
            assertive: "Editing conflict detected".to_owned(),
        },
    );
    vdom.rebuild_in_place();
    let html = dioxus_ssr::render(&vdom);

    assert!(html.contains("aria-live=\"polite\""), "{html}");
    assert!(html.contains("aria-live=\"assertive\""), "{html}");
    assert!(html.contains("Ada joined"), "{html}");
    assert!(html.contains("Editing conflict detected"), "{html}");
}

#[test]
fn stale_chip_is_named_dashed_and_never_solid_present() {
    let mut vdom = VirtualDom::new_with_props(
        PresenceChip,
        PresenceChipProps {
            presence: presence(PresenceStateWire::Active),
            age: Duration::from_secs(121),
            stream_stale: false,
        },
    );
    vdom.rebuild_in_place();
    let html = dioxus_ssr::render(&vdom);

    assert!(html.contains("data-testid=\"presence-chip\""), "{html}");
    assert!(html.contains("data-state=\"stale_gone\""), "{html}");
    assert!(html.contains("border-dashed"), "{html}");
    assert!(html.contains("opacity-[0.35]"), "{html}");
    assert!(html.contains("Ada Lovelace"), "{html}");
    assert!(html.contains("last active"), "{html}");
    assert!(html.contains("◌"), "{html}");
}
