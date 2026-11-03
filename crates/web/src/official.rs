// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized official decision content, separate from verification and exploration.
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
    let state = crate::app_state::app_state();
    let ports = ideapot_application::OfficializationPorts {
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
    };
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

#[component]
pub fn OfficialContent(
    topic_id: String,
    points: Vec<OpenPoint>,
    detail_request: Signal<Option<String>>,
) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id.clone()),
        &[
            ideapot_wire::ChangeKind::Topic,
            ideapot_wire::ChangeKind::Agreement,
        ],
    );
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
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
    mut detail_request: Signal<Option<String>>,
) -> Element {
    let Some(current) = &data.current else {
        return rsx! { h2 { id: "official-content-heading", "No official content yet" } p { "Officialization requires decision consent in S-08. Switching views does not publish or commit content." } };
    };
    rsx! {
        h2 { id: "official-content-heading", "Official content" }
        p { "Official content records what every related member explicitly agreed to. Switching views does not publish or commit content." }
        h3 { id: "official-current-heading", "Official version {current.official_version} (current)" }
        p { "Decision wording v{current.wording_version} · Topic v{current.topic_version}" }
        p { class: "whitespace-pre-wrap", "{current.wording}" }
        h4 { "Conditions" } p { class: "whitespace-pre-wrap", "{current.conditions.as_deref().unwrap_or(\"None stated\")}" }
        h4 { "Uncertainty" } p { class: "whitespace-pre-wrap", "{current.uncertainty.as_deref().unwrap_or(\"None stated\")}" }
        if !current.premises.is_empty() {
            h4 { "Premises" }
            ul { id: "official-premises", for premise in &current.premises { li { key: "{premise.claim_id}", "{premise.state}: “{premise.claim}”" } } }
        }
        if !current.premise_changes.is_empty() {
            p { id: "official-premise-status", "Premise changed — review needed. A premise of this official content changed after it was officialized at Topic v{current.topic_version}." }
            ol { id: "official-premise-changes", for change in &current.premise_changes { li { "{change.text}" } } }
        }
        h4 { "Agreed by" } ul { id: "official-agreed-by", for handle in &current.agreed_by { li { "{handle}" } } }
        p { "Officialized by {current.officialized_by} · {crate::workbench::utc(current.officialized_at_micros)}" }
        p { id: "official-not-verification", "Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open." }
        if current.topic_version != data.topic_version { p { id: "official-topic-fact", "Officialized at Topic v{current.topic_version}. The topic is now at Topic v{data.topic_version}." } }
        if current.topic_version != data.topic_version || !current.premise_changes.is_empty() {
            a { id: "official-impact-link", class: "block underline", href: "{crate::impact::impact_href(&topic_id)}", "{crate::impact::REVIEW_IMPACT}" }
        }
        if let Some(wording) = data.current_wording_version { if wording != current.wording_version { p { id: "official-wording-fact", "Decision wording v{wording} is being discussed in S-08. The official content is still decision wording v{current.wording_version}." } } }
        a { href: "#decision", "Open decision and consensus (S-08)" }
        section { "aria-labelledby": "official-open-points-heading",
            h3 { id: "official-open-points-heading", "Unresolved points in this topic" }
            p { "These stay open after officialization; officializing does not resolve or verify them." }
            if points.is_empty() { p { "None recorded." } }
            ul { id: "official-open-points", for point in points { li { "data-point-kind": point.kind,
                "{point.text} "
                a { href: "#claim-{point.claim_id}", onclick: move |_| detail_request.set(Some(format!("claim-{}", point.claim_id))), "Open in exploration view" }
            } } }
        }
        if !data.past.is_empty() {
            section { "aria-labelledby": "official-past-heading", h3 { id: "official-past-heading", "Past official versions" }
                ol { id: "official-past-versions", for (index, record) in data.past.iter().enumerate() {
                    li { id: "official-version-{record.official_version}",
                        {format!("Official version {} · Decision wording v{} · Topic v{} — replaced by official version {}", record.official_version, record.wording_version, record.topic_version, if index == 0 { current.official_version } else { data.past[index - 1].official_version })}
                        p { class: "whitespace-pre-wrap", "{record.wording}" }
                        p { "Conditions: {record.conditions.as_deref().unwrap_or(\"None stated\")}" }
                        p { "Uncertainty: {record.uncertainty.as_deref().unwrap_or(\"None stated\")}" }
                        if !record.premises.is_empty() { p { "{crate::agreement::premises_line(&record.premises)}" } }
                        p { "Agreed by: {record.agreed_by.join(\", \")}" }
                        p { "Officialized by {record.officialized_by} · {crate::workbench::utc(record.officialized_at_micros)}" }
                    }
                } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            premise_changes: Vec::new(),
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

    #[component]
    fn Harness(data: OfficialContentWire, points: Vec<OpenPoint>) -> Element {
        let detail_request = use_signal(|| None::<String>);
        rsx! { OfficialRecords { topic_id: Uuid::from_u128(1).to_string(), data, points, detail_request } }
    }

    fn render(current: bool) -> String {
        render_data(OfficialContentWire {
            schema_version: 1,
            topic_version: 8,
            read_at_micros: 0,
            current_wording_version: Some(3),
            current: current.then(|| record(2)),
            past: if current { vec![record(1)] } else { vec![] },
        })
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
            "Officializing is not verification.", "Officialized at Topic v6. The topic is now at Topic v8.",
            "Decision wording v3 is being discussed in S-08. The official content is still decision wording v2.",
            "Open decision and consensus (S-08)", "Unresolved points in this topic",
            "Objection by reviewer", "under review", "disputes", "Conditional assumption",
            "Past official versions", "Official version 1 · Decision wording v1 · Topic v6 — replaced by official version 2",
            "Wording 1", "Open in exploration view",
        ] { assert!(html.contains(text), "missing {text}: {html}"); }
        assert!(html.contains("href=\"#claim-"));
        assert!(!html.contains("Reason not used in official view"));
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
    }

    #[test]
    fn the_impact_review_link_follows_the_topic_fact_only_when_the_context_moved() {
        let link = "<a id=\"official-impact-link\" class=\"block underline\" href=\"/topics/00000000-0000-0000-0000-000000000001/impact\">Review the impact (S-09)</a>";
        let html = render(true);
        assert!(
            html.contains(&format!("The topic is now at Topic v8.</p>{link}")),
            "{html}"
        );
        let mut same = record(2);
        same.topic_version = 8;
        let html = render_data(OfficialContentWire {
            schema_version: 1,
            topic_version: 8,
            read_at_micros: 0,
            current_wording_version: Some(2),
            current: Some(same),
            past: vec![],
        });
        assert!(!html.contains("official-topic-fact"), "{html}");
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
    fn current_and_past_records_show_premises_and_current_premise_changes() {
        let change = "Premise changed — review needed: “Pilot log” changed from v1 to v2 at Topic v8; it is cited by decision premise “Most decisions are written down”.";
        let mut current = record(2);
        current.premises = vec![premise(10, "Most decisions are written down")];
        current.premise_changes = vec![PremiseChangeWire {
            topic_version: 8,
            premise_claim_id: Uuid::from_u128(10),
            text: change.into(),
            path: vec!["Most decisions are written down".into()],
        }];
        let mut past = record(1);
        past.premises = vec![
            premise(10, "Most decisions are written down"),
            premise(11, "Teams keep notes"),
        ];
        let html = render_data(OfficialContentWire {
            schema_version: 1,
            topic_version: 8,
            read_at_micros: 0,
            current_wording_version: Some(2),
            current: Some(current),
            past: vec![past],
        });
        assert!(html.contains("<h4>Premises</h4>"));
        assert!(html.contains("<ul id=\"official-premises\">"));
        assert!(html.contains("<li>Conditional assumption: “Most decisions are written down”</li>"));
        assert!(html.contains("id=\"official-premise-status\""));
        assert!(html.contains("Premise changed — review needed. A premise of this official content changed after it was officialized at Topic v6."));
        assert!(html.contains("<ol id=\"official-premise-changes\">"));
        assert!(html.contains(&format!("<li>{change}</li>")));
        assert!(html.contains("Premises: “Most decisions are written down”; “Teams keep notes”"));
        assert!(html.find("Uncertainty").unwrap() < html.find("official-premises").unwrap());
        assert!(html.find("official-premises").unwrap() < html.find("official-agreed-by").unwrap());
        assert!(!html.contains(&Uuid::from_u128(10).to_string()));
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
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
