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
    check, failure, use_retry, Command, Failure, Outcome, RecoveryWording, Retry, Wording,
};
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

/// S-02's content-free read, separate from the workbench and official view.
#[component]
pub fn ClientRelaySummary(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum =
        crate::live_updates::use_minimum(Some(topic_id.clone()), CLIENT_RELAY_SUMMARY_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut snapshot = use_signal(|| None::<(ClientRelaySummaryWire, String)>);
    let resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            #[cfg(feature = "web")]
            if minimum.is_some() {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_client_relay_summary_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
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
    if denied && snapshot.peek().is_some() {
        snapshot.set(None);
    }
    if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    rsx! {
        ClientRelaySummaryDisplay {
            topic_id,
            snapshot: snapshot(),
            failed,
            denied,
            onretry: move |_| reload += 1,
        }
    }
}

#[component]
fn ClientRelaySummaryDisplay(
    topic_id: String,
    snapshot: Option<(ClientRelaySummaryWire, String)>,
    failed: bool,
    denied: bool,
    onretry: EventHandler<()>,
) -> Element {
    if denied {
        return rsx! {};
    }
    let cursor = snapshot.as_ref().map(|(_, cursor)| cursor.as_str());
    rsx! {
        section {
            id: "client-relay-summary",
            "data-component": "client-relay-summary",
            "aria-label": "Client relay summary",
            "data-reflected-cursor": cursor,
            class: "my-4 border border-border-default p-4 text-doc-body",
            if let Some((data, _)) = snapshot.as_ref() {
                p { id: "client-relay-summary-counts",
                    if data.questions == 0 && data.statements == 0 {
                        "No client questions or client statements are recorded yet."
                    } else {
                        "Client questions: {data.questions} kept · {data.unconfirmed_questions} unconfirmed by client · {data.no_response_questions} with no response recorded (not an answer, agreement or acceptance). Client statements recorded: {data.statements}."
                    }
                }
                if let Some(official) = data.official.as_ref() {
                    {
                        let (status, past, line) = client_review_status(
                            official.official_version,
                            official.latest_client_relay.as_ref(),
                            official.latest_client_review.as_ref(),
                        );
                        rsx! {
                            p {
                                id: "client-relay-summary-review",
                                "data-client-review": status,
                                "data-past-client-review": past,
                                "{line}"
                            }
                        }
                    }
                }
            } else if failed {
                p { id: "client-relay-summary-error", role: "alert",
                    "The client relay summary could not be loaded."
                }
                button {
                    id: "client-relay-summary-retry",
                    r#type: "button",
                    onclick: move |_| onretry.call(()),
                    "Retry client relay summary"
                }
            } else {
                p { id: "client-relay-summary-loading", "Loading client relay summary…" }
            }
            Link {
                to: crate::routes::Route::ClientRelay { topic_id },
                id: "client-relay-link",
                class: "text-ui text-ink-soft underline",
                "Client relay (S-11)"
            }
        }
    }
}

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
fn failure_text(failure: &Failure, conflict: &str) -> Option<String> {
    match failure {
        Failure::Conflict => Some(conflict.into()),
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

/// A relay's input: how and on which day a member passed the question on.
#[derive(Debug, Clone, PartialEq)]
struct RelayInput {
    channel: ClientChannelWire,
    relayed_on_micros: i64,
}

fn validate_relay(fields: &Fields) -> Result<RelayInput, Fields> {
    let mut errors = Fields::new();
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let relayed_on_micros = said_on(&text(fields, RELAYED_ON));
    if relayed_on_micros.is_none() {
        errors.insert(RELAYED_ON.into(), RELAY_DATE_FORMAT.into());
    }
    match (channel, relayed_on_micros) {
        (Some(channel), Some(relayed_on_micros)) => Ok(RelayInput {
            channel,
            relayed_on_micros,
        }),
        _ => Err(errors),
    }
}

/// A no response's input: why, checked in the original text before any
/// trimming, and the day the member checked for a response.
#[derive(Debug, Clone, PartialEq)]
struct NoResponseInput {
    reason: String,
    checked_on_micros: i64,
}

fn validate_no_response(fields: &Fields) -> Result<NoResponseInput, Fields> {
    let mut errors = Fields::new();
    let reason = check_original(
        &mut errors,
        NO_RESPONSE_REASON,
        &text(fields, NO_RESPONSE_REASON),
        REASON_MAX,
        true,
        NO_RESPONSE_REASON_WORDING,
    );
    let checked_on_micros = said_on(&text(fields, CHECKED_ON));
    if checked_on_micros.is_none() {
        errors.insert(CHECKED_ON.into(), CHECK_DATE_FORMAT.into());
    }
    match (reason, checked_on_micros) {
        (Some(reason), Some(checked_on_micros)) => Ok(NoResponseInput {
            reason,
            checked_on_micros,
        }),
        _ => Err(errors),
    }
}

/// Checks a result relay's channel and day; the day may not be before the
/// day the official version was officialized, in the server's wording.
fn validate_result_relay(
    fields: &Fields,
    officialized_at_micros: i64,
) -> Result<RelayInput, Fields> {
    let mut errors = Fields::new();
    let channel = channel_of(&text(fields, CHANNEL));
    if channel.is_none() {
        errors.insert(CHANNEL.into(), CHOOSE_CHANNEL.into());
    }
    let officialized_on =
        officialized_at_micros.saturating_sub(officialized_at_micros.rem_euclid(DAY_MICROS));
    let relayed_on_micros = match said_on(&text(fields, RELAYED_ON)) {
        None => {
            errors.insert(RELAYED_ON.into(), RESULT_DATE_FORMAT.into());
            None
        }
        Some(day) if day < officialized_on => {
            errors.insert(RELAYED_ON.into(), RELAYED_BEFORE_OFFICIALIZATION.into());
            None
        }
        Some(day) => Some(day),
    };
    match (channel, relayed_on_micros) {
        (Some(channel), Some(relayed_on_micros)) => Ok(RelayInput {
            channel,
            relayed_on_micros,
        }),
        _ => Err(errors),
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
                if let Some(text) = failure_text(&failure, T::CONFLICT) {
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

/// The records of one reflected read. It owns the question, opinion and
/// result relay commands and the result preview, so their retained requests
/// and what the preview captured outlive the forms and every live re-read;
/// `reload_generation` counts explicit reloads and `oncommitted` receives
/// the commit cursor of a confirmed command.
#[component]
fn ClientRelayRecords(
    topic_id: Uuid,
    data: ClientRelayWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
    let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
    let result = use_controller::<RecordResultReviewRelayWire>(reload_generation);
    let preview = use_signal(|| None::<PreviewState>);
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
    // A confirmed relay closes the preview; its result line takes focus.
    let send_result = move |request: RecordResultReviewRelayWire| {
        result.sending();
        spawn(async move {
            if let Some(receipt) = result.settle(record_result_review_relay(request).await) {
                close_preview(preview, false);
                result.report(true, result_relayed_text(&receipt));
                oncommitted.call(receipt.cursor);
            }
        });
    };
    rsx! {
        RecordsBody { topic_id, data, reload_generation, pose, onpose: send, onrecover: move |_| { if let Some(request) = pose.recover() { send(request); } },
            opinion, onopinion: send_opinion, onrecoveropinion: move |_| { if let Some(request) = opinion.recover() { send_opinion(request); } },
            result, preview, onresult: send_result, onrecoverresult: move |_| { if let Some(request) = result.recover() { send_result(request); } },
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
    result: Controller<RecordResultReviewRelayWire>,
    preview: Signal<Option<PreviewState>>,
    onresult: EventHandler<RecordResultReviewRelayWire>,
    onrecoverresult: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    rsx! {
        p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
        p { id: "client-relay-boundary", "{BOUNDARY}" }
        p { id: "client-relay-context-boundary", "The no-change rule above applies to answers with no records marked as changed. Marking a record changes the existing context and can open reconsideration of official content." }
        section { id: "client-questions", "aria-labelledby": "client-questions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-questions-heading", class: "text-doc-h3", "Client questions and answers" }
            p { id: "client-questions-unconfirmed-help", "{UNCONFIRMED_HELP}" }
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
        ResultReviewSection { topic_id, official: data.official.clone(), relays: data.result_relays.clone(),
            latest_review: data.latest_client_review,
            targets: data.context_targets.clone(), candidates: data.review_evidence_candidates.clone(),
            reload_generation, oncommitted,
            controller: result, preview, onrelay: onresult, onrecover: onrecoverresult
        }
    }
}

/// What a result preview captured when it opened: the official version and
/// where it stood. The request carries exactly these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreviewKey {
    official_version: u64,
    agreement: Option<OfficialAgreementStateWire>,
}

impl PreviewKey {
    fn of(official: &ClientRelayOfficialWire) -> Self {
        Self {
            official_version: official.official_version,
            agreement: official.agreement,
        }
    }
}

/// An open result preview, or one a later read made invalid: it stays
/// invalid until the member closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewState {
    Open(PreviewKey),
    Invalidated,
}

/// Closes the result preview; `refocus` returns focus to its opener.
fn close_preview(mut preview: Signal<Option<PreviewState>>, refocus: bool) {
    preview.set(None);
    if refocus {
        restore_focus(RESULT_OPENER_ID);
    }
}

/// The result review: the client review line of the current official
/// version, the preview and its relay form, and the recorded result relays,
/// newest first. While the relay's outcome is unknown, neither the opener
/// nor the preview is offered, only the recovery that sends the exact
/// retained request again, whatever official version a later read shows.
#[component]
fn ResultReviewSection(
    topic_id: Uuid,
    official: Option<ClientRelayOfficialWire>,
    relays: Vec<ResultRelayWire>,
    latest_review: Option<LatestClientReviewWire>,
    controller: Controller<RecordResultReviewRelayWire>,
    mut preview: Signal<Option<PreviewState>>,
    onrelay: EventHandler<RecordResultReviewRelayWire>,
    onrecover: EventHandler<()>,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let current = official.as_ref().map(PreviewKey::of);
    // A read that shows another official version or standing invalidates an
    // open preview for good.
    use_effect(use_reactive!(|current| {
        let opened = *preview.peek();
        if let Some(PreviewState::Open(opened)) = opened {
            if Some(opened) != current {
                preview.set(Some(PreviewState::Invalidated));
            }
        }
    }));
    // The same rule before the effect has run, so this render never offers
    // a form for values the read no longer shows.
    let shown = match preview() {
        Some(PreviewState::Open(opened)) if Some(opened) == current => {
            Some(PreviewState::Open(opened))
        }
        Some(_) => Some(PreviewState::Invalidated),
        None => None,
    };
    let (pending, unknown) = progress(controller);
    let latest = relays.first().map(latest_relay);
    let review = official.as_ref().map(|official| {
        client_review_status(
            official.official_version,
            latest.as_ref(),
            latest_review.as_ref(),
        )
    });
    rsx! {
        section { id: "client-result-review", "aria-labelledby": "client-result-review-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "client-result-review-heading", class: "text-doc-h3", "{RESULT_HEADING}" }
            p { id: "client-result-review-help", "{RESULT_HELP}" }
            if let (Some(official), Some((review, past, line))) = (official, review) {
                p { id: "client-result-review-status", "data-client-review": review, "data-past-client-review": past, "{line}" }
                if !unknown {
                    button { id: RESULT_OPENER_ID, r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3",
                        "aria-disabled": "{shown == Some(PreviewState::Invalidated)}",
                        onclick: move |_| {
                            if shown != Some(PreviewState::Invalidated) {
                                preview.set(current.map(PreviewState::Open));
                            }
                        },
                        "{RESULT_OPENER}"
                    }
                    if let Some(state) = shown {
                        ResultPreview { topic_id, official: official.clone(), state, controller, preview, onrelay }
                    }
                }
            } else {
                p { id: "client-result-review-none", "{NO_OFFICIAL}" }
            }
            if unknown {
                Recovery { id: RESULT_SCOPE.to_owned(), wording: RESULT_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: RESULT_SCOPE.to_owned(), slot: controller.outcome }
            if relays.is_empty() {
                p { id: "client-result-relays-none", "{NO_RESULT_RELAYS}" }
            } else {
                ol { id: "client-result-relays", class: "mt-4 flex flex-col gap-4",
                    for relayed in relays.iter() {
                        // While a result relay's outcome is unknown the
                        // section keeps only its recovery: no response form
                        // either.
                        ResultRelayItem { key: "{relayed.result_relay}", topic_id, relayed: relayed.clone(),
                            targets: targets.clone(), candidates: candidates.clone(), reload_generation, hide_forms: unknown, oncommitted
                        }
                    }
                }
            }
        }
    }
}

/// The preview region: exactly the official content relayed and where its
/// version stands, the fixed boundary sentence and the relay form; or, once
/// a read changed the official version or its standing, only why it is no
/// longer valid. The form sends what the preview captured when it opened.
#[component]
fn ResultPreview(
    topic_id: Uuid,
    official: ClientRelayOfficialWire,
    state: PreviewState,
    controller: Controller<RecordResultReviewRelayWire>,
    preview: Signal<Option<PreviewState>>,
    onrelay: EventHandler<RecordResultReviewRelayWire>,
) -> Element {
    let PreviewState::Open(key) = state else {
        return rsx! {
            section { id: "client-result-preview", "aria-label": RESULT_PREVIEW, tabindex: "-1",
                onmounted: move |event| { if crate::workbench::focus_was_lost() { spawn(async move { let _ = event.set_focus(true).await; }); } },
                onkeydown: move |event| { if event.key() == Key::Escape { close_preview(preview, true); } },
                p { id: "client-result-preview-invalid", "{RESULT_INVALID}" }
                button { r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", onclick: move |_| close_preview(preview, true), "Close" }
            }
        };
    };
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let n = key.official_version;
    let officialized_at = official.officialized_at_micros;
    rsx! {
        section { id: "client-result-preview", "aria-label": RESULT_PREVIEW, tabindex: "-1", class: "mt-4 rounded border border-rule p-4",
            onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
            onkeydown: move |event| { if event.key() == Key::Escape { close_preview(preview, true); } },
            h3 { class: "font-semibold", "Relay preview: official version {n}" }
            p { id: "client-result-preview-version", "Official version {n} · Decision wording v{official.wording_version} · Topic v{official.topic_version} · officialized {utc(officialized_at)}" }
            p { id: "client-result-preview-standing", "data-official-standing": standing_attr(key.agreement), "{preview_standing_text(n, key.agreement)}" }
            h4 { "Wording" }
            p { id: "client-result-preview-wording", class: "whitespace-pre-wrap", "{official.wording}" }
            h4 { "Conditions" }
            p { id: "client-result-preview-conditions", class: "whitespace-pre-wrap", "{official.conditions.as_deref().unwrap_or(NONE_STATED)}" }
            h4 { "Uncertainty" }
            p { id: "client-result-preview-uncertainty", class: "whitespace-pre-wrap", "{official.uncertainty.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "client-result-preview-boundary", "{RESULT_BOUNDARY}" }
            p { id: "client-result-preview-excluded", "{RESULT_EXCLUDED}" }
            form { "aria-label": RESULT_FORM, "aria-describedby": "client-result-preview-boundary",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_result_relay(&fields.read(), officialized_at) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // The request carries the official version and standing
                    // the preview captured, never later ones.
                    let request = retry.write().submit(key.official_version, |_| RecordResultReviewRelayWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        official_version: key.official_version,
                        agreement: key.agreement,
                        channel: input.channel,
                        relayed_on_micros: input.relayed_on_micros,
                    });
                    if let Some(request) = request { onrelay.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: RESULT_SCOPE.to_owned() }
                    TextField { name: RELAYED_ON, fields, errors, scope: RESULT_SCOPE.to_owned() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record result relay" }
                    }
                }
            }
            button { r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", onclick: move |_| close_preview(preview, true), "Close preview" }
        }
    }
}

/// One recorded result relay. It owns the relay's response command, keyed
/// by the relay number (relays are never removed), so a request in flight
/// still reports its result and an unknown outcome keeps its exact request
/// and its recovery through live updates, reloads and the response form
/// going away.
#[component]
fn ResultRelayItem(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    reload_generation: u64,
    hide_forms: bool,
    oncommitted: EventHandler<String>,
) -> Element {
    let review = use_controller::<RecordClientReviewWire>(reload_generation);
    let send = move |request: RecordClientReviewWire| {
        review.sending();
        // The result names the relay the request was for.
        let k = request.result_relay;
        spawn(async move {
            if let Some(result) = review.settle(record_client_review(request).await) {
                review.report(true, review_result_text(&result, k));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        ResultRelayRecord { topic_id, relayed, targets, candidates, review, hide_forms, onreview: send,
            onrecover: move |_| { if let Some(request) = review.recover() { send(request); } }
        }
    }
}

/// What was relayed, where that official version stood then and whether it
/// is still the official content; the client's responses to it, never
/// inferred; and, unless a response's outcome is unknown, the response
/// form, otherwise in its place, outside any form, the action that sends
/// the exact retained request again. `hide_forms` withholds the form while
/// the section's result relay command has an unknown outcome.
#[component]
fn ResultRelayRecord(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    review: Controller<RecordClientReviewWire>,
    hide_forms: bool,
    onreview: EventHandler<RecordClientReviewWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let (review_pending, review_unknown) = progress(review);
    let review_id = review_scope(relayed.result_relay);
    let review_outcome = review.outcome;
    let (k, n) = (relayed.result_relay, relayed.official_version);
    let item = format!("client-result-relay-{k}");
    rsx! {
        li { id: "{item}", "data-record-kind": "result_relayed", "data-relay-currency": currency_attr(relayed.currency), class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{RESULT_RELAYED_KIND}" }
            p { id: "{item}-version", "Official version {n} · Decision wording v{relayed.wording_version} · Topic v{relayed.official_topic_version}" }
            p { id: "{item}-standing", "{relayed_standing_text(relayed.agreement)}" }
            p { id: "{item}-currency", "{currency_text(n, relayed.currency)}" }
            blockquote { id: "{item}-wording", class: "whitespace-pre-wrap", "{relayed.wording}" }
            p { id: "{item}-conditions", "Conditions: {relayed.conditions.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "{item}-uncertainty", "Uncertainty: {relayed.uncertainty.as_deref().unwrap_or(NONE_STATED)}" }
            p { id: "{item}-source", "Relay {k}: relayed by {relayed.relayer} · {channel_text(&relayed.channel)} · relayed on {utc_date(relayed.relayed_on_micros)}" }
            p { id: "{item}-recorded", "Recorded at Topic v{relayed.topic_version} · {utc(relayed.recorded_at_micros)}" }
            if let Some(current) = relayed.reviews.last() {
                p { id: "{item}-response", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(current.outcome),
                    "Current client response: {outcome_label(current.outcome, n)} (response {current.review}, said on {utc_date(current.source_time_micros)})."
                }
                ol { id: "{item}-reviews", class: "mt-3 flex flex-col gap-3",
                    for said in relayed.reviews.iter() {
                        ReviewRecord { key: "{said.review}", topic_id, official_version: n, currency: relayed.currency, review: said.clone() }
                    }
                }
            } else {
                p { id: "{item}-response", "data-record-kind": "no_client_response", "{NO_CLIENT_RESPONSE}" }
            }
            if !review_unknown && !hide_forms {
                ReviewForm { topic_id, relayed: relayed.clone(), targets, candidates, controller: review, onreview }
            }
            if review_unknown {
                Recovery { id: review_id.clone(), wording: REVIEW_RECOVERY, pending: review_pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: review_id, slot: review_outcome }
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

/// One recorded client review response: the client's words and where they
/// came from, its evidence, which official version it is about and whether
/// that is still current, how it replaced or was replaced, and for a
/// non-acceptance what it marked as changed.
#[component]
fn ReviewRecord(
    topic_id: Uuid,
    official_version: u64,
    currency: ResultRelayCurrencyWire,
    review: ClientReviewWire,
) -> Element {
    let (n, r) = (official_version, review.review);
    let id = format!("client-review-{r}");
    let evidence = match &review.evidence {
        None => "No evidence material cited.".to_owned(),
        Some(evidence) if !evidence.available => format!(
            "Evidence: “{}” v{} — the material has since been withdrawn or become unavailable.",
            evidence.title, evidence.version
        ),
        Some(evidence) if evidence.current_version != evidence.version => format!(
            "Evidence: “{}” v{} — the material is now v{}.",
            evidence.title, evidence.version, evidence.current_version
        ),
        Some(evidence) => format!("Evidence: “{}” v{}", evidence.title, evidence.version),
    };
    let binding = match currency {
        ResultRelayCurrencyWire::Current => {
            format!("About official version {n}, still the current official content.")
        }
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => format!("About official version {n}, under reconsideration since Topic v{since_topic_version} (reconsideration {reconsideration})."),
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => format!("Past official version v{n}; current is v{current_official_version}. This response does not review the current official version."),
    };
    let replaces = review
        .replaces
        .as_ref()
        .map(|replaces| match replaces.kind {
            ClientReviewReplacementKindWire::LaterResponse => format!(
                "The client's later response; it replaces response {}.",
                replaces.review
            ),
            ClientReviewReplacementKindWire::Correction => format!(
                "Corrects the record of response {}. Reason: {}",
                replaces.review,
                replaces.reason.as_deref().unwrap_or_default()
            ),
        });
    let replaced = review.replaced_by.map(|later| match later.kind {
        ClientReviewReplacementKindWire::LaterResponse => format!(
            "Replaced by response {}: the client responded again.",
            later.review
        ),
        ClientReviewReplacementKindWire::Correction => format!(
            "Corrected in response {} by the member who recorded it.",
            later.review
        ),
    });
    let acceptance = matches!(
        review.outcome,
        ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted
    );
    rsx! {
        li { id: "{id}", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(review.outcome),
            "data-review-current": "{review.replaced_by.is_none()}", class: "rounded border border-rule p-3",
            p { id: "{id}-kind", "Client review response {r} (the client's words, recorded by the team)" }
            p { id: "{id}-outcome", "{outcome_label(review.outcome, n)}" }
            if let Some(conditions) = &review.conditions {
                p { id: "{id}-conditions", class: "whitespace-pre-wrap", "Conditions the client stated: {conditions}" }
            }
            blockquote { id: "{id}-quote", class: "whitespace-pre-wrap", "{review.quote}" }
            p { id: "{id}-source", "{source_text(&review.speaker, &review.channel, review.source_time_micros)}" }
            p { id: "{id}-recorder", "Recorded by {review.recorder} at Topic v{review.topic_version} · {utc(review.recorded_at_micros)}" }
            p { id: "{id}-evidence", "{evidence}" }
            p { id: "{id}-binding", "{binding}" }
            if let Some(replaces) = replaces {
                p { id: "{id}-replaces", "{replaces}" }
            }
            if let Some(replaced) = replaced {
                p { id: "{id}-replaced", "{replaced}" }
            }
            if acceptance {
                p { id: "{id}-boundary", "The client's acceptance is recorded only for official version {n}. It does not change the team's agreement or the official content." }
            } else if let Some(change) = &review.context_change {
                p { id: "{id}-context", "Changed the existing context at Topic v{change.topic_version}. Marked as changed:" }
                ul { id: "{id}-targets",
                    for (index, target) in change.targets.iter().enumerate() {
                        li { key: "{index}", "{target_text(target)}" }
                    }
                }
                a { id: "{id}-impact", href: "/topics/{topic_id}/impact#impact-change-v{change.topic_version}", "Review the impact (S-09)" }
            } else {
                p { id: "{id}-context", "{NOT_MARKED}" }
            }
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

/// A response's checked input, the request's fields.
#[derive(Debug, Clone, PartialEq)]
struct ReviewInput {
    outcome: ClientReviewOutcomeWire,
    conditions: Option<String>,
    quote: String,
    speaker: String,
    channel: ClientChannelWire,
    source_time_micros: i64,
    evidence: Option<MaterialCitationWire>,
    replaces: Option<ClientReviewReplacesRequestWire>,
    changes: Vec<ClientContextMarkWire>,
}

/// What the form of a relay sees: the relay's current response, its date,
/// the records a response may mark and the citable materials, as read.
struct ReviewContext<'a> {
    current: Option<u64>,
    relayed_on_micros: i64,
    targets: &'a ClientContextCandidatesWire,
    candidates: &'a [ClientReviewEvidenceCandidateWire],
}

/// Checks a response's input in the server's wording: an explicit outcome,
/// the conditions only and always for an acceptance with conditions, the
/// client's words, who said it, the channel, the date (not before the relay
/// day), the evidence among the candidates, how it relates to the relay's
/// current response, and marks only for a non-acceptance or change request.
fn validate_review(fields: &Fields, context: &ReviewContext<'_>) -> Result<ReviewInput, Fields> {
    let mut errors = Fields::new();
    let outcome = outcome_of(&text(fields, OUTCOME));
    if outcome.is_none() {
        errors.insert(OUTCOME.into(), CHOOSE_OUTCOME.into());
    }
    let raw_conditions = text(fields, CONDITIONS_FIELD);
    let conditions = if outcome == Some(ClientReviewOutcomeWire::ConditionallyAccepted) {
        check_original(
            &mut errors,
            CONDITIONS_FIELD,
            &raw_conditions,
            CONDITIONS_MAX,
            true,
            CONDITIONS_WORDING,
        )
    } else {
        if !raw_conditions.trim().is_empty() {
            errors.insert(CONDITIONS_FIELD.into(), CONDITIONS_ONLY.into());
        }
        None
    };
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
    let date = said_on(&text(fields, SAID_ON));
    match date {
        None => {
            errors.insert(SAID_ON.into(), REVIEW_DATE_FORMAT.into());
        }
        Some(date) if date < context.relayed_on_micros => {
            errors.insert(SAID_ON.into(), SAID_BEFORE_RELAY.into());
        }
        Some(_) => {}
    }
    let evidence_value_chosen = text(fields, EVIDENCE);
    let evidence = match evidence_value_chosen.as_str() {
        "" => None,
        chosen => match context
            .candidates
            .iter()
            .find(|candidate| evidence_value(candidate) == chosen)
        {
            Some(candidate) => Some(MaterialCitationWire {
                material_id: candidate.material_id,
                version: candidate.version,
            }),
            None => {
                errors.insert(EVIDENCE.into(), NO_SUCH_EVIDENCE.into());
                None
            }
        },
    };
    let replaces = match context.current {
        None => None,
        Some(p) => {
            let relates = relates_name(p);
            match text(fields, &relates).as_str() {
                "later_response" => {
                    Some(ClientReviewReplacesRequestWire::LaterResponse { review: p })
                }
                "correction" => check_original(
                    &mut errors,
                    REVIEW_REASON,
                    &text(fields, REVIEW_REASON),
                    REASON_MAX,
                    true,
                    REVIEW_REASON_WORDING,
                )
                .map(|reason| ClientReviewReplacesRequestWire::Correction { review: p, reason }),
                _ => {
                    errors.insert(
                        relates,
                        format!("Choose how this response relates to response {p}."),
                    );
                    None
                }
            }
        }
    };
    let changes = marked(fields, context.targets);
    let acceptance = matches!(
        outcome,
        Some(ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted)
    );
    if !changes.is_empty() && acceptance {
        errors.insert(CHANGES.into(), MARKS_NOT_ALLOWED.into());
    } else if changes.len() > MAX_MARKS {
        errors.insert(CHANGES.into(), TOO_MANY_MARKS.into());
    }
    match (outcome, quote, speaker, channel, date) {
        (Some(outcome), Some(quote), Some(speaker), Some(channel), Some(source_time_micros))
            if errors.is_empty() =>
        {
            Ok(ReviewInput {
                outcome,
                conditions,
                quote,
                speaker,
                channel,
                source_time_micros,
                evidence,
                replaces,
                changes,
            })
        }
        _ => Err(errors),
    }
}

/// A review draft uses zero to pin the absence of a current response. Retry
/// belongs to the stable relay item, so neither a live read nor Reload can
/// retarget an edited draft; only success or Conflict followed by Reload
/// clears the baseline.
fn pin_review_current(mut retry: Signal<Retry<RecordClientReviewWire>>, current: u64) {
    if retry.peek().draft.is_none() {
        retry.write().drafting(current);
    }
}

/// The response form of one relay, a closed `details`: the outcome with no
/// default, the conditions, the client's words and source, the optional
/// evidence, how a new response relates to the relay's current one and the
/// optional marks. Offered only while no response outcome is unknown.
#[component]
fn ReviewForm(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    targets: ClientContextCandidatesWire,
    candidates: Vec<ClientReviewEvidenceCandidateWire>,
    controller: Controller<RecordClientReviewWire>,
    onreview: EventHandler<RecordClientReviewWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let (k, n) = (relayed.result_relay, relayed.official_version);
    let scope = review_scope(k);
    let help = format!("{scope}-help");
    let form_name = format!("Record the client's response to relay {k}");
    let latest = relayed.reviews.last().map_or(0, |review| review.review);
    let baseline = retry.read().draft.unwrap_or(latest);
    let current = (baseline != 0).then_some(baseline);
    let binding = match relayed.currency {
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => format!("A response recorded here binds only to official version {n} as relayed in relay {k}. Official version {n} is a past version; current is v{current_official_version}."),
        ResultRelayCurrencyWire::Current | ResultRelayCurrencyWire::ReconsideredSince { .. } => {
            format!("A response recorded here binds only to official version {n} as relayed in relay {k}.")
        }
    };
    let evidence_options: Vec<(String, String)> = candidates
        .iter()
        .map(|candidate| {
            (
                evidence_value(candidate),
                format!("“{}” v{}", candidate.title, candidate.version),
            )
        })
        .collect();
    let relates_options = current.map(|p| {
        (
            relates_name(p),
            vec![
                (
                    "later_response".to_owned(),
                    "The client responded again".to_owned(),
                ),
                (
                    "correction".to_owned(),
                    format!("Correct the record of response {p}"),
                ),
            ],
        )
    });
    // The submit handler judges against the candidates of this render, the
    // ones on screen.
    let submitted = (targets.clone(), candidates.clone());
    let relayed_on_micros = relayed.relayed_on_micros;
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{REVIEW_HELP}" }
            p { id: "{scope}-binding", "{binding}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help} {scope}-binding",
                oninput: move |_| pin_review_current(retry, latest),
                onchange: move |_| pin_review_current(retry, latest),
                onsubmit: move |event| {
                    event.prevent_default();
                    let baseline = retry.peek().draft.unwrap_or(latest);
                    let current = (baseline != 0).then_some(baseline);
                    let context = ReviewContext { current, relayed_on_micros, targets: &submitted.0, candidates: &submitted.1 };
                    let input = match validate_review(&fields.read(), &context) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    let request = retry.write().submit(latest, |baseline| RecordClientReviewWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        result_relay: k,
                        outcome: input.outcome,
                        conditions: input.conditions,
                        quote: input.quote,
                        speaker: input.speaker,
                        channel: input.channel,
                        source_time_micros: input.source_time_micros,
                        evidence: input.evidence,
                        replaces: input.replaces.map(|replacement| match replacement {
                            ClientReviewReplacesRequestWire::LaterResponse { .. } => ClientReviewReplacesRequestWire::LaterResponse { review: baseline },
                            ClientReviewReplacesRequestWire::Correction { reason, .. } => ClientReviewReplacesRequestWire::Correction { review: baseline, reason },
                        }),
                        changes: input.changes,
                    });
                    if let Some(request) = request { onreview.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: OUTCOME, options: outcome_options(), fields, errors, scope: scope.clone() }
                    p { id: "{scope}-conditions-help", "Only for an acceptance with conditions." }
                    TextField { name: CONDITIONS_FIELD, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
                    if candidates.is_empty() {
                        p { id: "{scope}-evidence-none", "{NO_EVIDENCE_CANDIDATES}" }
                    } else {
                        ReviewSelect { name: EVIDENCE.to_owned(), empty: NO_EVIDENCE, options: evidence_options, fields, errors, scope: scope.clone() }
                    }
                    if let Some((relates, options)) = relates_options {
                        ReviewSelect { name: relates, empty: "Choose explicitly", options, fields, errors, scope: scope.clone() }
                        TextField { name: REVIEW_REASON, fields, errors, scope: scope.clone(), multiline: true }
                    }
                    ChangesField { scope: scope.clone(), targets, fields, errors, legend_text: REVIEW_CHANGES_LEGEND, help_text: REVIEW_CHANGES_HELP }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record client response" }
                    }
                }
            }
        }
    }
}

/// A select of the response form that the shared `Choice` cannot render:
/// the replacement choice is named after the current response, and the
/// optional evidence starts at "No evidence material" (value `""`) rather
/// than at an explicit choice. The field key is the name.
#[component]
fn ReviewSelect(
    name: String,
    empty: &'static str,
    options: Vec<(String, String)>,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
) -> Element {
    let current = text(&fields.read(), &name);
    let error = errors.read().get(&name).cloned();
    let error_id = field_error_id(&scope, &name);
    let key = name.clone();
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            select {
                class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                "aria-invalid": error.as_ref().map(|_| "true"),
                "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                onchange: move |event| { fields.write().insert(key.clone(), event.value()); errors.write().remove(&key); },
                option { value: "", "{empty}" }
                for (value, label) in options { option { value: "{value}", "{label}" } }
            }
        }
        if let Some(error) = &error { p { id: "{error_id}", "{error}" } }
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

/// One listed question. It owns the question's answer, relay and
/// no-response commands, so a request in flight still reports its result
/// and an unknown outcome keeps its recovery through live updates, reloads
/// and the no-response form going away when the question's stage changes.
#[component]
fn QuestionItem(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
    let relay = use_controller::<RecordClientQuestionRelayedWire>(reload_generation);
    let no_response = use_controller::<RecordClientNoResponseWire>(reload_generation);
    let send = move |request: RecordClientAnswerWire| {
        answer.sending();
        spawn(async move {
            if let Some(result) = answer.settle(record_client_answer(request).await) {
                answer.report(true, answered_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_relay = move |request: RecordClientQuestionRelayedWire| {
        relay.sending();
        spawn(async move {
            if let Some(result) = relay.settle(record_client_question_relayed(request).await) {
                relay.report(true, relayed_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_no_response = move |request: RecordClientNoResponseWire| {
        no_response.sending();
        // The result names the relay the request was for.
        let after = request.relay;
        spawn(async move {
            if let Some(result) = no_response.settle(record_client_no_response(request).await) {
                no_response.report(true, no_response_text(&result, after));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        QuestionRecord { topic_id, question, targets, reload_generation, answer, onanswer: send, onrecover: move |_| { if let Some(request) = answer.recover() { send(request); } },
            relay, onrelay: send_relay, onrecoverrelay: move |_| { if let Some(request) = relay.recover() { send_relay(request); } },
            no_response, onnoresponse: send_no_response, onrecovernoresponse: move |_| { if let Some(request) = no_response.recover() { send_no_response(request); } },
            oncommitted
        }
    }
}

/// Whether a command's request is in flight, and whether its outcome is
/// unknown.
fn progress<T: 'static>(controller: Controller<T>) -> (bool, bool) {
    let retry = controller.retry.read();
    (retry.pending, retry.unknown)
}

/// The question's lines: the team's question, its relay and no-response
/// records, whether it is unconfirmed by client and at which stage, the
/// client's answers, then its commands. While any of its three commands has
/// an unknown outcome, the question offers no form at all, only that
/// command's recovery; the answer's lines always come last.
#[component]
fn QuestionRecord(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    answer: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
    onrecover: EventHandler<()>,
    relay: Controller<RecordClientQuestionRelayedWire>,
    onrelay: EventHandler<RecordClientQuestionRelayedWire>,
    onrecoverrelay: EventHandler<()>,
    no_response: Controller<RecordClientNoResponseWire>,
    onnoresponse: EventHandler<RecordClientNoResponseWire>,
    onrecovernoresponse: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    let n = question.question;
    let id = format!("client-question-{n}");
    let scope = answer_scope(n);
    let relay_id = relay_scope(n);
    let no_response_id = no_response_scope(n);
    let (pending, answer_unknown) = progress(answer);
    let (relay_pending, relay_unknown) = progress(relay);
    let (no_response_pending, no_response_unknown) = progress(no_response);
    let unknown = answer_unknown || relay_unknown || no_response_unknown;
    // A no response is for the latest relay of a question at the relayed
    // stage, as read; no form is offered while any outcome is unknown.
    let no_response_relay = match question.status {
        ClientQuestionStatusWire::Relayed if !unknown => {
            question.relays.last().map(|relayed| relayed.relay)
        }
        _ => None,
    };
    rsx! {
        li { id: "{id}", "data-question-status": status_attr(&question.status), class: "rounded border border-rule p-4",
            p { id: "{id}-kind", "data-record-kind": "team_question", "{TEAM_QUESTION}" }
            h3 { class: "font-semibold", "Question {n}" }
            p { id: "{id}-text", class: "whitespace-pre-wrap", "{question.text}" }
            p { id: "{id}-by", "Written by {question.author} at Topic v{question.topic_version} · {utc(question.posed_at_micros)}" }
            if !question.relays.is_empty() {
                ul { id: "{id}-relays", class: "mt-3 flex flex-col gap-2",
                    for relayed in question.relays.iter() {
                        QuestionRelayItem { key: "{relayed.relay}", relayed: relayed.clone() }
                    }
                }
            }
            if !question.no_responses.is_empty() {
                ul { id: "{id}-no-responses", class: "mt-3 flex flex-col gap-2",
                    for recorded in question.no_responses.iter() {
                        NoResponseItem { key: "{recorded.no_response}", recorded: recorded.clone() }
                    }
                }
            }
            if question.answers.is_empty() {
                p { id: "{id}-status", "data-record-kind": "no_answer_recorded", "{NO_ANSWER}" }
                if let Some(stage) = stage_text(&question.status) {
                    p { id: "{id}-unconfirmed", "data-record-kind": "client_unconfirmed", "{UNCONFIRMED}" }
                    p { id: "{id}-stage", "{stage}" }
                }
            }
            if !question.answers.is_empty() {
                ul { id: "{id}-answers", class: "mt-3 flex flex-col gap-3",
                    for statement in question.answers.iter() {
                        StatementItem { key: "{statement.statement}", topic_id, said: Statement::answer(statement), targets: targets.clone(), reload_generation, oncommitted, hide_forms: unknown }
                    }
                }
            }
            if !unknown {
                RelayForm { topic_id, question: n, controller: relay, onrelay }
            }
            if let Some(latest) = no_response_relay {
                NoResponseForm { topic_id, question: n, relay: latest, controller: no_response, onnoresponse }
            }
            if relay_unknown {
                Recovery { id: relay_id.clone(), wording: RELAY_RECOVERY, pending: relay_pending, onretry: move |_| onrecoverrelay.call(()) }
            }
            OutcomeLine { id: relay_id, slot: relay.outcome }
            if no_response_unknown {
                Recovery { id: no_response_id.clone(), wording: NO_RESPONSE_RECOVERY, pending: no_response_pending, onretry: move |_| onrecovernoresponse.call(()) }
            }
            OutcomeLine { id: no_response_id, slot: no_response.outcome }
            if !unknown {
                AnswerForm { topic_id, question: n, targets, controller: answer, onanswer }
            }
            if answer_unknown {
                Recovery { id: scope.clone(), wording: ANSWER_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: scope.clone(), slot: answer.outcome }
        }
    }
}

/// One relay of a question to the client, as a member recorded it.
#[component]
fn QuestionRelayItem(relayed: ClientQuestionRelayWire) -> Element {
    let r = relayed.relay;
    let item = format!("client-question-relay-{r}");
    rsx! {
        li { id: "{item}", "data-record-kind": "question_relayed", class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{RELAYED_KIND}" }
            p { id: "{item}-source", "Relay {r}: relayed by {relayed.relayer} · {channel_text(&relayed.channel)} · relayed on {utc_date(relayed.relayed_on_micros)}" }
            p { id: "{item}-recorded", "Recorded at Topic v{relayed.topic_version} · {utc(relayed.recorded_at_micros)}" }
        }
    }
}

/// One recorded no response, with why and for which relay; it stays listed
/// after a later relay or a later client answer.
#[component]
fn NoResponseItem(recorded: ClientNoResponseWire) -> Element {
    let item = format!("client-question-no-response-{}", recorded.no_response);
    rsx! {
        li { id: "{item}", "data-record-kind": "no_response_recorded", class: "rounded border border-rule p-3",
            p { id: "{item}-kind", "{NO_RESPONSE_KIND}" }
            p { id: "{item}-reason", class: "whitespace-pre-wrap", "{recorded.reason}" }
            p { id: "{item}-source", "Checked on {utc_date(recorded.checked_on_micros)} for relay {recorded.relay} · recorded by {recorded.recorder} at Topic v{recorded.topic_version} · {utc(recorded.recorded_at_micros)}" }
        }
    }
}

/// The relay form of every question.
#[component]
fn RelayForm(
    topic_id: Uuid,
    question: u64,
    controller: Controller<RecordClientQuestionRelayedWire>,
    onrelay: EventHandler<RecordClientQuestionRelayedWire>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = relay_scope(question);
    let help = format!("{scope}-help");
    let form_name = relay_form(question);
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{RELAY_HELP}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_relay(&fields.read()) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    // A relay has no version of its own: the request is fixed
                    // by its input.
                    let request = retry.write().submit(0, |_| RecordClientQuestionRelayedWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        question,
                        channel: input.channel,
                        relayed_on_micros: input.relayed_on_micros,
                    });
                    if let Some(request) = request { onrelay.call(request); }
                },
                fieldset { disabled: pending,
                    Choice { name: CHANNEL, options: channel_options(), fields, errors, scope: scope.clone() }
                    TextField { name: RELAYED_ON, fields, errors, scope: scope.clone() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record relay" }
                    }
                }
            }
        }
    }
}

/// The first edit pins the relay a no response is drafted for, so a later
/// relay that a live update or a reload shows meanwhile cannot silently
/// retarget the draft; the server refuses the pinned relay once it is no
/// longer the latest, and only a reload after that conflict drafts anew.
fn pin_no_response_relay(mut retry: Signal<Retry<RecordClientNoResponseWire>>, relay: u64) {
    if retry.peek().draft.is_none() {
        retry.write().drafting(relay);
    }
}

/// A no-response submission: the relay the draft is pinned to (the latest
/// relay on screen when nothing pinned it yet), and the retained request
/// for unchanged input; none while a request is in flight or unknown.
fn submit_no_response(
    mut retry: Signal<Retry<RecordClientNoResponseWire>>,
    topic_id: Uuid,
    question: u64,
    latest_relay: u64,
    input: NoResponseInput,
) -> Option<RecordClientNoResponseWire> {
    retry
        .write()
        .submit(latest_relay, |relay| RecordClientNoResponseWire {
            command_id: Uuid::nil(),
            topic_id,
            question,
            relay,
            checked_on_micros: input.checked_on_micros,
            reason: input.reason,
        })
}

/// The no-response form of a question at the relayed stage. Its help names
/// the latest relay on screen; a submission sends the relay the draft is
/// pinned to, else that latest relay.
#[component]
fn NoResponseForm(
    topic_id: Uuid,
    question: u64,
    relay: u64,
    controller: Controller<RecordClientNoResponseWire>,
    onnoresponse: EventHandler<RecordClientNoResponseWire>,
) -> Element {
    let Controller {
        retry,
        fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = no_response_scope(question);
    let help = format!("{scope}-help");
    let form_name = no_response_form(question);
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{no_response_help(relay)}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                oninput: move |_| pin_no_response_relay(retry, relay),
                onchange: move |_| pin_no_response_relay(retry, relay),
                onsubmit: move |event| {
                    event.prevent_default();
                    let input = match validate_no_response(&fields.read()) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    if let Some(request) = submit_no_response(retry, topic_id, question, relay, input) {
                        onnoresponse.call(request);
                    }
                },
                fieldset { disabled: pending,
                    TextField { name: NO_RESPONSE_REASON, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: CHECKED_ON, fields, errors, scope: scope.clone() }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record no response" }
                    }
                }
            }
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
/// reloads and the statement becoming superseded. `hide_forms` withholds
/// its forms (never its controllers, recoveries or result lines) while a
/// command of the question it answers has an unknown outcome.
#[component]
fn StatementItem(
    topic_id: Uuid,
    said: Statement,
    targets: ClientContextCandidatesWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
    #[props(default)] hide_forms: bool,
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
            later, onlater: send_later, onrecoverlater: move |_| { if let Some(request) = later.recover() { send_later(request); } },
            hide_forms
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
    #[props(default)] hide_forms: bool,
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
            CorrectCommand { topic_id, said: said.clone(), controller: correct, baseline, oncorrect, onrecover: onrecovercorrect, hide_forms }
            LaterCommand { topic_id, statement: s, superseded: said.superseded_by.is_some(), targets, controller: later, onlater, onrecover: onrecoverlater, hide_forms }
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
    #[props(default)] hide_forms: bool,
) -> Element {
    let scope = correct_scope(said.statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown && !hide_forms {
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
    #[props(default)] hide_forms: bool,
) -> Element {
    let scope = later_scope(statement);
    let (pending, unknown) = {
        let retry = controller.retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        if !unknown && !superseded && !hide_forms {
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
/// claims, invariants and decision, sent at the versions on screen. A
/// client review response names its own legend and help; statements keep
/// the defaults.
#[component]
fn ChangesField(
    scope: String,
    targets: ClientContextCandidatesWire,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    #[props(default = CHANGES_LEGEND)] legend_text: &'static str,
    #[props(default = CHANGES_HELP)] help_text: &'static str,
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
            legend { "{legend_text}" }
            p { id: "{help}", "{help_text}" }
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
            relays: vec![],
            no_responses: vec![],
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
            official: None,
            result_relays: vec![],
            latest_client_review: None,
            review_evidence_candidates: vec![],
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
        /// Whether the harness statement withholds its forms, as while a
        /// command of its question has an unknown outcome.
        hide_forms: Signal<bool>,
        correct: Signal<Option<Controller<CorrectClientStatementWire>>>,
        later: Signal<Option<Controller<SupersedeClientStatementWire>>>,
        baseline: Signal<Option<Signal<Option<ClientWordingWire>>>>,
        relay: Signal<Option<Controller<RecordClientQuestionRelayedWire>>>,
        no_response: Signal<Option<Controller<RecordClientNoResponseWire>>>,
        result: Signal<Option<Controller<RecordResultReviewRelayWire>>>,
        preview: Signal<Option<Signal<Option<PreviewState>>>>,
    }

    /// The records with question, opinion and result relay controllers and
    /// the result preview the test can reach, which outlive the forms and
    /// the live re-reads, as in `ClientRelayRecords`.
    #[component]
    fn RecordsHarness(data: ClientRelayWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
        let opinion = use_controller::<RecordClientOpinionWire>(reload_generation);
        let result = use_controller::<RecordResultReviewRelayWire>(reload_generation);
        let preview = use_signal(|| None::<PreviewState>);
        use_effect(move || probe.pose.set(Some(pose)));
        use_effect(move || probe.opinion.set(Some(opinion)));
        use_effect(move || probe.result.set(Some(result)));
        use_effect(move || probe.preview.set(Some(preview)));
        let data = (probe.live_relay)().unwrap_or(data);
        rsx! {
            RecordsBody { topic_id: topic(), data, reload_generation, pose, onpose: move |_| {}, onrecover: move |_| {},
                opinion, onopinion: move |_| {}, onrecoveropinion: move |_| {},
                result, preview, onresult: move |_| {}, onrecoverresult: move |_| {}, oncommitted: move |_| {}
            }
        }
    }

    /// One question whose answer, relay and no-response controllers outlive
    /// its forms and its live re-reads, as in `QuestionItem`.
    #[component]
    fn QuestionHarness(
        question: ClientQuestionWire,
        targets: ClientContextCandidatesWire,
    ) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let answer = use_controller::<RecordClientAnswerWire>(reload_generation);
        let relay = use_controller::<RecordClientQuestionRelayedWire>(reload_generation);
        let no_response = use_controller::<RecordClientNoResponseWire>(reload_generation);
        use_effect(move || probe.answer.set(Some(answer)));
        use_effect(move || probe.relay.set(Some(relay)));
        use_effect(move || probe.no_response.set(Some(no_response)));
        let question = (probe.live)().unwrap_or(question);
        let targets = (probe.live_targets)().unwrap_or(targets);
        rsx! {
            ol { QuestionRecord { topic_id: topic(), question, targets, reload_generation, answer, onanswer: move |_| {}, onrecover: move |_| {},
                relay, onrelay: move |_| {}, onrecoverrelay: move |_| {},
                no_response, onnoresponse: move |_| {}, onrecovernoresponse: move |_| {},
                oncommitted: move |_| {}
            } }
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
                later, onlater: move |_| {}, onrecoverlater: move |_| {},
                hide_forms: (probe.hide_forms)()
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
            hide_forms: Signal::new(false),
            correct: Signal::new(None),
            later: Signal::new(None),
            baseline: Signal::new(None),
            relay: Signal::new(None),
            no_response: Signal::new(None),
            result: Signal::new(None),
            preview: Signal::new(None),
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
                ChangeKind::Agreement,
                ChangeKind::Material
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
                failure_text(&failure(&ServerFnError::new(message)), CONFLICT_TEXT).as_deref(),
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
        // The answer form, and meanwhile the statement's forms too.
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

    // ── Relays, no responses and the unconfirmed-by-client stage ──────────

    const DAY: i64 = 86_400_000_000;

    fn relayed_record(relay: u64, day: i64, relayer: &str) -> ClientQuestionRelayWire {
        ClientQuestionRelayWire {
            relay,
            channel: ClientChannelWire::Email,
            relayed_on_micros: day * DAY,
            relayer: relayer.into(),
            topic_version: 4,
            recorded_at_micros: 6_000_000,
        }
    }

    fn no_response_record(
        no_response: u64,
        relay: u64,
        day: i64,
        recorder: &str,
    ) -> ClientNoResponseWire {
        ClientNoResponseWire {
            no_response,
            relay,
            checked_on_micros: day * DAY,
            reason: format!("No reply to relay {relay}.\nChased once by email."),
            recorder: recorder.into(),
            topic_version: 4,
            recorded_at_micros: 7_000_000,
        }
    }

    /// Question `n` with these records and the status the server derives
    /// from them alone.
    fn staged_question(
        n: u64,
        relays: Vec<ClientQuestionRelayWire>,
        no_responses: Vec<ClientNoResponseWire>,
        answers: Vec<ClientAnswerWire>,
    ) -> ClientQuestionWire {
        let latest = relays.last().map(|relayed| relayed.relay);
        let status = if !answers.is_empty() {
            ClientQuestionStatusWire::AnswerRecorded
        } else if latest.is_none() {
            ClientQuestionStatusWire::NoAnswerRecorded
        } else if no_responses
            .iter()
            .any(|recorded| Some(recorded.relay) == latest)
        {
            ClientQuestionStatusWire::NoResponseRecorded
        } else {
            ClientQuestionStatusWire::Relayed
        };
        let mut question = question(n, answers);
        question.status = status;
        question.relays = relays;
        question.no_responses = no_responses;
        question
    }

    fn relay_request(question: u64) -> RecordClientQuestionRelayedWire {
        RecordClientQuestionRelayedWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            question,
            channel: ClientChannelWire::Email,
            relayed_on_micros: DAY,
        }
    }

    fn no_response_request(relay: u64) -> RecordClientNoResponseWire {
        RecordClientNoResponseWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            question: 1,
            relay,
            checked_on_micros: 2 * DAY,
            reason: "No reply after two emails.".into(),
        }
    }

    fn relayed_result(question: u64, relay: u64) -> ClientQuestionRelayedResultWire {
        ClientQuestionRelayedResultWire {
            question,
            relay,
            cursor: "c".into(),
        }
    }

    fn no_response_result(question: u64, no_response: u64) -> ClientNoResponseResultWire {
        ClientNoResponseResultWire {
            question,
            no_response,
            cursor: "c".into(),
        }
    }

    /// The question's own item, up to the end of its list.
    fn question_item(html: &str, n: u64) -> &str {
        let start = html
            .find(&format!("<li id=\"client-question-{n}\""))
            .unwrap_or_else(|| panic!("question {n}: {html}"));
        let rest = &html[start..];
        &rest[..rest.find("</li></ol>").expect("the question list ends") + "</li>".len()]
    }

    fn unconfirmed_lines(n: u64, stage: &str) -> String {
        format!("<p id=\"client-question-{n}-status\" data-record-kind=\"no_answer_recorded\">No client answer recorded</p><p id=\"client-question-{n}-unconfirmed\" data-record-kind=\"client_unconfirmed\">Unconfirmed by client</p><p id=\"client-question-{n}-stage\">{stage}</p>")
    }

    #[test]
    fn the_questions_section_says_only_a_recorded_client_answer_confirms_a_question() {
        let html = render_records(relay(vec![]));
        assert!(
            html.contains(&format!("<h2 id=\"client-questions-heading\" class=\"text-doc-h3\">Client questions and answers</h2><p id=\"client-questions-unconfirmed-help\">{UNCONFIRMED_HELP}</p>")),
            "{html}"
        );
        assert_eq!(
            UNCONFIRMED_HELP,
            "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it."
        );
        assert_quiet(&html);
    }

    #[test]
    fn each_stage_shows_its_status_and_stage_lines_and_an_answered_question_shows_neither() {
        let kept = render_question(staged_question(1, vec![], vec![], vec![]));
        let relayed = render_question(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let no_response = render_question(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![no_response_record(1, 1, 2, "observer")],
            vec![],
        ));
        let late_answer = render_question(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![no_response_record(1, 1, 2, "observer")],
            vec![answer(1)],
        ));
        for (html, status, stage) in [
            (&kept, "no_answer_recorded", STAGE_KEPT),
            (&relayed, "relayed", STAGE_RELAYED),
            (&no_response, "no_response_recorded", STAGE_NO_RESPONSE),
        ] {
            assert_in_order(
                html,
                &[
                    &format!("<li id=\"client-question-1\" data-question-status=\"{status}\""),
                    "<p id=\"client-question-1-by\">",
                    &unconfirmed_lines(1, stage),
                    // The relay form is always offered, the answer form last.
                    "<summary>Record that question 1 was relayed to the client</summary>",
                    &format!("<summary>{}</summary>", esc(&answer_form(1))),
                    "</details></li>",
                ],
            );
            assert_quiet(html);
        }
        assert_eq!(STAGE_KEPT, "Not relayed to the client yet.");
        assert_eq!(
            STAGE_RELAYED,
            "Relayed to the client; no client answer recorded yet."
        );
        assert_eq!(
            STAGE_NO_RESPONSE,
            "No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance."
        );
        assert_eq!(UNCONFIRMED, "Unconfirmed by client");
        for absent in ["client-question-1-relays", "client-question-1-no-responses"] {
            assert!(!kept.contains(absent), "{absent}: {kept}");
        }
        // The no-response form only at the relayed stage.
        let no_response_form =
            "<summary>Record that the client did not respond to question 1</summary>";
        assert!(relayed.contains(no_response_form), "{relayed}");
        for html in [&kept, &no_response, &late_answer] {
            assert!(!html.contains(no_response_form), "{html}");
        }
        // A client answer recorded after a no response: answered, no
        // unconfirmed or stage line, the relay and no-response records kept.
        assert_in_order(
            &late_answer,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
                "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
                &format!("<p id=\"client-question-no-response-1-kind\">{NO_RESPONSE_KIND}</p>"),
                "<ul id=\"client-question-1-answers\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                "<summary>Record that question 1 was relayed to the client</summary>",
            ],
        );
        for absent in [
            "client-question-1-status",
            "client-question-1-unconfirmed",
            "client-question-1-stage",
            "client_unconfirmed",
            UNCONFIRMED,
        ] {
            assert!(!late_answer.contains(absent), "{absent}: {late_answer}");
        }
        assert_quiet(&late_answer);
        // No word for a confirmed, accepted or agreed question exists.
        for html in [&kept, &relayed, &no_response, &late_answer] {
            for absent in [
                "Confirmed by client",
                "confirmed by the client",
                "accepted",
                "overdue",
                " ago",
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
        }
    }

    #[test]
    fn relay_and_no_response_records_come_before_the_answers_and_the_new_forms_before_the_answer_form(
    ) {
        let html = render_question(staged_question(
            1,
            vec![
                relayed_record(1, 1, "owner"),
                relayed_record(3, 4, "a former member"),
            ],
            vec![no_response_record(2, 1, 3, "observer")],
            vec![],
        ));
        let id = "client-question-1";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-question-status=\"relayed\""),
                &format!("<p id=\"{id}-by\">"),
                &format!("<ul id=\"{id}-relays\" class=\"mt-3 flex flex-col gap-2\">"),
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\" class=\"rounded border border-rule p-3\">",
                "<p id=\"client-question-relay-1-kind\">Relayed to the client (recorded by the team)</p>",
                "<p id=\"client-question-relay-1-source\">Relay 1: relayed by owner · Email · relayed on 1970-01-02 UTC</p>",
                "<p id=\"client-question-relay-1-recorded\">Recorded at Topic v4 · 1970-01-01 00:00:06 UTC</p></li>",
                // Relays in recording order, as read.
                "<li id=\"client-question-relay-3\" data-record-kind=\"question_relayed\"",
                "<p id=\"client-question-relay-3-source\">Relay 3: relayed by a former member · Email · relayed on 1970-01-05 UTC</p>",
                "</li></ul>",
                &format!("<ul id=\"{id}-no-responses\" class=\"mt-3 flex flex-col gap-2\">"),
                "<li id=\"client-question-no-response-2\" data-record-kind=\"no_response_recorded\" class=\"rounded border border-rule p-3\">",
                "<p id=\"client-question-no-response-2-kind\">No response recorded (not an answer, agreement or acceptance)</p>",
                "<p id=\"client-question-no-response-2-reason\" class=\"whitespace-pre-wrap\">No reply to relay 1.\nChased once by email.</p>",
                "<p id=\"client-question-no-response-2-source\">Checked on 1970-01-04 UTC for relay 1 · recorded by observer at Topic v4 · 1970-01-01 00:00:07 UTC</p></li></ul>",
                &unconfirmed_lines(1, STAGE_RELAYED),
                // The relay form.
                "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record that question 1 was relayed to the client</summary>",
                &format!("<p id=\"{id}-relay-help\">{RELAY_HELP}</p>"),
                &format!("<form aria-label=\"Record that question 1 was relayed to the client\" aria-describedby=\"{id}-relay-help\""),
                "Channel<select",
                "Choose explicitly</option>",
                "Other channel</option>",
                "Relayed on (UTC date)<input",
                "<button type=\"submit\"",
                "Record relay</button>",
                "</details>",
                // The no-response form, for the latest relay on screen.
                "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record that the client did not respond to question 1</summary>",
                &format!("<p id=\"{id}-no-response-help\">{}</p>", esc(&no_response_help(3))),
                &format!("<form aria-label=\"Record that the client did not respond to question 1\" aria-describedby=\"{id}-no-response-help\""),
                "Reason for recording no response<textarea",
                "Checked on (UTC date)<input",
                "<button type=\"submit\"",
                "Record no response</button>",
                "</details>",
                // The answer form stays last.
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "Record answer</button>",
                "</details></li>",
            ],
        );
        assert_quiet(&html);
        assert_eq!(
            RELAY_HELP,
            "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it."
        );
        assert_eq!(
            no_response_help(3),
            "Record only that the client has not responded to the latest relay of this question (relay 3). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member."
        );
        assert_eq!(RELAYED_KIND, "Relayed to the client (recorded by the team)");
        assert_eq!(
            NO_RESPONSE_KIND,
            "No response recorded (not an answer, agreement or acceptance)"
        );
        for (channel, text) in [
            (ClientChannelWire::Meeting, "Meeting"),
            (ClientChannelWire::Call, "Phone or video call"),
            (ClientChannelWire::Email, "Email"),
            (ClientChannelWire::Message, "Chat or message"),
            (ClientChannelWire::Other, "Other channel"),
        ] {
            let mut relayed = relayed_record(1, 1, "owner");
            relayed.channel = channel;
            let html = render_question(staged_question(1, vec![relayed], vec![], vec![]));
            assert!(
                html.contains(&format!(
                    "Relay 1: relayed by owner · {text} · relayed on 1970-01-02 UTC</p>"
                )),
                "{text}: {html}"
            );
        }
    }

    #[test]
    fn a_question_renders_the_same_whatever_the_read_time() {
        let questions = vec![
            staged_question(3, vec![], vec![], vec![]),
            staged_question(2, vec![relayed_record(1, -400, "owner")], vec![], vec![]),
            staged_question(
                1,
                vec![relayed_record(2, 1, "consultant")],
                vec![no_response_record(1, 2, 2, "observer")],
                vec![],
            ),
        ];
        let list = |read_at_micros: i64| {
            let mut data = relay(questions.clone());
            data.read_at_micros = read_at_micros;
            let html = render_records(data);
            let start = html
                .find("<ol id=\"client-questions-list\"")
                .expect("the questions are listed");
            let end = start + html[start..].find("</ol>").expect("the list ends");
            html[start..end].to_owned()
        };
        let now = list(5_000_000);
        assert_eq!(list(5_000_000 + 400 * DAY), now);
        assert_eq!(list(5_000_000 + 3_650 * DAY), now);
        // The 400-day-old relay is still only relayed and unconfirmed.
        assert_in_order(
            &now,
            &[
                "<li id=\"client-question-2\" data-question-status=\"relayed\"",
                "relayed on 1968-11-27 UTC</p>",
                &unconfirmed_lines(2, STAGE_RELAYED),
            ],
        );
    }

    #[test]
    fn relay_and_no_response_results_say_what_was_recorded_and_failures_follow_the_shared_rules() {
        assert_eq!(
            relayed_text(&relayed_result(2, 1)),
            "Relay 1 recorded for question 2."
        );
        assert_eq!(
            no_response_text(&no_response_result(1, 1), 2),
            "No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance."
        );
        for message in [
            "Record that this question was relayed to the client before recording no response.",
            "A client answer to this question is already recorded; record no response only for an unanswered question.",
            "No response is already recorded for the latest relay of this question. Record a new relay first.",
            "There is no such relay of this question.",
            "The date you checked for a response cannot be earlier than the date of the latest relay.",
            "The date the question was relayed cannot be later than today.",
            "The date you checked for a response cannot be later than today.",
        ] {
            assert_eq!(
                failure_text(&failure(&ServerFnError::new(message)), CONFLICT_TEXT).as_deref(),
                Some(message),
                "{message}"
            );
        }
        assert_eq!(
            RELAY_RECOVERY,
            RecoveryWording {
                reason: "Record relay again to confirm sends your earlier request unchanged; it cannot record a second relay.",
                label: "Record relay again to confirm",
                busy: "Confirming relay…",
            }
        );
        assert_eq!(
            NO_RESPONSE_RECOVERY,
            RecoveryWording {
                reason: "Record no response again to confirm sends your earlier request unchanged; it cannot record a second no response.",
                label: "Record no response again to confirm",
                busy: "Confirming no response…",
            }
        );
    }

    #[test]
    fn relay_and_no_response_result_lines_come_before_the_answer_form_and_only_after_an_action() {
        let mut dom = question_dom(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let probe = probe(&mut dom);
        let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
        let no_response = dom
            .in_runtime(|| *probe.no_response.peek())
            .expect("mounted");
        assert_quiet(&dioxus_ssr::render(&dom));
        dom.in_runtime(|| relay.report(true, relayed_text(&relayed_result(1, 1))));
        dom.in_runtime(|| {
            no_response.sending();
            let rejected = "There is no such relay of this question.";
            assert_eq!(no_response.settle(Err(ServerFnError::new(rejected))), None);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "Record no response</button>",
                "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
                "<p id=\"client-question-1-no-response-error\" role=\"alert\">There is no such relay of this question.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "</details></li>",
            ],
        );
        assert!(
            !html.contains("-recovery"),
            "a rejection has no recovery: {html}"
        );
    }

    #[test]
    fn an_unknown_relay_hides_every_form_of_its_question_through_a_live_update_and_a_reload() {
        let mut dom = question_dom(question(1, vec![]));
        let probe = probe(&mut dom);
        let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = relay.retry;
            let sent = retry.write().submit(0, |_| relay_request(1));
            relay.sending();
            assert_eq!(relay.settle(Err(offline())), None);
            // The lost request was committed: a live re-read shows the relay
            // and the relayed stage, then the viewer reloads.
            let mut live = probe.live;
            live.set(Some(staged_question(
                1,
                vec![relayed_record(1, 1, "owner")],
                vec![],
                vec![],
            )));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        assert_in_order(
            item,
            &[
                "<li id=\"client-question-1\" data-question-status=\"relayed\"",
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
                &unconfirmed_lines(1, STAGE_RELAYED),
                &format!("<p id=\"client-question-1-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"client-question-1-relay-recovery-reason\">{}</p>", RELAY_RECOVERY.reason),
                "<button id=\"client-question-1-relay-recovery\" type=\"button\"",
                "aria-describedby=\"client-question-1-relay-recovery-reason\"",
                "Record relay again to confirm</button></li>",
            ],
        );
        // No relay, no-response or answer form meanwhile, though the
        // question is at the relayed stage.
        for absent in [
            "<form",
            "<details",
            "-help\"",
            "client-answer-1-recovery",
            "no-response-recovery",
        ] {
            assert!(!item.contains(absent), "{absent}: {html}");
        }
        dom.in_runtime(|| {
            assert_eq!(
                relay.retry.read().request,
                Some(sent.clone()),
                "a live update and a reload keep the exact request"
            );
            assert_eq!(
                relay.recover(),
                Some(sent.clone()),
                "the exact retained request"
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Confirming relay…</button>"), "{html}");
        assert!(!question_item(&html, 1).contains("<form"), "{html}");
        dom.in_runtime(|| {
            let confirmed = relay.settle(Ok(relayed_result(1, 1))).expect("confirmed");
            relay.report(true, relayed_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert_in_order(
            &html,
            &[
                "<summary>Record that question 1 was relayed to the client</summary>",
                "<summary>Record that the client did not respond to question 1</summary>",
                "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
                "</details></li>",
            ],
        );
        dom.in_runtime(|| assert_eq!(relay.retry.read().request, None));
    }

    #[test]
    fn an_unknown_no_response_keeps_its_recovery_when_its_form_condition_turns_false() {
        let mut dom = question_dom(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let probe = probe(&mut dom);
        let no_response = dom
            .in_runtime(|| *probe.no_response.peek())
            .expect("mounted");
        assert!(dioxus_ssr::render(&dom)
            .contains("<summary>Record that the client did not respond to question 1</summary>"));
        let sent = dom.in_runtime(|| {
            let mut retry = no_response.retry;
            let sent = retry.write().submit(1, no_response_request);
            no_response.sending();
            assert_eq!(no_response.settle(Err(offline())), None);
            // It was committed: the live re-read moves the question to the
            // no-response stage, where no no-response form is offered.
            let mut live = probe.live;
            live.set(Some(staged_question(
                1,
                vec![relayed_record(1, 1, "owner")],
                vec![no_response_record(1, 1, 2, "consultant")],
                vec![],
            )));
            sent
        });
        let sent = sent.expect("sent");
        assert_eq!(sent.relay, 1);
        let check = |dom: &VirtualDom| {
            let html = dioxus_ssr::render(dom);
            let item = question_item(&html, 1).to_owned();
            assert_in_order(
                &item,
                &[
                    "<li id=\"client-question-1\" data-question-status=\"no_response_recorded\"",
                    "<li id=\"client-question-no-response-1\" data-record-kind=\"no_response_recorded\"",
                    &unconfirmed_lines(1, STAGE_NO_RESPONSE),
                    &format!("<p id=\"client-question-1-no-response-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                    &format!("<p id=\"client-question-1-no-response-recovery-reason\">{}</p>", NO_RESPONSE_RECOVERY.reason),
                    "<button id=\"client-question-1-no-response-recovery\" type=\"button\"",
                    "Record no response again to confirm</button></li>",
                ],
            );
            for absent in ["<form", "<details", "client-question-1-relay-recovery"] {
                assert!(!item.contains(absent), "{absent}: {item}");
            }
        };
        settle_dom(&mut dom);
        check(&dom);
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        check(&dom);
        dom.in_runtime(|| {
            assert_eq!(
                no_response.retry.read().request,
                Some(sent.clone()),
                "the form going away, a live update and a reload keep the exact request"
            );
            assert_eq!(no_response.recover(), Some(sent.clone()));
        });
        settle_dom(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains("Confirming no response…</button>"));
        dom.in_runtime(|| {
            let confirmed = no_response
                .settle(Ok(no_response_result(1, 1)))
                .expect("confirmed");
            no_response.report(true, no_response_text(&confirmed, sent.relay));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        assert!(!item.contains("-recovery"), "{item}");
        assert!(
            !item.contains("Record that the client did not respond"),
            "{item}"
        );
        assert_in_order(
            item,
            &[
                "<summary>Record that question 1 was relayed to the client</summary>",
                "<p id=\"client-question-1-no-response-result\" role=\"status\" tabindex=\"-1\">No response recorded for question 1 after relay 1. It is not an answer, an agreement or an acceptance.</p>",
                &format!("<summary>{}</summary>", esc(&answer_form(1))),
            ],
        );
    }

    #[test]
    fn an_unknown_answer_hides_the_relay_and_no_response_forms_too() {
        let mut dom = question_dom(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let probe = probe(&mut dom);
        let answer_controller = dom.in_runtime(|| *probe.answer.peek()).expect("mounted");
        dom.in_runtime(|| {
            let mut retry = answer_controller.retry;
            assert!(retry.write().submit(0, |_| answer_request("Yes")).is_some());
            assert_eq!(answer_controller.settle(Err(offline())), None);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        for absent in [
            "<form",
            "<details",
            "client-question-1-relay-",
            "client-question-1-no-response-",
        ] {
            assert!(!item.contains(absent), "{absent}: {item}");
        }
        assert!(
            item.ends_with("Record answer again to confirm</button></li>"),
            "{item}"
        );
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_new_relay_and_no_response_commands() {
        let mut dom = question_dom(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let probe = probe(&mut dom);
        let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
        let no_response = dom
            .in_runtime(|| *probe.no_response.peek())
            .expect("mounted");
        let (first_relay, first_no_response) = dom.in_runtime(|| {
            let (mut relay_retry, mut no_response_retry) = (relay.retry, no_response.retry);
            let first_relay = relay_retry
                .write()
                .submit(0, |_| relay_request(1))
                .expect("sent");
            assert_eq!(relay.settle(Err(offline())), None);
            // While the outcome is unknown no other relay can be sent.
            assert_eq!(relay_retry.write().submit(0, |_| relay_request(2)), None);
            let first_no_response = no_response_retry
                .write()
                .submit(1, no_response_request)
                .expect("sent");
            assert_eq!(
                no_response.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            // Without a reload the same input keeps its command id and the
            // relay it was drafted for, whatever relay is now on screen.
            let again = no_response_retry
                .write()
                .submit(2, no_response_request)
                .expect("sent");
            assert_eq!(again, first_no_response);
            assert_eq!(
                no_response.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
            (first_relay, first_no_response)
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            // The reload keeps the unknown relay and forgets the conflicted
            // no response.
            assert_eq!(relay.retry.read().request, Some(first_relay.clone()));
            assert_eq!(relay.recover(), Some(first_relay.clone()));
            assert_eq!(
                relay.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut no_response_retry = no_response.retry;
            assert_eq!(no_response_retry.read().request, None);
            let fresh = no_response_retry
                .write()
                .submit(2, no_response_request)
                .expect("sent");
            assert_ne!(fresh.command_id, first_no_response.command_id);
            assert_eq!(fresh.relay, 2, "the relay now on screen");
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = relay.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted relay"
            );
            let fresh = retry.write().submit(0, |_| relay_request(1)).expect("sent");
            assert_ne!(fresh.command_id, first_relay.command_id);
        });
    }

    #[test]
    fn relay_and_no_response_validation_uses_the_server_limits_and_wording() {
        let relay_input = |channel: Option<&str>, date: &str| {
            let mut fields = Fields::from([(RELAYED_ON.into(), date.into())]);
            if let Some(channel) = channel {
                fields.insert(CHANNEL.into(), channel.into());
            }
            validate_relay(&fields)
        };
        assert_eq!(
            relay_input(Some("email"), " 2025-11-03 "),
            Ok(RelayInput {
                channel: ClientChannelWire::Email,
                relayed_on_micros: 1_762_128_000_000_000,
            })
        );
        assert_eq!(
            relay_input(None, "2025-1-3"),
            Err(Fields::from([
                (CHANNEL.into(), "Choose the channel.".into()),
                (
                    RELAYED_ON.into(),
                    "Enter the date the question was relayed as YYYY-MM-DD.".into()
                ),
            ]))
        );
        for date in ["", "2025-02-30", "10000-01-01", "2025-11-03junk"] {
            assert_eq!(
                relay_input(Some("fax"), date),
                Err(Fields::from([
                    (CHANNEL.into(), CHOOSE_CHANNEL.into()),
                    (RELAYED_ON.into(), RELAY_DATE_FORMAT.into()),
                ])),
                "{date:?}"
            );
        }

        let no_response = |reason: &str, date: &str| {
            validate_no_response(&Fields::from([
                (NO_RESPONSE_REASON.into(), reason.into()),
                (CHECKED_ON.into(), date.into()),
            ]))
        };
        assert_eq!(
            no_response("  No reply\nafter two emails ", "2025-11-10"),
            Ok(NoResponseInput {
                reason: "No reply\nafter two emails".into(),
                checked_on_micros: 1_762_732_800_000_000,
            })
        );
        let reason_error = |message: &str| -> Result<NoResponseInput, Fields> {
            Err(Fields::from([(
                NO_RESPONSE_REASON.into(),
                message.to_owned(),
            )]))
        };
        let long = "x".repeat(1001);
        for (reason, message) in [
            ("", "Enter why you are recording no response."),
            ("   ", "Enter why you are recording no response."),
            (
                "Line\u{7}bell",
                "Remove control characters from the reason.",
            ),
            (
                long.as_str(),
                "Keep the reason to 1000 characters or fewer.",
            ),
        ] {
            assert_eq!(
                no_response(reason, "2025-11-10"),
                reason_error(message),
                "{reason:?}"
            );
        }
        // Controls at either end are refused before trimming could drop them.
        for control in ['\t', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{7}'] {
            for reason in [format!("{control}No reply"), format!("No reply{control}")] {
                assert_eq!(
                    no_response(&reason, "2025-11-10"),
                    reason_error("Remove control characters from the reason."),
                    "{reason:?}"
                );
            }
        }
        assert!(no_response(&"x".repeat(1000), "2025-11-10").is_ok());
        assert_eq!(
            no_response("", "2025-1-3"),
            Err(Fields::from([
                (
                    NO_RESPONSE_REASON.into(),
                    "Enter why you are recording no response.".into()
                ),
                (
                    CHECKED_ON.into(),
                    "Enter the date you checked for a response as YYYY-MM-DD.".into()
                ),
            ]))
        );
        assert_eq!(
            no_response("No reply", "2025-11-10T00:00"),
            Err(Fields::from([(
                CHECKED_ON.into(),
                CHECK_DATE_FORMAT.into()
            )]))
        );
    }

    #[test]
    fn an_unknown_relay_on_an_answered_question_withholds_its_statements_forms_too() {
        let mut dom = question_dom(staged_question(1, vec![], vec![], vec![answer(1)]));
        let probe = probe(&mut dom);
        let relay = dom.in_runtime(|| *probe.relay.peek()).expect("mounted");
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        for present in [
            "<summary>Correct this record</summary>",
            "<summary>Record what the client said later</summary>",
            "<summary>Record that question 1 was relayed to the client</summary>",
            "<summary>Record the client",
        ] {
            assert!(item.contains(present), "{present}: {item}");
        }
        let sent = dom.in_runtime(|| {
            let mut retry = relay.retry;
            let sent = retry.write().submit(0, |_| relay_request(1));
            relay.sending();
            assert_eq!(relay.settle(Err(offline())), None);
            // Relaying an answered question keeps it answered; the lost
            // relay was committed and a live re-read shows it, then the
            // viewer reloads.
            let mut live = probe.live;
            live.set(Some(staged_question(
                1,
                vec![relayed_record(1, 1, "owner")],
                vec![],
                vec![answer(1)],
            )));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        assert_in_order(
            item,
            &[
                "<li id=\"client-question-1\" data-question-status=\"answer_recorded\"",
                "<li id=\"client-question-relay-1\" data-record-kind=\"question_relayed\"",
                "<li id=\"client-statement-1\" data-record-kind=\"client_answer\"",
                &no_interpretation(1),
                "</li></ul>",
                &format!("<p id=\"client-question-1-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "Record relay again to confirm</button></li>",
            ],
        );
        // No form anywhere in the question, the statement's included.
        assert_eq!(item.matches("<form").count(), 0, "{item}");
        assert_eq!(item.matches("<details").count(), 0, "{item}");
        dom.in_runtime(|| {
            assert_eq!(relay.retry.read().request, Some(sent.clone()));
            assert_eq!(
                relay.recover(),
                Some(sent.clone()),
                "the exact retained request"
            );
            let confirmed = relay.settle(Ok(relayed_result(1, 1))).expect("confirmed");
            relay.report(true, relayed_text(&confirmed));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let item = question_item(&html, 1);
        // Confirmed: every form is offered again, the statement's included.
        for present in [
            "<summary>Correct this record</summary>",
            "<summary>Record what the client said later</summary>",
            "<summary>Record that question 1 was relayed to the client</summary>",
            "<summary>Record the client",
            "<p id=\"client-question-1-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 recorded for question 1.</p>",
        ] {
            assert!(item.contains(present), "{present}: {item}");
        }
        assert!(!item.contains("-recovery"), "{item}");
    }

    #[test]
    fn a_statement_withholding_its_forms_keeps_its_drafts_recoveries_and_result_lines() {
        let mut dom = statement_dom(
            Statement::answer(&answer(1)),
            ClientContextCandidatesWire::default(),
        );
        let probe = probe(&mut dom);
        let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
        let later = dom.in_runtime(|| *probe.later.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut fields = correct.fields;
            fields
                .write()
                .insert(REASON.into(), "The date was mistyped.".into());
            correct.report(false, NOTHING_TO_CORRECT.into());
            let mut retry = later.retry;
            let sent = retry
                .write()
                .submit(0, |_| later_request("Weekly after all."));
            later.sending();
            assert_eq!(later.settle(Err(offline())), None);
            let mut hide = probe.hide_forms;
            hide.set(true);
            sent
        });
        let sent = sent.expect("sent");
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        for absent in ["<form", "<details", "client-statement-1-correct-help"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_in_order(
            &html,
            &[
                &no_interpretation(1),
                &format!("<p id=\"client-statement-1-correct-error\" role=\"alert\">{}</p>", esc(NOTHING_TO_CORRECT)),
                &format!("<p id=\"client-statement-1-later-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                "<button id=\"client-statement-1-later-recovery\" type=\"button\"",
                "Record later statement again to confirm</button>",
            ],
        );
        dom.in_runtime(|| {
            assert_eq!(later.retry.read().request, Some(sent.clone()));
            assert_eq!(
                correct.fields.read().get(REASON).map(String::as_str),
                Some("The date was mistyped."),
                "the correction draft is kept while its form is withheld"
            );
            let mut hide = probe.hide_forms;
            hide.set(false);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        // The correction form is offered again; the later statement still
        // awaits confirmation, so only its recovery shows.
        assert!(
            html.contains("<summary>Correct this record</summary>"),
            "{html}"
        );
        assert!(
            !html.contains("<summary>Record what the client said later</summary>"),
            "{html}"
        );
        assert!(html.contains("client-statement-1-later-recovery"), "{html}");
        dom.in_runtime(|| {
            assert_eq!(
                correct.fields.read().get(REASON).map(String::as_str),
                Some("The date was mistyped.")
            );
            assert_eq!(later.recover(), Some(sent.clone()));
        });
    }

    #[test]
    fn the_first_edit_pins_the_relay_a_no_response_is_drafted_for_until_a_conflict_and_a_reload() {
        let mut dom = question_dom(staged_question(
            1,
            vec![relayed_record(1, 1, "owner")],
            vec![],
            vec![],
        ));
        let probe = probe(&mut dom);
        let no_response = dom
            .in_runtime(|| *probe.no_response.peek())
            .expect("mounted");
        let input = || NoResponseInput {
            reason: "No reply after two emails.".into(),
            checked_on_micros: 2 * DAY,
        };
        let help = |relay: u64| {
            format!(
                "<p id=\"client-question-1-no-response-help\">{}</p>",
                esc(&no_response_help(relay))
            )
        };
        dom.in_runtime(|| {
            // The form's input handler, on the first edit with relay 1 on
            // screen, before anything is submitted.
            pin_no_response_relay(no_response.retry, 1);
            assert_eq!(no_response.retry.read().draft, Some(1));
            assert_eq!(no_response.retry.read().request, None);
            // Another member relays the question again: a live update shows
            // relay 2, then the viewer reloads; neither is a conflict.
            let mut live = probe.live;
            live.set(Some(staged_question(
                1,
                vec![
                    relayed_record(1, 1, "owner"),
                    relayed_record(2, 2, "observer"),
                ],
                vec![],
                vec![],
            )));
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("<li id=\"client-question-relay-2\""),
            "{html}"
        );
        // The help names the latest relay on screen, while the draft stays
        // pinned to the relay it was started for.
        assert!(html.contains(&help(2)), "{html}");
        assert!(!html.contains(&help(1)), "{html}");
        dom.in_runtime(|| assert_eq!(no_response.retry.read().draft, Some(1)));
        let sent = dom.in_runtime(|| {
            // A later edit, with relay 2 on screen, keeps relay 1.
            pin_no_response_relay(no_response.retry, 2);
            assert_eq!(no_response.retry.read().draft, Some(1));
            let sent = submit_no_response(no_response.retry, topic(), 1, 2, input()).expect("sent");
            assert_eq!(
                sent.relay, 1,
                "the relay the draft was pinned to, not the one now on screen"
            );
            no_response.sending();
            // The server refuses relay 1 as no longer the latest.
            assert_eq!(
                no_response.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            sent
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"client-question-1-no-response-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(html.contains(&help(2)), "{html}");
        dom.in_runtime(|| {
            let retry = no_response.retry.read();
            assert_eq!(retry.draft, Some(1), "until a reload");
            assert_eq!(retry.request.as_ref().map(|request| request.relay), Some(1));
        });
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&help(2)),
            "the reload after the conflict: {html}"
        );
        dom.in_runtime(|| {
            assert_eq!(no_response.retry.read().draft, None);
            assert_eq!(no_response.retry.read().request, None);
            pin_no_response_relay(no_response.retry, 2);
            let fresh =
                submit_no_response(no_response.retry, topic(), 1, 2, input()).expect("sent");
            assert_eq!(fresh.relay, 2, "a new draft for the latest relay");
            assert_ne!(fresh.command_id, sent.command_id);
        });
    }

    // ── Result review ───────────────────────────────────────────────────────

    const UNDER_RECONSIDERATION: OfficialAgreementStateWire =
        OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 7,
        };
    const NOT_CURRENT: OfficialAgreementStateWire = OfficialAgreementStateWire::NotCurrent {
        agreed_topic_version: 6,
    };

    fn official_wording(version: u64) -> String {
        format!("Archive every folder monthly (v{version}).\nOnly the pilot team.")
    }

    /// Official version `version` at decision wording `version + 1`, agreed at
    /// Topic v6 and officialized on 1970-01-11 at 01:00 UTC.
    fn official(
        version: u64,
        agreement: Option<OfficialAgreementStateWire>,
    ) -> ClientRelayOfficialWire {
        ClientRelayOfficialWire {
            official_version: version,
            wording_version: version + 1,
            topic_version: 6,
            wording: official_wording(version),
            conditions: Some("Only reversible operations".into()),
            uncertainty: None,
            agreement,
            officialized_at_micros: 10 * DAY + 3_600_000_000,
        }
    }

    fn result_relay(
        k: u64,
        version: u64,
        agreement: Option<OfficialAgreementStateWire>,
        currency: ResultRelayCurrencyWire,
        relayed_on_micros: i64,
    ) -> ResultRelayWire {
        ResultRelayWire {
            result_relay: k,
            official_version: version,
            wording_version: version + 1,
            official_topic_version: 6,
            agreement,
            currency,
            wording: official_wording(version),
            conditions: Some("Only reversible operations".into()),
            uncertainty: None,
            channel: ClientChannelWire::Email,
            relayed_on_micros,
            relayer: "consultant".into(),
            topic_version: 7,
            recorded_at_micros: 13 * DAY + 5_000_000,
            reviews: vec![],
        }
    }

    fn reviewed(
        official: Option<ClientRelayOfficialWire>,
        relays: Vec<ResultRelayWire>,
    ) -> ClientRelayWire {
        let mut data = relay(vec![]);
        data.official = official;
        data.result_relays = relays;
        data
    }

    fn result_request(
        official_version: u64,
        agreement: Option<OfficialAgreementStateWire>,
    ) -> RecordResultReviewRelayWire {
        RecordResultReviewRelayWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            official_version,
            agreement,
            channel: ClientChannelWire::Email,
            relayed_on_micros: 12 * DAY,
        }
    }

    fn result_receipt(k: u64, version: u64) -> ResultReviewRelayResultWire {
        ResultReviewRelayResultWire {
            result_relay: k,
            official_version: version,
            cursor: "c".into(),
        }
    }

    /// The opening of a relay's closed response form, up to the relay's
    /// number.
    const REVIEW_FORM_START: &str = "<details class=\"mt-4 rounded border border-rule p-4\"><summary>Record the client&#39;s response to relay ";

    /// The static outcome choices of a response form: the only nodes of a
    /// read without any client response that may name an acceptance.
    const OUTCOME_OPTIONS: [&str; 4] = [
        "<option value=\"accepted\">Accepted</option>",
        "<option value=\"conditionally_accepted\">Accepted with conditions</option>",
        "<option value=\"not_accepted\">Not accepted</option>",
        "<option value=\"change_requested\">Requested changes</option>",
    ];

    /// A rendered read with every closed response form kept whole except
    /// its four static outcome option nodes, and how many forms it had.
    /// Each form offers each option exactly once and nothing else is
    /// removed, so wording anywhere else inside a form is still scanned.
    fn without_outcome_options(html: &str) -> (String, usize) {
        let forms = html.matches(REVIEW_FORM_START).count();
        let mut scanned = html.to_owned();
        for option in OUTCOME_OPTIONS {
            assert_eq!(scanned.matches(option).count(), forms, "{option}: {html}");
            scanned = scanned.replace(option, "");
        }
        (scanned, forms)
    }

    /// The result review section, the last one of a rendered read.
    fn review_section(html: &str) -> &str {
        let start = html
            .find("<section id=\"client-result-review\"")
            .expect("the result review section");
        &html[start..]
    }

    /// The preview region of a rendered read.
    fn preview_region(html: &str) -> &str {
        let start = html
            .find("<section id=\"client-result-preview\"")
            .expect("the preview is open");
        let end = start + html[start..].find("</section>").expect("the preview ends");
        &html[start..end]
    }

    /// Opens the preview as its opener does, at the official content shown.
    fn open_preview(
        dom: &mut VirtualDom,
        probe: Probe,
        official: &ClientRelayOfficialWire,
    ) -> Signal<Option<PreviewState>> {
        let preview = dom.in_runtime(|| *probe.preview.peek()).expect("mounted");
        let key = PreviewKey::of(official);
        dom.in_runtime(|| {
            let mut preview = preview;
            preview.set(Some(PreviewState::Open(key)));
        });
        settle_dom(dom);
        preview
    }

    fn live_read(dom: &VirtualDom, probe: Probe, data: ClientRelayWire) {
        dom.in_runtime(|| {
            let mut live = probe.live_relay;
            live.set(Some(data));
        });
    }

    #[test]
    fn every_client_review_line_says_no_client_response_is_recorded_and_the_boundary() {
        let latest =
            |k: u64,
             version: u64,
             agreement: Option<OfficialAgreementStateWire>,
             currency: ResultRelayCurrencyWire| OfficialClientRelayWire {
                result_relay: k,
                official_version: version,
                relayed_on_micros: 12 * DAY,
                agreement,
                currency,
            };
        let cases = [
            (
                2,
                None,
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                2,
                Some(latest(
                    3,
                    1,
                    None,
                    ResultRelayCurrencyWire::Replaced {
                        current_official_version: 2,
                    },
                )),
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 3) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(1, 1, None, ResultRelayCurrencyWire::Current)),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    2,
                    1,
                    Some(UNDER_RECONSIDERATION),
                    ResultRelayCurrencyWire::Current,
                )),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) as under reconsideration 1 — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    2,
                    1,
                    Some(NOT_CURRENT),
                    ResultRelayCurrencyWire::Current,
                )),
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 2) — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
            (
                1,
                Some(latest(
                    1,
                    1,
                    None,
                    ResultRelayCurrencyWire::ReconsideredSince {
                        reconsideration: 1,
                        since_topic_version: 7,
                    },
                )),
                "relayed_before_reconsideration",
                "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded. Internal agreement and client acceptance are separate.",
            ),
        ];
        for (current, latest, review, line) in cases {
            let (attr, text) = client_review_line(current, latest.as_ref());
            assert_eq!((attr, text.as_str()), (review, line));
            for absent in [
                "Accepted",
                "accepted",
                "Client confirmed",
                "Reviewed by the client",
                "Reconsider",
            ] {
                assert!(!text.contains(absent), "{absent}: {text}");
            }
        }
        assert_eq!(
            RESULT_BOUNDARY,
            "Internal agreement and client acceptance are separate."
        );
    }

    #[test]
    fn without_official_content_the_result_review_says_so_and_offers_no_preview() {
        let html = render_records(reviewed(None, vec![]));
        assert_in_order(
            &html,
            &[
                "<section id=\"client-opinions\"",
                "<section id=\"client-result-review\" aria-labelledby=\"client-result-review-heading\"",
                "<h2 id=\"client-result-review-heading\" class=\"text-doc-h3\">Client review of the official result</h2>",
                &format!("<p id=\"client-result-review-help\">{}</p>", esc(RESULT_HELP)),
                "<p id=\"client-result-review-none\">There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.</p>",
                "<p id=\"client-result-relays-none\">No result relays recorded yet.</p></section>",
            ],
        );
        for absent in [
            "client-result-review-status",
            "data-client-review",
            RESULT_OPENER_ID,
            "client-result-preview",
            "client-result-relays\"",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
        assert_eq!(RESULT_HELP, "Relay only the current official content to the client: its wording, conditions, uncertainty and version. Nothing is sent from here. Record only that you relayed it, how and on which day. A relay is not the client's response or acceptance.");
    }

    #[test]
    fn the_status_line_reads_the_newest_result_relay_with_the_shared_review_line() {
        let replaced = ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        };
        let reconsidered = ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration: 1,
            since_topic_version: 7,
        };
        let current = ResultRelayCurrencyWire::Current;
        let cases = [
            (official(1, None), vec![], "not_relayed", "Client review: official version 1 has not been relayed to the client — no client response recorded."),
            (
                official(1, None),
                vec![result_relay(1, 1, None, current, 12 * DAY)],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-13 UTC (relay 1) — no client response recorded.",
            ),
            (
                official(1, Some(UNDER_RECONSIDERATION)),
                vec![result_relay(1, 1, None, reconsidered, 12 * DAY)],
                "relayed_before_reconsideration",
                "Client review: official version 1 was relayed to the client on 1970-01-13 UTC (relay 1), before reconsideration 1 opened — no client response recorded.",
            ),
            (
                official(1, Some(UNDER_RECONSIDERATION)),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), current, 13 * DAY),
                    result_relay(1, 1, None, reconsidered, 12 * DAY),
                ],
                "relayed",
                "Client review: official version 1 relayed to the client on 1970-01-14 UTC (relay 2) as under reconsideration 1 — no client response recorded.",
            ),
            (
                official(2, None),
                vec![
                    result_relay(2, 1, Some(UNDER_RECONSIDERATION), replaced, 13 * DAY),
                    result_relay(1, 1, None, replaced, 12 * DAY),
                ],
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-14 UTC (relay 2) — no client response recorded.",
            ),
        ];
        for (current, relays, review, line) in cases {
            let html = render_records(reviewed(Some(current), relays));
            assert_in_order(
                review_section(&html),
                &[
                    &format!("<p id=\"client-result-review-help\">{}</p>", esc(RESULT_HELP)),
                    &format!("<p id=\"client-result-review-status\" data-client-review=\"{review}\">{line} {RESULT_BOUNDARY}</p>"),
                    "<button id=\"client-result-preview-opener\" type=\"button\"",
                    "Preview the result relay</button>",
                ],
            );
            assert!(!html.contains("client-result-review-none"), "{html}");
            assert!(!html.contains("client-result-preview\""), "{html}");
            assert_quiet(&html);
        }
    }

    #[test]
    fn the_preview_shows_only_the_official_content_where_it_stands_and_the_boundary() {
        for (agreement, standing, text) in [
            (None, "current", PREVIEW_CURRENT),
            (
                Some(UNDER_RECONSIDERATION),
                "under_reconsideration",
                "Under reconsideration: official version 1 is being reconsidered (reconsideration 1, since Topic v7). Tell the client that this result is under reconsideration.",
            ),
            (
                Some(NOT_CURRENT),
                "not_current",
                "Official version 1 is no longer the current agreement: the topic changed after Topic v6. It stays the official content; tell the client so.",
            ),
        ] {
            let current = official(1, agreement);
            let mut dom = records_dom(reviewed(
                Some(current.clone()),
                vec![result_relay(
                    1,
                    1,
                    agreement,
                    ResultRelayCurrencyWire::Current,
                    12 * DAY,
                )],
            ));
            let probe = probe(&mut dom);
            assert!(!dioxus_ssr::render(&dom).contains("client-result-preview\""));
            open_preview(&mut dom, probe, &current);
            let html = dioxus_ssr::render(&dom);
            assert_in_order(
                review_section(&html),
                &[
                    "<p id=\"client-result-review-status\"",
                    "Preview the result relay</button>",
                    "<section id=\"client-result-preview\"",
                    "<ol id=\"client-result-relays\"",
                ],
            );
            let region = preview_region(&html);
            assert_in_order(
                region,
                &[
                    "<section id=\"client-result-preview\" aria-label=\"Result relay preview\" tabindex=\"-1\"",
                    "<h3 class=\"font-semibold\">Relay preview: official version 1</h3>",
                    "<p id=\"client-result-preview-version\">Official version 1 · Decision wording v2 · Topic v6 · officialized 1970-01-11 01:00:00 UTC</p>",
                    &format!("<p id=\"client-result-preview-standing\" data-official-standing=\"{standing}\">{text}</p>"),
                    &format!("<h4>Wording</h4><p id=\"client-result-preview-wording\" class=\"whitespace-pre-wrap\">{}</p>", official_wording(1)),
                    "<h4>Conditions</h4><p id=\"client-result-preview-conditions\" class=\"whitespace-pre-wrap\">Only reversible operations</p>",
                    "<h4>Uncertainty</h4><p id=\"client-result-preview-uncertainty\" class=\"whitespace-pre-wrap\">None stated</p>",
                    "<p id=\"client-result-preview-boundary\">Internal agreement and client acceptance are separate.</p>",
                    "<p id=\"client-result-preview-excluded\">Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.</p>",
                    "<form aria-label=\"Record that this result was relayed to the client\" aria-describedby=\"client-result-preview-boundary\"",
                    "Channel<select",
                    "Choose explicitly</option>",
                    "Relayed on (UTC date)<input",
                    "Record result relay</button>",
                    "</form>",
                    "Close preview</button>",
                ],
            );
            // Only the official content: no handle, agreement, premise or
            // execution fact, and nothing the member has not done yet.
            for absent in [
                "consultant",
                "owner",
                "Agreed by",
                "Officialized by",
                "Premises",
                "Execution",
                "halted",
                "Halted",
                "client-result-preview-invalid",
                "<article",
                "role=\"status\"",
                "role=\"alert\"",
                "00000000-",
            ] {
                assert!(!region.contains(absent), "{absent}: {region}");
            }
        }
    }

    #[test]
    fn a_read_that_changes_the_official_version_or_its_standing_invalidates_an_open_preview_for_good(
    ) {
        let current = official(1, None);
        let data = reviewed(Some(current.clone()), vec![]);
        for changed in [
            official(1, Some(UNDER_RECONSIDERATION)),
            official(1, Some(NOT_CURRENT)),
            official(2, None),
        ] {
            let mut dom = records_dom(data.clone());
            let probe = probe(&mut dom);
            let preview = open_preview(&mut dom, probe, &current);
            assert!(dioxus_ssr::render(&dom).contains(RESULT_FORM));
            live_read(&dom, probe, reviewed(Some(changed), vec![]));
            settle_dom(&mut dom);
            let html = dioxus_ssr::render(&dom);
            assert!(
                html.contains("id=\"client-result-preview-opener\" type=\"button\" class=\"mt-3 rounded border border-rule px-4 py-3\" aria-disabled=\"true\""),
                "{html}"
            );
            let region = preview_region(&html);
            assert_eq!(
                region,
                format!("<section id=\"client-result-preview\" aria-label=\"Result relay preview\" tabindex=\"-1\"><p id=\"client-result-preview-invalid\">{RESULT_INVALID}</p><button type=\"button\" class=\"mt-2 rounded border border-rule px-4 py-3\">Close</button>"),
            );
            for absent in [
                "<form",
                "Record result relay</button>",
                "client-result-preview-wording",
                "client-result-preview-boundary",
            ] {
                assert!(!region.contains(absent), "{absent}: {region}");
            }
            dom.in_runtime(|| assert_eq!(*preview.peek(), Some(PreviewState::Invalidated)));
            // A later read showing what it captured does not revive it.
            live_read(&dom, probe, data.clone());
            settle_dom(&mut dom);
            let html = dioxus_ssr::render(&dom);
            assert!(html.contains("client-result-preview-invalid"), "{html}");
            assert!(!html.contains("<form aria-label=\"Record that"), "{html}");
            // Closed, the opener previews the official content now shown.
            dom.in_runtime(|| close_preview(preview, true));
            settle_dom(&mut dom);
            let html = dioxus_ssr::render(&dom);
            assert!(!html.contains("client-result-preview\""), "{html}");
            assert!(html.contains("Preview the result relay</button>"), "{html}");
        }
        assert_eq!(RESULT_INVALID, "This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.");
    }

    #[test]
    fn result_relays_show_what_was_relayed_where_it_stood_whether_it_is_still_current_and_no_client_response(
    ) {
        let html = render_records(reviewed(
            Some(official(2, None)),
            vec![
                result_relay(
                    3,
                    1,
                    Some(NOT_CURRENT),
                    ResultRelayCurrencyWire::Replaced {
                        current_official_version: 2,
                    },
                    13 * DAY,
                ),
                result_relay(
                    2,
                    1,
                    Some(UNDER_RECONSIDERATION),
                    ResultRelayCurrencyWire::ReconsideredSince {
                        reconsideration: 2,
                        since_topic_version: 9,
                    },
                    12 * DAY,
                ),
                result_relay(1, 1, None, ResultRelayCurrencyWire::Current, 11 * DAY),
            ],
        ));
        let item = |k: u64, currency: &str, standing: &str, line: &str, day: &str| {
            vec![
                format!("<li id=\"client-result-relay-{k}\" data-record-kind=\"result_relayed\" data-relay-currency=\"{currency}\""),
                format!("<p id=\"client-result-relay-{k}-kind\">Official result relayed to the client (recorded by the team)</p>"),
                format!("<p id=\"client-result-relay-{k}-version\">Official version 1 · Decision wording v2 · Topic v6</p>"),
                format!("<p id=\"client-result-relay-{k}-standing\">{standing}</p>"),
                format!("<p id=\"client-result-relay-{k}-currency\">{line}</p>"),
                format!("<blockquote id=\"client-result-relay-{k}-wording\" class=\"whitespace-pre-wrap\">{}</blockquote>", official_wording(1)),
                format!("<p id=\"client-result-relay-{k}-conditions\">Conditions: Only reversible operations</p>"),
                format!("<p id=\"client-result-relay-{k}-uncertainty\">Uncertainty: None stated</p>"),
                format!("<p id=\"client-result-relay-{k}-source\">Relay {k}: relayed by consultant · Email · relayed on {day} UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-recorded\">Recorded at Topic v7 · 1970-01-14 00:00:05 UTC</p>"),
                format!("<p id=\"client-result-relay-{k}-response\" data-record-kind=\"no_client_response\">No client response recorded</p>{REVIEW_FORM_START}{k}</summary>"),
                "</details></li>".to_owned(),
            ]
        };
        let mut expected =
            vec!["<ol id=\"client-result-relays\" class=\"mt-4 flex flex-col gap-4\">".to_owned()];
        expected.extend(item(
            3,
            "replaced",
            "Relayed as official content that was no longer the current agreement (the topic changed after Topic v6).",
            "Relayed official version v1; current is v2.",
            "1970-01-14",
        ));
        expected.extend(item(
            2,
            "reconsidered_since",
            "Relayed as under reconsideration (reconsideration 1, since Topic v7).",
            "Official version 1 has been under reconsideration since Topic v9 (reconsideration 2); this relay was recorded before it opened.",
            "1970-01-13",
        ));
        expected.extend(item(
            1,
            "current",
            "Relayed as the current official content.",
            "Official version 1 is still the current official content.",
            "1970-01-12",
        ));
        expected.push("</ol></section>".to_owned());
        let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
        // Every relay now offers its closed response form (entry 8) right
        // after its record, which reads as entry 7 shows it. The scan keeps
        // every form whole but for its static outcome choices.
        let (scanned, forms) = without_outcome_options(&html);
        assert_eq!(forms, 3, "{html}");
        assert_in_order(review_section(&scanned), &expected);
        assert_eq!(
            html.matches("No client response recorded</p>").count(),
            3,
            "{html}"
        );
        for absent in [
            "client-result-relays-none",
            "Accepted",
            "accepted",
            "Client confirmed",
            "Reviewed by the client",
        ] {
            assert!(!scanned.contains(absent), "{absent}: {scanned}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn the_inferred_acceptance_scan_still_reads_wording_inside_a_closed_response_form() {
        let html = render_records(reviewed(
            Some(official(2, None)),
            vec![result_relay(
                1,
                1,
                None,
                ResultRelayCurrencyWire::Current,
                11 * DAY,
            )],
        ));
        let (scanned, forms) = without_outcome_options(&html);
        assert_eq!(forms, 1, "{html}");
        for absent in [
            "Accepted",
            "accepted",
            "Client confirmed",
            "Reviewed by the client",
        ] {
            assert!(!scanned.contains(absent), "{absent}: {scanned}");
        }
        // Wording placed inside the closed form, outside its outcome
        // choices, is still scanned and caught.
        let summary = format!("{REVIEW_FORM_START}1</summary>");
        for (wording, caught) in [
            ("Client accepted official version 1", "accepted"),
            ("Client confirmed official version 1", "Client confirmed"),
            ("Reviewed by the client", "Reviewed by the client"),
        ] {
            let injected = html.replacen(&summary, &format!("{summary}<p>{wording}</p>"), 1);
            assert_ne!(injected, html, "{html}");
            let (scanned, forms) = without_outcome_options(&injected);
            assert_eq!(forms, 1, "{injected}");
            assert!(scanned.contains(&format!("<p>{wording}</p>")), "{scanned}");
            assert!(scanned.contains(caught), "{caught}: {scanned}");
        }
    }

    #[test]
    fn a_recorded_response_is_its_relays_current_response_and_a_past_version_sentence_of_the_status_line(
    ) {
        let replaced = ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        };
        let mut relayed = result_relay(1, 1, None, replaced, 12 * DAY);
        relayed.reviews = vec![ClientReviewWire {
            review: 1,
            outcome: ClientReviewOutcomeWire::Accepted,
            conditions: None,
            quote: "We accept version 1.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 12 * DAY,
            recorder: "observer".into(),
            topic_version: 7,
            recorded_at_micros: 13 * DAY,
            evidence: None,
            replaces: None,
            replaced_by: None,
            context_change: None,
        }];
        let mut data = reviewed(Some(official(2, None)), vec![relayed]);
        data.latest_client_review = Some(LatestClientReviewWire {
            review: 1,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcomeWire::Accepted,
            source_time_micros: 12 * DAY,
            currency: replaced,
        });
        let html = render_records(data);
        assert_in_order(
            review_section(&html),
            &[
                "<p id=\"client-result-review-status\" data-client-review=\"not_relayed\" data-past-client-review=\"accepted\">Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-13 UTC (relay 1) — no client response recorded. Internal agreement and client acceptance are separate. Client accepted past official version 1 (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.</p>",
                "<li id=\"client-result-relay-1\" data-record-kind=\"result_relayed\" data-relay-currency=\"replaced\"",
                "<p id=\"client-result-relay-1-response\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\">Current client response: Client accepted official version 1 (response 1, said on 1970-01-13 UTC).</p>",
                "<ol id=\"client-result-relay-1-reviews\"",
                "<li id=\"client-review-1\" data-record-kind=\"client_review_response\" data-review-outcome=\"accepted\" data-review-current=\"true\"",
                "<p id=\"client-review-1-binding\">Past official version v1; current is v2. This response does not review the current official version.</p>",
                "<summary>Record the client&#39;s response to relay 1</summary>",
                "Official version 1 is a past version; current is v2.",
                "How this response relates to response 1<select",
            ],
        );
        // The relay no longer says no response is recorded, and the current
        // official version is never shown as accepted.
        assert!(
            !html.contains("data-record-kind=\"no_client_response\""),
            "{html}"
        );
        assert!(!html.contains("accepted official version 2"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn a_result_relay_needs_a_channel_and_a_day_from_the_officialization_day_in_the_servers_wording(
    ) {
        let officialized_at = 10 * DAY + 3_600_000_000;
        let fields = |channel: &str, day: &str| {
            Fields::from([
                (CHANNEL.to_owned(), channel.to_owned()),
                (RELAYED_ON.to_owned(), day.to_owned()),
            ])
        };
        let only = |field: &str, text: &str| Fields::from([(field.to_owned(), text.to_owned())]);
        assert_eq!(
            validate_result_relay(&fields("", "1970-01-12"), officialized_at),
            Err(only(CHANNEL, "Choose the channel."))
        );
        for bad in ["", "1970-1-12", "1970-01-32", "12/01/1970", "1970-01-1"] {
            assert_eq!(
                validate_result_relay(&fields("email", bad), officialized_at),
                Err(only(
                    RELAYED_ON,
                    "Enter the date the result was relayed as YYYY-MM-DD."
                )),
                "{bad}"
            );
        }
        // The day before the officialization day, whatever the hour.
        assert_eq!(
            validate_result_relay(&fields("email", "1970-01-10"), officialized_at),
            Err(only(
                RELAYED_ON,
                "The date the result was relayed cannot be earlier than the day this official version was officialized."
            ))
        );
        // The officialization day itself and later days pass; the server
        // bounds the future.
        assert_eq!(
            validate_result_relay(&fields("email", "1970-01-11"), officialized_at),
            Ok(RelayInput {
                channel: ClientChannelWire::Email,
                relayed_on_micros: 10 * DAY,
            })
        );
        assert_eq!(
            validate_result_relay(&fields("call", "1970-01-12"), officialized_at),
            Ok(RelayInput {
                channel: ClientChannelWire::Call,
                relayed_on_micros: 11 * DAY,
            })
        );
        // Both fields are reported at once.
        assert_eq!(
            validate_result_relay(&fields("", ""), officialized_at)
                .expect_err("refused")
                .len(),
            2
        );
    }

    #[test]
    fn an_unknown_result_relay_keeps_only_its_recovery_and_the_exact_request_through_a_new_official_version_and_a_reload(
    ) {
        let current = official(1, None);
        let mut dom = records_dom(reviewed(Some(current.clone()), vec![]));
        let probe = probe(&mut dom);
        let result = dom.in_runtime(|| *probe.result.peek()).expect("mounted");
        let preview = open_preview(&mut dom, probe, &current);
        let sent = dom.in_runtime(|| {
            let mut retry = result.retry;
            let sent = retry
                .write()
                .submit(1, |_| result_request(1, None))
                .expect("sent");
            result.sending();
            assert_eq!(result.settle(Err(offline())), None);
            sent
        });
        settle_dom(&mut dom);
        let check = |dom: &VirtualDom| {
            let html = dioxus_ssr::render(dom);
            let section = review_section(&html);
            assert_in_order(
                section,
                &[
                    "<p id=\"client-result-review-status\"",
                    &format!("<p id=\"client-result-relay-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                    &format!("<p id=\"client-result-relay-recovery-reason\">{}</p>", RESULT_RECOVERY.reason),
                    "<button id=\"client-result-relay-recovery\" type=\"button\"",
                    "aria-describedby=\"client-result-relay-recovery-reason\"",
                    "Record result relay again to confirm</button>",
                ],
            );
            for absent in [
                RESULT_OPENER_ID,
                "client-result-preview",
                "<form",
                RESULT_FORM,
            ] {
                assert!(!section.contains(absent), "{absent}: {section}");
            }
        };
        check(&dom);
        // A live read shows the relay committed after all, and then a new
        // official version.
        live_read(
            &dom,
            probe,
            reviewed(
                Some(current.clone()),
                vec![result_relay(
                    1,
                    1,
                    None,
                    ResultRelayCurrencyWire::Current,
                    12 * DAY,
                )],
            ),
        );
        settle_dom(&mut dom);
        check(&dom);
        live_read(
            &dom,
            probe,
            reviewed(
                Some(official(2, None)),
                vec![result_relay(
                    1,
                    1,
                    None,
                    ResultRelayCurrencyWire::Replaced {
                        current_official_version: 2,
                    },
                    12 * DAY,
                )],
            ),
        );
        settle_dom(&mut dom);
        check(&dom);
        assert!(dioxus_ssr::render(&dom).contains("<li id=\"client-result-relay-1\""));
        // And an explicit reload.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        check(&dom);
        dom.in_runtime(|| {
            assert_eq!(
                result.retry.read().request.as_ref(),
                Some(&sent),
                "the exact request"
            );
            assert_eq!(
                (sent.official_version, sent.agreement),
                (1, None),
                "what the preview captured"
            );
            assert_eq!(
                result.recover(),
                Some(sent.clone()),
                "the recovery sends the exact retained request"
            );
        });
        settle_dom(&mut dom);
        assert!(dioxus_ssr::render(&dom).contains("Confirming result relay…</button>"));
        // Confirmed as `ClientRelayRecords` settles it.
        dom.in_runtime(|| {
            let receipt = result.settle(Ok(result_receipt(1, 1))).expect("confirmed");
            close_preview(preview, false);
            result.report(true, result_relayed_text(&receipt));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let section = review_section(&html);
        assert_in_order(
            section,
            &[
                "Preview the result relay</button>",
                "<p id=\"client-result-relay-result\" role=\"status\" tabindex=\"-1\">Relay 1 of official version 1 recorded. No client response is recorded yet.</p>",
                "<li id=\"client-result-relay-1\"",
            ],
        );
        for absent in [
            "-recovery",
            "client-result-relay-error",
            "client-result-preview\"",
        ] {
            assert!(!section.contains(absent), "{absent}: {section}");
        }
        dom.in_runtime(|| assert_eq!(result.retry.read().request, None));
    }

    #[test]
    fn a_result_relay_conflict_says_to_preview_again_and_only_a_reload_after_it_starts_a_new_command(
    ) {
        let current = official(1, None);
        let mut dom = records_dom(reviewed(Some(current.clone()), vec![]));
        let probe = probe(&mut dom);
        let result = dom.in_runtime(|| *probe.result.peek()).expect("mounted");
        open_preview(&mut dom, probe, &current);
        let first = dom.in_runtime(|| {
            let mut retry = result.retry;
            let first = retry
                .write()
                .submit(1, |_| result_request(1, None))
                .expect("sent");
            result.sending();
            assert_eq!(
                result.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            // Without a reload the same input keeps its command id.
            let again = retry
                .write()
                .submit(1, |_| result_request(1, None))
                .expect("sent");
            assert_eq!(again, first);
            assert_eq!(
                result.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            first
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"client-result-relay-error\" role=\"alert\">{RESULT_CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(!html.contains("client-result-relay-recovery"), "{html}");
        assert!(!html.contains("role=\"status\""), "{html}");
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = result.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry
                .write()
                .submit(1, |_| result_request(1, None))
                .expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
        assert_eq!(RESULT_CONFLICT_TEXT, "Not recorded: the official content, the topic or the client relay changed. Reload the client relay and preview the current official version again.");
        // The other client relay commands keep their own conflict line.
        assert_eq!(
            <RecordClientQuestionRelayedWire as RelayCommand>::CONFLICT,
            CONFLICT_TEXT
        );
        assert_eq!(
            failure_text(
                &failure(&ServerFnError::new("not found")),
                RESULT_CONFLICT_TEXT
            )
            .as_deref(),
            Some("Topic unavailable")
        );
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    const DAY: i64 = 86_400_000_000;
    /// 1970-01-13 00:00 UTC.
    const RELAYED: i64 = 12 * DAY;

    fn topic() -> Uuid {
        Uuid::from_u128(7)
    }

    fn render<P: Clone + 'static>(component: fn(P) -> Element, props: P) -> String {
        let mut dom = VirtualDom::new_with_props(component, props);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn response(review: u64, outcome: ClientReviewOutcomeWire) -> ClientReviewWire {
        ClientReviewWire {
            review,
            outcome,
            conditions: (outcome == ClientReviewOutcomeWire::ConditionallyAccepted)
                .then(|| "After the audit.".into()),
            quote: "We accept it.".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: RELAYED,
            recorder: "consultant".into(),
            topic_version: 7,
            recorded_at_micros: RELAYED + 5_000_000,
            evidence: None,
            replaces: None,
            replaced_by: None,
            context_change: None,
        }
    }

    fn latest(
        review: u64,
        official_version: u64,
        outcome: ClientReviewOutcomeWire,
        currency: ResultRelayCurrencyWire,
    ) -> LatestClientReviewWire {
        LatestClientReviewWire {
            review,
            result_relay: 1,
            official_version,
            outcome,
            source_time_micros: RELAYED,
            currency,
        }
    }

    fn record(review: ClientReviewWire, currency: ResultRelayCurrencyWire) -> String {
        render(
            ReviewRecord,
            ReviewRecordProps {
                topic_id: topic(),
                official_version: 1,
                currency,
                review,
            },
        )
    }

    const OUTCOMES: [(ClientReviewOutcomeWire, &str, &str); 4] = [
        (
            ClientReviewOutcomeWire::Accepted,
            "accepted",
            "Client accepted official version 1",
        ),
        (
            ClientReviewOutcomeWire::ConditionallyAccepted,
            "conditionally_accepted",
            "Client accepted official version 1 with conditions",
        ),
        (
            ClientReviewOutcomeWire::NotAccepted,
            "not_accepted",
            "Client did not accept official version 1",
        ),
        (
            ClientReviewOutcomeWire::ChangeRequested,
            "change_requested",
            "Client requested changes to official version 1",
        ),
    ];

    #[test]
    fn each_outcome_renders_its_fixed_label_and_its_boundary_or_context_line() {
        for (outcome, value, label) in OUTCOMES {
            let html = record(response(1, outcome), ResultRelayCurrencyWire::Current);
            assert!(
                html.contains(&format!("data-review-outcome=\"{value}\"")),
                "{html}"
            );
            assert!(
                html.contains(&format!("<p id=\"client-review-1-outcome\">{label}</p>")),
                "{html}"
            );
            assert!(html.contains("<p id=\"client-review-1-kind\">Client review response 1 (the client&#39;s words, recorded by the team)</p>"), "{html}");
            assert!(html.contains("<p id=\"client-review-1-source\">Said by Ms. Han · Meeting · said on 1970-01-13 UTC</p>"), "{html}");
            assert!(
                html.contains("<p id=\"client-review-1-evidence\">No evidence material cited.</p>"),
                "{html}"
            );
            let acceptance = matches!(
                outcome,
                ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted
            );
            assert_eq!(
                html.contains("client-review-1-boundary"),
                acceptance,
                "{html}"
            );
            assert_eq!(
                html.contains(&format!(
                    "<p id=\"client-review-1-context\">{NOT_MARKED}</p>"
                )),
                !acceptance,
                "{html}"
            );
            assert_eq!(
                html.contains("Conditions the client stated: After the audit."),
                outcome == ClientReviewOutcomeWire::ConditionallyAccepted
            );
            for absent in ["<article", "role=\"status\"", "role=\"alert\"", "00000000-"] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
        }
    }

    #[test]
    fn replacements_evidence_bindings_and_marks_read_as_worded() {
        let mut later = response(2, ClientReviewOutcomeWire::ChangeRequested);
        later.replaces = Some(ClientReviewReplacesWire {
            review: 1,
            kind: ClientReviewReplacementKindWire::LaterResponse,
            reason: None,
        });
        later.replaced_by = Some(ClientReviewReplacedByWire {
            review: 3,
            kind: ClientReviewReplacementKindWire::Correction,
        });
        later.evidence = Some(ClientReviewEvidenceWire {
            title: "Client mail".into(),
            version: 1,
            current_version: 2,
            available: true,
        });
        later.context_change = Some(ClientContextChangeWire {
            topic_version: 9,
            targets: vec![ClientContextTargetWire {
                kind: ClientContextTargetKindWire::Decision,
                version: 1,
                text: "Ship the pilot".into(),
            }],
        });
        let html = record(
            later.clone(),
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
        );
        for present in [
            "<p id=\"client-review-2-replaces\">The client&#39;s later response; it replaces response 1.</p>",
            "<p id=\"client-review-2-replaced\">Corrected in response 3 by the member who recorded it.</p>",
            "<p id=\"client-review-2-evidence\">Evidence: “Client mail” v1 — the material is now v2.</p>",
            "<p id=\"client-review-2-binding\">Past official version v1; current is v2. This response does not review the current official version.</p>",
            "<p id=\"client-review-2-context\">Changed the existing context at Topic v9. Marked as changed:</p>",
            "id=\"client-review-2-targets\"",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v9\"",
            "data-review-current=\"false\"",
        ] {
            assert!(html.contains(present), "{present}: {html}");
        }
        later.replaces = Some(ClientReviewReplacesWire {
            review: 1,
            kind: ClientReviewReplacementKindWire::Correction,
            reason: Some("Misheard.".into()),
        });
        later.replaced_by = Some(ClientReviewReplacedByWire {
            review: 3,
            kind: ClientReviewReplacementKindWire::LaterResponse,
        });
        later.evidence.as_mut().unwrap().available = false;
        let html = record(
            later,
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 9,
            },
        );
        for present in [
            "Corrects the record of response 1. Reason: Misheard.",
            "Replaced by response 3: the client responded again.",
            "— the material has since been withdrawn or become unavailable.",
            "About official version 1, under reconsideration since Topic v9 (reconsideration 1).",
        ] {
            assert!(html.contains(present), "{present}: {html}");
        }
        let html = record(
            response(1, ClientReviewOutcomeWire::Accepted),
            ResultRelayCurrencyWire::Current,
        );
        assert!(
            html.contains("About official version 1, still the current official content."),
            "{html}"
        );
        assert!(html.contains("data-review-current=\"true\""), "{html}");
    }

    #[test]
    fn the_client_review_line_keeps_entry_7_without_a_response_and_never_merges_agreement() {
        let relay = OfficialClientRelayWire {
            result_relay: 1,
            official_version: 1,
            relayed_on_micros: RELAYED,
            agreement: None,
            currency: ResultRelayCurrencyWire::Current,
        };
        // Without a response: the entry 7 line, unchanged.
        let (value, line) = client_review_line(1, Some(&relay));
        assert_eq!(
            client_review_status(1, Some(&relay), None),
            (value, None, line)
        );
        // A response of the current version, in every outcome and currency.
        let words = [
            "the client accepted official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
            "the client accepted official version 1 with conditions (response 1 to relay 1, said on 1970-01-13 UTC). The conditions are in the client relay (S-11).",
            "the client did not accept official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
            "the client requested changes to official version 1 (response 1 to relay 1, said on 1970-01-13 UTC).",
        ];
        for ((outcome, value, _), said) in OUTCOMES.into_iter().zip(words) {
            let current = latest(1, 1, outcome, ResultRelayCurrencyWire::Current);
            assert_eq!(
                client_review_status(1, Some(&relay), Some(&current)),
                (
                    value,
                    None,
                    format!("Client review: {said} {RESULT_BOUNDARY}")
                )
            );
            let since = latest(
                1,
                1,
                outcome,
                ResultRelayCurrencyWire::ReconsideredSince {
                    reconsideration: 1,
                    since_topic_version: 9,
                },
            );
            assert_eq!(
                client_review_status(1, Some(&relay), Some(&since)).2,
                format!("Client review: {said} Official version 1 has been under reconsideration since Topic v9 (reconsideration 1). {RESULT_BOUNDARY}")
            );
        }
        // A response of a past version: the entry 7 line of the current
        // version, then the past sentence; never an acceptance of version 2.
        let replaced = OfficialClientRelayWire {
            currency: ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
            ..relay
        };
        let (entry7_value, entry7) = client_review_line(2, Some(&replaced));
        let pasts = [
            "Client accepted past official version 1",
            "Client accepted past official version 1 with conditions",
            "Client did not accept past official version 1",
            "Client requested changes to past official version 1",
        ];
        for ((outcome, value, _), past) in OUTCOMES.into_iter().zip(pasts) {
            let review = latest(
                1,
                1,
                outcome,
                ResultRelayCurrencyWire::Replaced {
                    current_official_version: 2,
                },
            );
            let (attr, past_attr, line) = client_review_status(2, Some(&replaced), Some(&review));
            assert_eq!((attr, past_attr), (entry7_value, Some(value)));
            assert_eq!(
                line,
                format!("{entry7} {past} (response 1, said on 1970-01-13 UTC) — the current official version 2 has not been reviewed by the client.")
            );
            assert!(!line.contains("accepted official version 2"), "{line}");
            assert_eq!(line.matches(RESULT_BOUNDARY).count(), 1, "{line}");
        }
    }

    fn fields(entries: &[(&str, &str)]) -> Fields {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn client_validation_uses_the_server_wording_and_sends_nothing_invalid() {
        let targets = ClientContextCandidatesWire {
            claims: Vec::new(),
            invariants: Vec::new(),
            decision: Some(ClientDecisionCandidateWire {
                wording_version: 1,
                text: "Ship the pilot".into(),
            }),
        };
        let citable = vec![ClientReviewEvidenceCandidateWire {
            material_id: Uuid::from_u128(30),
            version: 2,
            title: "Client mail".into(),
        }];
        let context = |current| ReviewContext {
            current,
            relayed_on_micros: RELAYED,
            targets: &targets,
            candidates: &citable,
        };
        let valid = [
            (OUTCOME, "accepted"),
            (QUOTE, "We accept it."),
            (SPEAKER, "Ms. Han"),
            (CHANNEL, "meeting"),
            (SAID_ON, "1970-01-13"),
        ];
        let base = fields(&valid);
        let input = validate_review(&base, &context(None)).expect("valid");
        assert_eq!(
            (
                input.outcome,
                input.evidence,
                input.replaces,
                input.changes.len()
            ),
            (ClientReviewOutcomeWire::Accepted, None, None, 0)
        );
        let with = |extra: &[(&str, &str)]| {
            let mut entries = base.clone();
            for (key, value) in extra {
                entries.insert((*key).to_owned(), (*value).to_owned());
            }
            entries
        };
        let error_of = |entries: Fields, current: Option<u64>, field: &str| {
            validate_review(&entries, &context(current))
                .expect_err("refused")
                .get(field)
                .cloned()
        };
        assert_eq!(
            error_of(with(&[(OUTCOME, "")]), None, OUTCOME).as_deref(),
            Some("Choose the client's response.")
        );
        assert_eq!(
            error_of(
                with(&[(OUTCOME, "conditionally_accepted")]),
                None,
                CONDITIONS_FIELD
            )
            .as_deref(),
            Some("Enter the conditions the client stated.")
        );
        assert_eq!(
            error_of(with(&[(CONDITIONS_FIELD, "x")]), None, CONDITIONS_FIELD).as_deref(),
            Some(CONDITIONS_ONLY)
        );
        assert_eq!(
            error_of(with(&[(SAID_ON, "1970-01-12")]), None, SAID_ON).as_deref(),
            Some(SAID_BEFORE_RELAY)
        );
        assert_eq!(
            error_of(with(&[(SAID_ON, "13 Jan")]), None, SAID_ON).as_deref(),
            Some(REVIEW_DATE_FORMAT)
        );
        let relates = relates_name(1);
        assert_eq!(relates, "How this response relates to response 1");
        assert_eq!(
            error_of(base.clone(), Some(1), &relates).as_deref(),
            Some("Choose how this response relates to response 1.")
        );
        assert_eq!(
            error_of(
                with(&[(relates.as_str(), "correction")]),
                Some(1),
                REVIEW_REASON
            )
            .as_deref(),
            Some("Enter why the record is corrected.")
        );
        // A choice made while response 1 was current is not sent once
        // response 2 is: the viewer chooses again.
        assert_eq!(
            error_of(
                with(&[(relates.as_str(), "later_response")]),
                Some(2),
                &relates_name(2)
            )
            .as_deref(),
            Some("Choose how this response relates to response 2.")
        );
        let corrected = validate_review(
            &with(&[
                (relates.as_str(), "correction"),
                (REVIEW_REASON, " Misheard. "),
            ]),
            &context(Some(1)),
        )
        .expect("a correction");
        assert_eq!(
            corrected.replaces,
            Some(ClientReviewReplacesRequestWire::Correction {
                review: 1,
                reason: "Misheard.".into(),
            })
        );
        assert_eq!(
            error_of(
                with(&[(EVIDENCE, "00000000-0000-0000-0000-000000000031:1")]),
                None,
                EVIDENCE
            )
            .as_deref(),
            Some(NO_SUCH_EVIDENCE)
        );
        // Nine marks of a change request: the server's limit and wording.
        let many = ClientContextCandidatesWire {
            claims: (1..=9)
                .map(|n| ClientClaimCandidateWire {
                    claim_id: Uuid::from_u128(100 + n),
                    version: 1,
                    text: format!("Claim {n}"),
                    state: "Uncertainty".into(),
                })
                .collect(),
            invariants: Vec::new(),
            decision: None,
        };
        let mut nine = with(&[(OUTCOME, "change_requested")]);
        for candidate in candidates(&many) {
            nine.insert(candidate.key, "marked".into());
        }
        let refused = validate_review(
            &nine,
            &ReviewContext {
                current: None,
                relayed_on_micros: RELAYED,
                targets: &many,
                candidates: &[],
            },
        )
        .expect_err("nine marks");
        assert_eq!(
            refused.get(CHANGES).map(String::as_str),
            Some(TOO_MANY_MARKS)
        );
        let decision_key = candidates(&targets)
            .into_iter()
            .next()
            .expect("the decision candidate")
            .key;
        assert_eq!(
            error_of(with(&[(decision_key.as_str(), "marked")]), None, CHANGES).as_deref(),
            Some(MARKS_NOT_ALLOWED)
        );
        let evidence = evidence_value(&citable[0]);
        let marked = validate_review(
            &with(&[
                (OUTCOME, "change_requested"),
                (decision_key.as_str(), "marked"),
                (EVIDENCE, evidence.as_str()),
            ]),
            &context(None),
        )
        .expect("a marked change request");
        assert_eq!(
            marked.changes,
            [ClientContextMarkWire::Decision { wording_version: 1 }]
        );
        assert_eq!(
            marked.evidence,
            Some(MaterialCitationWire {
                material_id: Uuid::from_u128(30),
                version: 2,
            })
        );
        let later = validate_review(
            &with(&[(relates.as_str(), "later_response")]),
            &context(Some(1)),
        )
        .expect("the client's later response");
        assert_eq!(
            later.replaces,
            Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 })
        );
    }

    #[test]
    fn the_form_has_no_default_outcome_and_offers_replacement_and_evidence_choices() {
        #[component]
        fn FormHarness(
            relayed: ResultRelayWire,
            candidates: Vec<ClientReviewEvidenceCandidateWire>,
        ) -> Element {
            let controller = use_controller::<RecordClientReviewWire>(0);
            rsx! {
                ReviewForm { topic_id: topic(), relayed, targets: ClientContextCandidatesWire::default(), candidates, controller, onreview: move |_| {} }
            }
        }
        let relayed = ResultRelayWire {
            result_relay: 1,
            official_version: 1,
            wording_version: 1,
            official_topic_version: 6,
            agreement: None,
            currency: ResultRelayCurrencyWire::Current,
            wording: "Ship the pilot".into(),
            conditions: None,
            uncertainty: None,
            channel: ClientChannelWire::Email,
            relayed_on_micros: RELAYED,
            relayer: "consultant".into(),
            topic_version: 7,
            recorded_at_micros: RELAYED,
            reviews: vec![],
        };
        let html = render(
            FormHarness,
            FormHarnessProps {
                relayed: relayed.clone(),
                candidates: vec![],
            },
        );
        let marks = "<fieldset id=\"client-result-relay-1-review-changes\" class=\"mt-3 rounded border border-rule p-3\" aria-describedby=\"client-result-relay-1-review-changes-help\">";
        let legend = "<legend>What the client&#39;s response changes (optional)</legend>";
        let marks_help = format!(
            "<p id=\"client-result-relay-1-review-changes-help\">{REVIEW_CHANGES_HELP}</p>"
        );
        for present in [
            "<summary>Record the client&#39;s response to relay 1</summary>",
            "Client&#39;s response<select",
            "Choose explicitly</option>",
            "id=\"client-result-relay-1-review-help\"",
            "A response recorded here binds only to official version 1 as relayed in relay 1.",
            NO_EVIDENCE_CANDIDATES,
            marks,
            legend,
            marks_help.as_str(),
            "Record client response</button>",
        ] {
            assert!(html.contains(present), "{present}: {html}");
        }
        assert_eq!(
            REVIEW_CHANGES_HELP,
            "Only for a response that does not accept or requests changes. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review (S-09) lists the change, and the official decision goes under reconsideration. Leave everything unmarked if the response changes nothing yet."
        );
        // The response's marks are not worded as the statements' marks.
        assert!(
            !html.contains("Leave everything unmarked if the answer changes nothing."),
            "{html}"
        );
        assert!(!html.contains("words change (optional)"), "{html}");
        assert!(!html.contains("How this response relates"), "{html}");
        assert!(!html.contains("Why the record is corrected"), "{html}");
        let mut answered = relayed;
        answered.reviews = vec![response(1, ClientReviewOutcomeWire::Accepted)];
        answered.currency = ResultRelayCurrencyWire::Replaced {
            current_official_version: 2,
        };
        let html = render(
            FormHarness,
            FormHarnessProps {
                relayed: answered,
                candidates: vec![ClientReviewEvidenceCandidateWire {
                    material_id: Uuid::from_u128(30),
                    version: 2,
                    title: "Client mail".into(),
                }],
            },
        );
        for present in [
            "How this response relates to response 1<select",
            "Correct the record of response 1</option>",
            "The client responded again</option>",
            "Why the record is corrected",
            "Official version 1 is a past version; current is v2.",
            marks,
            legend,
        ] {
            assert!(html.contains(present), "{present}: {html}");
        }
        // The optional evidence starts at no evidence, not at an explicit
        // choice, and offers the material every member can see.
        let evidence = html
            .split_once("Evidence material (optional)<select")
            .and_then(|(_, rest)| rest.split_once("</select>"))
            .map(|(select, _)| select)
            .unwrap_or_else(|| panic!("the evidence choice: {html}"));
        assert!(
            evidence.contains("<option value=\"\">No evidence material</option>"),
            "{evidence}"
        );
        assert!(evidence.contains("“Client mail” v2</option>"), "{evidence}");
        assert!(!evidence.contains("Choose explicitly"), "{evidence}");
        let relates = html
            .split_once("How this response relates to response 1<select")
            .and_then(|(_, rest)| rest.split_once("</select>"))
            .map(|(select, _)| select)
            .unwrap_or_else(|| panic!("the replacement choice: {html}"));
        assert!(
            relates.contains("<option value=\"\">Choose explicitly</option>"),
            "{relates}"
        );
        // A candidate's material id is the only identifier the form carries.
        for absent in ["<article", "role=\"status\"", "role=\"alert\""] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    // ── The response command's ownership, as in `ResultRelayItem` ─────────

    #[derive(Clone, Copy)]
    struct ReviewProbe {
        reload: Signal<u64>,
        /// A live re-read of the harness relay.
        live: Signal<Option<ResultRelayWire>>,
        review: Signal<Option<Controller<RecordClientReviewWire>>>,
        form: Signal<Option<dioxus::dioxus_core::ElementId>>,
        sent: Signal<Option<RecordClientReviewWire>>,
    }

    fn decision_targets() -> ClientContextCandidatesWire {
        ClientContextCandidatesWire {
            claims: Vec::new(),
            invariants: Vec::new(),
            decision: Some(ClientDecisionCandidateWire {
                wording_version: 1,
                text: "Ship the pilot".into(),
            }),
        }
    }

    /// One result relay whose response controller outlives its form and
    /// its live re-reads, as in `ResultRelayItem`.
    #[component]
    fn RelayHarness(relayed: ResultRelayWire) -> Element {
        let mut probe = use_context::<ReviewProbe>();
        let reload_generation = (probe.reload)();
        let review = use_controller::<RecordClientReviewWire>(reload_generation);
        use_effect(move || probe.review.set(Some(review)));
        let relayed = (probe.live)().unwrap_or(relayed);
        rsx! {
            ol { ResultRelayRecord { topic_id: topic(), relayed, targets: decision_targets(), candidates: Vec::new(), review, hide_forms: false,
                onreview: move |request| probe.sent.set(Some(request)), onrecover: move |_| {}
            } }
        }
    }

    fn settle_dom(dom: &mut VirtualDom) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    fn relay_dom(relayed: ResultRelayWire) -> (VirtualDom, ReviewProbe) {
        let mut dom = VirtualDom::new_with_props(RelayHarness, RelayHarnessProps { relayed });
        let probe = dom.in_scope(ScopeId::ROOT, || ReviewProbe {
            reload: Signal::new(0),
            live: Signal::new(None),
            review: Signal::new(None),
            form: Signal::new(None),
            sent: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let mutations = dom.rebuild_to_vec();
        let form = mutations
            .edits
            .into_iter()
            .find_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::NewEventListener { name, id }
                    if name == "submit" =>
                {
                    Some(id)
                }
                _ => None,
            })
            .expect("the mounted review form");
        dom.in_runtime(|| {
            let mut slot = probe.form;
            slot.set(Some(form));
        });
        settle_dom(&mut dom);
        (dom, probe)
    }

    fn relayed(reviews: Vec<ClientReviewWire>) -> ResultRelayWire {
        ResultRelayWire {
            result_relay: 1,
            official_version: 1,
            wording_version: 1,
            official_topic_version: 6,
            agreement: None,
            currency: ResultRelayCurrencyWire::Current,
            wording: "Ship the pilot".into(),
            conditions: None,
            uncertainty: None,
            channel: ClientChannelWire::Email,
            relayed_on_micros: RELAYED,
            relayer: "consultant".into(),
            topic_version: 7,
            recorded_at_micros: RELAYED,
            reviews,
        }
    }

    /// The client's later response to response 1, marking the decision and
    /// citing evidence: every part a retry must keep.
    fn change_request(quote: &str) -> RecordClientReviewWire {
        RecordClientReviewWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            result_relay: 1,
            outcome: ClientReviewOutcomeWire::ChangeRequested,
            conditions: None,
            quote: quote.into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: RELAYED,
            evidence: Some(MaterialCitationWire {
                material_id: Uuid::from_u128(30),
                version: 2,
            }),
            replaces: Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
            changes: vec![ClientContextMarkWire::Decision { wording_version: 1 }],
        }
    }

    fn offline() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    /// Dispatches the actual form's registered DOM listener, rather than
    /// bypassing the form by calling Retry::submit or its pin helper.
    fn review_form_event(dom: &VirtualDom, probe: ReviewProbe, name: &str) {
        use dioxus::html::{PlatformEventData, SerializedFormData, SerializedHtmlEventConverter};
        use std::rc::Rc;
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let id = dom
            .in_runtime(|| *probe.form.peek())
            .expect("the review form");
        let data =
            PlatformEventData::new(Box::new(SerializedFormData::new(String::new(), Vec::new())));
        dom.runtime()
            .handle_event(name, Event::new(Rc::new(data), true).into_any(), id);
    }

    #[test]
    fn the_form_pins_its_first_edit_including_no_response_through_live_reads_and_reload() {
        for original in [0, 1] {
            let reviews = if original == 0 {
                Vec::new()
            } else {
                vec![response(original, ClientReviewOutcomeWire::Accepted)]
            };
            let (mut dom, probe) = relay_dom(relayed(reviews.clone()));
            let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
            dom.in_runtime(|| {
                let mut draft = review.fields;
                draft.set(fields(&[
                    (OUTCOME, "accepted"),
                    (QUOTE, "We accept the original scope."),
                    (SPEAKER, "Ms. Han"),
                    (CHANNEL, "meeting"),
                    (SAID_ON, "1970-01-13"),
                ]));
                if original != 0 {
                    draft
                        .write()
                        .insert(relates_name(original), "later_response".into());
                }
            });
            review_form_event(&dom, probe, "input");
            settle_dom(&mut dom);
            dom.in_runtime(|| {
                assert_eq!(
                    review.retry.read().draft,
                    Some(original),
                    "the first edit pins even none"
                );
                assert_eq!(review.retry.read().request, None, "not submitted yet");
                let mut live_reviews = reviews;
                live_reviews.push(response(original + 1, ClientReviewOutcomeWire::NotAccepted));
                let mut live = probe.live;
                live.set(Some(relayed(live_reviews)));
                let mut reload = probe.reload;
                reload += 1;
            });
            settle_dom(&mut dom);
            let html = dioxus_ssr::render(&dom);
            assert!(
                html.contains(&format!("<li id=\"client-review-{}\"", original + 1)),
                "{html}"
            );
            assert!(
                !html.contains(&format!("{}<select", relates_name(original + 1))),
                "{html}"
            );
            if original != 0 {
                assert!(
                    html.contains(&format!("{}<select", relates_name(original))),
                    "{html}"
                );
            }
            // A later change event and submission use the edited draft, not
            // the response that just arrived on the live read.
            review_form_event(&dom, probe, "change");
            review_form_event(&dom, probe, "submit");
            let sent = dom
                .in_runtime(|| probe.sent.read().clone())
                .expect("submitted by the form");
            let expected = (original != 0)
                .then_some(ClientReviewReplacesRequestWire::LaterResponse { review: original });
            assert_eq!(sent.replaces, expected);
            dom.in_runtime(|| {
                assert_eq!(review.retry.read().draft, Some(original));
                assert_eq!(
                    review.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                    None
                );
            });
            settle_dom(&mut dom);
            assert!(dioxus_ssr::render(&dom).contains(REVIEW_CONFLICT_TEXT));
            dom.in_runtime(|| {
                assert_eq!(
                    review.retry.read().draft,
                    Some(original),
                    "Conflict alone keeps it"
                );
                let mut reload = probe.reload;
                reload += 1;
            });
            settle_dom(&mut dom);
            assert!(dioxus_ssr::render(&dom)
                .contains(&format!("{}<select", relates_name(original + 1))));
            dom.in_runtime(|| {
                assert_eq!(
                    review.retry.read().draft,
                    None,
                    "only Conflict plus Reload clears it"
                );
                let mut draft = review.fields;
                draft
                    .write()
                    .insert(relates_name(original + 1), "later_response".into());
            });
            review_form_event(&dom, probe, "change");
            review_form_event(&dom, probe, "submit");
            let fresh = dom
                .in_runtime(|| probe.sent.read().clone())
                .expect("fresh form request");
            assert_ne!(fresh.command_id, sent.command_id);
            assert_eq!(
                fresh.replaces,
                Some(ClientReviewReplacesRequestWire::LaterResponse {
                    review: original + 1
                })
            );
            let bytes = serde_json::to_string(&fresh).expect("request bytes");
            dom.in_runtime(|| {
                assert_eq!(review.settle(Err(offline())), None);
                let mut live = probe.live;
                live.set(Some(relayed(vec![response(
                    original + 2,
                    ClientReviewOutcomeWire::Accepted,
                )])));
                let mut reload = probe.reload;
                reload += 1;
            });
            settle_dom(&mut dom);
            dom.in_runtime(|| {
                let retried = review.recover().expect("unknown form request retained");
                assert_eq!(serde_json::to_string(&retried).expect("retry bytes"), bytes);
            });
        }
    }

    #[test]
    fn an_unknown_response_survives_a_live_update_and_a_reload_and_resends_the_exact_request() {
        let (mut dom, probe) = relay_dom(relayed(vec![response(
            1,
            ClientReviewOutcomeWire::Accepted,
        )]));
        let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = review.retry;
            let sent = retry
                .write()
                .submit(1, |_| change_request("Change the scope."));
            review.sending();
            assert_eq!(review.settle(Err(offline())), None);
            // The lost request was committed: a live re-read shows its
            // response, now the relay's current one, then the viewer
            // reloads.
            let mut later = response(2, ClientReviewOutcomeWire::ChangeRequested);
            later.replaces = Some(ClientReviewReplacesWire {
                review: 1,
                kind: ClientReviewReplacementKindWire::LaterResponse,
                reason: None,
            });
            let mut earlier = response(1, ClientReviewOutcomeWire::Accepted);
            earlier.replaced_by = Some(ClientReviewReplacedByWire {
                review: 2,
                kind: ClientReviewReplacementKindWire::LaterResponse,
            });
            let mut live = probe.live;
            live.set(Some(relayed(vec![earlier, later])));
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        let sent = sent.expect("sent");
        assert_eq!(
            (sent.replaces.clone(), sent.changes.clone()),
            (
                Some(ClientReviewReplacesRequestWire::LaterResponse { review: 1 }),
                vec![ClientContextMarkWire::Decision { wording_version: 1 }]
            )
        );
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<li id=\"client-result-relay-1\" data-record-kind=\"result_relayed\"",
                "<ol id=\"client-result-relay-1-reviews\"",
                "<li id=\"client-review-1\"",
                "<li id=\"client-review-2\"",
                "</ol>",
                &format!("<p id=\"client-result-relay-1-review-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!(
                    "<p id=\"client-result-relay-1-review-recovery-reason\">{}</p>",
                    REVIEW_RECOVERY.reason
                ),
                "<button id=\"client-result-relay-1-review-recovery\" type=\"button\"",
                "aria-describedby=\"client-result-relay-1-review-recovery-reason\"",
                "Record client response again to confirm</button>",
                "</li></ol>",
            ],
        );
        // No response form meanwhile: not its fields, its marks or its
        // replacement choice of the live current response.
        for absent in [
            "<summary>Record the client",
            "<form",
            "client-result-relay-1-review-help",
            "client-result-relay-1-review-changes",
            "How this response relates",
        ] {
            assert!(
                !html.contains(absent),
                "the form is hidden meanwhile: {absent}: {html}"
            );
        }
        dom.in_runtime(|| {
            assert_eq!(
                review.retry.read().request.as_ref(),
                Some(&sent),
                "a live update and a reload keep the exact request"
            );
            assert_eq!(
                review.recover(),
                Some(sent.clone()),
                "the exact retained request"
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("Confirming client response…</button>"),
            "{html}"
        );
        assert!(!html.contains("<form"), "{html}");
        dom.in_runtime(|| {
            let confirmed = review
                .settle(Ok(ClientReviewResultWire {
                    review: 2,
                    result_relay: 1,
                    official_version: 1,
                    context_topic_version: Some(9),
                    cursor: "c".into(),
                }))
                .expect("confirmed");
            review.report(true, review_result_text(&confirmed, 1));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(
            !html.contains("client-result-relay-1-review-error"),
            "{html}"
        );
        assert!(html.contains("<p id=\"client-result-relay-1-review-result\" role=\"status\" tabindex=\"-1\">Client response recorded for relay 1 as response 2. It changed the existing context at Topic v9.</p></li>"), "{html}");
        // The form is offered again, against the live current response.
        assert!(
            html.contains("<summary>Record the client&#39;s response to relay 1</summary>"),
            "{html}"
        );
        assert!(
            html.contains("How this response relates to response 2<select"),
            "{html}"
        );
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_a_new_response_command() {
        let (mut dom, probe) = relay_dom(relayed(vec![response(
            1,
            ClientReviewOutcomeWire::Accepted,
        )]));
        let review = dom.in_runtime(|| *probe.review.peek()).expect("mounted");
        let first = dom.in_runtime(|| {
            let mut retry = review.retry;
            let first = retry
                .write()
                .submit(1, |_| change_request("Change the scope."))
                .expect("sent");
            assert_eq!(review.settle(Err(offline())), None);
            // While the outcome is unknown no other request can be sent.
            assert_eq!(retry.write().submit(1, |_| change_request("Other.")), None);
            let mut reload = probe.reload;
            reload += 1;
            first
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            assert_eq!(review.retry.read().request, Some(first.clone()));
            assert_eq!(review.recover(), Some(first.clone()));
            assert_eq!(
                review.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!("<p id=\"client-result-relay-1-review-error\" role=\"alert\">{REVIEW_CONFLICT_TEXT}</p>")),
            "{html}"
        );
        assert!(!html.contains("-recovery"), "{html}");
        dom.in_runtime(|| {
            let mut retry = review.retry;
            // Without a reload the same input keeps its command id.
            let again = retry
                .write()
                .submit(1, |_| change_request("Change the scope."))
                .expect("sent");
            assert_eq!(again.command_id, first.command_id);
            assert_eq!(
                review.settle(Err(ServerFnError::new(crate::command::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = review.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry
                .write()
                .submit(1, |_| change_request("Change the scope."))
                .expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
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
}

#[cfg(test)]
mod summary_tests {
    use super::*;

    fn data() -> ClientRelaySummaryWire {
        ClientRelaySummaryWire {
            schema_version: 1,
            topic_version: 4,
            read_at_micros: 0,
            questions: 0,
            unconfirmed_questions: 0,
            no_response_questions: 0,
            statements: 0,
            official: None,
        }
    }

    #[derive(Clone, Routable, PartialEq)]
    enum SummaryTestRoute {
        #[route("/")]
        SummaryRoot {},
    }

    #[component]
    fn SummaryRoot() -> Element {
        let props = use_context::<ClientRelaySummaryDisplayProps>();
        ClientRelaySummaryDisplay(props)
    }

    fn render_state(value: Option<ClientRelaySummaryWire>, failed: bool, denied: bool) -> String {
        let mut dom = VirtualDom::new(|| rsx! { Router::<SummaryTestRoute> {} });
        let props = dom.in_scope(ScopeId::ROOT, || ClientRelaySummaryDisplayProps {
            topic_id: Uuid::from_u128(7).to_string(),
            snapshot: value.map(|value| (value, "cursor".into())),
            failed,
            denied,
            onretry: EventHandler::default(),
        });
        dom.provide_root_context(props);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn render(value: Option<ClientRelaySummaryWire>, failed: bool) -> String {
        render_state(value, failed, false)
    }

    #[test]
    fn summary_empty_counts_loading_error_and_retained_values_are_distinct() {
        let empty = render(Some(data()), false);
        assert!(empty.contains("No client questions or client statements are recorded yet."));
        assert!(empty.contains("data-reflected-cursor=\"cursor\""));
        assert!(!empty.contains("client-relay-summary-review"));
        let counts = ClientRelaySummaryWire {
            questions: 2,
            unconfirmed_questions: 2,
            no_response_questions: 1,
            statements: 3,
            ..data()
        };
        let loaded = render(Some(counts.clone()), false);
        assert!(loaded.contains("Client questions: 2 kept · 2 unconfirmed by client · 1 with no response recorded (not an answer, agreement or acceptance). Client statements recorded: 3."));
        assert_eq!(render(Some(counts), true), loaded);
        let loading = render(None, false);
        assert!(loading.contains("id=\"client-relay-summary-loading\""));
        assert!(loading.contains("Loading client relay summary…"));
        let failed = render(None, true);
        assert!(failed.contains("id=\"client-relay-summary-error\" role=\"alert\""));
        assert!(failed.contains("Retry client relay summary"));
        for html in [empty, loaded, loading, failed] {
            assert!(html.contains("id=\"client-relay-summary\""));
            assert!(html.contains("data-component=\"client-relay-summary\""));
            assert!(html.contains("aria-label=\"Client relay summary\""));
            assert!(html.contains("id=\"client-relay-link\""));
            assert!(
                html.contains("href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay\"")
            );
            assert!(html.contains(">Client relay (S-11)</a>"));
            assert!(!html.contains("<article"));
            assert!(!html.contains("role=\"status\""));
        }
    }

    #[test]
    fn summary_review_reuses_current_and_past_official_view_sentences() {
        for review in [
            None,
            Some(ideapot_wire::LatestClientReviewWire {
                review: 1,
                result_relay: 1,
                official_version: 1,
                outcome: ClientReviewOutcomeWire::Accepted,
                source_time_micros: 0,
                currency: ResultRelayCurrencyWire::Current,
            }),
            Some(ideapot_wire::LatestClientReviewWire {
                review: 2,
                result_relay: 1,
                official_version: 1,
                outcome: ClientReviewOutcomeWire::ChangeRequested,
                source_time_micros: 0,
                currency: ResultRelayCurrencyWire::Replaced {
                    current_official_version: 2,
                },
            }),
        ] {
            let version = if review.as_ref().is_some_and(|review| {
                matches!(review.currency, ResultRelayCurrencyWire::Replaced { .. })
            }) {
                2
            } else {
                1
            };
            let (status, past, line) = client_review_status(version, None, review.as_ref());
            let html = render(
                Some(ClientRelaySummaryWire {
                    official: Some(ClientRelaySummaryOfficialWire {
                        official_version: version,
                        latest_client_relay: None,
                        latest_client_review: review,
                    }),
                    ..data()
                }),
                false,
            );
            assert!(html.contains("id=\"client-relay-summary-review\""));
            assert!(html.contains(&format!("data-client-review=\"{status}\"")));
            assert!(html.contains(&line.replace('\'', "&#x27;")), "{html}");
            if let Some(past) = past {
                assert!(html.contains(&format!("data-past-client-review=\"{past}\"")));
            }
            assert!(!html.contains("id=\"official-client-review\""));
        }
    }

    #[test]
    fn only_relay_and_agreement_refresh_the_summary() {
        assert_eq!(
            CLIENT_RELAY_SUMMARY_KINDS,
            &[ChangeKind::ClientRelay, ChangeKind::Agreement]
        );
    }

    #[test]
    fn denied_summary_renders_nothing_even_with_a_previous_value() {
        let html = render_state(Some(data()), true, true);
        assert!(!html.contains("<section"), "{html}");
        assert!(!html.contains("client-relay-link"), "{html}");
    }
}
