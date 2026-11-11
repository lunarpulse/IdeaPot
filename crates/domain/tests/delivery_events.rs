// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Delivery events: the two goldens, the stream id and the canonical nesting.
use ideapot_domain::{
    agreement::{decision_stream_id, official_stream_id},
    artifact::generated::{generated_artifact_stream_id, GeneratedArtifactKind},
    canonicalize,
    client_relay::client_relay_stream_id,
    concept::concept_stream_id,
    delivery::*,
    execution::execution_stream_id,
    topic::{scope_objection::scope_objection_stream_id, ContentRef},
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;

pub const TOPIC: Uuid = Uuid::from_u128(1);
pub const EXPORTER: Uuid = Uuid::from_u128(11);
pub const CONFIRMER: Uuid = Uuid::from_u128(12);

pub fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

pub fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

pub const SHA: &str = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";

pub fn encode_hex<T: CanonicalEncode>(value: &T) -> String {
    canonicalize(value)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn exported() -> HandoffExported {
    HandoffExported {
        export: 1,
        topic_id: TOPIC,
        exported_by: EXPORTER,
        topic_version: 9,
        schema_version: 1,
        bundle_sha256: SHA.to_owned(),
        bundle: r(20),
        target: r(21),
        purpose: r(22),
        items: vec![
            ExportedItem::OfficialRecord {
                official_version: 2,
                official_event_id: id(100),
            },
            ExportedItem::ArtifactDraft {
                kind: GeneratedArtifactKind::Prd,
                version: 3,
                draft_event_id: id(101),
            },
            ExportedItem::Concept {
                concept: 4,
                meanings: vec![
                    ExportedMeaning {
                        meaning: 5,
                        version: 1,
                    },
                    ExportedMeaning {
                        meaning: 7,
                        version: 2,
                    },
                ],
            },
            ExportedItem::Relation {
                relation: 6,
                version: 1,
            },
        ],
        inputs: vec![
            ExportInput {
                event_id: id(100),
                content: Some(r(30)),
            },
            ExportInput {
                event_id: id(101),
                content: None,
            },
        ],
    }
}

pub fn confirmed() -> HandoffDeliveryConfirmed {
    HandoffDeliveryConfirmed {
        delivery: 1,
        export: 1,
        export_event_id: id(200),
        topic_id: TOPIC,
        bundle_sha256: SHA.to_owned(),
        confirmed_by: CONFIRMER,
        delivered_on_micros: 1_719_360_000_000_000,
        topic_version: 9,
    }
}

pub fn linked() -> HandoffRedeliveryLinked {
    HandoffRedeliveryLinked {
        topic_id: TOPIC,
        topic_version: 9,
        export: 2,
        previous_export: 1,
        previous_bundle_sha256: SHA.to_owned(),
        linked_by: EXPORTER,
    }
}

#[test]
fn the_redelivery_link_replays_its_static_canonical_golden() {
    assert_eq!(
        encode_hex(&DomainEvent::Delivery(
            DeliveryEvent::HandoffRedeliveryLinked(linked())
        )),
        include_str!("golden/delivery_handoff_redelivery_linked.canonical.hex").trim(),
        "canonical golden mismatch for delivery_handoff_redelivery_linked"
    );
}

#[test]
fn the_two_events_replay_their_static_canonical_goldens() {
    assert_eq!(
        encode_hex(&DomainEvent::Delivery(DeliveryEvent::HandoffExported(
            exported()
        ))),
        include_str!("golden/handoff_exported.canonical.hex").trim(),
        "canonical golden mismatch for handoff_exported"
    );
    assert_eq!(
        encode_hex(&DomainEvent::Delivery(
            DeliveryEvent::HandoffDeliveryConfirmed(confirmed())
        )),
        include_str!("golden/handoff_delivery_confirmed.canonical.hex").trim(),
        "canonical golden mismatch for handoff_delivery_confirmed"
    );
}

#[test]
fn the_domain_event_nests_the_delivery_event_under_its_own_key() {
    for inner in [
        DeliveryEvent::HandoffExported(exported()),
        DeliveryEvent::HandoffDeliveryConfirmed(confirmed()),
        DeliveryEvent::HandoffRedeliveryLinked(linked()),
    ] {
        let event = DomainEvent::Delivery(inner.clone());
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("Delivery", &inner);
        encoder.finish_map();
        assert_eq!(canonicalize(&event).as_bytes(), encoder.finish().as_bytes());
    }
}

#[test]
fn the_events_round_trip_through_serde_and_name_their_topic() {
    let events = [
        DeliveryEvent::HandoffExported(exported()),
        DeliveryEvent::HandoffDeliveryConfirmed(confirmed()),
        DeliveryEvent::HandoffRedeliveryLinked(linked()),
    ];
    for event in events {
        let json = serde_json::to_string(&event).expect("serializes");
        let back: DeliveryEvent = serde_json::from_str(&json).expect("deserializes");
        assert_eq!(back, event);
        assert_eq!(event.topic_id(), TOPIC);
    }
}

#[test]
fn the_delivery_stream_is_the_topics_own_and_distinct_from_every_other_namespace() {
    assert_eq!(delivery_stream_id(TOPIC), delivery_stream_id(TOPIC));
    assert_ne!(delivery_stream_id(TOPIC), delivery_stream_id(id(2)));
    let others = [
        TOPIC,
        official_stream_id(TOPIC),
        decision_stream_id(TOPIC),
        execution_stream_id(TOPIC),
        scope_objection_stream_id(TOPIC),
        client_relay_stream_id(TOPIC),
        generated_artifact_stream_id(TOPIC),
        concept_stream_id(TOPIC),
    ];
    for other in others {
        assert_ne!(delivery_stream_id(TOPIC), other);
    }
    assert!(!DELIVERY_NAMESPACE.is_nil());
}
