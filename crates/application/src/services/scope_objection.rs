// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Participation-scope objections: a current topic member who is not a
//! related member objects to being left out, and the topic owner, the
//! objector and every current related member each state Accept or Reject
//! with a reason. Only a commit after which every required party's latest
//! judgment is the same records the outcome; an accepted objection makes the
//! objector a related member in that same batch, advances the topic context
//! with the `ParticipationScopeAccepted` cause and takes the 5.8
//! reconsideration reaction (with the 5.9 execution freeze).
//!
//! Every objection of a topic lives on the topic's one objection stream,
//! attributed to the topic workbench, so each command and read is judged on
//! one `workbench_snapshot`. Commands declare exactly the topic stream (the
//! membership, relatedness and owner facts), the objection stream and, for an
//! acceptance, every stream the reconsideration reaction declares; there is
//! no topic-wide guard. Raising, judging and rejecting never write the topic
//! stream.
use super::execution::topic_owner;
use super::reconsideration::{react, ReconsiderationReactionInput};
use super::workbench::WorkbenchError;
use super::{member_name, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ActorKind, ClockPort, CommandExecutionGuard, CommitBatch,
    CommitPort, ContentRef, ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdPort, IdempotencyKey, IdempotencyRecord, Principal, RecordedDomainEvent, TopicAccessFacts,
    Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::{
    cause::{ChangeCause, ChangeCauseKind, ChangeTarget},
    topic::{
        self,
        scope_objection::{
            self, scope_objection_stream_id, JudgeScopeObjection, ObjectionRecord, ObjectionStatus,
            RaiseScopeObjection, RequiredParties, ScopeJudgment, ScopeObjectionError,
            ScopeObjectionEvent, ScopeObjectionJudged, ScopeObjectionsState, ScopeOutcome,
            ScopePending,
        },
        AdvanceTopicContext, TopicMemberCommand, TopicWorkbenchState,
    },
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{
    ParticipationScopeWire, RelatedMemberWire, ScopeJudgmentWire, ScopeObjectionStatusWire,
    ScopeObjectionWire, ScopeOutcomeWire, ScopePartyWire, ScopePendingWire, ScopeResolutionWire,
    ScopeStatementWire,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SERVICE: &str = "scope_objection";
const RAISE: &str = "RaiseScopeObjection";
const JUDGE: &str = "JudgeScopeObjection";

const NOT_HUMAN: &str =
    "Only a person can object to the participation scope or judge an objection.";

const TEXT_MAX: usize = 1000;

const IMPACT_MESSAGES: [&str; 3] = [
    "Describe how the decision affects you.",
    "Remove control characters from the impact.",
    "Keep the impact to 1000 characters or fewer.",
];
const PARTICIPATION_MESSAGES: [&str; 3] = [
    "Explain why you should take part in the decision.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const JUDGMENT_MESSAGES: [&str; 3] = [
    "Give a reason for your judgment.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];

/// What S-09 shows of a topic's participation scope for one viewer: handles
/// and bodies only, with no member, account, event, objection or content id.
pub type ParticipationScopeView = ParticipationScopeWire;

/// The ports a participation-scope command reads and commits through.
#[derive(Clone, Copy)]
pub struct ScopeObjectionPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Objects to being left out of the related members, with how the decision
/// affects the caller and why they should take part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaiseScopeObjectionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub impact: String,
    pub reason: String,
}

/// States the caller's judgment on objection `objection` at the objection
/// version the party saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgeScopeObjectionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub objection: u64,
    pub version: u64,
    pub judgment: ScopeJudgment,
    pub reason: String,
}

/// Receipt of a participation-scope command; the cursor is filled from the
/// commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeObjectionReceipt {
    pub objection: u64,
    /// The objection's version after the commit.
    pub version: u64,
    /// The outcome this commit recorded, if it decided the objection.
    pub outcome: Option<ScopeOutcome>,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    objection: u64,
    version: u64,
    outcome: Option<ScopeOutcome>,
}

fn invalid(message: &str) -> WorkbenchError {
    WorkbenchError::Invalid(message.into())
}

fn block<'t>(text: &'t str, messages: [&str; 3]) -> Result<&'t str, WorkbenchError> {
    text_block(text, TEXT_MAX).map_err(|found| {
        invalid(match found {
            LineProblem::Empty => messages[0],
            LineProblem::Control => messages[1],
            LineProblem::TooLong => messages[2],
        })
    })
}

/// Refusals keep their own sentence; a non-member is `not found`, a stale
/// view is `Conflict`, and a bad stored reference or stream order is the
/// service being unavailable.
fn scope_error(error: ScopeObjectionError) -> WorkbenchError {
    match error {
        ScopeObjectionError::NotMember => WorkbenchError::NotFound,
        ScopeObjectionError::Conflict => WorkbenchError::Conflict,
        ScopeObjectionError::InvalidContentReference | ScopeObjectionError::OutOfOrder => {
            WorkbenchError::Unavailable
        }
        other => WorkbenchError::Invalid(other.to_string()),
    }
}

fn judgment_code(judgment: ScopeJudgment) -> u8 {
    match judgment {
        ScopeJudgment::Accept => 0,
        ScopeJudgment::Reject => 1,
    }
}

/// Byte length (u64 big-endian) followed by the UTF-8 bytes.
fn length_prefixed(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}

fn raise_digest(topic_id: Uuid, impact: &str, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"scope-objection-raise-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, impact);
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

fn judge_digest(request: &JudgeScopeObjectionRequest, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"scope-objection-judgment-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.objection.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    hasher.update([judgment_code(request.judgment)]);
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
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
    ports: &ScopeObjectionPorts<'_>,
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

fn receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ScopeObjectionReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    Ok(ScopeObjectionReceipt {
        objection: stored.objection,
        version: stored.version,
        outcome: stored.outcome,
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
) -> Result<Option<ScopeObjectionReceipt>, WorkbenchError> {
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

/// One event of a judged batch with its header identity.
struct Pending {
    event_id: Uuid,
    stream_id: Uuid,
    causation_id: Uuid,
    event: DomainEvent,
}

/// One judged batch, ready to commit.
struct Judged {
    events: Vec<Pending>,
    expected_versions: Vec<ExpectedStreamVersion>,
    content_writes: Vec<ContentWrite>,
    stored: StoredReceipt,
}

async fn commit_judged(
    ports: &ScopeObjectionPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    judged: Judged,
) -> Result<ScopeObjectionReceipt, WorkbenchError> {
    let recorded_at = ports.clock.now_micros();
    let correlation_id = key.key;
    let events = judged
        .events
        .into_iter()
        .map(|pending| RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: pending.event_id,
                causation_id: pending.causation_id,
                correlation_id,
                actor: principal.actor.clone(),
                recorded_at,
                stream_id: pending.stream_id,
                payload: crate::canonicalize(&pending.event),
            },
            event: pending.event,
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
                key,
                request_digest: digest,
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

/// The objection stream at the judged version, the stream written.
fn objection_expected(topic_id: Uuid, state: &ScopeObjectionsState) -> ExpectedStreamVersion {
    ExpectedStreamVersion {
        stream_id: scope_objection_stream_id(topic_id),
        version: state.version,
    }
}

/// The participation objections of the snapshot's topic, folded from its
/// objection stream in ledger order. Reads nothing beyond the snapshot, so
/// S-09, attention and the commands share the snapshot they already took.
pub fn fold_scope_objections(
    snapshot: &WorkbenchSnapshot,
) -> Result<ScopeObjectionsState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = scope_objection_stream_id(topic_id);
    let mut state = ScopeObjectionsState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::ScopeObjection(event) = &recorded.event {
            if recorded.header.stream_id == stream_id && event.topic_id() == topic_id {
                scope_objection::evolve(&mut state, recorded.header.event_id, event)
                    .map_err(|_| WorkbenchError::Unavailable)?;
            }
        }
    }
    Ok(state)
}

/// Objects to the participation scope on the topic's objection stream; the
/// same batch records the objector's own Accept judgment.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), not already related, and
/// only then an idempotent replay. The batch declares the topic and
/// objection streams and no topic-wide guard; the topic version is unchanged.
pub async fn raise_scope_objection(
    ports: &ScopeObjectionPorts<'_>,
    principal: &Principal,
    request: RaiseScopeObjectionRequest,
) -> Result<ScopeObjectionReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        RAISE,
        topic_id,
        raise_inner(ports, principal, request),
    )
    .await
}

async fn raise_inner(
    ports: &ScopeObjectionPorts<'_>,
    principal: &Principal,
    request: RaiseScopeObjectionRequest,
) -> Result<(ScopeObjectionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let impact = block(&request.impact, IMPACT_MESSAGES)?;
    let reason = block(&request.reason, PARTICIPATION_MESSAGES)?;
    let topic_id = request.topic_id;
    let key = command_key(principal_id, RAISE, topic_id, request.command_id);
    let digest = raise_digest(topic_id, impact, reason);
    let (_guard, snapshot) = member_snapshot(ports, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_scope_objections(&snapshot)?;
    if facts.related.contains(&principal_id) {
        return Err(scope_error(ScopeObjectionError::AlreadyRelated));
    }
    // Authorized above, so a replay is served only to a current member who
    // is still not a related member.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let mut content_writes = Vec::with_capacity(2);
    let objection_id = ports.ids.next_uuid();
    let impact = new_content(ports.ids, impact, &mut content_writes);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let raised_id = ports.ids.next_event_id();
    let judgment_id = ports.ids.next_event_id();
    let [raised, judged] = scope_objection::decide_raise(
        facts,
        &state,
        RaiseScopeObjection {
            topic_id,
            objection_id,
            objector: principal_id,
            judgment_id,
            impact,
            reason,
        },
    )
    .map_err(scope_error)?;
    let objection = raised.objection();
    let stream_id = scope_objection_stream_id(topic_id);
    let judged = Judged {
        events: vec![
            Pending {
                event_id: raised_id,
                stream_id,
                causation_id: key.key,
                event: DomainEvent::ScopeObjection(raised),
            },
            Pending {
                event_id: judgment_id,
                stream_id,
                causation_id: raised_id,
                event: DomainEvent::ScopeObjection(judged),
            },
        ],
        expected_versions: vec![topic_expected(facts), objection_expected(topic_id, &state)],
        content_writes,
        stored: StoredReceipt {
            objection,
            version: 2,
            outcome: None,
        },
    };
    let receipt = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((receipt, false))
}

/// States the caller's judgment on a participation objection; when every
/// required party's latest judgment is now the same, the same batch records
/// the outcome, and an acceptance relates the objector, advances the topic
/// context with its cause and takes the reconsideration reaction.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), the objection exists and the
/// caller is a current required party, and only then an idempotent replay.
/// The batch declares the topic and objection streams, plus every stream the
/// reconsideration reaction declares for an acceptance, and no topic-wide
/// guard.
pub async fn judge_scope_objection(
    ports: &ScopeObjectionPorts<'_>,
    principal: &Principal,
    request: JudgeScopeObjectionRequest,
) -> Result<ScopeObjectionReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        JUDGE,
        topic_id,
        judge_inner(ports, principal, request),
    )
    .await
}

async fn judge_inner(
    ports: &ScopeObjectionPorts<'_>,
    principal: &Principal,
    request: JudgeScopeObjectionRequest,
) -> Result<(ScopeObjectionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let reason = block(&request.reason, JUDGMENT_MESSAGES)?;
    let topic_id = request.topic_id;
    let key = command_key(principal_id, JUDGE, topic_id, request.command_id);
    let digest = judge_digest(&request, reason);
    let (_guard, snapshot) = member_snapshot(ports, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_scope_objections(&snapshot)?;
    let owner = topic_owner(&snapshot)?;
    let record = state
        .record(request.objection)
        .ok_or_else(|| scope_error(ScopeObjectionError::NoSuchObjection))?;
    if !scope_objection::required_parties(owner, record.raised.objector, facts)
        .parties
        .contains(&principal_id)
    {
        return Err(scope_error(ScopeObjectionError::NotParty));
    }
    // Authorized above, so a replay is served only to a current required party.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let judgment_id = ports.ids.next_event_id();
    let mut content_writes = Vec::with_capacity(1);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let decided = scope_objection::decide_judge(
        facts,
        owner,
        &state,
        JudgeScopeObjection {
            topic_id,
            topic_version: facts.version,
            objection: request.objection,
            version: request.version,
            party: principal_id,
            judgment_id,
            judgment: request.judgment,
            reason,
        },
    )
    .map_err(scope_error)?;
    let outcome = decided.iter().find_map(|event| match event {
        ScopeObjectionEvent::ScopeObjectionResolved(resolved) => Some(resolved.outcome),
        _ => None,
    });
    let version = record.version + decided.len() as u64;
    let stream_id = scope_objection_stream_id(topic_id);
    let mut expected_versions = vec![topic_expected(facts), objection_expected(topic_id, &state)];
    let mut events = Vec::with_capacity(decided.len());
    let mut previous = key.key;
    for (index, event) in decided.into_iter().enumerate() {
        // The judgment carries the id a resolution refers to.
        let event_id = if index == 0 {
            judgment_id
        } else {
            ports.ids.next_event_id()
        };
        events.push(Pending {
            event_id,
            stream_id,
            causation_id: previous,
            event: DomainEvent::ScopeObjection(event),
        });
        previous = event_id;
    }
    if outcome == Some(ScopeOutcome::Accepted) {
        // `previous` is the resolution's header id: the reacting facts are
        // caused by it.
        let (reaction_expected, reaction_events) =
            acceptance(ports, &snapshot, record, principal_id, previous)?;
        expected_versions.extend(reaction_expected);
        events.extend(reaction_events);
    }
    let judged = Judged {
        events,
        expected_versions,
        content_writes,
        stored: StoredReceipt {
            objection: request.objection,
            version,
            outcome,
        },
    };
    let receipt = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((receipt, false))
}

/// The acceptance's reacting facts, all caused by the resolution
/// `resolved_id`: the objector becomes a related member with the objection's
/// participation reason, the topic context advances with the
/// `ParticipationScopeAccepted` cause (topic +2), and the reconsideration
/// reaction adds every stream it declares and every event it returns
/// (opening and execution freeze) unchanged.
fn acceptance(
    ports: &ScopeObjectionPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    record: &ObjectionRecord,
    principal_id: Uuid,
    resolved_id: Uuid,
) -> Result<(Vec<ExpectedStreamVersion>, Vec<Pending>), WorkbenchError> {
    let facts = &snapshot.access.facts;
    let topic_id = facts.topic_id;
    // The domain judgment refused an objector who is no longer a member or
    // already related, so a refusal here is a contradiction.
    let related = topic::decide_member(
        facts,
        TopicMemberCommand::Relate {
            topic_id,
            member_id: record.raised.objector,
            reason: record.raised.reason.clone(),
        },
    )
    .map_err(|_| WorkbenchError::Unavailable)?;
    let mut topic_state = TopicWorkbenchState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == topic_id)
    {
        topic::evolve_workbench(&mut topic_state, &recorded.event);
    }
    let cause = ChangeCause {
        kind: ChangeCauseKind::ParticipationScopeAccepted,
        target: ChangeTarget::ScopeObjection {
            id: record.raised.objection_id,
        },
        event_id: resolved_id,
    };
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
    let reaction = react(ReconsiderationReactionInput {
        snapshot,
        topic_id,
        topic_version: facts
            .version
            .checked_add(2)
            .ok_or(WorkbenchError::Conflict)?,
        causes: vec![cause],
    })?;
    let mut events = Vec::with_capacity(2 + reaction.events.len());
    events.push(Pending {
        event_id: ports.ids.next_event_id(),
        stream_id: topic_id,
        causation_id: resolved_id,
        event: related,
    });
    events.push(Pending {
        event_id: ports.ids.next_event_id(),
        stream_id: topic_id,
        causation_id: resolved_id,
        event: DomainEvent::TopicContextAdvanced(advanced),
    });
    for (stream_id, event) in reaction.events {
        events.push(Pending {
            event_id: ports.ids.next_event_id(),
            stream_id,
            causation_id: resolved_id,
            event,
        });
    }
    Ok((reaction.expected, events))
}

pub(crate) fn judgment_wire(judgment: ScopeJudgment) -> ScopeJudgmentWire {
    match judgment {
        ScopeJudgment::Accept => ScopeJudgmentWire::Accept,
        ScopeJudgment::Reject => ScopeJudgmentWire::Reject,
    }
}

pub(crate) fn outcome_wire(outcome: ScopeOutcome) -> ScopeOutcomeWire {
    match outcome {
        ScopeOutcome::Accepted => ScopeOutcomeWire::Accepted,
        ScopeOutcome::Rejected => ScopeOutcomeWire::Rejected,
    }
}

fn pending_wire(pending: ScopePending) -> ScopePendingWire {
    match pending {
        ScopePending::OwnerNotMember => ScopePendingWire::OwnerNotMember,
        ScopePending::ObjectorNotMember => ScopePendingWire::ObjectorNotMember,
        ScopePending::TooFewParties => ScopePendingWire::TooFewParties,
        ScopePending::Differ => ScopePendingWire::Differ,
        ScopePending::Missing => ScopePendingWire::Missing,
        ScopePending::PartiesChanged => ScopePendingWire::PartiesChanged,
    }
}

/// The status and, only while unresolved, its reason.
fn status_wire(status: ObjectionStatus) -> (ScopeObjectionStatusWire, Option<ScopePendingWire>) {
    match status {
        ObjectionStatus::Reviewing => (ScopeObjectionStatusWire::Reviewing, None),
        ObjectionStatus::Unresolved(pending) => (
            ScopeObjectionStatusWire::Unresolved,
            Some(pending_wire(pending)),
        ),
        ObjectionStatus::Accepted => (ScopeObjectionStatusWire::Accepted, None),
        ObjectionStatus::Rejected => (ScopeObjectionStatusWire::Rejected, None),
        ObjectionStatus::Superseded => (ScopeObjectionStatusWire::Superseded, None),
    }
}

/// What one S-09 read shares across the objections: the snapshot, the
/// objection-stream recording times and the caller's content port (the
/// caller supplies its request-local cache, so each reference reaches the
/// store once per request).
struct ScopeRead<'s> {
    snapshot: &'s WorkbenchSnapshot,
    content: &'s dyn ContentStorePort,
    recorded_at: BTreeMap<Uuid, i64>,
}

impl ScopeRead<'_> {
    async fn body(&self, reference: &ContentRef) -> Result<String, WorkbenchError> {
        self.content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
    }

    fn at(&self, event_id: Uuid) -> Result<i64, WorkbenchError> {
        self.recorded_at
            .get(&event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)
    }

    async fn statement(
        &self,
        event_id: Uuid,
        judged: &ScopeObjectionJudged,
    ) -> Result<ScopeStatementWire, WorkbenchError> {
        Ok(ScopeStatementWire {
            party: member_name(self.snapshot, judged.party),
            judgment: judgment_wire(judged.judgment),
            reason: self.body(&judged.reason).await?,
            topic_version: judged.topic_version,
            stated_at_micros: self.at(event_id)?,
        })
    }

    async fn objection(
        &self,
        viewer: Uuid,
        owner: Uuid,
        record: &ObjectionRecord,
    ) -> Result<ScopeObjectionWire, WorkbenchError> {
        let snapshot = self.snapshot;
        let facts = &snapshot.access.facts;
        let raised = &record.raised;
        let required = scope_objection::required_parties(owner, raised.objector, facts);
        let status = scope_objection::objection_status(record, &required, facts);
        let open = status.is_open();
        let (kind, pending) = status_wire(status);
        let parties = self.parties(owner, record, &required).await?;
        let resolution = match &record.resolution {
            Some((event_id, resolved)) => {
                let mut judgments = Vec::with_capacity(resolved.judgments.len());
                for included in &resolved.judgments {
                    let (judgment_id, judged) = record
                        .judgments
                        .iter()
                        .find(|(judgment_id, _)| *judgment_id == included.judgment_id)
                        .ok_or(WorkbenchError::Unavailable)?;
                    judgments.push(self.statement(*judgment_id, judged).await?);
                }
                let related_from_topic_version = match resolved.outcome {
                    ScopeOutcome::Accepted => Some(
                        resolved
                            .topic_version
                            .checked_add(2)
                            .ok_or(WorkbenchError::Unavailable)?,
                    ),
                    ScopeOutcome::Rejected => None,
                };
                Some(ScopeResolutionWire {
                    outcome: outcome_wire(resolved.outcome),
                    topic_version: resolved.topic_version,
                    related_from_topic_version,
                    resolved_at_micros: self.at(*event_id)?,
                    judgments,
                })
            }
            None => None,
        };
        Ok(ScopeObjectionWire {
            objection: raised.objection,
            version: record.version,
            objector: member_name(snapshot, raised.objector),
            raised_topic_version: raised.topic_version,
            raised_at_micros: self.at(record.raised_event_id)?,
            impact: self.body(&raised.impact).await?,
            reason: self.body(&raised.reason).await?,
            status: kind,
            pending,
            stated: if open {
                record.stated_count(&required) as u64
            } else {
                0
            },
            required: if open {
                required.parties.len() as u64
            } else {
                0
            },
            parties,
            resolution,
            viewer_may_judge: open && required.parties.contains(&viewer),
        })
    }

    /// The current required parties: the topic owner first, then the
    /// objector, then the others by handle; each with their latest judgment
    /// on this objection.
    async fn parties(
        &self,
        owner: Uuid,
        record: &ObjectionRecord,
        required: &RequiredParties,
    ) -> Result<Vec<ScopePartyWire>, WorkbenchError> {
        let snapshot = self.snapshot;
        let facts = &snapshot.access.facts;
        let objector = record.raised.objector;
        let mut ordered: Vec<(u8, String, Uuid)> = required
            .parties
            .iter()
            .map(|party| {
                let rank = if *party == owner {
                    0
                } else if *party == objector {
                    1
                } else {
                    2
                };
                (rank, member_name(snapshot, *party), *party)
            })
            .collect();
        ordered.sort();
        let mut parties = Vec::with_capacity(ordered.len());
        for (_, handle, party) in ordered {
            let judgment = match record.latest_judgment(party) {
                Some((event_id, judged)) => Some(self.statement(*event_id, judged).await?),
                None => None,
            };
            parties.push(ScopePartyWire {
                handle,
                owner: party == owner,
                objector: party == objector,
                related: facts.related.contains(&party),
                judgment,
            });
        }
        Ok(parties)
    }
}

/// The S-09 participation scope for `viewer`, built from the snapshot the
/// caller already took and authorized (no further snapshot): the current
/// related members with their participation reasons by handle, the
/// objections newest first, and the viewer's own flags. Bodies are read
/// through `content`, which the caller supplies with its request-local cache.
pub async fn participation_scope_view(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
) -> Result<ParticipationScopeView, WorkbenchError> {
    let facts = &snapshot.access.facts;
    let topic_id = facts.topic_id;
    let state = fold_scope_objections(snapshot)?;
    let owner = topic_owner(snapshot)?;
    let stream_id = scope_objection_stream_id(topic_id);
    let mut recorded_at = BTreeMap::new();
    // The participation reason each current related member was related with.
    let mut reasons: BTreeMap<Uuid, ContentRef> = BTreeMap::new();
    for recorded in &snapshot.events {
        if recorded.header.stream_id == stream_id {
            recorded_at.insert(recorded.header.event_id, recorded.header.recorded_at);
        } else if recorded.header.stream_id == topic_id {
            match &recorded.event {
                DomainEvent::TopicMemberRelated(related) if related.topic_id == topic_id => {
                    reasons.insert(related.member_id, related.reason.clone());
                }
                DomainEvent::TopicMemberRemoved(removed) if removed.topic_id == topic_id => {
                    reasons.remove(&removed.member_id);
                }
                _ => {}
            }
        }
    }
    let read = ScopeRead {
        snapshot,
        content,
        recorded_at,
    };
    let mut current: Vec<(String, Uuid, &ContentRef)> = reasons
        .iter()
        .filter(|(member, _)| facts.related.contains(member) && facts.members.contains(member))
        .map(|(member, reason)| (member_name(snapshot, *member), *member, reason))
        .collect();
    current.sort_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)));
    let mut related = Vec::with_capacity(current.len());
    for (handle, _, reason) in current {
        related.push(RelatedMemberWire {
            handle,
            reason: read.body(reason).await?,
        });
    }
    let may_object = facts.members.contains(&viewer) && !facts.related.contains(&viewer);
    let viewer_open_objection = if may_object {
        state
            .open_objection_of(viewer, facts)
            .map(|record| record.raised.objection)
    } else {
        None
    };
    let mut objections = Vec::with_capacity(state.objections.len());
    for record in state.objections.iter().rev() {
        objections.push(read.objection(viewer, owner, record).await?);
    }
    Ok(ParticipationScopeWire {
        related,
        viewer_may_raise: may_object && viewer_open_objection.is_none(),
        viewer_open_objection,
        objections,
    })
}
