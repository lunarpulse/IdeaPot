// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized S-08 decision wording, explicit statements, and domain consensus.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgreementCommandWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub action: AgreementActionWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgreementActionWire {
    ProposeDecision {
        topic_version: u64,
        wording: String,
        conditions: String,
        uncertainty: String,
        /// Claim ids this wording depends on; empty keeps the pre-premise request bytes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        premises: Vec<Uuid>,
    },
    ReviseDecision {
        topic_version: u64,
        wording_version: u64,
        wording: String,
        conditions: String,
        uncertainty: String,
        reason: String,
        /// The full premise set of the new wording version; nothing is inherited.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        premises: Vec<Uuid>,
    },
    RecordDecisionStatement {
        topic_version: u64,
        wording_version: u64,
        position: String,
        reason: String,
        audience: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicAgreementWire {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub viewer_related: bool,
    pub decision: Option<DecisionWordingWire>,
    pub related_members: Vec<RelatedDecisionMemberWire>,
    pub consensus: ConsensusWire,
    /// Authorized statements, newest first, without internal stream identifiers.
    pub history: Vec<DecisionStatementHistoryWire>,
    pub context_change: Option<DecisionContextChangeWire>,
    /// Current official record; absent keeps the pre-officialization key set and bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official: Option<OfficialStatusWire>,
    /// Topic claims a related member may link as premises, in recorded order; only the
    /// S-08 server read for related members fills it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub premise_candidates: Vec<PremiseCandidateWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionContextChangeWire {
    pub since_topic_version: u64,
    pub changes: Vec<ContextChangeWire>,
    pub other_topic_changes: bool,
    /// Authorized, ordered context-change reasons; empty preserves legacy presentation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextChangeWire {
    pub material_id: Uuid,
    pub material_title: String,
    pub previous_version: u64,
    pub version: u64,
    pub topic_version: u64,
    pub reason: String,
    #[serde(default)]
    pub cause: Option<crate::workbench::ChangeCauseWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionWordingWire {
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub recorded_by: String,
    pub recorded_at_micros: i64,
    pub revision_reason: Option<String>,
    pub earlier_versions: Vec<EarlierDecisionWordingWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub premises: Vec<DecisionPremiseWire>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premise_review: Option<PremiseReviewWire>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub premise_chain_truncated: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierDecisionWordingWire {
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub recorded_by: String,
    pub recorded_at_micros: i64,
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub premises: Vec<DecisionPremiseWire>,
}
/// A linked premise claim with its current state and condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionPremiseWire {
    pub claim_id: Uuid,
    /// Claim excerpt.
    pub claim: String,
    pub state: String,
    pub condition: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PremiseReviewWire {
    pub review_needed: bool,
    /// Verified premise changes in topic order.
    pub changes: Vec<PremiseChangeWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PremiseChangeWire {
    pub topic_version: u64,
    pub premise_claim_id: Uuid,
    pub text: String,
    /// Claim excerpts from the premise to the changed (or citing) claim.
    pub path: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PremiseCandidateWire {
    pub claim_id: Uuid,
    pub claim: String,
    pub state: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatedDecisionMemberWire {
    pub handle: String,
    pub is_viewer: bool,
    pub participation_reason: String,
    pub understanding: DecisionUnderstandingWire,
    pub statement: Option<DecisionStatementWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecisionUnderstandingWire {
    Own { outcome: String, topic_version: u64 },
    NoneYet,
    NotVisible,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionStatementWire {
    pub position: String,
    pub wording_version: u64,
    pub topic_version: u64,
    pub reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionStatementHistoryWire {
    pub handle: String,
    pub position: String,
    pub wording_version: u64,
    pub topic_version: u64,
    pub reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsensusWire {
    pub outcome: String,
    pub block_reason: Option<String>,
    pub related: usize,
    pub agree: usize,
    pub dissent: usize,
    pub hold: usize,
    pub not_stated: usize,
}

/// Request to record the current wording as the decision's official content.
/// It carries no wording: a request with any other key (for example `wording`)
/// is rejected, never silently ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfficializeDecisionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub wording_version: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficializationResultWire {
    pub official_version: u64,
    pub cursor: String,
}
/// S-08 summary of the current official record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialStatusWire {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
}
/// S-02 official view: the current official version and earlier ones, without identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialContentWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub current_wording_version: Option<u64>,
    pub current: Option<OfficialRecordWire>,
    /// Replaced official versions, newest first.
    pub past: Vec<OfficialRecordWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialRecordWire {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    /// Handles in ascending order; removed members read "a former member".
    pub agreed_by: Vec<String>,
    pub officialized_by: String,
    pub officialized_at_micros: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub premises: Vec<DecisionPremiseWire>,
    /// Premise changes after this record; only the current record carries them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub premise_changes: Vec<PremiseChangeWire>,
}
