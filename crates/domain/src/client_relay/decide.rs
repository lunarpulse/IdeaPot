// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::events::*;
use super::state::{ClientRelayState, StatementRecord};
use crate::access::TopicAccessFacts;
use crate::cause::{ChangeCause, ChangeCauseKind, ChangeTarget};
use crate::claim::{ClientStatementCitation, MaterialCitation};
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;

/// How far past the recording time the date the client said it (or the date
/// a question was relayed or a response checked for) may lie: one day, so a
/// UTC date that reads as "tomorrow" in the recorder's time zone is still
/// accepted.
pub const SOURCE_TIME_LEEWAY_MICROS: i64 = 86_400_000_000;

/// How many existing records one client statement may mark as changed.
pub const MAX_CONTEXT_TARGETS: usize = 8;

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

/// The recorder corrects a transcription error in one statement: the whole
/// new wording and the reason, against the wording version on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectClientStatement {
    pub topic_id: Uuid,
    /// The corrected statement's number.
    pub statement: u64,
    /// The wording version the corrector saw.
    pub version: u64,
    pub corrected_by: Uuid,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    pub reason: ContentRef,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Records what the client said later instead of one earlier statement: a
/// new statement of the same kind (and question) that supersedes it, with
/// the same source fields and optional marks as an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupersedeClientStatement {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    /// The number of the statement the new one supersedes.
    pub supersedes: u64,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the new statement itself changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Records that the recording member relayed a kept question to the client,
/// how and on which UTC date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientQuestionRelayed {
    pub topic_id: Uuid,
    /// The recording member, who relayed the question.
    pub relayer: Uuid,
    pub question: u64,
    pub channel: ClientChannel,
    /// UTC midnight of the day the question was relayed.
    pub relayed_on_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Records that the client has not responded to the question's latest relay
/// (`relay`, the one on screen), with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientNoResponse {
    pub topic_id: Uuid,
    pub recorder: Uuid,
    pub question: u64,
    pub relay: u64,
    /// UTC midnight of the day the member checked for a response.
    pub checked_on_micros: i64,
    pub reason: ContentRef,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// The current official version as one snapshot shows it, for a result
/// relay decision and its currency: the latest official record's header
/// event id and versions, the UTC midnight of the day it was officialized
/// (its header `recorded_at`), and its official standing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentOfficialFacts {
    pub official_event_id: Uuid,
    pub official_version: u64,
    pub wording_version: u64,
    pub official_topic_version: u64,
    pub officialized_on_micros: i64,
    pub standing: RelayedOfficialStanding,
}

/// Records that the recording member relayed the current official result to
/// the client, how and on which UTC date, against the official version and
/// standing the relay preview showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordResultReviewRelay {
    pub topic_id: Uuid,
    /// The recording member, who relayed the result.
    pub relayer: Uuid,
    /// The official version the preview showed.
    pub official_version: u64,
    /// The official standing the preview showed.
    pub standing: RelayedOfficialStanding,
    pub channel: ClientChannel,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// From one snapshot, the materials a review response may cite as evidence:
/// this topic's materials every member can see (topic-members audience),
/// neither withdrawn nor otherwise unavailable, each at its current version.
/// The same for every current member.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewEvidenceFacts {
    /// `(material_id, current version)`.
    pub citable: Vec<(Uuid, u64)>,
}

/// Records the client's explicit review response to one result relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientReview {
    pub topic_id: Uuid,
    pub review_id: Uuid,
    pub recorder: Uuid,
    pub result_relay: u64,
    pub outcome: ClientReviewOutcome,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client responded.
    pub source_time_micros: i64,
    pub evidence: Option<MaterialCitation>,
    /// The relay's current response on screen, when there is one.
    pub replaces: Option<ClientReviewReplaces>,
    /// What the recorder marks as changed, in request order; empty when the
    /// response changes nothing.
    pub changes: Vec<ClientContextMark>,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Whether what the client heard in a result relay is still the current
/// official content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultRelayCurrency {
    /// The relayed official version is current, with no reconsideration
    /// opened since the relay.
    Current,
    /// The relayed official version is current, and reconsideration
    /// `reconsideration` (open since `since_topic_version`) opened after the
    /// relay.
    ReconsideredSince {
        reconsideration: u64,
        since_topic_version: u64,
    },
    /// A later official version is current.
    Replaced { current_official_version: u64 },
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
    /// The statement to correct or supersede is not one of this topic's.
    NoSuchStatement,
    /// Only the statement's recorder may correct it.
    NotRecorder,
    /// A statement is superseded at most once.
    AlreadySuperseded,
    /// The relay date lies past the recording time plus the leeway.
    RelayedAfterRecording,
    /// The checked date lies past the recording time plus the leeway.
    CheckedAfterRecording,
    /// A no response is recorded only for a question without an answer.
    AlreadyAnswered,
    /// A no response needs a recorded relay of the question.
    NotRelayed,
    /// Not a relay of this question (or relay 0).
    NoSuchRelay,
    /// The latest relay already has its one no response.
    NoResponseAlreadyRecorded,
    /// The checked date lies before the latest relay's date.
    CheckedBeforeRelay,
    /// A result relay needs official content.
    NoOfficialContent,
    /// The result relay date lies past the recording time plus the leeway.
    ResultRelayedAfterRecording,
    /// The result relay date lies before the day the official version was
    /// officialized.
    RelayedBeforeOfficialization,
    /// Not a result relay of this topic (or relay 0).
    NoSuchResultRelay,
    /// Not a response to this relay (or response 0).
    NoSuchReview,
    /// Only a response's recorder may correct it.
    NotTheReviewRecorder,
    /// The response date lies before the day the result was relayed.
    ReviewSaidBeforeRelay,
    /// Only a response that did not accept or requested changes may mark.
    ContextMarksNotAllowed,
    /// Not a material every topic member can see, at a positive version.
    NoSuchEvidence,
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
            Self::NoSuchStatement => "There is no such client statement in this topic.",
            Self::NotRecorder => {
                "Only the member who recorded this client statement can correct it."
            }
            Self::AlreadySuperseded => {
                "This client statement was already superseded. Record what the client said later against the latest statement."
            }
            Self::RelayedAfterRecording => {
                "The date the question was relayed cannot be later than today."
            }
            Self::CheckedAfterRecording => {
                "The date you checked for a response cannot be later than today."
            }
            Self::AlreadyAnswered => {
                "A client answer to this question is already recorded; record no response only for an unanswered question."
            }
            Self::NotRelayed => {
                "Record that this question was relayed to the client before recording no response."
            }
            Self::NoSuchRelay => "There is no such relay of this question.",
            Self::NoResponseAlreadyRecorded => {
                "No response is already recorded for the latest relay of this question. Record a new relay first."
            }
            Self::CheckedBeforeRelay => {
                "The date you checked for a response cannot be earlier than the date of the latest relay."
            }
            Self::NoOfficialContent => {
                "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized."
            }
            Self::ResultRelayedAfterRecording => {
                "The date the result was relayed cannot be later than today."
            }
            Self::RelayedBeforeOfficialization => {
                "The date the result was relayed cannot be earlier than the day this official version was officialized."
            }
            Self::NoSuchResultRelay => "There is no such result relay in this topic.",
            Self::NoSuchReview => "There is no such client response to this relay.",
            Self::NotTheReviewRecorder => {
                "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response."
            }
            Self::ReviewSaidBeforeRelay => {
                "The date the client responded cannot be earlier than the day the result was relayed."
            }
            Self::ContextMarksNotAllowed => {
                "Mark what the client's response changes only when the client did not accept or requested changes."
            }
            Self::NoSuchEvidence => {
                "Choose evidence from this topic's materials that every topic member can see."
            }
        })
    }
}

impl std::error::Error for ClientRelayError {}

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
    Some(revision_cause(event_id, recorded.statement_id))
}

/// What decides, from one snapshot, whether a correction or supersession of a
/// statement moves the topic context: `advanced` when a topic-stream
/// `TopicContextAdvanced` already names the statement as its
/// `ClientStatementRecorded` cause target; `citing_claims` = this topic's
/// claims whose current interpretation cites the statement, in claim record
/// order, each with its claim stream version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientRevisionFacts {
    pub advanced: bool,
    pub citing_claims: Vec<(Uuid, u64)>,
}

/// A correction or supersession moves the topic context when the statement
/// already moved it or a current interpretation cites it (D5: no inference).
pub fn revision_advances(facts: &ClientRevisionFacts) -> bool {
    facts.advanced || !facts.citing_claims.is_empty()
}

/// The one `ClientStatementRecorded` change cause of a client statement event:
/// for a correction the corrected statement's id and the correction event,
/// for a supersession (and a marked statement) the new statement's id and its
/// recording event, so one source event carries one cause.
pub fn revision_cause(event_id: Uuid, statement_id: Uuid) -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement { id: statement_id },
        event_id,
    }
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

/// What an answer, an opinion and a superseding statement share, checked in
/// one order by `decide_statement` after each command's own membership (and
/// question or superseded statement) check.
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
    supersedes: Option<u64>,
}

/// Whether a recorded date (the day the client said it, the question was
/// relayed or a response was checked for) lies past the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS`.
fn said_after_recording(source_time_micros: i64, recorded_at_micros: i64) -> bool {
    source_time_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)
}

/// The shared stages of every statement decision, in order: the date the
/// client said it, the marks (count, repeats, unknown targets, stale
/// versions), the content references, then the next statement number.
fn decide_statement(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    draft: StatementDraft,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if said_after_recording(draft.source_time_micros, draft.recorded_at_micros) {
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
        supersedes: draft.supersedes,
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
            supersedes: None,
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
            supersedes: None,
        },
    )
}

/// Allows a correction: the principal is a current topic member, the
/// statement is one of this topic's, and the principal recorded it. A
/// superseded statement may still be corrected. Who recorded a statement
/// never changes, so a command checks this before an idempotent replay.
pub fn authorize_correction<'a>(
    facts: &TopicAccessFacts,
    state: &'a ClientRelayState,
    topic_id: Uuid,
    statement: u64,
    principal: Uuid,
) -> Result<&'a StatementRecord, ClientRelayError> {
    if !is_member(facts, topic_id, principal) {
        return Err(ClientRelayError::NotMember);
    }
    let record = state
        .statement(statement)
        .filter(|record| record.recorded.topic_id == topic_id)
        .ok_or(ClientRelayError::NoSuchStatement)?;
    if record.recorded.recorder != principal {
        return Err(ClientRelayError::NotRecorder);
    }
    Ok(record)
}

/// Corrects a transcription error in one statement as its next wording
/// version. In order: `authorize_correction`, the date the client said it,
/// the wording version on screen against the current one, the content
/// references, then the next version. The kind, the question and the marks
/// stay as recorded.
pub fn decide_correct(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: CorrectClientStatement,
) -> Result<ClientStatementCorrected, ClientRelayError> {
    let record = authorize_correction(
        facts,
        state,
        command.topic_id,
        command.statement,
        command.corrected_by,
    )?;
    if said_after_recording(command.source_time_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    if command.version != record.version {
        return Err(ClientRelayError::Conflict);
    }
    if command.quote.version == 0 || command.speaker.version == 0 || command.reason.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let version = record
        .version
        .checked_add(1)
        .ok_or(ClientRelayError::Conflict)?;
    Ok(ClientStatementCorrected {
        statement: command.statement,
        statement_id: record.recorded.statement_id,
        topic_id: command.topic_id,
        topic_version: facts.version,
        version,
        quote: command.quote,
        speaker: command.speaker,
        channel: command.channel,
        source_time_micros: command.source_time_micros,
        reason: command.reason,
        corrected_by: command.corrected_by,
    })
}

/// Records what the client said later instead of one earlier statement: any
/// current topic member may (D4). In order: membership, the superseded
/// statement is one of this topic's, it is not yet superseded, then
/// `decide_record_answer`'s stages. The new statement has the superseded
/// statement's kind (an answer to the same question, or an opinion).
pub fn decide_supersede(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    command: SupersedeClientStatement,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    let earlier = state
        .statement(command.supersedes)
        .filter(|record| record.recorded.topic_id == command.topic_id)
        .ok_or(ClientRelayError::NoSuchStatement)?;
    if earlier.superseded_by.is_some() {
        return Err(ClientRelayError::AlreadySuperseded);
    }
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: earlier.recorded.kind,
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
            supersedes: Some(command.supersedes),
        },
    )
}

/// Records that a member relayed a kept question to the client: any current
/// topic member may (D4), for any question, as often as needed, also after
/// an answer is recorded. In order: membership, the question, the relay date
/// against the recording time plus `SOURCE_TIME_LEEWAY_MICROS`, then the
/// next relay number.
pub fn decide_record_relay(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: RecordClientQuestionRelayed,
) -> Result<ClientQuestionRelayed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.relayer) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    if said_after_recording(command.relayed_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::RelayedAfterRecording);
    }
    let relay = state.next_relay().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientQuestionRelayed {
        relay,
        question: command.question,
        topic_id: command.topic_id,
        topic_version: facts.version,
        channel: command.channel,
        relayed_on_micros: command.relayed_on_micros,
        relayer: command.relayer,
    })
}

/// Records that the client has not responded to a question's latest relay:
/// any current topic member may (D4). In order: membership, the question,
/// the checked date against the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS`, no recorded answer, a recorded relay, the
/// relay is one of the question's, it is the latest one (else the screen is
/// stale), it has no no response yet, the checked date is not before its
/// relay date, the reason reference, then the next no-response number. The
/// dates are compared here only; a stored status never reads them.
pub fn decide_record_no_response(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: RecordClientNoResponse,
) -> Result<ClientNoResponseRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    if said_after_recording(command.checked_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::CheckedAfterRecording);
    }
    if state.answers_to(command.question).next().is_some() {
        return Err(ClientRelayError::AlreadyAnswered);
    }
    let latest = state
        .latest_relay(command.question)
        .ok_or(ClientRelayError::NotRelayed)?;
    if state
        .relay(command.relay)
        .is_none_or(|relay| relay.relayed.question != command.question)
    {
        return Err(ClientRelayError::NoSuchRelay);
    }
    if command.relay != latest.relayed.relay {
        return Err(ClientRelayError::Conflict);
    }
    if state.no_response_for(command.relay).is_some() {
        return Err(ClientRelayError::NoResponseAlreadyRecorded);
    }
    if command.checked_on_micros < latest.relayed.relayed_on_micros {
        return Err(ClientRelayError::CheckedBeforeRelay);
    }
    if command.reason.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let no_response = state.next_no_response().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientNoResponseRecorded {
        no_response,
        question: command.question,
        relay: command.relay,
        topic_id: command.topic_id,
        topic_version: facts.version,
        checked_on_micros: command.checked_on_micros,
        reason: command.reason,
        recorder: command.recorder,
    })
}

/// Records that a member relayed the current official result to the client:
/// any current topic member may (D4), the same official version as often as
/// needed. In order: membership, official content, the previewed official
/// version against the current one, the previewed standing against the
/// current one (a stale preview is a conflict), the relay date against the
/// recording time plus `SOURCE_TIME_LEEWAY_MICROS`, the relay date against
/// the day the official version was officialized, then the next result relay
/// number. Everything else comes from `official`.
pub fn decide_record_result_relay(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    official: Option<&CurrentOfficialFacts>,
    command: RecordResultReviewRelay,
) -> Result<ResultReviewRelayed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.relayer) {
        return Err(ClientRelayError::NotMember);
    }
    let official = official.ok_or(ClientRelayError::NoOfficialContent)?;
    if command.official_version != official.official_version
        || command.standing != official.standing
    {
        return Err(ClientRelayError::Conflict);
    }
    if said_after_recording(command.relayed_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::ResultRelayedAfterRecording);
    }
    if command.relayed_on_micros < official.officialized_on_micros {
        return Err(ClientRelayError::RelayedBeforeOfficialization);
    }
    let result_relay = state
        .next_result_relay()
        .ok_or(ClientRelayError::Conflict)?;
    Ok(ResultReviewRelayed {
        result_relay,
        topic_id: command.topic_id,
        topic_version: facts.version,
        official_event_id: official.official_event_id,
        official_version: official.official_version,
        wording_version: official.wording_version,
        official_topic_version: official.official_topic_version,
        standing: official.standing,
        channel: command.channel,
        relayed_on_micros: command.relayed_on_micros,
        relayer: command.relayer,
    })
}

/// Whether what a result relay told the client is still the current
/// official content, from the relay and the current official facts alone
/// (no clock, date, response or execution state): another official version
/// replaced it; else a reconsideration opened since it (one the relay was
/// not already recorded under); else it is current, also when a
/// reconsideration closed with no change needed or the official version is
/// no longer the current agreement.
pub fn result_relay_currency(
    relayed: &ResultReviewRelayed,
    current: &CurrentOfficialFacts,
) -> ResultRelayCurrency {
    if relayed.official_version != current.official_version {
        return ResultRelayCurrency::Replaced {
            current_official_version: current.official_version,
        };
    }
    if let RelayedOfficialStanding::UnderReconsideration {
        reconsideration,
        since_topic_version,
    } = current.standing
    {
        let relayed_under_it = matches!(
            relayed.standing,
            RelayedOfficialStanding::UnderReconsideration { reconsideration: r, .. } if r == reconsideration
        );
        if !relayed_under_it {
            return ResultRelayCurrency::ReconsideredSince {
                reconsideration,
                since_topic_version,
            };
        }
    }
    ResultRelayCurrency::Current
}

/// The change cause a marked review response carries: `None` for an
/// unmarked one. The record-review command, the cause readers and later
/// entries all build the cause here.
pub fn review_context_cause(
    event_id: Uuid,
    recorded: &ClientReviewRecorded,
) -> Option<ChangeCause> {
    recorded.changes.as_ref()?;
    Some(ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview {
            id: recorded.review_id,
        },
        event_id,
    })
}

/// Records the client's explicit review response to one result relay: any
/// current topic member may (D4), also for a relay of a past official
/// version (the current official state is not an input). In order:
/// membership; the result relay; the replaced response (one of this relay's,
/// else `NoSuchReview`; the relay's current one, else a stale screen
/// `Conflict`; without one while the relay has a current response, also
/// `Conflict`); a correction by the replaced response's recorder only; the
/// response date against the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS` and against the relay date; marks only for a
/// response that did not accept or requested changes; the marks (count,
/// repeats, unknown targets, stale versions); the evidence among `evidence`
/// (unknown is `NoSuchEvidence`, another version a `Conflict`); the content
/// references; then the next review number.
pub fn decide_record_review(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    evidence: &ReviewEvidenceFacts,
    command: RecordClientReview,
) -> Result<ClientReviewRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    let relay = state
        .result_relay(command.result_relay)
        .filter(|relay| relay.relayed.topic_id == command.topic_id)
        .ok_or(ClientRelayError::NoSuchResultRelay)?;
    let current = state
        .current_review_of(command.result_relay)
        .map(|current| current.recorded.review);
    match &command.replaces {
        Some(replaces) => {
            let replaced = state
                .review(replaces.review())
                .filter(|replaced| replaced.recorded.result_relay == command.result_relay)
                .ok_or(ClientRelayError::NoSuchReview)?;
            if current != Some(replaced.recorded.review) {
                return Err(ClientRelayError::Conflict);
            }
            if matches!(replaces, ClientReviewReplaces::Correction { .. })
                && replaced.recorded.recorder != command.recorder
            {
                return Err(ClientRelayError::NotTheReviewRecorder);
            }
        }
        None if current.is_some() => return Err(ClientRelayError::Conflict),
        None => {}
    }
    if said_after_recording(command.source_time_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    if command.source_time_micros < relay.relayed.relayed_on_micros {
        return Err(ClientRelayError::ReviewSaidBeforeRelay);
    }
    if !command.changes.is_empty() && command.outcome.is_acceptance() {
        return Err(ClientRelayError::ContextMarksNotAllowed);
    }
    let changes = context_targets(context, &command.changes)?;
    if let Some(cited) = &command.evidence {
        let current_version = evidence
            .citable
            .iter()
            .find(|(material_id, _)| *material_id == cited.material_id)
            .map(|(_, version)| *version)
            .ok_or(ClientRelayError::NoSuchEvidence)?;
        if cited.version != current_version {
            return Err(ClientRelayError::Conflict);
        }
    }
    let conditions_valid = match &command.outcome {
        ClientReviewOutcome::ConditionallyAccepted { conditions } => conditions.version != 0,
        ClientReviewOutcome::Accepted
        | ClientReviewOutcome::NotAccepted
        | ClientReviewOutcome::ChangeRequested => true,
    };
    let reason_valid = match &command.replaces {
        Some(ClientReviewReplaces::Correction { reason, .. }) => reason.version != 0,
        Some(ClientReviewReplaces::LaterResponse { .. }) | None => true,
    };
    if command.quote.version == 0
        || command.speaker.version == 0
        || !conditions_valid
        || !reason_valid
    {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let review = state.next_review().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientReviewRecorded {
        review,
        review_id: command.review_id,
        topic_id: command.topic_id,
        topic_version: facts.version,
        result_relay: command.result_relay,
        official_version: relay.relayed.official_version,
        outcome: command.outcome,
        quote: command.quote,
        speaker: command.speaker,
        channel: command.channel,
        source_time_micros: command.source_time_micros,
        evidence: command.evidence,
        replaces: command.replaces,
        changes,
        recorder: command.recorder,
    })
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
        .any(|(_, version, record)| *version != record.version)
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
