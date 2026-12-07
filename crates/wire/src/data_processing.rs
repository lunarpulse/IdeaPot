// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Keyed model data-processing approvals on S-12: what a topic member reads, the
//! server-issued change preview and the administrator's write.
//!
//! The server resolves the actor from authentication. No request carries an
//! approver, a reviser or a permission claim; `can_edit` in a read is a display
//! hint that decides nothing on the server.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// The DF-3 minimum criteria a web approval records. Every field is absent on an
/// approval made through the operator CLI or the seed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalCriteriaWire {
    pub training_use_excluded: Option<bool>,
    pub abuse_log_retention_accepted: Option<bool>,
    /// The legal and harm-prevention exceptions of the provider's abuse log
    /// retention, in the operator's words.
    pub abuse_log_note: Option<String>,
    /// `YYYY-MM-DD`.
    pub subprocessors_reviewed_on: Option<String>,
}

/// The settings of one approval as the preview and a write carry them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalSettingsWire {
    pub model_id: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub criteria: ApprovalCriteriaWire,
}

/// One approval of a key as a reader sees it: the key and its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingApprovalWire {
    pub provider: String,
    pub purpose: String,
    pub model_id: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub criteria: ApprovalCriteriaWire,
}

/// The latest change of a key, the history line the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataProcessingChangeKindWire {
    /// The key's first approval.
    Approved,
    /// An approval that replaced an earlier one of the key.
    Replaced,
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingChangeLineWire {
    pub kind: DataProcessingChangeKindWire,
    /// The handle of who made the change, when the account is known.
    pub by_handle: Option<String>,
    pub at_micros: i64,
}

/// One `(provider, purpose)` key of the topic. A withdrawn key stays listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingKeyWire {
    /// The latest approval of the key; it no longer applies once `withdrawn`.
    pub approval: DataProcessingApprovalWire,
    pub version: u64,
    pub withdrawn: bool,
    /// The handle of the approver, when the account is known.
    pub approver_handle: Option<String>,
    /// When the latest approval was recorded; none for a key carried over from
    /// the earlier list-shaped approval.
    pub approved_at_micros: Option<i64>,
    /// The key's latest change, none for a key carried over unchanged.
    pub last_change: Option<DataProcessingChangeLineWire>,
}

/// The topic's approvals for any member, with the viewer's display hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingWire {
    pub keys: Vec<DataProcessingKeyWire>,
    pub can_edit: bool,
}

/// A change of one key, for the preview and the commit alike. `settings` is
/// the approval to set or replace; none withdraws the key. The commit carries
/// `expected_version` (the preview's `version`); a preview ignores it and the
/// `command_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingChangeWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub provider: String,
    pub purpose: String,
    pub settings: Option<ApprovalSettingsWire>,
    pub expected_version: u64,
}

/// What a change would replace and produce. Nothing is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingPreviewWire {
    /// The key's current version (0 for a key never approved).
    pub version: u64,
    pub before: Option<DataProcessingApprovalWire>,
    /// None for a withdrawal.
    pub after: Option<DataProcessingApprovalWire>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(settings: Option<ApprovalSettingsWire>) -> DataProcessingChangeWire {
        DataProcessingChangeWire {
            command_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            provider: "openai".into(),
            purpose: "demo".into(),
            settings,
            expected_version: 3,
        }
    }

    #[test]
    fn a_change_roundtrips_and_carries_no_approver() {
        let settings = ApprovalSettingsWire {
            model_id: "model-1".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: ApprovalCriteriaWire {
                training_use_excluded: Some(true),
                abuse_log_retention_accepted: Some(true),
                abuse_log_note: Some("Exceptions accepted.".into()),
                subprocessors_reviewed_on: Some("2026-12-07".into()),
            },
        };
        for command in [change(Some(settings)), change(None)] {
            let json = serde_json::to_string(&command).unwrap();
            assert_eq!(
                serde_json::from_str::<DataProcessingChangeWire>(&json).unwrap(),
                command
            );
            assert!(!json.contains("approver"));
            assert!(!json.contains("can_edit"));
        }
    }

    #[test]
    fn a_forged_approver_field_is_not_part_of_the_request() {
        let json = serde_json::json!({
            "command_id": "00000000-0000-0000-0000-000000000001",
            "topic_id": "00000000-0000-0000-0000-000000000002",
            "provider": "openai",
            "purpose": "demo",
            "settings": null,
            "expected_version": 0,
            "approver_id": "00000000-0000-0000-0000-000000000009",
        });
        let parsed: DataProcessingChangeWire = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.settings, None);
        assert!(!serde_json::to_string(&parsed).unwrap().contains("approver"));
    }

    #[test]
    fn a_read_roundtrips() {
        let read = DataProcessingWire {
            keys: vec![DataProcessingKeyWire {
                approval: DataProcessingApprovalWire {
                    provider: "openai".into(),
                    purpose: "demo".into(),
                    model_id: "model-1".into(),
                    store_responses: false,
                    hosted_tools: Vec::new(),
                    criteria: ApprovalCriteriaWire::default(),
                },
                version: 2,
                withdrawn: false,
                approver_handle: Some("jimin".into()),
                approved_at_micros: Some(5),
                last_change: Some(DataProcessingChangeLineWire {
                    kind: DataProcessingChangeKindWire::Replaced,
                    by_handle: Some("jimin".into()),
                    at_micros: 5,
                }),
            }],
            can_edit: true,
        };
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(
            serde_json::from_str::<DataProcessingWire>(&json).unwrap(),
            read
        );
        assert!(json.contains("\"replaced\""));
    }
}
