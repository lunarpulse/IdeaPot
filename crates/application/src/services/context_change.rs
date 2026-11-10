// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The same-batch context advance every cause writer that changes the
//! topic's decision context shares: the caused `TopicContextAdvanced` (topic
//! +1, no material) followed by the reconsideration reaction's streams and
//! events, all caused by the one source event the command writes first.
use super::reconsideration::{react, ReconsiderationReactionInput};
use super::topic_command::TopicCommandPorts;
use super::workbench::WorkbenchError;
use crate::{ChangeCause, DomainEvent, ExpectedStreamVersion, Uuid, WorkbenchSnapshot};
use ideapot_domain::topic::{self, AdvanceTopicContext, TopicWorkbenchState};

/// One event of a judged batch with its header identity.
pub(crate) struct Pending {
    pub(crate) event_id: Uuid,
    pub(crate) stream_id: Uuid,
    pub(crate) causation_id: Uuid,
    pub(crate) event: DomainEvent,
}

/// The same-batch advance of a command that changes the context.
pub(crate) struct ContextAdvance {
    /// The streams the command read to judge the advance (`declared`), then
    /// every stream the reconsideration reaction declares.
    pub(crate) expected: Vec<ExpectedStreamVersion>,
    /// The caused topic context advance, then every reconsideration event.
    pub(crate) events: Vec<Pending>,
    /// The topic version the advance moves the topic to.
    pub(crate) topic_version: u64,
}

/// The topic context advance with `cause`, caused by the source event
/// `source_event_id` (topic +1, no material), and the reconsideration
/// reaction's every declared stream and event unchanged, judged on the
/// command's one snapshot. `declared` are the streams the command judged
/// beyond the topic and its own stream, declared before the reaction's.
pub(crate) fn caused_advance(
    ports: &TopicCommandPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    cause: ChangeCause,
    source_event_id: Uuid,
    declared: Vec<ExpectedStreamVersion>,
    principal_id: Uuid,
) -> Result<ContextAdvance, WorkbenchError> {
    let facts = &snapshot.access.facts;
    let topic_id = facts.topic_id;
    let mut topic_state = TopicWorkbenchState::default();
    for event in snapshot
        .events
        .iter()
        .filter(|event| event.header.stream_id == topic_id)
    {
        topic::evolve_workbench(&mut topic_state, &event.event);
    }
    let advanced = topic::decide_advance_context(
        &topic_state,
        AdvanceTopicContext {
            topic_id,
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: principal_id,
        },
    )
    .map_err(|_| WorkbenchError::Unavailable)?;
    let topic_version = facts
        .version
        .checked_add(1)
        .ok_or(WorkbenchError::Conflict)?;
    let reaction = react(ReconsiderationReactionInput {
        snapshot,
        topic_id,
        topic_version,
        causes: vec![cause],
    })?;
    let mut expected = declared;
    expected.extend(reaction.expected);
    let mut events = Vec::with_capacity(1 + reaction.events.len());
    events.push(Pending {
        event_id: ports.ids.next_event_id(),
        stream_id: topic_id,
        causation_id: source_event_id,
        event: DomainEvent::TopicContextAdvanced(advanced),
    });
    for (stream_id, event) in reaction.events {
        events.push(Pending {
            event_id: ports.ids.next_event_id(),
            stream_id,
            causation_id: source_event_id,
            event,
        });
    }
    Ok(ContextAdvance {
        expected,
        events,
        topic_version,
    })
}
