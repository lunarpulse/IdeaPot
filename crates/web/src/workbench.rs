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
use crate::form::{record_anchor, record_tail_of};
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
                .ok_or_else(crate::refusal::unavailable)?,
            state
                .topic_access
                .clone()
                .ok_or_else(crate::refusal::unavailable)?,
            state
                .topic_content
                .clone()
                .ok_or_else(crate::refusal::unavailable)?,
            state.clock_port.clone(),
        ),
    )
}

#[cfg(feature = "server")]
pub(crate) async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(crate::refusal::not_found)
}

/// The signed-in person and the topic and material a material read or a
/// deletion call names, as ids; an id that does not parse is "not found".
#[cfg(feature = "server")]
async fn material_target(
    topic_id: &str,
    material_id: &str,
) -> Result<(Uuid, Uuid, Uuid), ServerFnError> {
    let actor = principal().await?;
    parse_material_target(&actor.actor.id, topic_id, material_id)
}

/// The ids of a material call in the order (person, topic, material); an id
/// that does not parse, in any position, is "not found".
#[cfg(feature = "server")]
fn parse_material_target(
    actor_id: &str,
    topic_id: &str,
    material_id: &str,
) -> Result<(Uuid, Uuid, Uuid), ServerFnError> {
    let actor_id = Uuid::parse_str(actor_id).map_err(|_| crate::refusal::not_found())?;
    let topic_id = Uuid::parse_str(topic_id).map_err(|_| crate::refusal::not_found())?;
    let material_id = Uuid::parse_str(material_id).map_err(|_| crate::refusal::not_found())?;
    Ok((actor_id, topic_id, material_id))
}

#[cfg(feature = "server")]
pub async fn read_topic_workbench(topic_id: String) -> Result<TopicWorkbenchWire, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| crate::refusal::not_found())?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    service()?
        .read(actor_id, topic_id)
        .await
        .map_err(crate::refusal::failed)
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
            id: record_anchor("invariant-history", &invariant_id),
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
                        p { {t.get(Msg::ChangedBy { who: change.changed_by.clone(), at: utc(change.changed_at_micros, &t) }).into_owned()} }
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
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| crate::refusal::not_found())?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let material_id = Uuid::parse_str(&material_id).map_err(|_| crate::refusal::not_found())?;
    service()?
        .material(actor_id, topic_id, material_id, version)
        .await
        .map_err(crate::refusal::failed)
}

/// The topic of a topic read. An id that does not parse is the refusal a
/// missing or inaccessible topic gets, so the three cannot be told apart.
#[cfg(feature = "server")]
fn parse_topic_id(topic_id: &str) -> Result<Uuid, ServerFnError> {
    Uuid::parse_str(topic_id).map_err(|_| crate::routes::topic_refused())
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
        WorkbenchError::NotFound => crate::routes::topic_refused(),
        other => crate::refusal::failed(other),
    }
}
#[server]
pub async fn read_topic_workbench_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<TopicWorkbenchWire>, ServerFnError> {
    let actor = principal().await?;
    let actor_id = Uuid::parse_str(&actor.actor.id).map_err(|_| crate::refusal::not_found())?;
    let topic_id = parse_topic_id(&topic_id)?;
    let (value, position) = service()?
        .read_reflected(actor_id, topic_id)
        .await
        .map_err(workbench_failure)?;
    crate::live_updates::reflected(value, position, minimum)
}

/// The material's detail, or only that its original text's deletion is
/// unconfirmed (shown to the registrant and administrators alone; everyone
/// else gets what a missing material gets). The reads above never carry the
/// second answer.
#[cfg(feature = "server")]
pub async fn read_workbench_material_state(
    topic_id: String,
    material_id: String,
    version: Option<u64>,
) -> Result<MaterialReadWire, ServerFnError> {
    let (actor_id, topic_id, material_id) = material_target(&topic_id, &material_id).await?;
    service()?
        .material_read(actor_id, topic_id, material_id, version)
        .await
        .map_err(crate::refusal::failed)
}

#[server]
pub async fn read_workbench_material_state_reflected(
    topic_id: String,
    material_id: String,
    version: Option<u64>,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<MaterialReadWire>, ServerFnError> {
    let (actor_id, topic_id, material_id) = material_target(&topic_id, &material_id).await?;
    let (value, position) = service()?
        .material_read_reflected(actor_id, topic_id, material_id, version)
        .await
        .map_err(crate::refusal::failed)?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn submit_workbench(
    request: WorkbenchCommandWire,
) -> Result<WorkbenchResultWire, ServerFnError> {
    let actor = principal().await?;
    let state = crate::app_state::app_state();
    let requested_deletion = match &request.action {
        WorkbenchActionWire::RequestMaterialDeletion { material_id } => {
            Some((request.topic_id, *material_id))
        }
        _ => None,
    };
    let result = ideapot_application::services::workbench::handle_workbench_with_adoption(
        ideapot_application::WorkbenchCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(crate::refusal::unavailable)?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(crate::refusal::unavailable)?,
            access: state
                .topic_access
                .clone()
                .ok_or_else(crate::refusal::unavailable)?,
            blobs: state
                .blob_store
                .as_deref()
                .ok_or_else(crate::refusal::unavailable)?,
            content_store: state
                .topic_content
                .as_deref()
                .ok_or_else(crate::refusal::unavailable)?,
            extraction: state
                .extraction
                .as_deref()
                .ok_or_else(crate::refusal::unavailable)?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        state.ai_session_read.as_deref(),
        &actor,
        request,
    )
    .await
    .map_err(workbench_failure)?;
    if let Some((topic_id, material_id)) = requested_deletion {
        remove_after_request(&actor, topic_id, material_id).await;
    }
    Ok(result)
}

/// The ports of one deletion progress read or removal pass, from the app
/// state and the deletion runtime. A deployment without the runtime has none.
#[cfg(feature = "server")]
fn deletion_ports<'a>(
    state: &'a crate::app_state::AppState,
    runtime: &'a crate::app_state::DeletionRuntime,
) -> Result<ideapot_application::DeletionProgressPorts<'a>, ServerFnError> {
    let unavailable = crate::refusal::unavailable;
    let replay = ideapot_application::recovery_replay::ReplayPorts {
        commit: state.topic_commit.as_deref().ok_or_else(unavailable)?,
        ledger: runtime.ledger.as_ref(),
        approvals: runtime.approvals.as_ref(),
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    };
    Ok(ideapot_application::DeletionProgressPorts {
        erasure: ideapot_application::recovery_erasure::RestoredErasurePorts {
            replay,
            workbench: state.workbench_read.as_deref().ok_or_else(unavailable)?,
            sessions: state.ai_session_read.as_deref().ok_or_else(unavailable)?,
            text: runtime.eraser.as_ref(),
            blobs: runtime.blobs.as_deref(),
        },
        tracker: runtime.retention.as_ref(),
        record: runtime.record.as_deref(),
    })
}

/// Runs the removal of a request that was just accepted, once, and nothing
/// else: no judgment is read, so the recovery record is not touched. The answer
/// to the request is already decided: nothing here changes it. The pass is
/// bounded; a failure or a timeout is reported by its class alone (never an id,
/// a message or a path) and the next progress read says what remains (8.9). A
/// process without the deletion runtime skips it.
#[cfg(feature = "server")]
async fn remove_after_request(
    actor: &ideapot_application::Principal,
    topic_id: Uuid,
    material_id: Uuid,
) {
    let Some(runtime) = crate::app_state::deletion_runtime() else {
        return;
    };
    let Ok(actor_id) = Uuid::parse_str(&actor.actor.id) else {
        return;
    };
    let (Ok(service), Ok(ports)) = (
        service(),
        deletion_ports(crate::app_state::app_state(), runtime),
    ) else {
        eprintln!("deletion removal after request: unavailable");
        return;
    };
    let class = match tokio::time::timeout(
        ideapot_application::REMOVAL_PASS_LIMIT,
        ideapot_application::remove_requested(&service, ports, actor_id, topic_id, material_id),
    )
    .await
    {
        Ok(Ok(())) => return,
        Ok(Err(ideapot_application::services::workbench::WorkbenchError::NotFound)) => "not-found",
        Ok(Err(_)) => "unavailable",
        Err(_) => "timeout",
    };
    eprintln!("deletion removal after request: {class}");
}

/// The stage and closed reasons of a requested deletion, for the people who
/// may ask about it; everyone else gets what a missing material gets.
#[server]
pub async fn read_workbench_deletion_progress(
    topic_id: String,
    material_id: String,
) -> Result<DeletionProgressWire, ServerFnError> {
    let (actor_id, topic_id, material_id) = material_target(&topic_id, &material_id).await?;
    let runtime = crate::app_state::deletion_runtime().ok_or_else(crate::refusal::unavailable)?;
    let ports = deletion_ports(crate::app_state::app_state(), runtime)?;
    ideapot_application::read_progress(&service()?, ports, actor_id, topic_id, material_id)
        .await
        .map_err(workbench_failure)
}

/// Runs the removal of a requested deletion again, then reads the same
/// judgment as [`read_workbench_deletion_progress`]. Repeating it is safe:
/// the removal is idempotent.
#[server]
pub async fn retry_workbench_deletion(
    topic_id: String,
    material_id: String,
) -> Result<DeletionProgressWire, ServerFnError> {
    let (actor_id, topic_id, material_id) = material_target(&topic_id, &material_id).await?;
    let runtime = crate::app_state::deletion_runtime().ok_or_else(crate::refusal::unavailable)?;
    let ports = deletion_ports(crate::app_state::app_state(), runtime)?;
    ideapot_application::retry_removal(&service()?, ports, actor_id, topic_id, material_id)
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
pub(crate) fn utc(micros: i64, t: &crate::i18n::Text) -> String {
    let mut stamp = utc_value(micros);
    stamp.push_str(t.get(crate::i18n::Msg::UtcSuffix).as_ref());
    stamp
}

pub(crate) fn utc_value(micros: i64) -> String {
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
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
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
    woken_by(
        previous,
        minimum,
        notification,
        &[
            ideapot_wire::ChangeKind::ClientRelay,
            ideapot_wire::ChangeKind::Concept,
        ],
    )
}

/// Whether a read was woken by a new change of one of `kinds`: the latest
/// notification is of one of them and its cursor is the read's new minimum.
pub(crate) fn woken_by(
    previous: Option<&str>,
    minimum: Option<&str>,
    notification: Option<&ideapot_wire::ChangeNotificationWire>,
    kinds: &[ideapot_wire::ChangeKind],
) -> bool {
    minimum.is_some()
        && minimum != previous
        && notification.is_some_and(|notification| {
            kinds.contains(&notification.kind) && Some(notification.cursor.as_str()) == minimum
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
    selected_objection: Signal<Option<Uuid>>,
    latch: Signal<crate::topic_frame::FrameLatch>,
) -> WorkbenchRead {
    use_workbench_read_from(
        topic_id,
        detail_request,
        workbench_revision,
        reload,
        selected_objection,
        latch,
        read_topic_workbench_reflected,
    )
}

/// [`use_workbench_read`] with the reflected read it makes (the tests stand
/// in for the server's). A change after which access may have come back
/// also starts it by recovery (see [`crate::topic_frame::Recovery`]), so a
/// refusal that lands after the admission lifts through it too.
pub(crate) fn use_workbench_read_from<F, Fut>(
    topic_id: String,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    workbench_revision: Signal<u64>,
    reload: Signal<u64>,
    mut selected_objection: Signal<Option<Uuid>>,
    mut latch: Signal<crate::topic_frame::FrameLatch>,
    fetch: F,
) -> WorkbenchRead
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: std::future::Future<
            Output = Result<ideapot_wire::ReflectedReadWire<TopicWorkbenchWire>, ServerFnError>,
        > + 'static,
{
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum_cursor = crate::live_updates::use_minimum(Some(topic_id.clone()), WORKBENCH_KINDS);
    let recovery = crate::topic_frame::use_recovery(&topic_id);
    let recovered = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(0_u64)));
    // The minimum of the previous read, to tell a new live change from a
    // reload or a commit at the same minimum. Kept outside the render: the
    // resource runs the latest render's closure.
    let previous_minimum = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<String>)));
    let resource = use_resource(use_reactive!(|topic_id| {
        let requested = detail_request();
        let run = latch.write().start_workbench();
        let _revision = workbench_revision();
        let reload = reload();
        let minimum = minimum_cursor().cursor;
        let debounce = burst_woke(
            previous_minimum.borrow().as_deref(),
            minimum.as_deref(),
            live.notification.peek().as_ref(),
        );
        *previous_minimum.borrow_mut() = minimum.clone();
        let minimum = recovery.minimum(minimum, &recovered);
        recovery.run_started();
        async move {
            #[cfg(feature = "web")]
            if debounce {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            #[cfg(not(feature = "web"))]
            let _ = debounce;
            let refreshed = minimum.is_some();
            let result =
                crate::live_updates::read_reflected(|| fetch(topic_id.clone(), minimum.clone()))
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
    crate::topic_frame::use_recovery_runs(
        recovery,
        Some(minimum_cursor),
        None,
        latch,
        resource,
        crate::refusal::topic_read_refusal,
    );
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
    let official_text = crate::i18n::use_text();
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
                    points: crate::official::open_points(&data, official_text),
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
        && data.materials.is_empty()
        && data.pending_deletions.is_empty();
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
            // <12.29> The screen's one material gloss, at its first `title vN`.
            material_gloss: !data.materials.is_empty(),
        }
        TopicProfileSection { data: data.clone(), reload }
        if !nothing_recorded {
            RelationsSection { data: data.clone() }
            InvariantsSection { data: data.clone(), reload }
        }
        MaterialsSection { data: data.clone(), reload, onshare, show_list: !nothing_recorded, gloss: false }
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
                                anchor: record_anchor("claim", &relation.claim_id),
                                current: Area::Evidence,
                                "{claim_title(t, &data.claims, relation.claim_id)}"
                            }
                            " {relation.kind} "
                            TopicLink {
                                topic_id: topic.clone(),
                                anchor: record_anchor("claim", &relation.related_claim_id),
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

/// The topic's requirements, constraints, desired outputs and product owner,
/// the changes that made them and the form that revises them.
#[component]
fn TopicProfileSection(data: std::rc::Rc<TopicWorkbenchWire>, reload: u64) -> Element {
    let t = use_text();
    let profile = &data.profile;
    let shown = |text: &str| {
        if text.trim().is_empty() {
            t.get(Msg::ProfileNotStated).into_owned()
        } else {
            text.to_owned()
        }
    };
    rsx! {
        section {
            id: "topic-profile",
            "aria-labelledby": "topic-profile-heading",
            class: "section stack focus-target",
            tabindex: "-1",
            h2 { id: "topic-profile-heading", class: "type-heading", "{t.get(Msg::ProfileHeading)}" }
            if profile.version > 0 {
                p { class: "type-meta", "{t.get(Msg::ProfileVersionLine(profile.version))}" }
            }
            p { class: "pre-wrap", "{t.get(Msg::ProfileRequirements(shown(&profile.requirements)))}" }
            p { class: "pre-wrap", "{t.get(Msg::ProfileConstraints(shown(&profile.constraints)))}" }
            p { class: "pre-wrap", "{t.get(Msg::ProfileDesiredOutputs(shown(&profile.desired_outputs)))}" }
            p { "{t.get(Msg::ProfileProductOwner(profile.product_owner.clone()))}" }
            if !profile.history.is_empty() {
                DetailDisclosure {
                    id: "profile-history".to_owned(),
                    summary: t.get(Msg::ChangeHistory).into_owned(),
                    ol { class: "item-list",
                        for change in &profile.history {
                            li { key: "{change.version}",
                                h4 { class: "type-heading", "{t.get(Msg::ChangeVersion(change.version))}" }
                                p { class: "pre-wrap", "{t.get(Msg::ProfileRequirements(shown(&change.requirements)))}" }
                                p { class: "pre-wrap", "{t.get(Msg::ProfileConstraints(shown(&change.constraints)))}" }
                                p { class: "pre-wrap", "{t.get(Msg::ProfileDesiredOutputs(shown(&change.desired_outputs)))}" }
                                p { "{t.get(Msg::ProfileProductOwner(change.product_owner.clone()))}" }
                                p { class: "pre-wrap", "{t.get(Msg::ChangeReason(change.reason.clone()))}" }
                                p { {t.get(Msg::ChangedBy { who: change.changed_by.clone(), at: utc(change.changed_at_micros, &t) }).into_owned()} }
                            }
                        }
                    }
                }
            }
            crate::topic_forms::ProfileForm { data: data.clone(), reload_generation: reload }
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
                            id: record_anchor("invariant", &invariant.invariant_id),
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
    let heading = record_anchor("objections-heading", &claim.claim_id);
    rsx! {
        section { "aria-labelledby": "{heading}", class: "section stack",
            h4 { id: "{heading}", class: "type-heading", "{t.get(Msg::ObjectionsHeading)}" }
            if claim.objections.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            for objection in &claim.objections {
                article { key: "{objection.objection_id}", id: record_anchor("objection", &objection.objection_id), class: "claim-record", tabindex: "-1",
                    p { {t.get(Msg::ObjectionRaised { status: objection.status.clone(), by: objection.raised_by.clone(), at: utc(objection.raised_at_micros, &t) }).into_owned()} }
                    p { class: "pre-wrap", "{objection.reason}" }
                    AskAiAboutObjection { objection_id: objection.objection_id, selected_objection }
                    if let Some(citation) = &objection.cited_evidence {
                        if let Some(material) = materials.iter().find(|m| m.material_id == citation.material_id) {
                            TopicLink {
                                topic_id: topic_id.to_string(),
                                anchor: record_anchor("material", &material.material_id),
                                current,
                                {t.get(Msg::ObjectionTarget { title: material.title.clone(), version: citation.version }).into_owned()}
                            }
                        }
                    }
                    if objection.inaccessible_evidence_count > 0 {
                        p { "{crate::claim_record::inaccessible_line(t, objection.inaccessible_evidence_count)}" }
                    }
                    for position in &objection.positions {
                        p { {t.get(Msg::ObjectionMaintained { member: position.member.clone(), at: utc(position.recorded_at_micros, &t) }).into_owned()} }
                        p { "{position.known_reason.clone().unwrap_or_else(unknown_reason)}" }
                    }
                    for resolution in &objection.resolutions {
                        p { {t.get(Msg::ObjectionResolved { status: resolution.status.clone(), by: resolution.resolved_by.clone(), at: utc(resolution.recorded_at_micros, &t) }).into_owned()} }
                        p { "{resolution.known_reason.clone().unwrap_or_else(unknown_reason)}" }
                    }
                    if let Some(correction) = &objection.correction {
                        p { {t.get(Msg::ObjectionCorrected { previous: correction.previous_state.clone(), state: correction.state.clone(), result: correction.result.clone() }).into_owned()} }
                        a { href: format!("#{}", record_anchor("claim-history-content", &claim.claim_id)), class: "link-control", "{t.get(Msg::ViewPreviousState)}" }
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
    let position = marker
        .strip_prefix(crate::machine_text::IMAGE_REGION_PREFIX)?
        .strip_suffix(']')?;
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
            crate::machine_text::OFFLINE_QUOTE_MARKER => Some(0),
            crate::machine_text::OFFLINE_INTERPRETATION_MARKER => Some(1),
            crate::machine_text::OFFLINE_MISSING_MARKER => Some(2),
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

pub(crate) fn utc_date(micros: i64, t: &crate::i18n::Text) -> String {
    let mut stamp = utc_value(micros);
    if let Some(end) = stamp.find(' ') {
        stamp.truncate(end);
        stamp.push_str(t.get(crate::i18n::Msg::UtcSuffix).as_ref());
    }
    stamp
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
                    .is_none_or(|element| element.tag_name() == crate::machine_text::DOM_BODY_TAG)
            })
    }
}

/// The server's limit and wording.
pub(crate) const MAX_CITED_STATEMENTS: usize = 8;

/// The key of the form input a refusal's field names (the controls' field
/// names the forms draw), or none for an input no form of this crate draws.
pub(crate) fn field_key(field: ideapot_wire::RefusalFieldWire) -> Option<&'static str> {
    use ideapot_wire::RefusalFieldWire as F;
    Some(match field {
        F::Purpose => crate::machine_text::PURPOSE,
        F::ChangeReason => crate::machine_text::CHANGE_REASON,
        F::Reason | F::ObjectionReason => crate::machine_text::REASON,
        F::InvariantStatement => crate::machine_text::STATEMENT,
        F::InvariantSource => crate::machine_text::SOURCE,
        F::InvariantApplicability => crate::machine_text::APPLICABILITY,
        F::MarkdownFile => crate::machine_text::MARKDOWN_FILE,
        F::MaterialFile => crate::machine_text::MATERIAL_FILE,
        F::Interpretation => crate::machine_text::INTERPRETATION,
        F::Position => crate::machine_text::POSITION,
        F::MaterialTitle => crate::machine_text::MATERIAL_TITLE,
        F::Audience => crate::machine_text::AUDIENCE,
        F::VersionReason => crate::machine_text::VERSION_REASON,
        F::MaterialInput => crate::machine_text::MATERIAL_INPUT,
        F::OfflineKind => crate::machine_text::OFFLINE_KIND,
        F::ParticipationContext => crate::machine_text::PARTICIPATION_CONTEXT,
        F::DirectQuote => crate::machine_text::DIRECT_QUOTE,
        F::RecorderInterpretation => crate::machine_text::RECORDER_INTERPRETATION,
        F::MissingReason => crate::machine_text::MISSING_REASON,
        F::ClaimBody => crate::machine_text::CLAIM_BODY,
        F::ContributionForm => crate::machine_text::CONTRIBUTION_FORM,
        F::VerificationState => crate::machine_text::VERIFICATION_STATE,
        F::ConfirmationCondition => crate::machine_text::CONFIRMATION_CONDITION,
        F::ReviewResult => crate::machine_text::REVIEW_RESULT,
        F::ReadableEvidence => crate::machine_text::READABLE_EVIDENCE,
        F::Resolution => crate::machine_text::RESOLUTION,
        F::TargetCitedEvidence => crate::machine_text::TARGET_CITED_EVIDENCE,
        F::RelationKind => crate::machine_text::RELATION_KIND,
        F::ToClaim => crate::machine_text::TO_CLAIM,
        F::ClientStatements => crate::machine_text::CLIENT_STATEMENTS,
        F::KeyQuestion => crate::machine_text::KEY_QUESTION,
        F::AlignmentReason => crate::machine_text::ALIGNMENT_REASON,
        F::StancePosition => crate::machine_text::STANCE_POSITION,
        F::StatementPosition => crate::machine_text::STATEMENT_POSITION,
        F::Visibility => crate::machine_text::VISIBILITY,
        F::ReasonVisibility => crate::machine_text::REASON_VISIBILITY,
        F::DecisionWording => crate::machine_text::DECISION_WORDING,
        F::RevisionReason => crate::machine_text::REVISION_REASON,
        F::Premises => crate::machine_text::PREMISES,
        F::Term => crate::machine_text::CONCEPT_TERM,
        F::Meaning => crate::machine_text::CONCEPT_MEANING,
        F::CorrectionReason => crate::machine_text::CONCEPT_REASON,
        F::Sources => crate::machine_text::CONCEPT_SOURCES,
        F::ConceptTo => crate::machine_text::CONCEPT_TO,
        F::ConceptCondition => crate::machine_text::CONCEPT_CONDITION,
        F::ConceptChangeReason => crate::machine_text::CONCEPT_CHANGE_REASON,
        F::ObjectionImpact => crate::machine_text::SCOPE_OBJECTION_IMPACT,
        F::ObjectionParticipationReason => crate::machine_text::SCOPE_OBJECTION_REASON,
        F::ObjectionJudgeReason => crate::machine_text::SCOPE_OBJECTION_JUDGE_REASON,
        F::ExecutionName => crate::machine_text::EXECUTION_NAME,
        F::ExecutionDescription => crate::machine_text::EXECUTION_DESCRIPTION,
        F::ExecutionAssignee => crate::machine_text::EXECUTION_ASSIGNEE,
        F::ExecutionProgressNote => crate::machine_text::EXECUTION_PROGRESS_NOTE,
        F::ExecutionCompletionNote => crate::machine_text::EXECUTION_COMPLETION_NOTE,
        F::ExecutionJudgment => crate::machine_text::EXECUTION_JUDGMENT,
        F::ExecutionReason => crate::machine_text::EXECUTION_REASON,
        F::ExecutionConditions => crate::machine_text::EXECUTION_CONDITIONS,
        F::ExecutionReviewCondition => crate::machine_text::EXECUTION_REVIEW_CONDITION,
        F::ReconsiderationReason => crate::machine_text::RECONSIDERATION_REASON,
        F::DraftKind => crate::machine_text::ARTIFACTS_DRAFT_KIND,
        F::HandoffTarget => crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD,
        F::HandoffPurpose => crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD,
        F::HandoffItems => crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
        F::DeliveryDate => crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD,
        F::DeliveryConfirmation => crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD,
        F::ClientQuestion => crate::machine_text::CLIENT_RELAY_QUESTION_FIELD,
        F::ClientQuote => crate::machine_text::CLIENT_RELAY_QUOTE_FIELD,
        F::ClientSpeaker => crate::machine_text::CLIENT_RELAY_SPEAKER_FIELD,
        F::ClientChannel => crate::machine_text::CLIENT_RELAY_CHANNEL_FIELD,
        F::ClientSaidOn => crate::machine_text::CLIENT_RELAY_SAID_ON_FIELD,
        F::ClientChanges => crate::machine_text::CLIENT_RELAY_CHANGES_FIELD,
        F::ClientCorrectionReason => crate::machine_text::CLIENT_RELAY_CORRECTION_REASON_FIELD,
        F::ClientRelayedOn => crate::machine_text::CLIENT_RELAY_RELAYED_ON_FIELD,
        F::ClientNoResponseReason => crate::machine_text::CLIENT_RELAY_NO_RESPONSE_REASON_FIELD,
        F::ClientCheckedOn => crate::machine_text::CLIENT_RELAY_CHECKED_ON_FIELD,
        F::ClientOutcome => crate::machine_text::CLIENT_RELAY_OUTCOME_FIELD,
        F::ClientConditions => crate::machine_text::CLIENT_RELAY_CONDITIONS_FIELD,
        F::ClientEvidence => crate::machine_text::CLIENT_RELAY_EVIDENCE_FIELD,
        F::ClientReviewReason => crate::machine_text::CLIENT_RELAY_REVIEW_REASON_FIELD,
        F::WorkspaceAudience => crate::machine_text::SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD,
        F::TopicAudience => crate::machine_text::SHARING_POLICY_TOPIC_AUDIENCE_FIELD,
        F::OnlineSource
        | F::OnlineAddress
        | F::GitSource
        | F::GitRepository
        | F::GitPath
        | F::GitRefKind
        | F::GitRef
        | F::ConversationSource
        | F::ConversationChannel
        | F::ConversationUnit
        | F::ConversationLink
        | F::ConversationWindow
        | F::Question
        | F::Answer
        | F::ProposalSelection
        | F::Areas
        | F::DraftMaterials
        | F::ShareItems
        | F::AttentionItem => return None,
    })
}

/// The key of the field a server refusal is tied to: the input its code
/// names, and the two concept refusals and two handoff refusals that name
/// their input by their meaning alone.
fn refusal_key(refusal: crate::refusal::Rejection) -> Option<&'static str> {
    use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
    match refusal.code()? {
        C::SourceUnavailable => Some(crate::machine_text::CONCEPT_SOURCES),
        C::TargetUnavailable => Some(crate::machine_text::CONCEPT_LINKED_TARGET),
        C::HandoffSelectionChanged | C::HandoffTooLarge => field_key(F::HandoffItems),
        _ => field_key(refusal.field()?),
    }
}

/// The key of the field a server refusal is tied to, if the asking form draws
/// it: `accepts` says which fields the form draws.
pub(crate) fn server_field_name(
    refusal: crate::refusal::Rejection,
    accepts: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    refusal_key(refusal).filter(|key| accepts(key))
}

/// The id of a relation's list item: the kind in lower case and hyphenated,
/// then the tails of the two claims (`relation-disputes-…` is the dissent links' target).
pub(crate) fn relation_anchor(
    kind: &str,
    from: impl std::fmt::Display,
    to: impl std::fmt::Display,
) -> String {
    format!(
        "relation-{}-{}-{}",
        kind.to_ascii_lowercase().replace(' ', "-"),
        record_tail_of(&from.to_string()),
        record_tail_of(&to.to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "server")]
    #[test]
    fn a_malformed_topic_id_is_refused_as_a_missing_or_inaccessible_topic_is() {
        let topic = Uuid::from_u128(2);
        assert_eq!(parse_topic_id(&topic.to_string()), Ok(topic));
        let refused = crate::routes::topic_refused();
        assert_eq!(
            parse_topic_id("not-a-uuid").expect_err("does not parse"),
            refused
        );
        assert_eq!(
            workbench_failure(ideapot_application::services::workbench::WorkbenchError::NotFound),
            refused
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn a_material_target_keeps_the_person_topic_material_order_and_refuses_any_bad_id() {
        let (actor, topic, material) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let parsed = parse_material_target(
            &actor.to_string(),
            &topic.to_string(),
            &material.to_string(),
        )
        .expect("three UUIDs parse");
        assert_eq!(parsed, (actor, topic, material));

        let not_found = crate::refusal::not_found().to_string();
        let (a, t, m) = (actor.to_string(), topic.to_string(), material.to_string());
        let bad = "not-a-uuid";
        let each_bad: [[&str; 3]; 3] = [[bad, &t, &m], [&a, bad, &m], [&a, &t, bad]];
        for ids in each_bad {
            let error = parse_material_target(ids[0], ids[1], ids[2])
                .expect_err("an unparseable id is refused");
            assert_eq!(error.to_string(), not_found);
        }
    }

    #[test]
    fn refusal_codes_link_to_rendered_fields() {
        use crate::test_support::refusal;
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        for code in C::SAMPLES {
            // A code that names a field a form of this crate draws is shown
            // on that field's control by some authoring form: a code no form
            // draws would be unreachable.
            if refusal_key(refusal(*code)).is_none() {
                continue;
            }
            let rendered = crate::claim_form::tests::server_code_is_linked(*code)
                || crate::review_form::tests::server_code_is_linked(*code)
                || crate::objection_forms::tests::server_code_is_linked(*code)
                || crate::topic_forms::tests::server_code_is_linked(*code)
                || crate::relation_form::tests::server_code_is_linked(*code)
                || crate::material_forms::tests::server_code_is_linked(*code)
                || crate::understanding_forms::tests::server_code_is_linked(*code)
                || crate::agreement_forms::tests::server_code_is_linked(*code)
                || crate::concept_forms::tests::server_code_is_linked(*code)
                || crate::impact_forms::tests::server_code_is_linked(*code)
                || crate::artifact_forms::tests::server_code_is_linked(*code)
                || crate::handoff_forms::tests::server_code_is_linked(*code)
                || crate::handoff_forms::tests::delivery_code_is_linked(*code)
                || crate::client_relay_forms::tests::server_code_is_linked(*code)
                || crate::settings_forms::tests::server_code_is_linked(*code);
            assert!(rendered, "unreachable field mapping: {code:?}");
        }
        let key_of = |code| server_field_name(refusal(code), |_| true);
        // The codes of the relation and review forms are tied to their field
        // and shown on a rendered form.
        for (code, field) in [
            (
                C::IfPremiseNotVerifiable,
                crate::machine_text::VERIFICATION_STATE,
            ),
            (C::ClaimSelfRelation, crate::machine_text::TO_CLAIM),
            (C::ClaimRelationExists, crate::machine_text::TO_CLAIM),
        ] {
            assert_eq!(key_of(code), Some(field), "{code:?}");
            assert!(
                crate::relation_form::tests::server_code_is_linked(code)
                    || crate::review_form::tests::server_code_is_linked(code),
                "{code:?}"
            );
        }
        // The codes the S-06 relation and link forms brought are tied to
        // their field and shown on the form that draws it; the change reason
        // of S-02 and the screen's generic "unavailable" are shown on no S-06
        // form.
        for (code, field) in [
            (
                C::Required {
                    field: F::ConceptChangeReason,
                },
                crate::machine_text::CONCEPT_CHANGE_REASON,
            ),
            (
                C::ControlCharacters {
                    field: F::ConceptChangeReason,
                },
                crate::machine_text::CONCEPT_CHANGE_REASON,
            ),
            (
                C::Required {
                    field: F::ConceptCondition,
                },
                crate::machine_text::CONCEPT_CONDITION,
            ),
            (
                C::TargetUnavailable,
                crate::machine_text::CONCEPT_LINKED_TARGET,
            ),
            (C::MeaningSelfRelation, crate::machine_text::CONCEPT_TO),
        ] {
            assert_eq!(key_of(code), Some(field), "{code:?}");
            assert!(
                crate::concept_forms::tests::server_code_is_linked(code),
                "{code:?}"
            );
        }
        for code in [
            C::Required {
                field: F::ChangeReason,
            },
            C::Unavailable,
            C::NotFound,
        ] {
            assert!(
                !crate::concept_forms::tests::server_code_is_linked(code),
                "{code:?}"
            );
        }
        // Refusals that name no field are tied to nothing, and neither is a
        // code this build does not know.
        for code in [
            C::NotFound,
            C::Unavailable,
            C::ContextChanged,
            C::InvalidRequest,
        ] {
            assert!(
                !crate::material_forms::tests::server_code_is_linked(code),
                "{code:?}"
            );
            assert_eq!(key_of(code), None, "{code:?}");
        }
        assert_eq!(
            server_field_name(crate::refusal::Rejection::unknown(), |_| true),
            None
        );
        // A limit is tied to its field whatever limit the budget sets.
        for limit in [1, 4000, u64::MAX] {
            assert_eq!(
                key_of(C::TooLong {
                    field: F::Interpretation,
                    limit
                }),
                Some(crate::machine_text::INTERPRETATION)
            );
        }
        // A field no form of this crate draws is tied to nothing.
        assert_eq!(
            key_of(C::Required {
                field: F::OnlineSource
            }),
            None
        );
    }

    /// The S-10 forms, in [`s10_expected`]'s order (the generation, an
    /// update, a mark, the choice of a handoff, a delivery's record), with
    /// the field names each draws.
    const S10_FORMS: [&[&str]; 5] = [
        &[crate::machine_text::ARTIFACTS_DRAFT_KIND],
        &[],
        &[],
        &[
            crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD,
            crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD,
            crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD,
        ],
        &[
            crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD,
            crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD,
        ],
    ];

    /// Every S-10 refusal code a form ties to a field, written out form by
    /// form (in [`S10_FORMS`]' order): the field it is shown on.
    fn s10_expected() -> Vec<(ideapot_wire::MessageCodeWire, [Option<&'static str>; 5])> {
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let generate = |field| [Some(field), None, None, None, None];
        let choose = |field| [None, None, None, Some(field), None];
        let delivery = |field| [None, None, None, None, Some(field)];
        let kind = crate::machine_text::ARTIFACTS_DRAFT_KIND;
        let target = crate::machine_text::ARTIFACTS_HANDOFF_TARGET_FIELD;
        let purpose = crate::machine_text::ARTIFACTS_HANDOFF_PURPOSE_FIELD;
        let items = crate::machine_text::ARTIFACTS_HANDOFF_ITEMS_FIELD;
        let date = crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_DATE_FIELD;
        vec![
            (
                C::Choose {
                    field: F::DraftKind,
                },
                generate(kind),
            ),
            (
                C::ControlCharacters {
                    field: F::DraftKind,
                },
                generate(kind),
            ),
            (C::UnknownDraftKind, generate(kind)),
            (
                C::Required {
                    field: F::HandoffTarget,
                },
                choose(target),
            ),
            (
                C::ControlCharacters {
                    field: F::HandoffTarget,
                },
                choose(target),
            ),
            (
                C::TooLong {
                    field: F::HandoffTarget,
                    limit: 200,
                },
                choose(target),
            ),
            (
                C::Required {
                    field: F::HandoffPurpose,
                },
                choose(purpose),
            ),
            (
                C::ControlCharacters {
                    field: F::HandoffPurpose,
                },
                choose(purpose),
            ),
            (
                C::TooLong {
                    field: F::HandoffPurpose,
                    limit: 2000,
                },
                choose(purpose),
            ),
            (
                C::Choose {
                    field: F::HandoffItems,
                },
                choose(items),
            ),
            (C::TooManyHandoffItems, choose(items)),
            (C::DuplicateHandoffItem, choose(items)),
            (C::HandoffSelectionChanged, choose(items)),
            (C::HandoffTooLarge, choose(items)),
            (
                C::Required {
                    field: F::DeliveryDate,
                },
                delivery(date),
            ),
            (C::DeliveryInFuture, delivery(date)),
            (C::DeliveryBeforeExport, delivery(date)),
            (
                C::ConfirmDelivery,
                delivery(crate::machine_text::ARTIFACTS_HANDOFF_DELIVERY_CONFIRM_FIELD),
            ),
        ]
    }

    #[test]
    fn every_s10_refusal_code_has_its_explicit_form_and_field() {
        use crate::test_support::refusal;
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let tied =
            |code, form: &[&str]| server_field_name(refusal(code), |field| form.contains(&field));
        for (code, expected) in s10_expected() {
            for (index, form) in S10_FORMS.iter().enumerate() {
                assert_eq!(
                    tied(code, form),
                    expected[index],
                    "{code:?} on form {index}"
                );
            }
        }
        // The wire's codes that name an S-10 field by their meaning alone are
        // exactly these: none more, none fewer. (The codes that take a field
        // as an argument are listed above, by field.)
        let s10_fields: Vec<&str> = S10_FORMS
            .iter()
            .flat_map(|form| form.iter().copied())
            .collect();
        let takes_field = |code: &C| {
            matches!(
                code,
                C::Required { .. }
                    | C::Choose { .. }
                    | C::ControlCharacters { .. }
                    | C::OneLine { .. }
                    | C::TooLong { .. }
                    | C::MarkerLine { .. }
                    | C::DateFormat { .. }
            )
        };
        let mut wire: Vec<String> = C::SAMPLES
            .iter()
            .filter(|code| !takes_field(code))
            .filter(|code| {
                refusal_key(refusal(**code)).is_some_and(|key| s10_fields.contains(&key))
            })
            .map(|code| format!("{code:?}"))
            .collect();
        let mut listed: Vec<String> = s10_expected()
            .iter()
            .filter(|(code, _)| !takes_field(code))
            .map(|(code, _)| format!("{code:?}"))
            .collect();
        wire.sort_unstable();
        listed.sort_unstable();
        assert_eq!(wire, listed);
        // The refusals that name no field reach no S-10 field: the form's
        // status line says them.
        for code in [
            C::ArtifactNotRelated,
            C::ArtifactAlreadyMarked,
            C::HandoffPreviewAgain,
            C::HandoffConfirmItems,
            C::HandoffNotAllIncluded,
            C::HandoffBundleChanged,
            C::AlreadyDelivered,
            C::HandoffExportChanged,
            C::NotFound,
        ] {
            for (index, form) in S10_FORMS.iter().enumerate() {
                assert_eq!(tied(code, form), None, "{code:?} on form {index}");
            }
        }
        // The topic purpose form never takes a handoff purpose refusal, and
        // the handoff never takes the topic purpose's.
        assert_eq!(
            tied(
                C::Required {
                    field: F::HandoffPurpose
                },
                &[crate::machine_text::PURPOSE]
            ),
            None
        );
        assert_eq!(tied(C::Required { field: F::Purpose }, S10_FORMS[3]), None);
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
            unconfirmed: extraction == Some(crate::machine_text::UNCONFIRMED_EXTRACTION),
            excluded: extraction == Some(crate::machine_text::UNCONFIRMED_EXTRACTION),
            can_withdraw: true,
            can_report_access_lost: true,
            can_request_deletion: false,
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
        assert!(citable(&material(Some(crate::machine_text::EXTRACTED))));
        assert!(!citable(&material(Some(
            crate::machine_text::UNCONFIRMED_EXTRACTION
        ))));
        // An image is always an unconfirmed contributor interpretation.
        let image = MaterialWire {
            channel: "Image".into(),
            extraction_reason: Some("Interpretation entered by a contributor; not verified".into()),
            ..material(Some(crate::machine_text::UNCONFIRMED_EXTRACTION))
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
        let t = crate::i18n::Text::english();
        assert_eq!(date_micros("1970-01-01"), Some(0));
        assert_eq!(date_micros("1969-12-31"), Some(-86_400_000_000));
        for date in [
            "1969-12-31",
            "2000-02-29",
            "2024-03-01",
            "2026-10-17",
            "1600-01-01",
        ] {
            assert_eq!(
                utc_date(date_micros(date).unwrap(), &t),
                format!("{date} UTC")
            );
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
            ai_proposed: false,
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
        assert!(html.contains("aria-labelledby=\"objections-heading-000000000001\""));
        assert!(html.contains(">Objections</h4>"));
        assert!(!html.contains("member maintained"));
        assert!(html.contains("owner maintained their position"));
        assert_eq!(html.matches("No reason recorded").count(), 2);
        assert!(html.contains("a limit of independent review, not a rebuttal"));
        assert!(html.contains("Corrected after objection: Uncertainty → Verified fact; result Confirmed against public evidence"));
        assert!(html.contains("href=\"#claim-history-content-000000000001\""));
        // The raise form opens beside the list: a closed region and its opener.
        assert!(html.contains("Audience: Topic members"));
        assert!(html.contains("Target claim: A disputed assertion · version 2"));
        assert!(html.contains("id=\"raise-objection-000000000001-toggle\""));
        assert!(html.contains("id=\"maintain-objection-000000000002-toggle\""));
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
        let t = crate::i18n::Text::english();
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
        assert!(html.contains(&utc(1_700_000_000_000_000, &t)));
        assert!(html.contains(&utc(1_700_000_001_000_000, &t)));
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
            ai_proposed: false,
        }
    }

    fn relay_workbench(statements: Vec<ClientStatementCandidateWire>) -> TopicWorkbenchWire {
        TopicWorkbenchWire {
            schema_version: ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION,
            topic_id: Uuid::from_u128(TOPIC),
            title: "Topic".into(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            purpose_change: None,
            profile: Default::default(),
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
            pending_deletions: vec![],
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
        let id = "claim-000000000001";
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
        let id = "claim-000000000001";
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
        let id = "claim-000000000001";
        assert_eq!(
            html,
            format!(
                "<p id=\"{id}-meaning-corrected\" class=\"claim-record__row\">A concept meaning this claim is linked to was corrected.</p><ul id=\"{id}-meaning-corrections\" class=\"claim-record__row\"><li>Concept 1, meaning 2: linked v1 (now v3)</li><li>Concept 4, meaning 5: linked v2 (now v3)</li></ul><a id=\"{id}-meaning-corrected-open\" class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000003/concepts#meaning-2\">Open concept</a>"
            )
        );
    }

    #[test]
    fn only_a_new_material_change_waits_before_the_topic_reads_again() {
        let note = |kind, cursor: &str| ideapot_wire::ChangeNotificationWire {
            schema_version: 1,
            kind,
            topic_id: Some(Uuid::from_u128(TOPIC)),
            cursor: cursor.into(),
        };
        let kinds = [ChangeKind::Material];
        let material = note(ChangeKind::Material, "c2");
        assert!(woken_by(Some("c1"), Some("c2"), Some(&material), &kinds));
        // A reload at the same minimum, and the `Topic` change that follows
        // the material's (a new minimum, another kind), read at once.
        assert!(!woken_by(Some("c2"), Some("c2"), Some(&material), &kinds));
        assert!(!woken_by(
            Some("c2"),
            Some("c3"),
            Some(&note(ChangeKind::Topic, "c3")),
            &kinds
        ));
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
