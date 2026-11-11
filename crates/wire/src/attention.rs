// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own attention list and personal notification settings.
//!
//! Items carry fixed sentences, handles, versions and counts only. They never
//! carry a session, request, claim, event or person id, nor a question, answer,
//! claim body, objection reason or material title; the body is read from the
//! link target, after that target's own authorization. Item keys are digests.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionCategoryWire {
    ExpertRequests,
    ChangesAffectingMe,
    DissentAndPremises,
}

/// `High` exactly for `dissent_and_premises`. Display order only, never an
/// input to understanding, stance, agreement, access or AI context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionImportanceWire {
    High,
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationDeliveryWire {
    Immediate,
    DailySummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionListWire {
    pub schema_version: u32,
    pub scope_topic_id: Option<Uuid>,
    pub read_at_micros: i64,
    pub settings: NotificationSettingsWire,
    pub summaries: Vec<AttentionSummaryWire>,
    pub items: Vec<AttentionItemWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionItemWire {
    /// Lowercase hex SHA-256; hides the ids of the record it is about.
    pub item_key: String,
    pub category: AttentionCategoryWire,
    pub importance: AttentionImportanceWire,
    pub topic_id: Uuid,
    pub topic_title: String,
    pub reason: String,
    pub impact: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premise: Option<AttentionPremiseWire>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    pub links: Vec<AttentionLinkWire>,
    pub since_micros: i64,
    pub read: bool,
    pub announce: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionPremiseWire {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_state: Option<String>,
    pub condition: Option<String>,
}

/// `anchor` is an element id on the link's `screen`: the viewer's own topic
/// screen (S-02) by default, else the topic's impact review (S-09) or its
/// client relay (S-11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionLinkWire {
    pub label: String,
    pub anchor: String,
    /// Omitted for `topic`, so topic links keep their pre-S-09 bytes.
    #[serde(default, skip_serializing_if = "AttentionScreenWire::is_topic")]
    pub screen: AttentionScreenWire,
}

/// Which screen of the item's topic a link opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionScreenWire {
    /// The topic screen (S-02).
    #[default]
    Topic,
    /// The topic's impact review (S-09).
    Impact,
    /// The topic's client relay (S-11): a client statement
    /// (`client-statement-{s}`) or a client review response
    /// (`client-review-{n}`).
    ClientRelay,
    /// The topic's generated artifacts (S-10): a draft (`artifact-draft-{n}`).
    Artifacts,
    /// The topic's handoff records (S-10 handoff): an export's record
    /// (`handoff-record-{n}`).
    Handoff,
}

impl AttentionScreenWire {
    pub fn is_topic(&self) -> bool {
        matches!(self, Self::Topic)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionSummaryWire {
    pub category: AttentionCategoryWire,
    /// UTC calendar day, `YYYY-MM-DD`.
    pub day: String,
    pub count: u32,
}

/// Only the two configurable categories exist: dissent and conditional
/// premises have no setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettingsWire {
    pub expert_requests: NotificationDeliveryWire,
    pub changes_affecting_me: NotificationDeliveryWire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetNotificationSettingsWire {
    pub command_id: Uuid,
    pub expert_requests: NotificationDeliveryWire,
    pub changes_affecting_me: NotificationDeliveryWire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkAttentionReadWire {
    pub command_id: Uuid,
    #[serde(default)]
    pub topic_id: Option<Uuid>,
    pub item_keys: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_have_no_dissent_field_and_reject_one() {
        let json = r#"{"command_id":"00000000-0000-0000-0000-000000000001","expert_requests":"daily_summary","changes_affecting_me":"immediate"}"#;
        let parsed: SetNotificationSettingsWire = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed.expert_requests,
            NotificationDeliveryWire::DailySummary
        );
        let with_dissent = json.replace('}', r#","dissent_and_premises":"daily_summary"}"#);
        assert!(serde_json::from_str::<SetNotificationSettingsWire>(&with_dissent).is_err());
        let value = serde_json::to_value(NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::Immediate,
        })
        .unwrap();
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["changes_affecting_me", "expert_requests"]);
    }

    #[test]
    fn item_omits_absent_premise_and_conditions_and_carries_no_ids() {
        let item = AttentionItemWire {
            item_key: "ab".repeat(32),
            category: AttentionCategoryWire::DissentAndPremises,
            importance: AttentionImportanceWire::High,
            topic_id: Uuid::from_u128(1),
            topic_title: "T".into(),
            reason: "r".into(),
            impact: "i".into(),
            action: "a".into(),
            premise: None,
            conditions: None,
            links: vec![AttentionLinkWire {
                label: "Open".into(),
                anchor: "decision".into(),
                screen: AttentionScreenWire::Topic,
            }],
            since_micros: 1,
            read: false,
            announce: true,
        };
        let value = serde_json::to_value(&item).unwrap();
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "action",
                "announce",
                "category",
                "impact",
                "importance",
                "item_key",
                "links",
                "read",
                "reason",
                "since_micros",
                "topic_id",
                "topic_title"
            ]
        );
        assert_eq!(value["category"], "dissent_and_premises");
        assert_eq!(value["importance"], "high");
        assert_eq!(
            serde_json::from_value::<AttentionItemWire>(value).unwrap(),
            item
        );
    }

    #[test]
    fn a_client_relay_link_names_its_screen_and_a_topic_link_omits_it() {
        let relay = AttentionLinkWire {
            label: "Open the client statement (S-11)".into(),
            anchor: "client-statement-1".into(),
            screen: AttentionScreenWire::ClientRelay,
        };
        assert!(!AttentionScreenWire::ClientRelay.is_topic());
        let json = serde_json::to_string(&relay).unwrap();
        assert_eq!(
            json,
            r#"{"label":"Open the client statement (S-11)","anchor":"client-statement-1","screen":"client_relay"}"#
        );
        assert_eq!(
            serde_json::from_str::<AttentionLinkWire>(&json).unwrap(),
            relay
        );
        let topic = AttentionLinkWire {
            screen: AttentionScreenWire::Topic,
            ..relay
        };
        assert!(!serde_json::to_string(&topic).unwrap().contains("screen"));
    }

    #[test]
    fn artifact_and_handoff_links_name_their_screens() {
        for (screen, label, anchor, text) in [
            (
                AttentionScreenWire::Artifacts,
                "Open the draft (S-10)",
                "artifact-draft-1",
                r#"{"label":"Open the draft (S-10)","anchor":"artifact-draft-1","screen":"artifacts"}"#,
            ),
            (
                AttentionScreenWire::Handoff,
                "Open the delivery record (S-10)",
                "handoff-record-2",
                r#"{"label":"Open the delivery record (S-10)","anchor":"handoff-record-2","screen":"handoff"}"#,
            ),
        ] {
            assert!(!screen.is_topic());
            let link = AttentionLinkWire {
                label: label.into(),
                anchor: anchor.into(),
                screen,
            };
            assert_eq!(serde_json::to_string(&link).unwrap(), text);
            assert_eq!(
                serde_json::from_str::<AttentionLinkWire>(text).unwrap(),
                link
            );
        }
    }
}
