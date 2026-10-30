// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Sharing defaults are form preselection, never item access permissions.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// The current topic's sharing defaults and the caller's own editing permission.
/// Workspace means the single deployment-wide scope; no administrator roster is exposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingPolicyWire {
    pub workspace_default: Option<String>,
    pub topic_default: Option<String>,
    pub effective_default: Option<String>,
    pub source: Option<String>,
    pub can_edit: bool,
}

/// A concrete default selected by an authenticated sharing administrator.
/// `scope` is `Workspace` or `Topic`; `audience` is `Only me` or `Topic members`.
/// The server resolves the principal from authentication, never from this request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSharingDefaultWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub scope: String,
    pub audience: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_roundtrips_without_admin_roster() {
        let policy = SharingPolicyWire {
            workspace_default: Some("Only me".into()),
            topic_default: Some("Topic members".into()),
            effective_default: Some("Topic members".into()),
            source: Some("Topic default".into()),
            can_edit: false,
        };
        let json = serde_json::to_string(&policy).unwrap();
        assert_eq!(
            serde_json::from_str::<SharingPolicyWire>(&json).unwrap(),
            policy
        );
        assert_eq!(
            serde_json::to_value(&policy)
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            5
        );
        assert!(!json.contains("account"));
        assert!(!json.contains("admin"));
    }

    #[test]
    fn unset_policy_and_concrete_command_roundtrip() {
        let policy = SharingPolicyWire {
            workspace_default: None,
            topic_default: None,
            effective_default: None,
            source: None,
            can_edit: false,
        };
        let json = serde_json::to_string(&policy).unwrap();
        assert_eq!(
            serde_json::from_str::<SharingPolicyWire>(&json).unwrap(),
            policy
        );
        let command = SetSharingDefaultWire {
            command_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            scope: "Topic".into(),
            audience: "Only me".into(),
        };
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<SetSharingDefaultWire>(&json).unwrap(),
            command
        );
        assert!(serde_json::from_str::<SetSharingDefaultWire>(
            r#"{"command_id":"00000000-0000-0000-0000-000000000001","topic_id":"00000000-0000-0000-0000-000000000002","scope":"Topic"}"#
        ).is_err());
    }
}
