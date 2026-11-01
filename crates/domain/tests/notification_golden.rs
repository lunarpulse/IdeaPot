// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::notification::{AttentionItemKey, NotificationDelivery, NotificationEvent};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn encode_hex(event: &impl CanonicalEncode) -> String {
    let mut encoder = CanonicalEncoder::new();
    event.encode(&mut encoder);
    encoder
        .finish()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn every_notification_event_replays_a_static_canonical_golden() {
    let person = Uuid::from_u128(3);
    let cases = [
        (
            "notification_delivery_set",
            encode_hex(&NotificationEvent::NotificationDeliverySet {
                person_id: person,
                expert_requests: NotificationDelivery::DailySummary,
                changes_affecting_me: NotificationDelivery::Immediate,
            }),
            include_str!("golden/notification_delivery_set.canonical.hex"),
        ),
        (
            "attention_items_marked_read",
            encode_hex(&NotificationEvent::AttentionItemsMarkedRead {
                person_id: person,
                item_keys: vec![AttentionItemKey([1; 32]), AttentionItemKey([0xab; 32])],
            }),
            include_str!("golden/attention_items_marked_read.canonical.hex"),
        ),
    ];
    for (name, actual, expected) in cases {
        assert_eq!(
            actual,
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
}
