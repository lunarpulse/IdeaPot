// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only, access-scoped reuse of existing AI turns. No command or model port.
use std::collections::{BTreeMap, BTreeSet};

use ideapot_wire::{ReuseCandidateWire, ReuseContextChangeWire, ReuseSourceWire};

use crate::{
    ports::realtime::EventScope, AccessReadPort, AccessService, AiSessionReadPort, AiSessionView,
    AnswerAccess, DomainEvent, LedgerPosition, LedgerReaderPort, PortError, SessionTurn,
    SharedItem, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};

pub use ideapot_wire::normalize_reuse_question as normalize_question;

pub struct ReuseCandidates<'a> {
    sessions: &'a dyn AiSessionReadPort,
    reads: &'a dyn WorkbenchReadPort,
    ledger: &'a dyn LedgerReaderPort,
}

impl<'a> ReuseCandidates<'a> {
    pub fn new(
        sessions: &'a dyn AiSessionReadPort,
        reads: &'a dyn WorkbenchReadPort,
        ledger: &'a dyn LedgerReaderPort,
    ) -> Self {
        Self {
            sessions,
            reads,
            ledger,
        }
    }

    pub async fn find(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        question: &str,
        mode: Option<&str>,
    ) -> Result<Vec<ReuseCandidateWire>, PortError> {
        let normalized = normalize_question(question);
        if normalized.chars().count() < 3 {
            return Ok(Vec::new());
        }
        self.collect(asker, recipients, topic, Some((&normalized, mode)), None)
            .await
    }

    /// Fresh read of one immutable turn. Missing, revoked, legacy and stale
    /// answers deliberately have the same unavailable result.
    pub async fn read(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        session_id: Uuid,
        turn_id: Uuid,
    ) -> Result<Option<ReuseCandidateWire>, PortError> {
        Ok(self
            .collect(asker, recipients, topic, None, Some((session_id, turn_id)))
            .await?
            .into_iter()
            .next())
    }

    async fn collect(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        query: Option<(&str, Option<&str>)>,
        selected: Option<(Uuid, Uuid)>,
    ) -> Result<Vec<ReuseCandidateWire>, PortError> {
        let viewers: BTreeSet<_> = recipients.iter().copied().chain([asker]).collect();
        let Some(snapshot) = self.reads.workbench_snapshot(topic).await? else {
            return Ok(Vec::new());
        };
        if !members(&snapshot, &viewers) {
            return Ok(Vec::new());
        }
        let shares = AccessService::<dyn AccessReadPort>::sharing_states(&snapshot);
        let mut sessions = Vec::new();
        for (id, owner) in self.sessions.session_facts_for_topic(topic).await? {
            if selected.is_some_and(|(session, _)| session != id) {
                continue;
            }
            // Never load an unrelated member's private session merely because
            // the read port enumerates all sessions in the topic.
            if owner != asker
                && !shares.iter().any(|state| {
                    state.share.as_ref().is_some_and(|share| {
                        share.sharer == owner
                            && matches!(&share.item, SharedItem::Turn { session_id, .. } if *session_id == id)
                    }) && AccessService::<dyn AccessReadPort>::shared_item_visible(asker, &snapshot, state)
                })
            {
                continue;
            }
            let Some(session) = self.sessions.session_content(id).await? else {
                continue;
            };
            if session.state.topic_id == topic && session.state.owner_id == owner {
                sessions.push(session);
            }
        }
        let common = common_snapshot(&snapshot, &viewers);
        let mut candidates = Vec::new();
        for session in &sessions {
            for turn in &session.turns {
                let Some(provenance) = &turn.provenance else {
                    continue;
                };
                let normalized = normalize_question(&turn.question);
                if provenance.output_id != turn.answer_ref
                    || normalized.chars().count() < 3
                    || selected.is_some_and(|(_, id)| id != turn.answer_ref.content_id)
                    || query.is_some_and(|(question, mode)| {
                        normalized != question || provenance.facilitation_mode.as_deref() != mode
                    })
                    || !known_turn_lineage(&snapshot, &viewers, session, turn)
                {
                    continue;
                }
                candidates.push((session, turn));
            }
        }
        // Read the existing ledger solely to locate the answer boundary among
        // authorized context facts. Topic version and the global head never
        // participate in equivalence or in a public fingerprint.
        let changed = self.changed_events(&common, &candidates).await?;
        let Some(current) = self.reads.workbench_snapshot(topic).await? else {
            return Ok(Vec::new());
        };
        if !members(&current, &viewers) {
            return Ok(Vec::new());
        }
        let common_current = common_snapshot(&current, &viewers);
        let mut impacts = BTreeMap::new();
        let mut result = Vec::new();
        for (session, turn) in candidates {
            if !known_turn_lineage(&current, &viewers, session, turn) {
                continue;
            }
            let impact = impacts.entry(session.state.session_id).or_insert_with(|| {
                super::ai_impact::AiImpact::evaluate(asker, &common_current, session)
            });
            if impact.is_stale(turn.answer_ref.content_id) {
                continue;
            }
            let mut answer: ideapot_wire::AiAnswerWire = serde_json::from_str(&turn.answer)
                .map_err(|_| PortError::Unavailable("answer unavailable".into()))?;
            answer.stale.clear();
            let own = session.state.owner_id == asker;
            if !own {
                super::sharing::filter_shared_answer(&mut answer, &common_current);
            }
            let since = changed.get(&turn.event_id);
            let mut changed_context = Vec::new();
            for record in &common_current.events {
                if !since.is_some_and(|ids| ids.contains(&record.header.event_id)) {
                    continue;
                }
                let kind = match &record.event {
                    DomainEvent::ClaimRecorded(_)
                    | DomainEvent::ClaimReviewed(_)
                    | DomainEvent::ClaimRelated(_) => Some(ReuseContextChangeWire::Claim),
                    DomainEvent::TopicInvariantProposed(_)
                    | DomainEvent::TopicInvariantRevised(_) => {
                        Some(ReuseContextChangeWire::Invariant)
                    }
                    DomainEvent::MaterialRegistered(_)
                    | DomainEvent::MaterialRevised(_)
                    | DomainEvent::MaterialWithdrawn(_)
                    | DomainEvent::MaterialAccessLost(_) => Some(ReuseContextChangeWire::Material),
                    _ => None,
                };
                if let Some(kind) = kind {
                    if !changed_context.contains(&kind) {
                        changed_context.push(kind);
                    }
                }
            }
            result.push(ReuseCandidateWire {
                session_id: session.state.session_id.to_string(),
                turn_id: turn.answer_ref.content_id.to_string(),
                source: if own {
                    ReuseSourceWire::Own
                } else {
                    ReuseSourceWire::Shared
                },
                author: if own {
                    "You".into()
                } else {
                    current
                        .handles
                        .get(&session.state.owner_id)
                        .cloned()
                        .unwrap_or_else(|| "Member".into())
                },
                question: turn.question.clone(),
                facilitation_mode: turn
                    .provenance
                    .as_ref()
                    .and_then(|provenance| provenance.facilitation_mode.clone()),
                answer,
                changed_context,
            });
        }
        Ok(result)
    }

    async fn changed_events(
        &self,
        snapshot: &WorkbenchSnapshot,
        candidates: &[(&AiSessionView, &SessionTurn)],
    ) -> Result<BTreeMap<Uuid, BTreeSet<Uuid>>, PortError> {
        if candidates.is_empty() {
            return Ok(BTreeMap::new());
        }
        let ids: BTreeSet<_> = snapshot
            .events
            .iter()
            .map(|record| record.header.event_id)
            .collect();
        let streams = snapshot
            .events
            .iter()
            .map(|record| record.header.stream_id)
            .chain(
                candidates
                    .iter()
                    .map(|(session, _)| session.state.session_id),
            )
            .collect();
        let scope = EventScope::Streams(streams);
        let turns: BTreeSet<_> = candidates.iter().map(|(_, turn)| turn.event_id).collect();
        let mut result: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
        let mut cursor = LedgerPosition::ZERO;
        loop {
            let page = self.ledger.load_events_after_global(cursor, &scope).await?;
            for event in &page.events {
                if event.cursor > snapshot.access.authorization_position {
                    break;
                }
                let id = event.recorded.header.event_id;
                if ids.contains(&id) {
                    for changed in result.values_mut() {
                        changed.insert(id);
                    }
                }
                if turns.contains(&id) {
                    result.entry(id).or_default();
                }
            }
            if page.watermark <= cursor || page.watermark >= snapshot.access.authorization_position
            {
                break;
            }
            cursor = page.watermark;
        }
        Ok(result)
    }
}

fn members(snapshot: &WorkbenchSnapshot, viewers: &BTreeSet<Uuid>) -> bool {
    viewers.iter().all(|viewer| {
        AccessService::<dyn AccessReadPort>::topic_decision(*viewer, &snapshot.access).allowed
    })
}

/// Unreadable intermediate turns are unknown lineage, not fresh leaves. Reject
/// them regardless of whether their sources have changed, so a later hidden
/// change cannot toggle the candidate's availability.
fn known_turn_lineage(
    snapshot: &WorkbenchSnapshot,
    viewers: &BTreeSet<Uuid>,
    session: &AiSessionView,
    candidate: &SessionTurn,
) -> bool {
    let mut pending = vec![candidate];
    let mut visited = BTreeSet::new();
    while let Some(turn) = pending.pop() {
        if !visited.insert(turn.event_id) {
            continue;
        }
        let Some(provenance) = &turn.provenance else {
            return false;
        };
        if provenance.output_id != turn.answer_ref
            || !viewers
                .iter()
                .all(|viewer| AnswerAccess::readable_by(*viewer, snapshot, session, turn))
        {
            return false;
        }
        pending.extend(session.turns.iter().filter(|source| {
            source.event_id != turn.event_id
                && (provenance.used_content.contains(&source.answer_ref)
                    || provenance.used_content.contains(&source.question_ref)
                    || provenance.used_event_ids.contains(&source.event_id))
        }));
    }
    true
}

/// Staleness and reasons only see the intersection of every reader's facts.
/// In particular, alignment, stance and agreement events are not interpreted.
fn common_snapshot(snapshot: &WorkbenchSnapshot, viewers: &BTreeSet<Uuid>) -> WorkbenchSnapshot {
    let materials: BTreeSet<_> = snapshot
        .events
        .iter()
        .filter_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(material)
                if viewers.iter().all(|viewer| {
                    AccessService::<dyn AccessReadPort>::material_visible(
                        *viewer, snapshot, material,
                    )
                }) =>
            {
                Some(material.material_id)
            }
            _ => None,
        })
        .collect();
    let material_shares: BTreeSet<_> = snapshot.events.iter().filter_map(|record| match &record.event {
        DomainEvent::ItemShared(share) if matches!(&share.item, SharedItem::Material { material_id } if materials.contains(material_id)) => Some(share.share_id),
        _ => None,
    }).collect();
    let events = snapshot
        .events
        .iter()
        .filter(|record| match &record.event {
            DomainEvent::MaterialRegistered(event) => materials.contains(&event.material_id),
            DomainEvent::MaterialRevised(event) => materials.contains(&event.material_id),
            DomainEvent::MaterialWithdrawn(event) => materials.contains(&event.material_id),
            DomainEvent::MaterialAccessLost(event) => materials.contains(&event.material_id),
            DomainEvent::ItemShared(event) => material_shares.contains(&event.share_id),
            DomainEvent::ShareStopped(event) => material_shares.contains(&event.share_id),
            DomainEvent::TopicContextAdvanced(event) => {
                event.material_id.is_none_or(|id| materials.contains(&id))
            }
            DomainEvent::ClaimRecorded(_)
            | DomainEvent::ClaimReviewed(_)
            | DomainEvent::ClaimRelated(_)
            | DomainEvent::TopicInvariantProposed(_)
            | DomainEvent::TopicInvariantRevised(_)
            | DomainEvent::ObjectionRaised(_)
            | DomainEvent::ObjectionResolved(_)
            | DomainEvent::ObjectionPositionMaintained(_) => true,
            _ => false,
        })
        .cloned()
        .collect();
    WorkbenchSnapshot {
        access: snapshot.access.clone(),
        events,
        handles: BTreeMap::new(),
        artifact_streams: BTreeMap::new(),
    }
}
