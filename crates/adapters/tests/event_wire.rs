use ideapot_adapters::event_wire::recorded_event_to_wire;
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent, Uuid,
};
use ideapot_kernel::Decimal;
use ideapot_wire::ActorKindWire;

fn recorded_comment(actor_kind: ActorKind) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: 17,
        author_id: "member-17".to_owned(),
        body: "translated".to_owned(),
        reputation_score: Decimal::new(125, 2),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });

    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(73),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: Actor {
                kind: actor_kind,
                id: "member-17".to_owned(),
            },
            recorded_at: 1_700_000_073,
            stream_id: Uuid::from_u128(73),
            payload: canonicalize(&event),
        },
        event,
    }
}

#[test]
fn recorded_domain_event_translates_without_identity_loss() {
    let recorded = recorded_comment(ActorKind::Human);
    let wire = recorded_event_to_wire(&recorded).expect("recorded event should translate");

    assert_eq!(wire.event_id, Uuid::from_u128(73));
    assert_eq!(wire.stream_id, Uuid::from_u128(73));
    assert_eq!(wire.schema_version, 1);
    assert_eq!(wire.actor.kind, ActorKindWire::Human);
    assert_eq!(wire.actor.id, "member-17");
    assert_eq!(wire.recorded_at, 1_700_000_073);
    assert_eq!(wire.kind, "CommentAdded");
    assert_eq!(wire.payload["comment_id"], 17);
    assert_eq!(wire.payload["body"], "translated");
    assert_eq!(wire.provenance_causation, None);
    assert_eq!(wire.cost, None);
    assert_eq!(wire.source_capability, None);
}

#[test]
fn every_actor_kind_maps_exhaustively() {
    let cases = [
        (ActorKind::Agent, ActorKindWire::Agent),
        (ActorKind::Human, ActorKindWire::Human),
        (ActorKind::System, ActorKindWire::System),
    ];

    for (domain_kind, expected) in cases {
        let wire = recorded_event_to_wire(&recorded_comment(domain_kind))
            .expect("recorded event should translate");
        assert_eq!(wire.actor.kind, expected);
    }
}
