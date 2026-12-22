// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The topic's four screens (overview, evidence and claims, understanding and
//! stance, decision) and their shared header, rendered the way the server
//! renders them: the summary keeps every server section, an inaccessible
//! citation is a count without a name, the "Record a claim" form is hidden
//! rather than unmounted, and the evidence a judgment relies on is a closed
//! disclosure below a summary that already says what must be seen.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{
    ClaimRelationWire, ClaimReviewWire, ClaimWire, MaterialCitationWire, SummaryItemWire,
    SummarySectionCode as Code, SummarySectionWire, TopicWorkbenchWire,
};
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionLinkWire,
    AttentionListWire, AttentionScreenWire, NotificationDeliveryWire, NotificationSettingsWire,
    UiLocale,
};

use crate::claim_record::{ClaimRecord, ClaimsSection};
use crate::context_header::{
    ContentView, ContextHeader, Freshness, HeaderFacts, PurposeChange, TopicContext,
};
use crate::context_summary::ContextSummary;
use crate::form::record_anchor;
use crate::i18n::Msg;
use crate::test_support::{provide_frame, render_topic_area, FrameReads, TopicArea, TopicRender};
use crate::topic_frame::{TopicFrameState, WorkbenchResult, WorkbenchSnapshot};
use crate::workspace_nav::Area;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn claim(id: u128, state: &str, body: &str) -> ClaimWire {
    ClaimWire {
        ai_proposed: false,
        claim_id: Uuid::from_u128(id),
        version: 1,
        body: body.into(),
        form: "Assertion".into(),
        state: state.into(),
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
        objections: vec![],
    }
}

fn item(text: &str, claims: &[u128]) -> SummaryItemWire {
    SummaryItemWire {
        text: text.into(),
        claim_ids: claims.iter().map(|id| Uuid::from_u128(*id)).collect(),
    }
}

/// The English title the server's section code renders as.
fn english_title(code: Code) -> String {
    crate::i18n::Text::new(UiLocale::En)
        .get(crate::context_summary::title_msg(code))
        .into_owned()
}

fn section(code: Code, items: Vec<SummaryItemWire>) -> SummarySectionWire {
    SummarySectionWire {
        section: code,
        items,
    }
}

/// The server's six sections for the E2 fixture: a judgment that depends on an
/// unverified conditional assumption, a conditional assumption and an if
/// premise (each with its condition), an uncertainty, an unresolved dispute and
/// the access limit of a citation of someone else's Only-me material.
fn e2_summary() -> Vec<SummarySectionWire> {
    vec![
        section(Code::Purpose, vec![item("Ship the pilot", &[])]),
        section(
            Code::Judgments,
            vec![item(
                "Claim 1 — Verified fact; depends on an unverified conditional assumption: Claim 2 [Conditional assumption]; condition: audit first",
                &[1, 2],
            )],
        ),
        section(Code::Evidence, vec![]),
        section(
            Code::Conditions,
            vec![
                item(
                    "Claim 2 — Conditional assumption (unverified); condition: audit first",
                    &[2],
                ),
                item(
                    "Claim 3 — If premise (not adopted as true); condition: none recorded",
                    &[3],
                ),
            ],
        ),
        section(
            Code::Disagreements,
            vec![
                item("Claim 4 — Uncertainty", &[4]),
                item("Claim 1 disputes Claim 4 — unresolved", &[1, 4]),
                item(
                    "1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal",
                    &[],
                ),
            ],
        ),
        section(
            Code::NextActions,
            vec![item("Review conditional assumption: Claim 2", &[2])],
        ),
    ]
}

fn wire(claims: Vec<ClaimWire>, summary: Vec<SummarySectionWire>) -> TopicWorkbenchWire {
    TopicWorkbenchWire {
        schema_version: ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION,
        topic_id: topic(),
        title: "Pilot evidence".into(),
        purpose: "Ship the pilot".into(),
        purpose_version: 2,
        purpose_change: None,
        profile: Default::default(),
        topic_version: 5,
        read_at_micros: 0,
        related_members: vec![],
        invariants: vec![],
        materials: vec![],
        claims,
        relations: vec![],
        summary,
        inaccessible_evidence_count: 0,
        client_statements: vec![],
        pending_deletions: vec![],
    }
}

pub(crate) fn e2_wire() -> TopicWorkbenchWire {
    let mut cites_private = claim(2, "Conditional assumption", "Claim 2");
    cites_private.condition = Some("audit first".into());
    cites_private.inaccessible_evidence_count = 1;
    let mut data = wire(
        vec![
            claim(1, "Verified fact", "Claim 1"),
            cites_private,
            claim(3, "If premise", "Claim 3"),
            claim(4, "Uncertainty", "Claim 4"),
        ],
        e2_summary(),
    );
    data.relations = vec![ClaimRelationWire {
        claim_id: Uuid::from_u128(1),
        related_claim_id: Uuid::from_u128(4),
        kind: "Disputes".into(),
        status: "unresolved".into(),
    }];
    data.inaccessible_evidence_count = 1;
    data
}

fn render<P: Clone + PartialEq + 'static>(root: fn(P) -> Element, props: P) -> String {
    let mut vdom = VirtualDom::new_with_props(root, props);
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

fn provide_live() {
    use_context_provider(|| crate::live_updates::LiveState {
        notification: Signal::new(None),
        epoch: Signal::new(0),
        applied: Signal::new(None),
    });
}

fn at(html: &str, needle: &str) -> usize {
    html.find(needle)
        .unwrap_or_else(|| panic!("{needle:?} missing in {html}"))
}

// ── Summary ────────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct SummaryProps {
    data: TopicWorkbenchWire,
    current: Area,
    related_members: bool,
    locale: UiLocale,
}

#[component]
fn SummaryHarness(props: SummaryProps) -> Element {
    use_context_provider(|| props.locale);
    rsx! {
        ContextSummary {
            data: Rc::new(props.data.clone()),
            current: props.current,
            related_members: props.related_members,
        }
    }
}

fn render_summary(
    data: TopicWorkbenchWire,
    current: Area,
    related: bool,
    locale: UiLocale,
) -> String {
    render(
        SummaryHarness,
        SummaryProps {
            data,
            current,
            related_members: related,
            locale,
        },
    )
}

#[test]
fn the_summary_keeps_every_server_section_and_item() {
    let data = e2_wire();
    let id = topic();
    let sections = data.summary.clone();
    for area in [Area::Overview, Area::Evidence] {
        let html = render_summary(data.clone(), area, false, UiLocale::En);
        for section in &sections {
            assert!(
                html.contains(&format!(">{}</h3>", english_title(section.section))),
                "{html}"
            );
            for item in &section.items {
                assert!(
                    html.contains(&format!(">{}</p>", item.text)),
                    "{}: {html}",
                    item.text
                );
            }
        }
        // Disagreement, condition, uncertainty and the access limit are all
        // in the summary, with their wording.
        for sentence in [
            "Claim 1 disputes Claim 4 — unresolved",
            "condition: audit first",
            "Claim 4 — Uncertainty",
            "1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal",
        ] {
            assert!(html.contains(sentence), "{sentence}: {html}");
        }
        // Each item's claims link to the claim's record on the evidence screen
        // (a bare fragment on that screen itself).
        let claims_link = |claim: u128| {
            if area == Area::Evidence {
                format!(
                    "href=\"#{}\"",
                    record_anchor("claim", &Uuid::from_u128(claim))
                )
            } else {
                format!(
                    "href=\"/topics/{id}/evidence#{}\"",
                    record_anchor("claim", &Uuid::from_u128(claim))
                )
            }
        };
        for claim in 1..=4 {
            assert!(html.contains(&claims_link(claim)), "claim {claim}: {html}");
        }
        assert!(html.contains(">View claim: Claim 4</a>"), "{html}");
        // The order of the sections is the server's.
        let positions: Vec<usize> = sections
            .iter()
            .map(|section| at(&html, &format!(">{}</h3>", english_title(section.section))))
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    }
}

#[test]
fn an_empty_topic_shows_one_empty_state_in_place_of_the_empty_sections() {
    let empty = wire(
        vec![],
        vec![
            section(Code::Purpose, vec![item("Ship the pilot", &[])]),
            section(Code::Judgments, vec![]),
            section(Code::Evidence, vec![]),
            section(Code::Conditions, vec![]),
            section(Code::Disagreements, vec![]),
            section(Code::NextActions, vec![]),
        ],
    );
    let html = render_summary(empty, Area::Overview, false, UiLocale::En);
    assert_eq!(
        html.matches("No evidence or claims yet.").count(),
        1,
        "{html}"
    );
    assert!(!html.contains("None yet"), "{html}");
    // The purpose and the next actions stay: what to do now is the list at
    // the top of the overview (12.25: the summary has no fixed actions).
    assert!(
        html.contains("Ship the pilot")
            && html.contains(">What to do now is the list at the top of this page.</p>"),
        "{html}"
    );
    // Positive control: one item in a section brings its sections back.
    let mut one = wire(
        vec![claim(1, "Uncertainty", "Claim 1")],
        vec![
            section(Code::Purpose, vec![item("Ship the pilot", &[])]),
            section(Code::Judgments, vec![]),
            section(Code::Evidence, vec![]),
            section(Code::Conditions, vec![]),
            section(
                Code::Disagreements,
                vec![item("Claim 1 — Uncertainty", &[1])],
            ),
            section(Code::NextActions, vec![]),
        ],
    );
    let html = render_summary(one.clone(), Area::Overview, false, UiLocale::En);
    assert!(!html.contains("No evidence or claims yet."), "{html}");
    assert!(html.contains(">Current judgments</h3>"), "{html}");
    one.summary.clear();
    let html = render_summary(one, Area::Overview, false, UiLocale::En);
    assert!(html.contains("Current context"), "{html}");
}

#[test]
fn the_overview_summary_adds_the_related_members_and_their_links_only_there() {
    let mut data = e2_wire();
    data.related_members = vec![ideapot_wire::workbench::RelatedMemberWire {
        handle: "reviewer".into(),
        reason: "Owns the pilot".into(),
    }];
    let html = render_summary(data.clone(), Area::Overview, true, UiLocale::En);
    assert!(html.contains("Related members"), "{html}");
    assert!(html.contains("reviewer: Owns the pilot"), "{html}");
    assert!(
        html.contains("id=\"participation-scope-link\"")
            && html.contains(">Participation scope and objections</a>"),
        "{html}"
    );
    assert!(html.contains(">Settings</a>"), "{html}");
    // The surface code no longer shows.
    assert!(!html.contains("(S-0"), "{html}");
    // Positive control: the evidence screen's summary has none of it.
    let html = render_summary(data, Area::Evidence, false, UiLocale::En);
    assert!(!html.contains("Related members") && !html.contains("participation-scope-link"));
}

// ── Open objections in the summary ─────────────────────────────────────────

fn objection(
    id: u128,
    status: &str,
    raised_by: &str,
    inaccessible: u32,
) -> ideapot_wire::workbench::ObjectionWire {
    ideapot_wire::workbench::ObjectionWire {
        objection_id: Uuid::from_u128(id),
        version: 1,
        status: status.into(),
        raised_by: raised_by.into(),
        raised_at_micros: 0,
        cited_evidence: None,
        inaccessible_evidence_count: inaccessible,
        reason: format!("Objection reason {id}"),
        positions: vec![],
        resolutions: vec![],
        correction: None,
    }
}

/// The disagreements section of a rendered summary, up to the next actions.
fn disagreements(html: &str, locale: UiLocale) -> &str {
    let t = crate::i18n::Text::new(locale);
    let start = at(
        html,
        &format!(
            ">{}</h3>",
            t.get(crate::i18n::Msg::SummaryTitleDisagreements)
        ),
    );
    let end = at(
        html,
        &format!(">{}</h3>", t.get(crate::i18n::Msg::SummaryTitleNextActions)),
    );
    &html[start..end]
}

/// The open objections find their section by its code, so the application's
/// summary really emits exactly one disagreements section.
#[tokio::test(flavor = "current_thread")]
async fn the_server_summary_emits_one_disagreements_section() {
    use ideapot_application::testkit::commit_memory::MemoryCommitPort;
    use ideapot_application::testkit::determinism_fakes::{FakeClock, FakeId};
    use ideapot_application::{
        handle_open_topic, Actor, ActorKind, IdPort, OpenTopicRequest, Principal,
        TopicWorkbenchService,
    };
    use std::sync::Arc;

    let store = Arc::new(MemoryCommitPort::default());
    let ids = FakeId::new(1, 1000);
    let clock = Arc::new(FakeClock::new(1_700_000_000_000));
    let owner = Uuid::from_u128(1);
    store.set_handle(owner, "owner");
    let principal = Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: owner.to_string(),
        },
    };
    let topic = handle_open_topic(
        store.as_ref(),
        &ids,
        clock.as_ref(),
        &principal,
        OpenTopicRequest {
            command_id: ids.next_uuid(),
            title: "Topic A".into(),
            purpose: "Initial purpose".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let view = TopicWorkbenchService::new(store.clone(), store.clone(), store.clone(), clock)
        .read(owner, topic)
        .await
        .unwrap();
    let codes: Vec<Code> = view.summary.iter().map(|section| section.section).collect();
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == Code::Disagreements)
            .count(),
        1,
        "{codes:?}"
    );
}

#[test]
fn open_objections_join_the_disagreements_section_with_their_claim_link() {
    let mut data = e2_wire();
    data.claims[0].objections = vec![objection(40, "Reviewing", "tracer_observer", 0)];
    data.claims[3].objections = vec![objection(41, "Unresolved", "reviewer", 0)];
    let id = topic();
    for area in [Area::Overview, Area::Decision] {
        let html = render_summary(data.clone(), area, false, UiLocale::En);
        let section = disagreements(&html, UiLocale::En);
        let reviewing = ">Objection by tracer_observer to “Claim 1” — under review</p>";
        let unresolved = ">Objection by reviewer to “Claim 4” — unresolved</p>";
        // After the server's items, in the server's claim order.
        let last_server_item = at(
            section,
            ">1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal</p>",
        );
        assert!(last_server_item < at(section, reviewing), "{section}");
        assert!(
            at(section, reviewing) < at(section, unresolved),
            "{section}"
        );
        // Each line links to its claim's record by the pseudonym.
        let claim_href = |claim: u128| {
            let anchor = record_anchor("claim", &Uuid::from_u128(claim));
            if area == Area::Decision {
                format!("href=\"#{anchor}\"")
            } else {
                format!("href=\"/topics/{id}/evidence#{anchor}\"")
            }
        };
        for (line, claim, title) in [(reviewing, 1, "Claim 1"), (unresolved, 4, "Claim 4")] {
            let after = &section[at(section, line) + line.len()..];
            let link = &after[..at(after, "</a>")];
            assert!(link.contains(&claim_href(claim)), "{link}");
            assert!(link.ends_with(&format!(">View claim: {title}")), "{link}");
        }
        // The reason stays on the claim's record, and no record id is on the page.
        assert!(!html.contains("Objection reason"), "{html}");
        for record in [1u128, 4, 40, 41] {
            assert!(
                !html.contains(&Uuid::from_u128(record).to_string()),
                "{record}: {html}"
            );
        }
        assert!(!section.contains("None yet"), "{section}");
    }
    // The same lines in Korean are catalog text (the section titles too).
    let html = render_summary(data, Area::Overview, false, UiLocale::Ko);
    let section = disagreements(&html, UiLocale::Ko);
    assert!(
        section.contains(">tracer_observer의 이의: “Claim 1” — 검토 중</p>"),
        "{section}"
    );
    assert!(
        section.contains(">reviewer의 이의: “Claim 4” — 미해결</p>"),
        "{section}"
    );
}

#[test]
fn an_objection_citing_evidence_the_viewer_cannot_access_is_only_counted() {
    let mut data = e2_wire();
    data.claims.push(claim(
        5,
        "Uncertainty",
        "Hidden claim body that cites the private file",
    ));
    data.claims[4].objections = vec![objection(50, "Reviewing", "tracer_owner", 1)];
    for area in [Area::Overview, Area::Decision] {
        let html = render_summary(data.clone(), area, false, UiLocale::En);
        let section = disagreements(&html, UiLocale::En);
        assert_eq!(
            section
                .matches(">1 open objection(s) cite evidence you cannot access.</p>")
                .count(),
            1,
            "{section}"
        );
        // Neither who raised it, nor the claim, nor the reason, nor a link.
        for hidden in [
            "tracer_owner",
            "Hidden claim body",
            "Objection reason",
            "Objection by",
        ] {
            assert!(!html.contains(hidden), "{hidden}: {html}");
        }
        assert!(
            !html.contains(&record_anchor("claim", &Uuid::from_u128(5))),
            "{html}"
        );
    }
    // Two of them are counted together.
    data.claims[4]
        .objections
        .push(objection(51, "Unresolved", "tracer_owner", 1));
    let html = render_summary(data.clone(), Area::Overview, false, UiLocale::En);
    assert!(
        disagreements(&html, UiLocale::En)
            .contains(">2 open objection(s) cite evidence you cannot access.</p>"),
        "{html}"
    );
    assert!(!html.contains(">1 open objection(s)"), "{html}");
    let html = render_summary(data.clone(), Area::Overview, false, UiLocale::Ko);
    assert!(
        disagreements(&html, UiLocale::Ko)
            .contains(">접근할 수 없는 근거를 인용한 열린 이의가 2개 있습니다.</p>"),
        "{html}"
    );
    // Positive control: the raiser, who can access the evidence, sees the
    // ordinary lines and no count.
    for objection in &mut data.claims[4].objections {
        objection.inaccessible_evidence_count = 0;
    }
    let html = render_summary(data, Area::Overview, false, UiLocale::En);
    let section = disagreements(&html, UiLocale::En);
    assert!(
        section.contains(
            ">Objection by tracer_owner to “Hidden claim body that cites the private file” — under review</p>"
        ),
        "{section}"
    );
    assert!(
        !section.contains("cite evidence you cannot access"),
        "{section}"
    );
}

#[test]
fn settled_objections_stay_out_of_the_summary() {
    let mut data = e2_wire();
    data.claims[0].objections = vec![
        objection(40, "Accepted", "tracer_observer", 0),
        objection(41, "Rejected", "tracer_observer", 0),
        objection(42, "Rejected", "tracer_owner", 1),
    ];
    let html = render_summary(data.clone(), Area::Overview, false, UiLocale::En);
    assert!(!html.contains("Objection by"), "{html}");
    assert!(!html.contains("cite evidence you cannot access"), "{html}");
    // The server's items are as they were.
    assert!(
        disagreements(&html, UiLocale::En).contains(">Claim 1 disputes Claim 4 — unresolved</p>"),
        "{html}"
    );
    // Positive control: one still under review is shown.
    data.claims[0].objections[1].status = "Reviewing".into();
    let html = render_summary(data, Area::Overview, false, UiLocale::En);
    assert_eq!(html.matches("Objection by").count(), 1, "{html}");
    assert!(
        html.contains(">Objection by tracer_observer to “Claim 1” — under review</p>"),
        "{html}"
    );
}

#[test]
fn open_objections_keep_the_summary_from_reading_empty() {
    let empty_sections = || {
        vec![
            section(Code::Purpose, vec![item("Ship the pilot", &[])]),
            section(Code::Judgments, vec![]),
            section(Code::Evidence, vec![]),
            section(Code::Conditions, vec![]),
            section(Code::Disagreements, vec![]),
            section(Code::NextActions, vec![]),
        ]
    };
    let mut data = wire(vec![claim(1, "Uncertainty", "Claim 1")], empty_sections());
    data.claims[0].objections = vec![objection(40, "Reviewing", "tracer_observer", 0)];
    let html = render_summary(data.clone(), Area::Overview, false, UiLocale::En);
    let section = disagreements(&html, UiLocale::En);
    assert!(
        section.contains(">Objection by tracer_observer to “Claim 1” — under review</p>"),
        "{section}"
    );
    assert!(!section.contains("None yet"), "{section}");
    assert!(
        !html.contains("The summary has no judgments, conditions or disagreements yet."),
        "{html}"
    );
    assert!(!html.contains("No evidence or claims yet."), "{html}");
    // A counted one alone keeps it from reading empty too.
    data.claims[0].objections = vec![objection(40, "Unresolved", "tracer_owner", 1)];
    let html = render_summary(data.clone(), Area::Overview, false, UiLocale::En);
    let section = disagreements(&html, UiLocale::En);
    assert!(
        section.contains(">1 open objection(s) cite evidence you cannot access.</p>"),
        "{section}"
    );
    assert!(!section.contains("None yet"), "{section}");
    assert!(
        !html.contains("The summary has no judgments, conditions or disagreements yet."),
        "{html}"
    );
    // Positive control: without the objection the summary reads empty again.
    data.claims[0].objections.clear();
    let html = render_summary(data, Area::Overview, false, UiLocale::En);
    assert_eq!(
        html.matches("The summary has no judgments, conditions or disagreements yet.")
            .count(),
        1,
        "{html}"
    );
    assert!(!html.contains(">Disagreements and limits</h3>"), "{html}");
}

// ── Claim records ──────────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct RecordProps {
    data: TopicWorkbenchWire,
    claim: ClaimWire,
    current: Area,
    locale: UiLocale,
}

#[component]
fn RecordHarness(props: RecordProps) -> Element {
    use_context_provider(|| props.locale);
    provide_live();
    let selected = use_signal(|| None::<Uuid>);
    rsx! {
        ul {
            ClaimRecord {
                data: Rc::new(props.data.clone()),
                claim: props.claim.clone(),
                current: props.current,
                readonly: true,
                reload: 0,
                selected_objection: selected,
            }
        }
    }
}

fn render_record(
    data: TopicWorkbenchWire,
    claim: ClaimWire,
    current: Area,
    locale: UiLocale,
) -> String {
    render(
        RecordHarness,
        RecordProps {
            data,
            claim,
            current,
            locale,
        },
    )
}

fn material(id: u128, title: &str) -> ideapot_wire::workbench::MaterialWire {
    ideapot_wire::workbench::MaterialWire {
        material_id: Uuid::from_u128(id),
        title: title.into(),
        contributor: "owner".into(),
        registered_at_micros: 0,
        version: 1,
        audience: "Topic members".into(),
        can_share: false,
        can_revise: false,
        versions: vec![],
        original_location: String::new(),
        source_revision: String::new(),
        authored_at_micros: None,
        channel: "Markdown".into(),
        digest: None,
        size_bytes: None,
        extraction: None,
        extraction_reason: None,
        has_original: false,
        unconfirmed: false,
        offline: None,
        excluded: false,
        can_withdraw: false,
        can_report_access_lost: false,
        can_request_deletion: false,
        withdrawal: None,
        access_losses: vec![],
        online: None,
    }
}

#[test]
fn claim_record_keeps_state_condition_and_limits_outside_the_disclosure() {
    let mut claim = claim(1, "Conditional assumption", "Cache rebuilds are cheap");
    claim.inaccessible_evidence_count = 2;
    claim.private_material_revisions = vec![ideapot_wire::workbench::PrivateMaterialRevisionWire {
        previous_version: 1,
        current_version: 2,
        cause: ideapot_wire::workbench::ChangeCauseWire {
            kind: "Revised".into(),
            target: ideapot_wire::workbench::ChangeTargetWire::Material {
                id: Uuid::from_u128(9),
            },
            event_id: Uuid::from_u128(10),
        },
    }];
    claim.review_history = vec![ClaimReviewWire {
        previous_state: None,
        state: "Conditional assumption".into(),
        reviewer: "reviewer".into(),
        recorded_at_micros: 0,
        result: None,
        condition: None,
    }];
    let data = wire(vec![claim.clone()], vec![]);
    let html = render_record(data, claim, Area::Evidence, UiLocale::En);
    let details = at(&html, "<details");
    for outside in [
        "Conditional assumption · Assertion · Contributor: owner",
        "Condition: Unknown",
        "Valid scope: Unknown",
        "Cited material revised: v1 → v2 (your Only-me material) — review needed",
        "2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal",
    ] {
        let place = at(&html, outside);
        assert!(place < details, "{outside} must stay outside the disclosure: {html}");
    }
    // Only the history is folded: the review entry is inside the disclosure.
    let disclosure = &html[details..];
    assert!(
        disclosure.contains("data-component=\"detail-disclosure\"")
            || html[details..].contains("detail-disclosure"),
        "{html}"
    );
    let entry = at(&html, "Recorded → Conditional assumption · reviewer");
    assert!(entry > details, "{html}");
    assert!(html.contains("Review history"), "{html}");
}

#[test]
fn an_inaccessible_citation_is_a_count_without_a_name() {
    let mut cites = claim(1, "Verified fact", "Claim 1");
    cites.evidence = vec![
        MaterialCitationWire {
            material_id: Uuid::from_u128(30),
            version: 1,
        },
        // The private material is not in the viewer's read.
        MaterialCitationWire {
            material_id: Uuid::from_u128(31),
            version: 1,
        },
    ];
    cites.inaccessible_evidence_count = 1;
    let mut data = wire(vec![cites.clone()], vec![]);
    data.materials = vec![material(30, "Public memo")];
    let html = render_record(data, cites.clone(), Area::Evidence, UiLocale::En);
    assert!(!html.contains("Only-me secret"), "{html}");
    // Positive control: the owner's read holds that material, and then the
    // same citation names it.
    let mut owner_data = wire(vec![cites.clone()], vec![]);
    owner_data.materials = vec![material(30, "Public memo"), material(31, "Only-me secret")];
    let mut owner_claim = cites.clone();
    owner_claim.inaccessible_evidence_count = 0;
    let owner_html = render_record(owner_data, owner_claim, Area::Evidence, UiLocale::En);
    assert!(
        owner_html.contains(">Only-me secret v1</a>"),
        "{owner_html}"
    );
    assert!(
        html.contains("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"),
        "{html}"
    );
    // Positive control: the accessible citation names its material.
    assert!(html.contains(">Public memo v1</a>"), "{html}");
    assert!(!html.contains(&Uuid::from_u128(31).to_string()), "{html}");
}

// ── Claims section ─────────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct ClaimsProps {
    data: TopicWorkbenchWire,
    locale: UiLocale,
}

#[component]
fn ClaimsHarness(props: ClaimsProps) -> Element {
    use_context_provider(|| props.locale);
    provide_live();
    let claim_form = provide_frame(&props.data).claim_form;
    let selected = use_signal(|| None::<Uuid>);
    rsx! {
        ClaimsSection {
            data: Rc::new(props.data.clone()),
            reload: 0,
            selected_objection: selected,
            claim_form,
            show_list: true,
            material_gloss: !props.data.materials.is_empty(),
        }
    }
}

#[test]
fn the_claims_section_carries_the_one_material_gloss_before_its_form() {
    let mut data = e2_wire();
    assert!(data.materials.is_empty());
    data.materials = vec![crate::form::tests::fixtures::material(1, "Cited brief", 2)];
    let html = render(
        ClaimsHarness,
        ClaimsProps {
            data,
            locale: UiLocale::En,
        },
    );
    assert_eq!(html.matches("data-gloss=\"material\"").count(), 1, "{html}");
    assert!(
        at(&html, "data-gloss=\"material\"") < at(&html, "id=\"record-claim-form\""),
        "{html}"
    );
    assert!(
        at(&html, "data-gloss=\"material\"") < at(&html, "Cited brief v2"),
        "{html}"
    );
}

#[test]
fn the_claims_section_has_no_material_gloss_without_materials() {
    let data = e2_wire();
    assert!(data.materials.is_empty());
    let html = render(
        ClaimsHarness,
        ClaimsProps {
            data,
            locale: UiLocale::En,
        },
    );
    assert!(!html.contains("data-gloss"), "{html}");
}

#[test]
fn record_claim_opens_in_place_and_keeps_its_draft() {
    let data = e2_wire();
    let html = render(
        ClaimsHarness,
        ClaimsProps {
            data,
            locale: UiLocale::En,
        },
    );
    // The toggle names what it opens and says it is closed.
    let toggle = &html[at(&html, "id=\"record-claim-toggle\"")..];
    let toggle = &toggle[..toggle.find('>').unwrap()];
    assert!(toggle.contains("aria-expanded=\"false\""), "{toggle}");
    assert!(
        toggle.contains("aria-controls=\"record-claim-form\""),
        "{toggle}"
    );
    assert!(html.contains(">Record a claim</button>"), "{html}");
    // The form is in the page, hidden (not unmounted), so closing keeps its
    // draft; its submit button has another name than the toggle.
    let region = &html[at(&html, "id=\"record-claim-form\"")..];
    let region_tag = &region[..region.find('>').unwrap()];
    assert!(region_tag.contains("hidden"), "{region_tag}");
    assert!(region.contains("aria-label=\"Record claim\""), "{region}");
    assert!(region.contains(">Record claim</button>"), "{region}");
    assert!(region.contains("id=\"record-claim-close\""), "{region}");
    // The form is the shared-convention form: no browser-side validation, a
    // submit button of its own, and no success sentence before a commit.
    let form_tag = &region[at(region, "<form")..];
    let form_tag = &form_tag[..form_tag.find('>').unwrap()];
    assert!(form_tag.contains("novalidate"), "{form_tag}");
    assert!(
        region.contains("<button id=\"record-claim-submit\""),
        "{region}"
    );
    assert!(!html.contains("record-claim-outcome"), "{html}");
    // A claim record can take the focus a new record is moved to.
    let record = &html[at(&html, "data-component=\"claim-record\"")..];
    let record_open = &html[..at(&html, "data-component=\"claim-record\"")];
    let record_open = &record_open[record_open.rfind("<li").unwrap()..];
    assert!(record_open.contains("tabindex=\"-1\""), "{record_open}");
    assert!(record_open.contains("id=\"claim-"), "{record_open}");
    assert!(!record.is_empty());
    // The list follows the form.
    assert!(at(&html, "id=\"record-claim-form\"") < at(&html, "data-component=\"claim-record\""));
}

thread_local! {
    /// The frame-owned state and the switch a leave test reaches from outside.
    static LEAVE_HANDLES: std::cell::RefCell<Option<(crate::claim_form::ClaimFormState, Signal<bool>)>> =
        const { std::cell::RefCell::new(None) };
}

#[component]
fn LeaveHarness(props: ClaimsProps) -> Element {
    use_context_provider(|| props.locale);
    provide_live();
    let claim_form = provide_frame(&props.data).claim_form;
    let show = use_signal(|| true);
    LEAVE_HANDLES.with(|handles| *handles.borrow_mut() = Some((claim_form, show)));
    rsx! {
        if show() {
            ClaimsSection {
                data: Rc::new(props.data.clone()),
                reload: 0,
                selected_objection: Signal::new(None),
                claim_form,
                show_list: true,
            }
        }
    }
}

#[test]
fn leaving_the_screen_ends_a_pending_focus_and_the_success_line_but_keeps_the_draft() {
    let mut vdom = VirtualDom::new_with_props(
        LeaveHarness,
        ClaimsProps {
            data: e2_wire(),
            locale: UiLocale::En,
        },
    );
    vdom.rebuild_in_place();
    let (state, show) = LEAVE_HANDLES
        .with(|handles| handles.borrow_mut().take())
        .expect("the harness stored its handles");
    let landing = crate::form::Landing::Claim {
        id: Uuid::from_u128(0xabc),
        past: None,
    };
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let (mut model, mut on_demand) = (state.model, state.on_demand);
        model.write().draft.body = "Typed before leaving".into();
        on_demand.write().committed(landing.clone());
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    // Still on the screen: the wait stands (the claim is not in this read).
    assert_eq!(state.on_demand.peek().focus_pending, Some(landing));
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let mut show = show;
        show.set(false);
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    let after = state.on_demand.peek().clone();
    assert_eq!(after.focus_pending, None, "the wait ends with the screen");
    assert!(!after.recorded, "the success line ends with the screen");
    assert_eq!(state.model.peek().draft.body, "Typed before leaving");
}

// ── The other authoring forms keep their state on the frame ────────────────

type FrameHandles = (TopicFrameState, Signal<bool>);

thread_local! {
    static FORM_HANDLES: std::cell::RefCell<Option<FrameHandles>> =
        const { std::cell::RefCell::new(None) };
}

#[component]
fn FormsHarness(props: ClaimsProps) -> Element {
    use_context_provider(|| props.locale);
    provide_live();
    let frame = provide_frame(&props.data);
    let show = use_signal(|| true);
    FORM_HANDLES.with(|handles| *handles.borrow_mut() = Some((frame.clone(), show)));
    rsx! {
        if show() {
            ClaimsSection {
                data: Rc::new(props.data.clone()),
                reload: 0,
                selected_objection: Signal::new(None),
                claim_form: frame.claim_form,
                show_list: true,
            }
        }
    }
}

fn mount_forms() -> (VirtualDom, TopicFrameState, Signal<bool>) {
    let mut vdom = VirtualDom::new_with_props(
        FormsHarness,
        ClaimsProps {
            data: e2_wire(),
            locale: UiLocale::En,
        },
    );
    vdom.rebuild_in_place();
    let (frame, show) = FORM_HANDLES
        .with(|handles| handles.borrow_mut().take())
        .expect("the harness stored its handles");
    (vdom, frame, show)
}

fn set_shown(vdom: &mut VirtualDom, show: Signal<bool>, on: bool) {
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let mut show = show;
        show.set(on);
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
}

#[test]
fn the_frame_keeps_each_forms_state_by_target_and_reset_clears_them_all() {
    let (mut vdom, frame, show) = mount_forms();
    let (one, two) = (Uuid::from_u128(1), Uuid::from_u128(2));
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        // A review draft of claim 1 and an objection draft of claim 2: each is
        // its own state, by target.
        let reviews = frame.workbench_forms.review;
        let mut review = reviews.slot(one).model;
        review.write().following = false;
        review.write().draft.result = "Typed review".into();
        let raises = frame.workbench_forms.raise;
        let mut raise = raises.slot(two).model;
        raise.write().following = false;
        raise.write().draft.reason = "Typed reason".into();
        let mut unknown_status = reviews.slot(one).model;
        unknown_status.write().status = Some(crate::form::FormStatus::Unknown);
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    let html = dioxus_ssr::render(&vdom);
    assert!(html.contains("value=\"Typed review\""), "{html}");
    assert!(html.contains("value=\"Typed reason\""), "{html}");
    assert_eq!(html.matches("value=\"Typed review\"").count(), 1, "{html}");

    // Leaving the screen and coming back: the same drafts, the same status line.
    set_shown(&mut vdom, show, false);
    assert!(!dioxus_ssr::render(&vdom).contains("Typed review"));
    assert_eq!(
        frame
            .workbench_forms
            .review
            .slot(one)
            .model
            .peek()
            .draft
            .result,
        "Typed review"
    );
    set_shown(&mut vdom, show, true);
    let html = dioxus_ssr::render(&vdom);
    assert!(html.contains("value=\"Typed review\""), "{html}");
    assert!(html.contains("value=\"Typed reason\""), "{html}");
    assert!(
        html.contains("Outcome unknown: the result could not be confirmed."),
        "{html}"
    );

    // A coded refusal of the topic clears every kind of form and raises every
    // generation, so a request sent before it settles nothing.
    let before = frame
        .workbench_forms
        .review
        .slot(one)
        .model
        .peek()
        .generation;
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        frame.workbench_forms.reset();
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    let model = frame.workbench_forms.review.slot(one).model;
    assert_eq!(model.peek().draft.result, "");
    assert!(model.peek().status.is_none());
    assert_eq!(model.peek().generation, before + 1);
    assert_eq!(
        frame
            .workbench_forms
            .raise
            .slot(two)
            .model
            .peek()
            .draft
            .reason,
        ""
    );
    let html = dioxus_ssr::render(&vdom);
    assert!(
        !html.contains("Typed review") && !html.contains("Typed reason"),
        "{html}"
    );
    assert!(!html.contains("Outcome unknown"), "{html}");
}

#[test]
fn leaving_the_screen_ends_pending_landings_and_success_lines_but_keeps_drafts() {
    let (mut vdom, frame, show) = mount_forms();
    let one = Uuid::from_u128(1);
    let landing = crate::form::Landing::Claim {
        id: one,
        past: Some(9),
    };
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let slot = frame.workbench_forms.review.slot(one);
        let (mut model, mut on_demand) = (slot.model, slot.on_demand);
        model.write().following = false;
        model.write().draft.result = "Typed before leaving".into();
        on_demand.write().committed(landing.clone());
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    // Still on the screen: the wait stands (the read does not hold the commit).
    let slot = frame.workbench_forms.review.slot(one);
    assert_eq!(slot.on_demand.peek().focus_pending, Some(landing));
    set_shown(&mut vdom, show, false);
    let after = slot.on_demand.peek().clone();
    assert_eq!(after.focus_pending, None, "the wait ends with the screen");
    assert!(!after.recorded, "the success line ends with the screen");
    assert_eq!(slot.model.peek().draft.result, "Typed before leaving");
    // Coming back, no sentence stands beside the button.
    set_shown(&mut vdom, show, true);
    let html = dioxus_ssr::render(&vdom);
    assert!(
        !html.contains("id=\"review-claim-000000000001-outcome\""),
        "{html}"
    );
    assert!(!html.contains("Review recorded."), "{html}");
}

#[test]
fn a_confirmation_after_the_screen_was_left_is_not_told_and_does_not_land() {
    let (mut vdom, frame, show) = mount_forms();
    let one = Uuid::from_u128(1);
    let landing = crate::form::Landing::Claim {
        id: one,
        past: Some(0),
    };
    // Positive control: with the screen here, a confirmation schedules the
    // landing.
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let mut on_demand = frame.workbench_forms.review.slot(one).on_demand;
        on_demand.write().settled(Ok(landing.clone()));
    });
    vdom.render_immediate(&mut dioxus::core::NoOpMutations);
    assert!(frame
        .workbench_forms
        .review
        .slot(one)
        .on_demand
        .peek()
        .focus_pending
        .is_some());

    // The request was sent, the screen was left, and only then did the answer
    // come: the sentence is not told, no landing is scheduled, and coming back
    // does not pull the focus to the old record.
    set_shown(&mut vdom, show, false);
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let mut on_demand = frame.workbench_forms.review.slot(one).on_demand;
        on_demand.write().settled(Ok(landing.clone()));
    });
    let slot = frame.workbench_forms.review.slot(one);
    assert!(!slot.on_demand.peek().recorded);
    assert_eq!(slot.on_demand.peek().focus_pending, None);
    set_shown(&mut vdom, show, true);
    let html = dioxus_ssr::render(&vdom);
    assert!(!html.contains("Review recorded."), "{html}");
    assert_eq!(slot.on_demand.peek().focus_pending, None);
}

#[test]
fn a_read_again_while_a_request_is_pending_is_seen_by_the_frame_not_the_screen() {
    use crate::form::Submission;
    use crate::review_form::{ReviewCtx, ReviewEdit};
    let (mut vdom, frame, show) = mount_forms();
    let one = Uuid::from_u128(1);
    set_shown(&mut vdom, show, false);
    vdom.runtime().in_scope(dioxus::prelude::ScopeId::ROOT, || {
        let reviews = frame.workbench_forms.review;
        let mut model = reviews.slot(one).model;
        let ctx = ReviewCtx {
            data: Rc::new(e2_wire()),
            claim_id: one,
        };
        reviews.observe_reload(1);
        {
            let mut model = model.write();
            model.pin(&ctx);
            model.edit(ReviewEdit::State(crate::machine_text::UNCERTAINTY.into()));
            model.edit(ReviewEdit::Result("Kept".into()));
            assert!(matches!(model.submit(topic()), Submission::Send(_)));
        }
        // Read again while the request is pending and no screen shows the
        // form: the frame sees it.
        reviews.observe_reload(2);
        let generation = model.peek().generation;
        let conflict = ServerFnError::ServerError {
            message: crate::machine_text::CONFLICT.into(),
            code: 500,
            details: None,
        };
        model.write().settle(generation, Err(conflict));
        assert!(model.peek().retry.conflicted);
        // The screen comes back and meets the same reload generation: it is
        // not a new one, so the now-conflicted draft is not discarded by a
        // read again that came before the conflict.
        assert!(!model.peek().reload_is_new(2));
        assert_eq!(model.peek().draft.result, "Kept");
        // The next read again does discard it.
        reviews.observe_reload(3);
        assert_eq!(model.peek().draft.result, "");
    });
}

#[test]
fn every_authoring_form_opens_closed_with_its_button_and_a_hidden_region() {
    let html = render_area(e2_wire(), 1, false, UiLocale::En);
    let claim = Uuid::from_u128(1);
    let bases = [
        "record-claim".to_owned(),
        record_anchor("review-claim", &claim),
        record_anchor("raise-objection", &claim),
        "revise-purpose".to_owned(),
        "propose-invariant".to_owned(),
        "relate-claims".to_owned(),
        "register-material".to_owned(),
    ];
    for base in &bases {
        let toggle = &html[at(&html, &format!("<button id=\"{base}-toggle\""))..];
        let toggle = &toggle[..toggle.find('>').expect("a tag end")];
        assert!(
            toggle.contains("aria-expanded=\"false\""),
            "{base}: {toggle}"
        );
        assert!(
            toggle.contains(&format!("aria-controls=\"{base}-form\"")),
            "{base}: {toggle}"
        );
        let region = &html[at(&html, &format!("<div id=\"{base}-form\""))..];
        let region = &region[..region.find('>').expect("a tag end")];
        assert!(region.contains("hidden"), "{base}: {region}");
        // The region holds the form (hidden, not unmounted).
        assert!(
            html.contains(&format!("id=\"{base}-form-element\"")),
            "{base}"
        );
        // No success sentence before anything is recorded.
        assert!(!html.contains(&format!("id=\"{base}-outcome\"")), "{base}");
    }
    // The records the focus lands on can take it.
    for landing in [
        "id=\"claim-000000000001\"",
        "id=\"relation-disputes-000000000001-000000000004\"",
    ] {
        let tag = &html[at(&html, landing)..];
        let tag = &tag[..tag.find('>').expect("a tag end")];
        assert!(tag.contains("tabindex=\"-1\""), "{landing}: {tag}");
    }
    // The old disclosure markup is gone from every authoring form, the
    // material forms included.
    for old in [
        "<summary>Review claim",
        "<summary>Raise objection",
        "<summary>Revise purpose",
        "<summary>Relate claims",
        "<summary>Propose invariant",
        "<summary>Register material",
        "<summary>Register new version",
        "<summary>Withdraw material",
    ] {
        assert!(!html.contains(old), "{old}");
    }
}

// ── Header ─────────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
struct HeaderProps {
    facts_for: &'static str,
    freshness: Freshness,
    view: ContentView,
    area: Area,
    locale: UiLocale,
    with_change: bool,
}

#[component]
fn HeaderHarness(props: HeaderProps) -> Element {
    use_context_provider(|| props.locale);
    use_context_provider(|| TopicContext {
        facts: Signal::new(Some(HeaderFacts {
            topic_id: props.facts_for.into(),
            purpose: "Ship the pilot".into(),
            purpose_version: 2,
            topic_version: 5,
            purpose_change: props.with_change.then(|| PurposeChange {
                by: "owner".into(),
                at_micros: 0,
                reason: "Scope shrank".into(),
            }),
            freshness: props.freshness,
        })),
        view: Signal::new(props.view),
        read_again: Signal::new(0),
        assistant: Signal::new(false),
    });
    let area_name = match props.area {
        Area::Evidence => Msg::AreaEvidence,
        Area::Understanding => Msg::AreaUnderstanding,
        Area::Decision => Msg::AreaDecision,
        _ => Msg::AreaOverview,
    };
    rsx! {
        ContextHeader {
            area: area_name,
            title: "Pilot evidence".to_owned(),
            topic_id: "t1".to_owned(),
            area_kind: props.area,
        }
    }
}

fn render_header(
    facts_for: &'static str,
    freshness: Freshness,
    view: ContentView,
    area: Area,
    locale: UiLocale,
) -> String {
    render(
        HeaderHarness,
        HeaderProps {
            facts_for,
            freshness,
            view,
            area,
            locale,
            with_change: false,
        },
    )
}

#[test]
fn header_facts_need_the_listed_topic() {
    // Positive control: facts read for the header's own topic show.
    let own = render_header(
        "t1",
        Freshness::Current,
        ContentView::Exploration,
        Area::Overview,
        UiLocale::En,
    );
    assert!(own.contains("Purpose: Ship the pilot"), "{own}");
    assert!(own.contains("Purpose v2 · Topic v5"), "{own}");
    assert!(own.contains("Up to date"), "{own}");
    // Facts read for another topic never name this one's purpose or versions.
    let other = render_header(
        "t2",
        Freshness::Current,
        ContentView::Exploration,
        Area::Overview,
        UiLocale::En,
    );
    for absent in [
        "Ship the pilot",
        "Purpose v2",
        "Up to date",
        "Read again",
        "Content view",
    ] {
        assert!(!other.contains(absent), "{absent}: {other}");
    }
    assert!(other.contains("Pilot evidence"), "{other}");
    // The artifacts address is a frame screen now: its facts show.
    let artifacts = render_header(
        "t1",
        Freshness::Current,
        ContentView::Exploration,
        Area::Artifacts,
        UiLocale::En,
    );
    assert!(artifacts.contains("Ship the pilot"), "{artifacts}");
    // The client relay and settings addresses are frame screens now too (no
    // topic address is outside the frame any more): their facts show.
    for area in [Area::ClientRelay, Area::SharingSettings] {
        let html = render_header(
            "t1",
            Freshness::Current,
            ContentView::Exploration,
            area,
            UiLocale::En,
        );
        assert!(html.contains("Ship the pilot"), "{area:?}: {html}");
        assert!(html.contains("Read again"), "{area:?}: {html}");
    }
}

#[test]
fn freshness_states() {
    for (freshness, text, role) in [
        (Freshness::Current, "Up to date", "status"),
        (Freshness::Updating, "Updating…", "status"),
        (
            Freshness::NotCurrent,
            "Not current: updates could not be loaded. Your current view has been kept.",
            "alert",
        ),
    ] {
        let html = render_header(
            "t1",
            freshness,
            ContentView::Exploration,
            Area::Evidence,
            UiLocale::En,
        );
        assert!(html.contains(text), "{text}: {html}");
        let line = &html[at(&html, "id=\"topic-freshness\"")..];
        assert!(
            line[..line.find('>').unwrap()].contains(&format!("role=\"{role}\"")),
            "{line}"
        );
        // The one read-again control is always there.
        assert_eq!(html.matches("id=\"topic-read-again\"").count(), 1, "{html}");
        // The retired wording is gone.
        for retired in [
            "Read at",
            "Reload workbench",
            "Retry topic refresh",
            "Retry workbench",
        ] {
            assert!(!html.contains(retired), "{retired}: {html}");
        }
    }
}

#[test]
fn content_views_mark_the_selection_in_text() {
    for (view, selected, other) in [
        (
            ContentView::Exploration,
            "Exploration view",
            "Official view",
        ),
        (ContentView::Official, "Official view", "Exploration view"),
    ] {
        let html = render_header("t1", Freshness::Current, view, Area::Evidence, UiLocale::En);
        let group = &html[at(&html, "data-component=\"context-views\"")..];
        assert_eq!(group.matches("aria-pressed=\"true\"").count(), 1, "{group}");
        // The selected button carries the pressed state, and the marker text
        // (hidden from assistive technology) follows it, outside the button.
        let button = at(group, &format!(">{selected}</button>"));
        let pressed = group[..button].rfind("aria-pressed=").unwrap();
        assert!(
            group[pressed..].starts_with("aria-pressed=\"true\""),
            "{group}"
        );
        assert_eq!(group.matches(">Selected</span>").count(), 1, "{group}");
        assert!(at(group, ">Selected</span>") > button, "{group}");
        assert!(
            at(group, ">Selected</span>") < at(group, &format!(">{other}</button>"))
                || view == ContentView::Official
        );
    }
    // The understanding screen has no content views (positive control above).
    let html = render_header(
        "t1",
        Freshness::Current,
        ContentView::Exploration,
        Area::Understanding,
        UiLocale::En,
    );
    assert!(!html.contains("context-views"), "{html}");
}

#[test]
fn the_header_names_who_changed_the_purpose() {
    let html = render(
        HeaderHarness,
        HeaderProps {
            facts_for: "t1",
            freshness: Freshness::Current,
            view: ContentView::Exploration,
            area: Area::Overview,
            locale: UiLocale::En,
            with_change: true,
        },
    );
    assert!(
        html.contains("Changed by owner at 1970-01-01 00:00:00 UTC: Scope shrank"),
        "{html}"
    );
}

// ── Overview ───────────────────────────────────────────────────────────────

fn attention_item(key: &str, action: &str) -> AttentionItemWire {
    AttentionItemWire {
        item_key: key.into(),
        category: AttentionCategoryWire::DissentAndPremises,
        importance: AttentionImportanceWire::High,
        topic_id: topic(),
        topic_title: "Pilot evidence".into(),
        reason: format!("reason {key}"),
        impact: format!("impact {key}"),
        action: action.into(),
        premise: None,
        conditions: None,
        links: vec![AttentionLinkWire {
            label: format!("Open {key}"),
            anchor: "claim-0001".into(),
            screen: AttentionScreenWire::Topic,
        }],
        since_micros: 0,
        read: false,
        announce: false,
    }
}

fn attention_list(items: Vec<AttentionItemWire>) -> AttentionListWire {
    AttentionListWire {
        schema_version: 1,
        scope_topic_id: Some(topic()),
        read_at_micros: 0,
        settings: NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        },
        summaries: vec![],
        items,
    }
}

fn render_overview(items: Option<Vec<AttentionItemWire>>, locale: UiLocale) -> String {
    render_topic_area(
        TopicArea::Overview,
        e2_wire(),
        FrameReads {
            attention: items.map(attention_list),
            ..Default::default()
        },
        locale,
        TopicRender::default(),
    )
}

/// The overview up to the end of the area states: what is the core of the
/// screen, before the parts that still stand under it.
fn overview_core(html: &str) -> &str {
    let status = at(html, "data-component=\"area-status\"");
    let end = status + at(&html[status..], "</section>");
    &html[..end]
}

#[test]
fn overview_orders_attention_summary_and_area_status() {
    let html = render_overview(
        Some(vec![
            attention_item("a", "Review a"),
            attention_item("b", "Review b"),
        ]),
        UiLocale::En,
    );
    // 12.25 S3: one list first (its first item the next step), then the
    // summary and the area states; no separate next step.
    let order = [
        at(&html, "data-component=\"attention-list\""),
        at(&html, "data-component=\"context-summary\""),
        at(&html, "data-component=\"area-status\""),
    ];
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    assert!(!html.contains("data-component=\"next-step\""), "{html}");
    let core = overview_core(&html);
    for control in ["<form", "<input", "<textarea", "<select"] {
        assert!(
            !core.contains(control),
            "{control} in the overview core: {core}"
        );
    }
    // The core ends with the way into the other three areas.
    assert!(core.contains(">Open Evidence and claims</a>"), "{core}");
    assert!(
        core.contains(&format!("href=\"/topics/{}/evidence\"", topic())),
        "{core}"
    );
    assert!(
        core.contains(&format!("href=\"/topics/{}/understanding\"", topic())),
        "{core}"
    );
    assert!(
        core.contains(&format!("href=\"/topics/{}/decision\"", topic())),
        "{core}"
    );
    // And the client relay line with its own way in.
    let relay = &core[at(
        core,
        "<li id=\"client-relay-summary\" data-component=\"client-relay-summary\"",
    )..];
    let relay = &relay[..at(relay, "</li>")];
    for part in [
        "id=\"client-relay-link\"".to_owned(),
        format!("href=\"/topics/{}/client-relay\"", topic()),
    ] {
        assert!(relay.contains(&part), "{part}: {relay}");
    }
    assert!(
        core.contains("2 cited evidence item(s)") || core.contains("materials · 4 claims"),
        "{core}"
    );
}

/// The overview's next step and list in Korean: what they say around the
/// server's sentences is the catalog's, and none of the English values is
/// left; the English render is the control.
#[test]
fn the_overview_attention_renders_korean() {
    use crate::i18n::{Msg, Text};
    let items = vec![
        attention_item("a", "Review a"),
        attention_item("b", "Review b"),
    ];
    let korean = render_overview(Some(items.clone()), UiLocale::Ko);
    let english = render_overview(Some(items), UiLocale::En);
    for msg in [
        Msg::NextStepHeading,
        Msg::OverviewGuidance,
        Msg::AttentionHeading,
        Msg::AttentionIntro,
        Msg::AttentionReason("reason a".into()),
        Msg::AttentionReason("reason b".into()),
        Msg::AttentionImpact("impact b".into()),
        Msg::AttentionAction("Review b".into()),
        Msg::AttentionUnread,
        Msg::AttentionMarkRead,
        Msg::AttentionMarkAll,
        Msg::AttentionImportanceHigh,
        Msg::AttentionCategoryDissent,
    ] {
        let (ko, en) = (
            Text::new(UiLocale::Ko).get(msg.clone()),
            Text::new(UiLocale::En).get(msg.clone()),
        );
        assert!(english.contains(en.as_ref()), "English control: {msg:?}");
        assert!(korean.contains(ko.as_ref()), "{msg:?}: {korean}");
        assert!(
            !korean.contains(en.as_ref()),
            "English left: {msg:?}: {korean}"
        );
    }
    // The loading line of a list not read yet is Korean too.
    let waiting = render_overview(None, UiLocale::Ko);
    assert!(waiting.contains("행동 항목을 불러오는 중…"), "{waiting}");
    assert!(!waiting.contains("Loading attention items"), "{waiting}");
}

#[test]
fn the_first_item_of_the_one_list_is_the_next_step_and_is_not_repeated() {
    let html = render_overview(
        Some(vec![
            attention_item("a", "Review a"),
            attention_item("b", "Review b"),
        ]),
        UiLocale::En,
    );
    let list = &html[at(&html, "data-component=\"attention-list\"")..];
    let list = &list[..at(list, "</section>")];
    // Both items, in the server's order, in the one list.
    assert!(
        at(list, "data-item-key=\"a\"") < at(list, "data-item-key=\"b\""),
        "{list}"
    );
    let first = &list[at(list, "data-item-key=\"a\"")..at(list, "data-item-key=\"b\"")];
    assert!(
        first.contains("data-next-step=\"true\"")
            && first.contains(">Next step</h3>")
            && first.contains("reason a")
            && first.contains("Review a")
            && first.contains(">Open a</a>")
            && first.contains("This is guidance, not an order"),
        "{first}"
    );
    let second = &list[at(list, "data-item-key=\"b\"")..];
    assert!(
        !second.contains("data-next-step") && !second.contains("This is guidance"),
        "{second}"
    );
    // Each item once on the page: nothing repeats the next step.
    for key in ["a", "b"] {
        assert_eq!(
            html.matches(&format!("data-item-key=\"{key}\"")).count(),
            1,
            "{html}"
        );
    }
    assert!(!html.contains("No other actions."), "{html}");
}

#[test]
fn one_item_is_the_next_step_and_the_whole_list() {
    let html = render_overview(Some(vec![attention_item("a", "Review a")]), UiLocale::En);
    let list = &html[at(&html, "data-component=\"attention-list\"")..];
    let list = &list[..at(list, "</section>")];
    assert!(list.contains("data-next-step=\"true\""), "{list}");
    assert_eq!(html.matches("data-item-key=\"a\"").count(), 1, "{html}");
    assert!(!html.contains("No other actions."), "{html}");
}

#[test]
fn no_items_say_so_once_and_mark_no_next_step() {
    let html = render_overview(Some(vec![]), UiLocale::En);
    assert_eq!(
        html.matches("Nothing needs your attention right now.")
            .count(),
        1,
        "{html}"
    );
    for absent in [
        "data-item-key",
        "data-next-step",
        "This is guidance",
        "No action is needed from you right now.",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // Positive control: with an item the sentence is not there.
    let with_item = render_overview(Some(vec![attention_item("a", "Review a")]), UiLocale::En);
    assert!(
        !with_item.contains("Nothing needs your attention right now."),
        "{with_item}"
    );
}

#[test]
fn the_overview_links_attention_to_the_area_that_shows_the_record() {
    let html = render_overview(Some(vec![attention_item("a", "Review a")]), UiLocale::En);
    assert!(
        html.contains(&format!("href=\"/topics/{}/evidence#claim-0001\"", topic())),
        "{html}"
    );
}

#[test]
fn the_overview_in_korean_uses_catalog_sentences_only() {
    let html = render_overview(
        Some(vec![
            attention_item("a", "Review a"),
            attention_item("b", "Review b"),
        ]),
        UiLocale::Ko,
    );
    for text in [
        "다음 한 걸음",
        "현재 맥락",
        "영역별 상태",
        "관련 구성원",
        "참여 범위와 이의",
        ">설정</a>",
        "근거와 주장 열기",
        "이해와 입장 열기",
        "결정 열기",
        // D3b: the empty key evidence section beside other claims.
        "아직 검증된 사실로 표시된 주장이 없습니다.",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    let core = overview_core(&html);
    for english in [
        "Next step",
        "Current context",
        "Related members",
        "Participation scope and objections",
        ">Settings</a>",
        "Open Evidence and claims",
        "guidance, not an order",
        "No claim is marked as a verified fact yet.",
        "None yet",
    ] {
        assert!(!core.contains(english), "{english}: {core}");
    }
}

// ── Evidence and claims screen ─────────────────────────────────────────────

fn render_area(data: TopicWorkbenchWire, area: u8, official: bool, locale: UiLocale) -> String {
    render_area_with(data, area, official, locale, None)
}

fn render_area_with(
    data: TopicWorkbenchWire,
    area: u8,
    official: bool,
    locale: UiLocale,
    agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
) -> String {
    render_topic_area(
        match area {
            0 => TopicArea::Overview,
            1 => TopicArea::Evidence,
            2 => TopicArea::Understanding,
            _ => TopicArea::Decision,
        },
        data,
        FrameReads {
            agreement,
            ..Default::default()
        },
        locale,
        TopicRender {
            official,
            ..Default::default()
        },
    )
}

#[test]
fn the_evidence_screen_leads_with_the_summary_then_the_claims_and_opens_no_form() {
    let html = render_area(e2_wire(), 1, false, UiLocale::En);
    assert!(html.contains("data-area=\"evidence\""), "{html}");
    let order = [
        at(&html, "data-component=\"context-summary\""),
        at(&html, "id=\"claims-heading\""),
        at(&html, "data-component=\"claim-record\""),
        at(&html, "id=\"relations-heading\""),
    ];
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    // Lists that are only partly empty say so with the one empty state.
    assert!(html.contains("None yet"), "{html}");
    assert!(html.contains("relation-disputes-"), "{html}");
    // The structure of the retired screen is gone.
    for retired in ["Core summary", "Read at", "Reload workbench"] {
        assert!(!html.contains(retired), "{retired}: {html}");
    }
}

#[test]
fn claim_references_add_no_duplicate_claim_anchor() {
    // Two claims cite one material: the material lists both as short
    // claim-records, and the screen still has exactly one element per claim id.
    let mut data = e2_wire();
    data.materials = vec![crate::form::tests::fixtures::material(1, "Cited brief", 2)];
    for id in [1_usize, 3] {
        data.claims[id - 1].evidence = vec![MaterialCitationWire {
            material_id: Uuid::from_u128(1),
            version: 1,
        }];
    }
    let html = render_area(data, 1, false, UiLocale::En);
    let material = &html[at(&html, "<article id=\"material-000000000001\"")..];
    let material = &material[..material.find("</article>").expect("the record's end")];
    assert_eq!(
        material.matches("data-component=\"claim-record\"").count(),
        2,
        "{material}"
    );
    for id in 1..=4_u128 {
        assert_eq!(
            html.matches(&format!(
                "id=\"{}\"",
                record_anchor("claim", &Uuid::from_u128(id))
            ))
            .count(),
            1,
            "claim {id}"
        );
    }
    // The short ones link to the full records.
    assert!(material.contains("#claim-000000000001"), "{material}");
    assert!(material.contains("#claim-000000000003"), "{material}");
    assert!(!material.contains("id=\"claim-"), "{material}");
}

#[test]
fn an_evidence_screen_with_nothing_recorded_still_offers_to_register_a_material() {
    // The empty topic is where a first material is registered.
    let html = render_area(wire(vec![], vec![]), 1, false, UiLocale::En);
    assert!(html.contains("id=\"materials-heading\""), "{html}");
    let toggle = &html[at(&html, "<button id=\"register-material-toggle\"")..];
    let toggle = &toggle[..toggle.find('>').expect("a tag end")];
    assert!(toggle.contains("aria-expanded=\"false\""), "{toggle}");
    assert!(
        toggle.contains("aria-controls=\"register-material-form\""),
        "{toggle}"
    );
    assert!(
        html.contains("id=\"register-material-form-element\""),
        "{html}"
    );
    // The list and its empty line are the area's own empty state's.
    assert_eq!(
        html.matches("No evidence or claims yet.").count(),
        1,
        "{html}"
    );
    assert!(!html.contains("data-component=\"source-record\""), "{html}");
}

#[test]
fn an_empty_evidence_screen_is_one_empty_state_and_the_way_to_start() {
    let html = render_area(wire(vec![], vec![]), 1, false, UiLocale::En);
    assert_eq!(
        html.matches("No evidence or claims yet.").count(),
        1,
        "{html}"
    );
    assert!(html.contains("id=\"record-claim-toggle\""), "{html}");
    assert!(!html.contains("data-component=\"claim-record\""), "{html}");
    assert!(!html.contains("id=\"relations-heading\""), "{html}");
    // Positive control: with a claim the relations section is back.
    let with_claim = render_area(
        wire(vec![claim(1, "Uncertainty", "Claim 1")], vec![]),
        1,
        false,
        UiLocale::En,
    );
    assert!(
        with_claim.contains("id=\"relations-heading\""),
        "{with_claim}"
    );
}

#[test]
fn the_evidence_screen_in_korean_uses_catalog_sentences() {
    let html = render_area(e2_wire(), 1, false, UiLocale::Ko);
    for text in [
        "주장 기록",
        "주장</h2>",
        "방향 있는 관계",
        "불변 조건",
        "자료</h2>",
        "현재 맥락",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    for english in [
        ">Record a claim</button>",
        "Directed relations",
        ">Claims</h2>",
        "Current context",
        ">Materials</h2>",
        ">Close</button>",
    ] {
        assert!(!html.contains(english), "{english}: {html}");
    }
}

// ── Understanding and decision screens ─────────────────────────────────────

#[test]
fn relied_evidence_is_closed_readonly_and_keeps_limits_visible() {
    let html = render_area(e2_wire(), 2, false, UiLocale::En);
    assert!(html.contains("data-area=\"understanding\""), "{html}");
    let disclosure = at(&html, "id=\"relied-evidence\"");
    let tag_start = html[..disclosure].rfind("<details").unwrap();
    let tag = &html[tag_start
        ..html[disclosure..]
            .find('>')
            .map(|n| disclosure + n)
            .unwrap()];
    assert!(
        !tag.contains(" open"),
        "the disclosure starts closed: {tag}"
    );
    // The summary above it keeps the disagreement, the condition, the
    // uncertainty and the access limit; moving it inside the disclosure fails.
    for kept in [
        "Claim 1 disputes Claim 4 — unresolved",
        "condition: audit first",
        "Claim 4 — Uncertainty",
    ] {
        assert!(
            at(&html, kept) < tag_start,
            "{kept} must be above the disclosure: {html}"
        );
    }
    // The summary line of the disclosure carries the count and the limit.
    let summary = &html[disclosure..];
    let summary = &summary[..at(summary, "</summary>")];
    assert!(
        summary.contains("Evidence and claims this relies on (4)"),
        "{summary}"
    );
    assert!(
        summary.contains("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"),
        "{summary}"
    );
    // The records inside have no form, but keep their anchors.
    let inside = &html[disclosure..];
    let inside = &inside[..inside.find("id=\"understanding\"").unwrap_or(inside.len())];
    assert!(!inside.contains("<form"), "{inside}");
    assert!(
        inside.contains(&format!(
            "id=\"{}\"",
            record_anchor("claim", &Uuid::from_u128(1))
        )),
        "{inside}"
    );
}

#[test]
fn understanding_and_decision_areas_mount_the_existing_panels() {
    let understanding = render_area(e2_wire(), 2, false, UiLocale::En);
    assert_eq!(
        understanding.matches("id=\"understanding\"").count(),
        1,
        "{understanding}"
    );
    assert!(understanding.contains("data-component=\"alignment-record\""));
    assert!(
        !understanding.contains("data-component=\"consensus-panel\""),
        "{understanding}"
    );
    let decision = render_area(e2_wire(), 3, false, UiLocale::En);
    assert!(decision.contains("data-area=\"decision\""), "{decision}");
    assert_eq!(decision.matches("id=\"decision\"").count(), 1, "{decision}");
    assert!(decision.contains("data-component=\"consensus-panel\""));
    assert!(
        !decision.contains("data-component=\"alignment-record\""),
        "{decision}"
    );
    // The understanding panel stands below the summary and the disclosure;
    // the decision panel above them (12.25).
    assert!(at(&decision, "id=\"decision\"") < at(&decision, "id=\"relied-evidence\""));
    assert!(
        at(&understanding, "id=\"relied-evidence\"") < at(&understanding, "id=\"understanding\"")
    );
}

#[test]
fn the_decision_area_in_the_official_view_shows_the_official_content_in_place_of_the_evidence() {
    let exploration = render_area(e2_wire(), 3, false, UiLocale::En);
    assert!(
        exploration.contains("id=\"relied-evidence\""),
        "{exploration}"
    );
    let official = render_area(e2_wire(), 3, true, UiLocale::En);
    // The exploration content stays mounted, hidden: the decision panel's
    // premise links name claims inside it.
    assert!(official.contains("id=\"relied-evidence\""), "{official}");
    assert!(
        at(&official, "<div hidden=true>") < at(&official, "id=\"relied-evidence\""),
        "{official}"
    );
    assert!(!exploration.contains("<div hidden=true>"), "{exploration}");
    // The decision panel is the same in both.
    assert!(
        official.contains("data-component=\"consensus-panel\""),
        "{official}"
    );
}

#[test]
fn relied_evidence_in_korean_is_catalog_text() {
    let html = render_area(e2_wire(), 2, false, UiLocale::Ko);
    assert!(html.contains("이 판단이 기대는 근거와 주장 (4)"), "{html}");
    assert!(html.contains("현재 맥락"), "{html}");
    assert!(
        !html.contains("Evidence and claims this relies on"),
        "{html}"
    );
    assert!(!html.contains("Current context"), "{html}");
}

// ── Workbench refusal ──────────────────────────────────────────────────────

#[test]
fn workbench_not_found_is_the_coded_topic_refusal() {
    use crate::refusal::{topic_read_refusal, Refusal};
    use ideapot_application::services::workbench::WorkbenchError;
    let refusal = crate::workbench::workbench_failure(WorkbenchError::NotFound);
    assert_eq!(
        topic_read_refusal(&refusal),
        Some(Refusal::TopicUnavailable)
    );
    // Every other failure is transient, whatever its text says.
    for other in [
        WorkbenchError::Conflict,
        WorkbenchError::Unavailable,
        WorkbenchError::Invalid("not found".into()),
    ] {
        let error = crate::workbench::workbench_failure(other);
        assert_eq!(topic_read_refusal(&error), None, "{error:?}");
    }
}

// ── Review round 1 ─────────────────────────────────────────────────────────

#[test]
fn a_confirmed_refusal_drops_the_retained_read_and_no_transient_failure_brings_it_back() {
    use crate::refusal::Refusal;
    use crate::topic_frame::ReadState;
    let snapshot = Rc::new(WorkbenchSnapshot {
        requested: None,
        data: Rc::new(e2_wire()),
        cursor: "c1".into(),
        reload: 0,
    });
    let ok: WorkbenchResult = Ok(snapshot);
    let refused: WorkbenchResult = Err(crate::routes::topic_refused("not found"));
    let transient: WorkbenchResult = Err(ServerFnError::new("down"));

    // Positive control: a transient failure keeps the last applied read.
    let mut kept = ReadState::default();
    kept.apply(&ok, crate::refusal::topic_read_refusal);
    kept.apply(&transient, crate::refusal::topic_read_refusal);
    assert!(kept
        .view(Some(&transient), crate::refusal::topic_read_refusal)
        .is_some());
    assert_eq!(
        kept.refusal_in_force(Some(&transient), crate::refusal::topic_read_refusal),
        None
    );

    // Success, then a coded refusal, then a transient failure: the protected
    // read stays gone and the refusal stays in force.
    let mut state = ReadState::default();
    state.apply(&ok, crate::refusal::topic_read_refusal);
    state.apply(&refused, crate::refusal::topic_read_refusal);
    assert!(state
        .view(Some(&refused), crate::refusal::topic_read_refusal)
        .is_none());
    state.apply(&transient, crate::refusal::topic_read_refusal);
    assert!(state
        .view(Some(&transient), crate::refusal::topic_read_refusal)
        .is_none());
    assert!(state
        .view(None, crate::refusal::topic_read_refusal)
        .is_none());
    assert!(state.last.is_none());
    assert_eq!(
        state.refusal_in_force(Some(&transient), crate::refusal::topic_read_refusal),
        Some(Refusal::TopicUnavailable)
    );
    // Only a fresh successful read ends it.
    state.apply(&ok, crate::refusal::topic_read_refusal);
    assert!(state
        .view(Some(&ok), crate::refusal::topic_read_refusal)
        .is_some());
    assert_eq!(
        state.refusal_in_force(Some(&ok), crate::refusal::topic_read_refusal),
        None
    );
}

#[test]
fn an_objections_material_citation_goes_to_the_evidence_screen_from_every_area() {
    let mut cited = claim(1, "Verified fact", "Claim 1");
    cited.objections = vec![ideapot_wire::workbench::ObjectionWire {
        objection_id: Uuid::from_u128(40),
        version: 1,
        status: "Reviewing".into(),
        raised_by: "reviewer".into(),
        raised_at_micros: 0,
        cited_evidence: Some(MaterialCitationWire {
            material_id: Uuid::from_u128(30),
            version: 1,
        }),
        inaccessible_evidence_count: 0,
        reason: "Because".into(),
        positions: vec![],
        resolutions: vec![],
        correction: None,
    }];
    let mut data = wire(vec![cited.clone()], vec![]);
    data.materials = vec![material(30, "Public memo")];
    let target = record_anchor("material", &Uuid::from_u128(30));
    // Positive control: on the evidence screen the record is on the page.
    let on_evidence = render_record(data.clone(), cited.clone(), Area::Evidence, UiLocale::En);
    assert!(
        on_evidence.contains(&format!("href=\"#{target}\"")),
        "{on_evidence}"
    );
    for area in [Area::Understanding, Area::Decision] {
        let html = render_record(data.clone(), cited.clone(), area, UiLocale::En);
        assert!(
            html.contains(&format!("href=\"/topics/{}/evidence#{target}\"", topic())),
            "{area:?}: {html}"
        );
        assert!(
            !html.contains(&format!("href=\"#{target}\"")),
            "{area:?}: {html}"
        );
    }
}

#[test]
fn a_topic_with_materials_but_no_claims_does_not_say_it_has_no_evidence() {
    let empty_summary = || {
        vec![
            section(Code::Purpose, vec![item("Ship the pilot", &[])]),
            section(Code::Judgments, vec![]),
            section(Code::Evidence, vec![]),
            section(Code::Conditions, vec![]),
            section(Code::Disagreements, vec![]),
            section(Code::NextActions, vec![]),
        ]
    };
    let mut with_material = wire(vec![], empty_summary());
    with_material.materials = vec![material(30, "Public memo")];
    let html = render_summary(with_material, Area::Overview, false, UiLocale::En);
    assert!(
        html.contains("The summary has no judgments, conditions or disagreements yet."),
        "{html}"
    );
    assert!(!html.contains("No evidence or claims yet."), "{html}");
    // Positive control: a topic with nothing recorded keeps the sentence.
    let html = render_summary(
        wire(vec![], empty_summary()),
        Area::Overview,
        false,
        UiLocale::En,
    );
    assert!(html.contains("No evidence or claims yet."), "{html}");
    // The summary's own sentence is catalog text in Korean too.
    let mut ko = wire(vec![], empty_summary());
    ko.materials = vec![material(30, "Public memo")];
    let html = render_summary(ko, Area::Overview, false, UiLocale::Ko);
    assert!(
        html.contains("요약에 판단·조건·이견이 아직 없습니다."),
        "{html}"
    );
    assert!(!html.contains("The summary has no judgments"), "{html}");
}

#[test]
fn the_overview_in_the_official_view_hides_the_summary_without_unmounting_it() {
    let official = render_topic_area(
        TopicArea::Overview,
        e2_wire(),
        FrameReads {
            attention: Some(attention_list(vec![])),
            ..Default::default()
        },
        UiLocale::En,
        TopicRender {
            official: true,
            ..Default::default()
        },
    );
    assert!(
        official.contains("<div hidden=true><section class=\"context-summary section stack\""),
        "{official}"
    );
    let exploration = render_overview(Some(vec![]), UiLocale::En);
    assert!(!exploration.contains("<div hidden=true><section class=\"context-summary"));
}

#[test]
fn the_loaded_header_in_korean_is_catalog_text_only() {
    let html = render_header(
        "t1",
        Freshness::Current,
        ContentView::Official,
        Area::Decision,
        UiLocale::Ko,
    );
    // The purpose text itself is the person's own words; everything around it
    // is the catalog's.
    for text in [
        "목적: Ship the pilot",
        "목적 v2 · 사안 v5",
        "최신 상태입니다",
        "다시 읽기",
        "콘텐츠 뷰",
        "탐색 보기",
        "공식 보기",
        "선택됨",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    for english in [
        "Purpose:",
        "Up to date",
        "Read again",
        "Content view",
        "Exploration view",
        "Official view",
        "Selected",
    ] {
        assert!(!html.contains(english), "{english}: {html}");
    }
}

#[test]
fn the_decision_screen_in_korean_is_catalog_text_outside_the_panel() {
    let html = render_area(e2_wire(), 3, false, UiLocale::Ko);
    // The summary's server sentences and the decision panel's own content
    // (entry 7) are not part of this screen's catalog: the screen's own part
    // follows the panel (12.25).
    let screen = &html[at(&html, "data-component=\"context-summary\"")..];
    assert!(screen.contains("현재 맥락"), "{screen}");
    // A decision screen with no decision to rely on says the evidence is the
    // topic's, not what a judgment relies on.
    assert!(screen.contains("이 사안의 근거(4)"), "{screen}");
    assert!(screen.contains("주장 보기: Claim 1"), "{screen}");
    for english in [
        "Current context",
        "Evidence and claims this relies on",
        "View claim:",
        "Deterministic summary",
    ] {
        assert!(!screen.contains(english), "{english}: {screen}");
    }
}

/// A frame with a read of each kind finished well (runs 1 and 1).
fn latch_with_both_reads_ok() -> crate::topic_frame::FrameLatch {
    let mut latch = crate::topic_frame::FrameLatch::default();
    let topic = latch.start_topic();
    latch.topic_done(topic, true);
    let workbench = latch.start_workbench();
    latch.workbench_done(workbench, true);
    latch
}

#[test]
fn a_topic_refusal_is_one_frame_refusal_that_only_fresh_reads_of_both_sources_lift() {
    use crate::refusal::Refusal;
    let mut latch = latch_with_both_reads_ok();
    assert_eq!(latch.in_force(), None);
    // The topic read is refused; the workbench read still holds a good result.
    let refused = latch.start_topic();
    latch.topic_done(refused, false);
    latch.refuse(Refusal::TopicUnavailable);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    // A transient failure of either read does not lift it.
    let transient = latch.start_topic();
    latch.topic_done(transient, false);
    let transient = latch.start_workbench();
    latch.workbench_done(transient, false);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    // A fresh topic success alone does not: the workbench result is from
    // before the refusal.
    let topic = latch.start_topic();
    latch.topic_done(topic, true);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    // Both fresh: lifted.
    let workbench = latch.start_workbench();
    latch.workbench_done(workbench, true);
    assert_eq!(latch.in_force(), None);
}

#[test]
fn a_workbench_refusal_is_one_frame_refusal_that_only_fresh_reads_of_both_sources_lift() {
    use crate::refusal::Refusal;
    let mut latch = latch_with_both_reads_ok();
    let refused = latch.start_workbench();
    latch.workbench_done(refused, false);
    latch.refuse(Refusal::TopicUnavailable);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    let transient = latch.start_workbench();
    latch.workbench_done(transient, false);
    let transient = latch.start_topic();
    latch.topic_done(transient, false);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    // The workbench recovers alone: the topic result (and its session cache)
    // is from before the refusal, so the frame stays refused.
    let workbench = latch.start_workbench();
    latch.workbench_done(workbench, true);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
    let topic = latch.start_topic();
    latch.topic_done(topic, true);
    assert_eq!(latch.in_force(), None);
}

#[test]
fn a_read_in_flight_when_the_refusal_arrives_cannot_lift_it() {
    use crate::refusal::Refusal;
    let mut latch = latch_with_both_reads_ok();
    let in_flight_topic = latch.start_topic();
    let in_flight_workbench = latch.start_workbench();
    latch.refuse(Refusal::TopicUnavailable);
    latch.topic_done(in_flight_topic, true);
    latch.workbench_done(in_flight_workbench, true);
    assert_eq!(latch.in_force(), Some(Refusal::TopicUnavailable));
}

// ── The evidence a decision relies on ──────────────────────────────────────

/// An agreement read whose decision links `premises` (claim numbers).
pub(crate) fn agreement_with_premises(
    premises: &[u128],
) -> ideapot_wire::agreement::TopicAgreementWire {
    use ideapot_wire::agreement::{ConsensusWire, DecisionPremiseWire, DecisionWordingWire};
    ideapot_wire::agreement::TopicAgreementWire {
        schema_version: 1,
        topic_id: topic(),
        topic_version: 5,
        read_at_micros: 0,
        viewer_related: true,
        decision: Some(DecisionWordingWire {
            wording_version: 1,
            topic_version: 5,
            wording: "Pilot".into(),
            conditions: None,
            uncertainty: None,
            recorded_by: "owner".into(),
            recorded_at_micros: 0,
            revision_reason: None,
            earlier_versions: vec![],
            premises: premises
                .iter()
                .map(|id| DecisionPremiseWire {
                    claim_id: Uuid::from_u128(*id),
                    claim: format!("Claim {id}"),
                    state: "Uncertainty".into(),
                    condition: None,
                })
                .collect(),
            premise_review: None,
            premise_chain_truncated: false,
        }),
        related_members: vec![],
        consensus: ConsensusWire {
            outcome: "NotConsensus".into(),
            block_reason: Some("AgreementMissing".into()),
            related: 0,
            agree: 0,
            dissent: 0,
            hold: 0,
            not_stated: 0,
        },
        history: vec![],
        context_change: None,
        official: None,
        premise_candidates: vec![],
        reconsideration: None,
    }
}

#[test]
fn relied_evidence_on_the_decision_lists_its_premises_first() {
    // Two premises of the four claims.
    let html = render_area_with(
        e2_wire(),
        3,
        false,
        UiLocale::En,
        Some(agreement_with_premises(&[4, 2])),
    );
    let relied = &html[at(&html, "id=\"relied-evidence\"")..];
    let summary = &relied[..at(relied, "</summary>")];
    assert!(
        summary.contains("Evidence this decision relies on (2 premises)"),
        "{summary}"
    );
    // The premises come first, in recorded order, then the other claims in
    // their own disclosure with their count.
    let other = at(relied, "id=\"other-evidence\"");
    let (before, after) = relied.split_at(other);
    for premise in ["id=\"claim-000000000002\"", "id=\"claim-000000000004\""] {
        assert!(
            before.contains(premise),
            "{premise} before the other claims: {html}"
        );
        assert!(!after.contains(premise), "{premise} only once: {html}");
    }
    assert!(before.find("000000000002\"").unwrap() < before.find("000000000004\"").unwrap());
    let other_summary = &after[..at(after, "</summary>")];
    assert!(
        other_summary.contains("Other claims of this topic (2)"),
        "{other_summary}"
    );
    for claim in ["000000000001\"", "000000000003\""] {
        assert!(after.contains(claim), "{claim} stays on the page: {html}");
    }
    // Every claim record stays on the page once: links keep working.
    assert_eq!(html.matches("id=\"claim-00000000000").count(), 4, "{html}");
    // Positive control: no premises (or no decision) shows every claim under
    // the one summary, with no second disclosure.
    for agreement in [Some(agreement_with_premises(&[])), None] {
        let html = render_area_with(e2_wire(), 3, false, UiLocale::En, agreement);
        assert!(html.contains("Evidence on this topic (4)"), "{html}");
        assert!(!html.contains("other-evidence"), "{html}");
        assert!(!html.contains("Evidence this decision relies on"), "{html}");
        assert_eq!(html.matches("id=\"claim-00000000000").count(), 4);
    }
    // The understanding screen keeps its own summary and every claim.
    let understanding = render_area_with(
        e2_wire(),
        2,
        false,
        UiLocale::En,
        Some(agreement_with_premises(&[2])),
    );
    assert!(
        understanding.contains("Evidence and claims this relies on (4)"),
        "{understanding}"
    );
    assert!(!understanding.contains("other-evidence"), "{understanding}");
}

#[test]
fn the_relied_split_ignores_premises_that_are_not_claims_of_the_read() {
    let claims = vec![
        claim(1, "Verified fact", "One"),
        claim(2, "Uncertainty", "Two"),
    ];
    let (relied, others) =
        crate::topic_areas::relied_split(&claims, &[Uuid::from_u128(2), Uuid::from_u128(9)]);
    assert_eq!(relied.len(), 1);
    assert_eq!(others.len(), 1);
    // None of the premises is a claim read: nothing relied on, all below.
    let (relied, others) = crate::topic_areas::relied_split(&claims, &[Uuid::from_u128(9)]);
    assert!(relied.is_empty());
    assert_eq!(others.len(), 2);
}

#[test]
fn the_simple_view_draws_no_write_control_on_a_topic_screen() {
    use crate::work_mode::WorkMode;
    for area in [1, 3] {
        for mode in [WorkMode::Full, WorkMode::Simple] {
            let mut agreement = agreement_with_premises(&[]);
            agreement.decision = None;
            let html = render_topic_area(
                if area == 1 {
                    TopicArea::Evidence
                } else {
                    TopicArea::Decision
                },
                e2_wire(),
                FrameReads {
                    agreement: Some(agreement),
                    ..Default::default()
                },
                UiLocale::En,
                TopicRender {
                    mode: Some(mode),
                    ..Default::default()
                },
            );
            if mode == WorkMode::Full {
                assert!(
                    html.contains(if area == 1 {
                        ">Record a claim</button>"
                    } else {
                        ">Propose a decision wording</button>"
                    }),
                    "{html}"
                );
            } else {
                for button in html.split("<button").skip(1) {
                    let name =
                        &button[button.find('>').unwrap() + 1..button.find("</button>").unwrap()];
                    assert!(
                        [
                            "Read again",
                            "Reload official content",
                            "Retry official content",
                            "Open material",
                            "Close material"
                        ]
                        .contains(&name)
                            || name.starts_with("Open version "),
                        "{name}: {html}"
                    );
                }
                assert!(html.contains("data-work-mode-hidden=\"true\""), "{html}");
            }
            assert!(
                crate::test_support::repeated_ids(&html).is_empty(),
                "{html}"
            );
        }
    }
}
