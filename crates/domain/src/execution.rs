// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Execution items a team records against the current official content, and
//! the joint judgments (maintain, restrict, stop, resume) about them.
//!
//! Every execution of a topic lives on that topic's one execution stream
//! (`execution_stream_id`), so registration order is the stream order and the
//! execution number is unique and never changes. A judgment holds only when
//! the commit that makes every required judge's latest statement in the
//! current round the same judgment records `ExecutionJudgmentHeld` in the same
//! batch; the execution state changes only through such a held judgment or a
//! judgment request. A reconsideration of the linked official version records
//! `ExecutionJudgmentRequested` in the batch that opens it: the request closes
//! the current round and halts an execution treated as irreversible until a
//! later round holds. Silence, member removal and the reconsideration closing
//! are never judgments.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::access::TopicAccessFacts;
use crate::agreement::OfficialState;
use crate::topic::ContentRef;

/// Stable namespace for the one execution stream owned by each topic. Distinct
/// from the decision, official, policy and notification namespaces.
const EXECUTION_NAMESPACE: Uuid = Uuid::from_bytes([
    0x3d, 0x8e, 0x52, 0xb7, 0x19, 0x6a, 0x5c, 0x40, 0xa7, 0x65, 0x78, 0x65, 0x63, 0x75, 0x74, 0x65,
]);

pub fn execution_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&EXECUTION_NAMESPACE, topic_id.as_bytes())
}

/// How an execution can be undone, fixed at registration. An unclassified
/// execution is treated as irreversible everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Reversibility {
    Reversible,
    Irreversible,
    Unclassified,
}
impl CanonicalEncode for Reversibility {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Reversible => "Reversible",
            Self::Irreversible => "Irreversible",
            Self::Unclassified => "Unclassified",
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ExecutionJudgment {
    Maintain,
    Restrict,
    Stop,
    Resume,
}
impl CanonicalEncode for ExecutionJudgment {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Maintain => "Maintain",
            Self::Restrict => "Restrict",
            Self::Stop => "Stop",
            Self::Resume => "Resume",
        });
    }
}

/// A registered execution item linked to the then-current official record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionRegistered {
    pub execution_id: Uuid,
    /// The topic's registration sequence number, from 1.
    pub number: u64,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub registered_by: Uuid,
    pub name: ContentRef,
    pub description: ContentRef,
    pub assignee: Uuid,
    /// The official record sequence number current at registration.
    pub official_version: u64,
    /// The header event id of that `DecisionOfficialized` record.
    pub official_event_id: Uuid,
    pub reversibility: Reversibility,
}
impl CanonicalEncode for ExecutionRegistered {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("assignee", &self.assignee);
        enc.field("description", &self.description);
        enc.field("event_type", "ExecutionRegistered");
        enc.field("execution_id", &self.execution_id);
        enc.field("name", &self.name);
        enc.field("number", &self.number);
        enc.field("official_event_id", &self.official_event_id);
        enc.field("official_version", &self.official_version);
        enc.field("registered_by", &self.registered_by);
        enc.field("reversibility", &self.reversibility);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionProgressRecorded {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    pub recorded_by: Uuid,
    pub note: ContentRef,
}
impl CanonicalEncode for ExecutionProgressRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ExecutionProgressRecorded");
        enc.field("execution_id", &self.execution_id);
        enc.field("note", &self.note);
        enc.field("recorded_by", &self.recorded_by);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionCompleted {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    pub completed_by: Uuid,
    pub note: ContentRef,
}
impl CanonicalEncode for ExecutionCompleted {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("completed_by", &self.completed_by);
        enc.field("event_type", "ExecutionCompleted");
        enc.field("execution_id", &self.execution_id);
        enc.field("note", &self.note);
        enc.field("topic_id", &self.topic_id);
        enc.finish_map();
    }
}

/// One judge's statement in one round; only the judge's latest statement in
/// the current round counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionJudgmentStated {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub round: u64,
    pub judge: Uuid,
    pub judgment: ExecutionJudgment,
    pub reason: ContentRef,
    pub conditions: Option<ContentRef>,
    pub review_condition: ContentRef,
}
impl CanonicalEncode for ExecutionJudgmentStated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("conditions", &self.conditions);
        enc.field("event_type", "ExecutionJudgmentStated");
        enc.field("execution_id", &self.execution_id);
        enc.field("judge", &self.judge);
        enc.field("judgment", &self.judgment);
        enc.field("reason", &self.reason);
        enc.field("review_condition", &self.review_condition);
        enc.field("round", &self.round);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// One required judge and the statement event that counted for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldStatement {
    pub judge: Uuid,
    /// The header event id of the counted `ExecutionJudgmentStated`.
    pub statement_id: Uuid,
}
impl CanonicalEncode for HeldStatement {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("judge", &self.judge);
        enc.field("statement_id", &self.statement_id);
        enc.finish_map();
    }
}

/// The joint judgment of every required judge at the time it held; closes the
/// round. `statements` follow the required-judge set order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionJudgmentHeld {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub round: u64,
    pub judgment: ExecutionJudgment,
    pub statements: Vec<HeldStatement>,
}
impl CanonicalEncode for ExecutionJudgmentHeld {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ExecutionJudgmentHeld");
        enc.field("execution_id", &self.execution_id);
        enc.field("judgment", &self.judgment);
        enc.field("round", &self.round);
        enc.field("statements", &self.statements);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// What a judgment request does to the execution, fixed by its reversibility
/// at registration: treated as irreversible halts it, reversible only needs a
/// judgment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JudgmentRequestEffect {
    Halted,
    JudgmentNeeded,
}
impl CanonicalEncode for JudgmentRequestEffect {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Halted => "Halted",
            Self::JudgmentNeeded => "JudgmentNeeded",
        });
    }
}

/// A reconsideration of the linked official version asks every required judge
/// for a new joint judgment; closes the round `round`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionJudgmentRequested {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version after the batch that records the request.
    pub topic_version: u64,
    /// The round this request closes.
    pub round: u64,
    /// The reconsideration sequence number.
    pub reconsideration: u64,
    /// The official version under reconsideration.
    pub official_version: u64,
    pub effect: JudgmentRequestEffect,
}
impl CanonicalEncode for ExecutionJudgmentRequested {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("effect", &self.effect);
        enc.field("event_type", "ExecutionJudgmentRequested");
        enc.field("execution_id", &self.execution_id);
        enc.field("official_version", &self.official_version);
        enc.field("reconsideration", &self.reconsideration);
        enc.field("round", &self.round);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionEvent {
    ExecutionRegistered(ExecutionRegistered),
    ExecutionProgressRecorded(ExecutionProgressRecorded),
    ExecutionCompleted(ExecutionCompleted),
    ExecutionJudgmentStated(ExecutionJudgmentStated),
    ExecutionJudgmentHeld(ExecutionJudgmentHeld),
    JudgmentRequested(ExecutionJudgmentRequested),
}

impl ExecutionEvent {
    pub fn execution_id(&self) -> Uuid {
        match self {
            Self::ExecutionRegistered(e) => e.execution_id,
            Self::ExecutionProgressRecorded(e) => e.execution_id,
            Self::ExecutionCompleted(e) => e.execution_id,
            Self::ExecutionJudgmentStated(e) => e.execution_id,
            Self::ExecutionJudgmentHeld(e) => e.execution_id,
            Self::JudgmentRequested(e) => e.execution_id,
        }
    }

    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ExecutionRegistered(e) => e.topic_id,
            Self::ExecutionProgressRecorded(e) => e.topic_id,
            Self::ExecutionCompleted(e) => e.topic_id,
            Self::ExecutionJudgmentStated(e) => e.topic_id,
            Self::ExecutionJudgmentHeld(e) => e.topic_id,
            Self::JudgmentRequested(e) => e.topic_id,
        }
    }
}

impl CanonicalEncode for ExecutionEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ExecutionRegistered(e) => e.encode(enc),
            Self::ExecutionProgressRecorded(e) => e.encode(enc),
            Self::ExecutionCompleted(e) => e.encode(enc),
            Self::ExecutionJudgmentStated(e) => e.encode(enc),
            Self::ExecutionJudgmentHeld(e) => e.encode(enc),
            Self::JudgmentRequested(e) => e.encode(enc),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterExecution {
    pub execution_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version observed by the caller.
    pub topic_version: u64,
    pub registered_by: Uuid,
    pub name: ContentRef,
    pub description: ContentRef,
    pub assignee: Uuid,
    /// The official record sequence number the caller links to.
    pub official_version: u64,
    pub official_event_id: Uuid,
    pub reversibility: Reversibility,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordProgress {
    pub topic_id: Uuid,
    pub number: u64,
    /// The execution version observed by the caller.
    pub version: u64,
    pub recorded_by: Uuid,
    pub note: ContentRef,
    pub completes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateJudgment {
    pub topic_id: Uuid,
    /// The topic version observed by the caller.
    pub topic_version: u64,
    pub number: u64,
    /// The execution version observed by the caller.
    pub version: u64,
    pub judge: Uuid,
    /// The header event id the caller assigns to the statement event.
    pub statement_id: Uuid,
    pub judgment: ExecutionJudgment,
    pub reason: ContentRef,
    pub conditions: Option<ContentRef>,
    pub review_condition: ContentRef,
}

/// A reconsideration opened for `official_version`, as the batch that records
/// it (or a registration while it is open) sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestJudgments {
    pub topic_id: Uuid,
    /// The topic version after the batch that records the requests.
    pub topic_version: u64,
    pub reconsideration: u64,
    pub official_version: u64,
}

/// Every execution of one topic, folded from its execution stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecutionsState {
    /// The execution stream version (all events on it).
    pub version: u64,
    /// In number order.
    pub executions: Vec<ExecutionRecord>,
}

impl ExecutionsState {
    pub fn get(&self, number: u64) -> Option<&ExecutionRecord> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        self.executions
            .get(index)
            .filter(|record| record.registered.number == number)
    }
}

/// One execution with every event about it in ledger order; the `Uuid` beside
/// each event is its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRecord {
    pub registered: ExecutionRegistered,
    /// The number of events about this execution.
    pub version: u64,
    pub progress: Vec<(Uuid, ExecutionProgressRecorded)>,
    pub completed: Option<(Uuid, ExecutionCompleted)>,
    pub statements: Vec<(Uuid, ExecutionJudgmentStated)>,
    pub held: Vec<(Uuid, ExecutionJudgmentHeld)>,
    pub requests: Vec<(Uuid, ExecutionJudgmentRequested)>,
}

impl ExecutionRecord {
    /// The current judgment round: every held judgment and every judgment
    /// request closes one round.
    pub fn round(&self) -> u64 {
        self.held
            .len()
            .checked_add(self.requests.len())
            .and_then(|closed| u64::try_from(closed).ok())
            .map_or(u64::MAX, |closed| closed.saturating_add(1))
    }

    /// Each judge's latest statement in the current round (including judges
    /// who are no longer required; callers filter by `RequiredJudges`).
    pub fn current_round_statements(&self) -> BTreeMap<Uuid, &(Uuid, ExecutionJudgmentStated)> {
        let round = self.round();
        let mut latest = BTreeMap::new();
        for entry in &self.statements {
            if entry.1.round == round {
                latest.insert(entry.1.judge, entry);
            }
        }
        latest
    }
}

/// Who must state the same judgment for it to hold, recomputed from the
/// current topic facts at every read and statement commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredJudges {
    pub owner: Uuid,
    pub owner_is_member: bool,
    pub judges: BTreeSet<Uuid>,
}

/// The topic owner (when a current member) and every current related member.
pub fn required_judges(owner: Uuid, facts: &TopicAccessFacts) -> RequiredJudges {
    let owner_is_member = facts.members.contains(&owner);
    let mut judges: BTreeSet<Uuid> = facts
        .related
        .iter()
        .filter(|member| facts.members.contains(*member))
        .copied()
        .collect();
    if owner_is_member {
        judges.insert(owner);
    }
    RequiredJudges {
        owner,
        owner_is_member,
        judges,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingReason {
    /// The topic owner is not a current member: nothing can hold.
    OwnerNotMember,
    /// Fewer than two required judges: a judgment is made together.
    TooFewJudges,
    /// At least two current judges' latest judgments differ.
    Differ,
    /// A current judge has not stated in this round.
    Missing,
    /// Every current judge states the same judgment but no hold was recorded:
    /// only judge removal produces this; a judge must state again.
    JudgesChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundStatus {
    /// No statement in the current round.
    NotStated,
    Pending(PendingReason),
}

/// The current round computed from current facts. Recorded holds are never
/// changed by later membership or relatedness changes.
pub fn round_status(record: &ExecutionRecord, required: &RequiredJudges) -> RoundStatus {
    let current = record.current_round_statements();
    if current.is_empty() {
        return RoundStatus::NotStated;
    }
    let reason = if !required.owner_is_member {
        PendingReason::OwnerNotMember
    } else if required.judges.len() < 2 {
        PendingReason::TooFewJudges
    } else {
        let stated: BTreeSet<ExecutionJudgment> = required
            .judges
            .iter()
            .filter_map(|judge| current.get(judge).map(|entry| entry.1.judgment))
            .collect();
        if stated.len() > 1 {
            PendingReason::Differ
        } else if required
            .judges
            .iter()
            .any(|judge| !current.contains_key(judge))
        {
            PendingReason::Missing
        } else {
            PendingReason::JudgesChanged
        }
    };
    RoundStatus::Pending(reason)
}

/// The latest judgment request when it closed the latest closed round: no
/// judgment has held since it was recorded.
pub fn open_request(record: &ExecutionRecord) -> Option<&(Uuid, ExecutionJudgmentRequested)> {
    let last = record.requests.last()?;
    record
        .held
        .last()
        .is_none_or(|(_, held)| last.1.round > held.round)
        .then_some(last)
}

/// The operating state of an execution, separate from agreement and official
/// state: it changes only through a held judgment or a halting request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionState {
    NotJudged,
    Maintained,
    Restricted,
    Stopped,
    /// Halted pending a joint judgment after a reconsideration opened.
    Halted,
    Resumed,
}

/// A halting request that closed the latest closed round halts the execution;
/// otherwise the latest held judgment decides (a `JudgmentNeeded` request
/// changes nothing).
pub fn operating_state(record: &ExecutionRecord) -> ExecutionState {
    if open_request(record)
        .is_some_and(|(_, request)| request.effect == JudgmentRequestEffect::Halted)
    {
        return ExecutionState::Halted;
    }
    match record.held.last().map(|(_, held)| held.judgment) {
        None => ExecutionState::NotJudged,
        Some(ExecutionJudgment::Maintain) => ExecutionState::Maintained,
        Some(ExecutionJudgment::Restrict) => ExecutionState::Restricted,
        Some(ExecutionJudgment::Stop) => ExecutionState::Stopped,
        Some(ExecutionJudgment::Resume) => ExecutionState::Resumed,
    }
}

/// Unclassified executions are treated as irreversible.
pub fn treated_as_irreversible(reversibility: Reversibility) -> bool {
    matches!(
        reversibility,
        Reversibility::Irreversible | Reversibility::Unclassified
    )
}

/// The single state check for recording progress or completion.
pub fn progress_allowed(record: &ExecutionRecord) -> Result<(), ExecutionError> {
    if record.completed.is_some() {
        return Err(ExecutionError::Completed);
    }
    match operating_state(record) {
        ExecutionState::Stopped => Err(ExecutionError::Stopped),
        ExecutionState::Halted => Err(ExecutionError::Halted),
        _ => Ok(()),
    }
}

/// The judgments the execution can take now, before any per-person check: none
/// once complete, only `Stop`/`Resume` while stopped or halted, otherwise
/// everything but `Resume`.
pub fn allowed_judgments(record: &ExecutionRecord) -> Vec<ExecutionJudgment> {
    if record.completed.is_some() {
        Vec::new()
    } else if matches!(
        operating_state(record),
        ExecutionState::Stopped | ExecutionState::Halted
    ) {
        vec![ExecutionJudgment::Stop, ExecutionJudgment::Resume]
    } else {
        vec![
            ExecutionJudgment::Maintain,
            ExecutionJudgment::Restrict,
            ExecutionJudgment::Stop,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionError {
    NotRelated,
    NoOfficialContent,
    InvalidAssignee,
    NoSuchExecution,
    NotRecorder,
    NotJudge,
    Completed,
    Stopped,
    Halted,
    ResumeNotStopped,
    StoppedNeedsResume,
    HaltedNeedsJudgment,
    ConditionsRequired,
    InvalidContentReference,
    Conflict,
    /// The stored execution stream violates its own ordering rules.
    OutOfOrder,
}

impl core::fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotRelated => "Only related members can register executions.",
            Self::NoOfficialContent => "Register executions after the decision is official.",
            Self::InvalidAssignee => "Choose a related member as the assignee.",
            Self::NoSuchExecution => "There is no such execution.",
            Self::NotRecorder => "Only related members and the assignee can record progress.",
            Self::NotJudge => {
                "Only the topic owner and related members can state a judgment on an execution."
            }
            Self::Completed => "This execution is complete.",
            Self::Stopped => {
                "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume."
            }
            Self::Halted => {
                "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume."
            }
            Self::ResumeNotStopped => "Only a stopped execution can be resumed.",
            Self::StoppedNeedsResume => "A stopped execution can only be kept stopped or resumed.",
            Self::HaltedNeedsJudgment => "A halted execution can only be stopped or resumed.",
            Self::ConditionsRequired => "State the risk and conditions for this judgment.",
            Self::InvalidContentReference => {
                "Execution content references require a positive version."
            }
            Self::Conflict => "Conflict: the topic or this execution has changed.",
            Self::OutOfOrder => "The execution record is out of order.",
        })
    }
}

impl std::error::Error for ExecutionError {}

fn next_count(value: u64) -> Result<u64, ExecutionError> {
    value.checked_add(1).ok_or(ExecutionError::OutOfOrder)
}

fn record_mut(
    state: &mut ExecutionsState,
    execution_id: Uuid,
    topic_id: Uuid,
) -> Result<&mut ExecutionRecord, ExecutionError> {
    state
        .executions
        .iter_mut()
        .find(|record| {
            record.registered.execution_id == execution_id && record.registered.topic_id == topic_id
        })
        .ok_or(ExecutionError::OutOfOrder)
}

/// Fold one recorded execution-stream event with its header event id. Unknown
/// executions, number gaps, events after completion (progress, completion and
/// judgment requests) and round mismatches are ordering violations of the
/// stored stream (`OutOfOrder`).
pub fn evolve(
    state: &mut ExecutionsState,
    event_id: Uuid,
    event: &ExecutionEvent,
) -> Result<(), ExecutionError> {
    let stream_version = next_count(state.version)?;
    match event {
        ExecutionEvent::ExecutionRegistered(registered) => {
            let expected = u64::try_from(state.executions.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(ExecutionError::OutOfOrder)?;
            let duplicate = state
                .executions
                .iter()
                .any(|record| record.registered.execution_id == registered.execution_id);
            let other_topic = state
                .executions
                .first()
                .is_some_and(|record| record.registered.topic_id != registered.topic_id);
            if registered.number != expected || duplicate || other_topic {
                return Err(ExecutionError::OutOfOrder);
            }
            state.executions.push(ExecutionRecord {
                registered: registered.clone(),
                version: 1,
                progress: Vec::new(),
                completed: None,
                statements: Vec::new(),
                held: Vec::new(),
                requests: Vec::new(),
            });
        }
        ExecutionEvent::ExecutionProgressRecorded(progress) => {
            let record = record_mut(state, progress.execution_id, progress.topic_id)?;
            if record.completed.is_some() {
                return Err(ExecutionError::OutOfOrder);
            }
            record.version = next_count(record.version)?;
            record.progress.push((event_id, progress.clone()));
        }
        ExecutionEvent::ExecutionCompleted(completed) => {
            let record = record_mut(state, completed.execution_id, completed.topic_id)?;
            if record.completed.is_some() {
                return Err(ExecutionError::OutOfOrder);
            }
            record.version = next_count(record.version)?;
            record.completed = Some((event_id, completed.clone()));
        }
        ExecutionEvent::ExecutionJudgmentStated(stated) => {
            let record = record_mut(state, stated.execution_id, stated.topic_id)?;
            if stated.round != record.round() {
                return Err(ExecutionError::OutOfOrder);
            }
            record.version = next_count(record.version)?;
            record.statements.push((event_id, stated.clone()));
        }
        ExecutionEvent::ExecutionJudgmentHeld(held) => {
            let record = record_mut(state, held.execution_id, held.topic_id)?;
            if held.round != record.round() {
                return Err(ExecutionError::OutOfOrder);
            }
            record.version = next_count(record.version)?;
            record.held.push((event_id, held.clone()));
        }
        ExecutionEvent::JudgmentRequested(requested) => {
            let record = record_mut(state, requested.execution_id, requested.topic_id)?;
            if record.completed.is_some() || requested.round != record.round() {
                return Err(ExecutionError::OutOfOrder);
            }
            record.version = next_count(record.version)?;
            record.requests.push((event_id, requested.clone()));
        }
    }
    state.version = stream_version;
    Ok(())
}

fn record_for(
    state: &ExecutionsState,
    topic_id: Uuid,
    number: u64,
) -> Result<&ExecutionRecord, ExecutionError> {
    state
        .get(number)
        .filter(|record| record.registered.topic_id == topic_id)
        .ok_or(ExecutionError::NoSuchExecution)
}

/// Registers an execution linked to the current official record.
pub fn decide_register_execution(
    facts: &TopicAccessFacts,
    official: &OfficialState,
    state: &ExecutionsState,
    command: RegisterExecution,
) -> Result<ExecutionEvent, ExecutionError> {
    if !facts.members.contains(&command.registered_by)
        || !facts.related.contains(&command.registered_by)
    {
        return Err(ExecutionError::NotRelated);
    }
    if facts.version != command.topic_version {
        return Err(ExecutionError::Conflict);
    }
    if official.records.is_empty() {
        return Err(ExecutionError::NoOfficialContent);
    }
    if u64::try_from(official.records.len()).ok() != Some(command.official_version) {
        return Err(ExecutionError::Conflict);
    }
    if !facts.members.contains(&command.assignee) || !facts.related.contains(&command.assignee) {
        return Err(ExecutionError::InvalidAssignee);
    }
    if command.name.version == 0 || command.description.version == 0 {
        return Err(ExecutionError::InvalidContentReference);
    }
    let number = u64::try_from(state.executions.len())
        .ok()
        .and_then(|count| count.checked_add(1))
        .ok_or(ExecutionError::Conflict)?;
    Ok(ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
        execution_id: command.execution_id,
        number,
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        registered_by: command.registered_by,
        name: command.name,
        description: command.description,
        assignee: command.assignee,
        official_version: command.official_version,
        official_event_id: command.official_event_id,
        reversibility: command.reversibility,
    }))
}

/// Records progress or completion: current related members and the assignee
/// while still a member may record; stopped or complete executions refuse.
pub fn decide_record_progress(
    facts: &TopicAccessFacts,
    state: &ExecutionsState,
    command: RecordProgress,
) -> Result<ExecutionEvent, ExecutionError> {
    let record = record_for(state, command.topic_id, command.number)?;
    let member = facts.members.contains(&command.recorded_by);
    let related = member && facts.related.contains(&command.recorded_by);
    let assignee = member && record.registered.assignee == command.recorded_by;
    if !related && !assignee {
        return Err(ExecutionError::NotRecorder);
    }
    if record.version != command.version {
        return Err(ExecutionError::Conflict);
    }
    progress_allowed(record)?;
    if command.note.version == 0 {
        return Err(ExecutionError::InvalidContentReference);
    }
    let execution_id = record.registered.execution_id;
    Ok(if command.completes {
        ExecutionEvent::ExecutionCompleted(ExecutionCompleted {
            execution_id,
            topic_id: command.topic_id,
            completed_by: command.recorded_by,
            note: command.note,
        })
    } else {
        ExecutionEvent::ExecutionProgressRecorded(ExecutionProgressRecorded {
            execution_id,
            topic_id: command.topic_id,
            recorded_by: command.recorded_by,
            note: command.note,
        })
    })
}

/// Records one judge's statement and, when it makes every required judge's
/// latest statement in this round the same judgment, the held judgment in the
/// same result.
pub fn decide_state_judgment(
    facts: &TopicAccessFacts,
    owner: Uuid,
    state: &ExecutionsState,
    command: StateJudgment,
) -> Result<Vec<ExecutionEvent>, ExecutionError> {
    let record = record_for(state, command.topic_id, command.number)?;
    let required = required_judges(owner, facts);
    if !required.judges.contains(&command.judge) {
        return Err(ExecutionError::NotJudge);
    }
    if facts.version != command.topic_version || record.version != command.version {
        return Err(ExecutionError::Conflict);
    }
    if record.completed.is_some() {
        return Err(ExecutionError::Completed);
    }
    let operating = operating_state(record);
    let stopped = operating == ExecutionState::Stopped;
    let halted = operating == ExecutionState::Halted;
    match command.judgment {
        ExecutionJudgment::Resume if !stopped && !halted => {
            return Err(ExecutionError::ResumeNotStopped)
        }
        ExecutionJudgment::Maintain | ExecutionJudgment::Restrict if stopped => {
            return Err(ExecutionError::StoppedNeedsResume)
        }
        ExecutionJudgment::Maintain | ExecutionJudgment::Restrict if halted => {
            return Err(ExecutionError::HaltedNeedsJudgment)
        }
        _ => {}
    }
    if command.judgment != ExecutionJudgment::Stop && command.conditions.is_none() {
        return Err(ExecutionError::ConditionsRequired);
    }
    if command.reason.version == 0
        || command.review_condition.version == 0
        || command.conditions.as_ref().is_some_and(|r| r.version == 0)
    {
        return Err(ExecutionError::InvalidContentReference);
    }
    let round = record.round();
    let execution_id = record.registered.execution_id;
    let current = record.current_round_statements();
    let statements: Vec<HeldStatement> = required
        .judges
        .iter()
        .filter_map(|judge| {
            if *judge == command.judge {
                Some(HeldStatement {
                    judge: *judge,
                    statement_id: command.statement_id,
                })
            } else {
                current
                    .get(judge)
                    .filter(|entry| entry.1.judgment == command.judgment)
                    .map(|entry| HeldStatement {
                        judge: *judge,
                        statement_id: entry.0,
                    })
            }
        })
        .collect();
    let holds = required.owner_is_member
        && required.judges.len() >= 2
        && statements.len() == required.judges.len();
    let mut events = vec![ExecutionEvent::ExecutionJudgmentStated(
        ExecutionJudgmentStated {
            execution_id,
            topic_id: command.topic_id,
            topic_version: command.topic_version,
            round,
            judge: command.judge,
            judgment: command.judgment,
            reason: command.reason,
            conditions: command.conditions,
            review_condition: command.review_condition,
        },
    )];
    if holds {
        events.push(ExecutionEvent::ExecutionJudgmentHeld(
            ExecutionJudgmentHeld {
                execution_id,
                topic_id: command.topic_id,
                topic_version: command.topic_version,
                round,
                judgment: command.judgment,
                statements,
            },
        ));
    }
    Ok(events)
}

/// The judgment request a reconsideration records for one execution: it closes
/// the current round, and its effect follows the reversibility fixed at
/// registration.
pub fn judgment_request(
    record: &ExecutionRecord,
    command: &RequestJudgments,
) -> ExecutionJudgmentRequested {
    ExecutionJudgmentRequested {
        execution_id: record.registered.execution_id,
        topic_id: command.topic_id,
        topic_version: command.topic_version,
        round: record.round(),
        reconsideration: command.reconsideration,
        official_version: command.official_version,
        effect: if treated_as_irreversible(record.registered.reversibility) {
            JudgmentRequestEffect::Halted
        } else {
            JudgmentRequestEffect::JudgmentNeeded
        },
    }
}

/// One judgment request, in number order, for every incomplete execution of
/// the topic linked to the official version under reconsideration; executions
/// linked to another official version and complete ones are untouched. An
/// execution with an open request receives a new one for a new
/// reconsideration.
pub fn decide_request_judgments(
    state: &ExecutionsState,
    command: &RequestJudgments,
) -> Vec<ExecutionEvent> {
    state
        .executions
        .iter()
        .filter(|record| {
            record.registered.topic_id == command.topic_id
                && record.registered.official_version == command.official_version
                && record.completed.is_none()
        })
        .map(|record| ExecutionEvent::JudgmentRequested(judgment_request(record, command)))
        .collect()
}
