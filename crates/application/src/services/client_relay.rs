// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay (S-11): any current topic member keeps a question the team
//! wants to confirm with the client and records what the client answered, in
//! the client's own words, with who said it (display text, not an account),
//! the channel and the day it was said.
//!
//! Every question and statement of a topic lives on the topic's one client
//! relay stream, attributed to the topic workbench, so each command and read
//! is judged on one `workbench_snapshot`. Commands declare the topic stream
//! (the membership facts) and the relay stream (numbering and question
//! existence) and write one event on the relay stream; there is no
//! topic-wide guard. Recording a question or an unmarked answer never writes
//! the topic stream: no topic version, alignment, agreement or official
//! content changes. An answer whose recorder marks the claims, invariants or
//! decision the client's words change also advances the topic context with
//! the statement as its cause and adds the reconsideration reaction, all in
//! the same batch and judged on the same snapshot.
//!
//! Nothing is deleted or overwritten. The member who recorded a statement
//! corrects a transcription error as the statement's next wording version,
//! with a reason; any member records what the client said later as a new
//! statement superseding an earlier one. A corrected or superseded statement
//! related to the context (the topic advanced for it, or a current
//! interpretation cites it) advances the topic with the correction or the
//! later statement as the cause in the same batch, declaring the citing
//! claims' streams.
//!
//! Any current member also records that a question was relayed to the
//! client (how and on which day; the system sends nothing) and, for the
//! latest relay of an unanswered question, that the client did not respond
//! (the day checked and why). Neither is a client statement: each writes one
//! event on the relay stream only, never moves the topic, and the question's
//! status is judged from the relay records alone, never from a clock, a
//! deadline, team agreement or officialization.
//!
//! Any current member also records that they relayed the current official
//! result to the client, as previewed: the official version and its standing
//! (current, under reconsideration, no longer the current agreement), how and
//! on which day. The system sends nothing and a relay is not the client's
//! response or acceptance. The relay is judged on the same snapshot as the
//! 5.1 official read's definition of the current official version, writes
//! one event on the relay stream only and declares the official stream too,
//! so a stale preview or a concurrent officialization or reconsideration
//! conflicts.
//!
//! Any current member also records the client's explicit review response to
//! one result relay (accepted, accepted with conditions, not accepted,
//! changes requested), in the client's words, with one topic-members
//! material as optional evidence. A response binds to the relay's official
//! version; a later response replaces the relay's current one as the
//! client's later response or as its recorder's correction. The command
//! declares the topic and relay streams and the cited material's stream,
//! never the official stream, so a response neither races nor follows
//! officialization and reconsideration. Only a non-acceptance or change
//! request whose recorder marks what it changes advances the topic context
//! and adds the reconsideration reaction, like a marked statement.
//!
//! The S-02 summary counts the kept, client-unconfirmed and no-response
//! questions and the current statements from the relay records alone, with
//! the client review lines of the current official version by the official
//! view's definition, on one snapshot and one access recheck, reading no
//! body; no count reads a clock, a deadline or elapsed time.
use super::context_reason::excerpt;
use super::impact::CachedContent;
use super::official::{agreement_wire, current_official, official_record, CurrentOfficial};
use super::reconsideration::{react, OfficialAgreementState, ReconsiderationReactionInput};
use super::topic_command::{
    length_prefixed, line_problem_error, member_snapshot, person, topic_command_key,
    TopicCommandPorts,
};
use super::workbench::{state_label, Fold, MaterialRefs, WorkbenchError};
use super::{member_name, one_line, recheck_topic_access, text_block, LineProblem};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort, ContentRef,
    ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, LedgerPosition, MaterialAudience, Principal, RecordedDomainEvent,
    TopicAccessFacts, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::{
    agreement::{decision_stream_id, official_stream_id},
    cause::{ChangeCause, ChangeCauseKind},
    claim::{ClientStatementCitation, EpistemicState, MaterialCitation},
    client_relay::{
        self, check_context_marks, client_relay_stream_id, context_cause, result_relay_currency,
        review_context_cause, ClientChannel, ClientContextFacts, ClientContextMark,
        ClientContextTarget, ClientQuestionStatus, ClientRelayError, ClientRelayEvent,
        ClientRelayState, ClientReviewOutcome, ClientReviewReplaces, ClientStatementRecorded,
        CurrentOfficialFacts, PoseClientQuestion, RecordClientAnswer, RecordClientNoResponse,
        RecordClientOpinion, RecordClientQuestionRelayed, RecordClientReview,
        RecordResultReviewRelay, RelayedOfficialStanding, ResultRelayCurrency, ReviewEvidenceFacts,
        ReviewRecord,
    },
    topic::{self, AdvanceTopicContext, TopicContextAdvanced, TopicWorkbenchState},
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{
    ClientAnswerWire, ClientChannelWire, ClientClaimCandidateWire, ClientContextCandidatesWire,
    ClientContextChangeWire, ClientContextTargetKindWire, ClientContextTargetWire,
    ClientDecisionCandidateWire, ClientInterpretationWire, ClientInvariantCandidateWire,
    ClientNoResponseWire, ClientOpinionWire, ClientQuestionRelayWire, ClientQuestionStatusWire,
    ClientQuestionWire, ClientRelayOfficialWire, ClientRelaySummaryOfficialWire,
    ClientRelaySummaryWire, ClientRelayWire, ClientReviewEvidenceCandidateWire,
    ClientReviewEvidenceWire, ClientReviewOutcomeWire, ClientReviewReplacedByWire,
    ClientReviewReplacementKindWire, ClientReviewReplacesWire, ClientReviewWire,
    LatestClientReviewWire, OfficialAgreementStateWire, OfficialClientRelayWire,
    ResultRelayCurrencyWire, ResultRelayWire,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

const SERVICE: &str = "client_relay";
const POSE: &str = "PoseClientQuestion";
const RECORD: &str = "RecordClientAnswer";
const RECORD_OPINION: &str = "RecordClientOpinion";
const CORRECT: &str = "CorrectClientStatement";
const SUPERSEDE: &str = "SupersedeClientStatement";
const RECORD_RELAY: &str = "RecordClientQuestionRelayed";
const RECORD_NO_RESPONSE: &str = "RecordClientNoResponse";
const RECORD_RESULT_RELAY: &str = "RecordResultReviewRelay";
const RECORD_REVIEW: &str = "RecordClientReview";

const NOT_HUMAN: &str = "Only a person can record client questions and answers.";

const QUESTION_MAX: usize = 1000;
const QUOTE_MAX: usize = 4000;
const SPEAKER_MAX: usize = 120;
const UTC_DAY_MICROS: i64 = 86_400_000_000;
const REASON_MAX: usize = 1000;
const DATE_FORMAT: &str = "Enter the date the client said it as YYYY-MM-DD.";
const RELAY_DATE_FORMAT: &str = "Enter the date the question was relayed as YYYY-MM-DD.";
const CHECKED_DATE_FORMAT: &str = "Enter the date you checked for a response as YYYY-MM-DD.";
const RESULT_DATE_FORMAT: &str = "Enter the date the result was relayed as YYYY-MM-DD.";
const PREVIEW_FIRST: &str = "Preview the current official version before recording a relay.";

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
const REASON_MESSAGES: [&str; 3] = [
    "Give the reason for the correction.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const NO_RESPONSE_REASON_MESSAGES: [&str; 3] = [
    "Enter why you are recording no response.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const CONDITIONS_MAX: usize = 2000;
const REVIEW_DATE_FORMAT: &str = "Enter the date the client responded as YYYY-MM-DD.";
const CONDITIONS_ONLY: &str = "Conditions apply only to an acceptance with conditions.";
const CONDITIONS_MESSAGES: [&str; 3] = [
    "Enter the conditions the client stated.",
    "Remove control characters from the conditions.",
    "Keep the conditions to 2000 characters or fewer.",
];
const CORRECTION_REASON_MESSAGES: [&str; 3] = [
    "Enter why the record is corrected.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];

/// Keeps a question the team wants to confirm with the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseClientQuestionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: String,
}

/// Records the client's answer to question `question`: the client's words,
/// who said it (display text), the channel and the UTC midnight of the day
/// it was said, and, optionally, the existing records the client's words
/// change at the versions the recorder saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientAnswerRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// In request order; empty when the answer changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Records the client's own, unprompted words with their source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientOpinionRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    pub changes: Vec<ClientContextMark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientOpinionReceipt {
    pub statement: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredOpinionReceipt {
    statement: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_topic_version: Option<u64>,
}

/// Receipt of a client relay command; the cursor is filled from the commit
/// receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayReceipt {
    pub question: u64,
    /// The statement number an answer recorded; `None` for a question.
    pub statement: Option<u64>,
    pub cursor: String,
    /// The topic version a marked answer advanced the topic context to;
    /// `None` for a question or an unmarked answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
/// An unmarked answer stores the bytes it always stored.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    question: u64,
    statement: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_topic_version: Option<u64>,
}

/// Corrects a transcription error in statement `statement`: the client's
/// words, who said it, the channel and the day it was said, all as they
/// should have been written down, with the reason. `version` is the wording
/// version the recorder saw; only the member who recorded the statement may
/// correct it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectClientStatementRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub statement: u64,
    pub version: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    pub reason: String,
}

/// Records what the client said later, differing from statement
/// `supersedes`: a new statement of the same kind (the same question's
/// answer, or an opinion) that supersedes it, optionally marking what of the
/// existing context the client's later words change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupersedeClientStatementRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub supersedes: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// In request order; empty when the later statement marks nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Receipt of a correction: the statement, its new wording version and, when
/// the statement is related to the context, the topic version the same batch
/// advanced the topic to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCorrectionReceipt {
    pub statement: u64,
    pub version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredCorrectionReceipt {
    statement: u64,
    version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_topic_version: Option<u64>,
}

/// Receipt of a later statement: its new number, the number it supersedes
/// and, when the batch advanced the context, the topic version it moved to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSupersessionReceipt {
    pub statement: u64,
    pub supersedes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredSupersessionReceipt {
    statement: u64,
    supersedes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_topic_version: Option<u64>,
}

/// Records that the recording member relayed question `question` to the
/// client, how, and on which day (the UTC midnight). Nothing is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientQuestionRelayedRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: u64,
    pub channel: ClientChannel,
    pub relayed_on_micros: i64,
}

/// Records that the client did not respond to relay `relay` of question
/// `question`, the latest relay the recorder saw, with the day the recorder
/// checked (the UTC midnight) and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientNoResponseRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub question: u64,
    pub relay: u64,
    pub checked_on_micros: i64,
    pub reason: String,
}

/// Receipt of a recorded relay: the question and the new relay number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionRelayedReceipt {
    pub question: u64,
    pub relay: u64,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredRelayReceipt {
    question: u64,
    relay: u64,
}

/// Receipt of a recorded no response: the question and the new no response
/// number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientNoResponseReceipt {
    pub question: u64,
    pub no_response: u64,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredNoResponseReceipt {
    question: u64,
    no_response: u64,
}

/// Records that the recording member relayed the current official result to
/// the client as previewed: `official_version` and `standing` are what the
/// preview showed, and the commit refuses them as stale (`Conflict`) when they
/// are no longer the current official version and its standing. Nothing is
/// sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordResultReviewRelayRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub official_version: u64,
    pub standing: RelayedOfficialStanding,
    pub channel: ClientChannel,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
}

/// Receipt of a recorded result relay: its number and the relayed official
/// version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultReviewRelayReceipt {
    pub result_relay: u64,
    pub official_version: u64,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredResultRelayReceipt {
    result_relay: u64,
    official_version: u64,
}

/// What the client said about a relayed official version, as a request
/// names it; an acceptance with conditions carries them in
/// `RecordClientReviewRequest::conditions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientReviewOutcomeKind {
    Accepted,
    ConditionallyAccepted,
    NotAccepted,
    ChangeRequested,
}

/// How a new response replaces the relay's current response on screen: the
/// client's later response, or the recorder's correction with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientReviewReplacesRequest {
    LaterResponse { review: u64 },
    Correction { review: u64, reason: String },
}

impl ClientReviewReplacesRequest {
    fn review(&self) -> u64 {
        match self {
            Self::LaterResponse { review } | Self::Correction { review, .. } => *review,
        }
    }
}

/// Records the client's explicit review response to result relay
/// `result_relay`: the outcome (with the conditions the client stated for an
/// acceptance with conditions), the client's words, who said it, the channel
/// and the UTC midnight of the day the client responded, optionally one
/// topic-members material at its current version as evidence, the relay's
/// current response it replaces when there is one, and for a non-acceptance
/// or change request what it changes at the versions the recorder saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientReviewRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub result_relay: u64,
    pub outcome: ClientReviewOutcomeKind,
    pub conditions: Option<String>,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    pub evidence: Option<MaterialCitation>,
    pub replaces: Option<ClientReviewReplacesRequest>,
    /// In request order; empty when the response changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Receipt of a recorded client review response: its number, the relay and
/// the official version it binds to and, when marked, the topic version the
/// same batch advanced the context to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewReceipt {
    pub review: u64,
    pub result_relay: u64,
    pub official_version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub cursor: String,
}

#[derive(Serialize, Deserialize)]
struct StoredReviewReceipt {
    review: u64,
    result_relay: u64,
    official_version: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context_topic_version: Option<u64>,
}

/// A review request's outcome with its checked conditions.
#[derive(Clone, Copy)]
enum CheckedOutcome<'t> {
    Accepted,
    ConditionallyAccepted(&'t str),
    NotAccepted,
    ChangeRequested,
}

impl CheckedOutcome<'_> {
    fn is_acceptance(self) -> bool {
        matches!(self, Self::Accepted | Self::ConditionallyAccepted(_))
    }

    /// The digest's outcome byte.
    fn code(self) -> u8 {
        match self {
            Self::Accepted => 0,
            Self::ConditionallyAccepted(_) => 1,
            Self::NotAccepted => 2,
            Self::ChangeRequested => 3,
        }
    }
}

/// A review request's replacement with its checked reason.
#[derive(Clone, Copy)]
enum CheckedReplaces<'t> {
    LaterResponse(u64),
    Correction(u64, &'t str),
}

/// The conditions apply to an acceptance with conditions only, where they
/// are required, with raw control characters refused before trimming.
fn checked_outcome(
    outcome: ClientReviewOutcomeKind,
    conditions: Option<&str>,
) -> Result<CheckedOutcome<'_>, WorkbenchError> {
    match (outcome, conditions) {
        (ClientReviewOutcomeKind::ConditionallyAccepted, conditions) => {
            Ok(CheckedOutcome::ConditionallyAccepted(block(
                conditions.unwrap_or_default(),
                CONDITIONS_MAX,
                CONDITIONS_MESSAGES,
            )?))
        }
        (_, Some(_)) => Err(WorkbenchError::Invalid(CONDITIONS_ONLY.into())),
        (ClientReviewOutcomeKind::Accepted, None) => Ok(CheckedOutcome::Accepted),
        (ClientReviewOutcomeKind::NotAccepted, None) => Ok(CheckedOutcome::NotAccepted),
        (ClientReviewOutcomeKind::ChangeRequested, None) => Ok(CheckedOutcome::ChangeRequested),
    }
}

/// A correction needs its reason, with raw control characters refused
/// before trimming.
fn checked_replaces(
    replaces: Option<&ClientReviewReplacesRequest>,
) -> Result<Option<CheckedReplaces<'_>>, WorkbenchError> {
    Ok(match replaces {
        None => None,
        Some(ClientReviewReplacesRequest::LaterResponse { review }) => {
            Some(CheckedReplaces::LaterResponse(*review))
        }
        Some(ClientReviewReplacesRequest::Correction { review, reason }) => {
            Some(CheckedReplaces::Correction(
                *review,
                block(reason, REASON_MAX, CORRECTION_REASON_MESSAGES)?,
            ))
        }
    })
}

/// What an idempotency receipt stored, with the commit's cursor (its last
/// token).
fn stored_receipt<S: DeserializeOwned>(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<(S, String), WorkbenchError> {
    let stored = serde_json::from_slice(bytes).map_err(|_| WorkbenchError::Unavailable)?;
    let cursor = cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok((stored, cursor))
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
/// found`, a stale view (including a marked version or a statement wording
/// version that is no longer current) is `Conflict`, and a bad reference or
/// stream order is the service being unavailable. Every target that is not
/// one of this topic's claims, invariants or decision gets the same sentence,
/// and every statement number that is not one of this topic's (0, unknown,
/// another topic's) gets the same sentence.
pub(crate) fn relay_error(error: ClientRelayError) -> WorkbenchError {
    match error {
        ClientRelayError::NotMember => WorkbenchError::NotFound,
        ClientRelayError::NoSuchQuestion
        | ClientRelayError::SaidAfterRecording
        | ClientRelayError::TooManyContextTargets
        | ClientRelayError::DuplicateContextTarget
        | ClientRelayError::NoSuchContextTarget
        | ClientRelayError::TooManyCitedStatements
        | ClientRelayError::DuplicateCitedStatement
        | ClientRelayError::NoSuchClientStatement
        | ClientRelayError::NoSuchStatement
        | ClientRelayError::NotRecorder
        | ClientRelayError::AlreadySuperseded
        | ClientRelayError::RelayedAfterRecording
        | ClientRelayError::CheckedAfterRecording
        | ClientRelayError::AlreadyAnswered
        | ClientRelayError::NotRelayed
        | ClientRelayError::NoSuchRelay
        | ClientRelayError::NoResponseAlreadyRecorded
        | ClientRelayError::CheckedBeforeRelay
        | ClientRelayError::NoOfficialContent
        | ClientRelayError::ResultRelayedAfterRecording
        | ClientRelayError::RelayedBeforeOfficialization
        | ClientRelayError::NoSuchResultRelay
        | ClientRelayError::NoSuchReview
        | ClientRelayError::NotTheReviewRecorder
        | ClientRelayError::ReviewSaidBeforeRelay
        | ClientRelayError::ContextMarksNotAllowed
        | ClientRelayError::NoSuchEvidence => WorkbenchError::Invalid(error.to_string()),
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

pub(crate) fn channel_wire(channel: ClientChannel) -> ClientChannelWire {
    match channel {
        ClientChannel::Meeting => ClientChannelWire::Meeting,
        ClientChannel::Call => ClientChannelWire::Call,
        ClientChannel::Email => ClientChannelWire::Email,
        ClientChannel::Message => ClientChannelWire::Message,
        ClientChannel::Other => ClientChannelWire::Other,
    }
}

/// A kept question that was never relayed keeps the entry 1 wire value
/// `no_answer_recorded`.
fn status_wire(status: ClientQuestionStatus) -> ClientQuestionStatusWire {
    match status {
        ClientQuestionStatus::Kept => ClientQuestionStatusWire::NoAnswerRecorded,
        ClientQuestionStatus::Relayed => ClientQuestionStatusWire::Relayed,
        ClientQuestionStatus::NoResponseRecorded => ClientQuestionStatusWire::NoResponseRecorded,
        ClientQuestionStatus::AnswerRecorded => ClientQuestionStatusWire::AnswerRecorded,
    }
}

/// The standing a result relay records: the official read's agreement state
/// as it is.
fn standing_of(agreement: &OfficialAgreementState) -> RelayedOfficialStanding {
    match *agreement {
        OfficialAgreementState::Current => RelayedOfficialStanding::Current,
        OfficialAgreementState::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        },
        OfficialAgreementState::NotCurrent {
            agreed_topic_version,
        } => RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        },
    }
}

/// The wire form of a relayed standing, the official read's agreement
/// state: `None` while current.
fn standing_wire(standing: RelayedOfficialStanding) -> Option<OfficialAgreementStateWire> {
    match standing {
        RelayedOfficialStanding::Current => None,
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }),
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        } => Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }),
    }
}

fn currency_wire(currency: ResultRelayCurrency) -> ResultRelayCurrencyWire {
    match currency {
        ResultRelayCurrency::Current => ResultRelayCurrencyWire::Current,
        ResultRelayCurrency::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        },
        ResultRelayCurrency::Replaced {
            current_official_version,
        } => ResultRelayCurrencyWire::Replaced {
            current_official_version,
        },
    }
}

/// The facts a result relay is judged and its currency computed against:
/// the current official record's header event id and versions, the UTC
/// midnight of the day it was officialized, and its standing.
fn current_official_facts(
    current: &CurrentOfficial,
) -> Result<CurrentOfficialFacts, WorkbenchError> {
    Ok(CurrentOfficialFacts {
        official_event_id: current.event_id,
        official_version: current.record.official_version,
        wording_version: current.record.wording_version,
        official_topic_version: current.record.topic_version,
        officialized_on_micros: current
            .officialized_at_micros
            .div_euclid(UTC_DAY_MICROS)
            .checked_mul(UTC_DAY_MICROS)
            .ok_or(WorkbenchError::Unavailable)?,
        standing: standing_of(&current.agreement),
    })
}

pub(crate) fn outcome_wire(outcome: &ClientReviewOutcome) -> ClientReviewOutcomeWire {
    match outcome {
        ClientReviewOutcome::Accepted => ClientReviewOutcomeWire::Accepted,
        ClientReviewOutcome::ConditionallyAccepted { .. } => {
            ClientReviewOutcomeWire::ConditionallyAccepted
        }
        ClientReviewOutcome::NotAccepted => ClientReviewOutcomeWire::NotAccepted,
        ClientReviewOutcome::ChangeRequested => ClientReviewOutcomeWire::ChangeRequested,
    }
}

fn replacement_kind(replaces: &ClientReviewReplaces) -> ClientReviewReplacementKindWire {
    match replaces {
        ClientReviewReplaces::LaterResponse { .. } => {
            ClientReviewReplacementKindWire::LaterResponse
        }
        ClientReviewReplaces::Correction { .. } => ClientReviewReplacementKindWire::Correction,
    }
}

/// The client review lines of the current official version, the one
/// definition the S-02 official view, the S-11 read and the S-02 summary
/// share: the topic's latest result relay (the relayed official version,
/// the day, the standing it was relayed with and its currency against
/// `current`) and the response `client_review_for` the current official
/// version names, with the currency of the relay it binds to. Both `None`
/// without any result relay, and the review `None` without a recorded
/// response, whatever was relayed, agreed or officialized. Pure: reads the
/// relay state and `current` alone, no body and no clock.
pub(crate) fn official_client_review(
    state: &ClientRelayState,
    current: &CurrentOfficial,
) -> Result<
    (
        Option<OfficialClientRelayWire>,
        Option<LatestClientReviewWire>,
    ),
    WorkbenchError,
> {
    let Some(latest) = state.latest_result_relay() else {
        return Ok((None, None));
    };
    let current = current_official_facts(current)?;
    let relayed = &latest.relayed;
    let latest_client_relay = OfficialClientRelayWire {
        result_relay: relayed.result_relay,
        official_version: relayed.official_version,
        relayed_on_micros: relayed.relayed_on_micros,
        agreement: standing_wire(relayed.standing),
        currency: currency_wire(result_relay_currency(relayed, &current)),
    };
    let latest_client_review = match state.client_review_for(current.official_version) {
        Some(record) => {
            let recorded = &record.recorded;
            let relay = state
                .result_relay(recorded.result_relay)
                .ok_or(WorkbenchError::Unavailable)?;
            Some(LatestClientReviewWire {
                review: recorded.review,
                result_relay: recorded.result_relay,
                official_version: recorded.official_version,
                outcome: outcome_wire(&recorded.outcome),
                source_time_micros: recorded.source_time_micros,
                currency: currency_wire(result_relay_currency(&relay.relayed, &current)),
            })
        }
        None => None,
    };
    Ok((Some(latest_client_relay), latest_client_review))
}

/// The materials a review response may cite, from one snapshot's fold:
/// this topic's materials every topic member can see, neither withdrawn,
/// lost nor an unconfirmed extraction, in material id order. The same for
/// every current member.
fn citable_materials(
    fold: &Fold,
    topic_id: Uuid,
) -> impl Iterator<Item = (Uuid, &MaterialRefs)> + '_ {
    fold.materials
        .iter()
        .filter(move |(_, material)| {
            material.registration.topic_id == topic_id
                && material.registration.audience == MaterialAudience::TopicMembers
                && !material.excluded()
        })
        .map(|(id, material)| (*id, material))
}

fn review_evidence_facts(fold: &Fold, topic_id: Uuid) -> ReviewEvidenceFacts {
    ReviewEvidenceFacts {
        citable: citable_materials(fold, topic_id)
            .map(|(id, material)| (id, material.version))
            .collect(),
    }
}

fn pose_digest(topic_id: Uuid, question: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, question);
    hasher.finalize().into()
}

/// An unmarked answer keeps the `client-answer-v1` bytes; a marked one is
/// `client-answer-v2` with the same fields followed by the marks in request
/// order (count, then each mark's kind, id for a claim or an invariant, and
/// version).
fn record_digest(request: &RecordClientAnswerRequest, quote: &str, speaker: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(if request.changes.is_empty() {
        b"client-answer-v1"
    } else {
        b"client-answer-v2"
    });
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_marks(&mut hasher, &request.changes);
    hasher.finalize().into()
}

fn opinion_digest(request: &RecordClientOpinionRequest, quote: &str, speaker: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(if request.changes.is_empty() {
        b"client-opinion-v1"
    } else {
        b"client-opinion-v2"
    });
    hasher.update(request.topic_id.as_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_marks(&mut hasher, &request.changes);
    hasher.finalize().into()
}

fn digest_marks(hasher: &mut Sha256, marks: &[ClientContextMark]) {
    if !marks.is_empty() {
        digest_mark_list(hasher, marks);
    }
}

/// The marks' count, then each mark's kind, id for a claim or an invariant,
/// and version, in request order.
fn digest_mark_list(hasher: &mut Sha256, marks: &[ClientContextMark]) {
    hasher.update((marks.len() as u64).to_be_bytes());
    for mark in marks {
        match *mark {
            ClientContextMark::Claim { id, version } => {
                hasher.update([0u8]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Invariant { id, version } => {
                hasher.update([1u8]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Decision { version } => {
                hasher.update([2u8]);
                hasher.update(version.to_be_bytes());
            }
        }
    }
}

/// `client-correction-v1`: the topic, the statement number, the wording
/// version seen, the trimmed words and speaker, the channel, the said date and
/// the trimmed reason.
fn correct_digest(
    request: &CorrectClientStatementRequest,
    quote: &str,
    speaker: &str,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-correction-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.statement.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

/// `client-supersede-v1`: the topic, the superseded number, the trimmed words
/// and speaker, the channel, the said date, then the marks with their count
/// always present (0 when nothing is marked).
fn supersede_digest(
    request: &SupersedeClientStatementRequest,
    quote: &str,
    speaker: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-supersede-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.supersedes.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_mark_list(&mut hasher, &request.changes);
    hasher.finalize().into()
}

/// `client-question-relayed-v1`: the topic, the question number, the
/// channel code and the relayed date.
fn relay_digest(request: &RecordClientQuestionRelayedRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-relayed-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

/// `client-no-response-v1`: the topic, the question number, the relay
/// number, the checked date and the trimmed reason.
fn no_response_digest(request: &RecordClientNoResponseRequest, reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-no-response-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    hasher.update(request.relay.to_be_bytes());
    hasher.update(request.checked_on_micros.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

/// `client-result-relay-v1`: the topic, the previewed official version, the
/// previewed standing (0 current; 1, the reconsideration and the topic
/// version it opened at; 2 and the agreed topic version), the channel code
/// and the relayed date.
fn result_relay_digest(request: &RecordResultReviewRelayRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-result-relay-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.official_version.to_be_bytes());
    match request.standing {
        RelayedOfficialStanding::Current => hasher.update([0u8]),
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => {
            hasher.update([1u8]);
            hasher.update(reconsideration.to_be_bytes());
            hasher.update(since_topic_version.to_be_bytes());
        }
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        } => {
            hasher.update([2u8]);
            hasher.update(agreed_topic_version.to_be_bytes());
        }
    }
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

/// `client-review-v1`: the topic, the result relay, the outcome code, the
/// checked conditions (0, or 1 and the text), the checked words and
/// speaker, the channel code, the said date, the evidence (0, or 1, the
/// material id and version), the replacement (0; 1 and the later response's
/// replaced number; 2, the corrected number and the checked reason), then the
/// marks with their count always present.
fn review_digest(
    request: &RecordClientReviewRequest,
    outcome: CheckedOutcome<'_>,
    quote: &str,
    speaker: &str,
    replaces: Option<CheckedReplaces<'_>>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-review-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.result_relay.to_be_bytes());
    hasher.update([outcome.code()]);
    match outcome {
        CheckedOutcome::ConditionallyAccepted(conditions) => {
            hasher.update([1u8]);
            length_prefixed(&mut hasher, conditions);
        }
        CheckedOutcome::Accepted
        | CheckedOutcome::NotAccepted
        | CheckedOutcome::ChangeRequested => {
            hasher.update([0u8]);
        }
    }
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    match &request.evidence {
        Some(evidence) => {
            hasher.update([1u8]);
            hasher.update(evidence.material_id.as_bytes());
            hasher.update(evidence.version.to_be_bytes());
        }
        None => hasher.update([0u8]),
    }
    match replaces {
        None => hasher.update([0u8]),
        Some(CheckedReplaces::LaterResponse(review)) => {
            hasher.update([1u8]);
            hasher.update(review.to_be_bytes());
        }
        Some(CheckedReplaces::Correction(review, reason)) => {
            hasher.update([2u8]);
            hasher.update(review.to_be_bytes());
            length_prefixed(&mut hasher, reason);
        }
    }
    digest_mark_list(&mut hasher, &request.changes);
    hasher.finalize().into()
}

fn receipt(bytes: &[u8], cursor_tokens: Vec<String>) -> Result<ClientRelayReceipt, WorkbenchError> {
    let (stored, cursor): (StoredReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientRelayReceipt {
        question: stored.question,
        statement: stored.statement,
        cursor,
        context_topic_version: stored.context_topic_version,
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

/// The topic stream at the judged version: the membership facts (and, for a
/// marked answer, the invariant versions and the stream written), so a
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

/// One event of a judged batch with its header identity.
struct Pending {
    event_id: Uuid,
    stream_id: Uuid,
    causation_id: Uuid,
    event: DomainEvent,
}

/// One judged batch, ready to commit; every header carries `recorded_at`.
struct Judged<R = StoredReceipt> {
    recorded_at: i64,
    events: Vec<Pending>,
    expected_versions: Vec<ExpectedStreamVersion>,
    content_writes: Vec<ContentWrite>,
    stored: R,
}

async fn commit_judged<R: Serialize>(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    judged: Judged<R>,
) -> Result<crate::CommitReceipt, WorkbenchError> {
    let correlation_id = key.key;
    let recorded_at = judged.recorded_at;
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
    ports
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
        .await
        .map_err(WorkbenchError::from)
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

/// One claim of the topic as a client statement may mark it.
struct ContextClaim<'s> {
    id: Uuid,
    /// The claim's version as S-02 shows it: its recording and every review.
    version: u64,
    /// The claim stream's version, which a statement marking the claim
    /// declares.
    stream_version: u64,
    /// Claims keep their body for good, so every version shows it.
    body: &'s ContentRef,
    state: EpistemicState,
    contributor: Uuid,
    interprets: &'s [ClientStatementCitation],
}

/// One invariant of the topic with every version's statement.
struct ContextInvariant<'s> {
    id: Uuid,
    version: u64,
    /// Version `n` at index `n - 1`.
    statements: Vec<&'s ContentRef>,
}

impl<'s> ContextInvariant<'s> {
    fn statement(&self, version: u64) -> Option<&'s ContentRef> {
        let index = usize::try_from(version.checked_sub(1)?).ok()?;
        self.statements.get(index).copied()
    }
}

/// What a client statement may mark and what a marked statement shows, from
/// one snapshot in one ledger pass: the topic's claims in record order, its
/// invariants in proposal order, every wording of its decision, the s1
/// versions of the streams a marking statement declares, and the caused
/// context advances of client statements. Materials, the key question, the
/// topic purpose, AI output and other topics' records are never candidates.
struct ContextRecords<'s> {
    topic_id: Uuid,
    claims: Vec<ContextClaim<'s>>,
    invariants: Vec<ContextInvariant<'s>>,
    /// Every wording version with its wording, in order; the last is current.
    wordings: Vec<(u64, &'s ContentRef)>,
    /// The decision stream's version.
    decision_stream_version: u64,
    /// Every client statement and client review response advance on the
    /// topic stream with the topic version it moved the topic to.
    advances: Vec<(&'s ChangeCause, u64)>,
}

impl<'s> ContextRecords<'s> {
    fn of(snapshot: &'s WorkbenchSnapshot) -> Self {
        let topic_id = snapshot.access.facts.topic_id;
        let decision_id = decision_stream_id(topic_id);
        let mut records = Self {
            topic_id,
            claims: Vec::new(),
            invariants: Vec::new(),
            wordings: Vec::new(),
            decision_stream_version: 0,
            advances: Vec::new(),
        };
        let mut claim_index: BTreeMap<Uuid, usize> = BTreeMap::new();
        let mut topic_version = 0u64;
        for recorded in &snapshot.events {
            let stream_id = recorded.header.stream_id;
            if stream_id == topic_id {
                topic_version += 1;
            }
            if stream_id == decision_id {
                records.decision_stream_version += 1;
            }
            match &recorded.event {
                DomainEvent::ClaimRecorded(event)
                    if event.topic_id == topic_id && !claim_index.contains_key(&event.claim_id) =>
                {
                    claim_index.insert(event.claim_id, records.claims.len());
                    records.claims.push(ContextClaim {
                        id: event.claim_id,
                        version: 1,
                        stream_version: 0,
                        body: &event.body,
                        state: event.state,
                        contributor: event.contributor,
                        interprets: event.interprets.as_deref().unwrap_or_default(),
                    });
                }
                DomainEvent::ClaimReviewed(event) => {
                    if let Some(claim) = claim_index
                        .get(&event.claim_id)
                        .and_then(|index| records.claims.get_mut(*index))
                    {
                        claim.version += 1;
                        claim.state = event.state;
                        if let Some(interprets) = &event.interprets {
                            claim.interprets = interprets;
                        }
                    }
                }
                DomainEvent::TopicInvariantProposed(event)
                    if event.topic_id == topic_id
                        && records
                            .invariants
                            .iter()
                            .all(|invariant| invariant.id != event.invariant_id) =>
                {
                    records.invariants.push(ContextInvariant {
                        id: event.invariant_id,
                        version: 1,
                        statements: vec![&event.statement],
                    });
                }
                DomainEvent::TopicInvariantRevised(event) if event.topic_id == topic_id => {
                    if let Some(invariant) = records
                        .invariants
                        .iter_mut()
                        .find(|invariant| invariant.id == event.invariant_id)
                    {
                        invariant.version += 1;
                        invariant.statements.push(&event.statement);
                    }
                }
                DomainEvent::DecisionProposed(event) if event.topic_id == topic_id => {
                    records.wordings.push((1, &event.wording));
                }
                DomainEvent::DecisionRevised(event) if event.topic_id == topic_id => {
                    records
                        .wordings
                        .push((event.wording_version, &event.wording));
                }
                DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                    topic_id: advanced_topic,
                    cause: Some(cause),
                    ..
                }) if stream_id == topic_id
                    && *advanced_topic == topic_id
                    && matches!(
                        cause.kind,
                        ChangeCauseKind::ClientStatementRecorded
                            | ChangeCauseKind::ClientReviewRecorded
                    ) =>
                {
                    records.advances.push((cause, topic_version));
                }
                _ => {}
            }
            if let Some(claim) = claim_index
                .get(&stream_id)
                .and_then(|index| records.claims.get_mut(*index))
            {
                claim.stream_version += 1;
            }
        }
        records
    }

    /// The facts `decide_record_answer` judges marks against.
    fn facts(&self) -> ClientContextFacts {
        ClientContextFacts {
            claims: self
                .claims
                .iter()
                .map(|claim| (claim.id, claim.version))
                .collect(),
            invariants: self
                .invariants
                .iter()
                .map(|invariant| (invariant.id, invariant.version))
                .collect(),
            decision: self
                .wordings
                .last()
                .map(|(version, _)| (decision_stream_id(self.topic_id), *version)),
        }
    }

    fn claim(&self, id: Uuid) -> Option<&ContextClaim<'s>> {
        self.claims.iter().find(|claim| claim.id == id)
    }

    fn invariant(&self, id: Uuid) -> Option<&ContextInvariant<'s>> {
        self.invariants.iter().find(|invariant| invariant.id == id)
    }

    fn wording(&self, version: u64) -> Option<&'s ContentRef> {
        self.wordings
            .iter()
            .rev()
            .find(|(wording_version, _)| *wording_version == version)
            .map(|(_, wording)| *wording)
    }

    /// The streams a marking statement read beyond the topic stream, at
    /// their s1 versions, in the normalized order: each marked claim's
    /// stream and, when marked, the decision stream. Invariants live on the
    /// topic stream, which is already declared.
    fn declared(
        &self,
        targets: &[ClientContextTarget],
    ) -> Result<Vec<ExpectedStreamVersion>, WorkbenchError> {
        let mut expected = Vec::with_capacity(targets.len());
        for target in targets {
            match *target {
                ClientContextTarget::Claim { id, .. } => expected.push(ExpectedStreamVersion {
                    stream_id: id,
                    version: self
                        .claim(id)
                        .ok_or(WorkbenchError::Unavailable)?
                        .stream_version,
                }),
                ClientContextTarget::Invariant { .. } => {}
                ClientContextTarget::Decision { id, .. } => expected.push(ExpectedStreamVersion {
                    stream_id: id,
                    version: self.decision_stream_version,
                }),
            }
        }
        Ok(expected)
    }

    /// The topic version the caused advance of `cause` moved the topic to.
    fn advanced_to(&self, cause: &ChangeCause) -> Option<u64> {
        self.advances
            .iter()
            .find(|(advanced, _)| *advanced == cause)
            .map(|(_, topic_version)| *topic_version)
    }

    /// Whether the statement `statement_id` is related to the context, from
    /// this one snapshot: some client statement advance on the topic stream
    /// names it as its target (a marked recording, an earlier advancing
    /// correction, an advancing later statement), and the claims of this
    /// topic whose current citations name it, in claim record order, each
    /// with its claim stream version.
    fn revision_facts(&self, statement_id: Uuid) -> client_relay::ClientRevisionFacts {
        let target = ideapot_domain::cause::ChangeTarget::ClientStatement { id: statement_id };
        client_relay::ClientRevisionFacts {
            advanced: self
                .advances
                .iter()
                .any(|(cause, _)| cause.target == target),
            citing_claims: self
                .claims
                .iter()
                .filter(|claim| {
                    claim
                        .interprets
                        .iter()
                        .any(|citation| citation.statement_id == statement_id)
                })
                .map(|claim| (claim.id, claim.stream_version))
                .collect(),
        }
    }

    /// The marked targets with the text of the version each was marked at
    /// (a claim's body, that invariant version's statement, that decision
    /// wording), as excerpts. A target the snapshot does not hold is a
    /// storage fault.
    async fn targets_wire(
        &self,
        content: &dyn ContentStorePort,
        targets: &[ClientContextTarget],
    ) -> Result<Vec<ClientContextTargetWire>, WorkbenchError> {
        let mut wires = Vec::with_capacity(targets.len());
        for target in targets {
            let (kind, version, reference) = match *target {
                ClientContextTarget::Claim { id, version } => (
                    ClientContextTargetKindWire::Claim,
                    version,
                    self.claim(id).map(|claim| claim.body),
                ),
                ClientContextTarget::Invariant { id, version } => (
                    ClientContextTargetKindWire::Invariant,
                    version,
                    self.invariant(id)
                        .and_then(|invariant| invariant.statement(version)),
                ),
                ClientContextTarget::Decision { id, version } => (
                    ClientContextTargetKindWire::Decision,
                    version,
                    if id == decision_stream_id(self.topic_id) {
                        self.wording(version)
                    } else {
                        None
                    },
                ),
            };
            let reference = reference.ok_or(WorkbenchError::Unavailable)?;
            wires.push(ClientContextTargetWire {
                kind,
                version,
                text: excerpt(&body(content, reference).await?),
            });
        }
        Ok(wires)
    }

    /// What a statement may mark now, the same for every current member:
    /// each claim's body and state, each invariant's current statement and
    /// version, the decision's current wording and wording version.
    async fn candidates_wire(
        &self,
        content: &dyn ContentStorePort,
    ) -> Result<ClientContextCandidatesWire, WorkbenchError> {
        let mut claims = Vec::with_capacity(self.claims.len());
        for claim in &self.claims {
            claims.push(ClientClaimCandidateWire {
                claim_id: claim.id,
                version: claim.version,
                text: excerpt(&body(content, claim.body).await?),
                state: state_label(claim.state).into(),
            });
        }
        let mut invariants = Vec::with_capacity(self.invariants.len());
        for invariant in &self.invariants {
            let statement = invariant
                .statement(invariant.version)
                .ok_or(WorkbenchError::Unavailable)?;
            invariants.push(ClientInvariantCandidateWire {
                invariant_id: invariant.id,
                version: invariant.version,
                text: excerpt(&body(content, statement).await?),
            });
        }
        let decision = match self.wordings.last() {
            Some(&(wording_version, wording)) => Some(ClientDecisionCandidateWire {
                wording_version,
                text: excerpt(&body(content, wording).await?),
            }),
            None => None,
        };
        Ok(ClientContextCandidatesWire {
            claims,
            invariants,
            decision,
        })
    }
}

/// The marked targets of a statement as S-11 and S-09 show them, judged on
/// `snapshot` (the statement's own), each with the text of the version it was
/// marked at, in the statement's normalized order.
pub(crate) async fn context_targets_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    targets: &[ClientContextTarget],
) -> Result<Vec<ClientContextTargetWire>, WorkbenchError> {
    ContextRecords::of(snapshot)
        .targets_wire(content, targets)
        .await
}

/// Keeps a question for the client on the topic's relay stream.
///
/// Order: person check, input validation (no port call), command guard, one
/// snapshot, membership (`not found` otherwise), and only then an idempotent
/// replay; one clock read, the body reference, the event id. The batch
/// declares the topic and relay streams and no topic-wide guard; the topic
/// version is unchanged.
pub async fn pose_client_question(
    ports: &TopicCommandPorts<'_>,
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
    ports: &TopicCommandPorts<'_>,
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
        recorded_at,
        stored: StoredReceipt {
            question: posed.question,
            statement: None,
            context_topic_version: None,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionPosed(posed)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records the client's answer to a question on the topic's relay stream.
///
/// Order: person check, input validation including the marks' count,
/// duplicates and version 0 (no port call), command guard, one snapshot,
/// membership (`not found` otherwise), the relay state and the markable
/// records folded from that snapshot, and only then an idempotent replay;
/// one clock read (the header time and the recording time the said date is
/// judged against), the statement id, the quote and speaker references, the
/// event id; then the question exists, the date is not after the recording,
/// and every mark is one of this topic's claims, invariants or decision at
/// its current version. The batch declares the topic and relay streams and no
/// topic-wide guard; an unmarked answer changes no topic version. A marked
/// answer also writes its context reaction in the same batch.
pub async fn record_client_answer(
    ports: &TopicCommandPorts<'_>,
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
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientAnswerRequest,
) -> Result<(ClientRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(DATE_FORMAT.into()));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD, topic_id, request.command_id);
    let digest = record_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    // Membership is the permission (D4); questions, claims, invariants and
    // the decision are never removed, so judging them after the replay gives
    // the same result.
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
        &context,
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
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let reaction = context_reaction(
        ports,
        &snapshot,
        &records,
        &recorded,
        event_id,
        principal_id,
    )?;
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredReceipt {
        question: request.question,
        statement: Some(recorded.statement),
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let judged = Judged {
        recorded_at,
        stored,
        events,
        expected_versions,
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records an unprompted client opinion, sharing answer validation and the
/// same-batch context reaction while retaining its own digest and receipt.
pub async fn record_client_opinion(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientOpinionRequest,
) -> Result<ClientOpinionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_OPINION,
        request.topic_id,
        opinion_inner(ports, principal, request),
    )
    .await
}

fn opinion_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientOpinionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredOpinionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientOpinionReceipt {
        statement: stored.statement,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn opinion_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientOpinionRequest,
) -> Result<(ClientOpinionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(DATE_FORMAT.into()));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_OPINION, topic_id, request.command_id);
    let digest = opinion_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            opinion_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_opinion(
        facts,
        &state,
        &context,
        RecordClientOpinion {
            topic_id,
            statement_id,
            recorder: principal_id,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let reaction = context_reaction(
        ports,
        &snapshot,
        &records,
        &recorded,
        event_id,
        principal_id,
    )?;
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredOpinionReceipt {
        statement: recorded.statement,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
    )
    .await?;
    Ok((
        opinion_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// The same-batch reaction of a statement that changes the context.
struct ContextReaction {
    /// The streams the command read to judge the reaction (marked claim
    /// streams, the decision stream when marked, claims citing a revised
    /// statement), then every stream the reconsideration reaction declares.
    expected: Vec<ExpectedStreamVersion>,
    /// The caused topic context advance, then every reconsideration event.
    events: Vec<Pending>,
    /// The topic version the advance moves the topic to.
    topic_version: u64,
}

/// The reacting facts of a marked statement, all caused by the statement
/// event `statement_event_id`: the topic context advances with the
/// `ClientStatementRecorded` cause (topic +1), and the reconsideration
/// reaction adds every stream it declares and every event it returns
/// (opening and execution freeze) unchanged. `None` for an unmarked
/// statement, which writes nothing beyond the relay stream. Judged on the
/// command's one snapshot; the marked claim streams and the decision stream
/// are declared at that snapshot's versions so the marked versions are still
/// current at commit.
fn context_reaction(
    ports: &TopicCommandPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    recorded: &ClientStatementRecorded,
    statement_event_id: Uuid,
    principal_id: Uuid,
) -> Result<Option<ContextReaction>, WorkbenchError> {
    let Some(cause) = context_cause(statement_event_id, recorded) else {
        return Ok(None);
    };
    let declared = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
    caused_reaction(
        ports,
        snapshot,
        cause,
        statement_event_id,
        declared,
        principal_id,
    )
    .map(Some)
}

/// The topic context advance with `cause`, caused by the relay event
/// `source_event_id` (topic +1, no material), and the reconsideration
/// reaction's every declared stream and event unchanged, judged on the
/// command's one snapshot. `declared` are the streams the command judged
/// beyond the topic and relay streams, declared before the reaction's.
fn caused_reaction(
    ports: &TopicCommandPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    cause: ChangeCause,
    source_event_id: Uuid,
    declared: Vec<ExpectedStreamVersion>,
    principal_id: Uuid,
) -> Result<ContextReaction, WorkbenchError> {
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
    Ok(ContextReaction {
        expected,
        events,
        topic_version,
    })
}

/// `declared` followed by each claim stream citing the revised statement at
/// its s1 version, in claim record order, a stream already declared once.
fn with_citing_claims(
    mut declared: Vec<ExpectedStreamVersion>,
    revision: &client_relay::ClientRevisionFacts,
) -> Vec<ExpectedStreamVersion> {
    for &(claim_id, version) in &revision.citing_claims {
        if declared
            .iter()
            .all(|expected| expected.stream_id != claim_id)
        {
            declared.push(ExpectedStreamVersion {
                stream_id: claim_id,
                version,
            });
        }
    }
    declared
}

/// Corrects a transcription error in a client statement: a new wording
/// version of the same statement, with the reason, by the member who
/// recorded it.
///
/// Order: person check, input validation (the words, the speaker, the
/// reason, the date, statement and version 0; no port call), command guard,
/// one snapshot, membership (`not found` otherwise), the relay state, the
/// statement exists in this topic and the principal recorded it (the
/// permission, a fact that never changes), and only then an idempotent
/// replay, so a retry of a correction that succeeded is never refused by the
/// version it wrote itself; one clock read, the quote, speaker and reason
/// references, the event id; then the date, the wording version seen and the
/// references. A statement related to the context (one the topic advanced
/// for, or one a current interpretation cites) also advances the topic
/// context with the correction as the cause and adds the reconsideration
/// reaction, all in the same batch judged on the same snapshot; the citing
/// claims' streams are declared. An unrelated correction declares the topic
/// and relay streams only and writes the relay stream only.
pub async fn correct_client_statement(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectClientStatementRequest,
) -> Result<ClientCorrectionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        CORRECT,
        request.topic_id,
        correct_inner(ports, principal, request),
    )
    .await
}

fn correction_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientCorrectionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredCorrectionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientCorrectionReceipt {
        statement: stored.statement,
        version: stored.version,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn correct_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: CorrectClientStatementRequest,
) -> Result<(ClientCorrectionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    let reason = block(&request.reason, REASON_MAX, REASON_MESSAGES)?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(DATE_FORMAT.into()));
    }
    if request.statement == 0 || request.version == 0 {
        return Err(relay_error(ClientRelayError::NoSuchStatement));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, CORRECT, topic_id, request.command_id);
    let digest = correct_digest(&request, quote, speaker, reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Only the recorder corrects, and who recorded a statement never
    // changes, so the permission is judged before the replay; a removed
    // recorder already got `not found` above.
    let statement_id = client_relay::authorize_correction(
        facts,
        &state,
        topic_id,
        request.statement,
        principal_id,
    )
    .map_err(relay_error)?
    .recorded
    .statement_id;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            correction_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(3);
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let corrected = client_relay::decide_correct(
        facts,
        &state,
        client_relay::CorrectClientStatement {
            topic_id,
            statement: request.statement,
            version: request.version,
            corrected_by: principal_id,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            reason,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let revision = ContextRecords::of(&snapshot).revision_facts(statement_id);
    let reaction = if client_relay::revision_advances(&revision) {
        Some(caused_reaction(
            ports,
            &snapshot,
            client_relay::revision_cause(event_id, statement_id),
            event_id,
            with_citing_claims(Vec::new(), &revision),
            principal_id,
        )?)
    } else {
        None
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredCorrectionReceipt {
        statement: corrected.statement,
        version: corrected.version,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(corrected)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
    )
    .await?;
    Ok((
        correction_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records what the client said later, differing from an earlier statement:
/// a new statement of the earlier one's kind that supersedes it. Any current
/// member may (D4).
///
/// Order: person check, input validation (the words, the speaker, the date,
/// number 0, the marks' count, duplicates and version 0; no port call),
/// command guard, one snapshot, membership (`not found` otherwise; the
/// permission), the relay state and the markable records folded from that
/// snapshot, and only then an idempotent replay, so a retry of a later
/// statement that succeeded is never refused as already superseded; one
/// clock read, the statement id, the quote and speaker references, the event
/// id; then the superseded statement exists and is not superseded yet, the
/// date, the marks and the references. The batch advances the topic context
/// with the new statement as the cause when the new statement is marked or
/// the superseded one is related to the context, declaring the marked
/// streams and the claims citing the superseded statement.
pub async fn supersede_client_statement(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: SupersedeClientStatementRequest,
) -> Result<ClientSupersessionReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        SUPERSEDE,
        request.topic_id,
        supersede_inner(ports, principal, request),
    )
    .await
}

fn supersession_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientSupersessionReceipt, WorkbenchError> {
    let (stored, cursor): (StoredSupersessionReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientSupersessionReceipt {
        statement: stored.statement,
        supersedes: stored.supersedes,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn supersede_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: SupersedeClientStatementRequest,
) -> Result<(ClientSupersessionReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(DATE_FORMAT.into()));
    }
    if request.supersedes == 0 {
        return Err(relay_error(ClientRelayError::NoSuchStatement));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, SUPERSEDE, topic_id, request.command_id);
    let digest = supersede_digest(&request, quote, speaker);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    // Membership is the permission (D4); whether the statement is already
    // superseded is judged after the replay.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            supersession_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(2);
    let statement_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_supersede(
        facts,
        &state,
        &context,
        client_relay::SupersedeClientStatement {
            topic_id,
            statement_id,
            recorder: principal_id,
            supersedes: request.supersedes,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            recorded_at_micros: recorded_at,
            changes: request.changes,
        },
    )
    .map_err(relay_error)?;
    let superseded_id = state
        .statement(request.supersedes)
        .ok_or(WorkbenchError::Unavailable)?
        .recorded
        .statement_id;
    let revision = records.revision_facts(superseded_id);
    // The new statement is the cause's target either way, so its own marks
    // and the superseded statement's relation give one carrier.
    let reaction = if recorded.changes.is_some() || client_relay::revision_advances(&revision) {
        let marked = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
        Some(caused_reaction(
            ports,
            &snapshot,
            client_relay::revision_cause(event_id, recorded.statement_id),
            event_id,
            with_citing_claims(marked, &revision),
            principal_id,
        )?)
    } else {
        None
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    let mut stored = StoredSupersessionReceipt {
        statement: recorded.statement,
        supersedes: request.supersedes,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
    )
    .await?;
    Ok((
        supersession_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records that the recording member relayed a kept question to the client,
/// how and on which day. Any current member may (D4), for any question, more
/// than once, and after an answer too; nothing is sent to the client.
///
/// Order: person check, input validation (the date is a UTC midnight; no
/// port call), command guard, one snapshot, membership (`not found`
/// otherwise; the permission), the relay state, and only then an idempotent
/// replay; one clock read (the header time and the recording time the date
/// is judged against), the event id; then the question exists and the date
/// is not after the recording. The batch declares the topic and relay
/// streams, no topic-wide guard, writes one event on the relay stream and no
/// body; no topic version changes.
pub async fn record_client_question_relayed(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientQuestionRelayedRequest,
) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_RELAY,
        request.topic_id,
        relay_inner(ports, principal, request),
    )
    .await
}

fn relay_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
    let (stored, cursor): (StoredRelayReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientQuestionRelayedReceipt {
        question: stored.question,
        relay: stored.relay,
        cursor,
    })
}

async fn relay_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientQuestionRelayedRequest,
) -> Result<(ClientQuestionRelayedReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    if request.relayed_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(RELAY_DATE_FORMAT.into()));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_RELAY, topic_id, request.command_id);
    let digest = relay_digest(&request);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Membership is the permission (D4); questions and relays are never
    // removed, so judging them after the replay gives the same result.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            relay_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let event_id = ports.ids.next_event_id();
    let relayed = client_relay::decide_record_relay(
        facts,
        &state,
        RecordClientQuestionRelayed {
            topic_id,
            relayer: principal_id,
            question: request.question,
            channel: request.channel,
            relayed_on_micros: request.relayed_on_micros,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        recorded_at,
        stored: StoredRelayReceipt {
            question: relayed.question,
            relay: relayed.relay,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientQuestionRelayed(relayed)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes: Vec::new(),
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        relay_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records that the client did not respond to the latest relay of an
/// unanswered question, with the day the recorder checked and why. Any
/// current member may (D4). A no response is not an answer, an agreement or
/// an acceptance, and a later client answer can still be recorded.
///
/// Order: person check, input validation (the reason with raw control
/// characters refused before trimming, the date is a UTC midnight, relay 0;
/// no port call), command guard, one snapshot, membership (`not found`
/// otherwise; the permission), the relay state, and only then an idempotent
/// replay, so a retry of a no response that succeeded is never refused by
/// the record it wrote itself; one clock read, the reason reference, the
/// event id; then the question exists, the date, no answer yet, the relay is
/// the question's latest (`Conflict` for a stale one) without a no response
/// yet, and the date is not before that relay's. The batch declares the
/// topic and relay streams, no topic-wide guard, writes one event on the
/// relay stream and the trimmed reason; no topic version changes.
pub async fn record_client_no_response(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientNoResponseRequest,
) -> Result<ClientNoResponseReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_NO_RESPONSE,
        request.topic_id,
        no_response_inner(ports, principal, request),
    )
    .await
}

fn no_response_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientNoResponseReceipt, WorkbenchError> {
    let (stored, cursor): (StoredNoResponseReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientNoResponseReceipt {
        question: stored.question,
        no_response: stored.no_response,
        cursor,
    })
}

async fn no_response_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientNoResponseRequest,
) -> Result<(ClientNoResponseReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let reason = block(&request.reason, REASON_MAX, NO_RESPONSE_REASON_MESSAGES)?;
    if request.checked_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(CHECKED_DATE_FORMAT.into()));
    }
    if request.relay == 0 {
        return Err(relay_error(ClientRelayError::NoSuchRelay));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        RECORD_NO_RESPONSE,
        topic_id,
        request.command_id,
    );
    let digest = no_response_digest(&request, reason);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    // Membership is the permission (D4); whether the question is answered
    // or the relay is still the latest is judged after the replay.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            no_response_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(1);
    let reason = new_content(ports.ids, reason, &mut content_writes);
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_no_response(
        facts,
        &state,
        RecordClientNoResponse {
            topic_id,
            recorder: principal_id,
            question: request.question,
            relay: request.relay,
            checked_on_micros: request.checked_on_micros,
            reason,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    let judged = Judged {
        recorded_at,
        stored: StoredNoResponseReceipt {
            question: recorded.question,
            no_response: recorded.no_response,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ClientNoResponseRecorded(recorded)),
        }],
        expected_versions: vec![topic_expected(facts), relay_expected(topic_id, &state)],
        content_writes,
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        no_response_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records that the recording member relayed the current official result to
/// the client, as previewed, how and on which day. Any current member may
/// (D4); the same official version may be relayed more than once; nothing is
/// sent to the client and nothing but the relay stream is written.
///
/// Order: person check, input validation (the date is a UTC midnight, a
/// previewed official version and reconsideration number are not 0; no port
/// call), command guard, one snapshot, membership (`not found` otherwise; the
/// permission), the relay state and the current official version folded from
/// that snapshot, and only then an idempotent replay, so a retry of a relay
/// that succeeded gets its receipt even after the official version moved on;
/// one clock read (the header time and the recording time the date is
/// judged against), the event id; then official content exists, the preview
/// is still the current official version and standing (`Conflict`
/// otherwise), and the date lies between the officialization day and the
/// recording. The batch declares the topic, relay and official streams at
/// their judged versions, no topic-wide guard, writes one event on the relay
/// stream and no body.
pub async fn record_result_review_relay(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordResultReviewRelayRequest,
) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_RESULT_RELAY,
        request.topic_id,
        result_relay_inner(ports, principal, request),
    )
    .await
}

fn result_relay_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
    let (stored, cursor): (StoredResultRelayReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ResultReviewRelayReceipt {
        result_relay: stored.result_relay,
        official_version: stored.official_version,
        cursor,
    })
}

async fn result_relay_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordResultReviewRelayRequest,
) -> Result<(ResultReviewRelayReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    if request.relayed_on_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(RESULT_DATE_FORMAT.into()));
    }
    let unpreviewed_reconsideration = matches!(
        request.standing,
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration: 0,
            ..
        }
    );
    if request.official_version == 0 || unpreviewed_reconsideration {
        return Err(WorkbenchError::Invalid(PREVIEW_FIRST.into()));
    }
    let topic_id = request.topic_id;
    let key = topic_command_key(
        principal_id,
        RECORD_RESULT_RELAY,
        topic_id,
        request.command_id,
    );
    let digest = result_relay_digest(&request);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let current = current_official(&snapshot)?;
    let official = current.as_ref().map(current_official_facts).transpose()?;
    // Membership is the permission (D4); the current official version is
    // judged after the replay, so a relay that committed keeps its receipt
    // whatever was officialized or reconsidered since.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            result_relay_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let event_id = ports.ids.next_event_id();
    let relayed = client_relay::decide_record_result_relay(
        facts,
        &state,
        official.as_ref(),
        RecordResultReviewRelay {
            topic_id,
            relayer: principal_id,
            official_version: request.official_version,
            standing: request.standing,
            channel: request.channel,
            relayed_on_micros: request.relayed_on_micros,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    // The decision refuses a topic without official content, so the official
    // stream read here always exists.
    let official_stream_version = current
        .map(|current| current.official_stream_version)
        .ok_or(WorkbenchError::Unavailable)?;
    let judged = Judged {
        recorded_at,
        stored: StoredResultRelayReceipt {
            result_relay: relayed.result_relay,
            official_version: relayed.official_version,
        },
        events: vec![Pending {
            event_id,
            stream_id: client_relay_stream_id(topic_id),
            causation_id: key.key,
            event: DomainEvent::ClientRelay(ClientRelayEvent::ResultReviewRelayed(relayed)),
        }],
        // The official stream at `OfficialState.version`: the official
        // record, its reconsideration standing and its officialization day.
        expected_versions: vec![
            topic_expected(facts),
            relay_expected(topic_id, &state),
            ExpectedStreamVersion {
                stream_id: official_stream_id(topic_id),
                version: official_stream_version,
            },
        ],
        content_writes: Vec::new(),
    };
    let committed = commit_judged(ports, principal, key, digest, judged).await?;
    Ok((
        result_relay_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Records the client's explicit review response to one result relay. Any
/// current member may (D4), also for a relay of a past official version;
/// only the recorder of the replaced response may correct it.
///
/// Order: person check, input validation (raw control characters in the
/// words, the speaker, the conditions and a correction's reason refused
/// before trimming; the conditions only and always for an acceptance with
/// conditions; the date is a UTC midnight; relay, replaced response and
/// evidence version 0; marks only for a non-acceptance or change request,
/// their count, duplicates and version 0; no port call), command guard, one
/// snapshot, membership (`not found` otherwise; the permission to record),
/// the relay state, the markable records and the citable materials folded
/// from that snapshot, and only then an idempotent replay; one clock read,
/// the review id, the words, speaker, conditions and reason references, the
/// event id; then `decide_record_review` (the relay, the replacement chain,
/// the correction's recorder, the dates, the marks, the evidence). The batch
/// declares the topic and relay streams and the cited material's stream at
/// their judged versions, never the official stream, no topic-wide guard,
/// and writes one event on the relay stream; a marked response also writes
/// its context reaction in the same batch, like a marked statement.
pub async fn record_client_review(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientReviewRequest,
) -> Result<ClientReviewReceipt, WorkbenchError> {
    super::observe::command(
        SERVICE,
        RECORD_REVIEW,
        request.topic_id,
        review_inner(ports, principal, request),
    )
    .await
}

fn review_receipt(
    bytes: &[u8],
    cursor_tokens: Vec<String>,
) -> Result<ClientReviewReceipt, WorkbenchError> {
    let (stored, cursor): (StoredReviewReceipt, _) = stored_receipt(bytes, cursor_tokens)?;
    Ok(ClientReviewReceipt {
        review: stored.review,
        result_relay: stored.result_relay,
        official_version: stored.official_version,
        context_topic_version: stored.context_topic_version,
        cursor,
    })
}

async fn review_inner(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    request: RecordClientReviewRequest,
) -> Result<(ClientReviewReceipt, bool), WorkbenchError> {
    let principal_id = person(principal, NOT_HUMAN)?;
    let quote = block(&request.quote, QUOTE_MAX, QUOTE_MESSAGES)?;
    let speaker = line(&request.speaker, SPEAKER_MAX, SPEAKER_MESSAGES)?;
    let outcome = checked_outcome(request.outcome, request.conditions.as_deref())?;
    let replaces = checked_replaces(request.replaces.as_ref())?;
    if request.source_time_micros.rem_euclid(UTC_DAY_MICROS) != 0 {
        return Err(WorkbenchError::Invalid(REVIEW_DATE_FORMAT.into()));
    }
    if request.result_relay == 0 {
        return Err(relay_error(ClientRelayError::NoSuchResultRelay));
    }
    if request
        .replaces
        .as_ref()
        .is_some_and(|replaces| replaces.review() == 0)
    {
        return Err(relay_error(ClientRelayError::NoSuchReview));
    }
    if request
        .evidence
        .as_ref()
        .is_some_and(|evidence| evidence.version == 0)
    {
        return Err(relay_error(ClientRelayError::NoSuchEvidence));
    }
    if !request.changes.is_empty() && outcome.is_acceptance() {
        return Err(relay_error(ClientRelayError::ContextMarksNotAllowed));
    }
    check_context_marks(&request.changes).map_err(relay_error)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, RECORD_REVIEW, topic_id, request.command_id);
    let digest = review_digest(&request, outcome, quote, speaker, replaces);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    let facts = &snapshot.access.facts;
    let state = fold_client_relay(&snapshot)?;
    let records = ContextRecords::of(&snapshot);
    let context = records.facts();
    let fold = Fold::from_snapshot(&snapshot);
    let evidence = review_evidence_facts(&fold, topic_id);
    // Membership is the permission to record (D4). The correction's
    // permission (the replaced response's recorder) is judged after the
    // replay: the key holds the principal and a recorder never changes, so a
    // stored receipt replays only a correction its recorder committed.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            review_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let recorded_at = ports.clock.now_micros();
    let mut content_writes = Vec::with_capacity(4);
    let review_id = ports.ids.next_uuid();
    let quote = new_content(ports.ids, quote, &mut content_writes);
    let speaker = new_content(ports.ids, speaker, &mut content_writes);
    let outcome = match outcome {
        CheckedOutcome::Accepted => ClientReviewOutcome::Accepted,
        CheckedOutcome::ConditionallyAccepted(conditions) => {
            ClientReviewOutcome::ConditionallyAccepted {
                conditions: new_content(ports.ids, conditions, &mut content_writes),
            }
        }
        CheckedOutcome::NotAccepted => ClientReviewOutcome::NotAccepted,
        CheckedOutcome::ChangeRequested => ClientReviewOutcome::ChangeRequested,
    };
    let replaces = match replaces {
        None => None,
        Some(CheckedReplaces::LaterResponse(review)) => {
            Some(ClientReviewReplaces::LaterResponse { review })
        }
        Some(CheckedReplaces::Correction(review, reason)) => {
            Some(ClientReviewReplaces::Correction {
                review,
                reason: new_content(ports.ids, reason, &mut content_writes),
            })
        }
    };
    let event_id = ports.ids.next_event_id();
    let recorded = client_relay::decide_record_review(
        facts,
        &state,
        &context,
        &evidence,
        RecordClientReview {
            topic_id,
            review_id,
            recorder: principal_id,
            result_relay: request.result_relay,
            outcome,
            quote,
            speaker,
            channel: request.channel,
            source_time_micros: request.source_time_micros,
            evidence: request.evidence,
            replaces,
            changes: request.changes,
            recorded_at_micros: recorded_at,
        },
    )
    .map_err(relay_error)?;
    // The cited material's stream at its judged version: its current
    // version, withdrawal and access.
    let evidence_expected = match &recorded.evidence {
        Some(cited) => Some(ExpectedStreamVersion {
            stream_id: cited.material_id,
            version: fold
                .versions
                .get(&cited.material_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?,
        }),
        None => None,
    };
    let reaction = match review_context_cause(event_id, &recorded) {
        Some(cause) => {
            let declared = records.declared(recorded.changes.as_deref().unwrap_or_default())?;
            Some(caused_reaction(
                ports,
                &snapshot,
                cause,
                event_id,
                declared,
                principal_id,
            )?)
        }
        None => None,
    };
    let mut expected_versions = vec![topic_expected(facts), relay_expected(topic_id, &state)];
    expected_versions.extend(evidence_expected);
    let mut stored = StoredReviewReceipt {
        review: recorded.review,
        result_relay: recorded.result_relay,
        official_version: recorded.official_version,
        context_topic_version: None,
    };
    let mut events = vec![Pending {
        event_id,
        stream_id: client_relay_stream_id(topic_id),
        causation_id: key.key,
        event: DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(recorded)),
    }];
    if let Some(reaction) = reaction {
        expected_versions.extend(reaction.expected);
        events.extend(reaction.events);
        stored.context_topic_version = Some(reaction.topic_version);
    }
    let committed = commit_judged(
        ports,
        principal,
        key,
        digest,
        Judged {
            recorded_at,
            stored,
            events,
            expected_versions,
            content_writes,
        },
    )
    .await?;
    Ok((
        review_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// The S-11 read: every question of the topic newest first, each with its
/// answers in statement order, its relays and no responses in number order
/// and its status from the relay records alone, what an answer may mark, the
/// current official version a result relay would relay and every result
/// relay newest first, the same for every current member.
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
    /// topic alike), folded; each body reference read once per request;
    /// names are current handles or `a former member`; a marked statement
    /// shows the topic version its caused advance moved the topic to and its
    /// targets at the marked versions; and a final light access recheck at
    /// the snapshot's topic version. A question's status comes from its
    /// answers, relays and no responses only; the clock is read once, for
    /// `read_at_micros` alone, so no status, field or order depends on time.
    /// The current official version (the 5.1 definition, with its standing)
    /// and each result relay with the body of the official record it names
    /// come from the same snapshot; a relay whose official record is missing
    /// or differs in its versions is a storage fault. No execution fact is
    /// read. Each result relay carries its client review responses with
    /// their evidence's current state, and the client review status of the
    /// current official version comes from the relay records alone. Carries
    /// no member, account, event, statement, review or content id; the only
    /// ids are the candidates' claim and invariant ids and the evidence
    /// candidates' material ids (topic-members materials only) every member
    /// already reads on S-02.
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
        let records = ContextRecords::of(&snapshot);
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
        let cache = CachedContent::new(self.content.as_ref());
        let content: &dyn ContentStorePort = &cache;
        let mut questions = Vec::with_capacity(state.questions.len());
        for record in state.questions.iter().rev() {
            let posed = &record.posed;
            let mut answers = Vec::new();
            for statement in state.answers_to(posed.question) {
                answers.push(
                    statement_wire(
                        content,
                        &snapshot,
                        &records,
                        statement,
                        at(statement.event_id)?,
                        &recorded_at,
                    )
                    .await?,
                );
            }
            let mut relays = Vec::new();
            for relay in state.relays_of(posed.question) {
                let relayed = &relay.relayed;
                relays.push(ClientQuestionRelayWire {
                    relay: relayed.relay,
                    channel: channel_wire(relayed.channel),
                    relayed_on_micros: relayed.relayed_on_micros,
                    relayer: member_name(&snapshot, relayed.relayer),
                    topic_version: relayed.topic_version,
                    recorded_at_micros: at(relay.event_id)?,
                });
            }
            let mut no_responses = Vec::new();
            for no_response in state.no_responses_of(posed.question) {
                let recorded = &no_response.recorded;
                no_responses.push(ClientNoResponseWire {
                    no_response: recorded.no_response,
                    relay: recorded.relay,
                    checked_on_micros: recorded.checked_on_micros,
                    reason: body(content, &recorded.reason).await?,
                    recorder: member_name(&snapshot, recorded.recorder),
                    topic_version: recorded.topic_version,
                    recorded_at_micros: at(no_response.event_id)?,
                });
            }
            let status = state
                .question_status(posed.question)
                .map(status_wire)
                .ok_or(WorkbenchError::Unavailable)?;
            questions.push(ClientQuestionWire {
                question: posed.question,
                text: body(content, &posed.body).await?,
                author: member_name(&snapshot, posed.author),
                topic_version: posed.topic_version,
                posed_at_micros: at(record.event_id)?,
                status,
                answers,
                relays,
                no_responses,
            });
        }
        let mut opinions = Vec::new();
        for statement in state.statements.iter().rev().filter(|statement| {
            statement.recorded.kind == client_relay::ClientStatementKind::Opinion
        }) {
            let wire = statement_wire(
                content,
                &snapshot,
                &records,
                statement,
                at(statement.event_id)?,
                &recorded_at,
            )
            .await?;
            opinions.push(ClientOpinionWire {
                statement: wire.statement,
                quote: wire.quote,
                speaker: wire.speaker,
                channel: wire.channel,
                source_time_micros: wire.source_time_micros,
                recorder: wire.recorder,
                topic_version: wire.topic_version,
                recorded_at_micros: wire.recorded_at_micros,
                context_change: wire.context_change,
                interpretations: wire.interpretations,
                corrections: wire.corrections,
                superseded_by: wire.superseded_by,
                supersedes: wire.supersedes,
            });
        }
        let context_targets = records.candidates_wire(content).await?;
        let review = result_review_wire(content, &snapshot, &state, &records, &recorded_at).await?;
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ClientRelayWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                questions,
                opinions,
                context_targets,
                official: review.official,
                result_relays: review.result_relays,
                latest_client_review: review.latest_client_review,
                review_evidence_candidates: review.review_evidence_candidates,
            },
            snapshot.access.authorization_position,
        ))
    }

    /// The S-02 client relay summary, the same for every current member:
    /// how many questions are kept, how many the client has not confirmed
    /// (`client_unconfirmed`) and how many have a recorded no response (a
    /// subset), how many statements are not superseded (answers and
    /// opinions; a correction is the same statement), and, with official
    /// content, the client review lines of the current official version by
    /// the official view's own definition (`official_client_review`).
    ///
    /// Order: one snapshot, authorized (`not found` for a non-member or a
    /// missing topic alike); the relay state and the current official
    /// version folded from it; the counts, from the relay records alone (no
    /// body is read); one light access recheck at the snapshot's topic
    /// version; the clock read once, for `read_at_micros` alone, so no count
    /// or line depends on time, a deadline or whether anything was read.
    /// Carries no name, body or id.
    pub async fn summary_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ClientRelaySummaryWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let state = fold_client_relay(&snapshot)?;
        let official = match current_official(&snapshot)? {
            Some(current) => {
                let (latest_client_relay, latest_client_review) =
                    official_client_review(&state, &current)?;
                Some(ClientRelaySummaryOfficialWire {
                    official_version: current.record.official_version,
                    latest_client_relay,
                    latest_client_review,
                })
            }
            // A result relay is only ever recorded against an official
            // record, and official records are never removed.
            None if !state.result_relays.is_empty() => return Err(WorkbenchError::Unavailable),
            None => None,
        };
        let (mut questions, mut unconfirmed_questions, mut no_response_questions) = (0, 0, 0);
        for record in &state.questions {
            let status = state
                .question_status(record.posed.question)
                .ok_or(WorkbenchError::Unavailable)?;
            questions += 1;
            if status.client_unconfirmed() {
                unconfirmed_questions += 1;
            }
            if status == ClientQuestionStatus::NoResponseRecorded {
                no_response_questions += 1;
            }
        }
        let statements = state
            .statements
            .iter()
            .filter(|statement| statement.superseded_by.is_none())
            .count() as u64;
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ClientRelaySummaryWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                questions,
                unconfirmed_questions,
                no_response_questions,
                statements,
                official,
            },
            snapshot.access.authorization_position,
        ))
    }
}

/// The S-11 result review, from the read's one snapshot.
struct ResultReview {
    official: Option<ClientRelayOfficialWire>,
    result_relays: Vec<ResultRelayWire>,
    latest_client_review: Option<LatestClientReviewWire>,
    review_evidence_candidates: Vec<ClientReviewEvidenceCandidateWire>,
}

/// The S-11 result review: the current official version a relay would
/// relay, with its bodies and standing, and every result relay newest first
/// with the bodies of the official record it names, the standing it was
/// relayed with, its currency against the current official version and its
/// client review responses; with a result relay, also the client review
/// status of the current official version and the materials a response may
/// cite.
async fn result_review_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    state: &ClientRelayState,
    records: &ContextRecords<'_>,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<ResultReview, WorkbenchError> {
    let current = current_official(snapshot)?;
    let official = match &current {
        Some(current) => {
            let record = &current.record;
            Some(ClientRelayOfficialWire {
                official_version: record.official_version,
                wording_version: record.wording_version,
                topic_version: record.topic_version,
                wording: body(content, &record.wording).await?,
                conditions: optional_body(content, record.conditions.as_ref()).await?,
                uncertainty: optional_body(content, record.uncertainty.as_ref()).await?,
                agreement: agreement_wire(&current.agreement),
                officialized_at_micros: current.officialized_at_micros,
            })
        }
        None => None,
    };
    if state.result_relays.is_empty() {
        return Ok(ResultReview {
            official,
            result_relays: Vec::new(),
            latest_client_review: None,
            review_evidence_candidates: Vec::new(),
        });
    }
    // A result relay is only ever recorded against an official record, and
    // official records are never removed.
    let current = current.as_ref().ok_or(WorkbenchError::Unavailable)?;
    let (_, latest_client_review) = official_client_review(state, current)?;
    let current = current_official_facts(current)?;
    let fold = Fold::from_snapshot(snapshot);
    let mut result_relays = Vec::with_capacity(state.result_relays.len());
    for record in state.result_relays.iter().rev() {
        let relayed = &record.relayed;
        let source = official_record(snapshot, relayed.official_event_id)
            .filter(|source| {
                source.official_version == relayed.official_version
                    && source.wording_version == relayed.wording_version
                    && source.topic_version == relayed.official_topic_version
            })
            .ok_or(WorkbenchError::Unavailable)?;
        let mut reviews = Vec::new();
        for review in state.reviews_of(relayed.result_relay) {
            reviews.push(
                review_wire(
                    content,
                    ReviewSources {
                        snapshot,
                        records,
                        state,
                        fold: &fold,
                        recorded_at,
                    },
                    review,
                )
                .await?,
            );
        }
        result_relays.push(ResultRelayWire {
            result_relay: relayed.result_relay,
            official_version: relayed.official_version,
            wording_version: relayed.wording_version,
            official_topic_version: relayed.official_topic_version,
            agreement: standing_wire(relayed.standing),
            currency: currency_wire(result_relay_currency(relayed, &current)),
            wording: body(content, &source.wording).await?,
            conditions: optional_body(content, source.conditions.as_ref()).await?,
            uncertainty: optional_body(content, source.uncertainty.as_ref()).await?,
            channel: channel_wire(relayed.channel),
            relayed_on_micros: relayed.relayed_on_micros,
            relayer: member_name(snapshot, relayed.relayer),
            topic_version: relayed.topic_version,
            recorded_at_micros: recorded_at
                .get(&record.event_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?,
            reviews,
        });
    }
    let mut review_evidence_candidates = Vec::new();
    for (material_id, material) in citable_materials(&fold, snapshot.access.facts.topic_id) {
        review_evidence_candidates.push(ClientReviewEvidenceCandidateWire {
            material_id,
            version: material.version,
            title: body(content, &material.registration.title).await?,
        });
    }
    Ok(ResultReview {
        official,
        result_relays,
        latest_client_review,
        review_evidence_candidates,
    })
}

/// What a client review response's wire form is read from, all of the
/// read's one snapshot.
#[derive(Clone, Copy)]
struct ReviewSources<'r, 's> {
    snapshot: &'r WorkbenchSnapshot,
    records: &'r ContextRecords<'s>,
    state: &'r ClientRelayState,
    fold: &'r Fold,
    recorded_at: &'r BTreeMap<Uuid, i64>,
}

/// One client review response as S-11 shows it: its bodies, the recorder's
/// handle, its evidence with the material's current version and
/// availability, what it replaces and what replaced it, and for a marked
/// response the topic version its caused advance moved the topic to with
/// its targets at the marked versions.
async fn review_wire(
    content: &dyn ContentStorePort,
    sources: ReviewSources<'_, '_>,
    review: &ReviewRecord,
) -> Result<ClientReviewWire, WorkbenchError> {
    let recorded = &review.recorded;
    let conditions = match &recorded.outcome {
        ClientReviewOutcome::ConditionallyAccepted { conditions } => {
            Some(body(content, conditions).await?)
        }
        ClientReviewOutcome::Accepted
        | ClientReviewOutcome::NotAccepted
        | ClientReviewOutcome::ChangeRequested => None,
    };
    let evidence = match &recorded.evidence {
        Some(cited) => {
            let material = sources
                .fold
                .materials
                .get(&cited.material_id)
                .ok_or(WorkbenchError::Unavailable)?;
            Some(ClientReviewEvidenceWire {
                title: body(content, &material.registration.title).await?,
                version: cited.version,
                current_version: material.version,
                available: !material.unavailable(),
            })
        }
        None => None,
    };
    let replaces = match &recorded.replaces {
        Some(ClientReviewReplaces::LaterResponse { review }) => Some(ClientReviewReplacesWire {
            review: *review,
            kind: ClientReviewReplacementKindWire::LaterResponse,
            reason: None,
        }),
        Some(ClientReviewReplaces::Correction { review, reason }) => {
            Some(ClientReviewReplacesWire {
                review: *review,
                kind: ClientReviewReplacementKindWire::Correction,
                reason: Some(body(content, reason).await?),
            })
        }
        None => None,
    };
    let replaced_by = sources
        .state
        .replacement_of(recorded.review)
        .and_then(|later| {
            later
                .recorded
                .replaces
                .as_ref()
                .map(|replaces| ClientReviewReplacedByWire {
                    review: later.recorded.review,
                    kind: replacement_kind(replaces),
                })
        });
    let context_change = match (
        review_context_cause(review.event_id, recorded),
        recorded.changes.as_deref(),
    ) {
        (Some(cause), Some(targets)) => Some(ClientContextChangeWire {
            topic_version: sources
                .records
                .advanced_to(&cause)
                .ok_or(WorkbenchError::Unavailable)?,
            targets: sources.records.targets_wire(content, targets).await?,
        }),
        _ => None,
    };
    Ok(ClientReviewWire {
        review: recorded.review,
        outcome: outcome_wire(&recorded.outcome),
        conditions,
        quote: body(content, &recorded.quote).await?,
        speaker: body(content, &recorded.speaker).await?,
        channel: channel_wire(recorded.channel),
        source_time_micros: recorded.source_time_micros,
        recorder: member_name(sources.snapshot, recorded.recorder),
        topic_version: recorded.topic_version,
        recorded_at_micros: sources
            .recorded_at
            .get(&review.event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?,
        evidence,
        replaces,
        replaced_by,
        context_change,
    })
}

async fn statement_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    statement: &client_relay::StatementRecord,
    recorded_at_micros: i64,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<ClientAnswerWire, WorkbenchError> {
    let recorded = &statement.recorded;
    let context_change = match (
        context_cause(statement.event_id, recorded),
        recorded.changes.as_deref(),
    ) {
        (Some(cause), Some(targets)) => Some(ClientContextChangeWire {
            topic_version: records
                .advanced_to(&cause)
                .ok_or(WorkbenchError::Unavailable)?,
            targets: records.targets_wire(content, targets).await?,
        }),
        _ => None,
    };
    let mut interpretations = Vec::new();
    for claim in &records.claims {
        if let Some(citation) = claim
            .interprets
            .iter()
            .find(|citation| citation.statement_id == recorded.statement_id)
        {
            interpretations.push(ClientInterpretationWire {
                claim_id: claim.id,
                version: claim.version,
                text: body(content, claim.body).await?,
                state: state_label(claim.state).into(),
                author: member_name(snapshot, claim.contributor),
                cited_version: (citation.version != statement.version).then_some(citation.version),
            });
        }
    }
    Ok(ClientAnswerWire {
        statement: recorded.statement,
        quote: body(content, &statement.current.quote).await?,
        speaker: body(content, &statement.current.speaker).await?,
        channel: channel_wire(statement.current.channel),
        source_time_micros: statement.current.source_time_micros,
        recorder: member_name(snapshot, recorded.recorder),
        topic_version: recorded.topic_version,
        recorded_at_micros,
        context_change,
        interpretations,
        corrections: corrections_wire(content, snapshot, records, statement, recorded_at).await?,
        superseded_by: statement.superseded_by,
        supersedes: recorded.supersedes.map(|supersedes| {
            ideapot_wire::client_relay::ClientSupersedesWire {
                statement: supersedes,
                context_topic_version: records.advanced_to(&client_relay::revision_cause(
                    statement.event_id,
                    recorded.statement_id,
                )),
            }
        }),
    })
}

async fn wording_wire(
    content: &dyn ContentStorePort,
    version: u64,
    quote: &ContentRef,
    speaker: &ContentRef,
    channel: ClientChannel,
    source_time_micros: i64,
) -> Result<ideapot_wire::client_relay::ClientWordingWire, WorkbenchError> {
    Ok(ideapot_wire::client_relay::ClientWordingWire {
        version,
        quote: body(content, quote).await?,
        speaker: body(content, speaker).await?,
        channel: channel_wire(channel),
        source_time_micros,
    })
}

async fn corrections_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    records: &ContextRecords<'_>,
    statement: &client_relay::StatementRecord,
    recorded_at: &BTreeMap<Uuid, i64>,
) -> Result<Vec<ideapot_wire::client_relay::ClientCorrectionWire>, WorkbenchError> {
    let original = &statement.recorded;
    let mut previous = (
        &original.quote,
        &original.speaker,
        original.channel,
        original.source_time_micros,
    );
    let mut corrections = Vec::with_capacity(statement.corrections.len());
    for correction in &statement.corrections {
        let corrected = &correction.corrected;
        let corrected_at_micros = recorded_at
            .get(&correction.event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?;
        corrections.push(ideapot_wire::client_relay::ClientCorrectionWire {
            version: corrected.version,
            reason: body(content, &corrected.reason).await?,
            corrected_by: member_name(snapshot, corrected.corrected_by),
            corrected_at_micros,
            context_topic_version: records.advanced_to(&client_relay::revision_cause(
                correction.event_id,
                corrected.statement_id,
            )),
            previous: wording_wire(
                content,
                corrected.version - 1,
                previous.0,
                previous.1,
                previous.2,
                previous.3,
            )
            .await?,
        });
        previous = (
            &corrected.quote,
            &corrected.speaker,
            corrected.channel,
            corrected.source_time_micros,
        );
    }
    Ok(corrections)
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

async fn optional_body(
    content: &dyn ContentStorePort,
    reference: Option<&ContentRef>,
) -> Result<Option<String>, WorkbenchError> {
    match reference {
        Some(reference) => Ok(Some(body(content, reference).await?)),
        None => Ok(None),
    }
}
