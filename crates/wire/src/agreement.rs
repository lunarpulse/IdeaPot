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
    /// The open reconsideration, else the last closed one of the current official record;
    /// only the S-08 server read fills it, absent keeps the earlier key set and bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconsideration: Option<ReconsiderationWire>,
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
    /// Absent while the official record is the current agreement (the 5.1 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement: Option<OfficialAgreementStateWire>,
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
    /// Absent while the current official record is the current agreement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement: Option<OfficialAgreementStateWire>,
    /// Reconsiderations of any official version, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reconsiderations: Vec<ReconsiderationWire>,
    /// The latest result relay to the client and its currency against the
    /// current official record; absent when no result was relayed (the 5.1
    /// and 5.8 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_client_relay: Option<OfficialClientRelayWire>,
    /// The client review status of the current official version: its own
    /// latest recorded client response, else the latest one of the highest
    /// past official version with one; absent when no response is recorded
    /// (the entry 7 bytes). Never inferred from silence or agreement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_client_review: Option<crate::client_relay::LatestClientReviewWire>,
}
/// The client review fact of the S-02 official view, without identifiers:
/// which official version the latest result relay relayed, on which day,
/// its agreement state then (`null` for the current agreement), and whether
/// it is still current. Never a client response or acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialClientRelayWire {
    pub result_relay: u64,
    pub official_version: u64,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
    pub agreement: Option<OfficialAgreementStateWire>,
    pub currency: crate::client_relay::ResultRelayCurrencyWire,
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
    /// The reconsideration this officialization closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_reconsideration: Option<u64>,
}

/// Request to confirm, at one topic version, that the open reconsideration
/// needs no change to the decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmNoChangeNeededWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub reconsideration: u64,
    pub topic_version: u64,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoChangeResultWire {
    pub reconsideration: u64,
    /// True when this confirmation closed the reconsideration.
    pub closed: bool,
    pub cursor: String,
}
/// Where the current official record stands when it is not the current agreement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialAgreementStateWire {
    UnderReconsideration {
        reconsideration: u64,
        since_topic_version: u64,
    },
    NotCurrent {
        agreed_topic_version: u64,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconsiderationStatusWire {
    Open,
    NoChangeNeeded,
    Reofficialized,
}
/// One reconsideration of an official version, without identifiers. Optional
/// fields always serialize (as `null`) so the key set is fixed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconsiderationWire {
    pub reconsideration: u64,
    pub official_version: u64,
    pub agreed_topic_version: u64,
    pub opened_topic_version: u64,
    pub opened_at_micros: i64,
    pub status: ReconsiderationStatusWire,
    pub closed_topic_version: Option<u64>,
    pub closed_at_micros: Option<i64>,
    /// The official version that closed it, when `status` is `reofficialized`.
    pub reofficialized_as: Option<u64>,
    /// Authorized cause sentences in topic order.
    pub causes: Vec<ReconsiderationCauseWire>,
    pub confirmations: Vec<NoChangeConfirmationWire>,
    /// Current related members who confirmed at the current topic version.
    pub confirmed: usize,
    pub required: usize,
    pub too_few: bool,
    pub viewer_may_confirm: bool,
    pub viewer_confirmed: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconsiderationCauseWire {
    pub topic_version: u64,
    pub text: String,
    /// True for a cause recorded by the change that opened the reconsideration.
    pub opened: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoChangeConfirmationWire {
    /// A current member's handle, else `a former member`.
    pub member: String,
    pub reason: String,
    pub topic_version: u64,
    pub confirmed_at_micros: i64,
    /// Whether it counts toward closing at the current topic version.
    pub counts: bool,
}
