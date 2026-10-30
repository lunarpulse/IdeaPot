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
    },
    ReviseDecision {
        topic_version: u64,
        wording_version: u64,
        wording: String,
        conditions: String,
        uncertainty: String,
        reason: String,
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
