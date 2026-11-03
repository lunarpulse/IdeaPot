// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-09 participation scope: the current related members with their
//! participation reasons, the participation objections of topic members who
//! are not related members, the objection and judgment forms, and the two
//! commands' server functions.
//!
//! An objection is accepted or rejected only when the topic owner, the
//! objector and every related member state the same judgment; otherwise the
//! participation scope does not change.
//!
//! Each command's retained request belongs to a controller in a component
//! that stays mounted while its form comes and goes (the section for the
//! objection, each listed objection for its judgment): a live update, a
//! reload or a lost permission never drops a request whose outcome is
//! unknown, and only sending that exact request again confirms it.
use crate::execution::{check, failure, use_retry, Command, Failure, Retry, Wording};
use crate::workbench::{field_error_id, utc, FieldError, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::scope_objection::*;

#[cfg(feature = "server")]
fn ports() -> Result<ideapot_application::ScopeObjectionPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ScopeObjectionPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn result_wire(receipt: ideapot_application::ScopeObjectionReceipt) -> ScopeObjectionResultWire {
    ScopeObjectionResultWire {
        objection: receipt.objection,
        version: receipt.version,
        outcome: receipt.outcome.map(|outcome| match outcome {
            ideapot_application::ScopeOutcome::Accepted => ScopeOutcomeWire::Accepted,
            ideapot_application::ScopeOutcome::Rejected => ScopeOutcomeWire::Rejected,
        }),
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn raise_scope_objection(
    request: RaiseScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::raise_scope_objection(
        &ports()?,
        &principal,
        ideapot_application::RaiseScopeObjectionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            impact: request.impact,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn judge_scope_objection(
    request: JudgeScopeObjectionWire,
) -> Result<ScopeObjectionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::judge_scope_objection(
        &ports()?,
        &principal,
        ideapot_application::JudgeScopeObjectionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            objection: request.objection,
            version: request.version,
            judgment: match request.judgment {
                ScopeJudgmentWire::Accept => ideapot_application::ScopeJudgment::Accept,
                ScopeJudgmentWire::Reject => ideapot_application::ScopeJudgment::Reject,
            },
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

// ── Wording ────────────────────────────────────────────────────────────────

/// The S-02 link to this section.
pub(crate) const SCOPE_LINK: &str = "Participation scope and objections (S-09)";

/// Where the S-02 link goes.
pub(crate) fn scope_href(topic_id: impl std::fmt::Display) -> String {
    format!("{}#impact-scope", crate::impact::impact_href(topic_id))
}

/// The S-09 change-row link to the objection whose acceptance caused it.
pub(crate) const OPEN_OBJECTION: &str = "Open the participation objection";

const RULE: &str = "Related members take part in the decision. A topic member who is not a related member can object to being left out. The objection is accepted or rejected only when the topic owner, the objector and every related member state the same judgment; otherwise it stays unresolved and the participation scope does not change. An accepted objection makes the objector a related member.";
const NO_RELATED: &str = "No related members yet.";
const NO_OBJECTIONS: &str = "No participation objections in this topic.";
const RAISE_FORM: &str = "Object to the participation scope";
const RAISE_HELP: &str = "You are not a related member of this topic. Object if the decision affects you and you should take part in it. Your objection, its reasons and your handle are visible to every topic member, and it counts as your own Accept judgment. Objecting gives you no access to anything new; you become a related member only if the topic owner and every related member also accept.";
const RAISE_SCOPE: &str = "scope-objection";
const IMPACT: &str = "How the decision affects you";
const REASON: &str = "Why you should take part";
const JUDGE_HELP: &str = "Your judgment, its reason and your handle are visible to every topic member. The objection is decided only when every required party states the same judgment; until then you can state a different judgment.";
const JUDGMENT: &str = "Judgment";
const JUDGE_REASON: &str = "Reason for your judgment";
const NOT_PARTY: &str =
    "Only the topic owner, the objector and the related members judge a participation objection.";
const CHOOSE: &str = "Choose Accept or Reject.";
const SUBMITTING: &str = "Submitting…";

const IMPACT_WORDING: Wording = [
    "Describe how the decision affects you.",
    "Remove control characters from the impact.",
    "Keep the impact to 1000 characters or fewer.",
];
const REASON_WORDING: Wording = [
    "Explain why you should take part in the decision.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const JUDGE_REASON_WORDING: Wording = [
    "Give a reason for your judgment.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
/// The server's limit for the impact and both reasons, in characters.
const MAX_CHARS: usize = 1000;

const CONFLICT_TEXT: &str =
    "Not recorded: the topic or this objection changed. Reload the impact review and try again.";
const UNKNOWN_TEXT: &str = "Outcome unknown. Reload the impact review before trying again.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecoveryWording {
    reason: &'static str,
    label: &'static str,
    busy: &'static str,
}

const RAISE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Submit objection again to confirm sends your earlier request unchanged; it cannot record a second objection.",
    label: "Submit objection again to confirm",
    busy: "Confirming objection…",
};
const JUDGE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Submit judgment again to confirm sends your earlier request unchanged; it cannot record a second judgment.",
    label: "Submit judgment again to confirm",
    busy: "Confirming judgment…",
};

fn status_attr(status: ScopeObjectionStatusWire) -> &'static str {
    match status {
        ScopeObjectionStatusWire::Reviewing => "reviewing",
        ScopeObjectionStatusWire::Unresolved => "unresolved",
        ScopeObjectionStatusWire::Accepted => "accepted",
        ScopeObjectionStatusWire::Rejected => "rejected",
        ScopeObjectionStatusWire::Superseded => "superseded",
    }
}

/// Reviewing or unresolved: judgments are still taken.
fn is_open(objection: &ScopeObjectionWire) -> bool {
    matches!(
        objection.status,
        ScopeObjectionStatusWire::Reviewing | ScopeObjectionStatusWire::Unresolved
    )
}

fn judgment_text(judgment: ScopeJudgmentWire) -> &'static str {
    match judgment {
        ScopeJudgmentWire::Accept => "Accept",
        ScopeJudgmentWire::Reject => "Reject",
    }
}

/// The radio value of a judgment; the same snake_case string as on the wire.
fn judgment_value(judgment: ScopeJudgmentWire) -> &'static str {
    match judgment {
        ScopeJudgmentWire::Accept => "accept",
        ScopeJudgmentWire::Reject => "reject",
    }
}

fn status_text(objection: &ScopeObjectionWire) -> String {
    let o = &objection.objector;
    match objection.status {
        ScopeObjectionStatusWire::Reviewing => format!("Under review: only {o} has stated a judgment. The participation scope is unchanged until the topic owner, {o} and every related member state the same judgment."),
        ScopeObjectionStatusWire::Unresolved => match objection.pending {
            Some(ScopePendingWire::Differ) => "Unresolved: the required parties stated different judgments. The participation scope is unchanged.".into(),
            Some(ScopePendingWire::OwnerNotMember) => "Unresolved: the topic owner is not a current member, so this objection cannot be decided. The participation scope is unchanged.".into(),
            Some(ScopePendingWire::ObjectorNotMember) => "Unresolved: the objector is not a current member, so this objection cannot be decided. The participation scope is unchanged.".into(),
            Some(ScopePendingWire::TooFewParties) => "Unresolved: deciding a participation objection needs at least two required parties. The participation scope is unchanged.".into(),
            Some(ScopePendingWire::PartiesChanged) => "Unresolved: the required parties changed. A required party must state a judgment again for the objection to be decided.".into(),
            Some(ScopePendingWire::Missing) | None => format!(
                "Unresolved: {} of {} required parties stated a judgment. The participation scope is unchanged until every required party states the same judgment.",
                objection.stated, objection.required
            ),
        },
        ScopeObjectionStatusWire::Accepted => match &objection.resolution {
            Some(resolution) => {
                let t = resolution.topic_version;
                let r = resolution
                    .related_from_topic_version
                    .unwrap_or_else(|| t.saturating_add(2));
                format!("Accepted at Topic v{t}: every required party accepted it. {o} is a related member from Topic v{r}.")
            }
            None => format!("Accepted: every required party accepted it. {o} is a related member."),
        },
        ScopeObjectionStatusWire::Rejected => match &objection.resolution {
            Some(resolution) => format!(
                "Rejected at Topic v{}: every required party rejected it. The participation scope is unchanged.",
                resolution.topic_version
            ),
            None => "Rejected: every required party rejected it. The participation scope is unchanged.".into(),
        },
        ScopeObjectionStatusWire::Superseded => format!("{o} became a related member through another change. This objection no longer changes the participation scope."),
    }
}

fn statement_detail(statement: &ScopeStatementWire) -> String {
    format!(
        "{}: {} · Topic v{} · {}",
        judgment_text(statement.judgment),
        statement.reason,
        statement.topic_version,
        utc(statement.stated_at_micros)
    )
}

fn party_line(party: &ScopePartyWire) -> String {
    let roles: Vec<&str> = [
        (party.owner, "topic owner"),
        (party.objector, "objector"),
        (party.related, "related member"),
    ]
    .into_iter()
    .filter_map(|(has, role)| has.then_some(role))
    .collect();
    let head = if roles.is_empty() {
        party.handle.clone()
    } else {
        format!("{} ({})", party.handle, roles.join(", "))
    };
    match &party.judgment {
        Some(statement) => format!("{head} — {}", statement_detail(statement)),
        None => format!("{head} — not stated"),
    }
}

fn decided_line(statement: &ScopeStatementWire) -> String {
    format!(
        "{}: {} — {} · Topic v{} · {}",
        statement.party,
        judgment_text(statement.judgment),
        statement.reason,
        statement.topic_version,
        utc(statement.stated_at_micros)
    )
}

fn raised_text(result: &ScopeObjectionResultWire) -> String {
    format!("Participation objection {} recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment.", result.objection)
}

fn judged_text(result: &ScopeObjectionResultWire, objector: &str) -> String {
    match result.outcome {
        None => "Judgment recorded. The objection stays unresolved until every required party states the same judgment.".into(),
        Some(ScopeOutcomeWire::Accepted) => format!("Judgment recorded. The objection is accepted: {objector} is now a related member."),
        Some(ScopeOutcomeWire::Rejected) => "Judgment recorded. The objection is rejected; the participation scope is unchanged.".into(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct RaiseInput {
    impact: String,
    reason: String,
}

fn text(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}

fn validate_raise(fields: &Fields) -> Result<RaiseInput, Fields> {
    let mut errors = Fields::new();
    let impact = check(
        &mut errors,
        IMPACT,
        &text(fields, IMPACT),
        MAX_CHARS,
        true,
        IMPACT_WORDING,
    );
    let reason = check(
        &mut errors,
        REASON,
        &text(fields, REASON),
        MAX_CHARS,
        true,
        REASON_WORDING,
    );
    match (impact, reason) {
        (Some(impact), Some(reason)) => Ok(RaiseInput { impact, reason }),
        _ => Err(errors),
    }
}

fn validate_judgment(fields: &Fields) -> Result<(ScopeJudgmentWire, String), Fields> {
    let mut errors = Fields::new();
    let judgment = match fields.get(JUDGMENT).map(String::as_str) {
        Some("accept") => Some(ScopeJudgmentWire::Accept),
        Some("reject") => Some(ScopeJudgmentWire::Reject),
        _ => {
            errors.insert(JUDGMENT.into(), CHOOSE.into());
            None
        }
    };
    let reason = check(
        &mut errors,
        JUDGE_REASON,
        &text(fields, JUDGE_REASON),
        MAX_CHARS,
        true,
        JUDGE_REASON_WORDING,
    );
    match (judgment, reason) {
        (Some(judgment), Some(reason)) => Ok((judgment, reason)),
        _ => Err(errors),
    }
}

impl Command for RaiseScopeObjectionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for JudgeScopeObjectionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

// ── Controllers ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    seq: u64,
    success: bool,
    text: String,
}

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
        sent: Result<ScopeObjectionResultWire, ServerFnError>,
    ) -> Option<ScopeObjectionResultWire> {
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

/// `section#impact-scope` of S-09. It owns the objection command, so the
/// retained request outlives the form; `oncommitted` receives the commit
/// cursor of a confirmed command.
#[component]
pub(crate) fn ScopeSection(
    topic_id: Uuid,
    scope: ParticipationScopeWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let raise = use_controller::<RaiseScopeObjectionWire>(reload_generation);
    // The form and the recovery share this path, spawned from this stable
    // scope; the recovery supplies the exact retained request.
    let send = move |request: RaiseScopeObjectionWire| {
        raise.sending();
        spawn(async move {
            if let Some(result) = raise.settle(raise_scope_objection(request).await) {
                raise.report(true, raised_text(&result));
                oncommitted.call(result.cursor);
            }
        });
    };
    rsx! {
        ScopeBody { topic_id, scope, reload_generation, raise, onraise: send, onrecover: move |_| { if let Some(request) = raise.recover() { send(request); } }, oncommitted }
    }
}

#[component]
fn ScopeBody(
    topic_id: Uuid,
    scope: ParticipationScopeWire,
    reload_generation: u64,
    raise: Controller<RaiseScopeObjectionWire>,
    onraise: EventHandler<RaiseScopeObjectionWire>,
    onrecover: EventHandler<()>,
    oncommitted: EventHandler<String>,
) -> Element {
    rsx! {
        section { id: "impact-scope", "aria-labelledby": "impact-scope-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "impact-scope-heading", class: "text-doc-h3", "Participation scope" }
            p { id: "impact-scope-rule", "{RULE}" }
            h3 { class: "mt-3 font-semibold", "Related members and participation reasons" }
            if scope.related.is_empty() {
                p { "{NO_RELATED}" }
            } else {
                ul { id: "impact-scope-related",
                    for member in scope.related.iter() { li { key: "{member.handle}", class: "whitespace-pre-wrap", "{member.handle}: {member.reason}" } }
                }
            }
            RaiseCommand { topic_id, may_raise: scope.viewer_may_raise, open: scope.viewer_open_objection, controller: raise, onraise, onrecover }
            h3 { class: "mt-3 font-semibold", "Participation objections" }
            if scope.objections.is_empty() {
                p { id: "impact-scope-none", "{NO_OBJECTIONS}" }
            } else {
                ol { id: "impact-scope-objections", class: "mt-3 flex flex-col gap-4",
                    for objection in scope.objections.iter() {
                        ObjectionItem { key: "{objection.objection}", topic_id, objection: objection.clone(), reload_generation, oncommitted }
                    }
                }
            }
        }
    }
}

/// The objection form, the viewer's open objection, and after an unknown
/// outcome the action that sends the exact retained request again.
#[component]
fn RaiseCommand(
    topic_id: Uuid,
    may_raise: bool,
    open: Option<u64>,
    controller: Controller<RaiseScopeObjectionWire>,
    onraise: EventHandler<RaiseScopeObjectionWire>,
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
        if let Some(n) = open {
            p { id: "scope-objection-open", "Your participation objection {n} is open." }
        } else if may_raise && !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "{RAISE_FORM}" }
                p { id: "scope-objection-help", "{RAISE_HELP}" }
                form { "aria-label": "{RAISE_FORM}", "aria-describedby": "scope-objection-help",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let input = match validate_raise(&fields.read()) {
                            Ok(input) => input,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        // An objection has no version: the request is fixed by its input.
                        let request = retry.write().submit(0, |_| RaiseScopeObjectionWire {
                            command_id: Uuid::nil(),
                            topic_id,
                            impact: input.impact,
                            reason: input.reason,
                        });
                        if let Some(request) = request { onraise.call(request); }
                    },
                    fieldset { disabled: pending,
                        TextField { name: IMPACT, fields, errors, scope: RAISE_SCOPE.to_owned(), multiline: true }
                        TextField { name: REASON, fields, errors, scope: RAISE_SCOPE.to_owned(), multiline: true }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                            if pending { "{SUBMITTING}" } else { "Submit objection" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { id: RAISE_SCOPE.to_owned(), wording: RAISE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
        }
        OutcomeLine { id: RAISE_SCOPE.to_owned(), slot: controller.outcome }
    }
}

/// One listed objection. It owns the objection's judgment command whatever
/// the viewer may do now, so a request in flight still reports its result
/// and an unknown outcome keeps its recovery.
#[component]
fn ObjectionItem(
    topic_id: Uuid,
    objection: ScopeObjectionWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let judge = use_controller::<JudgeScopeObjectionWire>(reload_generation);
    let objector = objection.objector.clone();
    let send = move |request: JudgeScopeObjectionWire| {
        judge.sending();
        let objector = objector.clone();
        spawn(async move {
            if let Some(result) = judge.settle(judge_scope_objection(request).await) {
                judge.report(true, judged_text(&result, &objector));
                oncommitted.call(result.cursor);
            }
        });
    };
    let send_again = send.clone();
    rsx! {
        ObjectionRecord { topic_id, objection, judge, onjudge: send, onrecover: move |_| { if let Some(request) = judge.recover() { send_again(request); } } }
    }
}

#[component]
fn ObjectionRecord(
    topic_id: Uuid,
    objection: ScopeObjectionWire,
    judge: Controller<JudgeScopeObjectionWire>,
    onjudge: EventHandler<JudgeScopeObjectionWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let n = objection.objection;
    let o = objection.objector.clone();
    let id = format!("impact-scope-objection-{n}");
    let (pending, unknown) = {
        let retry = judge.retry.read();
        (retry.pending, retry.unknown)
    };
    let open = is_open(&objection);
    rsx! {
        li { id: "{id}", "data-objection-status": status_attr(objection.status), class: "rounded border border-rule p-4",
            h4 { class: "font-semibold", "Participation objection {n} by {o}" }
            p { "Raised at Topic v{objection.raised_topic_version} · {utc(objection.raised_at_micros)}" }
            p { id: "{id}-impact", class: "whitespace-pre-wrap", "How the decision affects {o}: {objection.impact}" }
            p { id: "{id}-reason", class: "whitespace-pre-wrap", "Why {o} should take part: {objection.reason}" }
            p { id: "{id}-status", "{status_text(&objection)}" }
            if let Some(resolution) = &objection.resolution {
                div { id: "{id}-resolution",
                    h5 { class: "mt-2 font-semibold", "Judgments that decided it" }
                    ul { for (index, statement) in resolution.judgments.iter().enumerate() { li { key: "{index}", class: "whitespace-pre-wrap", "{decided_line(statement)}" } } }
                }
            } else {
                h5 { class: "mt-2 font-semibold", "Required parties" }
                // Former members share one name, so rows are keyed by position.
                ul { id: "{id}-parties",
                    for (index, party) in objection.parties.iter().enumerate() { li { key: "{index}", class: "whitespace-pre-wrap", "{party_line(party)}" } }
                }
            }
            if open && objection.viewer_may_judge && !unknown {
                JudgeForm { topic_id, objection: n, version: objection.version, controller: judge, onjudge }
            } else if open && !objection.viewer_may_judge {
                p { "{NOT_PARTY}" }
            }
            if unknown {
                Recovery { id: id.clone(), wording: JUDGE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: id.clone(), slot: judge.outcome }
        }
    }
}

#[component]
fn JudgeForm(
    topic_id: Uuid,
    objection: u64,
    version: u64,
    controller: Controller<JudgeScopeObjectionWire>,
    onjudge: EventHandler<JudgeScopeObjectionWire>,
) -> Element {
    let Controller {
        mut retry,
        mut fields,
        mut errors,
        ..
    } = controller;
    let pending = retry.read().pending;
    let scope = format!("impact-scope-objection-{objection}");
    let help = format!("{scope}-judge-help");
    let form_name = format!("Judge objection {objection}");
    let radio_name = format!("{scope}-judgment");
    let selected = text(&fields.read(), JUDGMENT);
    let judgment_error_id = errors
        .read()
        .contains_key(JUDGMENT)
        .then(|| field_error_id(&scope, JUDGMENT));
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{form_name}" }
            p { id: "{help}", "{JUDGE_HELP}" }
            form { "aria-label": "{form_name}", "aria-describedby": "{help}",
                // The first edit pins the objection version the judgment is drafted against.
                oninput: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(version); } },
                onchange: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(version); } },
                onsubmit: move |event| {
                    event.prevent_default();
                    let (judgment, reason) = match validate_judgment(&fields.read()) {
                        Ok(input) => input,
                        Err(found) => { errors.set(found); return; }
                    };
                    errors.write().clear();
                    let request = retry.write().submit(version, |version| JudgeScopeObjectionWire {
                        command_id: Uuid::nil(),
                        topic_id,
                        objection,
                        version,
                        judgment,
                        reason,
                    });
                    if let Some(request) = request { onjudge.call(request); }
                },
                fieldset { disabled: pending,
                    fieldset { class: "mt-3", "aria-describedby": judgment_error_id,
                        legend { "{JUDGMENT}" }
                        for judgment in [ScopeJudgmentWire::Accept, ScopeJudgmentWire::Reject] {
                            label { key: "{judgment_value(judgment)}", class: "mr-4 inline-flex gap-1",
                                input { r#type: "radio", name: "{radio_name}", value: judgment_value(judgment), checked: selected == judgment_value(judgment),
                                    onchange: move |_| { fields.write().insert(JUDGMENT.into(), judgment_value(judgment).into()); errors.write().remove(JUDGMENT); }
                                }
                                "{judgment_text(judgment)}"
                            }
                        }
                    }
                    FieldError { name: JUDGMENT, errors, scope: scope.clone() }
                    TextField { name: JUDGE_REASON, fields, errors, scope: scope.clone(), multiline: true }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                        if pending { "{SUBMITTING}" } else { "Submit judgment" }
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
    use ideapot_wire::RelatedMemberWire;

    const TOPIC: u128 = 7;

    fn topic() -> Uuid {
        Uuid::from_u128(TOPIC)
    }

    fn statement(party: &str, judgment: ScopeJudgmentWire) -> ScopeStatementWire {
        ScopeStatementWire {
            party: party.into(),
            judgment,
            reason: format!("{party} reason"),
            topic_version: 4,
            stated_at_micros: 3_000_000,
        }
    }

    fn party(
        handle: &str,
        roles: (bool, bool, bool),
        judgment: Option<ScopeJudgmentWire>,
    ) -> ScopePartyWire {
        ScopePartyWire {
            handle: handle.into(),
            owner: roles.0,
            objector: roles.1,
            related: roles.2,
            judgment: judgment.map(|judgment| statement(handle, judgment)),
        }
    }

    /// Owner and observer related, consultant the objector; only the
    /// objector stated.
    fn reviewing(n: u64) -> ScopeObjectionWire {
        ScopeObjectionWire {
            objection: n,
            version: 2,
            objector: "consultant".into(),
            raised_topic_version: 4,
            raised_at_micros: 2_000_000,
            impact: "My team runs the rollout".into(),
            reason: "I operate the scripts".into(),
            status: ScopeObjectionStatusWire::Reviewing,
            pending: None,
            stated: 1,
            required: 3,
            parties: vec![
                party("owner", (true, false, true), None),
                party(
                    "consultant",
                    (false, true, false),
                    Some(ScopeJudgmentWire::Accept),
                ),
                party("observer", (false, false, true), None),
            ],
            resolution: None,
            viewer_may_judge: true,
        }
    }

    fn unresolved(n: u64, pending: ScopePendingWire) -> ScopeObjectionWire {
        ScopeObjectionWire {
            status: ScopeObjectionStatusWire::Unresolved,
            pending: Some(pending),
            stated: 2,
            ..reviewing(n)
        }
    }

    fn decided(n: u64, outcome: ScopeOutcomeWire) -> ScopeObjectionWire {
        let judgment = match outcome {
            ScopeOutcomeWire::Accepted => ScopeJudgmentWire::Accept,
            ScopeOutcomeWire::Rejected => ScopeJudgmentWire::Reject,
        };
        ScopeObjectionWire {
            status: match outcome {
                ScopeOutcomeWire::Accepted => ScopeObjectionStatusWire::Accepted,
                ScopeOutcomeWire::Rejected => ScopeObjectionStatusWire::Rejected,
            },
            stated: 0,
            required: 0,
            resolution: Some(ScopeResolutionWire {
                outcome,
                topic_version: 5,
                related_from_topic_version: (outcome == ScopeOutcomeWire::Accepted).then_some(7),
                resolved_at_micros: 4_000_000,
                judgments: vec![
                    statement("owner", judgment),
                    statement("consultant", judgment),
                    statement("observer", judgment),
                ],
            }),
            viewer_may_judge: false,
            ..reviewing(n)
        }
    }

    fn scope(objections: Vec<ScopeObjectionWire>) -> ParticipationScopeWire {
        ParticipationScopeWire {
            related: vec![
                RelatedMemberWire {
                    handle: "observer".into(),
                    reason: "Reviews the pilot evidence".into(),
                },
                RelatedMemberWire {
                    handle: "owner".into(),
                    reason: "Owns the pilot scope".into(),
                },
            ],
            viewer_may_raise: false,
            viewer_open_objection: None,
            objections,
        }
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
        may_judge: Signal<bool>,
        raise: Signal<Option<Controller<RaiseScopeObjectionWire>>>,
        judge: Signal<Option<Controller<JudgeScopeObjectionWire>>>,
    }

    /// The section with a controller the test can reach.
    #[component]
    fn SectionHarness(scope: ParticipationScopeWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let raise = use_controller::<RaiseScopeObjectionWire>(reload_generation);
        use_effect(move || probe.raise.set(Some(raise)));
        rsx! {
            ScopeBody { topic_id: topic(), scope, reload_generation, raise, onraise: move |_| {}, onrecover: move |_| {}, oncommitted: move |_| {} }
        }
    }

    /// One objection whose judge controller outlives its form, as in
    /// `ObjectionItem`.
    #[component]
    fn ObjectionHarness(objection: ScopeObjectionWire) -> Element {
        let mut probe = use_context::<Probe>();
        let reload_generation = (probe.reload)();
        let judge = use_controller::<JudgeScopeObjectionWire>(reload_generation);
        use_effect(move || probe.judge.set(Some(judge)));
        let objection = ScopeObjectionWire {
            viewer_may_judge: (probe.may_judge)(),
            ..objection
        };
        rsx! {
            ol { ObjectionRecord { topic_id: topic(), objection, judge, onjudge: move |_| {}, onrecover: move |_| {} } }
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
            may_judge: Signal::new(true),
            raise: Signal::new(None),
            judge: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_dom(dom);
        probe
    }

    fn render_section(data: ParticipationScopeWire) -> String {
        let mut dom =
            VirtualDom::new_with_props(SectionHarness, SectionHarnessProps { scope: data });
        probe(&mut dom);
        dioxus_ssr::render(&dom)
    }

    fn render_objection(objection: ScopeObjectionWire) -> String {
        let may_judge = objection.viewer_may_judge;
        let mut dom =
            VirtualDom::new_with_props(ObjectionHarness, ObjectionHarnessProps { objection });
        let mut probe = probe(&mut dom);
        probe.may_judge.set(may_judge);
        settle_dom(&mut dom);
        dioxus_ssr::render(&dom)
    }

    fn offline() -> ServerFnError {
        ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
    }

    #[test]
    fn the_section_states_the_rule_the_related_members_and_the_empty_list() {
        let html = render_section(scope(vec![]));
        assert_in_order(
            &html,
            &[
                "<section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
                "<h2 id=\"impact-scope-heading\" class=\"text-doc-h3\">Participation scope</h2>",
                &format!("<p id=\"impact-scope-rule\">{RULE}</p>"),
                "Related members and participation reasons</h3>",
                "<ul id=\"impact-scope-related\">",
                "<li class=\"whitespace-pre-wrap\">observer: Reviews the pilot evidence</li>",
                "<li class=\"whitespace-pre-wrap\">owner: Owns the pilot scope</li></ul>",
                "Participation objections</h3>",
                "<p id=\"impact-scope-none\">No participation objections in this topic.</p></section>",
            ],
        );
        for absent in [
            NO_RELATED,
            RAISE_FORM,
            "scope-objection-open",
            "<form",
            "<ol",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_quiet(&html);

        let mut nobody = scope(vec![]);
        nobody.related.clear();
        let html = render_section(nobody);
        assert!(
            html.contains(
                "Related members and participation reasons</h3><p>No related members yet.</p>"
            ),
            "{html}"
        );
        assert!(!html.contains("impact-scope-related"), "{html}");
        assert_eq!(SCOPE_LINK, "Participation scope and objections (S-09)");
        assert_eq!(
            scope_href(topic()),
            "/topics/00000000-0000-0000-0000-000000000007/impact#impact-scope"
        );
    }

    #[test]
    fn the_objection_form_shows_only_to_a_member_who_may_raise_and_the_open_line_replaces_it() {
        let mut data = scope(vec![]);
        data.viewer_may_raise = true;
        let html = render_section(data.clone());
        assert_in_order(
            &html,
            &[
                "<ul id=\"impact-scope-related\">",
                "<details",
                "<summary>Object to the participation scope</summary>",
                &format!("<p id=\"scope-objection-help\">{RAISE_HELP}</p>"),
                "<form aria-label=\"Object to the participation scope\" aria-describedby=\"scope-objection-help\"",
                "How the decision affects you<textarea",
                "Why you should take part<textarea",
                "<button type=\"submit\"",
                "Submit objection</button>",
                "</details>",
                "Participation objections</h3>",
            ],
        );
        assert_quiet(&html);

        data.viewer_may_raise = false;
        data.viewer_open_objection = Some(2);
        data.objections = vec![reviewing(2), decided(1, ScopeOutcomeWire::Rejected)];
        let html = render_section(data);
        assert!(
            html.contains(
                "<p id=\"scope-objection-open\">Your participation objection 2 is open.</p>"
            ),
            "{html}"
        );
        assert!(!html.contains(RAISE_FORM), "{html}");
        // Newest first, as read.
        assert_in_order(
            &html,
            &[
                "<ol id=\"impact-scope-objections\"",
                "<li id=\"impact-scope-objection-2\" data-objection-status=\"reviewing\"",
                "<li id=\"impact-scope-objection-1\" data-objection-status=\"rejected\"",
            ],
        );
        assert_quiet(&html);
    }

    #[test]
    fn an_open_objection_lists_its_parties_and_the_judgment_form() {
        let html = render_objection(reviewing(1));
        let id = "impact-scope-objection-1";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{id}\" data-objection-status=\"reviewing\""),
                "<h4 class=\"font-semibold\">Participation objection 1 by consultant</h4>",
                "<p>Raised at Topic v4 · 1970-01-01 00:00:02 UTC</p>",
                &format!("<p id=\"{id}-impact\" class=\"whitespace-pre-wrap\">How the decision affects consultant: My team runs the rollout</p>"),
                &format!("<p id=\"{id}-reason\" class=\"whitespace-pre-wrap\">Why consultant should take part: I operate the scripts</p>"),
                &format!("<p id=\"{id}-status\">Under review: only consultant has stated a judgment. The participation scope is unchanged until the topic owner, consultant and every related member state the same judgment.</p>"),
                "Required parties</h5>",
                &format!("<ul id=\"{id}-parties\">"),
                "<li class=\"whitespace-pre-wrap\">owner (topic owner, related member) — not stated</li>",
                "<li class=\"whitespace-pre-wrap\">consultant (objector) — Accept: consultant reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>",
                "<li class=\"whitespace-pre-wrap\">observer (related member) — not stated</li></ul>",
                "<summary>Judge objection 1</summary>",
                &format!("<p id=\"{id}-judge-help\">{JUDGE_HELP}</p>"),
                &format!("<form aria-label=\"Judge objection 1\" aria-describedby=\"{id}-judge-help\""),
                "<legend>Judgment</legend>",
                &format!("<input type=\"radio\" name=\"{id}-judgment\" value=\"accept\""),
                "Accept</label>",
                &format!("<input type=\"radio\" name=\"{id}-judgment\" value=\"reject\""),
                "Reject</label>",
                "Reason for your judgment<textarea",
                "Submit judgment</button>",
                "</details></li>",
            ],
        );
        assert!(!html.contains("resolution"), "{html}");
        assert!(!html.contains(NOT_PARTY), "{html}");
        // No judgment is chosen in advance.
        assert!(!html.contains("checked"), "{html}");
        assert_quiet(&html);

        let mut outsider = reviewing(1);
        outsider.viewer_may_judge = false;
        let html = render_objection(outsider);
        assert!(html.contains(&format!("<p>{NOT_PARTY}</p>")), "{html}");
        assert!(!html.contains("<form"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn every_status_and_pending_reason_has_its_line() {
        let cases = [
            (unresolved(1, ScopePendingWire::Missing), "unresolved", "Unresolved: 2 of 3 required parties stated a judgment. The participation scope is unchanged until every required party states the same judgment."),
            (unresolved(1, ScopePendingWire::Differ), "unresolved", "Unresolved: the required parties stated different judgments. The participation scope is unchanged."),
            (unresolved(1, ScopePendingWire::OwnerNotMember), "unresolved", "Unresolved: the topic owner is not a current member, so this objection cannot be decided. The participation scope is unchanged."),
            (unresolved(1, ScopePendingWire::ObjectorNotMember), "unresolved", "Unresolved: the objector is not a current member, so this objection cannot be decided. The participation scope is unchanged."),
            (unresolved(1, ScopePendingWire::TooFewParties), "unresolved", "Unresolved: deciding a participation objection needs at least two required parties. The participation scope is unchanged."),
            (unresolved(1, ScopePendingWire::PartiesChanged), "unresolved", "Unresolved: the required parties changed. A required party must state a judgment again for the objection to be decided."),
            (decided(1, ScopeOutcomeWire::Accepted), "accepted", "Accepted at Topic v5: every required party accepted it. consultant is a related member from Topic v7."),
            (decided(1, ScopeOutcomeWire::Rejected), "rejected", "Rejected at Topic v5: every required party rejected it. The participation scope is unchanged."),
            (
                ScopeObjectionWire { status: ScopeObjectionStatusWire::Superseded, viewer_may_judge: false, ..reviewing(1) },
                "superseded",
                "consultant became a related member through another change. This objection no longer changes the participation scope.",
            ),
        ];
        for (objection, attr, line) in cases {
            let html = render_objection(objection);
            assert!(
                html.contains(&format!(
                    "<li id=\"impact-scope-objection-1\" data-objection-status=\"{attr}\""
                )),
                "{attr}: {html}"
            );
            assert!(
                html.contains(&format!(
                    "<p id=\"impact-scope-objection-1-status\">{line}</p>"
                )),
                "{line}: {html}"
            );
            assert_quiet(&html);
        }
    }

    #[test]
    fn a_decided_objection_lists_the_judgments_that_decided_it_and_has_no_form() {
        for outcome in [ScopeOutcomeWire::Accepted, ScopeOutcomeWire::Rejected] {
            let word = match outcome {
                ScopeOutcomeWire::Accepted => "Accept",
                ScopeOutcomeWire::Rejected => "Reject",
            };
            let html = render_objection(decided(1, outcome));
            let id = "impact-scope-objection-1";
            assert_in_order(
                &html,
                &[
                    &format!("<p id=\"{id}-status\">"),
                    &format!("<div id=\"{id}-resolution\"><h5 class=\"mt-2 font-semibold\">Judgments that decided it</h5><ul>"),
                    &format!("<li class=\"whitespace-pre-wrap\">owner: {word} — owner reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>"),
                    &format!("<li class=\"whitespace-pre-wrap\">consultant: {word} — consultant reason · Topic v4 · 1970-01-01 00:00:03 UTC</li>"),
                    &format!("<li class=\"whitespace-pre-wrap\">observer: {word} — observer reason · Topic v4 · 1970-01-01 00:00:03 UTC</li></ul></div>"),
                ],
            );
            for absent in [
                "Required parties",
                "-parties",
                "<form",
                "<details",
                NOT_PARTY,
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
            assert_quiet(&html);
        }
        // A superseded objection keeps its parties but takes no judgment,
        // even from a party.
        let html = render_objection(ScopeObjectionWire {
            status: ScopeObjectionStatusWire::Superseded,
            ..reviewing(1)
        });
        assert!(html.contains("impact-scope-objection-1-parties"), "{html}");
        for absent in ["<form", NOT_PARTY, "resolution"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn party_roles_join_in_order_and_statements_show_judgment_reason_and_version() {
        assert_eq!(
            party_line(&party("owner", (true, true, false), Some(ScopeJudgmentWire::Reject))),
            "owner (topic owner, objector) — Reject: owner reason · Topic v4 · 1970-01-01 00:00:03 UTC"
        );
        assert_eq!(
            party_line(&party("owner", (true, false, false), None)),
            "owner (topic owner) — not stated"
        );
        assert_eq!(
            party_line(&party("a former member", (true, true, true), None)),
            "a former member (topic owner, objector, related member) — not stated"
        );
    }

    #[test]
    fn results_say_what_the_command_recorded() {
        let result = |outcome| ScopeObjectionResultWire {
            objection: 3,
            version: 4,
            outcome,
            cursor: "c".into(),
        };
        assert_eq!(
            raised_text(&result(None)),
            "Participation objection 3 recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment."
        );
        assert_eq!(
            judged_text(&result(None), "consultant"),
            "Judgment recorded. The objection stays unresolved until every required party states the same judgment."
        );
        assert_eq!(
            judged_text(&result(Some(ScopeOutcomeWire::Accepted)), "consultant"),
            "Judgment recorded. The objection is accepted: consultant is now a related member."
        );
        assert_eq!(
            judged_text(&result(Some(ScopeOutcomeWire::Rejected)), "consultant"),
            "Judgment recorded. The objection is rejected; the participation scope is unchanged."
        );
    }

    #[test]
    fn failures_keep_the_server_wording_except_conflicts_unavailable_topics_and_unknown_outcomes() {
        for (message, expected) in [
            (crate::execution::CONFLICT, Some(CONFLICT_TEXT)),
            ("not found", Some("Topic unavailable")),
            ("Topic workbench unavailable", None),
            ("unavailable", None),
            (NOT_PARTY, Some(NOT_PARTY)),
            (
                "You already have an open participation objection on this topic.",
                Some("You already have an open participation objection on this topic."),
            ),
            (
                "This participation objection is already decided.",
                Some("This participation objection is already decided."),
            ),
        ] {
            assert_eq!(
                failure_text(&failure(&ServerFnError::new(message))).as_deref(),
                expected
            );
        }
        assert_eq!(failure(&offline()), Failure::Unknown);
    }

    #[test]
    fn result_and_failure_lines_appear_only_after_an_action() {
        let mut dom = VirtualDom::new_with_props(
            ObjectionHarness,
            ObjectionHarnessProps {
                objection: reviewing(1),
            },
        );
        let probe = probe(&mut dom);
        let judge = dom.in_runtime(|| *probe.judge.peek()).expect("mounted");
        assert_quiet(&dioxus_ssr::render(&dom));
        dom.in_runtime(|| {
            judge.report(
                true,
                judged_text(
                    &ScopeObjectionResultWire {
                        objection: 1,
                        version: 3,
                        outcome: None,
                        cursor: "c".into(),
                    },
                    "consultant",
                ),
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("<p id=\"impact-scope-objection-1-result\" role=\"status\" tabindex=\"-1\">Judgment recorded. The objection stays unresolved until every required party states the same judgment.</p></li>"), "{html}");
        dom.in_runtime(|| {
            judge.sending();
            assert_eq!(
                judge.settle(Err(ServerFnError::new(crate::execution::CONFLICT))),
                None
            );
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"impact-scope-objection-1-error\" role=\"alert\">{CONFLICT_TEXT}</p></li>"
            )),
            "{html}"
        );
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(
            !html.contains("-recovery"),
            "a conflict has no recovery: {html}"
        );
    }

    #[test]
    fn an_unknown_judgment_survives_the_form_closing_and_a_reload_and_resends_the_exact_request() {
        let mut dom = VirtualDom::new_with_props(
            ObjectionHarness,
            ObjectionHarnessProps {
                objection: reviewing(1),
            },
        );
        let probe = probe(&mut dom);
        let judge = dom.in_runtime(|| *probe.judge.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = judge.retry;
            let sent = retry.write().submit(2, |version| JudgeScopeObjectionWire {
                command_id: Uuid::nil(),
                topic_id: topic(),
                objection: 1,
                version,
                judgment: ScopeJudgmentWire::Accept,
                reason: "Pilot needs operators".into(),
            });
            judge.sending();
            assert_eq!(judge.settle(Err(offline())), None);
            // The viewer stops being a party and reloads.
            let mut may_judge = probe.may_judge;
            may_judge.set(false);
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        assert!(sent.is_some());
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        let id = "impact-scope-objection-1";
        assert_in_order(
            &html,
            &[
                &format!("<p>{NOT_PARTY}</p>"),
                &format!("<p id=\"{id}-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!(
                    "<p id=\"{id}-recovery-reason\">{}</p>",
                    JUDGE_RECOVERY.reason
                ),
                &format!("<button id=\"{id}-recovery\" type=\"button\""),
                &format!("aria-describedby=\"{id}-recovery-reason\""),
                "Submit judgment again to confirm</button>",
            ],
        );
        assert!(!html.contains("<form"), "{html}");
        dom.in_runtime(|| {
            assert_eq!(judge.recover(), sent, "the exact retained request");
            let mut may_judge = probe.may_judge;
            may_judge.set(true);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        // While the recovery is in flight the form stays hidden and the
        // recovery is disabled.
        assert!(html.contains("Confirming judgment…"), "{html}");
        assert!(!html.contains("<form"), "{html}");
        dom.in_runtime(|| {
            let result = judge.settle(Ok(ScopeObjectionResultWire {
                objection: 1,
                version: 3,
                outcome: Some(ScopeOutcomeWire::Accepted),
                cursor: "c".into(),
            }));
            assert!(result.is_some());
            judge.report(true, judged_text(&result.unwrap(), "consultant"));
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-recovery"), "{html}");
        assert!(html.contains("<p id=\"impact-scope-objection-1-result\" role=\"status\" tabindex=\"-1\">Judgment recorded. The objection is accepted: consultant is now a related member.</p>"), "{html}");
    }

    #[test]
    fn an_unknown_objection_keeps_its_recovery_outside_the_form_until_a_conflict_and_a_reload() {
        let mut data = scope(vec![]);
        data.viewer_may_raise = true;
        let mut dom =
            VirtualDom::new_with_props(SectionHarness, SectionHarnessProps { scope: data });
        let probe = probe(&mut dom);
        let raise = dom.in_runtime(|| *probe.raise.peek()).expect("mounted");
        let sent = dom.in_runtime(|| {
            let mut retry = raise.retry;
            let sent = retry.write().submit(0, |_| RaiseScopeObjectionWire {
                command_id: Uuid::nil(),
                topic_id: topic(),
                impact: "My team runs the rollout".into(),
                reason: "I operate the scripts".into(),
            });
            raise.sending();
            assert_eq!(raise.settle(Err(offline())), None);
            let mut reload = probe.reload;
            reload += 1;
            sent
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert_in_order(
            &html,
            &[
                "<ul id=\"impact-scope-related\">",
                &format!("<p id=\"scope-objection-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
                &format!("<p id=\"scope-objection-recovery-reason\">{}</p>", RAISE_RECOVERY.reason),
                "<button id=\"scope-objection-recovery\" type=\"button\"",
                "Submit objection again to confirm</button>",
                "Participation objections</h3>",
            ],
        );
        assert!(
            !html.contains("<form"),
            "the form is hidden meanwhile: {html}"
        );
        dom.in_runtime(|| {
            let retry = raise.retry;
            assert_eq!(
                retry.read().request,
                sent,
                "a reload keeps the exact request"
            );
            assert_eq!(raise.recover(), sent);
            assert_eq!(
                raise.settle(Err(ServerFnError::new(crate::execution::CONFLICT))),
                None
            );
            assert!(retry.read().conflicted);
        });
        settle_dom(&mut dom);
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&format!(
                "<p id=\"scope-objection-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
            )),
            "{html}"
        );
        assert!(!html.contains("scope-objection-recovery"), "{html}");
    }

    #[test]
    fn only_a_reload_after_a_conflict_starts_a_new_objection_command() {
        let mut data = scope(vec![]);
        data.viewer_may_raise = true;
        let mut dom =
            VirtualDom::new_with_props(SectionHarness, SectionHarnessProps { scope: data });
        let probe = probe(&mut dom);
        let raise = dom.in_runtime(|| *probe.raise.peek()).expect("mounted");
        let request = |reason: &str| RaiseScopeObjectionWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            impact: "Impact".into(),
            reason: reason.into(),
        };
        let first = dom.in_runtime(|| {
            let mut retry = raise.retry;
            let first = retry.write().submit(0, |_| request("R")).expect("sent");
            assert_eq!(
                raise.settle(Err(ServerFnError::new(crate::execution::CONFLICT))),
                None
            );
            first
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            // Without a reload the same input keeps its command id.
            let mut retry = raise.retry;
            let again = retry.write().submit(0, |_| request("R")).expect("sent");
            assert_eq!(again, first);
            assert_eq!(
                raise.settle(Err(ServerFnError::new(crate::execution::CONFLICT))),
                None
            );
            let mut reload = probe.reload;
            reload += 1;
        });
        settle_dom(&mut dom);
        dom.in_runtime(|| {
            let mut retry = raise.retry;
            assert_eq!(
                retry.read().request,
                None,
                "the reload forgot the conflicted command"
            );
            let fresh = retry.write().submit(0, |_| request("R")).expect("sent");
            assert_ne!(fresh.command_id, first.command_id);
        });
    }

    #[test]
    fn client_validation_uses_the_server_limits_and_wording() {
        let raise = |impact: &str, reason: &str| {
            validate_raise(&Fields::from([
                (IMPACT.into(), impact.into()),
                (REASON.into(), reason.into()),
            ]))
        };
        assert_eq!(
            raise("  Runs\nthe rollout ", " Operates "),
            Ok(RaiseInput {
                impact: "Runs\nthe rollout".into(),
                reason: "Operates".into()
            })
        );
        let long = "x".repeat(1001);
        assert_eq!(
            raise(" ", &long),
            Err(Fields::from([
                (
                    IMPACT.into(),
                    "Describe how the decision affects you.".into()
                ),
                (
                    REASON.into(),
                    "Keep the reason to 1000 characters or fewer.".into()
                ),
            ]))
        );
        assert_eq!(
            raise("Bell\u{7}", ""),
            Err(Fields::from([
                (
                    IMPACT.into(),
                    "Remove control characters from the impact.".into()
                ),
                (
                    REASON.into(),
                    "Explain why you should take part in the decision.".into()
                ),
            ]))
        );
        assert_eq!(
            raise(&long, "Tab\tinside"),
            Err(Fields::from([
                (
                    IMPACT.into(),
                    "Keep the impact to 1000 characters or fewer.".into()
                ),
                (
                    REASON.into(),
                    "Remove control characters from the reason.".into()
                ),
            ]))
        );
        assert!(raise(&"x".repeat(1000), &"y".repeat(1000)).is_ok());

        let judge = |judgment: Option<&str>, reason: &str| {
            let mut fields = Fields::from([(JUDGE_REASON.into(), reason.into())]);
            if let Some(judgment) = judgment {
                fields.insert(JUDGMENT.into(), judgment.into());
            }
            validate_judgment(&fields)
        };
        assert_eq!(
            judge(Some("reject"), " Too wide\nalready "),
            Ok((ScopeJudgmentWire::Reject, "Too wide\nalready".into()))
        );
        assert_eq!(
            judge(Some("accept"), "Ok"),
            Ok((ScopeJudgmentWire::Accept, "Ok".into()))
        );
        assert_eq!(
            judge(None, ""),
            Err(Fields::from([
                (JUDGMENT.into(), "Choose Accept or Reject.".into()),
                (
                    JUDGE_REASON.into(),
                    "Give a reason for your judgment.".into()
                ),
            ]))
        );
        assert_eq!(
            judge(Some("maintain"), "\u{1b}"),
            Err(Fields::from([
                (JUDGMENT.into(), "Choose Accept or Reject.".into()),
                (
                    JUDGE_REASON.into(),
                    "Remove control characters from the reason.".into()
                ),
            ]))
        );
        assert_eq!(
            judge(Some("accept"), &long),
            Err(Fields::from([(
                JUDGE_REASON.into(),
                "Keep the reason to 1000 characters or fewer.".into()
            )]))
        );
    }
}
