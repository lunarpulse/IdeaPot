// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read side of expert clarification requests: the sender's recipient
//! candidates and sent-request list (with any responses), and the recipient's
//! list of received requests.
//!
//! Both lists come from the narrow `expert_exchanges_for(topic, participant)`
//! port read, which returns only exchanges the participant is a party to
//! (as requester or recipient). Neither side reads the originating private
//! session, and request and response bodies are authorized twice, against two
//! topic snapshots.

use std::collections::BTreeMap;

use ideapot_domain::{
    access::TopicAccessFacts, ai_session::expert_recipient_eligible,
    expert_exchange::ExpertExchangeStatus,
};
use ideapot_kernel::{LedgerPosition, Uuid};

use super::access::AccessService;
use super::ai_session::{map_commit, principal_id, AiSessionCommandError};
use super::expert_request::{owned_view, summarize, ExpertRequestSummary};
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
    /// Kept for the attention list's final authorization; never on a wire.
    pub requester_id: Uuid,
    pub requester_handle: String,
    pub question: String,
    pub reason: String,
    pub context_topic_version: u64,
    pub dispatched_at_micros: i64,
    /// The recipient's own response; `None` while the request is open.
    pub response: Option<ExpertResponseSummary>,
}

/// One response as a party may read it. Bodies are present only for an
/// `Answered` response (answer) or a `Declined` one (note) the viewer may read
/// now; a withdrawn answer never carries a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpertResponseSummary {
    pub status: ExpertExchangeStatus,
    pub answer: Option<String>,
    pub note: Option<String>,
    pub responded_at_micros: Option<i64>,
    pub context_topic_version: Option<u64>,
    /// Whether the viewer may read the response under the current topic facts.
    pub available: bool,
}

/// A request the viewer sent, with the recipient's response when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentExpertRequest {
    pub summary: ExpertRequestSummary,
    pub response: Option<ExpertResponseSummary>,
}

fn response_summary(
    exchange: &crate::ExpertExchangeRecord,
    available: bool,
) -> Option<ExpertResponseSummary> {
    if exchange.status == ExpertExchangeStatus::Open {
        return None;
    }
    Some(ExpertResponseSummary {
        status: exchange.status,
        answer: exchange.answer.clone().filter(|_| available),
        note: exchange.note.clone().filter(|_| available),
        responded_at_micros: exchange.responded_at_micros,
        context_topic_version: exchange.context_topic_version,
        available,
    })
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
        self.candidates_in(owner, &snapshot).await
    }

    /// The eligible related members of `snapshot` for `owner`, in handle order.
    pub(super) async fn candidates_in(
        &self,
        owner: Uuid,
        snapshot: &crate::WorkbenchSnapshot,
    ) -> Result<Vec<ExpertCandidate>, AiSessionCommandError> {
        let fold = Fold::from_snapshot(snapshot);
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
                handle: handle(snapshot, *member_id),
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
    /// unknown topic) gets `NotFound`. A request the requester withdrew is no
    /// longer listed.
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
            .expert_exchanges_for(topic_id, viewer)
            .await
            .map_err(map_commit)?;
        let visible = |facts: &TopicAccessFacts, entry: &crate::ExpertExchangeEntry| {
            entry.topic_id == topic_id
                && entry.request.recipient_id == viewer
                && entry.request.status == ideapot_domain::ai_session::ExpertRequestStatus::Pending
                && entry.exchange.status != ExpertExchangeStatus::RequestWithdrawn
                && AccessService::<dyn AccessReadPort>::expert_request_visible(
                    viewer,
                    facts,
                    entry.requester_id,
                    viewer,
                )
        };
        let candidates: Vec<_> = read
            .entries
            .iter()
            .filter(|entry| visible(&first.access.facts, entry))
            .collect();
        // Membership or relatedness may have been revoked while the port read
        // ran; decide again against a second snapshot before returning anything.
        // Inside the attention list both snapshots are the attempt's pinned one;
        // its own final snapshot makes the last decision.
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
        for entry in candidates
            .into_iter()
            .filter(|entry| visible(&second.facts, entry))
        {
            incoming.push(IncomingExpertRequest {
                request_id: entry.request.request_id,
                requester_id: entry.requester_id,
                requester_handle: handle(&first, entry.requester_id),
                question: entry.request.question.clone(),
                reason: entry.request.reason.clone(),
                context_topic_version: entry.request.context_topic_version,
                dispatched_at_micros: entry
                    .request
                    .dispatched_at_micros
                    .ok_or(AiSessionCommandError::Storage)?,
                // The viewer is the responder: their own contribution.
                response: response_summary(&entry.exchange, true),
            });
        }
        Ok((
            incoming,
            first.access.authorization_position.min(read.position),
        ))
    }

    /// The owner's requests on one session with each recipient's response.
    /// Response bodies are decided against two topic snapshots, one before and
    /// one after the exchange read, so a responder removed in between never
    /// leaks a body. Anyone but the session owner gets `NotFound`.
    pub async fn sent_reflected(
        &self,
        owner: &Principal,
        session_id: Uuid,
    ) -> Result<(Vec<SentExpertRequest>, LedgerPosition), AiSessionCommandError> {
        let owner = principal_id(owner)?;
        let (view, first, _) = owned_view(self.sessions, owner, session_id).await?;
        let topic_id = view.state.topic_id;
        let read = self
            .sessions
            .expert_exchanges_for(topic_id, owner)
            .await
            .map_err(map_commit)?;
        let second = self
            .sessions
            .topic_access_snapshot(topic_id)
            .await
            .map_err(map_commit)?
            .ok_or(AiSessionCommandError::NotFound)?;
        if !second.facts.members.contains(&owner) {
            return Err(AiSessionCommandError::NotFound);
        }
        let mut sent = Vec::new();
        for request in &view.expert_requests {
            let summary = summarize(&view, &first.facts, owner, request);
            let exchange = read
                .entries
                .iter()
                .find(|entry| {
                    entry.session_id == session_id && entry.request.request_id == request.request_id
                })
                .map(|entry| &entry.exchange);
            let response = exchange.and_then(|exchange| {
                let available = [&first.facts, &second.facts].into_iter().all(|facts| {
                    AccessService::<dyn AccessReadPort>::expert_response_visible(
                        owner,
                        facts,
                        owner,
                        request.recipient_id,
                    )
                });
                response_summary(exchange, available)
            });
            sent.push(SentExpertRequest { summary, response });
        }
        Ok((
            sent,
            view.authorization_position
                .min(read.position)
                .min(second.authorization_position),
        ))
    }
}
