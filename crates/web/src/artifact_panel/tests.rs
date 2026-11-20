use super::*;
use crate::artifacts::tests::{
    artifacts, asks, assert_in_order, basis, diff, draft, draft_of, entry, impact, official,
    superseded, topic, DISSENT, PREMISES,
};
use ideapot_wire::delivery::{
    HandoffChangeWire, HandoffComparisonWire, HandoffDeliveryRecordWire, HandoffExportRecordWire,
};

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

#[derive(Clone, PartialEq, Props)]
struct BodyProps {
    data: ArtifactsWire,
    handoff: Option<HandoffCandidatesWire>,
    handoff_failed: bool,
}

/// The panel of one applied artifacts read, with the handoff read as given,
/// in a frame (whose state the forms are drawn on).
#[component]
fn BodyHarness(props: BodyProps) -> Element {
    crate::test_support::provide_frame(&crate::form::tests::fixtures::topic_data(vec![]));
    let snapshot = Rc::new(ArtifactsSnapshot {
        data: Rc::new(props.data),
        cursor: "c4".into(),
        minimum: None,
        reload: 0,
    });
    rsx! {
        ArtifactPanelBody { topic_id: topic(), snapshot, handoff: props.handoff.map(Rc::new), handoff_failed: props.handoff_failed }
    }
}

fn render_with(
    data: ArtifactsWire,
    handoff: Option<HandoffCandidatesWire>,
    handoff_failed: bool,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        BodyHarness,
        BodyProps {
            data,
            handoff,
            handoff_failed,
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render(data: ArtifactsWire) -> String {
    render_with(data, Some(handoff(vec![], 0)), false)
}

#[derive(Clone, PartialEq, Props)]
struct AreaProps {
    artifacts: Option<ArtifactsWire>,
    handoff: Option<HandoffCandidatesWire>,
    #[props(default)]
    handoff_failed: bool,
}

/// The artifacts screen inside a frame whose artifacts and handoff reads are
/// applied as given (the handoff read's latest result a failure when
/// `handoff_failed`).
#[component]
fn AreaHarness(props: AreaProps) -> Element {
    crate::test_support::provide_frame_artifacts(
        &crate::form::tests::fixtures::topic_data(vec![]),
        crate::test_support::FrameReads {
            artifacts: props.artifacts,
            handoff: props.handoff,
            handoff_failed: props.handoff_failed,
            ..Default::default()
        },
    );
    rsx! { ArtifactsArea { topic_id: topic().to_string() } }
}

fn area_dom(
    artifacts: Option<ArtifactsWire>,
    handoff: Option<HandoffCandidatesWire>,
    handoff_failed: bool,
) -> VirtualDom {
    let mut dom = VirtualDom::new_with_props(
        AreaHarness,
        AreaProps {
            artifacts,
            handoff,
            handoff_failed,
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dom
}

fn render_area(artifacts: Option<ArtifactsWire>, handoff: Option<HandoffCandidatesWire>) -> String {
    let dom = area_dom(artifacts, handoff, false);
    dioxus_ssr::render(&dom)
}

/// The artifacts screen of [`mixed`] with export 1 not delivered, in the
/// locale the harness provides.
#[component]
fn LocaleAreaHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    crate::test_support::provide_frame_artifacts(
        &crate::form::tests::fixtures::topic_data(vec![]),
        crate::test_support::FrameReads {
            artifacts: Some(mixed()),
            handoff: Some(handoff(vec![record(1, false)], 1)),
            ..Default::default()
        },
    );
    rsx! { ArtifactsArea { topic_id: topic().to_string() } }
}

/// The artifacts screen (summary, official content, drafts) in `text`'s
/// locale.
pub(crate) fn render_area_in(text: Text) -> String {
    let mut dom = VirtualDom::new_with_props(LocaleAreaHarness, LocaleAreaHarnessProps { text });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn handoff(records: Vec<HandoffExportRecordWire>, total: u64) -> HandoffCandidatesWire {
    HandoffCandidatesWire {
        schema_version: 1,
        topic_version: 6,
        read_at_micros: 5_000_000,
        items: vec![],
        records,
        records_total: total,
        records_unavailable: false,
    }
}

fn record(export: u64, delivered: bool) -> HandoffExportRecordWire {
    HandoffExportRecordWire {
        export,
        context_version: 6,
        item_count: 1,
        exported_by: "owner".into(),
        exported_at_micros: 5_000_000,
        target: "Implementation agent".into(),
        purpose: "Build the pilot".into(),
        items: vec!["PRD draft v1".into()],
        bundle_sha256: "ab".repeat(32),
        delivery: delivered.then(|| HandoffDeliveryRecordWire {
            delivery: 1,
            confirmed_by: "owner".into(),
            delivered_on_micros: 5_000_000,
        }),
        item_refs: vec![],
        redelivers: None,
        redelivered_as: vec![],
        comparison: None,
    }
}

/// The span of the element that opens at the first `open` (up to its first
/// `close` after it).
fn span_of(html: &str, open: &str, close: &str) -> std::ops::Range<usize> {
    let start = html
        .find(open)
        .unwrap_or_else(|| panic!("{open} missing: {html}"));
    let end = start
        + html[start..]
            .find(close)
            .unwrap_or_else(|| panic!("{close} after {open}: {html}"))
        + close.len();
    start..end
}

// ── Moved with the screen from `artifacts` ──────────────────────────────────

#[test]
fn the_fixed_labels_are_exact() {
    assert_eq!(en(Msg::ArtifactsHeading), "Artifacts");
    assert_eq!(
        en(Msg::ArtifactsBoundary),
        "Generation is not agreement or fact verification."
    );
    assert_eq!(en(Msg::DraftNotOfficial), "Draft — not official content");
    assert_eq!(
        en(Msg::ReviewNeededStanding),
        "Review needed — sources changed since generation."
    );
    assert_eq!(
        en(Msg::DraftSourceUnavailable),
        "Source unavailable; draft cannot be displayed."
    );
    assert_eq!(
        en(Msg::NoOfficialReason),
        "Official content is required before generating an artifact draft."
    );
    assert_eq!(standing_line(DraftStandingWire::Current), None);
    assert_eq!(
        standing_line(DraftStandingWire::ReviewNeeded),
        Some(Msg::ReviewNeededStanding)
    );
    assert_eq!(
        standing_line(DraftStandingWire::SourceUnavailable),
        Some(Msg::DraftSourceUnavailable)
    );
    assert_eq!(
        lineage_text(
            Text::english(),
            &ArtifactLineageWire {
                member: Some("a former member".into()),
                ..entry(
                    "Agreed to the official wording",
                    Some("Unconfirmed"),
                    Some(2)
                )
            }
        ),
        "Agreed to the official wording · Unconfirmed · v2 · a former member"
    );
    assert_eq!(
        lineage_text(Text::english(), &entry("Official wording", None, None)),
        "Official wording"
    );
    assert_eq!(
        en(source_text(&draft(2, DraftStandingWire::Current))),
        "Based on official decision content: Official version 1 · Decision wording v2 · Official at topic v5 · Generated at topic v6 by owner"
    );
}

#[test]
fn an_unavailable_draft_shows_only_the_safe_line_and_no_text_or_lineage() {
    let html = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::SourceUnavailable)],
    ));
    assert!(
        html.contains("Source unavailable; draft cannot be displayed."),
        "{html}"
    );
    assert!(
        html.contains("data-draft-standing=\"source_unavailable\""),
        "{html}"
    );
    for absent in [
        "Body 1",
        "Draft text",
        "Lineage",
        "artifact-draft-1-body",
        "artifact-draft-1-text",
        "artifact-draft-1-sources",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn recorded_impacts_show_their_part_cause_versions_and_the_row_link() {
    let mut reached = draft(2, DraftStandingWire::ReviewNeeded);
    reached.impacts = vec![
        impact(
            2,
            Some("Premises and evidence"),
            "Invariant 1 was revised: version 1 → 2.",
            Some(8),
            Some(ArtifactImpactReconsiderationWire {
                number: 3,
                status: ArtifactImpactReconsiderationStatusWire::Open,
            }),
        ),
        impact(
            2,
            None,
            "Client statement 2 was corrected: wording version 1 → 2.",
            None,
            None,
        ),
    ];
    let html = render(artifacts(
        Some(official()),
        vec![reached, draft(1, DraftStandingWire::Current)],
    ));
    assert_in_order(
        &html,
        &[
            "<li id=\"artifact-draft-2\"",
            "PRD draft v2",
            "Artifact impact review",
            "<ul id=\"artifact-draft-2-impacts\"",
            "Review needed",
            "Affected part: Premises and evidence",
            "Cause: Invariant 1 was revised: version 1 → 2.",
            "Reconsideration 3 (open)",
            "PRD draft v2 · based on official v1 · generated at Topic v6 · current Topic v9",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v8\"",
            "Open the recorded change",
            "Affected part: undetermined",
            "Cause: Client statement 2 was corrected: wording version 1 → 2.",
            "PRD draft v1",
            "Artifact impact review",
            "<p id=\"artifact-draft-1-no-impacts\">No recorded impacts for this draft.</p>",
        ],
    );
    // The change without a row in the impact area has no link.
    assert_eq!(html.matches("Open the recorded change").count(), 1);
    assert_eq!(html.matches("data-impact-part=\"undetermined\"").count(), 1);
    assert_eq!(html.matches("data-impact-part=\"determined\"").count(), 1);
}

#[test]
fn an_unavailable_draft_never_shows_the_impact_review() {
    let mut blocked = draft(1, DraftStandingWire::SourceUnavailable);
    // The cause is a word no markup carries (the screen's on-demand forms
    // are `hidden` regions).
    blocked.impacts = vec![impact(1, None, "A withheld cause", Some(2), None)];
    let html = render(artifacts(Some(official()), vec![blocked]));
    for absent in [
        "Artifact impact review",
        "A withheld cause",
        "No recorded impacts",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_impact_labels_are_exact_and_carry_no_identifier() {
    let reached = impact(
        3,
        Some("Open dissent and unresolved points"),
        "Cause text",
        Some(5),
        None,
    );
    assert_eq!(
        en(impact_part_text(&reached)),
        "Affected part: Open dissent and unresolved points"
    );
    assert_eq!(en(impact_cause_text(&reached)), "Cause: Cause text");
    assert_eq!(
        en(impact_versions_text(&reached)),
        "PRD draft v3 · based on official v1 · generated at Topic v6 · current Topic v9"
    );
    assert_eq!(
        en(impact_versions_text(&ArtifactImpactWire {
            kind: "UX".into(),
            ..reached.clone()
        })),
        "UX draft v3 · based on official v1 · generated at Topic v6 · current Topic v9"
    );
    assert_eq!(
        crate::topic_links::anchor_href(&topic().to_string(), &change_anchor(5), Area::Artifacts),
        "/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5"
    );
    let none = impact(3, None, "Cause text", None, None);
    assert_eq!(en(impact_part_text(&none)), "Affected part: undetermined");
}

#[test]
fn a_failed_assessment_is_never_shown_as_no_impacts() {
    let mut failed = draft(1, DraftStandingWire::Current);
    failed.impacts_unavailable = true;
    let html = render(artifacts(Some(official()), vec![failed]));
    assert!(
        html.contains("<p id=\"artifact-draft-1-impacts-unavailable\" role=\"status\">Impact assessment is unavailable for this draft.</p>"),
        "{html}"
    );
    assert!(!html.contains("No recorded impacts"), "{html}");
    assert!(!html.contains("artifact-draft-1-impacts\""), "{html}");
    let ok = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(!ok.contains("unavailable for this draft"), "{ok}");
}

#[test]
fn the_status_labels_and_part_slugs_are_exact() {
    let label = |status| {
        render(artifacts(
            Some(official()),
            vec![{
                let mut d = draft(1, DraftStandingWire::ReviewNeeded);
                d.impacts = vec![impact(
                    1,
                    Some("Premises and evidence"),
                    "Cause text",
                    None,
                    Some(ArtifactImpactReconsiderationWire { number: 2, status }),
                )];
                d
            }],
        ))
    };
    assert!(
        label(ArtifactImpactReconsiderationStatusWire::Reofficialized)
            .contains("Reconsideration 2 (closed: re-officialized)")
    );
    assert!(
        label(ArtifactImpactReconsiderationStatusWire::NoChangeNeeded)
            .contains("Reconsideration 2 (closed: no change needed)")
    );
    assert_eq!(part_slug(None), "undetermined");
    assert_eq!(
        part_slug(Some("Open dissent and unresolved points")),
        "open-dissent-and-unresolved-points"
    );
}

#[test]
fn an_updated_draft_shows_its_base_every_part_and_the_exact_before_and_after() {
    let mut updated = draft(2, DraftStandingWire::Current);
    updated.update = Some(ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: false,
        parts: vec![
            diff("Official decision", false, false),
            diff(PREMISES, true, false),
            diff(DISSENT, true, true),
        ],
    });
    // Only the premises part was rendered again; the others keep draft 1's.
    updated.sections[0].basis = basis(1);
    updated.sections[2].basis = basis(1);
    let html = render(artifacts(Some(official()), vec![updated, superseded(1)]));
    assert_in_order(
        &html,
        &[
            "<li id=\"artifact-draft-2\"",
            "PRD draft v2",
            "<pre id=\"artifact-draft-2-body\"",
            "<section id=\"artifact-draft-2-update\"",
            "Comparison with the base draft",
            "<p id=\"artifact-draft-2-update-base\" data-record-kind=\"update_base\">Based on draft 1</p>",
            "<ol id=\"artifact-draft-2-parts\"",
            "data-part=\"official-decision\" data-part-change=\"unchanged\" data-part-regenerated=\"false\"",
            "Official decision",
            "Unchanged",
            &en(Msg::PartKept),
            "data-part=\"premises-and-evidence\" data-part-change=\"unchanged\" data-part-regenerated=\"true\"",
            "Unchanged",
            "Cause: Cause of Premises and evidence",
            "Before",
            "Before of Premises and evidence",
            "After",
            "After of Premises and evidence",
            "data-part=\"open-dissent-and-unresolved-points\" data-part-change=\"changed\" data-part-regenerated=\"true\"",
            "Changed",
            "Cause: Cause of Open dissent and unresolved points",
            "data-side=\"before\"",
            "Before of Open dissent and unresolved points",
            "data-side=\"after\"",
            "After of Open dissent and unresolved points",
            "Lineage",
            "Official decision",
            "Rendered in draft 1, judged at topic version 6",
            "Premises and evidence",
            "Rendered in draft 2, judged at topic version 6",
            "Unconfirmed",
            "Rendered in draft 1, judged at topic version 6",
            "PRD draft v1",
        ],
    );
    // A part that was not rendered again carries no before or after text.
    assert_eq!(html.matches("data-side=\"before\"").count(), 2);
    assert_eq!(html.matches("data-side=\"after\"").count(), 2);
    // Each part states its own basis: the copied part keeps draft 1's.
    assert_eq!(
        html.matches("Rendered in draft 1, judged at topic version 6")
            .count(),
        2 + 3
    );
    // A draft generated whole has no comparison.
    assert!(!html.contains("artifact-draft-1-update"), "{html}");

    let mut hidden = draft(2, DraftStandingWire::Current);
    hidden.update = Some(ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: true,
        parts: vec![],
    });
    let html = render(artifacts(Some(official()), vec![hidden]));
    assert!(
        html.contains(
            "<p id=\"artifact-draft-2-update-hidden\" role=\"status\">Comparison unavailable</p>"
        ),
        "{html}"
    );
    assert!(html.contains("Based on draft 1"), "{html}");
    for absent in ["data-side=", "artifact-draft-2-parts", "Before of"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn a_superseded_draft_with_a_recorded_impact_keeps_its_review_needed_badge() {
    let mut old = superseded(1);
    old.impacts = vec![impact(
        1,
        Some(PREMISES),
        "Invariant 1 was revised: version 1 → 2.",
        None,
        None,
    )];
    let labels = |draft: &ArtifactDraftWire| {
        badges(draft)
            .into_iter()
            .map(|(_, text)| en(text))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&old),
        [
            "Artifact status: Draft",
            "Artifact status: Superseded",
            "Review needed"
        ]
    );
    assert_eq!(
        labels(&superseded(2)),
        ["Artifact status: Draft", "Artifact status: Superseded"]
    );
}

// ── The summary ────────────────────────────────────────────────────────────

/// Official v1; PRD v2 needs review in one part (v1 before it marked), UX
/// v1 current, Epic v1 reached with no part named, Story v1 unavailable.
fn mixed() -> ArtifactsWire {
    let mut prd = draft(2, DraftStandingWire::ReviewNeeded);
    prd.pending = Some(asks(&[(PREMISES, "Invariant 1 was revised.")], false));
    let mut marked = superseded(1);
    marked.status = ArtifactStatusWire::OfficialMarked;
    marked.mark = Some(ArtifactMarkWire {
        marked_by: "observer".into(),
        marked_topic_version: 4,
    });
    let mut epic = draft_of("Epic", 1, DraftStandingWire::ReviewNeeded);
    epic.pending = Some(asks(&[], true));
    artifacts(
        Some(official()),
        vec![
            draft_of("Story", 1, DraftStandingWire::SourceUnavailable),
            epic,
            draft_of("UX", 1, DraftStandingWire::Current),
            prd,
            marked,
        ],
    )
}

#[test]
fn the_summary_leads_with_what_needs_review() {
    let html = render_with(mixed(), Some(handoff(vec![record(1, false)], 1)), false);
    // The summary is the first thing the panel's read shows.
    assert!(
        html.contains("data-topic-version=\"6\"><section id=\"artifacts-summary\""),
        "{html}"
    );
    let t = topic();
    assert_in_order(
        &html,
        &[
            "<section id=\"artifacts-summary\"",
            ">What needs your review</h3>",
            "<ul id=\"artifacts-review\">",
            "href=\"#artifact-draft-2\"",
            ">PRD draft v2 needs review: 1 affected part — Premises and evidence.</a>",
            "href=\"#artifact-draft-epic-1\"",
            ">Epic draft v1: a recorded change reaches it but names no part, so it cannot be updated or marked yet.</a>",
            "href=\"#artifact-draft-story-1\"",
            ">Story draft v1 cannot be displayed: a source is unavailable.</a>",
            ">Artifact status</h3>",
            "<ul id=\"artifacts-status\"",
            "<li>Official version 1 · Decision wording v2 is the current official content.</li>",
            "<li>PRD draft v2: Draft.</li>",
            "<li>UX draft v1: Draft.</li>",
            "<li>Epic draft v1: Draft.</li>",
            "<li>Story draft v1: Draft.</li>",
            ">External handoff</h3>",
            "<ul id=\"artifacts-handoff\">",
            "<li>1 bundle exported; 0 recorded as delivered.</li>",
            &format!("href=\"/topics/{t}/handoff#handoff-record-1\""),
            ">Export 1 is not recorded as delivered.</a>",
            &format!("href=\"/topics/{t}/handoff\""),
            ">Prepare an external handoff</a>",
            "</section>",
            "id=\"artifact-official\"",
            "id=\"artifact-drafts\"",
        ],
    );
    // A kind whose newest draft needs nothing has no review line; each
    // review line is the review sentence's one link.
    assert_eq!(html.matches("class=\"artifact-panel__review\"").count(), 3);
    assert!(!html.contains("UX draft v1 needs review"), "{html}");
    // Nothing needs review: one sentence says so.
    let calm = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(
        calm.contains("<p id=\"artifacts-review-none\">No draft needs your review.</p>"),
        "{calm}"
    );
    assert!(!calm.contains("artifacts-review\""), "{calm}");
    // No official content and no draft: the status says so, the drafts are
    // the empty state.
    let empty = render(artifacts(None, vec![]));
    assert_in_order(
        &empty,
        &[
            "<ul id=\"artifacts-status\"",
            "<li>No official content yet</li>",
            "</ul>",
            "No bundle has been exported yet.",
            "No artifact drafts yet",
        ],
    );
}

#[test]
fn review_lines_name_only_the_newest_draft_of_each_kind() {
    // The superseded PRD v1 needs review and is reached by a recorded
    // change; its newer v2 needs nothing.
    let mut old = superseded(1);
    old.standing = DraftStandingWire::ReviewNeeded;
    old.impacts = vec![impact(1, Some(PREMISES), "Cause", Some(4), None)];
    let calm = artifacts(
        Some(official()),
        vec![draft(2, DraftStandingWire::Current), old.clone()],
    );
    assert_eq!(summary_of(&calm, None).review, []);
    // Positive control: the newest one reached by the same change has its
    // line, named by the part the change reaches.
    let mut newest = draft(2, DraftStandingWire::Current);
    newest.impacts = vec![impact(2, Some(PREMISES), "Cause", Some(4), None)];
    let reached = artifacts(Some(official()), vec![newest, old]);
    assert_eq!(
        summary_of(&reached, None).review,
        [ReviewLine::Parts {
            kind: "PRD".into(),
            version: 2,
            parts: vec![PREMISES.into()],
        }]
    );
    // Without a named part, the line still asks for review.
    let mut unnamed = draft(3, DraftStandingWire::ReviewNeeded);
    unnamed.impacts = vec![];
    assert_eq!(
        summary_of(&artifacts(Some(official()), vec![unnamed]), None).review,
        [ReviewLine::Needed {
            kind: "PRD".into(),
            version: 3,
        }]
    );
    // The parts the current input asks come first, each once.
    let mut asked = draft(4, DraftStandingWire::Current);
    asked.pending = Some(asks(
        &[(DISSENT, "a"), (DISSENT, "b"), (PREMISES, "c")],
        false,
    ));
    asked.impacts = vec![impact(4, Some("Official decision"), "Cause", None, None)];
    assert_eq!(
        summary_of(&artifacts(Some(official()), vec![asked]), None).review,
        [ReviewLine::Parts {
            kind: "PRD".into(),
            version: 4,
            parts: vec![DISSENT.into(), PREMISES.into()],
        }]
    );
}

#[test]
fn the_summary_counts_only_what_the_reads_hold() {
    let data = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    // The handoff read has not answered: one waiting line, no count.
    assert_eq!(summary_of(&data, None).handoff, [HandoffLine::Pending]);
    let waiting = render_with(data.clone(), None, false);
    assert!(waiting.contains("<li>Loading handoff…</li>"), "{waiting}");
    assert!(!waiting.contains("No bundle"), "{waiting}");
    // Its first read failed: it says so instead.
    let failed = render_with(data.clone(), None, true);
    assert!(
        failed.contains("<li>The handoff could not be loaded.</li>"),
        "{failed}"
    );
    // The records could not be read: that, never "none".
    let unreadable = HandoffCandidatesWire {
        records_unavailable: true,
        ..handoff(vec![], 0)
    };
    assert_eq!(
        summary_of(&data, Some(&unreadable)).handoff,
        [HandoffLine::Unreadable]
    );
    let html = render_with(data.clone(), Some(unreadable), false);
    assert!(
        html.contains("<li>The handoff records could not be read.</li>"),
        "{html}"
    );
    assert!(!html.contains("No bundle"), "{html}");
    // Positive control: a read with no export says none.
    assert_eq!(
        summary_of(&data, Some(&handoff(vec![], 0))).handoff,
        [HandoffLine::NoExports]
    );
    assert!(render(data.clone()).contains("<li>No bundle has been exported yet.</li>"));
    // The window holds the newest records: the total is the topic's, the
    // delivered count and the lines are only the records read.
    let mut changed = record(3, true);
    changed.comparison = Some(HandoffComparisonWire {
        changes: vec![HandoffChangeWire {
            item_title: "PRD draft v1".into(),
            text: "Changed.".into(),
            part: None,
        }],
        withdrawn_sources: false,
        unavailable: false,
    });
    let mut withdrawn = record(1, true);
    withdrawn.comparison = Some(HandoffComparisonWire {
        changes: vec![],
        withdrawn_sources: true,
        unavailable: false,
    });
    let mut same = record(4, true);
    same.comparison = Some(HandoffComparisonWire {
        changes: vec![],
        withdrawn_sources: false,
        unavailable: false,
    });
    let read = handoff(vec![same, changed, record(2, false), withdrawn], 25);
    assert_eq!(
        summary_of(&data, Some(&read)).handoff,
        [
            HandoffLine::Exports {
                exports: 25,
                delivered: 3,
            },
            HandoffLine::ChangedSinceDelivery(3),
            HandoffLine::NotDelivered(2),
            HandoffLine::ChangedSinceDelivery(1),
        ]
    );
    let html = render_with(data, Some(read), false);
    assert_in_order(
        &html,
        &[
            "<li>25 bundles exported; 3 recorded as delivered.</li>",
            "Export 3 changed since delivery.",
            "Export 2 is not recorded as delivered.",
            "Export 1 changed since delivery.",
        ],
    );
}

#[test]
fn the_artifact_panel_holds_exactly_one_reflected_cursor() {
    let html = render_area(Some(mixed()), Some(handoff(vec![record(1, false)], 1)));
    let panel = &html[span_of(&html, "<div id=\"artifact-panel\"", "</section>").start..];
    assert_eq!(panel.matches("data-reflected-cursor=").count(), 1, "{html}");
    // It is the artifacts read's (the frame's test cursor `c4`); the handoff
    // read's (`c5`) is the handoff screen's, never this one's.
    assert!(panel.contains("data-reflected-cursor=\"c4\""), "{html}");
    assert!(!html.contains("\"c5\""), "{html}");
    // The handoff lines are there all the same.
    assert!(
        html.contains("Export 1 is not recorded as delivered."),
        "{html}"
    );
    assert!(
        html.contains("data-area=\"artifacts\"")
            && html.contains("data-component=\"artifact-panel\""),
        "{html}"
    );
    // Before the artifacts read answers: the loading line, no cursor.
    let loading = render_area(None, None);
    assert!(loading.contains("Loading artifacts…"), "{loading}");
    assert!(!loading.contains("data-reflected-cursor"), "{loading}");
}

#[test]
fn draft_text_and_lineage_are_on_demand_and_the_comparison_is_not() {
    let mut updated = draft(2, DraftStandingWire::ReviewNeeded);
    updated.pending = Some(asks(&[(PREMISES, "Invariant 1 was revised.")], false));
    updated.update = Some(ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: false,
        parts: vec![diff(PREMISES, true, true)],
    });
    let html = render(artifacts(Some(official()), vec![updated, superseded(1)]));
    // The text and the lineage: each in its own closed detail disclosure,
    // mounted (their content is in the page).
    let text = span_of(&html, "<details id=\"artifact-draft-2-text\"", "</details>");
    let sources = span_of(
        &html,
        "<details id=\"artifact-draft-2-sources\"",
        "</details>",
    );
    for (span, inner, summary) in [
        (
            &text,
            "<pre id=\"artifact-draft-2-body\"",
            "Draft text (generated, not the official wording)",
        ),
        (&sources, "<ul id=\"artifact-draft-2-lineage\"", "Lineage"),
    ] {
        let block = &html[span.clone()];
        assert!(block.contains(inner), "{inner}: {block}");
        assert!(block.contains(summary), "{summary}: {block}");
        assert!(
            block.contains("data-component=\"detail-disclosure\""),
            "{block}"
        );
        let open_tag = &block[..block.find('>').expect("tag")];
        assert!(!open_tag.contains("open"), "{open_tag}");
    }
    // What the input asks and the comparison are the default view: outside
    // both disclosures.
    for shown in [
        "<section id=\"artifact-draft-2-pending\"",
        "Affected part: Premises and evidence",
        "<section id=\"artifact-draft-2-update\"",
        "data-side=\"before\"",
        "data-side=\"after\"",
        "Before of Premises and evidence",
        "After of Premises and evidence",
        "class=\"draft-record__compare\"",
    ] {
        let at = html
            .find(shown)
            .unwrap_or_else(|| panic!("{shown}: {html}"));
        assert!(
            !text.contains(&at) && !sources.contains(&at),
            "{shown} is on demand: {html}"
        );
    }
}

#[test]
fn links_carry_no_surface_code() {
    let mut reached = draft(2, DraftStandingWire::ReviewNeeded);
    reached.impacts = vec![impact(2, Some(PREMISES), "Cause", Some(4), None)];
    // A server-written lineage sentence that names a surface stays as it
    // was written.
    reached.sections[0].lineage = vec![entry("Agreed on the decision screen (S-08)", None, None)];
    let html = render_with(
        artifacts(Some(official()), vec![reached]),
        Some(handoff(vec![record(1, false)], 1)),
        false,
    );
    // Positive control: the scan finds the server's sentence.
    assert_eq!(html.matches("(S-").count(), 1, "{html}");
    assert!(
        html.contains("Agreed on the decision screen (S-08)"),
        "{html}"
    );
    for link in [
        ">Open the official content</a>",
        ">Open the recorded change</a>",
        ">Prepare an external handoff</a>",
        ">Export 1 is not recorded as delivered.</a>",
        ">PRD draft v2 needs review: 1 affected part — Premises and evidence.</a>",
    ] {
        assert!(html.contains(link), "{link}: {html}");
    }
    let without_server = html.replace("Agreed on the decision screen (S-08)", "");
    assert!(!without_server.contains("(S-"), "{without_server}");
}

#[test]
fn the_impact_link_moves_to_the_impact_area() {
    let mut reached = draft(2, DraftStandingWire::ReviewNeeded);
    reached.impacts = vec![impact(2, Some(PREMISES), "Cause", Some(4), None)];
    let html = render(artifacts(Some(official()), vec![reached]));
    // The frame's topic link (a move through the router), to the change row
    // of the impact area.
    assert!(
        html.contains("<a class=\"link-control\" href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v4\">Open the recorded change</a>"),
        "{html}"
    );
    // So is the official content, on the overview.
    assert!(
        html.contains("<a id=\"artifact-official-link\" class=\"link-control\" href=\"/topic/00000000-0000-0000-0000-000000000007#official-content-heading\">Open the official content</a>"),
        "{html}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_handoff_read_shows_none_of_its_earlier_records_on_the_artifacts_screen() {
    let held = handoff(vec![record(1, false)], 1);
    let exports = en(Msg::ExportsLine {
        exports: 1,
        delivered: 0,
    });
    let not_delivered = en(Msg::NotDeliveredLine { export: 1 });
    // Positive control: the applied read's counts and link are shown.
    let shown = render_area(Some(mixed()), Some(held.clone()));
    assert!(shown.contains(&exports), "{shown}");
    assert!(shown.contains(&not_delivered), "{shown}");
    // The next read fails: the failure sentence, and nothing it held.
    let mut dom = area_dom(Some(mixed()), Some(held), true);
    for _ in 0..8 {
        tokio::select! {
            biased;
            () = dom.wait_for_work() => {}
            () = tokio::task::yield_now() => {}
        }
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<li>The handoff could not be loaded.</li>"),
        "{html}"
    );
    assert!(!html.contains(&exports), "{html}");
    assert!(!html.contains(&not_delivered), "{html}");
    assert!(!html.contains("#handoff-record-1"), "{html}");
}
