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
use crate::materials::MaterialsSection;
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
                            crate::topic_links::InAppLink { class: "link-control".to_owned(), href: crate::impact::impact_href(topic_id), "{t.get(Msg::ReviewImpact)}" }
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
        next.apply(result, crate::refusal::topic_read_refusal);
        if *state.peek() != next {
            state.set(next);
        }
    });
    WorkbenchRead {
        resource,
        state,
        latch,
        refused: crate::refusal::topic_read_refusal,
        active: None,
    }
}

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
/// The field names of the S-07 and S-08 forms (`SERVER_FIELD_ERRORS` ties the
/// services' sentences to them) and the tokens their choices send.
pub(crate) const KEY_QUESTION: &str = "Key question";
/// The key the reason of an understanding check, a stance and a statement is
/// tied to (one sentence, three forms; the control's label is the catalog's).
pub(crate) const ALIGNMENT_REASON: &str = "Alignment reason";
pub(crate) const STANCE_POSITION: &str = "Position";
pub(crate) const VISIBILITY: &str = "Visibility";
pub(crate) const STATEMENT_POSITION: &str = "Statement on this decision";
pub(crate) const REASON_VISIBILITY: &str = "Reason visibility";
pub(crate) const DECISION_WORDING: &str = "Decision wording";
pub(crate) const REVISION_REASON: &str = "Reason for revision";
pub(crate) const PREMISES: &str = "Premises";
pub(crate) const STANCE_SUPPORT: &str = "Support";
pub(crate) const STANCE_OPPOSE: &str = "Oppose";
pub(crate) const STANCE_UNDECIDED: &str = "Undecided";
pub(crate) const STANCE_ONLY_ME: &str = "Holder";
pub(crate) const STANCE_TOPIC_MEMBERS: &str = "TopicMembers";
pub(crate) const STATEMENT_AGREE: &str = "Agree";
pub(crate) const STATEMENT_DISSENT: &str = "Dissent";
pub(crate) const STATEMENT_HOLD: &str = "Hold";
pub(crate) const REASON_ONLY_ME: &str = "Holder";
pub(crate) const REASON_RELATED_MEMBERS: &str = "RelatedMembers";
/// The server's outcome of an understanding check, and of the consensus.
pub(crate) const OUTCOME_ALIGNED: &str = "Aligned";
pub(crate) const OUTCOME_CONSENSUS: &str = "Consensus";
/// The kinds of cause a change of the context names.
pub(crate) const CAUSE_MATERIAL_WITHDRAWN: &str = "MaterialWithdrawn";
pub(crate) const CAUSE_MATERIAL_ACCESS_LOST: &str = "MaterialAccessLost";
/// Why the consensus does not allow a preview (`ConsensusWire::block_reason`).
pub(crate) const BLOCK_NO_DECISION: &str = "NoDecision";
pub(crate) const BLOCK_TOO_FEW: &str = "TooFewRelatedMembers";
pub(crate) const BLOCK_NOT_CURRENT: &str = "StatementsNotCurrent";
pub(crate) const BLOCK_AGREEMENT_MISSING: &str = "AgreementMissing";
/// The sentences the officialization refuses with that the screen tells as
/// they are.
pub(crate) const OFFICIALIZE_NEEDS_AGREEMENT: &str = "Officializing requires explicit agreement from every related member on the current wording at the current topic version.";
pub(crate) const OFFICIALIZE_ALREADY: &str =
    "This wording is already official at the current topic version.";
pub(crate) const OFFICIALIZE_ONLY_RELATED: &str =
    "Only related members can officialize this decision.";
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

/// Hands an objection to the person's private AI question: the panel opens
/// beside the screen and the question field takes the focus. The button's id
/// is the objection's anchor, never the objection's own identifier.
#[component]
fn AskAiAboutObjection(
    objection_id: Uuid,
    mut selected_objection: Signal<Option<Uuid>>,
) -> Element {
    let t = use_text();
    let context = use_context::<TopicContext>();
    rsx! {
        ActionControl {
            id: crate::form::record_anchor("ask-ai-objection", &objection_id),
            label: t.get(Msg::AskAiAboutObjection).into_owned(),
            kind: ActionKind::Secondary,
            onclick: move |_| {
                selected_objection.set(Some(objection_id));
                let mut open = context.assistant;
                open.set(true);
                crate::section_scroll::focus_element_when_settled("private-ai-question");
            },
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
        }
        MaterialsSection { data: data.clone(), reload, onshare, show_list: !nothing_recorded }
        crate::sharing_preview::ReceivedShares {
            topic_id: data.topic_id,
            workbench_revision,
            onfollow: move |target| detail_request.set(Some(crate::topic_frame::DetailRequest::new(target))),
        }
        div { class: "section stack",
            PurposeForm { data: data.clone(), reload_generation: reload }
            ProposeInvariantForm { data: data.clone(), reload_generation: reload }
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
pub(crate) fn image_interpretation(body: &str) -> Option<(&str, &str)> {
    let (marker, interpretation) = body.split_once('\n').unwrap_or((body, ""));
    let position = marker.strip_prefix("[region: ")?.strip_suffix(']')?;
    Some((position, interpretation.trim_start_matches('\n')))
}

/// An offline record's version body, split into its blocks.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OfflineBlocks<'a> {
    pub(crate) quote: Option<&'a str>,
    pub(crate) interpretation: Option<&'a str>,
    pub(crate) reason: Option<&'a str>,
}

/// Splits an offline record body (`[quote]`, `[interpretation]` and
/// `[missing record]` marker lines, each followed by its text, blocks joined
/// by a blank line) into its blocks; `None` without any marker line. A field
/// never contains a marker line, so a block's text may hold blank lines.
pub(crate) fn offline_blocks(body: &str) -> Option<OfflineBlocks<'_>> {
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

/// What a file control of a material form accepts: Markdown, and each
/// original channel. Request tokens: never translated.
pub(crate) const ACCEPT_MARKDOWN: &str = ".md";
pub(crate) const ACCEPT_PDF: &str = ".pdf";
pub(crate) const ACCEPT_DOCX: &str = ".docx";
pub(crate) const ACCEPT_IMAGE: &str = ".png,.jpg,.jpeg,.webp";
pub(crate) const REGISTRATION_ACCEPT: &str = ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp";

/// The server's tokens of a material (`MaterialWire::channel`, `audience`,
/// `extraction`) and of the sharing default's source. The screens show catalog
/// names for them; the tokens themselves are what the server says and takes.
pub(crate) const CHANNEL_MARKDOWN: &str = "Markdown";
pub(crate) const CHANNEL_PDF: &str = "PDF";
pub(crate) const CHANNEL_DOCX: &str = "DOCX";
pub(crate) const CHANNEL_IMAGE: &str = "Image";
pub(crate) const CHANNEL_OFFLINE: &str = "Offline record";
pub(crate) const CHANNEL_ONLINE: &str = "Online material";
pub(crate) const AUDIENCE_TOPIC_MEMBERS: &str = "Topic members";
pub(crate) const AUDIENCE_ONLY_ME: &str = "Only me";
/// How the server decorates an `Only me` audience for the registrant who
/// shared it (followed by the recipients' names) and for a recipient (followed
/// by the registrant's). The names are never drawn from them.
pub(crate) const AUDIENCE_SHARED_PREFIX: &str = "Only me · shared with ";
pub(crate) const AUDIENCE_SHARED_WITH_YOU_PREFIX: &str = "Shared with you by ";
/// `MaterialWire::extraction` of a clean, citable extraction, and of one that
/// stayed unconfirmed.
pub(crate) const EXTRACTED: &str = "Extracted";
pub(crate) const UNCONFIRMED_EXTRACTION: &str = "Extraction unconfirmed";
pub(crate) const SOURCE_TOPIC_DEFAULT: &str = "Topic default";
pub(crate) const SOURCE_WORKSPACE_DEFAULT: &str = "Workspace default";
/// What a refusal says when the stored original is gone and has to be uploaded again.
pub(crate) const UPLOAD_AGAIN: &str = "upload the file again";

/// The field names `SERVER_FIELD_ERRORS` ties the material rules to.
pub(crate) const MATERIAL_TITLE: &str = "Material title";
pub(crate) const AUDIENCE: &str = "Audience";
pub(crate) const MATERIAL_FILE: &str = "Material file";
pub(crate) const MARKDOWN_FILE: &str = "Markdown file";
pub(crate) const VERSION_REASON: &str = "Reason for new version";
/// The image interpretation controls; only an image form renders them.
pub(crate) const INTERPRETATION: &str = "Interpretation";
pub(crate) const POSITION: &str = "Position in image";
/// Mirrors the server's message for a missing or blank interpretation or position.
pub(crate) const INTERPRETATION_REQUIRED: &str =
    "Enter the interpretation and its position in the image";

/// The registration choice between a file, an offline record and an online
/// material, and its options.
pub(crate) const MATERIAL_INPUT: &str = "Material input";
pub(crate) const FILE_INPUT: &str = "File";
pub(crate) const OFFLINE_INPUT: &str = "Offline record";
pub(crate) const ONLINE_INPUT: &str = "Online material";
/// The offline record controls; only an offline registration renders them.
pub(crate) const OFFLINE_KIND: &str = "Offline record kind";
pub(crate) const PARTICIPATION_CONTEXT: &str = "Participation context";
pub(crate) const DIRECT_QUOTE: &str = "Direct quote";
pub(crate) const RECORDER_INTERPRETATION: &str = "Recorder interpretation";
pub(crate) const MISSING_REASON: &str = "Reason no record exists";
/// The kinds of offline record, as the wire names them.
pub(crate) const OFFLINE_KIND_RECORD: &str = "Record";
pub(crate) const OFFLINE_KIND_EXPLANATION: &str = "Explanation";
pub(crate) const OFFLINE_KIND_MISSING: &str = "Missing";
/// Mirror the server's messages for a missing kind or a blank required field.
pub(crate) const KIND_REQUIRED: &str = "Choose the kind of offline record";
pub(crate) const CONTEXT_REQUIRED: &str = "Enter who took part and in which role";
pub(crate) const QUOTE_REQUIRED: &str = "Enter the direct quote of the record";
pub(crate) const RECORDER_INTERPRETATION_REQUIRED: &str = "Enter the recorder's interpretation";
pub(crate) const MISSING_REASON_REQUIRED: &str = "Enter why no record exists";

pub(crate) type Fields = BTreeMap<String, String>;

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
    // S-07 and S-08: the sentences the services refuse with, tied to the
    // field of the form that drew it.
    ("Key question is required", KEY_QUESTION),
    ("Reason is required", ALIGNMENT_REASON),
    ("Choose a position", STANCE_POSITION),
    ("Choose a position", STATEMENT_POSITION),
    ("Choose who can see your stance", VISIBILITY),
    ("Choose who can see your reason", REASON_VISIBILITY),
    ("Decision wording is required", DECISION_WORDING),
    ("Reason for revision is required", REVISION_REASON),
    ("Only a person can link premises to a decision.", PREMISES),
    // S-06 concepts, relations and links: the concept service's sentences,
    // tied to the field of the form that drew it (a concept's creation, an
    // added meaning, a meaning's correction; a relation's or link's record,
    // correction or retraction). A reason sentence names both reasons: each
    // form takes only the one it draws.
    ("Enter the term.", crate::concept::TERM),
    (
        "Remove control characters and line breaks from the term.",
        crate::concept::TERM,
    ),
    (
        "Keep the term to 120 characters or fewer.",
        crate::concept::TERM,
    ),
    ("Enter the meaning.", crate::concept::MEANING),
    (
        "Remove control characters from the meaning.",
        crate::concept::MEANING,
    ),
    (
        "Keep the meaning to 4000 characters or fewer.",
        crate::concept::MEANING,
    ),
    (
        "Enter why the meaning is corrected.",
        crate::concept::REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::concept::REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::concept::REASON,
    ),
    ("Enter why this is changed.", crate::concept::CHANGE_REASON),
    (
        "Remove control characters from the reason.",
        crate::concept::CHANGE_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::concept::CHANGE_REASON,
    ),
    ("Enter the condition.", crate::concept::CONDITION),
    (
        "Remove control characters from the condition.",
        crate::concept::CONDITION,
    ),
    (
        "Keep the condition to 4000 characters or fewer.",
        crate::concept::CONDITION,
    ),
    ("Choose at most 10 sources.", crate::concept::SOURCES),
    ("Choose each source only once.", crate::concept::SOURCES),
    (
        ideapot_wire::concept::CONCEPT_SOURCE_UNAVAILABLE,
        crate::concept::SOURCES,
    ),
    (
        ideapot_wire::concept::CONCEPT_TARGET_UNAVAILABLE,
        crate::concept::LINKED_TARGET,
    ),
    (
        "A meaning cannot be related to itself.",
        crate::concept::TO,
    ),
    // S-09 participation objections: the scope objection service's
    // sentences, tied to the field of the form that drew it (an objection;
    // a judgment of one). A reason sentence names both reasons: each form
    // takes only the one it draws.
    (
        "Describe how the decision affects you.",
        crate::scope_objection::IMPACT,
    ),
    (
        "Remove control characters from the impact.",
        crate::scope_objection::IMPACT,
    ),
    (
        "Keep the impact to 1000 characters or fewer.",
        crate::scope_objection::IMPACT,
    ),
    (
        "Explain why you should take part in the decision.",
        crate::scope_objection::REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::scope_objection::REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::scope_objection::REASON,
    ),
    (
        "Give a reason for your judgment.",
        crate::scope_objection::JUDGE_REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::scope_objection::JUDGE_REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::scope_objection::JUDGE_REASON,
    ),
    // S-09 executions: the execution service's sentences and the domain's
    // refusals of a judgment, tied to the field of the form that drew it (a
    // registration; a progress or completion note; a judgment on an
    // execution). A note sentence names both notes and a reason sentence
    // the judgment's reason too: each form takes only the one it draws.
    ("Name the execution.", crate::execution::NAME),
    (
        "Keep the execution name on one line.",
        crate::execution::NAME,
    ),
    (
        "Keep the execution name to 120 characters or fewer.",
        crate::execution::NAME,
    ),
    ("Describe the execution.", crate::execution::DESCRIPTION),
    (
        "Remove control characters from the description.",
        crate::execution::DESCRIPTION,
    ),
    (
        "Keep the description to 2000 characters or fewer.",
        crate::execution::DESCRIPTION,
    ),
    (
        "Choose a related member as the assignee.",
        crate::execution::ASSIGNEE,
    ),
    ("Write a progress note.", crate::execution::PROGRESS_NOTE),
    ("Write a completion note.", crate::execution::COMPLETION_NOTE),
    (
        "Remove control characters from the note.",
        crate::execution::PROGRESS_NOTE,
    ),
    (
        "Remove control characters from the note.",
        crate::execution::COMPLETION_NOTE,
    ),
    (
        "Keep the note to 1000 characters or fewer.",
        crate::execution::PROGRESS_NOTE,
    ),
    (
        "Keep the note to 1000 characters or fewer.",
        crate::execution::COMPLETION_NOTE,
    ),
    (
        "Give a reason for your judgment.",
        crate::execution::REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::execution::REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::execution::REASON,
    ),
    (
        "State the risk and conditions for this judgment.",
        crate::execution::CONDITIONS,
    ),
    (
        "Remove control characters from the risk and conditions.",
        crate::execution::CONDITIONS,
    ),
    (
        "Keep the risk and conditions to 1000 characters or fewer.",
        crate::execution::CONDITIONS,
    ),
    (
        "State when this judgment should be reviewed.",
        crate::execution::REVIEW_CONDITION,
    ),
    (
        "Remove control characters from the review condition.",
        crate::execution::REVIEW_CONDITION,
    ),
    (
        "Keep the review condition to 500 characters or fewer.",
        crate::execution::REVIEW_CONDITION,
    ),
    (
        "A halted execution can only be stopped or resumed.",
        crate::execution::JUDGMENT,
    ),
    (
        "A stopped execution can only be kept stopped or resumed.",
        crate::execution::JUDGMENT,
    ),
    (
        "Only a stopped execution can be resumed.",
        crate::execution::JUDGMENT,
    ),
    // S-08 reconsideration: the "no change needed" confirmation's reason.
    (
        "Give a reason why no change is needed.",
        crate::reconsideration::REASON,
    ),
    (
        "Remove control characters from the reason.",
        crate::reconsideration::REASON,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::reconsideration::REASON,
    ),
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
    // S-10 artifacts and handoff: the generation service's kind sentences
    // and the wire's handoff and delivery sentences, tied to the field of the
    // form that draws it (the generation; the choice of a handoff; the
    // record of a delivery). The other S-10 refusals (not related, an
    // undetermined scope, review needed, an earlier version, already marked
    // or delivered, a changed export, the re-delivery branches, the export's
    // own four) name no field.
    (
        "Choose the kind of artifact to generate.",
        crate::artifacts::DRAFT_KIND,
    ),
    (
        "Remove control characters from the artifact kind.",
        crate::artifacts::DRAFT_KIND,
    ),
    (
        "Choose PRD, UX, Architecture, Epic or Story.",
        crate::artifacts::DRAFT_KIND,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[0],
        crate::artifacts::handoff::TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[1],
        crate::artifacts::handoff::TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TARGET_MESSAGES[2],
        crate::artifacts::handoff::TARGET_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[0],
        crate::artifacts::handoff::PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[1],
        crate::artifacts::handoff::PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[2],
        crate::artifacts::handoff::PURPOSE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_NO_ITEMS,
        crate::artifacts::handoff::ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TOO_MANY_ITEMS,
        crate::artifacts::handoff::ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DUPLICATE_ITEM,
        crate::artifacts::handoff::ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_SELECTION_CHANGED,
        crate::artifacts::handoff::ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_TOO_LARGE,
        crate::artifacts::handoff::ITEMS_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_ENTER_DELIVERY_DATE,
        crate::artifacts::handoff::DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DELIVERED_IN_FUTURE,
        crate::artifacts::handoff::DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_DELIVERED_BEFORE_EXPORT,
        crate::artifacts::handoff::DELIVERY_DATE_FIELD,
    ),
    (
        ideapot_wire::delivery::HANDOFF_CONFIRM_FILE,
        crate::artifacts::handoff::DELIVERY_CONFIRM_FIELD,
    ),
    // S-11 question and statement forms: the client relay service's
    // sentences, tied to the field of the form that draws it (a question;
    // an answer, an opinion, a later statement; a correction; a relay; a no
    // response). The reason sentences the correction and the no response
    // share name each form's own reason, chosen by what the form draws.
    (
        "Enter the question for the client.",
        crate::client_relay::QUESTION_FIELD,
    ),
    (
        "Remove control characters from the question.",
        crate::client_relay::QUESTION_FIELD,
    ),
    (
        "Keep the question to 1000 characters or fewer.",
        crate::client_relay::QUESTION_FIELD,
    ),
    (
        "Enter the client's words.",
        crate::client_relay::QUOTE_FIELD,
    ),
    (
        "Remove control characters from the client's words.",
        crate::client_relay::QUOTE_FIELD,
    ),
    (
        "Keep the client's words to 4000 characters or fewer.",
        crate::client_relay::QUOTE_FIELD,
    ),
    (
        "Nothing to correct: change the client's words, who said it, the channel or the date.",
        crate::client_relay::QUOTE_FIELD,
    ),
    ("Enter who said it.", crate::client_relay::SPEAKER_FIELD),
    (
        "Remove control characters and line breaks from who said it.",
        crate::client_relay::SPEAKER_FIELD,
    ),
    (
        "Keep who said it to 120 characters or fewer.",
        crate::client_relay::SPEAKER_FIELD,
    ),
    ("Choose the channel.", crate::client_relay::CHANNEL_FIELD),
    (
        "Enter the date the client said it as YYYY-MM-DD.",
        crate::client_relay::SAID_ON_FIELD,
    ),
    (
        "The date the client said it cannot be later than today.",
        crate::client_relay::SAID_ON_FIELD,
    ),
    (
        "Mark at most 8 records the client's words change.",
        crate::client_relay::CHANGES_FIELD,
    ),
    (
        "Choose what the client's words change from this topic's claims, invariants and decision.",
        crate::client_relay::CHANGES_FIELD,
    ),
    (
        "Mark each claim, invariant or the decision only once.",
        crate::client_relay::CHANGES_FIELD,
    ),
    (
        "Give the reason for the correction.",
        crate::client_relay::CORRECTION_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::client_relay::CORRECTION_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::client_relay::CORRECTION_REASON_FIELD,
    ),
    (
        "Enter the date the question was relayed as YYYY-MM-DD.",
        crate::client_relay::RELAYED_ON_FIELD,
    ),
    (
        "The date the question was relayed cannot be later than today.",
        crate::client_relay::RELAYED_ON_FIELD,
    ),
    (
        "Enter why you are recording no response.",
        crate::client_relay::NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::client_relay::NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::client_relay::NO_RESPONSE_REASON_FIELD,
    ),
    (
        "Enter the date you checked for a response as YYYY-MM-DD.",
        crate::client_relay::CHECKED_ON_FIELD,
    ),
    (
        "The date you checked for a response cannot be earlier than the date of the latest relay.",
        crate::client_relay::CHECKED_ON_FIELD,
    ),
    (
        "The date you checked for a response cannot be later than today.",
        crate::client_relay::CHECKED_ON_FIELD,
    ),
    // S-11 result relay and client response: the relay's day; the
    // response's outcome, conditions, day, evidence, correction reason and
    // marks (its words, speaker and channel share the statements' rows).
    (
        "Enter the date the result was relayed as YYYY-MM-DD.",
        crate::client_relay::RELAYED_ON_FIELD,
    ),
    (
        "The date the result was relayed cannot be earlier than the day this official version was officialized.",
        crate::client_relay::RELAYED_ON_FIELD,
    ),
    (
        "The date the result was relayed cannot be later than today.",
        crate::client_relay::RELAYED_ON_FIELD,
    ),
    (
        "Choose the client's response.",
        crate::client_relay::OUTCOME_FIELD,
    ),
    (
        "Enter the conditions the client stated.",
        crate::client_relay::CONDITIONS_FIELD,
    ),
    (
        "Remove control characters from the conditions.",
        crate::client_relay::CONDITIONS_FIELD,
    ),
    (
        "Keep the conditions to 2000 characters or fewer.",
        crate::client_relay::CONDITIONS_FIELD,
    ),
    (
        "Conditions apply only to an acceptance with conditions.",
        crate::client_relay::CONDITIONS_FIELD,
    ),
    (
        "Enter the date the client responded as YYYY-MM-DD.",
        crate::client_relay::SAID_ON_FIELD,
    ),
    (
        "The date the client responded cannot be earlier than the day the result was relayed.",
        crate::client_relay::SAID_ON_FIELD,
    ),
    (
        "Choose evidence from this topic's materials that every topic member can see.",
        crate::client_relay::EVIDENCE_FIELD,
    ),
    (
        "Enter why the record is corrected.",
        crate::client_relay::REVIEW_REASON_FIELD,
    ),
    (
        "Remove control characters from the reason.",
        crate::client_relay::REVIEW_REASON_FIELD,
    ),
    (
        "Keep the reason to 1000 characters or fewer.",
        crate::client_relay::REVIEW_REASON_FIELD,
    ),
    (
        "Mark what the client's response changes only when the client did not accept or requested changes.",
        crate::client_relay::REVIEW_CHANGES_FIELD,
    ),
    (
        "Mark at most 8 records the client's words change.",
        crate::client_relay::REVIEW_CHANGES_FIELD,
    ),
    (
        "Choose what the client's words change from this topic's claims, invariants and decision.",
        crate::client_relay::REVIEW_CHANGES_FIELD,
    ),
    (
        "Mark each claim, invariant or the decision only once.",
        crate::client_relay::REVIEW_CHANGES_FIELD,
    ),
    // S-12: the sharing default's audience, on the form of each scope.
    (
        "Choose Only me or Topic members.",
        crate::sharing_policy::WORKSPACE_AUDIENCE_FIELD,
    ),
    (
        "Choose Only me or Topic members.",
        crate::sharing_policy::TOPIC_AUDIENCE_FIELD,
    ),
];

/// Server messages naming a configured limit (`<prefix><N> characters`), linked
/// to their field whatever `N` the input budget sets. The interpretation limit
/// names the image's or the offline record's control, whichever the form renders.
pub(crate) const SERVER_LIMIT_ERRORS: &[(&str, &str)] = &[
    ("The interpretation exceeds ", INTERPRETATION),
    ("The position exceeds ", POSITION),
    ("The participation context exceeds ", PARTICIPATION_CONTEXT),
    ("The quote exceeds ", DIRECT_QUOTE),
    ("The interpretation exceeds ", RECORDER_INTERPRETATION),
    ("The reason exceeds ", MISSING_REASON),
];

/// The first `rendered` field a limit message names.
pub(crate) fn limit_error_field(
    message: &str,
    rendered: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    SERVER_LIMIT_ERRORS.iter().find_map(|(prefix, field)| {
        message
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(" characters"))
            .is_some_and(|limit| !limit.is_empty() && limit.bytes().all(|b| b.is_ascii_digit()))
            .then_some(*field)
            .filter(|field| rendered(field))
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_errors_link_only_exact_messages_to_rendered_fields() {
        for (message, _) in SERVER_FIELD_ERRORS {
            // Every authoring form reads the same table through its own spec,
            // and its rendered form must show the message on the field's
            // control: a row no form draws is unreachable.
            let rendered = crate::claim_form::tests::server_message_is_linked(message)
                || crate::review_form::tests::server_message_is_linked(message)
                || crate::objection_forms::tests::server_message_is_linked(message)
                || crate::topic_forms::tests::server_message_is_linked(message)
                || crate::relation_form::tests::server_message_is_linked(message)
                || crate::material_forms::tests::server_message_is_linked(message)
                || crate::understanding_forms::tests::server_message_is_linked(message)
                || crate::agreement_forms::tests::server_message_is_linked(message)
                || crate::concept_forms::tests::server_message_is_linked(message)
                || crate::impact_forms::tests::server_message_is_linked(message)
                || crate::artifact_forms::tests::server_message_is_linked(message)
                || crate::handoff_forms::tests::server_message_is_linked(message)
                || crate::handoff_forms::tests::delivery_message_is_linked(message)
                || crate::client_relay_forms::tests::server_message_is_linked(message)
                || crate::settings_forms::tests::server_message_is_linked(message);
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
        // The rows the S-06 relation and link forms brought are there, each
        // tied to its field and shown on the form that draws it; the screen's
        // one "unavailable" sentence of before and the S-02 change reason are
        // shown on no S-06 form.
        for (message, field) in [
            ("Enter why this is changed.", crate::concept::CHANGE_REASON),
            (
                "Remove control characters from the reason.",
                crate::concept::CHANGE_REASON,
            ),
            ("Enter the condition.", crate::concept::CONDITION),
            (
                ideapot_wire::concept::CONCEPT_TARGET_UNAVAILABLE,
                crate::concept::LINKED_TARGET,
            ),
            ("A meaning cannot be related to itself.", crate::concept::TO),
        ] {
            assert!(
                SERVER_FIELD_ERRORS.contains(&(message, field)),
                "no row for {message}"
            );
            assert!(
                crate::concept_forms::tests::server_message_is_linked(message),
                "{message}"
            );
        }
        for message in [
            "The selected target or source is unavailable.",
            "A change reason is required",
        ] {
            assert!(
                !crate::concept_forms::tests::server_message_is_linked(message),
                "{message}"
            );
        }
        // The file sentences the material forms name replaced the older,
        // narrower ones.
        for replaced in [
            "Choose a .md or .pdf file",
            "Choose a .md, .pdf or .docx file",
            "Choose a .pdf or .docx file for an uploaded original",
        ] {
            assert!(!SERVER_FIELD_ERRORS
                .iter()
                .any(|(text, _)| *text == replaced));
        }
        // Sentences that are not the server's exact ones are tied to nothing.
        for message in [
            "A reason is required.",
            "not found",
            "Topic workbench unavailable",
            "Context changed since you loaded it; reload to compare",
            "Unmapped validation",
        ] {
            assert!(
                !crate::material_forms::tests::server_message_is_linked(message),
                "{message}"
            );
        }
        // A limit sentence is tied by its prefix whatever limit the budget sets.
        assert_eq!(
            limit_error_field("The interpretation exceeds 4000 characters", |_| true),
            Some(INTERPRETATION)
        );
        assert_eq!(
            limit_error_field("The interpretation exceeds many characters", |_| true),
            None
        );
    }

    /// The S-10 forms, in [`s10_expected`]'s order (the generation, an
    /// update, a mark, the choice of a handoff, a delivery's record), with
    /// the field names each draws.
    const S10_FORMS: [&[&str]; 5] = [
        &[crate::artifacts::DRAFT_KIND],
        &[],
        &[],
        &[
            crate::artifacts::handoff::TARGET_FIELD,
            crate::artifacts::handoff::PURPOSE_FIELD,
            crate::artifacts::handoff::ITEMS_FIELD,
        ],
        &[
            crate::artifacts::handoff::DELIVERY_DATE_FIELD,
            crate::artifacts::handoff::DELIVERY_CONFIRM_FIELD,
        ],
    ];

    /// Every S-10 server sentence a form ties to a field, written out form by
    /// form (in [`S10_FORMS`]' order): the field it is shown on.
    fn s10_expected() -> Vec<(&'static str, [Option<&'static str>; 5])> {
        use crate::artifacts::handoff::{
            DELIVERY_CONFIRM_FIELD, DELIVERY_DATE_FIELD, ITEMS_FIELD, PURPOSE_FIELD, TARGET_FIELD,
        };
        use ideapot_wire::delivery::*;
        let generate = |field| [Some(field), None, None, None, None];
        let choose = |field| [None, None, None, Some(field), None];
        let delivery = |field| [None, None, None, None, Some(field)];
        let kind = crate::artifacts::DRAFT_KIND;
        vec![
            ("Choose the kind of artifact to generate.", generate(kind)),
            (
                "Remove control characters from the artifact kind.",
                generate(kind),
            ),
            (
                "Choose PRD, UX, Architecture, Epic or Story.",
                generate(kind),
            ),
            (HANDOFF_TARGET_MESSAGES[0], choose(TARGET_FIELD)),
            (HANDOFF_TARGET_MESSAGES[1], choose(TARGET_FIELD)),
            (HANDOFF_TARGET_MESSAGES[2], choose(TARGET_FIELD)),
            (HANDOFF_PURPOSE_MESSAGES[0], choose(PURPOSE_FIELD)),
            (HANDOFF_PURPOSE_MESSAGES[1], choose(PURPOSE_FIELD)),
            (HANDOFF_PURPOSE_MESSAGES[2], choose(PURPOSE_FIELD)),
            (HANDOFF_NO_ITEMS, choose(ITEMS_FIELD)),
            (HANDOFF_TOO_MANY_ITEMS, choose(ITEMS_FIELD)),
            (HANDOFF_DUPLICATE_ITEM, choose(ITEMS_FIELD)),
            (HANDOFF_SELECTION_CHANGED, choose(ITEMS_FIELD)),
            (HANDOFF_TOO_LARGE, choose(ITEMS_FIELD)),
            (HANDOFF_ENTER_DELIVERY_DATE, delivery(DELIVERY_DATE_FIELD)),
            (HANDOFF_DELIVERED_IN_FUTURE, delivery(DELIVERY_DATE_FIELD)),
            (
                HANDOFF_DELIVERED_BEFORE_EXPORT,
                delivery(DELIVERY_DATE_FIELD),
            ),
            (HANDOFF_CONFIRM_FILE, delivery(DELIVERY_CONFIRM_FIELD)),
        ]
    }

    #[test]
    fn every_s10_server_sentence_has_its_explicit_form_and_field() {
        let tied = |message: &str, form: &[&str]| {
            server_field_name(message, |field| form.contains(&field))
        };
        for (message, expected) in s10_expected() {
            for (index, form) in S10_FORMS.iter().enumerate() {
                assert_eq!(
                    tied(message, form),
                    expected[index],
                    "{message} on form {index}"
                );
            }
        }
        // The table holds exactly these S-10 rows: none more, none fewer.
        let s10_fields: Vec<&str> = S10_FORMS
            .iter()
            .flat_map(|form| form.iter().copied())
            .collect();
        let mut rows: Vec<&str> = SERVER_FIELD_ERRORS
            .iter()
            .filter(|(_, field)| s10_fields.contains(field))
            .map(|(message, _)| *message)
            .collect();
        let mut listed: Vec<&str> = s10_expected().iter().map(|(message, _)| *message).collect();
        rows.sort_unstable();
        listed.sort_unstable();
        assert_eq!(rows, listed);
        // The refusals that name no field reach no S-10 field: the form's
        // status line says them.
        for message in [
            "Only related members can mark an artifact version as official.",
            "Only the newest artifact version can be changed or marked.",
            ideapot_wire::delivery::HANDOFF_PREVIEW_AGAIN,
            ideapot_wire::delivery::HANDOFF_CONFIRM_EVERY_ITEM,
            ideapot_wire::delivery::HANDOFF_NOT_ALL_INCLUDED,
            ideapot_wire::delivery::HANDOFF_BUNDLE_CHANGED,
            ideapot_wire::delivery::HANDOFF_ALREADY_DELIVERED,
            ideapot_wire::delivery::HANDOFF_EXPORT_CHANGED,
            "not found",
        ] {
            for (index, form) in S10_FORMS.iter().enumerate() {
                assert_eq!(tied(message, form), None, "{message} on form {index}");
            }
        }
        // The topic purpose form never takes a handoff purpose refusal, and
        // the handoff never takes the topic purpose's.
        assert_eq!(
            tied(
                ideapot_wire::delivery::HANDOFF_PURPOSE_MESSAGES[0],
                &[PURPOSE]
            ),
            None
        );
        assert_eq!(tied("Purpose is required", S10_FORMS[3]), None);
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
            || rsx! { crate::ai_output::StaleNotice { reasons: vec![ideapot_wire::AiStaleReasonWire::ClaimCorrected] } },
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
                crate::ai_output::StaleNotice {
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
        meaning_correction_review(en(), Uuid::from_u128(TOPIC), &claim, Area::Evidence)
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
