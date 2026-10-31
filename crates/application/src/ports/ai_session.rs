// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ports for model inference and owner-scoped AI-session reads.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    AiSessionState, ContentRef, DataProcessingApproved, EventId, LedgerPosition, PortError, Uuid,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRequest {
    pub model_id: String,
    pub prompt: String,
    pub purpose: String,
    pub topic_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAnswer {
    pub evidence: Vec<String>,
    pub hypotheses: Vec<String>,
    pub unknowns: Vec<String>,
    #[serde(default)]
    pub inaccessible_evidence_count: u32,
    #[serde(default)]
    pub partial_perspective: PartialPerspective,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<ideapot_wire::AiStaleReasonWire>,
    #[serde(default)]
    pub follow_up: Option<FollowUpQuestion>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialPerspective {
    pub input_budget: Option<u32>,
    pub missing: Vec<MissingPerspective>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerspectiveKind {
    UnresolvedDissent,
    Condition,
    Uncertainty,
    Objection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingPerspective {
    pub kind: PerspectiveKind,
    pub target: PerspectiveTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PerspectiveTarget {
    Claim { id: Uuid },
    Invariant { id: Uuid },
    Disputes { from: Uuid, to: Uuid },
    Objection { id: Uuid },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpQuestion {
    pub question: String,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    Unavailable,
    InvalidResponse,
}
#[async_trait]
pub trait ModelPort: Send + Sync {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicAiContext {
    pub topic_id: Uuid,
    pub reflected_position: LedgerPosition,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub title_text: String,
    pub purpose_text: String,
}
/// Exact recorded inputs for one generated output, joined from `EvidenceUsed`.
/// Missing provenance denotes a legacy output with unknown dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionProvenance {
    pub output_id: ContentRef,
    pub command_id: Uuid,
    pub used_content: Vec<ContentRef>,
    pub used_event_ids: Vec<EventId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTurn {
    pub question: String,
    pub answer: String,
    pub question_ref: ContentRef,
    pub answer_ref: ContentRef,
    pub event_id: EventId,
    pub provenance: Option<SessionProvenance>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInsight {
    pub insight_id: Uuid,
    pub body: ContentRef,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub summary_id: Uuid,
    pub turns: Vec<ContentRef>,
    pub materials: Vec<crate::MaterialCitation>,
    pub output: ContentRef,
    pub provenance: Option<SessionProvenance>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSessionView {
    pub state: AiSessionState,
    pub version: u64,
    pub authorization_position: LedgerPosition,
    pub turns: Vec<SessionTurn>,
    pub insights: Vec<SessionInsight>,
    pub summaries: Vec<SessionSummary>,
}
#[async_trait]
pub trait AiSessionReadPort: crate::ports::access::AccessReadPort + Send + Sync {
    async fn session_content(&self, session_id: Uuid) -> Result<Option<AiSessionView>, PortError>;
    async fn session_facts_for_topic(&self, topic_id: Uuid)
        -> Result<Vec<(Uuid, Uuid)>, PortError>;
    /// Session metadata only; application policy must authorize before reading content.
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError>;
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError>;
    /// Latest approval and the authorization-ledger head observed in the same
    /// read snapshot.
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(DataProcessingApproved, LedgerPosition)>, PortError>;
}
