// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay (S-11): any current topic member keeps a question the team
//! wants to confirm with the client and records what the client answered, in
//! the client's own words, with who said it (display text, not an account),
//! the channel and the day it was said.
//!
//! Every question and statement of a topic lives on the topic's one client
//! relay stream, attributed to the topic workbench, so each command and read
//! is judged on one `workbench_snapshot`. Commands declare exactly the topic
//! stream (the membership facts) and the relay stream (numbering and question
//! existence), write one event on the relay stream and never write the topic
//! stream: recording a question or an answer changes no topic version,
//! alignment, agreement or official content. There is no topic-wide guard.
use super::topic_command::{
    length_prefixed, line_problem_error, member_snapshot, person, topic_command_key,
};
use super::workbench::WorkbenchError;
use super::{member_name, one_line, recheck_topic_access, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort, ContentRef,
    ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, LedgerPosition, Principal, RecordedDomainEvent, TopicAccessFacts, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::client_relay::{
    self, client_relay_stream_id, ClientChannel, ClientRelayError, ClientRelayEvent,
    ClientRelayState, PoseClientQuestion, RecordClientAnswer,
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{
    ClientAnswerWire, ClientChannelWire, ClientQuestionStatusWire, ClientQuestionWire,
    ClientRelayWire,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

const SERVICE: &str = "client_relay";
const POSE: &str = "PoseClientQuestion";
const RECORD: &str = "RecordClientAnswer";

const NOT_HUMAN: &str = "Only a person can record client questions and answers.";

const QUESTION_MAX: usize = 1000;
const QUOTE_MAX: usize = 4000;
const SPEAKER_MAX: usize = 120;
const UTC_DAY_MICROS: i64 = 86_400_000_000;
const DATE_FORMAT: &str = "Enter the date the client said it as YYYY-MM-DD.";

const QUESTION_MESSAGES: [&str; 3] = [
    "Enter the question for the client.",
    "Remove control characters from the question.",
    "Keep the question to 1000 characters or fewer.",
];
const QUOTE_MESSAGES: [&str; 3] = [
    "Enter the client's words.",
    "Remove control characters from the client's words.",
    "Keep the client's words to 4000 characters or fewer.",
];
const SPEAKER_MESSAGES: [&str; 3] = [
    "Enter who said it.",
    "Remove control characters and line breaks from who said it.",
    "Keep who said it to 120 characters or fewer.",
];

/// The ports a client relay command reads and commits through.
#[derive(Clone, Copy)]
pub struct ClientRelayPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Keeps a question the team wants to confirm with the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseClientQuestionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: String,
}

/// Records the client's answer to question `question`: the client's words,
/// who said it (display text), the channel and the UTC midnight of the day
/// it was said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientAnswerRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
}

/// Receipt of a client relay command; the cursor is filled from the commit
/// receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayReceipt {
    pub question: u64,
    /// The statement number an answer recorded; `None` for a question.
    pub statement: Option<u64>,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    question: u64,
    statement: Option<u64>,
}

fn block<'t>(text: &'t str, max: usize, messages: [&str; 3]) -> Result<&'t str, WorkbenchError> {
    if text
        .chars()
        .any(|character| character.is_control() && character != '\n')
    {
        return Err(line_problem_error(LineProblem::Control, messages));
    }
    text_block(text, max).map_err(|found| line_problem_error(found, messages))
}

fn line<'t>(text: &'t str, max: usize, messages: [&str; 3]) -> Result<&'t str, WorkbenchError> {
    if text.chars().any(char::is_control) {
        return Err(line_problem_error(LineProblem::Control, messages));
    }
    one_line(text, max).map_err(|found| line_problem_error(found, messages))
}

/// Refusals a member may see keep their own sentence; a non-member is `not
/// found`, a stale view is `Conflict`, and a bad reference or stream order is
/// the service being unavailable.
fn relay_error(error: ClientRelayError) -> WorkbenchError {
    match error {
        ClientRelayError::NotMember => WorkbenchError::NotFound,
        ClientRelayError::NoSuchQuestion | ClientRelayError::SaidAfterRecording => {
            WorkbenchError::Invalid(error.to_string())
        }
        ClientRelayError::Conflict => WorkbenchError::Conflict,
        ClientRelayError::InvalidContentReference | ClientRelayError::OutOfOrder => {
            WorkbenchError::Unavailable
        }
    }
}

fn channel_code(channel: ClientChannel) -> u8 {
    match channel {
        ClientChannel::Meeting => 0,
        ClientChannel::Call => 1,
        ClientChannel::Email => 2,
        ClientChannel::Message => 3,
        ClientChannel::Other => 4,
    }
}

fn channel_wire(channel: ClientChannel) -> ClientChannelWire {
    match channel {
        ClientChannel::Meeting => ClientChannelWire::Meeting,
        ClientChannel::Call => ClientChannelWire::Call,
        ClientChannel::Email => ClientChannelWire::Email,
        ClientChannel::Message => ClientChannelWire::Message,
        ClientChannel::Other => ClientChannelWire::Other,
    }
}

fn pose_digest(topic_id: Uuid, question: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, question);
    hasher.finalize().into()
}

fn record_digest(request: &RecordClientAnswerRequest, quote: &str, speaker: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-answer-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    hasher.finalize().into()
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<ClientRelayReceipt, WorkbenchError> {
    let stored: StoredReceipt =
        serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    Ok(ClientRelayReceipt {
        question: stored.question,
        statement: stored.statement,
        cursor: cursor_tokens
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?,
    })
}

/// The stored receipt for this key and digest. Called only after the
/// membership check, so a person removed from the topic gets no replay.
async fn replayed(
    commit: &dyn CommitPort,
    key: &IdempotencyKey,
    digest: [u8; 32],
) -> Result<Option<ClientRelayReceipt>, WorkbenchError> {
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

/// The topic stream at the judged version: the membership facts, so a
/// removal after the snapshot conflicts the commit.
fn topic_expected(facts: &TopicAccessFacts) -> ExpectedStreamVersion {
    ExpectedStreamVersion {
        stream_id: facts.topic_id,
        version: facts.version,
    }
}

/// The relay stream at the judged version, the stream written: numbering
/// and question existence.
fn relay_expected(topic_id: Uuid, state: &ClientRelayState) -> ExpectedStreamVersion {
    ExpectedStreamVersion {
        stream_id: client_relay_stream_id(topic_id),
        version: state.version,
    }
}

/// One judged relay event, ready to commit.
struct Judged {
    event_id: Uuid,
    recorded_at: i64,
    event: ClientRelayEvent,
    expected_versions: Vec<ExpectedStreamVersion>,
    content_writes: Vec<ContentWrite>,
    stored: StoredReceipt,
}

async fn commit_judged(
    ports: &ClientRelayPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    judged: Judged,
) -> Result<ClientRelayReceipt, WorkbenchError> {
    let stream_id = client_relay_stream_id(judged.event.topic_id());
    let event = DomainEvent::ClientRelay(judged.event);
    let recorded = RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: judged.event_id,
            causation_id: key.key,
            correlation_id: key.key,
            actor: principal.actor.clone(),
            recorded_at: judged.recorded_at,
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    };
    let result_bytes =
        serde_json::to_vec(&judged.stored).map_err(|_| WorkbenchError::Unavailable)?;
    let committed = ports
        .commit
        .commit(CommitBatch {
            expected_versions: judged.expected_versions,
            topic_guard: None,
            events: vec![recorded],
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

/// The client relay of the snapshot's topic, folded from its relay stream in
/// ledger order. Reads nothing beyond the snapshot, so the S-11 read and the
/// commands share the snapshot they already took.
pub fn fold_client_relay(snapshot: &WorkbenchSnapshot) -> Result<ClientRelayState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = client_relay_stream_id(topic_id);
    let mut state = ClientRelayState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::ClientRelay(event) = &recorded.event {
            if recorded.header.stream_id == stream_id && event.topic_id() == topic_id {
                client_relay::evolve(&mut state, recorded.header.event_id, event)
                    .map_err(|_| WorkbenchError::Unavailable)?;
            }
        }
    }
    Ok(state)
}

/// Keeps a question for the client on the topic's relay stream.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), and only then an idempotent
/// replay; one clock read, the body reference, the event id. The batch
/// declares the topic and relay streams and no topic-wide guard; the topic
/// version is unchanged.
pub async fn pose_client_question(
    ports: &ClientRelayPorts<'_>,
    principal: &Principal,
    request: PoseClientQuestionRequest,
) -> Result<ClientRelayReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        POSE,
        topic_id,
        pose_inner(ports, principal, request),
    )
    .await
}

async fn pose_inner(
    ports: &ClientRelayPorts<'_>,
    principal: &Principal,
    request: PoseClientQuestionRequest,
) -> Result<(ClientRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let question = block(&request.question, QUESTION_MAX, QUESTION_MESSAGES)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, POSE, topic_id, request.command_id);
    let digest = pose_digest(topic_id, question);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Any current member may record (D4), so the membership check above is
    // the permission check: a removed member gets no replay.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(1);
    let body = new_content(ports.ids, question, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let posed = client_relay::decide_pose(
        facts,
        &state,
        PoseClientQuestion {
            topic_id,
            author: principal_id,
            body,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        event_id,
        recorded_at,
        stored: StoredReceipt {
            question: posed.question,
            statement: None,
        },
        event: ClientRelayEvent::ClientQuestionPosed(posed),
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let receipt = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((receipt, false))
}

/// Records the client's answer to a question on the topic's relay stream.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), and only then an idempotent
/// replay; one clock read (the header time and the recording time the said
/// date is judged against), the statement id, the quote and speaker
/// references, the event id; then the question exists and the date is not
/// after the recording. The batch declares the topic and relay streams and
/// no topic-wide guard; the topic version is unchanged.
pub async fn record_client_answer(
    ports: &ClientRelayPorts<'_>,
    principal: &Principal,
    request: RecordClientAnswerRequest,
) -> Result<ClientRelayReceipt, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        RECORD,
        topic_id,
        record_inner(ports, principal, request),
    )
    .await
}

async fn record_inner(
    ports: &ClientRelayPorts<'_>,
    principal: &Principal,
    request: RecordClientAnswerRequest,
) -> Result<(ClientRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(DATE_FORMAT.into()));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD, topic_id, request.command_id);
    let digest = record_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Membership is the permission (D4) and questions are never removed, so
    // judging the question after the replay gives the same result.
    if let Some(replay) = replayed(ports.commit, &key, digest).await? {
        return Ok((replay, true));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_answer(
        facts,
        &state,
        RecordClientAnswer {
            topic_id,
            statement_id,
            recorder: principal_id,
            question: request.question,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        event_id,
        recorded_at,
        stored: StoredReceipt {
            question: request.question,
            statement: Some(recorded.statement),
        },
        event: ClientRelayEvent::ClientStatementRecorded(recorded),
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let receipt = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((receipt, false))
}

/// The S-11 read: every question of the topic newest first, each with its
/// answers in statement order, the same for every current member.
pub struct ClientRelayService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl ClientRelayService {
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

    /// One snapshot, authorized (`not found` for a non-member or a missing
    /// topic alike), folded; each body read once (every reference is its
    /// record's own); names are current handles or `a former member`; and a
    /// final light access recheck at the snapshot's topic version. Carries no
    /// member, account, event, statement or content id.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ClientRelayWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let state = fold_client_relay(&snapshot)?;
        let stream_id = client_relay_stream_id(snapshot.access.facts.topic_id);
        let recorded_at: BTreeMap<Uuid, i64> = snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream_id)
            .map(|recorded| (recorded.header.event_id, recorded.header.recorded_at))
            .collect();
        let at = |event_id: Uuid| {
            recorded_at
                .get(&event_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)
        };
        let content = self.content.as_ref();
        let mut questions = Vec::with_capacity(state.questions.len());
        for record in state.questions.iter().rev() {
            let posed = &record.posed;
            let mut answers = Vec::new();
            for statement in state.answers_to(posed.question) {
                let answer = &statement.recorded;
                answers.push(ClientAnswerWire {
                    statement: answer.statement,
                    quote: body(content, &answer.quote).await?,
                    speaker: body(content, &answer.speaker).await?,
                    channel: channel_wire(answer.channel),
                    source_time_micros: answer.source_time_micros,
                    recorder: member_name(&snapshot, answer.recorder),
                    topic_version: answer.topic_version,
                    recorded_at_micros: at(statement.event_id)?,
                });
            }
            let status = if answers.is_empty() {
                ClientQuestionStatusWire::NoAnswerRecorded
            } else {
                ClientQuestionStatusWire::AnswerRecorded
            };
            questions.push(ClientQuestionWire {
                question: posed.question,
                text: body(content, &posed.body).await?,
                author: member_name(&snapshot, posed.author),
                topic_version: posed.topic_version,
                posed_at_micros: at(record.event_id)?,
                status,
                answers,
            });
        }
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ClientRelayWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                questions,
            },
            snapshot.access.authorization_position,
        ))
    }
}

async fn body(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<String, WorkbenchError> {
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}
