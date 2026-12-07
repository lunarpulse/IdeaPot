// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read adapters that serve one attempt from a single pinned snapshot.

use parking_lot::Mutex;
use std::{collections::BTreeMap, sync::Arc};

use ideapot_kernel::LedgerPosition;

use crate::{AccessReadPort, PortError, Uuid, WorkbenchReadPort, WorkbenchSnapshot};

/// The one snapshot of an attempt, served to every sub-read of that topic.
pub(super) struct Pinned {
    pub(super) topic_id: Uuid,
    pub(super) snapshot: WorkbenchSnapshot,
    pub(super) workbench: Arc<dyn WorkbenchReadPort>,
    pub(super) access: Arc<dyn AccessReadPort>,
}

#[async_trait::async_trait]
impl WorkbenchReadPort for Pinned {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if topic_id == self.topic_id {
            Ok(Some(self.snapshot.clone()))
        } else {
            self.workbench.workbench_snapshot(topic_id).await
        }
    }
}

#[async_trait::async_trait]
impl AccessReadPort for Pinned {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, PortError> {
        if topic_id == self.topic_id {
            Ok(Some(self.snapshot.access.clone()))
        } else {
            self.access.topic_access_snapshot(topic_id).await
        }
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, PortError> {
        self.access.topic_access_snapshots(principal).await
    }
}

/// Session reads for one attempt: topic facts come from the pinned snapshot
/// and each participant's exchanges are read once, however many of the
/// viewer's sessions ask.
pub(super) struct PinnedSessions {
    pub(super) inner: Arc<dyn crate::AiSessionReadPort>,
    pub(super) pinned: Arc<Pinned>,
    pub(super) exchanges: Mutex<BTreeMap<(Uuid, Uuid), crate::ParticipantExpertExchanges>>,
}

#[async_trait::async_trait]
impl AccessReadPort for PinnedSessions {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, PortError> {
        self.pinned.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, PortError> {
        self.pinned.topic_access_snapshots(principal).await
    }
}

#[async_trait::async_trait]
impl crate::AiSessionReadPort for PinnedSessions {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<crate::AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(crate::AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }

    async fn topic_content(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }

    async fn current_data_processing(
        &self,
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
    ) -> Result<Option<(crate::DataProcessingApprovalSet, LedgerPosition)>, PortError> {
        self.inner
            .current_data_processing(topic_id, provider, purpose)
            .await
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<crate::ParticipantExpertExchanges, PortError> {
        if let Some(cached) = self.exchanges.lock().get(&(topic_id, participant)) {
            return Ok(cached.clone());
        }
        let read = self
            .inner
            .expert_exchanges_for(topic_id, participant)
            .await?;
        self.exchanges
            .lock()
            .insert((topic_id, participant), read.clone());
        Ok(read)
    }
}
