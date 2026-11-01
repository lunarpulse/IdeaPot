// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Personal notification preferences and read marks, kept on one person's own
//! stream (`notification_preferences_stream_id(person_id)`), never on a topic.
//!
//! Nothing here is an input to access, understanding, stance, agreement, AI
//! context or realtime delivery. Category importance and read state only order
//! and word the viewer's own attention list. Dissent and conditional premises
//! have no preference field at all, so they cannot be turned off or batched.

use std::collections::BTreeSet;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use crate::sharing_policy::workspace_policy_stream_id;

/// Dedicated namespace, distinct from every other stream-id namespace.
const NOTIFICATION_NAMESPACE: Uuid = Uuid::from_u128(0x5b0e_7a41_c3d2_5e86_9f14_2ad8_6c71_3150);

/// Stable hashed personal stream. Never the person id itself or the workspace
/// policy stream.
pub fn notification_preferences_stream_id(person_id: Uuid) -> Uuid {
    let mut bytes = *Uuid::new_v5(&NOTIFICATION_NAMESPACE, person_id.as_bytes()).as_bytes();
    let mut stream_id = Uuid::from_bytes(bytes);
    while stream_id == person_id || stream_id == workspace_policy_stream_id() {
        bytes[15] = bytes[15].wrapping_add(1);
        stream_id = Uuid::from_bytes(bytes);
    }
    stream_id
}

/// What an attention item is about. Fixed vocabulary, decided by the product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttentionCategory {
    ExpertRequests,
    ChangesAffectingMe,
    DissentAndPremises,
}

/// Display order and wording only. Never an input to understanding, stance,
/// agreement, access or AI context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Importance {
    Normal,
    High,
}

/// `High` is exactly dissent and conditional premises.
pub fn importance(category: AttentionCategory) -> Importance {
    match category {
        AttentionCategory::DissentAndPremises => Importance::High,
        AttentionCategory::ExpertRequests | AttentionCategory::ChangesAffectingMe => {
            Importance::Normal
        }
    }
}

/// How new items of a configurable category are announced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationDelivery {
    #[default]
    Immediate,
    DailySummary,
}

impl CanonicalEncode for NotificationDelivery {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Immediate => "Immediate",
            Self::DailySummary => "DailySummary",
        });
    }
}

/// Delivery in effect for a category. Category 3 is always immediate.
pub fn effective_delivery(
    preferences: &NotificationPreferences,
    category: AttentionCategory,
) -> NotificationDelivery {
    match category {
        AttentionCategory::ExpertRequests => preferences.expert_requests,
        AttentionCategory::ChangesAffectingMe => preferences.changes_affecting_me,
        AttentionCategory::DissentAndPremises => NotificationDelivery::Immediate,
    }
}

/// Opaque digest of one attention item's (kind, topic, subject, revision).
/// The original ids are never stored or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttentionItemKey(pub [u8; 32]);

const HEX: &[u8; 16] = b"0123456789abcdef";

impl AttentionItemKey {
    pub fn to_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        out
    }

    /// Exactly 64 lowercase hex characters.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (index, slot) in out.iter_mut().enumerate() {
            *slot = (nibble(bytes[2 * index])? << 4) | nibble(bytes[2 * index + 1])?;
        }
        Some(Self(out))
    }
}

fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

impl Serialize for AttentionItemKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for AttentionItemKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse_hex(&text)
            .ok_or_else(|| de::Error::custom("attention item key must be 64 lowercase hex digits"))
    }
}

impl CanonicalEncode for AttentionItemKey {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(&self.to_hex());
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationEvent {
    NotificationDeliverySet {
        person_id: Uuid,
        expert_requests: NotificationDelivery,
        changes_affecting_me: NotificationDelivery,
    },
    /// Producers (`decide_mark_read`) write these non-empty, sorted and
    /// de-duplicated. Folding and decoding tolerate any stored shape.
    AttentionItemsMarkedRead {
        person_id: Uuid,
        item_keys: Vec<AttentionItemKey>,
    },
}

impl NotificationEvent {
    pub fn person_id(&self) -> Uuid {
        match self {
            Self::NotificationDeliverySet { person_id, .. }
            | Self::AttentionItemsMarkedRead { person_id, .. } => *person_id,
        }
    }
}

impl CanonicalEncode for NotificationEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::NotificationDeliverySet {
                person_id,
                expert_requests,
                changes_affecting_me,
            } => {
                enc.begin_map();
                enc.field("changes_affecting_me", changes_affecting_me);
                enc.field("event_type", "NotificationDeliverySet");
                enc.field("expert_requests", expert_requests);
                enc.field("person_id", person_id);
                enc.finish_map();
            }
            Self::AttentionItemsMarkedRead {
                person_id,
                item_keys,
            } => {
                enc.begin_map();
                enc.field("event_type", "AttentionItemsMarkedRead");
                enc.field("item_keys", item_keys);
                enc.field("person_id", person_id);
                enc.finish_map();
            }
        }
    }
}

/// An event for a different person (or an empty mark) reached this person's
/// fold: a stored-order violation, never a user error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationOrderViolation;

/// Fold of one person's personal stream. No events means the defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationPreferences {
    pub expert_requests: NotificationDelivery,
    pub changes_affecting_me: NotificationDelivery,
    pub read: BTreeSet<AttentionItemKey>,
}

impl NotificationPreferences {
    pub fn evolve(
        &mut self,
        person_id: Uuid,
        event: &NotificationEvent,
    ) -> Result<(), NotificationOrderViolation> {
        if event.person_id() != person_id {
            return Err(NotificationOrderViolation);
        }
        match event {
            NotificationEvent::NotificationDeliverySet {
                expert_requests,
                changes_affecting_me,
                ..
            } => {
                self.expert_requests = *expert_requests;
                self.changes_affecting_me = *changes_affecting_me;
            }
            NotificationEvent::AttentionItemsMarkedRead { item_keys, .. } => {
                self.read.extend(item_keys.iter().copied());
            }
        }
        Ok(())
    }
}

/// `None` when the requested values equal the current ones.
pub fn decide_set_delivery(
    preferences: &NotificationPreferences,
    person_id: Uuid,
    expert_requests: NotificationDelivery,
    changes_affecting_me: NotificationDelivery,
) -> Option<NotificationEvent> {
    if preferences.expert_requests == expert_requests
        && preferences.changes_affecting_me == changes_affecting_me
    {
        return None;
    }
    Some(NotificationEvent::NotificationDeliverySet {
        person_id,
        expert_requests,
        changes_affecting_me,
    })
}

/// Marks only keys not yet read; `None` when nothing is left to mark.
pub fn decide_mark_read(
    preferences: &NotificationPreferences,
    person_id: Uuid,
    keys: &BTreeSet<AttentionItemKey>,
) -> Option<NotificationEvent> {
    let item_keys: Vec<AttentionItemKey> = keys
        .iter()
        .filter(|key| !preferences.read.contains(key))
        .copied()
        .collect();
    if item_keys.is_empty() {
        return None;
    }
    Some(NotificationEvent::AttentionItemsMarkedRead {
        person_id,
        item_keys,
    })
}
