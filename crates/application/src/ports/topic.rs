// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Topic read models; atomic persistence contracts live in `persistence`.

use async_trait::async_trait;
use ideapot_kernel::Uuid;

use super::persistence::PortError;
use crate::ContentRef;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TopicOpenResult {
    pub topic_id: Uuid,
    pub title: ContentRef,
    pub purpose: ContentRef,
    pub version: u64,
    pub cursor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TopicListItem {
    pub topic_id: Uuid,
    pub title: String,
    pub version: u64,
    pub cursor: String,
}

/// Candidate-body lookup for topic IDs already authorized by AccessService.
#[async_trait]
pub trait TopicListPort: Send + Sync {
    async fn list_topics(&self, topic_ids: &[Uuid]) -> Result<Vec<TopicListItem>, PortError>;
}
