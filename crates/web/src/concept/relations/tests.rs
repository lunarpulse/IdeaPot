use super::super::without_sources;
use super::*;
use crate::command::{failure, Failure};

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn statement_source(number: u64, version: u64, current: u64) -> ConceptSourceWire {
    ConceptSourceWire {
        kind: ConceptSourceKindWire::Statement,
        handle: number,
        title: None,
        version,
        current_version: current,
    }
}

fn material_source(handle: u64, title: &str, version: u64, current: u64) -> ConceptSourceWire {
    ConceptSourceWire {
        kind: ConceptSourceKindWire::Material,
        handle,
        title: Some(title.into()),
        version,
        current_version: current,
    }
}

fn meaning(number: u64, version: u64) -> MeaningWire {
    MeaningWire {
        meaning: number,
        current: MeaningVersionWire {
            version,
            text: format!("Meaning {number} text"),
            recorded_by: "owner".into(),
            reason: None,
            sources: vec![],
            correction_impact: None,
        },
        previous: vec![],
    }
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
                    kind: LinkTargetKindWire::Claim,
                    handle: 2,
                    recorded_version: 1,
                    current_version: 3,
                    changed: true,
                    text: Some("Invoices are monthly".into()),
                    epistemic_state: Some("Unverified".into()),
                    condition: Some("If the pilot runs".into()),
                    uncertainty: None,
                    standing: None,
                    superseded: false,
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
                target: LinkedTargetWire {
                    kind: LinkTargetKindWire::Statement,
                    handle: 4,
                    recorded_version: 1,
                    current_version: 1,
                    changed: false,
                    text: None,
                    epistemic_state: None,
                    condition: None,
                    uncertainty: None,
                    standing: None,
                    superseded: false,
                },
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

fn candidate(
    kind: LinkTargetKindWire,
    handle: u64,
    version: u64,
    text: &str,
) -> LinkTargetCandidateWire {
    LinkTargetCandidateWire {
        kind,
        handle,
        version,
        text: Some(text.into()),
        epistemic_state: None,
        condition: None,
        uncertainty: None,
        standing: None,
    }
}

fn targets() -> Vec<LinkTargetCandidateWire> {
    let mut claim = candidate(LinkTargetKindWire::Claim, 2, 3, "Invoices are monthly");
    claim.epistemic_state = Some("Unverified".into());
    claim.condition = Some("If the pilot runs".into());
    let mut official = candidate(LinkTargetKindWire::Official, 0, 1, "Monthly invoicing");
    official.standing = Some("Current".into());
    vec![
        claim,
        candidate(LinkTargetKindWire::Decision, 0, 2, "Adopt monthly invoices"),
        official,
        candidate(LinkTargetKindWire::Statement, 4, 1, "We bill monthly"),
    ]
}

fn data() -> ConceptsWire {
    ConceptsWire {
        schema_version: 1,
        topic_version: 6,
        read_at_micros: 5_000_000,
        candidate_snapshot: 4,
        concepts: vec![
            ConceptWire {
                concept: 1,
                term: "Account".into(),
                recorded_by: "owner".into(),
                meanings: vec![meaning(1, 2), meaning(2, 1)],
            },
            ConceptWire {
                concept: 2,
                term: "Ledger".into(),
                recorded_by: "observer".into(),
                meanings: vec![meaning(3, 1)],
            },
        ],
        material_candidates: vec![ConceptMaterialCandidateWire {
            handle: 1,
            title: "Interview notes".into(),
            version: 1,
        }],
        statement_candidates: vec![ConceptStatementCandidateWire {
            statement: 3,
            version: 1,
        }],
        relations: relations(),
        links: links(),
        link_snapshot: 11,
        target_snapshot: 12,
        target_candidates: targets(),
    }
}

fn empty() -> ConceptsWire {
    ConceptsWire {
        relations: vec![],
        links: vec![],
        ..data()
    }
}

fn offline() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn conflict() -> ServerFnError {
    ServerFnError::new(crate::command::CONFLICT)
}

fn fields_of(entries: &[(&str, &str)]) -> Fields {
    entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn many(count: u64) -> Vec<ConceptSourceChoiceWire> {
    (1..=count)
        .map(|handle| ConceptSourceChoiceWire {
            kind: ConceptSourceKindWire::Statement,
            handle,
            version: 1,
        })
        .collect()
}

/// Whether `text` holds anything shaped like a UUID.
fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

fn assert_in_order(html: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        match html[from..].find(part) {
            Some(at) => from += at + part.len(),
            None => panic!("`{part}` missing or out of order in {html}"),
        }
    }
}

/// The part of `html` between the first `from` and the first `to` after it.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("`{from}` missing in {html}"));
    let rest = &html[start..];
    let end = rest
        .find(to)
        .unwrap_or_else(|| panic!("`{to}` missing after `{from}` in {html}"));
    &rest[..end]
}

// ── Rendering ──────────────────────────────────────────────────────────────

/// The section and the record controllers the test can reach, which outlive
/// the forms, the live re-reads and lost access, as in `RelationRecords`.
#[derive(Clone, Copy)]
struct Probe {
    data: Signal<Option<ConceptsWire>>,
    fresh: Signal<bool>,
    reload: Signal<u64>,
    relation: Signal<Option<Controller<RecordRelationWire>>>,
    link: Signal<Option<Controller<RecordLinkWire>>>,
    link_pins: Signal<Option<Signal<Option<ReadPins>>>>,
}

#[derive(Clone, Routable, PartialEq)]
enum RelationsTestRoute {
    #[route("/")]
    RelationsRoot {},
}

#[component]
fn RelationsRoot() -> Element {
    let mut probe = use_context::<Probe>();
    let generation = (probe.reload)();
    let relation = use_controller::<RecordRelationWire>(generation);
    let relation_pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(relation.retry, relation_pick);
    use_select_reset(relation.retry, relation.fields);
    let link = use_controller::<RecordLinkWire>(generation);
    let link_pick = use_signal(|| None::<SourcePick>);
    let link_pins = use_signal(|| None::<ReadPins>);
    use_pick_reset(link.retry, link_pick);
    use_pick_reset(link.retry, link_pins);
    use_select_reset(link.retry, link.fields);
    use_effect(move || probe.relation.set(Some(relation)));
    use_effect(move || probe.link.set(Some(link)));
    use_effect(move || probe.link_pins.set(Some(link_pins)));
    rsx! {
        RelationSection { topic_id: topic(), data: (probe.data)(), fresh: (probe.fresh)(), reload_generation: generation, oncommitted: |_| {},
            relation, relation_pick, link, link_pick, link_pins,
            onrelation: |_| {}, onrelation_recover: |_| {}, onlink: |_| {}, onlink_recover: |_| {},
        }
    }
}

fn settle_dom(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

fn mount(data: Option<ConceptsWire>, fresh: bool) -> (VirtualDom, Probe) {
    let mut dom = VirtualDom::new(|| rsx! { Router::<RelationsTestRoute> {} });
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        data: Signal::new(data),
        fresh: Signal::new(fresh),
        reload: Signal::new(0),
        relation: Signal::new(None),
        link: Signal::new(None),
        link_pins: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle_dom(&mut dom);
    (dom, probe)
}

fn render(data: Option<ConceptsWire>, fresh: bool) -> String {
    let (dom, _) = mount(data, fresh);
    dioxus_ssr::render(&dom)
}

// ── Wording ────────────────────────────────────────────────────────────────

#[test]
fn the_fixed_wording_is_exact() {
    assert_eq!(HEADING, "Relations and links");
    assert_eq!(NOTE, "Conditions and if premises are not verified facts.");
    assert_eq!(NO_RELATIONS, "No relations recorded yet.");
    assert_eq!(
        [
            RECORD_RELATION,
            CORRECT_RELATION,
            RETRACT_RELATION,
            LINK_MEANING,
            CORRECT_LINK,
            RETRACT_LINK
        ],
        [
            "Record relation",
            "Correct relation",
            "Retract relation",
            "Link meaning",
            "Correct link",
            "Retract link"
        ]
    );
    assert_eq!(
        [FROM, RELATION_TYPE, TO, CONDITION, SOURCES, LINKED_TARGET],
        [
            "From meaning",
            "Relation type",
            "To meaning",
            "Condition (optional)",
            "Sources",
            "Linked target"
        ]
    );
    assert_eq!(
        [
            TARGET_VERSION,
            CHANGE_REASON,
            RECORDED_VERSION,
            CURRENT_VERSION,
            PREVIOUS,
            RETRACTED
        ],
        [
            "Target version",
            "Change reason",
            "Recorded version",
            "Current version",
            "Previous versions",
            "Retracted"
        ]
    );
    assert_eq!(
        [
            RELATION_RECORDED,
            RELATION_CORRECTED,
            RELATION_RETRACTED,
            LINK_RECORDED,
            LINK_CORRECTED,
            LINK_RETRACTED
        ],
        [
            "Relation recorded.",
            "Relation corrected.",
            "Relation retracted.",
            "Link recorded.",
            "Link corrected.",
            "Link retracted."
        ]
    );
    assert_eq!(
        CONFLICT_TEXT,
        "The relation, target or source changed. Reload and choose again."
    );
    assert_eq!(UNAVAILABLE, "The selected target or source is unavailable.");
    assert_eq!(
        PUBLIC_WARNING,
        "This relation, condition and change reason will be visible to all current topic members."
    );
    assert_eq!(
        TYPES.map(type_label),
        ["Depends on", "Disputes", "Related to"]
    );
    assert_eq!(
        TYPES.map(type_key),
        ["depends_on", "disputes", "related_to"]
    );
    assert_eq!(CONCEPT_CONDITION_MAX_CHARS, 4000);
}

#[test]
fn the_servers_unavailable_sentences_read_as_one_and_others_stay_as_written() {
    for message in SERVER_UNAVAILABLE {
        let shown =
            unavailable_wording::<()>(Err(ServerFnError::new(message))).expect_err("refused");
        assert_eq!(failure(&shown), Failure::Rejected(UNAVAILABLE.into()));
    }
    let duplicate = "That relation is already recorded. Correct the existing relation instead.";
    let shown = unavailable_wording::<()>(Err(ServerFnError::new(duplicate))).expect_err("refused");
    assert_eq!(failure(&shown), Failure::Rejected(duplicate.into()));
    let shown = unavailable_wording::<()>(Err(conflict())).expect_err("refused");
    assert_eq!(failure(&shown), Failure::Conflict);
    let shown = unavailable_wording::<()>(Err(offline())).expect_err("lost");
    assert_eq!(failure(&shown), Failure::Unknown);
    assert_eq!(unavailable_wording::<u8>(Ok(3)).ok(), Some(3));
}

// ── Sentences, labels and navigation ───────────────────────────────────────

#[test]
fn a_relation_reads_as_a_sentence_with_its_direction_in_words() {
    let read = data();
    let [first, retracted] = [&read.relations[0], &read.relations[1]];
    assert_eq!(
        relation_sentence(&first.current, &read.concepts),
        "Concept 1 “Account” · meaning 1 · version 2 depends on Concept 2 “Ledger” · meaning 3 · version 1"
    );
    assert_eq!(
        relation_sentence(&first.previous[0], &read.concepts),
        "Concept 1 “Account” · meaning 1 · version 1 is related to Concept 1 “Account” · meaning 2 · version 1"
    );
    assert_eq!(
        relation_sentence(&retracted.current, &read.concepts),
        "Concept 1 “Account” · meaning 2 · version 1 disputes Concept 2 “Ledger” · meaning 3 · version 1"
    );
    // A concept missing from the read falls back to numbers only.
    assert_eq!(
        end_label(&end(9, 8, 7), &read.concepts),
        "Concept 9 · meaning 8 · version 7"
    );
    let html = render(Some(read), true);
    assert!(
        html.contains("depends on Concept 2 “Ledger” · meaning 3 · version 1</p>"),
        "{html}"
    );
    for arrow in ["→", "←", "⇒"] {
        assert!(!html.contains(arrow), "{arrow}: {html}");
    }
}

#[test]
fn a_link_reads_as_a_sentence_and_its_target_options_name_kind_text_and_version() {
    let read = data();
    assert_eq!(
        link_sentence(&read.links[0].current, &read.concepts),
        "Concept 1 “Account” · meaning 1 · version 2 links to claim 2"
    );
    assert_eq!(
        link_sentence(&read.links[1].current, &read.concepts),
        "Concept 2 “Ledger” · meaning 3 · version 1 links to client statement 4"
    );
    let options = target_options(&read.target_candidates);
    assert_eq!(
        options,
        vec![
            (
                "claim-2-3".to_owned(),
                "Claim 2: Invoices are monthly · version 3 · Claim state: Unverified · Condition: If the pilot runs".to_owned()
            ),
            (
                "decision-0-2".to_owned(),
                "Decision wording: Adopt monthly invoices · version 2".to_owned()
            ),
            (
                "official-0-1".to_owned(),
                "Official record: Monthly invoicing · version 1 · Standing: Current".to_owned()
            ),
            (
                "statement-4-1".to_owned(),
                "Client statement 4: We bill monthly · version 1".to_owned()
            ),
        ]
    );
    let long = "word ".repeat(40);
    let shown = excerpt(&long);
    assert_eq!(shown.chars().count(), 81, "{shown}");
    assert!(shown.ends_with('…'));
    assert_eq!(excerpt("two\nlines"), "two lines");
}

#[test]
fn option_values_carry_the_exact_choice_and_nothing_else_parses() {
    assert_eq!(end_key(&end(1, 2, 3)), "1-2-3");
    assert_eq!(end_of("1-2-3"), Some(end(1, 2, 3)));
    for bad in ["", "1-2", "1-2-3-4", "a-2-3", "1--3"] {
        assert_eq!(end_of(bad), None, "{bad}");
    }
    let claim = LinkTargetChoiceWire {
        kind: LinkTargetKindWire::Claim,
        handle: 2,
        version: 3,
    };
    assert_eq!(
        target_key(claim.kind, claim.handle, claim.version),
        "claim-2-3"
    );
    assert_eq!(target_of("claim-2-3"), Some(claim));
    assert_eq!(
        target_of("official-0-1").map(|target| target.kind),
        Some(LinkTargetKindWire::Official)
    );
    for bad in ["", "claim-2", "claim-2-3-4", "bogus-1-1", "claim-x-1"] {
        assert_eq!(target_of(bad), None, "{bad}");
    }
    for relation_type in TYPES {
        assert_eq!(type_of(type_key(relation_type)), Some(relation_type));
    }
    assert_eq!(type_of("Depends on"), None);
    // The meaning choices are every meaning at its current version.
    assert_eq!(
        current_ends(&data().concepts),
        vec![end(1, 1, 2), end(1, 2, 1), end(2, 3, 1)]
    );
}

#[test]
fn navigation_opens_the_page_holding_the_target_never_an_object_id() {
    let topic_page = crate::Route::Topic {
        id: topic().to_string(),
    };
    for (kind, text) in [
        (LinkTargetKindWire::Claim, "Open claims in the topic"),
        (
            LinkTargetKindWire::Decision,
            "Open the decision in the topic",
        ),
        (
            LinkTargetKindWire::Official,
            "Open the official record in the topic",
        ),
    ] {
        let (route, shown) = navigation(kind, 2, topic());
        assert!(route == topic_page, "{kind:?} opens the topic page");
        assert_eq!(shown, text);
    }
    let (relay, text) = navigation(LinkTargetKindWire::Statement, 4, topic());
    assert!(
        relay
            == crate::Route::ClientRelay {
                topic_id: topic().to_string()
            }
    );
    assert_eq!(text, "Open client statement 4 in client relay");
    assert_eq!(
        topic_page.to_string(),
        "/topic/00000000-0000-0000-0000-000000000007"
    );
    assert_eq!(
        relay.to_string(),
        "/topics/00000000-0000-0000-0000-000000000007/client-relay"
    );
    let html = render(Some(data()), true);
    assert!(html.contains("Open claims in the topic</a>"), "{html}");
    assert!(
        html.contains("Open client statement 4 in client relay</a>"),
        "{html}"
    );
    assert!(
        html.contains("href=\"/topics/00000000-0000-0000-0000-000000000007/client-relay\""),
        "{html}"
    );
    assert!(!html.contains("href=\"#"), "no invented anchor: {html}");
}

#[test]
fn nothing_the_section_renders_names_an_identifier_but_the_topic_routes() {
    assert!(has_uuid("x 00000000-0000-0000-0000-000000000007 y"));
    let html = render(Some(data()), true);
    // The topic id appears only in the two links' routes.
    assert_eq!(html.matches(&topic().to_string()).count(), 2, "{html}");
    let without_routes = html.replace(&topic().to_string(), "");
    assert!(!has_uuid(&without_routes), "{without_routes}");
}

// ── The section ────────────────────────────────────────────────────────────

#[test]
fn the_section_has_its_heading_note_lists_and_six_closed_forms() {
    let html = render(Some(data()), true);
    assert_in_order(
        &html,
        &[
            "<section id=\"relations-links\"",
            "aria-labelledby=\"relations-links-heading\"",
            "<h2 id=\"relations-links-heading\"",
            "Relations and links</h2>",
            "<p id=\"relations-links-note\">Conditions and if premises are not verified facts.</p>",
            "<ol id=\"relation-list\"",
            "<li id=\"relation-1\"",
            "<summary>Correct relation</summary>",
            "<summary>Retract relation</summary>",
            "<li id=\"relation-2\"",
            "<section id=\"relation-record-section\"",
            "<summary>Record relation</summary>",
            "<ol id=\"link-list\"",
            "<li id=\"link-1\"",
            "<summary>Correct link</summary>",
            "<summary>Retract link</summary>",
            "<li id=\"link-2\"",
            "<section id=\"link-record-section\"",
            "<summary>Link meaning</summary>",
        ],
    );
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("<article"), "{html}");
    assert!(!html.contains("No relations recorded yet."), "{html}");
    for name in [
        RECORD_RELATION,
        CORRECT_RELATION,
        RETRACT_RELATION,
        LINK_MEANING,
        CORRECT_LINK,
        RETRACT_LINK,
    ] {
        assert!(
            html.contains(&format!("<summary>{name}</summary>")),
            "{name}"
        );
        assert!(html.contains(&format!("aria-label=\"{name}\"")), "{name}");
    }
}

#[test]
fn every_form_has_its_labels_the_warning_and_the_save_action_in_order() {
    let html = render(Some(data()), true);
    let record = between(&html, "<summary>Record relation</summary>", "</details>");
    assert_in_order(
        record,
        &[
            "From meaning",
            "Relation type",
            "To meaning",
            "Condition (optional)",
            "<legend>Sources</legend>",
            "<p id=\"relation-record-public\" class=\"mt-3\">This relation, condition and change reason will be visible to all current topic members.</p>",
            "aria-describedby=\"relation-record-public\"",
            "Record relation</button>",
        ],
    );
    assert!(!record.contains(CHANGE_REASON), "{record}");
    assert!(record.contains("Choose explicitly"), "{record}");
    let link = between(&html, "<summary>Link meaning</summary>", "</details>");
    assert_in_order(
        link,
        &[
            "From meaning",
            "Linked target",
            "Condition (optional)",
            "<legend>Sources</legend>",
            "<p id=\"link-record-public\"",
            "aria-describedby=\"link-record-public\"",
            "Link meaning</button>",
        ],
    );
    // No target is chosen yet, so there is no target version to show.
    assert!(!link.contains(TARGET_VERSION), "{link}");
    let correct = between(&html, "<summary>Correct relation</summary>", "</details>");
    assert_in_order(
        correct,
        &[
            "From meaning",
            "Relation type",
            "To meaning",
            "Condition (optional)",
            "Change reason",
            "<legend>Sources</legend>",
            "<p id=\"relation-1-correct-public\"",
            "Correct relation</button>",
        ],
    );
    let retract = between(&html, "<summary>Retract relation</summary>", "</details>");
    assert_in_order(
        retract,
        &[
            "Change reason",
            "<p id=\"relation-1-retract-public\"",
            "aria-describedby=\"relation-1-retract-public\"",
            "Retract relation</button>",
        ],
    );
    for absent in [FROM, CONDITION, "<legend>"] {
        assert!(!retract.contains(absent), "{absent}: {retract}");
    }
    // The statement link's target is still a candidate at the version it was
    // linked at, so its correction starts with it and shows its version.
    let correct_link = between(
        &html,
        "<li id=\"link-2\"",
        "<summary>Retract link</summary>",
    );
    assert_in_order(
        correct_link,
        &[
            "<summary>Correct link</summary>",
            "From meaning",
            "Linked target",
            "<dl id=\"link-2-correct-target-version\"",
            "Target version",
            "<dd>1</dd>",
            "Condition (optional)",
            "Change reason",
            "Correct link</button>",
        ],
    );
}

#[test]
fn the_empty_state_shows_only_after_a_read_that_succeeded() {
    let html = render(Some(empty()), true);
    assert!(
        html.contains("<p id=\"relations-none\" class=\"mt-4\">No relations recorded yet.</p>"),
        "{html}"
    );
    // A failed refresh keeps what it had but never says there is nothing.
    let failed = render(Some(without_sources(&empty())), false);
    assert!(!failed.contains(NO_RELATIONS), "{failed}");
    // Loading and lost access show no list and no empty state.
    let loading = render(None, true);
    assert!(!loading.contains(NO_RELATIONS), "{loading}");
    assert!(loading.contains("Relations and links</h2>"), "{loading}");
    for absent in ["<form", "relation-list", "link-list", "<details"] {
        assert!(!loading.contains(absent), "{absent}: {loading}");
    }
}

#[test]
fn a_hidden_link_is_unobservable_no_text_placeholder_or_count() {
    let html = render(Some(empty()), true);
    for absent in [
        "link-list",
        "links to",
        "Link 1",
        "No links",
        "0 links",
        "Links",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The section reads the same as one where the viewer's links were left
    // out: only the closed record form mentions linking.
    let mut other = empty();
    other.link_snapshot = 99;
    assert_eq!(render(Some(other), true), html);
}

#[test]
fn a_relation_shows_its_labelled_facts_condition_as_written_and_earlier_versions() {
    let html = render(Some(data()), true);
    let current = between(&html, "<dl id=\"relation-1-current\"", "</dl>");
    assert_in_order(
        current,
        &[
            "Relation type",
            "<dd>Depends on</dd>",
            "From meaning",
            "Concept 1 “Account” · meaning 1 · version 2",
            "To meaning",
            "Concept 2 “Ledger” · meaning 3 · version 1",
            "Condition",
            "<dd class=\"whitespace-pre-wrap\">If invoices are monthly</dd>",
            "Version",
            "<dd>2</dd>",
            "Recorded by",
            "<dd>owner</dd>",
            "Change reason",
            "The ledger meaning was clarified",
            "Sources",
            "Material: Interview notes · Version 1",
            "Statement 3 · Version 1",
        ],
    );
    assert_in_order(
        &html,
        &[
            "<li id=\"relation-1\"",
            "Relation 1",
            "Recorded by observer",
            "<details id=\"relation-1-previous\"",
            "<summary>Previous versions</summary>",
            "<li id=\"relation-1-v1\"",
            "is related to",
            "<dd>Related to</dd>",
        ],
    );
}

#[test]
fn a_retracted_relation_shows_its_retraction_and_no_forms() {
    let html = render(Some(data()), true);
    let retracted = between(&html, "<li id=\"relation-2\"", "</li>");
    assert_in_order(
        retracted,
        &[
            "disputes",
            "<dl id=\"relation-2-retracted\"",
            "Retracted",
            "<dd>Version 1 retracted by observer</dd>",
            "Change reason",
            "Recorded by mistake",
        ],
    );
    for absent in [
        "<form",
        "<summary>Correct relation</summary>",
        "<summary>Retract relation</summary>",
    ] {
        assert!(!retracted.contains(absent), "{absent}: {retracted}");
    }
}

#[test]
fn a_link_shows_recorded_and_current_target_versions_and_changed_only_when_it_moved() {
    let html = render(Some(data()), true);
    let moved = between(&html, "<dl id=\"link-1-current-target\"", "</dl>");
    assert_in_order(
        moved,
        &[
            "Recorded version",
            "<dd>1</dd>",
            "Current version",
            "<dd>3</dd>",
            "<dd id=\"link-1-current-changed\">Changed</dd>",
            "Target text",
            "Invoices are monthly",
            "Claim state",
            "<dd>Unverified</dd>",
            "Condition",
            "If the pilot runs",
        ],
    );
    let link = between(&html, "<li id=\"link-1\"", "<details");
    assert_in_order(
        link,
        &[
            "Link 1",
            "<p id=\"link-1-current-sentence\"",
            "links to claim 2",
            "Linked target",
            "Claim 2",
            "Condition",
            "If billing stays monthly",
            "Version",
            "Material: Interview notes · Version 1",
        ],
    );
    // Without a recorded text only the versions show; nothing moved.
    let still = between(&html, "<dl id=\"link-2-current-target\"", "</dl>");
    for absent in [CHANGED, TARGET_TEXT, CLAIM_STATE] {
        assert!(!still.contains(absent), "{absent}: {still}");
    }
    assert_in_order(
        still,
        &[
            "Recorded version",
            "<dd>1</dd>",
            "Current version",
            "<dd>1</dd>",
        ],
    );
}

// ── Failed refresh ─────────────────────────────────────────────────────────

#[test]
fn a_failed_refresh_shows_no_material_source_of_a_relation_or_link_and_keeps_targets() {
    let read = data();
    let shown = without_sources(&read);
    assert_eq!(
        shown.relations[0].current.sources,
        vec![statement_source(3, 1, 1)]
    );
    assert!(shown.links[0].current.sources.is_empty());
    assert!(shown.material_candidates.is_empty() && shown.statement_candidates.is_empty());
    assert_eq!(shown.target_candidates, read.target_candidates);
    assert_eq!(
        shown.relations[0].current.condition,
        read.relations[0].current.condition
    );
    assert_eq!(shown.links[0].current.target, read.links[0].current.target);
    let html = render(Some(shown), false);
    assert!(!html.contains("Interview notes"), "{html}");
    assert!(html.contains("Statement 3 · Version 1"), "{html}");
}

// ── Validation ─────────────────────────────────────────────────────────────

fn relation_fields(from: &str, kind: &str, to: &str, condition: &str) -> Fields {
    fields_of(&[
        (FROM, from),
        (RELATION_TYPE, kind),
        (TO, to),
        (CONDITION, condition),
    ])
}

#[test]
fn a_relation_needs_both_ends_and_a_type_and_an_empty_condition_is_none() {
    assert_eq!(
        validate_relation(
            &relation_fields("1-1-2", "depends_on", "2-3-1", "  \n "),
            &[],
            false
        ),
        Ok(RelationInput {
            from: end(1, 1, 2),
            to: end(2, 3, 1),
            relation_type: RelationTypeWire::DependsOn,
            condition: String::new(),
            reason: String::new(),
        })
    );
    assert_eq!(
        validate_relation(
            &relation_fields("1-1-2", "disputes", "2-3-1", "  If x\n  "),
            &[],
            false
        )
        .map(|input| input.condition),
        Ok("If x".to_owned())
    );
    let errors = validate_relation(&Fields::new(), &[], false).expect_err("nothing chosen");
    assert_eq!(errors.get(FROM).map(String::as_str), Some(CHOOSE_MEANING));
    assert_eq!(
        errors.get(RELATION_TYPE).map(String::as_str),
        Some(CHOOSE_TYPE)
    );
    assert_eq!(errors.get(TO).map(String::as_str), Some(CHOOSE_MEANING));
    assert!(!errors.contains_key(CONDITION));
}

#[test]
fn a_meaning_cannot_be_related_to_itself_at_any_version() {
    for to in ["1-1-2", "1-1-1"] {
        let errors = validate_relation(&relation_fields("1-1-2", "related_to", to, ""), &[], false)
            .expect_err("self relation");
        assert_eq!(errors.get(TO).map(String::as_str), Some(SELF_RELATION));
    }
    assert_eq!(SELF_RELATION, "A meaning cannot be related to itself.");
}

#[test]
fn the_condition_is_checked_raw_for_controls_then_for_length_in_characters() {
    for raw in ["\tIf x", "If x\u{7}", "\u{1b}"] {
        let errors = validate_relation(
            &relation_fields("1-1-2", "depends_on", "2-3-1", raw),
            &[],
            false,
        )
        .expect_err("control");
        assert_eq!(
            errors.get(CONDITION).map(String::as_str),
            Some("Remove control characters from the condition.")
        );
    }
    let at = |count: usize| relation_fields("1-1-2", "depends_on", "2-3-1", &"é".repeat(count));
    assert!(validate_relation(&at(4000), &[], false).is_ok());
    let errors = validate_relation(&at(4001), &[], false).expect_err("too long");
    assert_eq!(
        errors.get(CONDITION).map(String::as_str),
        Some("Keep the condition to 4000 characters or fewer.")
    );
}

#[test]
fn a_correction_or_retraction_needs_a_reason_in_the_servers_wording() {
    let base = relation_fields("1-1-2", "depends_on", "2-3-1", "");
    let with = |reason: &str| {
        let mut fields = base.clone();
        fields.insert(CHANGE_REASON.into(), reason.into());
        fields
    };
    let too_long = "é".repeat(1001);
    for (reason, message) in [
        ("", "Enter why this is changed."),
        ("   ", "Enter why this is changed."),
        ("Why\u{7}", "Remove control characters from the reason."),
        (
            too_long.as_str(),
            "Keep the reason to 1000 characters or fewer.",
        ),
    ] {
        let errors = validate_relation(&with(reason), &[], true).expect_err("reason");
        assert_eq!(errors.get(CHANGE_REASON).map(String::as_str), Some(message));
        let errors = validate_retract(&with(reason)).expect_err("reason");
        assert_eq!(errors.get(CHANGE_REASON).map(String::as_str), Some(message));
    }
    assert_eq!(
        validate_relation(&with("  Clarified\n"), &[], true).map(|input| input.reason),
        Ok("Clarified".to_owned())
    );
    assert_eq!(
        validate_retract(&with(&"é".repeat(1000))).map(|reason| reason.chars().count()),
        Ok(1000)
    );
}

#[test]
fn sources_are_judged_as_for_meanings() {
    let fields = relation_fields("1-1-2", "depends_on", "2-3-1", "");
    assert!(validate_relation(&fields, &many(10), false).is_ok());
    let errors = validate_relation(&fields, &many(11), false).expect_err("too many");
    assert_eq!(
        errors.get(SOURCES).map(String::as_str),
        Some("Choose at most 10 sources.")
    );
    let mut twice = many(1);
    twice.extend(many(1));
    let errors = validate_relation(&fields, &twice, false).expect_err("duplicate");
    assert_eq!(
        errors.get(SOURCES).map(String::as_str),
        Some("Choose each source only once.")
    );
}

#[test]
fn a_link_needs_a_meaning_and_a_target() {
    let fields = fields_of(&[(FROM, "1-1-2"), (LINKED_TARGET, "claim-2-3")]);
    assert_eq!(
        validate_link(&fields, &[], false),
        Ok(LinkInput {
            meaning: end(1, 1, 2),
            target: LinkTargetChoiceWire {
                kind: LinkTargetKindWire::Claim,
                handle: 2,
                version: 3,
            },
            condition: String::new(),
            reason: String::new(),
        })
    );
    let errors = validate_link(&fields_of(&[(CONDITION, "\u{7}")]), &[], true).expect_err("empty");
    assert_eq!(errors.get(FROM).map(String::as_str), Some(CHOOSE_MEANING));
    assert_eq!(
        errors.get(LINKED_TARGET).map(String::as_str),
        Some(CHOOSE_TARGET)
    );
    assert_eq!(
        errors.get(CONDITION).map(String::as_str),
        Some("Remove control characters from the condition.")
    );
    assert_eq!(
        errors.get(CHANGE_REASON).map(String::as_str),
        Some("Enter why this is changed.")
    );
}

// ── Starting values and pins ───────────────────────────────────────────────

#[test]
fn a_correction_starts_with_the_current_value_only_where_it_is_still_selectable() {
    let read = data();
    let relation = &read.relations[0];
    assert_eq!(
        relation_initial(&relation.current, &read.concepts),
        fields_of(&[
            (FROM, "1-1-2"),
            (RELATION_TYPE, "depends_on"),
            (TO, "2-3-1"),
            (CONDITION, "If invoices are monthly"),
        ])
    );
    // An end at a meaning version that moved on is not offered again.
    assert_eq!(
        relation_initial(&relation.previous[0], &read.concepts),
        fields_of(&[
            (RELATION_TYPE, "related_to"),
            (TO, "1-2-1"),
            (CONDITION, ""),
        ])
    );
    // The claim moved on from the version linked, so it is chosen again;
    // the statement is still a candidate at its linked version.
    assert_eq!(
        link_initial(
            &read.links[0].current,
            &read.concepts,
            &read.target_candidates
        ),
        fields_of(&[(FROM, "1-1-2"), (CONDITION, "If billing stays monthly")])
    );
    assert_eq!(
        link_initial(
            &read.links[1].current,
            &read.concepts,
            &read.target_candidates
        ),
        fields_of(&[
            (FROM, "2-3-1"),
            (LINKED_TARGET, "statement-4-1"),
            (CONDITION, "")
        ])
    );
    assert_eq!(
        chosen_target_version(&fields_of(&[(LINKED_TARGET, "statement-4-1")])),
        Some(1)
    );
    assert_eq!(chosen_target_version(&Fields::new()), None);
}

#[test]
fn a_correction_preselects_only_the_sources_still_selectable_at_the_cited_version() {
    let read = data();
    let candidates = Candidates::of(&read);
    assert_eq!(
        preselected_sources(&read.relations[0].current.sources, &candidates),
        BTreeSet::from([
            Pick::Material {
                handle: 1,
                version: 1
            },
            Pick::Statement {
                number: 3,
                version: 1
            },
        ])
    );
    let moved = [
        material_source(1, "Interview notes", 1, 2),
        statement_source(3, 2, 2),
    ];
    assert!(preselected_sources(&moved, &candidates).is_empty());
    let html = render(Some(read), true);
    let form = between(&html, "<summary>Correct relation</summary>", "</details>");
    assert_eq!(form.matches("checked").count(), 2, "{form}");
    let record = between(&html, "<summary>Record relation</summary>", "</details>");
    assert_eq!(record.matches("checked").count(), 0, "{record}");
}

#[test]
fn what_the_member_set_stays_over_a_later_reads_starting_values() {
    let pinned = fields_of(&[(FROM, "1-1-2"), (CONDITION, "")]);
    let later = fields_of(&[(FROM, "1-1-3"), (TO, "2-3-2"), (CONDITION, "new")]);
    assert_eq!(
        effective(&pinned, &later),
        fields_of(&[(FROM, "1-1-2"), (TO, "2-3-2"), (CONDITION, "")])
    );
}

#[test]
fn the_requests_carry_the_pinned_snapshots_and_versions_never_a_later_reads() {
    let first = ReadPins::of(&data());
    assert_eq!(
        first,
        ReadPins {
            target: 12,
            link: 11
        }
    );
    let mut later_read = data();
    later_read.target_snapshot = 99;
    later_read.link_snapshot = 98;
    let later = ReadPins::of(&later_read);
    assert_eq!(pins_of(None, later), later);
    assert_eq!(
        pins_of(Some(first), later),
        first,
        "a later read never re-bases the pin"
    );
    let input = LinkInput {
        meaning: end(1, 1, 2),
        target: LinkTargetChoiceWire {
            kind: LinkTargetKindWire::Claim,
            handle: 2,
            version: 3,
        },
        condition: "If x".into(),
        reason: "Because".into(),
    };
    let row = Row {
        number: 1,
        version: 1,
    };
    let correct = correct_link_request(topic(), row, input.clone(), first, 4, many(1));
    assert_eq!(
        correct,
        CorrectLinkWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            link: 1,
            link_snapshot: 11,
            version: 1,
            meaning: end(1, 1, 2),
            target: input.target,
            target_snapshot: 12,
            condition: "If x".into(),
            reason: "Because".into(),
            candidate_snapshot: 4,
            sources: many(1),
        }
    );
    let record = record_link_request(topic(), input.clone(), first, 4, vec![]);
    assert_eq!(
        (
            record.target_snapshot,
            record.meaning,
            record.condition.as_str()
        ),
        (12, end(1, 1, 2), "If x")
    );
    let retract = retract_link_request(topic(), row, first, "Gone".into());
    assert_eq!(
        (retract.link, retract.link_snapshot, retract.version),
        (1, 11, 1)
    );
    let relation = RelationInput {
        from: end(1, 1, 1),
        to: end(2, 3, 1),
        relation_type: RelationTypeWire::Disputes,
        condition: String::new(),
        reason: "Why".into(),
    };
    // A stale end is sent exactly as chosen; the server answers with a
    // conflict.
    let stale = record_relation_request(topic(), relation.clone(), 4, vec![]);
    assert_eq!((stale.from, stale.candidate_snapshot), (end(1, 1, 1), 4));
    let corrected = correct_relation_request(
        topic(),
        Row {
            number: 1,
            version: 2,
        },
        relation,
        4,
        vec![],
    );
    assert_eq!(
        (
            corrected.relation,
            corrected.version,
            corrected.reason.as_str()
        ),
        (1, 2, "Why")
    );
    let retracted = retract_relation_request(
        topic(),
        Row {
            number: 2,
            version: 1,
        },
        "Mistake".into(),
    );
    assert_eq!((retracted.relation, retracted.version), (2, 1));
}

#[test]
fn a_retained_request_survives_a_later_read_and_re_render_with_its_command_and_version() {
    let input = LinkInput {
        meaning: end(1, 1, 2),
        target: LinkTargetChoiceWire {
            kind: LinkTargetKindWire::Statement,
            handle: 4,
            version: 1,
        },
        condition: String::new(),
        reason: "Because".into(),
    };
    let pinned = ReadPins {
        target: 12,
        link: 11,
    };
    let later = ReadPins {
        target: 99,
        link: 98,
    };
    let build = |version: u64, read: ReadPins| {
        correct_link_request(
            topic(),
            Row { number: 2, version },
            input.clone(),
            pins_of(Some(pinned), read),
            4,
            vec![],
        )
    };
    let mut retry = Retry::<CorrectLinkWire>::new();
    retry.drafting(1);
    let sent = retry
        .submit(1, |version| build(version, pinned))
        .expect("sent");
    assert_ne!(sent.command_id, Uuid::nil());
    retry.failed(&Failure::Rejected(
        "That relation or link is not in this topic.".into(),
    ));
    // A later read moved the link to version 2 and both snapshots; the draft
    // still names version 1 and the pinned snapshots: the same command.
    let again = retry
        .submit(2, |version| build(version, later))
        .expect("again");
    assert_eq!(again, sent);
    // An unknown outcome: nothing new can be built, only the exact request
    // is sent again.
    retry.failed(&Failure::Unknown);
    assert_eq!(retry.submit(2, |version| build(version, later)), None);
    assert_eq!(retry.recover(), Some(sent));
}

#[test]
fn every_request_keeps_or_replaces_only_its_command_id() {
    let id = Uuid::from_u128(42);
    let row = Row {
        number: 1,
        version: 1,
    };
    let pins = ReadPins { target: 1, link: 1 };
    let relation = RelationInput {
        from: end(1, 1, 2),
        to: end(2, 3, 1),
        relation_type: RelationTypeWire::DependsOn,
        condition: String::new(),
        reason: "r".into(),
    };
    let link = LinkInput {
        meaning: end(1, 1, 2),
        target: LinkTargetChoiceWire {
            kind: LinkTargetKindWire::Decision,
            handle: 0,
            version: 2,
        },
        condition: String::new(),
        reason: "r".into(),
    };
    let record = record_relation_request(topic(), relation.clone(), 4, vec![]).with_command_id(id);
    assert_eq!((record.command_id(), record.from), (id, end(1, 1, 2)));
    let correct = correct_relation_request(topic(), row, relation, 4, vec![]).with_command_id(id);
    assert_eq!((correct.command_id(), correct.relation), (id, 1));
    let retract = retract_relation_request(topic(), row, "r".into()).with_command_id(id);
    assert_eq!((retract.command_id(), retract.reason.as_str()), (id, "r"));
    let record = record_link_request(topic(), link.clone(), pins, 4, vec![]).with_command_id(id);
    assert_eq!((record.command_id(), record.target), (id, link.target));
    let correct = correct_link_request(topic(), row, link, pins, 4, vec![]).with_command_id(id);
    assert_eq!((correct.command_id(), correct.link_snapshot), (id, 1));
    let retract = retract_link_request(topic(), row, pins, "r".into()).with_command_id(id);
    assert_eq!((retract.command_id(), retract.link), (id, 1));
}

// ── The record controllers ─────────────────────────────────────────────────

#[test]
fn an_unknown_record_shows_only_its_recovery_through_live_reads_reload_and_lost_access() {
    let (mut dom, probe) = mount(Some(data()), true);
    let relation = dom.in_runtime(|| *probe.relation.peek()).expect("mounted");
    let input = RelationInput {
        from: end(1, 1, 2),
        to: end(2, 3, 1),
        relation_type: RelationTypeWire::RelatedTo,
        condition: String::new(),
        reason: String::new(),
    };
    let sent = dom.in_runtime(|| {
        let mut retry = relation.retry;
        let sent = retry
            .write()
            .submit(0, |_| record_relation_request(topic(), input, 4, vec![]));
        relation.sending();
        assert_eq!(
            relation.settle::<RelationResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        sent
    });
    assert!(sent.is_some());
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let section = between(
        &html,
        "<section id=\"relation-record-section\"",
        "</section>",
    );
    assert_in_order(
        section,
        &[
            "<p id=\"relation-record-error\" role=\"alert\" class=\"mt-4\">Outcome unknown. Retry recording the relation to confirm it before recording another.</p>",
            "<p id=\"relation-record-recovery-reason\">Retry recording the relation to confirm sends your earlier request unchanged; it cannot record a second relation.</p>",
            "<button id=\"relation-record-recovery\" type=\"button\"",
            "Retry recording the relation to confirm</button>",
        ],
    );
    for absent in ["<form", "<details", "Record relation</summary>"] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    // A live read with other snapshots and a reload follow; then access is
    // lost. The request does not move and the recovery stays.
    let mut next = data();
    next.candidate_snapshot = 9;
    next.target_snapshot = 99;
    dom.in_runtime(|| {
        let mut live = probe.data;
        live.set(Some(next));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        let mut live = probe.data;
        live.set(None);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("relation-record-recovery"), "{html}");
    for absent in ["<form", "Account", "relation-1", "Interview notes"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    dom.in_runtime(|| {
        assert_eq!(relation.retry.read().request, sent);
        assert!(relation.retry.read().unknown);
        assert_eq!(relation.recover(), sent, "the exact retained request");
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming the relation…</button>"), "{html}");
}

#[test]
fn a_conflict_forgets_the_link_draft_its_pins_and_versioned_choices_only_at_a_reload() {
    let (mut dom, probe) = mount(Some(data()), true);
    let link = dom.in_runtime(|| *probe.link.peek()).expect("mounted");
    let pins = dom.in_runtime(|| *probe.link_pins.peek()).expect("mounted");
    dom.in_runtime(|| {
        let mut fields = link.fields;
        fields.write().insert(FROM.into(), "1-1-2".into());
        fields
            .write()
            .insert(LINKED_TARGET.into(), "claim-2-3".into());
        fields.write().insert(CONDITION.into(), "If x".into());
        pin_read(pins, ReadPins::of(&data()));
        let mut retry = link.retry;
        retry.write().drafting(0);
        let input = LinkInput {
            meaning: end(1, 1, 2),
            target: LinkTargetChoiceWire {
                kind: LinkTargetKindWire::Claim,
                handle: 2,
                version: 3,
            },
            condition: "If x".into(),
            reason: String::new(),
        };
        retry.write().submit(0, |_| {
            record_link_request(topic(), input, ReadPins::of(&data()), 4, vec![])
        });
        link.sending();
        assert_eq!(
            link.settle::<LinkResultWire>(Err(conflict()), CONFLICT_TEXT),
            None
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<p id=\"link-record-error\" role=\"alert\">The relation, target or source changed. Reload and choose again.</p>"),
        "{html}"
    );
    dom.in_runtime(|| {
        assert!(pins.peek().is_some(), "a conflict alone keeps the pins");
        assert!(link.fields.peek().contains_key(FROM));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(link.retry.peek().request, None);
        assert_eq!(*pins.peek(), None);
        let fields = link.fields.peek();
        assert!(!fields.contains_key(FROM) && !fields.contains_key(LINKED_TARGET));
        assert_eq!(fields.get(CONDITION).map(String::as_str), Some("If x"));
    });
    let html = dioxus_ssr::render(&dom);
    assert!(
        !html.contains("link-record-error"),
        "the reload clears the line: {html}"
    );
}

#[test]
fn a_confirmed_record_reports_its_status_and_forgets_its_pins() {
    let (mut dom, probe) = mount(Some(data()), true);
    let link = dom.in_runtime(|| *probe.link.peek()).expect("mounted");
    let pins = dom.in_runtime(|| *probe.link_pins.peek()).expect("mounted");
    dom.in_runtime(|| {
        pin_read(pins, ReadPins::of(&data()));
        let mut retry = link.retry;
        retry.write().drafting(0);
        let confirmed = link.settle::<LinkResultWire>(
            Ok(LinkResultWire {
                version: 1,
                cursor: "c".into(),
            }),
            CONFLICT_TEXT,
        );
        assert!(confirmed.is_some());
        link.report(true, LINK_RECORDED.into());
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| assert_eq!(*pins.peek(), None));
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(
            "<p id=\"link-record-result\" role=\"status\" tabindex=\"-1\">Link recorded.</p>"
        ),
        "{html}"
    );
}

#[test]
fn a_pinned_choice_a_later_read_no_longer_offers_stays_chosen_and_named_so() {
    assert_eq!(STALE_CHOICE, "Chosen earlier, no longer offered");
    assert_eq!(
        [CHOOSE_MEANING, CHOOSE_TYPE, CHOOSE_TARGET],
        [
            "Choose a meaning.",
            "Choose a relation type.",
            "Choose a target."
        ]
    );
    let (mut dom, probe) = mount(Some(data()), true);
    let relation = dom.in_runtime(|| *probe.relation.peek()).expect("mounted");
    dom.in_runtime(|| {
        // Meaning 1 was at version 1 when the member chose it; the read now
        // has it at version 2.
        let mut fields = relation.fields;
        fields.write().insert(FROM.into(), "1-1-1".into());
        let mut retry = relation.retry;
        retry.write().drafting(0);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let form = between(&html, "<summary>Record relation</summary>", "</details>");
    assert!(
        form.contains("value=\"1-1-1\""),
        "the pinned choice is still the selection: {form}"
    );
    assert!(form.contains(STALE_CHOICE), "{form}");
    dom.in_runtime(|| {
        assert_eq!(
            relation.fields.peek().get(FROM).map(String::as_str),
            Some("1-1-1"),
            "a later read never re-bases the pinned end"
        );
    });
}

#[test]
fn a_retraction_form_states_only_what_it_records_and_a_superseded_statement_is_labelled() {
    assert_eq!(
        RETRACT_WARNING,
        "This change reason will be visible to all current topic members."
    );
    assert!(!RETRACT_WARNING.contains("condition"));
    assert_eq!(SUPERSEDED, "Superseded");
}
