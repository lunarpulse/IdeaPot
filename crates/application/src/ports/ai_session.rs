// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ports for model inference and owner-scoped AI-session reads.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{AiSessionState, ContentRef, DataProcessingApproved, EventId, TopicCommitError, Uuid};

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
    pub follow_up: Option<FollowUpQuestion>,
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
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub title_text: String,
    pub purpose_text: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTurn {
    pub question: String,
    pub answer: String,
    pub question_ref: ContentRef,
    pub answer_ref: ContentRef,
    pub event_id: EventId,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSessionView {
    pub state: AiSessionState,
    pub version: u64,
    pub authorization_position: i64,
    pub turns: Vec<SessionTurn>,
}
#[async_trait]
pub trait AiSessionReadPort: Send + Sync {
    /// Returns a session only when `owner_id` owns it; missing and foreign are identical.
    async fn owned_session(
        &self,
        session_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<AiSessionView>, TopicCommitError>;
    async fn session_for_topic(
        &self,
        topic_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<AiSessionView>, TopicCommitError>;
    /// Operator-only state lookup; must not include private content or turns.
    async fn administrative_session_state(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, TopicCommitError>;
    async fn owned_topic(
        &self,
        topic_id: Uuid,
        owner_id: Uuid,
    ) -> Result<Option<TopicAiContext>, TopicCommitError>;
    /// Latest approval and the authorization-ledger head observed in the same
    /// read snapshot.
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(DataProcessingApproved, i64)>, TopicCommitError>;
}
