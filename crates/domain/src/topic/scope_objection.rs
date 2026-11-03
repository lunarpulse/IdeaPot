// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Participation scope objections: a current topic member who is not a related
//! member objects to being left out of the decision.
//!
//! Every objection fact of one topic lives on that topic's own objection stream
//! (`scope_objection_stream_id`), never on the topic stream, so raising and
//! judging an objection never moves the topic version. The required parties
//! are the topic owner, the objector and every current related member,
//! recomputed from the current facts on every read and judgment. An objection
//! is decided only by the commit whose judgment gives every required party the
//! same latest judgment (`ScopeObjectionResolved` in that batch); disagreement,
//! silence, removal or time never decide it.
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Stable namespace for the one participation-objection stream of each topic,
/// distinct from the decision, official, execution, policy and notification
/// namespaces.
const SCOPE_OBJECTION_NAMESPACE: Uuid = Uuid::from_bytes([
    0x5c, 0x0b, 0x3e, 0x7a, 0x91, 0x24, 0x5f, 0x18, 0xb2, 0x73, 0x73, 0x63, 0x6f, 0x70, 0x65, 0x6f,
]);

pub fn scope_objection_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&SCOPE_OBJECTION_NAMESPACE, topic_id.as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScopeJudgment {
    Accept,
    Reject,
}

impl CanonicalEncode for ScopeJudgment {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Accept => "Accept",
            Self::Reject => "Reject",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScopeOutcome {
    Accepted,
    Rejected,
}

impl CanonicalEncode for ScopeOutcome {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Accepted => "Accepted",
            Self::Rejected => "Rejected",
        });
    }
}

impl ScopeOutcome {
    fn of(judgment: ScopeJudgment) -> Self {
        match judgment {
            ScopeJudgment::Accept => Self::Accepted,
            ScopeJudgment::Reject => Self::Rejected,
        }
    }
}

/// A current, non-related topic member objects to being left out of the
/// related members, with how the decision affects them and why they should
/// take part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionRaised {
    /// The topic's objection number, from 1, in objection-stream order.
    pub objection: u64,
    /// The objection's entity id; only a change-cause target, never shown.
    pub objection_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version the objection was raised at.
    pub topic_version: u64,
    pub objector: Uuid,
    pub impact: ContentRef,
    pub reason: ContentRef,
}

impl CanonicalEncode for ScopeObjectionRaised {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ScopeObjectionRaised");
        enc.field("impact", &self.impact);
        enc.field("objection", &self.objection);
        enc.field("objection_id", &self.objection_id);
        enc.field("objector", &self.objector);
        enc.field("reason", &self.reason);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One required party's reasoned judgment on an objection. Only each party's
/// latest judgment counts, at any topic version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionJudged {
    pub objection: u64,
    pub topic_id: Uuid,
    /// The topic version the judgment was stated at.
    pub topic_version: u64,
    pub party: Uuid,
    pub judgment: ScopeJudgment,
    pub reason: ContentRef,
}

impl CanonicalEncode for ScopeObjectionJudged {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ScopeObjectionJudged");
        enc.field("judgment", &self.judgment);
        enc.field("objection", &self.objection);
        enc.field("party", &self.party);
        enc.field("reason", &self.reason);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One required party and the judgment that counted for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeJudgmentRef {
    pub party: Uuid,
    /// The header event id of that party's latest `ScopeObjectionJudged`.
    pub judgment_id: Uuid,
}

impl CanonicalEncode for ScopeJudgmentRef {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("judgment_id", &self.judgment_id);
        enc.field("party", &self.party);
        enc.finish_map();
    }
}

/// Every required party stated the same judgment: the objection is decided.
/// `judgments` holds every required party at that commit in party order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionResolved {
    pub objection: u64,
    pub topic_id: Uuid,
    /// The topic version of the deciding judgment.
    pub topic_version: u64,
    pub outcome: ScopeOutcome,
    pub judgments: Vec<ScopeJudgmentRef>,
}

impl CanonicalEncode for ScopeObjectionResolved {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ScopeObjectionResolved");
        enc.field("judgments", &self.judgments);
        enc.field("objection", &self.objection);
        enc.field("outcome", &self.outcome);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScopeObjectionEvent {
    ScopeObjectionRaised(ScopeObjectionRaised),
    ScopeObjectionJudged(ScopeObjectionJudged),
    ScopeObjectionResolved(ScopeObjectionResolved),
}

impl ScopeObjectionEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ScopeObjectionRaised(e) => e.topic_id,
            Self::ScopeObjectionJudged(e) => e.topic_id,
            Self::ScopeObjectionResolved(e) => e.topic_id,
        }
    }

    pub fn objection(&self) -> u64 {
        match self {
            Self::ScopeObjectionRaised(e) => e.objection,
            Self::ScopeObjectionJudged(e) => e.objection,
            Self::ScopeObjectionResolved(e) => e.objection,
        }
    }
}

impl CanonicalEncode for ScopeObjectionEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ScopeObjectionRaised(e) => e.encode(enc),
            Self::ScopeObjectionJudged(e) => e.encode(enc),
            Self::ScopeObjectionResolved(e) => e.encode(enc),
        }
    }
}

/// One objection with every event about it in ledger order; the `Uuid` beside
/// each judgment and the resolution is its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectionRecord {
    pub raised_event_id: Uuid,
    pub raised: ScopeObjectionRaised,
    /// How many objection-stream events concern this objection.
    pub version: u64,
    pub judgments: Vec<(Uuid, ScopeObjectionJudged)>,
    pub resolution: Option<(Uuid, ScopeObjectionResolved)>,
}

impl ObjectionRecord {
    /// The party's latest judgment on this objection, if any.
    pub fn latest_judgment(&self, party: Uuid) -> Option<&(Uuid, ScopeObjectionJudged)> {
        self.judgments
            .iter()
            .rev()
            .find(|(_, judged)| judged.party == party)
    }

    /// The latest judgment by anyone on this objection.
    pub fn last_judgment(&self) -> Option<&(Uuid, ScopeObjectionJudged)> {
        self.judgments.last()
    }

    /// How many current required parties stated a judgment on this objection.
    pub fn stated_count(&self, required: &RequiredParties) -> usize {
        required
            .parties
            .iter()
            .filter(|party| self.latest_judgment(**party).is_some())
            .count()
    }
}

/// Every participation objection of one topic, folded from its objection
/// stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScopeObjectionsState {
    /// The objection-stream version (its event count).
    pub version: u64,
    /// In objection-number order.
    pub objections: Vec<ObjectionRecord>,
}

impl ScopeObjectionsState {
    pub fn record(&self, objection: u64) -> Option<&ObjectionRecord> {
        let index = usize::try_from(objection.checked_sub(1)?).ok()?;
        self.objections.get(index)
    }

    /// The member's open objection: undecided while they are still not a
    /// related member. At most one exists.
    pub fn open_objection_of(
        &self,
        objector: Uuid,
        facts: &TopicAccessFacts,
    ) -> Option<&ObjectionRecord> {
        if facts.related.contains(&objector) {
            return None;
        }
        self.objections
            .iter()
            .rev()
            .find(|record| record.raised.objector == objector && record.resolution.is_none())
    }

    fn record_mut(&mut self, objection: u64) -> Option<&mut ObjectionRecord> {
        let index = usize::try_from(objection.checked_sub(1)?).ok()?;
        self.objections.get_mut(index)
    }

    fn next_number(&self) -> Option<u64> {
        u64::try_from(self.objections.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }
}

/// The parties whose same judgment decides an objection, from current facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredParties {
    pub owner_is_member: bool,
    pub objector_is_member: bool,
    /// The owner and the objector while they are current members, and every
    /// current related member.
    pub parties: BTreeSet<Uuid>,
}

/// Why an undecided objection is not decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopePending {
    OwnerNotMember,
    ObjectorNotMember,
    TooFewParties,
    Differ,
    Missing,
    PartiesChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectionStatus {
    /// Only the objector has stated a judgment.
    Reviewing,
    Unresolved(ScopePending),
    Accepted,
    Rejected,
    /// The objector became a related member another way; the objection no
    /// longer changes the participation scope.
    Superseded,
}

impl ObjectionStatus {
    /// Reviewing or unresolved: still waiting for the required parties.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Reviewing | Self::Unresolved(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaiseScopeObjection {
    pub topic_id: Uuid,
    pub objection_id: Uuid,
    pub objector: Uuid,
    /// The header event id the objector's own Accept will be recorded with.
    pub judgment_id: Uuid,
    pub impact: ContentRef,
    pub reason: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeScopeObjection {
    pub topic_id: Uuid,
    /// The topic version the judgment is decided at.
    pub topic_version: u64,
    pub objection: u64,
    /// The objection version the party judged from.
    pub version: u64,
    pub party: Uuid,
    /// The header event id the judgment will be recorded with.
    pub judgment_id: Uuid,
    pub judgment: ScopeJudgment,
    pub reason: ContentRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeObjectionError {
    NotMember,
    AlreadyRelated,
    AlreadyOpen,
    NoSuchObjection,
    NotParty,
    Resolved,
    Superseded,
    InvalidContentReference,
    Conflict,
    /// The stored objection stream violates its own ordering rules.
    OutOfOrder,
}

impl core::fmt::Display for ScopeObjectionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => "Only a current topic member can object to the participation scope.",
            Self::AlreadyRelated => "You are already a related member of this topic.",
            Self::AlreadyOpen => "You already have an open participation objection on this topic.",
            Self::NoSuchObjection => "There is no such participation objection.",
            Self::NotParty => {
                "Only the topic owner, the objector and the related members judge a participation objection."
            }
            Self::Resolved => "This participation objection is already decided.",
            Self::Superseded => {
                "The objector is already a related member; this objection no longer changes the participation scope."
            }
            Self::InvalidContentReference => {
                "Participation objection content references require a positive version."
            }
            Self::Conflict => "Conflict: the topic or this participation objection has changed.",
            Self::OutOfOrder => "The participation objection record is out of order.",
        })
    }
}

impl std::error::Error for ScopeObjectionError {}

/// Fold one objection-stream event with its header event id; callers pass only
/// events from that stream, in order.
pub fn evolve(
    state: &mut ScopeObjectionsState,
    event_id: Uuid,
    event: &ScopeObjectionEvent,
) -> Result<(), ScopeObjectionError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(ScopeObjectionError::OutOfOrder)?;
    match event {
        ScopeObjectionEvent::ScopeObjectionRaised(raised) => {
            let topic_matches = state
                .objections
                .first()
                .is_none_or(|first| first.raised.topic_id == raised.topic_id);
            if state.next_number() != Some(raised.objection) || !topic_matches {
                return Err(ScopeObjectionError::OutOfOrder);
            }
            state.objections.push(ObjectionRecord {
                raised_event_id: event_id,
                raised: raised.clone(),
                version: 1,
                judgments: Vec::new(),
                resolution: None,
            });
        }
        ScopeObjectionEvent::ScopeObjectionJudged(judged) => {
            let record = undecided_mut(state, judged.objection, judged.topic_id)?;
            record.judgments.push((event_id, judged.clone()));
            record.version = record
                .version
                .checked_add(1)
                .ok_or(ScopeObjectionError::OutOfOrder)?;
        }
        ScopeObjectionEvent::ScopeObjectionResolved(resolved) => {
            let record = undecided_mut(state, resolved.objection, resolved.topic_id)?;
            record.resolution = Some((event_id, resolved.clone()));
            record.version = record
                .version
                .checked_add(1)
                .ok_or(ScopeObjectionError::OutOfOrder)?;
        }
    }
    state.version = version;
    Ok(())
}

fn undecided_mut(
    state: &mut ScopeObjectionsState,
    objection: u64,
    topic_id: Uuid,
) -> Result<&mut ObjectionRecord, ScopeObjectionError> {
    state
        .record_mut(objection)
        .filter(|record| record.resolution.is_none() && record.raised.topic_id == topic_id)
        .ok_or(ScopeObjectionError::OutOfOrder)
}

/// The topic owner and the objector while they are current members, and every
/// current related member. Every current related member is affected: there is
/// no per-objection scope of affected members.
pub fn required_parties(owner: Uuid, objector: Uuid, facts: &TopicAccessFacts) -> RequiredParties {
    let owner_is_member = facts.members.contains(&owner);
    let objector_is_member = facts.members.contains(&objector);
    let mut parties: BTreeSet<Uuid> = facts
        .related
        .iter()
        .copied()
        .filter(|member| facts.members.contains(member))
        .collect();
    if owner_is_member {
        parties.insert(owner);
    }
    if objector_is_member {
        parties.insert(objector);
    }
    RequiredParties {
        owner_is_member,
        objector_is_member,
        parties,
    }
}

/// The objection's status under the current facts. A recorded resolution is
/// final; otherwise the reason it is undecided, recomputed from the current
/// required parties and each party's latest judgment.
pub fn objection_status(
    record: &ObjectionRecord,
    required: &RequiredParties,
    facts: &TopicAccessFacts,
) -> ObjectionStatus {
    if let Some((_, resolved)) = &record.resolution {
        return match resolved.outcome {
            ScopeOutcome::Accepted => ObjectionStatus::Accepted,
            ScopeOutcome::Rejected => ObjectionStatus::Rejected,
        };
    }
    let objector = record.raised.objector;
    if facts.related.contains(&objector) {
        return ObjectionStatus::Superseded;
    }
    let pending = pending_reason(record, required);
    let others_stated = required
        .parties
        .iter()
        .any(|party| *party != objector && record.latest_judgment(*party).is_some());
    if pending == ScopePending::Missing && !others_stated {
        ObjectionStatus::Reviewing
    } else {
        ObjectionStatus::Unresolved(pending)
    }
}

fn pending_reason(record: &ObjectionRecord, required: &RequiredParties) -> ScopePending {
    if !required.owner_is_member {
        return ScopePending::OwnerNotMember;
    }
    if !required.objector_is_member {
        return ScopePending::ObjectorNotMember;
    }
    if required.parties.len() < 2 {
        return ScopePending::TooFewParties;
    }
    let mut first: Option<ScopeJudgment> = None;
    let mut missing = false;
    for party in &required.parties {
        match record.latest_judgment(*party) {
            Some((_, judged)) => match first {
                Some(judgment) if judgment != judged.judgment => return ScopePending::Differ,
                _ => first = Some(judged.judgment),
            },
            None => missing = true,
        }
    }
    if missing {
        ScopePending::Missing
    } else {
        ScopePending::PartiesChanged
    }
}

/// Raises an objection and records it as the objector's own Accept judgment
/// in the same batch. Raising never decides: another required party is always
/// still to judge, or there are too few parties to decide.
pub fn decide_raise(
    facts: &TopicAccessFacts,
    state: &ScopeObjectionsState,
    command: RaiseScopeObjection,
) -> Result<[ScopeObjectionEvent; 2], ScopeObjectionError> {
    if command.topic_id != facts.topic_id || !facts.members.contains(&command.objector) {
        return Err(ScopeObjectionError::NotMember);
    }
    if facts.related.contains(&command.objector) {
        return Err(ScopeObjectionError::AlreadyRelated);
    }
    if state.open_objection_of(command.objector, facts).is_some() {
        return Err(ScopeObjectionError::AlreadyOpen);
    }
    if command.impact.version == 0 || command.reason.version == 0 {
        return Err(ScopeObjectionError::InvalidContentReference);
    }
    let objection = state.next_number().ok_or(ScopeObjectionError::Conflict)?;
    Ok([
        ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
            objection,
            objection_id: command.objection_id,
            topic_id: command.topic_id,
            topic_version: facts.version,
            objector: command.objector,
            impact: command.impact,
            reason: command.reason.clone(),
        }),
        ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
            objection,
            topic_id: command.topic_id,
            topic_version: facts.version,
            party: command.objector,
            judgment: ScopeJudgment::Accept,
            reason: command.reason,
        }),
    ])
}

/// Records one required party's judgment and, when it gives every current
/// required party (at least two, with the owner and the objector still
/// members) the same latest judgment, the resolution in the same result.
pub fn decide_judge(
    facts: &TopicAccessFacts,
    owner: Uuid,
    state: &ScopeObjectionsState,
    command: JudgeScopeObjection,
) -> Result<Vec<ScopeObjectionEvent>, ScopeObjectionError> {
    let record = state
        .record(command.objection)
        .filter(|record| {
            command.topic_id == facts.topic_id && record.raised.topic_id == command.topic_id
        })
        .ok_or(ScopeObjectionError::NoSuchObjection)?;
    let objector = record.raised.objector;
    let required = required_parties(owner, objector, facts);
    if !required.parties.contains(&command.party) {
        return Err(ScopeObjectionError::NotParty);
    }
    if record.version != command.version {
        return Err(ScopeObjectionError::Conflict);
    }
    if record.resolution.is_some() {
        return Err(ScopeObjectionError::Resolved);
    }
    if facts.related.contains(&objector) {
        return Err(ScopeObjectionError::Superseded);
    }
    if command.reason.version == 0 {
        return Err(ScopeObjectionError::InvalidContentReference);
    }
    let judgments: Option<Vec<ScopeJudgmentRef>> = required
        .parties
        .iter()
        .map(|party| {
            if *party == command.party {
                return Some(ScopeJudgmentRef {
                    party: *party,
                    judgment_id: command.judgment_id,
                });
            }
            record
                .latest_judgment(*party)
                .filter(|(_, judged)| judged.judgment == command.judgment)
                .map(|(judgment_id, _)| ScopeJudgmentRef {
                    party: *party,
                    judgment_id: *judgment_id,
                })
        })
        .collect();
    let decidable =
        required.owner_is_member && required.objector_is_member && required.parties.len() >= 2;
    let mut events = vec![ScopeObjectionEvent::ScopeObjectionJudged(
        ScopeObjectionJudged {
            objection: command.objection,
            topic_id: command.topic_id,
            topic_version: command.topic_version,
            party: command.party,
            judgment: command.judgment,
            reason: command.reason,
        },
    )];
    if let Some(judgments) = judgments.filter(|_| decidable) {
        events.push(ScopeObjectionEvent::ScopeObjectionResolved(
            ScopeObjectionResolved {
                objection: command.objection,
                topic_id: command.topic_id,
                topic_version: command.topic_version,
                outcome: ScopeOutcome::of(command.judgment),
                judgments,
            },
        ));
    }
    Ok(events)
}
