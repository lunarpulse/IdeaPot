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

#[test]
fn objection_and_correction_codecs_preserve_current_uuid_references() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        AlignmentInvalidated, ChangeCause, ChangeCauseKind, ChangeTarget, ContentRef,
        MaterialCitation, ObjectionPositionMaintained, ObjectionRaised, ObjectionResolved,
        ObjectionStatus, TopicContextAdvanced,
    };
    let id = |n: u128| Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_0000_0000 | n);
    let reference = ContentRef {
        content_id: id(7),
        version: 1,
    };
    let review_event_id = id(9);
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClaimCorrected,
        target: ChangeTarget::Claim { id: id(2) },
        event_id: review_event_id,
    };
    let events = [
        DomainEvent::ObjectionRaised(ObjectionRaised {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            claim_version: 3,
            cited_evidence: Some(MaterialCitation {
                material_id: id(4),
                version: 2,
            }),
            reason: reference.clone(),
            raised_by: id(5),
        }),
        DomainEvent::ObjectionPositionMaintained(ObjectionPositionMaintained {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            member: id(8),
            known_reason: Some(reference.clone()),
        }),
        DomainEvent::ObjectionResolved(ObjectionResolved {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            status: ObjectionStatus::Accepted,
            resolved_by: id(8),
            known_reason: None,
            review_event_id: Some(review_event_id),
        }),
        DomainEvent::ObjectionResolved(ObjectionResolved {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            status: ObjectionStatus::Unresolved,
            resolved_by: id(8),
            known_reason: Some(reference),
            review_event_id: None,
        }),
        DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
            schema_version: 1,
            topic_id: id(1),
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: id(8),
        }),
        DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
            schema_version: 1,
            alignment_id: id(11),
            topic_id: id(1),
            member: id(8),
            topic_version: 4,
            material_id: None,
            material_version: None,
            cause: Some(cause),
        }),
    ];
    for event in events {
        let mut recorded = recorded_comment(ActorKind::Human);
        recorded.header.event_id = id(20);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event.clone();
        let wire = recorded_event_to_wire(&recorded).expect("objection event wire");
        assert_eq!(wire.event_id, id(20));
        let restored = reconstruct_event(&wire.kind, &serde_json::json!({ "event": wire.payload }))
            .expect("objection event reconstruction");
        assert_eq!(restored, event);
        verify_reconstructed_event_payload(&wire.kind, &restored, &recorded.header.payload)
            .expect("hash-bound objection canonical bytes");
    }
}

#[test]
fn legacy_material_context_bytes_decode_without_a_cause() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_kernel::canonical::CanonicalBytes;
    let event = reconstruct_event(
        "TopicContextAdvanced",
        &serde_json::json!({
            "event": {
                "schema_version": 1,
                "topic_id": Uuid::from_u128(1),
                "material_id": Uuid::from_u128(2),
                "material_version": 4,
                "advanced_by": Uuid::from_u128(5)
            }
        }),
    )
    .expect("old material-only context metadata");
    let hex = include_str!("../../domain/tests/golden/topic_context_advanced.canonical.hex").trim();
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("golden hex"))
        .collect();
    verify_reconstructed_event_payload(
        "TopicContextAdvanced",
        &event,
        &CanonicalBytes::from_storage(bytes),
    )
    .expect("old canonical bytes remain unchanged");
}
