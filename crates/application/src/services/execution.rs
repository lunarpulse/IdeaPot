// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Execution records: related members register the work the team does under
//! the current official version, related members and the assignee record its
//! progress and completion, and the topic owner and every current related
//! member state judgments (maintain, restrict, stop, resume) that hold only
//! when every required judge states the same judgment in one round.
//!
//! Every execution of a topic lives on the topic's one execution stream, which
//! is attributed to the topic workbench, so each command and read is judged on
//! one `workbench_snapshot`. Commands declare exactly the topic stream (the
//! membership, relatedness and owner facts), the execution stream (numbers,
//! rounds and states) and, for a registration, the official stream; there is
//! no topic-wide guard. Execution states are never agreement or official
//! content, and no execution command writes anything else.
use super::reconsideration::fold_reconsiderations;
use super::workbench::WorkbenchError;
use super::{member_name, one_line, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ActorKind, ClockPort, CommandExecutionGuard, CommitBatch,
    CommitPort, ContentRef, ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdPort, IdempotencyKey, IdempotencyRecord, LedgerPosition, Principal, RecordedDomainEvent,
    TopicAccessFacts, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::{
    agreement,
    execution::{
        self, ExecutionError, ExecutionEvent, ExecutionJudgment, ExecutionJudgmentStated,
        ExecutionRecord, ExecutionState, ExecutionsState, JudgmentRequestEffect, PendingReason,
        RequestJudgments, RequiredJudges, Reversibility, RoundStatus,
    },
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::execution::{
    ExecutionJudgmentRequestWire, ExecutionJudgmentWire, ExecutionProgressWire, ExecutionStateWire,
    ExecutionWire, ExecutionsWire, HeldJudgmentWire, JudgeStatementWire, JudgmentRequestEffectWire,
    PendingReasonWire, RequiredJudgeWire, ReversibilityWire, RoundStatusWire,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

const SERVICE: &str = "execution";
const REGISTER: &str = "RegisterExecution";
const RECORD_PROGRESS: &str = "RecordExecutionProgress";
const COMPLETE: &str = "CompleteExecution";
const STATE_JUDGMENT: &str = "StateExecutionJudgment";

const NOT_HUMAN: &str = "Only a person can record executions.";

const NAME_MAX: usize = 120;
const DESCRIPTION_MAX: usize = 2000;
const NOTE_MAX: usize = 1000;
const REASON_MAX: usize = 1000;
const CONDITIONS_MAX: usize = 1000;
const REVIEW_MAX: usize = 500;

const NAME_MESSAGES: [&str; 3] = [
    "Name the execution.",
    "Keep the execution name on one line.",
    "Keep the execution name to 120 characters or fewer.",
];
const DESCRIPTION_MESSAGES: [&str; 3] = [
    "Describe the execution.",
    "Remove control characters from the description.",
    "Keep the description to 2000 characters or fewer.",
];
const PROGRESS_MESSAGES: [&str; 3] = [
    "Write a progress note.",
    "Remove control characters from the note.",
    "Keep the note to 1000 characters or fewer.",
];
const COMPLETION_MESSAGES: [&str; 3] = [
    "Write a completion note.",
    "Remove control characters from the note.",
    "Keep the note to 1000 characters or fewer.",
];
const REASON_MESSAGES: [&str; 3] = [
    "Give a reason for your judgment.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const CONDITIONS_MESSAGES: [&str; 3] = [
    "State the risk and conditions for this judgment.",
    "Remove control characters from the risk and conditions.",
    "Keep the risk and conditions to 1000 characters or fewer.",
];
const REVIEW_MESSAGES: [&str; 3] = [
    "State when this judgment should be reviewed.",
    "Remove control characters from the review condition.",
    "Keep the review condition to 500 characters or fewer.",
];

/// The ports an execution command reads and commits through.
#[derive(Clone, Copy)]
pub struct ExecutionPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Registers an execution linked to the official version the member saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterExecutionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub official_version: u64,
    pub name: String,
    pub description: String,
    /// The handle of a current related member.
    pub assignee: String,
    pub reversibility: Reversibility,
}

/// Records progress on, or the completion of, execution `number` at the
/// execution version the member saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordExecutionProgressRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub number: u64,
    pub version: u64,
    pub note: String,
    pub completes: bool,
}

/// States the caller's judgment on execution `number` at the execution
/// version the judge saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateExecutionJudgmentRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub number: u64,
    pub version: u64,
    pub judgment: ExecutionJudgment,
    pub reason: String,
    /// Risk and conditions; blank is none.
    pub conditions: Option<String>,
    pub review_condition: String,
}

/// Receipt of an execution command; the cursor is filled from the commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub number: u64,
    /// The execution's version after the commit.
    pub version: u64,
    /// The judgment that holds because of this statement, if it completed one.
    pub held: Option<ExecutionJudgment>,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    number: u64,
    version: u64,
    held: Option<ExecutionJudgment>,
}

fn invalid(message: &str) -> WorkbenchError {
    WorkbenchError::Invalid(message.into())
}

fn problem(found: LineProblem, messages: [&str; 3]) -> WorkbenchError {
    invalid(match found {
        LineProblem::Empty => messages[0],
        LineProblem::Control => messages[1],
        LineProblem::TooLong => messages[2],
    })
}

fn block<'t>(
    text: &'t str,
    max_chars: usize,
    messages: [&str; 3],
) -> Result<&'t str, WorkbenchError> {
    text_block(text, max_chars).map_err(|found| problem(found, messages))
}

/// Domain refusals keep their own sentence; stale views are `Conflict`, and a
/// bad stored reference or stream order is the service being unavailable.
fn execution_error(error: ExecutionError) -> WorkbenchError {
    match error {
        ExecutionError::Conflict => WorkbenchError::Conflict,
        ExecutionError::InvalidContentReference | ExecutionError::OutOfOrder => {
            WorkbenchError::Unavailable
        }
        other => WorkbenchError::Invalid(other.to_string()),
    }
}

fn reversibility_code(reversibility: Reversibility) -> u8 {
    match reversibility {
        Reversibility::Reversible => 0,
        Reversibility::Irreversible => 1,
        Reversibility::Unclassified => 2,
    }
}

fn judgment_code(judgment: ExecutionJudgment) -> u8 {
    match judgment {
        ExecutionJudgment::Maintain => 0,
        ExecutionJudgment::Restrict => 1,
        ExecutionJudgment::Stop => 2,
        ExecutionJudgment::Resume => 3,
    }
}

/// Byte length (u64 big-endian) followed by the UTF-8 bytes.
fn length_prefixed(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

/// The person behind a command: an unparsable id is `not found`, and anyone
/// but a person is refused before any read or guard.
fn person(principal: &Principal) -> Result<Uuid, WorkbenchError> {
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    if principal.actor.kind != ActorKind::Human {
        return Err(invalid(NOT_HUMAN));
    }
    Ok(principal_id)
}

fn command_key(
    principal_id: Uuid,
    command_type: &str,
    topic_id: Uuid,
    command_id: Uuid,
) -> IdempotencyKey {
    IdempotencyKey {
        principal_id,
        command_type: command_type.into(),
        scope_marker: topic_id.to_string(),
        key: command_id,
    }
}

/// The command guard and the one snapshot the command is judged on. A
/// non-member and a missing topic are both `not found`.
async fn member_snapshot(
    ports: &ExecutionPorts<'_>,
    key: &IdempotencyKey,
    topic_id: Uuid,
    principal_id: Uuid,
) -> Result<(Box<dyn CommandExecutionGuard>, WorkbenchSnapshot), WorkbenchError> {
    let guard = ports.commit.acquire_command_guard(key).await?;
    let snapshot = ports
        .reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    Ok((guard, snapshot))
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<ExecutionReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    Ok(ExecutionReceipt {
        number: stored.number,
        version: stored.version,
        held: stored.held,
        cursor: cursor_tokens
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?,
    })
}

/// The stored receipt for this key and digest. Called only after the
/// membership and command permission checks, so a person who lost them gets
/// no replay.
async fn replayed(
    commit: &dyn CommitPort,
    key: &IdempotencyKey,
    digest: [u8; 32],
) -> Result<Option<ExecutionReceipt>, WorkbenchError> {
    match commit.lookup_idempotent(key, digest).await? {
        Some(stored) => Ok(Some(receipt(&stored.result_bytes, stored.cursor_tokens)?)),
        None => Ok(None),
    }
}

fn new_content(ids: &dyn IdPort, body: &str, writes: &mut Vec<ContentWrite>) -> ContentRef {
    let reference = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    writes.push(ContentWrite {
        reference: reference.clone(),
        body: body.to_owned(),
    });
    reference
}

/// One judged execution change, ready to commit on the topic's execution stream.
struct Judged {
    /// Each event with its header event id.
    events: Vec<(Uuid, ExecutionEvent)>,
    expected_versions: Vec<ExpectedStreamVersion>,
    content_writes: Vec<ContentWrite>,
    stored: StoredReceipt,
}

/// The idempotency identity of one command.
struct Identity {
    key: IdempotencyKey,
    digest: [u8; 32],
}

async fn commit_judged(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
    identity: Identity,
    judged: Judged,
) -> Result<ExecutionReceipt, WorkbenchError> {
    let stream_id = execution::execution_stream_id(topic_id);
    let recorded_at = ports.clock.now_micros();
    let command_id = identity.key.key;
    let events = judged
        .events
        .into_iter()
        .map(|(event_id, event)| {
            let event = DomainEvent::Execution(event);
            RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id,
                    causation_id: command_id,
                    correlation_id: command_id,
                    actor: principal.actor.clone(),
                    recorded_at,
                    stream_id,
                    payload: crate::canonicalize(&event),
                },
                event,
            }
        })
        .collect();
    let result_bytes =
        serde_json::to_vec(&judged.stored).map_err(|_| WorkbenchError::Unavailable)?;
    let committed = ports
        .commit
        .commit(CommitBatch {
            expected_versions: judged.expected_versions,
            topic_guard: None,
            events,
            content_writes: judged.content_writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: identity.key,
                request_digest: identity.digest,
                result_bytes,
            },
        })
        .await?;
    receipt(&committed.result_bytes, committed.cursor_tokens)
}

/// The topic stream at the judged version: membership, relatedness and owner.
fn topic_expected(facts: &TopicAccessFacts) -> ExpectedStreamVersion {
    ExpectedStreamVersion {
        stream_id: facts.topic_id,
        version: facts.version,
    }
}

/// The execution stream at the judged version, the stream written.
fn execution_expected(topic_id: Uuid, state: &ExecutionsState) -> ExpectedStreamVersion {
    ExpectedStreamVersion {
        stream_id: execution::execution_stream_id(topic_id),
        version: state.version,
    }
}

/// Whether `member` may record progress on `record`: a current related
/// member, or the assignee while a current topic member.
fn may_record(facts: &TopicAccessFacts, record: &ExecutionRecord, member: Uuid) -> bool {
    facts.related.contains(&member)
        || (record.registered.assignee == member && facts.members.contains(&member))
}

/// The executions of the snapshot's topic, folded from its execution stream
/// in ledger order. Reads nothing beyond the snapshot, so 5.7 and 5.9 share
/// the snapshot they already took.
pub fn fold_executions(snapshot: &WorkbenchSnapshot) -> Result<ExecutionsState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = execution::execution_stream_id(topic_id);
    let mut state = ExecutionsState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::Execution(event) = &recorded.event {
            if recorded.header.stream_id == stream_id && event.topic_id() == topic_id {
                execution::evolve(&mut state, recorded.header.event_id, event)
                    .map_err(|_| WorkbenchError::Unavailable)?;
            }
        }
    }
    Ok(state)
}

/// The topic owner (the product owner of its executions) from the snapshot's
/// `TopicOpened`.
pub fn topic_owner(snapshot: &WorkbenchSnapshot) -> Result<Uuid, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::TopicOpened(opened) if opened.topic_id == topic_id => {
                Some(opened.owner_id)
            }
            _ => None,
        })
        .ok_or(WorkbenchError::Unavailable)
}

/// The official history and the header event id of its current record
/// (`None` before the first officialization).
fn fold_official(snapshot: &WorkbenchSnapshot) -> (agreement::OfficialState, Option<Uuid>) {
    let topic_id = snapshot.access.facts.topic_id;
    let mut official = agreement::OfficialState::default();
    let mut current = None;
    for recorded in &snapshot.events {
        agreement::evolve_official(&mut official, &recorded.event);
        if let DomainEvent::DecisionOfficialized(record) = &recorded.event {
            if record.topic_id == topic_id {
                current = Some(recorded.header.event_id);
            }
        }
    }
    (official, current)
}

/// The one current related member whose handle is exactly `handle`.
fn related_by_handle(snapshot: &WorkbenchSnapshot, handle: &str) -> Option<Uuid> {
    let facts = &snapshot.access.facts;
    let mut found = facts.related.iter().filter(|member| {
        facts.members.contains(member)
            && snapshot
                .handles
                .get(member)
                .is_some_and(|known| known == handle)
    });
    let first = *found.next()?;
    found.next().is_none().then_some(first)
}

/// Registers an execution on the topic's execution stream.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise) and relatedness, and only
/// then an idempotent replay. The batch declares the topic, official and
/// execution streams and no topic-wide guard.
pub async fn register_execution(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: RegisterExecutionRequest,
) -> Result<ExecutionReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        REGISTER,
        topic_id,
        register_inner(ports, principal, request),
    )
    .await
}

fn register_digest(
    request: &RegisterExecutionRequest,
    assignee: &str,
    name: &str,
    description: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-register-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.official_version.to_be_bytes());
    hasher.update([reversibility_code(request.reversibility)]);
    length_prefixed(&mut hasher, assignee);
    length_prefixed(&mut hasher, name);
    length_prefixed(&mut hasher, description);
    hasher.finalize().into()
}

async fn register_inner(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: RegisterExecutionRequest,
) -> Result<(ExecutionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let name = one_line(&request.name, NAME_MAX).map_err(|found| problem(found, NAME_MESSAGES))?;
    let description = block(&request.description, DESCRIPTION_MAX, DESCRIPTION_MESSAGES)?;
    let assignee = request.assignee.trim();
    if assignee.is_empty() {
        return Err(execution_error(ExecutionError::InvalidAssignee));
    }
    let topic_id = request.topic_id;
    let identity = Identity {
        key: command_key(principal_id, REGISTER, topic_id, request.command_id),
        digest: register_digest(&request, assignee, name, description),
    };
    let (_guard, snapshot) = member_snapshot(ports, &identity.key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    if !facts.related.contains(&principal_id) {
        return Err(execution_error(ExecutionError::NotRelated));
    }
    // Authorized above, so a replay is served only to a current related member.
    if let Some(replay) = replayed(ports.commit, &identity.key, identity.digest).await? {
        return Ok((replay, true));
    }
    let state = fold_executions(&snapshot)?;
    let (official, official_event_id) = fold_official(&snapshot);
    let mut content_writes = Vec::new();
    let command = execution::RegisterExecution {
        execution_id: ports.ids.next_uuid(),
        topic_id,
        topic_version: facts.version,
        registered_by: principal_id,
        name: new_content(ports.ids, name, &mut content_writes),
        description: new_content(ports.ids, description, &mut content_writes),
        // An unknown, ambiguous or unrelated handle resolves to no member, so
        // the domain refuses it as `InvalidAssignee` in its own order.
        assignee: related_by_handle(&snapshot, assignee).unwrap_or_else(Uuid::nil),
        official_version: request.official_version,
        // Without an official record the domain refuses before reading this.
        official_event_id: official_event_id.unwrap_or_else(Uuid::nil),
        reversibility: request.reversibility,
    };
    let event = execution::decide_register_execution(facts, &official, &state, command)
        .map_err(execution_error)?;
    let ExecutionEvent::ExecutionRegistered(registered) = &event else {
        return Err(WorkbenchError::Unavailable);
    };
    let number = registered.number;
    let (_, reconsiderations) = fold_reconsiderations(&snapshot)?;
    let mut events = Vec::with_capacity(2);
    if let Some(open) = reconsiderations
        .open()
        .filter(|open| open.opened.official_version == registered.official_version)
    {
        let record = ExecutionRecord {
            registered: registered.clone(),
            version: 1,
            progress: Vec::new(),
            completed: None,
            statements: Vec::new(),
            held: Vec::new(),
            requests: Vec::new(),
        };
        let request_event = execution::judgment_request(
            &record,
            &RequestJudgments {
                topic_id,
                topic_version: facts.version,
                reconsideration: open.opened.reconsideration,
                official_version: open.opened.official_version,
            },
        );
        events.push((ports.ids.next_event_id(), event));
        events.push((
            ports.ids.next_event_id(),
            ExecutionEvent::JudgmentRequested(request_event),
        ));
    } else {
        events.push((ports.ids.next_event_id(), event));
    }
    let version = events.len() as u64;
    let judged = Judged {
        events,
        expected_versions: vec![
            topic_expected(facts),
            // The linked official version is the current one.
            ExpectedStreamVersion {
                stream_id: agreement::official_stream_id(topic_id),
                version: official.version,
            },
            execution_expected(topic_id, &state),
        ],
        content_writes,
        stored: StoredReceipt {
            number,
            version,
            held: None,
        },
    };
    let receipt = commit_judged(ports, principal, topic_id, identity, judged).await?;
    Ok((receipt, false))
}

/// Records progress on, or the completion of, an execution.
///
/// Same order as a registration; the permission is a current related member
/// or the assignee while a current member. The batch declares the topic and
/// execution streams and no topic-wide guard.
pub async fn record_execution_progress(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: RecordExecutionProgressRequest,
) -> Result<ExecutionReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    let command_type = if request.completes {
        COMPLETE
    } else {
        RECORD_PROGRESS
    };
    super::observe::command(
        SERVICE,
        command_type,
        topic_id,
        progress_inner(ports, principal, request, command_type),
    )
    .await
}

fn progress_digest(request: &RecordExecutionProgressRequest, note: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-progress-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.number.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    hasher.update([u8::from(request.completes)]);
    length_prefixed(&mut hasher, note);
    hasher.finalize().into()
}

async fn progress_inner(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: RecordExecutionProgressRequest,
    command_type: &str,
) -> Result<(ExecutionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let messages = if request.completes {
        COMPLETION_MESSAGES
    } else {
        PROGRESS_MESSAGES
    };
    let note = block(&request.note, NOTE_MAX, messages)?;
    let topic_id = request.topic_id;
    let identity = Identity {
        key: command_key(principal_id, command_type, topic_id, request.command_id),
        digest: progress_digest(&request, note),
    };
    let (_guard, snapshot) = member_snapshot(ports, &identity.key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_executions(&snapshot)?;
    let record = state
        .get(request.number)
        .ok_or_else(|| execution_error(ExecutionError::NoSuchExecution))?;
    if !may_record(facts, record, principal_id) {
        return Err(execution_error(ExecutionError::NotRecorder));
    }
    // Authorized above, so a replay is served only to a current recorder.
    if let Some(replay) = replayed(ports.commit, &identity.key, identity.digest).await? {
        return Ok((replay, true));
    }
    let mut content_writes = Vec::new();
    let event = execution::decide_record_progress(
        facts,
        &state,
        execution::RecordProgress {
            topic_id,
            number: request.number,
            version: request.version,
            recorded_by: principal_id,
            note: new_content(ports.ids, note, &mut content_writes),
            completes: request.completes,
        },
    )
    .map_err(execution_error)?;
    let judged = Judged {
        events: vec![(ports.ids.next_event_id(), event)],
        expected_versions: vec![topic_expected(facts), execution_expected(topic_id, &state)],
        content_writes,
        stored: StoredReceipt {
            number: request.number,
            version: record.version + 1,
            held: None,
        },
    };
    let receipt = commit_judged(ports, principal, topic_id, identity, judged).await?;
    Ok((receipt, false))
}

/// States the caller's judgment on an execution; when every required judge's
/// latest statement in the round is now the same judgment, the same batch
/// records that it holds.
///
/// Same order as a registration; the permission is being a required judge
/// (the owner while a current member, and every current related member),
/// recomputed from the snapshot. The batch declares the topic and execution
/// streams and no topic-wide guard.
pub async fn state_execution_judgment(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: StateExecutionJudgmentRequest,
) -> Result<ExecutionReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        STATE_JUDGMENT,
        topic_id,
        judgment_inner(ports, principal, request),
    )
    .await
}

/// Whether a judgment must state its risk and conditions.
fn needs_conditions(judgment: ExecutionJudgment) -> bool {
    !matches!(judgment, ExecutionJudgment::Stop)
}

fn judgment_digest(
    request: &StateExecutionJudgmentRequest,
    reason: &str,
    conditions: Option<&str>,
    review_condition: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"execution-judgment-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.number.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    hasher.update([judgment_code(request.judgment)]);
    length_prefixed(&mut hasher, reason);
    hasher.update([u8::from(conditions.is_some())]);
    if let Some(conditions) = conditions {
        length_prefixed(&mut hasher, conditions);
    }
    length_prefixed(&mut hasher, review_condition);
    hasher.finalize().into()
}

async fn judgment_inner(
    ports: &ExecutionPorts<'_>,
    principal: &Principal,
    request: StateExecutionJudgmentRequest,
) -> Result<(ExecutionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let reason = block(&request.reason, REASON_MAX, REASON_MESSAGES)?;
    let conditions = match request
        .conditions
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(text) => Some(block(text, CONDITIONS_MAX, CONDITIONS_MESSAGES)?),
        None if needs_conditions(request.judgment) => {
            return Err(execution_error(ExecutionError::ConditionsRequired));
        }
        None => None,
    };
    let review_condition = block(&request.review_condition, REVIEW_MAX, REVIEW_MESSAGES)?;
    let topic_id = request.topic_id;
    let identity = Identity {
        key: command_key(principal_id, STATE_JUDGMENT, topic_id, request.command_id),
        digest: judgment_digest(&request, reason, conditions, review_condition),
    };
    let (_guard, snapshot) = member_snapshot(ports, &identity.key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let owner = topic_owner(&snapshot)?;
    if !execution::required_judges(owner, facts)
        .judges
        .contains(&principal_id)
    {
        return Err(execution_error(ExecutionError::NotJudge));
    }
    // Authorized above, so a replay is served only to a current required judge.
    if let Some(replay) = replayed(ports.commit, &identity.key, identity.digest).await? {
        return Ok((replay, true));
    }
    let state = fold_executions(&snapshot)?;
    let before = state.get(request.number).map(|record| record.version);
    let statement_id = ports.ids.next_event_id();
    let mut content_writes = Vec::new();
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let conditions = conditions.map(|text| new_content(ports.ids, text, &mut content_writes));
    let review_condition = new_content(ports.ids, review_condition, &mut content_writes);
    let events = execution::decide_state_judgment(
        facts,
        owner,
        &state,
        execution::StateJudgment {
            topic_id,
            topic_version: facts.version,
            number: request.number,
            version: request.version,
            judge: principal_id,
            statement_id,
            judgment: request.judgment,
            reason,
            conditions,
            review_condition,
        },
    )
    .map_err(execution_error)?;
    let version = before.ok_or(WorkbenchError::Unavailable)? + events.len() as u64;
    let held = events.iter().find_map(|event| match event {
        ExecutionEvent::ExecutionJudgmentHeld(held) => Some(held.judgment),
        _ => None,
    });
    // The statement carries the id the held record refers to.
    let events = events
        .into_iter()
        .enumerate()
        .map(|(index, event)| {
            let event_id = if index == 0 {
                statement_id
            } else {
                ports.ids.next_event_id()
            };
            (event_id, event)
        })
        .collect();
    let judged = Judged {
        events,
        expected_versions: vec![topic_expected(facts), execution_expected(topic_id, &state)],
        content_writes,
        stored: StoredReceipt {
            number: request.number,
            version,
            held,
        },
    };
    let receipt = commit_judged(ports, principal, topic_id, identity, judged).await?;
    Ok((receipt, false))
}

/// One progress or completion record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressView {
    pub event_id: Uuid,
    pub recorded_by_id: Uuid,
    /// The handle while a current topic member, otherwise `a former member`.
    pub recorded_by: String,
    pub note: String,
    pub recorded_at_micros: i64,
    pub completes: bool,
}

/// One judgment statement with its bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementView {
    /// The statement event's header id.
    pub statement_id: Uuid,
    pub judge_id: Uuid,
    /// The handle while a current topic member, otherwise `a former member`.
    pub judge: String,
    pub judgment: ExecutionJudgment,
    pub reason: String,
    pub conditions: Option<String>,
    pub review_condition: String,
    pub topic_version: u64,
    pub stated_at_micros: i64,
}

/// A current required judge and their latest statement in the current round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeView {
    pub member_id: Uuid,
    pub handle: String,
    pub owner: bool,
    pub related: bool,
    pub statement: Option<StatementView>,
}

/// A judgment that held, with every statement it included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldView {
    pub event_id: Uuid,
    pub round: u64,
    pub judgment: ExecutionJudgment,
    pub topic_version: u64,
    pub held_at_micros: i64,
    /// In the recorded (judge id) order.
    pub statements: Vec<StatementView>,
}

/// An outstanding request for a fresh joint judgment. No actor or event ids
/// cross the wire boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgmentRequestView {
    pub reconsideration: u64,
    pub official_version: u64,
    pub effect: JudgmentRequestEffect,
    pub topic_version: u64,
    pub requested_at_micros: i64,
    pub reconsideration_open: bool,
}

pub(crate) fn request_view(
    record: &ExecutionRecord,
    reconsiderations: &agreement::reconsideration::ReconsiderationState,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<Option<JudgmentRequestView>, WorkbenchError> {
    if record.completed.is_some() {
        return Ok(None);
    }
    let Some((event_id, request)) = execution::open_request(record) else {
        return Ok(None);
    };
    Ok(Some(JudgmentRequestView {
        reconsideration: request.reconsideration,
        official_version: request.official_version,
        effect: request.effect,
        topic_version: request.topic_version,
        requested_at_micros: recorded_at
            .get(event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?,
        reconsideration_open: reconsiderations
            .open()
            .is_some_and(|open| open.opened.reconsideration == request.reconsideration),
    }))
}

/// One execution as authorized for one viewer. Ids stay in the application
/// (5.7 and 5.9 consume them); viewers only ever receive handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionView {
    /// The folded domain facts.
    pub record: ExecutionRecord,
    pub name: String,
    pub description: String,
    pub assignee: String,
    pub registered_by: String,
    pub registered_at_micros: i64,
    pub state: ExecutionState,
    pub request: Option<JudgmentRequestView>,
    /// Ledger order; a completion is last.
    pub progress: Vec<ProgressView>,
    pub round: u64,
    pub round_status: RoundStatus,
    /// The topic owner first, then the other judges by handle.
    pub judges: Vec<JudgeView>,
    /// Newest first.
    pub held: Vec<HeldView>,
    pub viewer_may_record_progress: bool,
    pub allowed_judgments: Vec<ExecutionJudgment>,
}

/// A topic's executions at one topic version, for one viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Executions {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub current_official_version: Option<u64>,
    /// The required judges recomputed from the snapshot's facts.
    pub required: RequiredJudges,
    pub viewer_may_register: bool,
    /// Current related members' handles, ascending; empty unless the viewer
    /// may register.
    pub assignable: Vec<String>,
    /// Ascending by number.
    pub executions: Vec<ExecutionView>,
}

/// What one read shares across its executions.
struct ReadContext<'s> {
    snapshot: &'s WorkbenchSnapshot,
    required: &'s RequiredJudges,
    viewer: Uuid,
    /// Header `recorded_at` of each execution event, by header event id.
    recorded_at: BTreeMap<Uuid, i64>,
    /// Header `recorded_at` of each registration, by execution id.
    registered_at: BTreeMap<Uuid, i64>,
    reconsiderations: agreement::reconsideration::ReconsiderationState,
}

/// The judgments `viewer` may state now: none unless a required judge.
fn allowed_judgments(
    record: &ExecutionRecord,
    required: &RequiredJudges,
    viewer: Uuid,
) -> Vec<ExecutionJudgment> {
    if required.judges.contains(&viewer) {
        execution::allowed_judgments(record)
    } else {
        Vec::new()
    }
}

/// Execution reads for current topic members, related or not: everyone reads
/// the same executions, progress, judgments and judge handles; only the
/// viewer flags differ.
pub struct ExecutionService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl ExecutionService {
    pub fn new(
        reads: Arc<dyn WorkbenchReadPort>,
        access: Arc<dyn AccessReadPort>,
        content: Arc<dyn ContentStorePort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self {
            reads,
            access,
            content,
            clock,
        }
    }

    async fn body(&self, reference: &ContentRef) -> Result<String, WorkbenchError> {
        self.content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
    }

    async fn optional_body(
        &self,
        reference: Option<&ContentRef>,
    ) -> Result<Option<String>, WorkbenchError> {
        match reference {
            Some(reference) => Ok(Some(self.body(reference).await?)),
            None => Ok(None),
        }
    }

    fn at(context: &ReadContext<'_>, event_id: Uuid) -> Result<i64, WorkbenchError> {
        context
            .recorded_at
            .get(&event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)
    }

    /// The statement's view, reading its bodies once per read.
    async fn statement(
        &self,
        context: &ReadContext<'_>,
        cache: &mut BTreeMap<Uuid, StatementView>,
        statement_id: Uuid,
        stated: &ExecutionJudgmentStated,
    ) -> Result<StatementView, WorkbenchError> {
        if let Some(view) = cache.get(&statement_id) {
            return Ok(view.clone());
        }
        let view = StatementView {
            statement_id,
            judge_id: stated.judge,
            judge: member_name(context.snapshot, stated.judge),
            judgment: stated.judgment,
            reason: self.body(&stated.reason).await?,
            conditions: self.optional_body(stated.conditions.as_ref()).await?,
            review_condition: self.body(&stated.review_condition).await?,
            topic_version: stated.topic_version,
            stated_at_micros: Self::at(context, statement_id)?,
        };
        cache.insert(statement_id, view.clone());
        Ok(view)
    }

    async fn execution(
        &self,
        context: &ReadContext<'_>,
        record: &ExecutionRecord,
    ) -> Result<ExecutionView, WorkbenchError> {
        let snapshot = context.snapshot;
        let facts = &snapshot.access.facts;
        let registered = &record.registered;
        let mut progress = Vec::with_capacity(record.progress.len() + 1);
        for (event_id, recorded) in &record.progress {
            progress.push(ProgressView {
                event_id: *event_id,
                recorded_by_id: recorded.recorded_by,
                recorded_by: member_name(snapshot, recorded.recorded_by),
                note: self.body(&recorded.note).await?,
                recorded_at_micros: Self::at(context, *event_id)?,
                completes: false,
            });
        }
        if let Some((event_id, completed)) = &record.completed {
            progress.push(ProgressView {
                event_id: *event_id,
                recorded_by_id: completed.completed_by,
                recorded_by: member_name(snapshot, completed.completed_by),
                note: self.body(&completed.note).await?,
                recorded_at_micros: Self::at(context, *event_id)?,
                completes: true,
            });
        }

        let mut cache = BTreeMap::new();
        let current = record.current_round_statements();
        let mut judges = Vec::with_capacity(context.required.judges.len());
        for judge in &context.required.judges {
            let statement = match current.get(judge) {
                Some((statement_id, stated)) => Some(
                    self.statement(context, &mut cache, *statement_id, stated)
                        .await?,
                ),
                None => None,
            };
            judges.push(JudgeView {
                member_id: *judge,
                handle: member_name(snapshot, *judge),
                owner: *judge == context.required.owner,
                related: facts.related.contains(judge),
                statement,
            });
        }
        judges.sort_by(|left, right| {
            right
                .owner
                .cmp(&left.owner)
                .then_with(|| left.handle.cmp(&right.handle))
                .then_with(|| left.member_id.cmp(&right.member_id))
        });

        let mut held = Vec::with_capacity(record.held.len());
        for (event_id, holding) in record.held.iter().rev() {
            let mut statements = Vec::with_capacity(holding.statements.len());
            for included in &holding.statements {
                let (statement_id, stated) = record
                    .statements
                    .iter()
                    .find(|(statement_id, _)| *statement_id == included.statement_id)
                    .ok_or(WorkbenchError::Unavailable)?;
                statements.push(
                    self.statement(context, &mut cache, *statement_id, stated)
                        .await?,
                );
            }
            held.push(HeldView {
                event_id: *event_id,
                round: holding.round,
                judgment: holding.judgment,
                topic_version: holding.topic_version,
                held_at_micros: Self::at(context, *event_id)?,
                statements,
            });
        }

        Ok(ExecutionView {
            record: record.clone(),
            name: self.body(&registered.name).await?,
            description: self.body(&registered.description).await?,
            assignee: member_name(snapshot, registered.assignee),
            registered_by: member_name(snapshot, registered.registered_by),
            registered_at_micros: context
                .registered_at
                .get(&registered.execution_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?,
            state: execution::operating_state(record),
            request: request_view(record, &context.reconsiderations, &context.recorded_at)?,
            progress,
            round: record.round(),
            round_status: execution::round_status(record, context.required),
            judges,
            held,
            viewer_may_record_progress: may_record(facts, record, context.viewer),
            allowed_judgments: allowed_judgments(record, context.required, context.viewer),
        })
    }

    /// The executions of one topic for `viewer`, with the position the read
    /// reflects. Non-members, missing topics and topics the viewer was
    /// removed from during the read are all `NotFound`; a topic that advanced
    /// during the read is a `Conflict`.
    pub async fn executions(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(Executions, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let facts = &snapshot.access.facts;
        let state = fold_executions(&snapshot)?;
        let owner = topic_owner(&snapshot)?;
        let required = execution::required_judges(owner, facts);
        let (official, reconsiderations) = fold_reconsiderations(&snapshot)?;
        let stream_id = execution::execution_stream_id(topic_id);
        let mut recorded_at = BTreeMap::new();
        let mut registered_at = BTreeMap::new();
        for recorded in &snapshot.events {
            if let DomainEvent::Execution(event) = &recorded.event {
                if recorded.header.stream_id != stream_id {
                    continue;
                }
                recorded_at.insert(recorded.header.event_id, recorded.header.recorded_at);
                if let ExecutionEvent::ExecutionRegistered(registered) = event {
                    registered_at.insert(registered.execution_id, recorded.header.recorded_at);
                }
            }
        }
        let viewer_may_register = facts.related.contains(&viewer);
        let mut assignable = Vec::new();
        if viewer_may_register {
            assignable = facts
                .related
                .iter()
                .filter(|member| facts.members.contains(member))
                .filter_map(|member| snapshot.handles.get(member).cloned())
                .collect();
            assignable.sort();
        }
        let context = ReadContext {
            snapshot: &snapshot,
            required: &required,
            viewer,
            recorded_at,
            registered_at,
            reconsiderations,
        };
        let mut executions = Vec::with_capacity(state.executions.len());
        for record in &state.executions {
            executions.push(self.execution(&context, record).await?);
        }
        let read = Executions {
            topic_id,
            topic_version: facts.version,
            current_official_version: official
                .records
                .last()
                .map(|record| record.official_version),
            required: required.clone(),
            viewer_may_register,
            assignable,
            executions,
        };
        let recheck = AccessService::new(self.access.clone())
            .topic_access(viewer, topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !recheck.allowed {
            return Err(WorkbenchError::NotFound);
        }
        if recheck.topic_version != facts.version {
            return Err(WorkbenchError::Conflict);
        }
        Ok((read, snapshot.access.authorization_position))
    }

    /// The S-02 "Executions" section: handles only, with no member,
    /// execution, event or content ids.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ExecutionsWire, LedgerPosition), WorkbenchError> {
        let (read, position) = self.executions(viewer, topic_id).await?;
        Ok((
            ExecutionsWire {
                schema_version: 1,
                topic_version: read.topic_version,
                read_at_micros: self.clock.now_micros(),
                current_official_version: read.current_official_version,
                viewer_may_register: read.viewer_may_register,
                assignable: read.assignable,
                executions: read.executions.into_iter().map(execution_wire).collect(),
            },
            position,
        ))
    }
}

pub(crate) fn reversibility_wire(reversibility: Reversibility) -> ReversibilityWire {
    match reversibility {
        Reversibility::Reversible => ReversibilityWire::Reversible,
        Reversibility::Irreversible => ReversibilityWire::Irreversible,
        Reversibility::Unclassified => ReversibilityWire::Unclassified,
    }
}

pub(crate) fn judgment_wire(judgment: ExecutionJudgment) -> ExecutionJudgmentWire {
    match judgment {
        ExecutionJudgment::Maintain => ExecutionJudgmentWire::Maintain,
        ExecutionJudgment::Restrict => ExecutionJudgmentWire::Restrict,
        ExecutionJudgment::Stop => ExecutionJudgmentWire::Stop,
        ExecutionJudgment::Resume => ExecutionJudgmentWire::Resume,
    }
}

pub(crate) fn state_wire(state: ExecutionState) -> ExecutionStateWire {
    match state {
        ExecutionState::NotJudged => ExecutionStateWire::NotJudged,
        ExecutionState::Maintained => ExecutionStateWire::Maintained,
        ExecutionState::Restricted => ExecutionStateWire::Restricted,
        ExecutionState::Stopped => ExecutionStateWire::Stopped,
        ExecutionState::Halted => ExecutionStateWire::Halted,
        ExecutionState::Resumed => ExecutionStateWire::Resumed,
    }
}

fn pending_wire(reason: PendingReason) -> PendingReasonWire {
    match reason {
        PendingReason::OwnerNotMember => PendingReasonWire::OwnerNotMember,
        PendingReason::TooFewJudges => PendingReasonWire::TooFewJudges,
        PendingReason::Differ => PendingReasonWire::Differ,
        PendingReason::Missing => PendingReasonWire::Missing,
        PendingReason::JudgesChanged => PendingReasonWire::JudgesChanged,
    }
}

fn statement_wire(statement: StatementView) -> JudgeStatementWire {
    JudgeStatementWire {
        judge: statement.judge,
        judgment: judgment_wire(statement.judgment),
        reason: statement.reason,
        conditions: statement.conditions,
        review_condition: statement.review_condition,
        topic_version: statement.topic_version,
        stated_at_micros: statement.stated_at_micros,
    }
}

pub(crate) fn request_wire(request: JudgmentRequestView) -> ExecutionJudgmentRequestWire {
    ExecutionJudgmentRequestWire {
        reconsideration: request.reconsideration,
        official_version: request.official_version,
        effect: match request.effect {
            JudgmentRequestEffect::Halted => JudgmentRequestEffectWire::Halted,
            JudgmentRequestEffect::JudgmentNeeded => JudgmentRequestEffectWire::JudgmentNeeded,
        },
        topic_version: request.topic_version,
        requested_at_micros: request.requested_at_micros,
        reconsideration_open: request.reconsideration_open,
    }
}

fn execution_wire(view: ExecutionView) -> ExecutionWire {
    let registered = &view.record.registered;
    let (round_status, pending_reason) = match view.round_status {
        RoundStatus::NotStated => (RoundStatusWire::NotStated, None),
        RoundStatus::Pending(reason) => (RoundStatusWire::Pending, Some(pending_wire(reason))),
    };
    ExecutionWire {
        number: registered.number,
        version: view.record.version,
        name: view.name,
        description: view.description,
        assignee: view.assignee,
        registered_by: view.registered_by,
        registered_at_micros: view.registered_at_micros,
        official_version: registered.official_version,
        reversibility: reversibility_wire(registered.reversibility),
        treated_as_irreversible: execution::treated_as_irreversible(registered.reversibility),
        state: state_wire(view.state),
        judgment_request: view.request.map(request_wire),
        completed: view.record.completed.is_some(),
        progress: view
            .progress
            .into_iter()
            .map(|progress| ExecutionProgressWire {
                note: progress.note,
                recorded_by: progress.recorded_by,
                recorded_at_micros: progress.recorded_at_micros,
                completes: progress.completes,
            })
            .collect(),
        round: view.round,
        round_status,
        pending_reason,
        judges: view
            .judges
            .into_iter()
            .map(|judge| RequiredJudgeWire {
                handle: judge.handle,
                owner: judge.owner,
                related: judge.related,
                statement: judge.statement.map(statement_wire),
            })
            .collect(),
        held: view
            .held
            .into_iter()
            .map(|held| HeldJudgmentWire {
                round: held.round,
                judgment: judgment_wire(held.judgment),
                topic_version: held.topic_version,
                held_at_micros: held.held_at_micros,
                statements: held.statements.into_iter().map(statement_wire).collect(),
            })
            .collect(),
        viewer_may_record_progress: view.viewer_may_record_progress,
        allowed_judgments: view
            .allowed_judgments
            .into_iter()
            .map(judgment_wire)
            .collect(),
    }
}
