// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized official decision content, separate from verification and exploration.
use crate::reconsideration::{is_open, no_change_line, not_current_line};
use crate::reconsideration_records::ReconsiderationRecords;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;
use ideapot_wire::workbench::TopicWorkbenchWire;

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::OfficialContentService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::OfficialContentService::new(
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

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
pub async fn read_official_content(topic_id: String) -> Result<OfficialContentWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn read_official_content_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<OfficialContentWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn officialize_decision(
    request: OfficializeDecisionWire,
) -> Result<OfficializationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let ports = crate::command::topic_command_ports()?;
    let receipt = ideapot_application::officialize_decision(
        &ports,
        &principal,
        ideapot_application::OfficializeDecisionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            topic_version: request.topic_version,
            wording_version: request.wording_version,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(OfficializationResultWire {
        official_version: receipt.official_version,
        cursor: receipt.cursor,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPoint {
    pub kind: &'static str,
    pub claim_id: Uuid,
    pub text: String,
}

/// Only uses the viewer's already-authorized exploration payload.
pub fn open_points(data: &TopicWorkbenchWire) -> Vec<OpenPoint> {
    let mut points = Vec::new();
    for claim in &data.claims {
        for objection in &claim.objections {
            let status = match objection.status.as_str() {
                "Reviewing" => "under review",
                "Unresolved" => "unresolved",
                _ => continue,
            };
            points.push(OpenPoint {
                kind: "objection",
                claim_id: claim.claim_id,
                text: format!(
                    "Objection by {} to “{}” — {status}",
                    objection.raised_by, claim.body
                ),
            });
        }
        if matches!(
            claim.state.as_str(),
            "Conditional assumption" | "If premise" | "Uncertainty"
        ) {
            points.push(OpenPoint {
                kind: "conditional",
                claim_id: claim.claim_id,
                text: format!("{}: “{}”", claim.state, claim.body),
            });
        }
    }
    for relation in &data.relations {
        if relation.kind != "Disputes" {
            continue;
        }
        let Some(claim) = data
            .claims
            .iter()
            .find(|claim| claim.claim_id == relation.claim_id)
        else {
            continue;
        };
        let Some(related) = data
            .claims
            .iter()
            .find(|claim| claim.claim_id == relation.related_claim_id)
        else {
            continue;
        };
        points.push(OpenPoint {
            kind: "dispute",
            claim_id: claim.claim_id,
            text: format!("“{}” disputes “{}” — unresolved", claim.body, related.body),
        });
    }
    points
}

/// `Topic` and `Agreement` change the official content and where it stands;
/// `ClientRelay` changes the client review line.
const OFFICIAL_KINDS: &[ideapot_wire::ChangeKind] = &[
    ideapot_wire::ChangeKind::Topic,
    ideapot_wire::ChangeKind::Agreement,
    ideapot_wire::ChangeKind::ClientRelay,
];

#[component]
pub fn OfficialContent(
    topic_id: String,
    points: Vec<OpenPoint>,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), OFFICIAL_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    // The minimum of the previous read, to tell a new client relay change
    // from a reload at the same minimum. Kept outside the render: the
    // resource runs the latest render's closure.
    let previous_minimum = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<String>)));
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        // Only a read a client relay woke waits briefly, so a burst of relay
        // records reaches the server once; `Topic` and `Agreement` changes
        // and reloads read at once, as before.
        let debounce = crate::workbench::burst_woke(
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
            let result = crate::live_updates::read_reflected(|| {
                read_official_content_reflected(topic_id.clone(), minimum.clone())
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
    rsx! {
        section { "data-component": "official-content", "data-hydrated": "{hydrated}", "aria-labelledby": "official-content-heading", class: "mt-5 rounded border border-rule p-5",
            button { r#type: "button", onclick: move |_| { reload += 1; resource.restart(); }, "Reload official content" }
            match &*resource.read() {
                Some(Ok((data, cursor))) => rsx! { div { "data-reflected-cursor": "{cursor}", OfficialRecords { topic_id: topic_id.clone(), data: data.clone(), points, detail_request } } },
                Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found" => rsx! { p { role: "alert", "Topic unavailable" } },
                Some(Err(_)) => rsx! { p { role: "alert", "Official content could not be loaded." } button { onclick: move |_| resource.restart(), "Retry official content" } },
                None => rsx! { p { role: "status", "Loading official content…" } },
            }
        }
    }
}

#[component]
fn OfficialRecords(
    topic_id: String,
    data: OfficialContentWire,
    points: Vec<OpenPoint>,
    mut detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
) -> Element {
    let scope = try_use_context::<crate::topic_links::AnchorScope>();
    let context = try_use_context::<crate::context_header::TopicContext>();
    let link_scope = scope.clone();
    let anchor_href = move |anchor: &str| match &link_scope {
        Some(scope) => scope.href(anchor),
        None => format!("#{anchor}"),
    };
    let t = crate::i18n::use_text();
    let Some(current) = &data.current else {
        return rsx! { h2 { id: "official-content-heading", "No official content yet" } p { "Officialization requires decision consent in S-08. Switching views does not publish or commit content." } };
    };
    let standing = Standing::of(&data, current);
    let (review, past_review, review_line) = crate::client_relay_area::client_review_status(
        t,
        current.official_version,
        data.latest_client_relay.as_ref(),
        data.latest_client_review.as_ref(),
    );
    let review_line = t.get(review_line).into_owned();
    rsx! {
        h2 { id: "official-content-heading", "Official content" }
        p { "Official content records what every related member explicitly agreed to. Switching views does not publish or commit content." }
        h3 { id: "official-current-heading", "Official version {current.official_version} ({standing.heading})" }
        p { "Decision wording v{current.wording_version} · Topic v{current.topic_version}" }
        p { class: "whitespace-pre-wrap", "{current.wording}" }
        h4 { "Conditions" } p { class: "whitespace-pre-wrap", "{current.conditions.as_deref().unwrap_or(\"None stated\")}" }
        h4 { "Uncertainty" } p { class: "whitespace-pre-wrap", "{current.uncertainty.as_deref().unwrap_or(\"None stated\")}" }
        if !current.premises.is_empty() {
            h4 { "Premises" }
            ul { id: "official-premises", for premise in &current.premises { li { key: "{premise.claim_id}", "{premise.state}: “{premise.claim}”" } } }
        }
        h4 { "Agreed by" } ul { id: "official-agreed-by", for handle in &current.agreed_by { li { "{handle}" } } }
        p { "Officialized by {current.officialized_by} · {crate::workbench::utc(current.officialized_at_micros)}" }
        p { id: "official-not-verification", "Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open." }
        if let Some(line) = &standing.reconsideration { p { id: "official-reconsideration", "{line}" } }
        if let Some(line) = &standing.not_current { p { id: "official-not-current", "{line}" } }
        if let Some(line) = &standing.new_agreement { p { id: "official-new-agreement", "{line}" } }
        if let Some(line) = &standing.no_change { p { id: "official-no-change", "{line}" } }
        if current.topic_version != data.topic_version {
            crate::topic_links::InAppLink { id: "official-impact-link".to_owned(), class: "block underline".to_owned(), href: crate::impact::impact_href(&topic_id), "{crate::impact::REVIEW_IMPACT}" }
        }
        if let Some(wording) = data.current_wording_version { if wording != current.wording_version { p { id: "official-wording-fact", "Decision wording v{wording} is being discussed in S-08. The official content is still decision wording v{current.wording_version}." } } }
        crate::topic_links::InAppLink { href: anchor_href("decision"), "Open decision and consensus (S-08)" }
        p { id: "official-client-review", "data-client-review": review, "data-past-client-review": past_review, "{review_line}" }
        section { "aria-labelledby": "official-open-points-heading",
            h3 { id: "official-open-points-heading", "Unresolved points in this topic" }
            p { "These stay open after officialization; officializing does not resolve or verify them." }
            if points.is_empty() { p { "None recorded." } }
            ul { id: "official-open-points", for point in points { li { "data-point-kind": point.kind,
                "{point.text} "
                a {
                    href: crate::topic_links::record_href(&topic_id, format!("claim-{}", point.claim_id)),
                    onclick: {
                        let topic_id = topic_id.clone();
                        let scope = scope.clone();
                        move |event: MouseEvent| {
                            if !event.modifiers().is_empty() {
                                return;
                            }
                            // Always the evidence screen in the exploration view:
                            // the browser's own jump would reload the document,
                            // and the frame would resolve the claim on the
                            // decision screen to the decision screen itself.
                            event.prevent_default();
                            if let Some(context) = context {
                                let mut view = context.view;
                                view.set(crate::context_header::ContentView::Exploration);
                            }
                            if scope.as_ref().is_none_or(|scope| *scope.area.peek() != crate::workspace_nav::Area::Evidence) {
                                navigator().push(crate::routes::Route::Evidence { topic_id: topic_id.clone() });
                                crate::section_scroll::focus_main_when_settled();
                            }
                            detail_request.set(Some(crate::topic_frame::DetailRequest::new(format!("claim-{}", point.claim_id))));
                        }
                    },
                    "Open in exploration view"
                }
            } } }
        }
        if !data.past.is_empty() {
            section { "aria-labelledby": "official-past-heading", h3 { id: "official-past-heading", "Past official versions" }
                ol { id: "official-past-versions", for (index, record) in data.past.iter().enumerate() {
                    li { id: "official-version-{record.official_version}",
                        {format!("Official version {} · Decision wording v{} · Topic v{} — replaced by official version {}", record.official_version, record.wording_version, record.topic_version, replacer(&data, current, index).official_version)}
                        if let Some(line) = reconsidered_line(replacer(&data, current, index)) { p { "{line}" } }
                        p { class: "whitespace-pre-wrap", "{record.wording}" }
                        p { "Conditions: {record.conditions.as_deref().unwrap_or(\"None stated\")}" }
                        p { "Uncertainty: {record.uncertainty.as_deref().unwrap_or(\"None stated\")}" }
                        if !record.premises.is_empty() { p { "{premises_line(&record.premises)}" } }
                        p { "Agreed by: {record.agreed_by.join(\", \")}" }
                        p { "Officialized by {record.officialized_by} · {crate::workbench::utc(record.officialized_at_micros)}" }
                    }
                } }
            }
        }
        if !data.reconsiderations.is_empty() {
            section { "aria-labelledby": "official-reconsiderations-heading",
                h3 { id: "official-reconsiderations-heading", "Reconsiderations" }
                ReconsiderationRecords { prefix: "official", items: data.reconsiderations.clone(), topic_version: data.topic_version }
            }
        }
    }
}

/// Where the current official version stands now; these lines replace the
/// 5.1 topic fact.
struct Standing {
    heading: &'static str,
    reconsideration: Option<String>,
    not_current: Option<String>,
    new_agreement: Option<String>,
    no_change: Option<String>,
}

impl Standing {
    fn of(data: &OfficialContentWire, current: &OfficialRecordWire) -> Self {
        let find = |number: u64| {
            data.reconsiderations
                .iter()
                .find(|item| item.reconsideration == number)
        };
        let mut standing = Self {
            heading: "current",
            reconsideration: None,
            not_current: None,
            new_agreement: None,
            no_change: None,
        };
        match data.agreement {
            Some(OfficialAgreementStateWire::UnderReconsideration {
                reconsideration,
                since_topic_version,
            }) => {
                let agreed = find(reconsideration)
                    .map_or(current.topic_version, |item| item.agreed_topic_version);
                standing.heading = "under reconsideration";
                standing.reconsideration = Some(format!("This is the past agreement, recorded at Topic v{agreed}. Reconsideration {reconsideration} opened at Topic v{since_topic_version} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized."));
            }
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version,
            }) => {
                standing.not_current = Some(not_current_line(
                    current.official_version,
                    agreed_topic_version,
                ));
            }
            None => {}
        }
        if let Some(number) = current.closed_reconsideration {
            let previous = find(number)
                .map(|item| item.official_version)
                .or_else(|| data.past.first().map(|record| record.official_version));
            if let Some(previous) = previous {
                standing.new_agreement = Some(format!(
                    "New agreement: officialized at Topic v{} after reconsideration {number} of official version {previous}.",
                    current.topic_version
                ));
            }
        }
        // Newest first: the last closed reconsideration of this official version.
        standing.no_change = data
            .reconsiderations
            .iter()
            .filter(|item| item.official_version == current.official_version)
            .find(|item| !is_open(item))
            .filter(|item| item.status == ReconsiderationStatusWire::NoChangeNeeded)
            .map(no_change_line);
        standing
    }
}

/// The record that replaced the past record at `index` (newest first).
fn replacer<'a>(
    data: &'a OfficialContentWire,
    current: &'a OfficialRecordWire,
    index: usize,
) -> &'a OfficialRecordWire {
    if index == 0 {
        current
    } else {
        &data.past[index - 1]
    }
}

/// The past line of a record a reconsideration ended with a new official version.
fn reconsidered_line(replacer: &OfficialRecordWire) -> Option<String> {
    replacer.closed_reconsideration.map(|number| {
        format!(
            "Reconsidered after a recorded change (reconsideration {number}); replaced by official version {} at Topic v{}.",
            replacer.official_version, replacer.topic_version
        )
    })
}

/// One line of the premises a decision wording was officialized with.
fn premises_line(premises: &[DecisionPremiseWire]) -> String {
    let claims = premises
        .iter()
        .map(|premise| format!("“{}”", premise.claim))
        .collect::<Vec<_>>()
        .join("; ");
    format!("Premises: {claims}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::client_relay::ResultRelayCurrencyWire;
    use ideapot_wire::workbench::{ClaimRelationWire, ClaimWire, ObjectionWire};

    fn claim(id: u128, state: &str) -> ClaimWire {
        ClaimWire {
            claim_id: Uuid::from_u128(id),
            version: 1,
            body: format!("Claim {id}"),
            form: "Assertion".into(),
            state: state.into(),
            contributor: "author".into(),
            evidence: vec![],
            inaccessible_evidence_count: 0,
            condition: None,
            scope: None,
            review_history: vec![],
            evidence_unavailable_count: 0,
            private_material_revisions: vec![],
            interprets: vec![],
            meaning_corrections: vec![],
            objections: ["Reviewing", "Unresolved", "Accepted", "Rejected"]
                .into_iter()
                .enumerate()
                .map(|(index, status)| ObjectionWire {
                    objection_id: Uuid::from_u128(100 + index as u128),
                    version: 1,
                    status: status.into(),
                    raised_by: "reviewer".into(),
                    raised_at_micros: 0,
                    cited_evidence: None,
                    inaccessible_evidence_count: 0,
                    reason: "Reason not used in official view".into(),
                    positions: vec![],
                    resolutions: vec![],
                    correction: None,
                })
                .collect(),
        }
    }

    fn workbench() -> TopicWorkbenchWire {
        TopicWorkbenchWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(1),
            title: "Topic".into(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            purpose_change: None,
            topic_version: 8,
            read_at_micros: 0,
            related_members: vec![],
            invariants: vec![],
            materials: vec![],
            claims: vec![
                claim(1, "Verified fact"),
                claim(2, "Conditional assumption"),
                claim(3, "If premise"),
                claim(4, "Uncertainty"),
            ],
            relations: vec![ClaimRelationWire {
                claim_id: Uuid::from_u128(1),
                related_claim_id: Uuid::from_u128(2),
                kind: "Disputes".into(),
                status: "unresolved".into(),
            }],
            summary: vec![],
            inaccessible_evidence_count: 0,
            client_statements: vec![],
        }
    }

    fn record(version: u64) -> OfficialRecordWire {
        OfficialRecordWire {
            official_version: version,
            wording_version: version,
            topic_version: 6,
            wording: format!("Wording {version}"),
            conditions: Some("Only reversible operations".into()),
            uncertainty: None,
            agreed_by: vec!["a former member".into(), "observer".into()],
            officialized_by: "a former member".into(),
            officialized_at_micros: 0,
            premises: Vec::new(),
            closed_reconsideration: None,
        }
    }

    fn premise(id: u128, claim: &str) -> DecisionPremiseWire {
        DecisionPremiseWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Conditional assumption".into(),
            condition: Some("Audit first".into()),
        }
    }

    fn content(
        current: Option<OfficialRecordWire>,
        past: Vec<OfficialRecordWire>,
    ) -> OfficialContentWire {
        OfficialContentWire {
            schema_version: 1,
            topic_version: 8,
            read_at_micros: 0,
            current_wording_version: Some(3),
            current,
            past,
            agreement: None,
            reconsiderations: Vec::new(),
            latest_client_relay: None,
            latest_client_review: None,
        }
    }

    fn reconsideration(
        number: u64,
        official_version: u64,
        status: ReconsiderationStatusWire,
    ) -> ReconsiderationWire {
        let closed = status != ReconsiderationStatusWire::Open;
        ReconsiderationWire {
            reconsideration: number,
            official_version,
            agreed_topic_version: 6,
            opened_topic_version: 7,
            opened_at_micros: 0,
            status,
            closed_topic_version: closed.then_some(8),
            closed_at_micros: closed.then_some(0),
            reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized)
                .then_some(official_version + 1),
            causes: vec![ReconsiderationCauseWire {
                topic_version: 7,
                text: "“Pilot log” changed from v1 to v2 at Topic v7.".into(),
                opened: true,
            }],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: true,
            viewer_confirmed: false,
        }
    }

    #[component]
    fn Harness(data: OfficialContentWire, points: Vec<OpenPoint>) -> Element {
        let detail_request = use_signal(|| None::<crate::topic_frame::DetailRequest>);
        rsx! { OfficialRecords { topic_id: Uuid::from_u128(1).to_string(), data, points, detail_request } }
    }

    fn render(current: bool) -> String {
        render_data(content(
            current.then(|| record(2)),
            if current { vec![record(1)] } else { vec![] },
        ))
    }

    fn render_data(data: OfficialContentWire) -> String {
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                data,
                points: open_points(&workbench()),
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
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
    fn empty_official_content_preserves_the_two_existing_lines() {
        let html = render(false);
        assert!(html.contains("No official content yet"));
        assert!(html.contains("Officialization requires decision consent in S-08. Switching views does not publish or commit content."));
        assert!(!html.contains("Unresolved points"));
        assert!(!html.contains("Officializing is not verification."));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn records_show_history_context_facts_open_points_and_safe_former_names() {
        let html = render(true);
        for text in [
            "Official version 2 (current)", "Decision wording v2 · Topic v6", "Wording 2",
            "Only reversible operations", "None stated", "a former member",
            "Officializing is not verification.",
            "Decision wording v3 is being discussed in S-08. The official content is still decision wording v2.",
            "Open decision and consensus (S-08)", "Unresolved points in this topic",
            "Objection by reviewer", "under review", "disputes", "Conditional assumption",
            "Past official versions", "Official version 1 · Decision wording v1 · Topic v6 — replaced by official version 2",
            "Wording 1", "Open in exploration view",
        ] { assert!(html.contains(text), "missing {text}: {html}"); }
        assert!(
            html.contains("href=\"/topics/00000000-0000-0000-0000-000000000001/evidence#claim-")
        );
        assert!(!html.contains("Reason not used in official view"));
        for absent in [
            "official-topic-fact",
            "The topic is now at",
            "official-reconsideration",
            "official-not-current",
            "official-new-agreement",
            "official-no-change",
            "Reconsider",
            "<article",
            "role=\"status\"",
            "role=\"alert\"",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn the_impact_review_link_follows_the_standing_lines_only_when_the_context_moved() {
        let link = "<a id=\"official-impact-link\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000001/impact\">Review the impact (S-09)</a>";
        let html = render(true);
        assert!(
            html.contains(&format!("disputes stay open.</p>{link}")),
            "{html}"
        );
        let mut data = content(Some(record(2)), vec![]);
        data.agreement = Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version: 6,
        });
        let html = render_data(data);
        assert!(
            html.contains(&format!("It stays the official content.</p>{link}")),
            "{html}"
        );
        let mut same = record(2);
        same.topic_version = 8;
        let mut data = content(Some(same), vec![]);
        data.current_wording_version = Some(2);
        let html = render_data(data);
        assert!(!html.contains("Review the impact"), "{html}");
        assert!(!render(false).contains("Review the impact"));
    }

    #[test]
    fn records_without_premises_render_no_premise_lines() {
        let html = render(true);
        assert!(!html.contains("Premises"));
        assert!(!html.contains("official-premises"));
        assert!(!html.contains("official-premise-status"));
        assert!(!html.contains("official-premise-changes"));
    }

    #[test]
    fn current_and_past_records_show_premises_without_the_replaced_premise_change_lines() {
        let mut current = record(2);
        current.premises = vec![premise(10, "Most decisions are written down")];
        let mut past = record(1);
        past.premises = vec![
            premise(10, "Most decisions are written down"),
            premise(11, "Teams keep notes"),
        ];
        let mut data = content(Some(current), vec![past]);
        data.current_wording_version = Some(2);
        let html = render_data(data);
        assert!(html.contains("<h4>Premises</h4>"));
        assert!(html.contains("<ul id=\"official-premises\">"));
        assert!(html.contains("<li>Conditional assumption: “Most decisions are written down”</li>"));
        assert!(html.contains("Premises: “Most decisions are written down”; “Teams keep notes”"));
        assert!(html.find("Uncertainty").unwrap() < html.find("official-premises").unwrap());
        assert!(html.find("official-premises").unwrap() < html.find("official-agreed-by").unwrap());
        assert!(!html.contains("official-premise-status"), "{html}");
        assert!(!html.contains("official-premise-changes"), "{html}");
        assert!(!html.contains(&Uuid::from_u128(10).to_string()));
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn an_open_reconsideration_marks_the_heading_and_keeps_the_official_content() {
        let mut data = content(Some(record(1)), vec![]);
        data.agreement = Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 7,
        });
        data.reconsiderations = vec![reconsideration(1, 1, ReconsiderationStatusWire::Open)];
        let html = render_data(data);
        assert_in_order(
            &html,
            &[
                "<h3 id=\"official-current-heading\">Official version 1 (under reconsideration)</h3>",
                "Wording 1",
                "Only reversible operations",
                "<p id=\"official-reconsideration\">This is the past agreement, recorded at Topic v6. Reconsideration 1 opened at Topic v7 after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.</p>",
                "official-impact-link",
                "<section aria-labelledby=\"official-reconsiderations-heading\">",
                "<h3 id=\"official-reconsiderations-heading\">Reconsiderations</h3>",
                "<ol id=\"official-reconsiderations\"",
                "<li id=\"official-reconsideration-1\" data-reconsideration-state=\"open\">",
                "Opened reconsideration — Topic v7: “Pilot log” changed from v1 to v2 at Topic v7.",
            ],
        );
        for absent in [
            "(current)",
            "official-topic-fact",
            "official-not-current",
            "official-new-agreement",
            "official-no-change",
            "<article",
            "role=\"status\"",
            "role=\"alert\"",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn a_topic_change_without_a_cause_says_not_current_under_the_current_heading() {
        let mut data = content(Some(record(1)), vec![]);
        data.agreement = Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version: 6,
        });
        let html = render_data(data);
        assert!(html.contains("Official version 1 (current)"), "{html}");
        assert!(html.contains(&format!(
            "<p id=\"official-not-current\">{}</p>",
            not_current_line(1, 6)
        )));
        assert!(!html.contains("official-reconsideration"), "{html}");
        assert!(!html.contains("Reconsiderations"), "{html}");
    }

    #[test]
    fn a_new_agreement_and_the_reconsidered_past_version_are_told_apart() {
        let mut current = record(2);
        current.topic_version = 8;
        current.closed_reconsideration = Some(1);
        let mut data = content(Some(current), vec![record(1)]);
        data.reconsiderations = vec![reconsideration(
            1,
            1,
            ReconsiderationStatusWire::Reofficialized,
        )];
        let html = render_data(data);
        assert_in_order(
            &html,
            &[
                "Official version 2 (current)",
                "<p id=\"official-new-agreement\">New agreement: officialized at Topic v8 after reconsideration 1 of official version 1.</p>",
                "<li id=\"official-version-1\">Official version 1 · Decision wording v1 · Topic v6 — replaced by official version 2<p>Reconsidered after a recorded change (reconsideration 1); replaced by official version 2 at Topic v8.</p>",
                "Wording 1",
                "<li id=\"official-reconsideration-1\" data-reconsideration-state=\"reofficialized\">Reconsideration 1 of official version 1 — closed by official version 2 at Topic v8",
            ],
        );
        assert!(!html.contains("official-no-change"), "{html}");
        assert!(!html.contains("under reconsideration"), "{html}");
        // A replacement without a reconsideration keeps the 5.1 past line only.
        assert!(!render(true).contains("Reconsidered after"));
    }

    #[test]
    fn a_joint_no_change_closure_keeps_the_version_current_and_says_so() {
        let mut data = content(Some(record(1)), vec![]);
        let mut closed = reconsideration(1, 1, ReconsiderationStatusWire::NoChangeNeeded);
        closed.confirmations = vec![NoChangeConfirmationWire {
            member: "owner".into(),
            reason: "Mirrored elsewhere".into(),
            topic_version: 8,
            confirmed_at_micros: 0,
            counts: true,
        }];
        data.reconsiderations = vec![closed];
        let html = render_data(data);
        assert_in_order(
            &html,
            &[
                "Official version 1 (current)",
                "<p id=\"official-no-change\">Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.</p>",
                "data-reconsideration-state=\"no_change_needed\"",
                "<li>owner: Mirrored elsewhere · Topic v8 · 1970-01-01 00:00:00 UTC</li>",
            ],
        );
        // Only a closure of the current official version is stated.
        let mut data = content(Some(record(2)), vec![record(1)]);
        data.reconsiderations = vec![reconsideration(
            1,
            1,
            ReconsiderationStatusWire::NoChangeNeeded,
        )];
        assert!(!render_data(data).contains("official-no-change"));
    }

    /// The decision area's panel and its no-change confirmation (on the
    /// frame's state) beside the official view, as one page draws them.
    #[cfg(feature = "server")]
    #[component]
    fn PageHarness(data: OfficialContentWire, item: ReconsiderationWire) -> Element {
        let detail_request = use_signal(|| None::<crate::topic_frame::DetailRequest>);
        crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
        let reads = crate::form::LandingReads {
            workbench: None,
            understanding: None,
            agreement: None,
            session: None,
            sent: None,
            incoming: None,
            concepts: None,
            impact: None,
            executions: None,
            artifacts: None,
            handoff: None,
            client_relay: None,
            sharing_policy: None,
            notifications: None,
        };
        rsx! {
            crate::reconsideration_records::ReconsiderationPanel { topic_version: 8, item: item.clone() }
            crate::impact_forms::NoChangeDisclosure { topic_id: Uuid::from_u128(1), topic_version: 8, reconsideration: Some(item), reads, reload_generation: 0 }
            OfficialRecords { topic_id: Uuid::from_u128(1).to_string(), data, points: Vec::new(), detail_request }
        }
    }

    #[cfg(feature = "server")]
    #[test]
    fn the_s08_panel_and_the_official_view_share_no_id_on_one_page() {
        let item = reconsideration(2, 2, ReconsiderationStatusWire::Open);
        let mut current = record(2);
        current.closed_reconsideration = Some(1);
        let mut data = content(Some(current), vec![record(1)]);
        data.agreement = Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 2,
            since_topic_version: 7,
        });
        data.reconsiderations = vec![
            item.clone(),
            reconsideration(1, 1, ReconsiderationStatusWire::Reofficialized),
        ];
        let mut dom = VirtualDom::new_with_props(PageHarness, PageHarnessProps { data, item });
        crate::test_support::provide_frame_roots(&mut dom);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        let mut ids = Vec::new();
        let mut rest = html.as_str();
        while let Some(at) = rest.find(" id=\"") {
            rest = &rest[at + 5..];
            let end = rest.find('"').expect("closed attribute");
            ids.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        assert!(
            ids.contains(&"decision-reconsideration".to_owned()),
            "{html}"
        );
        assert!(
            ids.contains(&"official-reconsideration".to_owned()),
            "{html}"
        );
        assert!(
            ids.contains(&"official-reconsideration-2".to_owned()),
            "{html}"
        );
        assert!(ids.contains(&"official-client-review".to_owned()), "{html}");
        assert!(
            ids.contains(&"confirm-no-change-2-reason".to_owned()),
            "{html}"
        );
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "duplicate ids in {ids:?}");
        assert!(!html.contains("<article"), "{html}");
    }

    #[test]
    fn the_client_review_line_follows_the_s08_link_apart_from_the_official_standing() {
        let line = |review: &str, text: &str| {
            format!("<a href=\"#decision\">Open decision and consensus (S-08)</a><p id=\"official-client-review\" data-client-review=\"{review}\">{text} — no client response recorded. Internal agreement and client acceptance are separate.</p><section aria-labelledby=\"official-open-points-heading\">")
        };
        let html = render(true);
        assert!(
            html.contains(&line(
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client"
            )),
            "{html}"
        );
        // No official content, no review line.
        assert!(!render(false).contains("official-client-review"));
        let relayed = |result_relay, official_version, currency| OfficialClientRelayWire {
            result_relay,
            official_version,
            relayed_on_micros: 86_400_000_000,
            agreement: None,
            currency,
        };
        let mut data = content(Some(record(1)), vec![]);
        data.latest_client_relay = Some(relayed(1, 1, ResultRelayCurrencyWire::Current));
        let html = render_data(data);
        assert_in_order(
            &html,
            &[
                "<h3 id=\"official-current-heading\">Official version 1 (current)</h3>",
                "Decision wording v1 · Topic v6",
                &line(
                    "relayed",
                    "Client review: official version 1 relayed to the client on 1970-01-02 UTC (relay 1)",
                ),
            ],
        );
        // Reconsidered after the relay: the standing lines stay the team's,
        // the review line says the relay came first.
        let mut data = content(Some(record(1)), vec![]);
        data.agreement = Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 7,
        });
        data.reconsiderations = vec![reconsideration(1, 1, ReconsiderationStatusWire::Open)];
        data.latest_client_relay = Some(relayed(
            1,
            1,
            ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: 7,
            },
        ));
        let html = render_data(data);
        assert_in_order(
            &html,
            &[
                "<h3 id=\"official-current-heading\">Official version 1 (under reconsideration)</h3>",
                "<p id=\"official-reconsideration\">",
                &line(
                    "relayed_before_reconsideration",
                    "Client review: official version 1 was relayed to the client on 1970-01-02 UTC (relay 1), before reconsideration 1 opened",
                ),
            ],
        );
        // A new official version: what the client heard was replaced.
        let mut data = content(Some(record(2)), vec![record(1)]);
        data.latest_client_relay = Some(relayed(
            2,
            1,
            ResultRelayCurrencyWire::Replaced {
                current_official_version: 2,
            },
        ));
        let html = render_data(data);
        assert!(
            html.contains(&line(
                "not_relayed",
                "Client review: official version 2 has not been relayed to the client; the last relay was of official version 1 on 1970-01-02 UTC (relay 2)"
            )),
            "{html}"
        );
        for absent in [
            "Accepted",
            "Client confirmed",
            "Reviewed by the client",
            "role=\"status\"",
            "role=\"alert\"",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn the_official_view_also_wakes_on_client_relay_changes() {
        assert_eq!(
            OFFICIAL_KINDS,
            &[
                ideapot_wire::ChangeKind::Topic,
                ideapot_wire::ChangeKind::Agreement,
                ideapot_wire::ChangeKind::ClientRelay,
            ]
        );
    }

    #[test]
    fn only_unresolved_objections_disputes_and_conditional_claim_states_are_open_points() {
        let mut data = workbench();
        let points = open_points(&data);
        assert_eq!(
            points
                .iter()
                .filter(|point| point.kind == "objection")
                .count(),
            8
        );
        assert_eq!(
            points
                .iter()
                .filter(|point| point.kind == "dispute")
                .count(),
            1
        );
        assert_eq!(
            points
                .iter()
                .filter(|point| point.kind == "conditional")
                .count(),
            3
        );
        assert!(!points
            .iter()
            .any(|point| point.kind == "conditional" && point.claim_id == Uuid::from_u128(1)));
        data.relations[0].kind = "Supports".into();
        data.claims.iter_mut().for_each(|claim| {
            claim
                .objections
                .retain(|objection| matches!(objection.status.as_str(), "Accepted" | "Rejected"))
        });
        assert_eq!(open_points(&data).len(), 3);
        data.relations[0].kind = "Disputes".into();
        data.relations[0].related_claim_id = Uuid::from_u128(999);
        assert_eq!(
            open_points(&data).len(),
            3,
            "never invent an inaccessible related claim"
        );
    }
}
