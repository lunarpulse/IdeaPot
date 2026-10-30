// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Deployment-wide and topic-specific defaults for new registration forms.
//!
//! Defaults are preselection hints, never access grants. They do not change
//! existing material, stance, session, or explicit-share facts. Policy streams
//! are separate from topic streams and must be guarded at their read versions.

use std::collections::BTreeSet;

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// The two explicit choices supported by material and stance registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SharingAudience {
    OnlyMe,
    TopicMembers,
}

impl CanonicalEncode for SharingAudience {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::OnlyMe => "OnlyMe",
            Self::TopicMembers => "TopicMembers",
        });
    }
}

/// Workspace denotes this entire deployment, not a tenant or topic owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SharingScope {
    Workspace,
    Topic { topic_id: Uuid },
}

impl CanonicalEncode for SharingScope {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Workspace => enc.field("kind", "Workspace"),
            Self::Topic { topic_id } => {
                enc.field("kind", "Topic");
                enc.field("topic_id", topic_id);
            }
        }
        enc.finish_map();
    }
}

/// Reserved deployment-wide stream containing administrator and default facts.
const WORKSPACE_POLICY_STREAM_ID: Uuid = Uuid::from_u128(0x962a_4c89_4aa4_5dea_bcb4_16ea_8cd2_3150);
/// Dedicated namespace, distinct from agreement and all entity streams.
const TOPIC_POLICY_NAMESPACE: Uuid = Uuid::from_u128(0x1667_dcc6_aa64_5fc9_8c26_a7bd_fdd2_3150);

pub fn workspace_policy_stream_id() -> Uuid {
    WORKSPACE_POLICY_STREAM_ID
}

/// Stable hashed policy stream, never the topic itself or the workspace stream.
pub fn topic_policy_stream_id(topic_id: Uuid) -> Uuid {
    let mut bytes = *Uuid::new_v5(&TOPIC_POLICY_NAMESPACE, topic_id.as_bytes()).as_bytes();
    let mut stream_id = Uuid::from_bytes(bytes);
    // Resolve either reserved-ID collision deterministically without allocating.
    while stream_id == topic_id || stream_id == WORKSPACE_POLICY_STREAM_ID {
        bytes[15] = bytes[15].wrapping_add(1);
        stream_id = Uuid::from_bytes(bytes);
    }
    stream_id
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingAdminDesignated {
    pub account: Uuid,
    pub designated_by: Uuid,
}

impl CanonicalEncode for SharingAdminDesignated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("account", &self.account);
        enc.field("designated_by", &self.designated_by);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingAdminRevoked {
    pub account: Uuid,
    pub revoked_by: Uuid,
}

impl CanonicalEncode for SharingAdminRevoked {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("account", &self.account);
        enc.field("revoked_by", &self.revoked_by);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingDefaultSet {
    pub scope: SharingScope,
    pub audience: SharingAudience,
    pub set_by: Uuid,
}

impl CanonicalEncode for SharingDefaultSet {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("audience", &self.audience);
        enc.field("scope", &self.scope);
        enc.field("set_by", &self.set_by);
        enc.finish_map();
    }
}

/// Fold of one authoritative policy stream, in ledger order.
///
/// Callers load the workspace stream for administrator designations and its
/// default, or a single topic-policy stream for that topic's default. They must
/// not mix streams. Resolve the form hint with `topic.default.or(workspace.default)`;
/// if both are absent, registration still requires an explicit choice. The
/// administrator set is internal authorization state, never a public roster.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SharingPolicyState {
    pub admins: BTreeSet<Uuid>,
    pub default: Option<SharingAudience>,
}

impl SharingPolicyState {
    pub fn apply(&mut self, event: &crate::DomainEvent) {
        match event {
            crate::DomainEvent::SharingAdminDesignated(event) => {
                self.admins.insert(event.account);
            }
            crate::DomainEvent::SharingAdminRevoked(event) => {
                self.admins.remove(&event.account);
            }
            crate::DomainEvent::SharingDefaultSet(event) => {
                self.default = Some(event.audience);
            }
            _ => {}
        }
    }
}
