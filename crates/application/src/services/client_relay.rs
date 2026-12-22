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
mod commands;
mod context;
mod digest;
mod read;

pub use commands::{
    correct_client_statement, pose_client_question, record_client_answer,
    record_client_no_response, record_client_opinion, record_client_question_relayed,
    record_client_review, record_result_review_relay, supersede_client_statement,
};
use context::{context_reaction, with_citing_claims, ContextRecords};
use digest::{
    correct_digest, no_response_digest, opinion_digest, pose_digest, record_digest, relay_digest,
    result_relay_digest, review_digest, supersede_digest,
};

use super::context_change::{caused_advance, ContextAdvance, Pending};
use super::context_reason::excerpt;
use super::impact::CachedContent;
use super::official::{agreement_wire, current_official, official_record, CurrentOfficial};
use super::reconsideration::OfficialAgreementState;
use super::topic_command::{
    length_prefixed, member_snapshot, person, raw_block, raw_line, topic_command_key,
    TopicCommandPorts,
};
use super::workbench::{state_label, Fold, MaterialRefs, WorkbenchError};
use super::{body, member_name, optional_body, recheck_topic_access};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort, ContentRef,
    ContentStorePort, ContentWrite, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, LedgerPosition, Principal, RecordedDomainEvent, TopicAccessFacts,
    TopicSnapshotGuard, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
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
    topic::TopicContextAdvanced,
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
            Ok(CheckedOutcome::ConditionallyAccepted(raw_block(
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
                raw_block(reason, REASON_MAX, CORRECTION_REASON_MESSAGES)?,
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
fn citable_materials<'a>(
    fold: &'a Fold,
    facts: &'a TopicAccessFacts,
) -> impl Iterator<Item = (Uuid, &'a MaterialRefs)> + 'a {
    fold.materials
        .iter()
        .filter(move |(_, material)| {
            ideapot_domain::access::material_common_visible(
                facts,
                &material.registration,
                material.excluded(),
            )
        })
        .map(|(id, material)| (*id, material))
}

fn review_evidence_facts(fold: &Fold, facts: &TopicAccessFacts) -> ReviewEvidenceFacts {
    ReviewEvidenceFacts {
        citable: citable_materials(fold, facts)
            .map(|(id, material)| (id, material.version))
            .collect(),
    }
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
    commit_guarded(ports, principal, key, digest, judged, None).await
}

/// `commit_judged` that also fences the claims citing `statement` committed
/// after `snapshot`: a correction or later statement judged on a snapshot
/// without a first citation must not commit over it. The citation side needs
/// no guard; it declares the relay stream, which the correction advances.
async fn commit_fenced<R: Serialize>(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    judged: Judged<R>,
    snapshot: &WorkbenchSnapshot,
    statement: Uuid,
) -> Result<crate::CommitReceipt, WorkbenchError> {
    let guard = TopicSnapshotGuard::statement_citations(
        snapshot.access.facts.topic_id,
        snapshot.access.authorization_position,
        std::collections::BTreeSet::from([statement]),
    );
    commit_guarded(ports, principal, key, digest, judged, Some(guard)).await
}

async fn commit_guarded<R: Serialize>(
    ports: &TopicCommandPorts<'_>,
    principal: &Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    judged: Judged<R>,
    topic_guard: Option<TopicSnapshotGuard>,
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
            topic_guard,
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
