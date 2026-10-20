// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Snapshot reads required for policy decisions.

use async_trait::async_trait;
use ideapot_domain::access::TopicAccessFacts;

use crate::{LedgerPosition, PortError, Uuid};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicAccessSnapshot {
    pub facts: TopicAccessFacts,
    /// Latest authorization-relevant ledger position observed with these facts.
    pub authorization_position: LedgerPosition,
}

#[async_trait]
pub trait AccessReadPort: Send + Sync {
    /// Reads the topic-fold membership facts and ledger head from one snapshot.
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError>;

    /// Reads candidate topics for a principal and their facts in one snapshot.
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError>;
}

/// Metadata-only reads used for per-recipient notification policy.
pub trait NotificationReadPort: super::WorkbenchReadPort + super::AiSessionReadPort {}

impl<T: super::WorkbenchReadPort + super::AiSessionReadPort + ?Sized> NotificationReadPort for T {}
