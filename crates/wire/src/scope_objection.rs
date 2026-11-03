// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-09 participation scope: the current related members with their
//! participation reasons, and the participation objections of topic members
//! who are not related members, judged by the topic owner, the objector and
//! every related member.
//!
//! Every current topic member reads the same records; only the `viewer_*`
//! fields differ. The only identifiers are the request's `command_id` and
//! `topic_id`; objections are addressed by their per-topic number and members
//! appear as handles (former members as `a former member`). Optional fields
//! always serialize (as `null`) so the key set of every type is fixed.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::RelatedMemberWire;

/// A required party's judgment on a participation objection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeJudgmentWire {
    Accept,
    Reject,
}

/// How a decided participation objection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeOutcomeWire {
    Accepted,
    Rejected,
}

/// Where a participation objection stands, recomputed from current facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeObjectionStatusWire {
    /// Only the objector has stated a judgment.
    Reviewing,
    /// Open, and not decided for the reason in `pending`.
    Unresolved,
    Accepted,
    Rejected,
    /// The objector became a related member through another change.
    Superseded,
}

/// Why an unresolved participation objection is not decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopePendingWire {
    OwnerNotMember,
    ObjectorNotMember,
    TooFewParties,
    Differ,
    Missing,
    PartiesChanged,
}

/// Request to object to being left out of the related members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaiseScopeObjectionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub impact: String,
    pub reason: String,
}

/// Request to state one required party's judgment on a participation
/// objection; `version` is the objection's version the screen showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgeScopeObjectionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub objection: u64,
    pub version: u64,
    pub judgment: ScopeJudgmentWire,
    pub reason: String,
}

/// Result of a participation objection command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionResultWire {
    pub objection: u64,
    /// The objection's version after the commit.
    pub version: u64,
    /// Present when this commit decided the objection.
    pub outcome: Option<ScopeOutcomeWire>,
    pub cursor: String,
}

/// The S-09 participation scope section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticipationScopeWire {
    /// Current related members by handle, ascending, with their reasons.
    pub related: Vec<RelatedMemberWire>,
    pub viewer_may_raise: bool,
    /// The number of the viewer's own open objection.
    pub viewer_open_objection: Option<u64>,
    /// Newest first (descending number).
    pub objections: Vec<ScopeObjectionWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionWire {
    pub objection: u64,
    pub version: u64,
    pub objector: String,
    pub raised_topic_version: u64,
    pub raised_at_micros: i64,
    pub impact: String,
    pub reason: String,
    pub status: ScopeObjectionStatusWire,
    /// Present exactly when `status` is `unresolved`.
    pub pending: Option<ScopePendingWire>,
    /// Current required parties who stated a judgment; open objections only.
    pub stated: u64,
    /// Current required parties; open objections only.
    pub required: u64,
    /// The topic owner first, then the objector, then the others by handle.
    pub parties: Vec<ScopePartyWire>,
    pub resolution: Option<ScopeResolutionWire>,
    pub viewer_may_judge: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopePartyWire {
    pub handle: String,
    pub owner: bool,
    pub objector: bool,
    pub related: bool,
    /// The party's latest judgment on this objection.
    pub judgment: Option<ScopeStatementWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeStatementWire {
    pub party: String,
    pub judgment: ScopeJudgmentWire,
    pub reason: String,
    pub topic_version: u64,
    pub stated_at_micros: i64,
}

/// The judgments that decided an objection, in the order they were recorded
/// with the decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeResolutionWire {
    pub outcome: ScopeOutcomeWire,
    pub topic_version: u64,
    /// The topic version from which the objector is a related member; only
    /// when accepted.
    pub related_from_topic_version: Option<u64>,
    pub resolved_at_micros: i64,
    pub judgments: Vec<ScopeStatementWire>,
}
