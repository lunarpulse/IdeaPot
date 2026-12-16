// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only, access-scoped reuse of existing AI turns. No command or model port.
use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::expert_exchange::ExpertExchangeStatus;
use ideapot_wire::{
    ExpertAnswerCandidateWire, ExpertAnswerSourceWire, ReuseCandidateWire, ReuseContextChangeWire,
    ReuseSourceWire,
};

use crate::{
    ports::realtime::EventScope, AccessReadPort, AccessService, AiSessionReadPort, AiSessionView,
    AnswerAccess, ContentRef, DomainEvent, LedgerPosition, LedgerReaderPort, PortError,
    SessionTurn, SharedItem, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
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
        self.collect(
            asker,
            recipients,
            topic,
            Some((&normalized, mode)),
            None,
            |judged| turn_wire(judged).map(Some),
        )
        .await
    }

    /// The answer reference an automatic question may reuse: the owner's own
    /// newest exact-normalized, mode-less AI answer that is fresh, or else the
    /// owner's own expert answer for that question, each only when visible to
    /// the owner alone right now and with no changed context since it was
    /// given (an expert answer also needs the current topic version). Judged
    /// by the same fresh reads as `find`/`find_expert_answers`; never returns a
    /// body and performs no write.
    pub async fn current_automatic_answer_ref(
        &self,
        owner: Uuid,
        topic: Uuid,
        question: &str,
    ) -> Result<Option<ContentRef>, PortError> {
        let normalized = normalize_question(question);
        if normalized.chars().count() < 3 {
            return Ok(None);
        }
        let turn = self
            .collect(
                owner,
                &[],
                topic,
                Some((&normalized, None)),
                None,
                |judged| {
                    Ok((judged.own && judged.changed_context.is_empty())
                        .then(|| judged.turn.answer_ref.clone()))
                },
            )
            .await?
            .pop();
        if turn.is_some() {
            return Ok(turn);
        }
        Ok(self
            .collect_expert(owner, &[], topic, Some(&normalized), None, |judged| {
                Ok((judged.version == judged.current.access.facts.version
                    && judged.changed_context.is_empty())
                .then(|| judged.entry.exchange.answer_ref.clone())
                .flatten())
            })
            .await?
            .pop())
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
            .collect(
                asker,
                recipients,
                topic,
                None,
                Some((session_id, turn_id)),
                |judged| turn_wire(judged).map(Some),
            )
            .await?
            .into_iter()
            .next())
    }

    async fn collect<T>(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        query: Option<(&str, Option<&str>)>,
        selected: Option<(Uuid, Uuid)>,
        mut project: impl FnMut(&JudgedTurn<'_>) -> Result<Option<T>, PortError>,
    ) -> Result<Vec<T>, PortError> {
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
        let boundaries: Vec<_> = candidates
            .iter()
            .map(|(session, turn)| (session.state.session_id, turn.event_id))
            .collect();
        let changed = self.changed_events(&common, &boundaries).await?;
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
            let judged = JudgedTurn {
                session,
                turn,
                own: session.state.owner_id == asker,
                current: &current,
                common: &common_current,
                changed_context: changed_kinds(&common_current, changed.get(&turn.event_id)),
            };
            if let Some(item) = project(&judged)? {
                result.push(item);
            }
        }
        Ok(result)
    }

    /// Earlier expert answers the asker and every chosen recipient may read,
    /// for the same normalized question. No command, charge or model call.
    pub async fn find_expert_answers(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        question: &str,
    ) -> Result<Vec<ExpertAnswerCandidateWire>, PortError> {
        let normalized = normalize_question(question);
        if normalized.chars().count() < 3 {
            return Ok(Vec::new());
        }
        self.collect_expert(
            asker,
            recipients,
            topic,
            Some(&normalized),
            None,
            |judged| expert_wire(asker, judged).map(Some),
        )
        .await
    }

    /// Fresh read of one answer. Withdrawn, declined, missing and no-longer-
    /// visible answers deliberately have the same unavailable result.
    pub async fn read_expert_answer(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        request_id: Uuid,
    ) -> Result<Option<ExpertAnswerCandidateWire>, PortError> {
        self.collect_expert(asker, recipients, topic, None, Some(request_id), |judged| {
            expert_wire(asker, judged).map(Some)
        })
        .await
        .map(|found| found.into_iter().next())
    }

    async fn collect_expert<T>(
        &self,
        asker: Uuid,
        recipients: &[Uuid],
        topic: Uuid,
        query: Option<&str>,
        selected: Option<Uuid>,
        mut project: impl FnMut(&JudgedExpert<'_>) -> Result<Option<T>, PortError>,
    ) -> Result<Vec<T>, PortError> {
        let viewers: BTreeSet<_> = recipients.iter().copied().chain([asker]).collect();
        let Some(snapshot) = self.reads.workbench_snapshot(topic).await? else {
            return Ok(Vec::new());
        };
        if !members(&snapshot, &viewers) {
            return Ok(Vec::new());
        }
        let exchanges = self.sessions.expert_exchanges_for(topic, asker).await?;
        let readable = |facts: &ideapot_domain::access::TopicAccessFacts,
                        entry: &crate::ExpertExchangeEntry| {
            viewers.iter().all(|viewer| {
                [entry.requester_id, entry.request.recipient_id].contains(viewer)
                    && AccessService::<dyn AccessReadPort>::expert_request_visible(
                        *viewer,
                        facts,
                        entry.requester_id,
                        entry.request.recipient_id,
                    )
                    && AccessService::<dyn AccessReadPort>::expert_response_visible(
                        *viewer,
                        facts,
                        entry.requester_id,
                        entry.request.recipient_id,
                    )
            })
        };
        let candidates: Vec<_> = exchanges
            .entries
            .iter()
            .filter(|entry| {
                entry.topic_id == topic
                    && entry.exchange.status == ExpertExchangeStatus::Answered
                    && entry.exchange.responder_id == Some(entry.request.recipient_id)
                    && entry.exchange.answer.is_some()
                    && entry.exchange.responded_event_id.is_some()
                    && selected.is_none_or(|id| id == entry.request.request_id)
                    && query
                        .is_none_or(|query| normalize_question(&entry.request.question) == query)
                    && readable(&snapshot.access.facts, entry)
            })
            .collect();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let common = common_snapshot(&snapshot, &viewers);
        let boundaries: Vec<_> = candidates
            .iter()
            .filter_map(|entry| {
                entry
                    .exchange
                    .responded_event_id
                    .map(|boundary| (entry.request.request_id, boundary))
            })
            .collect();
        let changed = self.changed_events(&common, &boundaries).await?;
        // Grants or removals may have landed while the exchanges were read;
        // decide again against a fresh snapshot before returning any body.
        let Some(current) = self.reads.workbench_snapshot(topic).await? else {
            return Ok(Vec::new());
        };
        if !members(&current, &viewers) {
            return Ok(Vec::new());
        }
        let common_current = common_snapshot(&current, &viewers);
        let mut result = Vec::new();
        for entry in candidates {
            if !readable(&current.access.facts, entry) {
                continue;
            }
            let (Some(version), Some(boundary)) = (
                entry.exchange.context_topic_version,
                entry.exchange.responded_event_id,
            ) else {
                continue;
            };
            let judged = JudgedExpert {
                entry,
                version,
                current: &current,
                changed_context: changed_kinds(&common_current, changed.get(&boundary)),
            };
            if let Some(item) = project(&judged)? {
                result.push(item);
            }
        }
        Ok(result)
    }

    /// For each `(stream, boundary event)`, the authorized context events
    /// recorded after the boundary. The extra stream is loaded so the boundary
    /// event itself can be located.
    async fn changed_events(
        &self,
        snapshot: &WorkbenchSnapshot,
        boundaries: &[(Uuid, Uuid)],
    ) -> Result<BTreeMap<Uuid, BTreeSet<Uuid>>, PortError> {
        if boundaries.is_empty() {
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
            .chain(boundaries.iter().map(|(stream, _)| *stream))
            .collect();
        let scope = EventScope::Streams(streams);
        let turns: BTreeSet<_> = boundaries.iter().map(|(_, boundary)| *boundary).collect();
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

/// An AI turn that passed every authorization, lineage and staleness rule,
/// borrowed so callers project only what they need.
struct JudgedTurn<'x> {
    session: &'x AiSessionView,
    turn: &'x SessionTurn,
    own: bool,
    current: &'x WorkbenchSnapshot,
    common: &'x WorkbenchSnapshot,
    changed_context: Vec<ReuseContextChangeWire>,
}

/// An expert answer that passed the fresh viewer checks.
struct JudgedExpert<'x> {
    entry: &'x crate::ExpertExchangeEntry,
    version: u64,
    current: &'x WorkbenchSnapshot,
    changed_context: Vec<ReuseContextChangeWire>,
}

fn turn_wire(judged: &JudgedTurn<'_>) -> Result<ReuseCandidateWire, PortError> {
    let (session, turn) = (judged.session, judged.turn);
    let mut answer: ideapot_wire::AiAnswerWire = serde_json::from_str(&turn.answer)
        .map_err(|_| PortError::Unavailable("answer unavailable".into()))?;
    answer.stale.clear();
    if !judged.own {
        super::sharing::filter_shared_answer(&mut answer, judged.common);
    }
    Ok(ReuseCandidateWire {
        session_id: session.state.session_id.to_string(),
        turn_id: turn.answer_ref.content_id.to_string(),
        source: if judged.own {
            ReuseSourceWire::Own
        } else {
            ReuseSourceWire::Shared
        },
        author: if judged.own {
            "You".into()
        } else {
            judged
                .current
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
        changed_context: judged.changed_context.clone(),
    })
}

fn expert_wire(
    asker: Uuid,
    judged: &JudgedExpert<'_>,
) -> Result<ExpertAnswerCandidateWire, PortError> {
    let entry = judged.entry;
    let name = |member: Uuid| {
        if member == asker {
            "You".to_owned()
        } else {
            judged
                .current
                .handles
                .get(&member)
                .cloned()
                .unwrap_or_else(|| "Member".into())
        }
    };
    let answer = entry
        .exchange
        .answer
        .clone()
        .ok_or_else(|| PortError::Unavailable("answer unavailable".into()))?;
    Ok(ExpertAnswerCandidateWire {
        request_id: entry.request.request_id.to_string(),
        source: if entry.requester_id == asker {
            ExpertAnswerSourceWire::AnswerToYou
        } else {
            ExpertAnswerSourceWire::YourAnswer
        },
        author: name(entry.request.recipient_id),
        requester: name(entry.requester_id),
        question: entry.request.question.clone(),
        answer,
        context_topic_version: judged.version,
        changed_context: judged.changed_context.clone(),
    })
}

/// The visible change categories among the common facts recorded after a
/// boundary; never identities or counts.
fn changed_kinds(
    common: &WorkbenchSnapshot,
    since: Option<&BTreeSet<Uuid>>,
) -> Vec<ReuseContextChangeWire> {
    let mut changed_context = Vec::new();
    for record in &common.events {
        if !since.is_some_and(|ids| ids.contains(&record.header.event_id)) {
            continue;
        }
        let kind = match &record.event {
            DomainEvent::ClaimRecorded(_)
            | DomainEvent::ClaimReviewed(_)
            | DomainEvent::ClaimRelated(_) => Some(ReuseContextChangeWire::Claim),
            DomainEvent::TopicInvariantProposed(_) | DomainEvent::TopicInvariantRevised(_) => {
                Some(ReuseContextChangeWire::Invariant)
            }
            DomainEvent::MaterialRegistered(_)
            | DomainEvent::MaterialRevised(_)
            | DomainEvent::MaterialWithdrawn(_)
            | DomainEvent::MaterialDeletionRequested(_)
            | DomainEvent::MaterialAccessLost(_)
            | DomainEvent::MaterialAccessRestored(_) => Some(ReuseContextChangeWire::Material),
            _ => None,
        };
        if let Some(kind) = kind {
            if !changed_context.contains(&kind) {
                changed_context.push(kind);
            }
        }
    }
    changed_context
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
            DomainEvent::MaterialDeletionRequested(event) => materials.contains(&event.material_id),
            DomainEvent::MaterialAccessLost(event) => materials.contains(&event.material_id),
            DomainEvent::MaterialAccessRestored(event) => materials.contains(&event.material_id),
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
