// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ideapot_application::ports::PresenceBusPort;
use ideapot_application::services::presence::LocalPresenceBus;
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire, PresenceWire};

#[test]
fn local_presence_bus_delegates_every_publish_to_live_transport() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let bus = LocalPresenceBus::new(move |_| {
        observed.fetch_add(1, Ordering::SeqCst);
        3
    });
    let recipients = bus
        .publish_presence(PresenceWire {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "member-1".to_owned(),
            },
            actor_name: "Ada Lovelace".to_owned(),
            state: PresenceStateWire::Active,
            region_id: Some("region-a".to_owned()),
        })
        .expect("local live transport should accept presence");

    assert_eq!(recipients, 3);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
