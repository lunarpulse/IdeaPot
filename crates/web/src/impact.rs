// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-09 impact review: the changes with a recorded cause in one topic, newest
//! first, each followed by what it affects, and the topic's participation
//! scope. The only commands are the participation-scope objection and its
//! judgments (`crate::scope_objection`); everything else renders only what
//! exists in the viewer's authorized read.
use crate::execution::{kind as judgment_kind, reversibility_text, state_attr, state_text};
use crate::reconsideration::ReconsiderationRecords;
use crate::workbench::{utc, utc_date};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::impact::*;
use ideapot_wire::{ChangeKind, JudgmentRequestEffectWire, RoundStatusWire};

/// Only these change a cause, an affected record or the viewer's own check.
/// `ClientRelay` carries the statement corrections and supersessions,
/// `Artifact` the generated drafts a row's generated-draft parts derive from
/// and `Concept` the meaning corrections that are a row's cause.
const IMPACT_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Claim,
    ChangeKind::Agreement,
    ChangeKind::Understanding,
    ChangeKind::Execution,
    ChangeKind::ParticipationScope,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
];

/// The minimum of the next read and whether it came from a live change: a
/// confirmed command's cursor until a later live change replaces the
/// minimum it was confirmed under, so the read after a command reflects it.
pub(crate) fn read_minimum(
    live: Option<String>,
    committed: Option<(Option<String>, String)>,
) -> (Option<String>, bool) {
    match committed {
        Some((under, cursor)) if under == live => (Some(cursor), false),
        _ => {
            let from_live = live.is_some();
            (live, from_live)
        }
    }
}

/// The label of every S-09 link on other screens and in attention items.
pub(crate) const REVIEW_IMPACT: &str = "Review the impact (S-09)";
const RECORDED_ARTIFACT_IMPACT: &str = "Recorded artifact impact";
const IMPORT_PART_UNDETERMINED: &str = "Affected part: undetermined";
const GENERATED_DRAFTS: &str = "Generated artifact drafts";
const GENERATED_DRAFTS_UNAVAILABLE: &str =
    "Impact assessment is unavailable for generated artifact drafts.";
const OPEN_DRAFT: &str = "Open artifact draft (S-10)";
/// The way from a concept correction's row to the meaning on the concepts
/// screen.
const OPEN_CONCEPT: &str = "Open concept (S-06)";

/// The S-09 screen head of a topic; other screens link here.
pub(crate) fn impact_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/impact")
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ImpactReviewService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ImpactReviewService::new(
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

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_impact_review(topic_id: String) -> Result<ImpactReviewWire, ServerFnError> {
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
pub async fn read_impact_review_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ImpactReviewWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

// ── Wording ────────────────────────────────────────────────────────────────

const SCOPE: &str = "Changes with a recorded cause in this topic, newest first, each followed by what it affects. You see only what your access allows; other members' understanding checks are never shown.";
const UNCAUSED: &str = "Topic changes without a recorded cause (purpose, key questions, members and relatedness) also make earlier statements and understanding checks not current. They are not listed here.";
const EMPTY: &str = "No changes with a recorded cause in this topic yet. Material revisions, withdrawals and lost original locations, corrected claims, invariant revisions and premise changes appear here.";

fn kind_attr(kind: ImpactCauseKindWire) -> &'static str {
    match kind {
        ImpactCauseKindWire::MaterialRevised => "material_revised",
        ImpactCauseKindWire::MaterialWithdrawn => "material_withdrawn",
        ImpactCauseKindWire::MaterialAccessLost => "material_access_lost",
        ImpactCauseKindWire::ClaimCorrected => "claim_corrected",
        ImpactCauseKindWire::InvariantRevised => "invariant_revised",
        ImpactCauseKindWire::PremiseChanged => "premise_changed",
        ImpactCauseKindWire::ParticipationScopeAccepted => "participation_scope_accepted",
        ImpactCauseKindWire::ClientStatementRecorded => "client_statement_recorded",
        ImpactCauseKindWire::ClientReviewRecorded => "client_review_recorded",
        ImpactCauseKindWire::ConceptCorrected => "concept_corrected",
        ImpactCauseKindWire::Unverified => "unverified",
    }
}

fn kinds_attr(kinds: &[ImpactCauseKindWire]) -> String {
    kinds
        .iter()
        .map(|kind| kind_attr(*kind))
        .collect::<Vec<_>>()
        .join(" ")
}

fn heading(change: &ImpactChangeWire) -> String {
    match change.topic_versions.last() {
        Some(last) if change.topic_versions.len() >= 2 => {
            format!("Change at Topic v{}–v{last}", change.topic_version)
        }
        _ => format!("Change at Topic v{}", change.topic_version),
    }
}

fn agreed_by(agreement: &ImpactAgreementWire) -> Option<String> {
    (agreement.outcome == ImpactAgreementOutcomeWire::Agreement)
        .then(|| format!("Agreed by: {}", agreement.agreed_by.join(", ")))
}

/// The agreement now, at the current topic version.
fn new_agreement_text(agreement: &ImpactAgreementWire) -> String {
    let (w, n) = (agreement.wording_version, agreement.topic_version);
    match agreement.outcome {
        ImpactAgreementOutcomeWire::Agreement => {
            format!("New agreement: every related member agreed on decision wording v{w} at Topic v{n}.")
        }
        ImpactAgreementOutcomeWire::NoAgreement => format!(
            "No agreement at Topic v{n} yet: {} of {} related members agreed on decision wording v{w}.",
            agreement.agree, agreement.related
        ),
        ImpactAgreementOutcomeWire::TooFewRelatedMembers => format!(
            "No agreement at Topic v{n} yet: a decision needs at least two related members."
        ),
    }
}

/// The agreement just before a change, at the topic version before it.
fn past_agreement_text(agreement: &ImpactAgreementWire) -> String {
    let (w, b) = (agreement.wording_version, agreement.topic_version);
    match agreement.outcome {
        ImpactAgreementOutcomeWire::Agreement => format!(
            "Past agreement: every related member agreed on decision wording v{w} at Topic v{b}. It does not count after this change."
        ),
        ImpactAgreementOutcomeWire::NoAgreement => format!(
            "Before this change there was no agreement on decision wording v{w} at Topic v{b}: {} of {} related members agreed.",
            agreement.agree, agreement.related
        ),
        ImpactAgreementOutcomeWire::TooFewRelatedMembers => format!(
            "Before this change there was no agreement on decision wording v{w} at Topic v{b}: a decision needs at least two related members."
        ),
    }
}

fn current_official_text(official: Option<&ImpactOfficialRecordWire>) -> String {
    match official {
        Some(record) => format!(
            "Current official version {}: decision wording v{}, officialized at Topic v{}.",
            record.official_version, record.wording_version, record.topic_version
        ),
        None => "No official content yet.".into(),
    }
}

fn claim_text(claim: &ImpactClaimWire) -> String {
    let role = match claim.role {
        ImpactClaimRoleWire::CitesSource => {
            format!(
                "“{}” — {}. Cites the changed source.",
                claim.claim, claim.state
            )
        }
        ImpactClaimRoleWire::Corrected => format!(
            "“{}” — corrected from {} to {}.",
            claim.claim,
            claim.previous_state.as_deref().unwrap_or("Recorded"),
            claim.state
        ),
        ImpactClaimRoleWire::DependsOnCorrected => format!(
            "“{}” — {}. Depends on the corrected claim.",
            claim.claim, claim.state
        ),
        ImpactClaimRoleWire::Premise => {
            format!("“{}” — {}. Decision premise.", claim.claim, claim.state)
        }
        ImpactClaimRoleWire::PremiseChain => format!(
            "“{}” — {}. In the premise chain of the decision.",
            claim.claim, claim.state
        ),
        ImpactClaimRoleWire::ChangedByClientStatement => format!(
            "“{}” — {}. Marked as changed by the client statement.",
            claim.claim, claim.state
        ),
        ImpactClaimRoleWire::InterpretsClientStatement => format!(
            "“{}” — {}. Interprets the changed client statement.",
            claim.claim, claim.state
        ),
        ImpactClaimRoleWire::ChangedByClientReview => format!(
            "“{}” — {}. Marked as changed by the client's review response.",
            claim.claim, claim.state
        ),
        ImpactClaimRoleWire::LinkedToCorrectedMeaning => format!(
            "“{}” — {}. Linked to the corrected meaning.",
            claim.claim, claim.state
        ),
    };
    match claim.review {
        ImpactClaimReviewWire::ReviewNeeded => format!("{role} Review needed."),
        ImpactClaimReviewWire::ReviewedSince => format!("{role} Reviewed since this change."),
        ImpactClaimReviewWire::NotApplicable => role,
    }
}

fn role_attr(role: ImpactClaimRoleWire) -> &'static str {
    match role {
        ImpactClaimRoleWire::CitesSource => "cites_source",
        ImpactClaimRoleWire::Corrected => "corrected",
        ImpactClaimRoleWire::DependsOnCorrected => "depends_on_corrected",
        ImpactClaimRoleWire::Premise => "premise",
        ImpactClaimRoleWire::PremiseChain => "premise_chain",
        ImpactClaimRoleWire::ChangedByClientStatement => "changed_by_client_statement",
        ImpactClaimRoleWire::InterpretsClientStatement => "interprets_client_statement",
        ImpactClaimRoleWire::ChangedByClientReview => "changed_by_client_review",
        ImpactClaimRoleWire::LinkedToCorrectedMeaning => "linked_to_corrected_meaning",
    }
}

fn status_attr(status: ImpactObjectionStatusWire) -> &'static str {
    match status {
        ImpactObjectionStatusWire::Reviewing => "reviewing",
        ImpactObjectionStatusWire::Accepted => "accepted",
        ImpactObjectionStatusWire::Unresolved => "unresolved",
        ImpactObjectionStatusWire::Rejected => "rejected",
    }
}

fn objection_text(objection: &ImpactObjectionWire) -> String {
    let status = match objection.status {
        ImpactObjectionStatusWire::Reviewing => "under review",
        ImpactObjectionStatusWire::Accepted => "accepted",
        ImpactObjectionStatusWire::Unresolved => "unresolved",
        ImpactObjectionStatusWire::Rejected => "rejected",
    };
    format!(
        "Objection by {} to “{}”: {} — {status}.",
        objection.raised_by, objection.claim, objection.reason
    )
}

fn resolution_text(resolution: &ImpactResolutionWire) -> String {
    let status = match resolution.status {
        ImpactObjectionStatusWire::Reviewing => "Reviewing",
        ImpactObjectionStatusWire::Accepted => "Accepted",
        ImpactObjectionStatusWire::Unresolved => "Unresolved",
        ImpactObjectionStatusWire::Rejected => "Rejected",
    };
    match &resolution.reason {
        Some(reason) => format!("{status} by {}: {reason}.", resolution.resolved_by),
        None => format!(
            "{status} by {}. No reason recorded.",
            resolution.resolved_by
        ),
    }
}

fn understanding_text(understanding: &ImpactUnderstandingWire, topic_version: u64) -> String {
    let again = match understanding.checked_again_at_topic_version {
        Some(again) => format!("You checked again at Topic v{again}."),
        None => format!("Check your understanding again at Topic v{topic_version}."),
    };
    format!(
        "Your understanding check at Topic v{} no longer counts after this change. {again}",
        understanding.checked_at_topic_version
    )
}

fn decision_impact_text(decision: &ImpactDecisionWire, topic_version: u64) -> String {
    let w = decision.wording_version;
    if decision.determined {
        format!("Determined: this change reaches a premise of decision wording v{w}.")
    } else {
        format!("Undetermined: no premise of decision wording v{w} is linked to this change. Statements and understanding checks from before Topic v{topic_version} no longer count because the topic context changed.")
    }
}

fn official_lines(official: &ImpactOfficialWire) -> [String; 3] {
    let now = match (official.current, official.replaced_by) {
        (true, _) => "It is still the current official version.".to_owned(),
        (false, Some(next)) => {
            format!("It is a past official version now; official version {next} replaced it.")
        }
        (false, None) => "It is a past official version now.".to_owned(),
    };
    let impact = if official.determined {
        "Determined: this change reaches a premise of its decision wording."
    } else {
        "Undetermined: no premise of its decision wording is linked to this change."
    };
    [
        format!(
            "Official version {} was the current official content when this change happened: decision wording v{}, officialized at Topic v{}.",
            official.official_version, official.wording_version, official.topic_version
        ),
        now,
        impact.to_owned(),
    ]
}

/// How this change stands to the reconsideration of the affected official version.
fn reconsideration_text(reconsideration: ImpactReconsiderationWire) -> String {
    let r = reconsideration.reconsideration;
    if reconsideration.opened_by_this_change {
        format!("This change opened reconsideration {r}.")
    } else {
        format!("Reconsideration {r} was already open; this change was added to its causes.")
    }
}

/// The holding judgment and whether the current round is pending; "No
/// judgment recorded." only when neither exists (the 5.3 rule).
fn judgment_lines(execution: &ImpactExecutionWire) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(judgment) = execution.held {
        lines.push(format!("Judgment holds: {}.", judgment_kind(judgment)));
    }
    if execution.round_status == RoundStatusWire::Pending {
        lines.push("Judgment pending.".into());
    }
    if lines.is_empty() {
        lines.push("No judgment recorded.".into());
    }
    lines
}

/// The open judgment request of an execution that is not completed.
fn request_text(execution: &ImpactExecutionWire) -> Option<String> {
    let request = execution
        .judgment_request
        .filter(|_| !execution.completed)?;
    let (r, v) = (request.reconsideration, request.official_version);
    Some(match request.effect {
        JudgmentRequestEffectWire::Halted => {
            format!("Halted pending judgment since reconsideration {r} of official version {v}.")
        }
        JudgmentRequestEffectWire::JudgmentNeeded => format!(
            "Judgment needed since reconsideration {r} of official version {v}; reversible, so it may continue."
        ),
    })
}

fn person_text(person: &ImpactPersonWire, topic_version: u64) -> String {
    let mut roles = Vec::new();
    if person.owner {
        roles.push("topic owner and required judge for the affected executions".to_owned());
    }
    if person.related {
        roles.push(format!(
            "related member: statements and understanding checks before Topic v{topic_version} do not count"
        ));
    }
    match person.assignee_of.as_slice() {
        [] => {}
        [number] => roles.push(format!("assignee of Execution {number}")),
        numbers => roles.push(format!(
            "assignee of Executions {}",
            numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
    format!("{} — {}", person.handle, roles.join("; "))
}

// ── Components ─────────────────────────────────────────────────────────────

/// The S-09 route. Mounted only while the route is open, so its live
/// re-reads cost nothing on the topic screen.
#[component]
pub fn ImpactReview(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), IMPACT_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(ImpactReviewWire, String)>);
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
                read_impact_review_reflected(topic_id.clone(), minimum.clone())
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
    // The first successful render consumes a row or participation-scope
    // fragment once; live re-reads never scroll.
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
            if !(target.starts_with("impact-change-v") || target.starts_with("impact-scope")) {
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
                section { id: "impact-review", "data-component": "impact-review", "data-hydrated": "{hydrated}", "aria-labelledby": "impact-review-heading", class: "mt-4",
                    h2 { id: "impact-review-heading", class: "text-display", "Impact review" }
                    p { id: "impact-review-scope", "{SCOPE}" }
                    if denied {
                        p { role: "alert", "Topic unavailable" }
                    } else if let (Some((data, cursor)), Some(topic)) = (snapshot(), topic) {
                        div { "data-reflected-cursor": "{cursor}",
                            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2", onclick: move |_| reload += 1, "Reload impact review" }
                            ImpactRecords { topic_id: topic, data, reload_generation: reload(),
                                oncommitted: move |cursor: String| committed.set(Some((minimum.peek().clone(), cursor)))
                            }
                            if failed {
                                p { role: "alert", "Impact review could not be loaded." }
                                button { r#type: "button", onclick: move |_| resource.restart(), "Retry impact review" }
                            }
                        }
                    } else if failed {
                        p { role: "alert", "Impact review could not be loaded." }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry impact review" }
                    } else {
                        p { role: "status", "Loading impact review…" }
                    }
                }
            }
        }
    }
}

/// `reload_generation` counts explicit reloads; `oncommitted` receives the
/// commit cursor of a confirmed participation-scope command.
#[component]
fn ImpactRecords(
    topic_id: Uuid,
    data: ImpactReviewWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    rsx! {
        p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
        p { id: "impact-review-uncaused", "{UNCAUSED}" }
        if data.generated_drafts_unavailable {
            p { id: "impact-generated-drafts-unavailable", role: "status", "{GENERATED_DRAFTS_UNAVAILABLE}" }
        }
        if let Some(current) = &data.current {
            section { id: "impact-current", "aria-labelledby": "impact-current-heading", class: "mt-5 rounded border border-rule p-5",
                h2 { id: "impact-current-heading", class: "text-doc-h3", "Current decision state" }
                match &current.agreement {
                    Some(agreement) => rsx! {
                        p { id: "impact-current-agreement", "{new_agreement_text(agreement)}" }
                        if let Some(line) = agreed_by(agreement) { p { "{line}" } }
                    },
                    None => rsx! { p { id: "impact-current-agreement", "No decision wording yet." } },
                }
                p { id: "impact-current-official", "{current_official_text(current.official.as_ref())}" }
                a { class: "underline", href: "{crate::topic_links::record_href(topic_id, \"decision\")}", "Open decision and consensus (S-08)" }
            }
        }
        // After the current decision state (or the uncaused line) and before
        // the change rows; always present, whatever the rows.
        crate::scope_objection::ScopeSection { topic_id, scope: data.scope.clone(), reload_generation, oncommitted }
        if data.changes.is_empty() {
            p { id: "impact-review-empty", "{EMPTY}" }
        }
        if !data.changes.is_empty() {
            ol { id: "impact-changes", class: "mt-5 flex flex-col gap-5",
                for change in data.changes.iter() {
                    ChangeRow { key: "{change.topic_version}", topic_id, change: change.clone(), topic_version: data.topic_version }
                }
            }
        }
        if !data.reconsiderations.is_empty() {
            section { id: "impact-reconsideration", "aria-labelledby": "impact-reconsideration-heading", class: "mt-5 rounded border border-rule p-5",
                h2 { id: "impact-reconsideration-heading", class: "text-doc-h3", "Reconsideration" }
                ReconsiderationRecords { prefix: "impact", items: data.reconsiderations.clone(), topic_version: data.topic_version }
                a { class: "underline", href: "{crate::topic_links::record_href(topic_id, \"decision\")}", "Open decision and consensus (S-08)" }
            }
        }
    }
}

/// One source event: cause, then what it affects. Empty parts render
/// nothing, not even their heading.
#[component]
fn ChangeRow(topic_id: Uuid, change: ImpactChangeWire, topic_version: u64) -> Element {
    let id = format!("impact-change-v{}", change.topic_version);
    let t = change.topic_version;
    rsx! {
        li { id: "{id}", "data-change-kinds": "{kinds_attr(&change.kinds)}", class: "rounded border border-rule p-5",
            h2 { class: "text-doc-h3", "{heading(&change)}" }
            ul { id: "{id}-causes", for (index, cause) in change.causes.iter().enumerate() { li { key: "{index}", "{cause}" } } }
            if let Some(reason) = &change.reason { p { id: "{id}-reason", class: "whitespace-pre-wrap", "Reason: {reason}" } }
            if let Some(by) = &change.changed_by { p { id: "{id}-by", "Changed by {by} · {utc(change.recorded_at_micros)}" } }
            if let Some(n) = change.scope_objection {
                a { class: "block underline", href: "#impact-scope-objection-{n}", "{crate::scope_objection::OPEN_OBJECTION}" }
            }
            if let Some(material_id) = change.material_id {
                a { class: "block underline", href: crate::topic_links::record_href(topic_id, format!("material-{material_id}")), "Open the source in the topic workbench" }
            }
            if let Some(statement) = &change.client_statement {
                div { id: "{id}-client-statement",
                    p { "{crate::client_relay::statement_label(statement.kind)}" }
                    blockquote { id: "{id}-client-quote", class: "whitespace-pre-wrap", "{statement.quote}" }
                    p { id: "{id}-client-source", "Said by {statement.speaker} · {crate::client_relay::channel_text(&statement.channel)} · said on {utc_date(statement.source_time_micros)}" }
                    p { id: "{id}-client-recorder", "Recorded by {statement.recorder} at Topic v{statement.topic_version} · {utc(statement.recorded_at_micros)}" }
                    match &statement.revision {
                        None => rsx! {},
                        Some(ImpactClientRevisionWire::Corrected { version: _, reason, corrected_by, corrected_at_micros, previous }) => rsx! {
                            p { id: "{id}-client-correction", "Corrected by {corrected_by} · {utc(*corrected_at_micros)}. Reason: {reason}" }
                            p { "Earlier wording (v{previous.version}):" }
                            blockquote { id: "{id}-client-previous-quote", class: "whitespace-pre-wrap", "{previous.quote}" }
                            p { id: "{id}-client-previous-source", "Said by {previous.speaker} · {crate::client_relay::channel_text(&previous.channel)} · said on {utc_date(previous.source_time_micros)}" }
                        },
                        Some(ImpactClientRevisionWire::Supersedes { statement: earlier, previous }) => rsx! {
                            p { id: "{id}-client-supersedes", "Supersedes client statement {earlier}. What the client said earlier:" }
                            blockquote { id: "{id}-client-previous-quote", class: "whitespace-pre-wrap", "{previous.quote}" }
                            p { id: "{id}-client-previous-source", "Said by {previous.speaker} · {crate::client_relay::channel_text(&previous.channel)} · said on {utc_date(previous.source_time_micros)}" }
                            a { class: "block underline", href: "{crate::client_relay::client_statement_href(topic_id, *earlier)}", "Open statement {earlier} (S-11)" }
                        },
                    }
                    if !statement.targets.is_empty() {
                        h3 { class: "mt-3 font-semibold", "Marked as changed" }
                        ul { id: "{id}-client-targets",
                            for (index, target) in statement.targets.iter().enumerate() { li { key: "{index}", "{crate::client_relay::target_text(target)}" } }
                        }
                    }
                    a { class: "block underline", href: "{crate::client_relay::client_statement_href(topic_id, statement.statement)}", "Open the client statement (S-11)" }
                }
            }
            if let Some(review) = &change.client_review {
                div { id: "{id}-client-review",
                    p { "Client review response (the client's words, verbatim)" }
                    p { id: "{id}-client-review-outcome", "{crate::client_relay::outcome_label(review.outcome, review.official_version)}" }
                    blockquote { id: "{id}-client-review-quote", class: "whitespace-pre-wrap", "{review.quote}" }
                    p { id: "{id}-client-review-source", "Said by {review.speaker} · {crate::client_relay::channel_text(&review.channel)} · said on {utc_date(review.source_time_micros)}" }
                    p { id: "{id}-client-review-recorder", "Recorded by {review.recorder} at Topic v{review.topic_version} · {utc(review.recorded_at_micros)}" }
                    h3 { class: "mt-3 font-semibold", "Marked as changed" }
                    ul { id: "{id}-client-review-targets",
                        for (index, target) in review.targets.iter().enumerate() { li { key: "{index}", "{crate::client_relay::target_text(target)}" } }
                    }
                    a { class: "block underline", href: "{crate::client_relay::client_relay_href(topic_id)}#client-review-{review.review}", "Open the client response (S-11)" }
                }
            }
            if let Some(correction) = &change.concept_correction {
                div { id: "{id}-concept-correction",
                    p { "Concept correction" }
                    p { id: "{id}-concept-correction-meaning", "Concept {correction.concept}, meaning {correction.meaning}: v{correction.previous_version} → v{correction.version}" }
                    if !correction.statements.is_empty() {
                        ul { id: "{id}-concept-correction-statements",
                            for statement in correction.statements.iter() {
                                li { key: "{statement.statement}-{statement.version}", "Client statement {statement.statement} v{statement.version}" }
                            }
                        }
                    }
                    if !correction.dependent_meanings.is_empty() {
                        ul { id: "{id}-concept-correction-dependents",
                            for dependent in correction.dependent_meanings.iter() {
                                li { key: "{dependent.concept}-{dependent.meaning}", "Dependent meaning {dependent.concept}.{dependent.meaning}" }
                            }
                        }
                    }
                    a { id: "{id}-concept-correction-open", class: "block underline", href: "{crate::concept::meaning_href(topic_id, correction.meaning)}", "{OPEN_CONCEPT}" }
                }
            }
            if !change.claims.is_empty() {
                h3 { class: "mt-3 font-semibold", "Affected claims" }
                ul { id: "{id}-claims",
                    for claim in change.claims.iter() {
                        li { key: "{claim.claim_id}", "data-claim-role": role_attr(claim.role),
                            "{claim_text(claim)} "
                            a { class: "underline", href: crate::topic_links::record_href(topic_id, format!("claim-{}", claim.claim_id)), "Open claim" }
                        }
                    }
                }
            }
            if !change.objections.is_empty() {
                h3 { class: "mt-3 font-semibold", "Objections on these claims" }
                ul { id: "{id}-objections",
                    for (index, objection) in change.objections.iter().enumerate() {
                        li { key: "{index}", "data-objection-status": status_attr(objection.status),
                            "{objection_text(objection)}"
                            if let Some(resolution) = &objection.resolution { p { "{resolution_text(resolution)}" } }
                            if objection.made_this_change { p { "Accepting this objection made this change." } }
                        }
                    }
                }
            }
            if let Some(understanding) = &change.my_understanding {
                h3 { class: "mt-3 font-semibold", "Your understanding" }
                p { id: "{id}-my-understanding", "{understanding_text(understanding, topic_version)}" }
                a { class: "underline", href: "{crate::topic_links::record_href(topic_id, \"understanding\")}", "Open understanding and stance (S-07)" }
            }
            if let Some(decision) = &change.decision {
                h3 { class: "mt-3 font-semibold", "Decision" }
                div { id: "{id}-decision",
                    p { id: "{id}-decision-impact", "{decision_impact_text(decision, t)}" }
                    if decision.determined && !decision.premise_changes.is_empty() {
                        ul { for (index, text) in decision.premise_changes.iter().enumerate() { li { key: "{index}", "{text}" } } }
                    }
                    if decision.determined && decision.chain.len() >= 2 {
                        p { "{chain_line(&decision.chain)}" }
                    }
                    p { id: "{id}-past-agreement", "{past_agreement_text(&decision.before)}" }
                    if let Some(line) = agreed_by(&decision.before) { p { "{line}" } }
                }
            }
            if let Some(official) = &change.official {
                h3 { class: "mt-3 font-semibold", "Official content" }
                ul { id: "{id}-official",
                    li { id: "{id}-official-{official.official_version}", "data-official-state": if official.current { "current" } else { "past" },
                        for (index, line) in official_lines(official).into_iter().enumerate() { p { key: "{index}", "{line}" } }
                        if let Some(reconsideration) = official.reconsideration {
                            p { id: "{id}-official-{official.official_version}-reconsideration", "{reconsideration_text(reconsideration)}" }
                        }
                    }
                }
            }
            if !change.executions.is_empty() {
                h3 { class: "mt-3 font-semibold", "Executions" }
                p { "Execution states are separate from agreement and official content." }
                ul { id: "{id}-executions",
                    for execution in change.executions.iter() {
                        li { key: "{execution.number}", id: "{id}-execution-{execution.number}", "data-execution-state": state_attr(execution.state),
                            p { "Execution {execution.number}: {execution.name}" }
                            p { "{state_text(execution.state)}" }
                            if let Some(line) = request_text(execution) {
                                p { id: "{id}-execution-{execution.number}-request", "{line}" }
                            }
                            p { "{reversibility_text(execution.reversibility)}" }
                            for (index, line) in judgment_lines(execution).into_iter().enumerate() { p { key: "{index}", "{line}" } }
                            if execution.completed { p { "Progress: Completed" } }
                            p { "Assignee: {execution.assignee}" }
                            a { class: "underline", href: "/topic/{topic_id}#execution-{execution.number}", "Open execution (S-02)" }
                        }
                    }
                }
            }
            if !change.artifacts.is_empty() {
                h3 { class: "mt-3 font-semibold", "Linked artifacts" }
                ul { id: "{id}-artifacts",
                    for artifact in change.artifacts.iter() {
                        li { key: "{artifact.number}",
                            span { "{RECORDED_ARTIFACT_IMPACT}" }
                            " "
                            span { "Linked artifact {artifact.number}, version {artifact.artifact_version}: marked affected by this change. The artifact itself is unchanged." }
                            " "
                            span { "{IMPORT_PART_UNDETERMINED}" }
                        }
                    }
                }
            }
            if !change.generated_drafts.is_empty() {
                h3 { class: "mt-3 font-semibold", "{GENERATED_DRAFTS}" }
                GeneratedDraftList { topic_id, id: id.clone(), drafts: change.generated_drafts.clone() }
            }
            if !change.people.is_empty() {
                h3 { class: "mt-3 font-semibold", "Affected people" }
                ul { id: "{id}-people",
                    for person in change.people.iter() { li { key: "{person.handle}", "{person_text(person, t)}" } }
                }
            }
        }
    }
}

/// The generated draft parts a recorded change reaches, each with its draft,
/// its part (or `Affected part: undetermined`), its cause and a link to the
/// draft on S-10. S-09 rows and S-06 correction impacts share it; `id` names
/// the list (`{id}-generated-drafts`) and each part.
#[component]
pub(crate) fn GeneratedDraftList(
    topic_id: Uuid,
    id: String,
    drafts: Vec<ideapot_wire::ArtifactImpactWire>,
) -> Element {
    rsx! {
        ul { id: "{id}-generated-drafts",
            for (index, draft) in drafts.iter().enumerate() {
                li { key: "{index}", id: "{id}-generated-draft-{crate::artifacts::draft_slug(&draft.kind, draft.draft_version)}-{crate::artifacts::part_slug(draft.part.as_deref())}", "data-impact-part": if draft.part.is_some() { "determined" } else { "undetermined" },
                    p { "{draft.kind} draft v{draft.draft_version}" }
                    p { "{crate::artifacts::impact_part_text(draft)}" }
                    p { "{crate::artifacts::impact_cause_text(draft)}" }
                    a { class: "underline", href: "/topics/{topic_id}/artifacts#{crate::artifacts::draft_id(&draft.kind, draft.draft_version)}", "{OPEN_DRAFT}" }
                }
            }
        }
    }
}

/// The chain of claims from a decision's premise to the change, as one line.
fn chain_line(path: &[String]) -> String {
    let claims = path
        .iter()
        .map(|claim| format!("“{claim}”"))
        .collect::<Vec<_>>()
        .join(" → ");
    format!("Chain: {claims}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::{ExecutionJudgmentWire, ExecutionStateWire, ReversibilityWire};

    const TOPIC: u128 = 7;

    fn topic() -> Uuid {
        Uuid::from_u128(TOPIC)
    }

    fn agreement(outcome: ImpactAgreementOutcomeWire, topic_version: u64) -> ImpactAgreementWire {
        ImpactAgreementWire {
            wording_version: 1,
            topic_version,
            outcome,
            related: 2,
            agree: if outcome == ImpactAgreementOutcomeWire::Agreement {
                2
            } else {
                1
            },
            agreed_by: if outcome == ImpactAgreementOutcomeWire::Agreement {
                vec!["observer".into(), "owner".into()]
            } else {
                vec![]
            },
        }
    }

    fn bare(topic_version: u64, kind: ImpactCauseKindWire, cause: &str) -> ImpactChangeWire {
        ImpactChangeWire {
            topic_version,
            topic_versions: vec![topic_version],
            recorded_at_micros: 2_000_000,
            kinds: vec![kind],
            causes: vec![cause.into()],
            reason: None,
            changed_by: None,
            material_id: None,
            claims: vec![],
            objections: vec![],
            my_understanding: None,
            decision: None,
            official: None,
            executions: vec![],
            artifacts: vec![],
            generated_drafts: vec![],
            people: vec![],
            scope_objection: None,
            client_statement: None,
            client_review: None,
            concept_correction: None,
        }
    }

    fn claim(
        id: u128,
        role: ImpactClaimRoleWire,
        review: ImpactClaimReviewWire,
    ) -> ImpactClaimWire {
        ImpactClaimWire {
            claim_id: Uuid::from_u128(id),
            claim: format!("Claim {id}"),
            state: "Verified fact".into(),
            previous_state: (role == ImpactClaimRoleWire::Corrected)
                .then(|| "Conditional assumption".into()),
            role,
            review,
        }
    }

    fn objection(
        status: ImpactObjectionStatusWire,
        resolution: Option<(ImpactObjectionStatusWire, Option<&str>)>,
        made_this_change: bool,
    ) -> ImpactObjectionWire {
        ImpactObjectionWire {
            claim_id: Uuid::from_u128(20),
            claim: "Claim 20".into(),
            raised_by: "a former member".into(),
            reason: format!("Reason {}", status_attr(status)),
            status,
            resolution: resolution.map(|(status, reason)| ImpactResolutionWire {
                status,
                resolved_by: "owner".into(),
                reason: reason.map(Into::into),
            }),
            made_this_change,
        }
    }

    fn execution(
        number: u64,
        state: ExecutionStateWire,
        reversibility: ReversibilityWire,
        round_status: RoundStatusWire,
        held: Option<ExecutionJudgmentWire>,
        completed: bool,
    ) -> ImpactExecutionWire {
        ImpactExecutionWire {
            number,
            name: format!("Rollout {number}"),
            assignee: "observer".into(),
            state,
            reversibility,
            treated_as_irreversible: reversibility != ReversibilityWire::Reversible,
            round_status,
            held,
            completed,
            judgment_request: None,
        }
    }

    fn person(handle: &str, owner: bool, related: bool, assignee_of: Vec<u64>) -> ImpactPersonWire {
        ImpactPersonWire {
            handle: handle.into(),
            owner,
            related,
            assignee_of,
        }
    }

    /// Every part of a row is present.
    fn full(topic_version: u64) -> ImpactChangeWire {
        let mut change = bare(
            topic_version,
            ImpactCauseKindWire::MaterialRevised,
            "“Pilot log” changed from v1 to v2.",
        );
        change.topic_versions = vec![topic_version, topic_version + 1];
        change.kinds = vec![
            ImpactCauseKindWire::MaterialRevised,
            ImpactCauseKindWire::PremiseChanged,
        ];
        change
            .causes
            .push("Premise changed — review needed: “Pilot log” changed.".into());
        change.reason = Some("Second team dropped".into());
        change.changed_by = Some("owner".into());
        change.material_id = Some(Uuid::from_u128(30));
        change.claims = vec![
            claim(
                10,
                ImpactClaimRoleWire::CitesSource,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
            claim(
                11,
                ImpactClaimRoleWire::Corrected,
                ImpactClaimReviewWire::NotApplicable,
            ),
            claim(
                12,
                ImpactClaimRoleWire::DependsOnCorrected,
                ImpactClaimReviewWire::ReviewedSince,
            ),
            claim(
                13,
                ImpactClaimRoleWire::Premise,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
            claim(
                14,
                ImpactClaimRoleWire::PremiseChain,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
        ];
        change.objections = vec![
            objection(ImpactObjectionStatusWire::Reviewing, None, false),
            objection(
                ImpactObjectionStatusWire::Accepted,
                Some((ImpactObjectionStatusWire::Accepted, Some("Audit found it"))),
                true,
            ),
            objection(
                ImpactObjectionStatusWire::Unresolved,
                Some((ImpactObjectionStatusWire::Unresolved, None)),
                false,
            ),
            objection(
                ImpactObjectionStatusWire::Rejected,
                Some((ImpactObjectionStatusWire::Rejected, Some("Not supported"))),
                false,
            ),
        ];
        change.my_understanding = Some(ImpactUnderstandingWire {
            checked_at_topic_version: topic_version - 1,
            checked_again_at_topic_version: None,
        });
        change.decision = Some(ImpactDecisionWire {
            wording_version: 1,
            determined: true,
            premise_changes: vec!["Premise changed — review needed: “Pilot log” changed.".into()],
            chain: vec![
                "Most decisions are written down".into(),
                "Teams keep notes".into(),
            ],
            before: agreement(ImpactAgreementOutcomeWire::Agreement, topic_version - 1),
        });
        change.official = Some(ImpactOfficialWire {
            official_version: 1,
            wording_version: 1,
            topic_version: topic_version - 1,
            current: true,
            replaced_by: None,
            determined: true,
            reconsideration: None,
        });
        change.executions = vec![
            execution(
                1,
                ExecutionStateWire::NotJudged,
                ReversibilityWire::Irreversible,
                RoundStatusWire::NotStated,
                None,
                false,
            ),
            execution(
                2,
                ExecutionStateWire::Maintained,
                ReversibilityWire::Reversible,
                RoundStatusWire::NotStated,
                Some(ExecutionJudgmentWire::Maintain),
                true,
            ),
            execution(
                3,
                ExecutionStateWire::NotJudged,
                ReversibilityWire::Unclassified,
                RoundStatusWire::Pending,
                None,
                false,
            ),
        ];
        change.artifacts = vec![ImpactArtifactWire {
            number: 1,
            artifact_version: 1,
        }];
        change.people = vec![
            person("observer", false, true, vec![1, 3]),
            person("owner", true, true, vec![]),
            person("solo", false, false, vec![2]),
        ];
        change
    }

    fn review(
        current: Option<ImpactCurrentWire>,
        changes: Vec<ImpactChangeWire>,
    ) -> ImpactReviewWire {
        ImpactReviewWire {
            schema_version: 1,
            topic_version: 9,
            read_at_micros: 1_000_000,
            current,
            changes,
            reconsiderations: vec![],
            scope: empty_scope(),
            generated_drafts_unavailable: false,
        }
    }

    #[component]
    fn RecordsHarness(data: ImpactReviewWire) -> Element {
        rsx! { ImpactRecords { topic_id: topic(), data, reload_generation: 0, oncommitted: move |_| {} } }
    }

    fn render(data: ImpactReviewWire) -> String {
        let mut dom = VirtualDom::new_with_props(RecordsHarness, RecordsHarnessProps { data });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn current(official: bool) -> ImpactCurrentWire {
        ImpactCurrentWire {
            agreement: Some(agreement(ImpactAgreementOutcomeWire::NoAgreement, 9)),
            official: official.then_some(ImpactOfficialRecordWire {
                official_version: 2,
                wording_version: 1,
                topic_version: 8,
            }),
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

    fn assert_quiet(html: &str) {
        for absent in [
            "<article",
            "role=\"status\"",
            "role=\"alert\"",
            "Reconsideration",
            "Stopped pending",
            "id=\"impact-scope-objection-",
            "<form",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn empty_review_shows_only_the_head_lines() {
        let html = render(review(None, vec![]));
        assert_in_order(
            &html,
            &[
                "Topic v9 · Read at 1970-01-01 00:00:01 UTC",
                &format!("<p id=\"impact-review-uncaused\">{UNCAUSED}</p>"),
                "<section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
                "<p id=\"impact-scope-none\">No participation objections in this topic.</p></section>",
                &format!("<p id=\"impact-review-empty\">{EMPTY}</p>"),
            ],
        );
        for absent in ["impact-current", "impact-changes", "<li"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        // Only the participation scope section has headings.
        assert_eq!(html.matches("<h2").count(), 1, "{html}");
        assert!(html.contains("<h2 id=\"impact-scope-heading\""), "{html}");
        assert_eq!(html.matches("<h3").count(), 2, "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn current_decision_state_shows_new_agreement_and_current_official_version() {
        let mut state = current(true);
        state.agreement = Some(agreement(ImpactAgreementOutcomeWire::Agreement, 9));
        let html = render(review(Some(state), vec![full(5)]));
        assert_in_order(
            &html,
            &[
                "<section id=\"impact-current\" aria-labelledby=\"impact-current-heading\"",
                "<h2 id=\"impact-current-heading\"",
                "Current decision state",
                "<p id=\"impact-current-agreement\">New agreement: every related member agreed on decision wording v1 at Topic v9.</p>",
                "<p>Agreed by: observer, owner</p>",
                "<p id=\"impact-current-official\">Current official version 2: decision wording v1, officialized at Topic v8.</p>",
                "href=\"/topics/00000000-0000-0000-0000-000000000007/decision\"",
                "Open decision and consensus (S-08)",
                "<ol id=\"impact-changes\"",
            ],
        );
        assert!(!html.contains("impact-review-empty"), "{html}");
    }

    #[test]
    fn current_decision_state_covers_no_agreement_too_few_no_wording_and_no_official() {
        let html = render(review(Some(current(false)), vec![full(5)]));
        assert!(html.contains("No agreement at Topic v9 yet: 1 of 2 related members agreed on decision wording v1."), "{html}");
        assert!(
            html.contains("<p id=\"impact-current-official\">No official content yet.</p>"),
            "{html}"
        );
        assert_eq!(
            new_agreement_text(&agreement(
                ImpactAgreementOutcomeWire::TooFewRelatedMembers,
                4
            )),
            "No agreement at Topic v4 yet: a decision needs at least two related members."
        );
        let html = render(review(
            Some(ImpactCurrentWire {
                agreement: None,
                official: None,
            }),
            vec![bare(
                3,
                ImpactCauseKindWire::Unverified,
                "The topic context changed at Topic v3.",
            )],
        ));
        assert!(
            html.contains("<p id=\"impact-current-agreement\">No decision wording yet.</p>"),
            "{html}"
        );
        assert!(!html.contains("Agreed by"), "{html}");
    }

    #[test]
    fn a_full_row_renders_cause_then_every_affected_part_in_order() {
        let html = render(review(Some(current(true)), vec![full(5)]));
        let row = "impact-change-v5";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"material_revised premise_changed\""),
                "Change at Topic v5–v6",
                &format!("<ul id=\"{row}-causes\"><li>“Pilot log” changed from v1 to v2.</li><li>Premise changed — review needed: “Pilot log” changed.</li></ul>"),
                &format!("<p id=\"{row}-reason\""),
                "Reason: Second team dropped",
                &format!("<p id=\"{row}-by\">Changed by owner · 1970-01-01 00:00:02 UTC</p>"),
                "href=\"/topics/00000000-0000-0000-0000-000000000007/evidence#material-00000000-0000-0000-0000-00000000001e\"",
                "Open the source in the topic workbench",
                "Affected claims",
                &format!("<ul id=\"{row}-claims\">"),
                "data-claim-role=\"cites_source\"",
                "“Claim 10” — Verified fact. Cites the changed source. Review needed. ",
                "#claim-00000000-0000-0000-0000-00000000000a\"",
                "Open claim",
                "data-claim-role=\"corrected\"",
                "“Claim 11” — corrected from Conditional assumption to Verified fact. ",
                "data-claim-role=\"depends_on_corrected\"",
                "“Claim 12” — Verified fact. Depends on the corrected claim. Reviewed since this change. ",
                "data-claim-role=\"premise\"",
                "“Claim 13” — Verified fact. Decision premise. Review needed. ",
                "data-claim-role=\"premise_chain\"",
                "“Claim 14” — Verified fact. In the premise chain of the decision. Review needed. ",
                "Objections on these claims",
                &format!("<ul id=\"{row}-objections\">"),
                "data-objection-status=\"reviewing\"",
                "Objection by a former member to “Claim 20”: Reason reviewing — under review.",
                "data-objection-status=\"accepted\"",
                "— accepted.",
                "<p>Accepted by owner: Audit found it.</p>",
                "<p>Accepting this objection made this change.</p>",
                "data-objection-status=\"unresolved\"",
                "— unresolved.",
                "<p>Unresolved by owner. No reason recorded.</p>",
                "data-objection-status=\"rejected\"",
                "— rejected.",
                "<p>Rejected by owner: Not supported.</p>",
                "Your understanding",
                &format!("<p id=\"{row}-my-understanding\">Your understanding check at Topic v4 no longer counts after this change. Check your understanding again at Topic v9.</p>"),
                "/topics/00000000-0000-0000-0000-000000000007/understanding\"",
                "Open understanding and stance (S-07)",
                "<h3",
                "Decision",
                &format!("<div id=\"{row}-decision\">"),
                &format!("<p id=\"{row}-decision-impact\">Determined: this change reaches a premise of decision wording v1.</p>"),
                "<ul><li>Premise changed — review needed: “Pilot log” changed.</li></ul>",
                "<p>Chain: “Most decisions are written down” → “Teams keep notes”</p>",
                &format!("<p id=\"{row}-past-agreement\">Past agreement: every related member agreed on decision wording v1 at Topic v4. It does not count after this change.</p>"),
                "<p>Agreed by: observer, owner</p>",
                "Official content",
                &format!("<ul id=\"{row}-official\"><li id=\"{row}-official-1\" data-official-state=\"current\">"),
                "Official version 1 was the current official content when this change happened: decision wording v1, officialized at Topic v4.",
                "It is still the current official version.",
                "Determined: this change reaches a premise of its decision wording.",
                "Executions",
                "<p>Execution states are separate from agreement and official content.</p>",
                &format!("<ul id=\"{row}-executions\">"),
                &format!("id=\"{row}-execution-1\" data-execution-state=\"not_judged\""),
                "<p>Execution 1: Rollout 1</p>",
                "<p>Execution state: Not judged</p>",
                "<p>Irreversible</p>",
                "<p>No judgment recorded.</p>",
                "<p>Assignee: observer</p>",
                "#execution-1\"",
                "Open execution (S-02)",
                &format!("id=\"{row}-execution-2\" data-execution-state=\"maintained\""),
                "<p>Execution state: Maintained</p>",
                "<p>Reversible</p>",
                "<p>Judgment holds: Maintain.</p>",
                "<p>Progress: Completed</p>",
                &format!("id=\"{row}-execution-3\""),
                "<p>Unclassified — treated as irreversible</p>",
                "<p>Judgment pending.</p>",
                "Linked artifacts",
                &format!("<ul id=\"{row}-artifacts\"><li><span>Recorded artifact impact</span> <span>Linked artifact 1, version 1: marked affected by this change. The artifact itself is unchanged.</span> <span>Affected part: undetermined</span></li></ul>"),
                "Affected people",
                &format!("<ul id=\"{row}-people\">"),
                "<li>observer — related member: statements and understanding checks before Topic v5 do not count; assignee of Executions 1, 3</li>",
                "<li>owner — topic owner and required judge for the affected executions; related member: statements and understanding checks before Topic v5 do not count</li>",
                "<li>solo — assignee of Execution 2</li>",
            ],
        );
        assert_eq!(html.matches("Progress: Completed").count(), 1, "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn an_open_judgment_request_has_its_own_line_under_the_state() {
        use ideapot_wire::ExecutionJudgmentRequestWire;
        let request = |effect| {
            Some(ExecutionJudgmentRequestWire {
                reconsideration: 2,
                official_version: 1,
                effect,
                topic_version: 5,
                requested_at_micros: 0,
                reconsideration_open: true,
            })
        };
        let mut change = full(5);
        change.executions[0].state = ExecutionStateWire::Halted;
        change.executions[0].judgment_request = request(JudgmentRequestEffectWire::Halted);
        // A completed execution shows no request, whatever the read says.
        change.executions[1].judgment_request = request(JudgmentRequestEffectWire::Halted);
        change.executions[2].reversibility = ReversibilityWire::Reversible;
        change.executions[2].treated_as_irreversible = false;
        change.executions[2].judgment_request = request(JudgmentRequestEffectWire::JudgmentNeeded);
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v5";
        assert_in_order(
            &html,
            &[
                &format!("id=\"{row}-execution-1\" data-execution-state=\"halted\""),
                "<p>Execution 1: Rollout 1</p>",
                "<p>Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.</p>",
                &format!("<p id=\"{row}-execution-1-request\">Halted pending judgment since reconsideration 2 of official version 1.</p>"),
                "<p>Irreversible</p>",
                &format!("id=\"{row}-execution-2\" data-execution-state=\"maintained\""),
                "<p>Progress: Completed</p>",
                &format!("id=\"{row}-execution-3\" data-execution-state=\"not_judged\""),
                "<p>Execution state: Not judged</p>",
                &format!("<p id=\"{row}-execution-3-request\">Judgment needed since reconsideration 2 of official version 1; reversible, so it may continue.</p>"),
                "<p>Reversible</p>",
            ],
        );
        assert!(
            !html.contains(&format!("{row}-execution-2-request")),
            "{html}"
        );
        assert_eq!(html.matches("-request\"").count(), 2, "{html}");
        for word in ["Agree", "Consensus", "Officialized"] {
            for number in [1, 3] {
                let at = html
                    .find(&format!("id=\"{row}-execution-{number}-request\">"))
                    .expect("request line");
                let line = &html[at..at + html[at..].find("</p>").expect("line end")];
                assert!(!line.contains(word), "{word} in {line}");
            }
        }
        assert_quiet(&html);

        // Without a request the row renders as before.
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert!(!html.contains("-request\""), "{html}");
        assert!(!html.contains("Halted pending"), "{html}");
    }

    #[test]
    fn a_row_lists_the_generated_draft_parts_it_reaches_apart_from_imports() {
        let mut row = bare(
            4,
            ImpactCauseKindWire::InvariantRevised,
            "Invariant “Budget cap” was revised to v2",
        );
        row.artifacts = vec![ImpactArtifactWire {
            number: 1,
            artifact_version: 1,
        }];
        let reached = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
            kind: "PRD".into(),
            draft_version: 2,
            official_version: 1,
            generated_topic_version: 3,
            current_topic_version: 4,
            part: part.map(Into::into),
            reconsideration: None,
            cause: "Invariant 1 was revised: version 1 → 2.".into(),
            change_topic_version: Some(4),
        };
        row.generated_drafts = vec![reached(Some("Premises and evidence")), reached(None)];
        let html = render(review(Some(current(false)), vec![row]));
        assert_in_order(
            &html,
            &[
                "Linked artifacts",
                "Recorded artifact impact",
                "Linked artifact 1, version 1: marked affected by this change. The artifact itself is unchanged.",
                "Affected part: undetermined",
                "Generated artifact drafts",
                "<ul id=\"impact-change-v4-generated-drafts\">",
                "PRD draft v2",
                "Affected part: Premises and evidence",
                "Cause: Invariant 1 was revised: version 1 → 2.",
                "href=\"/topics/00000000-0000-0000-0000-000000000007/artifacts#artifact-draft-2\"",
                "Open artifact draft (S-10)",
                "PRD draft v2",
                "Affected part: undetermined",
            ],
        );
        // Without any generated draft the row has no such section.
        let plain = render(review(
            Some(current(false)),
            vec![bare(3, ImpactCauseKindWire::Unverified, "Changed.")],
        ));
        assert!(!plain.contains("Generated artifact drafts"), "{plain}");
        assert!(!plain.contains("Recorded artifact impact"), "{plain}");
    }

    #[test]
    fn one_change_reaching_two_parts_has_unique_ids_and_a_failed_assessment_says_so() {
        let mut row = bare(
            4,
            ImpactCauseKindWire::InvariantRevised,
            "Invariant revised",
        );
        let reached = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
            kind: "PRD".into(),
            draft_version: 2,
            official_version: 1,
            generated_topic_version: 3,
            current_topic_version: 4,
            part: part.map(Into::into),
            reconsideration: None,
            cause: "Cause".into(),
            change_topic_version: Some(4),
        };
        let ux = |part: Option<&str>| ideapot_wire::artifact::ArtifactImpactWire {
            kind: "UX".into(),
            ..reached(part)
        };
        row.generated_drafts = vec![
            reached(Some("Premises and evidence")),
            reached(Some("Open dissent and unresolved points")),
            reached(None),
            ux(Some("Premises and evidence")),
            ux(None),
        ];
        let html = render(review(Some(current(false)), vec![row]));
        let ids: Vec<&str> = html
            .match_indices("id=\"impact-change-v4-generated-draft-")
            .map(|(at, _)| {
                let rest = &html[at + 4..];
                &rest[..rest.find('"').unwrap()]
            })
            .collect();
        assert_eq!(
            ids,
            [
                "impact-change-v4-generated-draft-2-premises-and-evidence",
                "impact-change-v4-generated-draft-2-open-dissent-and-unresolved-points",
                "impact-change-v4-generated-draft-2-undetermined",
                "impact-change-v4-generated-draft-ux-2-premises-and-evidence",
                "impact-change-v4-generated-draft-ux-2-undetermined",
            ],
            "the same number of two kinds is two drafts with two ids"
        );
        // Each row names its own kind and links to its own draft.
        assert_in_order(
            &html,
            &[
                "PRD draft v2",
                "artifacts#artifact-draft-2\"",
                "UX draft v2",
                "artifacts#artifact-draft-ux-2\"",
            ],
        );
        assert!(!html.contains("impact-generated-drafts-unavailable"));
        let mut failed = review(Some(current(false)), vec![]);
        failed.generated_drafts_unavailable = true;
        let html = render(failed);
        assert!(
            html.contains("Impact assessment is unavailable for generated artifact drafts."),
            "{html}"
        );
    }

    #[test]
    fn the_review_wakes_on_relay_and_artifact_changes() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::ClientRelay));
        assert!(IMPACT_KINDS.contains(&ChangeKind::Artifact));
    }

    #[test]
    fn a_minimal_row_has_no_empty_sections_or_headings() {
        let html = render(review(
            Some(current(false)),
            vec![bare(
                3,
                ImpactCauseKindWire::Unverified,
                "The topic context changed at Topic v3.",
            )],
        ));
        assert!(
            html.contains("<li id=\"impact-change-v3\" data-change-kinds=\"unverified\""),
            "{html}"
        );
        assert!(
            html.contains("<h2 class=\"text-doc-h3\">Change at Topic v3</h2>"),
            "{html}"
        );
        assert!(
            html.contains("<li>The topic context changed at Topic v3.</li>"),
            "{html}"
        );
        // The participation scope section has its own headings; the row has none.
        let row = &html[html.find("<li id=\"impact-change-v3\"").expect("row")..];
        assert!(!row.contains("<h3"), "{row}");
        for absent in [
            "#impact-scope-objection-",
            "-reason",
            "-by\"",
            "#material-",
            "-claims",
            "-objections",
            "-my-understanding",
            "-decision",
            "v3-official",
            "data-official-state",
            "-executions",
            "-artifacts",
            "-people",
            "Changed by",
            "Open the source",
            "Agreed by",
        ] {
            assert!(!row.contains(absent), "{absent}: {row}");
        }
        assert_quiet(&html);
    }

    #[test]
    fn rows_keep_their_order_and_every_cause_kind_has_its_attribute() {
        let kinds = [
            (ImpactCauseKindWire::MaterialRevised, "material_revised"),
            (ImpactCauseKindWire::MaterialWithdrawn, "material_withdrawn"),
            (
                ImpactCauseKindWire::MaterialAccessLost,
                "material_access_lost",
            ),
            (ImpactCauseKindWire::ClaimCorrected, "claim_corrected"),
            (ImpactCauseKindWire::InvariantRevised, "invariant_revised"),
            (ImpactCauseKindWire::PremiseChanged, "premise_changed"),
            (
                ImpactCauseKindWire::ParticipationScopeAccepted,
                "participation_scope_accepted",
            ),
            (
                ImpactCauseKindWire::ClientStatementRecorded,
                "client_statement_recorded",
            ),
            (
                ImpactCauseKindWire::ClientReviewRecorded,
                "client_review_recorded",
            ),
            (ImpactCauseKindWire::ConceptCorrected, "concept_corrected"),
            (ImpactCauseKindWire::Unverified, "unverified"),
        ];
        let causes = [
            "“Pilot log” changed from v1 to v2.",
            "“Pilot log” was withdrawn.",
            "“Pilot log” has an unavailable original location.",
            "“Claim” was corrected after an objection: Verified fact → Uncertainty.",
            "Invariant “Keep an audit trail” was revised to v2.",
            "Premise changed — review needed: “Q”, on which decision premise “P” depends, changed from Conditional assumption to Uncertainty at Topic v3.",
            "consultant became a related member after participation objection 1 was accepted by every required party.",
            "Client statement 1 (an answer to question 1) changes the existing context.",
            "Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.",
            "Concept 1, meaning 2 was corrected from v1 to v2.",
            "The topic context changed at Topic v1.",
        ];
        let changes = kinds
            .iter()
            .zip(causes)
            .enumerate()
            .map(|(index, ((kind, _), cause))| bare(10 - index as u64, *kind, cause))
            .collect();
        let html = render(review(Some(current(false)), changes));
        let mut expected = Vec::new();
        for (index, ((_, attr), cause)) in kinds.iter().zip(causes).enumerate() {
            expected.push(format!(
                "<li id=\"impact-change-v{}\" data-change-kinds=\"{attr}\"",
                10 - index
            ));
            expected.push(format!("<li>{cause}</li>"));
        }
        let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
        assert_in_order(&html, &expected);
    }

    #[test]
    fn undetermined_decisions_past_and_replaced_official_versions_and_checked_again() {
        let mut change = full(5);
        if let Some(decision) = &mut change.decision {
            decision.determined = false;
            decision.before = agreement(ImpactAgreementOutcomeWire::NoAgreement, 4);
        }
        if let Some(official) = &mut change.official {
            official.current = false;
            official.replaced_by = Some(2);
            official.determined = false;
        }
        change.my_understanding = Some(ImpactUnderstandingWire {
            checked_at_topic_version: 4,
            checked_again_at_topic_version: Some(7),
        });
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v5";
        for text in [
            format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change. Statements and understanding checks from before Topic v5 no longer count because the topic context changed.</p>"),
            format!("<p id=\"{row}-past-agreement\">Before this change there was no agreement on decision wording v1 at Topic v4: 1 of 2 related members agreed.</p>"),
            format!("<li id=\"{row}-official-1\" data-official-state=\"past\">"),
            "It is a past official version now; official version 2 replaced it.".into(),
            "Undetermined: no premise of its decision wording is linked to this change.".into(),
            "Your understanding check at Topic v4 no longer counts after this change. You checked again at Topic v7.".into(),
        ] {
            assert!(html.contains(&text), "missing {text}: {html}");
        }
        for absent in [
            "Chain:",
            "Determined:",
            "Agreed by",
            "Check your understanding again",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert_eq!(
            past_agreement_text(&agreement(ImpactAgreementOutcomeWire::TooFewRelatedMembers, 4)),
            "Before this change there was no agreement on decision wording v1 at Topic v4: a decision needs at least two related members."
        );
    }

    #[test]
    fn a_determined_decision_with_a_one_claim_chain_shows_no_chain_line() {
        let mut change = full(5);
        if let Some(decision) = &mut change.decision {
            decision.chain.truncate(1);
        }
        let html = render(review(Some(current(true)), vec![change]));
        assert!(html.contains("Determined: this change reaches a premise of decision wording v1."));
        assert!(!html.contains("Chain:"), "{html}");
    }

    #[test]
    fn judgment_lines_follow_the_execution_rule() {
        let held_and_pending = execution(
            1,
            ExecutionStateWire::Stopped,
            ReversibilityWire::Reversible,
            RoundStatusWire::Pending,
            Some(ExecutionJudgmentWire::Stop),
            false,
        );
        assert_eq!(
            judgment_lines(&held_and_pending),
            ["Judgment holds: Stop.", "Judgment pending."]
        );
        for (judgment, text) in [
            (ExecutionJudgmentWire::Restrict, "Judgment holds: Restrict."),
            (ExecutionJudgmentWire::Resume, "Judgment holds: Resume."),
        ] {
            let mut held = held_and_pending.clone();
            held.round_status = RoundStatusWire::NotStated;
            held.held = Some(judgment);
            assert_eq!(judgment_lines(&held), [text]);
        }
    }

    fn reconsideration(number: u64) -> ideapot_wire::agreement::ReconsiderationWire {
        use ideapot_wire::agreement::*;
        ReconsiderationWire {
            reconsideration: number,
            official_version: 1,
            agreed_topic_version: 4,
            opened_topic_version: 5,
            opened_at_micros: 2_000_000,
            status: ReconsiderationStatusWire::Open,
            closed_topic_version: None,
            closed_at_micros: None,
            reofficialized_as: None,
            causes: vec![
                ReconsiderationCauseWire {
                    topic_version: 5,
                    text: "“Pilot log” changed from v1 to v2.".into(),
                    opened: true,
                },
                ReconsiderationCauseWire {
                    topic_version: 7,
                    text: "“Pilot log” was withdrawn.".into(),
                    opened: false,
                },
            ],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: true,
            viewer_confirmed: false,
        }
    }

    #[test]
    fn rows_say_whether_they_opened_the_reconsideration_and_the_section_lists_it() {
        let mut opened = full(5);
        if let Some(official) = &mut opened.official {
            official.reconsideration = Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            });
        }
        let mut added = bare(
            7,
            ImpactCauseKindWire::MaterialWithdrawn,
            "“Pilot log” was withdrawn.",
        );
        added.official = opened.official.map(|official| ImpactOfficialWire {
            reconsideration: Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: false,
            }),
            ..official
        });
        let mut data = review(Some(current(true)), vec![added, opened]);
        data.reconsiderations = vec![reconsideration(1)];
        let html = render(data);
        assert_in_order(
            &html,
            &[
                "<li id=\"impact-change-v7-official-1\"",
                "It is still the current official version.",
                "<p id=\"impact-change-v7-official-1-reconsideration\">Reconsideration 1 was already open; this change was added to its causes.</p></li>",
                "<li id=\"impact-change-v5-official-1\"",
                "Determined: this change reaches a premise of its decision wording.</p>",
                "<p id=\"impact-change-v5-official-1-reconsideration\">This change opened reconsideration 1.</p></li>",
                "</ol><section id=\"impact-reconsideration\" aria-labelledby=\"impact-reconsideration-heading\"",
                "<h2 id=\"impact-reconsideration-heading\" class=\"text-doc-h3\">Reconsideration</h2>",
                "<ol id=\"impact-reconsiderations\"",
                "<li id=\"impact-reconsideration-1\" data-reconsideration-state=\"open\">Reconsideration 1 of official version 1 — open since Topic v5",
                "<li data-opened=\"true\">Opened reconsideration — Topic v5: “Pilot log” changed from v1 to v2.</li>",
                "<li data-opened=\"false\">Added while open — Topic v7: “Pilot log” was withdrawn.</li>",
                "href=\"/topics/00000000-0000-0000-0000-000000000007/decision\"",
                "Open decision and consensus (S-08)</a></section>",
            ],
        );
        for absent in ["<article", "role=\"status\"", "role=\"alert\"", "<form"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn without_reconsiderations_there_is_no_reconsideration_section_or_line() {
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert!(!html.contains("impact-reconsideration"), "{html}");
        assert!(!html.contains("-reconsideration\""), "{html}");
    }

    #[test]
    fn the_only_identifiers_are_the_topic_claims_and_the_visible_material() {
        let html = render(review(Some(current(true)), vec![full(5)]));
        let allowed: Vec<String> = [TOPIC, 10, 11, 12, 13, 14, 30]
            .into_iter()
            .map(|id| Uuid::from_u128(id).to_string())
            .collect();
        let mut rest = html.as_str();
        while let Some(at) = rest.find("00000000-0000-0000-0000-") {
            let id = &rest[at..at + 36];
            assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
            rest = &rest[at + 36..];
        }
        // An objection's claim is addressed by text, never its id.
        assert!(!html.contains(&Uuid::from_u128(20).to_string()), "{html}");
    }

    /// A client statement marked as changing claim 10 and the decision; it
    /// opened reconsideration 1. Claim 12 stands in for a second marked
    /// claim reviewed since.
    fn client_statement_row(topic_version: u64) -> ImpactChangeWire {
        use ideapot_wire::client_relay::{
            ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
            ClientStatementKindWire,
        };
        let mut change = bare(
            topic_version,
            ImpactCauseKindWire::ClientStatementRecorded,
            "Client statement 1 (an answer to question 2) changes the existing context.",
        );
        change.client_statement = Some(ImpactClientStatementWire {
            statement: 1,
            kind: ClientStatementKindWire::Answer,
            question: Some(2),
            quote: "We dropped the second team.\nOnly one team now.".into(),
            speaker: "Ms. Han, client PM".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 86_400_000_000,
            recorder: "consultant".into(),
            topic_version: topic_version - 1,
            recorded_at_micros: 3_000_000,
            targets: vec![
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Claim,
                    version: 1,
                    text: "Claim 10".into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Decision,
                    version: 1,
                    text: "Archive every folder".into(),
                },
            ],
            revision: None,
        });
        change.claims = vec![
            claim(
                10,
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
            claim(
                12,
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::ReviewedSince,
            ),
        ];
        change.decision = Some(ImpactDecisionWire {
            wording_version: 1,
            determined: false,
            premise_changes: vec![],
            chain: vec![],
            before: agreement(ImpactAgreementOutcomeWire::Agreement, topic_version - 1),
        });
        change.official = Some(ImpactOfficialWire {
            official_version: 1,
            wording_version: 1,
            topic_version: topic_version - 1,
            current: true,
            replaced_by: None,
            determined: false,
            reconsideration: Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            }),
        });
        change
    }

    #[test]
    fn a_client_statement_row_shows_the_statement_and_its_marks_and_links_to_s11() {
        let html = render(review(Some(current(true)), vec![client_statement_row(6)]));
        let row = "impact-change-v6";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"client_statement_recorded\""),
                "<h2 class=\"text-doc-h3\">Change at Topic v6</h2>",
                &format!("<ul id=\"{row}-causes\"><li>Client statement 1 (an answer to question 2) changes the existing context.</li></ul>"),
                &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
                &format!("<blockquote id=\"{row}-client-quote\" class=\"whitespace-pre-wrap\">We dropped the second team.\nOnly one team now.</blockquote>"),
                &format!("<p id=\"{row}-client-source\">Said by Ms. Han, client PM · Meeting · said on 1970-01-02 UTC</p>"),
                &format!("<p id=\"{row}-client-recorder\">Recorded by consultant at Topic v5 · 1970-01-01 00:00:03 UTC</p>"),
                "<h3 class=\"mt-3 font-semibold\">Marked as changed</h3>",
                &format!("<ul id=\"{row}-client-targets\"><li>Claim: “Claim 10” (v1)</li><li>Decision wording v1: “Archive every folder”</li></ul>"),
                "<a class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-1\">Open the client statement (S-11)</a></div>",
                "Affected claims",
                "data-claim-role=\"changed_by_client_statement\"",
                "“Claim 10” — Verified fact. Marked as changed by the client statement. Review needed. ",
                "data-claim-role=\"changed_by_client_statement\"",
                "“Claim 12” — Verified fact. Marked as changed by the client statement. Reviewed since this change. ",
                &format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change."),
                "Official content",
                &format!("<p id=\"{row}-official-1-reconsideration\">This change opened reconsideration 1.</p>"),
            ],
        );
        // The recorder did not change anything: no reason, no changed-by line.
        for absent in [
            format!("{row}-reason"),
            format!("{row}-by\""),
            "Changed by".into(),
            "#material-".into(),
        ] {
            assert!(!html.contains(&absent), "{absent}: {html}");
        }
        assert_eq!(html.matches("Open the client statement (S-11)").count(), 1);
        // The only identifiers are the topic's and the marked claims'.
        let allowed: Vec<String> = [TOPIC, 10, 12]
            .into_iter()
            .map(|id| Uuid::from_u128(id).to_string())
            .collect();
        let mut rest = html.as_str();
        while let Some(at) = rest.find("00000000-0000-0000-0000-") {
            let id = &rest[at..at + 36];
            assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
            rest = &rest[at + 36..];
        }
        assert_eq!(
            claim_text(&claim(
                10,
                ImpactClaimRoleWire::ChangedByClientStatement,
                ImpactClaimReviewWire::NotApplicable
            )),
            "“Claim 10” — Verified fact. Marked as changed by the client statement."
        );

        // Other rows have no client statement block.
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert!(!html.contains("-client-statement"), "{html}");
        assert!(!html.contains("Open the client statement"), "{html}");
    }

    #[test]
    fn a_client_opinion_row_says_so_and_carries_the_opinion_label() {
        let mut change = client_statement_row(7);
        change.causes =
            vec!["Client statement 2 (a client opinion) changes the existing context.".into()];
        let statement = change
            .client_statement
            .as_mut()
            .expect("a client statement row");
        statement.statement = 2;
        statement.kind = ideapot_wire::client_relay::ClientStatementKindWire::Opinion;
        statement.question = None;
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v7";
        assert_in_order(
            &html,
            &[
                &format!("<ul id=\"{row}-causes\"><li>Client statement 2 (a client opinion) changes the existing context.</li></ul>"),
                &format!("<div id=\"{row}-client-statement\"><p>Client opinion (client statement, verbatim)</p>"),
                &format!("<blockquote id=\"{row}-client-quote\" class=\"whitespace-pre-wrap\">"),
                "<a class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-2\">Open the client statement (S-11)</a></div>",
            ],
        );
        assert!(
            !html.contains("Client answer (client statement, verbatim)"),
            "{html}"
        );
    }

    fn earlier_wording(version: u64) -> ideapot_wire::client_relay::ClientWordingWire {
        ideapot_wire::client_relay::ClientWordingWire {
            version,
            quote: "We keep both teams.".into(),
            speaker: "Ms. Han".into(),
            channel: ideapot_wire::client_relay::ClientChannelWire::Email,
            source_time_micros: 0,
        }
    }

    #[test]
    fn a_correction_row_shows_the_earlier_wording_the_reason_and_the_interpreting_claims() {
        let mut change = client_statement_row(8);
        change.causes = vec![
            "Client statement 1 (an answer to question 2) was corrected to wording v2.".into(),
        ];
        let statement = change
            .client_statement
            .as_mut()
            .expect("a client statement row");
        statement.revision = Some(ImpactClientRevisionWire::Corrected {
            version: 2,
            reason: "Misheard the team count.".into(),
            corrected_by: "consultant".into(),
            corrected_at_micros: 7_000_000,
            previous: earlier_wording(1),
        });
        // The corrected statement was never marked.
        statement.targets.clear();
        change.claims = vec![
            claim(
                10,
                ImpactClaimRoleWire::InterpretsClientStatement,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
            claim(
                12,
                ImpactClaimRoleWire::InterpretsClientStatement,
                ImpactClaimReviewWire::ReviewedSince,
            ),
        ];
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v8";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"client_statement_recorded\""),
                &format!("<ul id=\"{row}-causes\"><li>Client statement 1 (an answer to question 2) was corrected to wording v2.</li></ul>"),
                &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
                &format!("<blockquote id=\"{row}-client-quote\" class=\"whitespace-pre-wrap\">We dropped the second team.\nOnly one team now.</blockquote>"),
                &format!("<p id=\"{row}-client-recorder\">"),
                &format!("<p id=\"{row}-client-correction\">Corrected by consultant · 1970-01-01 00:00:07 UTC. Reason: Misheard the team count.</p>"),
                "<p>Earlier wording (v1):</p>",
                &format!("<blockquote id=\"{row}-client-previous-quote\" class=\"whitespace-pre-wrap\">We keep both teams.</blockquote>"),
                &format!("<p id=\"{row}-client-previous-source\">Said by Ms. Han · Email · said on 1970-01-01 UTC</p>"),
                "<a class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-statement-1\">Open the client statement (S-11)</a></div>",
                "Affected claims",
                "data-claim-role=\"interprets_client_statement\"",
                "“Claim 10” — Verified fact. Interprets the changed client statement. Review needed. ",
                "data-claim-role=\"interprets_client_statement\"",
                "“Claim 12” — Verified fact. Interprets the changed client statement. Reviewed since this change. ",
            ],
        );
        // No marks: no "Marked as changed" heading or list, and no
        // supersession block.
        for absent in [
            "Marked as changed".to_owned(),
            format!("{row}-client-targets"),
            format!("{row}-client-supersedes"),
        ] {
            assert!(!html.contains(&absent), "{absent}: {html}");
        }
    }

    #[test]
    fn a_supersession_row_shows_what_the_client_said_earlier_and_links_both_statements() {
        let mut change = client_statement_row(9);
        change.causes = vec![
            "Client statement 3 (an answer to question 2) supersedes client statement 1.".into(),
        ];
        let statement = change
            .client_statement
            .as_mut()
            .expect("a client statement row");
        statement.statement = 3;
        statement.revision = Some(ImpactClientRevisionWire::Supersedes {
            statement: 1,
            previous: earlier_wording(2),
        });
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v9";
        let relay = "/topics/00000000-0000-0000-0000-000000000007/client-relay";
        assert_in_order(
            &html,
            &[
                &format!("<div id=\"{row}-client-statement\"><p>Client answer (client statement, verbatim)</p>"),
                &format!("<p id=\"{row}-client-recorder\">"),
                &format!("<p id=\"{row}-client-supersedes\">Supersedes client statement 1. What the client said earlier:</p>"),
                &format!("<blockquote id=\"{row}-client-previous-quote\" class=\"whitespace-pre-wrap\">We keep both teams.</blockquote>"),
                &format!("<p id=\"{row}-client-previous-source\">Said by Ms. Han · Email · said on 1970-01-01 UTC</p>"),
                &format!("<a class=\"block underline\" href=\"{relay}#client-statement-1\">Open statement 1 (S-11)</a>"),
                // The new statement's own marks follow.
                "<h3 class=\"mt-3 font-semibold\">Marked as changed</h3>",
                &format!("<ul id=\"{row}-client-targets\">"),
                &format!("<a class=\"block underline\" href=\"{relay}#client-statement-3\">Open the client statement (S-11)</a></div>"),
            ],
        );
        assert!(
            !html.contains(&format!("{row}-client-correction")),
            "{html}"
        );
        assert_eq!(
            claim_text(&claim(
                10,
                ImpactClaimRoleWire::InterpretsClientStatement,
                ImpactClaimReviewWire::NotApplicable
            )),
            "“Claim 10” — Verified fact. Interprets the changed client statement."
        );
        assert_eq!(
            role_attr(ImpactClaimRoleWire::InterpretsClientStatement),
            "interprets_client_statement"
        );
    }

    /// A change request recorded as client review response 2 to relay 1
    /// about official version 1, marked as changing claim 10 and the
    /// decision; it opened reconsideration 1.
    fn client_review_row(topic_version: u64) -> ImpactChangeWire {
        use ideapot_wire::client_relay::{
            ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
            ClientReviewOutcomeWire,
        };
        let mut change = client_statement_row(topic_version);
        change.kinds = vec![ImpactCauseKindWire::ClientReviewRecorded];
        change.causes = vec!["Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.".into()];
        change.client_statement = None;
        change.client_review = Some(ImpactClientReviewWire {
            review: 2,
            result_relay: 1,
            official_version: 1,
            outcome: ClientReviewOutcomeWire::ChangeRequested,
            quote: "Keep the second team.\nWe need both.".into(),
            speaker: "Ms. Han, client PM".into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: 86_400_000_000,
            recorder: "consultant".into(),
            topic_version: topic_version - 1,
            recorded_at_micros: 3_000_000,
            targets: vec![
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Claim,
                    version: 1,
                    text: "Claim 10".into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Decision,
                    version: 1,
                    text: "Archive every folder".into(),
                },
            ],
        });
        change.claims = vec![
            claim(
                10,
                ImpactClaimRoleWire::ChangedByClientReview,
                ImpactClaimReviewWire::ReviewNeeded,
            ),
            claim(
                12,
                ImpactClaimRoleWire::ChangedByClientReview,
                ImpactClaimReviewWire::ReviewedSince,
            ),
        ];
        change
    }

    #[test]
    fn a_client_review_row_shows_the_response_and_its_marks_and_links_to_s11() {
        let html = render(review(Some(current(true)), vec![client_review_row(6)]));
        let row = "impact-change-v6";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"client_review_recorded\""),
                "<h2 class=\"text-doc-h3\">Change at Topic v6</h2>",
                &format!("<ul id=\"{row}-causes\"><li>Client review response 2 (the client requested changes to official version 1, relay 1) changes the existing context.</li></ul>"),
                &format!("<div id=\"{row}-client-review\"><p>Client review response (the client&#39;s words, verbatim)</p>"),
                &format!("<p id=\"{row}-client-review-outcome\">Client requested changes to official version 1</p>"),
                &format!("<blockquote id=\"{row}-client-review-quote\" class=\"whitespace-pre-wrap\">Keep the second team.\nWe need both.</blockquote>"),
                &format!("<p id=\"{row}-client-review-source\">Said by Ms. Han, client PM · Meeting · said on 1970-01-02 UTC</p>"),
                &format!("<p id=\"{row}-client-review-recorder\">Recorded by consultant at Topic v5 · 1970-01-01 00:00:03 UTC</p>"),
                "<h3 class=\"mt-3 font-semibold\">Marked as changed</h3>",
                &format!("<ul id=\"{row}-client-review-targets\"><li>Claim: “Claim 10” (v1)</li><li>Decision wording v1: “Archive every folder”</li></ul>"),
                "<a class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay#client-review-2\">Open the client response (S-11)</a></div>",
                "Affected claims",
                "data-claim-role=\"changed_by_client_review\"",
                "“Claim 10” — Verified fact. Marked as changed by the client&#39;s review response. Review needed. ",
                "data-claim-role=\"changed_by_client_review\"",
                "“Claim 12” — Verified fact. Marked as changed by the client&#39;s review response. Reviewed since this change. ",
                &format!("<p id=\"{row}-decision-impact\">Undetermined: no premise of decision wording v1 is linked to this change."),
                "Official content",
                &format!("<p id=\"{row}-official-1-reconsideration\">This change opened reconsideration 1.</p>"),
            ],
        );
        // The recorder changed nothing themselves, and the row is not a
        // client statement's.
        for absent in [
            format!("{row}-reason"),
            format!("{row}-by\""),
            "Changed by".into(),
            format!("{row}-client-statement"),
            "Open the client statement".into(),
        ] {
            assert!(!html.contains(&absent), "{absent}: {html}");
        }
        assert_eq!(html.matches("Open the client response (S-11)").count(), 1);
        // The only identifiers are the topic's and the marked claims'.
        let allowed: Vec<String> = [TOPIC, 10, 12]
            .into_iter()
            .map(|id| Uuid::from_u128(id).to_string())
            .collect();
        let mut rest = html.as_str();
        while let Some(at) = rest.find("00000000-0000-0000-0000-") {
            let id = &rest[at..at + 36];
            assert!(allowed.iter().any(|allowed| allowed == id), "{id}: {html}");
            rest = &rest[at + 36..];
        }
        assert_eq!(
            claim_text(&claim(
                10,
                ImpactClaimRoleWire::ChangedByClientReview,
                ImpactClaimReviewWire::NotApplicable
            )),
            "“Claim 10” — Verified fact. Marked as changed by the client's review response."
        );
        assert_eq!(
            role_attr(ImpactClaimRoleWire::ChangedByClientReview),
            "changed_by_client_review"
        );
        // A non-acceptance reads as such; other rows have no response block.
        let mut not_accepted = client_review_row(7);
        if let Some(review) = &mut not_accepted.client_review {
            review.outcome = ideapot_wire::client_relay::ClientReviewOutcomeWire::NotAccepted;
        }
        let html = render(review(Some(current(true)), vec![not_accepted]));
        assert!(html.contains("<p id=\"impact-change-v7-client-review-outcome\">Client did not accept official version 1</p>"), "{html}");
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert!(!html.contains("-client-review"), "{html}");
        assert!(!html.contains("Open the client response"), "{html}");
    }

    #[test]
    fn impact_links_go_to_the_screen_head() {
        assert_eq!(
            impact_href(topic()),
            "/topics/00000000-0000-0000-0000-000000000007/impact"
        );
        assert_eq!(REVIEW_IMPACT, "Review the impact (S-09)");
        let route = crate::Route::ImpactReview {
            topic_id: topic().to_string(),
        };
        assert_eq!(route.to_string(), impact_href(topic()));
    }

    fn empty_scope() -> ideapot_wire::ParticipationScopeWire {
        ideapot_wire::ParticipationScopeWire {
            related: vec![],
            viewer_may_raise: false,
            viewer_open_objection: None,
            objections: vec![],
        }
    }

    #[test]
    fn the_scope_section_sits_after_the_current_state_and_before_the_rows() {
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert_in_order(
            &html,
            &[
                "<p id=\"impact-review-uncaused\"",
                "<section id=\"impact-current\"",
                "</section><section id=\"impact-scope\" aria-labelledby=\"impact-scope-heading\"",
                "<h2 id=\"impact-scope-heading\" class=\"text-doc-h3\">Participation scope</h2>",
                "</section><ol id=\"impact-changes\"",
            ],
        );
        let html = render(review(None, vec![]));
        assert_in_order(
            &html,
            &[
                "<p id=\"impact-review-uncaused\"",
                "</p><section id=\"impact-scope\"",
                "</section><p id=\"impact-review-empty\"",
            ],
        );
    }

    #[test]
    fn an_accepted_participation_objection_row_links_to_the_objection() {
        let mut change = bare(
            8,
            ImpactCauseKindWire::ParticipationScopeAccepted,
            "consultant became a related member after participation objection 2 was accepted by every required party.",
        );
        change.topic_versions = vec![7, 8];
        change.topic_version = 7;
        change.reason = Some("I operate the rollout scripts".into());
        change.scope_objection = Some(2);
        let html = render(review(Some(current(true)), vec![change]));
        let row = "impact-change-v7";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"participation_scope_accepted\""),
                "<li>consultant became a related member after participation objection 2 was accepted by every required party.</li>",
                &format!("<p id=\"{row}-reason\" class=\"whitespace-pre-wrap\">Reason: I operate the rollout scripts</p>"),
                "<a class=\"block underline\" href=\"#impact-scope-objection-2\">Open the participation objection</a>",
            ],
        );
        assert!(!html.contains(&format!("{row}-by")), "{html}");
        // Other rows have no such link.
        let html = render(review(Some(current(true)), vec![full(5)]));
        assert!(!html.contains("Open the participation objection"), "{html}");
    }

    #[test]
    fn participation_objections_wake_the_impact_review() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::ParticipationScope));
    }

    #[test]
    fn concept_corrections_wake_the_impact_review() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::Concept));
    }

    /// A correction of concept 1, meaning 2 from v1 to v2 whose earlier
    /// version was linked to claim 10 (review needed) and client statement 3,
    /// with meaning 4.5 depending on it.
    fn concept_correction_row(topic_version: u64) -> ImpactChangeWire {
        let mut change = bare(
            topic_version,
            ImpactCauseKindWire::ConceptCorrected,
            "Concept 1, meaning 2 was corrected from v1 to v2.",
        );
        change.reason = Some("The first wording missed invoices".into());
        change.changed_by = Some("observer".into());
        change.concept_correction = Some(ImpactConceptCorrectionWire {
            concept: 1,
            meaning: 2,
            previous_version: 1,
            version: 2,
            statements: vec![ImpactCorrectedStatementWire {
                statement: 3,
                version: 1,
            }],
            dependent_meanings: vec![ImpactDependentMeaningWire {
                concept: 4,
                meaning: 5,
            }],
        });
        change.claims = vec![claim(
            10,
            ImpactClaimRoleWire::LinkedToCorrectedMeaning,
            ImpactClaimReviewWire::ReviewNeeded,
        )];
        change
    }

    #[test]
    fn a_concept_correction_row_shows_the_meaning_versions_what_it_reached_and_links_to_s06() {
        let html = render(review(Some(current(true)), vec![concept_correction_row(6)]));
        let row = "impact-change-v6";
        assert_in_order(
            &html,
            &[
                &format!("<li id=\"{row}\" data-change-kinds=\"concept_corrected\""),
                &format!("<ul id=\"{row}-causes\"><li>Concept 1, meaning 2 was corrected from v1 to v2.</li></ul>"),
                &format!("<p id=\"{row}-reason\" class=\"whitespace-pre-wrap\">Reason: The first wording missed invoices</p>"),
                &format!("<p id=\"{row}-by\">Changed by observer · "),
                &format!("<div id=\"{row}-concept-correction\"><p>Concept correction</p>"),
                &format!("<p id=\"{row}-concept-correction-meaning\">Concept 1, meaning 2: v1 → v2</p>"),
                &format!("<ul id=\"{row}-concept-correction-statements\"><li>Client statement 3 v1</li></ul>"),
                &format!("<ul id=\"{row}-concept-correction-dependents\"><li>Dependent meaning 4.5</li></ul>"),
                &format!("<a id=\"{row}-concept-correction-open\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/concepts#meaning-2\">Open concept (S-06)</a></div>"),
                "Affected claims",
                "data-claim-role=\"linked_to_corrected_meaning\"",
                "“Claim 10” — Verified fact. Linked to the corrected meaning. Review needed. ",
            ],
        );
        assert_eq!(html.matches("Open concept (S-06)").count(), 1);
        // The only identifiers are the topic's and the linked claim's.
        let allowed: Vec<String> = [TOPIC, 10]
            .into_iter()
            .map(|id| Uuid::from_u128(id).to_string())
            .collect();
        let mut rest = html.clone();
        for id in &allowed {
            rest = rest.replace(id.as_str(), "");
        }
        assert!(
            !rest.contains("00000000-0000-0000-0000-"),
            "an unexpected identifier: {rest}"
        );
        assert_eq!(
            claim_text(&claim(
                10,
                ImpactClaimRoleWire::LinkedToCorrectedMeaning,
                ImpactClaimReviewWire::NotApplicable
            )),
            "“Claim 10” — Verified fact. Linked to the corrected meaning."
        );
        assert_eq!(
            role_attr(ImpactClaimRoleWire::LinkedToCorrectedMeaning),
            "linked_to_corrected_meaning"
        );
        // Without statements or dependent meanings only the versions and the
        // link show; other rows have no correction block.
        let mut plain = concept_correction_row(7);
        if let Some(correction) = &mut plain.concept_correction {
            correction.statements.clear();
            correction.dependent_meanings.clear();
        }
        let html = render(review(Some(current(true)), vec![plain]));
        assert!(!html.contains("-concept-correction-statements"), "{html}");
        assert!(!html.contains("-concept-correction-dependents"), "{html}");
        assert!(html.contains("Concept 1, meaning 2: v1 → v2"), "{html}");
        let other = render(review(
            Some(current(false)),
            vec![bare(3, ImpactCauseKindWire::Unverified, "Changed.")],
        ));
        assert!(!other.contains("Concept correction"), "{other}");
        assert!(!other.contains("Open concept (S-06)"), "{other}");
    }

    #[test]
    fn the_read_after_a_command_reflects_its_commit_until_a_later_live_change() {
        let live = Some("live-1".to_owned());
        assert_eq!(read_minimum(None, None), (None, false));
        assert_eq!(read_minimum(live.clone(), None), (live.clone(), true));
        // Confirmed under the current live minimum: the commit cursor.
        assert_eq!(
            read_minimum(live.clone(), Some((live.clone(), "commit".into()))),
            (Some("commit".into()), false)
        );
        assert_eq!(
            read_minimum(None, Some((None, "commit".into()))),
            (Some("commit".into()), false)
        );
        // A later live change replaces it.
        assert_eq!(
            read_minimum(Some("live-2".into()), Some((live, "commit".into()))),
            (Some("live-2".into()), true)
        );
    }
}
