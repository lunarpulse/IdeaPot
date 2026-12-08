//! The client relay screen (S-11) in the topic frame
//! (`/topics/:topic_id/client-relay`, the "other" area client relay). It
//! shows the frame's client relay read: the summary first (the counts, the
//! questions waiting for the client, how the client's words and the team's
//! interpretations stand apart, the client review line and the boundary),
//! then the questions, the opinions and the result review. A team question,
//! a client answer, a client opinion, a team interpretation and a question
//! without a recorded answer carry distinct fixed labels; a team
//! interpretation is listed under the statement it cites, apart from the
//! client's words. A question's relay and no-response records and a
//! statement's earlier wordings are on demand (a closed detail-disclosure).
//!
//! Every record is named by its number (stable in the topic) and nothing of
//! an identifier is drawn beyond the claim anchors of the interpretations'
//! links. The sentences of the records are the catalog's; the client relay
//! summary line of the overview and the client review line of the official
//! view and the impact review's client statement block take theirs from
//! here too.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::{OfficialAgreementStateWire, OfficialClientRelayWire};
use ideapot_wire::client_relay::*;

use crate::client_relay::{currency_attr, outcome_attr, standing_attr, status_attr};
use crate::client_relay_forms::{
    OpinionDisclosure, PoseDisclosure, PreviewState, QuestionForms, RelayLandings, ResultRelayForm,
    RetainedRelayForms, ReviewForm, StatementForms,
};
use crate::context_header::TopicContext;
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::i18n::{use_text, Msg, Text};
use crate::topic_frame::{use_hydrated, ClientRelaySnapshot, TopicFrameState};
use crate::topic_links::{record_href, InAppLink};
use crate::workbench::{utc, utc_date};

// ── The sentences ──────────────────────────────────────────────────────────

/// The fixed label of a client statement by its kind, here and in the
/// impact review's client statement block.
pub(crate) fn statement_label(kind: ClientStatementKindWire) -> Msg {
    match kind {
        ClientStatementKindWire::Answer => Msg::ClientAnswerLabel,
        ClientStatementKindWire::Opinion => Msg::ClientOpinionLabel,
    }
}

/// How the client said it.
pub(crate) fn channel_text(channel: &ClientChannelWire) -> Msg {
    match channel {
        ClientChannelWire::Meeting => Msg::ChannelMeeting,
        ClientChannelWire::Call => Msg::ChannelCall,
        ClientChannelWire::Email => Msg::ChannelEmail,
        ClientChannelWire::Message => Msg::ChannelMessage,
        ClientChannelWire::Other => Msg::ChannelOther,
    }
}

/// The stage line of a question no client answer is recorded for, from its
/// relay records alone; an answered question has none.
pub(crate) fn stage_text(status: &ClientQuestionStatusWire) -> Option<Msg> {
    match status {
        ClientQuestionStatusWire::NoAnswerRecorded => Some(Msg::StageKept),
        ClientQuestionStatusWire::Relayed => Some(Msg::StageRelayed),
        ClientQuestionStatusWire::NoResponseRecorded => Some(Msg::StageNoResponse),
        ClientQuestionStatusWire::AnswerRecorded => None,
    }
}

/// A marked record at the version it was marked at; the same line here and
/// in the impact review's client statement block.
pub(crate) fn target_text(target: &ClientContextTargetWire) -> Msg {
    let (version, text) = (target.version, target.text.clone());
    match target.kind {
        ClientContextTargetKindWire::Claim => Msg::TargetClaimLine { text, version },
        ClientContextTargetKindWire::Invariant => Msg::TargetInvariantLine { text, version },
        ClientContextTargetKindWire::Decision => Msg::TargetDecisionLine { text, version },
    }
}

/// The fixed label of a response's outcome about official version `n`, here
/// and in the impact review.
pub(crate) fn outcome_label(outcome: ClientReviewOutcomeWire, n: u64) -> Msg {
    let official_version = n;
    match outcome {
        ClientReviewOutcomeWire::Accepted => Msg::OutcomeAccepted { official_version },
        ClientReviewOutcomeWire::ConditionallyAccepted => {
            Msg::OutcomeConditionallyAccepted { official_version }
        }
        ClientReviewOutcomeWire::NotAccepted => Msg::OutcomeNotAccepted { official_version },
        ClientReviewOutcomeWire::ChangeRequested => {
            Msg::OutcomeChangeRequested { official_version }
        }
    }
}

/// The client review line of the current official version `official_version`
/// from its latest result relay, with its `data-client-review` value. Every
/// line says that no client response is recorded and that team agreement is
/// not the client's acceptance.
pub(crate) fn client_review_line(
    official_version: u64,
    latest: Option<&OfficialClientRelayWire>,
    t: &crate::i18n::Text,
) -> (&'static str, Msg) {
    let Some(relay) = latest else {
        return (
            "not_relayed",
            Msg::ReviewLineNotRelayed { official_version },
        );
    };
    let (date, relay_number) = (utc_date(relay.relayed_on_micros, t), relay.result_relay);
    match relay.currency {
        ResultRelayCurrencyWire::Replaced { .. } => (
            "not_relayed",
            Msg::ReviewLineLastRelayOf {
                official_version,
                previous: relay.official_version,
                date,
                relay: relay_number,
            },
        ),
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration, ..
        } => (
            "relayed_before_reconsideration",
            Msg::ReviewLineBeforeReconsideration {
                official_version,
                date,
                relay: relay_number,
                reconsideration,
            },
        ),
        ResultRelayCurrencyWire::Current => match relay.agreement {
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration, ..
            }) => (
                "relayed",
                Msg::ReviewLineUnderReconsideration {
                    official_version,
                    date,
                    relay: relay_number,
                    reconsideration,
                },
            ),
            None | Some(OfficialAgreementStateWire::NotCurrent { .. }) => (
                "relayed",
                Msg::ReviewLineRelayed {
                    official_version,
                    date,
                    relay: relay_number,
                },
            ),
        },
    }
}

/// The client review line of the current official version `official_version`
/// (the summary's `#relay-summary-review`, the result review's status line,
/// the overview's line, the official view's `#official-client-review`) with
/// its `data-client-review` and `data-past-client-review` values. Without a
/// recorded response it is [`client_review_line`] unchanged. A response to
/// the current version says what the client said about it; a response to a
/// past version keeps the current version's relay line and adds that the
/// current version has not been reviewed by the client. Agreement,
/// officialization, relays and silence never make a response.
pub(crate) fn client_review_status(
    t: Text,
    official_version: u64,
    latest: Option<&OfficialClientRelayWire>,
    review: Option<&LatestClientReviewWire>,
) -> (&'static str, Option<&'static str>, Msg) {
    let Some(review) = review else {
        let (value, line) = client_review_line(official_version, latest, &t);
        return (value, None, line);
    };
    let date = utc_date(review.source_time_micros, &t);
    if review.official_version == official_version {
        let reconsidered = match review.currency {
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration,
                since_topic_version,
            } => Some((reconsideration, since_topic_version)),
            ResultRelayCurrencyWire::Current | ResultRelayCurrencyWire::Replaced { .. } => None,
        };
        let (number, relay) = (review.review, review.result_relay);
        let said = match review.outcome {
            ClientReviewOutcomeWire::Accepted => Msg::ReviewSaidAccepted {
                official_version,
                review: number,
                relay,
                date,
                reconsidered,
            },
            ClientReviewOutcomeWire::ConditionallyAccepted => {
                Msg::ReviewSaidConditionallyAccepted {
                    official_version,
                    review: number,
                    relay,
                    date,
                    reconsidered,
                }
            }
            ClientReviewOutcomeWire::NotAccepted => Msg::ReviewSaidNotAccepted {
                official_version,
                review: number,
                relay,
                date,
                reconsidered,
            },
            ClientReviewOutcomeWire::ChangeRequested => Msg::ReviewSaidChangeRequested {
                official_version,
                review: number,
                relay,
                date,
                reconsidered,
            },
        };
        return (outcome_attr(review.outcome), None, said);
    }
    let version = review.official_version;
    let past = match review.outcome {
        ClientReviewOutcomeWire::Accepted => Msg::PastOutcomeAccepted { version },
        ClientReviewOutcomeWire::ConditionallyAccepted => {
            Msg::PastOutcomeConditionallyAccepted { version }
        }
        ClientReviewOutcomeWire::NotAccepted => Msg::PastOutcomeNotAccepted { version },
        ClientReviewOutcomeWire::ChangeRequested => Msg::PastOutcomeChangeRequested { version },
    };
    let (value, line) = client_review_line(official_version, latest, &t);
    (
        value,
        Some(outcome_attr(review.outcome)),
        Msg::ReviewLinePast {
            line: t.get(line).into_owned(),
            past: t.get(past).into_owned(),
            review: review.review,
            date,
            official_version,
        },
    )
}

/// A listed result relay as the latest one the review line reads.
pub(crate) fn latest_relay(relayed: &ResultRelayWire) -> OfficialClientRelayWire {
    OfficialClientRelayWire {
        result_relay: relayed.result_relay,
        official_version: relayed.official_version,
        relayed_on_micros: relayed.relayed_on_micros,
        agreement: relayed.agreement,
        currency: relayed.currency,
    }
}

/// Where the previewed official version `n` stands, which the member tells
/// the client.
pub(crate) fn preview_standing_text(n: u64, agreement: Option<OfficialAgreementStateWire>) -> Msg {
    let official_version = n;
    match agreement {
        None => Msg::PreviewCurrent,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => Msg::PreviewUnderReconsideration {
            official_version,
            reconsideration,
            since: since_topic_version,
        },
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => Msg::PreviewNotCurrent {
            official_version,
            agreed: agreed_topic_version,
        },
    }
}

/// Where the relayed official version stood when the relay was recorded.
pub(crate) fn relayed_standing_text(agreement: Option<OfficialAgreementStateWire>) -> Msg {
    match agreement {
        None => Msg::RelayedAsCurrent,
        Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration,
            since_topic_version,
        }) => Msg::RelayedUnderReconsideration {
            reconsideration,
            since: since_topic_version,
        },
        Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version,
        }) => Msg::RelayedNotCurrent {
            agreed: agreed_topic_version,
        },
    }
}

/// Whether what the client heard of official version `n` is still the
/// official content.
pub(crate) fn currency_text(n: u64, currency: ResultRelayCurrencyWire) -> Msg {
    let official_version = n;
    match currency {
        ResultRelayCurrencyWire::Current => Msg::CurrencyCurrent { official_version },
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => Msg::CurrencyReconsidered {
            official_version,
            reconsideration,
            since: since_topic_version,
        },
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => Msg::CurrencyReplaced {
            official_version,
            current: current_official_version,
        },
    }
}

// ── The summary ────────────────────────────────────────────────────────────

/// What the summary says of one client relay read: the counts of the
/// overview's line, the questions waiting for the client (every question
/// without a recorded answer, in the read's order, at its stage), and how
/// the client's words and the team's interpretations stand apart (every
/// statement, a superseded one too; an interpretation counts per statement
/// it cites). The counts sentence is the overview's sentence and counts as
/// the summary read does (`ClientRelaySummaryWire::statements`): only the
/// current statements, a superseded one not.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RelaySummaryModel {
    pub(crate) questions: u64,
    pub(crate) unconfirmed: u64,
    pub(crate) no_response: u64,
    pub(crate) statements: u64,
    pub(crate) current_statements: u64,
    pub(crate) waiting: Vec<(u64, Msg)>,
    pub(crate) interpretations: u64,
    pub(crate) uninterpreted: u64,
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

pub(crate) fn relay_summary_of(data: &ClientRelayWire) -> RelaySummaryModel {
    let waiting: Vec<(u64, Msg)> = data
        .questions
        .iter()
        .filter(|question| question.answers.is_empty())
        .filter_map(|question| stage_text(&question.status).map(|stage| (question.question, stage)))
        .collect();
    let said = || {
        data.questions
            .iter()
            .flat_map(|question| {
                question
                    .answers
                    .iter()
                    .map(|said| (said.superseded_by, said.interpretations.len()))
            })
            .chain(
                data.opinions
                    .iter()
                    .map(|said| (said.superseded_by, said.interpretations.len())),
            )
    };
    let interpretations: Vec<usize> = said().map(|(_, cited)| cited).collect();
    RelaySummaryModel {
        questions: count(data.questions.len()),
        unconfirmed: count(
            data.questions
                .iter()
                .filter(|question| question.answers.is_empty())
                .count(),
        ),
        no_response: count(
            data.questions
                .iter()
                .filter(|question| question.status == ClientQuestionStatusWire::NoResponseRecorded)
                .count(),
        ),
        statements: count(interpretations.len()),
        current_statements: count(
            said()
                .filter(|(superseded_by, _)| superseded_by.is_none())
                .count(),
        ),
        waiting,
        interpretations: count(interpretations.iter().sum()),
        uninterpreted: count(interpretations.iter().filter(|cited| **cited == 0).count()),
    }
}

/// The counts sentence of the summary and the overview's line.
fn counts_text(questions: u64, unconfirmed: u64, no_response: u64, statements: u64) -> Msg {
    if questions == 0 && statements == 0 {
        Msg::RelayCountsNone
    } else {
        Msg::RelayCounts {
            questions,
            unconfirmed,
            no_response,
            statements,
        }
    }
}

/// The summary that leads the screen.
#[component]
pub(crate) fn RelaySummary(data: Rc<ClientRelayWire>) -> Element {
    let t = use_text();
    let model = relay_summary_of(&data);
    let review = data.official.as_ref().map(|official| {
        client_review_status(
            t,
            official.official_version,
            data.result_relays.first().map(latest_relay).as_ref(),
            data.latest_client_review.as_ref(),
        )
    });
    rsx! {
        section { id: "relay-summary", class: "client-relay__summary", "aria-labelledby": "relay-summary-heading",
            h3 { id: "relay-summary-heading", class: "type-label", "{t.get(Msg::RelaySummaryHeading)}" }
            p { id: "relay-summary-counts",
                {t.get(counts_text(model.questions, model.unconfirmed, model.no_response, model.current_statements)).into_owned()}
            }
            h3 { id: "relay-waiting-heading", class: "type-label", "{t.get(Msg::WaitingHeading)}" }
            if model.waiting.is_empty() {
                p { id: "relay-waiting-none", "{t.get(Msg::NothingWaiting)}" }
            } else {
                ul { id: "relay-waiting", class: "client-relay__waiting", "aria-labelledby": "relay-waiting-heading",
                    for (question, stage) in model.waiting.iter() {
                        li { key: "{question}",
                            a { class: "link-control", href: "#client-question-{question}",
                                onclick: {
                                    let target = format!("#client-question-{question}");
                                    move |event: MouseEvent| crate::topic_links::focus_on_page(&event, &target)
                                },
                                {t.get(Msg::WaitingLine { question: *question, stage: t.get(stage.clone()).into_owned() }).into_owned()}
                            }
                        }
                    }
                }
            }
            p { id: "relay-summary-sources",
                {t.get(Msg::RelaySources { statements: model.statements, interpretations: model.interpretations, uninterpreted: model.uninterpreted }).into_owned()}
            }
            match review {
                Some((value, past, line)) => rsx! {
                    p { id: "relay-summary-review", "data-client-review": value, "data-past-client-review": past, {t.get(line).into_owned()} }
                },
                None => rsx! {
                    p { id: "relay-summary-review", {t.get(Msg::NoOfficialToRelay).into_owned()} }
                },
            }
            p { id: "client-relay-boundary", "{t.get(Msg::ClientRelayBoundary)}" }
        }
    }
}

/// The overview's line of the client relay: the counts and, once there is
/// official content, the client review line, from the frame's summary read
/// (`None` before it answered). `children` is the way into the area.
#[component]
pub(crate) fn AreaStatusRelayLine(
    summary: Option<Rc<ClientRelaySummaryWire>>,
    failed: bool,
    children: Element,
) -> Element {
    let t = use_text();
    rsx! {
        li { id: "client-relay-summary", "data-component": "client-relay-summary",
            match summary.as_deref() {
                Some(data) => rsx! {
                    span { id: "client-relay-summary-counts",
                        {t.get(counts_text(data.questions, data.unconfirmed_questions, data.no_response_questions, data.statements)).into_owned()}
                    }
                    if let Some(official) = data.official.as_ref() {
                        {
                            let (value, past, line) = client_review_status(
                                t,
                                official.official_version,
                                official.latest_client_relay.as_ref(),
                                official.latest_client_review.as_ref(),
                            );
                            rsx! {
                                " "
                                span { id: "client-relay-summary-review", "data-client-review": value, "data-past-client-review": past, {t.get(line).into_owned()} }
                            }
                        }
                    }
                },
                None if failed => rsx! {
                    span { id: "client-relay-summary-failed", role: "alert", "{t.get(Msg::RelayStatusFailed)}" }
                },
                None => rsx! {
                    span { id: "client-relay-summary-loading", "{t.get(Msg::RelayStatusLoading)}" }
                },
            }
            {children}
        }
    }
}

// ── The screen ─────────────────────────────────────────────────────────────

/// The client relay screen of the frame's topic. Its mount starts the
/// frame's client relay read the first time (`client_relay_active`), which
/// then lives with the frame.
#[component]
pub(crate) fn ClientRelayArea(topic_id: String) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = state.client_relay_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
    });
    // A document load or a router move to an address with a fragment (a
    // statement link of the impact review, a claim, an attention item).
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let snapshot = state.client_relay.snapshot();
    let failed = state.client_relay.failed();
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    let read = snapshot.as_ref().map(|snapshot| snapshot.data.clone());
    let reload = snapshot.as_ref().map(|snapshot| snapshot.reload);
    rsx! {
        section {
            id: "client-relay",
            class: "client-relay",
            "data-area": "client-relay",
            "data-component": "client-relay",
            "aria-labelledby": "client-relay-heading",
            "data-hydrated": "{hydrated}",
            h2 { id: "client-relay-heading", class: "type-heading", "{t.get(Msg::ClientRelayHeading)}" }
            p { id: "client-relay-scope", class: "type-body", "{t.get(Msg::ClientRelayScope)}" }
            if let Some(snapshot) = snapshot {
                ClientRelayBody { topic_id: topic, snapshot }
            } else if failed {
                div { class: "stack-tight",
                    FeedbackMessage {
                        id: "client-relay-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::ClientRelayLoadFailed).into_owned(),
                    }
                    ActionControl {
                        id: "client-relay-read-again-first",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut read_again = context.read_again;
                            read_again += 1;
                        },
                    }
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::ClientRelayLoading)}" }
            }
            RelayLandings { data: read.clone() }
            RetainedRelayForms { topic_id: topic, data: read, reload }
        }
    }
}

/// The screen of one applied client relay read: its cursor and topic
/// version on its one root, the summary, then the records. The screen waits
/// for the landings of the forms drawn inside its records itself
/// ([`RelayLandings`], beside the body: it outlives a screen without a
/// read), and draws the forms whose request is retained but whose record
/// is not shown apart ([`RetainedRelayForms`]).
#[component]
fn ClientRelayBody(topic_id: Uuid, snapshot: Rc<ClientRelaySnapshot>) -> Element {
    let data = snapshot.data.clone();
    let version = data.topic_version;
    let names_a_wording = data.context_targets.decision.is_some()
        || data.official.is_some()
        || !data.result_relays.is_empty();
    let t = use_text();
    rsx! {
        div {
            class: "client-relay__body",
            "data-reflected-cursor": "{snapshot.cursor}",
            "data-topic-version": "{version}",
            RelaySummary { data: data.clone() }
            // <12.29> One wording gloss for the screen: its decision marks, its
            // result preview and its recorded result relays name a wording version.
            if names_a_wording {
                p { class: "type-meta", "data-gloss": "wording", "{t.get(Msg::WordingVersionGloss)}" }
            }
            RelayRecords { topic_id, data, reload_generation: snapshot.reload }
        }
    }
}

/// The records under the summary: the primary actions (a question for the
/// client, a client opinion), the questions with their answers and forms,
/// the opinions with theirs, and the result review.
#[component]
pub(crate) fn RelayRecords(
    topic_id: Uuid,
    data: Rc<ClientRelayWire>,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    rsx! {
        div { id: "client-relay-actions", class: "stack",
            PoseDisclosure { topic_id, data: Some(data.clone()), reload_generation }
            OpinionDisclosure { topic_id, data: Some(data.clone()), reload_generation }
        }
        p { id: "client-relay-context-boundary", "{t.get(Msg::ClientRelayContextBoundary)}" }
        section { id: "client-questions", class: "section stack", "aria-labelledby": "client-questions-heading",
            h3 { id: "client-questions-heading", class: "type-heading", "{t.get(Msg::QuestionsHeading)}" }
            p { id: "client-questions-unconfirmed-help", "{t.get(Msg::UnconfirmedHelp)}" }
            if data.questions.is_empty() {
                div { id: "client-questions-none",
                    EmptyState { text: t.get(Msg::NoQuestions).into_owned() }
                }
            } else {
                ol { id: "client-questions-list", class: "item-list",
                    for question in data.questions.iter() {
                        QuestionRecord {
                            key: "{question.question}",
                            question: question.clone(),
                            answers: rsx! {
                                for said in question.answers.iter() {
                                    StatementRecord {
                                        key: "{said.statement}",
                                        topic_id,
                                        said: Statement::answer(said),
                                        forms: rsx! { StatementForms { topic_id, data: data.clone(), said: Statement::answer(said), reload_generation } },
                                    }
                                }
                            },
                            forms: rsx! { QuestionForms { topic_id, data: data.clone(), question: question.clone(), reload_generation } },
                        }
                    }
                }
            }
        }
        section { id: "client-opinions", class: "section stack", "aria-labelledby": "client-opinions-heading",
            h3 { id: "client-opinions-heading", class: "type-heading", "{t.get(Msg::OpinionsHeading)}" }
            if data.opinions.is_empty() {
                div { id: "client-opinions-none",
                    EmptyState { text: t.get(Msg::NoOpinions).into_owned() }
                }
            } else {
                ol { id: "client-opinions-list", class: "item-list",
                    for said in data.opinions.iter() {
                        StatementRecord {
                            key: "{said.statement}",
                            topic_id,
                            said: Statement::opinion(said),
                            forms: rsx! { StatementForms { topic_id, data: data.clone(), said: Statement::opinion(said), reload_generation } },
                        }
                    }
                }
            }
        }
        ResultReview { topic_id, data, reload_generation }
    }
}

// ── The questions ──────────────────────────────────────────────────────────

/// One question: the team's question, who wrote it, its relay and
/// no-response records on demand, whether it is unconfirmed by client and at
/// which stage, the client's answers (`answers`), then its commands
/// (`forms`).
#[component]
pub(crate) fn QuestionRecord(
    question: ClientQuestionWire,
    answers: Element,
    forms: Element,
) -> Element {
    let t = use_text();
    let n = question.question;
    let id = format!("client-question-{n}");
    let history = question.relays.len() + question.no_responses.len();
    rsx! {
        li { id: "{id}", "data-question-status": status_attr(&question.status), class: "relay-record", tabindex: "-1",
            p { id: "{id}-kind", class: "relay-record__kind", "data-record-kind": "team_question", "{t.get(Msg::TeamQuestionLabel)}" }
            h4 { class: "type-label", {t.get(Msg::QuestionNumber { question: n }).into_owned()} }
            p { id: "{id}-text", class: "pre-wrap", "{question.text}" }
            p { id: "{id}-by",
                {t.get(Msg::WrittenByLine { author: question.author.clone(), topic_version: question.topic_version, at: utc(question.posed_at_micros, &t) }).into_owned()}
            }
            if history > 0 {
                DetailDisclosure {
                    id: "{id}-history",
                    summary: t.get(Msg::RelayHistory { count: count(history) }).into_owned(),
                    if !question.relays.is_empty() {
                        ul { id: "{id}-relays", class: "item-list",
                            for relayed in question.relays.iter() {
                                QuestionRelayItem { key: "{relayed.relay}", relayed: relayed.clone() }
                            }
                        }
                    }
                    if !question.no_responses.is_empty() {
                        ul { id: "{id}-no-responses", class: "item-list",
                            for recorded in question.no_responses.iter() {
                                NoResponseItem { key: "{recorded.no_response}", recorded: recorded.clone() }
                            }
                        }
                    }
                }
            }
            if question.answers.is_empty() {
                p { id: "{id}-status", "data-record-kind": "no_answer_recorded", "{t.get(Msg::NoAnswerLabel)}" }
                if let Some(stage) = stage_text(&question.status) {
                    p { id: "{id}-unconfirmed", "data-record-kind": "client_unconfirmed", "{t.get(Msg::UnconfirmedLabel)}" }
                    p { id: "{id}-stage", {t.get(stage).into_owned()} }
                }
            } else {
                ul { id: "{id}-answers", class: "item-list", {answers} }
            }
            {forms}
        }
    }
}

/// One relay of a question to the client, as a member recorded it.
#[component]
fn QuestionRelayItem(relayed: ClientQuestionRelayWire) -> Element {
    let t = use_text();
    let r = relayed.relay;
    let item = format!("client-question-relay-{r}");
    rsx! {
        li { id: "{item}", "data-record-kind": "question_relayed", class: "relay-record", tabindex: "-1",
            p { id: "{item}-kind", class: "relay-record__kind", "{t.get(Msg::RelayedKind)}" }
            p { id: "{item}-source",
                {t.get(Msg::RelaySourceLine { relay: r, relayer: relayed.relayer.clone(), channel: t.get(channel_text(&relayed.channel)).into_owned(), date: utc_date(relayed.relayed_on_micros, &t) }).into_owned()}
            }
            p { id: "{item}-recorded",
                {t.get(Msg::RecordedAtLine { topic_version: relayed.topic_version, at: utc(relayed.recorded_at_micros, &t) }).into_owned()}
            }
        }
    }
}

/// One recorded no response, with why and for which relay; it stays listed
/// after a later relay or a later client answer.
#[component]
fn NoResponseItem(recorded: ClientNoResponseWire) -> Element {
    let t = use_text();
    let item = format!("client-question-no-response-{}", recorded.no_response);
    rsx! {
        li { id: "{item}", "data-record-kind": "no_response_recorded", class: "relay-record", tabindex: "-1",
            p { id: "{item}-kind", class: "relay-record__kind", "{t.get(Msg::NoResponseKind)}" }
            p { id: "{item}-reason", class: "pre-wrap", "{recorded.reason}" }
            p { id: "{item}-source",
                {t.get(Msg::NoResponseSourceLine { date: utc_date(recorded.checked_on_micros, &t), relay: recorded.relay, recorder: recorded.recorder.clone(), topic_version: recorded.topic_version, at: utc(recorded.recorded_at_micros, &t) }).into_owned()}
            }
        }
    }
}

// ── The statements ─────────────────────────────────────────────────────────

/// One client statement as the screen shows it, the same for an answer and
/// an opinion: its current wording, how it came to be current and what the
/// team made of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Statement {
    pub(crate) kind: ClientStatementKindWire,
    pub(crate) statement: u64,
    /// The current wording version.
    pub(crate) version: u64,
    pub(crate) quote: String,
    pub(crate) speaker: String,
    pub(crate) channel: ClientChannelWire,
    pub(crate) source_time_micros: i64,
    pub(crate) recorder: String,
    pub(crate) topic_version: u64,
    pub(crate) recorded_at_micros: i64,
    pub(crate) context_change: Option<ClientContextChangeWire>,
    pub(crate) interpretations: Vec<ClientInterpretationWire>,
    pub(crate) corrections: Vec<ClientCorrectionWire>,
    pub(crate) superseded_by: Option<u64>,
    pub(crate) supersedes: Option<ClientSupersedesWire>,
}

impl Statement {
    pub(crate) fn answer(said: &ClientAnswerWire) -> Self {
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

    pub(crate) fn opinion(said: &ClientOpinionWire) -> Self {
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
    pub(crate) fn wording(&self) -> ClientWordingWire {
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

/// Where the client's words came from: who said it, how and when.
fn said_by(t: Text, speaker: &str, channel: &ClientChannelWire, source_time_micros: i64) -> String {
    t.get(Msg::ClientSaidBy {
        speaker: speaker.to_owned(),
        channel: t.get(channel_text(channel)).into_owned(),
        date: utc_date(source_time_micros, &t),
    })
    .into_owned()
}

/// The statement's lines: its kind label, how it stands to the statements
/// before and after it, the client's current words and where they came
/// from, that it was corrected (its earlier wordings on demand), the marks,
/// the team's interpretations, then its commands (`forms`).
#[component]
pub(crate) fn StatementRecord(topic_id: Uuid, said: Statement, forms: Element) -> Element {
    let t = use_text();
    let s = said.statement;
    let id = format!("client-statement-{s}");
    let change = said.context_change.as_ref();
    let impact = crate::impact::impact_href(topic_id);
    rsx! {
        li { id: "{id}", "data-record-kind": kind_attr(said.kind), "data-context-change": context_attr(change), "data-statement-version": "{said.version}", "data-statement-state": state_attr(said.superseded_by), class: "relay-record", tabindex: "-1",
            p { id: "{id}-kind", class: "relay-record__kind", {t.get(statement_label(said.kind)).into_owned()} }
            if let Some(n) = said.superseded_by {
                p { id: "{id}-superseded", "data-record-kind": "superseded_client_statement", {t.get(Msg::SupersededLine { statement: n }).into_owned()} }
                a { id: "{id}-superseded-link", class: "link-control", href: "#client-statement-{n}", {t.get(Msg::GoToStatement { statement: n }).into_owned()} }
            }
            if let Some(earlier) = said.supersedes {
                p { id: "{id}-supersedes", {t.get(Msg::SupersedesLine { statement: earlier.statement }).into_owned()} }
                a { id: "{id}-supersedes-link", class: "link-control", href: "#client-statement-{earlier.statement}", {t.get(Msg::GoToStatement { statement: earlier.statement }).into_owned()} }
                if let Some(topic_version) = earlier.context_topic_version {
                    p { id: "{id}-supersedes-context", {t.get(Msg::SupersedesContext { topic_version }).into_owned()} }
                    InAppLink { id: format!("{id}-supersedes-impact"), class: "link-control".to_owned(), href: "{impact}#impact-change-v{topic_version}", "{t.get(Msg::ReviewImpact)}" }
                }
            }
            blockquote { id: "{id}-quote", class: "relay-record__quote", "{said.quote}" }
            p { id: "{id}-source", "{said_by(t, &said.speaker, &said.channel, said.source_time_micros)}" }
            p { id: "{id}-recorder",
                {t.get(Msg::ClientRecordedBy { recorder: said.recorder.clone(), topic_version: said.topic_version, at: utc(said.recorded_at_micros, &t) }).into_owned()}
            }
            if !said.corrections.is_empty() {
                p { id: "{id}-corrected", "data-record-kind": "corrected_client_statement", {t.get(Msg::CorrectedRecordLine { version: said.version }).into_owned()} }
                DetailDisclosure {
                    id: "{id}-earlier",
                    summary: t.get(Msg::EarlierWordings { count: count(said.corrections.len()) }).into_owned(),
                    h5 { id: "{id}-corrections-heading", class: "type-label", "{t.get(Msg::CorrectionsHeading)}" }
                    ol { id: "{id}-corrections", class: "item-list",
                        for correction in said.corrections.iter() {
                            Correction { key: "{correction.version}", topic_id, statement: s, correction: correction.clone() }
                        }
                    }
                }
            }
            match change {
                None => rsx! { p { id: "{id}-context", "{t.get(Msg::NotMarkedLine)}" } },
                Some(change) => rsx! {
                    p { id: "{id}-context", {t.get(Msg::ContextChangedLine { topic_version: change.topic_version }).into_owned()} }
                    ul { id: "{id}-targets",
                        for (index, target) in change.targets.iter().enumerate() { li { key: "{index}", {t.get(target_text(target)).into_owned()} } }
                    }
                    InAppLink { id: format!("{id}-impact"), class: "link-control".to_owned(), href: "{impact}#impact-change-v{change.topic_version}", "{t.get(Msg::ReviewImpact)}" }
                },
            }
            Interpretations { topic_id, statement: s, version: said.version, interpretations: said.interpretations.clone() }
            {forms}
        }
    }
}

/// One correction of a statement: the wording it replaced, why and by whom.
#[component]
fn Correction(topic_id: Uuid, statement: u64, correction: ClientCorrectionWire) -> Element {
    let t = use_text();
    let item = format!(
        "client-statement-{statement}-correction-{}",
        correction.version
    );
    let previous = &correction.previous;
    let impact = crate::impact::impact_href(topic_id);
    rsx! {
        li { id: "{item}", class: "relay-record",
            p { id: "{item}-by",
                {t.get(Msg::WordingReplacedLine { version: correction.version, previous: previous.version, by: correction.corrected_by.clone(), at: utc(correction.corrected_at_micros, &t) }).into_owned()}
            }
            p { id: "{item}-reason", class: "pre-wrap", {t.get(Msg::ChangeReasonLine { reason: correction.reason.clone() }).into_owned()} }
            p { {t.get(Msg::ClientEarlierWording { version: previous.version }).into_owned()} }
            blockquote { id: "{item}-previous-quote", class: "relay-record__quote", "{previous.quote}" }
            p { id: "{item}-previous-source", "{said_by(t, &previous.speaker, &previous.channel, previous.source_time_micros)}" }
            if let Some(topic_version) = correction.context_topic_version {
                p { id: "{item}-context", {t.get(Msg::CorrectionContextLine { topic_version }).into_owned()} }
                InAppLink { id: format!("{item}-impact"), class: "link-control".to_owned(), href: "{impact}#impact-change-v{topic_version}", "{t.get(Msg::ReviewImpact)}" }
            }
        }
    }
}

/// The claims that currently cite one statement, in the order they were
/// recorded, each with its fixed label, its text, its state, author and
/// version, whether it cites an earlier wording, and its record in the
/// evidence area (a move through the router that turns the exploration view
/// on: the official view does not draw the claims).
#[component]
fn Interpretations(
    topic_id: Uuid,
    statement: u64,
    // The statement's current wording version.
    version: u64,
    interpretations: Vec<ClientInterpretationWire>,
) -> Element {
    let t = use_text();
    let id = format!("client-statement-{statement}");
    rsx! {
        h4 { id: "{id}-interpretations-heading", class: "type-label", "{t.get(Msg::InterpretationsHeading)}" }
        if interpretations.is_empty() {
            p { id: "{id}-interpretations-none", "data-record-kind": "no_team_interpretation", "{t.get(Msg::NoInterpretation)}" }
        } else {
            ul { id: "{id}-interpretations", class: "item-list",
                for (index, interpretation) in interpretations.iter().enumerate() {
                    {
                        let item = format!("{id}-interpretation-{}", index + 1);
                        rsx! {
                            li { key: "{interpretation.claim_id}", id: "{item}", class: "relay-record relay-record__interpretation", "data-record-kind": "team_interpretation",
                                p { id: "{item}-label", class: "relay-record__kind", "{t.get(Msg::TeamInterpretationLabel)}" }
                                p { id: "{item}-text", class: "pre-wrap", "{interpretation.text}" }
                                p { id: "{item}-by",
                                    {t.get(Msg::InterpretationByLine { state: interpretation.state.clone(), author: interpretation.author.clone(), version: interpretation.version }).into_owned()}
                                }
                                if let Some(cited) = interpretation.cited_version {
                                    p { id: "{item}-stale", {t.get(Msg::InterpretationStaleLine { cited, version }).into_owned()} }
                                }
                                InAppLink {
                                    id: format!("{item}-claim"),
                                    class: "link-control".to_owned(),
                                    href: record_href(topic_id, crate::form::record_anchor("claim", &interpretation.claim_id)),
                                    exploration: true,
                                    "{t.get(Msg::OpenClaim)}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// ── The result review ──────────────────────────────────────────────────────

/// The result review: the client review line of the current official
/// version (or that there is none to relay yet), the preview of the result
/// relay (its form opens it), and the recorded result relays, newest first,
/// each with its client response form.
#[component]
pub(crate) fn ResultReview(
    topic_id: Uuid,
    data: Rc<ClientRelayWire>,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let latest = data.result_relays.first().map(latest_relay);
    let review = data.official.as_ref().map(|official| {
        client_review_status(
            t,
            official.official_version,
            latest.as_ref(),
            data.latest_client_review.as_ref(),
        )
    });
    rsx! {
        section { id: "client-result-review", class: "section stack", "aria-labelledby": "client-result-review-heading",
            h3 { id: "client-result-review-heading", class: "type-heading", "{t.get(Msg::ResultReviewHeading)}" }
            p { id: "client-result-review-help", "{t.get(Msg::ResultReviewHelp)}" }
            match review {
                Some((value, past, line)) => rsx! {
                    p { id: "client-result-review-status", "data-client-review": value, "data-past-client-review": past, {t.get(line).into_owned()} }
                },
                None => rsx! {
                    p { id: "client-result-review-none", "{t.get(Msg::NoOfficialToRelay)}" }
                },
            }
            ResultRelayForm { topic_id, data: Some(data.clone()), reload_generation }
            if data.result_relays.is_empty() {
                p { id: "client-result-relays-none", "{t.get(Msg::NoResultRelays)}" }
            } else {
                ol { id: "client-result-relays", class: "item-list",
                    for relayed in data.result_relays.iter() {
                        ResultRelayRecord {
                            key: "{relayed.result_relay}",
                            topic_id,
                            relayed: relayed.clone(),
                            forms: rsx! { ReviewForm { topic_id, data: Some(data.clone()), result_relay: relayed.result_relay, relayed: Some(relayed.clone()), reload_generation } },
                        }
                    }
                }
            }
        }
    }
}

/// The id of the preview's boundary sentence, which also describes the
/// result relay form.
pub(crate) const PREVIEW_BOUNDARY: &str = "client-result-preview-boundary";

/// The id of the preview region: opening the preview focuses it.
pub(crate) const RESULT_PREVIEW: &str = "client-result-preview";

/// The preview of the result relay (`section#client-result-preview`):
/// exactly the official content relayed and where its version stands, the
/// fixed boundary sentence, what is not relayed, then the relay form
/// (`children`); or, once a read changed the official version or its
/// standing, only why it is no longer valid and a way to close it (with
/// the form while its request is unconfirmed). Escape anywhere in it closes
/// it (`onclose`), valid or not; the invalid one takes the focus when it
/// replaces the valid one under it.
#[component]
pub(crate) fn ResultPreviewBody(
    official: Option<ClientRelayOfficialWire>,
    state: PreviewState,
    onclose: EventHandler<()>,
    children: Element,
) -> Element {
    let t = use_text();
    let label = t.get(Msg::ResultPreviewLabel).into_owned();
    let escape = move |event: KeyboardEvent| {
        if event.key() == Key::Escape {
            onclose.call(());
        }
    };
    let (PreviewState::Open(key), Some(official)) = (state, official) else {
        return rsx! {
            section { id: RESULT_PREVIEW, class: "stack focus-target", "aria-label": "{label}", tabindex: "-1",
                onmounted: move |event| {
                    if crate::workbench::focus_was_lost() {
                        spawn(async move {
                            let _ = event.set_focus(true).await;
                        });
                    }
                },
                onkeydown: escape,
                p { id: "client-result-preview-invalid", "{t.get(Msg::ResultPreviewInvalid)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "client-result-preview-close",
                        label: t.get(Msg::ClosePreview).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| onclose.call(()),
                    }
                }
                {children}
            }
        };
    };
    let n = key.official_version;
    let none = t.get(Msg::NoneStated).into_owned();
    rsx! {
        section { id: RESULT_PREVIEW, class: "stack focus-target", "aria-label": "{label}", tabindex: "-1", onkeydown: escape,
            h4 { class: "type-label", {t.get(Msg::ResultPreviewHeading { official_version: n }).into_owned()} }
            p { id: "client-result-preview-version",
                {t.get(Msg::ResultPreviewVersionLine { official_version: n, wording_version: official.wording_version, topic_version: official.topic_version, at: utc(official.officialized_at_micros, &t) }).into_owned()}
            }
            p { id: "client-result-preview-standing", "data-official-standing": standing_attr(key.agreement),
                {t.get(preview_standing_text(n, key.agreement)).into_owned()}
            }
            h5 { class: "type-label", "{t.get(Msg::PreviewWordingHeading)}" }
            p { id: "client-result-preview-wording", class: "pre-wrap", "{official.wording}" }
            h5 { class: "type-label", "{t.get(Msg::ConditionsHeading)}" }
            p { id: "client-result-preview-conditions", class: "pre-wrap", "{official.conditions.clone().unwrap_or_else(|| none.clone())}" }
            h5 { class: "type-label", "{t.get(Msg::UncertaintyHeading)}" }
            p { id: "client-result-preview-uncertainty", class: "pre-wrap", "{official.uncertainty.clone().unwrap_or_else(|| none.clone())}" }
            p { id: PREVIEW_BOUNDARY, "{t.get(Msg::ResultBoundary)}" }
            p { id: "client-result-preview-excluded", "{t.get(Msg::ResultExcluded)}" }
            {children}
        }
    }
}

/// What was relayed, where that official version stood then and whether it
/// is still the official content, the client's responses to it (never
/// inferred), then its command (`forms`).
#[component]
pub(crate) fn ResultRelayRecord(
    topic_id: Uuid,
    relayed: ResultRelayWire,
    forms: Element,
) -> Element {
    let t = use_text();
    let (k, n) = (relayed.result_relay, relayed.official_version);
    let item = format!("client-result-relay-{k}");
    let none = t.get(Msg::NoneStated).into_owned();
    rsx! {
        li { id: "{item}", "data-record-kind": "result_relayed", "data-relay-currency": currency_attr(relayed.currency), class: "relay-record", tabindex: "-1",
            p { id: "{item}-kind", class: "relay-record__kind", "{t.get(Msg::ResultRelayedKind)}" }
            p { id: "{item}-version",
                {t.get(Msg::ResultVersionLine { official_version: n, wording_version: relayed.wording_version, topic_version: relayed.official_topic_version }).into_owned()}
            }
            p { id: "{item}-standing", {t.get(relayed_standing_text(relayed.agreement)).into_owned()} }
            p { id: "{item}-currency", {t.get(currency_text(n, relayed.currency)).into_owned()} }
            blockquote { id: "{item}-wording", class: "relay-record__quote", "{relayed.wording}" }
            p { id: "{item}-conditions",
                {t.get(Msg::ResultConditionsLine { conditions: relayed.conditions.clone().unwrap_or_else(|| none.clone()) }).into_owned()}
            }
            p { id: "{item}-uncertainty",
                {t.get(Msg::ResultUncertaintyLine { uncertainty: relayed.uncertainty.clone().unwrap_or_else(|| none.clone()) }).into_owned()}
            }
            p { id: "{item}-source",
                {t.get(Msg::RelaySourceLine { relay: k, relayer: relayed.relayer.clone(), channel: t.get(channel_text(&relayed.channel)).into_owned(), date: utc_date(relayed.relayed_on_micros, &t) }).into_owned()}
            }
            p { id: "{item}-recorded",
                {t.get(Msg::RecordedAtLine { topic_version: relayed.topic_version, at: utc(relayed.recorded_at_micros, &t) }).into_owned()}
            }
            if let Some(current) = relayed.reviews.last() {
                p { id: "{item}-response", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(current.outcome),
                    {t.get(Msg::CurrentResponseLine { outcome: t.get(outcome_label(current.outcome, n)).into_owned(), review: current.review, date: utc_date(current.source_time_micros, &t) }).into_owned()}
                }
                ol { id: "{item}-reviews", class: "item-list",
                    for said in relayed.reviews.iter() {
                        ReviewRecord { key: "{said.review}", topic_id, official_version: n, currency: relayed.currency, review: said.clone() }
                    }
                }
            } else {
                p { id: "{item}-response", "data-record-kind": "no_client_response", "{t.get(Msg::NoClientResponseLabel)}" }
            }
            {forms}
        }
    }
}

/// One recorded client review response: the client's words and where they
/// came from, its evidence, which official version it is about and whether
/// that is still current, how it replaced or was replaced, and for a
/// non-acceptance what it marked as changed.
#[component]
pub(crate) fn ReviewRecord(
    topic_id: Uuid,
    official_version: u64,
    currency: ResultRelayCurrencyWire,
    review: ClientReviewWire,
) -> Element {
    let t = use_text();
    let (n, r) = (official_version, review.review);
    let id = format!("client-review-{r}");
    let evidence = match &review.evidence {
        None => Msg::NoEvidenceCited,
        Some(evidence) if !evidence.available => Msg::EvidenceWithdrawn {
            title: evidence.title.clone(),
            version: evidence.version,
        },
        Some(evidence) if evidence.current_version != evidence.version => Msg::EvidenceNewer {
            title: evidence.title.clone(),
            version: evidence.version,
            current: evidence.current_version,
        },
        Some(evidence) => Msg::EvidenceLine {
            title: evidence.title.clone(),
            version: evidence.version,
        },
    };
    let binding = match currency {
        ResultRelayCurrencyWire::Current => Msg::BindingCurrent {
            official_version: n,
        },
        ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration,
            since_topic_version,
        } => Msg::BindingReconsidered {
            official_version: n,
            reconsideration,
            since: since_topic_version,
        },
        ResultRelayCurrencyWire::Replaced {
            current_official_version,
        } => Msg::BindingReplaced {
            official_version: n,
            current: current_official_version,
        },
    };
    let replaces = review
        .replaces
        .as_ref()
        .map(|replaces| match replaces.kind {
            ClientReviewReplacementKindWire::LaterResponse => Msg::ReplacesLater {
                review: replaces.review,
            },
            ClientReviewReplacementKindWire::Correction => Msg::ReplacesCorrection {
                review: replaces.review,
                reason: replaces.reason.clone().unwrap_or_default(),
            },
        });
    let replaced = review.replaced_by.map(|later| match later.kind {
        ClientReviewReplacementKindWire::LaterResponse => Msg::ReplacedByLater {
            review: later.review,
        },
        ClientReviewReplacementKindWire::Correction => Msg::ReplacedByCorrection {
            review: later.review,
        },
    });
    let acceptance = matches!(
        review.outcome,
        ClientReviewOutcomeWire::Accepted | ClientReviewOutcomeWire::ConditionallyAccepted
    );
    let impact = crate::impact::impact_href(topic_id);
    rsx! {
        li { id: "{id}", "data-record-kind": "client_review_response", "data-review-outcome": outcome_attr(review.outcome),
            "data-review-current": "{review.replaced_by.is_none()}", class: "relay-record", tabindex: "-1",
            p { id: "{id}-kind", class: "relay-record__kind", {t.get(Msg::ReviewResponseKind { review: r }).into_owned()} }
            p { id: "{id}-outcome", {t.get(outcome_label(review.outcome, n)).into_owned()} }
            if let Some(conditions) = &review.conditions {
                p { id: "{id}-conditions", class: "pre-wrap", {t.get(Msg::ReviewConditionsLine { conditions: conditions.clone() }).into_owned()} }
            }
            blockquote { id: "{id}-quote", class: "relay-record__quote", "{review.quote}" }
            p { id: "{id}-source", "{said_by(t, &review.speaker, &review.channel, review.source_time_micros)}" }
            p { id: "{id}-recorder",
                {t.get(Msg::ClientRecordedBy { recorder: review.recorder.clone(), topic_version: review.topic_version, at: utc(review.recorded_at_micros, &t) }).into_owned()}
            }
            p { id: "{id}-evidence", {t.get(evidence).into_owned()} }
            p { id: "{id}-binding", {t.get(binding).into_owned()} }
            if let Some(replaces) = replaces {
                p { id: "{id}-replaces", {t.get(replaces).into_owned()} }
            }
            if let Some(replaced) = replaced {
                p { id: "{id}-replaced", {t.get(replaced).into_owned()} }
            }
            if acceptance {
                p { id: "{id}-boundary", {t.get(Msg::AcceptanceBoundary { official_version: n }).into_owned()} }
            } else if let Some(change) = &review.context_change {
                p { id: "{id}-context", {t.get(Msg::ContextChangedLine { topic_version: change.topic_version }).into_owned()} }
                ul { id: "{id}-targets",
                    for (index, target) in change.targets.iter().enumerate() {
                        li { key: "{index}", {t.get(target_text(target)).into_owned()} }
                    }
                }
                InAppLink { id: format!("{id}-impact"), class: "link-control".to_owned(), href: "{impact}#impact-change-v{change.topic_version}", "{t.get(Msg::ReviewImpact)}" }
            } else {
                p { id: "{id}-context", "{t.get(Msg::NotMarkedLine)}" }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
