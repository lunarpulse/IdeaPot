// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-11 client relay: the questions the team keeps for the client and the
//! client's answers, recorded by topic members, newest question first, each
//! followed by its answers in the order they were recorded. A team question,
//! a client answer and a question without a recorded answer carry distinct
//! fixed labels; every current topic member sees the same records.
//!
//! The question command's retained request belongs to the records component,
//! which stays mounted inside the reflected read while the form comes and
//! goes; each answer command's belongs to its question's item, keyed by the
//! question number (questions are never removed). A live update, a reload
//! or a lost form never drops a request whose outcome is unknown, and only
//! sending that exact request again confirms it, including the records it
//! marked as changed by the client's words.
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
pub(crate) const CLIENT_ANSWER: &str = "Client answer (client statement, verbatim)";
const NO_ANSWER: &str = "No client answer recorded";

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

/// One statement on S-11; the S-09 client statement block links here.
pub(crate) fn client_statement_href(topic_id: impl std::fmt::Display, statement: u64) -> String {
    format!(
        "{}#client-statement-{statement}",
        client_relay_href(topic_id)
    )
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

impl<T: Command + 'static> Controller<T> {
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
    fn settle(
        mut self,
        sent: Result<ClientRelayResultWire, ServerFnError>,
    ) -> Option<ClientRelayResultWire> {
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

/// The records of one reflected read. It owns the question command, so the
/// retained request outlives the form and every live re-read;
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
    // The form and the recovery share this path, spawned from this stable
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
    rsx! {
        RecordsBody { topic_id, data, reload_generation, pose, onpose: send, onrecover: move |_| { if let Some(request) = pose.recover() { send(request); } }, oncommitted }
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
        QuestionRecord { topic_id, question, targets, answer, onanswer: send, onrecover: move |_| { if let Some(request) = answer.recover() { send(request); } } }
    }
}

#[component]
fn QuestionRecord(
    topic_id: Uuid,
    question: ClientQuestionWire,
    targets: ClientContextCandidatesWire,
    answer: Controller<RecordClientAnswerWire>,
    onanswer: EventHandler<RecordClientAnswerWire>,
    onrecover: EventHandler<()>,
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
                        AnswerRecord { key: "{statement.statement}", topic_id, answer: statement.clone() }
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

/// One recorded answer; whether its recorder marked it as changing the
/// existing context, and if so what, at the versions marked, and where S-09
/// lists the change.
#[component]
fn AnswerRecord(topic_id: Uuid, answer: ClientAnswerWire) -> Element {
    let id = format!("client-statement-{}", answer.statement);
    let context = if answer.context_change.is_some() {
        "marked"
    } else {
        "unmarked"
    };
    rsx! {
        li { id: "{id}", "data-record-kind": "client_answer", "data-context-change": context, class: "rounded border border-rule p-3",
            p { id: "{id}-kind", "{CLIENT_ANSWER}" }
            blockquote { id: "{id}-quote", class: "whitespace-pre-wrap", "{answer.quote}" }
            p { id: "{id}-source", "Said by {answer.speaker} · {channel_text(&answer.channel)} · said on {utc_date(answer.source_time_micros)}" }
            p { id: "{id}-recorder", "Recorded by {answer.recorder} at Topic v{answer.topic_version} · {utc(answer.recorded_at_micros)}" }
            match &answer.context_change {
                None => rsx! { p { id: "{id}-context", "{NOT_MARKED}" } },
                Some(change) => rsx! {
                    p { id: "{id}-context", "Changed the existing context at Topic v{change.topic_version}. Marked as changed:" }
                    ul { id: "{id}-targets",
                        for (index, target) in change.targets.iter().enumerate() { li { key: "{index}", "{target_text(target)}" } }
                    }
                    a { id: "{id}-impact", class: "block underline", href: "{crate::impact::impact_href(topic_id)}#impact-change-v{change.topic_version}", "{crate::impact::REVIEW_IMPACT}" }
                },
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
    let channels: Vec<(String, String)> = CHANNELS
        .iter()
        .map(|channel| {
            (
                channel_value(channel).to_owned(),
                channel_text(channel).to_owned(),
            )
        })
        .collect();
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
                    TextField { name: QUOTE, fields, errors, scope: scope.clone(), multiline: true }
                    TextField { name: SPEAKER, fields, errors, scope: scope.clone() }
                    Choice { name: CHANNEL, options: channels, fields, errors, scope: scope.clone() }
                    TextField { name: SAID_ON, fields, errors, scope: scope.clone() }
                    ChangesField { scope: scope.clone(), targets: targets.clone(), fields, errors }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "Recording…" } else { "Record answer" }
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
        }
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
    }

    /// The records with a question controller the test can reach.
    #[component]
    fn RecordsHarness(data: ClientRelayWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let pose = use_controller::<PoseClientQuestionWire>(reload_generation);
        use_effect(move || probe.pose.set(Some(pose)));
        rsx! {
            RecordsBody { topic_id: topic(), data, reload_generation, pose, onpose: move |_| {}, onrecover: move |_| {}, oncommitted: move |_| {} }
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
            ol { QuestionRecord { topic_id: topic(), question, targets, answer, onanswer: move |_| {}, onrecover: move |_| {} } }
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
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_dom(dom);
        probe
    }

    fn records_dom(data: ClientRelayWire) -> VirtualDom {
        VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { data })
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
    fn an_empty_relay_states_the_boundary_offers_the_question_form_and_lists_nothing() {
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
            ],
        );
        for absent in [
            "<ol",
            "client-question-1",
            "data-record-kind",
            "<blockquote",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);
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
                "<p id=\"client-statement-1-context\">Not marked as changing the existing context.</p></li>",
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
        for absent in ["<form", "<details", POSE_FORM] {
            assert!(
                !html.contains(absent),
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
        assert!(!html.contains("<form"), "{html}");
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
        for absent in ["<form", "<details"] {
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
        assert!(!html.contains("<form"), "{html}");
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
                &format!("<p id=\"client-statement-1-context\">{NOT_MARKED}</p></li>"),
                "<li id=\"client-statement-2\" data-record-kind=\"client_answer\" data-context-change=\"marked\"",
                "<blockquote id=\"client-statement-2-quote\"",
                "<p id=\"client-statement-2-recorder\">Recorded by owner at Topic v4 · 1970-01-01 00:00:03 UTC</p>",
                "<p id=\"client-statement-2-context\">Changed the existing context at Topic v5. Marked as changed:</p>",
                "<ul id=\"client-statement-2-targets\"><li>Claim: “Folders are archived monthly” (v1)</li><li>Invariant: “Keep an audit trail” (v3)</li><li>Decision wording v2: “Archive every folder”</li></ul>",
                "<a id=\"client-statement-2-impact\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\">Review the impact (S-09)</a></li>",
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
        // Only the recovery: no form, no marks to change meanwhile.
        for absent in [
            "<form",
            "<details",
            "client-answer-1-changes",
            "type=\"checkbox\"",
        ] {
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
}
