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

/// Candidate metadata and authorization facts observed at one ledger position.
pub type TopicListSnapshot = (
    Vec<(TopicListItem, super::TopicAccessSnapshot)>,
    crate::LedgerPosition,
);

/// The application authorizes candidate metadata using its paired snapshot facts.
#[async_trait]
pub trait TopicListPort: Send + Sync {
    async fn list_topics(&self, principal: Uuid) -> Result<TopicListSnapshot, PortError>;
}
