// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-02: authorized exploration, explicit contributions, and deterministic summary.
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::client_relay::ClientStatementKindWire;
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
fn InvariantHistory(topic_id: Uuid, history: Vec<InvariantHistoryWire>) -> Element {
    rsx! {
        section { "aria-label": "Change history", class: "mt-3",
            h3 { class: "font-semibold", "Change history" }
            ol {
                for change in &history {
                    li { key: "{change.version}", class: "mt-3",
                        h4 { class: "font-semibold", "Version {change.version}" }
                        p { class: "whitespace-pre-wrap", "Statement: {change.statement}" }
                        p { class: "whitespace-pre-wrap", "Source: {change.source}" }
                        p { class: "whitespace-pre-wrap", "Applicability: {change.applicability}" }
                        if let Some(reason) = &change.reason {
                            p { class: "whitespace-pre-wrap", "Reason: {reason}" }
                        }
                        p { "Changed by {change.changed_by} at {utc(change.changed_at_micros)}" }
                        if change.version >= 2 {
                            a { class: "block underline", href: "{crate::impact::impact_href(topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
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
        .map_err(|error| ServerFnError::new(error.to_string()))?;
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
    .map_err(|error| ServerFnError::new(error.to_string()))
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

fn inaccessible_evidence(count: u32) -> String {
    format!(
        "{count} cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"
    )
}

fn claim_title(claims: &[ClaimWire], claim_id: Uuid) -> &str {
    claims
        .iter()
        .find(|claim| claim.claim_id == claim_id)
        .map_or("Claim", |claim| claim.body.as_str())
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

#[component]
pub fn TopicWorkbench(
    topic_id: String,
    mut detail_request: Signal<Option<String>>,
    mut workbench_revision: Signal<u64>,
    mut selected_objection: Signal<Option<Uuid>>,
    #[props(default)] onshare: EventHandler<Uuid>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum_cursor = crate::live_updates::use_minimum(Some(topic_id.clone()), WORKBENCH_KINDS);
    let mut reload_generation = use_signal(|| 0_u64);
    // Epic 11: the online-material controller lives in this page-level
    // component, so no live refresh, reload or closing form can drop it.
    let online = crate::online_material::use_online_material(
        Uuid::parse_str(&topic_id).unwrap_or_default(),
        reload_generation(),
        workbench_revision,
    );
    // The minimum of the previous read, to tell a new live change from a
    // reload or a commit at the same minimum. Kept outside the render: the
    // resource runs the latest render's closure.
    let previous_minimum = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<String>)));
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let requested_target = detail_request();
        let _revision = workbench_revision();
        let reload = reload_generation();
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
            crate::live_updates::read_reflected(|| {
                read_topic_workbench_reflected(topic_id.clone(), minimum.clone())
            })
            .await
            .map(|(data, cursor)| {
                if refreshed {
                    live.applied.set(Some(cursor.clone()));
                }
                (requested_target, data, cursor, reload)
            })
        }
    }));
    use_effect(move || {
        let response = resource.read();
        if let Some(Ok((_, data, _, _))) = &*response {
            if selected_objection().is_some_and(|id| {
                !data.claims.iter().any(|claim| {
                    claim
                        .objections
                        .iter()
                        .any(|objection| objection.objection_id == id)
                })
            }) {
                selected_objection.set(None);
            }
        }
    });
    let mut official = use_signal(|| false);
    let mut detail_scroll_pending = use_signal(|| false);
    // A rendered detail link is consumed once; live refreshes must not scroll again.
    use_effect(move || {
        if detail_request().is_some() {
            official.set(false);
            detail_scroll_pending.set(true);
        }
    });
    // Run after the refreshed records render, not when the link first changes the fragment.
    #[cfg(feature = "web")]
    use_effect(move || {
        let response = resource.read();
        let Some(Ok((Some(target), _, _, _))) = &*response else {
            return;
        };
        if !*detail_scroll_pending.peek() || detail_request.peek().as_ref() != Some(target) {
            return;
        }
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(target))
        {
            element.scroll_into_view();
            detail_scroll_pending.set(false);
        }
    });
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    match &*resource.read_unchecked() {
        Some(Ok((_, data, cursor, reload))) => rsx! {
            section { "data-component": "topic-workbench", "data-hydrated": "{hydrated}", "data-reflected-cursor": "{cursor}",
                header {
                    h1 { class: "mt-4 text-display text-ink", "{data.title}" }
                    p { class: "mt-2 whitespace-pre-wrap text-doc-body", "{data.purpose}" }
                    p { "Purpose v{data.purpose_version} · Topic v{data.topic_version}" }
                    if let Some(change) = &data.purpose_change {
                        p { class: "whitespace-pre-wrap", "Changed by {change.changed_by} at {utc(change.changed_at_micros)}: {change.reason}" }
                    }
                    p { "Read at {utc(data.read_at_micros)}" }
                    h2 { class: "mt-4 text-doc-h3", "Related members" }
                    if data.related_members.is_empty() { p { "None yet" } }
                    for (member, anchor) in related_anchors(&data.related_members) { p { key: "{anchor}", id: "{anchor}", tabindex: "-1", "{member.handle}: {member.reason}" } }
                    a { id: "participation-scope-link", class: "block underline", href: "{crate::scope_objection::scope_href(data.topic_id)}", "{crate::scope_objection::SCOPE_LINK}" }
                }
                div { role: "group", "aria-label": "Content view", class: "mt-5 flex gap-3",
                    button { r#type: "button", class: "rounded border border-rule px-3 py-2", "aria-pressed": "{!official()}", onclick: move |_| official.set(false), "Exploration view" }
                    button { r#type: "button", class: "rounded border border-rule px-3 py-2", "aria-pressed": "{official}", onclick: move |_| official.set(true), "Official view" }
                    button { r#type: "button", class: "rounded border border-rule px-3 py-2", onclick: move |_| reload_generation += 1, "Reload workbench" }
                }
                if official() {
                    crate::official::OfficialContent { key: "official-{topic_id}", topic_id: topic_id.clone(), points: crate::official::open_points(data), detail_request }
                }
                div { hidden: official(),
                    section { "aria-label": "Core summary", class: "mt-5 rounded border border-rule p-5",
                        h2 { class: "text-doc-h3", "Core summary" }
                        p { "Deterministic summary of the content you can access; not AI-generated." }
                        for section in &data.summary {
                            h3 { class: "mt-3 font-semibold", "{section.heading}" }
                            if section.items.is_empty() { p { "None yet" } }
                            for item in &section.items {
                                p { "{item.text}" }
                                for claim_id in &item.claim_ids {
                                    a { class: "mr-3 inline-block underline", href: "#claim-{claim_id}", "View claim: {claim_title(&data.claims, *claim_id)}" }
                                }
                            }
                        }
                    }
                    section { "aria-label": "Invariants", class: "mt-5",
                        h2 { class: "text-doc-h3", "Invariants" }
                        if data.invariants.is_empty() { p { "None yet" } }
                        for invariant in &data.invariants {
                            article { key: "{invariant.invariant_id}", id: "invariant-{invariant.invariant_id}", class: "mt-3 rounded border border-rule p-4",
                                p { "{invariant.statement}" } p { "{invariant.status}" }
                                p { "Source: {invariant.source}" } p { "Applicability: {invariant.applicability}" }
                                InvariantHistory { topic_id: data.topic_id, history: invariant.history.clone() }
                                WorkbenchForm { topic_id: data.topic_id, mode: "Revise invariant", target: Some(invariant.invariant_id), viewed_version: invariant.version, reload_generation: *reload, initial_fields: Fields::from([("Statement".into(), invariant.statement.clone()), ("Source".into(), invariant.source.clone()), ("Applicability".into(), invariant.applicability.clone()), ("Change reason".into(), String::new())]), materials: data.materials.clone(), claims: data.claims.clone(), oncommitted: move |_| workbench_revision += 1 }
                            }
                        }
                    }
                    section { "aria-label": "Materials", class: "mt-5",
                        h2 { class: "text-doc-h3", "Materials" }
                        if data.materials.is_empty() { p { "None yet" } }
                        if data.inaccessible_evidence_count > 0 { p { "{inaccessible_evidence(data.inaccessible_evidence_count)}" } }
                        for material in &data.materials {
                            MaterialRecord { key: "{material.material_id}", topic_id: data.topic_id, material: material.clone(), reload_generation: *reload, oncommitted: move |_| workbench_revision += 1 }
                            if material.can_share {
                                button { id: "share-material-{material.material_id}", r#type: "button", onclick: {
                                    let material_id = material.material_id;
                                    move |_| onshare.call(material_id)
                                }, "Share" }
                            }
                        }
                    }
                    crate::sharing::ReceivedShares {
                        topic_id: data.topic_id,
                        workbench_revision,
                        onfollow: move |target| detail_request.set(Some(target)),
                    }
                    section { "aria-label": "Claims", class: "mt-5",
                        h2 { class: "text-doc-h3", "Claims" }
                        if data.claims.is_empty() { p { "None yet" } }
                        for claim in &data.claims {
                            article { key: "{claim.claim_id}", id: "claim-{claim.claim_id}", class: "mt-3 rounded border border-rule p-4",
                                h3 { class: "font-semibold", "{claim.body}" }
                                p { "{claim.state} · {claim.form} · Contributor: {claim.contributor}" }
                                if claim.state == "If premise" { p { "Not adopted as true" } }
                                p { "Condition: {claim.condition.as_deref().unwrap_or(\"Unknown\")}" }
                                p { "Valid scope: {claim.scope.as_deref().unwrap_or(\"Unknown\")}" }
                                for citation in &claim.evidence {
                                    if let Some(material) = data.materials.iter().find(|m| m.material_id == citation.material_id) {
                                        a { class: "block underline", href: "#material-{material.material_id}", "{material.title} v{citation.version}" if citation.version != material.version { " (now v{material.version})" } }
                                    }
                                }
                                if !claim.interprets.is_empty() {
                                    {claim_interpretation(data.topic_id, claim, &data.client_statements)}
                                }
                                for revision in &claim.private_material_revisions {
                                    p { "Cited material revised: v{revision.previous_version} → v{revision.current_version} (your Only-me material) — review needed" }
                                }
                                if data.claim_cited_evidence_changed(claim) {
                                    p { "Not current: cited evidence changed after this claim was recorded. Review needed." }
                                    a { class: "block underline", href: "{crate::impact::impact_href(data.topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
                                }
                                if data.claim_evidence_unavailable(claim) { p { "Evidence withdrawn/unavailable — {claim.evidence_unavailable_count} cited evidence item(s). Review needed." } }
                                if data.claim_cited_client_statement_changed(claim) {
                                    {client_statement_review(data, claim)}
                                }
                                if data.claim_linked_meaning_corrected(claim) {
                                    {meaning_correction_review(data.topic_id, claim)}
                                }
                                if claim.inaccessible_evidence_count > 0 { p { "{inaccessible_evidence(claim.inaccessible_evidence_count)}" } }
                                details { id: "claim-history-{claim.claim_id}",
                                    summary { "Review history" }
                                    div { id: "claim-history-content-{claim.claim_id}",
                                        if claim.review_history.is_empty() { p { "None yet" } }
                                        for review in &claim.review_history {
                                            p { "{review.previous_state.as_deref().unwrap_or(\"Recorded\")} → {review.state} · {review.reviewer} · {utc(review.recorded_at_micros)}" }
                                            p { "{review.result.as_deref().unwrap_or(\"Unknown\")}" }
                                            p { "Condition: {review.condition.as_deref().unwrap_or(\"Unknown\")}" }
                                        }
                                    }
                                }
                                WorkbenchForm { topic_id: data.topic_id, mode: "Review claim", target: Some(claim.claim_id), viewed_version: claim.version, reload_generation: *reload, materials: data.materials.clone(), claims: data.claims.clone(), statements: data.client_statements.clone(), oncommitted: move |_| workbench_revision += 1 }
                                Objections { topic_id: data.topic_id, claim: claim.clone(), materials: data.materials.clone(), claims: data.claims.clone(), reload_generation: *reload, oncommitted: move |_| workbench_revision += 1, selected_objection }
                            }
                        }
                    }
                    section { "aria-label": "Directed relations", class: "mt-5",
                        h2 { class: "text-doc-h3", "Directed relations" }
                        if data.relations.is_empty() { p { "None yet" } }
                        for relation in &data.relations {
                            p {
                                id: if relation.kind == "Disputes" { format!("relation-disputes-{}-{}", relation.claim_id, relation.related_claim_id) } else { String::new() },
                                a { class: "underline", href: "#claim-{relation.claim_id}", "{data.claims.iter().find(|c| c.claim_id == relation.claim_id).map(|c| c.body.as_str()).unwrap_or(\"Claim\")}" }
                                " {relation.kind} "
                                a { class: "underline", href: "#claim-{relation.related_claim_id}", "{data.claims.iter().find(|c| c.claim_id == relation.related_claim_id).map(|c| c.body.as_str()).unwrap_or(\"Claim\")}" }
                                " · {relation.status}"
                            }
                        }
                    }
                    crate::execution::Executions { key: "executions-{topic_id}", topic_id: topic_id.clone() }
                    crate::online_material::OnlineMaterialCommands { key: "online-material-{topic_id}", online }
                    for mode in ["Revise purpose", "Propose invariant", "Register material", "Record claim", "Relate claims"] {
                        WorkbenchForm { key: "{mode}", topic_id: data.topic_id, mode, viewed_version: data.purpose_version, reload_generation: *reload, initial_fields: if mode == "Revise purpose" { Fields::from([("Purpose".into(), data.purpose.clone()), ("Change reason".into(), String::new())]) } else { Fields::new() }, materials: data.materials.clone(), claims: data.claims.clone(), statements: if mode == "Record claim" { data.client_statements.clone() } else { Vec::new() }, oncommitted: move |_| workbench_revision += 1 }
                    }
                }
            }
        },
        Some(Err(error)) => rsx! { section { role: "alert",
            h1 { if error.to_string().contains("not found") { "Topic unavailable" } else { "Workbench unavailable" } }
            p { "This workbench could not be loaded." }
            button { onclick: move |_| resource.restart(), "Retry workbench" }
        } },
        None => rsx! { p { role: "status", "Loading workbench…" } },
    }
}

#[component]
fn Objections(
    topic_id: Uuid,
    claim: ClaimWire,
    materials: Vec<MaterialWire>,
    claims: Vec<ClaimWire>,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
    mut selected_objection: Signal<Option<Uuid>>,
) -> Element {
    rsx! {
        section { "aria-label": "Objections", class: "mt-5 border-t border-rule pt-4",
            h4 { class: "font-semibold", "Objections" }
            if claim.objections.is_empty() { p { "None yet" } }
            for objection in &claim.objections {
                article { key: "{objection.objection_id}", id: "objection-{objection.objection_id}", class: "mt-3 rounded border border-rule p-3",
                    p { "{objection.status} · Raised by {objection.raised_by} · {utc(objection.raised_at_micros)}" }
                    p { class: "whitespace-pre-wrap", "{objection.reason}" }
                    button {
                        r#type: "button",
                        class: "mt-2 rounded border border-rule px-3 py-2",
                        onclick: {
                            let id = objection.objection_id;
                            move |_| {
                                selected_objection.set(Some(id));
                                restore_focus("private-ai-question");
                            }
                        },
                        "Ask AI about this objection"
                    }
                    if let Some(citation) = &objection.cited_evidence {
                        if let Some(material) = materials.iter().find(|m| m.material_id == citation.material_id) {
                            a { href: "#material-{material.material_id}", class: "underline", "Target evidence: {material.title} v{citation.version}" }
                        }
                    }
                    if objection.inaccessible_evidence_count > 0 { p { "{inaccessible_evidence(objection.inaccessible_evidence_count)}" } }
                    for position in &objection.positions {
                        p { "{position.member} maintained their position · {utc(position.recorded_at_micros)}" }
                        p { "{position.known_reason.as_deref().unwrap_or(\"No reason recorded\")}" }
                    }
                    for resolution in &objection.resolutions {
                        p { "{resolution.status} · Resolved by {resolution.resolved_by} · {utc(resolution.recorded_at_micros)}" }
                        p { "{resolution.known_reason.as_deref().unwrap_or(\"No reason recorded\")}" }
                    }
                    if let Some(correction) = &objection.correction {
                        p { "Corrected after objection: {correction.previous_state} → {correction.state}; result {correction.result}" }
                        a { href: "#claim-history-content-{claim.claim_id}", class: "underline", "View previous state in review history" }
                    }
                    WorkbenchForm { topic_id, mode: "Maintain objection", target: Some(objection.objection_id), viewed_version: objection.version, reload_generation, materials: materials.clone(), claims: claims.clone(), oncommitted }
                    if objection.status == "Reviewing" || objection.status == "Unresolved" {
                        WorkbenchForm { topic_id, mode: "Resolve objection", target: Some(objection.objection_id), viewed_version: objection.version, reload_generation, materials: materials.clone(), claims: claims.clone(), oncommitted }
                    }
                }
            }
            WorkbenchForm { topic_id, mode: "Raise objection", target: Some(claim.claim_id), viewed_version: claim.version, reload_generation, materials, claims, oncommitted }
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
                WorkbenchForm { topic_id, mode: "Register new version", target: Some(material.material_id), viewed_version: material.version, reload_generation: reload_generation + material_reload(), original: OriginalKind::of_channel(&material.channel), materials: vec![], claims: vec![], oncommitted: move |_| { material_reload += 1; oncommitted.call(()); } }
            }
            if material.can_withdraw {
                WorkbenchForm { topic_id, mode: "Withdraw material", target: Some(material.material_id), viewed_version: material.version, reload_generation, materials: vec![], claims: vec![], oncommitted }
            }
            if material.can_report_access_lost {
                WorkbenchForm { topic_id, mode: "Report original location unavailable", target: Some(material.material_id), viewed_version: material.version, reload_generation, materials: vec![], claims: vec![], oncommitted }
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
enum OriginalKind {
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
fn related_anchors(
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
    match error {
        ServerFnError::ServerError { message, .. }
            if message != "Topic workbench unavailable" =>
        {
            let conflict = message == "Context changed since you loaded it; reload to compare";
            let text = if message == "not found" {
                "Topic unavailable".into()
            } else {
                format!("Not committed: {message}. Your inputs are retained.")
            };
            (text, conflict)
        }
        _ => (
            "Outcome unknown: the workbench could not confirm the result. Your inputs are retained; submit again to confirm (the same request is reused).".into(),
            false,
        ),
    }
}

/// A review starts from the target claim's citations moved to each visible
/// material's current version. An excluded material is not carried forward
/// (the server refuses to cite it); one the
/// reviewer cannot see keeps its version.
fn initial_evidence(
    mode: &str,
    target: Option<Uuid>,
    claims: &[ClaimWire],
    materials: &[MaterialWire],
) -> Vec<MaterialCitationWire> {
    if mode == "Review claim" {
        claims
            .iter()
            .find(|claim| Some(claim.claim_id) == target)
            .map(|claim| {
                claim
                    .evidence
                    .iter()
                    .filter_map(|citation| {
                        match materials
                            .iter()
                            .find(|m| m.material_id == citation.material_id)
                        {
                            Some(material) if !citable(material) => None,
                            Some(material) => Some(MaterialCitationWire {
                                material_id: citation.material_id,
                                version: material.version,
                            }),
                            None => Some(citation.clone()),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// The field-error key of the cited client statements.
const CLIENT_STATEMENTS: &str = "Client statements";
const CITATIONS_LEGEND: &str = "Client statements this claim interprets (optional)";
const CITATIONS_HELP: &str = "Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay (S-11) do not change.";
const REVIEW_CITATIONS_HELP: &str = "Current citations start selected. Unchecking removes a citation; the client statement itself does not change.";
/// The server's limit and wording.
const MAX_CITED_STATEMENTS: usize = 8;
const TOO_MANY_STATEMENTS: &str = "Cite at most 8 client statements.";

/// The client statements a claim cites, by number. A review starts from the
/// target claim's current citations, each at the statement's current
/// wording version, so keeping a citation of a since-corrected statement
/// re-cites its current wording; a new claim starts from none.
fn initial_citations(
    mode: &str,
    target: Option<Uuid>,
    claims: &[ClaimWire],
    statements: &[ClientStatementCandidateWire],
) -> BTreeMap<u64, u64> {
    current_client_citations(mode, target, claims)
        .iter()
        .map(|citation| {
            let version = statements
                .iter()
                .find(|candidate| candidate.statement == citation.statement)
                .map_or(citation.version, |candidate| candidate.version);
            (citation.statement, version)
        })
        .collect()
}

fn current_client_citations<'a>(
    mode: &str,
    target: Option<Uuid>,
    claims: &'a [ClaimWire],
) -> &'a [ClientStatementCitationWire] {
    if mode != "Review claim" {
        return &[];
    }
    claims
        .iter()
        .find(|claim| Some(claim.claim_id) == target)
        .map_or(&[], |claim| claim.interprets.as_slice())
}

/// The chosen statements in ascending number, so the same choice is the
/// same action whatever order it was made in; more than the server takes is
/// refused before any request.
fn cited(selected: &BTreeMap<u64, u64>) -> Result<Vec<ClientStatementCitationWire>, &'static str> {
    if selected.len() > MAX_CITED_STATEMENTS {
        return Err(TOO_MANY_STATEMENTS);
    }
    Ok(selected
        .iter()
        .map(|(&statement, &version)| ClientStatementCitationWire { statement, version })
        .collect())
}

/// A review replaces the claim's citations only when the choice differs
/// from them, a different wording version of the same statement included;
/// an unchanged choice sends nothing and keeps them.
fn review_citations(
    chosen: Vec<ClientStatementCitationWire>,
    current: &[ClientStatementCitationWire],
) -> Option<Vec<ClientStatementCitationWire>> {
    let unchanged =
        chosen.len() == current.len() && current.iter().all(|citation| chosen.contains(citation));
    (!unchanged).then_some(chosen)
}

/// What a client statement is: an answer to a numbered question or an
/// opinion the client gave on their own.
fn statement_kind_text(kind: ClientStatementKindWire, question: Option<u64>) -> String {
    match (kind, question) {
        (ClientStatementKindWire::Answer, Some(question)) => {
            format!("client answer to question {question}")
        }
        (ClientStatementKindWire::Answer, None) => "client answer".into(),
        (ClientStatementKindWire::Opinion, _) => "client opinion".into(),
    }
}

/// The accessible name of a citable statement: its number, its kind, when
/// the client said it and who recorded it, its wording version once
/// corrected and the statement that superseded it; never its words.
fn statement_choice(statement: &ClientStatementCandidateWire) -> String {
    let stamp = utc(statement.source_time_micros);
    let date = stamp
        .split_once(' ')
        .map_or(stamp.as_str(), |(date, _)| date);
    let mut name = format!(
        "Client statement {} — {} · said on {} · recorded by {}",
        statement.statement,
        statement_kind_text(statement.kind, statement.question),
        date,
        statement.recorder
    );
    if statement.version > 1 {
        name.push_str(&format!(" · wording v{}", statement.version));
    }
    if let Some(later) = statement.superseded_by {
        name.push_str(&format!(" · superseded by statement {later}"));
    }
    name
}

/// Each cited client statement that was corrected after it was cited, or
/// superseded without the claim citing the latest statement of its chain,
/// with the link text that says which; a corrected one says so first.
fn client_statement_changes(data: &TopicWorkbenchWire, claim: &ClaimWire) -> Vec<(u64, String)> {
    claim
        .interprets
        .iter()
        .filter_map(|citation| {
            let candidate = data
                .client_statements
                .iter()
                .find(|candidate| candidate.statement == citation.statement)?;
            let s = citation.statement;
            if candidate.version != citation.version {
                return Some((
                    s,
                    format!(
                        "Client statement {s} (now wording v{}; cited v{})",
                        candidate.version, citation.version
                    ),
                ));
            }
            candidate.superseded_by?;
            let head = data.client_statement_head(s);
            (!claim.interprets.iter().any(|cited| cited.statement == head)).then(|| {
                (
                    s,
                    format!("Client statement {s} (superseded by statement {head})"),
                )
            })
        })
        .collect()
}

/// The review line of a claim whose cited client statement was corrected or
/// superseded, then a link to each such statement on S-11.
fn client_statement_review(data: &TopicWorkbenchWire, claim: &ClaimWire) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    rsx! {
        p { id: "{id}-client-statement-changed", "Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed." }
        ul { id: "{id}-client-statement-changes",
            for (statement, text) in client_statement_changes(data, claim) {
                li { key: "{statement}",
                    a { class: "underline", href: "{crate::client_relay::client_statement_href(data.topic_id, statement)}", "{text}" }
                }
            }
        }
    }
}

const MEANING_CORRECTED: &str = "A concept meaning this claim is linked to was corrected.";

/// The review line of a claim linked to an earlier version of a concept
/// meaning that was corrected since, each such meaning by its public numbers,
/// then a link to the first such meaning on S-06.
fn meaning_correction_review(topic_id: Uuid, claim: &ClaimWire) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    let open = match claim.meaning_corrections.first() {
        Some(first) => crate::concept::meaning_href(topic_id, first.meaning),
        None => crate::concept::concepts_href(topic_id),
    };
    rsx! {
        p { id: "{id}-meaning-corrected", "{MEANING_CORRECTED}" }
        ul { id: "{id}-meaning-corrections",
            for correction in claim.meaning_corrections.iter() {
                li { key: "{correction.concept}-{correction.meaning}",
                    "Concept {correction.concept}, meaning {correction.meaning}: linked v{correction.linked_version} (now v{correction.current_version})"
                }
            }
        }
        a { id: "{id}-meaning-corrected-open", class: "block underline", href: "{open}", "{crate::concept::OPEN_CONCEPT}" }
    }
}

/// A cited statement's link text, named by its number and kind as read.
fn cited_statement_text(statement: u64, statements: &[ClientStatementCandidateWire]) -> String {
    match statements
        .iter()
        .find(|candidate| candidate.statement == statement)
    {
        Some(candidate) => format!(
            "Client statement {statement} ({})",
            statement_kind_text(candidate.kind, candidate.question)
        ),
        None => format!("Client statement {statement}"),
    }
}

/// A claim that cites client statements is the team's interpretation of
/// them: the fixed label, then a link to each cited statement on S-11.
fn claim_interpretation(
    topic_id: Uuid,
    claim: &ClaimWire,
    statements: &[ClientStatementCandidateWire],
) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    rsx! {
        p { id: "{id}-interpretation", "data-record-kind": "team_interpretation", "{crate::client_relay::TEAM_INTERPRETATION} of:" }
        ul { id: "{id}-interprets",
            for citation in claim.interprets.iter() {
                li { key: "{citation.statement}",
                    a { class: "underline", href: "{crate::client_relay::client_statement_href(topic_id, citation.statement)}", "{cited_statement_text(citation.statement, statements)}" }
                }
            }
        }
    }
}

/// The optional citations of a recorded or reviewed claim: every client
/// statement of the topic by number, checked when chosen.
#[component]
fn StatementCitations(
    scope: String,
    review: bool,
    statements: Vec<ClientStatementCandidateWire>,
    selected: Signal<BTreeMap<u64, u64>>,
    errors: Signal<Fields>,
) -> Element {
    let error = errors.read().contains_key(CLIENT_STATEMENTS);
    let described_by = error.then(|| field_error_id(&scope, CLIENT_STATEMENTS));
    rsx! {
        fieldset { class: "mt-3", "aria-describedby": described_by, legend { "{CITATIONS_LEGEND}" }
            p { "{CITATIONS_HELP}" }
            if review {
                p { "{REVIEW_CITATIONS_HELP}" }
            }
            for statement in statements.iter() {
                label { key: "{statement.statement}", class: "block",
                    input { r#type: "checkbox", checked: selected.read().contains_key(&statement.statement), onchange: {
                        let (number, version) = (statement.statement, statement.version);
                        move |event: Event<FormData>| {
                            errors.write().remove(CLIENT_STATEMENTS);
                            if event.checked() {
                                selected.write().insert(number, version);
                            } else {
                                selected.write().remove(&number);
                            }
                        }
                    } }
                    "{statement_choice(statement)}"
                }
            }
        }
        FieldError { name: CLIENT_STATEMENTS, errors, scope }
    }
}

const SERVER_FIELD_ERRORS: &[(&str, &str)] = &[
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
            "Revise purpose" => matches!(field, "Purpose" | "Change reason"),
            "Propose invariant" => matches!(field, "Statement" | "Source" | "Applicability"),
            "Revise invariant" => matches!(
                field,
                "Statement" | "Source" | "Applicability" | "Change reason"
            ),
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
            "Record claim" => matches!(
                field,
                "Claim body"
                    | "Contribution form"
                    | "Verification state"
                    | "Confirmation condition"
                    | "Review result"
                    | "Readable evidence"
                    | CLIENT_STATEMENTS
            ),
            "Review claim" => matches!(
                field,
                "Verification state"
                    | "Confirmation condition"
                    | "Review result"
                    | "Readable evidence"
                    | CLIENT_STATEMENTS
            ),
            "Raise objection" => matches!(field, "Reason" | "Target cited evidence"),
            "Maintain objection" => field == "Known reason",
            "Resolve objection" => matches!(
                field,
                "Resolution"
                    | "Known reason"
                    | "Verification state"
                    | "Confirmation condition"
                    | "Review result"
                    | "Readable evidence"
            ),
            "Relate claims" => field == "Relation kind",
            _ => false,
        }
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
        "Withdraw material" | "Report original location unavailable" | "Raise objection"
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
    if mode == "Relate claims" {
        for field in ["From claim", "To claim"] {
            if Uuid::parse_str(&value(fields, field)).is_err() {
                errors.insert(field.into(), "Choose a claim.".into());
            }
        }
    }
    errors
}

#[component]
fn WorkbenchForm(
    topic_id: Uuid,
    mode: &'static str,
    materials: Vec<MaterialWire>,
    claims: Vec<ClaimWire>,
    oncommitted: EventHandler<()>,
    target: Option<Uuid>,
    viewed_version: u64,
    reload_generation: u64,
    #[props(default)] initial_fields: Fields,
    /// A new version of an uploaded original takes only that channel's file.
    #[props(default)]
    original: Option<OriginalKind>,
    /// The client statements of the topic a recorded or reviewed claim can
    /// cite, by ascending number.
    #[props(default)]
    statements: Vec<ClientStatementCandidateWire>,
) -> Element {
    let mut fields = use_signal(|| initial_fields.clone());
    let mut registration_generation = use_signal(|| 0_u64);
    let mut field_errors = use_signal(Fields::new);
    let mut evidence = use_signal(|| initial_evidence(mode, target, &claims, &materials));
    let mut citations = use_signal(|| initial_citations(mode, target, &claims, &statements));
    // Keep the citation baseline with the draft version, not the latest live
    // props: an unknown replacement/clear must reconstruct the same action.
    let mut citation_baseline =
        use_signal(|| current_client_citations(mode, target, &claims).to_vec());
    let mut retry = use_signal(|| None::<WorkbenchCommandWire>);
    let mut draft_version = use_signal(|| None::<u64>);
    let current_claim_version = claims
        .iter()
        .find(|c| c.objections.iter().any(|o| Some(o.objection_id) == target))
        .map(|c| c.version);
    let mut draft_claim_version = use_signal(|| None::<u64>);
    let mut dirty = use_signal(|| false);
    let mut conflicted = use_signal(|| false);
    let mut applied_reload = use_signal(|| reload_generation);
    let mut message = use_signal(|| None::<String>);
    use_effect(use_reactive!(
        |viewed_version, initial_fields, claims, materials, statements, reload_generation| {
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
                if mode != "Register new version" {
                    dirty.set(false);
                }
                conflicted.set(false);
                message.set(None);
                field_errors.write().clear();
            }
            if !dirty() {
                fields.write().extend(initial_fields);
                if mode == "Review claim" || mode == "Record claim" {
                    evidence.set(initial_evidence(mode, target, &claims, &materials));
                    citations.set(initial_citations(mode, target, &claims, &statements));
                    let current = current_client_citations(mode, target, &claims);
                    if citation_baseline.peek().as_slice() != current {
                        citation_baseline.set(current.to_vec());
                    }
                }
            }
        }
    ));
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
    let state_options = [
        "Verified fact",
        "Conditional assumption",
        "If premise",
        "Uncertainty",
    ]
    .map(|s| (s.into(), s.into()))
    .to_vec();
    let feedback_id = format!(
        "workbench-{}-{}",
        mode.replace(' ', "-"),
        target.unwrap_or(topic_id)
    );
    let file_error = field_errors.read().get(file_label).cloned();
    let input_error = field_errors.read().get(MATERIAL_INPUT).cloned();
    let date_error = field_errors.read().get(AUTHORED_ON).cloned();
    let evidence_error = field_errors.read().get("Readable evidence").cloned();
    // Citations are offered when the topic has client statements, or when the
    // reviewed claim already cites some; never to resolve an objection.
    let offers_citations = matches!(mode, "Record claim" | "Review claim")
        && (!statements.is_empty()
            || claims
                .iter()
                .any(|claim| Some(claim.claim_id) == target && !claim.interprets.is_empty()));
    rsx! {
        details { class: "mt-5 rounded border border-rule p-4",
            summary { "{mode}" }
            if mode == "Register new version" { button { r#type: "button", onclick: move |_| oncommitted.call(()), "Reload material" } }
            form { "aria-label": "{mode}", "aria-describedby": "{feedback_id}",
                oninput: move |_| { dirty.set(true); if draft_version().is_none() { draft_version.set(Some(viewed_version)); draft_claim_version.set(current_claim_version); } },
                onchange: move |_| { dirty.set(true); if draft_version().is_none() { draft_version.set(Some(viewed_version)); draft_claim_version.set(current_claim_version); } },
                onsubmit: move |event| {
                event.prevent_default();
                if online_mode || pending() || file_pending() || (mode == "Register new version" && conflicted()) { return; }
                field_errors.set(workbench_field_errors(mode, input, &fields.read(), file_valid()));
                if (mode == "Register material" || mode == "Register new version") && !offline_mode && !file_valid() { message.set(Some(file_required(mode, original).into())); return; }
                if offline_mode { if let Some((_, missing)) = offline_missing(offline_kind, &fields.read()).first() { message.set(Some(format!("{missing}."))); return; } }
                if mode == "Register new version" && value(&fields.read(), "Reason for new version").trim().is_empty() { message.set(Some("Reason for new version is required.".into())); return; }
                if matches!(mode, "Withdraw material" | "Report original location unavailable") && value(&fields.read(), "Reason").trim().is_empty() { message.set(Some("A reason is required.".into())); return; }
                if mode == "Raise objection" && value(&fields.read(), "Reason").trim().is_empty() { message.set(Some("A reason is required.".into())); return; }
                if interpreted && [INTERPRETATION, POSITION].iter().any(|field| value(&fields.read(), field).trim().is_empty()) { message.set(Some(format!("{INTERPRETATION_REQUIRED}."))); return; }
                // Checked statements in ascending number; more than the server takes sends nothing.
                let interprets = if matches!(mode, "Record claim" | "Review claim") {
                    match cited(&citations.read()) {
                        Ok(interprets) => interprets,
                        Err(text) => { field_errors.write().insert(CLIENT_STATEMENTS.into(), text.into()); message.set(Some(text.into())); return; }
                    }
                } else {
                    Vec::new()
                };
                let version = *draft_version.write().get_or_insert(viewed_version);
                let f = fields();
                let get = |name| value(&f, name);
                let action = match mode {
                    "Revise purpose" => WorkbenchActionWire::RevisePurpose { purpose_version: version, purpose: get("Purpose"), reason: get("Change reason") },
                    "Propose invariant" => WorkbenchActionWire::ProposeInvariant { statement: get("Statement"), source: get("Source"), applicability: get("Applicability") },
                    "Revise invariant" => { let Some(invariant_id) = target else { return; }; WorkbenchActionWire::ReviseInvariant { invariant_id, version, statement: get("Statement"), source: get("Source"), applicability: get("Applicability"), reason: get("Change reason") } },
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
                    "Record claim" => WorkbenchActionWire::RecordClaim { body: get("Claim body"), form: get("Contribution form"), state: get("Verification state"), evidence: evidence(), condition: optional(&f, "Confirmation condition"), scope: optional(&f, "Valid scope"), review_result: optional(&f, "Review result"), interprets },
                    "Review claim" => {
                        let Some(claim_id) = target else { return; };
                        // Unchanged citations are not sent, so the review keeps them.
                        WorkbenchActionWire::ReviewClaim { claim_id, version, state: get("Verification state"), evidence: evidence(), condition: optional(&f, "Confirmation condition"), result: get("Review result"), interprets: review_citations(interprets, &citation_baseline.read()) }
                    },
                    "Raise objection" => {
                        let Some(claim_id) = target else { return; };
                        let cited_evidence = claims.iter().find(|c| c.claim_id == claim_id).and_then(|c| c.evidence.iter().find(|e| format!("{}:{}", e.material_id, e.version) == get("Target cited evidence"))).cloned();
                        WorkbenchActionWire::RaiseObjection { claim_id, version, cited_evidence, reason: get("Reason") }
                    },
                    "Maintain objection" => { let Some(objection_id) = target else { return; }; WorkbenchActionWire::MaintainObjection { objection_id, version, known_reason: optional(&f, "Known reason") } },
                    "Resolve objection" => {
                        let Some(objection_id) = target else { return; };
                        let Some(claim) = claims.iter().find(|c| c.objections.iter().any(|o| o.objection_id == objection_id)) else { return; };
                        let claim_version = draft_claim_version().unwrap_or(claim.version);
                        WorkbenchActionWire::ResolveObjection { objection_id, version, claim_version, status: get("Resolution"), known_reason: optional(&f, "Known reason"), state: get("Verification state"), evidence: evidence(), condition: optional(&f, "Confirmation condition"), result: get("Review result") }
                    },
                    "Relate claims" => {
                        let (Ok(claim_id), Ok(related_claim_id)) = (Uuid::parse_str(&get("From claim")), Uuid::parse_str(&get("To claim"))) else { message.set(Some("Choose both claims.".into())); return; };
                        WorkbenchActionWire::RelateClaim { claim_id, related_claim_id, kind: get("Relation kind") }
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
                            dirty.set(false);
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
                    if mode == "Raise objection" {
                        p { "Audience: Topic members. Your objection and reason are visible to all topic members, even when the target evidence is private." }
                        if let Some(claim) = claims.iter().find(|c| Some(c.claim_id) == target) {
                            p { "Target claim: {claim.body} · version {viewed_version}" }
                            Choice { name: "Target cited evidence", fields, errors: field_errors, scope: feedback_id.clone(), options: std::iter::once(("claim-only".into(), "Claim only (no citation target)".into())).chain(claim.evidence.iter().filter_map(|e| materials.iter().find(|m| m.material_id == e.material_id).map(|m| (format!("{}:{}", e.material_id, e.version), format!("{} v{}", m.title, e.version))))).collect() }
                        }
                        TextField { name: "Reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    }
                    if mode == "Maintain objection" || mode == "Resolve objection" {
                        p { "Audience: Topic members. Records an explicit action, not team consensus." }
                        p { "Known reason is optional; unknown motives are never inferred." }
                        TextField { name: "Known reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                    }
                    if mode == "Resolve objection" {
                        Choice { name: "Resolution", fields, errors: field_errors, scope: feedback_id.clone(), options: ["Accepted", "Unresolved", "Rejected"].map(|s| (s.into(), s.into())).to_vec() }
                        p { "Acceptance requires evidence that every topic member can see and a review result. It corrects the claim's review state, not its text." }
                    }
                    if mode == "Revise purpose" { TextField { name: "Purpose", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true } }
                    if mode == "Propose invariant" || mode == "Revise invariant" {
                        TextField { name: "Statement", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                        TextField { name: "Source", fields, errors: field_errors, scope: feedback_id.clone() }
                        TextField { name: "Applicability", fields, errors: field_errors, scope: feedback_id.clone() }
                    }
                    if mode == "Revise purpose" || mode == "Revise invariant" { TextField { name: "Change reason", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true } }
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
                    if mode == "Record claim" || mode == "Review claim" || (mode == "Resolve objection" && value(&fields.read(), "Resolution") == "Accepted") {
                        if mode == "Record claim" {
                            TextField { name: "Claim body", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                            Choice { name: "Contribution form", fields, errors: field_errors, scope: feedback_id.clone(), options: ["Claim", "Opinion", "Insight"].map(|s| (s.into(), s.into())).to_vec() }
                            TextField { name: "Valid scope", fields, errors: field_errors, scope: feedback_id.clone() }
                        }
                        TextField { name: "Confirmation condition", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                        Choice { name: "Verification state", fields, errors: field_errors, scope: feedback_id.clone(), options: state_options }
                        TextField { name: "Review result", fields, errors: field_errors, scope: feedback_id.clone(), multiline: true }
                        fieldset { class: "mt-3", "aria-describedby": evidence_error.as_ref().map(|_| field_error_id(&feedback_id, "Readable evidence")), legend { "Readable evidence" }
                            if mode == "Review claim" {
                                p { "Current readable citations start selected. Unchecking removes those citations; unconfirmed, withdrawn or unavailable material is not carried forward; existing citations you cannot access are retained by the server." }
                            }
                            // The server's exclusion judgment also drives the AI picker.
                            if !materials.iter().any(citable) { p { "None yet" } }
                            for material in materials.iter().filter(|material| citable(material)) {
                                {
                                    let selected_version = evidence.read().iter()
                                        .find(|citation| citation.material_id == material.material_id)
                                        .map(|citation| citation.version);
                                    rsx! { label { class: "block",
                                        input { r#type: "checkbox", checked: selected_version.is_some(), onchange: {
                                            let material_id = material.material_id; let version = material.version;
                                            move |event: Event<FormData>| {
                                                field_errors.write().remove("Readable evidence");
                                                evidence.write().retain(|e| e.material_id != material_id);
                                                if event.checked() { evidence.write().push(MaterialCitationWire { material_id, version }); }
                                            }
                                        } }
                                        if let Some(version) = selected_version.filter(|version| *version != material.version) {
                                            "{material.title} v{version} (now v{material.version})"
                                        } else {
                                            "{material.title} v{material.version}"
                                        }
                                    } }
                                }
                            }
                        }
                        FieldError { name: "Readable evidence", errors: field_errors, scope: feedback_id.clone() }
                        if offers_citations {
                            StatementCitations { scope: feedback_id.clone(), review: mode == "Review claim", statements: statements.clone(), selected: citations, errors: field_errors }
                        }
                    }
                    if mode == "Relate claims" {
                        Choice { name: "From claim", fields, errors: field_errors, scope: feedback_id.clone(), options: claims.iter().map(|c| (c.claim_id.to_string(), c.body.clone())).collect() }
                        Choice { name: "Relation kind", fields, errors: field_errors, scope: feedback_id.clone(), options: ["Depends on", "Disputes"].map(|s| (s.into(), s.into())).to_vec() }
                        Choice { name: "To claim", fields, errors: field_errors, scope: feedback_id.clone(), options: claims.iter().map(|c| (c.claim_id.to_string(), c.body.clone())).collect() }
                        p { "Direction: From claim depends on or disputes To claim. All disputes remain unresolved." }
                    }
                    if !online_mode { button { r#type: "submit", disabled: pending() || file_pending(), class: "mt-3 rounded bg-accent-primary px-4 py-3 text-on-accent", if pending() { "Committing…" } else { "{mode}" } } }
                }
                p { id: "{feedback_id}", role: if message().as_deref() == Some("Committed.") { "status" } else { "alert" },
                    if let Some(text) = message() { "{text}" }
                }
            }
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
            "Revise purpose",
            "Propose invariant",
            "Revise invariant",
            "Register material",
            "Register new version",
            "Withdraw material",
            "Report original location unavailable",
            "Record claim",
            "Review claim",
            "Raise objection",
            "Maintain objection",
            "Resolve objection",
            "Relate claims",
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
            let mut rendered = false;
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
        assert_eq!(
            server_field_errors(
                "Revise purpose",
                File(None),
                &ServerFnError::new("Purpose is required")
            ),
            Fields::from([("Purpose".into(), "Purpose is required".into())])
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
        let unconfirmed = "Material with unconfirmed extraction cannot be cited as evidence";
        assert_eq!(
            server_field_errors("Record claim", File(None), &ServerFnError::new(unconfirmed)),
            Fields::from([("Readable evidence".into(), unconfirmed.into())])
        );
        for message in [
            "Purpose is required.",
            "not found",
            "Topic workbench unavailable",
            "Context changed since you loaded it; reload to compare",
            "Unmapped validation",
        ] {
            assert!(server_field_errors(
                "Revise purpose",
                File(None),
                &ServerFnError::new(message)
            )
            .is_empty());
        }
        assert!(server_field_errors(
            "Revise purpose",
            File(None),
            &ServerFnError::StreamError("Purpose is required".into())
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
    fn client_errors_cover_file_reason_date_and_each_claim_choice() {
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
        let mut fields = Fields::new();
        assert_eq!(
            workbench_field_errors("Relate claims", File(None), &fields, true),
            Fields::from([
                ("From claim".into(), "Choose a claim.".into()),
                ("To claim".into(), "Choose a claim.".into()),
            ])
        );
        fields.insert("From claim".into(), Uuid::from_u128(1).to_string());
        assert_eq!(
            workbench_field_errors("Relate claims", File(None), &fields, true).len(),
            1
        );
        fields.insert("To claim".into(), Uuid::from_u128(2).to_string());
        assert!(workbench_field_errors("Relate claims", File(None), &fields, true).is_empty());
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
    fn two_review_forms_have_distinct_error_ids() {
        let one = format!("workbench-Review-claim-{}", Uuid::from_u128(1));
        let two = format!("workbench-Review-claim-{}", Uuid::from_u128(2));
        let render = |scope: String| {
            let mut vdom =
                VirtualDom::new_with_props(ReviewErrorHarness, ReviewErrorHarnessProps { scope });
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let html = format!("{}{}", render(one.clone()), render(two.clone()));
        for scope in [one, two] {
            assert_eq!(
                html.matches(&format!(
                    "id=\"{}\"",
                    field_error_id(&scope, "Review result")
                ))
                .count(),
                1
            );
        }
    }

    #[component]
    fn ReviewErrorHarness(scope: String) -> Element {
        let fields = use_signal(Fields::new);
        let errors = use_signal(|| {
            Fields::from([("Review result".into(), "A review result is required".into())])
        });
        rsx! { TextField { name: "Review result", fields, errors, scope, multiline: true } }
    }

    #[test]
    fn submission_failures_distinguish_rejection_from_unknown_outcomes() {
        assert_eq!(
            submission_failure(ServerFnError::new("not found")),
            ("Topic unavailable".into(), false)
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
    fn review_evidence_starts_with_the_target_claims_visible_citations() {
        let claim_id = Uuid::now_v7();
        let citation = MaterialCitationWire {
            material_id: Uuid::now_v7(),
            version: 3,
        };
        let claim = ClaimWire {
            claim_id,
            version: 2,
            body: "A scoped claim".into(),
            form: "Claim".into(),
            state: "Conditional assumption".into(),
            contributor: "Reviewer".into(),
            evidence: vec![citation.clone()],
            inaccessible_evidence_count: 1,
            evidence_unavailable_count: 0,
            private_material_revisions: Vec::new(),
            objections: Vec::new(),
            interprets: Vec::new(),
            meaning_corrections: Vec::new(),
            condition: None,
            scope: None,
            review_history: Vec::new(),
        };
        let claims = [claim];
        assert_eq!(
            initial_evidence("Review claim", Some(claim_id), &claims, &[]),
            vec![citation]
        );
        assert!(initial_evidence("Record claim", Some(claim_id), &claims, &[]).is_empty());
        assert!(initial_evidence("Review claim", None, &claims, &[]).is_empty());
        let missing_claim_id = Uuid::now_v7();
        assert!(initial_evidence("Review claim", Some(missing_claim_id), &claims, &[]).is_empty());
    }

    #[test]
    fn review_evidence_drops_citations_whose_current_version_is_unconfirmed() {
        let material = |id: u128, version: u64, extraction: Option<&str>| MaterialWire {
            material_id: Uuid::from_u128(id),
            title: "Brief".into(),
            contributor: "Owner".into(),
            version,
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
        let cite = |id: u128, version: u64| MaterialCitationWire {
            material_id: Uuid::from_u128(id),
            version,
        };
        let claim_id = Uuid::now_v7();
        let claims = [ClaimWire {
            claim_id,
            version: 1,
            body: "Cites three originals".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            contributor: "Reviewer".into(),
            evidence: vec![cite(1, 1), cite(2, 1), cite(3, 1)],
            inaccessible_evidence_count: 0,
            evidence_unavailable_count: 0,
            private_material_revisions: Vec::new(),
            objections: Vec::new(),
            interprets: Vec::new(),
            meaning_corrections: Vec::new(),
            condition: None,
            scope: None,
            review_history: Vec::new(),
        }];
        // 1: extracted, now v2 → carried to v2; 2: current version unconfirmed
        // → dropped; 3: not visible to the reviewer → kept unchanged.
        let materials = [
            material(1, 2, Some(EXTRACTED)),
            material(2, 2, Some(UNCONFIRMED_EXTRACTION)),
        ];
        assert_eq!(
            initial_evidence("Review claim", Some(claim_id), &claims, &materials),
            vec![cite(1, 2), cite(3, 1)]
        );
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
        assert_eq!(inaccessible_evidence(2), "2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal");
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
        let selected_objection = use_signal(|| None);
        rsx! { Objections { topic_id: Uuid::from_u128(3), claim: claim.clone(), materials: vec![], claims: vec![claim], reload_generation: 0, oncommitted: |_| {}, selected_objection } }
    }

    #[test]
    fn objections_render_explicit_facts_privacy_limit_and_correction_history() {
        let mut vdom = VirtualDom::new(Harness);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(html.contains("aria-label=\"Objections\""));
        assert!(!html.contains("member maintained"));
        assert!(html.contains("owner maintained their position"));
        assert_eq!(html.matches("No reason recorded").count(), 2);
        assert!(html.contains("a limit of independent review, not a rebuttal"));
        assert!(html.contains("Corrected after objection: Uncertainty → Verified fact; result Confirmed against public evidence"));
        assert!(
            html.contains("href=\"#claim-history-content-00000000-0000-0000-0000-000000000001\"")
        );
        assert!(html.contains("Audience: Topic members"));
        assert!(html.contains("Target claim: A disputed assertion"));
        assert!(!html.contains("Target evidence:"));
        assert!(!html.contains("aria-label=\"Resolve objection\""));
        assert!(!html.contains("Directed relations"));
    }

    #[component]
    fn ResolutionHarness() -> Element {
        let claim = claim();
        rsx! {
            WorkbenchForm { topic_id: Uuid::from_u128(3), mode: "Resolve objection", target: Some(Uuid::from_u128(2)), viewed_version: 3, reload_generation: 0, initial_fields: Fields::from([("Resolution".into(), "Accepted".into())]), materials: vec![], claims: vec![claim], oncommitted: |_| {} }
        }
    }

    #[test]
    fn accepting_form_reuses_review_fields_and_explains_public_basis() {
        let mut vdom = VirtualDom::new(ResolutionHarness);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        for label in [
            "Resolution",
            "Known reason",
            "Verification state",
            "Confirmation condition",
            "Review result",
            "Readable evidence",
        ] {
            assert!(html.contains(label));
        }
        assert!(html.contains("every topic member can see"));
        assert!(html.contains("not team consensus"));
        assert!(!html.contains("Claim body"));
    }

    #[test]
    fn raise_requires_a_reason_but_maintaining_never_invents_one() {
        let input = MaterialInput::File(None);
        assert_eq!(
            workbench_field_errors("Raise objection", input, &Fields::new(), false),
            Fields::from([("Reason".into(), "A reason is required.".into())])
        );
        assert!(
            workbench_field_errors("Maintain objection", input, &Fields::new(), false).is_empty()
        );
        assert_eq!(
            server_field_errors(
                "Resolve objection",
                input,
                &ServerFnError::new(
                    "Use evidence that every topic member can see to accept an objection"
                )
            ),
            Fields::from([(
                "Readable evidence".into(),
                "Use evidence that every topic member can see to accept an objection".into()
            )])
        );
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
        let link = "<a class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact\">Review the impact (S-09)</a>";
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

    const ANSWER_CHOICE: &str =
        "Client statement 1 — client answer to question 1 · said on 1970-01-02 · recorded by consultant";
    const OPINION_CHOICE: &str =
        "Client statement 2 — client opinion · said on 1970-01-02 · recorded by consultant";

    /// The server-side rendering of an apostrophe.
    fn esc(text: &str) -> String {
        text.replace('\'', "&#39;")
    }

    #[component]
    fn FormHarness(
        mode: &'static str,
        target: Option<Uuid>,
        claims: Vec<ClaimWire>,
        statements: Vec<ClientStatementCandidateWire>,
        initial_fields: Fields,
    ) -> Element {
        rsx! {
            WorkbenchForm { topic_id: Uuid::from_u128(TOPIC), mode, target, viewed_version: 2, reload_generation: 0, initial_fields, materials: vec![], claims, statements, oncommitted: |_| {} }
        }
    }

    fn render_form(
        mode: &'static str,
        target: Option<Uuid>,
        claims: Vec<ClaimWire>,
        statements: Vec<ClientStatementCandidateWire>,
    ) -> String {
        let initial_fields = if mode == "Resolve objection" {
            Fields::from([("Resolution".into(), "Accepted".into())])
        } else {
            Fields::new()
        };
        let mut vdom = VirtualDom::new_with_props(
            FormHarness,
            FormHarnessProps {
                mode,
                target,
                claims,
                statements,
                initial_fields,
            },
        );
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

    /// Whether the checkbox named `name` renders checked.
    fn checked(html: &str, name: &str) -> bool {
        let end = html.find(name).unwrap_or_else(|| panic!("{name}: {html}"));
        let start = html[..end].rfind("<label").expect("a label");
        html[start..end].contains("checked=true")
    }

    #[test]
    fn no_client_statement_means_no_citation_fieldset() {
        for mode in ["Record claim", "Review claim"] {
            let target = (mode == "Review claim").then(|| Uuid::from_u128(1));
            let html = render_form(mode, target, vec![claim(vec![])], vec![]);
            assert!(
                html.contains("<legend>Readable evidence</legend>"),
                "{html}"
            );
            for absent in [CITATIONS_LEGEND, "Client statement", "client-statements"] {
                assert!(!html.contains(absent), "{mode}: {absent}: {html}");
            }
        }
    }

    #[test]
    fn record_claim_offers_every_client_statement_by_number_after_readable_evidence() {
        let html = render_form(
            "Record claim",
            None,
            vec![],
            vec![candidate(1, Some(1)), candidate(2, None)],
        );
        assert_in_order(
            &html,
            &[
                "<legend>Readable evidence</legend>",
                "</fieldset>",
                &format!("<fieldset class=\"mt-3\"><legend>{CITATIONS_LEGEND}</legend>"),
                &format!("<p>{}</p>", esc(CITATIONS_HELP)),
                "<label class=\"block\"><input type=\"checkbox\"",
                &format!("{ANSWER_CHOICE}</label>"),
                "<label class=\"block\"><input type=\"checkbox\"",
                &format!("{OPINION_CHOICE}</label></fieldset>"),
                "<button type=\"submit\"",
            ],
        );
        assert!(!checked(&html, ANSWER_CHOICE));
        assert!(!checked(&html, OPINION_CHOICE));
        assert!(!html.contains(REVIEW_CITATIONS_HELP), "{html}");
        assert_eq!(
            CITATIONS_HELP,
            "Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay (S-11) do not change."
        );
        assert_eq!(
            CITATIONS_LEGEND,
            "Client statements this claim interprets (optional)"
        );
    }

    #[test]
    fn review_claim_starts_from_the_current_citations() {
        let html = render_form(
            "Review claim",
            Some(Uuid::from_u128(1)),
            vec![claim(vec![cite(2)])],
            vec![candidate(1, Some(1)), candidate(2, None)],
        );
        assert_in_order(
            &html,
            &[
                &format!("<legend>{CITATIONS_LEGEND}</legend>"),
                &format!("<p>{}</p>", esc(CITATIONS_HELP)),
                &format!("<p>{REVIEW_CITATIONS_HELP}</p>"),
                ANSWER_CHOICE,
                OPINION_CHOICE,
            ],
        );
        assert!(!checked(&html, ANSWER_CHOICE));
        assert!(checked(&html, OPINION_CHOICE));
        assert_eq!(
            REVIEW_CITATIONS_HELP,
            "Current citations start selected. Unchecking removes a citation; the client statement itself does not change."
        );
        // A claim that already cites statements is offered its citations
        // even when no statement is listed.
        let html = render_form(
            "Review claim",
            Some(Uuid::from_u128(1)),
            vec![claim(vec![cite(2)])],
            vec![],
        );
        assert!(html.contains(CITATIONS_LEGEND), "{html}");
        assert!(html.contains(REVIEW_CITATIONS_HELP), "{html}");
    }

    #[test]
    fn resolving_an_objection_never_offers_citations() {
        let mut disputed = claim(vec![cite(1)]);
        disputed.objections = vec![ObjectionWire {
            objection_id: Uuid::from_u128(2),
            version: 1,
            status: "Reviewing".into(),
            raised_by: "member".into(),
            raised_at_micros: 0,
            cited_evidence: None,
            inaccessible_evidence_count: 0,
            reason: "Check it".into(),
            positions: vec![],
            resolutions: vec![],
            correction: None,
        }];
        let html = render_form(
            "Resolve objection",
            Some(Uuid::from_u128(2)),
            vec![disputed],
            vec![candidate(1, Some(1))],
        );
        assert!(
            html.contains("<legend>Readable evidence</legend>"),
            "{html}"
        );
        assert!(!html.contains(CITATIONS_LEGEND), "{html}");
    }

    #[test]
    fn the_material_form_offers_online_material_as_a_third_input_and_no_online_controls_until_chosen(
    ) {
        let html = render_form("Register material", None, vec![], vec![]);
        assert_in_order(&html, &["File", "Offline record", "Online material"]);
        // Online controls (and the context they need) only appear once chosen.
        assert!(!html.contains("Preview online material"), "{html}");
        assert!(!html.contains("Online source"), "{html}");
        // The generic title and the file input still serve the file path.
        assert!(html.contains("Material title"), "{html}");
    }

    #[component]
    fn CitationErrorHarness() -> Element {
        let selected = use_signal(BTreeMap::new);
        let errors =
            use_signal(|| Fields::from([(CLIENT_STATEMENTS.into(), TOO_MANY_STATEMENTS.into())]));
        rsx! {
            StatementCitations { scope: "workbench-Record-claim-x".to_owned(), review: false, statements: vec![candidate(1, Some(1))], selected, errors }
        }
    }

    #[test]
    fn a_citation_error_shows_under_the_citations_and_describes_them() {
        let mut vdom = VirtualDom::new(CitationErrorHarness);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert_in_order(
            &html,
            &[
                "<fieldset class=\"mt-3\" aria-describedby=\"workbench-Record-claim-x-client-statements-error\">",
                ANSWER_CHOICE,
                "</fieldset>",
                "<p id=\"workbench-Record-claim-x-client-statements-error\">Cite at most 8 client statements.</p>",
            ],
        );
    }

    #[test]
    fn the_same_choice_is_the_same_action_and_more_than_eight_send_nothing() {
        // Checked in either order, the statements go in ascending number.
        let mut one_then_two = BTreeMap::new();
        one_then_two.insert(1, 1);
        one_then_two.insert(2, 1);
        let mut two_then_one = BTreeMap::new();
        two_then_one.insert(2, 1);
        two_then_one.insert(1, 1);
        assert_eq!(cited(&one_then_two), Ok(vec![cite(1), cite(2)]));
        assert_eq!(cited(&one_then_two), cited(&two_then_one));
        let action = |interprets| WorkbenchActionWire::RecordClaim {
            body: "Monthly archiving is enough".into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            interprets,
        };
        assert_eq!(
            action(cited(&one_then_two).expect("cited")),
            action(cited(&two_then_one).expect("cited"))
        );
        // Nothing chosen: no citation.
        assert_eq!(cited(&BTreeMap::new()), Ok(vec![]));
        // Nine refuse with the server's wording; eight pass.
        let nine: BTreeMap<u64, u64> = (1..=9).map(|statement| (statement, 1)).collect();
        assert_eq!(cited(&nine), Err("Cite at most 8 client statements."));
        let eight: BTreeMap<u64, u64> = (1..=8).map(|statement| (statement, 1)).collect();
        assert_eq!(cited(&eight).map(|citations| citations.len()), Ok(8));
        // A review sends its citations only when they change.
        assert_eq!(
            review_citations(vec![cite(1), cite(2)], &[cite(2), cite(1)]),
            None
        );
        assert_eq!(review_citations(vec![], &[]), None);
        assert_eq!(
            review_citations(vec![cite(1)], &[cite(1), cite(2)]),
            Some(vec![cite(1)])
        );
        assert_eq!(review_citations(vec![], &[cite(1)]), Some(vec![]));
        assert_eq!(review_citations(vec![cite(1)], &[]), Some(vec![cite(1)]));
        // A review starts from the target claim's citations; a new claim from none.
        let claims = [claim(vec![cite(1), cite(3)])];
        let statements = [candidate(1, Some(1)), candidate(3, None)];
        assert_eq!(
            initial_citations(
                "Review claim",
                Some(Uuid::from_u128(1)),
                &claims,
                &statements
            ),
            BTreeMap::from([(1, 1), (3, 1)])
        );
        assert!(initial_citations(
            "Record claim",
            Some(Uuid::from_u128(1)),
            &claims,
            &statements
        )
        .is_empty());
        assert!(initial_citations(
            "Review claim",
            Some(Uuid::from_u128(9)),
            &claims,
            &statements
        )
        .is_empty());
    }

    /// Statement 1 corrected to wording 2 after the claim cited wording 1:
    /// the review starts from the current wording, so keeping the citation
    /// re-cites it and clears the review need; a statement the read no
    /// longer lists keeps its cited version.
    #[test]
    fn a_review_keeps_a_citation_at_the_current_wording_and_sends_it_when_the_version_moved() {
        let target = Some(Uuid::from_u128(1));
        let claims = [claim(vec![cite(1), cite(3)])];
        let mut corrected = candidate(1, Some(1));
        corrected.version = 2;
        let selected = initial_citations("Review claim", target, &claims, &[corrected]);
        assert_eq!(selected, BTreeMap::from([(1, 2), (3, 1)]));
        let chosen = cited(&selected).expect("cited");
        assert_eq!(
            review_citations(
                chosen.clone(),
                current_client_citations("Review claim", target, &claims)
            ),
            Some(vec![
                ClientStatementCitationWire {
                    statement: 1,
                    version: 2
                },
                cite(3)
            ]),
            "the same numbers at a newer wording are a change"
        );
        // Uncorrected statements start at their cited version: no change.
        let selected = initial_citations(
            "Review claim",
            target,
            &claims,
            &[candidate(1, Some(1)), candidate(3, None)],
        );
        assert_eq!(
            review_citations(
                cited(&selected).expect("cited"),
                current_client_citations("Review claim", target, &claims)
            ),
            None
        );
    }

    #[test]
    fn a_checkbox_name_says_a_corrected_wording_and_a_supersession() {
        let mut said = candidate(1, Some(1));
        assert_eq!(statement_choice(&said), ANSWER_CHOICE);
        said.version = 2;
        assert_eq!(
            statement_choice(&said),
            format!("{ANSWER_CHOICE} · wording v2")
        );
        said.superseded_by = Some(3);
        assert_eq!(
            statement_choice(&said),
            format!("{ANSWER_CHOICE} · wording v2 · superseded by statement 3")
        );
        said.version = 1;
        assert_eq!(
            statement_choice(&said),
            format!("{ANSWER_CHOICE} · superseded by statement 3")
        );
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

    #[component]
    fn ReviewLineHarness(data: TopicWorkbenchWire, claim: ClaimWire) -> Element {
        client_statement_review(&data, &claim)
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
            client_statement_changes(&data, &citing),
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
                "<p id=\"{id}-client-statement-changed\">Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.</p><ul id=\"{id}-client-statement-changes\"><li><a class=\"underline\" href=\"{relay}#client-statement-1\">Client statement 1 (now wording v2; cited v1)</a></li><li><a class=\"underline\" href=\"{relay}#client-statement-2\">Client statement 2 (superseded by statement 5)</a></li></ul>"
            )
        );
        // Citing the latest statement of the chain too interprets the change
        // itself: only the correction is left.
        let both = claim(vec![cite(1), cite(2), cite(5)]);
        assert_eq!(
            client_statement_changes(&data, &both),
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
        assert!(client_statement_changes(&data, &current).is_empty());
        assert_eq!(data.claim_review_need(&current), None);
    }

    #[test]
    fn a_review_uses_its_draft_citation_baseline_after_live_reflection_and_reload() {
        let target = Some(Uuid::from_u128(1));
        for (baseline, selected) in [(vec![cite(1)], vec![cite(2)]), (vec![cite(2)], vec![])] {
            let original_claims = [claim(baseline.clone())];
            let draft_baseline =
                current_client_citations("Review claim", target, &original_claims).to_vec();
            let original = review_citations(selected.clone(), &draft_baseline);
            assert_eq!(original, Some(selected.clone()));
            // The committed review is now reflected in props, even though its
            // response was lost. The dirty draft survives both live and Reload.
            let reflected_claims = [claim(selected.clone())];
            assert_eq!(
                review_citations(
                    selected.clone(),
                    current_client_citations("Review claim", target, &reflected_claims)
                ),
                None,
                "latest props would incorrectly change the retained action"
            );
            for _refresh in ["live", "Reload"] {
                assert_eq!(
                    review_citations(selected.clone(), &draft_baseline),
                    original
                );
            }
            // Once the draft settles (or a confirmed Conflict is reloaded),
            // the clean form adopts that reflected baseline.
            let clean_baseline =
                current_client_citations("Review claim", target, &reflected_claims).to_vec();
            assert_eq!(review_citations(selected.clone(), &clean_baseline), None);
        }
    }

    #[test]
    fn citation_refusals_name_the_client_statements() {
        for message in [
            "Cite at most 8 client statements.",
            "Cite each client statement only once.",
            "Choose client statements recorded in this topic's client relay (S-11).",
        ] {
            for mode in ["Record claim", "Review claim"] {
                assert_eq!(
                    server_field_errors(
                        mode,
                        MaterialInput::File(None),
                        &ServerFnError::new(message)
                    ),
                    Fields::from([("Client statements".into(), message.into())]),
                    "{mode}: {message}"
                );
            }
            assert!(server_field_errors(
                "Resolve objection",
                MaterialInput::File(None),
                &ServerFnError::new(message)
            )
            .is_empty());
        }
    }

    #[component]
    fn InterpretationHarness(
        claim: ClaimWire,
        statements: Vec<ClientStatementCandidateWire>,
    ) -> Element {
        claim_interpretation(Uuid::from_u128(TOPIC), &claim, &statements)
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
                "<p id=\"{id}-interpretation\" data-record-kind=\"team_interpretation\">Team interpretation (written by the team, not a client statement) of:</p><ul id=\"{id}-interprets\"><li><a class=\"underline\" href=\"{relay}#client-statement-1\">Client statement 1 (client answer to question 1)</a></li><li><a class=\"underline\" href=\"{relay}#client-statement-2\">Client statement 2 (client opinion)</a></li></ul>"
            )
        );
        assert_eq!(cited_statement_text(5, &[]), "Client statement 5");
    }

    #[component]
    fn MeaningReviewHarness(claim: ClaimWire) -> Element {
        meaning_correction_review(Uuid::from_u128(TOPIC), &claim)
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
                "<p id=\"{id}-meaning-corrected\">A concept meaning this claim is linked to was corrected.</p><ul id=\"{id}-meaning-corrections\"><li>Concept 1, meaning 2: linked v1 (now v3)</li><li>Concept 4, meaning 5: linked v2 (now v3)</li></ul><a id=\"{id}-meaning-corrected-open\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000003/concepts#meaning-2\">Open concept (S-06)</a>"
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
