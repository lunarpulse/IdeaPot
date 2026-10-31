// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit metadata snapshots for notification-policy and transport tests.
use crate::{
    ports::{
        AccessReadPort, AddressedExpertRequests, AiSessionReadPort, AiSessionView, TopicAiContext,
        WorkbenchReadPort, WorkbenchSnapshot,
    },
    AiSessionState, DataProcessingApproved, LedgerPosition, PortError, TopicAccessSnapshot, Uuid,
};
use async_trait::async_trait;
use parking_lot::Mutex;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct NotificationReads {
    pub topics: Mutex<BTreeMap<Uuid, WorkbenchSnapshot>>,
    pub sessions: Mutex<BTreeMap<Uuid, (AiSessionState, u64)>>,
    /// Recorded recipient per `(session, request)`, the only request fact
    /// notification policy may read.
    pub expert_recipients: Mutex<BTreeMap<(Uuid, Uuid), Uuid>>,
    pub workbench_reads: std::sync::atomic::AtomicUsize,
}
#[async_trait]
impl AccessReadPort for NotificationReads {
    async fn topic_access_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        Ok(self
            .topics
            .lock()
            .get(&topic)
            .map(|snapshot| snapshot.access.clone()))
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        Ok(self
            .topics
            .lock()
            .values()
            .filter(|snapshot| snapshot.access.facts.members.contains(&principal))
            .map(|snapshot| snapshot.access.clone())
            .collect())
    }
}
#[async_trait]
impl WorkbenchReadPort for NotificationReads {
    async fn workbench_snapshot(
        &self,
        topic: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.workbench_reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(self.topics.lock().get(&topic).cloned())
    }
}
#[async_trait]
impl AiSessionReadPort for NotificationReads {
    async fn session_content(&self, _: Uuid) -> Result<Option<AiSessionView>, PortError> {
        Err(PortError::Denied)
    }
    async fn session_facts(
        &self,
        session: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        Ok(self.sessions.lock().get(&session).cloned())
    }
    async fn session_facts_for_topic(&self, topic: Uuid) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        Ok(self
            .sessions
            .lock()
            .values()
            .filter(|(state, _)| state.topic_id == topic)
            .map(|(state, _)| (state.session_id, state.owner_id))
            .collect())
    }
    async fn topic_content(&self, _: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        Err(PortError::Denied)
    }
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(DataProcessingApproved, LedgerPosition)>, PortError> {
        Ok(None)
    }
    async fn expert_request_recipient(
        &self,
        session: Uuid,
        request: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        Ok(self
            .expert_recipients
            .lock()
            .get(&(session, request))
            .copied())
    }
    async fn expert_requests_addressed_to(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<AddressedExpertRequests, PortError> {
        Err(PortError::Denied)
    }
}
