// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay: the questions the team keeps for the client and what the
//! client actually said, recorded by topic members (FR-25).
//!
//! Every client relay fact of one topic lives on that topic's own relay stream
//! (`client_relay_stream_id`), never on the topic stream, so keeping a question
//! or recording an answer never moves the topic version, the agreement or the
//! official content. Question numbers and statement numbers each count from 1
//! in relay-stream order and never change. The client has no account: the
//! speaker is display text, and the author and recorder are the members who
//! wrote the record.
use crate::access::TopicAccessFacts;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Stable namespace for the one client relay stream of each topic, distinct
/// from the decision, official, execution, scope objection, policy and
/// notification namespaces.
pub const CLIENT_RELAY_NAMESPACE: Uuid = Uuid::from_bytes([
    0x4a, 0x71, 0xc2, 0x0d, 0x6e, 0x93, 0x5b, 0x27, 0x8e, 0x63, 0x6c, 0x69, 0x65, 0x6e, 0x74, 0x72,
]);

/// How far past the recording time the date the client said it may lie: one
/// day, so a UTC date that reads as "tomorrow" in the recorder's time zone is
/// still accepted.
pub const SOURCE_TIME_LEEWAY_MICROS: i64 = 86_400_000_000;

pub fn client_relay_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&CLIENT_RELAY_NAMESPACE, topic_id.as_bytes())
}

/// How the client said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientChannel {
    Meeting,
    Call,
    Email,
    Message,
    Other,
}

impl CanonicalEncode for ClientChannel {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Meeting => "Meeting",
            Self::Call => "Call",
            Self::Email => "Email",
            Self::Message => "Message",
            Self::Other => "Other",
        });
    }
}

/// What a client statement is. This entry records only answers to a kept
/// question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientStatementKind {
    Answer { question: u64 },
}

impl CanonicalEncode for ClientStatementKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Answer { question } => {
                enc.field("kind", "Answer");
                enc.field("question", question);
            }
        }
        enc.finish_map();
    }
}

/// A topic member keeps a question the team wants to confirm with the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionPosed {
    /// The topic's question number, from 1, in relay-stream order.
    pub question: u64,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the question was kept at.
    pub topic_version: u64,
    pub author: Uuid,
    pub body: ContentRef,
}

impl CanonicalEncode for ClientQuestionPosed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("body", &self.body);
        enc.field("event_type", "ClientQuestionPosed");
        enc.field("question", &self.question);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// A topic member records what the client said, verbatim, with who said it
/// (display text, not an account), how and on which UTC date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementRecorded {
    /// The topic's statement number, from 1, in relay-stream order.
    pub statement: u64,
    /// The statement's entity id; only a cause target and a claim citation,
    /// never shown.
    pub statement_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the statement was recorded at.
    pub topic_version: u64,
    pub kind: ClientStatementKind,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    pub recorder: Uuid,
}

impl CanonicalEncode for ClientStatementRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("channel", &self.channel);
        enc.field("event_type", "ClientStatementRecorded");
        enc.field("kind", &self.kind);
        enc.field("quote", &self.quote);
        enc.field("recorder", &self.recorder);
        enc.field("source_time_micros", &self.source_time_micros);
        enc.field("speaker", &self.speaker);
        enc.field("statement", &self.statement);
        enc.field("statement_id", &self.statement_id);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientRelayEvent {
    ClientQuestionPosed(ClientQuestionPosed),
    ClientStatementRecorded(ClientStatementRecorded),
}

impl ClientRelayEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ClientQuestionPosed(e) => e.topic_id,
            Self::ClientStatementRecorded(e) => e.topic_id,
        }
    }
}

impl CanonicalEncode for ClientRelayEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ClientQuestionPosed(e) => e.encode(enc),
            Self::ClientStatementRecorded(e) => e.encode(enc),
        }
    }
}

/// One kept question with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionRecord {
    pub event_id: Uuid,
    pub posed: ClientQuestionPosed,
}

/// One recorded client statement with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementRecord {
    pub event_id: Uuid,
    pub recorded: ClientStatementRecorded,
}

/// Every client relay record of one topic, folded from its relay stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientRelayState {
    /// The relay-stream version (its event count).
    pub version: u64,
    /// In question-number order.
    pub questions: Vec<QuestionRecord>,
    /// In statement-number order.
    pub statements: Vec<StatementRecord>,
}

impl ClientRelayState {
    pub fn question(&self, question: u64) -> Option<&QuestionRecord> {
        let index = usize::try_from(question.checked_sub(1)?).ok()?;
        self.questions.get(index)
    }

    /// The answers recorded to the question, in statement-number order.
    pub fn answers_to(&self, question: u64) -> impl Iterator<Item = &StatementRecord> {
        self.statements
            .iter()
            .filter(move |record| record.recorded.kind == ClientStatementKind::Answer { question })
    }

    fn topic(&self) -> Option<Uuid> {
        self.questions.first().map(|record| record.posed.topic_id)
    }

    fn next_question(&self) -> Option<u64> {
        u64::try_from(self.questions.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_statement(&self) -> Option<u64> {
        u64::try_from(self.statements.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseClientQuestion {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub body: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientAnswer {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    pub question: u64,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientRelayError {
    NotMember,
    NoSuchQuestion,
    SaidAfterRecording,
    InvalidContentReference,
    Conflict,
    /// The stored relay stream violates its own ordering rules.
    OutOfOrder,
}

impl core::fmt::Display for ClientRelayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => {
                "Only a current topic member can record client questions and answers."
            }
            Self::NoSuchQuestion => "There is no such client question in this topic.",
            Self::SaidAfterRecording => "The date the client said it cannot be later than today.",
            Self::InvalidContentReference => {
                "Client relay content references require a positive version."
            }
            Self::Conflict => "Conflict: the topic or the client relay has changed.",
            Self::OutOfOrder => "The client relay record is out of order.",
        })
    }
}

impl std::error::Error for ClientRelayError {}

/// Fold one relay-stream event with its header event id; callers pass only
/// events from that stream, in order. A failed event leaves the state
/// untouched.
pub fn evolve(
    state: &mut ClientRelayState,
    event_id: Uuid,
    event: &ClientRelayEvent,
) -> Result<(), ClientRelayError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(ClientRelayError::OutOfOrder)?;
    if state.topic().is_some_and(|topic| topic != event.topic_id()) {
        return Err(ClientRelayError::OutOfOrder);
    }
    match event {
        ClientRelayEvent::ClientQuestionPosed(posed) => {
            if state.next_question() != Some(posed.question) {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.questions.push(QuestionRecord {
                event_id,
                posed: posed.clone(),
            });
        }
        ClientRelayEvent::ClientStatementRecorded(recorded) => {
            let ClientStatementKind::Answer { question } = recorded.kind;
            if state.next_statement() != Some(recorded.statement)
                || state.question(question).is_none()
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.statements.push(StatementRecord {
                event_id,
                recorded: recorded.clone(),
            });
        }
    }
    state.version = version;
    Ok(())
}

fn is_member(facts: &TopicAccessFacts, topic_id: Uuid, principal: Uuid) -> bool {
    topic_id == facts.topic_id && facts.members.contains(&principal)
}

/// Keeps a question for the client: any current topic member may.
pub fn decide_pose(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: PoseClientQuestion,
) -> Result<ClientQuestionPosed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.author) {
        return Err(ClientRelayError::NotMember);
    }
    if command.body.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let question = state.next_question().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientQuestionPosed {
        question,
        topic_id: command.topic_id,
        topic_version: facts.version,
        author: command.author,
        body: command.body,
    })
}

/// Records the client's answer to a kept question: any current topic member
/// may, for any question.
pub fn decide_record_answer(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: RecordClientAnswer,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    if command.source_time_micros
        > command
            .recorded_at_micros
            .saturating_add(SOURCE_TIME_LEEWAY_MICROS)
    {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    if command.quote.version == 0 || command.speaker.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let statement = state.next_statement().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientStatementRecorded {
        statement,
        statement_id: command.statement_id,
        topic_id: command.topic_id,
        topic_version: facts.version,
        kind: ClientStatementKind::Answer {
            question: command.question,
        },
        quote: command.quote,
        speaker: command.speaker,
        channel: command.channel,
        source_time_micros: command.source_time_micros,
        recorder: command.recorder,
    })
}
