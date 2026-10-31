// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ports for model inference and owner-scoped AI-session reads.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    AiSessionEvent, AiSessionState, ContentRef, DataProcessingApproved, EventId, LedgerPosition,
    PortError, Uuid,
};
use ideapot_domain::ai_session::{ExpertRequestScope, ExpertRequestStatus};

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
/// One expert clarification request folded from the session stream. The text
/// is the stored body; the status is derived from the events seen so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertRequestRecord {
    pub request_id: Uuid,
    pub recipient_id: Uuid,
    pub question_ref: ContentRef,
    pub reason_ref: ContentRef,
    pub question: String,
    pub reason: String,
    pub scope: ExpertRequestScope,
    pub context_topic_version: u64,
    pub source_turn_id: EventId,
    pub status: ExpertRequestStatus,
    pub recorded_event_id: EventId,
    pub command_id: Uuid,
    pub dispatched_event_id: Option<EventId>,
    /// Envelope time (UTC microseconds) of the recording event.
    pub recorded_at_micros: i64,
    /// Envelope time of the dispatch event; `None` while unresolved.
    pub dispatched_at_micros: Option<i64>,
}

/// Shared by every backend so request lifecycle folding cannot drift. Bodies
/// are left empty; each backend fills them from the same read snapshot.
pub fn fold_expert_request(
    requests: &mut Vec<ExpertRequestRecord>,
    event: &AiSessionEvent,
    event_id: EventId,
    causation_id: Uuid,
    recorded_at_micros: i64,
) -> Result<(), PortError> {
    match event {
        AiSessionEvent::ExpertRequestRecorded {
            request_id,
            recipient_id,
            question,
            reason,
            scope,
            context_topic_version,
            source_turn_id,
            ..
        } => {
            if requests
                .iter()
                .any(|request| request.request_id == *request_id)
            {
                return Err(PortError::Unavailable(
                    "expert request recorded twice".into(),
                ));
            }
            requests.push(ExpertRequestRecord {
                request_id: *request_id,
                recipient_id: *recipient_id,
                question_ref: question.clone(),
                reason_ref: reason.clone(),
                question: String::new(),
                reason: String::new(),
                scope: *scope,
                context_topic_version: *context_topic_version,
                source_turn_id: *source_turn_id,
                status: ExpertRequestStatus::Unresolved,
                recorded_event_id: event_id,
                command_id: causation_id,
                dispatched_event_id: None,
                recorded_at_micros,
                dispatched_at_micros: None,
            });
        }
        AiSessionEvent::ExpertRequestDispatched { request_id, .. } => {
            let request = requests
                .iter_mut()
                .find(|request| request.request_id == *request_id)
                .ok_or_else(|| {
                    PortError::Unavailable("expert request dispatched without a record".into())
                })?;
            if request.status != ExpertRequestStatus::Unresolved {
                return Err(PortError::Unavailable(
                    "expert request dispatched twice".into(),
                ));
            }
            request.status = ExpertRequestStatus::Pending;
            request.dispatched_event_id = Some(event_id);
            request.dispatched_at_micros = Some(recorded_at_micros);
        }
        _ => {}
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSessionView {
    pub state: AiSessionState,
    pub version: u64,
    pub authorization_position: LedgerPosition,
    pub turns: Vec<SessionTurn>,
    pub insights: Vec<SessionInsight>,
    pub summaries: Vec<SessionSummary>,
    pub expert_requests: Vec<ExpertRequestRecord>,
}

/// One dispatched request addressed to a recipient, with only its own bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressedExpertRequest {
    pub session_id: Uuid,
    /// The owner of the session the request was recorded on.
    pub requester_id: Uuid,
    pub topic_id: Uuid,
    pub request: ExpertRequestRecord,
}

/// Pending requests addressed to one recipient, read from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressedExpertRequests {
    /// Ordered by `(dispatched_at_micros desc, request_id desc)`.
    pub requests: Vec<AddressedExpertRequest>,
    /// The ledger head of the same read snapshot.
    pub position: LedgerPosition,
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
    /// Recorded recipient of one request on a session stream. Metadata only:
    /// request bodies are not read, so notification paths can call it.
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError>;
    /// Dispatched (`Pending`) requests addressed to `recipient` on any session
    /// of the topic, with only those requests' question and reason bodies and
    /// never any other session content. No authorization is decided here; the
    /// caller MUST apply `expert_request_visible` before returning anything.
    async fn expert_requests_addressed_to(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<AddressedExpertRequests, PortError>;
}
