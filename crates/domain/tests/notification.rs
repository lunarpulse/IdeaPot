// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::collections::BTreeSet;

use ideapot_domain::notification::{
    decide_mark_read, decide_set_delivery, effective_delivery, importance,
    notification_preferences_stream_id, AttentionCategory, AttentionItemKey, Importance,
    NotificationDelivery, NotificationEvent, NotificationPreferences,
};
use ideapot_domain::sharing_policy::{topic_policy_stream_id, workspace_policy_stream_id};
use ideapot_kernel::Uuid;

const PERSON: Uuid = Uuid::from_u128(3);

fn key(byte: u8) -> AttentionItemKey {
    AttentionItemKey([byte; 32])
}

#[test]
fn importance_is_high_exactly_for_dissent_and_premises() {
    assert_eq!(
        importance(AttentionCategory::ExpertRequests),
        Importance::Normal
    );
    assert_eq!(
        importance(AttentionCategory::ChangesAffectingMe),
        Importance::Normal
    );
    assert_eq!(
        importance(AttentionCategory::DissentAndPremises),
        Importance::High
    );
}

#[test]
fn defaults_are_immediate_and_dissent_is_always_immediate() {
    let defaults = NotificationPreferences::default();
    assert!(defaults.read.is_empty());
    let daily = NotificationPreferences {
        expert_requests: NotificationDelivery::DailySummary,
        changes_affecting_me: NotificationDelivery::DailySummary,
        read: BTreeSet::new(),
    };
    for (prefs, expert, changes) in [
        (
            &defaults,
            NotificationDelivery::Immediate,
            NotificationDelivery::Immediate,
        ),
        (
            &daily,
            NotificationDelivery::DailySummary,
            NotificationDelivery::DailySummary,
        ),
    ] {
        assert_eq!(
            effective_delivery(prefs, AttentionCategory::ExpertRequests),
            expert
        );
        assert_eq!(
            effective_delivery(prefs, AttentionCategory::ChangesAffectingMe),
            changes
        );
        assert_eq!(
            effective_delivery(prefs, AttentionCategory::DissentAndPremises),
            NotificationDelivery::Immediate
        );
    }
}

#[test]
fn set_delivery_decides_nothing_for_the_same_values() {
    let prefs = NotificationPreferences::default();
    assert_eq!(
        decide_set_delivery(
            &prefs,
            PERSON,
            NotificationDelivery::Immediate,
            NotificationDelivery::Immediate
        ),
        None
    );
    let event = decide_set_delivery(
        &prefs,
        PERSON,
        NotificationDelivery::DailySummary,
        NotificationDelivery::Immediate,
    );
    assert_eq!(
        event,
        Some(NotificationEvent::NotificationDeliverySet {
            person_id: PERSON,
            expert_requests: NotificationDelivery::DailySummary,
            changes_affecting_me: NotificationDelivery::Immediate,
        })
    );
    let mut folded = prefs;
    assert!(folded.evolve(PERSON, &event.expect("event")).is_ok());
    assert_eq!(folded.expert_requests, NotificationDelivery::DailySummary);
    assert_eq!(
        decide_set_delivery(
            &folded,
            PERSON,
            NotificationDelivery::DailySummary,
            NotificationDelivery::Immediate
        ),
        None
    );
}

#[test]
fn mark_read_excludes_read_keys_and_is_sorted_and_deduplicated() {
    let mut prefs = NotificationPreferences::default();
    let keys: BTreeSet<AttentionItemKey> = [key(9), key(2), key(9), key(5)].into_iter().collect();
    let event = decide_mark_read(&prefs, PERSON, &keys).expect("event");
    assert_eq!(
        event,
        NotificationEvent::AttentionItemsMarkedRead {
            person_id: PERSON,
            item_keys: vec![key(2), key(5), key(9)],
        }
    );
    assert!(prefs.evolve(PERSON, &event).is_ok());
    assert_eq!(decide_mark_read(&prefs, PERSON, &keys), None);
    let more: BTreeSet<AttentionItemKey> = [key(2), key(7)].into_iter().collect();
    assert_eq!(
        decide_mark_read(&prefs, PERSON, &more),
        Some(NotificationEvent::AttentionItemsMarkedRead {
            person_id: PERSON,
            item_keys: vec![key(7)],
        })
    );
    assert_eq!(decide_mark_read(&prefs, PERSON, &BTreeSet::new()), None);
}

#[test]
fn evolve_rejects_another_persons_event() {
    let mut prefs = NotificationPreferences::default();
    let other = NotificationEvent::NotificationDeliverySet {
        person_id: Uuid::from_u128(4),
        expert_requests: NotificationDelivery::DailySummary,
        changes_affecting_me: NotificationDelivery::DailySummary,
    };
    assert!(prefs.evolve(PERSON, &other).is_err());
    assert_eq!(prefs, NotificationPreferences::default());
}

#[test]
fn stream_id_is_fixed_distinct_and_stable() {
    let id = notification_preferences_stream_id(PERSON);
    assert_eq!(id, notification_preferences_stream_id(PERSON));
    assert_ne!(id, PERSON);
    assert_ne!(id, workspace_policy_stream_id());
    assert_ne!(id, topic_policy_stream_id(PERSON));
    assert_ne!(id, notification_preferences_stream_id(Uuid::from_u128(4)));
    assert_eq!(id.to_string(), "a69776e2-d9bc-50ba-ae1d-256cf2da5119");
}

#[test]
fn item_key_serde_and_hex_are_lowercase_64_digits() {
    let k = key(0xab);
    let hex = k.to_hex();
    assert_eq!(hex.len(), 64);
    assert_eq!(AttentionItemKey::parse_hex(&hex), Some(k));
    assert_eq!(AttentionItemKey::parse_hex(&hex.to_uppercase()), None);
    assert_eq!(AttentionItemKey::parse_hex(&hex[..63]), None);
    assert_eq!(AttentionItemKey::parse_hex(&format!("{hex}0")), None);
    assert_eq!(AttentionItemKey::parse_hex(&"g".repeat(64)), None);
    let event = NotificationEvent::AttentionItemsMarkedRead {
        person_id: PERSON,
        item_keys: vec![k],
    };
    let json = serde_json::to_string(&event).expect("json");
    assert!(json.contains(&hex));
    assert_eq!(
        serde_json::from_str::<NotificationEvent>(&json).expect("round trip"),
        event
    );
    assert!(
        serde_json::from_str::<NotificationEvent>(&json.replace(&hex, &hex.to_uppercase()))
            .is_err()
    );
}
