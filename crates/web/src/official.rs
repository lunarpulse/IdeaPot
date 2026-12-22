// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized official decision content, separate from verification and exploration.
use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg, Text};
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
pub(crate) fn open_points(data: &TopicWorkbenchWire, t: Text) -> Vec<OpenPoint> {
    let mut points = Vec::new();
    for claim in &data.claims {
        for objection in &claim.objections {
            let Some(text) = crate::context_summary::open_objection_text(t, claim, objection)
            else {
                continue;
            };
            points.push(OpenPoint {
                kind: "objection",
                claim_id: claim.claim_id,
                text,
            });
        }
        if matches!(
            claim.state.as_str(),
            crate::machine_text::CONDITIONAL_ASSUMPTION
                | crate::machine_text::IF_PREMISE
                | crate::machine_text::UNCERTAINTY
        ) {
            points.push(OpenPoint {
                kind: "conditional",
                claim_id: claim.claim_id,
                text: t
                    .get(Msg::PointConditional {
                        state: claim.state.clone(),
                        body: claim.body.clone(),
                    })
                    .into_owned(),
            });
        }
    }
    for relation in &data.relations {
        if relation.kind != crate::machine_text::RELATION_DISPUTES {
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
            text: t
                .get(Msg::PointDispute {
                    a: claim.body.clone(),
                    b: related.body.clone(),
                })
                .into_owned(),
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
    /// Whether the view carries the wording gloss. The decision screen turns
    /// it off: its decision panel already carries the screen's one.
    #[props(default = true)]
    gloss: bool,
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
        let minimum = minimum().cursor;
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
    let read = resource.read();
    let unavailable = matches!(&*read, Some(Err(ServerFnError::ServerError { message, .. })) if message == crate::machine_text::NOT_FOUND);
    rsx! {
        section { "data-component": "official-content", "data-hydrated": "{hydrated}", "aria-labelledby": "official-content-heading", class: "section",
            OfficialReadControl { retry: false, onclick: move |_| { reload += 1; resource.restart(); } }
            match &*read {
                Some(Ok((data, cursor))) => rsx! { div { "data-reflected-cursor": "{cursor}", OfficialRecords { topic_id: topic_id.clone(), data: data.clone(), points, detail_request, gloss } } },
                Some(Err(_)) if unavailable => rsx! { OfficialReadProblem { unavailable: true, onretry: move |_| resource.restart() } },
                Some(Err(_)) => rsx! { OfficialReadProblem { unavailable: false, onretry: move |_| resource.restart() } },
                None => rsx! { OfficialLoading {} },
            }
        }
    }
}

#[component]
fn OfficialReadControl(retry: bool, onclick: EventHandler<MouseEvent>) -> Element {
    let t = use_text();
    rsx! {
        ActionControl {
            id: String::new(),
            label: t.get(if retry { Msg::OfficialRetry } else { Msg::OfficialReload }).into_owned(),
            kind: ActionKind::Secondary,
            stays_in_simple: true,
            onclick,
        }
    }
}

#[component]
fn OfficialReadProblem(unavailable: bool, onretry: EventHandler<MouseEvent>) -> Element {
    let t = use_text();
    rsx! {
        p { role: "alert", {t.get(if unavailable { Msg::TopicUnavailableHeading } else { Msg::OfficialLoadFailed }).into_owned()} }
        if !unavailable {
            OfficialReadControl { retry: true, onclick: onretry }
        }
    }
}
#[component]
fn OfficialLoading() -> Element {
    let t = use_text();
    rsx! { p { role: "status", "{t.get(Msg::OfficialLoading)}" } }
}

#[component]
fn OfficialRecords(
    topic_id: String,
    data: OfficialContentWire,
    points: Vec<OpenPoint>,
    mut detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    #[props(default = true)] gloss: bool,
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
        return rsx! { h2 { id: "official-content-heading", "{t.get(Msg::OfficialNone)}" } p { "{t.get(Msg::OfficialNoneBody)}" } };
    };
    let standing = Standing::of(&data, current, t);
    let (review, past_review, review_line) = crate::client_relay_area::client_review_status(
        t,
        current.official_version,
        data.latest_client_relay.as_ref(),
        data.latest_client_review.as_ref(),
    );
    let review_line = t.get(review_line).into_owned();
    let conditions = current
        .conditions
        .as_deref()
        .map_or_else(|| t.get(Msg::NoneStated), std::borrow::Cow::Borrowed);
    let uncertainty = current
        .uncertainty
        .as_deref()
        .map_or_else(|| t.get(Msg::NoneStated), std::borrow::Cow::Borrowed);
    rsx! {
        h2 { id: "official-content-heading", "{t.get(Msg::OfficialHeading)}" }
        p { "{t.get(Msg::OfficialIntro)}" }
        h3 { id: "official-current-heading", {t.get(Msg::OfficialCurrent { v: current.official_version, standing: t.get(standing.heading).into_owned() }).into_owned()} }
        p { class: "type-meta", {t.get(Msg::OfficialFacts { w: current.wording_version, t: current.topic_version }).into_owned()} }
        // <12.29> One gloss for the current and past wording versions below.
        if gloss {
            p { class: "type-meta", "data-gloss": "wording", "{t.get(Msg::WordingVersionGloss)}" }
        }
        p { class: "pre-wrap", "{current.wording}" }
        h4 { "{t.get(Msg::OfficialConditions)}" } p { class: "pre-wrap", "{conditions}" }
        h4 { "{t.get(Msg::OfficialUncertainty)}" } p { class: "pre-wrap", "{uncertainty}" }
        if !current.premises.is_empty() {
            h4 { "{t.get(Msg::OfficialPremises)}" }
            ul { id: "official-premises", class: "item-list", for premise in &current.premises { li { key: "{premise.claim_id}", {t.get(Msg::PointConditional { state: premise.state.clone(), body: premise.claim.clone() }).into_owned()} } } }
        }
        h4 { "{t.get(Msg::OfficialAgreedBy)}" } ul { id: "official-agreed-by", class: "item-list", for handle in &current.agreed_by { li { "{handle}" } } }
        p { {t.get(Msg::OfficializedBy { h: current.officialized_by.clone(), at: crate::workbench::utc(current.officialized_at_micros, &t) }).into_owned()} }
        p { id: "official-not-verification", "{t.get(Msg::OfficialNotVerification)}" }
        if let Some(line) = &standing.reconsideration { p { id: "official-reconsideration", "{line}" } }
        if let Some(line) = &standing.not_current { p { id: "official-not-current", "{line}" } }
        if let Some(line) = &standing.new_agreement { p { id: "official-new-agreement", "{line}" } }
        if let Some(line) = &standing.no_change { p { id: "official-no-change", "{line}" } }
        if current.topic_version != data.topic_version {
            crate::topic_links::InAppLink { id: "official-impact-link".to_owned(), class: "link-control".to_owned(), href: crate::impact::impact_href(&topic_id), "{t.get(Msg::ReviewImpact)}" }
        }
        if let Some(wording) = data.current_wording_version { if wording != current.wording_version { p { id: "official-wording-fact", {t.get(Msg::WordingDiscussed { w: wording, c: current.wording_version }).into_owned()} } } }
        crate::topic_links::InAppLink { class: "link-control".to_owned(), href: anchor_href("decision"), "{t.get(Msg::OpenDecisionAndConsensus)}" }
        p { id: "official-client-review", "data-client-review": review, "data-past-client-review": past_review, "{review_line}" }
        section { "aria-labelledby": "official-open-points-heading",
            h3 { id: "official-open-points-heading", "{t.get(Msg::OpenPointsHeading)}" }
            p { "{t.get(Msg::OpenPointsIntro)}" }
            if points.is_empty() { p { "{t.get(Msg::NoneRecorded)}" } }
            ul { id: "official-open-points", class: "item-list", for point in points { li { "data-point-kind": point.kind,
                "{point.text} "
                a {
                    class: "link-control",
                    href: crate::topic_links::record_href(&topic_id, crate::form::record_anchor("claim", &point.claim_id)),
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
                            detail_request.set(Some(crate::topic_frame::DetailRequest::new(crate::form::record_anchor("claim", &point.claim_id))));
                        }
                    },
                    "{t.get(Msg::OpenInExploration)}"
                }
            } } }
        }
        if !data.past.is_empty() {
            section { "aria-labelledby": "official-past-heading", h3 { id: "official-past-heading", "{t.get(Msg::PastHeading)}" }
                ol { id: "official-past-versions", class: "item-list", for (index, record) in data.past.iter().enumerate() {
                    li { id: "official-version-{record.official_version}",
                        {t.get(Msg::PastRecord { v: record.official_version, w: record.wording_version, t: record.topic_version, n: replacer(&data, current, index).official_version }).into_owned()}
                        if let Some(line) = reconsidered_line(replacer(&data, current, index), t) { p { "{line}" } }
                        p { class: "pre-wrap", "{record.wording}" }
                        p { {t.get(Msg::PastConditions { c: record.conditions.clone().unwrap_or_else(|| t.get(Msg::NoneStated).into_owned()) }).into_owned()} }
                        p { {t.get(Msg::PastUncertainty { u: record.uncertainty.clone().unwrap_or_else(|| t.get(Msg::NoneStated).into_owned()) }).into_owned()} }
                        if !record.premises.is_empty() { p { "{premises_line(&record.premises, t)}" } }
                        p { {t.get(Msg::PastAgreedBy { list: record.agreed_by.join(", ") }).into_owned()} }
                        p { {t.get(Msg::OfficializedBy { h: record.officialized_by.clone(), at: crate::workbench::utc(record.officialized_at_micros, &t) }).into_owned()} }
                    }
                } }
            }
        }
        if !data.reconsiderations.is_empty() {
            section { "aria-labelledby": "official-reconsiderations-heading",
                h3 { id: "official-reconsiderations-heading", "{t.get(Msg::ReconsiderationsHeading)}" }
                ReconsiderationRecords { prefix: "official", items: data.reconsiderations.clone(), topic_version: data.topic_version }
            }
        }
    }
}

/// Where the current official version stands now; these lines replace the
/// 5.1 topic fact.
struct Standing {
    heading: Msg,
    reconsideration: Option<String>,
    not_current: Option<String>,
    new_agreement: Option<String>,
    no_change: Option<String>,
}

impl Standing {
    fn of(data: &OfficialContentWire, current: &OfficialRecordWire, t: Text) -> Self {
        let find = |number: u64| {
            data.reconsiderations
                .iter()
                .find(|item| item.reconsideration == number)
        };
        let mut standing = Self {
            heading: Msg::StandingCurrent,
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
                standing.heading = Msg::StandingUnderReconsideration;
                standing.reconsideration = Some(
                    t.get(Msg::PastAgreement {
                        a: agreed,
                        r: reconsideration,
                        s: since_topic_version,
                    })
                    .into_owned(),
                );
            }
            Some(OfficialAgreementStateWire::NotCurrent {
                agreed_topic_version,
            }) => {
                standing.not_current = Some(not_current_line(
                    t,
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
                standing.new_agreement = Some(
                    t.get(Msg::NewAgreement {
                        t: current.topic_version,
                        r: number,
                        p: previous,
                    })
                    .into_owned(),
                );
            }
        }
        // Newest first: the last closed reconsideration of this official version.
        standing.no_change = data
            .reconsiderations
            .iter()
            .filter(|item| item.official_version == current.official_version)
            .find(|item| !is_open(item))
            .filter(|item| item.status == ReconsiderationStatusWire::NoChangeNeeded)
            .map(|item| no_change_line(t, item));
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
fn reconsidered_line(replacer: &OfficialRecordWire, t: Text) -> Option<String> {
    replacer.closed_reconsideration.map(|number| {
        t.get(Msg::ReconsideredLine {
            r: number,
            v: replacer.official_version,
            t: replacer.topic_version,
        })
        .into_owned()
    })
}

/// One line of the premises a decision wording was officialized with.
fn premises_line(premises: &[DecisionPremiseWire], t: Text) -> String {
    let claims = premises
        .iter()
        .map(|premise| format!("“{}”", premise.claim))
        .collect::<Vec<_>>()
        .join("; ");
    t.get(Msg::PremisesLine { claims }).into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ideapot_wire::client_relay::ResultRelayCurrencyWire;
    use ideapot_wire::workbench::{ClaimRelationWire, ClaimWire, ObjectionWire};

    fn claim(id: u128, state: &str) -> ClaimWire {
        ClaimWire {
            ai_proposed: false,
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
            schema_version: ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION,
            topic_id: Uuid::from_u128(1),
            title: "Topic".into(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            purpose_change: None,
            profile: Default::default(),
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
            pending_deletions: vec![],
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
    fn Harness(
        data: OfficialContentWire,
        points: Vec<OpenPoint>,
        #[props(default = crate::i18n::UiLocale::En)] locale: crate::i18n::UiLocale,
    ) -> Element {
        use_context_provider(|| locale);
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
        render_data_locale(data, crate::i18n::UiLocale::En)
    }

    pub(crate) fn render_data_locale(
        data: OfficialContentWire,
        locale: crate::i18n::UiLocale,
    ) -> String {
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                data,
                points: open_points(&workbench(), Text::new(locale)),
                locale,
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
    fn the_official_view_glosses_the_wording_version_once() {
        let html = render(true);
        assert_eq!(html.matches("data-gloss=\"wording\"").count(), 1, "{html}");
        assert!(
            html.find("Decision wording v2 · Topic v6").unwrap()
                < html.find("data-gloss=\"wording\"").unwrap(),
            "{html}"
        );
        assert!(!render(false).contains("data-gloss"));
    }

    #[test]
    fn empty_official_content_preserves_the_two_existing_lines() {
        let html = render(false);
        assert!(html.contains("No official content yet"));
        assert!(html.contains("Officialization requires decision consent in the Decision area. Switching views does not publish or commit content."));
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
            "Decision wording v3 is being discussed in the Decision area. The official content is still decision wording v2.",
            "Open decision and consensus", "Unresolved points in this topic",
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
        let link = "<a id=\"official-impact-link\" class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000001/impact\">Review the impact</a>";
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
        assert!(html.contains("<ul id=\"official-premises\" class=\"item-list\">"));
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
            not_current_line(Text::english(), 1, 6)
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
            format!("<a class=\"link-control\" href=\"#decision\">Open decision and consensus</a><p id=\"official-client-review\" data-client-review=\"{review}\">{text} — no client response recorded. Internal agreement and client acceptance are separate.</p><section aria-labelledby=\"official-open-points-heading\">")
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
        let points = open_points(&data, Text::english());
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
        assert_eq!(open_points(&data, Text::english()).len(), 3);
        data.relations[0].kind = "Disputes".into();
        data.relations[0].related_claim_id = Uuid::from_u128(999);
        assert_eq!(
            open_points(&data, Text::english()).len(),
            3,
            "never invent an inaccessible related claim"
        );
    }

    /// Every official standing and the empty record, with user words kept.
    pub(crate) fn catalog_cases() -> Vec<OfficialContentWire> {
        let empty = content(None, vec![]);
        let mut current = content(Some(record(2)), vec![record(1)]);
        current.current.as_mut().unwrap().premises = vec![premise(10, "Recorded premise")];
        current.past[0].premises = vec![premise(10, "Recorded premise")];
        current.past[0].conditions = None;
        current.past[0].uncertainty = Some("Recorded uncertainty".into());
        let mut under = content(Some(record(1)), vec![]);
        under.agreement = Some(OfficialAgreementStateWire::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 7,
        });
        under.reconsiderations = vec![reconsideration(1, 1, ReconsiderationStatusWire::Open)];
        let mut not_current = content(Some(record(1)), vec![]);
        not_current.agreement = Some(OfficialAgreementStateWire::NotCurrent {
            agreed_topic_version: 6,
        });
        let mut new = content(Some(record(2)), vec![record(1)]);
        new.current.as_mut().unwrap().topic_version = 8;
        new.current.as_mut().unwrap().closed_reconsideration = Some(1);
        new.reconsiderations = vec![reconsideration(
            1,
            1,
            ReconsiderationStatusWire::Reofficialized,
        )];
        let mut unchanged = content(Some(record(1)), vec![]);
        unchanged.reconsiderations = vec![reconsideration(
            1,
            1,
            ReconsiderationStatusWire::NoChangeNeeded,
        )];
        let mut undated = unchanged.clone();
        undated.reconsiderations[0].closed_topic_version = None;
        let mut same_wording = current.clone();
        same_wording.current_wording_version = Some(2);
        same_wording.current.as_mut().unwrap().conditions = None;
        same_wording.current.as_mut().unwrap().uncertainty = Some("Recorded uncertainty".into());
        let mut no_wording = same_wording.clone();
        no_wording.current_wording_version = None;
        vec![
            empty,
            current,
            under,
            not_current,
            new,
            unchanged,
            undated,
            same_wording,
            no_wording,
        ]
    }

    #[component]
    fn ReadPartsHarness(
        locale: crate::i18n::UiLocale,
        mode: crate::work_mode::WorkMode,
    ) -> Element {
        rsx! {
            crate::test_support::ModeHarness { locale, mode,
                OfficialReadControl { retry: false, onclick: |_| {} }
                OfficialReadProblem { unavailable: false, onretry: |_| {} }
                OfficialReadProblem { unavailable: true, onretry: |_| {} }
                OfficialLoading {}
            }
        }
    }

    fn draw_read_parts(locale: crate::i18n::UiLocale, mode: crate::work_mode::WorkMode) -> String {
        let mut dom =
            VirtualDom::new_with_props(ReadPartsHarness, ReadPartsHarnessProps { locale, mode });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn classes_are_design(html: &str) -> bool {
        let css = include_str!("../../../style/tailwind.css")
            .split_once("@design-components")
            .expect("DESIGN component block")
            .1;
        html.split(" class=\"").skip(1).all(|attribute| {
            attribute
                .split('"')
                .next()
                .unwrap()
                .split_whitespace()
                .all(|class| {
                    let selector = format!(".{class}");
                    css.match_indices(&selector).any(|(at, _)| {
                        css[at + selector.len()..]
                            .chars()
                            .next()
                            .is_none_or(|next| {
                                !next.is_ascii_alphanumeric() && next != '-' && next != '_'
                            })
                    })
                })
        })
    }

    #[test]
    fn the_official_view_draws_design_classes_and_catalog_text() {
        assert!(!classes_are_design(
            "<p class=\"whitespace-pre-wrap\">old</p>"
        ));
        let production = include_str!("official.rs")
            .split_once("#[cfg(test)]")
            .unwrap()
            .0;
        assert!(production.contains("class: \"section\""));
        assert!(classes_are_design(
            &production.replace("class: \"", " class=\"")
        ));
        for locale in [crate::i18n::UiLocale::En, crate::i18n::UiLocale::Ko] {
            for data in catalog_cases().into_iter().skip(1).take(2) {
                let html = render_data_locale(data, locale);
                assert!(classes_are_design(&html), "{html}");
                assert!(html.contains("class=\"pre-wrap\""), "{html}");
                assert!(html.contains("class=\"link-control\""), "{html}");
                if locale == crate::i18n::UiLocale::Ko {
                    for english in [
                        "Official content records what every related member explicitly agreed to.",
                        "Official version 1 (under reconsideration)",
                        "Official version 2 (current)",
                        "Unresolved points in this topic",
                        "Open in exploration view",
                        "This is the past agreement, recorded at Topic v6.",
                    ] {
                        assert!(!html.contains(english), "{english}: {html}");
                    }
                    assert!(html.contains("공식 내용"), "{html}");
                }
            }
            assert!(classes_are_design(&draw_read_parts(
                locale,
                crate::work_mode::WorkMode::Full
            )));
        }
    }

    #[test]
    fn each_standing_line_reads_from_the_catalog() {
        let cases = catalog_cases();
        for (index, english, korean) in [
            (2, "This is the past agreement, recorded at Topic v6. Reconsideration 1 opened at Topic v7 after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.", "이것은 사안 v6에서 기록한 지난 합의입니다. 기록된 변경 뒤 사안 v7에서 재논의 1이(가) 열렸습니다. 공식 내용은 삭제되지 않고 기록으로 남습니다. 관련 구성원 모두가 다시 동의하고 공식화해야 새 합의가 공식 내용이 됩니다."),
            (3, "Official version 1 is no longer the current agreement: the topic changed after Topic v6 without a change that opens reconsideration. It stays the official content.", "공식 버전 1은(는) 더 이상 현재 합의가 아닙니다. 사안 v6 뒤 재논의를 여는 변경 없이 사안이 바뀌었습니다. 공식 내용으로는 남습니다."),
            (4, "New agreement: officialized at Topic v8 after reconsideration 1 of official version 1.", "새 합의: 공식 버전 1의 재논의 1 뒤 사안 v8에서 공식화했습니다."),
            (5, "Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.", "관련 구성원 모두가 변경 불필요를 확인하여 사안 v8에서 재논의 1을(를) 닫았습니다."),
            (6, "Reconsideration 1: every related member confirmed that no change is needed.", "재논의 1: 관련 구성원 모두가 변경이 필요 없음을 확인했습니다."),
            (1, "Decision wording v3 is being discussed in the Decision area. The official content is still decision wording v2.", "결정 문구 v3이(가) 결정 영역에서 논의 중입니다. 공식 내용은 여전히 결정 문구 v2입니다."),
        ] {
            let en = render_data_locale(cases[index].clone(), crate::i18n::UiLocale::En);
            let ko = render_data_locale(cases[index].clone(), crate::i18n::UiLocale::Ko);
            assert!(en.contains(english), "{english}: {en}");
            assert!(ko.contains(korean), "{korean}: {ko}");
            assert!(!ko.contains(english), "{english}: {ko}");
        }
    }

    #[test]
    fn open_points_name_each_kind_from_the_catalog() {
        for (locale, expected) in [
            (
                crate::i18n::UiLocale::En,
                [
                    "Objection by reviewer to “Claim 1” — under review",
                    "Objection by reviewer to “Claim 1” — unresolved",
                    "Conditional assumption: “Claim 2”",
                    "“Claim 1” disputes “Claim 2” — unresolved",
                ],
            ),
            (
                crate::i18n::UiLocale::Ko,
                [
                    "reviewer의 이의: “Claim 1” — 검토 중",
                    "reviewer의 이의: “Claim 1” — 미해결",
                    "Conditional assumption: “Claim 2”",
                    "“Claim 1”이(가) “Claim 2”와(과) 다툼 — 미해결",
                ],
            ),
        ] {
            let points = open_points(&workbench(), Text::new(locale));
            for text in expected {
                assert!(
                    points.iter().any(|point| point.text == text),
                    "{text}: {points:?}"
                );
            }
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
                    .filter(|point| point.kind == "conditional")
                    .count(),
                3
            );
            assert_eq!(
                points
                    .iter()
                    .filter(|point| point.kind == "dispute")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn no_official_content_names_the_decision_area() {
        for (locale, body) in [
            (crate::i18n::UiLocale::En, "Officialization requires decision consent in the Decision area. Switching views does not publish or commit content."),
            (crate::i18n::UiLocale::Ko, "공식화하려면 결정 영역에서 결정에 동의해야 합니다. 보기를 바꾸어도 내용이 게시되거나 확정되지 않습니다."),
        ] {
            let html = render_data_locale(content(None, vec![]), locale);
            assert!(html.contains(body), "{html}");
        }
    }

    // The same ASCII word boundaries as the screen scanner, not just `(S-`.
    fn surface_code(text: &str) -> bool {
        let bytes = text.as_bytes();
        let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        bytes.windows(4).enumerate().any(|(at, code)| {
            code[0] == b'S'
                && code[1] == b'-'
                && ((code[2] == b'0' && (b'1'..=b'9').contains(&code[3]))
                    || (code[2] == b'1' && (b'0'..=b'2').contains(&code[3])))
                && (at == 0 || !word(bytes[at - 1]))
                && (at + 4 == bytes.len() || !word(bytes[at + 4]))
        })
    }

    #[test]
    fn the_official_view_names_no_surface_code() {
        assert!(surface_code("Open the draft (S-10)"));
        assert!(surface_code("Open S-04"));
        assert!(!surface_code("PS-12, S-13, S-1, S-01_suffix"));
        for locale in [crate::i18n::UiLocale::En, crate::i18n::UiLocale::Ko] {
            for data in catalog_cases() {
                let html = render_data_locale(data, locale);
                assert!(!surface_code(&html), "{html}");
            }
            let no_points = dioxus_ssr::render_element(rsx! {
                Harness { data: content(Some(record(1)), vec![]), points: Vec::new(), locale }
            });
            assert!(
                no_points.contains(Text::new(locale).get(Msg::NoneRecorded).as_ref()),
                "{no_points}"
            );
            assert!(!surface_code(&no_points), "{no_points}");
            let html = draw_read_parts(locale, crate::work_mode::WorkMode::Full);
            assert!(!surface_code(&html), "{html}");
        }
    }

    #[test]
    fn reading_controls_of_the_official_view_stay_in_the_simple_view() {
        for locale in [crate::i18n::UiLocale::En, crate::i18n::UiLocale::Ko] {
            let full = draw_read_parts(locale, crate::work_mode::WorkMode::Full);
            let simple = draw_read_parts(locale, crate::work_mode::WorkMode::Simple);
            for msg in [
                Msg::OfficialReload,
                Msg::OfficialRetry,
                Msg::TopicUnavailableHeading,
                Msg::OfficialLoadFailed,
                Msg::OfficialLoading,
            ] {
                let label = Text::new(locale).get(msg);
                assert!(full.contains(label.as_ref()), "control {label}: {full}");
                assert!(simple.contains(label.as_ref()), "{label}: {simple}");
            }
            assert_eq!(
                simple.matches("data-component=\"action-control\"").count(),
                2,
                "{simple}"
            );
            assert_eq!(
                simple.matches("action-control--secondary").count(),
                2,
                "{simple}"
            );
            assert_eq!(simple.matches("role=\"alert\"").count(), 2, "{simple}");
            assert!(simple.contains("role=\"status\""), "{simple}");
        }
    }

    #[test]
    fn official_english_equals_the_contract_sentences() {
        let t = Text::english();
        for (msg, expected) in [
            (Msg::OfficialReload, "Reload official content"),
            (Msg::OfficialRetry, "Retry official content"),
            (Msg::OfficialLoading, "Loading official content…"),
            (Msg::OfficialLoadFailed, "Official content could not be loaded."),
            (Msg::OfficialNone, "No official content yet"),
            (Msg::OfficialNoneBody, "Officialization requires decision consent in the Decision area. Switching views does not publish or commit content."),
            (Msg::OfficialHeading, "Official content"),
            (Msg::OfficialIntro, "Official content records what every related member explicitly agreed to. Switching views does not publish or commit content."),
            (Msg::OfficialCurrent { v: 2, standing: "record".into() }, "Official version 2 (record)"),
            (Msg::OfficialFacts { w: 2, t: 2 }, "Decision wording v2 · Topic v2"),
            (Msg::StandingCurrent, "current"),
            (Msg::StandingUnderReconsideration, "under reconsideration"),
            (Msg::OfficialConditions, "Conditions"),
            (Msg::OfficialUncertainty, "Uncertainty"),
            (Msg::OfficialPremises, "Premises"),
            (Msg::OfficialAgreedBy, "Agreed by"),
            (Msg::OfficializedBy { h: "record".into(), at: "record".into() }, "Officialized by record · record"),
            (Msg::OfficialNotVerification, "Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open."),
            (Msg::PastAgreement { a: 2, r: 2, s: 2 }, "This is the past agreement, recorded at Topic v2. Reconsideration 2 opened at Topic v2 after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized."),
            (Msg::NewAgreement { t: 2, r: 2, p: 2 }, "New agreement: officialized at Topic v2 after reconsideration 2 of official version 2."),
            (Msg::WordingDiscussed { w: 2, c: 2 }, "Decision wording v2 is being discussed in the Decision area. The official content is still decision wording v2."),
            (Msg::OpenPointsHeading, "Unresolved points in this topic"),
            (Msg::OpenPointsIntro, "These stay open after officialization; officializing does not resolve or verify them."),
            (Msg::NoneRecorded, "None recorded."),
            (Msg::OpenInExploration, "Open in exploration view"),
            (Msg::PointObjection { h: "record".into(), body: "record".into(), status: "record".into() }, "Objection by record to “record” — record"),
            (Msg::ObjectionUnderReview, "under review"),
            (Msg::ObjectionUnresolved, "unresolved"),
            (Msg::PointConditional { state: "record".into(), body: "record".into() }, "record: “record”"),
            (Msg::PointDispute { a: "record".into(), b: "record".into() }, "“record” disputes “record” — unresolved"),
            (Msg::PastHeading, "Past official versions"),
            (Msg::PastRecord { v: 2, w: 2, t: 2, n: 2 }, "Official version 2 · Decision wording v2 · Topic v2 — replaced by official version 2"),
            (Msg::ReconsideredLine { r: 2, v: 2, t: 2 }, "Reconsidered after a recorded change (reconsideration 2); replaced by official version 2 at Topic v2."),
            (Msg::PastConditions { c: "record".into() }, "Conditions: record"),
            (Msg::PastUncertainty { u: "record".into() }, "Uncertainty: record"),
            (Msg::PremisesLine { claims: "record".into() }, "Premises: record"),
            (Msg::PastAgreedBy { list: "record".into() }, "Agreed by: record"),
            (Msg::ReconsiderationsHeading, "Reconsiderations"),
            (Msg::NotCurrentLine { v: 2, t: 2 }, "Official version 2 is no longer the current agreement: the topic changed after Topic v2 without a change that opens reconsideration. It stays the official content."),
            (Msg::ClosedReofficialized { r: 2, n: 2 }, "Reconsideration 2 closed when the decision was officialized again as official version 2."),
            (Msg::ClosedReofficializedPlain { r: 2 }, "Reconsideration 2 closed when the decision was officialized again."),
            (Msg::NoChangeClosedAt { r: 2, t: 2 }, "Reconsideration 2 closed at Topic v2: every related member confirmed that no change is needed."),
            (Msg::OfficialNoChangeClosed { r: 2 }, "Reconsideration 2: every related member confirmed that no change is needed."),
            (Msg::NoneStated, "None stated"),
            (Msg::UtcSuffix, " UTC"),
            (Msg::OpenDecisionAndConsensus, "Open decision and consensus"),
            (Msg::TopicUnavailableHeading, "Topic unavailable"),
        ] {
            assert_eq!(t.get(msg.clone()), expected, "{msg:?}");
        }
    }
}
