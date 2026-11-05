// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only, viewer-authorized explanations of existing context-change causes.
use std::collections::{BTreeMap, BTreeSet};

use super::workbench::{state_label, WorkbenchError};
use crate::{
    AccessReadPort, AccessService, ChangeCause, ChangeCauseKind, ChangeTarget, ContentStorePort,
    DomainEvent, RecordedPremiseChange, Uuid, WorkbenchSnapshot,
};

pub(crate) const GENERIC_REASON: &str = "Topic context changed — review your understanding again.";

pub(crate) struct ContextCause {
    cause: ChangeCause,
    pub(crate) topic_version: u64,
    valid: bool,
    /// The verified premise change a `PremiseChanged` cause explains.
    premise: Option<RecordedPremiseChange>,
}

impl ContextCause {
    /// The event that made the context change; an identity, never shown.
    pub(crate) fn event_id(&self) -> Uuid {
        self.cause.event_id
    }

    pub(crate) fn cause(&self) -> &ChangeCause {
        &self.cause
    }

    pub(crate) fn valid(&self) -> bool {
        self.valid
    }
}

/// Topic context advances cover changes after the first invalidation, whose
/// alignment stream deliberately does not receive repeated invalidations.
/// `premise_changes` are this snapshot's [`super::premise::recorded_changes`],
/// folded once per read by the caller.
pub(crate) fn causes_since(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    premise_changes: &[RecordedPremiseChange],
    since: u64,
    alignment: Option<Uuid>,
) -> Vec<ContextCause> {
    let topic = snapshot.access.facts.topic_id;
    let mut version = 0;
    // One cause per (source event, kind): a premise advance and the direct
    // cause of the same source event are separate reasons. `ChangeCauseKind`
    // has no order, so each source event keeps its causes' indices.
    let mut seen: BTreeMap<Uuid, Vec<usize>> = BTreeMap::new();
    let mut causes: Vec<ContextCause> = Vec::new();
    for record in &snapshot.events {
        if record.header.stream_id == topic {
            version += 1;
        }
        let cause = match &record.event {
            DomainEvent::TopicContextAdvanced(event)
                if record.header.stream_id == topic
                    && event.topic_id == topic
                    && version > since
                    && version <= snapshot.access.facts.version =>
            {
                event
                    .cause
                    .clone()
                    .map(|cause| (cause, event.material_id, event.material_version, version))
            }
            DomainEvent::TopicInvariantRevised(event)
                if record.header.stream_id == topic
                    && event.topic_id == topic
                    && version > since
                    && version <= snapshot.access.facts.version =>
            {
                Some((
                    ChangeCause {
                        kind: ChangeCauseKind::InvariantRevised,
                        target: ChangeTarget::Invariant {
                            id: event.invariant_id,
                        },
                        event_id: record.header.event_id,
                    },
                    None,
                    None,
                    version,
                ))
            }
            DomainEvent::AlignmentInvalidated(event)
                if alignment == Some(event.alignment_id)
                    && event.topic_id == topic
                    && event.topic_version > since =>
            {
                event.cause.clone().map(|cause| {
                    (
                        cause,
                        event.material_id,
                        event.material_version,
                        event.topic_version,
                    )
                })
            }
            _ => None,
        };
        if let Some((cause, material_id, material_version, topic_version)) = cause {
            let premise = premise_change(
                viewer,
                snapshot,
                premise_changes,
                &cause,
                material_id,
                material_version,
            )
            .cloned();
            let valid = if cause.kind == ChangeCauseKind::PremiseChanged {
                premise.is_some()
            } else {
                valid_cause(
                    viewer,
                    snapshot,
                    premise_changes,
                    &cause,
                    material_id,
                    material_version,
                )
            };
            let indices = seen.entry(cause.event_id).or_default();
            if let Some(&index) = indices
                .iter()
                .find(|&&index| causes[index].cause.kind == cause.kind)
            {
                // Every explicit carrier must verify; a valid duplicate cannot
                // turn a malformed topic/alignment reaction into a specific reason.
                let entry: &mut ContextCause = &mut causes[index];
                entry.valid &= valid;
            } else {
                indices.push(causes.len());
                causes.push(ContextCause {
                    cause,
                    topic_version,
                    valid,
                    premise,
                });
            }
        }
    }
    // A source event has at most one direct (non-premise) cause kind.
    // Carriers naming several direct kinds for one source are malformed:
    // they coalesce into the earliest one, which falls back to the generic
    // reason. A premise cause of the same source stays its own reason.
    let mut dropped = BTreeSet::new();
    for indices in seen.values() {
        let direct: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&index| causes[index].cause.kind != ChangeCauseKind::PremiseChanged)
            .collect();
        if let [first, second, rest @ ..] = direct.as_slice() {
            causes[*first].valid = false;
            dropped.insert(*second);
            dropped.extend(rest.iter().copied());
        }
    }
    if !dropped.is_empty() {
        let mut index = 0;
        causes.retain(|_| {
            let keep = !dropped.contains(&index);
            index += 1;
            keep
        });
    }
    causes
}

/// A material cause must match its exact source, target, stream and topic, and
/// the registration must still be visible at this read's authorization snapshot.
pub(crate) fn material_source<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(
    &'a ideapot_domain::source::MaterialRegistered,
    &'a crate::RecordedDomainEvent,
)> {
    let ChangeTarget::Material { id } = cause.target else {
        return None;
    };
    let topic = snapshot.access.facts.topic_id;
    let material = snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(event)
                if record.header.stream_id == id
                    && event.material_id == id
                    && event.topic_id == topic =>
            {
                Some(event)
            }
            _ => None,
        })?;
    if !AccessService::<dyn AccessReadPort>::material_visible(viewer, snapshot, material) {
        return None;
    }
    let source = snapshot.events.iter().find(|record| {
        record.header.event_id == cause.event_id
            && record.header.stream_id == id
            && match (&record.event, cause.kind) {
                (DomainEvent::MaterialRevised(event), ChangeCauseKind::MaterialRevised) => {
                    event.material_id == id && event.topic_id == topic
                }
                (DomainEvent::MaterialWithdrawn(event), ChangeCauseKind::MaterialWithdrawn) => {
                    event.material_id == id && event.topic_id == topic
                }
                (DomainEvent::MaterialAccessLost(event), ChangeCauseKind::MaterialAccessLost) => {
                    event.material_id == id && event.topic_id == topic
                }
                _ => false,
            }
    })?;
    Some((material, source))
}

/// A scope cause names the accepted resolution and the original objection on
/// this topic's dedicated stream. These are member-visible team records, so
/// validation is independent of which current member is reading them.
pub(crate) fn scope_objection_source<'a>(
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(
    &'a ideapot_domain::topic::scope_objection::ScopeObjectionRaised,
    &'a crate::RecordedDomainEvent,
)> {
    use ideapot_domain::topic::scope_objection::{
        scope_objection_stream_id, ScopeObjectionEvent, ScopeOutcome,
    };
    if cause.kind != ChangeCauseKind::ParticipationScopeAccepted {
        return None;
    }
    let ChangeTarget::ScopeObjection { id } = cause.target else {
        return None;
    };
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = scope_objection_stream_id(topic_id);
    let (index, source, resolved) =
        snapshot
            .events
            .iter()
            .enumerate()
            .find_map(|(index, record)| match &record.event {
                DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(event))
                    if record.header.event_id == cause.event_id
                        && record.header.stream_id == stream_id
                        && event.topic_id == topic_id
                        && event.outcome == ScopeOutcome::Accepted =>
                {
                    Some((index, record, event))
                }
                _ => None,
            })?;
    let raised = snapshot.events[..index]
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionRaised(event))
                if record.header.stream_id == stream_id
                    && event.topic_id == topic_id
                    && event.objection == resolved.objection
                    && event.objection_id == id =>
            {
                Some(event)
            }
            _ => None,
        })?;
    Some((raised, source))
}

/// A client-statement cause names a statement on this topic's relay stream
/// that marked existing records as changed. Only current members get its
/// reason; anyone else, and any forged carrier, gets the generic sentence.
pub(crate) fn client_statement_source<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(
    &'a ideapot_domain::client_relay::ClientStatementRecorded,
    &'a crate::RecordedDomainEvent,
)> {
    use ideapot_domain::client_relay::{client_relay_stream_id, context_cause, ClientRelayEvent};
    if cause.kind != ChangeCauseKind::ClientStatementRecorded
        || !snapshot.access.facts.members.contains(&viewer)
    {
        return None;
    }
    let ChangeTarget::ClientStatement { id } = cause.target else {
        return None;
    };
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = client_relay_stream_id(topic_id);
    snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event))
                if record.header.event_id == cause.event_id
                    && record.header.stream_id == stream_id
                    && event.statement_id == id
                    && event.topic_id == topic_id
                    && event
                        .changes
                        .as_ref()
                        .is_some_and(|changes| !changes.is_empty())
                    && context_cause(record.header.event_id, event).as_ref() == Some(cause) =>
            {
                Some((event, record))
            }
            _ => None,
        })
}

/// `premise_changes` are this snapshot's [`super::premise::recorded_changes`],
/// folded once per read by the caller.
pub(crate) fn valid_cause(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    premise_changes: &[RecordedPremiseChange],
    cause: &ChangeCause,
    material_id: Option<Uuid>,
    material_version: Option<u64>,
) -> bool {
    match cause.kind {
        ChangeCauseKind::MaterialRevised
        | ChangeCauseKind::MaterialWithdrawn
        | ChangeCauseKind::MaterialAccessLost => {
            let Some((material, source)) = material_source(viewer, snapshot, cause) else {
                return false;
            };
            if material_id != Some(material.material_id) {
                return false;
            }
            let mut version = 1;
            for record in &snapshot.events {
                if record.header.stream_id == material.material_id {
                    if let DomainEvent::MaterialRevised(event) = &record.event {
                        if event.material_id == material.material_id
                            && event.topic_id == material.topic_id
                        {
                            version = event.version;
                        }
                    }
                }
                if record.header.event_id == source.header.event_id {
                    break;
                }
            }
            material_version == Some(version)
        }
        ChangeCauseKind::ClaimCorrected => {
            material_id.is_none()
                && material_version.is_none()
                && super::ai_impact::authorized_claim_correction(viewer, snapshot, cause).is_some()
        }
        ChangeCauseKind::InvariantRevised => {
            material_id.is_none()
                && material_version.is_none()
                && super::ai_impact::authorized_invariant_revision(viewer, snapshot, cause)
                    .is_some()
        }
        ChangeCauseKind::ParticipationScopeAccepted => {
            material_id.is_none()
                && material_version.is_none()
                && scope_objection_source(snapshot, cause).is_some()
        }
        ChangeCauseKind::ClientStatementRecorded => {
            material_id.is_none()
                && material_version.is_none()
                && client_statement_source(viewer, snapshot, cause).is_some()
        }
        ChangeCauseKind::PremiseChanged => premise_change(
            viewer,
            snapshot,
            premise_changes,
            cause,
            material_id,
            material_version,
        )
        .is_some(),
    }
}

/// A premise cause carries no material and must match a verified premise
/// change of this topic; only current members get a premise reason. Any
/// other cause has no premise change.
fn premise_change<'a>(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    changes: &'a [RecordedPremiseChange],
    cause: &ChangeCause,
    material_id: Option<Uuid>,
    material_version: Option<u64>,
) -> Option<&'a RecordedPremiseChange> {
    if cause.kind != ChangeCauseKind::PremiseChanged
        || material_id.is_some()
        || material_version.is_some()
        || !snapshot.access.facts.members.contains(&viewer)
    {
        return None;
    }
    changes.iter().find(|change| &change.cause == cause)
}

pub(crate) fn excerpt(body: &str) -> String {
    let mut chars = body.chars();
    let mut text: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

async fn resolve(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    context: &ContextCause,
) -> Result<Option<String>, WorkbenchError> {
    let cause = &context.cause;
    match cause.kind {
        ChangeCauseKind::MaterialRevised
        | ChangeCauseKind::MaterialWithdrawn
        | ChangeCauseKind::MaterialAccessLost => {
            let Some((material, source)) = material_source(viewer, snapshot, cause) else {
                return Ok(None);
            };
            let Some(title) = content.get(&material.title).await? else {
                return Ok(None);
            };
            let (action, reason) = match &source.event {
                DomainEvent::MaterialRevised(event) => (
                    format!(
                        "changed from v{} to v{}",
                        event.version.saturating_sub(1),
                        event.version
                    ),
                    &event.reason,
                ),
                DomainEvent::MaterialWithdrawn(event) => ("was withdrawn".into(), &event.reason),
                DomainEvent::MaterialAccessLost(event) => {
                    ("has an unavailable original location".into(), &event.reason)
                }
                _ => return Ok(None),
            };
            let Some(reason) = content.get(reason).await? else {
                return Ok(None);
            };
            let mut topic_version = 0;
            let mut changed_at = None;
            for record in &snapshot.events {
                if record.header.stream_id == snapshot.access.facts.topic_id {
                    topic_version += 1;
                    if matches!(&record.event, DomainEvent::TopicContextAdvanced(event)
                        if event.topic_id == snapshot.access.facts.topic_id
                            && event.cause.as_ref() == Some(cause))
                    {
                        changed_at = Some(topic_version);
                        break;
                    }
                }
                if let DomainEvent::AlignmentInvalidated(event) = &record.event {
                    if event.topic_id == snapshot.access.facts.topic_id
                        && event.cause.as_ref() == Some(cause)
                    {
                        changed_at = Some(event.topic_version);
                    }
                }
            }
            let Some(topic_version) = changed_at else {
                return Ok(None);
            };
            Ok(Some(format!("No longer current: “{title}” {action} at Topic v{topic_version}. Reason: {reason}.")))
        }
        ChangeCauseKind::ClaimCorrected => {
            let Some((index, record)) =
                super::ai_impact::authorized_claim_correction(viewer, snapshot, cause)
            else {
                return Ok(None);
            };
            let DomainEvent::ClaimReviewed(review) = &record.event else {
                return Ok(None);
            };
            let mut body = None;
            let mut previous = None;
            for record in &snapshot.events[..index] {
                if record.header.stream_id != review.claim_id {
                    continue;
                }
                match &record.event {
                    DomainEvent::ClaimRecorded(event)
                        if event.claim_id == review.claim_id
                            && event.topic_id == review.topic_id =>
                    {
                        body = Some(&event.body);
                        previous = Some(event.state);
                    }
                    DomainEvent::ClaimReviewed(event)
                        if event.claim_id == review.claim_id
                            && event.topic_id == review.topic_id =>
                    {
                        previous = Some(event.state)
                    }
                    _ => {}
                }
            }
            let (Some(body), Some(previous)) = (body, previous) else {
                return Ok(None);
            };
            let Some(body) = content.get(body).await? else {
                return Ok(None);
            };
            Ok(Some(format!(
                "A claim was corrected after an objection: “{}” {} → {}",
                excerpt(&body),
                state_label(previous),
                state_label(review.state)
            )))
        }
        ChangeCauseKind::InvariantRevised => {
            let Some((index, record)) =
                super::ai_impact::authorized_invariant_revision(viewer, snapshot, cause)
            else {
                return Ok(None);
            };
            let DomainEvent::TopicInvariantRevised(revision) = &record.event else {
                return Ok(None);
            };
            let mut version = 0;
            for record in &snapshot.events[..=index] {
                if record.header.stream_id != revision.topic_id {
                    continue;
                }
                match &record.event {
                    DomainEvent::TopicInvariantProposed(event)
                        if event.topic_id == revision.topic_id
                            && event.invariant_id == revision.invariant_id =>
                    {
                        version = 1
                    }
                    DomainEvent::TopicInvariantRevised(event)
                        if event.topic_id == revision.topic_id
                            && event.invariant_id == revision.invariant_id
                            && version > 0 =>
                    {
                        version += 1
                    }
                    _ => {}
                }
            }
            if version < 2 {
                return Ok(None);
            }
            let Some(statement) = content.get(&revision.statement).await? else {
                return Ok(None);
            };
            Ok(Some(format!(
                "Invariant “{}” was revised to v{version}",
                excerpt(&statement)
            )))
        }
        ChangeCauseKind::ParticipationScopeAccepted => {
            let Some((raised, _)) = scope_objection_source(snapshot, cause) else {
                return Ok(None);
            };
            Ok(Some(format!(
                "Participation scope changed: {} became a related member at Topic v{} after participation objection {} was accepted.",
                super::member_name(snapshot, raised.objector),
                context.topic_version,
                raised.objection
            )))
        }
        ChangeCauseKind::ClientStatementRecorded => {
            let Some((statement, _)) = client_statement_source(viewer, snapshot, cause) else {
                return Ok(None);
            };
            // The quote stays on S-11/S-09; a reason sentence never carries it.
            Ok(Some(format!(
                "Client statement {} recorded by {} changed the existing context at Topic v{}.",
                statement.statement,
                super::member_name(snapshot, statement.recorder),
                context.topic_version
            )))
        }
        ChangeCauseKind::PremiseChanged => match &context.premise {
            Some(change) => super::premise::change_text(viewer, snapshot, content, change).await,
            None => Ok(None),
        },
    }
}

pub(crate) async fn reasons(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    causes: &[ContextCause],
) -> Result<Vec<String>, WorkbenchError> {
    let mut result = Vec::with_capacity(causes.len());
    for cause in causes {
        let reason = if cause.valid {
            resolve(viewer, snapshot, content, cause).await?
        } else {
            None
        };
        result.push(reason.unwrap_or_else(|| GENERIC_REASON.into()));
    }
    Ok(result)
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    use crate::{
        canonicalize, Actor, ActorKind, ContentRef, EventHeader, LedgerPosition,
        RecordedDomainEvent, TopicAccessFacts, TopicAccessSnapshot,
    };
    use ideapot_domain::topic::scope_objection::{
        scope_objection_stream_id, ScopeObjectionEvent, ScopeObjectionRaised,
        ScopeObjectionResolved, ScopeOutcome,
    };

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn recorded(event_id: Uuid, event: ScopeObjectionEvent) -> RecordedDomainEvent {
        let event = DomainEvent::ScopeObjection(event);
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(2).to_string(),
                },
                recorded_at: 100,
                stream_id: scope_objection_stream_id(id(1)),
                payload: canonicalize(&event),
            },
            event,
        }
    }

    fn fixture() -> (WorkbenchSnapshot, ChangeCause) {
        let reference = ContentRef {
            content_id: id(5),
            version: 1,
        };
        let snapshot = WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(1),
                    members: BTreeSet::from([id(2)]),
                    related: BTreeSet::new(),
                    version: 8,
                },
                authorization_position: LedgerPosition(10),
            },
            events: vec![
                recorded(
                    id(6),
                    ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
                        objection: 1,
                        objection_id: id(4),
                        topic_id: id(1),
                        topic_version: 6,
                        objector: id(2),
                        impact: reference.clone(),
                        reason: reference,
                    }),
                ),
                recorded(
                    id(7),
                    ScopeObjectionEvent::ScopeObjectionResolved(ScopeObjectionResolved {
                        objection: 1,
                        topic_id: id(1),
                        topic_version: 6,
                        outcome: ScopeOutcome::Accepted,
                        judgments: Vec::new(),
                    }),
                ),
            ],
            handles: BTreeMap::from([(id(2), "objector".into())]),
            artifact_streams: BTreeMap::new(),
        };
        let cause = ChangeCause {
            kind: ChangeCauseKind::ParticipationScopeAccepted,
            target: ChangeTarget::ScopeObjection { id: id(4) },
            event_id: id(7),
        };
        (snapshot, cause)
    }

    #[tokio::test]
    async fn accepted_scope_reason_is_viewer_independent_and_uses_the_carrier_version() {
        let (snapshot, cause) = fixture();
        assert!(valid_cause(id(2), &snapshot, &[], &cause, None, None));
        assert!(valid_cause(id(99), &snapshot, &[], &cause, None, None));
        assert!(!valid_cause(
            id(2),
            &snapshot,
            &[],
            &cause,
            Some(id(5)),
            None
        ));
        assert!(!valid_cause(id(2), &snapshot, &[], &cause, None, Some(1)));
        let context = ContextCause {
            cause,
            topic_version: 8,
            valid: true,
            premise: None,
        };
        let content = crate::testkit::commit_memory::MemoryCommitPort::default();
        for viewer in [id(2), id(99)] {
            assert_eq!(
                resolve(viewer, &snapshot, &content, &context).await.unwrap(),
                Some("Participation scope changed: objector became a related member at Topic v8 after participation objection 1 was accepted.".into())
            );
        }
    }

    #[test]
    fn scope_cause_rejects_wrong_identity_stream_topic_outcome_and_raise_order() {
        let (snapshot, cause) = fixture();
        for changed in [
            ChangeCause {
                event_id: id(99),
                ..cause.clone()
            },
            ChangeCause {
                target: ChangeTarget::ScopeObjection { id: id(99) },
                ..cause.clone()
            },
            ChangeCause {
                target: ChangeTarget::Decision { id: id(4) },
                ..cause.clone()
            },
            ChangeCause {
                kind: ChangeCauseKind::PremiseChanged,
                ..cause.clone()
            },
        ] {
            assert!(scope_objection_source(&snapshot, &changed).is_none());
        }
        for index in 0..2 {
            let mut wrong_stream = snapshot.clone();
            wrong_stream.events[index].header.stream_id = id(99);
            assert!(scope_objection_source(&wrong_stream, &cause).is_none());
        }
        let mut reversed = snapshot.clone();
        reversed.events.reverse();
        assert!(scope_objection_source(&reversed, &cause).is_none());
        for index in 0..2 {
            let mut changed = snapshot.clone();
            match &mut changed.events[index].event {
                DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionRaised(event)) => {
                    event.topic_id = id(99);
                }
                DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(event)) => {
                    event.topic_id = id(99);
                }
                _ => unreachable!(),
            }
            assert!(scope_objection_source(&changed, &cause).is_none());
        }
        let mut rejected = snapshot;
        if let DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(event)) =
            &mut rejected.events[1].event
        {
            event.outcome = ScopeOutcome::Rejected;
        }
        assert!(scope_objection_source(&rejected, &cause).is_none());
    }
}

#[cfg(test)]
mod client_statement_tests {
    use super::*;
    use crate::{
        canonicalize, Actor, ActorKind, ContentRef, EventHeader, LedgerPosition,
        RecordedDomainEvent, TopicAccessFacts, TopicAccessSnapshot,
    };
    use ideapot_domain::{
        client_relay::{
            client_relay_stream_id, context_cause, ClientChannel, ClientContextTarget,
            ClientRelayEvent, ClientStatementKind, ClientStatementRecorded,
        },
        topic::TopicContextAdvanced,
    };

    const STATEMENT: usize = 0;
    const CARRIER: usize = 1;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn recorded(event_id: Uuid, stream_id: Uuid, event: DomainEvent) -> RecordedDomainEvent {
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(2).to_string(),
                },
                recorded_at: 100,
                stream_id,
                payload: canonicalize(&event),
            },
            event,
        }
    }

    fn statement(snapshot: &mut WorkbenchSnapshot) -> &mut ClientStatementRecorded {
        match &mut snapshot.events[STATEMENT].event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
            _ => unreachable!(),
        }
    }

    /// A marked statement on the relay stream and its topic-stream carrier at
    /// Topic v1, with recorder id(2) the only current member.
    fn fixture() -> (WorkbenchSnapshot, ChangeCause) {
        let reference = ContentRef {
            content_id: id(5),
            version: 1,
        };
        let statement = ClientStatementRecorded {
            statement: 1,
            statement_id: id(3),
            topic_id: id(1),
            topic_version: 0,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: reference.clone(),
            speaker: reference,
            channel: ClientChannel::Meeting,
            source_time_micros: 0,
            recorder: id(2),
            changes: Some(vec![ClientContextTarget::Claim {
                id: id(8),
                version: 1,
            }]),
        };
        let cause = context_cause(id(7), &statement).expect("a marked statement has a cause");
        let snapshot = WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(1),
                    members: BTreeSet::from([id(2)]),
                    related: BTreeSet::new(),
                    version: 1,
                },
                authorization_position: LedgerPosition(10),
            },
            events: vec![
                recorded(
                    id(7),
                    client_relay_stream_id(id(1)),
                    DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(statement)),
                ),
                recorded(
                    id(11),
                    id(1),
                    DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                        schema_version: 1,
                        topic_id: id(1),
                        material_id: None,
                        material_version: None,
                        cause: Some(cause.clone()),
                        advanced_by: id(2),
                    }),
                ),
            ],
            handles: BTreeMap::from([(id(2), "recorder".into())]),
            artifact_streams: BTreeMap::new(),
        };
        (snapshot, cause)
    }

    async fn reason_for(viewer: Uuid, snapshot: &WorkbenchSnapshot) -> Vec<String> {
        let causes = causes_since(viewer, snapshot, &[], 0, None);
        let content = crate::testkit::commit_memory::MemoryCommitPort::default();
        reasons(viewer, snapshot, &content, &causes).await.unwrap()
    }

    #[tokio::test]
    async fn member_reads_the_statement_sentence_at_the_carrier_version_without_the_quote() {
        let (snapshot, cause) = fixture();
        assert!(valid_cause(id(2), &snapshot, &[], &cause, None, None));
        assert!(!valid_cause(
            id(2),
            &snapshot,
            &[],
            &cause,
            Some(id(8)),
            None
        ));
        assert!(!valid_cause(id(2), &snapshot, &[], &cause, None, Some(1)));
        let causes = causes_since(id(2), &snapshot, &[], 0, None);
        assert_eq!(causes.len(), 1);
        assert_eq!(causes[0].cause(), &cause);
        assert_eq!(causes[0].topic_version, 1);
        assert!(causes[0].valid());
        assert_eq!(
            reason_for(id(2), &snapshot).await,
            vec![
                "Client statement 1 recorded by recorder changed the existing context at Topic v1."
                    .to_owned()
            ]
        );
    }

    #[tokio::test]
    async fn a_viewer_who_is_not_a_current_member_gets_the_generic_reason() {
        let (snapshot, cause) = fixture();
        assert!(client_statement_source(id(99), &snapshot, &cause).is_none());
        assert!(!valid_cause(id(99), &snapshot, &[], &cause, None, None));
        assert_eq!(
            reason_for(id(99), &snapshot).await,
            vec![GENERIC_REASON.to_owned()]
        );
    }

    #[tokio::test]
    async fn forged_carriers_and_sources_fall_back_to_the_generic_reason() {
        let (snapshot, cause) = fixture();
        assert!(client_statement_source(id(2), &snapshot, &cause).is_some());
        for changed in [
            ChangeCause {
                event_id: id(99),
                ..cause.clone()
            },
            ChangeCause {
                target: ChangeTarget::ClientStatement { id: id(99) },
                ..cause.clone()
            },
            ChangeCause {
                target: ChangeTarget::Claim { id: id(3) },
                ..cause.clone()
            },
            ChangeCause {
                kind: ChangeCauseKind::ClaimCorrected,
                ..cause.clone()
            },
        ] {
            assert!(client_statement_source(id(2), &snapshot, &changed).is_none());
            let mut forged = snapshot.clone();
            if let DomainEvent::TopicContextAdvanced(event) = &mut forged.events[CARRIER].event {
                event.cause = Some(changed);
            }
            assert_eq!(
                reason_for(id(2), &forged).await,
                vec![GENERIC_REASON.to_owned()]
            );
        }
        let mut wrong_stream = snapshot.clone();
        wrong_stream.events[STATEMENT].header.stream_id = id(99);
        let mut other_topic = snapshot.clone();
        statement(&mut other_topic).topic_id = id(99);
        let mut unmarked = snapshot.clone();
        statement(&mut unmarked).changes = None;
        let mut empty = snapshot.clone();
        statement(&mut empty).changes = Some(Vec::new());
        let mut other_statement = snapshot;
        statement(&mut other_statement).statement_id = id(99);
        for forged in [wrong_stream, other_topic, unmarked, empty, other_statement] {
            assert!(client_statement_source(id(2), &forged, &cause).is_none());
            assert!(!valid_cause(id(2), &forged, &[], &cause, None, None));
            assert_eq!(
                reason_for(id(2), &forged).await,
                vec![GENERIC_REASON.to_owned()]
            );
        }
    }
}
