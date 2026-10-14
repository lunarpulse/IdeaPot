use ideapot_application::ports::PresenceEntry;
use ideapot_application::DomainEvent;
use ideapot_wire::{ActorKindWire, ActorWire, PresenceStateWire};

fn main() {
    let presence = PresenceEntry {
        actor: ActorWire {
            kind: ActorKindWire::Human,
            id: "member-1".to_owned(),
        },
        actor_name: "Ada Lovelace".to_owned(),
        region_id: Some("region-a".to_owned()),
        reported_state: PresenceStateWire::Active,
        last_heartbeat_at: 1_700_000_000_000,
    };

    // This is the forbidden mutant. It compiles only if a future change opens
    // a conversion from ephemeral presence into the durable DomainEvent union.
    let _durable: DomainEvent = presence.into();
}
