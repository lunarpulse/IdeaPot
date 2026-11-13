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
//! A question carries the team's records of relaying it to the client and of
//! the client not responding to a relay, oldest first. Until a client answer
//! is recorded for it, a question is shown as unconfirmed by client, at the
//! stage those records alone put it in; no date, elapsed time, team
//! agreement or officialization changes that.
//!
//! The question and opinion commands' retained requests belong to the
//! records component, which stays mounted inside the reflected read while
//! the forms come and go; each question's answer, relay and no-response
//! commands belong to its question's item, keyed by the question number
//! (questions are never removed), and each correction and later-statement
//! command's to its statement's item, keyed by the statement number
//! (statements are never removed). A live update, a reload or a lost form
//! never drops a request whose outcome is unknown, and only sending that
//! exact request again confirms it, including the records it marked as
//! changed by the client's words.
//!
//! The result review section previews the current official content a member
//! relays to the client (wording, conditions, uncertainty, version and where
//! that version stands) and records only that it was relayed, how and on
//! which day; nothing is sent from here and no relay is the client's
//! response or acceptance. Its command and its preview belong to the records
//! component too: a preview captures the official version and its standing
//! when it opens, turns invalid once a read shows either changed, and the
//! request carries what it captured.
use crate::command::{
    check_original, use_controller, Command, Controller, OutcomeLine, Recovery, RecoveryWording,
    Retry, Wording,
};
#[cfg(test)]
use crate::command::{failure, Failure};
use crate::impact::read_minimum;
use crate::workbench::{
    date_micros, field_error_id, restore_focus, utc, utc_date, Choice, FieldError, Fields,
    TextField,
};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::{OfficialAgreementStateWire, OfficialClientRelayWire};
use ideapot_wire::client_relay::*;
use ideapot_wire::workbench::MaterialCitationWire;
use ideapot_wire::ChangeKind;

mod questions;
mod reviews;
mod statements;
mod summary;
mod validation;
use questions::*;
use reviews::*;
use statements::*;
pub use summary::ClientRelaySummary;
use validation::*;

/// `Topic` renames a removed member and changes the topic version line and
/// the invariant candidates; `ClientRelay` changes the records; `Claim` and
/// `Agreement` change the claim and decision candidates a recorder can mark,
/// and `Agreement` also changes the official content a result relay
/// previews and where it stands (officialization, reconsideration).
const CLIENT_RELAY_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::ClientRelay,
    ChangeKind::Claim,
    ChangeKind::Agreement,
    // The materials a client review response may cite as evidence.
    ChangeKind::Material,
];

const CLIENT_RELAY_SUMMARY_KINDS: &[ChangeKind] = &[ChangeKind::ClientRelay, ChangeKind::Agreement];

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
fn relayed_result_wire(
    receipt: ideapot_application::ClientQuestionRelayedReceipt,
) -> ClientQuestionRelayedResultWire {
    ClientQuestionRelayedResultWire {
        question: receipt.question,
        relay: receipt.relay,
        cursor: receipt.cursor,
    }
}

#[cfg(feature = "server")]
fn no_response_result_wire(
    receipt: ideapot_application::ClientNoResponseReceipt,
) -> ClientNoResponseResultWire {
    ClientNoResponseResultWire {
        question: receipt.question,
        no_response: receipt.no_response,
        cursor: receipt.cursor,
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

/// Where the previewed official version stood; `null` is the current
/// agreement.
#[cfg(feature = "server")]
fn relayed_standing(
    agreement: Option<OfficialAgreementStateWire>,
) -> ideapot_application::RelayedOfficialStanding {
    match agreement {
        None => ideapot_application::RelayedOfficialStanding::Current,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => ideapot_application::RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        },
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => ideapot_application::RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        },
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

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_client_question_relayed(
    request: RecordClientQuestionRelayedWire,
) -> Result<ClientQuestionRelayedResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_client_question_relayed(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordClientQuestionRelayedRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            question: request.question,
            channel: client_channel(request.channel),
            relayed_on_micros: request.relayed_on_micros,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(relayed_result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_client_no_response(
    request: RecordClientNoResponseWire,
) -> Result<ClientNoResponseResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_client_no_response(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordClientNoResponseRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            question: request.question,
            relay: request.relay,
            checked_on_micros: request.checked_on_micros,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(no_response_result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_result_review_relay(
    request: RecordResultReviewRelayWire,
) -> Result<ResultReviewRelayResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_result_review_relay(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordResultReviewRelayRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            official_version: request.official_version,
            standing: relayed_standing(request.agreement),
            channel: client_channel(request.channel),
            relayed_on_micros: request.relayed_on_micros,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(ResultReviewRelayResultWire {
        result_relay: receipt.result_relay,
        official_version: receipt.official_version,
        cursor: receipt.cursor,
    })
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn record_client_review(
    request: RecordClientReviewWire,
) -> Result<ClientReviewResultWire, ServerFnError> {
    use ideapot_application::{ClientReviewOutcomeKind, ClientReviewReplacesRequest};
    let principal = principal().await?;
    let receipt = ideapot_application::record_client_review(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordClientReviewRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            result_relay: request.result_relay,
            outcome: match request.outcome {
                ClientReviewOutcomeWire::Accepted => ClientReviewOutcomeKind::Accepted,
                ClientReviewOutcomeWire::ConditionallyAccepted => {
                    ClientReviewOutcomeKind::ConditionallyAccepted
                }
                ClientReviewOutcomeWire::NotAccepted => ClientReviewOutcomeKind::NotAccepted,
                ClientReviewOutcomeWire::ChangeRequested => {
                    ClientReviewOutcomeKind::ChangeRequested
                }
            },
            conditions: request.conditions,
            quote: request.quote,
            speaker: request.speaker,
            channel: client_channel(request.channel),
            source_time_micros: request.source_time_micros,
            evidence: request
                .evidence
                .map(|evidence| ideapot_application::MaterialCitation {
                    material_id: evidence.material_id,
                    version: evidence.version,
                }),
            replaces: request.replaces.map(|replaces| match replaces {
                ClientReviewReplacesRequestWire::LaterResponse { review } => {
                    ClientReviewReplacesRequest::LaterResponse { review }
                }
                ClientReviewReplacesRequestWire::Correction { review, reason } => {
                    ClientReviewReplacesRequest::Correction { review, reason }
                }
            }),
            changes: request.changes.into_iter().map(context_mark).collect(),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(ClientReviewResultWire {
        review: receipt.review,
        result_relay: receipt.result_relay,
        official_version: receipt.official_version,
        context_topic_version: receipt.context_topic_version,
        cursor: receipt.cursor,
    })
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

/// The same existence-hiding boundary as the full relay read, without content.
#[server]
pub async fn read_client_relay_summary_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ClientRelaySummaryWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .summary_reflected(viewer, topic)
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

const UNCONFIRMED_HELP: &str = "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it.";
const UNCONFIRMED: &str = "Unconfirmed by client";
const STAGE_KEPT: &str = "Not relayed to the client yet.";
const STAGE_RELAYED: &str = "Relayed to the client; no client answer recorded yet.";
const STAGE_NO_RESPONSE: &str = "No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance.";
const RELAYED_KIND: &str = "Relayed to the client (recorded by the team)";
const NO_RESPONSE_KIND: &str = "No response recorded (not an answer, agreement or acceptance)";

const RELAY_HELP: &str = "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it.";
const RELAYED_ON: &str = "Relayed on (UTC date)";
const RELAY_DATE_FORMAT: &str = "Enter the date the question was relayed as YYYY-MM-DD.";
const NO_RESPONSE_REASON: &str = "Reason for recording no response";
const NO_RESPONSE_REASON_WORDING: Wording = [
    "Enter why you are recording no response.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const CHECKED_ON: &str = "Checked on (UTC date)";
const CHECK_DATE_FORMAT: &str = "Enter the date you checked for a response as YYYY-MM-DD.";

const RELAY_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record relay again to confirm sends your earlier request unchanged; it cannot record a second relay.",
    label: "Record relay again to confirm",
    busy: "Confirming relay…",
};
const NO_RESPONSE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record no response again to confirm sends your earlier request unchanged; it cannot record a second no response.",
    label: "Record no response again to confirm",
    busy: "Confirming no response…",
};

const RESULT_SCOPE: &str = "client-result-relay";
const RESULT_HEADING: &str = "Client review of the official result";
const RESULT_HELP: &str = "Relay only the current official content to the client: its wording, conditions, uncertainty and version. Nothing is sent from here. Record only that you relayed it, how and on which day. A relay is not the client's response or acceptance.";
const NO_OFFICIAL: &str = "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.";
const RESULT_OPENER_ID: &str = "client-result-preview-opener";
const RESULT_OPENER: &str = "Preview the result relay";
const RESULT_PREVIEW: &str = "Result relay preview";
/// Team agreement is not the client's acceptance: the preview's fixed
/// sentence and the end of every client review line.
const RESULT_BOUNDARY: &str = "Internal agreement and client acceptance are separate.";
const RESULT_EXCLUDED: &str = "Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.";
const RESULT_FORM: &str = "Record that this result was relayed to the client";
const RESULT_INVALID: &str = "This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.";
const PREVIEW_CURRENT: &str = "This is the current official content.";
const NONE_STATED: &str = "None stated";
const RESULT_DATE_FORMAT: &str = "Enter the date the result was relayed as YYYY-MM-DD.";
const RELAYED_BEFORE_OFFICIALIZATION: &str = "The date the result was relayed cannot be earlier than the day this official version was officialized.";
const RESULT_CONFLICT_TEXT: &str = "Not recorded: the official content, the topic or the client relay changed. Reload the client relay and preview the current official version again.";
const RESULT_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record result relay again to confirm sends your earlier request unchanged; it cannot record a second relay.",
    label: "Record result relay again to confirm",
    busy: "Confirming result relay…",
};
const RESULT_RELAYED_KIND: &str = "Official result relayed to the client (recorded by the team)";
const NO_RESULT_RELAYS: &str = "No result relays recorded yet.";
const NO_CLIENT_RESPONSE: &str = "No client response recorded";
const DAY_MICROS: i64 = 86_400_000_000;

/// What a no response is and which relay it is for: the latest one on screen.
fn no_response_help(relay: u64) -> String {
    format!("Record only that the client has not responded to the latest relay of this question (relay {relay}). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member.")
}

fn relay_form(question: u64) -> String {
    format!("Record that question {question} was relayed to the client")
}

fn no_response_form(question: u64) -> String {
    format!("Record that the client did not respond to question {question}")
}

fn relay_scope(question: u64) -> String {
    format!("client-question-{question}-relay")
}

fn no_response_scope(question: u64) -> String {
    format!("client-question-{question}-no-response")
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
        ClientQuestionStatusWire::Relayed => "relayed",
        ClientQuestionStatusWire::NoResponseRecorded => "no_response_recorded",
        ClientQuestionStatusWire::AnswerRecorded => "answer_recorded",
    }
}

/// The stage line of a question no client answer is recorded for, from its
/// relay records alone; an answered question has none.
fn stage_text(status: &ClientQuestionStatusWire) -> Option<&'static str> {
    match status {
        ClientQuestionStatusWire::NoAnswerRecorded => Some(STAGE_KEPT),
        ClientQuestionStatusWire::Relayed => Some(STAGE_RELAYED),
        ClientQuestionStatusWire::NoResponseRecorded => Some(STAGE_NO_RESPONSE),
        ClientQuestionStatusWire::AnswerRecorded => None,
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
    crate::topic_links::record_href(topic_id, format!("claim-{claim_id}"))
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

fn relayed_text(result: &ClientQuestionRelayedResultWire) -> String {
    format!(
        "Relay {} recorded for question {}.",
        result.relay, result.question
    )
}

/// A recorded no response, after the relay its request named.
fn no_response_text(result: &ClientNoResponseResultWire, relay: u64) -> String {
    format!(
        "No response recorded for question {} after relay {relay}. It is not an answer, an agreement or an acceptance.",
        result.question
    )
}

fn result_relayed_text(result: &ResultReviewRelayResultWire) -> String {
    format!(
        "Relay {} of official version {} recorded. No client response is recorded yet.",
        result.result_relay, result.official_version
    )
}

/// The client review line of the current official version `official_version`
/// from its latest result relay, with its `data-client-review` value; the
/// same line on S-11 and in the S-02 official view. Every line says that no
/// client response is recorded and that team agreement is not the client's
/// acceptance.
pub(crate) fn client_review_line(
    official_version: u64,
    latest: Option<&OfficialClientRelayWire>,
) -> (&'static str, String) {
    let m = official_version;
    let (review, line) = match latest {
        None => (
            "not_relayed",
            format!("Client review: official version {m} has not been relayed to the client"),
        ),
        Some(relay) => {
            let (date, k) = (utc_date(relay.relayed_on_micros), relay.result_relay);
            match relay.currency {
                ResultRelayCurrencyWire::Replaced { .. } => (
                    "not_relayed",
                    format!(
                        "Client review: official version {m} has not been relayed to the client; the last relay was of official version {} on {date} (relay {k})",
                        relay.official_version
                    ),
                ),
                ResultRelayCurrencyWire::ReconsideredSince {
                    reconsideration, ..
                } => (
                    "relayed_before_reconsideration",
                    format!("Client review: official version {m} was relayed to the client on {date} (relay {k}), before reconsideration {reconsideration} opened"),
                ),
                ResultRelayCurrencyWire::Current => match relay.agreement {
                    Some(OfficialAgreementStateWire::UnderReconsideration {
                        reconsideration,
                        ..
                    }) => (
                        "relayed",
                        format!("Client review: official version {m} relayed to the client on {date} (relay {k}) as under reconsideration {reconsideration}"),
                    ),
                    None | Some(OfficialAgreementStateWire::NotCurrent { .. }) => (
                        "relayed",
                        format!("Client review: official version {m} relayed to the client on {date} (relay {k})"),
                    ),
                },
            }
        }
    };
    (
        review,
        format!("{line} — no client response recorded. {RESULT_BOUNDARY}"),
    )
}

/// `data-review-outcome` of a client review response.
fn outcome_attr(outcome: ClientReviewOutcomeWire) -> &'static str {
    match outcome {
        ClientReviewOutcomeWire::Accepted => "accepted",
        ClientReviewOutcomeWire::ConditionallyAccepted => "conditionally_accepted",
        ClientReviewOutcomeWire::NotAccepted => "not_accepted",
        ClientReviewOutcomeWire::ChangeRequested => "change_requested",
    }
}

/// The client review line of the current official version `official_version`
/// (S-11 `#client-result-review-status`, S-02 `#official-client-review`) with
/// its `data-client-review` and `data-past-client-review` values. Without a
/// recorded response it is `client_review_line` unchanged. A response to the
/// current version says what the client said about it; a response to a past
/// version keeps the current version's relay line and adds that the current
/// version has not been reviewed by the client. Agreement, officialization,
/// relays and silence never make a response.
pub(crate) fn client_review_status(
    official_version: u64,
    latest: Option<&OfficialClientRelayWire>,
    review: Option<&LatestClientReviewWire>,
) -> (&'static str, Option<&'static str>, String) {
    let m = official_version;
    let Some(review) = review else {
        let (value, line) = client_review_line(m, latest);
        return (value, None, line);
    };
    let (n, k, date) = (
        review.review,
        review.result_relay,
        utc_date(review.source_time_micros),
    );
    if review.official_version == m {
        let said = match review.outcome {
            ClientReviewOutcomeWire::Accepted => format!("the client accepted official version {m} (response {n} to relay {k}, said on {date})."),
            ClientReviewOutcomeWire::ConditionallyAccepted => format!("the client accepted official version {m} with conditions (response {n} to relay {k}, said on {date}). The conditions are in the client relay (S-11)."),
            ClientReviewOutcomeWire::NotAccepted => format!("the client did not accept official version {m} (response {n} to relay {k}, said on {date})."),
            ClientReviewOutcomeWire::ChangeRequested => format!("the client requested changes to official version {m} (response {n} to relay {k}, said on {date})."),
        };
        let since = match review.currency {
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration,
                since_topic_version,
            } => format!(" Official version {m} has been under reconsideration since Topic v{since_topic_version} (reconsideration {reconsideration})."),
            ResultRelayCurrencyWire::Current | ResultRelayCurrencyWire::Replaced { .. } => {
                String::new()
            }
        };
        return (
            outcome_attr(review.outcome),
            None,
            format!("Client review: {said}{since} {RESULT_BOUNDARY}"),
        );
    }
    let v = review.official_version;
    let past = match review.outcome {
        ClientReviewOutcomeWire::Accepted => format!("Client accepted past official version {v}"),
        ClientReviewOutcomeWire::ConditionallyAccepted => {
            format!("Client accepted past official version {v} with conditions")
        }
        ClientReviewOutcomeWire::NotAccepted => {
            format!("Client did not accept past official version {v}")
        }
        ClientReviewOutcomeWire::ChangeRequested => {
            format!("Client requested changes to past official version {v}")
        }
    };
    let (value, line) = client_review_line(m, latest);
    (
        value,
        Some(outcome_attr(review.outcome)),
        format!("{line} {past} (response {n}, said on {date}) — the current official version {m} has not been reviewed by the client."),
    )
}

/// A listed result relay as the latest one the review line reads.
fn latest_relay(relayed: &ResultRelayWire) -> OfficialClientRelayWire {
    OfficialClientRelayWire {
        result_relay: relayed.result_relay,
        official_version: relayed.official_version,
        relayed_on_micros: relayed.relayed_on_micros,
        agreement: relayed.agreement,
        currency: relayed.currency,
    }
}

/// `data-official-standing` of the previewed version.
fn standing_attr(agreement: Option<OfficialAgreementStateWire>) -> &'static str {
    match agreement {
        None => "current",
        Some(OfficialAgreementStateWire::UnderReconsideration { .. }) => "under_reconsideration",
        Some(OfficialAgreementStateWire::NotCurrent { .. }) => "not_current",
    }
}

/// Where the previewed official version `n` stands, which the member tells
/// the client.
fn preview_standing_text(n: u64, agreement: Option<OfficialAgreementStateWire>) -> String {
    match agreement {
        None => PREVIEW_CURRENT.into(),
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => format!("Under reconsideration: official version {n} is being reconsidered (reconsideration {reconsideration}, since Topic v{since_topic_version}). Tell the client that this result is under reconsideration."),
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => format!("Official version {n} is no longer the current agreement: the topic changed after Topic v{agreed_topic_version}. It stays the official content; tell the client so."),
    }
}

/// Where the relayed official version stood when the relay was recorded.
fn relayed_standing_text(agreement: Option<OfficialAgreementStateWire>) -> String {
    match agreement {
        None => "Relayed as the current official content.".into(),
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => format!("Relayed as under reconsideration (reconsideration {reconsideration}, since Topic v{since_topic_version})."),
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => format!("Relayed as official content that was no longer the current agreement (the topic changed after Topic v{agreed_topic_version})."),
    }
}

/// `data-relay-currency` of a result relay.
fn currency_attr(currency: ResultRelayCurrencyWire) -> &'static str {
    match currency {
        ResultRelayCurrencyWire::Current => "current",
        ResultRelayCurrencyWire::ReconsideredSince { .. } => "reconsidered_since",
        ResultRelayCurrencyWire::Replaced { .. } => "replaced",
    }
}

/// Whether what the client heard of official version `n` is still the
/// official content.
fn currency_text(n: u64, currency: ResultRelayCurrencyWire) -> String {
    match currency {
        ResultRelayCurrencyWire::Current => {
            format!("Official version {n} is still the current official content.")
        }
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => format!("Official version {n} has been under reconsideration since Topic v{since_topic_version} (reconsideration {reconsideration}); this relay was recorded before it opened."),
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => format!("Relayed official version v{n}; current is v{current_official_version}."),
    }
}

/// The failure line: a conflict in the command's wording, anything else in
/// the server's (an unavailable topic says so). An unknown outcome has no
/// line of its own: its recovery says so.
#[cfg(test)]
fn failure_text(failure: &Failure, conflict: &str) -> Option<String> {
    match failure {
        Failure::Conflict => Some(conflict.into()),
        Failure::Unknown => None,
        Failure::Rejected(text) => Some(text.clone()),
    }
}

// ── Client validation: the server's limits and wording ─────────────────────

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

impl Command for RecordClientQuestionRelayedWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordClientNoResponseWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordResultReviewRelayWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordClientReviewWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

/// A client relay request, the result its server function returns and the
/// line a conflict reports.
trait RelayCommand: Command {
    type Result;
    const CONFLICT: &'static str = CONFLICT_TEXT;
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

impl RelayCommand for RecordClientQuestionRelayedWire {
    type Result = ClientQuestionRelayedResultWire;
}

impl RelayCommand for RecordClientNoResponseWire {
    type Result = ClientNoResponseResultWire;
}

impl RelayCommand for RecordResultReviewRelayWire {
    type Result = ResultReviewRelayResultWire;
    const CONFLICT: &'static str = RESULT_CONFLICT_TEXT;
}

// ── Controllers ────────────────────────────────────────────────────────────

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
            if !target.starts_with("client-statement-") && !target.starts_with("client-review-") {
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
                    h2 { id: "client-relay-heading", class: "text-display", "Client relay" }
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

/// The fixed label of a response's outcome about official version `n`, on
/// S-11 and S-09.
pub(crate) fn outcome_label(outcome: ClientReviewOutcomeWire, n: u64) -> String {
    match outcome {
        ClientReviewOutcomeWire::Accepted => format!("Client accepted official version {n}"),
        ClientReviewOutcomeWire::ConditionallyAccepted => {
            format!("Client accepted official version {n} with conditions")
        }
        ClientReviewOutcomeWire::NotAccepted => {
            format!("Client did not accept official version {n}")
        }
        ClientReviewOutcomeWire::ChangeRequested => {
            format!("Client requested changes to official version {n}")
        }
    }
}

// ── Client review responses ───────────────────────────────────────────────

const OUTCOME: &str = "Client's response";
const CHOOSE_OUTCOME: &str = "Choose the client's response.";
const CONDITIONS_FIELD: &str = "Conditions the client stated";
const CONDITIONS_ONLY: &str = "Conditions apply only to an acceptance with conditions.";
const CONDITIONS_WORDING: Wording = [
    "Enter the conditions the client stated.",
    "Remove control characters from the conditions.",
    "Keep the conditions to 2000 characters or fewer.",
];
/// The server's limit, in characters.
const CONDITIONS_MAX: usize = 2000;
const EVIDENCE: &str = "Evidence material (optional)";
const NO_EVIDENCE: &str = "No evidence material";
const NO_EVIDENCE_CANDIDATES: &str = "This topic has no material every member can see to cite.";
const NO_SUCH_EVIDENCE: &str =
    "Choose evidence from this topic's materials that every topic member can see.";
/// The replacement field is named after the response the draft was started
/// against, even if a live read now shows a later current response.
fn relates_name(p: u64) -> String {
    format!("How this response relates to response {p}")
}
const REVIEW_CHANGES_LEGEND: &str = "What the client's response changes (optional)";
const REVIEW_CHANGES_HELP: &str = "Only for a response that does not accept or requests changes. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and the official decision goes under reconsideration. Leave everything unmarked if the response changes nothing yet.";
const REVIEW_REASON: &str = "Why the record is corrected";
const REVIEW_REASON_WORDING: Wording = [
    "Enter why the record is corrected.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const REVIEW_DATE_FORMAT: &str = "Enter the date the client responded as YYYY-MM-DD.";
const SAID_BEFORE_RELAY: &str =
    "The date the client responded cannot be earlier than the day the result was relayed.";
const MARKS_NOT_ALLOWED: &str = "Mark what the client's response changes only when the client did not accept or requested changes.";
const REVIEW_HELP: &str = "Record only what the client explicitly said about this relayed official version, in their own words. Silence, the team's agreement and officialization are never the client's acceptance. Recording a response changes nothing in the topic, its agreement or its official content unless you mark what a non-acceptance or change request changes.";
const REVIEW_CONFLICT_TEXT: &str = "Not recorded: the client relay, the topic or the cited material changed. Reload the client relay and record the response again.";
const REVIEW_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Record client response again to confirm sends your earlier request unchanged; it cannot record a second response.",
    label: "Record client response again to confirm",
    busy: "Confirming client response…",
};

impl RelayCommand for RecordClientReviewWire {
    type Result = ClientReviewResultWire;
    const CONFLICT: &'static str = REVIEW_CONFLICT_TEXT;
}

/// The field-error scope of relay `k`'s response command, apart from the
/// response ids `client-review-{n}-…`.
fn review_scope(k: u64) -> String {
    format!("client-result-relay-{k}-review")
}

fn review_result_text(result: &ClientReviewResultWire, k: u64) -> String {
    let recorded = format!(
        "Client response recorded for relay {k} as response {}.",
        result.review
    );
    match result.context_topic_version {
        Some(t) => format!("{recorded} It changed the existing context at Topic v{t}."),
        None => recorded,
    }
}

/// The outcome choices by their wire value; there is no default.
fn outcome_options() -> Vec<(String, String)> {
    [
        ("accepted", "Accepted"),
        ("conditionally_accepted", "Accepted with conditions"),
        ("not_accepted", "Not accepted"),
        ("change_requested", "Requested changes"),
    ]
    .into_iter()
    .map(|(value, label)| (value.to_owned(), label.to_owned()))
    .collect()
}

fn outcome_of(value: &str) -> Option<ClientReviewOutcomeWire> {
    match value {
        "accepted" => Some(ClientReviewOutcomeWire::Accepted),
        "conditionally_accepted" => Some(ClientReviewOutcomeWire::ConditionallyAccepted),
        "not_accepted" => Some(ClientReviewOutcomeWire::NotAccepted),
        "change_requested" => Some(ClientReviewOutcomeWire::ChangeRequested),
        _ => None,
    }
}

/// The evidence choice value of a candidate.
fn evidence_value(candidate: &ClientReviewEvidenceCandidateWire) -> String {
    format!("{}:{}", candidate.material_id, candidate.version)
}

#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod summary_tests;
#[cfg(test)]
mod tests;
