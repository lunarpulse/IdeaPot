// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read side of expert clarification requests: the sender's recipient
//! candidates and the recipient's list of requests dispatched to them.
//!
//! Recipients never read the originating private session. Their list comes
//! from a narrow port read that returns only requests addressed to them, and
//! every request is authorized twice, against two topic snapshots.

use std::collections::BTreeMap;

use ideapot_domain::ai_session::{expert_recipient_eligible, ExpertRequestStatus};
use ideapot_kernel::{LedgerPosition, Uuid};

use super::access::AccessService;
use super::ai_session::{map_commit, principal_id, AiSessionCommandError};
use super::expert_request::owned_view;
use super::workbench::{handle, Fold};
use crate::{
    ports::{AccessReadPort, AiSessionReadPort, ContentStorePort, WorkbenchReadPort},
    Principal,
};

/// A related member of the topic who can currently receive a request, with the
/// reason they were related. A suggestion for the human to choose from, never a
/// ranking or a selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertCandidate {
    pub member_id: Uuid,
    pub handle: String,
    pub reason: String,
}

/// What a recipient may read about a dispatched request. Deliberately has no
/// session, turn, command, requester-budget or recipient identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingExpertRequest {
    pub request_id: Uuid,
    pub requester_handle: String,
    pub question: String,
    pub reason: String,
    pub context_topic_version: u64,
    pub dispatched_at_micros: i64,
}

pub struct ExpertRequestDelivery<'a> {
    pub sessions: &'a dyn AiSessionReadPort,
    pub workbench: &'a dyn WorkbenchReadPort,
    pub content: &'a dyn ContentStorePort,
}

impl ExpertRequestDelivery<'_> {
    /// Deterministic recipient suggestions for the session owner: the topic's
    /// current related members other than the owner. No model is called and
    /// nothing is recorded or charged. Anyone but the session owner (a current
    /// topic member) gets `NotFound`.
    pub async fn candidates(
        &self,
        principal: &Principal,
        session_id: Uuid,
    ) -> Result<Vec<ExpertCandidate>, AiSessionCommandError> {
        let owner = principal_id(principal)?;
        let (view, _, _) = owned_view(self.sessions, owner, session_id).await?;
        let snapshot = self
            .workbench
            .workbench_snapshot(view.state.topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        // Re-check the owner against the snapshot the candidates come from.
        if !AccessService::<dyn AccessReadPort>::session_decision(
            owner,
            &snapshot.access,
            view.state.owner_id,
        )
        .allowed
        {
            return Err(AiSessionCommandError::NotFound);
        }
        let fold = Fold::from_snapshot(&snapshot);
        let mut candidates = Vec::new();
        for member_id in &snapshot.access.facts.related {
            if !expert_recipient_eligible(&snapshot.access.facts, owner, *member_id) {
                continue;
            }
            let reason_ref = fold
                .related
                .get(member_id)
                .ok_or(AiSessionCommandError::Storage)?;
            let reason = self
                .content
                .get(reason_ref)
                .await
                .map_err(map_commit)?
                .ok_or(AiSessionCommandError::Storage)?;
            candidates.push(ExpertCandidate {
                member_id: *member_id,
                handle: handle(&snapshot, *member_id),
                reason,
            });
        }
        candidates.sort_by(|a, b| (&a.handle, a.member_id).cmp(&(&b.handle, b.member_id)));
        Ok(candidates)
    }

    /// Handles of the topic's current members from one snapshot. For a caller
    /// that already proved ownership of a session in the topic; a former member
    /// has no entry.
    pub async fn member_handles(
        &self,
        topic_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, AiSessionCommandError> {
        let snapshot = self
            .workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        Ok(snapshot
            .access
            .facts
            .members
            .iter()
            .map(|member| (*member, handle(&snapshot, *member)))
            .collect())
    }

    /// Pending requests addressed to `viewer` in the topic. A bystander, a
    /// member with nothing addressed to them and a recipient who lost
    /// eligibility all get the same empty list; only a non-member (or an
    /// unknown topic) gets `NotFound`.
    pub async fn incoming_reflected(
        &self,
        viewer: &Principal,
        topic_id: Uuid,
    ) -> Result<(Vec<IncomingExpertRequest>, LedgerPosition), AiSessionCommandError> {
        let viewer = principal_id(viewer)?;
        let first = self
            .workbench
            .workbench_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if !first.access.facts.members.contains(&viewer) {
            return Err(AiSessionCommandError::NotFound);
        }
        let read = self
            .sessions
            .expert_requests_addressed_to(topic_id, viewer)
            .await
            .map_err(map_commit)?;
        let visible = |facts: &ideapot_domain::access::TopicAccessFacts,
                       request: &crate::AddressedExpertRequest| {
            request.topic_id == topic_id
                && request.request.recipient_id == viewer
                && request.request.status == ExpertRequestStatus::Pending
                && AccessService::<dyn AccessReadPort>::expert_request_visible(
                    viewer,
                    facts,
                    request.requester_id,
                    viewer,
                )
        };
        let candidates: Vec<_> = read
            .requests
            .iter()
            .filter(|request| visible(&first.access.facts, request))
            .collect();
        // Membership or relatedness may have been revoked while the port read
        // ran; decide again against a fresh snapshot before returning anything.
        let second = self
            .sessions
            .topic_access_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if !second.facts.members.contains(&viewer) {
            return Err(AiSessionCommandError::NotFound);
        }
        let mut incoming = Vec::new();
        for request in candidates
            .into_iter()
            .filter(|request| visible(&second.facts, request))
        {
            incoming.push(IncomingExpertRequest {
                request_id: request.request.request_id,
                requester_handle: handle(&first, request.requester_id),
                question: request.request.question.clone(),
                reason: request.request.reason.clone(),
                context_topic_version: request.request.context_topic_version,
                dispatched_at_micros: request
                    .request
                    .dispatched_at_micros
                    .ok_or(AiSessionCommandError::Storage)?,
            });
        }
        Ok((
            incoming,
            first.access.authorization_position.min(read.position),
        ))
    }
}
