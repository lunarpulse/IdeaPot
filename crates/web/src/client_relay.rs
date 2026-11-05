// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-11 client relay: the questions the team keeps for the client and the
//! client's answers, recorded by topic members, newest question first, each
//! followed by its answers in the order they were recorded, then the
//! client's opinions (what the client said on their own), newest first. A
//! team question, a client answer, a client opinion, a team interpretation
//! and a question without a recorded answer carry distinct fixed labels;
//! every current topic member sees the same records.
//!
//! A team interpretation is a claim recorded on S-02 that cites a client
//! statement; it is listed under the statement it cites, apart from the
//! client's words, and is only read here.
//!
//! A statement shows its current wording; a corrected statement keeps every
//! earlier wording visible with the reason and the corrector, and a statement
//! the client later superseded stays listed, linked both ways with the
//! statement that supersedes it.
//!
//! The question and opinion commands' retained requests belong to the
//! records component, which stays mounted inside the reflected read while
//! the forms come and go; each answer command's belongs to its question's
//! item, keyed by the question number (questions are never removed), and
//! each correction and later-statement command's to its statement's item,
//! keyed by the statement number (statements are never removed). A live
//! update, a reload or a lost form never drops a request whose outcome is
//! unknown, and only sending that exact request again confirms it, including
//! the records it marked as changed by the client's words.
use crate::command::{
    check, failure, use_retry, Command, Failure, Outcome, RecoveryWording, Retry, Wording,
};
use crate::impact::read_minimum;
use crate::workbench::{
    date_micros, field_error_id, utc, utc_date, Choice, FieldError, Fields, TextField,
};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::client_relay::*;
use ideapot_wire::ChangeKind;

/// `Topic` renames a removed member and changes the topic version line and
/// the invariant candidates; `ClientRelay` changes the records; `Claim` and
/// `Agreement` change the claim and decision candidates a recorder can mark.
const CLIENT_RELAY_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::ClientRelay,
    ChangeKind::Claim,
    ChangeKind::Agreement,
];

#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ClientRelayService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ClientRelayService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

/// A missing principal and an unparseable account id are the same "not found".
#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn result_wire(receipt: ideapot_application::ClientRelayReceipt) -> ClientRelayResultWire {
    ClientRelayResultWire {
        question: receipt.question,
        statement: receipt.statement,
        cursor: receipt.cursor,
        context_topic_version: receipt.context_topic_version,
    }
}

#[cfg(feature = "server")]
fn opinion_result_wire(
    receipt: ideapot_application::ClientOpinionReceipt,
) -> ClientOpinionResultWire {
    ClientOpinionResultWire {
        statement: receipt.statement,
        cursor: receipt.cursor,
        context_topic_version: receipt.context_topic_version,
    }
}

#[cfg(feature = "server")]
fn correction_result_wire(
    receipt: ideapot_application::ClientCorrectionReceipt,
) -> ClientCorrectionResultWire {
    ClientCorrectionResultWire {
        statement: receipt.statement,
        version: receipt.version,
        cursor: receipt.cursor,
        context_topic_version: receipt.context_topic_version,
    }
}

#[cfg(feature = "server")]
fn supersession_result_wire(
    receipt: ideapot_application::ClientSupersessionReceipt,
) -> ClientSupersessionResultWire {
    ClientSupersessionResultWire {
        statement: receipt.statement,
        supersedes: receipt.supersedes,
        cursor: receipt.cursor,
        context_topic_version: receipt.context_topic_version,
    }
}

#[cfg(feature = "server")]
fn client_channel(channel: ClientChannelWire) -> ideapot_application::ClientChannel {
    match channel {
        ClientChannelWire::Meeting => ideapot_application::ClientChannel::Meeting,
        ClientChannelWire::Call => ideapot_application::ClientChannel::Call,
        ClientChannelWire::Email => ideapot_application::ClientChannel::Email,
        ClientChannelWire::Message => ideapot_application::ClientChannel::Message,
        ClientChannelWire::Other => ideapot_application::ClientChannel::Other,
    }
}

/// A marked record at the version the recorder saw.
#[cfg(feature = "server")]
fn context_mark(mark: ClientContextMarkWire) -> ideapot_application::ClientContextMark {
    match mark {
        ClientContextMarkWire::Claim { claim_id, version } => {
            ideapot_application::ClientContextMark::Claim {
                id: claim_id,
                version,
            }
        }
        ClientContextMarkWire::Invariant {
            invariant_id,
            version,
        } => ideapot_application::ClientContextMark::Invariant {
            id: invariant_id,
            version,
        },
        ClientContextMarkWire::Decision { wording_version } => {
            ideapot_application::ClientContextMark::Decision {
                version: wording_version,
            }
        }
    }
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn pose_client_question(
    request: PoseClientQuestionWire,
) -> Result<ClientRelayResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::pose_client_question(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::PoseClientQuestionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            question: request.question,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_client_answer(
    request: RecordClientAnswerWire,
) -> Result<ClientRelayResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_client_answer(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordClientAnswerRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            question: request.question,
            quote: request.quote,
            speaker: request.speaker,
            channel: client_channel(request.channel),
            source_time_micros: request.source_time_micros,
            changes: request.changes.into_iter().map(context_mark).collect(),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_client_opinion(
    request: RecordClientOpinionWire,
) -> Result<ClientOpinionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_client_opinion(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordClientOpinionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            quote: request.quote,
            speaker: request.speaker,
            channel: client_channel(request.channel),
            source_time_micros: request.source_time_micros,
            changes: request.changes.into_iter().map(context_mark).collect(),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(opinion_result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn correct_client_statement(
    request: CorrectClientStatementWire,
) -> Result<ClientCorrectionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::correct_client_statement(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectClientStatementRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            statement: request.statement,
            version: request.version,
            quote: request.quote,
            speaker: request.speaker,
            channel: client_channel(request.channel),
            source_time_micros: request.source_time_micros,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(correction_result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn supersede_client_statement(
    request: SupersedeClientStatementWire,
) -> Result<ClientSupersessionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::supersede_client_statement(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::SupersedeClientStatementRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            supersedes: request.supersedes,
            quote: request.quote,
            speaker: request.speaker,
            channel: client_channel(request.channel),
            source_time_micros: request.source_time_micros,
            changes: request.changes.into_iter().map(context_mark).collect(),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(supersession_result_wire(receipt))
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_client_relay(topic_id: String) -> Result<ClientRelayWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_client_relay_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ClientRelayWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

// ── Wording ────────────────────────────────────────────────────────────────

const SCOPE: &str = "Questions the team keeps for the client and what the client said, recorded by topic members. The client has no account and does not see this screen. Every topic member sees the same records.";
const BOUNDARY: &str = "A client statement is what the client said, in their own words. It is not the team's interpretation and not the client's acceptance. Recording questions and answers does not change the topic, its agreement or its official content.";
const NO_QUESTIONS: &str = "No client questions in this topic yet.";
const TEAM_QUESTION: &str = "Team question (written by the team)";
const CLIENT_ANSWER: &str = "Client answer (client statement, verbatim)";
const NO_ANSWER: &str = "No client answer recorded";
const CLIENT_OPINION: &str = "Client opinion (client statement, verbatim)";
const NO_OPINIONS: &str = "No client opinions in this topic yet.";
/// The fixed label of a claim that cites a client statement, here and on S-02.
pub(crate) const TEAM_INTERPRETATION: &str =
    "Team interpretation (written by the team, not a client statement)";
const INTERPRETATIONS_HEADING: &str = "Team interpretations";
const NO_INTERPRETATION: &str = "No team interpretation recorded";
const OPEN_CLAIM: &str = "Open the claim (S-02)";

/// The fixed label of a client statement by its kind, here and in the S-09
/// client statement block.
pub(crate) fn statement_label(kind: ClientStatementKindWire) -> &'static str {
    match kind {
        ClientStatementKindWire::Answer => CLIENT_ANSWER,
        ClientStatementKindWire::Opinion => CLIENT_OPINION,
    }
}

const POSE_FORM: &str = "Add a question for the client";
const POSE_HELP: &str = "Write the question the team wants to confirm with the client. It is kept here with your handle and is visible to every topic member. Nothing is sent to the client.";
const POSE_SCOPE: &str = "client-question";
const QUESTION: &str = "Question for the client";

const ANSWER_HELP: &str = "Record only what the client said, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text.";
const QUOTE: &str = "Client's words (verbatim)";
const SPEAKER: &str = "Who said it (client side)";
const CHANNEL: &str = "Channel";
const SAID_ON: &str = "Said on (UTC date)";
const CHOOSE_CHANNEL: &str = "Choose the channel.";
const DATE_FORMAT: &str = "Enter the date the client said it as YYYY-MM-DD.";

const OPINION_FORM: &str = "Record a client opinion";
const OPINION_HELP: &str = "Record what the client said on their own, not as an answer to a kept question, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text.";
const OPINION_SCOPE: &str = "client-opinion";

const CHANGES_LEGEND: &str = "What the client's words change (optional)";
const CHANGES_HELP: &str = "Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing.";
const NO_CANDIDATES: &str = "This topic has no claims, invariants or decision to mark yet.";
/// The field-error key of the marked records; its error line is
/// `client-answer-{n}-changes-error`.
const CHANGES: &str = "Changes";
/// The server's limit and wording.
const MAX_MARKS: usize = 8;
const TOO_MANY_MARKS: &str = "Mark at most 8 records the client's words change.";
const NOT_MARKED: &str = "Not marked as changing the existing context.";

const QUESTION_WORDING: Wording = [
    "Enter the question for the client.",
    "Remove control characters from the question.",
    "Keep the question to 1000 characters or fewer.",
];
const QUOTE_WORDING: Wording = [
    "Enter the client's words.",
    "Remove control characters from the client's words.",
    "Keep the client's words to 4000 characters or fewer.",
];
const SPEAKER_WORDING: Wording = [
    "Enter who said it.",
    "Remove control characters and line breaks from who said it.",
    "Keep who said it to 120 characters or fewer.",
];
/// The server's limits, in characters.
const QUESTION_MAX: usize = 1000;
const QUOTE_MAX: usize = 4000;
const SPEAKER_MAX: usize = 120;

const CONFLICT_TEXT: &str =
    "Not recorded: the topic or the client relay changed. Reload the client relay and try again.";
const UNKNOWN_TEXT: &str = "Outcome unknown. Reload the client relay before trying again.";

const POSE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Save question again to confirm sends your earlier request unchanged; it cannot save a second question.",
    label: "Save question again to confirm",
    busy: "Confirming question…",
};
const ANSWER_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record answer again to confirm sends your earlier request unchanged; it cannot record a second answer.",
    label: "Record answer again to confirm",
    busy: "Confirming answer…",
};
const OPINION_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record opinion again to confirm sends your earlier request unchanged; it cannot record a second opinion.",
    label: "Record opinion again to confirm",
    busy: "Confirming opinion…",
};
const CORRECT_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Correct record again to confirm sends your earlier request unchanged; it cannot record a second correction.",
    label: "Correct record again to confirm",
    busy: "Confirming correction…",
};
const LATER_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record later statement again to confirm sends your earlier request unchanged; it cannot record a second later statement.",
    label: "Record later statement again to confirm",
    busy: "Confirming later statement…",
};

const CORRECT_FORM: &str = "Correct this record";
const LATER_FORM: &str = "Record what the client said later";
const REASON: &str = "Reason for the correction";
const REASON_WORDING: Wording = [
    "Give the reason for the correction.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
/// The server's limit, in characters.
const REASON_MAX: usize = 1000;
const NOTHING_TO_CORRECT: &str =
    "Nothing to correct: change the client's words, who said it, the channel or the date.";
const CORRECTIONS_HEADING: &str = "Corrections";

/// Who can correct a statement and what a correction is, naming the recorder.
fn correct_help(recorder: &str) -> String {
    format!("Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it ({recorder}) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use \"Record what the client said later\" instead.")
}

fn later_help(statement: u64) -> String {
    format!("Record what the client said later that differs from statement {statement}. It becomes a new client statement that supersedes statement {statement}; statement {statement} stays visible as what the client said earlier. Any topic member can record it.")
}

const CHANNELS: [ClientChannelWire; 5] = [
    ClientChannelWire::Meeting,
    ClientChannelWire::Call,
    ClientChannelWire::Email,
    ClientChannelWire::Message,
    ClientChannelWire::Other,
];

/// The select value of a channel; the same snake_case string as on the wire.
fn channel_value(channel: &ClientChannelWire) -> &'static str {
    match channel {
        ClientChannelWire::Meeting => "meeting",
        ClientChannelWire::Call => "call",
        ClientChannelWire::Email => "email",
        ClientChannelWire::Message => "message",
        ClientChannelWire::Other => "other",
    }
}

pub(crate) fn channel_text(channel: &ClientChannelWire) -> &'static str {
    match channel {
        ClientChannelWire::Meeting => "Meeting",
        ClientChannelWire::Call => "Phone or video call",
        ClientChannelWire::Email => "Email",
        ClientChannelWire::Message => "Chat or message",
        ClientChannelWire::Other => "Other channel",
    }
}

fn status_attr(status: &ClientQuestionStatusWire) -> &'static str {
    match status {
        ClientQuestionStatusWire::NoAnswerRecorded => "no_answer_recorded",
        ClientQuestionStatusWire::AnswerRecorded => "answer_recorded",
    }
}

fn answer_form(question: u64) -> String {
    format!("Record the client's answer to question {question}")
}

fn answer_scope(question: u64) -> String {
    format!("client-answer-{question}")
}

/// The S-11 screen of a topic.
pub(crate) fn client_relay_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/client-relay")
}

/// One statement on S-11; the S-09 client statement block and the S-02
/// interpretation links point here.
pub(crate) fn client_statement_href(topic_id: impl std::fmt::Display, statement: u64) -> String {
    format!(
        "{}#client-statement-{statement}",
        client_relay_href(topic_id)
    )
}

/// A claim's record on S-02.
fn claim_href(topic_id: Uuid, claim_id: Uuid) -> String {
    format!("/topic/{topic_id}#claim-{claim_id}")
}

/// A marked record at the version it was marked at; the same line on S-11
/// and in the S-09 client statement block.
pub(crate) fn target_text(target: &ClientContextTargetWire) -> String {
    let (version, text) = (target.version, &target.text);
    match target.kind {
        ClientContextTargetKindWire::Claim => format!("Claim: “{text}” (v{version})"),
        ClientContextTargetKindWire::Invariant => format!("Invariant: “{text}” (v{version})"),
        ClientContextTargetKindWire::Decision => {
            format!("Decision wording v{version}: “{text}”")
        }
    }
}

/// One record a recorder can mark: its form-state key (the same record
/// whatever its current version, so a live re-read keeps the box checked),
/// its accessible name and the mark it sends at the version on screen.
#[derive(Debug, Clone, PartialEq)]
struct Candidate {
    key: String,
    label: String,
    mark: ClientContextMarkWire,
}

/// Claims in recording order, then invariants, then the decision, as read.
fn candidates(targets: &ClientContextCandidatesWire) -> Vec<Candidate> {
    let claims = targets.claims.iter().map(|claim| Candidate {
        key: format!("mark claim {}", claim.claim_id),
        label: format!("Claim: “{}” ({})", claim.text, claim.state),
        mark: ClientContextMarkWire::Claim {
            claim_id: claim.claim_id,
            version: claim.version,
        },
    });
    let invariants = targets.invariants.iter().map(|invariant| Candidate {
        key: format!("mark invariant {}", invariant.invariant_id),
        label: format!("Invariant: “{}” (v{})", invariant.text, invariant.version),
        mark: ClientContextMarkWire::Invariant {
            invariant_id: invariant.invariant_id,
            version: invariant.version,
        },
    });
    let decision = targets.decision.iter().map(|decision| Candidate {
        key: "mark decision".into(),
        label: format!(
            "Decision wording v{}: “{}”",
            decision.wording_version, decision.text
        ),
        mark: ClientContextMarkWire::Decision {
            wording_version: decision.wording_version,
        },
    });
    claims.chain(invariants).chain(decision).collect()
}

fn posed_text(result: &ClientRelayResultWire) -> String {
    format!(
        "Question {} saved. No client answer is recorded yet.",
        result.question
    )
}

/// A recorded answer's receipt always carries its statement number, and the
/// topic version its marks advanced the context to when it marked any.
fn answered_text(result: &ClientRelayResultWire) -> String {
    let statement = result
        .statement
        .expect("a recorded client answer's receipt carries its statement");
    let recorded = format!(
        "Client answer recorded for question {} as statement {statement}.",
        result.question
    );
    match result.context_topic_version {
        Some(t) => format!("{recorded} It changed the existing context at Topic v{t}."),
        None => recorded,
    }
}

/// A recorded opinion's statement number, and the topic version its marks
/// advanced the context to when it marked any.
fn opinion_text(result: &ClientOpinionResultWire) -> String {
    let recorded = format!("Client opinion recorded as statement {}.", result.statement);
    match result.context_topic_version {
        Some(t) => format!("{recorded} It changed the existing context at Topic v{t}."),
        None => recorded,
    }
}

/// A result line, and the topic version the command advanced the context to
/// when it did.
fn advanced(text: String, context_topic_version: Option<u64>) -> String {
    match context_topic_version {
        Some(t) => format!("{text} It advanced the existing context at Topic v{t}."),
        None => text,
    }
}

fn corrected_text(result: &ClientCorrectionResultWire) -> String {
    advanced(
        format!(
            "Statement {} corrected to wording v{}.",
            result.statement, result.version
        ),
        result.context_topic_version,
    )
}

fn later_text(result: &ClientSupersessionResultWire) -> String {
    advanced(
        format!(
            "The client's later statement is recorded as statement {}; it supersedes statement {}.",
            result.statement, result.supersedes
        ),
        result.context_topic_version,
    )
}

/// The failure line: a conflict in this screen's wording, anything else in
/// the server's (an unavailable topic says so). An unknown outcome has no
/// line of its own: its recovery says so.
fn failure_text(failure: &Failure) -> Option<String> {
    match failure {
        Failure::Conflict => Some(CONFLICT_TEXT.into()),
        Failure::Unknown => None,
        Failure::Rejected(text) => Some(text.clone()),
    }
}

// ── Client validation: the server's limits and wording ─────────────────────

fn text(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}

/// Reject controls in the original field before the shared check trims it;
/// existing commands keep their own normalization contract.
fn check_original(
    errors: &mut Fields,
    field: &'static str,
    text: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    if text
        .chars()
        .any(|character| character.is_control() && !(block && character == '\n'))
    {
        errors.insert(field.into(), wording[1].into());
        return None;
    }
    check(errors, field, text, max_chars, block, wording)
}

fn validate_question(fields: &Fields) -> Result<String, Fields> {
    let mut errors = Fields::new();
    check_original(
        &mut errors,
        QUESTION,
        &text(fields, QUESTION),
        QUESTION_MAX,
        true,
        QUESTION_WORDING,
    )
    .ok_or(errors)
}

/// A client statement's input, the same for an answer and an opinion.
#[derive(Debug, Clone, PartialEq)]
struct AnswerInput {
    quote: String,
    speaker: String,
    channel: ClientChannelWire,
    source_time_micros: i64,
    /// In candidate order, at the versions on screen.
    changes: Vec<ClientContextMarkWire>,
}

fn channel_of(value: &str) -> Option<ClientChannelWire> {
    CHANNELS
        .into_iter()
        .find(|channel| channel_value(channel) == value)
}

/// Midnight UTC of an exact `YYYY-MM-DD` calendar date.
fn said_on(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.len() != 10
        || value
            .as_bytes()
            .iter()
            .enumerate()
            .any(|(index, byte)| match index {
                4 | 7 => *byte != b'-',
                _ => !byte.is_ascii_digit(),
            })
    {
        return None;
    }
    date_micros(value).filter(|micros| utc_date(*micros) == format!("{value} UTC"))
}

/// The checked candidates, in candidate order; a checked record that is no
/// longer a candidate is not sent.
fn marked(fields: &Fields, targets: &ClientContextCandidatesWire) -> Vec<ClientContextMarkWire> {
    candidates(targets)
        .into_iter()
        .filter(|candidate| fields.contains_key(&candidate.key))
        .map(|candidate| candidate.mark)
        .collect()
}

/// Checks an answer's or an opinion's input; both take the same fields.
fn validate_answer(
    fields: &Fields,
    targets: &ClientContextCandidatesWire,
) -> Result<AnswerInput, Fields> {
    let mut errors = Fields::new();
    let quote = check_original(
        &mut errors,
        QUOTE,
        &text(fields, QUOTE),
        QUOTE_MAX,
        true,
        QUOTE_WORDING,
    );
    let speaker = check_original(
        &mut errors,
        SPEAKER,
        &text(fields, SPEAKER),
        SPEAKER_MAX,
        false,
        SPEAKER_WORDING,
    );
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let source_time_micros = said_on(&text(fields, SAID_ON));
    if source_time_micros.is_none() {
        errors.insert(SAID_ON.into(), DATE_FORMAT.into());
    }
    let changes = marked(fields, targets);
    let changes = if changes.len() > MAX_MARKS {
        errors.insert(CHANGES.into(), TOO_MANY_MARKS.into());
        None
    } else {
        Some(changes)
    };
    match (quote, speaker, channel, source_time_micros, changes) {
        (Some(quote), Some(speaker), Some(channel), Some(source_time_micros), Some(changes)) => {
            Ok(AnswerInput {
                quote,
                speaker,
                channel,
                source_time_micros,
                changes,
            })
        }
        _ => Err(errors),
    }
}

/// The form fields of one wording, as the correction form starts: the
/// current wording, its date as `YYYY-MM-DD`.
fn wording_fields(wording: &ClientWordingWire) -> Fields {
    Fields::from([
        (QUOTE.into(), wording.quote.clone()),
        (SPEAKER.into(), wording.speaker.clone()),
        (CHANNEL.into(), channel_value(&wording.channel).into()),
        (
            SAID_ON.into(),
            utc_date(wording.source_time_micros)
                .trim_end_matches(" UTC")
                .into(),
        ),
    ])
}

/// A correction's input: the statement's whole new wording and why.
#[derive(Debug, Clone, PartialEq)]
struct CorrectionInput {
    quote: String,
    speaker: String,
    channel: ClientChannelWire,
    source_time_micros: i64,
    reason: String,
}

/// Why the correction form sends nothing.
#[derive(Debug, Clone, PartialEq)]
enum CorrectionRefusal {
    /// A field breaks the server's limits, in its wording.
    Fields(Fields),
    /// The wording is the one the form was drafted against.
    Unchanged,
}

/// Checks a correction against the server's limits and wording, then
/// against the wording the draft started from: the same wording is nothing
/// to correct, whatever the reason.
fn validate_correction(
    fields: &Fields,
    baseline: &ClientWordingWire,
) -> Result<CorrectionInput, CorrectionRefusal> {
    let wording = validate_answer(fields, &ClientContextCandidatesWire::default());
    let mut errors = wording.as_ref().err().cloned().unwrap_or_default();
    let reason = check_original(
        &mut errors,
        REASON,
        &text(fields, REASON),
        REASON_MAX,
        true,
        REASON_WORDING,
    );
    match (wording, reason) {
        (Ok(wording), Some(reason)) => {
            if wording.quote == baseline.quote
                && wording.speaker == baseline.speaker
                && wording.channel == baseline.channel
                && wording.source_time_micros == baseline.source_time_micros
            {
                Err(CorrectionRefusal::Unchanged)
            } else {
                Ok(CorrectionInput {
                    quote: wording.quote,
                    speaker: wording.speaker,
                    channel: wording.channel,
                    source_time_micros: wording.source_time_micros,
                    reason,
                })
            }
        }
        _ => Err(CorrectionRefusal::Fields(errors)),
    }
}

impl Command for PoseClientQuestionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordClientAnswerWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordClientOpinionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for CorrectClientStatementWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for SupersedeClientStatementWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

/// A client relay request and the result its server function returns.
trait RelayCommand: Command {
    type Result;
}

impl RelayCommand for PoseClientQuestionWire {
    type Result = ClientRelayResultWire;
}

impl RelayCommand for RecordClientAnswerWire {
    type Result = ClientRelayResultWire;
}

impl RelayCommand for RecordClientOpinionWire {
    type Result = ClientOpinionResultWire;
}

impl RelayCommand for CorrectClientStatementWire {
    type Result = ClientCorrectionResultWire;
}

impl RelayCommand for SupersedeClientStatementWire {
    type Result = ClientSupersessionResultWire;
}

// ── Controllers ────────────────────────────────────────────────────────────

/// One command's state: its retained request, its form input and its last
/// result. Created by a component that stays mounted while the form comes
/// and goes.
struct Controller<T: 'static> {
    retry: Signal<Retry<T>>,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    outcome: Signal<Option<Outcome>>,
    seq: Signal<u64>,
}

impl<T: 'static> Clone for Controller<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Controller<T> {}

impl<T: 'static> PartialEq for Controller<T> {
    fn eq(&self, other: &Self) -> bool {
        self.retry == other.retry
            && self.fields == other.fields
            && self.errors == other.errors
            && self.outcome == other.outcome
            && self.seq == other.seq
    }
}

/// An explicit reload clears the result line and forgets only a conflicted
/// command; an in-flight or unknown request keeps its exact request.
fn use_controller<T: Command + 'static>(reload_generation: u64) -> Controller<T> {
    let controller = Controller {
        retry: use_retry(reload_generation),
        fields: use_signal(Fields::new),
        errors: use_signal(Fields::new),
        outcome: use_signal(|| None),
        seq: use_signal(|| 0),
    };
    let mut applied = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied.peek() != reload_generation {
            applied.set(reload_generation);
            let mut outcome = controller.outcome;
            outcome.set(None);
        }
    }));
    controller
}

impl<T: RelayCommand + 'static> Controller<T> {
    fn report(mut self, success: bool, text: String) {
        let seq = *self.seq.peek() + 1;
        self.seq.set(seq);
        self.outcome.set(Some(Outcome { seq, success, text }));
    }

    /// Clears the previous result before a request is sent.
    fn sending(mut self) {
        self.outcome.set(None);
    }

    /// The exact retained request, to confirm an unknown outcome.
    fn recover(mut self) -> Option<T> {
        self.retry.write().recover()
    }

    /// Settles a sent request: the confirmed result, or `None` after a
    /// definitive failure was reported or an unknown outcome was kept for
    /// confirmation.
    fn settle(mut self, sent: Result<T::Result, ServerFnError>) -> Option<T::Result> {
        match sent {
            Ok(result) => {
                self.retry.write().succeeded();
                self.fields.write().clear();
                self.errors.write().clear();
                Some(result)
            }
            Err(error) => {
                let failure = failure(&error);
                self.retry.write().failed(&failure);
                if let Some(text) = failure_text(&failure) {
                    self.report(false, text);
                }
                None
            }
        }
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// The S-11 route. Mounted only while the route is open, so its live
/// re-reads cost nothing on the topic screen.
#[component]
pub fn ClientRelay(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), CLIENT_RELAY_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(ClientRelayWire, String)>);
    // The cursor of the viewer's last confirmed command, with the live
    // minimum it was confirmed under.
    let mut committed = use_signal(|| None::<(Option<String>, String)>);
    let topic = Uuid::parse_str(&topic_id).ok();
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let (minimum, from_live) = read_minimum(minimum(), committed());
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if from_live {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_client_relay_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if from_live {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    if denied {
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    // The first successful render consumes a statement fragment once (the
    // S-09 client statement link); live re-reads never scroll.
    #[cfg(feature = "web")]
    {
        let mut scroll_pending = use_signal(|| true);
        use_effect(move || {
            if snapshot.read().is_none() || !*scroll_pending.peek() {
                return;
            }
            scroll_pending.set(false);
            let Some(document) = web_sys::window().and_then(|window| window.document()) else {
                return;
            };
            let Some(target) = document
                .url()
                .ok()
                .and_then(|url| url.split_once('#').map(|(_, fragment)| fragment.to_owned()))
            else {
                return;
            };
            if !target.starts_with("client-statement-") {
                return;
            }
            if let Some(element) = document.get_element_by_id(&target) {
                element.scroll_into_view();
            }
        });
    }
    rsx! {
        main { class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-4xl px-4 py-8",
                Link { to: crate::Route::Topic { id: topic_id.clone() }, class: "text-ui text-ink-soft underline", "← Topic" }
                section { id: "client-relay", "data-component": "client-relay", "data-hydrated": "{hydrated}", "aria-labelledby": "client-relay-heading", class: "mt-4",
                    h1 { id: "client-relay-heading", class: "text-display", "Client relay" }
                    p { id: "client-relay-scope", "{SCOPE}" }
                    if denied {
                        p { role: "alert", "Topic unavailable" }
                    } else if let (Some((data, cursor)), Some(topic)) = (snapshot(), topic) {
                        div { "data-reflected-cursor": "{cursor}",
                            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2", onclick: move |_| reload += 1, "Reload client relay" }
                            ClientRelayRecords { topic_id: topic, data, reload_generation: reload(),
                                oncommitted: move |cursor: String| committed.set(Some((minimum.peek().clone(), cursor)))
                            }
                            if failed {
                                p { role: "alert", "Client relay could not be loaded." }
                                button { r#type: "button", onclick: move |_| resource.restart(), "Retry client relay" }
                            }
                        }
                    } else if failed {
                        p { role: "alert", "Client relay could not be loaded." }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry client relay" }
                    } else {
                        p { role: "status", "Loading client relay…" }
                    }
                }
            }
        }
    }
}

/// The records of one reflected read. It owns the question and opinion
/// commands, so their retained requests outlive the forms and every live
/// re-read; `reload_generation` counts explicit reloads and `oncommitted`
/// receives the commit cursor of a confirmed command.
#[component]
fn ClientRelayRecords(
    topic_id: Uuid,
    data: ClientRelayWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
    let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
    // Each form and its recovery share one path, spawned from this stable
    // scope; the recovery supplies the exact retained request.
    let send = move |request: PoseClientQuestionWire| {
        pose.sending();
        spawn(async move {
            if let Some(result) = pose.settle(pose_client_question(request).await) {
                pose.report(true, posed_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_opinion = move |request: RecordClientOpinionWire| {
        opinion.sending();
        spawn(async move {
            if let Some(result) = opinion.settle(record_client_opinion(request).await) {
                opinion.report(true, opinion_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        RecordsBody { topic_id, data, reload_generation, pose, onpose: send, onrecover: move |_| { if let Some(request) = pose.recover() { send(request); } },
            opinion, onopinion: send_opinion, onrecoveropinion: move |_| { if let Some(request) = opinion.recover() { send_opinion(request); } },
            oncommitted
        }
    }
}

#[component]
fn RecordsBody(
    topic_id: Uuid,
    data: ClientRelayWire,
    reload_generation: u64,
    pose: Controller<PoseClientQuestionWire>,
    onpose: EventHandler<PoseClientQuestionWire>,
    onrecover: EventHandler<()>,
    opinion: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
    onrecoveropinion: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    rsx! {
        p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
        p { id: "client-relay-boundary", "{BOUNDARY}" }
        p { id: "client-relay-context-boundary", "The no-change rule above applies to answers with no records marked as changed. Marking a record changes the existing context and can open reconsideration of official content." }
        section { id: "client-questions", "aria-labelledby": "client-questions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-questions-heading", class: "text-doc-h3", "Client questions and answers" }
            PoseCommand { topic_id, controller: pose, onpose, onrecover }
            if data.questions.is_empty() {
                p { id: "client-questions-none", "{NO_QUESTIONS}" }
            } else {
                ol { id: "client-questions-list", class: "mt-4 flex flex-col gap-4",
                    for question in data.questions.iter() {
                        QuestionItem { key: "{question.question}", topic_id, question: question.clone(), targets: data.context_targets.clone(), reload_generation, oncommitted }
                    }
                }
            }
        }
        section { id: "client-opinions", "aria-labelledby": "client-opinions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-opinions-heading", class: "text-doc-h3", "Client opinions" }
            OpinionCommand { topic_id, targets: data.context_targets.clone(), controller: opinion, onopinion, onrecover: onrecoveropinion }
            if data.opinions.is_empty() {
                p { id: "client-opinions-none", "{NO_OPINIONS}" }
            } else {
                ol { id: "client-opinions-list", class: "mt-4 flex flex-col gap-4",
                    for said in data.opinions.iter() {
                        StatementItem { key: "{said.statement}", topic_id, said: Statement::opinion(said), targets: data.context_targets.clone(), reload_generation, oncommitted }
                    }
                }
            }
        }
    }
}

/// The question form, and after an unknown outcome, in its place, the
/// action that sends the exact retained request again.
#[component]
fn PoseCommand(
    topic_id: Uuid,
    controller: Controller<PoseClientQuestionWire>,
    onpose: EventHandler<PoseClientQuestionWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "{POSE_FORM}" }
                p { id: "client-question-help", "{POSE_HELP}" }
                form { "aria-label": "{POSE_FORM}", "aria-describedby": "client-question-help",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let question = match validate_question(&fields.read()) {
                            Ok(question) => question,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        // A question has no version: the request is fixed by its input.
                        let request = retry.write().submit(0, |_| PoseClientQuestionWire {
                            command_id: Uuid::nil(),
                            topic_id,
                            question,
                        });
                        if let Some(request) = request { onpose.call(request); }
                    },
                    fieldset { disabled: pending,
                        TextField { name: QUESTION, fields, errors, scope: POSE_SCOPE.to_owned(), multiline: true }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                            if pending { "Saving…" } else { "Save question" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { id: POSE_SCOPE.to_owned(), wording: POSE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: POSE_SCOPE.to_owned(), slot: controller.outcome }
    }
}

/// One listed question. It owns the question's answer command, so a request
/// in flight still reports its result and an unknown outcome keeps its
/// recovery through live updates and reloads.
#[component]
fn QuestionItem(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
    let send = move |request: RecordClientAnswerWire| {
        answer.sending();
        spawn(async move {
            if let Some(result) = answer.settle(record_client_answer(request).await) {
                answer.report(true, answered_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        QuestionRecord { topic_id, question, targets, reload_generation, answer, onanswer: send, onrecover: move |_| { if let Some(request) = answer.recover() { send(request); } }, oncommitted }
    }
}

#[component]
fn QuestionRecord(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    answer: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
    onrecover: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    let n = question.question;
    let id = format!("client-question-{n}");
    let scope = answer_scope(n);
    let (pending, unknown) = {
        let retry = answer.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        li { id: "{id}", "data-question-status": status_attr(&question.status), class: "rounded border border-rule p-4",
            p { id: "{id}-kind", "data-record-kind": "team_question", "{TEAM_QUESTION}" }
            h3 { class: "font-semibold", "Question {n}" }
            p { id: "{id}-text", class: "whitespace-pre-wrap", "{question.text}" }
            p { id: "{id}-by", "Written by {question.author} at Topic v{question.topic_version} · {utc(question.posed_at_micros)}" }
            if matches!(question.status, ClientQuestionStatusWire::NoAnswerRecorded) {
                p { id: "{id}-status", "data-record-kind": "no_answer_recorded", "{NO_ANSWER}" }
            }
            if !question.answers.is_empty() {
                ul { id: "{id}-answers", class: "mt-3 flex flex-col gap-3",
                    for statement in question.answers.iter() {
                        StatementItem { key: "{statement.statement}", topic_id, said: Statement::answer(statement), targets: targets.clone(), reload_generation, oncommitted }
                    }
                }
            }
            if !unknown {
                AnswerForm { topic_id, question: n, targets, controller: answer, onanswer }
            }
            if unknown {
                Recovery { id: scope.clone(), wording: ANSWER_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: scope.clone(), slot: answer.outcome }
        }
    }
}

/// One client statement as S-11 shows it, the same for an answer and an
/// opinion: its current wording, how it came to be current and what the
/// team made of it.
#[derive(Debug, Clone, PartialEq)]
struct Statement {
    kind: ClientStatementKindWire,
    statement: u64,
    /// The current wording version.
    version: u64,
    quote: String,
    speaker: String,
    channel: ClientChannelWire,
    source_time_micros: i64,
    recorder: String,
    topic_version: u64,
    recorded_at_micros: i64,
    context_change: Option<ClientContextChangeWire>,
    interpretations: Vec<ClientInterpretationWire>,
    corrections: Vec<ClientCorrectionWire>,
    superseded_by: Option<u64>,
    supersedes: Option<ClientSupersedesWire>,
}

impl Statement {
    fn answer(said: &ClientAnswerWire) -> Self {
        Self {
            kind: ClientStatementKindWire::Answer,
            statement: said.statement,
            version: said.version(),
            quote: said.quote.clone(),
            speaker: said.speaker.clone(),
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            recorder: said.recorder.clone(),
            topic_version: said.topic_version,
            recorded_at_micros: said.recorded_at_micros,
            context_change: said.context_change.clone(),
            interpretations: said.interpretations.clone(),
            corrections: said.corrections.clone(),
            superseded_by: said.superseded_by,
            supersedes: said.supersedes,
        }
    }

    fn opinion(said: &ClientOpinionWire) -> Self {
        Self {
            kind: ClientStatementKindWire::Opinion,
            statement: said.statement,
            version: said.version(),
            quote: said.quote.clone(),
            speaker: said.speaker.clone(),
            channel: said.channel,
            source_time_micros: said.source_time_micros,
            recorder: said.recorder.clone(),
            topic_version: said.topic_version,
            recorded_at_micros: said.recorded_at_micros,
            context_change: said.context_change.clone(),
            interpretations: said.interpretations.clone(),
            corrections: said.corrections.clone(),
            superseded_by: said.superseded_by,
            supersedes: said.supersedes,
        }
    }

    /// The current wording, what a correction starts from.
    fn wording(&self) -> ClientWordingWire {
        ClientWordingWire {
            version: self.version,
            quote: self.quote.clone(),
            speaker: self.speaker.clone(),
            channel: self.channel,
            source_time_micros: self.source_time_micros,
        }
    }
}

fn kind_attr(kind: ClientStatementKindWire) -> &'static str {
    match kind {
        ClientStatementKindWire::Answer => "client_answer",
        ClientStatementKindWire::Opinion => "client_opinion",
    }
}

/// Whether the recorder marked the statement as changing the existing
/// context.
fn context_attr(change: Option<&ClientContextChangeWire>) -> &'static str {
    if change.is_some() {
        "marked"
    } else {
        "unmarked"
    }
}

/// Whether the client later said something different instead.
fn state_attr(superseded_by: Option<u64>) -> &'static str {
    if superseded_by.is_some() {
        "superseded"
    } else {
        "current"
    }
}

fn source_text(speaker: &str, channel: &ClientChannelWire, source_time_micros: i64) -> String {
    format!(
        "Said by {speaker} · {} · said on {}",
        channel_text(channel),
        utc_date(source_time_micros)
    )
}

fn correct_scope(statement: u64) -> String {
    format!("client-statement-{statement}-correct")
}

fn later_scope(statement: u64) -> String {
    format!("client-statement-{statement}-later")
}

/// The wording a correction draft started from. A clean draft (nothing
/// retained, the fields as they started) follows the current wording, so
/// the form starts from what is on screen; a draft being edited, sent or
/// awaiting confirmation keeps its own, so neither a live update nor a
/// reload changes what "nothing to correct" compares with. A confirmed
/// correction or a reload after a conflict starts over from the current
/// wording.
fn use_correction_baseline(
    correct: Controller<CorrectClientStatementWire>,
    current: ClientWordingWire,
) -> Signal<Option<ClientWordingWire>> {
    let baseline = use_signal(|| None::<ClientWordingWire>);
    use_effect(use_reactive!(|current| {
        let retained = correct.retry.read().request.is_some();
        let clean = baseline
            .read()
            .as_ref()
            .is_none_or(|drafted| *correct.fields.read() == wording_fields(drafted));
        if !retained && clean && baseline.peek().as_ref() != Some(&current) {
            let (mut fields, mut drafted) = (correct.fields, baseline);
            fields.set(wording_fields(&current));
            drafted.set(Some(current));
        }
    }));
    baseline
}

/// Settles a sent correction. A confirmed correction lets the next draft
/// start from the corrected wording; a conflict lets the reload that
/// forgets the command adopt the current wording.
fn settle_correction(
    correct: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    sent: Result<ClientCorrectionResultWire, ServerFnError>,
) -> Option<ClientCorrectionResultWire> {
    let settled = correct.settle(sent);
    if settled.is_some() || correct.retry.peek().conflicted {
        let mut baseline = baseline;
        baseline.set(None);
    }
    settled
}

/// One statement. It owns the statement's correction and later-statement
/// commands, keyed by the statement number (statements are never removed,
/// a superseded one stays listed), so a request in flight still reports its
/// result and an unknown outcome keeps its recovery through live updates,
/// reloads and the statement becoming superseded.
#[component]
fn StatementItem(
    topic_id: Uuid,
    said: Statement,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let correct = use_controller::<CorrectClientStatementWire>(reload_generation);
    let later = use_controller::<SupersedeClientStatementWire>(reload_generation);
    let baseline = use_correction_baseline(correct, said.wording());
    let send_correct = move |request: CorrectClientStatementWire| {
        correct.sending();
        spawn(async move {
            let sent = correct_client_statement(request).await;
            if let Some(result) = settle_correction(correct, baseline, sent) {
                correct.report(true, corrected_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_later = move |request: SupersedeClientStatementWire| {
        later.sending();
        spawn(async move {
            if let Some(result) = later.settle(supersede_client_statement(request).await) {
                later.report(true, later_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        StatementRecord { topic_id, said, targets, correct, baseline,
            oncorrect: send_correct, onrecovercorrect: move |_| { if let Some(request) = correct.recover() { send_correct(request); } },
            later, onlater: send_later, onrecoverlater: move |_| { if let Some(request) = later.recover() { send_later(request); } }
        }
    }
}

/// The statement's lines: its kind label, how it stands to the statements
/// before and after it, the client's current words and where they came
/// from, every correction with the wording it replaced, the marks, the
/// team's interpretations, then its two commands.
#[component]
fn StatementRecord(
    topic_id: Uuid,
    said: Statement,
    targets: ClientContextCandidatesWire,
    correct: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
    onrecovercorrect: EventHandler<()>,
    later: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
    onrecoverlater: EventHandler<()>,
) -> Element {
    let s = said.statement;
    let id = format!("client-statement-{s}");
    let change = said.context_change.as_ref();
    let impact = crate::impact::impact_href(topic_id);
    rsx! {
        li { id: "{id}", "data-record-kind": kind_attr(said.kind), "data-context-change": context_attr(change), "data-statement-version": "{said.version}", "data-statement-state": state_attr(said.superseded_by), class: "rounded border border-rule p-3",
            p { id: "{id}-kind", "{statement_label(said.kind)}" }
            if let Some(n) = said.superseded_by {
                p { id: "{id}-superseded", "data-record-kind": "superseded_client_statement", "Superseded: the client later said something different (statement {n}). This record is kept as what the client said earlier." }
                a { id: "{id}-superseded-link", class: "block underline", href: "#client-statement-{n}", "Go to statement {n}" }
            }
            if let Some(earlier) = said.supersedes {
                p { id: "{id}-supersedes", "Supersedes statement {earlier.statement}: the client later said this instead." }
                a { id: "{id}-supersedes-link", class: "block underline", href: "#client-statement-{earlier.statement}", "Go to statement {earlier.statement}" }
                if let Some(t) = earlier.context_topic_version {
                    p { id: "{id}-supersedes-context", "Recording it advanced the existing context at Topic v{t}." }
                    a { id: "{id}-supersedes-impact", class: "block underline", href: "{impact}#impact-change-v{t}", "{crate::impact::REVIEW_IMPACT}" }
                }
            }
            blockquote { id: "{id}-quote", class: "whitespace-pre-wrap", "{said.quote}" }
            p { id: "{id}-source", "{source_text(&said.speaker, &said.channel, said.source_time_micros)}" }
            p { id: "{id}-recorder", "Recorded by {said.recorder} at Topic v{said.topic_version} · {utc(said.recorded_at_micros)}" }
            if !said.corrections.is_empty() {
                p { id: "{id}-corrected", "data-record-kind": "corrected_client_statement", "Corrected record: wording v{said.version} is current. Earlier wording is kept below." }
                h4 { id: "{id}-corrections-heading", class: "mt-3 font-semibold", "{CORRECTIONS_HEADING}" }
                ol { id: "{id}-corrections", class: "mt-2 flex flex-col gap-2",
                    for correction in said.corrections.iter() {
                        {
                            let item = format!("{id}-correction-{}", correction.version);
                            let previous = &correction.previous;
                            rsx! {
                                li { key: "{correction.version}", id: "{item}", class: "rounded border border-rule p-3",
                                    p { id: "{item}-by", "Wording v{correction.version} replaced v{previous.version} · corrected by {correction.corrected_by} · {utc(correction.corrected_at_micros)}" }
                                    p { id: "{item}-reason", class: "whitespace-pre-wrap", "Reason: {correction.reason}" }
                                    p { "Earlier wording (v{previous.version}):" }
                                    blockquote { id: "{item}-previous-quote", class: "whitespace-pre-wrap", "{previous.quote}" }
                                    p { id: "{item}-previous-source", "{source_text(&previous.speaker, &previous.channel, previous.source_time_micros)}" }
                                    if let Some(t) = correction.context_topic_version {
                                        p { id: "{item}-context", "This correction advanced the existing context at Topic v{t}." }
                                        a { id: "{item}-impact", class: "block underline", href: "{impact}#impact-change-v{t}", "{crate::impact::REVIEW_IMPACT}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            match change {
                None => rsx! { p { id: "{id}-context", "{NOT_MARKED}" } },
                Some(change) => rsx! {
                    p { id: "{id}-context", "Changed the existing context at Topic v{change.topic_version}. Marked as changed:" }
                    ul { id: "{id}-targets",
                        for (index, target) in change.targets.iter().enumerate() { li { key: "{index}", "{target_text(target)}" } }
                    }
                    a { id: "{id}-impact", class: "block underline", href: "{impact}#impact-change-v{change.topic_version}", "{crate::impact::REVIEW_IMPACT}" }
                },
            }
            Interpretations { topic_id, statement: s, version: said.version, interpretations: said.interpretations.clone() }
            CorrectCommand { topic_id, said: said.clone(), controller: correct, baseline, oncorrect, onrecover: onrecovercorrect }
            LaterCommand { topic_id, statement: s, superseded: said.superseded_by.is_some(), targets, controller: later, onlater, onrecover: onrecoverlater }
        }
    }
}

/// The claims that currently cite one statement, in the order they were
/// recorded, each with its fixed label, its text, its state, author and
/// version, whether it cites an earlier wording, and its record on S-02.
#[component]
fn Interpretations(
    topic_id: Uuid,
    statement: u64,
    // The statement's current wording version.
    version: u64,
    interpretations: Vec<ClientInterpretationWire>,
) -> Element {
    let id = format!("client-statement-{statement}");
    rsx! {
        h4 { id: "{id}-interpretations-heading", class: "mt-3 font-semibold", "{INTERPRETATIONS_HEADING}" }
        if interpretations.is_empty() {
            p { id: "{id}-interpretations-none", "data-record-kind": "no_team_interpretation", "{NO_INTERPRETATION}" }
        } else {
            ul { id: "{id}-interpretations", class: "mt-2 flex flex-col gap-2",
                for (index, interpretation) in interpretations.iter().enumerate() {
                    {
                        let item = format!("{id}-interpretation-{}", index + 1);
                        rsx! {
                            li { key: "{interpretation.claim_id}", id: "{item}", "data-record-kind": "team_interpretation", class: "rounded border border-rule p-3",
                                p { id: "{item}-label", "{TEAM_INTERPRETATION}" }
                                p { id: "{item}-text", class: "whitespace-pre-wrap", "{interpretation.text}" }
                                p { id: "{item}-by", "{interpretation.state} · Written by {interpretation.author} · claim v{interpretation.version}" }
                                if let Some(cited) = interpretation.cited_version {
                                    p { id: "{item}-stale", "This interpretation cites wording v{cited}; the statement is now at wording v{version}." }
                                }
                                a { id: "{item}-claim", class: "block underline", href: "{claim_href(topic_id, interpretation.claim_id)}", "{OPEN_CLAIM}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The correction form of every statement, and after an unknown outcome, in
/// its place, the action that sends the exact retained request again.
#[component]
fn CorrectCommand(
    topic_id: Uuid,
    said: Statement,
    controller: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let scope = correct_scope(said.statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown {
            CorrectForm { topic_id, said, controller, baseline, oncorrect }
        }
        if unknown {
            Recovery { id: scope.clone(), wording: CORRECT_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: scope, slot: controller.outcome }
    }
}

#[component]
fn CorrectForm(
    topic_id: Uuid,
    said: Statement,
    controller: Controller<CorrectClientStatementWire>,
    baseline: Signal<Option<ClientWordingWire>>,
    oncorrect: EventHandler<CorrectClientStatementWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let statement = said.statement;
    let scope = correct_scope(statement);
    let help = format!("{scope}-help");
    // A draft without its own baseline compares with the wording on screen.
    let current = said.wording();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{CORRECT_FORM}" }
            p { id: "{help}", "{correct_help(&said.recorder)}" }
            form { "aria-label": "{CORRECT_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let drafted = baseline.peek().clone().unwrap_or_else(|| current.clone());
                    let input = match validate_correction(&fields.read(), &drafted) {
                        Ok(input) => input,
                        Err(CorrectionRefusal::Fields(found)) => { errors.set(found); return; }
                        Err(CorrectionRefusal::Unchanged) => {
                            errors.write().clear();
                            controller.report(false, NOTHING_TO_CORRECT.into());
                            return;
                        }
                    };
                    errors.write().clear();
                    // The wording version the draft started from; a retained
                    // request keeps its own.
                    let request = retry.write().submit(drafted.version, |version| CorrectClientStatementWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        statement,
                        version,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        reason: input.reason,
                    });
                    if let Some(request) = request { oncorrect.call(request); }
                },
                fieldset { disabled: pending,
                    TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
                    TextField { name: REASON, fields, errors, scope: scope.clone(), multiline: true }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Correcting…" } else { "Correct record" }
                    }
                }
            }
        }
    }
}

/// The later-statement form of a statement that is still current, and after
/// an unknown outcome the action that sends the exact retained request
/// again; that action stays when the statement became superseded meanwhile.
#[component]
fn LaterCommand(
    topic_id: Uuid,
    statement: u64,
    superseded: bool,
    targets: ClientContextCandidatesWire,
    controller: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let scope = later_scope(statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown && !superseded {
            LaterForm { topic_id, statement, targets, controller, onlater }
        }
        if unknown {
            Recovery { id: scope.clone(), wording: LATER_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: scope, slot: controller.outcome }
    }
}

#[component]
fn LaterForm(
    topic_id: Uuid,
    statement: u64,
    targets: ClientContextCandidatesWire,
    controller: Controller<SupersedeClientStatementWire>,
    onlater: EventHandler<SupersedeClientStatementWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = later_scope(statement);
    let help = format!("{scope}-help");
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{LATER_FORM}" }
            p { id: "{help}", "{later_help(statement)}" }
            form { "aria-label": "{LATER_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // A later statement has no version of its own: the request
                    // is fixed by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| SupersedeClientStatementWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        supersedes: statement,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onlater.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope, targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record later statement" }
                    }
                }
            }
        }
    }
}

/// The optional marks: what the client's words change, from this topic's
/// claims, invariants and decision, sent at the versions on screen.
#[component]
fn ChangesField(
    scope: String,
    targets: ClientContextCandidatesWire,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
) -> Element {
    let id = format!("{scope}-changes");
    let help = format!("{id}-help");
    let described = if errors.read().contains_key(CHANGES) {
        format!("{help} {}", field_error_id(&scope, CHANGES))
    } else {
        help.clone()
    };
    let listed = candidates(&targets);
    rsx! {
        fieldset { id: "{id}", class: "mt-3 rounded border border-rule p-3", "aria-describedby": "{described}",
            legend { "{CHANGES_LEGEND}" }
            p { id: "{help}", "{CHANGES_HELP}" }
            if listed.is_empty() {
                p { id: "{id}-none", "{NO_CANDIDATES}" }
            } else {
                ul {
                    for candidate in listed {
                        li { key: "{candidate.key}",
                            label { class: "block",
                                input { r#type: "checkbox", checked: fields.read().contains_key(&candidate.key), onchange: {
                                    let key = candidate.key.clone();
                                    move |event: Event<FormData>| {
                                        if event.checked() {
                                            fields.write().insert(key.clone(), "marked".into());
                                        } else {
                                            fields.write().remove(&key);
                                        }
                                        errors.write().remove(CHANGES);
                                    }
                                } }
                                "{candidate.label}"
                            }
                        }
                    }
                }
            }
            FieldError { name: CHANGES, errors, scope }
        }
    }
}

/// The channel choices, by their wire value and their label.
fn channel_options() -> Vec<(String, String)> {
    CHANNELS
        .iter()
        .map(|channel| {
            (
                channel_value(channel).to_owned(),
                channel_text(channel).to_owned(),
            )
        })
        .collect()
}

/// The inputs an answer, an opinion and a later statement share: the
/// client's words, who said it, the channel, the date and the optional
/// marks.
#[component]
fn StatementFields(
    scope: String,
    targets: ClientContextCandidatesWire,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
) -> Element {
    rsx! {
        TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
        TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
        Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
        TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
        ChangesField { scope, targets, fields, errors }
    }
}

#[component]
fn AnswerForm(
    topic_id: Uuid,
    question: u64,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = answer_scope(question);
    let help = format!("client-question-{question}-answer-help");
    let form_name = answer_form(question);
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{ANSWER_HELP}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // An answer has no version of its own: the request is fixed
                    // by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| RecordClientAnswerWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        question,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onanswer.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope, targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record answer" }
                    }
                }
            }
        }
    }
}

/// The opinion form, and after an unknown outcome, in its place, the action
/// that sends the exact retained request again.
#[component]
fn OpinionCommand(
    topic_id: Uuid,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown {
            OpinionForm { topic_id, targets, controller, onopinion }
        }
        if unknown {
            Recovery { id: OPINION_SCOPE.to_owned(), wording: OPINION_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: OPINION_SCOPE.to_owned(), slot: controller.outcome }
    }
}

#[component]
fn OpinionForm(
    topic_id: Uuid,
    targets: ClientContextCandidatesWire,
    controller: Controller<RecordClientOpinionWire>,
    onopinion: EventHandler<RecordClientOpinionWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let help = format!("{OPINION_SCOPE}-help");
    // The submit handler marks from the candidates of this render, the ones
    // on screen.
    let submitted_targets = targets.clone();
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{OPINION_FORM}" }
            p { id: "{help}", "{OPINION_HELP}" }
            form { "aria-label": "{OPINION_FORM}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_answer(&fields.read(), &submitted_targets) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // An opinion has no version of its own: the request is
                    // fixed by its input, its marks at the versions on screen.
                    let request = retry.write().submit(0, |_| RecordClientOpinionWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        changes: input.changes,
                    });
                    if let Some(request) = request { onopinion.call(request); }
                },
                fieldset { disabled: pending,
                    StatementFields { scope: OPINION_SCOPE.to_owned(), targets, fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record opinion" }
                    }
                }
            }
        }
    }
}

/// Shown while a request's outcome is unknown, outside the form (which is
/// hidden meanwhile), so live changes cannot discard the unconfirmed request
/// or replace it with a different one.
#[component]
fn Recovery(
    id: String,
    wording: RecoveryWording,
    pending: bool,
    onretry: EventHandler<MouseEvent>,
) -> Element {
    let reason = format!("{id}-recovery-reason");
    rsx! {
        p { id: "{id}-error", role: "alert", class: "mt-4", "{UNKNOWN_TEXT}" }
        p { id: "{reason}", "{wording.reason}" }
        button { id: "{id}-recovery", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", "aria-describedby": "{reason}", disabled: pending, onclick: move |event| onretry.call(event),
            if pending { "{wording.busy}" } else { "{wording.label}" }
        }
    }
}

/// The last result; a new outcome remounts the line so a success takes
/// focus each time.
#[component]
fn OutcomeLine(id: String, slot: Signal<Option<Outcome>>) -> Element {
    rsx! {
        for outcome in slot() {
            OutcomeText { key: "{outcome.seq}", id: id.clone(), outcome }
        }
    }
}

#[component]
fn OutcomeText(id: String, outcome: Outcome) -> Element {
    if outcome.success {
        rsx! {
            p { id: "{id}-result", role: "status", tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                "{outcome.text}"
            }
        }
    } else {
        rsx! { p { id: "{id}-error", role: "alert", "{outcome.text}" } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOPIC: u128 = 7;

    fn topic() -> Uuid {
        Uuid::from_u128(TOPIC)
    }

    fn answer(statement: u64) -> ClientAnswerWire {
        ClientAnswerWire {
            statement,
            quote: format!("Yes, folder {statement} too.\nAll of them."),
            speaker: "Ms. Han, client PM".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 86_400_000_000,
            recorder: "owner".into(),
            topic_version: 4,
            recorded_at_micros: 3_000_000,
            context_change: None,
            interpretations: vec![],
            corrections: vec![],
            superseded_by: None,
            supersedes: None,
        }
    }

    fn opinion(statement: u64) -> ClientOpinionWire {
        ClientOpinionWire {
            statement,
            quote: format!("Opinion {statement}: weekly is too slow."),
            speaker: "Mr. Lee, client lead".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 2 * 86_400_000_000,
            recorder: "consultant".into(),
            topic_version: 4,
            recorded_at_micros: 4_000_000,
            context_change: None,
            interpretations: vec![],
            corrections: vec![],
            superseded_by: None,
            supersedes: None,
        }
    }

    fn interpretation(claim: u128, state: &str, author: &str) -> ClientInterpretationWire {
        ClientInterpretationWire {
            claim_id: Uuid::from_u128(claim),
            version: 2,
            text: format!("Claim {claim} reads it as\na monthly need."),
            state: state.into(),
            author: author.into(),
            cited_version: None,
        }
    }

    /// The heading and the no-interpretation line that end statement `s`'s
    /// records, before its commands.
    fn no_interpretation(s: u64) -> String {
        format!("<h4 id=\"client-statement-{s}-interpretations-heading\" class=\"mt-3 font-semibold\">Team interpretations</h4><p id=\"client-statement-{s}-interpretations-none\" data-record-kind=\"no_team_interpretation\">No team interpretation recorded</p>")
    }

    fn question(n: u64, answers: Vec<ClientAnswerWire>) -> ClientQuestionWire {
        ClientQuestionWire {
            question: n,
            text: format!("Does the pilot include folder {n}?\nPlease confirm."),
            author: "consultant".into(),
            topic_version: 4,
            posed_at_micros: 2_000_000,
            status: if answers.is_empty() {
                ClientQuestionStatusWire::NoAnswerRecorded
            } else {
                ClientQuestionStatusWire::AnswerRecorded
            },
            answers,
        }
    }

    fn relay(questions: Vec<ClientQuestionWire>) -> ClientRelayWire {
        ClientRelayWire {
            schema_version: 1,
            topic_version: 4,
            read_at_micros: 5_000_000,
            questions,
            context_targets: ClientContextCandidatesWire::default(),
            opinions: vec![],
        }
    }

    fn result(question: u64, statement: Option<u64>) -> ClientRelayResultWire {
        ClientRelayResultWire {
            question,
            statement,
            cursor: "c".into(),
            context_topic_version: None,
        }
    }

    fn pose_request(text: &str) -> PoseClientQuestionWire {
        PoseClientQuestionWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            question: text.into(),
        }
    }

    fn answer_request(quote: &str) -> RecordClientAnswerWire {
        RecordClientAnswerWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            question: 1,
            quote: quote.into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 0,
            changes: vec![],
        }
    }

    /// Two claims, an invariant and the decision, as read.
    fn targets() -> ClientContextCandidatesWire {
        ClientContextCandidatesWire {
            claims: vec![
                ClientClaimCandidateWire {
                    claim_id: Uuid::from_u128(10),
                    version: 1,
                    text: "Folders are archived monthly".into(),
                    state: "Conditional assumption".into(),
                },
                ClientClaimCandidateWire {
                    claim_id: Uuid::from_u128(11),
                    version: 2,
                    text: "Only the pilot team uses it".into(),
                    state: "Uncertainty".into(),
                },
            ],
            invariants: vec![ClientInvariantCandidateWire {
                invariant_id: Uuid::from_u128(20),
                version: 3,
                text: "Keep an audit trail".into(),
            }],
            decision: Some(ClientDecisionCandidateWire {
                wording_version: 2,
                text: "Archive every folder".into(),
            }),
        }
    }

    fn claim_label(text: &str, state: &str) -> String {
        format!("Claim: “{text}” ({state})")
    }

    /// A valid answer with these candidate keys checked.
    fn checked(keys: &[&str]) -> Fields {
        let mut fields = Fields::from([
            (QUOTE.into(), "The client's words".into()),
            (SPEAKER.into(), "Ms. Han".into()),
            (CHANNEL.into(), "email".into()),
            (SAID_ON.into(), "2025-11-03".into()),
        ]);
        for key in keys {
            fields.insert((*key).into(), "marked".into());
        }
        fields
    }

    /// An answer marked as changing a claim, an invariant and the decision.
    fn marked_answer(statement: u64) -> ClientAnswerWire {
        let mut said = answer(statement);
        said.context_change = Some(ClientContextChangeWire {
            topic_version: 5,
            targets: vec![
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Claim,
                    version: 1,
                    text: "Folders are archived monthly".into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Invariant,
                    version: 3,
                    text: "Keep an audit trail".into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Decision,
                    version: 2,
                    text: "Archive every folder".into(),
                },
            ],
        });
        said
    }

    /// The server-side rendering of an apostrophe.
    fn esc(text: &str) -> String {
        text.replace('\'', "&#39;")
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    /// No article, no identifier and no status or alert before any action.
    fn assert_quiet(html: &str) {
        for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[derive(Clone, Copy)]
    struct Probe {
        reload: Signal<u64>,
        /// A live re-read's version of the harness question.
        live: Signal<Option<ClientQuestionWire>>,
        /// A live re-read's candidates.
        live_targets: Signal<Option<ClientContextCandidatesWire>>,
        pose: Signal<Option<Controller<PoseClientQuestionWire>>>,
        answer: Signal<Option<Controller<RecordClientAnswerWire>>>,
        opinion: Signal<Option<Controller<RecordClientOpinionWire>>>,
        /// A live re-read of the whole relay.
        live_relay: Signal<Option<ClientRelayWire>>,
        /// A live re-read of the harness statement.
        live_statement: Signal<Option<Statement>>,
        correct: Signal<Option<Controller<CorrectClientStatementWire>>>,
        later: Signal<Option<Controller<SupersedeClientStatementWire>>>,
        baseline: Signal<Option<Signal<Option<ClientWordingWire>>>>,
    }

    /// The records with question and opinion controllers the test can
    /// reach, which outlive the forms and the live re-reads, as in
    /// `ClientRelayRecords`.
    #[component]
    fn RecordsHarness(data: ClientRelayWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
        let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
        use_effect(move || probe.pose.set(Some(pose)));
        use_effect(move || probe.opinion.set(Some(opinion)));
        let data = (probe.live_relay)().unwrap_or(data);
        rsx! {
            RecordsBody { topic_id: topic(), data, reload_generation, pose, onpose: move |_| {}, onrecover: move |_| {},
                opinion, onopinion: move |_| {}, onrecoveropinion: move |_| {}, oncommitted: move |_| {}
            }
        }
    }

    /// One question whose answer controller outlives its form and its
    /// live re-reads, as in `QuestionItem`.
    #[component]
    fn QuestionHarness(
        question: ClientQuestionWire,
        targets: ClientContextCandidatesWire,
    ) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
        use_effect(move || probe.answer.set(Some(answer)));
        let question = (probe.live)().unwrap_or(question);
        let targets = (probe.live_targets)().unwrap_or(targets);
        rsx! {
            ol { QuestionRecord { topic_id: topic(), question, targets, reload_generation, answer, onanswer: move |_| {}, onrecover: move |_| {}, oncommitted: move |_| {} } }
        }
    }

    /// One statement whose correction and later-statement controllers
    /// outlive its forms and its live re-reads, as in `StatementItem`.
    #[component]
    fn StatementHarness(said: Statement, targets: ClientContextCandidatesWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let correct = use_controller::<CorrectClientStatementWire>(reload_generation);
        let later = use_controller::<SupersedeClientStatementWire>(reload_generation);
        let said = (probe.live_statement)().unwrap_or(said);
        let baseline = use_correction_baseline(correct, said.wording());
        use_effect(move || probe.correct.set(Some(correct)));
        use_effect(move || probe.later.set(Some(later)));
        use_effect(move || probe.baseline.set(Some(baseline)));
        rsx! {
            ul { StatementRecord { topic_id: topic(), said, targets, correct, baseline,
                oncorrect: move |_| {}, onrecovercorrect: move |_| {},
                later, onlater: move |_| {}, onrecoverlater: move |_| {}
            } }
        }
    }

    fn settle_dom(dom: &mut VirtualDom) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    fn probe(dom: &mut VirtualDom) -> Probe {
        let probe = dom.in_scope(ScopeId::ROOT, || Probe {
            reload: Signal::new(0),
            live: Signal::new(None),
            live_targets: Signal::new(None),
            pose: Signal::new(None),
            answer: Signal::new(None),
            opinion: Signal::new(None),
            live_relay: Signal::new(None),
            live_statement: Signal::new(None),
            correct: Signal::new(None),
            later: Signal::new(None),
            baseline: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_dom(dom);
        probe
    }

    fn records_dom(data: ClientRelayWire) -> VirtualDom {
        VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { data })
    }

    fn statement_dom(said: Statement, targets: ClientContextCandidatesWire) -> VirtualDom {
        VirtualDom::new_with_props(StatementHarness, StatementHarnessProps { said, targets })
    }

    fn render_statement(said: Statement) -> String {
        let mut dom = statement_dom(said, ClientContextCandidatesWire::default());
        probe(&mut dom);
        dioxus_ssr::render(&dom)
    }

    fn question_dom(question: ClientQuestionWire) -> VirtualDom {
        question_dom_with(question, ClientContextCandidatesWire::default())
    }

    fn question_dom_with(
        question: ClientQuestionWire,
        targets: ClientContextCandidatesWire,
    ) -> VirtualDom {
        VirtualDom::new_with_props(QuestionHarness, QuestionHarnessProps { question, targets })
    }

    fn render_records(data: ClientRelayWire) -> String {
        let mut dom = records_dom(data);
        probe(&mut dom);
        dioxus_ssr::render(&dom)
    }

    fn render_question(question: ClientQuestionWire) -> String {
        render_question_with(question, ClientContextCandidatesWire::default())
    }

    fn render_question_with(
        question: ClientQuestionWire,
        targets: ClientContextCandidatesWire,
    ) -> String {
        let mut dom = question_dom_with(question, targets);
        probe(&mut dom);
        dioxus_ssr::render(&dom)
    }

    fn offline() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    #[test]
    fn the_screen_has_its_own_route_and_wakes_on_topic_relay_claim_and_agreement_changes() {
        let route = crate::Route::ClientRelay {
            topic_id: topic().to_string(),
        };
        assert_eq!(
            route.to_string(),
            "/topics/00000000-0000-0000-0000-000000000007/client-relay"
        );
        assert_eq!(route.to_string(), client_relay_href(topic()));
        assert_eq!(
            client_statement_href(topic(), 3),
            "/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-3"
        );
        // Claims and the decision are candidates a recorder can mark.
        assert_eq!(
            CLIENT_RELAY_KINDS,
            &[
                ChangeKind::Topic,
                ChangeKind::ClientRelay,
                ChangeKind::Claim,
                ChangeKind::Agreement
            ]
        );
    }

    #[test]
    fn an_empty_relay_states_the_boundary_offers_the_question_and_opinion_forms_and_lists_nothing()
    {
        let html = render_records(relay(vec![]));
        assert_in_order(
            &html,
            &[
                "<p>Topic v4 · Read at 1970-01-01 00:00:05 UTC</p>",
                &format!("<p id=\"client-relay-boundary\">{}</p>", esc(BOUNDARY)),
                "<p id=\"client-relay-context-boundary\">The no-change rule above applies to answers with no records marked as changed. Marking a record changes the existing context and can open reconsideration of official content.</p>",
                "<section id=\"client-questions\" aria-labelledby=\"client-questions-heading\"",
                "<h2 id=\"client-questions-heading\" class=\"text-doc-h3\">Client questions and answers</h2>",
                "<details",
                "<summary>Add a question for the client</summary>",
                &format!("<p id=\"client-question-help\">{POSE_HELP}</p>"),
                "<form aria-label=\"Add a question for the client\" aria-describedby=\"client-question-help\"",
                "Question for the client<textarea",
                "<button type=\"submit\"",
                "Save question</button>",
                "</details>",
                "<p id=\"client-questions-none\">No client questions in this topic yet.</p></section>",
                // The opinions follow the questions.
                "<section id=\"client-opinions\" aria-labelledby=\"client-opinions-heading\"",
                "<h2 id=\"client-opinions-heading\" class=\"text-doc-h3\">Client opinions</h2>",
                "<details",
                "<summary>Record a client opinion</summary>",
                &format!("<p id=\"client-opinion-help\">{OPINION_HELP}</p>"),
                "<form aria-label=\"Record a client opinion\" aria-describedby=\"client-opinion-help\"",
                &format!("{}<textarea", esc(QUOTE)),
                "Who said it (client side)<input",
                "Channel<select",
                "Said on (UTC date)<input",
                "<fieldset id=\"client-opinion-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-opinion-changes-help\">",
                &format!("<legend>{}</legend>", esc(CHANGES_LEGEND)),
                &format!("<p id=\"client-opinion-changes-help\">{}</p>", esc(CHANGES_HELP)),
                &format!("<p id=\"client-opinion-changes-none\">{NO_CANDIDATES}</p>"),
                "</fieldset>",
                "<button type=\"submit\"",
                "Record opinion</button>",
                "</details>",
                "<p id=\"client-opinions-none\">No client opinions in this topic yet.</p></section>",
            ],
        );
        for absent in [
            "<ol",
            "client-question-1",
            "client-statement-",
            "data-record-kind",
            "<blockquote",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
        assert_eq!(
            OPINION_HELP,
            "Record what the client said on their own, not as an answer to a kept question, in their own words. Your handle is shown as the recorder, and the record is visible to every topic member. The client has no account here: who said it is display text."
        );
        assert_eq!(NO_OPINIONS, "No client opinions in this topic yet.");
    }

    #[test]
    fn a_question_without_an_answer_carries_the_team_question_and_no_answer_labels() {
        let html = render_question(question(1, vec![]));
        let id = "client-question-1";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-question-status=\"no_answer_recorded\""),
                &format!("<p id=\"{id}-kind\" data-record-kind=\"team_question\">Team question (written by the team)</p>"),
                "<h3 class=\"font-semibold\">Question 1</h3>",
                &format!("<p id=\"{id}-text\" class=\"whitespace-pre-wrap\">Does the pilot include folder 1?\nPlease confirm.</p>"),
                &format!("<p id=\"{id}-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>"),
                &format!("<p id=\"{id}-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p>"),
                "<details",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                &format!("<p id=\"{id}-answer-help\">{ANSWER_HELP}</p>"),
                "<form aria-label=\"Record the client",
                &format!("answer to question 1\" aria-describedby=\"{id}-answer-help\""),
                &format!("{}<textarea", esc(QUOTE)),
                "Who said it (client side)<input",
                "Channel<select",
                "Choose explicitly</option>",
                "Meeting</option>",
                "Phone or video call</option>",
                "Email</option>",
                "Chat or message</option>",
                "Other channel</option>",
                "Said on (UTC date)<input",
                "<button type=\"submit\"",
                "Record answer</button>",
                "</details></li>",
            ],
        );
        for absent in [
            "client-question-1-answers",
            "client-statement-",
            "client_answer",
            CLIENT_ANSWER,
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn an_answered_question_lists_each_verbatim_answer_with_its_source_and_recorder() {
        let html = render_question(question(1, vec![answer(1), answer(3)]));
        assert_in_order(
            &html,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<p id=\"client-question-1-kind\" data-record-kind=\"team_question\">Team question (written by the team)</p>",
                "<p id=\"client-question-1-by\">Written by consultant at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
                "<ul id=\"client-question-1-answers\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-1-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>",
                "<p id=\"client-statement-1-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
                "<p id=\"client-statement-1-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
                "<p id=\"client-statement-1-context\">Not marked as changing the existing context.</p>",
                // Every statement ends with the team's interpretations of it.
                &no_interpretation(1),
                // Answers in the order they were recorded, as read.
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-3-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>",
                "</li></ul>",
                // Another answer can still be recorded.
                "<summary>Record the client",
            ],
        );
        for absent in ["client-question-1-status", "no_answer_recorded", NO_ANSWER] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);

        for (channel, text) in [
            (ClientChannelWire::Meeting, "Meeting"),
            (ClientChannelWire::Call, "Phone or video call"),
            (ClientChannelWire::Email, "Email"),
            (ClientChannelWire::Message, "Chat or message"),
            (ClientChannelWire::Other, "Other channel"),
        ] {
            let mut said = answer(1);
            said.channel = channel;
            let html = render_question(question(1, vec![said]));
            assert!(
                html.contains(&format!(
                    "Said by Ms. Han, client PM · {text} · said on 1970-01-02 UTC</p>"
                )),
                "{text}: {html}"
            );
        }
    }

    #[test]
    fn questions_keep_the_read_order_newest_first() {
        let html = render_records(relay(vec![
            question(2, vec![]),
            question(1, vec![answer(1)]),
        ]));
        assert_in_order(
            &html,
            &[
                "<summary>Add a question for the client</summary>",
                "<ol id=\"client-questions-list\"",
                "<li id=\"client-question-2\" data-question-status=\"no_answer_recorded\"",
                "<p id=\"client-question-2-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p>",
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "</ol></section>",
            ],
        );
        assert!(!html.contains("client-questions-none"), "{html}");
        assert!(!html.contains("client-question-1-status"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
        assert_eq!(
            posed_text(&result(2, None)),
            "Question 2 saved. No client answer is recorded yet."
        );
        assert_eq!(
            answered_text(&result(1, Some(3))),
            "Client answer recorded for question 1 as statement 3."
        );
        let mut marked = result(1, Some(3));
        marked.context_topic_version = Some(6);
        assert_eq!(
            answered_text(&marked),
            "Client answer recorded for question 1 as statement 3. It changed the existing context at Topic v6."
        );
        for (message, expected) in [
            (crate::command::CONFLICT, Some(CONFLICT_TEXT)),
            ("not found", Some("Topic unavailable")),
            ("Topic workbench unavailable", None),
            ("unavailable", None),
            (
                "There is no such client question in this topic.",
                Some("There is no such client question in this topic."),
            ),
            (
                "The date the client said it cannot be later than today.",
                Some("The date the client said it cannot be later than today."),
            ),
            (
                "Remove control characters from the question.",
                Some("Remove control characters from the question."),
            ),
        ] {
            assert_eq!(
                failure_text(&failure(&ServerFnError::new(message))).as_deref(),
                expected,
                "{message}"
            );
        }
        assert_eq!(failure(&offline()), Failure::Unknown);
        assert_eq!(
            CONFLICT_TEXT,
            "Not recorded: the topic or the client relay changed. Reload the client relay and try again."
        );
        assert_eq!(
            UNKNOWN_TEXT,
            "Outcome unknown. Reload the client relay before trying again."
        );
    }

    #[test]
    fn result_and_failure_lines_appear_only_after_an_action() {
        let mut dom = records_dom(relay(vec![]));
        let mounted = probe(&mut dom);
        let pose = dom.in_runtime(|| *mounted.pose.peek()).expect("mounted");
        assert_quiet(&dioxus_ssr::render(&dom));
        dom.in_runtime(|| pose.report(true, posed_text(&result(1, None))));
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("<p id=\"client-question-result\" role=\"status\" tabindex=\"-1\">Question 1 saved. No client answer is recorded yet.</p>"), "{html}");
        dom.in_runtime(|| {
            pose.sending();
            assert_eq!(
                pose.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"client-question-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(
            !html.contains("-recovery"),
            "a conflict has no recovery: {html}"
        );

        let mut dom = question_dom(question(1, vec![]));
        let probe = probe(&mut dom);
        let answer = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        assert_quiet(&dioxus_ssr::render(&dom));
        dom.in_runtime(|| answer.report(true, answered_text(&result(1, Some(1)))));
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("<p id=\"client-answer-1-result\" role=\"status\" tabindex=\"-1\">Client answer recorded for question 1 as statement 1.</p></li>"), "{html}");
        dom.in_runtime(|| {
            answer.sending();
            let rejected = "There is no such client question in this topic.";
            assert_eq!(answer.settle(Err(ServerFnError::new(rejected))), None);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("<p id=\"client-answer-1-error\" role=\"alert\">There is no such client question in this topic.</p></li>"), "{html}");
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(!html.contains("-recovery"), "{html}");
    }

    #[test]
    fn an_unknown_question_shows_only_its_recovery_and_a_reload_keeps_the_exact_request() {
        let mut dom = records_dom(relay(vec![]));
        let probe = probe(&mut dom);
        let pose = dom.in_runtime(|| *probe.pose.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = pose.retry;
            let sent = retry
                .write()
                .submit(0, |_| pose_request("Does it include folders?"));
            pose.sending();
            assert_eq!(pose.settle(Err(offline())), None);
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        assert!(sent.is_some());
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<h2 id=\"client-questions-heading\"",
                &format!("<p id=\"client-question-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"client-question-recovery-reason\">{}</p>", POSE_RECOVERY.reason),
                "<button id=\"client-question-recovery\" type=\"button\"",
                "aria-describedby=\"client-question-recovery-reason\"",
                "Save question again to confirm</button>",
                "<p id=\"client-questions-none\">",
            ],
        );
        let questions_html = html
            .split_once("<section id=\"client-opinions\"")
            .expect("the independent opinions section remains mounted")
            .0;
        assert!(
            html.contains("<summary>Record a client opinion</summary>"),
            "{html}"
        );
        for absent in ["<form", "<details", POSE_FORM] {
            assert!(
                !questions_html.contains(absent),
                "the form is hidden meanwhile: {html}"
            );
        }
        dom.in_runtime(|| {
            assert_eq!(
                pose.retry.read().request,
                sent,
                "a reload keeps the exact request"
            );
            assert_eq!(pose.recover(), sent, "the exact retained request");
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Confirming question…</button>"), "{html}");
        let questions_html = html
            .split_once("<section id=\"client-opinions\"")
            .expect("the independent opinions section remains mounted")
            .0;
        assert!(!questions_html.contains("<form"), "{html}");
        dom.in_runtime(|| {
            assert_eq!(
                pose.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            assert!(pose.retry.read().conflicted);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"client-question-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(!html.contains("client-question-recovery"), "{html}");
        assert!(
            html.contains("<summary>Add a question for the client</summary>"),
            "{html}"
        );
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_a_new_question_command() {
        let mut dom = records_dom(relay(vec![]));
        let probe = probe(&mut dom);
        let pose = dom.in_runtime(|| *probe.pose.peek()).expect("mounted");
        let first = dom.in_runtime(|| {
            let mut retry = pose.retry;
            let first = retry
                .write()
                .submit(0, |_| pose_request("Q"))
                .expect("sent");
            assert_eq!(
                pose.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            // Without a reload the same input keeps its command id.
            let again = retry
                .write()
                .submit(0, |_| pose_request("Q"))
                .expect("sent");
            assert_eq!(again, first);
            assert_eq!(
                pose.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
            first
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = pose.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry
                .write()
                .submit(0, |_| pose_request("Q"))
                .expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
    }

    #[test]
    fn an_unknown_answer_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
        let mut dom = question_dom(question(1, vec![]));
        let probe = probe(&mut dom);
        let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = answer_controller.retry;
            let sent = retry
                .write()
                .submit(0, |_| answer_request("Yes, all folders."));
            answer_controller.sending();
            assert_eq!(answer_controller.settle(Err(offline())), None);
            // The lost request was committed: a live re-read shows its
            // answer, then the viewer reloads.
            let mut live = probe.live;
            live.set(Some(question(1, vec![answer(1)])));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        assert!(sent.is_some());
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "</ul>",
                &format!("<p id=\"client-answer-1-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"client-answer-1-recovery-reason\">{}</p>", ANSWER_RECOVERY.reason),
                "<button id=\"client-answer-1-recovery\" type=\"button\"",
                "aria-describedby=\"client-answer-1-recovery-reason\"",
                "Record answer again to confirm</button>",
                "</li></ol>",
            ],
        );
        // The answer form; the statement keeps its own commands.
        for absent in ["client-question-1-answer-help", "client-answer-1-changes"] {
            assert!(
                !html.contains(absent),
                "the form is hidden meanwhile: {html}"
            );
        }
        dom.in_runtime(|| {
            assert_eq!(
                answer_controller.retry.read().request,
                sent,
                "a live update and a reload keep the exact request"
            );
            assert_eq!(
                answer_controller.recover(),
                sent,
                "the exact retained request"
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Confirming answer…</button>"), "{html}");
        assert!(!html.contains("client-question-1-answer-help"), "{html}");
        dom.in_runtime(|| {
            let confirmed = answer_controller
                .settle(Ok(result(1, Some(1))))
                .expect("confirmed");
            answer_controller.report(true, answered_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(!html.contains("client-answer-1-error"), "{html}");
        assert!(html.contains("<p id=\"client-answer-1-result\" role=\"status\" tabindex=\"-1\">Client answer recorded for question 1 as statement 1.</p></li>"), "{html}");
        assert!(html.contains("<summary>Record the client"), "{html}");
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_a_new_answer_command() {
        let mut dom = question_dom(question(1, vec![]));
        let probe = probe(&mut dom);
        let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        let first = dom.in_runtime(|| {
            let mut retry = answer_controller.retry;
            let first = retry
                .write()
                .submit(0, |_| answer_request("Yes"))
                .expect("sent");
            assert_eq!(answer_controller.settle(Err(offline())), None);
            // While the outcome is unknown the form cannot send another request.
            assert_eq!(retry.write().submit(0, |_| answer_request("No")), None);
            let mut reload = probe.reload;
            reload += 1;
            first
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(answer_controller.retry.read().request, Some(first.clone()));
            assert_eq!(answer_controller.recover(), Some(first.clone()));
            assert_eq!(
                answer_controller.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = answer_controller.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry
                .write()
                .submit(0, |_| answer_request("Yes"))
                .expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
    }

    #[test]
    fn client_validation_uses_the_server_limits_and_wording() {
        let pose = |text: &str| validate_question(&Fields::from([(QUESTION.into(), text.into())]));
        assert_eq!(
            pose("  Does it\ninclude folders? "),
            Ok("Does it\ninclude folders?".into())
        );
        let long = "x".repeat(1001);
        for (text, message) in [
            ("   ", "Enter the question for the client."),
            (
                "Line\u{7}bell",
                "Remove control characters from the question.",
            ),
            (
                "Tab\tinside",
                "Remove control characters from the question.",
            ),
            (
                long.as_str(),
                "Keep the question to 1000 characters or fewer.",
            ),
        ] {
            assert_eq!(
                pose(text),
                Err(Fields::from([(QUESTION.into(), message.into())])),
                "{text}"
            );
        }
        assert!(pose(&"x".repeat(1000)).is_ok());

        let answer = |quote: &str, speaker: &str, channel: Option<&str>, date: &str| {
            let mut fields = Fields::from([
                (QUOTE.into(), quote.into()),
                (SPEAKER.into(), speaker.into()),
                (SAID_ON.into(), date.into()),
            ]);
            if let Some(channel) = channel {
                fields.insert(CHANNEL.into(), channel.into());
            }
            validate_answer(&fields, &ClientContextCandidatesWire::default())
        };
        assert_eq!(
            answer(
                " Yes,\nall folders ",
                " Ms. Han ",
                Some("email"),
                " 2025-11-03 "
            ),
            Ok(AnswerInput {
                quote: "Yes,\nall folders".into(),
                speaker: "Ms. Han".into(),
                channel: ClientChannelWire::Email,
                source_time_micros: 1_762_128_000_000_000,
                changes: vec![],
            })
        );
        assert_eq!(
            answer("", "Ms.\nHan", None, ""),
            Err(Fields::from([
                (QUOTE.into(), "Enter the client's words.".into()),
                (
                    SPEAKER.into(),
                    "Remove control characters and line breaks from who said it.".into()
                ),
                (CHANNEL.into(), "Choose the channel.".into()),
                (
                    SAID_ON.into(),
                    "Enter the date the client said it as YYYY-MM-DD.".into()
                ),
            ]))
        );
        assert_eq!(
            answer("Bell\u{7}", &"y".repeat(121), Some("fax"), "2025-02-30"),
            Err(Fields::from([
                (
                    QUOTE.into(),
                    "Remove control characters from the client's words.".into()
                ),
                (
                    SPEAKER.into(),
                    "Keep who said it to 120 characters or fewer.".into()
                ),
                (CHANNEL.into(), "Choose the channel.".into()),
                (
                    SAID_ON.into(),
                    "Enter the date the client said it as YYYY-MM-DD.".into()
                ),
            ]))
        );
        assert_eq!(
            answer(&"x".repeat(4001), "  ", Some("meeting"), "2025-1-3"),
            Err(Fields::from([
                (
                    QUOTE.into(),
                    "Keep the client's words to 4000 characters or fewer.".into()
                ),
                (SPEAKER.into(), "Enter who said it.".into()),
                (
                    SAID_ON.into(),
                    "Enter the date the client said it as YYYY-MM-DD.".into()
                ),
            ]))
        );
        assert_eq!(
            answer(
                &"x".repeat(4000),
                &"y".repeat(120),
                Some("other"),
                "1970-01-01"
            )
            .map(|input| (input.channel, input.source_time_micros)),
            Ok((ClientChannelWire::Other, 0))
        );
        for channel in CHANNELS {
            assert_eq!(channel_of(channel_value(&channel)), Some(channel));
        }
        assert_eq!(channel_of(""), None);
    }

    #[test]
    fn original_boundary_controls_are_rejected_before_form_commands_can_be_built() {
        let valid_answer = Fields::from([
            (QUOTE.into(), "The client's words".into()),
            (SPEAKER.into(), "Ms. Han".into()),
            (CHANNEL.into(), "email".into()),
            (SAID_ON.into(), "2025-11-03".into()),
        ]);
        for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}'] {
            for value in [format!("{control}Text"), format!("Text{control}")] {
                assert_eq!(
                    validate_question(&Fields::from([(QUESTION.into(), value.clone())])),
                    Err(Fields::from([(
                        QUESTION.into(),
                        "Remove control characters from the question.".into(),
                    )])),
                    "question {value:?}"
                );
                for (field, wording) in [
                    (QUOTE, "Remove control characters from the client's words."),
                    (
                        SPEAKER,
                        "Remove control characters and line breaks from who said it.",
                    ),
                ] {
                    let mut fields = valid_answer.clone();
                    fields.insert(field.into(), value.clone());
                    assert_eq!(
                        validate_answer(&fields, &ClientContextCandidatesWire::default()),
                        Err(Fields::from([(field.into(), wording.into())])),
                        "{field}: {value:?}"
                    );
                }
            }
        }
        for speaker in ["\nMs. Han", "Ms. Han\n"] {
            let mut fields = valid_answer.clone();
            fields.insert(SPEAKER.into(), speaker.into());
            assert_eq!(
                validate_answer(&fields, &ClientContextCandidatesWire::default()),
                Err(Fields::from([(
                    SPEAKER.into(),
                    "Remove control characters and line breaks from who said it.".into(),
                )])),
                "{speaker:?}"
            );
        }
        assert_eq!(
            validate_question(&Fields::from([(QUESTION.into(), "\n Question \n".into())])),
            Ok("Question".into())
        );
        let mut fields = valid_answer;
        fields.insert(QUOTE.into(), "\n Client words \n".into());
        assert_eq!(
            validate_answer(&fields, &ClientContextCandidatesWire::default())
                .map(|answer| answer.quote),
            Ok("Client words".into())
        );
    }

    #[test]
    fn said_on_checks_bounded_ascii_shape_before_numeric_conversion() {
        for invalid_date in [
            "9223372036854775807-03-01",
            "9223372036854775807-01-01",
            "-9223372036854775808-01-01",
            "10000-01-01",
            "２０２５-11-03",
            "2025-٠١-03",
            "2025-1-03",
            "2025-11-3",
            "2025-02-30",
            "2025-11-03junk",
            "2025-11-03-01",
        ] {
            let fields = Fields::from([
                (QUOTE.into(), "The client's words".into()),
                (SPEAKER.into(), "Ms. Han".into()),
                (CHANNEL.into(), "email".into()),
                (SAID_ON.into(), invalid_date.into()),
            ]);
            assert_eq!(
                validate_answer(&fields, &ClientContextCandidatesWire::default()),
                Err(Fields::from([(SAID_ON.into(), DATE_FORMAT.into())])),
                "{invalid_date:?}"
            );
        }
        for valid_date in ["0000-03-01", "1970-01-01", "2024-02-29", "9999-12-31"] {
            let midnight = said_on(valid_date).expect("bounded valid calendar date");
            assert_eq!(midnight.rem_euclid(86_400_000_000), 0);
            assert_eq!(utc_date(midnight), format!("{valid_date} UTC"));
        }
    }

    #[test]
    fn the_answer_form_offers_optional_marks_after_the_date_and_says_when_there_is_nothing_to_mark()
    {
        let html = render_question(question(1, vec![]));
        let id = "client-answer-1-changes";
        assert_in_order(
            &html,
            &[
                "Said on (UTC date)<input",
                &format!("<fieldset id=\"{id}\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"{id}-help\">"),
                &format!("<legend>{}</legend>", esc(CHANGES_LEGEND)),
                &format!("<p id=\"{id}-help\">{}</p>", esc(CHANGES_HELP)),
                &format!("<p id=\"{id}-none\">{NO_CANDIDATES}</p>"),
                "</fieldset>",
                "<button type=\"submit\"",
                "Record answer</button>",
            ],
        );
        assert!(!html.contains("type=\"checkbox\""), "{html}");
        assert!(!html.contains(&format!("{id}-error")), "{html}");
        assert_quiet(&html);
        assert_eq!(CHANGES_LEGEND, "What the client's words change (optional)");
        assert_eq!(
            CHANGES_HELP,
            "Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing."
        );
        assert_eq!(
            NO_CANDIDATES,
            "This topic has no claims, invariants or decision to mark yet."
        );
    }

    #[test]
    fn candidates_are_checkboxes_named_by_their_record_in_claim_invariant_decision_order() {
        let html = render_question_with(question(1, vec![]), targets());
        assert_in_order(
            &html,
            &[
                "<fieldset id=\"client-answer-1-changes\"",
                "<p id=\"client-answer-1-changes-help\">",
                "<ul><li><label class=\"block\"><input type=\"checkbox\"",
                &format!(
                    "{}</label></li>",
                    claim_label("Folders are archived monthly", "Conditional assumption")
                ),
                "<li><label class=\"block\"><input type=\"checkbox\"",
                &format!(
                    "{}</label></li>",
                    claim_label("Only the pilot team uses it", "Uncertainty")
                ),
                "<li><label class=\"block\"><input type=\"checkbox\"",
                "Invariant: “Keep an audit trail” (v3)</label></li>",
                "<li><label class=\"block\"><input type=\"checkbox\"",
                "Decision wording v2: “Archive every folder”</label></li></ul>",
                "</fieldset>",
                "Record answer</button>",
            ],
        );
        assert_eq!(html.matches("type=\"checkbox\"").count(), 4, "{html}");
        assert!(!html.contains("client-answer-1-changes-none"), "{html}");
        // Candidates are addressed by their text: no identifier reaches the DOM.
        assert_quiet(&html);
    }

    #[test]
    fn statements_say_whether_they_were_marked_and_a_marked_one_lists_its_records_and_links_to_s09()
    {
        let html = render_question(question(1, vec![answer(1), marked_answer(2)]));
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-1-recorder\">",
                &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<li id=\"client-statement-2\" data-record-kind=\"client_answer\" data-context-change=\"marked\"",
                "<blockquote id=\"client-statement-2-quote\"",
                "<p id=\"client-statement-2-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
                "<p id=\"client-statement-2-context\">Changed the existing context at Topic v5. Marked as changed:</p>",
                "<ul id=\"client-statement-2-targets\"><li>Claim: “Folders are archived monthly” (v1)</li><li>Invariant: “Keep an audit trail” (v3)</li><li>Decision wording v2: “Archive every folder”</li></ul>",
                "<a id=\"client-statement-2-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\">Review the impact (S-09)</a>",
                &no_interpretation(2),
            ],
        );
        for absent in [
            "client-statement-1-targets",
            "client-statement-1-impact",
            "Marked as changed:</p><p",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_eq!(html.matches("data-context-change=").count(), 2, "{html}");
        assert_eq!(NOT_MARKED, "Not marked as changing the existing context.");
        // The only identifier is the topic's, in the S-09 link.
        let mut rest = html.as_str();
        while let Some(at) = rest.find("00000000-") {
            assert_eq!(&rest[at..at + 36], topic().to_string(), "{html}");
            rest = &rest[at + 36..];
        }
    }

    #[test]
    fn marks_go_in_candidate_order_at_the_versions_on_screen_and_at_most_eight() {
        let read = targets();
        let keys: Vec<String> = candidates(&read)
            .into_iter()
            .map(|candidate| candidate.key)
            .collect();
        assert_eq!(keys.len(), 4);
        // Checked in any order, sent claims, then invariants, then the decision.
        let fields = checked(&[keys[3].as_str(), keys[1].as_str(), keys[2].as_str()]);
        assert_eq!(
            validate_answer(&fields, &read).map(|input| input.changes),
            Ok(vec![
                ClientContextMarkWire::Claim {
                    claim_id: Uuid::from_u128(11),
                    version: 2
                },
                ClientContextMarkWire::Invariant {
                    invariant_id: Uuid::from_u128(20),
                    version: 3
                },
                ClientContextMarkWire::Decision { wording_version: 2 },
            ])
        );
        // Nothing checked: the request has no marks.
        assert_eq!(
            validate_answer(&checked(&[]), &read).map(|input| input.changes),
            Ok(vec![])
        );
        // A live re-read at a newer version keeps the box checked and sends
        // the version now on screen.
        let mut reviewed = read.clone();
        reviewed.claims[1].version = 3;
        reviewed.claims[1].state = "Verified fact".into();
        assert_eq!(
            validate_answer(&checked(&[keys[1].as_str()]), &reviewed).map(|input| input.changes),
            Ok(vec![ClientContextMarkWire::Claim {
                claim_id: Uuid::from_u128(11),
                version: 3
            }])
        );
        // Nine checked: the server's wording, under the marks.
        let nine = ClientContextCandidatesWire {
            claims: (0..8_u128)
                .map(|n| ClientClaimCandidateWire {
                    claim_id: Uuid::from_u128(100 + n),
                    version: 1,
                    text: format!("Claim {n}"),
                    state: "Uncertainty".into(),
                })
                .collect(),
            invariants: vec![],
            decision: read.decision.clone(),
        };
        let all: Vec<String> = candidates(&nine)
            .into_iter()
            .map(|candidate| candidate.key)
            .collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        assert_eq!(all.len(), 9);
        assert_eq!(
            validate_answer(&checked(&all), &nine),
            Err(Fields::from([(CHANGES.into(), TOO_MANY_MARKS.into())]))
        );
        assert_eq!(
            validate_answer(&checked(&all[..8]), &nine).map(|input| input.changes.len()),
            Ok(8)
        );
        assert_eq!(
            TOO_MANY_MARKS,
            "Mark at most 8 records the client's words change."
        );
    }

    #[test]
    fn too_many_marks_show_their_error_under_the_marks() {
        let mut dom = question_dom_with(question(1, vec![]), targets());
        let probe = probe(&mut dom);
        let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        dom.in_runtime(|| {
            let mut errors = answer_controller.errors;
            errors.set(Fields::from([(CHANGES.into(), TOO_MANY_MARKS.into())]));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<fieldset id=\"client-answer-1-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-answer-1-changes-help client-answer-1-changes-error\">",
                "Decision wording v2: “Archive every folder”</label></li></ul>",
                &format!(
                    "<p id=\"client-answer-1-changes-error\">{}</p>",
                    esc(TOO_MANY_MARKS)
                ),
                "</fieldset>",
                "Record answer</button>",
            ],
        );
    }

    #[test]
    fn an_unknown_marked_answer_keeps_its_exact_request_through_live_candidate_changes_and_a_reload(
    ) {
        let mut dom = question_dom_with(question(1, vec![]), targets());
        let probe = probe(&mut dom);
        let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        let mut request = answer_request("Yes, all folders.");
        request.changes = vec![
            ClientContextMarkWire::Claim {
                claim_id: Uuid::from_u128(10),
                version: 1,
            },
            ClientContextMarkWire::Decision { wording_version: 2 },
        ];
        let sent = dom.in_runtime(|| {
            let mut retry = answer_controller.retry;
            let sent = retry.write().submit(0, |_| request.clone());
            answer_controller.sending();
            assert_eq!(answer_controller.settle(Err(offline())), None);
            // It was committed: live re-reads show the marked statement and
            // newer candidates, then the viewer reloads.
            let mut live = probe.live;
            live.set(Some(question(1, vec![marked_answer(1)])));
            let mut newer = targets();
            newer.claims[0].version = 2;
            newer.decision = Some(ClientDecisionCandidateWire {
                wording_version: 3,
                text: "Archive old folders".into(),
            });
            let mut live_targets = probe.live_targets;
            live_targets.set(Some(newer));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        assert_eq!(sent.changes, request.changes);
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"marked\"",
                "</ul>",
                &format!("<p id=\"client-answer-1-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "<button id=\"client-answer-1-recovery\" type=\"button\"",
                "Record answer again to confirm</button>",
            ],
        );
        // Only the recovery: no answer form, no marks to change meanwhile.
        for absent in ["client-question-1-answer-help", "client-answer-1-changes"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        dom.in_runtime(|| {
            assert_eq!(
                answer_controller.retry.read().request,
                Some(sent.clone()),
                "live updates and a reload keep the exact request with its marks"
            );
            assert_eq!(
                answer_controller.recover(),
                Some(sent.clone()),
                "the recovery resends it unchanged"
            );
        });
    }

    fn opinion_request(quote: &str) -> RecordClientOpinionWire {
        RecordClientOpinionWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            quote: quote.into(),
            speaker: "Mr. Lee".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 0,
            changes: vec![],
        }
    }

    fn opinion_result(
        statement: u64,
        context_topic_version: Option<u64>,
    ) -> ClientOpinionResultWire {
        ClientOpinionResultWire {
            statement,
            cursor: "c".into(),
            context_topic_version,
        }
    }

    #[test]
    fn opinions_are_listed_newest_first_with_their_own_label_after_the_questions() {
        let mut data = relay(vec![question(1, vec![answer(1)])]);
        data.opinions = vec![opinion(4), opinion(2)];
        let html = render_records(data);
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "</ol></section>",
                "<section id=\"client-opinions\" aria-labelledby=\"client-opinions-heading\"",
                "<summary>Record a client opinion</summary>",
                "Record opinion</button>",
                "<ol id=\"client-opinions-list\" class=\"mt-4 flex flex-col gap-4\">",
                "<li id=\"client-statement-4\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-4-kind\">Client opinion (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-4-quote\" class=\"whitespace-pre-wrap\">Opinion 4: weekly is too slow.</blockquote>",
                "<p id=\"client-statement-4-source\">Said by Mr. Lee, client lead · Meeting · said on 1970-01-03 UTC</p>",
                "<p id=\"client-statement-4-recorder\">Recorded by consultant at Topic v4 · 1970-01-01 00:00:04 UTC</p>",
                &format!("<p id=\"client-statement-4-context\">{NOT_MARKED}</p>"),
                &no_interpretation(4),
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                &no_interpretation(2),
                "</ol></section>",
            ],
        );
        assert!(!html.contains("client-opinions-none"), "{html}");
        assert_eq!(
            html.matches("data-record-kind=\"client_opinion\"").count(),
            2
        );
        assert_eq!(
            html.matches("data-record-kind=\"client_answer\"").count(),
            1
        );
        assert_eq!(
            CLIENT_OPINION,
            "Client opinion (client statement, verbatim)"
        );
        assert_quiet(&html);
    }

    #[test]
    fn interpretations_list_each_citing_claim_apart_from_the_clients_words_and_link_to_s02() {
        let mut said = answer(1);
        said.interpretations = vec![
            interpretation(10, "Conditional assumption", "owner"),
            interpretation(11, "Uncertainty", "a former member"),
        ];
        let html = render_question(question(1, vec![said, answer(3)]));
        let id = "client-statement-1-interpretation";
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<blockquote id=\"client-statement-1-quote\"",
                &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p>"),
                "<h4 id=\"client-statement-1-interpretations-heading\" class=\"mt-3 font-semibold\">Team interpretations</h4>",
                "<ul id=\"client-statement-1-interpretations\" class=\"mt-2 flex flex-col gap-2\">",
                &format!("<li id=\"{id}-1\" data-record-kind=\"team_interpretation\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-1-label\">Team interpretation (written by the team, not a client statement)</p>"),
                &format!("<p id=\"{id}-1-text\" class=\"whitespace-pre-wrap\">Claim 10 reads it as\na monthly need.</p>"),
                &format!("<p id=\"{id}-1-by\">Conditional assumption · Written by owner · claim v2</p>"),
                &format!("<a id=\"{id}-1-claim\" class=\"block underline\" href=\"/topic/00000000-0000-0000-0000-000000000007#claim-00000000-0000-0000-0000-00000000000a\">Open the claim (S-02)</a></li>"),
                &format!("<li id=\"{id}-2\" data-record-kind=\"team_interpretation\""),
                &format!("<p id=\"{id}-2-label\">Team interpretation (written by the team, not a client statement)</p>"),
                &format!("<p id=\"{id}-2-text\" class=\"whitespace-pre-wrap\">Claim 11 reads it as\na monthly need.</p>"),
                &format!("<p id=\"{id}-2-by\">Uncertainty · Written by a former member · claim v2</p>"),
                &format!("<a id=\"{id}-2-claim\" class=\"block underline\" href=\"/topic/00000000-0000-0000-0000-000000000007#claim-00000000-0000-0000-0000-00000000000b\">Open the claim (S-02)</a></li></ul>"),
                // A statement no claim cites says so.
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\"",
                &no_interpretation(3),
            ],
        );
        assert!(
            !html.contains("client-statement-1-interpretations-none"),
            "{html}"
        );
        assert_eq!(
            html.matches("data-record-kind=\"team_interpretation\"")
                .count(),
            2
        );
        assert!(!html.contains("<article"), "{html}");
        // The only identifiers are the topic's and the citing claims'.
        let allowed = [topic(), Uuid::from_u128(10), Uuid::from_u128(11)].map(|id| id.to_string());
        let mut rest = html.as_str();
        while let Some(at) = rest.find("00000000-") {
            assert!(allowed.contains(&rest[at..at + 36].to_owned()), "{html}");
            rest = &rest[at + 36..];
        }
        assert_eq!(
            TEAM_INTERPRETATION,
            "Team interpretation (written by the team, not a client statement)"
        );
        assert_eq!(NO_INTERPRETATION, "No team interpretation recorded");
    }

    #[test]
    fn an_opinion_shows_its_interpretations_and_its_marks_like_an_answer() {
        let mut said = opinion(2);
        said.interpretations = vec![interpretation(10, "Uncertainty", "observer")];
        said.context_change = marked_answer(2).context_change;
        let mut data = relay(vec![]);
        data.opinions = vec![said];
        let html = render_records(data);
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"marked\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                "<p id=\"client-statement-2-context\">Changed the existing context at Topic v5. Marked as changed:</p>",
                "<ul id=\"client-statement-2-targets\">",
                "<a id=\"client-statement-2-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\">Review the impact (S-09)</a>",
                "<h4 id=\"client-statement-2-interpretations-heading\"",
                "<ul id=\"client-statement-2-interpretations\"",
                "<p id=\"client-statement-2-interpretation-1-by\">Uncertainty · Written by observer · claim v2</p>",
                "</li></ul>",
                // The statement ends with its own commands.
                "<summary>Correct this record</summary>",
                "<summary>Record what the client said later</summary>",
                "</details></li></ol></section>",
            ],
        );
        assert!(
            !html.contains("client-statement-2-interpretations-none"),
            "{html}"
        );
        assert!(!html.contains("<article"), "{html}");
    }

    #[test]
    fn an_opinion_result_says_its_statement_and_any_context_change() {
        assert_eq!(
            opinion_text(&opinion_result(2, None)),
            "Client opinion recorded as statement 2."
        );
        assert_eq!(
            opinion_text(&opinion_result(2, Some(6))),
            "Client opinion recorded as statement 2. It changed the existing context at Topic v6."
        );
        assert_eq!(
            OPINION_RECOVERY.reason,
            "Record opinion again to confirm sends your earlier request unchanged; it cannot record a second opinion."
        );
        assert_eq!(OPINION_RECOVERY.label, "Record opinion again to confirm");
        assert_eq!(OPINION_RECOVERY.busy, "Confirming opinion…");
    }

    #[test]
    fn opinion_result_and_failure_lines_appear_only_after_an_action() {
        let mut dom = records_dom(relay(vec![]));
        let probe = probe(&mut dom);
        let opinion = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
        assert_quiet(&dioxus_ssr::render(&dom));
        dom.in_runtime(|| opinion.report(true, opinion_text(&opinion_result(1, None))));
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<section id=\"client-opinions\"",
                "Record opinion</button>",
                "</details>",
                "<p id=\"client-opinion-result\" role=\"status\" tabindex=\"-1\">Client opinion recorded as statement 1.</p>",
                "<p id=\"client-opinions-none\">",
            ],
        );
        dom.in_runtime(|| {
            opinion.sending();
            let rejected = "The date the client said it cannot be later than today.";
            assert_eq!(opinion.settle(Err(ServerFnError::new(rejected))), None);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("<p id=\"client-opinion-error\" role=\"alert\">The date the client said it cannot be later than today.</p>"), "{html}");
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(!html.contains("-recovery"), "{html}");
        assert!(
            html.contains("<summary>Record a client opinion</summary>"),
            "{html}"
        );
    }

    #[test]
    fn an_unknown_opinion_shows_only_its_recovery_and_live_updates_and_a_reload_keep_the_exact_request(
    ) {
        let mut dom = records_dom(relay(vec![]));
        let probe = probe(&mut dom);
        let opinion_controller = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
        let mut request = opinion_request("Weekly is too slow.");
        request.changes = vec![ClientContextMarkWire::Claim {
            claim_id: Uuid::from_u128(10),
            version: 1,
        }];
        let sent = dom.in_runtime(|| {
            let mut retry = opinion_controller.retry;
            let sent = retry.write().submit(0, |_| request.clone());
            opinion_controller.sending();
            assert_eq!(opinion_controller.settle(Err(offline())), None);
            // While the outcome is unknown the form cannot send another request.
            assert_eq!(retry.write().submit(0, |_| opinion_request("Other")), None);
            // It was committed: a live re-read shows the opinion with newer
            // candidates, then the viewer reloads.
            let mut read = relay(vec![]);
            read.opinions = vec![opinion(1)];
            read.context_targets = targets();
            let mut live = probe.live_relay;
            live.set(Some(read));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        assert_eq!(sent.changes, request.changes);
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                // The question form is unaffected.
                "<summary>Add a question for the client</summary>",
                "<section id=\"client-opinions\"",
                "<h2 id=\"client-opinions-heading\" class=\"text-doc-h3\">Client opinions</h2>",
                &format!("<p id=\"client-opinion-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"client-opinion-recovery-reason\">{}</p>", OPINION_RECOVERY.reason),
                "<button id=\"client-opinion-recovery\" type=\"button\"",
                "aria-describedby=\"client-opinion-recovery-reason\"",
                "Record opinion again to confirm</button>",
                "<ol id=\"client-opinions-list\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_opinion\"",
            ],
        );
        for absent in [
            OPINION_FORM,
            "client-opinion-changes",
            "client-opinion-help",
        ] {
            assert!(
                !html.contains(absent),
                "the form is hidden meanwhile: {html}"
            );
        }
        dom.in_runtime(|| {
            assert_eq!(
                opinion_controller.retry.read().request,
                Some(sent.clone()),
                "live updates and a reload keep the exact request with its marks"
            );
            assert_eq!(
                opinion_controller.recover(),
                Some(sent.clone()),
                "the recovery resends it unchanged"
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Confirming opinion…</button>"), "{html}");
        assert!(!html.contains(OPINION_FORM), "{html}");
        dom.in_runtime(|| {
            let confirmed = opinion_controller
                .settle(Ok(opinion_result(1, Some(5))))
                .expect("confirmed");
            opinion_controller.report(true, opinion_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(!html.contains("client-opinion-error"), "{html}");
        assert!(html.contains("<p id=\"client-opinion-result\" role=\"status\" tabindex=\"-1\">Client opinion recorded as statement 1. It changed the existing context at Topic v5.</p>"), "{html}");
        assert!(
            html.contains("<summary>Record a client opinion</summary>"),
            "{html}"
        );
        dom.in_runtime(|| assert_eq!(opinion_controller.retry.read().request, None));
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_a_new_opinion_command() {
        let mut dom = records_dom(relay(vec![]));
        let probe = probe(&mut dom);
        let opinion_controller = dom.in_runtime(|| *probe.opinion.peek()).expect("mounted");
        let first = dom.in_runtime(|| {
            let mut retry = opinion_controller.retry;
            let first = retry
                .write()
                .submit(0, |_| opinion_request("Weekly"))
                .expect("sent");
            assert_eq!(opinion_controller.settle(Err(offline())), None);
            let mut reload = probe.reload;
            reload += 1;
            first
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(
                opinion_controller.retry.read().request,
                Some(first.clone()),
                "a reload keeps an unknown request"
            );
            assert_eq!(opinion_controller.recover(), Some(first.clone()));
            assert_eq!(
                opinion_controller.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("client-opinion-recovery"), "{html}");
        assert!(
            html.contains("<summary>Record a client opinion</summary>"),
            "{html}"
        );
        dom.in_runtime(|| {
            let mut retry = opinion_controller.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry
                .write()
                .submit(0, |_| opinion_request("Weekly"))
                .expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
    }

    /// The later form's disclosure; the correction help names the form too.
    const LATER_SUMMARY: &str = "<summary>Record what the client said later</summary>";

    fn wording(version: u64, quote: &str) -> ClientWordingWire {
        ClientWordingWire {
            version,
            quote: quote.into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 0,
        }
    }

    fn correction(
        version: u64,
        previous: &str,
        context_topic_version: Option<u64>,
    ) -> ClientCorrectionWire {
        ClientCorrectionWire {
            version,
            reason: format!("Misheard v{}.", version - 1),
            corrected_by: "owner".into(),
            corrected_at_micros: 6_000_000,
            context_topic_version,
            previous: wording(version - 1, previous),
        }
    }

    /// Answer 1 corrected twice: the correction to v2 advanced the context,
    /// the one to v3 did not.
    fn corrected_answer() -> ClientAnswerWire {
        let mut said = answer(1);
        said.corrections = vec![
            correction(2, "Yes, folder one.", Some(5)),
            correction(3, "Yes, folder 1.", None),
        ];
        said
    }

    fn correction_request(version: u64, quote: &str) -> CorrectClientStatementWire {
        CorrectClientStatementWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            statement: 1,
            version,
            quote: quote.into(),
            speaker: "Ms. Han, client PM".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 86_400_000_000,
            reason: "Misheard.".into(),
        }
    }

    fn later_request(quote: &str) -> SupersedeClientStatementWire {
        SupersedeClientStatementWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            supersedes: 1,
            quote: quote.into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Call,
            source_time_micros: 0,
            changes: vec![],
        }
    }

    fn corrected_result(context_topic_version: Option<u64>) -> ClientCorrectionResultWire {
        ClientCorrectionResultWire {
            statement: 1,
            version: 2,
            cursor: "c".into(),
            context_topic_version,
        }
    }

    fn later_result(context_topic_version: Option<u64>) -> ClientSupersessionResultWire {
        ClientSupersessionResultWire {
            statement: 2,
            supersedes: 1,
            cursor: "c".into(),
            context_topic_version,
        }
    }

    #[test]
    fn an_uncorrected_statement_keeps_its_records_and_ends_with_its_two_commands() {
        let html = render_statement(Statement::answer(&answer(1)));
        let id = "client-statement-1";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-kind\">Client answer (client statement, verbatim)</p><blockquote id=\"{id}-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>"),
                &format!("<p id=\"{id}-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p><p id=\"{id}-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<details",
                "<summary>Correct this record</summary>",
                &format!("<p id=\"{id}-correct-help\">"),
                "Only the member who recorded it (owner) can correct it.",
                &format!("<form aria-label=\"Correct this record\" aria-describedby=\"{id}-correct-help\""),
                "Client",
                "Who said it (client side)",
                "Channel",
                "Said on (UTC date)",
                "Reason for the correction",
                "Correct record</button>",
                "</details>",
                "<details",
                "<summary>Record what the client said later</summary>",
                &format!("<p id=\"{id}-later-help\">Record what the client said later that differs from statement 1. It becomes a new client statement that supersedes statement 1; statement 1 stays visible as what the client said earlier. Any topic member can record it.</p>"),
                &format!("<form aria-label=\"Record what the client said later\" aria-describedby=\"{id}-later-help\""),
                &format!("<fieldset id=\"{id}-later-changes\""),
                &format!("<p id=\"{id}-later-changes-none\">{NO_CANDIDATES}</p>"),
                "Record later statement</button>",
                "</details></li></ul>",
            ],
        );
        // Nothing about corrections or supersession, and no reason field in
        // the later form.
        for absent in [
            "-corrected",
            "-corrections",
            "-superseded",
            "-supersedes",
            "-stale",
            "data-statement-state=\"superseded\"",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_eq!(html.matches(REASON).count(), 1, "{html}");
        assert_quiet(&html);
        assert_eq!(
            correct_help("tracer_consultant"),
            "Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it (tracer_consultant) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use \"Record what the client said later\" instead."
        );
    }

    #[test]
    fn the_correction_form_starts_from_the_current_wording() {
        let said = Statement::answer(&corrected_answer());
        let mut dom = statement_dom(said.clone(), ClientContextCandidatesWire::default());
        let probe = probe(&mut dom);
        let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
        let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
        dom.in_runtime(|| {
            assert_eq!(*baseline.read(), Some(said.wording()));
            assert_eq!(
                *correct.fields.read(),
                Fields::from([
                    (QUOTE.into(), "Yes, folder 1 too.\nAll of them.".into()),
                    (SPEAKER.into(), "Ms. Han, client PM".into()),
                    (CHANNEL.into(), "email".into()),
                    (SAID_ON.into(), "1970-01-02".into()),
                ])
            );
        });
        assert_eq!(said.version, 3);
        // The later form starts empty.
        let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
        dom.in_runtime(|| assert!(later.fields.read().is_empty()));
    }

    #[test]
    fn corrections_show_every_earlier_wording_in_version_order_with_its_reason_and_corrector() {
        let html = render_statement(Statement::answer(&corrected_answer()));
        let id = "client-statement-1";
        let impact = "/topics/00000000-0000-0000-0000-000000000007/impact";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"3\" data-statement-state=\"current\""),
                &format!("<p id=\"{id}-kind\">Client answer (client statement, verbatim)</p><blockquote id=\"{id}-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>"),
                &format!("<p id=\"{id}-source\">Said by Ms. Han, client PM · Email · said on 1970-01-02 UTC</p>"),
                &format!("<p id=\"{id}-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>"),
                &format!("<p id=\"{id}-corrected\" data-record-kind=\"corrected_client_statement\">Corrected record: wording v3 is current. Earlier wording is kept below.</p>"),
                &format!("<h4 id=\"{id}-corrections-heading\" class=\"mt-3 font-semibold\">Corrections</h4>"),
                &format!("<ol id=\"{id}-corrections\" class=\"mt-2 flex flex-col gap-2\">"),
                &format!("<li id=\"{id}-correction-2\" class=\"rounded border border-rule p-3\">"),
                &format!("<p id=\"{id}-correction-2-by\">Wording v2 replaced v1 · corrected by owner · 1970-01-01 00:00:06 UTC</p>"),
                &format!("<p id=\"{id}-correction-2-reason\" class=\"whitespace-pre-wrap\">Reason: Misheard v1.</p>"),
                "<p>Earlier wording (v1):</p>",
                &format!("<blockquote id=\"{id}-correction-2-previous-quote\" class=\"whitespace-pre-wrap\">Yes, folder one.</blockquote>"),
                &format!("<p id=\"{id}-correction-2-previous-source\">Said by Ms. Han · Meeting · said on 1970-01-01 UTC</p>"),
                &format!("<p id=\"{id}-correction-2-context\">This correction advanced the existing context at Topic v5.</p>"),
                &format!("<a id=\"{id}-correction-2-impact\" class=\"block underline\" href=\"{impact}#impact-change-v5\">Review the impact (S-09)</a></li>"),
                &format!("<li id=\"{id}-correction-3\""),
                &format!("<p id=\"{id}-correction-3-by\">Wording v3 replaced v2 · corrected by owner · 1970-01-01 00:00:06 UTC</p>"),
                &format!("<p id=\"{id}-correction-3-reason\" class=\"whitespace-pre-wrap\">Reason: Misheard v2.</p>"),
                "<p>Earlier wording (v2):</p>",
                &format!("<blockquote id=\"{id}-correction-3-previous-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1.</blockquote>"),
                &format!("<p id=\"{id}-correction-3-previous-source\">Said by Ms. Han · Meeting · said on 1970-01-01 UTC</p></li></ol>"),
                // The marks and the interpretations follow, unchanged.
                &format!("<p id=\"{id}-context\">{NOT_MARKED}</p>"),
                &no_interpretation(1),
                "<summary>Correct this record</summary>",
            ],
        );
        // Only an advancing correction links to S-09.
        for absent in [
            "client-statement-1-correction-3-context",
            "client-statement-1-correction-3-impact",
            "<article",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn a_superseded_statement_and_its_successor_link_to_each_other_and_only_the_current_one_takes_a_later_statement(
    ) {
        let mut earlier = answer(1);
        earlier.superseded_by = Some(3);
        let mut later = answer(3);
        later.quote = "No, only folder 1.".into();
        later.supersedes = Some(ClientSupersedesWire {
            statement: 1,
            context_topic_version: Some(6),
        });
        let html = render_question(question(1, vec![earlier, later]));
        assert_in_order(
            &html,
            &[
                "<ul id=\"client-question-1-answers\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"superseded\"",
                "<p id=\"client-statement-1-kind\">Client answer (client statement, verbatim)</p>",
                "<p id=\"client-statement-1-superseded\" data-record-kind=\"superseded_client_statement\">Superseded: the client later said something different (statement 3). This record is kept as what the client said earlier.</p>",
                "<a id=\"client-statement-1-superseded-link\" class=\"block underline\" href=\"#client-statement-3\">Go to statement 3</a>",
                "<blockquote id=\"client-statement-1-quote\" class=\"whitespace-pre-wrap\">Yes, folder 1 too.\nAll of them.</blockquote>",
                // A superseded statement can still be corrected.
                "<p id=\"client-statement-1-correct-help\">",
                "<li id=\"client-statement-3\" data-record-kind=\"client_answer\" data-context-change=\"unmarked\" data-statement-version=\"1\" data-statement-state=\"current\"",
                "<p id=\"client-statement-3-kind\">Client answer (client statement, verbatim)</p>",
                "<p id=\"client-statement-3-supersedes\">Supersedes statement 1: the client later said this instead.</p>",
                "<a id=\"client-statement-3-supersedes-link\" class=\"block underline\" href=\"#client-statement-1\">Go to statement 1</a>",
                "<p id=\"client-statement-3-supersedes-context\">Recording it advanced the existing context at Topic v6.</p>",
                "<a id=\"client-statement-3-supersedes-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v6\">Review the impact (S-09)</a>",
                "<blockquote id=\"client-statement-3-quote\" class=\"whitespace-pre-wrap\">No, only folder 1.</blockquote>",
                "<p id=\"client-statement-3-correct-help\">",
                "<p id=\"client-statement-3-later-help\">",
                "</li></ul>",
            ],
        );
        // The superseded statement offers no later statement of its own.
        for absent in [
            "client-statement-1-later-help",
            "client-statement-1-supersedes",
            "client-statement-3-superseded",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_eq!(
            html.matches("<summary>Record what the client said later</summary>")
                .count(),
            1
        );
        assert_eq!(
            html.matches("<summary>Correct this record</summary>")
                .count(),
            2
        );
        // A supersession that did not advance the context says nothing of S-09.
        let mut quiet = answer(3);
        quiet.supersedes = Some(ClientSupersedesWire {
            statement: 1,
            context_topic_version: None,
        });
        let html = render_statement(Statement::answer(&quiet));
        assert!(
            html.contains("<p id=\"client-statement-3-supersedes\">"),
            "{html}"
        );
        assert!(
            !html.contains("client-statement-3-supersedes-context"),
            "{html}"
        );
        assert_quiet(&html);
    }

    #[test]
    fn an_interpretation_of_an_earlier_wording_says_so() {
        let mut said = corrected_answer();
        let mut stale = interpretation(10, "Uncertainty", "owner");
        stale.cited_version = Some(1);
        said.interpretations = vec![stale, interpretation(11, "Uncertainty", "observer")];
        let html = render_statement(Statement::answer(&said));
        let id = "client-statement-1-interpretation";
        assert_in_order(
            &html,
            &[
                &format!("<p id=\"{id}-1-by\">Uncertainty · Written by owner · claim v2</p>"),
                &format!("<p id=\"{id}-1-stale\">This interpretation cites wording v1; the statement is now at wording v3.</p>"),
                &format!("<a id=\"{id}-1-claim\""),
                &format!("<p id=\"{id}-2-by\">Uncertainty · Written by observer · claim v2</p>"),
                &format!("<a id=\"{id}-2-claim\""),
            ],
        );
        assert!(!html.contains(&format!("{id}-2-stale")), "{html}");
    }

    #[test]
    fn correction_and_later_statement_results_say_what_was_recorded() {
        assert_eq!(
            corrected_text(&corrected_result(None)),
            "Statement 1 corrected to wording v2."
        );
        assert_eq!(
            corrected_text(&corrected_result(Some(5))),
            "Statement 1 corrected to wording v2. It advanced the existing context at Topic v5."
        );
        assert_eq!(
            later_text(&later_result(None)),
            "The client's later statement is recorded as statement 2; it supersedes statement 1."
        );
        assert_eq!(
            later_text(&later_result(Some(6))),
            "The client's later statement is recorded as statement 2; it supersedes statement 1. It advanced the existing context at Topic v6."
        );
        assert_eq!(
            CORRECT_RECOVERY,
            RecoveryWording {
                reason: "Correct record again to confirm sends your earlier request unchanged; it cannot record a second correction.",
                label: "Correct record again to confirm",
                busy: "Confirming correction…",
            }
        );
        assert_eq!(
            LATER_RECOVERY,
            RecoveryWording {
                reason: "Record later statement again to confirm sends your earlier request unchanged; it cannot record a second later statement.",
                label: "Record later statement again to confirm",
                busy: "Confirming later statement…",
            }
        );
    }

    #[test]
    fn a_correction_uses_the_server_wording_and_refuses_the_wording_it_started_from() {
        let current = ClientWordingWire {
            version: 2,
            quote: "Yes, folder 1.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Email,
            source_time_micros: 86_400_000_000,
        };
        let start = wording_fields(&current);
        assert_eq!(
            start,
            Fields::from([
                (QUOTE.into(), "Yes, folder 1.".into()),
                (SPEAKER.into(), "Ms. Han".into()),
                (CHANNEL.into(), "email".into()),
                (SAID_ON.into(), "1970-01-02".into()),
            ])
        );
        let with = |edits: &[(&str, &str)]| {
            let mut fields = start.clone();
            for (name, value) in edits {
                fields.insert((*name).into(), (*value).into());
            }
            validate_correction(&fields, &current)
        };
        let refused = |name: &str, text: &str| -> Result<CorrectionInput, CorrectionRefusal> {
            Err(CorrectionRefusal::Fields(Fields::from([(
                name.to_owned(),
                text.to_owned(),
            )])))
        };
        // The same wording is nothing to correct, whatever the reason.
        assert_eq!(with(&[(REASON, "Typo")]), Err(CorrectionRefusal::Unchanged));
        assert_eq!(
            with(&[(QUOTE, "  Yes, folder 1. "), (REASON, "Typo")]),
            Err(CorrectionRefusal::Unchanged)
        );
        assert_eq!(
            NOTHING_TO_CORRECT,
            "Nothing to correct: change the client's words, who said it, the channel or the date."
        );
        // The reason: required, controls rejected in the original, at most
        // 1000 characters, in the server's wording.
        let changed = (QUOTE, "Yes, folder 2.");
        assert_eq!(
            with(&[]),
            refused(REASON, "Give the reason for the correction.")
        );
        assert_eq!(
            with(&[changed, (REASON, "  ")]),
            refused(REASON, "Give the reason for the correction.")
        );
        assert_eq!(
            with(&[changed, (REASON, "Typo\u{85}")]),
            refused(REASON, "Remove control characters from the reason.")
        );
        let long = "r".repeat(1001);
        assert_eq!(
            with(&[changed, (REASON, long.as_str())]),
            refused(REASON, "Keep the reason to 1000 characters or fewer.")
        );
        assert!(with(&[changed, (REASON, &long[1..])]).is_ok());
        // The wording: the answer form's checks.
        assert_eq!(
            with(&[(QUOTE, "\u{85}Yes, folder 2."), (REASON, "Typo")]),
            refused(QUOTE, "Remove control characters from the client's words.")
        );
        assert_eq!(
            with(&[(SPEAKER, "\u{7}Ms. Han"), (REASON, "Typo")]),
            refused(
                SPEAKER,
                "Remove control characters and line breaks from who said it."
            )
        );
        assert_eq!(
            with(&[(SAID_ON, "1970-1-2"), (REASON, "Typo")]),
            refused(SAID_ON, DATE_FORMAT)
        );
        // Any change of the wording is a correction, trimmed as the server
        // trims it.
        assert_eq!(
            with(&[(QUOTE, " Yes, folder 2.\n"), (REASON, " Misheard.\n")]),
            Ok(CorrectionInput {
                quote: "Yes, folder 2.".into(),
                speaker: "Ms. Han".into(),
                channel: ClientChannelWire::Email,
                source_time_micros: 86_400_000_000,
                reason: "Misheard.".into(),
            })
        );
        for edit in [
            (SPEAKER, "Mr. Lee"),
            (CHANNEL, "call"),
            (SAID_ON, "1970-01-03"),
        ] {
            assert!(with(&[edit, (REASON, "Misheard.")]).is_ok(), "{edit:?}");
        }
    }

    #[test]
    fn a_correction_draft_keeps_the_wording_it_started_from_and_a_clean_one_follows_live_updates() {
        let v1 = Statement::answer(&answer(1));
        let mut dom = statement_dom(v1.clone(), ClientContextCandidatesWire::default());
        let probe = probe(&mut dom);
        let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
        let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
        let corrected = |version: u64, quote: &str| {
            let mut said = answer(1);
            said.quote = quote.into();
            said.corrections = (2..=version)
                .map(|v| correction(v, &format!("Wording {}", v - 1), None))
                .collect();
            Statement::answer(&said)
        };
        // A clean form follows a live correction.
        let v2 = corrected(2, "Yes, folder 2.");
        dom.in_runtime(|| {
            let mut live = probe.live_statement;
            live.set(Some(v2.clone()));
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(*baseline.read(), Some(v2.wording()));
            assert_eq!(*correct.fields.read(), wording_fields(&v2.wording()));
        });
        // An edited draft keeps the wording it started from through a live
        // correction and a reload.
        dom.in_runtime(|| {
            let mut fields = correct.fields;
            fields.write().insert(QUOTE.into(), "Yes, folder 3.".into());
            fields.write().insert(REASON.into(), "Misheard.".into());
            let mut live = probe.live_statement;
            live.set(Some(corrected(3, "Yes, folder 2b.")));
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(*baseline.read(), Some(v2.wording()));
            assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 3.");
            // Its request carries the version it started from, which the
            // server refuses as a conflict.
            let drafted = baseline.read().clone().expect("drafted");
            let input = validate_correction(&correct.fields.read(), &drafted).expect("changed");
            let mut retry = correct.retry;
            let request = retry
                .write()
                .submit(drafted.version, |version| CorrectClientStatementWire {
                    version,
                    quote: input.quote,
                    reason: input.reason,
                    ..correction_request(0, "")
                })
                .expect("sent");
            assert_eq!(request.version, 2);
            assert_eq!(request.quote, "Yes, folder 3.");
            assert_eq!(
                settle_correction(
                    correct,
                    baseline,
                    Err(ServerFnError::new(crate::command::CONFLICT))
                ),
                None
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"client-statement-1-correct-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        // Until the reload the conflicted draft stays as typed.
        dom.in_runtime(|| assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 3."));
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        // The reload forgets the conflicted command and starts over from the
        // wording on screen.
        let v3 = corrected(3, "Yes, folder 2b.");
        dom.in_runtime(|| {
            assert_eq!(correct.retry.read().request, None);
            assert_eq!(*baseline.read(), Some(v3.wording()));
            assert_eq!(*correct.fields.read(), wording_fields(&v3.wording()));
        });
        assert_eq!(v1.version, 1);
    }

    #[test]
    fn an_unknown_correction_keeps_only_its_recovery_through_supersession_and_a_reload() {
        let mut dom = statement_dom(
            Statement::answer(&answer(1)),
            ClientContextCandidatesWire::default(),
        );
        let probe = probe(&mut dom);
        let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
        let baseline = dom.in_runtime(|| *probe.baseline.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = correct.retry;
            let sent = retry.write().submit(1, |version| {
                correction_request(version, "Yes, folder 2 too.")
            });
            correct.sending();
            assert_eq!(settle_correction(correct, baseline, Err(offline())), None);
            // While the outcome is unknown the form cannot send another request.
            assert_eq!(
                retry
                    .write()
                    .submit(1, |version| correction_request(version, "Other")),
                None
            );
            // It was committed and the client later said something else: a
            // live re-read shows the statement corrected and superseded, then
            // the viewer reloads.
            let mut said = answer(1);
            said.quote = "Yes, folder 2 too.".into();
            said.corrections = vec![correction(2, "Yes, folder 1 too.\nAll of them.", Some(5))];
            said.superseded_by = Some(2);
            let mut live = probe.live_statement;
            live.set(Some(Statement::answer(&said)));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        assert_eq!(sent.version, 1);
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let id = "client-statement-1";
        assert_in_order(
            &html,
            &[
                "data-statement-version=\"2\" data-statement-state=\"superseded\"",
                &format!(
                    "<p id=\"{id}-correct-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
                ),
                &format!(
                    "<p id=\"{id}-correct-recovery-reason\">{}</p>",
                    CORRECT_RECOVERY.reason
                ),
                &format!("<button id=\"{id}-correct-recovery\" type=\"button\""),
                &format!("aria-describedby=\"{id}-correct-recovery-reason\""),
                "Correct record again to confirm</button>",
                "</li></ul>",
            ],
        );
        // Only the recovery: the correction form is hidden meanwhile, and the
        // superseded statement takes no later statement.
        for absent in [
            "client-statement-1-correct-help",
            CORRECT_FORM,
            "client-statement-1-later-help",
            LATER_SUMMARY,
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        dom.in_runtime(|| {
            assert_eq!(
                correct.retry.read().request,
                Some(sent.clone()),
                "a live update and a reload keep the exact request"
            );
            assert_eq!(
                *baseline.read(),
                Some(Statement::answer(&answer(1)).wording()),
                "and the wording it started from"
            );
            assert_eq!(
                correct.recover(),
                Some(sent.clone()),
                "the recovery resends it unchanged"
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Confirming correction…</button>"), "{html}");
        dom.in_runtime(|| {
            let confirmed = settle_correction(correct, baseline, Ok(corrected_result(Some(5))))
                .expect("confirmed");
            correct.report(true, corrected_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(!html.contains("client-statement-1-correct-error"), "{html}");
        assert!(html.contains("<p id=\"client-statement-1-correct-result\" role=\"status\" tabindex=\"-1\">Statement 1 corrected to wording v2. It advanced the existing context at Topic v5.</p>"), "{html}");
        assert!(
            html.contains("<summary>Correct this record</summary>"),
            "{html}"
        );
        assert!(!html.contains(LATER_SUMMARY), "{html}");
        dom.in_runtime(|| {
            assert_eq!(correct.retry.read().request, None);
            // The next draft starts from the corrected wording.
            assert_eq!(text(&correct.fields.read(), QUOTE), "Yes, folder 2 too.");
            assert_eq!(
                baseline.read().as_ref().map(|drafted| drafted.version),
                Some(2)
            );
        });
    }

    #[test]
    fn an_unknown_later_statement_keeps_its_recovery_after_the_statement_is_superseded() {
        let mut dom = statement_dom(
            Statement::answer(&answer(1)),
            ClientContextCandidatesWire::default(),
        );
        let probe = probe(&mut dom);
        let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = later.retry;
            let sent = retry
                .write()
                .submit(0, |_| later_request("No, only folder 1."));
            later.sending();
            assert_eq!(later.settle(Err(offline())), None);
            assert_eq!(retry.write().submit(0, |_| later_request("Other")), None);
            // It was committed: the statement is now superseded.
            let mut said = answer(1);
            said.superseded_by = Some(2);
            let mut live = probe.live_statement;
            live.set(Some(Statement::answer(&said)));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let id = "client-statement-1";
        assert_in_order(
            &html,
            &[
                &format!("<p id=\"{id}-superseded\""),
                // The correction form is independent and stays.
                "<summary>Correct this record</summary>",
                &format!(
                    "<p id=\"{id}-later-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"
                ),
                &format!(
                    "<p id=\"{id}-later-recovery-reason\">{}</p>",
                    LATER_RECOVERY.reason
                ),
                &format!("<button id=\"{id}-later-recovery\" type=\"button\""),
                "Record later statement again to confirm</button>",
                "</li></ul>",
            ],
        );
        assert!(!html.contains(LATER_SUMMARY), "{html}");
        dom.in_runtime(|| {
            assert_eq!(later.retry.read().request, Some(sent.clone()));
            assert_eq!(later.recover(), Some(sent.clone()));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("Confirming later statement…</button>"),
            "{html}"
        );
        dom.in_runtime(|| {
            let confirmed = later.settle(Ok(later_result(None))).expect("confirmed");
            later.report(true, later_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(
            html.contains(&format!(
                "<p id=\"client-statement-1-later-result\" role=\"status\" tabindex=\"-1\">{}</p>",
                esc("The client's later statement is recorded as statement 2; it supersedes statement 1.")
            )),
            "{html}"
        );
        // The result stays although the statement takes no later statement now.
        assert!(!html.contains(LATER_SUMMARY), "{html}");
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_new_correction_and_later_statement_commands() {
        let mut dom = statement_dom(
            Statement::answer(&answer(1)),
            ClientContextCandidatesWire::default(),
        );
        let probe = probe(&mut dom);
        let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
        let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
        let (first_correction, first_later) = dom.in_runtime(|| {
            let mut retry = correct.retry;
            let first_correction = retry
                .write()
                .submit(1, |version| correction_request(version, "Yes"))
                .expect("sent");
            assert_eq!(correct.settle(Err(offline())), None);
            let mut retry = later.retry;
            let first_later = retry
                .write()
                .submit(0, |_| later_request("No"))
                .expect("sent");
            assert_eq!(later.settle(Err(offline())), None);
            let mut reload = probe.reload;
            reload += 1;
            (first_correction, first_later)
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(
                correct.retry.read().request,
                Some(first_correction.clone()),
                "a reload keeps an unknown correction"
            );
            assert_eq!(
                later.retry.read().request,
                Some(first_later.clone()),
                "a reload keeps an unknown later statement"
            );
            assert_eq!(correct.recover(), Some(first_correction.clone()));
            assert_eq!(later.recover(), Some(first_later.clone()));
            assert_eq!(
                correct.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            assert_eq!(
                later.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(
            html.contains("<summary>Correct this record</summary>"),
            "{html}"
        );
        assert!(
            html.contains("<summary>Record what the client said later</summary>"),
            "{html}"
        );
        dom.in_runtime(|| {
            let mut retry = correct.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted correction"
            );
            let fresh = retry
                .write()
                .submit(1, |version| correction_request(version, "Yes"))
                .expect("sent");
            assert_ne!(fresh.command_id, first_correction.command_id);
            let mut retry = later.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted later statement"
            );
            let fresh = retry
                .write()
                .submit(0, |_| later_request("No"))
                .expect("sent");
            assert_ne!(fresh.command_id, first_later.command_id);
        });
    }

    #[test]
    fn an_opinion_takes_the_same_commands_and_a_later_opinion() {
        let mut said = opinion(2);
        said.corrections = vec![correction(2, "Opinion 2: weekly is fine.", None)];
        let html = render_statement(Statement::opinion(&said));
        assert_in_order(
            &html,
            &[
                "<li id=\"client-statement-2\" data-record-kind=\"client_opinion\" data-context-change=\"unmarked\" data-statement-version=\"2\" data-statement-state=\"current\"",
                "<p id=\"client-statement-2-kind\">Client opinion (client statement, verbatim)</p>",
                "<p id=\"client-statement-2-corrected\"",
                "<p id=\"client-statement-2-correct-help\">",
                "Only the member who recorded it (consultant) can correct it.",
                "<p id=\"client-statement-2-later-help\">Record what the client said later that differs from statement 2.",
            ],
        );
    }
}
