// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reconsideration of the current official content after a recorded change.
//!
//! Every reconsideration fact lives on the topic's official stream
//! (`official_stream_id`), after the `DecisionOfficialized` records it refers
//! to, so the stream order is the meaning: a reconsideration opens in the same
//! batch as the recorded change that reached the official content, and closes
//! either when a later `DecisionOfficialized` lands (re-officialization, no
//! event of its own) or when every current related member confirmed at the
//! current topic version that no change is needed (`ReconsiderationClosed` in
//! the last confirmation's batch). Silence, removal or a single confirmation
//! never closes a reconsideration.
use super::decision_stream_id;
use crate::access::TopicAccessFacts;
use crate::cause::ChangeCause;
use crate::topic::ContentRef;
use crate::DomainEvent;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// A recorded change reached the current official content; the official record
/// stays and is not the current agreement while this is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconsiderationOpened {
    /// The topic's reconsideration sequence number, from 1.
    pub reconsideration: u64,
    pub topic_id: Uuid,
    pub decision_id: Uuid,
    /// The official record sequence number current at opening.
    pub official_version: u64,
    /// The header event id of that `DecisionOfficialized` record.
    pub official_event_id: Uuid,
    /// The topic version the official content was last agreed at.
    pub agreed_topic_version: u64,
    /// The topic version after the opening batch commits.
    pub topic_version: u64,
    /// Every cause the opening batch recorded, in batch order.
    pub causes: Vec<ChangeCause>,
}
impl CanonicalEncode for ReconsiderationOpened {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("agreed_topic_version", &self.agreed_topic_version);
        enc.field("causes", &self.causes);
        enc.field("decision_id", &self.decision_id);
        enc.field("event_type", "ReconsiderationOpened");
        enc.field("official_event_id", &self.official_event_id);
        enc.field("official_version", &self.official_version);
        enc.field("reconsideration", &self.reconsideration);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One related member's reasoned confirmation, at one topic version, that the
/// official content needs no change. It counts only at that topic version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoChangeConfirmed {
    pub reconsideration: u64,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub member: Uuid,
    pub reason: ContentRef,
}
impl CanonicalEncode for NoChangeConfirmed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "NoChangeConfirmed");
        enc.field("member", &self.member);
        enc.field("reason", &self.reason);
        enc.field("reconsideration", &self.reconsideration);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One related member and the confirmation that counted for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoChangeConfirmation {
    pub member: Uuid,
    /// The header event id of the counted `NoChangeConfirmed`.
    pub confirmation_id: Uuid,
}
impl CanonicalEncode for NoChangeConfirmation {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("confirmation_id", &self.confirmation_id);
        enc.field("member", &self.member);
        enc.finish_map();
    }
}

/// Joint "no change needed" closure: every related member at that topic
/// version, in related-set order. Re-officialization is never this event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconsiderationClosed {
    pub reconsideration: u64,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub confirmations: Vec<NoChangeConfirmation>,
}
impl CanonicalEncode for ReconsiderationClosed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("confirmations", &self.confirmations);
        enc.field("event_type", "ReconsiderationClosed");
        enc.field("reconsideration", &self.reconsideration);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReconsiderationEvent {
    ReconsiderationOpened(ReconsiderationOpened),
    NoChangeConfirmed(NoChangeConfirmed),
    ReconsiderationClosed(ReconsiderationClosed),
}

impl ReconsiderationEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ReconsiderationOpened(e) => e.topic_id,
            Self::NoChangeConfirmed(e) => e.topic_id,
            Self::ReconsiderationClosed(e) => e.topic_id,
        }
    }

    pub fn reconsideration(&self) -> u64 {
        match self {
            Self::ReconsiderationOpened(e) => e.reconsideration,
            Self::NoChangeConfirmed(e) => e.reconsideration,
            Self::ReconsiderationClosed(e) => e.reconsideration,
        }
    }
}

impl CanonicalEncode for ReconsiderationEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ReconsiderationOpened(e) => e.encode(enc),
            Self::NoChangeConfirmed(e) => e.encode(enc),
            Self::ReconsiderationClosed(e) => e.encode(enc),
        }
    }
}

/// Opens a reconsideration for the causes one batch records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenReconsideration {
    pub topic_id: Uuid,
    /// The topic version after the batch commits.
    pub topic_version: u64,
    pub causes: Vec<ChangeCause>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmNoChange {
    pub topic_id: Uuid,
    pub reconsideration: u64,
    pub topic_version: u64,
    pub member: Uuid,
    /// The header event id the confirmation will be recorded with.
    pub confirmation_id: Uuid,
    pub reason: ContentRef,
}

/// The current official record and the topic version it was last agreed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgreedOfficial {
    pub official_version: u64,
    /// The header event id of that `DecisionOfficialized` record.
    pub official_event_id: Uuid,
    /// The record's topic version, or the topic version of the last
    /// "no change needed" closure about it.
    pub agreed_topic_version: u64,
}

/// How a reconsideration closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closure {
    NoChangeNeeded {
        event_id: Uuid,
        closed: ReconsiderationClosed,
    },
    Reofficialized {
        official_version: u64,
        /// The header event id of the closing `DecisionOfficialized`.
        event_id: Uuid,
    },
}

/// One reconsideration with every event about it in ledger order; the `Uuid`
/// beside each confirmation is its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconsiderationRecord {
    pub opened_event_id: Uuid,
    pub opened: ReconsiderationOpened,
    pub confirmations: Vec<(Uuid, NoChangeConfirmed)>,
    pub closure: Option<Closure>,
}

impl ReconsiderationRecord {
    /// The member's confirmation at the topic version, if any.
    pub fn confirmation_at(&self, member: Uuid, topic_version: u64) -> Option<Uuid> {
        self.confirmations
            .iter()
            .rev()
            .find(|(_, confirmed)| {
                confirmed.member == member && confirmed.topic_version == topic_version
            })
            .map(|(event_id, _)| *event_id)
    }
}

/// Every reconsideration of one topic, folded from its official stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconsiderationState {
    pub agreed: Option<AgreedOfficial>,
    /// In number order.
    pub reconsiderations: Vec<ReconsiderationRecord>,
}

impl ReconsiderationState {
    /// The open reconsideration; at most one is open at a time.
    pub fn open(&self) -> Option<&ReconsiderationRecord> {
        self.reconsiderations
            .last()
            .filter(|record| record.closure.is_none())
    }

    fn open_mut(
        &mut self,
        reconsideration: u64,
    ) -> Result<&mut ReconsiderationRecord, ReconsiderationError> {
        self.reconsiderations
            .last_mut()
            .filter(|record| {
                record.closure.is_none() && record.opened.reconsideration == reconsideration
            })
            .ok_or(ReconsiderationError::OutOfOrder)
    }

    fn next_number(&self) -> Option<u64> {
        u64::try_from(self.reconsiderations.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoChangeTally {
    /// Current related members confirmed at the current topic version.
    pub confirmed: usize,
    /// Current related members.
    pub required: usize,
    /// Fewer than two related members: a joint confirmation cannot hold.
    pub too_few: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconsiderationError {
    NotRelated,
    NotOpen,
    AlreadyConfirmed,
    InvalidContentReference,
    Conflict,
    /// The stored official stream violates its own ordering rules.
    OutOfOrder,
}

impl core::fmt::Display for ReconsiderationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotRelated => "Only related members can confirm that no change is needed.",
            Self::NotOpen => "There is no open reconsideration to confirm.",
            Self::AlreadyConfirmed => {
                "You already confirmed at this topic version that no change is needed."
            }
            Self::InvalidContentReference => {
                "Reconsideration content references require a positive version."
            }
            Self::Conflict => "Conflict: the topic or its reconsideration has changed.",
            Self::OutOfOrder => "The reconsideration record is out of order.",
        })
    }
}

impl std::error::Error for ReconsiderationError {}

fn is_current_related(facts: &TopicAccessFacts, member: Uuid) -> bool {
    facts.members.contains(&member) && facts.related.contains(&member)
}

/// Fold one official-stream event with its header event id; callers pass only
/// events from that stream. A new official record closes the open
/// reconsideration; every other non-reconsideration event is ignored.
pub fn evolve(
    state: &mut ReconsiderationState,
    event_id: Uuid,
    event: &DomainEvent,
) -> Result<(), ReconsiderationError> {
    match event {
        DomainEvent::DecisionOfficialized(record) => {
            if let Some(open) = state
                .reconsiderations
                .last_mut()
                .filter(|open| open.closure.is_none())
            {
                open.closure = Some(Closure::Reofficialized {
                    official_version: record.official_version,
                    event_id,
                });
            }
            state.agreed = Some(AgreedOfficial {
                official_version: record.official_version,
                official_event_id: event_id,
                agreed_topic_version: record.topic_version,
            });
        }
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            let matches_agreed = state.agreed.is_some_and(|agreed| {
                agreed.official_version == opened.official_version
                    && agreed.official_event_id == opened.official_event_id
            });
            if state.next_number() != Some(opened.reconsideration)
                || state.open().is_some()
                || !matches_agreed
            {
                return Err(ReconsiderationError::OutOfOrder);
            }
            state.reconsiderations.push(ReconsiderationRecord {
                opened_event_id: event_id,
                opened: opened.clone(),
                confirmations: Vec::new(),
                closure: None,
            });
        }
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(confirmed)) => {
            state
                .open_mut(confirmed.reconsideration)?
                .confirmations
                .push((event_id, confirmed.clone()));
        }
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(closed)) => {
            state.open_mut(closed.reconsideration)?.closure = Some(Closure::NoChangeNeeded {
                event_id,
                closed: closed.clone(),
            });
            if let Some(agreed) = state.agreed.as_mut() {
                agreed.agreed_topic_version = closed.topic_version;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Opens a reconsideration when the batch records a cause, an official record
/// exists and none is open; otherwise nothing opens (`Ok(None)`).
pub fn decide_open_reconsideration(
    state: &ReconsiderationState,
    command: OpenReconsideration,
) -> Result<Option<ReconsiderationOpened>, ReconsiderationError> {
    if command.causes.is_empty() || state.open().is_some() {
        return Ok(None);
    }
    let Some(agreed) = state.agreed else {
        return Ok(None);
    };
    if command.topic_version <= agreed.agreed_topic_version {
        return Err(ReconsiderationError::Conflict);
    }
    let reconsideration = state.next_number().ok_or(ReconsiderationError::Conflict)?;
    Ok(Some(ReconsiderationOpened {
        reconsideration,
        topic_id: command.topic_id,
        decision_id: decision_stream_id(command.topic_id),
        official_version: agreed.official_version,
        official_event_id: agreed.official_event_id,
        agreed_topic_version: agreed.agreed_topic_version,
        topic_version: command.topic_version,
        causes: command.causes,
    }))
}

/// Records one related member's confirmation and, when it gives every current
/// related member (at least two) a confirmation at this topic version, the
/// joint closure in the same result.
pub fn decide_confirm_no_change(
    facts: &TopicAccessFacts,
    state: &ReconsiderationState,
    command: ConfirmNoChange,
) -> Result<Vec<ReconsiderationEvent>, ReconsiderationError> {
    if !is_current_related(facts, command.member) {
        return Err(ReconsiderationError::NotRelated);
    }
    if facts.version != command.topic_version {
        return Err(ReconsiderationError::Conflict);
    }
    let open = state.open().ok_or(ReconsiderationError::NotOpen)?;
    if open.opened.reconsideration != command.reconsideration {
        return Err(ReconsiderationError::Conflict);
    }
    if open
        .confirmation_at(command.member, command.topic_version)
        .is_some()
    {
        return Err(ReconsiderationError::AlreadyConfirmed);
    }
    if command.reason.version == 0 {
        return Err(ReconsiderationError::InvalidContentReference);
    }
    let related: Vec<Uuid> = facts
        .related
        .iter()
        .copied()
        .filter(|member| facts.members.contains(member))
        .collect();
    let confirmations: Vec<NoChangeConfirmation> = related
        .iter()
        .filter_map(|member| {
            let confirmation_id = if *member == command.member {
                Some(command.confirmation_id)
            } else {
                open.confirmation_at(*member, command.topic_version)
            }?;
            Some(NoChangeConfirmation {
                member: *member,
                confirmation_id,
            })
        })
        .collect();
    let closes = related.len() >= 2 && confirmations.len() == related.len();
    let mut events = vec![ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
        reconsideration: command.reconsideration,
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        member: command.member,
        reason: command.reason,
    })];
    if closes {
        events.push(ReconsiderationEvent::ReconsiderationClosed(
            ReconsiderationClosed {
                reconsideration: command.reconsideration,
                topic_id: command.topic_id,
                topic_version: command.topic_version,
                confirmations,
            },
        ));
    }
    Ok(events)
}

/// Current related members and how many of them confirmed in this
/// reconsideration at the current topic version; earlier versions never count.
pub fn no_change_tally(facts: &TopicAccessFacts, record: &ReconsiderationRecord) -> NoChangeTally {
    let related = facts
        .related
        .iter()
        .filter(|member| facts.members.contains(*member));
    let mut required = 0;
    let mut confirmed = 0;
    for member in related {
        required += 1;
        if record.confirmation_at(*member, facts.version).is_some() {
            confirmed += 1;
        }
    }
    NoChangeTally {
        confirmed,
        required,
        too_few: required < 2,
    }
}
