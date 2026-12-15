use super::*;
use crate::context_header::{ContentView, TopicContext};
use crate::form::tests::fixtures;
use crate::test_support::has_uuid;
use crate::topic_frame::PanelSnapshot;
use ideapot_wire::ArtifactImpactWire;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn en() -> Text {
    Text::english()
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

pub(crate) fn statement_source(number: u64, version: u64, current: u64) -> ConceptSourceWire {
    ConceptSourceWire {
        kind: ConceptSourceKindWire::Statement,
        handle: number,
        title: None,
        version,
        current_version: current,
        connector: false,
    }
}

pub(crate) fn material_source(
    handle: u64,
    title: &str,
    version: u64,
    current: u64,
) -> ConceptSourceWire {
    ConceptSourceWire {
        kind: ConceptSourceKindWire::Material,
        handle,
        title: Some(title.into()),
        version,
        current_version: current,
        connector: false,
    }
}

pub(crate) fn version_of(
    version: u64,
    text: &str,
    by: &str,
    reason: Option<&str>,
    sources: Vec<ConceptSourceWire>,
) -> MeaningVersionWire {
    MeaningVersionWire {
        version,
        text: text.into(),
        recorded_by: by.into(),
        reason: reason.map(Into::into),
        sources,
        correction_impact: None,
    }
}

pub(crate) fn meaning_of(
    meaning: u64,
    current: MeaningVersionWire,
    previous: Vec<MeaningVersionWire>,
) -> MeaningWire {
    MeaningWire {
        meaning,
        current,
        previous,
    }
}

pub(crate) fn concept_of(
    concept: u64,
    term: &str,
    by: &str,
    meanings: Vec<MeaningWire>,
) -> ConceptWire {
    ConceptWire {
        concept,
        term: term.into(),
        recorded_by: by.into(),
        meanings,
    }
}

fn draft_part(part: Option<&str>) -> ArtifactImpactWire {
    ArtifactImpactWire {
        kind: "PRD".into(),
        draft_version: 2,
        official_version: 1,
        generated_topic_version: 3,
        current_topic_version: 6,
        part: part.map(Into::into),
        reconsideration: None,
        cause: "Concept 1, meaning 1 was corrected: version 1 → 2.".into(),
        change_topic_version: Some(5),
    }
}

fn linked_claim(claim: u64, review: ImpactClaimReviewWire) -> CorrectionClaimWire {
    CorrectionClaimWire {
        claim,
        linked_version: 1,
        text: format!("Claim {claim} excerpt"),
        epistemic_state: None,
        condition: None,
        review,
    }
}

/// Claim 1 at the linked version: a conditional assumption with its
/// condition.
fn conditional_claim() -> CorrectionClaimWire {
    CorrectionClaimWire {
        epistemic_state: Some("Conditional assumption".into()),
        condition: Some("If invoices are monthly".into()),
        ..linked_claim(1, ImpactClaimReviewWire::ReviewNeeded)
    }
}

/// What correcting v1 to v2 reached: three claims, a decision wording, an
/// official record, a client statement and a dependent meaning; it reached
/// the decision, opened reconsideration 1 and has its row on S-09.
pub(crate) fn reached_impact() -> CorrectionImpactWire {
    CorrectionImpactWire {
        decision: CorrectionDecisionWire::Reached,
        claims: vec![
            conditional_claim(),
            linked_claim(2, ImpactClaimReviewWire::ReviewedSince),
            linked_claim(3, ImpactClaimReviewWire::NotApplicable),
        ],
        wordings: vec![2],
        officials: vec![1],
        statements: vec![CorrectionStatementWire {
            statement: 3,
            version: 1,
        }],
        dependent_meanings: vec![CorrectionDependentWire {
            concept: 2,
            meaning: 3,
        }],
        generated_drafts: vec![draft_part(Some("Premises and evidence")), draft_part(None)],
        generated_drafts_unavailable: false,
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true,
        }),
        change_anchor: Some("impact-change-v5".into()),
    }
}

/// What correcting v2 to v3 reached: no recorded link, one dependent
/// meaning; it joined reconsideration 1 and its drafts could not be
/// assessed.
pub(crate) fn unlinked_impact() -> CorrectionImpactWire {
    CorrectionImpactWire {
        decision: CorrectionDecisionWire::NotReached,
        claims: vec![],
        wordings: vec![],
        officials: vec![],
        statements: vec![],
        dependent_meanings: vec![CorrectionDependentWire {
            concept: 2,
            meaning: 3,
        }],
        generated_drafts: vec![],
        generated_drafts_unavailable: true,
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: false,
        }),
        change_anchor: None,
    }
}

/// A correction that left two linked claims to review without reaching the
/// decision.
fn review_impact() -> CorrectionImpactWire {
    CorrectionImpactWire {
        decision: CorrectionDecisionWire::NotReached,
        claims: vec![
            linked_claim(4, ImpactClaimReviewWire::ReviewNeeded),
            linked_claim(5, ImpactClaimReviewWire::ReviewNeeded),
            linked_claim(6, ImpactClaimReviewWire::ReviewedSince),
        ],
        reconsideration: None,
        change_anchor: None,
        ..unlinked_impact()
    }
}

/// Meaning 1 of concept 1 at v3 (impact `current`) with v2 (impact
/// `earlier`) and v1 (no impact) before it.
pub(crate) fn corrected_meaning(
    current: CorrectionImpactWire,
    earlier: CorrectionImpactWire,
) -> MeaningWire {
    let mut third = version_of(3, "Third", "owner", Some("Why 3"), vec![]);
    third.correction_impact = Some(current);
    let mut second = version_of(2, "Second", "observer", Some("Why 2"), vec![]);
    second.correction_impact = Some(earlier);
    meaning_of(
        1,
        third,
        vec![second, version_of(1, "First", "owner", None, vec![])],
    )
}

/// Relation 1 (corrected once, with a condition, a reason and sources) and
/// relation 2 (retracted).
fn relations() -> Vec<RelationWire> {
    vec![
        RelationWire {
            relation: 1,
            recorded_by: "observer".into(),
            current: RelationVersionWire {
                version: 2,
                from: end(1, 1, 2),
                to: end(2, 3, 1),
                relation_type: RelationTypeWire::DependsOn,
                condition: Some("If invoices are monthly".into()),
                recorded_by: "owner".into(),
                reason: Some("The ledger meaning was clarified".into()),
                sources: vec![
                    material_source(1, "Interview notes", 1, 1),
                    statement_source(3, 1, 1),
                ],
            },
            previous: vec![RelationVersionWire {
                version: 1,
                from: end(1, 1, 1),
                to: end(1, 2, 1),
                relation_type: RelationTypeWire::RelatedTo,
                condition: None,
                recorded_by: "observer".into(),
                reason: None,
                sources: vec![],
            }],
            retracted: None,
        },
        RelationWire {
            relation: 2,
            recorded_by: "owner".into(),
            current: RelationVersionWire {
                version: 1,
                from: end(1, 2, 1),
                to: end(2, 3, 1),
                relation_type: RelationTypeWire::Disputes,
                condition: None,
                recorded_by: "owner".into(),
                reason: None,
                sources: vec![],
            },
            previous: vec![],
            retracted: Some(RetractionWire {
                version: 1,
                recorded_by: "observer".into(),
                reason: "Recorded by mistake".into(),
            }),
        },
    ]
}

fn target(kind: LinkTargetKindWire, handle: u64) -> LinkedTargetWire {
    LinkedTargetWire {
        kind,
        handle,
        recorded_version: 1,
        current_version: 1,
        changed: false,
        text: None,
        epistemic_state: None,
        condition: None,
        uncertainty: None,
        standing: None,
        superseded: false,
    }
}

/// Link 1 to a claim that moved on since it was linked; link 2 to a client
/// statement at its current version, with no recorded text.
fn links() -> Vec<MeaningLinkWire> {
    vec![
        MeaningLinkWire {
            link: 1,
            recorded_by: "owner".into(),
            current: LinkVersionWire {
                version: 1,
                meaning: end(1, 1, 2),
                target: LinkedTargetWire {
                    current_version: 3,
                    changed: true,
                    text: Some("Invoices are monthly".into()),
                    epistemic_state: Some("Unverified".into()),
                    condition: Some("If the pilot runs".into()),
                    ..target(LinkTargetKindWire::Claim, 2)
                },
                condition: Some("If billing stays monthly".into()),
                recorded_by: "owner".into(),
                reason: None,
                sources: vec![material_source(1, "Interview notes", 1, 1)],
            },
            previous: vec![],
            retracted: None,
        },
        MeaningLinkWire {
            link: 2,
            recorded_by: "observer".into(),
            current: LinkVersionWire {
                version: 1,
                meaning: end(2, 3, 1),
                target: target(LinkTargetKindWire::Statement, 4),
                condition: None,
                recorded_by: "observer".into(),
                reason: None,
                sources: vec![],
            },
            previous: vec![],
            retracted: None,
        },
    ]
}

/// The link targets a member may choose: claim 2 at version 3 (with its state
/// and condition), the decision wording at version 2 and client statement 4.
pub(crate) fn target_candidates() -> Vec<LinkTargetCandidateWire> {
    let candidate = |kind, handle, version, text: &str| LinkTargetCandidateWire {
        kind,
        handle,
        version,
        text: Some(text.into()),
        epistemic_state: None,
        condition: None,
        uncertainty: None,
        standing: None,
    };
    vec![
        LinkTargetCandidateWire {
            epistemic_state: Some("Unverified".into()),
            condition: Some("If the pilot runs".into()),
            ..candidate(LinkTargetKindWire::Claim, 2, 3, "Invoices are monthly")
        },
        candidate(LinkTargetKindWire::Decision, 0, 2, "Adopt monthly invoices"),
        candidate(LinkTargetKindWire::Statement, 4, 1, "We bill monthly"),
    ]
}

pub(crate) fn read_of(concepts: Vec<ConceptWire>) -> ConceptsWire {
    ConceptsWire {
        schema_version: 1,
        topic_version: 6,
        read_at_micros: 5_000_000,
        candidate_snapshot: 4,
        concepts,
        material_candidates: vec![
            ConceptMaterialCandidateWire {
                handle: 1,
                title: "Interview notes".into(),
                version: 1,
            },
            ConceptMaterialCandidateWire {
                handle: 2,
                title: "Call log".into(),
                version: 2,
            },
        ],
        statement_candidates: vec![ConceptStatementCandidateWire {
            statement: 3,
            version: 1,
        }],
        relations: Vec::new(),
        links: Vec::new(),
        link_snapshot: 11,
        target_snapshot: 12,
        target_candidates: Vec::new(),
    }
}

/// Two concepts (the first with two independent meanings, its first
/// corrected once with sources and a reason, its correction reaching the
/// decision), the second's meaning left claims to review; relation 1 in
/// force with a condition, relation 2 retracted; link 1 to a claim, link 2
/// to a client statement; the link targets claim 2 (at version 3), the
/// decision wording and client statement 4.
pub(crate) fn screen_read() -> ConceptsWire {
    let mut first = version_of(
        2,
        "A billing party, corrected",
        "observer",
        Some("The first wording missed invoices"),
        vec![
            material_source(1, "Interview notes", 1, 1),
            statement_source(3, 1, 1),
        ],
    );
    first.correction_impact = Some(reached_impact());
    let mut ledger = version_of(1, "A ledger heading", "observer", None, vec![]);
    ledger.correction_impact = Some(review_impact());
    ConceptsWire {
        relations: relations(),
        links: links(),
        target_candidates: target_candidates(),
        ..read_of(vec![
            concept_of(
                1,
                "Account",
                "owner",
                vec![
                    meaning_of(
                        1,
                        first,
                        vec![version_of(
                            1,
                            "A billing party",
                            "a former member",
                            None,
                            vec![],
                        )],
                    ),
                    meaning_of(
                        2,
                        version_of(1, "A login identity", "observer", None, vec![]),
                        vec![],
                    ),
                ],
            ),
            concept_of(2, "Ledger", "observer", vec![meaning_of(3, ledger, vec![])]),
        ])
    }
}

fn impact_read(meaning: MeaningWire) -> ConceptsWire {
    ConceptsWire {
        material_candidates: vec![],
        statement_candidates: vec![],
        ..read_of(vec![concept_of(1, "Account", "owner", vec![meaning])])
    }
}

pub(crate) fn assert_in_order(html: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        match html[from..].find(part) {
            Some(at) => from += at + part.len(),
            None => panic!("`{part}` missing or out of order in {html}"),
        }
    }
}

/// The part of `html` between the first `from` and the first `to` after it.
pub(crate) fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("`{from}` missing in {html}"));
    let rest = &html[start..];
    let end = rest
        .find(to)
        .unwrap_or_else(|| panic!("`{to}` missing after `{from}` in {html}"));
    &rest[..end]
}

fn settle(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

// ── Rendering ──────────────────────────────────────────────────────────────

#[component]
fn ListHarness(data: ConceptsWire, failed: bool) -> Element {
    crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    rsx! {
        RelationList {
            topic_id: topic(),
            snapshot: Rc::new(PanelSnapshot { data: Rc::new(data), cursor: "c1".into(), minimum: None, reload: 0 }),
            failed,
        }
    }
}

/// The relation-list of one applied read (`failed`: the read after it
/// failed to refresh), in a topic frame.
fn render_list(data: ConceptsWire, failed: bool) -> String {
    let mut dom = VirtualDom::new_with_props(ListHarness, ListHarnessProps { data, failed });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    settle(&mut dom);
    dioxus_ssr::render(&dom)
}

/// Whether the screen has opened the frame's concepts read.
#[derive(Clone, Copy)]
struct Opened(Signal<Option<Signal<bool>>>);

#[component]
fn ScreenHarness(concepts: Option<ConceptsWire>) -> Element {
    let frame = crate::test_support::provide_frame_with(
        &fixtures::topic_data(vec![]),
        None,
        None,
        concepts,
    );
    let mut opened = use_context::<Opened>().0;
    use_hook(|| opened.set(Some(frame.concepts_active)));
    rsx! {
        ConceptsArea { topic_id: topic().to_string() }
    }
}

/// The whole screen in its frame, the concepts read applied (or not yet
/// answered), and whether the screen opened the frame's read.
fn render_screen(concepts: Option<ConceptsWire>) -> (String, bool) {
    let mut dom = VirtualDom::new_with_props(ScreenHarness, ScreenHarnessProps { concepts });
    crate::test_support::provide_frame_roots(&mut dom);
    let opened = dom.in_scope(ScopeId::ROOT, || Opened(Signal::new(None)));
    dom.provide_root_context(opened);
    dom.rebuild_in_place();
    settle(&mut dom);
    let active = dom
        .in_runtime(|| (*opened.0.peek()).map(|active| *active.peek()))
        .expect("the frame state");
    (dioxus_ssr::render(&dom), active)
}

// ── The frame's read and the screen ────────────────────────────────────────

#[test]
fn the_screen_opens_the_frames_read_and_says_it_is_loading_until_it_answers() {
    let (html, active) = render_screen(None);
    assert!(active, "the screen's first mount starts the frame's read");
    assert_in_order(
        &html,
        &[
            "<section id=\"concepts\" class=\"section stack\" data-area=\"concepts\" aria-labelledby=\"concepts-heading\"",
            "<h2 id=\"concepts-heading\" class=\"type-heading\">Concepts and relations</h2>",
            "<p id=\"concepts-description\" class=\"type-body\">Different meanings remain separate; recording a meaning is not agreement or verification.</p>",
            "<p role=\"status\" class=\"type-meta\">Loading concepts…</p>",
        ],
    );
    assert!(!html.contains("data-reflected-cursor"), "{html}");
    assert!(!html.contains("relation-list"), "{html}");
    // Positive control: an answered read draws the list and its cursor.
    let (read, _) = render_screen(Some(screen_read()));
    assert!(read.contains("data-reflected-cursor=\"c1\""), "{read}");
    assert!(read.contains("data-component=\"relation-list\""), "{read}");
    assert!(!read.contains("Loading concepts"), "{read}");
}

#[test]
fn nothing_the_screen_renders_names_an_identifier() {
    assert!(has_uuid("x 00000000-0000-0000-0000-000000000007 y"));
    assert!(!has_uuid("Concept 1: Account 2026-11-09"));
    let (html, _) = render_screen(Some(screen_read()));
    // Every form and record is drawn, so the check covers them all.
    for drawn in [
        "<li id=\"concept-1\"",
        "<li id=\"meaning-3\"",
        "<li id=\"relation-2\"",
        "<li id=\"link-2\"",
        "aria-label=\"Create concept\"",
        "aria-label=\"Correct link\"",
    ] {
        assert!(html.contains(drawn), "{drawn}: {html}");
    }
    // The topic id is the only identifier, in the links to other areas.
    assert!(html.contains(&topic().to_string()), "{html}");
    let without_topic = html.replace(&topic().to_string(), "");
    assert!(!has_uuid(&without_topic), "{without_topic}");
    // Positive control: the same check finds an identifier planted in what
    // the read gives.
    let mut planted = screen_read();
    planted.concepts[1].term = Uuid::from_u128(0xfeed).to_string();
    let (html, _) = render_screen(Some(planted));
    assert!(has_uuid(&html.replace(&topic().to_string(), "")));
    // No surface code (of any screen), transport wording or way back of the
    // old screen.
    let (html, _) = render_screen(Some(screen_read()));
    for absent in ["(S-0", "Reload concept", "Read at", "← Topic", "Topic v6"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

// ── The summary ────────────────────────────────────────────────────────────

#[test]
fn the_summary_comes_first_and_counts_only_what_the_read_holds() {
    let read = screen_read();
    let summary = summary_of(&read);
    assert_eq!((summary.concepts, summary.meanings), (2, 3));
    assert_eq!(
        summary.relations,
        RelationCounts {
            active: 1,
            conditional: 1,
            retracted: 1
        }
    );
    assert_eq!(summary.links, 2);
    let html = render_list(read.clone(), false);
    // The relation-list opens with the summary, then the note.
    assert!(
        html.contains("data-component=\"relation-list\"><section id=\"concepts-summary\" class=\"relation-list__summary\" aria-labelledby=\"concepts-summary-heading\"><h3 id=\"concepts-summary-heading\" class=\"type-label\">Summary</h3>"),
        "{html}"
    );
    let routes = "/topics/00000000-0000-0000-0000-000000000007";
    let section = between(&html, "<section id=\"concepts-summary\"", "</section>");
    assert_in_order(
        section,
        &[
            "<p id=\"concepts-summary-count\">Concepts: 2 · meanings: 3</p>",
            "<a class=\"link-control\" href=\"#concept-1\">“Account” has 2 separate meanings.</a>",
            "<p id=\"concepts-summary-relations\" class=\"relation-list__condition\"><a class=\"link-control\" href=\"#relations-links-heading\">1 relation in force, 1 with a condition; 1 retracted.</a></p>",
            "<p id=\"concepts-summary-links\">2 links to claims, the decision wording, the official record or client statements.</p>",
            "<p id=\"concepts-summary-meaning-1\" class=\"relation-list__impact\">Concept 1, meaning 1: the correction reached the decision.",
            &format!("<a class=\"link-control\" href=\"{routes}/impact#impact-change-v5\">Review the impact</a></p>"),
            "<p id=\"concepts-summary-meaning-3\">Concept 2, meaning 3: 2 linked claims need review after the correction.</p>",
        ],
    );
    assert_in_order(
        &html,
        &[
            "</section><p id=\"relations-links-note\" class=\"type-meta\">Conditions and if premises are not verified facts.</p>",
            "id=\"create-concept-toggle\"",
            "<ol id=\"concept-list\"",
            "<section id=\"relations-links\"",
        ],
    );
    // A link the viewer may not see is in no count; a retracted one is not
    // in force; with none in force there is no links line at all.
    let mut fewer = read.clone();
    fewer.links.truncate(1);
    assert!(render_list(fewer.clone(), false)
        .contains("<p id=\"concepts-summary-links\">1 link to claims, the decision wording, the official record or client statements.</p>"));
    fewer.links[0].retracted = Some(RetractionWire {
        version: 1,
        recorded_by: "owner".into(),
        reason: "r".into(),
    });
    assert_eq!(summary_of(&fewer).links, 0);
    let none = render_list(fewer, false);
    assert!(!none.contains("concepts-summary-links"), "{none}");
    // No relation at all: no relations line (the relations section says so).
    let mut bare = read.clone();
    bare.relations.clear();
    let bare = render_list(bare, false);
    assert!(!bare.contains("concepts-summary-relations"), "{bare}");
    // A topic without concepts says so in place of the summary.
    let empty = render_list(read_of(vec![]), false);
    assert!(!empty.contains("concepts-summary"), "{empty}");
    assert!(
        empty.contains("data-component=\"relation-list\"><div class=\"empty-state\" data-component=\"empty-state\" role=\"status\"><p class=\"empty-state__text\">No concepts in this topic yet.</p></div>"),
        "{empty}"
    );
    assert!(!empty.contains("concept-list"), "{empty}");
    assert!(empty.contains("aria-label=\"Create concept\""), "{empty}");
}

#[test]
fn a_concept_with_several_meanings_is_named_in_the_summary() {
    let read = screen_read();
    assert_eq!(
        summary_of(&read).several,
        vec![(1, "Account".to_owned(), 2)]
    );
    let html = render_list(read.clone(), false);
    let section = between(&html, "<section id=\"concepts-summary\"", "</section>");
    assert!(
        section.contains("“Account” has 2 separate meanings."),
        "{section}"
    );
    assert!(!section.contains("“Ledger”"), "{section}");
    // Once every concept has one meaning, no concept is named.
    let mut single = read;
    single.concepts[0].meanings.truncate(1);
    let html = render_list(single, false);
    let section = between(&html, "<section id=\"concepts-summary\"", "</section>");
    assert!(section.contains("Concepts: 2 · meanings: 2"), "{section}");
    assert!(!section.contains("separate meanings"), "{section}");
}

#[test]
fn a_correction_that_reached_the_decision_leads_to_its_recorded_change() {
    let routes = "/topics/00000000-0000-0000-0000-000000000007";
    let read = screen_read();
    assert_eq!(
        summary_of(&read).corrections,
        vec![
            CorrectionLine {
                concept: 1,
                meaning: 1,
                reached: true,
                claims: 1,
                anchor: Some("impact-change-v5".into()),
            },
            CorrectionLine {
                concept: 2,
                meaning: 3,
                reached: false,
                claims: 2,
                anchor: None,
            },
        ]
    );
    let html = render_list(read.clone(), false);
    let line = between(&html, "<p id=\"concepts-summary-meaning-1\"", "</p>");
    assert!(
        line.contains(&format!(
            "href=\"{routes}/impact#impact-change-v5\">Review the impact</a>"
        )),
        "{line}"
    );
    // The impact itself leads to the same recorded change.
    assert!(
        html.contains(&format!("<a id=\"meaning-1-v2-impact-change\" class=\"link-control\" href=\"{routes}/impact#impact-change-v5\">Open the recorded change</a>")),
        "{html}"
    );
    // A correction that neither reached the decision nor left a claim to
    // review is not in the summary.
    let mut quiet = read;
    quiet.concepts[0].meanings[0].current.correction_impact = Some(unlinked_impact());
    quiet.concepts[1].meanings[0].current.correction_impact = None;
    assert!(summary_of(&quiet).corrections.is_empty());
    let html = render_list(quiet, false);
    assert!(!html.contains("concepts-summary-meaning-"), "{html}");
}

// ── Concept records ────────────────────────────────────────────────────────

#[test]
fn a_concept_list_keeps_every_concept_and_every_meaning_apart_in_number_order() {
    let html = render_list(screen_read(), false);
    assert_in_order(
        &html,
        &[
            "<ol id=\"concept-list\" class=\"item-list\" aria-label=\"Concepts\"",
            "<li id=\"concept-1\" class=\"concept-record\" tabindex=\"-1\"",
            "<h3 class=\"type-heading\">Concept 1: Account</h3>",
            "<p class=\"type-meta\">Recorded by owner</p>",
            "<ol id=\"concept-1-meanings\" class=\"item-list\" aria-label=\"Meanings of concept 1\"",
            "<li id=\"meaning-1\" class=\"concept-record__meaning\" tabindex=\"-1\"",
            "<h4 class=\"type-label\">Meaning 1</h4>",
            "A billing party, corrected",
            "<li id=\"meaning-2\"",
            "A login identity",
            "id=\"add-meaning-1-toggle\"",
            "<li id=\"concept-2\"",
            "Concept 2: Ledger",
            "<li id=\"meaning-3\"",
            "A ledger heading",
        ],
    );
    assert_eq!(html.matches("<li id=\"concept-").count(), 2);
    // Lists, not articles (the Q&A specs index `article`).
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn a_version_shows_its_labelled_facts_and_the_sources_block_only_with_a_source() {
    let html = render_list(screen_read(), false);
    let current = between(&html, "<dl id=\"meaning-1-current\"", "</dl>");
    assert_in_order(
        current,
        &[
            "class=\"facts\"",
            "<dt>Meaning</dt><dd>A billing party, corrected</dd>",
            "<dt>Version</dt><dd>2</dd>",
            "<dt>Recorded by</dt><dd>observer</dd>",
            "<dt>Correction reason</dt><dd>The first wording missed invoices</dd>",
            "<dt>Sources</dt>",
            "Material: Interview notes · Version 1",
            "Statement 3 · Version 1",
        ],
    );
    let first = between(&html, "<dl id=\"meaning-2-current\"", "</dl>");
    assert!(!first.contains("Correction reason"), "{first}");
    assert!(!first.contains("Sources"), "{first}");
    for absent in ["No visible sources.", "No sources", "source(s)"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn history_and_impact_of_earlier_versions_are_on_demand() {
    let read = impact_read(corrected_meaning(unlinked_impact(), reached_impact()));
    let html = render_list(read, false);
    // The current version and its impact are in the default view, outside
    // any disclosure; the earlier versions and their impact are inside one.
    let meaning = between(&html, "<li id=\"meaning-1\"", "<details");
    assert!(
        meaning.contains("<dl id=\"meaning-1-current\""),
        "{meaning}"
    );
    assert!(
        meaning.contains("<section id=\"meaning-1-v3-impact\""),
        "{meaning}"
    );
    assert!(!meaning.contains("meaning-1-v2"), "{meaning}");
    let earlier = between(
        &html,
        "<details id=\"meaning-1-previous\" class=\"detail-disclosure\" data-component=\"detail-disclosure\">",
        "</details>",
    );
    assert_in_order(
        earlier,
        &[
            "<span class=\"detail-disclosure__text\">Previous versions</span>",
            "<ol class=\"item-list\" aria-label=\"Previous versions\"",
            "<li id=\"meaning-1-v2\"",
            "<dl id=\"meaning-1-v2-record\"",
            "<section id=\"meaning-1-v2-impact\"",
            "<li id=\"meaning-1-v1\"",
            "<dd>First</dd>",
        ],
    );
    assert!(!earlier.contains("Third"), "{earlier}");
    assert!(!html.contains("<details open"), "{html}");
    // A relation's earlier versions too.
    let html = render_list(screen_read(), false);
    let relation = between(
        &html,
        "<details id=\"relation-1-previous\" class=\"detail-disclosure\"",
        "</details>",
    );
    assert_in_order(
        relation,
        &[
            "Previous versions</span>",
            "<li id=\"relation-1-v1\"",
            "<p id=\"relation-1-v1-record-sentence\"",
            "is related to",
        ],
    );
    // A meaning without an earlier version has no disclosure.
    assert!(!html.contains("meaning-2-previous"), "{html}");
}

#[test]
fn every_corrected_version_shows_what_its_recorded_links_reached() {
    let html = render_list(
        impact_read(corrected_meaning(unlinked_impact(), reached_impact())),
        false,
    );
    let routes = "/topics/00000000-0000-0000-0000-000000000007";
    let current = between(&html, "<section id=\"meaning-1-v3-impact\"", "</section>");
    assert_in_order(
        current,
        &[
            "data-correction-decision=\"not_reached\" aria-labelledby=\"meaning-1-v3-impact-heading\"",
            "<p id=\"meaning-1-v3-impact-heading\" class=\"type-label\">Correction impact</p>",
            "<p id=\"meaning-1-v3-impact-none\">No recorded links reach claims or decisions; other dependence is not known.</p>",
            "<ul id=\"meaning-1-v3-impact-dependents\"><li>Dependent meaning 2.3</li></ul>",
            "<p id=\"meaning-1-v3-impact-reconsideration\">Joined open reconsideration 1</p>",
            "<p id=\"meaning-1-v3-impact-generated-drafts-unavailable\" role=\"status\">Generated artifact drafts could not be assessed.</p>",
        ],
    );
    for absent in [
        "Recorded links at the earlier meaning",
        "Decision impact",
        "Open the recorded change",
        "-generated-drafts\"",
    ] {
        assert!(!current.contains(absent), "{absent}: {current}");
    }
    let earlier = between(&html, "<section id=\"meaning-1-v2-impact\"", "</section>");
    assert_in_order(
        earlier,
        &[
            "Correction impact</p>",
            "<p id=\"meaning-1-v2-impact-links-label\">Recorded links at the earlier meaning</p>",
            "<li id=\"meaning-1-v2-impact-claim-1\" class=\"claim-record\" data-component=\"claim-record\" data-claim-review=\"review_needed\"><p class=\"claim-record__row\">Linked claim 1 v1</p><p class=\"claim-record__row pre-wrap\">Claim 1 excerpt</p><p class=\"claim-record__row\">Claim state: Conditional assumption</p><p class=\"claim-record__row pre-wrap\">Condition: If invoices are monthly</p><p class=\"claim-record__row\">Review needed</p></li>",
            "<li id=\"meaning-1-v2-impact-claim-2\" class=\"claim-record\" data-component=\"claim-record\" data-claim-review=\"reviewed_since\"><p class=\"claim-record__row\">Linked claim 2 v1</p><p class=\"claim-record__row pre-wrap\">Claim 2 excerpt</p><p class=\"claim-record__row\">Reviewed since</p></li>",
            "<li id=\"meaning-1-v2-impact-claim-3\" class=\"claim-record\" data-component=\"claim-record\" data-claim-review=\"not_applicable\"><p class=\"claim-record__row\">Linked claim 3 v1</p><p class=\"claim-record__row pre-wrap\">Claim 3 excerpt</p></li>",
            "<li>Decision wording v2</li>",
            "<li>Official record v1</li>",
            "<li>Client statement 3 v1</li>",
            "<ul id=\"meaning-1-v2-impact-dependents\"><li>Dependent meaning 2.3</li></ul>",
            "<p id=\"meaning-1-v2-impact-decision\">Decision impact: reached</p>",
            "<p id=\"meaning-1-v2-impact-reconsideration\">Opened reconsideration 1</p>",
            &format!("<a id=\"meaning-1-v2-impact-change\" class=\"link-control\" href=\"{routes}/impact#impact-change-v5\">Open the recorded change</a>"),
            "Generated artifact drafts</p>",
            "<ul id=\"meaning-1-v2-impact-generated-drafts\">",
            "<li id=\"meaning-1-v2-impact-generated-draft-2-premises-and-evidence\" data-impact-part=\"determined\">",
            "Affected part: Premises and evidence",
            &format!("href=\"{routes}/artifacts#artifact-draft-2\""),
            "<li id=\"meaning-1-v2-impact-generated-draft-2-undetermined\" data-impact-part=\"undetermined\">",
            "Affected part: undetermined",
        ],
    );
    assert!(!earlier.contains("No recorded links reach"), "{earlier}");
    assert!(!earlier.contains("could not be assessed"), "{earlier}");
    let first = between(&html, "<li id=\"meaning-1-v1\"", "</li>");
    assert!(!first.contains("Correction impact"), "{first}");
    assert_eq!(html.matches("Correction impact</p>").count(), 2, "{html}");
}

#[test]
fn the_decision_line_follows_the_recorded_links() {
    assert_eq!(
        [
            CorrectionDecisionWire::Reached,
            CorrectionDecisionWire::Undetermined,
            CorrectionDecisionWire::NotReached
        ]
        .map(|decision| en().get(decision_text(decision)).into_owned()),
        [
            "Decision impact: reached",
            "Decision impact: undetermined",
            "Decision impact: not reached by recorded links; other dependence is not known."
        ]
    );
    let mut not_reached = reached_impact();
    not_reached.decision = CorrectionDecisionWire::NotReached;
    not_reached.claims.clear();
    not_reached.wordings.clear();
    not_reached.officials.clear();
    not_reached.dependent_meanings.clear();
    not_reached.generated_drafts.clear();
    not_reached.reconsideration = None;
    not_reached.change_anchor = None;
    let mut undetermined = reached_impact();
    undetermined.decision = CorrectionDecisionWire::Undetermined;
    undetermined.change_anchor = None;
    let html = render_list(
        impact_read(corrected_meaning(not_reached, undetermined)),
        false,
    );
    let current = between(&html, "<section id=\"meaning-1-v3-impact\"", "</section>");
    assert_in_order(
        current,
        &[
            "Recorded links at the earlier meaning",
            "<li>Client statement 3 v1</li>",
            "<p id=\"meaning-1-v3-impact-decision\">Decision impact: not reached by recorded links; other dependence is not known.</p>",
        ],
    );
    for absent in [
        "No recorded links reach",
        "Dependent meaning",
        "reconsideration",
        "Open the recorded change",
        "Generated artifact drafts",
    ] {
        assert!(!current.contains(absent), "{absent}: {current}");
    }
    let earlier = between(&html, "<section id=\"meaning-1-v2-impact\"", "</section>");
    assert!(
        earlier
            .contains("<p id=\"meaning-1-v2-impact-decision\">Decision impact: undetermined</p>"),
        "{earlier}"
    );
    assert!(!earlier.contains("Open the recorded change"), "{earlier}");
}

#[component]
fn SourcesHarness(sources: Vec<ConceptSourceWire>) -> Element {
    rsx! { SourcesFact { sources } }
}

#[test]
fn only_an_online_material_source_carries_the_note_that_citing_it_stays_out_of_the_ai() {
    let mut online = material_source(1, "Design doc", 1, 1);
    online.connector = true;
    let sources = vec![online, material_source(2, "Interview notes", 1, 1)];
    let mut dom = VirtualDom::new_with_props(SourcesHarness, SourcesHarnessProps { sources });
    dom.rebuild_in_place();
    let html = dioxus_ssr::render(&dom);
    let note = "This cites online material, so it is never sent to the AI or handed off outside the topic.";
    assert_eq!(html.matches(note).count(), 1, "{html}");
    let at = html.find(note).unwrap();
    assert!(html[..at].contains("Design doc"), "{html}");
    assert!(at < html.find("Interview notes").unwrap(), "{html}");
}

// ── Sources and a failed refresh ───────────────────────────────────────────

#[test]
fn sources_render_by_title_and_number_never_by_a_material_candidate_number() {
    assert_eq!(
        source_text(en(), &material_source(41, "Interview notes", 1, 1)),
        "Material: Interview notes · Version 1"
    );
    assert_eq!(
        source_text(en(), &material_source(41, "Interview notes", 1, 3)),
        "Material: Interview notes · Version 1 (now version 3)"
    );
    assert_eq!(
        source_text(en(), &statement_source(7, 2, 2)),
        "Statement 7 · Version 2"
    );
    assert!(!source_text(en(), &material_source(41, "T", 1, 1)).contains("41"));
}

#[test]
fn a_material_source_without_a_title_says_so_instead_of_an_empty_name() {
    let mut untitled = material_source(1, "x", 1, 1);
    untitled.title = None;
    assert_eq!(
        source_text(en(), &untitled),
        "Material unavailable · Version 1"
    );
}

/// A read that failed to refresh shows no material source title and no
/// candidate; every other fact stays.
#[test]
fn a_failed_refresh_shows_no_material_source_or_candidate() {
    let read = screen_read();
    let shown = without_sources(&read);
    assert!(shown.material_candidates.is_empty() && shown.statement_candidates.is_empty());
    assert_eq!(
        shown.relations[0].current.sources,
        vec![statement_source(3, 1, 1)]
    );
    assert!(shown.links[0].current.sources.is_empty());
    assert_eq!(shown.target_candidates, read.target_candidates);
    assert_eq!(shown.links[0].current.target, read.links[0].current.target);
    let fresh = render_list(read.clone(), false);
    let failed = render_list(read, true);
    // Positive control: the fresh read names the material and offers it.
    let legend = "<legend class=\"input-control__label\">Sources</legend>";
    assert!(fresh.contains("Material: Interview notes"), "{fresh}");
    assert!(fresh.contains(legend), "{fresh}");
    for absent in ["Interview notes", "Material:", legend] {
        assert!(!failed.contains(absent), "{absent}: {failed}");
    }
    for kept in [
        "A billing party, corrected",
        "The first wording missed invoices",
        "Statement 3 · Version 1",
        "If invoices are monthly",
    ] {
        assert!(failed.contains(kept), "{kept}: {failed}");
    }
}

#[test]
fn a_failed_refresh_shows_no_generated_draft_part_and_says_the_drafts_could_not_be_assessed() {
    let mut none = unlinked_impact();
    none.generated_drafts_unavailable = false;
    let read = impact_read(corrected_meaning(reached_impact(), none));
    let fresh = render_list(read.clone(), false);
    assert!(
        fresh.contains("Affected part: Premises and evidence"),
        "{fresh}"
    );
    let shown = without_sources(&read);
    let meaning = &shown.concepts[0].meanings[0];
    let reached = meaning.current.correction_impact.as_ref().expect("v3");
    assert!(reached.generated_drafts.is_empty());
    assert!(reached.generated_drafts_unavailable);
    let earlier = meaning.previous[0].correction_impact.as_ref().expect("v2");
    assert!(earlier.generated_drafts.is_empty());
    assert!(!earlier.generated_drafts_unavailable);
    let html = render_list(read, true);
    let section = between(&html, "<section id=\"meaning-1-v3-impact\"", "</section>");
    for absent in [
        "Generated artifact drafts</p>",
        "Affected part",
        "artifact-draft-",
    ] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    assert_in_order(
        section,
        &[
            "<li id=\"meaning-1-v3-impact-claim-1\"",
            "Claim state: Conditional assumption",
            "<p id=\"meaning-1-v3-impact-decision\">Decision impact: reached</p>",
            "<p id=\"meaning-1-v3-impact-generated-drafts-unavailable\" role=\"status\">Generated artifact drafts could not be assessed.</p>",
        ],
    );
}

// ── Relations and links ────────────────────────────────────────────────────

#[test]
fn a_relation_sentence_says_its_direction_in_words_and_links_both_ends() {
    let html = render_list(screen_read(), false);
    assert!(
        html.contains("<p id=\"relation-1-current-sentence\" class=\"relation-list__sentence\"><a class=\"link-control\" href=\"#meaning-1\">Concept 1 “Account” · meaning 1 · version 2</a> depends on <a class=\"link-control\" href=\"#meaning-3\">Concept 2 “Ledger” · meaning 3 · version 1</a></p>"),
        "{html}"
    );
    assert!(
        html.contains("<p id=\"relation-2-current-sentence\" class=\"relation-list__sentence\"><a class=\"link-control\" href=\"#meaning-2\">Concept 1 “Account” · meaning 2 · version 1</a> disputes <a class=\"link-control\" href=\"#meaning-3\">"),
        "{html}"
    );
    // The condition is a named line with its symbol, beside the facts.
    let relation = between(&html, "<li id=\"relation-1\"", "</dl>");
    assert_in_order(
        relation,
        &[
            "</p><p class=\"relation-list__condition pre-wrap\">Condition: If invoices are monthly</p>",
            "<dl id=\"relation-1-current\" class=\"facts\">",
        ],
    );
    let relations = &html[html
        .find("<section id=\"relations-links\"")
        .expect("relations")..];
    for arrow in ["→", "←", "⇒"] {
        assert!(!relations.contains(arrow), "{arrow}: {relations}");
    }
    // An end the read does not draw is its label, never a link.
    let mut gone = screen_read();
    gone.concepts.pop();
    let html = render_list(gone, false);
    assert!(
        html.contains("version 2</a> depends on Concept 2 · meaning 3 · version 1</p>"),
        "{html}"
    );
    assert!(!html.contains("href=\"#meaning-3\""), "{html}");
    assert_eq!(
        end_label(en(), &end(9, 8, 7), &[]),
        "Concept 9 · meaning 8 · version 7"
    );
}

#[test]
fn a_relation_shows_its_labelled_facts_condition_as_written_and_a_retraction_by_name() {
    let html = render_list(screen_read(), false);
    let current = between(&html, "<dl id=\"relation-1-current\"", "</dl>");
    assert_in_order(
        current,
        &[
            "<dt>Relation type</dt><dd>Depends on</dd>",
            "<dt>From meaning</dt><dd>Concept 1 “Account” · meaning 1 · version 2</dd>",
            "<dt>To meaning</dt><dd>Concept 2 “Ledger” · meaning 3 · version 1</dd>",
            "<dt>Condition</dt><dd>If invoices are monthly</dd>",
            "<dt>Version</dt><dd>2</dd>",
            "<dt>Recorded by</dt><dd>owner</dd>",
            "<dt>Change reason</dt><dd>The ledger meaning was clarified</dd>",
            "<dt>Sources</dt>",
            "Material: Interview notes · Version 1",
            "Statement 3 · Version 1",
        ],
    );
    assert_in_order(
        &html,
        &[
            "<li id=\"relation-1\" class=\"relation-list__item\" tabindex=\"-1\"",
            "<h3 class=\"type-label\">Relation 1</h3>",
            "Recorded by observer",
            "id=\"correct-relation-1-toggle\"",
            "Correct this relation</button>",
            "id=\"retract-relation-1-toggle\"",
            "Retract this relation</button>",
        ],
    );
    let retracted = between(&html, "<li id=\"relation-2\"", "</li>");
    assert_in_order(
        retracted,
        &[
            "disputes",
            "<p class=\"relation-list__state--retracted\">Retracted</p>",
            "<dl id=\"relation-2-retracted\" class=\"facts\"><dt>Retracted</dt><dd>Version 1 retracted by observer</dd><dt>Change reason</dt><dd>Recorded by mistake</dd></dl>",
        ],
    );
    for absent in [
        "<form",
        "-toggle",
        "Correct this relation",
        "Retract this relation",
    ] {
        assert!(!retracted.contains(absent), "{absent}: {retracted}");
    }
}

#[test]
fn a_link_to_a_claim_is_a_claim_record_without_an_identifier() {
    let html = render_list(screen_read(), false);
    let link = between(&html, "<li id=\"link-1\"", "id=\"correct-link-1-toggle\"");
    assert_in_order(
        link,
        &[
            "<h3 class=\"type-label\">Link 1</h3>",
            "<p id=\"link-1-current-sentence\" class=\"relation-list__sentence\"><a class=\"link-control\" href=\"#meaning-1\">Concept 1 “Account” · meaning 1 · version 2</a> links to claim 2</p>",
            "<p class=\"relation-list__condition pre-wrap\">Condition: If billing stays monthly</p>",
            "<dl id=\"link-1-current\" class=\"facts\"><dt>From meaning</dt>",
            "<dt>Linked target</dt><dd><div class=\"claim-record\" data-component=\"claim-record\"><p class=\"claim-record__row\">Claim 2</p><dl id=\"link-1-current-target\" class=\"facts\">",
            "<dt>Recorded version</dt><dd>1</dd><dt>Current version</dt><dd>3</dd><dd id=\"link-1-current-changed\">Changed</dd>",
            "<dt>Target text</dt><dd>Invoices are monthly</dd>",
            "<dt>Claim state</dt><dd>Unverified</dd>",
            "<dt>Condition</dt><dd>If the pilot runs</dd>",
        ],
    );
    // The claim-record names the claim by its number in this read: no
    // identifier, and the way to it is its area.
    let record = between(link, "<div class=\"claim-record\"", "</div>");
    assert!(!has_uuid(record), "{record}");
    let routes = "/topics/00000000-0000-0000-0000-000000000007";
    assert!(
        link.contains(&format!("<a id=\"link-1-open\" class=\"link-control\" href=\"{routes}/evidence\">Open claims in the topic</a>")),
        "{link}"
    );
    // A statement target is no claim-record: its name and the same facts.
    let statement = between(&html, "<li id=\"link-2\"", "id=\"correct-link-2-toggle\"");
    assert!(!statement.contains("claim-record"), "{statement}");
    assert_in_order(
        statement,
        &[
            "links to client statement 4</p>",
            "<dt>Linked target</dt><dd><p>Client statement 4</p><dl id=\"link-2-current-target\" class=\"facts\"><dt>Recorded version</dt><dd>1</dd><dt>Current version</dt><dd>1</dd></dl>",
            &format!("<a id=\"link-2-open\" class=\"link-control\" href=\"{routes}/client-relay\">Open client statement 4 in client relay</a>"),
        ],
    );
    for absent in ["Changed", "Target text", "Claim state"] {
        assert!(!statement.contains(absent), "{absent}: {statement}");
    }
}

#[test]
fn a_links_way_goes_to_the_area_that_holds_its_target() {
    let topic = topic().to_string();
    for (kind, path, text) in [
        (
            LinkTargetKindWire::Claim,
            format!("/topics/{topic}/evidence"),
            "Open claims in the topic",
        ),
        (
            LinkTargetKindWire::Decision,
            format!("/topics/{topic}/decision"),
            "Open the decision in the topic",
        ),
        (
            LinkTargetKindWire::Official,
            format!("/topic/{topic}"),
            "Open the official record in the topic",
        ),
    ] {
        let (destination, open) = navigation(kind, 2);
        let Destination::Area(area) = destination else {
            panic!("{kind:?} is in the frame");
        };
        assert_eq!(area_path(&topic, area), path, "{kind:?}");
        assert_eq!(en().get(open), text);
    }
    let (relay, open) = navigation(LinkTargetKindWire::Statement, 4);
    assert_eq!(relay, Destination::ClientRelay);
    assert_eq!(en().get(open), "Open client statement 4 in client relay");
}

#[test]
fn the_empty_state_shows_only_after_a_read_that_succeeded() {
    let mut empty = screen_read();
    empty.relations.clear();
    empty.links.clear();
    let html = render_list(empty.clone(), false);
    assert!(
        html.contains(
            "<p id=\"relations-none\" class=\"type-body\">No relations recorded yet.</p>"
        ),
        "{html}"
    );
    assert!(!html.contains("id=\"relation-list\""), "{html}");
    // A failed refresh keeps what it had but never says there is nothing.
    let failed = render_list(empty, true);
    assert!(!failed.contains("No relations recorded yet."), "{failed}");
    assert!(failed.contains("Relations and links</h2>"), "{failed}");
}

#[test]
fn a_hidden_link_is_unobservable_no_text_placeholder_or_count() {
    let mut empty = screen_read();
    empty.links.clear();
    let html = render_list(empty.clone(), false);
    for absent in ["link-list", "links to", "Link 1", "No links", "0 links"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The screen reads the same as one where the viewer's links were left
    // out under another snapshot.
    let mut other = empty;
    other.link_snapshot = 99;
    assert_eq!(render_list(other, false), html);
}

#[test]
fn candidates_name_kind_text_and_version_and_their_facts_as_read() {
    let mut claim = LinkTargetCandidateWire {
        kind: LinkTargetKindWire::Claim,
        handle: 2,
        version: 3,
        text: Some("Invoices are monthly".into()),
        epistemic_state: Some("Unverified".into()),
        condition: Some("If the pilot runs".into()),
        uncertainty: None,
        standing: None,
    };
    assert_eq!(
        candidate_label(en(), &claim),
        "Claim 2: Invoices are monthly · version 3 · Claim state: Unverified · Condition: If the pilot runs"
    );
    claim.text = None;
    claim.epistemic_state = None;
    claim.condition = None;
    claim.standing = Some("Current".into());
    assert_eq!(
        candidate_label(en(), &claim),
        "Claim 2 · version 3 · Standing: Current"
    );
    let long = "word ".repeat(40);
    let shown = excerpt(&long);
    assert_eq!(shown.chars().count(), 81, "{shown}");
    assert!(shown.ends_with('…'));
    assert_eq!(excerpt("two\nlines"), "two lines");
    assert_eq!(
        current_ends(&screen_read().concepts),
        vec![end(1, 1, 2), end(1, 2, 1), end(2, 3, 1)]
    );
    assert_eq!(
        TYPES.map(|kind| en().get(type_label(kind)).into_owned()),
        ["Depends on", "Disputes", "Related to"]
    );
}

// ── The way to a link's target from the official view ──────────────────────

/// The concepts screen's list at `/` of a router, and the three areas its
/// links lead to, each saying where the router went.
#[derive(Clone, Routable, PartialEq)]
enum WayRoute {
    #[route("/")]
    ConceptsList {},
    #[route("/topics/:topic_id/evidence")]
    EvidenceArrival { topic_id: String },
    #[route("/topics/:topic_id/decision")]
    DecisionArrival { topic_id: String },
    #[route("/topic/:topic_id")]
    OverviewArrival { topic_id: String },
}

/// The read the list draws.
#[derive(Clone)]
struct WayRead(ConceptsWire);

#[component]
fn ConceptsList() -> Element {
    let read = use_context::<WayRead>().0;
    crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    rsx! {
        RelationList {
            topic_id: topic(),
            snapshot: Rc::new(PanelSnapshot { data: Rc::new(read), cursor: "c1".into(), minimum: None, reload: 0 }),
            failed: false,
        }
    }
}

#[component]
fn EvidenceArrival(topic_id: String) -> Element {
    rsx! { p { "arrived=evidence of {topic_id}" } }
}

#[component]
fn DecisionArrival(topic_id: String) -> Element {
    rsx! { p { "arrived=decision of {topic_id}" } }
}

#[component]
fn OverviewArrival(topic_id: String) -> Element {
    rsx! { p { "arrived=overview of {topic_id}" } }
}

#[component]
fn WayRoot() -> Element {
    use_hook(|| {
        dioxus::history::provide_history_context(Rc::new(
            dioxus::history::MemoryHistory::with_initial_path("/"),
        ))
    });
    rsx! { Router::<WayRoute> {} }
}

/// Link 1 to claim 2 (the screen's read), and links 3 to the decision
/// wording and 4 to the official record.
fn way_read() -> ConceptsWire {
    let mut read = screen_read();
    for (number, kind) in [
        (3, LinkTargetKindWire::Decision),
        (4, LinkTargetKindWire::Official),
    ] {
        let mut link = read.links[1].clone();
        link.link = number;
        link.current.target = target(kind, 0);
        read.links.push(link);
    }
    read
}

/// Clicks the way out of link `number` (its registered listener, as the
/// browser would) with the topic's content view at `view`; the view after
/// the click and where the router went.
fn follow_way(number: u64, view: ContentView) -> (ContentView, String) {
    use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
    dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
    let mut dom = VirtualDom::new(WayRoot);
    crate::test_support::provide_frame_roots(&mut dom);
    dom.provide_root_context(WayRead(way_read()));
    let context = dom.in_scope(ScopeId::ROOT, consume_context::<TopicContext>);
    dom.in_runtime(|| {
        let mut shown = context.view;
        shown.set(view);
    });
    let mutations = dom.rebuild_to_vec();
    let anchor = format!("link-{number}-open");
    let element = mutations
        .edits
        .iter()
        .find_map(|edit| match edit {
            dioxus::dioxus_core::Mutation::SetAttribute {
                name: "id",
                value: dioxus::dioxus_core::AttributeValue::Text(id),
                id: element,
                ..
            } if *id == anchor => Some(*element),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{anchor} is drawn"));
    assert!(
        mutations.edits.iter().any(|edit| matches!(
            edit,
            dioxus::dioxus_core::Mutation::NewEventListener { name, id } if name == "click" && *id == element
        )),
        "{anchor} listens to clicks"
    );
    settle(&mut dom);
    let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
    dom.runtime()
        .handle_event("click", Event::new(Rc::new(data), true).into_any(), element);
    settle(&mut dom);
    let shown = dom.in_runtime(|| *context.view.peek());
    (shown, dioxus_ssr::render(&dom))
}

#[test]
fn a_way_to_claims_from_the_official_view_shows_the_exploration_view() {
    for kind in [
        LinkTargetKindWire::Claim,
        LinkTargetKindWire::Decision,
        LinkTargetKindWire::Official,
        LinkTargetKindWire::Statement,
    ] {
        // Only the claims are drawn in the exploration view alone.
        assert_eq!(
            shown_only_in_exploration(kind),
            kind == LinkTargetKindWire::Claim,
            "{kind:?}"
        );
    }
    // From the official view, the way to claims moves to the evidence screen
    // in the exploration view (the frame and its drafts stay: a router move).
    let (view, html) = follow_way(1, ContentView::Official);
    assert!(html.contains("arrived=evidence"), "{html}");
    assert_eq!(view, ContentView::Exploration);
    // The decision wording and the official record are shown in the official
    // view: their ways move without changing it.
    for (number, arrived) in [(3, "arrived=decision"), (4, "arrived=overview")] {
        let (view, html) = follow_way(number, ContentView::Official);
        assert!(html.contains(arrived), "{html}");
        assert_eq!(view, ContentView::Official, "link {number}");
    }
    // In the exploration view the way to claims leaves it as it is.
    let (view, html) = follow_way(1, ContentView::Exploration);
    assert!(html.contains("arrived=evidence"), "{html}");
    assert_eq!(view, ContentView::Exploration);
}
