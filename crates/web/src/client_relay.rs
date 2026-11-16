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
//! The question, answer, opinion, correction, later-statement, relay,
//! no-response, result relay and client response forms are the topic
//! frame's (`client_relay_forms`), the screen is `client_relay_area`; this
//! module keeps their server functions, the channel and outcome tokens and
//! the addresses.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::OfficialAgreementStateWire;
use ideapot_wire::client_relay::*;
use ideapot_wire::ChangeKind;

/// `Topic` renames a removed member and changes the topic version line and
/// the invariant candidates; `ClientRelay` changes the records; `Claim` and
/// `Agreement` change the claim and decision candidates a recorder can mark,
/// and `Agreement` also changes the official content a result relay
/// previews and where it stands (officialization, reconsideration).
pub(crate) const CLIENT_RELAY_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::ClientRelay,
    ChangeKind::Claim,
    ChangeKind::Agreement,
    // The materials a client review response may cite as evidence.
    ChangeKind::Material,
];

pub(crate) const CLIENT_RELAY_SUMMARY_KINDS: &[ChangeKind] =
    &[ChangeKind::ClientRelay, ChangeKind::Agreement];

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

pub(crate) const CHANNELS: [ClientChannelWire; 5] = [
    ClientChannelWire::Meeting,
    ClientChannelWire::Call,
    ClientChannelWire::Email,
    ClientChannelWire::Message,
    ClientChannelWire::Other,
];

/// The select value of a channel; the same snake_case string as on the wire.
pub(crate) fn channel_value(channel: &ClientChannelWire) -> &'static str {
    match channel {
        ClientChannelWire::Meeting => "meeting",
        ClientChannelWire::Call => "call",
        ClientChannelWire::Email => "email",
        ClientChannelWire::Message => "message",
        ClientChannelWire::Other => "other",
    }
}

pub(crate) fn status_attr(status: &ClientQuestionStatusWire) -> &'static str {
    match status {
        ClientQuestionStatusWire::NoAnswerRecorded => "no_answer_recorded",
        ClientQuestionStatusWire::Relayed => "relayed",
        ClientQuestionStatusWire::NoResponseRecorded => "no_response_recorded",
        ClientQuestionStatusWire::AnswerRecorded => "answer_recorded",
    }
}

/// The S-11 screen of a topic.
pub(crate) fn client_relay_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/client-relay")
}

/// One statement on S-11; the S-09 client statement block and the S-02
/// interpretation links point here.
pub(crate) fn client_statement_href(topic_id: impl std::fmt::Display, statement: u64) -> String {
    crate::topic_links::record_href(topic_id, format!("client-statement-{statement}"))
}

/// `data-review-outcome` of a client review response.
pub(crate) fn outcome_attr(outcome: ClientReviewOutcomeWire) -> &'static str {
    match outcome {
        ClientReviewOutcomeWire::Accepted => "accepted",
        ClientReviewOutcomeWire::ConditionallyAccepted => "conditionally_accepted",
        ClientReviewOutcomeWire::NotAccepted => "not_accepted",
        ClientReviewOutcomeWire::ChangeRequested => "change_requested",
    }
}

/// `data-official-standing` of the previewed version.
pub(crate) fn standing_attr(agreement: Option<OfficialAgreementStateWire>) -> &'static str {
    match agreement {
        None => "current",
        Some(OfficialAgreementStateWire::UnderReconsideration { .. }) => "under_reconsideration",
        Some(OfficialAgreementStateWire::NotCurrent { .. }) => "not_current",
    }
}

/// `data-relay-currency` of a result relay.
pub(crate) fn currency_attr(currency: ResultRelayCurrencyWire) -> &'static str {
    match currency {
        ResultRelayCurrencyWire::Current => "current",
        ResultRelayCurrencyWire::ReconsideredSince { .. } => "reconsidered_since",
        ResultRelayCurrencyWire::Replaced { .. } => "replaced",
    }
}

/// The field names `SERVER_FIELD_ERRORS` ties the S-11 forms' refusals to
/// (none of them is an S-02 or S-06 form's name).
pub(crate) const QUESTION_FIELD: &str = "Question for the client";
pub(crate) const QUOTE_FIELD: &str = "Client's words (verbatim)";
pub(crate) const SPEAKER_FIELD: &str = "Who said it (client side)";
pub(crate) const CHANNEL_FIELD: &str = "Channel";
pub(crate) const SAID_ON_FIELD: &str = "Said on (UTC date)";
pub(crate) const CHANGES_FIELD: &str = "What the client's words change";
pub(crate) const CORRECTION_REASON_FIELD: &str = "Reason for the correction";
pub(crate) const RELAYED_ON_FIELD: &str = "Relayed on (UTC date)";
pub(crate) const NO_RESPONSE_REASON_FIELD: &str = "Reason for recording no response";
pub(crate) const CHECKED_ON_FIELD: &str = "Checked on (UTC date)";
pub(crate) const OUTCOME_FIELD: &str = "Client's response";
pub(crate) const CONDITIONS_FIELD: &str = "Conditions the client stated";
pub(crate) const EVIDENCE_FIELD: &str = "Evidence material (optional)";
/// The relation to the current response: no server sentence names it (its
/// label names the response the draft was started against).
pub(crate) const RELATION_FIELD: &str = "How this response relates to the current response";
pub(crate) const REVIEW_REASON_FIELD: &str = "Why the record is corrected";
pub(crate) const REVIEW_CHANGES_FIELD: &str = "What the client's response changes";
