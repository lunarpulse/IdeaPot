// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay: the questions the team keeps for the client and what the
//! client actually said, recorded by topic members (FR-25).
//!
//! Every client relay fact of one topic lives on that topic's own relay stream
//! (`client_relay_stream_id`), never on the topic stream. Keeping a question
//! or recording an unmarked answer or opinion never moves the topic version,
//! the agreement or the official content. Question numbers and statement
//! numbers each count from 1 in relay-stream order and never change; answers
//! and opinions share the statement numbers. The client has no account: the
//! speaker is display text, and the author and recorder are the members who
//! wrote the record.
//!
//! A team interpretation is a claim that cites client statements
//! (`claim::ClientStatementCitation`); `cite_statements` resolves the
//! statement numbers a member chose against this relay state. The relay never
//! records interpretations itself.
//!
//! A recorder may mark, at recording time only, which of this topic's claims,
//! invariants or decision the client's words change (D5: the recorder picks;
//! nothing is inferred). A marked statement is the source of one
//! `ClientStatementRecorded` change cause (`context_cause`) that the same
//! batch advances the topic context with.
use crate::access::TopicAccessFacts;
use crate::cause::{ChangeCause, ChangeCauseKind, ChangeTarget};
use crate::claim::ClientStatementCitation;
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

/// How many existing records one client statement may mark as changed.
pub const MAX_CONTEXT_TARGETS: usize = 8;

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

/// What a client statement is: an answer to a kept question, or an opinion
/// the client volunteered without being asked. Both share one statement
/// number sequence and the same source fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientStatementKind {
    Answer { question: u64 },
    Opinion,
}

impl CanonicalEncode for ClientStatementKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Answer { question } => {
                enc.field("kind", "Answer");
                enc.field("question", question);
            }
            Self::Opinion => enc.field("kind", "Opinion"),
        }
        enc.finish_map();
    }
}

/// One existing record the recorder marks as changed by the client's words,
/// at the version the recorder saw. The decision is the topic's one decision
/// and is addressed by its wording version only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientContextMark {
    Claim {
        id: Uuid,
        version: u64,
    },
    Invariant {
        id: Uuid,
        version: u64,
    },
    /// `version` is the current decision wording version.
    Decision {
        version: u64,
    },
}

/// One recorded target of a marked statement, at its version when the
/// statement was recorded. The canonical shape is the `ChangeTarget` map
/// (`id`, `kind`) plus `version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientContextTarget {
    Claim {
        id: Uuid,
        version: u64,
    },
    Invariant {
        id: Uuid,
        version: u64,
    },
    /// `id` is the topic's `decision_stream_id`; `version` its wording
    /// version.
    Decision {
        id: Uuid,
        version: u64,
    },
}

impl CanonicalEncode for ClientContextTarget {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        let (kind, id, version) = match self {
            Self::Claim { id, version } => ("Claim", id, version),
            Self::Invariant { id, version } => ("Invariant", id, version),
            Self::Decision { id, version } => ("Decision", id, version),
        };
        enc.begin_map();
        enc.field("id", id);
        enc.field("kind", kind);
        enc.field("version", version);
        enc.finish_map();
    }
}

/// What a statement may mark, from one snapshot of the topic: its claims in
/// claim record order, its invariants in proposal order, each with its
/// current version, and its decision (`decision_stream_id`, current wording
/// version) when there is one. Nothing else (materials, the key question,
/// the topic purpose, AI output, other topics) can be a target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientContextFacts {
    pub claims: Vec<(Uuid, u64)>,
    pub invariants: Vec<(Uuid, u64)>,
    pub decision: Option<(Uuid, u64)>,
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
    /// `None` = not marked as changing the existing context (every unmarked
    /// statement, absent from the canonical bytes); `Some` = 1..=8 marked
    /// targets, claims in record order, then invariants in proposal order,
    /// then the decision, each at its version when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<ClientContextTarget>>,
}

impl CanonicalEncode for ClientStatementRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("changes", &self.changes);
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

impl StatementRecord {
    /// The statement's wording version, the version a claim citation names.
    /// Every statement is recorded at version 1 and nothing rewrites it yet.
    pub fn version(&self) -> u64 {
        1
    }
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
    /// Opinions are never answers.
    pub fn answers_to(&self, question: u64) -> impl Iterator<Item = &StatementRecord> {
        self.statements
            .iter()
            .filter(move |record| record.recorded.kind == ClientStatementKind::Answer { question })
    }

    /// The client opinions, in statement-number order.
    pub fn opinions(&self) -> impl Iterator<Item = &StatementRecord> {
        self.statements
            .iter()
            .filter(|record| record.recorded.kind == ClientStatementKind::Opinion)
    }

    /// The statement with this number, answer or opinion.
    pub fn statement(&self, statement: u64) -> Option<&StatementRecord> {
        let index = usize::try_from(statement.checked_sub(1)?).ok()?;
        self.statements.get(index)
    }

    /// The statement with this entity id, answer or opinion.
    pub fn statement_by_id(&self, statement_id: Uuid) -> Option<&StatementRecord> {
        self.statements
            .iter()
            .find(|record| record.recorded.statement_id == statement_id)
    }

    fn topic(&self) -> Option<Uuid> {
        self.questions
            .first()
            .map(|record| record.posed.topic_id)
            .or_else(|| {
                self.statements
                    .first()
                    .map(|record| record.recorded.topic_id)
            })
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
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the answer changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Records what the client said on their own, not as an answer to a kept
/// question; the same source fields and optional marks as an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientOpinion {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the opinion changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// How many client statements one claim may cite as the statements it
/// interprets.
pub const MAX_CITED_STATEMENTS: usize = 8;

/// One client statement a claim cites, by the statement number members see
/// and the wording version they saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatementCite {
    pub statement: u64,
    pub version: u64,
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
    TooManyContextTargets,
    DuplicateContextTarget,
    /// Not one of this topic's claims, invariants or decision, or a version 0.
    NoSuchContextTarget,
    TooManyCitedStatements,
    DuplicateCitedStatement,
    /// Not a statement on this topic's relay, or a version 0.
    NoSuchClientStatement,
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
            Self::TooManyContextTargets => "Mark at most 8 records the client's words change.",
            Self::DuplicateContextTarget => {
                "Mark each claim, invariant or the decision only once."
            }
            Self::NoSuchContextTarget => {
                "Choose what the client's words change from this topic's claims, invariants and decision."
            }
            Self::TooManyCitedStatements => "Cite at most 8 client statements.",
            Self::DuplicateCitedStatement => "Cite each client statement only once.",
            Self::NoSuchClientStatement => {
                "Choose client statements recorded in this topic's client relay (S-11)."
            }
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
            let source_known = match recorded.kind {
                ClientStatementKind::Answer { question } => state.question(question).is_some(),
                ClientStatementKind::Opinion => true,
            };
            if state.next_statement() != Some(recorded.statement)
                || !source_known
                || recorded.changes.as_ref().is_some_and(Vec::is_empty)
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

/// The change cause a marked statement carries: `None` for an unmarked one,
/// whatever its kind. The record-answer and record-opinion commands, the
/// cause readers and later entries all build the cause here.
pub fn context_cause(event_id: Uuid, recorded: &ClientStatementRecorded) -> Option<ChangeCause> {
    recorded.changes.as_ref()?;
    Some(ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement {
            id: recorded.statement_id,
        },
        event_id,
    })
}

/// The input-only checks of a statement's marks, needing no topic state: at
/// most `MAX_CONTEXT_TARGETS`, each claim, invariant or the decision at most
/// once, and no version 0. The commands run it before any port call;
/// `decide_record_answer` and `decide_record_opinion` run it again in their
/// own order.
pub fn check_context_marks(marks: &[ClientContextMark]) -> Result<(), ClientRelayError> {
    if marks.len() > MAX_CONTEXT_TARGETS {
        return Err(ClientRelayError::TooManyContextTargets);
    }
    for (index, mark) in marks.iter().enumerate() {
        if marks[..index].iter().any(|seen| same_target(seen, mark)) {
            return Err(ClientRelayError::DuplicateContextTarget);
        }
    }
    if marks.iter().any(|mark| mark_version(mark) == 0) {
        return Err(ClientRelayError::NoSuchContextTarget);
    }
    Ok(())
}

fn same_target(a: &ClientContextMark, b: &ClientContextMark) -> bool {
    match (a, b) {
        (ClientContextMark::Claim { id: a, .. }, ClientContextMark::Claim { id: b, .. })
        | (
            ClientContextMark::Invariant { id: a, .. },
            ClientContextMark::Invariant { id: b, .. },
        ) => a == b,
        (ClientContextMark::Decision { .. }, ClientContextMark::Decision { .. }) => true,
        _ => false,
    }
}

fn mark_version(mark: &ClientContextMark) -> u64 {
    match *mark {
        ClientContextMark::Claim { version, .. }
        | ClientContextMark::Invariant { version, .. }
        | ClientContextMark::Decision { version } => version,
    }
}

/// The current version of the marked record in the facts, `None` when it is
/// not one of this topic's claims, invariants or decision.
fn current_version(context: &ClientContextFacts, mark: &ClientContextMark) -> Option<u64> {
    let find = |records: &[(Uuid, u64)], id: Uuid| {
        records
            .iter()
            .find(|(record, _)| *record == id)
            .map(|(_, version)| *version)
    };
    match *mark {
        ClientContextMark::Claim { id, .. } => find(&context.claims, id),
        ClientContextMark::Invariant { id, .. } => find(&context.invariants, id),
        ClientContextMark::Decision { .. } => context.decision.map(|(_, version)| version),
    }
}

/// Checks the marks against the facts and returns the normalized targets:
/// claims in record order, then invariants in proposal order, then the
/// decision. Every mark must name an existing record before any version is
/// compared, so an unknown id always wins over a stale one.
fn context_targets(
    context: &ClientContextFacts,
    marks: &[ClientContextMark],
) -> Result<Option<Vec<ClientContextTarget>>, ClientRelayError> {
    check_context_marks(marks)?;
    if marks.is_empty() {
        return Ok(None);
    }
    let mut current = Vec::with_capacity(marks.len());
    for mark in marks {
        current.push(current_version(context, mark).ok_or(ClientRelayError::NoSuchContextTarget)?);
    }
    if marks
        .iter()
        .zip(&current)
        .any(|(mark, version)| mark_version(mark) != *version)
    {
        return Err(ClientRelayError::Conflict);
    }
    let marked = |target: &ClientContextMark| marks.iter().any(|mark| same_target(mark, target));
    let mut targets = Vec::with_capacity(marks.len());
    for &(id, version) in &context.claims {
        if marked(&ClientContextMark::Claim { id, version }) {
            targets.push(ClientContextTarget::Claim { id, version });
        }
    }
    for &(id, version) in &context.invariants {
        if marked(&ClientContextMark::Invariant { id, version }) {
            targets.push(ClientContextTarget::Invariant { id, version });
        }
    }
    if let Some((id, version)) = context
        .decision
        .filter(|&(_, version)| marked(&ClientContextMark::Decision { version }))
    {
        targets.push(ClientContextTarget::Decision { id, version });
    }
    Ok(Some(targets))
}

/// What an answer and an opinion share, checked in one order by
/// `decide_statement` after each command's own membership (and, for an
/// answer, question) check.
struct StatementDraft {
    topic_id: Uuid,
    statement_id: Uuid,
    recorder: Uuid,
    kind: ClientStatementKind,
    quote: ContentRef,
    speaker: ContentRef,
    channel: ClientChannel,
    source_time_micros: i64,
    recorded_at_micros: i64,
    changes: Vec<ClientContextMark>,
}

/// The shared stages of both statement decisions, in order: the date the
/// client said it, the marks (count, repeats, unknown targets, stale
/// versions), the content references, then the next statement number.
fn decide_statement(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    draft: StatementDraft,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if draft.source_time_micros
        > draft
            .recorded_at_micros
            .saturating_add(SOURCE_TIME_LEEWAY_MICROS)
    {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    let changes = context_targets(context, &draft.changes)?;
    if draft.quote.version == 0 || draft.speaker.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let statement = state.next_statement().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientStatementRecorded {
        statement,
        statement_id: draft.statement_id,
        topic_id: draft.topic_id,
        topic_version: facts.version,
        kind: draft.kind,
        quote: draft.quote,
        speaker: draft.speaker,
        channel: draft.channel,
        source_time_micros: draft.source_time_micros,
        recorder: draft.recorder,
        changes,
    })
}

/// Records the client's answer to a kept question: any current topic member
/// may, for any question, and may mark what of `context` the answer changes.
pub fn decide_record_answer(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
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
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: ClientStatementKind::Answer {
                question: command.question,
            },
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
        },
    )
}

/// Records what the client said on their own: any current topic member may,
/// related or not, and may mark what of `context` the opinion changes. The
/// order is `decide_record_answer`'s without the question check.
pub fn decide_record_opinion(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    command: RecordClientOpinion,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: ClientStatementKind::Opinion,
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
        },
    )
}

/// Resolves the statement numbers a claim cites into this topic's statements,
/// from one relay state of `topic_id`. In order: at most
/// `MAX_CITED_STATEMENTS`, each number at most once, every number a statement
/// of this topic at a positive version (an unknown number, another topic's
/// statement and version 0 are one refusal), then every version the
/// statement's current one. The citations come back in statement-number
/// order, so the same choice in any order cites the same way.
pub fn cite_statements(
    state: &ClientRelayState,
    topic_id: Uuid,
    cites: &[StatementCite],
) -> Result<Vec<ClientStatementCitation>, ClientRelayError> {
    if cites.len() > MAX_CITED_STATEMENTS {
        return Err(ClientRelayError::TooManyCitedStatements);
    }
    for (index, cite) in cites.iter().enumerate() {
        if cites[..index]
            .iter()
            .any(|seen| seen.statement == cite.statement)
        {
            return Err(ClientRelayError::DuplicateCitedStatement);
        }
    }
    let mut cited = Vec::with_capacity(cites.len());
    for cite in cites {
        let record = state
            .statement(cite.statement)
            .filter(|record| cite.version != 0 && record.recorded.topic_id == topic_id)
            .ok_or(ClientRelayError::NoSuchClientStatement)?;
        cited.push((cite.statement, cite.version, record));
    }
    if cited
        .iter()
        .any(|(_, version, record)| *version != record.version())
    {
        return Err(ClientRelayError::Conflict);
    }
    cited.sort_unstable_by_key(|(statement, _, _)| *statement);
    Ok(cited
        .into_iter()
        .map(|(_, version, record)| ClientStatementCitation {
            statement_id: record.recorded.statement_id,
            version,
        })
        .collect())
}
