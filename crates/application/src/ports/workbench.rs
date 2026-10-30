// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! A single consistent metadata-only snapshot for the topic workbench.
use crate::{PortError, RecordedDomainEvent, TopicAccessSnapshot, Uuid};
use async_trait::async_trait;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct WorkbenchSnapshot {
    pub access: TopicAccessSnapshot,
    /// Topic stream plus material, claim, objection, sharing, alignment and stance streams, in ledger order.
    /// Events contain content references only, never content bodies.
    pub events: Vec<RecordedDomainEvent>,
    pub handles: BTreeMap<Uuid, String>,
}

#[async_trait]
pub trait WorkbenchReadPort: Send + Sync {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError>;
}
