// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-02: authorized exploration, explicit contributions, and deterministic summary.
#[cfg(test)]
use crate::claim_record::{
    cited_statement_text, claim_interpretation, client_statement_changes, client_statement_review,
    meaning_correction_review,
};
use crate::claim_record::{claim_title, ClaimsSection};
use crate::context_header::{ContentView, TopicContext};
use crate::controls::{ActionControl, ActionKind, DetailDisclosure, EmptyState};
use crate::i18n::{use_text, Msg};
use crate::relation_form::RelateClaimsForm;
use crate::topic_forms::{ProposeInvariantForm, PurposeForm};
use crate::topic_frame::{TopicFrameState, WorkbenchRead, WorkbenchSnapshot};
use crate::topic_links::TopicLink;
use crate::workspace_nav::Area;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::*;
use std::collections::BTreeMap;

#[cfg(feature = "server")]
fn service(
) -> Result<ideapot_application::services::workbench::TopicWorkbenchService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(
        ideapot_application::services::workbench::TopicWorkbenchService::new(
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
        ),
    )
}

#[cfg(feature = "server")]
pub(crate) async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
pub async fn read_topic_workbench(topic_id: String) -> Result<TopicWorkbenchWire, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read(actor_id, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[component]
fn InvariantHistory(
    topic_id: Uuid,
    invariant_id: Uuid,
    history: Vec<InvariantHistoryWire>,
) -> Element {
    let t = use_text();
    rsx! {
        DetailDisclosure {
            id: format!("invariant-history-{invariant_id}"),
            summary: t.get(Msg::ChangeHistory).into_owned(),
            ol { class: "item-list",
                for change in &history {
                    li { key: "{change.version}",
                        h4 { class: "type-heading", "{t.get(Msg::ChangeVersion(change.version))}" }
                        p { class: "pre-wrap", "{t.get(Msg::ChangeStatement(change.statement.clone()))}" }
                        p { class: "pre-wrap", "{t.get(Msg::InvariantSource(change.source.clone()))}" }
                        p { class: "pre-wrap", "{t.get(Msg::InvariantApplicability(change.applicability.clone()))}" }
                        if let Some(reason) = &change.reason {
                            p { class: "pre-wrap", "{t.get(Msg::ChangeReason(reason.clone()))}" }
                        }
                        p { {t.get(Msg::ChangedBy { who: change.changed_by.clone(), at: utc(change.changed_at_micros) }).into_owned()} }
                        if change.version >= 2 {
                            a { class: "link-control", href: "{crate::impact::impact_href(topic_id)}", "{t.get(Msg::ReviewImpact)}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "server")]
pub async fn read_workbench_material(
    topic_id: String,
    material_id: String,
    version: Option<u64>,
) -> Result<MaterialDetailWire, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let material_id = Uuid::parse_str(&material_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .material(actor_id, topic_id, material_id, version)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A failed workbench read or command as the screen is told: a missing or
/// inaccessible topic is the same coded refusal the topic read gives (so the
/// screen never compares message text), every other failure stays a transient
/// error or a rejection in the server's wording.
#[cfg(feature = "server")]
pub(crate) fn workbench_failure(
    error: ideapot_application::services::workbench::WorkbenchError,
) -> ServerFnError {
    use ideapot_application::services::workbench::WorkbenchError;
    match error {
        WorkbenchError::NotFound => crate::routes::topic_refused("not found"),
        other => ServerFnError::new(other.to_string()),
    }
}
#[server]
pub async fn read_topic_workbench_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<TopicWorkbenchWire>, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(actor_id, topic_id)
        .await
        .map_err(workbench_failure)?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn read_workbench_material_reflected(
    topic_id: String,
    material_id: String,
    version: Option<u64>,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<MaterialDetailWire>, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| ServerFnError::new("not found"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let material_id = Uuid::parse_str(&material_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .material_reflected(actor_id, topic_id, material_id, version)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn submit_workbench(
    request: WorkbenchCommandWire,
) -> Result<WorkbenchResultWire, ServerFnError> {
    let actor = principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::workbench::handle_workbench(
        ideapot_application::WorkbenchCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            access: state
                .topic_access
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            blobs: state
                .blob_store
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            content_store: state
                .topic_content
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            extraction: state
                .extraction
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &actor,
        request,
    )
    .await
    .map_err(workbench_failure)
}

impl crate::command::Command for WorkbenchCommandWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

// Gregorian conversion, including pre-epoch timestamps; no browser-local timezone.
pub(crate) fn utc(micros: i64) -> String {
    let seconds = micros.div_euclid(1_000_000);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        day_seconds / 3600,
        day_seconds / 60 % 60,
        day_seconds % 60
    )
}

/// The first 12 hex digits of a SHA-256 digest; the record's `title` carries the full value.
fn digest_prefix(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

/// `Topic`, `Material`, `Claim` and `Share` change the records; `ClientRelay`
/// changes the client statements a claim can cite and the citations' links;
/// `Concept` corrects the concept meanings a claim is linked to.
const WORKBENCH_KINDS: &[ideapot_wire::ChangeKind] = &[
    ideapot_wire::ChangeKind::Topic,
    ideapot_wire::ChangeKind::Material,
    ideapot_wire::ChangeKind::Claim,
    ideapot_wire::ChangeKind::Share,
    ideapot_wire::ChangeKind::ClientRelay,
    ideapot_wire::ChangeKind::Concept,
];

/// Whether a read was woken by a new client relay or concept change: the
/// latest notification is of one of those kinds and its cursor is the read's
/// new minimum. Only that read waits briefly, so a burst of relay or concept
/// records reaches the server once; reloads, commits and the other kinds
/// read at once. The S-02 topic workbench and official view share this rule.
pub(crate) fn burst_woke(
    previous: Option<&str>,
    minimum: Option<&str>,
    notification: Option<&ideapot_wire::ChangeNotificationWire>,
) -> bool {
    minimum.is_some()
        && minimum != previous
        && notification.is_some_and(|notification| {
            matches!(
                notification.kind,
                ideapot_wire::ChangeKind::ClientRelay | ideapot_wire::ChangeKind::Concept
            ) && Some(notification.cursor.as_str()) == minimum
        })
}

/// The workbench read of the topic frame. It runs in the frame, not in an
/// area, so moving between the topic's screens never reads again; a failed
/// refresh leaves the last applied read in place (see [`WorkbenchRead`]).
pub(crate) fn use_workbench_read(
    topic_id: String,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    workbench_revision: Signal<u64>,
    reload: Signal<u64>,
    mut selected_objection: Signal<Option<Uuid>>,
    mut latch: Signal<crate::topic_frame::FrameLatch>,
) -> WorkbenchRead {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum_cursor = crate::live_updates::use_minimum(Some(topic_id.clone()), WORKBENCH_KINDS);
    // The minimum of the previous read, to tell a new live change from a
    // reload or a commit at the same minimum. Kept outside the render: the
    // resource runs the latest render's closure.
    let previous_minimum = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<String>)));
    let resource = use_resource(use_reactive!(|topic_id| {
        let requested = detail_request();
        let run = latch.write().start_workbench();
        let _revision = workbench_revision();
        let reload = reload();
        let minimum = minimum_cursor();
        let debounce = burst_woke(
            previous_minimum.borrow().as_deref(),
            minimum.as_deref(),
            live.notification.peek().as_ref(),
        );
        *previous_minimum.borrow_mut() = minimum.clone();
        async move {
            #[cfg(feature = "web")]
            if debounce {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            #[cfg(not(feature = "web"))]
            let _ = debounce;
            let refreshed = minimum.is_some();
            let result = crate::live_updates::read_reflected(|| {
                read_topic_workbench_reflected(topic_id.clone(), minimum.clone())
            })
            .await
            .map(|(data, cursor)| {
                if refreshed {
                    live.applied.set(Some(cursor.clone()));
                }
                std::rc::Rc::new(WorkbenchSnapshot {
                    requested,
                    data: std::rc::Rc::new(data),
                    cursor,
                    reload,
                })
            });
            latch.write().workbench_done(run, result.is_ok());
            result
        }
    }));
    let mut state = use_signal(crate::topic_frame::ReadState::default);
    use_effect(move || {
        let response = resource.read();
        let Some(result) = &*response else {
            return;
        };
        if let Ok(snapshot) = result {
            if selected_objection().is_some_and(|id| {
                !snapshot.data.claims.iter().any(|claim| {
                    claim
                        .objections
                        .iter()
                        .any(|objection| objection.objection_id == id)
                })
            }) {
                selected_objection.set(None);
            }
        }
        let mut next = state.peek().clone();
        next.apply(result);
        if *state.peek() != next {
            state.set(next);
        }
    });
    WorkbenchRead {
        resource,
        state,
        latch,
    }
}

/// The mode names of the material forms (the form's accessible name, its
/// disclosure summary and its submit button). The S-02 authoring forms are
/// not modes: they have their own modules on the shared form behaviour.
pub(crate) const REGISTER_MATERIAL: &str = "Register material";
/// The claim and objection states the screens compare against.
pub(crate) const IF_PREMISE: &str = "If premise";
/// The server's tokens of a claim's verification state and contribution form
/// (request values: they are never translated, the forms show catalog labels).
pub(crate) const VERIFIED_FACT: &str = "Verified fact";
pub(crate) const CONDITIONAL_ASSUMPTION: &str = "Conditional assumption";
pub(crate) const UNCERTAINTY: &str = "Uncertainty";
pub(crate) const FORM_CLAIM: &str = "Claim";
pub(crate) const FORM_OPINION: &str = "Opinion";
pub(crate) const FORM_INSIGHT: &str = "Insight";
/// The field names `SERVER_FIELD_ERRORS` ties the claim rules to.
pub(crate) const CLAIM_BODY: &str = "Claim body";
pub(crate) const CONTRIBUTION_FORM: &str = "Contribution form";
pub(crate) const VERIFICATION_STATE: &str = "Verification state";
pub(crate) const CONFIRMATION_CONDITION: &str = "Confirmation condition";
pub(crate) const REVIEW_RESULT: &str = "Review result";
pub(crate) const READABLE_EVIDENCE: &str = "Readable evidence";
/// The field names of the other S-02 forms, and the tokens their choices send.
pub(crate) const PURPOSE: &str = "Purpose";
pub(crate) const CHANGE_REASON: &str = "Change reason";
pub(crate) const STATEMENT: &str = "Statement";
pub(crate) const SOURCE: &str = "Source";
pub(crate) const APPLICABILITY: &str = "Applicability";
pub(crate) const REASON: &str = "Reason";
pub(crate) const KNOWN_REASON: &str = "Known reason";
pub(crate) const RESOLUTION: &str = "Resolution";
pub(crate) const TARGET_CITED_EVIDENCE: &str = "Target cited evidence";
pub(crate) const RELATION_KIND: &str = "Relation kind";
pub(crate) const TO_CLAIM: &str = "To claim";
pub(crate) const RELATION_DEPENDS_ON: &str = "Depends on";
pub(crate) const RELATION_DISPUTES: &str = "Disputes";
pub(crate) const RESOLUTION_ACCEPTED: &str = "Accepted";
pub(crate) const RESOLUTION_UNRESOLVED: &str = "Unresolved";
pub(crate) const RESOLUTION_REJECTED: &str = "Rejected";
/// An objection that cites no evidence of the claim.
pub(crate) const CLAIM_ONLY: &str = "claim-only";
pub(crate) const OBJECTION_REVIEWING: &str = "Reviewing";
pub(crate) const OBJECTION_UNRESOLVED: &str = "Unresolved";

/// Hands an objection to the person's private AI question (the question
/// field takes the focus). The button's wording belongs to the objection form
/// conventions.
#[component]
fn AskAiAboutObjection(
    objection_id: Uuid,
    mut selected_objection: Signal<Option<Uuid>>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "action-control action-control--secondary",
            onclick: move |_| {
                selected_objection.set(Some(objection_id));
                restore_focus("private-ai-question");
            },
            "Ask AI about this objection"
        }
    }
}

/// The evidence and claims screen (`/topics/:topic_id/evidence`): the summary,
/// the claims with their on-demand "Record a claim" form, the relations,
/// invariants and materials, and the less frequent actions at the end.
#[component]
pub(crate) fn EvidenceArea(topic_id: String) -> Element {
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = crate::topic_frame::use_hydrated();
    let read = state.workbench;
    let detail_request = state.detail_request;
    // A rendered detail request is consumed once, by its id: the read that was
    // made for it is drawn and the record is visible, then it scrolls into
    // view. A hidden record (the official view) waits for the view to change.
    // The request is not cleared here (clearing would start one more read, and
    // change the screen's read cursor, for nothing); it is dropped when the
    // screen is left.
    #[cfg(feature = "web")]
    let handled = use_signal(|| None::<u64>);
    #[cfg(feature = "web")]
    use_effect(move || {
        let mut handled = handled;
        // The content view decides whether the record is shown.
        let _ = (context.view)();
        let Some(snapshot) = read.snapshot() else {
            return;
        };
        let Some(request) = snapshot.requested.clone() else {
            return;
        };
        if detail_request.peek().as_ref() != Some(&request)
            || handled.peek().as_ref() == Some(&request.id)
        {
            return;
        }
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(&request.target))
        {
            if crate::section_scroll::is_shown(&element) {
                element.scroll_into_view();
                handled.set(Some(request.id));
            }
        }
    });
    use_drop(move || {
        let mut detail_request = detail_request;
        detail_request.set(None);
    });
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = read.snapshot() else {
        return rsx! { crate::topic_frame::AreaPending {} };
    };
    let official = (context.view)() == ContentView::Official;
    let data = snapshot.data.clone();
    let reload = snapshot.reload;
    rsx! {
        section {
            class: "evidence-area section stack",
            "data-area": "evidence",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{snapshot.cursor}",
            if official {
                crate::official::OfficialContent {
                    key: "official-{topic_id}",
                    topic_id: topic_id.clone(),
                    points: crate::official::open_points(&data),
                    detail_request,
                }
            }
            div { hidden: official,
                EvidenceBody {
                    data,
                    reload,
                    workbench_revision: state.workbench_revision,
                    claim_form: state.claim_form,
                    selected_objection: state.selected_objection,
                    detail_request,
                    online: state.online,
                    onshare: state.share_material,
                }
            }
        }
    }
}

/// What the evidence and claims screen shows for one read of the workbench.
#[component]
pub(crate) fn EvidenceBody(
    data: std::rc::Rc<TopicWorkbenchWire>,
    reload: u64,
    workbench_revision: Signal<u64>,
    claim_form: crate::claim_form::ClaimFormState,
    selected_objection: Signal<Option<Uuid>>,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    online: crate::online_material::OnlineMaterial,
    onshare: Callback<Uuid>,
) -> Element {
    let t = use_text();
    let nothing_recorded = data.claims.is_empty()
        && data.invariants.is_empty()
        && data.relations.is_empty()
        && data.materials.is_empty();
    rsx! {
        crate::context_summary::ContextSummary {
            data: data.clone(),
            current: Area::Evidence,
            related_members: false,
            empty_line: !nothing_recorded,
        }
        if nothing_recorded {
            EmptyState { text: t.get(Msg::EvidenceEmpty).into_owned() }
        }
        ClaimsSection {
            data: data.clone(),
            reload,
            selected_objection,
            claim_form,
            show_list: !nothing_recorded,
        }
        if !nothing_recorded {
            RelationsSection { data: data.clone() }
            InvariantsSection { data: data.clone(), reload }
            MaterialsSection { data: data.clone(), reload, workbench_revision, onshare }
        }
        crate::sharing::ReceivedShares {
            topic_id: data.topic_id,
            workbench_revision,
            onfollow: move |target| detail_request.set(Some(crate::topic_frame::DetailRequest::new(target))),
        }
        crate::online_material::OnlineMaterialCommands { online }
        div { class: "section stack",
            PurposeForm { data: data.clone(), reload_generation: reload }
            ProposeInvariantForm { data: data.clone(), reload_generation: reload }
            WorkbenchForm {
                topic_id: data.topic_id,
                mode: REGISTER_MATERIAL,
                viewed_version: data.purpose_version,
                reload_generation: reload,
                oncommitted: move |_| workbench_revision += 1,
            }
            RelateClaimsForm { data: data.clone(), reload_generation: reload }
        }
    }
}

#[component]
fn RelationsSection(data: std::rc::Rc<TopicWorkbenchWire>) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    rsx! {
        section { "aria-labelledby": "relations-heading", class: "section stack",
            h2 { id: "relations-heading", class: "type-heading", "{t.get(Msg::RelationsHeading)}" }
            if data.relations.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            } else {
                ul { class: "item-list",
                    for relation in &data.relations {
                        li {
                            id: relation_anchor(&relation.kind, relation.claim_id, relation.related_claim_id),
                            class: "focus-target",
                            tabindex: "-1",
                            TopicLink {
                                topic_id: topic.clone(),
                                anchor: format!("claim-{}", relation.claim_id),
                                current: Area::Evidence,
                                "{claim_title(t, &data.claims, relation.claim_id)}"
                            }
                            " {relation.kind} "
                            TopicLink {
                                topic_id: topic.clone(),
                                anchor: format!("claim-{}", relation.related_claim_id),
                                current: Area::Evidence,
                                "{claim_title(t, &data.claims, relation.related_claim_id)}"
                            }
                            " · {relation.status}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn InvariantsSection(data: std::rc::Rc<TopicWorkbenchWire>, reload: u64) -> Element {
    let t = use_text();
    rsx! {
        section { "aria-labelledby": "invariants-heading", class: "section stack",
            h2 { id: "invariants-heading", class: "type-heading", "{t.get(Msg::InvariantsHeading)}" }
            if data.invariants.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            } else {
                ul { class: "item-list",
                    for invariant in &data.invariants {
                        li {
                            key: "{invariant.invariant_id}",
                            id: "invariant-{invariant.invariant_id}",
                            class: "claim-record",
                            tabindex: "-1",
                            p { "{invariant.statement}" }
                            p { class: "claim-record__row", "{invariant.status}" }
                            p { class: "claim-record__row", "{t.get(Msg::InvariantSource(invariant.source.clone()))}" }
                            p { class: "claim-record__row", "{t.get(Msg::InvariantApplicability(invariant.applicability.clone()))}" }
                            InvariantHistory {
                                topic_id: data.topic_id,
                                invariant_id: invariant.invariant_id,
                                history: invariant.history.clone(),
                            }
                            crate::topic_forms::ReviseInvariantForm {
                                data: data.clone(),
                                invariant_id: invariant.invariant_id,
                                reload_generation: reload,
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn MaterialsSection(
    data: std::rc::Rc<TopicWorkbenchWire>,
    reload: u64,
    workbench_revision: Signal<u64>,
    onshare: Callback<Uuid>,
) -> Element {
    let t = use_text();
    rsx! {
        section { "aria-labelledby": "materials-heading", class: "section stack",
            h2 { id: "materials-heading", class: "type-heading", "{t.get(Msg::MaterialsHeading)}" }
            if data.materials.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            if data.inaccessible_evidence_count > 0 {
                p { "{crate::claim_record::inaccessible_line(t, data.inaccessible_evidence_count)}" }
            }
            for material in &data.materials {
                MaterialRecord {
                    key: "{material.material_id}",
                    topic_id: data.topic_id,
                    material: material.clone(),
                    reload_generation: reload,
                    oncommitted: move |_| workbench_revision += 1,
                }
                if material.can_share {
                    ActionControl {
                        id: format!("share-material-{}", material.material_id),
                        label: t.get(Msg::ShareAction).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: {
                            let material_id = material.material_id;
                            move |_| onshare.call(material_id)
                        },
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn Objections(
    data: std::rc::Rc<TopicWorkbenchWire>,
    claim: ClaimWire,
    reload_generation: u64,
    mut selected_objection: Signal<Option<Uuid>>,
    current: Area,
    #[props(default)] readonly: bool,
) -> Element {
    let t = use_text();
    let topic_id = data.topic_id;
    let materials = &data.materials;
    let unknown_reason = || t.get(Msg::NoReasonRecorded).into_owned();
    rsx! {
        section { "aria-labelledby": "objections-heading-{claim.claim_id}", class: "section stack",
            h4 { id: "objections-heading-{claim.claim_id}", class: "type-heading", "{t.get(Msg::ObjectionsHeading)}" }
            if claim.objections.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            for objection in &claim.objections {
                article { key: "{objection.objection_id}", id: "objection-{objection.objection_id}", class: "claim-record", tabindex: "-1",
                    p { {t.get(Msg::ObjectionRaised { status: objection.status.clone(), by: objection.raised_by.clone(), at: utc(objection.raised_at_micros) }).into_owned()} }
                    p { class: "pre-wrap", "{objection.reason}" }
                    AskAiAboutObjection { objection_id: objection.objection_id, selected_objection }
                    if let Some(citation) = &objection.cited_evidence {
                        if let Some(material) = materials.iter().find(|m| m.material_id == citation.material_id) {
                            TopicLink {
                                topic_id: topic_id.to_string(),
                                anchor: format!("material-{}", material.material_id),
                                current,
                                {t.get(Msg::ObjectionTarget { title: material.title.clone(), version: citation.version }).into_owned()}
                            }
                        }
                    }
                    if objection.inaccessible_evidence_count > 0 {
                        p { "{crate::claim_record::inaccessible_line(t, objection.inaccessible_evidence_count)}" }
                    }
                    for position in &objection.positions {
                        p { {t.get(Msg::ObjectionMaintained { member: position.member.clone(), at: utc(position.recorded_at_micros) }).into_owned()} }
                        p { "{position.known_reason.clone().unwrap_or_else(unknown_reason)}" }
                    }
                    for resolution in &objection.resolutions {
                        p { {t.get(Msg::ObjectionResolved { status: resolution.status.clone(), by: resolution.resolved_by.clone(), at: utc(resolution.recorded_at_micros) }).into_owned()} }
                        p { "{resolution.known_reason.clone().unwrap_or_else(unknown_reason)}" }
                    }
                    if let Some(correction) = &objection.correction {
                        p { {t.get(Msg::ObjectionCorrected { previous: correction.previous_state.clone(), state: correction.state.clone(), result: correction.result.clone() }).into_owned()} }
                        a { href: "#claim-history-content-{claim.claim_id}", class: "link-control", "{t.get(Msg::ViewPreviousState)}" }
                    }
                    if !readonly {
                        crate::objection_forms::MaintainObjectionForm {
                            data: data.clone(),
                            objection_id: objection.objection_id,
                            reload_generation,
                        }
                        crate::objection_forms::ResolveObjectionForm {
                            data: data.clone(),
                            objection_id: objection.objection_id,
                            reload_generation,
                        }
                    }
                }
            }
            if !readonly {
                crate::objection_forms::RaiseObjectionForm {
                    data: data.clone(),
                    claim_id: claim.claim_id,
                    reload_generation,
                }
            }
        }
    }
}

#[component]
fn MaterialRecord(
    topic_id: Uuid,
    material: MaterialWire,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let minimum_cursor = crate::live_updates::use_minimum(
        Some(topic_id.to_string()),
        &[
            ideapot_wire::ChangeKind::Material,
            ideapot_wire::ChangeKind::Share,
        ],
    );
    let mut detail = use_signal(|| None::<MaterialDetailWire>);
    let mut pending = use_signal(|| false);
    let mut error = use_signal(|| false);
    let mut selected = use_signal(|| None::<Option<u64>>);
    let current_version = material.version;
    // The page-level online-material state (absent where a record renders alone).
    let import = try_use_context::<crate::online_material::OnlineMaterial>();
    let material_id = material.material_id;
    let mut material_reload = use_signal(|| 0_u64);
    let mut detail_generation = use_signal(|| 0_u64);
    use_effect(use_reactive!(|current_version| {
        let _ = current_version;
        let generation = *detail_generation.peek() + 1;
        detail_generation.set(generation);
        pending.set(false);
        let minimum = minimum_cursor();
        if let Some(version) = selected() {
            detail.set(None);
            pending.set(true);
            spawn(async move {
                let result = crate::live_updates::read_reflected(|| {
                    read_workbench_material_reflected(
                        topic_id.to_string(),
                        material_id.to_string(),
                        version,
                        minimum.clone(),
                    )
                })
                .await;
                if *detail_generation.peek() != generation {
                    return;
                }
                match result {
                    Ok((value, _)) => {
                        error.set(false);
                        detail.set(Some(value));
                    }
                    Err(_) => {
                        detail.set(None);
                        error.set(true);
                    }
                }
                pending.set(false);
            });
        }
    }));
    let (shown_version, latest_version) =
        detail
            .read()
            .as_ref()
            .map_or((current_version, current_version), |value| {
                (
                    selected().flatten().unwrap_or(value.material.version),
                    current_version.max(value.material.version),
                )
            });
    let shown = detail();
    // The shown version's original and extraction; the current version's while closed.
    let shown_record = shown.as_ref().and_then(|value| {
        value
            .material
            .versions
            .iter()
            .find(|record| record.version == shown_version)
    });
    let (has_original, extraction, extraction_reason) = match shown_record {
        Some(record) => (
            record.has_original,
            record.extraction.clone(),
            record.extraction_reason.clone(),
        ),
        None => (
            material.has_original,
            material.extraction.clone(),
            material.extraction_reason.clone(),
        ),
    };
    let original_version = shown
        .as_ref()
        .map(|_| shown_version)
        .filter(|version| *version != latest_version);
    // An image's version body is the contributor's interpretation, never an extraction.
    let image = OriginalKind::of_channel(&material.channel) == Some(OriginalKind::Image);
    let group_label = if image {
        "Original and interpretation"
    } else {
        "Original and extraction"
    };
    let known_time = material
        .authored_at_micros
        .map(utc_date)
        .unwrap_or_else(|| "Unknown".into());
    rsx! {
        article { id: "material-{material.material_id}", class: "mt-3 rounded border border-rule p-4",
            h3 { class: "font-semibold", "{material.title}" }
            p { "{material.contributor} · Version {material.version} · {utc(material.registered_at_micros)} · {material.audience}" }
            p { "Channel: {material.channel}" }
            if let Some(online) = &material.online {
                div { role: "group", "aria-label": "Online source", class: "mt-3",
                    p { "Source: {online.source}" }
                    p { "Source boundary: {online.boundary}" }
                    p { "Collected at: {utc(online.collected_at_micros)}" }
                    if let Some(kind) = &online.version_kind { p { "Version kind: {kind}" } }
                    if let Some(sha) = &online.sha256 { p { title: "{sha}", "Stored copy SHA-256: {digest_prefix(sha)}…" } }
                    if let Some(issue) = &online.issue {
                        p { "Unconfirmed: {issue}" }
                        p { "Never offered as evidence or AI context." }
                    }
                    if online.can_import_again {
                        if let Some(import) = import {
                            button { r#type: "button", class: "mt-3 rounded border border-rule px-4 py-3", disabled: import.importing(),
                                onclick: move |_| import.import_again(material_id, current_version),
                                if import.fetching() { "Fetching…" } else { "Import again" }
                            }
                        }
                    }
                }
            }
            if let Some(change) = &material.withdrawal {
                p { "Withdrawn by {change.changed_by} on {utc(change.changed_at_micros)}: {change.reason}" }
                a { class: "block underline", href: "{crate::impact::impact_href(topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
            }
            for change in &material.access_losses {
                p { "Original location unavailable (reported by {change.changed_by} on {utc(change.changed_at_micros)}): {change.reason}" }
                a { class: "block underline", href: "{crate::impact::impact_href(topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
            }
            if let Some(digest) = &material.digest {
                p { title: "{digest}", "Digest: {digest_prefix(digest)}…" }
            }
            if let Some(size) = material.size_bytes { p { "Size: {size} bytes" } }
            // S-05: the original first, then its position-marked extraction or,
            // for an image, the contributor's unverified interpretation.
            if has_original {
                div { role: "group", "aria-label": group_label, class: "mt-3 grid gap-4 sm:grid-cols-2",
                    div {
                        h4 { class: "font-semibold", "Original" }
                        a { class: "block underline", href: original_href(topic_id, material.material_id, original_version), download: "", "Open original" }
                    }
                    if image {
                        div {
                            h4 { class: "font-semibold", "Interpretation" }
                            if let Some(extraction) = &extraction { p { "{extraction}" } }
                            if let Some(reason) = &extraction_reason { p { "Extraction reason: {reason}" } }
                            if let Some(value) = &shown {
                                MaterialBody { channel: material.channel.clone(), body: value.body.clone() }
                            } else {
                                p { "Open material to read the interpretation and its position." }
                            }
                        }
                    } else {
                        div {
                            h4 { class: "font-semibold", "Extraction" }
                            if let Some(extraction) = &extraction { p { "{extraction}" } }
                            if let Some(reason) = &extraction_reason { p { "Extraction reason: {reason}" } }
                            if let Some(value) = &shown {
                                if value.body.is_empty() {
                                    p { "No extracted text." }
                                } else {
                                    pre { class: "mt-3 whitespace-pre-wrap", "{value.body}" }
                                }
                            } else if extraction.as_deref() == Some(EXTRACTED) {
                                p { "Open material to read the extracted text." }
                            }
                        }
                    }
                }
            } else if let Some(extraction) = &extraction {
                p { "{extraction}" }
            }
            // S-05: an offline record shows who recorded it, when and who took
            // part, then its direct quote and the recorder's interpretation
            // apart, or why no record exists; never its raw block markers.
            if let Some(offline) = &material.offline {
                div { role: "group", "aria-label": "Offline record", class: "mt-3",
                    p { "Kind: {offline.kind}" }
                    if let Some(status) = &offline.status { p { class: "font-semibold", "{status}" } }
                    p { "Recorder: {material.contributor}" }
                    p { "Known time: {known_time}" }
                    p { class: "whitespace-pre-wrap", "Participation context: {offline.participation_context}" }
                    if let Some(value) = &shown {
                        MaterialBody { channel: material.channel.clone(), body: value.body.clone() }
                    } else {
                        p { "Open material to read the record." }
                    }
                }
            }
            p { "Original location: {material.original_location}" }
            p { "Original version: {material.source_revision}" }
            if material.offline.is_none() {
                p { "Authored on: {known_time}" }
            }
            button { r#type: "button", disabled: pending(), onclick: move |_| {
                if selected().is_some() { selected.set(None); detail.set(None); }
                else { error.set(false); selected.set(Some(None)); }
            }, if selected().is_some() { "Close material" } else { "Open material" } }
            details { summary { "Version history" }
                for record in &material.versions {
                    p { "Version {record.version} · {record.recorded_by} · {utc(record.recorded_at_micros)}" }
                    if let Some(issue) = &record.online_issue { p { "Unconfirmed: {issue}" } }
                    if let Some(reason) = &record.reason { p { "Reason: {reason}" } }
                    if record.has_original {
                        if let Some(extraction) = &record.extraction {
                            p { "Extraction: {extraction}" if let Some(reason) = &record.extraction_reason { " · {reason}" } }
                        }
                        a { class: "block underline", href: original_href(topic_id, material.material_id, Some(record.version)), download: "", "Open original version {record.version}" }
                    }
                    button { r#type: "button", onclick: { let version = record.version; move |_| { error.set(false); selected.set(Some(Some(version))); } }, "Open version {record.version}" }
                }
            }
            if material.can_revise {
                WorkbenchForm { topic_id, mode: "Register new version", target: Some(material.material_id), viewed_version: material.version, reload_generation: reload_generation + material_reload(), original: OriginalKind::of_channel(&material.channel), oncommitted: move |_| { material_reload += 1; oncommitted.call(()); } }
            }
            if material.can_withdraw {
                WorkbenchForm { topic_id, mode: "Withdraw material", target: Some(material.material_id), viewed_version: material.version, reload_generation, oncommitted }
            }
            if material.can_report_access_lost {
                WorkbenchForm { topic_id, mode: "Report original location unavailable", target: Some(material.material_id), viewed_version: material.version, reload_generation, oncommitted }
            }
            if pending() { p { role: "status", "Loading material…" } }
            if error() { p { role: "alert", "Material unavailable" } }
            if let Some(value) = &shown {
                if shown_version == latest_version {
                    p { "Showing version {shown_version} (current)." }
                } else {
                    p { "Showing version {shown_version}; the current version is {latest_version}." }
                }
                // A Markdown body is the material itself; an original's extraction
                // and an offline record's blocks show above.
                if !has_original && material.offline.is_none() {
                    if material.online.is_some() && !value.body.is_empty() { h4 { class: "mt-3 font-semibold", "Stored copy" } }
                    if material.online.is_some() && value.body.is_empty() {
                        p { class: "mt-3", "{ideapot_wire::connector::ONLINE_NO_STORED_COPY}" }
                    }
                    if material.online.is_none() || !value.body.is_empty() {
                        pre { class: "mt-3 whitespace-pre-wrap", "{value.body}" }
                    }
                }
            }
        }
    }
}

/// `MaterialWire::extraction` of a clean, citable extraction.
const EXTRACTED: &str = "Extracted";

/// The server's single evidence/AI eligibility judgment includes unconfirmed
/// input, withdrawal and original-location access loss.
pub(crate) fn citable(material: &MaterialWire) -> bool {
    !material.excluded
}

/// Whether the AI context may take the material: citable, and never an
/// online material, which the server keeps out of every AI input.
pub(crate) fn ai_selectable(material: &MaterialWire) -> bool {
    citable(material) && material.online.is_none()
}

/// Splits an image version body (`[region: <position>]`, a blank line, the
/// interpretation) into its position and interpretation.
fn image_interpretation(body: &str) -> Option<(&str, &str)> {
    let (marker, interpretation) = body.split_once('\n').unwrap_or((body, ""));
    let position = marker.strip_prefix("[region: ")?.strip_suffix(']')?;
    Some((position, interpretation.trim_start_matches('\n')))
}

/// `MaterialWire::channel` of an offline record.
const OFFLINE_CHANNEL: &str = "Offline record";

/// A version body as S-05 presents it for its `channel`: an offline record's
/// direct quote, recorder interpretation and missing reason apart, an image's
/// position and interpretation, never their raw markers; anything else as is.
/// Shared material content renders through the same component.
#[component]
pub(crate) fn MaterialBody(channel: String, body: String) -> Element {
    if channel == OFFLINE_CHANNEL {
        if let Some(blocks) = offline_blocks(&body) {
            return rsx! {
                if let Some(quote) = blocks.quote {
                    div { role: "group", "aria-label": DIRECT_QUOTE, class: "mt-3",
                        h4 { class: "font-semibold", "{DIRECT_QUOTE}" }
                        pre { class: "whitespace-pre-wrap", "{quote}" }
                    }
                }
                if let Some(interpretation) = blocks.interpretation {
                    div { role: "group", "aria-label": RECORDER_INTERPRETATION, class: "mt-3",
                        h4 { class: "font-semibold", "{RECORDER_INTERPRETATION}" }
                        pre { class: "whitespace-pre-wrap", "{interpretation}" }
                    }
                }
                if let Some(reason) = blocks.reason {
                    div { role: "group", "aria-label": MISSING_REASON, class: "mt-3",
                        h4 { class: "font-semibold", "{MISSING_REASON}" }
                        pre { class: "whitespace-pre-wrap", "{reason}" }
                    }
                }
            };
        }
    } else if OriginalKind::of_channel(&channel) == Some(OriginalKind::Image) {
        if let Some((position, interpretation)) = image_interpretation(&body) {
            return rsx! {
                p { "Position: {position}" }
                pre { class: "mt-3 whitespace-pre-wrap", "{interpretation}" }
            };
        }
    }
    rsx! { pre { class: "mt-3 whitespace-pre-wrap", "{body}" } }
}

/// An offline record's version body, split into its blocks.
#[derive(Debug, PartialEq, Eq)]
struct OfflineBlocks<'a> {
    quote: Option<&'a str>,
    interpretation: Option<&'a str>,
    reason: Option<&'a str>,
}

/// Splits an offline record body (`[quote]`, `[interpretation]` and
/// `[missing record]` marker lines, each followed by its text, blocks joined
/// by a blank line) into its blocks; `None` without any marker line. A field
/// never contains a marker line, so a block's text may hold blank lines.
fn offline_blocks(body: &str) -> Option<OfflineBlocks<'_>> {
    let mut slots: [Option<&str>; 3] = [None; 3];
    // The open block's slot and the byte offset its text starts at.
    let mut open: Option<(usize, usize)> = None;
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        let slot = match line.trim() {
            "[quote]" => Some(0),
            "[interpretation]" => Some(1),
            "[missing record]" => Some(2),
            _ => None,
        };
        if let Some(slot) = slot {
            if let Some((previous, start)) = open {
                slots[previous] = Some(body[start..offset].trim_end());
            }
            open = Some((slot, offset + line.len()));
        }
        offset += line.len();
    }
    let (last, start) = open?;
    slots[last] = Some(body[start..].trim_end());
    let [quote, interpretation, reason] = slots;
    Some(OfflineBlocks {
        quote,
        interpretation,
        reason,
    })
}

/// The download route of a material's original; `None` opens the current version.
fn original_href(topic_id: Uuid, material_id: Uuid, version: Option<u64>) -> String {
    let path = format!("/api/topics/{topic_id}/materials/{material_id}/original");
    match version {
        Some(version) => format!("{path}?version={version}"),
        None => path,
    }
}

/// The binary input channel of an uploaded original, as `MaterialWire::channel` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OriginalKind {
    Pdf,
    Docx,
    /// PNG, JPEG or WebP; its body is a contributor interpretation, never extracted.
    Image,
}

/// What a registration file control accepts: Markdown and every original channel.
const REGISTRATION_ACCEPT: &str = ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp";

impl OriginalKind {
    fn of_filename(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".pdf") {
            Some(Self::Pdf)
        } else if lower.ends_with(".docx") {
            Some(Self::Docx)
        } else if [".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|extension| lower.ends_with(extension))
        {
            Some(Self::Image)
        } else {
            None
        }
    }

    fn of_channel(channel: &str) -> Option<Self> {
        match channel {
            "PDF" => Some(Self::Pdf),
            "DOCX" => Some(Self::Docx),
            "Image" => Some(Self::Image),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Docx => "DOCX",
            Self::Image => "Image",
        }
    }

    /// Whether `bytes` start with the signature of the channel (`%PDF-`, a zip
    /// local header) or, for an image, of the format its extension names
    /// (PNG, JPEG, `RIFF????WEBP`); the server checks them again.
    fn matches(self, name: &str, bytes: &[u8]) -> bool {
        match self {
            Self::Pdf => bytes.starts_with(b"%PDF-"),
            Self::Docx => bytes.starts_with(b"PK\x03\x04"),
            Self::Image => {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".png") {
                    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    bytes.starts_with(b"\xFF\xD8\xFF")
                } else if lower.ends_with(".webp") {
                    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..])
                } else {
                    false
                }
            }
        }
    }

    fn accept(self) -> &'static str {
        match self {
            Self::Pdf => ".pdf",
            Self::Docx => ".docx",
            Self::Image => ".png,.jpg,.jpeg,.webp",
        }
    }

    fn choose(self) -> &'static str {
        match self {
            Self::Pdf => "Choose a .pdf file.",
            Self::Docx => "Choose a .docx file.",
            Self::Image => "Choose a .png, .jpg or .webp file.",
        }
    }

    fn only(self) -> &'static str {
        match self {
            Self::Pdf => "Only .pdf files are supported.",
            Self::Docx => "Only .docx files are supported.",
            Self::Image => "Only .png, .jpg or .webp files are supported.",
        }
    }

    fn mismatch(self) -> &'static str {
        match self {
            Self::Pdf => "The file is not a PDF.",
            Self::Docx => "The file is not a DOCX.",
            Self::Image => "The file is not a PNG, JPEG or WebP image.",
        }
    }

    /// What the form says about a selected original before it is uploaded.
    fn selected_note(self) -> &'static str {
        match self {
            Self::Pdf | Self::Docx => "The original is uploaded when you submit; its text is then extracted with page or paragraph markers, and an unclear extraction stays unconfirmed and is not offered as evidence.",
            Self::Image => "The original is uploaded when you submit; no text is extracted from it. Your interpretation and its position are recorded as unconfirmed and are not offered as evidence or AI context.",
        }
    }
}

/// The image interpretation controls; only an image form renders them.
const INTERPRETATION: &str = "Interpretation";
const POSITION: &str = "Position in image";
/// Mirrors the server's message for a missing or blank interpretation or position.
const INTERPRETATION_REQUIRED: &str = "Enter the interpretation and its position in the image";

/// The kinds of offline record a registration offers, as the wire names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OfflineKind {
    /// A direct quote of the record and, optionally, the recorder's interpretation.
    Record,
    /// Only the recorder's interpretation; never evidence.
    Explanation,
    /// No record exists, only why; never evidence.
    Missing,
}

impl OfflineKind {
    const ALL: [Self; 3] = [Self::Record, Self::Explanation, Self::Missing];

    fn of_wire(kind: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.wire() == kind)
    }

    fn wire(self) -> &'static str {
        match self {
            Self::Record => "Record",
            Self::Explanation => "Explanation",
            Self::Missing => "Missing",
        }
    }

    /// The choice's label, as S-05 names the kind.
    fn label(self) -> &'static str {
        match self {
            Self::Record => "Direct record",
            Self::Explanation => "Recorder explanation",
            Self::Missing => "Missing record",
        }
    }

    /// The text controls the kind takes besides the participation context.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Record => &[DIRECT_QUOTE, RECORDER_INTERPRETATION],
            Self::Explanation => &[RECORDER_INTERPRETATION],
            Self::Missing => &[MISSING_REASON],
        }
    }

    /// The control the kind requires, and the server's message when it is blank.
    fn required(self) -> (&'static str, &'static str) {
        match self {
            Self::Record => (DIRECT_QUOTE, QUOTE_REQUIRED),
            Self::Explanation => (RECORDER_INTERPRETATION, RECORDER_INTERPRETATION_REQUIRED),
            Self::Missing => (MISSING_REASON, MISSING_REASON_REQUIRED),
        }
    }
}

/// What a registration or new-version form takes: a file (Markdown, or the
/// original channel the chosen file or the material names) or, for a
/// registration only, an offline record of the chosen kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaterialInput {
    File(Option<OriginalKind>),
    Offline(Option<OfflineKind>),
}

impl MaterialInput {
    fn original(self) -> Option<OriginalKind> {
        match self {
            Self::File(original) => original,
            Self::Offline(_) => None,
        }
    }
}

/// The registration choice between a file and an offline record, and its options.
const MATERIAL_INPUT: &str = "Material input";
const FILE_INPUT: &str = "File";
const OFFLINE_INPUT: &str = "Offline record";
use crate::online_material::ONLINE_INPUT;
/// The offline record controls; only an offline registration renders them.
const OFFLINE_KIND: &str = "Offline record kind";
const PARTICIPATION_CONTEXT: &str = "Participation context";
const DIRECT_QUOTE: &str = "Direct quote";
const RECORDER_INTERPRETATION: &str = "Recorder interpretation";
const MISSING_REASON: &str = "Reason no record exists";
/// Mirror the server's messages for a missing kind or a blank required field.
const KIND_REQUIRED: &str = "Choose the kind of offline record";
const CONTEXT_REQUIRED: &str = "Enter who took part and in which role";
const QUOTE_REQUIRED: &str = "Enter the direct quote of the record";
const RECORDER_INTERPRETATION_REQUIRED: &str = "Enter the recorder's interpretation";
const MISSING_REASON_REQUIRED: &str = "Enter why no record exists";

/// A registration takes an offline record once chosen, otherwise a file of
/// `original`'s channel (the chosen file's, or the revised material's).
fn material_input(mode: &str, original: Option<OriginalKind>, fields: &Fields) -> MaterialInput {
    if mode == "Register material" && value(fields, MATERIAL_INPUT) == OFFLINE_INPUT {
        MaterialInput::Offline(OfflineKind::of_wire(&value(fields, OFFLINE_KIND)))
    } else {
        MaterialInput::File(original)
    }
}

/// The offline record controls left blank that the chosen kind requires, with
/// the server's message, in the order the server checks them.
fn offline_missing(
    kind: Option<OfflineKind>,
    fields: &Fields,
) -> Vec<(&'static str, &'static str)> {
    let mut missing = Vec::new();
    if kind.is_none() {
        missing.push((OFFLINE_KIND, KIND_REQUIRED));
    }
    if value(fields, PARTICIPATION_CONTEXT).trim().is_empty() {
        missing.push((PARTICIPATION_CONTEXT, CONTEXT_REQUIRED));
    }
    if let Some((field, message)) = kind.map(OfflineKind::required) {
        if value(fields, field).trim().is_empty() {
            missing.push((field, message));
        }
    }
    missing
}

/// The offline record a registration sends: only the fields its kind takes;
/// a direct record's blank interpretation is absent.
fn offline_record(kind: OfflineKind, fields: &Fields) -> OfflineRecordWire {
    OfflineRecordWire {
        kind: kind.wire().into(),
        participation_context: value(fields, PARTICIPATION_CONTEXT),
        quote: (kind == OfflineKind::Record).then(|| value(fields, DIRECT_QUOTE)),
        interpretation: match kind {
            OfflineKind::Record => optional(fields, RECORDER_INTERPRETATION),
            OfflineKind::Explanation => Some(value(fields, RECORDER_INTERPRETATION)),
            OfflineKind::Missing => None,
        },
        reason: (kind == OfflineKind::Missing).then(|| value(fields, MISSING_REASON)),
    }
}

pub(crate) type Fields = BTreeMap<String, String>;
fn value(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}
fn optional(fields: &Fields, name: &str) -> Option<String> {
    let text = value(fields, name);
    (!text.trim().is_empty()).then_some(text)
}

const AUTHORED_ON: &str = "Authored on (UTC date)";

/// Midnight UTC of an ISO `YYYY-MM-DD` date as Unix microseconds.
pub(crate) fn date_micros(value: &str) -> Option<i64> {
    let mut parts = value.trim().splitn(3, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468).checked_mul(86_400_000_000)
}

pub(crate) fn utc_date(micros: i64) -> String {
    let stamp = utc(micros);
    match stamp.split_once(' ') {
        Some((date, _)) => format!("{date} UTC"),
        None => stamp,
    }
}

pub(crate) fn field_error_id(scope: &str, name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("{scope}-{slug}-error")
}

#[component]
pub(crate) fn FieldError(name: &'static str, errors: Signal<Fields>, scope: String) -> Element {
    let error = errors.read().get(name).cloned();
    let id = field_error_id(&scope, name);
    rsx! { if let Some(text) = error { p { id, "{text}" } } }
}

#[component]
pub(crate) fn TextField(
    name: &'static str,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
    #[props(default)] multiline: bool,
    #[props(default)] onedit: EventHandler<&'static str>,
) -> Element {
    let current = value(&fields.read(), name);
    let error = errors.read().get(name).cloned();
    let error_id = field_error_id(&scope, name);
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            if multiline {
                textarea {
                    class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                    "aria-invalid": error.as_ref().map(|_| "true"),
                    "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                    oninput: move |event| { fields.write().insert(name.into(), event.value()); errors.write().remove(name); onedit.call(name); }
                }
            } else {
                input {
                    class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                    "aria-invalid": error.as_ref().map(|_| "true"),
                    "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                    oninput: move |event| { fields.write().insert(name.into(), event.value()); errors.write().remove(name); onedit.call(name); }
                }
            }
        }
        FieldError { name, errors, scope }
    }
}

#[component]
pub(crate) fn Choice(
    name: &'static str,
    options: Vec<(String, String)>,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    scope: String,
) -> Element {
    let current = value(&fields.read(), name);
    let error = errors.read().get(name).cloned();
    let error_id = field_error_id(&scope, name);
    rsx! {
        label { class: "mt-3 flex flex-col gap-1", "{name}"
            select {
                class: "rounded border border-border-default bg-surface-base p-3", value: "{current}",
                "aria-invalid": error.as_ref().map(|_| "true"),
                "aria-describedby": error.as_ref().map(|_| error_id.clone()),
                onchange: move |event| { fields.write().insert(name.into(), event.value()); errors.write().remove(name); },
                option { value: "", "Choose explicitly" }
                for (key, label) in options { option { value: "{key}", "{label}" } }
            }
        }
        FieldError { name, errors, scope }
    }
}

/// Each related member with the anchor of their reason, unique within the list.
pub(crate) fn related_anchors(
    members: &[ideapot_wire::workbench::RelatedMemberWire],
) -> Vec<(&ideapot_wire::workbench::RelatedMemberWire, String)> {
    let mut taken = Vec::with_capacity(members.len());
    members
        .iter()
        .map(|member| {
            let anchor = ideapot_wire::workbench::related_member_anchor(&member.handle, &taken);
            taken.push(anchor.clone());
            (member, anchor)
        })
        .collect()
}

pub(crate) fn restore_focus(element_id: &str) {
    #[cfg(not(feature = "web"))]
    let _ = element_id;
    #[cfg(feature = "web")]
    if let Some(element) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(element_id))
    {
        use wasm_bindgen::JsCast;
        if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() {
            let _ = element.focus();
        }
    }
}

pub(crate) fn focus_was_lost() -> bool {
    #[cfg(not(feature = "web"))]
    {
        false
    }
    #[cfg(feature = "web")]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .is_some_and(|document| {
                document
                    .active_element()
                    .is_none_or(|element| element.tag_name() == "BODY")
            })
    }
}

pub(crate) fn submission_failure(error: ServerFnError) -> (String, bool) {
    // The code, never the message text, says the topic is unreachable.
    if crate::refusal::topic_read_refusal(&error).is_some() {
        return ("Topic unavailable".into(), false);
    }
    match error {
        ServerFnError::ServerError { message, .. }
            if message != "Topic workbench unavailable" =>
        {
            let conflict = message == "Context changed since you loaded it; reload to compare";
            let text = format!("Not committed: {message}. Your inputs are retained.");
            (text, conflict)
        }
        _ => (
            "Outcome unknown: the workbench could not confirm the result. Your inputs are retained; submit again to confirm (the same request is reused).".into(),
            false,
        ),
    }
}

/// The field-error key of the cited client statements.
pub(crate) const CLIENT_STATEMENTS: &str = "Client statements";
/// The server's limit and wording.
pub(crate) const MAX_CITED_STATEMENTS: usize = 8;
const TOO_MANY_STATEMENTS: &str = "Cite at most 8 client statements.";

pub(crate) const SERVER_FIELD_ERRORS: &[(&str, &str)] = &[
    ("Purpose is required", "Purpose"),
    ("A change reason is required", "Change reason"),
    ("A reason is required", "Reason"),
    ("Invariant statement is required", "Statement"),
    ("Invariant source is required", "Source"),
    ("Invariant applicability is required", "Applicability"),
    ("Choose a .md file", "Markdown file"),
    (
        "Choose a .md, .pdf, .docx, .png, .jpg or .webp file",
        "Material file",
    ),
    (
        "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original",
        "Material file",
    ),
    ("Choose a .pdf file", "Material file"),
    ("Choose a .docx file", "Material file"),
    ("Choose a .png, .jpg or .webp file", "Material file"),
    (
        "Upload the PDF original before registering",
        "Material file",
    ),
    (
        "Upload the DOCX original before registering",
        "Material file",
    ),
    (
        "Upload the image original before registering",
        "Material file",
    ),
    ("The file is not a PDF", "Material file"),
    ("The file is not a DOCX", "Material file"),
    ("The file is not a PNG, JPEG or WebP image", "Material file"),
    (
        "The file is not a PDF, DOCX, PNG, JPEG or WebP original",
        "Material file",
    ),
    ("The PDF exceeds the input size limit", "Material file"),
    ("The DOCX exceeds the input size limit", "Material file"),
    ("The image exceeds the input size limit", "Material file"),
    (
        "Only an image takes an interpretation and position",
        "Material file",
    ),
    (INTERPRETATION_REQUIRED, INTERPRETATION),
    ("Enter the position on one line", POSITION),
    (
        "The uploaded original is missing; upload the file again",
        "Material file",
    ),
    (
        "The uploaded original does not match its digest; upload the file again",
        "Material file",
    ),
    (
        "The uploaded original expired; upload the file again",
        "Material file",
    ),
    ("The Markdown file must not be empty", "Material file"),
    ("The Markdown file must not be empty", "Markdown file"),
    ("Material title is required", "Material title"),
    ("Choose who can access this material", "Audience"),
    (
        "Reason for new version is required",
        "Reason for new version",
    ),
    ("Claim body is required", "Claim body"),
    ("Choose a contribution form", "Contribution form"),
    ("Choose a verification state", "Verification state"),
    (
        "A confirmation condition is required for a conditional assumption",
        "Confirmation condition",
    ),
    (
        "conditional assumptions require a confirmation condition",
        "Confirmation condition",
    ),
    (
        "A review result is required for a verified fact",
        "Review result",
    ),
    ("A review result is required", "Review result"),
    ("An objection reason is required", "Reason"),
    ("Accepting an objection requires readable evidence", "Readable evidence"),
    ("Use evidence that every topic member can see to accept an objection", "Readable evidence"),
    ("Choose an objection resolution", "Resolution"),
    ("objection evidence must be cited by the target claim", "Target cited evidence"),
    ("Withdrawn or unavailable material cannot be cited as evidence", "Readable evidence"),
    (
        "A verified fact requires readable evidence",
        "Readable evidence",
    ),
    (
        "verified facts require at least one readable evidence item",
        "Readable evidence",
    ),
    (
        "Material with unconfirmed extraction cannot be cited as evidence",
        "Readable evidence",
    ),
    // The cited client statements; every such refusal names them.
    (TOO_MANY_STATEMENTS, CLIENT_STATEMENTS),
    ("Cite each client statement only once.", CLIENT_STATEMENTS),
    (
        "Choose client statements recorded in this topic's client relay (S-11).",
        CLIENT_STATEMENTS,
    ),
    ("Choose a relation kind", "Relation kind"),
    (
        "an if-premise cannot become a verified fact directly",
        VERIFICATION_STATE,
    ),
    ("a claim cannot relate to itself", "To claim"),
    ("this claim relation already exists", "To claim"),
    (KIND_REQUIRED, OFFLINE_KIND),
    (CONTEXT_REQUIRED, PARTICIPATION_CONTEXT),
    (QUOTE_REQUIRED, DIRECT_QUOTE),
    (RECORDER_INTERPRETATION_REQUIRED, RECORDER_INTERPRETATION),
    (MISSING_REASON_REQUIRED, MISSING_REASON),
    // The form sends only the fields the chosen kind takes; a refused
    // combination asks for another kind.
    ("Only a missing record takes a reason", OFFLINE_KIND),
    (
        "A recorder explanation has no direct quote; choose a direct record",
        OFFLINE_KIND,
    ),
    (
        "A missing record has no quote or interpretation",
        OFFLINE_KIND,
    ),
    (
        "The participation context must not contain a [quote], [interpretation] or [missing record] line",
        PARTICIPATION_CONTEXT,
    ),
    (
        "The quote must not contain a [quote], [interpretation] or [missing record] line",
        DIRECT_QUOTE,
    ),
    (
        "The interpretation must not contain a [quote], [interpretation] or [missing record] line",
        RECORDER_INTERPRETATION,
    ),
    (
        "The reason must not contain a [quote], [interpretation] or [missing record] line",
        MISSING_REASON,
    ),
    (
        "An offline record takes no file; register the original separately",
        MATERIAL_INPUT,
    ),
];

/// Server messages naming a configured limit (`<prefix><N> characters`), linked
/// to their field whatever `N` the input budget sets. The interpretation limit
/// names the image's or the offline record's control, whichever the form renders.
const SERVER_LIMIT_ERRORS: &[(&str, &str)] = &[
    ("The interpretation exceeds ", INTERPRETATION),
    ("The position exceeds ", POSITION),
    ("The participation context exceeds ", PARTICIPATION_CONTEXT),
    ("The quote exceeds ", DIRECT_QUOTE),
    ("The interpretation exceeds ", RECORDER_INTERPRETATION),
    ("The reason exceeds ", MISSING_REASON),
];

/// The first `rendered` field a limit message names.
fn limit_error_field(message: &str, rendered: impl Fn(&str) -> bool) -> Option<&'static str> {
    SERVER_LIMIT_ERRORS.iter().find_map(|(prefix, field)| {
        message
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(" characters"))
            .is_some_and(|limit| !limit.is_empty() && limit.bytes().all(|b| b.is_ascii_digit()))
            .then_some(*field)
            .filter(|field| rendered(field))
    })
}

/// The file control's label: registration and a new version of an original
/// take an original ("Material file"); a Markdown material's new version only Markdown.
fn file_field(mode: &str, original: Option<OriginalKind>) -> &'static str {
    if mode == "Register material" || original.is_some() {
        "Material file"
    } else {
        "Markdown file"
    }
}

fn file_required(mode: &str, original: Option<OriginalKind>) -> &'static str {
    if mode == "Register material" {
        "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image."
    } else {
        original.map_or("Choose a non-empty UTF-8 .md file.", OriginalKind::choose)
    }
}

/// The file control's `accept`: a new version keeps the material's channel.
fn file_accept(mode: &str, original: Option<OriginalKind>) -> &'static str {
    if mode == "Register material" {
        REGISTRATION_ACCEPT
    } else {
        original.map_or(".md", OriginalKind::accept)
    }
}

/// Whether the form registers or revises an image, so it takes an interpretation and position.
fn takes_interpretation(mode: &str, input: MaterialInput) -> bool {
    input == MaterialInput::File(Some(OriginalKind::Image))
        && matches!(mode, "Register material" | "Register new version")
}

/// `input` is a new version's channel or, for registration, the chosen
/// original's or offline record's; an image form adds its interpretation and
/// position controls, an offline record its kind's controls instead of a file.
fn renders_field(mode: &str, input: MaterialInput, field: &str) -> bool {
    let interpretation =
        takes_interpretation(mode, input) && (field == INTERPRETATION || field == POSITION);
    interpretation
        || match mode {
            "Register material" => {
                matches!(field, MATERIAL_INPUT | "Material title" | "Audience")
                    || match input {
                        MaterialInput::File(_) => field == "Material file",
                        MaterialInput::Offline(kind) => {
                            matches!(field, OFFLINE_KIND | PARTICIPATION_CONTEXT)
                                || kind.is_some_and(|kind| kind.fields().contains(&field))
                        }
                    }
            }
            "Register new version" => {
                field == file_field(mode, input.original()) || field == "Reason for new version"
            }
            "Withdraw material" | "Report original location unavailable" => field == "Reason",
            _ => false,
        }
}

/// The field a server refusal's sentence names, through the one table
/// (`SERVER_FIELD_ERRORS`), among the fields `accepts` says the asking form
/// draws.
pub(crate) fn server_field_name(
    message: &str,
    accepts: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    SERVER_FIELD_ERRORS
        .iter()
        .find(|(text, field)| *text == message && accepts(field))
        .map(|(_, field)| *field)
}

/// The id of a relation's list item: the kind in lower case and hyphenated,
/// then the two claims (`relation-disputes-…` is the dissent links' target).
pub(crate) fn relation_anchor(
    kind: &str,
    from: impl std::fmt::Display,
    to: impl std::fmt::Display,
) -> String {
    format!(
        "relation-{}-{from}-{to}",
        kind.to_ascii_lowercase().replace(' ', "-")
    )
}

fn server_field_errors(mode: &str, input: MaterialInput, error: &ServerFnError) -> Fields {
    let mut errors = Fields::new();
    if let ServerFnError::ServerError { message, .. } = error {
        if let Some((text, field)) = SERVER_FIELD_ERRORS
            .iter()
            .find(|(text, field)| *text == message.as_str() && renders_field(mode, input, field))
        {
            errors.insert((*field).into(), (*text).into());
        } else if let Some(field) =
            limit_error_field(message, |field| renders_field(mode, input, field))
        {
            errors.insert(field.into(), message.clone());
        }
    }
    errors
}

/// Why posting an original to the upload route did not return an attachment.
#[derive(Debug, PartialEq, Eq)]
enum UploadFailure {
    /// The server refused the file (413/422) with this plain-text reason.
    Rejected(String),
    /// The topic is not accessible.
    NotFound,
    /// Network or storage failure; submitting again uploads again.
    Unavailable,
}

/// Maps a non-success upload response to its form outcome.
#[cfg_attr(not(feature = "web"), allow(dead_code))]
fn upload_failure(status: u16, body: &str) -> UploadFailure {
    match status {
        404 => UploadFailure::NotFound,
        413 | 422 if !body.trim().is_empty() => UploadFailure::Rejected(body.trim().to_owned()),
        _ => UploadFailure::Unavailable,
    }
}

/// Posts the original bytes before commit; the command then carries only the returned `BlobRef`.
#[cfg(feature = "web")]
async fn upload_original(
    topic_id: Uuid,
    filename: &str,
    bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or(UploadFailure::Unavailable)?;
    let url = format!(
        "/api/topics/{topic_id}/attachments?filename={}",
        String::from(js_sys::encode_uri_component(filename))
    );
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&js_sys::Uint8Array::from(bytes));
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
        .await
        .ok()
        .and_then(|value| value.dyn_into().ok())
        .ok_or(UploadFailure::Unavailable)?;
    let text = JsFuture::from(response.text().map_err(|_| UploadFailure::Unavailable)?)
        .await
        .map_err(|_| UploadFailure::Unavailable)?
        .as_string()
        .unwrap_or_default();
    if response.status() == 200 {
        serde_json::from_str(&text).map_err(|_| UploadFailure::Unavailable)
    } else {
        Err(upload_failure(response.status(), &text))
    }
}

#[cfg(not(feature = "web"))]
async fn upload_original(
    _topic_id: Uuid,
    _filename: &str,
    _bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    Err(UploadFailure::Unavailable)
}

fn workbench_field_errors(
    mode: &str,
    input: MaterialInput,
    fields: &Fields,
    file_valid: bool,
) -> Fields {
    let mut errors = Fields::new();
    match input {
        // An offline record takes no file, only its kind's controls.
        MaterialInput::Offline(kind) => {
            for (field, message) in offline_missing(kind, fields) {
                errors.insert(field.into(), format!("{message}."));
            }
        }
        MaterialInput::File(original) => {
            if matches!(mode, "Register material" | "Register new version") && !file_valid {
                errors.insert(
                    file_field(mode, original).into(),
                    file_required(mode, original).into(),
                );
            }
        }
    }
    if matches!(
        mode,
        "Withdraw material" | "Report original location unavailable"
    ) && value(fields, "Reason").trim().is_empty()
    {
        errors.insert("Reason".into(), "A reason is required.".into());
    }
    if mode == "Register new version" && value(fields, "Reason for new version").trim().is_empty() {
        errors.insert(
            "Reason for new version".into(),
            "Reason for new version is required.".into(),
        );
    }
    if takes_interpretation(mode, input) {
        for field in [INTERPRETATION, POSITION] {
            if value(fields, field).trim().is_empty() {
                errors.insert(field.into(), format!("{INTERPRETATION_REQUIRED}."));
            }
        }
    }
    if mode == "Register material"
        && optional(fields, AUTHORED_ON).is_some_and(|date| date_micros(&date).is_none())
    {
        errors.insert(
            AUTHORED_ON.into(),
            "Authored on must be a calendar date, or blank for Unknown.".into(),
        );
    }
    errors
}

#[component]
pub(crate) fn WorkbenchForm(
    topic_id: Uuid,
    mode: &'static str,
    oncommitted: EventHandler<()>,
    target: Option<Uuid>,
    viewed_version: u64,
    reload_generation: u64,
    /// A new version of an uploaded original takes only that channel's file.
    #[props(default)]
    original: Option<OriginalKind>,
) -> Element {
    let mut fields = use_signal(Fields::new);
    let mut registration_generation = use_signal(|| 0_u64);
    let mut field_errors = use_signal(Fields::new);
    let mut retry = use_signal(|| None::<WorkbenchCommandWire>);
    let mut draft_version = use_signal(|| None::<u64>);
    let mut conflicted = use_signal(|| false);
    let mut applied_reload = use_signal(|| reload_generation);
    let mut message = use_signal(|| None::<String>);
    use_effect(use_reactive!(|viewed_version, reload_generation| {
        let _ = viewed_version;
        let reloading = *applied_reload.peek() != reload_generation;
        applied_reload.set(reload_generation);
        if reloading && *conflicted.peek() {
            // Only explicit reload discards a rejected draft, never a live refresh.
            if mode != "Register new version" {
                fields.write().clear();
                if mode == "Register material" {
                    crate::sharing_policy::reset_registration_default(
                        &mut fields.write(),
                        crate::sharing_policy::RegistrationKind::Material,
                        &mut registration_generation.write(),
                    );
                }
            }
            retry.set(None);
            draft_version.set(None);
            conflicted.set(false);
            message.set(None);
            field_errors.write().clear();
        }
    }));
    let mut pending = use_signal(|| false);
    let mut file_pending = use_signal(|| false);
    let mut file_valid = use_signal(|| false);
    let mut file_generation = use_signal(|| 0_u64);
    let mut file_input_generation = use_signal(|| 0_u64);
    // The selected PDF/DOCX/image original and, once uploaded, its reference.
    // A retry reuses the uploaded reference, so the action and its command id stay the same.
    let mut chosen_original = use_signal(|| None::<(OriginalKind, std::rc::Rc<[u8]>)>);
    let mut uploaded = use_signal(|| None::<MaterialAttachmentWire>);
    let file_label = file_field(mode, original);
    let file_accept = file_accept(mode, original);
    // A new version keeps the material's channel; registration follows the
    // chosen original, or takes an offline record instead of a file.
    let input = material_input(
        mode,
        original.or(chosen_original.read().as_ref().map(|(kind, _)| *kind)),
        &fields.read(),
    );
    let offline_mode = matches!(input, MaterialInput::Offline(_));
    // Online material has its own controller-owned form; the generic file
    // controls and submit are not rendered for it.
    let online_mode =
        mode == "Register material" && value(&fields.read(), MATERIAL_INPUT) == ONLINE_INPUT;
    let offline_kind = match input {
        MaterialInput::Offline(kind) => kind,
        MaterialInput::File(_) => None,
    };
    let interpreted = takes_interpretation(mode, input);
    let feedback_id = format!(
        "workbench-{}-{}",
        mode.replace(' ', "-"),
        target.unwrap_or(topic_id)
    );
    let file_error = field_errors.read().get(file_label).cloned();
    let input_error = field_errors.read().get(MATERIAL_INPUT).cloned();
    let date_error = field_errors.read().get(AUTHORED_ON).cloned();
    let content = rsx! {
            if mode == "Register new version" { button { r#type: "button", onclick: move |_| oncommitted.call(()), "Reload material" } }
            form { "aria-label": "{mode}", "aria-describedby": "{feedback_id}",
                oninput: move |_| { if draft_version().is_none() { draft_version.set(Some(viewed_version)); } },
                onchange: move |_| { if draft_version().is_none() { draft_version.set(Some(viewed_version)); } },
                onsubmit: move |event| {
                event.prevent_default();
                if online_mode || pending() || file_pending() || (mode == "Register new version" && conflicted()) { return; }
                field_errors.set(workbench_field_errors(mode, input, &fields.read(), file_valid()));
                if (mode == "Register material" || mode == "Register new version") && !offline_mode && !file_valid() { message.set(Some(file_required(mode, original).into())); return; }
                if offline_mode { if let Some((_, missing)) = offline_missing(offline_kind, &fields.read()).first() { message.set(Some(format!("{missing}."))); return; } }
                if mode == "Register new version" && value(&fields.read(), "Reason for new version").trim().is_empty() { message.set(Some("Reason for new version is required.".into())); return; }
                if matches!(mode, "Withdraw material" | "Report original location unavailable") && value(&fields.read(), "Reason").trim().is_empty() { message.set(Some("A reason is required.".into())); return; }
                if interpreted && [INTERPRETATION, POSITION].iter().any(|field| value(&fields.read(), field).trim().is_empty()) { message.set(Some(format!("{INTERPRETATION_REQUIRED}."))); return; }
                let version = *draft_version.write().get_or_insert(viewed_version);
                let f = fields();
                let get = |name| value(&f, name);
                let action = match mode {
                    "Register new version" => { let Some(material_id) = target else { return; }; WorkbenchActionWire::ReviseMaterial { material_id, version, filename: get("Filename"), body: get("Markdown"), reason: get("Reason for new version"), attachment: uploaded(), interpretation: interpreted.then(|| get(INTERPRETATION)), position: interpreted.then(|| get(POSITION)) } },
                    "Withdraw material" => { let Some(material_id) = target else { return; }; WorkbenchActionWire::WithdrawMaterial { material_id, reason: get("Reason") } },
                    "Report original location unavailable" => { let Some(material_id) = target else { return; }; WorkbenchActionWire::ReportMaterialAccessLost { material_id, reason: get("Reason") } },
                    "Register material" => {
                        let authored_at_micros = match optional(&f, AUTHORED_ON).map(|v| date_micros(&v).ok_or(())).transpose() {
                            Ok(v) => v, Err(()) => { message.set(Some("Authored on must be a calendar date, or blank for Unknown.".into())); return; }
                        };
                        // An offline record sends no file: an empty name and body, no attachment.
                        let offline = offline_kind.map(|kind| offline_record(kind, &f));
                        let file = offline.is_none();
                        WorkbenchActionWire::RegisterMaterial { filename: if file { get("Filename") } else { String::new() }, title: get("Material title"), body: if file { get("Markdown") } else { String::new() }, audience: get("Audience"), original_location: optional(&f, "Original location"), source_revision: optional(&f, "Original version"), authored_at_micros, attachment: uploaded().filter(|_| file), interpretation: interpreted.then(|| get(INTERPRETATION)), position: interpreted.then(|| get(POSITION)), offline }
                    },
                    _ => return,
                };
                // A PDF/DOCX original is uploaded once, before the first commit attempt.
                let upload = match &action {
                    WorkbenchActionWire::RegisterMaterial { filename, attachment: None, offline: None, .. }
                    | WorkbenchActionWire::ReviseMaterial { filename, attachment: None, .. } => chosen_original().map(|(_, bytes)| (filename.clone(), bytes)),
                    _ => None,
                };
                pending.set(true); message.set(None);
                spawn(async move {
                    let mut action = action;
                    if let Some((filename, bytes)) = upload {
                        match upload_original(topic_id, &filename, &bytes).await {
                            Ok(attachment) => {
                                uploaded.set(Some(attachment.clone()));
                                if let WorkbenchActionWire::RegisterMaterial { attachment: slot, .. } | WorkbenchActionWire::ReviseMaterial { attachment: slot, .. } = &mut action { *slot = Some(attachment); }
                            }
                            Err(failure) => {
                                let text = match failure {
                                    UploadFailure::Rejected(reason) => {
                                        let text = format!("Not committed: {reason}. Your inputs are retained.");
                                        field_errors.write().insert(file_label.into(), reason);
                                        text
                                    }
                                    UploadFailure::NotFound => "Topic unavailable".into(),
                                    UploadFailure::Unavailable => "Not committed: the original could not be uploaded. Your inputs are retained; submit again to upload it again.".into(),
                                };
                                message.set(Some(text));
                                pending.set(false);
                                return;
                            }
                        }
                    }
                    let request = retry().filter(|r| r.action == action).unwrap_or_else(|| WorkbenchCommandWire { command_id: Uuid::now_v7(), topic_id, action });
                    retry.set(Some(request.clone()));
                    match submit_workbench(request).await {
                        Ok(_) => {
                            retry.set(None);
                            draft_version.set(None);
                            conflicted.set(false);
                            field_errors.write().clear();
                            if mode == "Register material" || mode == "Register new version" {
                                if mode == "Register material" {
                                    crate::sharing_policy::reset_registration_default(&mut fields.write(), crate::sharing_policy::RegistrationKind::Material, &mut registration_generation.write());
                                } else {
                                    fields.write().insert("Audience".into(), String::new());
                                }
                                fields.write().remove("Markdown");
                                fields.write().remove("Filename");
                                fields.write().remove(INTERPRETATION);
                                fields.write().remove(POSITION);
                                for field in [OFFLINE_KIND, PARTICIPATION_CONTEXT, DIRECT_QUOTE, RECORDER_INTERPRETATION, MISSING_REASON] { fields.write().remove(field); }
                                chosen_original.set(None);
                                uploaded.set(None);
                                file_input_generation += 1;
                                file_valid.set(false);
                                fields.write().remove("Reason for new version");
                            }
                            message.set(Some("Committed.".into()));
                            oncommitted.call(());
                        },
                        Err(error) => {
                            field_errors.set(server_field_errors(mode, input, &error));
                            // The stored original is gone or altered: the next submit uploads it again.
                            if matches!(&error, ServerFnError::ServerError { message, .. } if message.ends_with("upload the file again")) { uploaded.set(None); }
                            let (text, conflict) = submission_failure(error);
                            if conflict { conflicted.set(true); }
                            message.set(Some(text));
                        }
                    }
                    pending.set(false);
                });
            },
                fieldset { disabled: pending(),
                    p { class: "mt-3", "Contributions are visible to all topic members. Material visibility follows your explicit Audience selection." }
                    if mode == "Register new version" { TextField { name: "Reason for new version", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true } }
                    if matches!(mode, "Withdraw material" | "Report original location unavailable") {
                        TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    }
                    if mode == "Register material" || mode == "Register new version" {
                        if mode == "Register material" && !online_mode { TextField { name: "Material title", fields, errors: field_errors, scope: feedback_id.clone() } }
                        if mode == "Register material" {
                            fieldset { class: "mt-3",
                                "aria-describedby": input_error.as_ref().map(|_| field_error_id(&feedback_id, MATERIAL_INPUT)),
                                legend { "{MATERIAL_INPUT}" }
                                label { class: "mr-4",
                                    input { r#type: "radio", name: "{feedback_id}-input", value: FILE_INPUT, checked: !offline_mode && !online_mode,
                                        onchange: move |_| { fields.write().insert(MATERIAL_INPUT.into(), FILE_INPUT.into()); field_errors.write().remove(MATERIAL_INPUT); }
                                    }
                                    " {FILE_INPUT}"
                                }
                                label {
                                    input { r#type: "radio", name: "{feedback_id}-input", value: OFFLINE_INPUT, checked: offline_mode,
                                        onchange: move |_| {
                                            // An offline record takes no file: any chosen or uploaded original is dropped.
                                            fields.write().insert(MATERIAL_INPUT.into(), OFFLINE_INPUT.into());
                                            fields.write().remove("Filename");
                                            fields.write().remove("Markdown");
                                            field_errors.write().remove(MATERIAL_INPUT);
                                            field_errors.write().remove(file_label);
                                            file_generation += 1;
                                            file_pending.set(false);
                                            file_valid.set(false);
                                            chosen_original.set(None);
                                            uploaded.set(None);
                                            file_input_generation += 1;
                                            message.set(None);
                                        }
                                    }
                                    " {OFFLINE_INPUT}"
                                }
                                label { class: "ml-4",
                                    input { r#type: "radio", name: "{feedback_id}-input", value: ONLINE_INPUT, checked: online_mode,
                                        onchange: move |_| {
                                            // Online material takes no file: any chosen or uploaded original is dropped.
                                            fields.write().insert(MATERIAL_INPUT.into(), ONLINE_INPUT.into());
                                            fields.write().remove("Filename");
                                            fields.write().remove("Markdown");
                                            field_errors.write().remove(MATERIAL_INPUT);
                                            field_errors.write().remove(file_label);
                                            file_generation += 1;
                                            file_pending.set(false);
                                            file_valid.set(false);
                                            chosen_original.set(None);
                                            uploaded.set(None);
                                            file_input_generation += 1;
                                            message.set(None);
                                        }
                                    }
                                    " {ONLINE_INPUT}"
                                }
                            }
                            FieldError { name: MATERIAL_INPUT, errors: field_errors, scope: feedback_id.clone() }
                        }
                        if online_mode { crate::online_material::OnlineMaterialForm {} }
                        if offline_mode {
                            p { class: "mt-3", "An offline record is a meeting or paper record you hold, entered as text. It takes no file: register a scan or file of it separately. You are recorded as its recorder; Authored on is its known time, or blank for Unknown. A direct record with its quote can be cited as evidence. A recorder explanation or a missing record is recorded but never offered as evidence or AI context. Offline records are not revised: register a new record instead." }
                            Choice { name: OFFLINE_KIND, fields, errors: field_errors, scope: feedback_id.clone(), options: OfflineKind::ALL.map(|kind| (kind.wire().to_owned(), kind.label().to_owned())).to_vec() }
                            TextField { name: PARTICIPATION_CONTEXT, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                            p { "Who took part and in which role, for example \"Mina (chair), Joon (note-taker)\"." }
                            if offline_kind == Some(OfflineKind::Record) {
                                TextField { name: DIRECT_QUOTE, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                                TextField { name: RECORDER_INTERPRETATION, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                                p { "The direct quote is the record's own words. The recorder interpretation is optional and is shown apart from the quote." }
                            }
                            if offline_kind == Some(OfflineKind::Explanation) {
                                TextField { name: RECORDER_INTERPRETATION, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                                p { "Without a direct quote, the explanation is shown as not verified." }
                            }
                            if offline_kind == Some(OfflineKind::Missing) {
                                TextField { name: MISSING_REASON, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                                p { "Nothing is reconstructed: the record is shown as missing and is not evidence." }
                            }
                        }
                        if !offline_mode && !online_mode {
                        label { class: "mt-3 block", "{file_label}"
                            input { key: "markdown-{file_input_generation}", r#type: "file", accept: file_accept,
                                "aria-invalid": file_error.as_ref().map(|_| "true"),
                                "aria-describedby": file_error.as_ref().map(|_| field_error_id(&feedback_id, file_label)),
                                onchange: move |event| {
                                field_errors.write().remove(file_label);
                                let generation = file_generation() + 1;
                                file_generation.set(generation); file_valid.set(false); file_pending.set(true); message.set(None);
                                chosen_original.set(None); uploaded.set(None);
                                let selected = event.files().into_iter().next();
                                let registration = mode == "Register material";
                                spawn(async move {
                                    let result = async {
                                        let file = selected.ok_or(if registration { "Choose a .md, .pdf, .docx, .png, .jpg or .webp file." } else { original.map_or("Choose a .md file.", OriginalKind::choose) })?;
                                        let name = file.name();
                                        let named = OriginalKind::of_filename(&name);
                                        // Registration picks the channel by extension; a new version keeps the material's.
                                        if let Some(wanted) = if registration { named } else { original } {
                                            if named != Some(wanted) { return Err(wanted.only()); }
                                            let bytes = file.read_bytes().await.map_err(|_| "The file could not be read.")?;
                                            // An image's extension must name the format its signature shows.
                                            if !wanted.matches(&name, &bytes) { return Err(wanted.mismatch()); }
                                            return Ok((name, String::new(), Some((wanted, std::rc::Rc::<[u8]>::from(&bytes[..])))));
                                        }
                                        if !name.to_ascii_lowercase().ends_with(".md") { return Err(if registration { "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported." } else { "Only .md files are supported." }); }
                                        let bytes = file.read_bytes().await.map_err(|_| "The file could not be read.")?;
                                        let body = std::str::from_utf8(&bytes).map_err(|_| "The file must be valid UTF-8.")?;
                                        if body.trim().is_empty() { return Err("The Markdown file must not be empty."); }
                                        Ok((name, body.to_owned(), None))
                                    }.await;
                                    if file_generation() != generation { return; }
                                    match result {
                                        Ok((name, body, chosen)) => { fields.write().insert("Filename".into(), name); fields.write().insert("Markdown".into(), body); chosen_original.set(chosen); file_valid.set(true); },
                                        Err(reason) => { field_errors.write().insert(file_label.into(), reason.into()); message.set(Some(reason.into())); },
                                    }
                                    file_pending.set(false);
                                });
                            } }
                        }
                        FieldError { name: file_label, errors: field_errors, scope: feedback_id.clone() }
                        if file_pending() { p { role: "status", "Reading file…" } }
                        if let Some((chosen, bytes)) = chosen_original() {
                            p { "{chosen.label()} original: {value(&fields.read(), \"Filename\")} · {bytes.len()} bytes. {chosen.selected_note()}" }
                        } else if original.is_none() {
                            h3 { class: "mt-3 font-semibold", "Original Markdown preview" }
                            pre { class: "whitespace-pre-wrap", "{value(&fields.read(), \"Markdown\")}" }
                        }
                        if interpreted {
                            p { class: "mt-3", "You enter the interpretation and where in the image it applies. It is never verified: it is recorded as unconfirmed and is not offered as evidence or AI context. Describe the position in free text, for example \"top-right sign\"." }
                            TextField { name: INTERPRETATION, fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                            TextField { name: POSITION, fields, errors: field_errors, scope: feedback_id.clone() }
                        }
                        }
                        if mode == "Register material" && !online_mode {
                        Choice { name: "Audience", fields, errors: field_errors, scope: feedback_id.clone(), options: vec![("Topic members".into(), "Topic members".into()), ("Only me".into(), "Only me".into())] }
                        {rsx! { crate::sharing_policy::RegistrationDefault { key: "material-default-{registration_generation}", topic_id, kind: crate::sharing_policy::RegistrationKind::Material, fields } }}
                        TextField { name: "Original location", fields, errors: field_errors, scope: feedback_id.clone() }
                        TextField { name: "Original version", fields, errors: field_errors, scope: feedback_id.clone() }
                        label { class: "mt-3 flex flex-col gap-1", "{AUTHORED_ON}"
                            input { r#type: "date", class: "rounded border border-border-default bg-surface-base p-3",
                                value: "{value(&fields.read(), AUTHORED_ON)}",
                                "aria-invalid": date_error.as_ref().map(|_| "true"),
                                "aria-describedby": date_error.as_ref().map(|_| field_error_id(&feedback_id, AUTHORED_ON)),
                                oninput: move |event| { fields.write().insert(AUTHORED_ON.into(), event.value()); field_errors.write().remove(AUTHORED_ON); }
                            }
                        }
                        FieldError { name: AUTHORED_ON, errors: field_errors, scope: feedback_id.clone() }
                        }
                    }
                    if !online_mode { button { r#type: "submit", disabled: pending() || file_pending(), class: "mt-3 rounded bg-accent-primary px-4 py-3 text-on-accent", if pending() { "Committing…" } else { "{mode}" } } }
                }
                p { id: "{feedback_id}", role: if message().as_deref() == Some("Committed.") { "status" } else { "alert" },
                    if let Some(text) = message() { "{text}" }
                }
            }
    };
    rsx! {
        details { class: "mt-5 rounded border border-rule p-4",
            summary { "{mode}" }
            {content}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MaterialInput::{File, Offline};

    /// `MaterialWire::extraction` of an unconfirmed extraction, which the
    /// server also marks `unconfirmed`.
    const UNCONFIRMED_EXTRACTION: &str = "Extraction unconfirmed";

    #[test]
    fn server_errors_link_only_exact_messages_to_rendered_fields() {
        let mut forms: Vec<(&str, MaterialInput)> = [
            "Register material",
            "Register new version",
            "Withdraw material",
            "Report original location unavailable",
        ]
        .map(|mode| (mode, File(None)))
        .to_vec();
        forms.push(("Register new version", File(Some(OriginalKind::Pdf))));
        forms.push(("Register new version", File(Some(OriginalKind::Docx))));
        forms.push(("Register new version", File(Some(OriginalKind::Image))));
        forms.push(("Register material", File(Some(OriginalKind::Image))));
        forms.push(("Register material", Offline(None)));
        for kind in OfflineKind::ALL {
            forms.push(("Register material", Offline(Some(kind))));
        }
        for (message, field) in SERVER_FIELD_ERRORS {
            // The authoring forms are not `WorkbenchForm` modes: each reads the
            // same table through its own spec, and its rendered form must show
            // the message on the field's control.
            let mut rendered = crate::claim_form::tests::server_message_is_linked(message)
                || crate::review_form::tests::server_message_is_linked(message)
                || crate::objection_forms::tests::server_message_is_linked(message)
                || crate::topic_forms::tests::server_message_is_linked(message)
                || crate::relation_form::tests::server_message_is_linked(message);
            for &(mode, original) in &forms {
                let errors = server_field_errors(mode, original, &ServerFnError::new(*message));
                if renders_field(mode, original, field) {
                    rendered = true;
                    assert_eq!(errors, Fields::from([((*field).into(), (*message).into())]));
                } else {
                    // The same message may link to the field this mode renders instead.
                    assert!(!errors.contains_key(*field));
                    assert!(errors
                        .keys()
                        .all(|linked| renders_field(mode, original, linked)));
                }
            }
            assert!(rendered, "unreachable field mapping: {message}");
        }
        // The rows this table gained for the relation and review forms are
        // there, each tied to its field and shown on a rendered form.
        for (message, field) in [
            (
                "an if-premise cannot become a verified fact directly",
                VERIFICATION_STATE,
            ),
            ("a claim cannot relate to itself", TO_CLAIM),
            ("this claim relation already exists", TO_CLAIM),
        ] {
            assert!(
                SERVER_FIELD_ERRORS.contains(&(message, field)),
                "no row for {message}"
            );
        }
        assert!(crate::review_form::tests::server_message_is_linked(
            "an if-premise cannot become a verified fact directly"
        ));
        for message in [
            "a claim cannot relate to itself",
            "this claim relation already exists",
        ] {
            assert!(crate::relation_form::tests::server_message_is_linked(
                message
            ));
        }
        assert_eq!(
            server_field_errors(
                "Withdraw material",
                File(None),
                &ServerFnError::new("A reason is required")
            ),
            Fields::from([("Reason".into(), "A reason is required".into())])
        );
        let empty = "The Markdown file must not be empty";
        assert_eq!(
            server_field_errors("Register material", File(None), &ServerFnError::new(empty)),
            Fields::from([("Material file".into(), empty.into())])
        );
        assert_eq!(
            server_field_errors(
                "Register new version",
                File(None),
                &ServerFnError::new(empty)
            ),
            Fields::from([("Markdown file".into(), empty.into())])
        );
        // A new version of an original links its channel's errors to its file control.
        for (original, messages) in [
            (
                OriginalKind::Pdf,
                [
                    "Choose a .pdf file",
                    "Upload the PDF original before registering",
                    "The file is not a PDF",
                    "The PDF exceeds the input size limit",
                    "The uploaded original expired; upload the file again",
                ],
            ),
            (
                OriginalKind::Docx,
                [
                    "Choose a .docx file",
                    "Upload the DOCX original before registering",
                    "The file is not a DOCX",
                    "The DOCX exceeds the input size limit",
                    "The uploaded original is missing; upload the file again",
                ],
            ),
        ] {
            for message in messages {
                assert_eq!(
                    server_field_errors(
                        "Register new version",
                        File(Some(original)),
                        &ServerFnError::new(message)
                    ),
                    Fields::from([("Material file".into(), message.into())])
                );
                assert!(server_field_errors(
                    "Register new version",
                    File(None),
                    &ServerFnError::new(message)
                )
                .is_empty());
            }
        }
        for message in [
            "Choose a .md, .pdf, .docx, .png, .jpg or .webp file",
            "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original",
            "Upload the DOCX original before registering",
            "Upload the image original before registering",
            "The file is not a DOCX",
            "The file is not a PNG, JPEG or WebP image",
            "The file is not a PDF, DOCX, PNG, JPEG or WebP original",
            "The DOCX exceeds the input size limit",
            "The image exceeds the input size limit",
            "Only an image takes an interpretation and position",
        ] {
            assert_eq!(
                server_field_errors(
                    "Register material",
                    File(None),
                    &ServerFnError::new(message)
                ),
                Fields::from([("Material file".into(), message.into())])
            );
        }
        for replaced in [
            "Choose a .md or .pdf file",
            "Choose a .md, .pdf or .docx file",
            "Choose a .pdf or .docx file for an uploaded original",
        ] {
            assert!(!SERVER_FIELD_ERRORS
                .iter()
                .any(|(text, _)| *text == replaced));
        }
        // An image form links its interpretation and position errors to those
        // controls, whatever limit the input budget sets; other forms do not.
        for (message, field) in [
            (INTERPRETATION_REQUIRED, INTERPRETATION),
            ("The interpretation exceeds 4000 characters", INTERPRETATION),
            ("The interpretation exceeds 12 characters", INTERPRETATION),
            ("The position exceeds 200 characters", POSITION),
            ("Enter the position on one line", POSITION),
        ] {
            for mode in ["Register material", "Register new version"] {
                assert_eq!(
                    server_field_errors(
                        mode,
                        File(Some(OriginalKind::Image)),
                        &ServerFnError::new(message)
                    ),
                    Fields::from([(field.into(), message.into())])
                );
                assert!(server_field_errors(
                    mode,
                    File(Some(OriginalKind::Pdf)),
                    &ServerFnError::new(message)
                )
                .is_empty());
            }
        }
        for message in [
            "The interpretation exceeds characters",
            "The interpretation exceeds many characters",
            "The position exceeds 200 characters.",
        ] {
            assert!(server_field_errors(
                "Register material",
                File(Some(OriginalKind::Image)),
                &ServerFnError::new(message)
            )
            .is_empty());
        }
        assert_eq!(
            server_field_errors(
                "Register new version",
                File(Some(OriginalKind::Image)),
                &ServerFnError::new("Choose a .png, .jpg or .webp file")
            ),
            Fields::from([(
                "Material file".into(),
                "Choose a .png, .jpg or .webp file".into()
            )])
        );
        for message in [
            "A reason is required.",
            "not found",
            "Topic workbench unavailable",
            "Context changed since you loaded it; reload to compare",
            "Unmapped validation",
        ] {
            assert!(server_field_errors(
                "Withdraw material",
                File(None),
                &ServerFnError::new(message)
            )
            .is_empty());
        }
        assert!(server_field_errors(
            "Withdraw material",
            File(None),
            &ServerFnError::StreamError("A reason is required".into())
        )
        .is_empty());
    }

    #[test]
    fn offline_record_errors_link_to_the_offline_controls_the_kind_renders() {
        let register = |input, message: &str| {
            server_field_errors("Register material", input, &ServerFnError::new(message))
        };
        let linked = |field: &str, message: &str| Fields::from([(field.into(), message.into())]);
        let record = Offline(Some(OfflineKind::Record));
        let explanation = Offline(Some(OfflineKind::Explanation));
        let missing = Offline(Some(OfflineKind::Missing));
        for input in [Offline(None), record, explanation, missing] {
            for (message, field) in [
                (KIND_REQUIRED, OFFLINE_KIND),
                (CONTEXT_REQUIRED, PARTICIPATION_CONTEXT),
                ("Only a missing record takes a reason", OFFLINE_KIND),
                (
                    "A recorder explanation has no direct quote; choose a direct record",
                    OFFLINE_KIND,
                ),
                ("A missing record has no quote or interpretation", OFFLINE_KIND),
                ("The participation context exceeds 1000 characters", PARTICIPATION_CONTEXT),
                (
                    "The participation context must not contain a [quote], [interpretation] or [missing record] line",
                    PARTICIPATION_CONTEXT,
                ),
                (
                    "An offline record takes no file; register the original separately",
                    MATERIAL_INPUT,
                ),
                ("Material title is required", "Material title"),
            ] {
                assert_eq!(register(input, message), linked(field, message));
            }
            // An offline registration renders no file control.
            assert!(
                register(input, "Choose a .md, .pdf, .docx, .png, .jpg or .webp file").is_empty()
            );
        }
        for (input, message, field) in [
            (record, QUOTE_REQUIRED, DIRECT_QUOTE),
            (record, "The quote exceeds 20000 characters", DIRECT_QUOTE),
            (
                record,
                "The quote must not contain a [quote], [interpretation] or [missing record] line",
                DIRECT_QUOTE,
            ),
            (record, "The interpretation exceeds 4000 characters", RECORDER_INTERPRETATION),
            (explanation, RECORDER_INTERPRETATION_REQUIRED, RECORDER_INTERPRETATION),
            (explanation, "The interpretation exceeds 4000 characters", RECORDER_INTERPRETATION),
            (
                explanation,
                "The interpretation must not contain a [quote], [interpretation] or [missing record] line",
                RECORDER_INTERPRETATION,
            ),
            (missing, MISSING_REASON_REQUIRED, MISSING_REASON),
            (missing, "The reason exceeds 1000 characters", MISSING_REASON),
            (
                missing,
                "The reason must not contain a [quote], [interpretation] or [missing record] line",
                MISSING_REASON,
            ),
        ] {
            assert_eq!(register(input, message), linked(field, message));
        }
        // A kind's message never links to a control the kind does not render.
        assert!(register(explanation, QUOTE_REQUIRED).is_empty());
        assert!(register(missing, "The interpretation exceeds 4000 characters").is_empty());
        assert!(register(Offline(None), "The quote exceeds 20000 characters").is_empty());
        // The interpretation limit keeps naming an image's own control.
        assert_eq!(
            register(
                File(Some(OriginalKind::Image)),
                "The interpretation exceeds 4000 characters"
            ),
            linked(INTERPRETATION, "The interpretation exceeds 4000 characters")
        );
        assert!(register(File(None), CONTEXT_REQUIRED).is_empty());
        assert!(server_field_errors(
            "Register new version",
            File(None),
            &ServerFnError::new(MISSING_REASON_REQUIRED)
        )
        .is_empty());
    }

    #[test]
    fn offline_registration_renders_only_its_kinds_controls() {
        let rendered = |input| {
            [
                MATERIAL_INPUT,
                "Material file",
                OFFLINE_KIND,
                PARTICIPATION_CONTEXT,
                DIRECT_QUOTE,
                RECORDER_INTERPRETATION,
                MISSING_REASON,
                INTERPRETATION,
            ]
            .into_iter()
            .filter(|field| renders_field("Register material", input, field))
            .collect::<Vec<_>>()
        };
        assert_eq!(rendered(File(None)), [MATERIAL_INPUT, "Material file"]);
        assert_eq!(
            rendered(File(Some(OriginalKind::Image))),
            [MATERIAL_INPUT, "Material file", INTERPRETATION]
        );
        assert_eq!(
            rendered(Offline(None)),
            [MATERIAL_INPUT, OFFLINE_KIND, PARTICIPATION_CONTEXT]
        );
        assert_eq!(
            rendered(Offline(Some(OfflineKind::Record))),
            [
                MATERIAL_INPUT,
                OFFLINE_KIND,
                PARTICIPATION_CONTEXT,
                DIRECT_QUOTE,
                RECORDER_INTERPRETATION
            ]
        );
        assert_eq!(
            rendered(Offline(Some(OfflineKind::Explanation))),
            [
                MATERIAL_INPUT,
                OFFLINE_KIND,
                PARTICIPATION_CONTEXT,
                RECORDER_INTERPRETATION
            ]
        );
        assert_eq!(
            rendered(Offline(Some(OfflineKind::Missing))),
            [
                MATERIAL_INPUT,
                OFFLINE_KIND,
                PARTICIPATION_CONTEXT,
                MISSING_REASON
            ]
        );
        // Only a registration takes an offline record.
        let offline = Fields::from([
            (MATERIAL_INPUT.into(), OFFLINE_INPUT.into()),
            (OFFLINE_KIND.into(), "Missing".into()),
        ]);
        assert_eq!(
            material_input("Register material", None, &offline),
            Offline(Some(OfflineKind::Missing))
        );
        assert_eq!(
            material_input("Register new version", Some(OriginalKind::Pdf), &offline),
            File(Some(OriginalKind::Pdf))
        );
        let unchosen = Fields::from([(MATERIAL_INPUT.into(), OFFLINE_INPUT.into())]);
        assert_eq!(
            material_input("Register material", None, &unchosen),
            Offline(None)
        );
        let file = Fields::from([(MATERIAL_INPUT.into(), FILE_INPUT.into())]);
        assert_eq!(
            material_input("Register material", Some(OriginalKind::Image), &file),
            File(Some(OriginalKind::Image))
        );
        assert_eq!(
            material_input("Register material", None, &Fields::new()),
            File(None)
        );
        for kind in OfflineKind::ALL {
            assert_eq!(OfflineKind::of_wire(kind.wire()), Some(kind));
        }
        assert_eq!(OfflineKind::of_wire("Direct record"), None);
        assert_eq!(OfflineKind::of_wire(""), None);
    }

    #[test]
    fn offline_records_send_only_the_fields_their_kind_takes() {
        let fields = Fields::from([
            (
                PARTICIPATION_CONTEXT.into(),
                "Mina (chair), Joon (note-taker)".into(),
            ),
            (DIRECT_QUOTE.into(), "\"Draft by Friday\"".into()),
            (RECORDER_INTERPRETATION.into(), "Read as a deadline".into()),
            (MISSING_REASON.into(), "Nobody took notes".into()),
        ]);
        let context = || "Mina (chair), Joon (note-taker)".to_owned();
        assert_eq!(
            offline_record(OfflineKind::Record, &fields),
            OfflineRecordWire {
                kind: "Record".into(),
                participation_context: context(),
                quote: Some("\"Draft by Friday\"".into()),
                interpretation: Some("Read as a deadline".into()),
                reason: None,
            }
        );
        assert_eq!(
            offline_record(OfflineKind::Explanation, &fields),
            OfflineRecordWire {
                kind: "Explanation".into(),
                participation_context: context(),
                quote: None,
                interpretation: Some("Read as a deadline".into()),
                reason: None,
            }
        );
        assert_eq!(
            offline_record(OfflineKind::Missing, &fields),
            OfflineRecordWire {
                kind: "Missing".into(),
                participation_context: context(),
                quote: None,
                interpretation: None,
                reason: Some("Nobody took notes".into()),
            }
        );
        // A direct record's blank interpretation is absent, not empty.
        let quoted = Fields::from([
            (PARTICIPATION_CONTEXT.into(), context()),
            (DIRECT_QUOTE.into(), "Draft by Friday".into()),
            (RECORDER_INTERPRETATION.into(), "  ".into()),
        ]);
        assert_eq!(
            offline_record(OfflineKind::Record, &quoted).interpretation,
            None
        );
    }

    #[test]
    fn offline_client_errors_name_each_blank_required_control() {
        let offline = |kind| {
            workbench_field_errors("Register material", Offline(kind), &Fields::new(), false)
        };
        let error = |message: &str| format!("{message}.");
        assert_eq!(
            offline(None),
            Fields::from([
                (OFFLINE_KIND.into(), error(KIND_REQUIRED)),
                (PARTICIPATION_CONTEXT.into(), error(CONTEXT_REQUIRED)),
            ])
        );
        for (kind, field, message) in [
            (OfflineKind::Record, DIRECT_QUOTE, QUOTE_REQUIRED),
            (
                OfflineKind::Explanation,
                RECORDER_INTERPRETATION,
                RECORDER_INTERPRETATION_REQUIRED,
            ),
            (
                OfflineKind::Missing,
                MISSING_REASON,
                MISSING_REASON_REQUIRED,
            ),
        ] {
            // No file is required, only the context and the kind's own field.
            assert_eq!(
                offline(Some(kind)),
                Fields::from([
                    (PARTICIPATION_CONTEXT.into(), error(CONTEXT_REQUIRED)),
                    (field.into(), error(message)),
                ])
            );
        }
        // A whitespace-only context is blank; a direct record's interpretation is optional.
        let fields = Fields::from([
            (PARTICIPATION_CONTEXT.into(), " \n ".into()),
            (DIRECT_QUOTE.into(), "Draft by Friday".into()),
        ]);
        assert_eq!(
            offline_missing(Some(OfflineKind::Record), &fields),
            [(PARTICIPATION_CONTEXT, CONTEXT_REQUIRED)]
        );
        let fields = Fields::from([
            (PARTICIPATION_CONTEXT.into(), "Mina (chair)".into()),
            (DIRECT_QUOTE.into(), "Draft by Friday".into()),
        ]);
        assert!(workbench_field_errors(
            "Register material",
            Offline(Some(OfflineKind::Record)),
            &fields,
            false
        )
        .is_empty());
    }

    #[test]
    fn client_errors_cover_file_reason_and_date() {
        let errors =
            workbench_field_errors("Register new version", File(None), &Fields::new(), false);
        assert_eq!(
            errors,
            Fields::from([
                (
                    "Markdown file".into(),
                    "Choose a non-empty UTF-8 .md file.".into()
                ),
                (
                    "Reason for new version".into(),
                    "Reason for new version is required.".into()
                ),
            ])
        );
        let fields = Fields::from([("Reason for new version".into(), "A revision".into())]);
        assert!(
            workbench_field_errors("Register new version", File(None), &fields, true).is_empty()
        );
        for (original, required) in [
            (OriginalKind::Pdf, "Choose a .pdf file."),
            (OriginalKind::Docx, "Choose a .docx file."),
        ] {
            assert_eq!(
                workbench_field_errors(
                    "Register new version",
                    File(Some(original)),
                    &fields,
                    false
                ),
                Fields::from([("Material file".into(), required.into())])
            );
        }
        let required = format!("{INTERPRETATION_REQUIRED}.");
        assert_eq!(
            workbench_field_errors(
                "Register new version",
                File(Some(OriginalKind::Image)),
                &fields,
                false
            ),
            Fields::from([
                (
                    "Material file".into(),
                    "Choose a .png, .jpg or .webp file.".into()
                ),
                (INTERPRETATION.into(), required.clone()),
                (POSITION.into(), required.clone()),
            ])
        );
        let interpreted = Fields::from([
            (INTERPRETATION.into(), "The sign reads Exit".into()),
            (POSITION.into(), "  ".into()),
        ]);
        assert_eq!(
            workbench_field_errors(
                "Register material",
                File(Some(OriginalKind::Image)),
                &interpreted,
                true
            ),
            Fields::from([(POSITION.into(), required.clone())])
        );
        let interpreted = Fields::from([
            (INTERPRETATION.into(), "The sign reads Exit".into()),
            (POSITION.into(), "top-right sign".into()),
        ]);
        assert!(workbench_field_errors(
            "Register material",
            File(Some(OriginalKind::Image)),
            &interpreted,
            true
        )
        .is_empty());
        // A PDF or Markdown form never asks for an interpretation.
        assert!(workbench_field_errors(
            "Register material",
            File(Some(OriginalKind::Pdf)),
            &Fields::new(),
            true
        )
        .is_empty());
        assert_eq!(
            workbench_field_errors("Register material", File(None), &Fields::new(), false),
            Fields::from([(
                "Material file".into(),
                "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image.".into()
            )])
        );
        let fields = Fields::from([(AUTHORED_ON.into(), "not a date".into())]);
        assert_eq!(
            workbench_field_errors("Register material", File(None), &fields, true),
            Fields::from([(
                AUTHORED_ON.into(),
                "Authored on must be a calendar date, or blank for Unknown.".into()
            )])
        );
        assert!(
            workbench_field_errors("Register material", File(None), &Fields::new(), true)
                .is_empty()
        );
    }

    #[test]
    fn file_controls_accept_only_the_forms_channels() {
        assert_eq!(
            file_accept("Register material", None),
            ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp"
        );
        assert_eq!(
            file_accept("Register new version", Some(OriginalKind::Image)),
            ".png,.jpg,.jpeg,.webp"
        );
        assert_eq!(
            file_field("Register new version", Some(OriginalKind::Image)),
            "Material file"
        );
        assert_eq!(file_accept("Register new version", None), ".md");
        assert_eq!(
            file_accept("Register new version", Some(OriginalKind::Pdf)),
            ".pdf"
        );
        assert_eq!(
            file_accept("Register new version", Some(OriginalKind::Docx)),
            ".docx"
        );
        assert_eq!(file_field("Register new version", None), "Markdown file");
        assert_eq!(
            file_field("Register new version", Some(OriginalKind::Docx)),
            "Material file"
        );
        assert_eq!(
            OriginalKind::of_filename("Brief.PDF"),
            Some(OriginalKind::Pdf)
        );
        assert_eq!(
            OriginalKind::of_filename("notes.docx"),
            Some(OriginalKind::Docx)
        );
        for name in ["scan.png", "Scan.JPG", "photo.jpeg", "photo.WebP"] {
            assert_eq!(OriginalKind::of_filename(name), Some(OriginalKind::Image));
        }
        assert_eq!(OriginalKind::of_filename("notes.md"), None);
        assert_eq!(OriginalKind::of_filename("notes.doc"), None);
        assert_eq!(OriginalKind::of_filename("anim.gif"), None);
        assert_eq!(OriginalKind::of_filename("logo.svg"), None);
        assert_eq!(OriginalKind::of_channel("PDF"), Some(OriginalKind::Pdf));
        assert_eq!(OriginalKind::of_channel("DOCX"), Some(OriginalKind::Docx));
        assert_eq!(OriginalKind::of_channel("Image"), Some(OriginalKind::Image));
        assert_eq!(OriginalKind::of_channel("Markdown"), None);
        assert!(OriginalKind::Pdf.matches("a.pdf", b"%PDF-1.4"));
        assert!(OriginalKind::Docx.matches("a.docx", b"PK\x03\x04rest"));
        assert!(!OriginalKind::Pdf.matches("a.pdf", b"PK\x03\x04rest"));
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x10JFIF";
        let webp = b"RIFF\x1a\0\0\0WEBPVP8L";
        assert!(OriginalKind::Image.matches("scan.PNG", png));
        assert!(OriginalKind::Image.matches("scan.jpg", jpeg));
        assert!(OriginalKind::Image.matches("scan.jpeg", jpeg));
        assert!(OriginalKind::Image.matches("scan.webp", webp));
        // The extension must name the format the signature shows.
        assert!(!OriginalKind::Image.matches("scan.png", jpeg));
        assert!(!OriginalKind::Image.matches("scan.jpg", png));
        assert!(!OriginalKind::Image.matches("scan.webp", b"RIFF\x1a\0\0\0WAVEfmt "));
        assert!(!OriginalKind::Image.matches("scan.webp", b"RIFF"));
        assert!(!OriginalKind::Image.matches("scan.gif", b"GIF89a"));
        assert!(!OriginalKind::Image.matches("scan.png", b"not a png"));
    }

    #[test]
    fn image_bodies_split_into_position_and_interpretation() {
        assert_eq!(
            image_interpretation(
                "[region: top-right sign]\n\nThe sign reads Exit\nand points left"
            ),
            Some(("top-right sign", "The sign reads Exit\nand points left"))
        );
        assert_eq!(
            image_interpretation("[region: whole page]"),
            Some(("whole page", ""))
        );
        assert_eq!(image_interpretation("[page 1]\nText"), None);
        assert_eq!(image_interpretation("Plain text"), None);
        assert_eq!(image_interpretation(""), None);
    }

    #[test]
    fn offline_bodies_split_into_quote_interpretation_and_reason_blocks() {
        let blocks = |quote, interpretation, reason| {
            Some(OfflineBlocks {
                quote,
                interpretation,
                reason,
            })
        };
        assert_eq!(
            offline_blocks("[quote]\n\"Draft by Friday\" — minutes p. 2\n\n[interpretation]\nRead as a deadline"),
            blocks(
                Some("\"Draft by Friday\" — minutes p. 2"),
                Some("Read as a deadline"),
                None
            )
        );
        // A block's text keeps its own blank lines; only the separator goes.
        assert_eq!(
            offline_blocks("[quote]\nFirst line\n\nSecond paragraph\n\n[interpretation]\nA\n\nB"),
            blocks(Some("First line\n\nSecond paragraph"), Some("A\n\nB"), None)
        );
        assert_eq!(
            offline_blocks("[quote]\nOnly the quote"),
            blocks(Some("Only the quote"), None, None)
        );
        assert_eq!(
            offline_blocks("[interpretation]\nThe recorder recalls agreement"),
            blocks(None, Some("The recorder recalls agreement"), None)
        );
        assert_eq!(
            offline_blocks("[missing record]\nNobody took notes"),
            blocks(None, None, Some("Nobody took notes"))
        );
        assert_eq!(offline_blocks("Plain Markdown"), None);
        assert_eq!(offline_blocks("[region: top]\n\nText"), None);
        assert_eq!(offline_blocks(""), None);
    }

    #[test]
    fn only_unconfirmed_versions_are_withheld_from_evidence_and_ai_material() {
        let material = |extraction: Option<&str>| MaterialWire {
            material_id: Uuid::from_u128(1),
            title: "Brief".into(),
            contributor: "Owner".into(),
            version: 1,
            registered_at_micros: 0,
            audience: "Topic members".into(),
            can_share: false,
            can_revise: true,
            versions: Vec::new(),
            original_location: "Unknown".into(),
            source_revision: "Unknown".into(),
            authored_at_micros: None,
            channel: "PDF".into(),
            digest: None,
            size_bytes: None,
            extraction: extraction.map(Into::into),
            extraction_reason: None,
            has_original: extraction.is_some(),
            unconfirmed: extraction == Some(UNCONFIRMED_EXTRACTION),
            excluded: extraction == Some(UNCONFIRMED_EXTRACTION),
            can_withdraw: true,
            can_report_access_lost: true,
            withdrawal: None,
            access_losses: Vec::new(),
            offline: None,
            online: None,
        };
        assert!(citable(&material(None)));
        let unavailable = MaterialWire {
            excluded: true,
            ..material(None)
        };
        assert!(!citable(&unavailable));
        assert!(citable(&material(Some(EXTRACTED))));
        assert!(!citable(&material(Some(UNCONFIRMED_EXTRACTION))));
        // An image is always an unconfirmed contributor interpretation.
        let image = MaterialWire {
            channel: "Image".into(),
            extraction_reason: Some("Interpretation entered by a contributor; not verified".into()),
            ..material(Some(UNCONFIRMED_EXTRACTION))
        };
        assert!(!citable(&image));
        // The server's judgment decides, not the extraction label: an offline
        // record has none, and only a direct record is citable.
        let offline = |kind: &str, status: Option<&str>| MaterialWire {
            channel: "Offline record".into(),
            unconfirmed: status.is_some(),
            excluded: status.is_some(),
            offline: Some(OfflineMaterialWire {
                kind: kind.into(),
                participation_context: "Mina (chair)".into(),
                status: status.map(Into::into),
            }),
            can_revise: false,
            ..material(None)
        };
        assert!(citable(&offline("Direct record", None)));
        assert!(!citable(&offline(
            "Recorder explanation",
            Some("Recorder explanation — not verified")
        )));
        assert!(!citable(&offline(
            "Missing record",
            Some("Missing record — not evidence")
        )));
    }

    #[test]
    fn originals_open_the_current_version_unless_one_is_chosen() {
        let (topic, material) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let path = format!("/api/topics/{topic}/materials/{material}/original");
        assert_eq!(original_href(topic, material, None), path);
        assert_eq!(
            original_href(topic, material, Some(2)),
            format!("{path}?version=2")
        );
    }

    #[test]
    fn field_error_ids_use_scoped_lowercase_slugs() {
        assert_eq!(
            field_error_id("review-one", "Review result"),
            "review-one-review-result-error"
        );
        assert_eq!(
            field_error_id("material", AUTHORED_ON),
            "material-authored-on--utc-date--error"
        );
        assert_ne!(
            field_error_id("review-one", "Review result"),
            field_error_id("review-two", "Review result")
        );
    }

    #[component]
    fn ControlsHarness(with_errors: bool) -> Element {
        let fields = use_signal(Fields::new);
        let errors = use_signal(move || {
            if with_errors {
                Fields::from([
                    ("Reason".into(), "Enter a reason.".into()),
                    ("Position".into(), "Choose a position explicitly.".into()),
                ])
            } else {
                Fields::new()
            }
        });
        rsx! {
            TextField { name: "Reason", fields, errors, scope: "text", multiline: true }
            TextField { name: "Reason", fields, errors, scope: "input" }
            Choice { name: "Position", fields, errors, scope: "choice", options: vec![("Support".into(), "Support".into())] }
        }
    }

    #[test]
    fn controls_render_linked_roleless_errors_outside_labels_only_when_invalid() {
        for with_errors in [false, true] {
            let mut vdom =
                VirtualDom::new_with_props(ControlsHarness, ControlsHarnessProps { with_errors });
            vdom.rebuild_in_place();
            let html = dioxus_ssr::render(&vdom);
            assert!(
                !html.contains("role="),
                "inline errors must not add live regions"
            );
            if with_errors {
                assert_eq!(html.matches("aria-invalid=\"true\"").count(), 3);
                for id in [
                    "text-reason-error",
                    "input-reason-error",
                    "choice-position-error",
                ] {
                    assert!(html.contains(&format!("aria-describedby=\"{id}\"")));
                    assert!(html.contains(&format!("</label><p id=\"{id}\">")));
                }
                assert!(html.contains("Enter a reason."));
                assert!(html.contains("Choose a position explicitly."));
            } else {
                assert!(!html.contains("aria-invalid"));
                assert!(!html.contains("aria-describedby"));
                assert!(!html.contains("<p"));
            }
        }
    }

    #[test]
    fn submission_failures_distinguish_rejection_from_unknown_outcomes() {
        // The code, never the message text, says the topic is unreachable.
        assert_eq!(
            submission_failure(crate::routes::topic_refused("not found")),
            ("Topic unavailable".into(), false)
        );
        let (message, reset) = submission_failure(ServerFnError::new("not found"));
        assert!(!reset);
        assert!(
            message.starts_with("Not committed: not found."),
            "{message}"
        );
        let (message, reset) = submission_failure(ServerFnError::new(
            "Context changed since you loaded it; reload to compare",
        ));
        assert!(reset);
        assert!(message.starts_with("Not committed:"));
        assert!(message.contains("Your inputs are retained."));
        let (message, reset) = submission_failure(ServerFnError::new("A condition is required"));
        assert!(!reset);
        assert!(message.starts_with("Not committed:"));
        let (message, reset) =
            submission_failure(ServerFnError::StreamError("not found conflict".into()));
        assert!(!reset);
        assert!(message.starts_with("Outcome unknown:"));
        assert!(message.contains("same request is reused"));
        let (message, reset) =
            submission_failure(ServerFnError::new("Topic workbench unavailable"));
        assert!(!reset);
        assert!(message.starts_with("Outcome unknown:"));
        assert!(message.contains("Your inputs are retained"));
        assert!(message.contains("same request is reused"));
    }

    #[test]
    fn authored_dates_round_trip_through_utc_microseconds() {
        assert_eq!(date_micros("1970-01-01"), Some(0));
        assert_eq!(date_micros("1969-12-31"), Some(-86_400_000_000));
        for date in [
            "1969-12-31",
            "2000-02-29",
            "2024-03-01",
            "2026-10-17",
            "1600-01-01",
        ] {
            assert_eq!(utc_date(date_micros(date).unwrap()), format!("{date} UTC"));
        }
        assert_eq!(date_micros("2026-13-01"), None);
        assert_eq!(date_micros("not a date"), None);
    }

    #[test]
    fn upload_rejections_carry_the_server_reason_and_others_stay_retryable() {
        assert_eq!(
            upload_failure(413, "The PDF exceeds the input size limit\n"),
            UploadFailure::Rejected("The PDF exceeds the input size limit".into())
        );
        assert_eq!(
            upload_failure(422, "The file is not a PDF"),
            UploadFailure::Rejected("The file is not a PDF".into())
        );
        assert_eq!(
            upload_failure(413, "The DOCX exceeds the input size limit"),
            UploadFailure::Rejected("The DOCX exceeds the input size limit".into())
        );
        assert_eq!(upload_failure(404, "not found"), UploadFailure::NotFound);
        assert_eq!(upload_failure(422, " "), UploadFailure::Unavailable);
        assert_eq!(
            upload_failure(503, "unavailable"),
            UploadFailure::Unavailable
        );
        assert_eq!(upload_failure(0, ""), UploadFailure::Unavailable);
        for message in [
            "The PDF exceeds the input size limit",
            "The file is not a PDF",
            "The DOCX exceeds the input size limit",
            "The file is not a DOCX",
            "The image exceeds the input size limit",
            "The file is not a PNG, JPEG or WebP image",
            "The file is not a PDF, DOCX, PNG, JPEG or WebP original",
        ] {
            assert!(SERVER_FIELD_ERRORS
                .iter()
                .any(|(text, field)| *text == message
                    && *field == file_field("Register material", None)));
        }
    }

    #[test]
    fn digest_prefix_shows_twelve_hex_digits() {
        let digest = "0123456789abcdef".repeat(4);
        assert_eq!(digest_prefix(&digest), "0123456789ab");
        assert_eq!(digest_prefix("abc"), "abc");
    }
}

#[cfg(test)]
mod withdrawal_tests {
    use super::*;
    #[test]
    fn inaccessible_evidence_is_only_a_count_and_independent_review_limit() {
        assert_eq!(crate::claim_record::inaccessible_line(crate::i18n::Text::new(ideapot_wire::UiLocale::En), 2), "2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal");
    }
    #[test]
    fn source_change_forms_require_a_reason_without_a_file() {
        for mode in ["Withdraw material", "Report original location unavailable"] {
            let errors =
                workbench_field_errors(mode, MaterialInput::File(None), &Fields::new(), false);
            assert_eq!(
                errors,
                Fields::from([("Reason".into(), "A reason is required.".into())])
            );
            assert!(workbench_field_errors(
                mode,
                MaterialInput::File(None),
                &Fields::from([("Reason".into(), "Source unavailable".into())]),
                false
            )
            .is_empty());
            assert!(renders_field(mode, MaterialInput::File(None), "Reason"));
        }
    }
}

#[cfg(test)]
mod objection_tests {
    use super::*;
    use ideapot_wire::workbench::{
        ObjectionCorrectionWire, ObjectionPositionWire, ObjectionResolutionWire, ObjectionWire,
    };

    fn claim() -> ClaimWire {
        ClaimWire {
            claim_id: Uuid::from_u128(1),
            version: 2,
            body: "A disputed assertion".into(),
            form: "Claim".into(),
            state: "Verified fact".into(),
            contributor: "owner".into(),
            evidence: vec![],
            inaccessible_evidence_count: 0,
            condition: None,
            scope: None,
            review_history: vec![],
            evidence_unavailable_count: 0,
            private_material_revisions: vec![],
            interprets: vec![],
            meaning_corrections: vec![],
            objections: vec![ObjectionWire {
                objection_id: Uuid::from_u128(2),
                version: 3,
                status: "Accepted".into(),
                raised_by: "member".into(),
                raised_at_micros: 0,
                cited_evidence: None,
                inaccessible_evidence_count: 1,
                reason: "The conclusion needs checking".into(),
                positions: vec![ObjectionPositionWire {
                    member: "owner".into(),
                    known_reason: None,
                    recorded_at_micros: 1,
                }],
                resolutions: vec![ObjectionResolutionWire {
                    status: "Accepted".into(),
                    resolved_by: "member".into(),
                    known_reason: None,
                    recorded_at_micros: 2,
                }],
                correction: Some(ObjectionCorrectionWire {
                    previous_state: "Uncertainty".into(),
                    state: "Verified fact".into(),
                    result: "Confirmed against public evidence".into(),
                }),
            }],
        }
    }

    #[component]
    fn Harness() -> Element {
        let claim = claim();
        let data = std::rc::Rc::new(crate::form::tests::fixtures::topic_data(
            vec![claim.clone()],
        ));
        crate::test_support::provide_frame(&data);
        let selected_objection = use_signal(|| None);
        rsx! { Objections { data, claim, reload_generation: 0, selected_objection, current: Area::Evidence } }
    }

    #[test]
    fn objections_render_explicit_facts_privacy_limit_and_correction_history() {
        let mut vdom = VirtualDom::new(Harness);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains(
            "aria-labelledby=\"objections-heading-00000000-0000-0000-0000-000000000001\""
        ));
        assert!(html.contains(">Objections</h4>"));
        assert!(!html.contains("member maintained"));
        assert!(html.contains("owner maintained their position"));
        assert_eq!(html.matches("No reason recorded").count(), 2);
        assert!(html.contains("a limit of independent review, not a rebuttal"));
        assert!(html.contains("Corrected after objection: Uncertainty → Verified fact; result Confirmed against public evidence"));
        assert!(
            html.contains("href=\"#claim-history-content-00000000-0000-0000-0000-000000000001\"")
        );
        // The raise form opens beside the list: a closed region and its opener.
        assert!(html.contains("Audience: Topic members"));
        assert!(html.contains("Target claim: A disputed assertion · version 2"));
        assert!(html.contains("id=\"raise-objection-00000000-0000-0000-0000-000000000001-toggle\""));
        assert!(
            html.contains("id=\"maintain-objection-00000000-0000-0000-0000-000000000002-toggle\"")
        );
        assert!(!html.contains("Target evidence:"));
        // A finished objection can no longer be resolved: neither the button nor
        // the form is drawn.
        assert!(!html.contains("aria-label=\"Resolve objection\""));
        assert!(!html.contains("Resolve this objection"));
        assert!(!html.contains("Directed relations"));
    }

    #[test]
    fn correction_stale_notice_uses_the_same_safe_label_for_sharing() {
        let mut vdom = VirtualDom::new(
            || rsx! { crate::sharing::StaleNotice { reasons: vec![ideapot_wire::AiStaleReasonWire::ClaimCorrected] } },
        );
        vdom.rebuild_in_place();
        assert!(dioxus_ssr::render(&vdom).contains("Claim corrected after an objection"));
    }
}

#[cfg(test)]
mod invariant_history_tests {
    use super::*;

    #[test]
    fn history_renders_each_versions_values_actor_time_and_only_recorded_reasons() {
        let mut vdom = VirtualDom::new(|| {
            rsx! {
                InvariantHistory {
                    topic_id: Uuid::from_u128(7),
                    invariant_id: Uuid::from_u128(8),
                    history: vec![
                        InvariantHistoryWire {
                            version: 1,
                            statement: "Original requirement".into(),
                            source: "Original policy".into(),
                            applicability: "Initial releases".into(),
                            reason: None,
                            changed_by: "proposer".into(),
                            changed_at_micros: 1_700_000_000_000_000,
                        },
                        InvariantHistoryWire {
                            version: 2,
                            statement: "Revised requirement".into(),
                            source: "Revised policy".into(),
                            applicability: "Every release".into(),
                            reason: Some("Clarify the review".into()),
                            changed_by: "reviser".into(),
                            changed_at_micros: 1_700_000_001_000_000,
                        },
                    ],
                }
            }
        });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        for text in [
            "Change history",
            "Version 1",
            "Version 2",
            "Statement: Original requirement",
            "Source: Original policy",
            "Applicability: Initial releases",
            "Statement: Revised requirement",
            "Source: Revised policy",
            "Applicability: Every release",
            "Reason: Clarify the review",
            "Changed by proposer at",
            "Changed by reviser at",
        ] {
            assert!(html.contains(text), "missing {text}");
        }
        assert!(html.contains(&utc(1_700_000_000_000_000)));
        assert!(html.contains(&utc(1_700_000_001_000_000)));
        assert_eq!(html.matches("Reason:").count(), 1);
        // Only a revision (version 2 and later) links to S-09, after its own lines.
        let link = "<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact\">Review the impact</a>";
        assert_eq!(html.matches(link).count(), 1, "{html}");
        assert!(html.find("Changed by reviser at").unwrap() < html.find(link).unwrap());
        assert!(html.find("Version 2").unwrap() < html.find(link).unwrap());
    }

    #[test]
    fn invariant_stale_notice_uses_safe_generic_label() {
        let mut vdom = VirtualDom::new(|| {
            rsx! {
                crate::sharing::StaleNotice {
                    reasons: vec![ideapot_wire::AiStaleReasonWire::InvariantRevised],
                }
            }
        });
        vdom.rebuild_in_place();
        assert!(dioxus_ssr::render(&vdom).contains("Invariant revised"));
    }
}

#[cfg(test)]
mod interpretation_tests {
    use super::*;
    use ideapot_wire::client_relay::ClientStatementKindWire;
    use ideapot_wire::ChangeKind;

    const TOPIC: u128 = 3;

    /// An answer to `question`, or an opinion when there is none.
    fn candidate(statement: u64, question: Option<u64>) -> ClientStatementCandidateWire {
        ClientStatementCandidateWire {
            statement,
            version: 1,
            kind: if question.is_some() {
                ClientStatementKindWire::Answer
            } else {
                ClientStatementKindWire::Opinion
            },
            question,
            recorder: "consultant".into(),
            source_time_micros: 86_400_000_000,
            superseded_by: None,
        }
    }

    fn cite(statement: u64) -> ClientStatementCitationWire {
        ClientStatementCitationWire {
            statement,
            version: 1,
        }
    }

    fn claim(interprets: Vec<ClientStatementCitationWire>) -> ClaimWire {
        ClaimWire {
            claim_id: Uuid::from_u128(1),
            version: 2,
            body: "Monthly archiving is enough".into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            contributor: "owner".into(),
            evidence: vec![],
            inaccessible_evidence_count: 0,
            condition: Some("Until the pilot ends".into()),
            scope: None,
            review_history: vec![],
            evidence_unavailable_count: 0,
            private_material_revisions: vec![],
            objections: vec![],
            interprets,
            meaning_corrections: vec![],
        }
    }

    #[component]
    fn FormHarness(mode: &'static str) -> Element {
        rsx! {
            WorkbenchForm { topic_id: Uuid::from_u128(TOPIC), mode, target: None, viewed_version: 2, reload_generation: 0, oncommitted: |_| {} }
        }
    }

    fn render_form(mode: &'static str) -> String {
        let mut vdom = VirtualDom::new_with_props(FormHarness, FormHarnessProps { mode });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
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

    #[test]
    fn the_material_form_offers_online_material_as_a_third_input_and_no_online_controls_until_chosen(
    ) {
        let html = render_form("Register material");
        assert_in_order(&html, &["File", "Offline record", "Online material"]);
        // Online controls (and the context they need) only appear once chosen.
        assert!(!html.contains("Preview online material"), "{html}");
        assert!(!html.contains("Online source"), "{html}");
        // The generic title and the file input still serve the file path.
        assert!(html.contains("Material title"), "{html}");
    }

    fn relay_workbench(statements: Vec<ClientStatementCandidateWire>) -> TopicWorkbenchWire {
        TopicWorkbenchWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(TOPIC),
            title: "Topic".into(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            purpose_change: None,
            topic_version: 4,
            read_at_micros: 0,
            related_members: vec![],
            invariants: vec![],
            materials: vec![],
            claims: vec![],
            relations: vec![],
            summary: vec![],
            inaccessible_evidence_count: 0,
            client_statements: statements,
        }
    }

    fn en() -> crate::i18n::Text {
        crate::i18n::Text::new(ideapot_wire::UiLocale::En)
    }

    #[component]
    fn ReviewLineHarness(data: TopicWorkbenchWire, claim: ClaimWire) -> Element {
        client_statement_review(en(), &data, &claim)
    }

    #[test]
    fn a_claim_citing_a_changed_statement_links_each_change_to_s11() {
        let mut corrected = candidate(1, Some(1));
        corrected.version = 2;
        let mut superseded = candidate(2, None);
        superseded.superseded_by = Some(4);
        let mut middle = candidate(4, None);
        middle.superseded_by = Some(5);
        let data = relay_workbench(vec![corrected, superseded, middle, candidate(5, None)]);
        let citing = claim(vec![cite(1), cite(2)]);
        assert!(data.claim_cited_client_statement_changed(&citing));
        assert_eq!(
            client_statement_changes(en(), &data, &citing),
            vec![
                (
                    1,
                    "Client statement 1 (now wording v2; cited v1)".to_owned()
                ),
                (
                    2,
                    "Client statement 2 (superseded by statement 5)".to_owned()
                ),
            ]
        );
        let mut vdom = VirtualDom::new_with_props(
            ReviewLineHarness,
            ReviewLineHarnessProps {
                data: data.clone(),
                claim: citing.clone(),
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        let id = "claim-00000000-0000-0000-0000-000000000001";
        let relay = "/topics/00000000-0000-0000-0000-000000000003/client-relay";
        assert_eq!(
            html,
            format!(
                "<p id=\"{id}-client-statement-changed\" class=\"claim-record__row\">Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.</p><ul id=\"{id}-client-statement-changes\" class=\"claim-record__row\"><li><a class=\"link-control\" href=\"{relay}#client-statement-1\">Client statement 1 (now wording v2; cited v1)</a></li><li><a class=\"link-control\" href=\"{relay}#client-statement-2\">Client statement 2 (superseded by statement 5)</a></li></ul>"
            )
        );
        // Citing the latest statement of the chain too interprets the change
        // itself: only the correction is left.
        let both = claim(vec![cite(1), cite(2), cite(5)]);
        assert_eq!(
            client_statement_changes(en(), &data, &both),
            vec![(
                1,
                "Client statement 1 (now wording v2; cited v1)".to_owned()
            )]
        );
        // Current citations need no review.
        let current = claim(vec![
            ClientStatementCitationWire {
                statement: 1,
                version: 2,
            },
            cite(5),
        ]);
        assert!(!data.claim_cited_client_statement_changed(&current));
        assert!(client_statement_changes(en(), &data, &current).is_empty());
        assert_eq!(data.claim_review_need(&current), None);
    }

    #[component]
    fn InterpretationHarness(
        claim: ClaimWire,
        statements: Vec<ClientStatementCandidateWire>,
    ) -> Element {
        claim_interpretation(en(), Uuid::from_u128(TOPIC), &claim, &statements)
    }

    #[test]
    fn a_citing_claim_is_labelled_as_the_teams_interpretation_and_links_each_statement_to_s11() {
        let mut vdom = VirtualDom::new_with_props(
            InterpretationHarness,
            InterpretationHarnessProps {
                claim: claim(vec![cite(1), cite(2)]),
                statements: vec![candidate(1, Some(1)), candidate(2, None)],
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        let id = "claim-00000000-0000-0000-0000-000000000001";
        let relay = "/topics/00000000-0000-0000-0000-000000000003/client-relay";
        assert_eq!(
            html,
            format!(
                "<p id=\"{id}-interpretation\" class=\"claim-record__row\" data-record-kind=\"team_interpretation\">Team interpretation (written by the team, not a client statement) of:</p><ul id=\"{id}-interprets\" class=\"claim-record__row\"><li><a class=\"link-control\" href=\"{relay}#client-statement-1\">Client statement 1 (client answer to question 1)</a></li><li><a class=\"link-control\" href=\"{relay}#client-statement-2\">Client statement 2 (client opinion)</a></li></ul>"
            )
        );
        assert_eq!(cited_statement_text(en(), 5, &[]), "Client statement 5");
    }

    #[component]
    fn MeaningReviewHarness(claim: ClaimWire) -> Element {
        meaning_correction_review(en(), Uuid::from_u128(TOPIC), &claim)
    }

    #[test]
    fn a_claim_linked_to_a_corrected_meaning_says_so_and_links_to_s06() {
        let mut linked = claim(vec![]);
        let data = relay_workbench(vec![]);
        assert!(!data.claim_linked_meaning_corrected(&linked));
        assert_eq!(data.claim_review_need(&linked), None);
        linked.meaning_corrections = vec![
            ideapot_wire::ClaimMeaningCorrectionWire {
                concept: 1,
                meaning: 2,
                linked_version: 1,
                current_version: 3,
            },
            ideapot_wire::ClaimMeaningCorrectionWire {
                concept: 4,
                meaning: 5,
                linked_version: 2,
                current_version: 3,
            },
        ];
        assert!(data.claim_linked_meaning_corrected(&linked));
        assert_eq!(
            data.claim_review_need(&linked),
            Some(ideapot_wire::ClaimReviewNeedWire::LinkedMeaningCorrected)
        );
        let mut vdom = VirtualDom::new_with_props(
            MeaningReviewHarness,
            MeaningReviewHarnessProps { claim: linked },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        let id = "claim-00000000-0000-0000-0000-000000000001";
        assert_eq!(
            html,
            format!(
                "<p id=\"{id}-meaning-corrected\" class=\"claim-record__row\">A concept meaning this claim is linked to was corrected.</p><ul id=\"{id}-meaning-corrections\" class=\"claim-record__row\"><li>Concept 1, meaning 2: linked v1 (now v3)</li><li>Concept 4, meaning 5: linked v2 (now v3)</li></ul><a id=\"{id}-meaning-corrected-open\" class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000003/concepts#meaning-2\">Open concept</a>"
            )
        );
    }

    #[test]
    fn only_a_new_client_relay_change_waits_before_the_workbench_reads_again() {
        let note = |kind, cursor: &str| ideapot_wire::ChangeNotificationWire {
            schema_version: 1,
            kind,
            topic_id: Some(Uuid::from_u128(TOPIC)),
            cursor: cursor.into(),
        };
        let relay = note(ChangeKind::ClientRelay, "c2");
        assert!(burst_woke(None, Some("c2"), Some(&relay)));
        assert!(burst_woke(Some("c1"), Some("c2"), Some(&relay)));
        // A burst of concept records waits the same way.
        assert!(burst_woke(
            Some("c1"),
            Some("c2"),
            Some(&note(ChangeKind::Concept, "c2"))
        ));
        // A reload, a commit or a retry at the same minimum reads at once.
        assert!(!burst_woke(Some("c2"), Some("c2"), Some(&relay)));
        assert!(!burst_woke(None, None, None));
        // The other kinds read at once.
        for kind in [
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Claim,
            ChangeKind::Share,
            ChangeKind::Resync,
            ChangeKind::AccessRecheck,
        ] {
            assert!(!burst_woke(Some("c1"), Some("c2"), Some(&note(kind, "c2"))));
        }
        // A later notification the minimum did not take reads at once.
        assert!(!burst_woke(
            Some("c1"),
            Some("c2"),
            Some(&note(ChangeKind::ClientRelay, "c3"))
        ));
        assert_eq!(
            WORKBENCH_KINDS,
            &[
                ChangeKind::Topic,
                ChangeKind::Material,
                ChangeKind::Claim,
                ChangeKind::Share,
                ChangeKind::ClientRelay,
                ChangeKind::Concept,
            ]
        );
    }
}

#[cfg(test)]
mod import_again_tests {
    use super::*;
    use ideapot_wire::connector::OnlineMaterialWire;
    use ideapot_wire::workbench::MaterialVersionWire;

    fn online(issue: Option<&str>, can_import_again: bool) -> OnlineMaterialWire {
        OnlineMaterialWire {
            source: "Fake team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 1_700_000_000_000_000,
            version_kind: issue.is_none().then(|| "ETag".to_owned()),
            sha256: None,
            issue: issue.map(Into::into),
            can_import_again,
        }
    }

    fn version(number: u64, issue: Option<&str>) -> MaterialVersionWire {
        MaterialVersionWire {
            version: number,
            recorded_by: "mina".into(),
            recorded_at_micros: 0,
            reason: None,
            extraction: None,
            extraction_reason: None,
            has_original: false,
            online_issue: issue.map(Into::into),
        }
    }

    fn record(online: OnlineMaterialWire, versions: Vec<MaterialVersionWire>) -> MaterialWire {
        MaterialWire {
            material_id: Uuid::from_u128(7),
            title: "Online doc".into(),
            contributor: "mina".into(),
            version: versions.len() as u64,
            registered_at_micros: 0,
            audience: "Only me".into(),
            can_share: false,
            can_revise: false,
            versions,
            original_location: "http://connector-fake:8090/docs/a.md".into(),
            source_revision: "Unknown".into(),
            authored_at_micros: None,
            channel: "Online material".into(),
            digest: None,
            size_bytes: None,
            extraction: None,
            extraction_reason: None,
            has_original: false,
            unconfirmed: online.issue.is_some(),
            excluded: online.issue.is_some(),
            can_withdraw: false,
            can_report_access_lost: false,
            withdrawal: None,
            access_losses: Vec::new(),
            offline: None,
            online: Some(online),
        }
    }

    #[component]
    fn RecordHarness(material: MaterialWire, page_state: bool) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            #[cfg(feature = "web")]
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let revision = use_signal(|| 0_u64);
        if page_state {
            crate::online_material::use_online_material(Uuid::from_u128(1), 0, revision);
        }
        rsx! {
            MaterialRecord { topic_id: Uuid::from_u128(1), material, reload_generation: 0, oncommitted: |_| {} }
        }
    }

    fn render(material: MaterialWire, page_state: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(
            RecordHarness,
            RecordHarnessProps {
                material,
                page_state,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn an_unconfirmed_material_offers_import_again_only_to_its_registrant_with_the_page_state() {
        let reason = "The source denied access";
        let html = render(
            record(online(Some(reason), true), vec![version(1, Some(reason))]),
            true,
        );
        assert!(html.contains("Import again"), "{html}");
        assert!(html.contains(&format!("Unconfirmed: {reason}")), "{html}");
        assert!(
            html.contains("Never offered as evidence or AI context."),
            "{html}"
        );
        assert!(!html.contains("Fetching…"), "{html}");
        // Not the registrant (or not unconfirmed any more): no button.
        let html = render(
            record(online(Some(reason), false), vec![version(1, Some(reason))]),
            true,
        );
        assert!(!html.contains("Import again"), "{html}");
        // Without the page-level controller there is nothing to send with.
        let html = render(
            record(online(Some(reason), true), vec![version(1, Some(reason))]),
            false,
        );
        assert!(!html.contains("Import again"), "{html}");
    }

    #[test]
    fn the_version_history_names_the_reason_of_each_unconfirmed_version_and_only_those() {
        let reason = "The source could not be reached or reported an error";
        let html = render(
            record(
                online(None, false),
                vec![version(1, Some(reason)), version(2, None)],
            ),
            true,
        );
        assert!(!html.contains("Import again"), "{html}");
        // The current version is confirmed: only the history keeps the reason.
        assert_eq!(html.matches("Unconfirmed:").count(), 1, "{html}");
        assert_in_order(
            &html,
            &[
                "Version 1 ·",
                &format!("Unconfirmed: {reason}"),
                "Version 2 ·",
            ],
        );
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
