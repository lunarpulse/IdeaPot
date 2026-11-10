use super::*;
use crate::command::{failure, Failure};

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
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

fn version_of(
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

fn meaning_of(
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

fn concept_of(concept: u64, term: &str, by: &str, meanings: Vec<MeaningWire>) -> ConceptWire {
    ConceptWire {
        concept,
        term: term.into(),
        recorded_by: by.into(),
        meanings,
    }
}

fn material(handle: u64, title: &str, version: u64) -> ConceptMaterialCandidateWire {
    ConceptMaterialCandidateWire {
        handle,
        title: title.into(),
        version,
    }
}

fn statement(number: u64, version: u64) -> ConceptStatementCandidateWire {
    ConceptStatementCandidateWire {
        statement: number,
        version,
    }
}

fn concepts(
    list: Vec<ConceptWire>,
    materials: Vec<ConceptMaterialCandidateWire>,
    statements: Vec<ConceptStatementCandidateWire>,
) -> ConceptsWire {
    ConceptsWire {
        schema_version: 1,
        topic_version: 6,
        read_at_micros: 5_000_000,
        candidate_snapshot: 4,
        concepts: list,
        material_candidates: materials,
        statement_candidates: statements,
        relations: Vec::new(),
        links: Vec::new(),
        link_snapshot: 0,
        target_snapshot: 0,
        target_candidates: Vec::new(),
    }
}

/// Two concepts of the same spelling, the first with two independent
/// meanings (the first corrected once, with a source and a reason).
fn account_topic() -> ConceptsWire {
    concepts(
        vec![
            concept_of(
                1,
                "Account",
                "owner",
                vec![
                    meaning_of(
                        1,
                        version_of(
                            2,
                            "A billing party, corrected",
                            "observer",
                            Some("The first wording missed invoices"),
                            vec![
                                material_source(1, "Interview notes", 1, 1),
                                statement_source(3, 1, 1),
                            ],
                        ),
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
            concept_of(
                2,
                "Account",
                "observer",
                vec![meaning_of(
                    3,
                    version_of(1, "A ledger heading", "observer", None, vec![]),
                    vec![],
                )],
            ),
        ],
        vec![
            material(1, "Interview notes", 1),
            material(2, "Call log", 2),
        ],
        vec![statement(3, 1), statement(4, 2)],
    )
}

fn result(version: u64) -> ConceptResultWire {
    ConceptResultWire {
        concept: 1,
        meaning: 1,
        version,
        cursor: "c".into(),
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

fn message_of(errors: &Fields, field: &str) -> String {
    errors
        .get(field)
        .unwrap_or_else(|| panic!("no error for {field}: {errors:?}"))
        .clone()
}

fn choice(kind: ConceptSourceKindWire, handle: u64) -> ConceptSourceChoiceWire {
    ConceptSourceChoiceWire {
        kind,
        handle,
        version: 1,
    }
}

fn many(count: u64) -> Vec<ConceptSourceChoiceWire> {
    (1..=count)
        .map(|handle| choice(ConceptSourceKindWire::Statement, handle))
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

// ── Rendering ──────────────────────────────────────────────────────────────

#[component]
fn ListHarness(data: ConceptsWire) -> Element {
    rsx! {
        ConceptList { topic_id: topic(), data, reload_generation: 0, oncommitted: |_| {} }
    }
}

/// The records and the controllers the test can reach, which outlive the
/// forms, the live re-reads and lost access, as in `ConceptRecords`.
#[derive(Clone, Copy)]
struct Probe {
    reload: Signal<u64>,
    live: Signal<Option<ConceptsWire>>,
    /// Lost access: the records render without data.
    denied: Signal<bool>,
    create: Signal<Option<Controller<CreateConceptWire>>>,
    create_pick: Signal<Option<Signal<Option<SourcePick>>>>,
    add: Signal<Option<Controller<AddMeaningWire>>>,
    add_pick: Signal<Option<Signal<Option<SourcePick>>>>,
    correct: Signal<Option<Controller<CorrectMeaningWire>>>,
    correct_pick: Signal<Option<Signal<Option<SourcePick>>>>,
}

#[component]
fn Harness(data: ConceptsWire) -> Element {
    let mut probe = use_context::<Probe>();
    let generation = (probe.reload)();
    let create = use_controller::<CreateConceptWire>(generation);
    let add = use_controller::<AddMeaningWire>(generation);
    let correct = use_controller::<CorrectMeaningWire>(generation);
    let create_pick = use_signal(|| None::<SourcePick>);
    let add_pick = use_signal(|| None::<SourcePick>);
    let correct_pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(create.retry, create_pick);
    use_pick_reset(add.retry, add_pick);
    use_pick_reset(correct.retry, correct_pick);
    use_effect(move || probe.create.set(Some(create)));
    use_effect(move || probe.create_pick.set(Some(create_pick)));
    use_effect(move || probe.add.set(Some(add)));
    use_effect(move || probe.add_pick.set(Some(add_pick)));
    use_effect(move || probe.correct.set(Some(correct)));
    use_effect(move || probe.correct_pick.set(Some(correct_pick)));
    let data = (probe.live)().unwrap_or(data);
    let candidates = Candidates::of(&data);
    rsx! {
        if (probe.denied)() {
            CreateCommand { topic_id: topic(), candidates: None, controller: create, pick: create_pick, oncreate: move |_| {}, onrecover: move |_| {} }
        } else {
            CreateCommand { topic_id: topic(), candidates: Some(candidates.clone()), controller: create, pick: create_pick, oncreate: move |_| {}, onrecover: move |_| {} }
            if let Some(first) = data.concepts.first() {
                ol {
                    ConceptBodyOnly { concept: first.clone(), candidates: candidates.clone(), controller: add, pick: add_pick }
                    if let Some(meaning) = first.meanings.first() {
                        MeaningBody { topic_id: topic(), concept: first.concept, meaning: meaning.clone(), candidates: candidates.clone(),
                            controller: correct, pick: correct_pick, oncorrect: move |_| {}, onrecover: move |_| {}
                        }
                    }
                }
            }
        }
    }
}

/// The concept's own part (term and add-meaning command) without the
/// meanings' own controllers.
#[component]
fn ConceptBodyOnly(
    concept: ConceptWire,
    candidates: Candidates,
    controller: Controller<AddMeaningWire>,
    pick: Signal<Option<SourcePick>>,
) -> Element {
    let concept = ConceptWire {
        meanings: vec![],
        ..concept
    };
    rsx! {
        ConceptBody { topic_id: topic(), concept, candidates, reload_generation: 0, oncommitted: |_| {},
            controller, pick, onadd: move |_| {}, onrecover: move |_| {}
        }
    }
}

fn settle_dom(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

fn probe(dom: &mut VirtualDom) -> Probe {
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        reload: Signal::new(0),
        live: Signal::new(None),
        denied: Signal::new(false),
        create: Signal::new(None),
        create_pick: Signal::new(None),
        add: Signal::new(None),
        add_pick: Signal::new(None),
        correct: Signal::new(None),
        correct_pick: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle_dom(dom);
    probe
}

fn harness_dom(data: ConceptsWire) -> VirtualDom {
    VirtualDom::new_with_props(Harness, HarnessProps { data })
}

fn render_list(data: ConceptsWire) -> String {
    let mut dom = VirtualDom::new_with_props(ListHarness, ListHarnessProps { data });
    dom.rebuild_in_place();
    settle_dom(&mut dom);
    dioxus_ssr::render(&dom)
}

fn render_harness(data: ConceptsWire) -> String {
    let mut dom = harness_dom(data);
    probe(&mut dom);
    dioxus_ssr::render(&dom)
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

#[test]
fn the_fixed_wording_the_route_and_the_wake_kinds_are_exact() {
    assert_eq!(HEADING, "Concepts and relations (S-06)");
    assert_eq!(
        DESCRIPTION,
        "Different meanings remain separate; recording a meaning is not agreement or verification."
    );
    assert_eq!(NO_CONCEPTS, "No concepts in this topic yet.");
    assert_eq!(LOADING, "Loading concepts…");
    assert_eq!(LOAD_FAILED, "Concepts could not be loaded.");
    assert_eq!(
        CONFLICT_TEXT,
        "The concept or source changed. Reload and choose again."
    );
    assert_eq!(
        PUBLIC_WARNING,
        "This term, meaning and correction reason will be visible to all current topic members."
    );
    assert_eq!(
        [CREATE, ADD, CORRECT],
        ["Create concept", "Add meaning", "Correct meaning"]
    );
    assert_eq!(
        [CREATED, ADDED, CORRECTED],
        ["Concept recorded.", "Meaning added.", "Meaning corrected."]
    );
    assert_eq!(
        [TERM, MEANING, REASON, SOURCES, SOURCE_VERSION],
        [
            "Term",
            "Meaning",
            "Correction reason",
            "Sources",
            "Source version"
        ]
    );
    assert_eq!(
        [VERSION, RECORDED_BY, PREVIOUS],
        ["Version", "Recorded by", "Previous versions"]
    );
    assert_eq!(TERM_WORDING[0], "Enter the term.");
    assert_eq!(
        MEANING_WORDING[2],
        "Keep the meaning to 4000 characters or fewer."
    );
    assert_eq!(
        REASON_WORDING[1],
        "Remove control characters from the reason."
    );
    assert_eq!(TOO_MANY_SOURCES, "Choose at most 10 sources.");
    assert_eq!(DUPLICATE_SOURCE, "Choose each source only once.");
    assert_eq!(
        (
            CONCEPT_TERM_MAX_CHARS,
            CONCEPT_MEANING_MAX_CHARS,
            CONCEPT_REASON_MAX_CHARS,
            CONCEPT_MAX_SOURCES
        ),
        (120, 4000, 1000, 10)
    );
    let route = crate::Route::Concepts {
        topic_id: topic().to_string(),
    };
    assert_eq!(
        route.to_string(),
        "/topics/00000000-0000-0000-0000-000000000007/concepts"
    );
    // Exactly the kinds that can change the screen, no more: the concepts and
    // their sources, and a link target's current version (claim review,
    // decision wording, officialization and reconsideration).
    assert_eq!(
        WAKE_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::Concept,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Claim,
            ChangeKind::Agreement
        ]
    );
}

#[test]
fn server_refusals_are_shown_as_the_server_wrote_them_and_a_conflict_in_the_screens_words() {
    assert_eq!(failure(&offline()), Failure::Unknown);
    assert_eq!(failure(&conflict()), Failure::Conflict);
    assert_eq!(
        failure(&ServerFnError::new("The selected source is unavailable.")),
        Failure::Rejected("The selected source is unavailable.".into())
    );
    assert_eq!(
        failure(&ServerFnError::new("not found")),
        Failure::Rejected("Topic unavailable".into())
    );
}

#[test]
fn a_concept_list_keeps_every_concept_and_every_meaning_apart_in_number_order() {
    let html = render_list(account_topic());
    assert_in_order(
        &html,
        &[
            "<ol id=\"concept-list\" aria-label=\"Concepts\"",
            "<li id=\"concept-1\"",
            "Concept 1: Account",
            "Recorded by owner",
            "<ol id=\"concept-1-meanings\" aria-label=\"Meanings of concept 1\"",
            "<li id=\"meaning-1\"",
            "Meaning 1",
            "A billing party, corrected",
            "<li id=\"meaning-2\"",
            "Meaning 2",
            "A login identity",
            "<li id=\"concept-2\"",
            "Concept 2: Account",
            "<li id=\"meaning-3\"",
            "Meaning 3",
            "A ledger heading",
        ],
    );
    // The same spelling is two concepts, never merged or grouped.
    assert_eq!(html.matches("<li id=\"concept-").count(), 2);
    assert_eq!(html.matches(": Account</h3>").count(), 2);
    assert!(!html.contains("concepts-none"), "{html}");
    // Lists, not articles (the Q&A specs index `article`).
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn a_version_shows_its_labelled_facts_and_the_sources_block_only_with_a_source() {
    let html = render_list(account_topic());
    let current = between(&html, "<dl id=\"meaning-1-current\"", "</dl>");
    assert_in_order(
        current,
        &[
            "<dt class=\"font-semibold\">Meaning</dt>",
            "A billing party, corrected",
            ">Version</dt>",
            "<dd>2</dd>",
            ">Recorded by</dt>",
            "<dd>observer</dd>",
            ">Correction reason</dt>",
            "The first wording missed invoices",
            ">Sources</dt>",
            "Material: Interview notes · Version 1",
            "Statement 3 · Version 1",
        ],
    );
    // A first version has no correction reason; a version with no visible
    // source has no Sources label, no placeholder and no count.
    let first = between(&html, "<dl id=\"meaning-2-current\"", "</dl>");
    assert!(!first.contains("Correction reason"), "{first}");
    assert!(!first.contains("Sources"), "{first}");
    assert_eq!(
        html.matches(">Sources</dt>").count(),
        1,
        "only the one version with sources has the block: {html}"
    );
    for absent in [
        "No visible sources.",
        "No sources",
        "source(s)",
        "hidden",
        "private",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn previous_versions_are_a_labelled_list_newest_first_and_a_former_member_is_named_so() {
    let corrected = meaning_of(
        1,
        version_of(3, "Third", "owner", Some("Why 3"), vec![]),
        vec![
            version_of(2, "Second", "observer", Some("Why 2"), vec![]),
            version_of(1, "First", "a former member", None, vec![]),
        ],
    );
    let html = render_list(concepts(
        vec![concept_of(1, "Term", "a former member", vec![corrected])],
        vec![],
        vec![],
    ));
    assert_in_order(
        &html,
        &[
            "<section id=\"meaning-1-previous-section\" aria-labelledby=\"meaning-1-previous-heading\"",
            "<h5 id=\"meaning-1-previous-heading\"",
            "Previous versions</h5>",
            "<ol id=\"meaning-1-previous\" aria-labelledby=\"meaning-1-previous-heading\"",
            "<li id=\"meaning-1-v2\"",
            "Second",
            "Why 2",
            "<li id=\"meaning-1-v1\"",
            "First",
            "<dd>a former member</dd>",
        ],
    );
    // The current version is not among the previous ones, and the recorder of
    // the concept is a former member too.
    assert!(html.contains("Recorded by a former member"), "{html}");
    let previous = between(&html, "<ol id=\"meaning-1-previous\"", "</ol>");
    assert!(!previous.contains("Third"), "{previous}");
    let without = render_list(account_topic());
    assert_eq!(
        without.matches("Previous versions").count(),
        1,
        "only the meaning with an earlier version has the block"
    );
}

#[test]
fn an_empty_topic_says_so_and_still_offers_the_closed_creation_form() {
    let html = render_harness(concepts(vec![], vec![], vec![]));
    let empty = render_list(concepts(vec![], vec![], vec![]));
    assert!(
        empty.contains("<p id=\"concepts-none\" class=\"mt-5\">No concepts in this topic yet.</p>"),
        "{empty}"
    );
    assert!(!empty.contains("concept-list"), "{empty}");
    assert_in_order(
        &html,
        &[
            "<details",
            "<summary>Create concept</summary>",
            "<form aria-label=\"Create concept\"",
        ],
    );
    assert!(!html.contains("<details open"), "{html}");
    // Nothing to choose from, so no source choice is offered.
    assert!(!html.contains("<legend>Sources</legend>"), "{html}");
}

#[test]
fn every_form_is_a_closed_details_with_its_fields_the_warning_and_the_save_action() {
    let html = render_harness(account_topic());
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("<article"), "{html}");
    // Create: Term, Meaning and Sources, no correction reason.
    let create = between(&html, "<summary>Create concept</summary>", "</details>");
    assert_in_order(
        create,
        &[
            "<form aria-label=\"Create concept\"",
            ">Term<",
            ">Meaning<",
            "<legend>Sources</legend>",
            "Material candidates",
            "Interview notes · Source version 1",
            "Call log · Source version 2",
            "Statement candidates",
            "Statement 3 · Source version 1",
            "Statement 4 · Source version 2",
            "<p id=\"concept-create-public\"",
            "This term, meaning and correction reason will be visible to all current topic members.",
            "<button type=\"submit\"",
            "Create concept",
        ],
    );
    assert!(!create.contains("Correction reason"), "{create}");
    // Add meaning: Meaning and Sources only.
    let add = between(&html, "<summary>Add meaning</summary>", "</details>");
    assert!(add.contains("<form aria-label=\"Add meaning\""), "{add}");
    assert!(
        !add.contains(">Term<") && !add.contains("Correction reason"),
        "{add}"
    );
    // Correct meaning: Meaning, Correction reason and Sources.
    let correct = between(&html, "<summary>Correct meaning</summary>", "</details>");
    assert_in_order(
        correct,
        &[
            "<form aria-label=\"Correct meaning\"",
            ">Meaning<",
            ">Correction reason<",
            "<legend>Sources</legend>",
            "<p id=\"meaning-1-correct-public\"",
            "<button type=\"submit\"",
        ],
    );
    assert!(!correct.contains(">Term<"), "{correct}");
    // The warning is the last thing before the save action, in each form.
    for (form, public) in [
        (create, "concept-create-public"),
        (add, "concept-1-add-public"),
        (correct, "meaning-1-correct-public"),
    ] {
        let tail = between(form, &format!("<p id=\"{public}\""), "<button");
        assert_eq!(
            tail.matches('<').count(),
            2,
            "only the warning paragraph precedes the button: {tail}"
        );
        assert!(tail.ends_with("</p>"), "{tail}");
        assert!(
            form.contains(&format!("aria-describedby=\"{public}\"")),
            "{form}"
        );
    }
    // Each text input is label-connected and shows no error before a submit.
    assert!(!html.contains("aria-invalid"), "{html}");
}

#[test]
fn the_correction_form_starts_with_the_selectable_sources_of_the_version_it_corrects() {
    let html = render_harness(account_topic());
    let correct = between(&html, "<summary>Correct meaning</summary>", "</details>");
    // The material cited at its current version and the statement cited at
    // its candidate version start checked; the other candidates do not.
    assert_eq!(correct.matches("checked").count(), 2, "{correct}");
    let add = between(&html, "<summary>Add meaning</summary>", "</details>");
    assert!(!add.contains("checked"), "{add}");
    let create = between(&html, "<summary>Create concept</summary>", "</details>");
    assert!(!create.contains("checked"), "{create}");
}

#[test]
fn a_source_that_moved_on_or_is_no_longer_a_candidate_is_not_preselected() {
    let current = version_of(
        2,
        "text",
        "owner",
        None,
        vec![
            material_source(1, "Moved", 1, 2),
            material_source(2, "Gone", 1, 1),
            material_source(3, "Kept", 1, 1),
            statement_source(5, 1, 1),
            statement_source(6, 1, 2),
            statement_source(7, 1, 1),
        ],
    );
    let candidates = Candidates {
        snapshot: 9,
        // `Moved` is a candidate only at its new version, `Gone` is none.
        materials: vec![material(1, "Moved", 2), material(3, "Kept", 1)],
        // Statement 6 is a candidate at version 2 now, 7 is none.
        statements: vec![statement(5, 1), statement(6, 2)],
    };
    assert_eq!(
        preselected(&current, &candidates),
        BTreeSet::from([
            Pick::Material {
                handle: 3,
                version: 1
            },
            Pick::Statement {
                number: 5,
                version: 1
            }
        ])
    );
    // A version without sources starts with none.
    assert!(preselected(&version_of(1, "t", "o", None, vec![]), &candidates).is_empty());
}

#[test]
fn a_pinned_selection_is_never_re_based_on_a_later_read() {
    let candidates = Candidates {
        snapshot: 9,
        materials: vec![material(1, "A", 1)],
        statements: vec![statement(3, 1)],
    };
    let chosen = BTreeSet::from([
        Pick::Material {
            handle: 1,
            version: 1,
        },
        Pick::Statement {
            number: 3,
            version: 1,
        },
    ]);
    let pinned = SourcePick {
        snapshot: 8,
        chosen: chosen.clone(),
    };
    // A later read (snapshot 9, other numbering, statement 3 moved on) changes
    // neither what is sent nor the snapshot it is sent under: the server then
    // refuses it as a conflict instead of saving fewer sources.
    let moved = Candidates {
        snapshot: 11,
        materials: vec![],
        statements: vec![statement(3, 2)],
    };
    for read in [&candidates, &moved] {
        assert_eq!(selected_of(Some(&pinned), &BTreeSet::new()), chosen);
        assert_eq!(snapshot_of(Some(&pinned), read), 8);
    }
    assert_eq!(
        sources_of(&selected_of(Some(&pinned), &BTreeSet::new())).len(),
        2
    );
    // Before the member chooses, the form's starting selection and the read's
    // snapshot stand.
    let initial = BTreeSet::from([Pick::Statement {
        number: 3,
        version: 1,
    }]);
    assert_eq!(selected_of(None, &initial), initial);
    assert_eq!(snapshot_of(None, &moved), 11);
    // Toggling keeps the snapshot it is given (the pinned one).
    let on = toggled(
        &initial,
        Pick::Material {
            handle: 1,
            version: 1,
        },
        true,
        8,
    );
    assert_eq!(on.snapshot, 8);
    assert_eq!(on.chosen, chosen);
    let off = toggled(
        &chosen,
        Pick::Statement {
            number: 3,
            version: 1,
        },
        false,
        8,
    );
    assert_eq!(
        off.chosen,
        BTreeSet::from([Pick::Material {
            handle: 1,
            version: 1
        }])
    );
}

#[test]
fn the_sources_of_one_selection_are_always_the_same_list_materials_first() {
    let first = BTreeSet::from([
        Pick::Statement {
            number: 2,
            version: 1,
        },
        Pick::Material {
            handle: 5,
            version: 3,
        },
        Pick::Statement {
            number: 1,
            version: 4,
        },
        Pick::Material {
            handle: 2,
            version: 1,
        },
    ]);
    let wire = sources_of(&first);
    assert_eq!(
        wire.iter()
            .map(|source| (source.kind, source.handle, source.version))
            .collect::<Vec<_>>(),
        [
            (ConceptSourceKindWire::Material, 2, 1),
            (ConceptSourceKindWire::Material, 5, 3),
            (ConceptSourceKindWire::Statement, 1, 4),
            (ConceptSourceKindWire::Statement, 2, 1),
        ]
    );
}

#[test]
fn sources_render_by_title_and_number_never_by_a_material_candidate_number() {
    assert_eq!(
        source_text(&material_source(41, "Interview notes", 1, 1)),
        "Material: Interview notes · Version 1"
    );
    assert_eq!(
        source_text(&material_source(41, "Interview notes", 1, 3)),
        "Material: Interview notes · Version 1 (now version 3)"
    );
    assert_eq!(
        source_text(&statement_source(7, 2, 2)),
        "Statement 7 · Version 2"
    );
    assert!(!source_text(&material_source(41, "T", 1, 1)).contains("41"));
    assert_eq!(
        material_label(&material(41, "Call log", 2)),
        "Call log · Source version 2"
    );
    assert_eq!(
        statement_label(&statement(7, 2)),
        "Statement 7 · Source version 2"
    );
}

#[test]
fn nothing_the_screen_renders_names_an_identifier() {
    assert!(has_uuid("x 00000000-0000-0000-0000-000000000007 y"));
    assert!(!has_uuid("Concept 1: Account 2026-11-09"));
    let html = render_list(account_topic());
    let forms = render_harness(account_topic());
    assert!(!has_uuid(&html), "{html}");
    assert!(!has_uuid(&forms), "{forms}");
}

// ── Validation ─────────────────────────────────────────────────────────────

#[test]
fn a_creation_is_checked_in_the_servers_limits_and_wording() {
    let ok = fields_of(&[(TERM, "Account"), (MEANING, "A billing party")]);
    assert_eq!(
        validate_create(&ok, &[]),
        Ok(("Account".to_owned(), "A billing party".to_owned()))
    );
    // Trimmed before storing; a meaning keeps its inner line breaks.
    let padded = fields_of(&[(TERM, "  Account  "), (MEANING, "\n one\n\n two \n")]);
    assert_eq!(
        validate_create(&padded, &[]),
        Ok(("Account".to_owned(), "one\n\n two".to_owned()))
    );
    // Whitespace only is empty.
    let blank = fields_of(&[(TERM, "   "), (MEANING, " \n ")]);
    let errors = validate_create(&blank, &[]).expect_err("blank");
    assert_eq!(message_of(&errors, TERM), "Enter the term.");
    assert_eq!(message_of(&errors, MEANING), "Enter the meaning.");
    // Nothing typed at all is empty too.
    let errors = validate_create(&Fields::new(), &[]).expect_err("missing");
    assert_eq!(message_of(&errors, TERM), "Enter the term.");
}

#[test]
fn control_characters_are_refused_in_the_raw_text_before_it_is_trimmed() {
    for term in [
        "\tAccount",
        "Account\t",
        "Acc\u{0}ount",
        "Account\n",
        "\nAccount",
        "Acc\nount",
    ] {
        let errors =
            validate_create(&fields_of(&[(TERM, term), (MEANING, "m")]), &[]).expect_err(term);
        assert_eq!(
            message_of(&errors, TERM),
            "Remove control characters and line breaks from the term.",
            "{term:?}"
        );
    }
    // A control character is refused even when trimming would have removed
    // it, and even when it is all the text holds.
    for meaning in ["\u{7}m", "m\u{7}", "m\r\n", "\u{0}", "m\u{1b}[0m"] {
        let errors = validate_create(&fields_of(&[(TERM, "t"), (MEANING, meaning)]), &[])
            .expect_err(meaning);
        assert_eq!(
            message_of(&errors, MEANING),
            "Remove control characters from the meaning.",
            "{meaning:?}"
        );
    }
    // Line breaks (and only they) are allowed in a meaning, also around it.
    assert_eq!(
        validate_create(&fields_of(&[(TERM, "t"), (MEANING, "\none\ntwo\n")]), &[]),
        Ok(("t".to_owned(), "one\ntwo".to_owned()))
    );
    let errors = validate_correct(&fields_of(&[(MEANING, "m"), (REASON, "\u{8}why")]), &[])
        .expect_err("reason");
    assert_eq!(
        message_of(&errors, REASON),
        "Remove control characters from the reason."
    );
    assert!(!errors.contains_key(MEANING), "{errors:?}");
}

#[test]
fn the_length_limits_count_characters_of_the_trimmed_text() {
    let term = |count: usize| fields_of(&[(TERM, &"é".repeat(count)), (MEANING, "m")]);
    assert!(validate_create(&term(120), &[]).is_ok());
    assert_eq!(
        message_of(&validate_create(&term(121), &[]).expect_err("121"), TERM),
        "Keep the term to 120 characters or fewer."
    );
    // The limit counts the trimmed text: padding does not use it up.
    assert!(validate_create(
        &fields_of(&[(TERM, &format!("  {}  ", "é".repeat(120))), (MEANING, "m")]),
        &[]
    )
    .is_ok());
    let meaning = |count: usize| fields_of(&[(TERM, "t"), (MEANING, &"漢".repeat(count))]);
    assert!(validate_create(&meaning(4000), &[]).is_ok());
    assert_eq!(
        message_of(
            &validate_create(&meaning(4001), &[]).expect_err("4001"),
            MEANING
        ),
        "Keep the meaning to 4000 characters or fewer."
    );
    let reason = |count: usize| fields_of(&[(MEANING, "m"), (REASON, &"r".repeat(count))]);
    assert!(validate_correct(&reason(1000), &[]).is_ok());
    assert_eq!(
        message_of(
            &validate_correct(&reason(1001), &[]).expect_err("1001"),
            REASON
        ),
        "Keep the reason to 1000 characters or fewer."
    );
    // A correction needs both a meaning and a reason.
    let errors = validate_correct(&Fields::new(), &[]).expect_err("empty");
    assert_eq!(message_of(&errors, MEANING), "Enter the meaning.");
    assert_eq!(
        message_of(&errors, REASON),
        "Enter why the meaning is corrected."
    );
    // An added meaning needs only the meaning.
    assert_eq!(
        validate_add(&fields_of(&[(MEANING, " m ")]), &[]),
        Ok("m".to_owned())
    );
    assert!(validate_add(&Fields::new(), &[]).is_err());
}

#[test]
fn at_most_ten_distinct_sources_may_be_chosen() {
    assert_eq!(validate_sources(&[]), Ok(()));
    assert_eq!(validate_sources(&many(10)), Ok(()));
    assert_eq!(
        validate_sources(&many(11)),
        Err("Choose at most 10 sources.")
    );
    // The same source twice, whatever its version, is refused; the same
    // handle of the other kind is another source.
    let twice = [
        choice(ConceptSourceKindWire::Statement, 2),
        ConceptSourceChoiceWire {
            version: 2,
            ..choice(ConceptSourceKindWire::Statement, 2)
        },
    ];
    assert_eq!(
        validate_sources(&twice),
        Err("Choose each source only once.")
    );
    let kinds = [
        choice(ConceptSourceKindWire::Statement, 2),
        choice(ConceptSourceKindWire::Material, 2),
    ];
    assert_eq!(validate_sources(&kinds), Ok(()));
    // The count is judged before the duplicates, as the server does.
    let mut many_twice = many(11);
    many_twice[10] = many_twice[0];
    assert_eq!(
        validate_sources(&many_twice),
        Err("Choose at most 10 sources.")
    );
    let errors = validate_add(&fields_of(&[(MEANING, "m")]), &many(11)).expect_err("sources");
    assert_eq!(message_of(&errors, SOURCES), "Choose at most 10 sources.");
    assert!(!errors.contains_key(MEANING), "{errors:?}");
    // Every problem is shown together.
    let errors = validate_create(&Fields::new(), &many(11)).expect_err("all");
    assert_eq!(errors.len(), 3, "{errors:?}");
}

// ── The requests ───────────────────────────────────────────────────────────

/// Failed refreshes show no material source title and no candidate; every
/// other fact stays.
#[test]
fn a_failed_refresh_shows_no_material_source_or_candidate() {
    let data = account_topic();
    let shown = without_sources(&data);
    assert!(shown.material_candidates.is_empty() && shown.statement_candidates.is_empty());
    let html = render_list(shown.clone());
    let forms = render_harness(shown);
    for surface in [&html, &forms] {
        assert!(!surface.contains("Interview notes"), "{surface}");
        assert!(!surface.contains("Material:"), "{surface}");
        assert!(!surface.contains("<legend>Sources</legend>"), "{surface}");
        // Terms, meanings, reasons stay.
        assert!(surface.contains("A billing party, corrected"), "{surface}");
        assert!(
            surface.contains("The first wording missed invoices"),
            "{surface}"
        );
    }
    assert!(html.contains("Statement 3 · Version 1"), "{html}");
    assert!(render_list(data).contains("Material: Interview notes"));
}

#[test]
fn a_material_source_without_a_title_says_so_instead_of_an_empty_name() {
    let mut untitled = material_source(1, "x", 1, 1);
    untitled.title = None;
    assert_eq!(source_text(&untitled), "Material unavailable · Version 1");
}

#[test]
fn a_conflict_reload_forgets_the_pinned_selection_with_the_draft_and_unknown_keeps_it() {
    let data = account_topic();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let add = dom.in_runtime(|| *probe.add.peek()).expect("mounted");
    let pick = dom.in_runtime(|| *probe.add_pick.peek()).expect("mounted");
    let candidates = Candidates::of(&data);
    dom.in_runtime(|| {
        pin_draft(add.retry, pick, 0, &candidates, &BTreeSet::new());
        let mut retry = add.retry;
        retry
            .write()
            .submit(0, |_| add_request(topic(), 1, "t".into(), 4, vec![]));
        add.settle::<ConceptResultWire>(Err(offline()), CONFLICT_TEXT);
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert!(
            pick.peek().is_some(),
            "an unknown outcome keeps the pinned selection"
        );
        assert!(add.retry.read().unknown);
        add.settle::<ConceptResultWire>(Err(conflict()), CONFLICT_TEXT);
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(add.retry.read().request, None);
        assert!(
            pick.peek().is_none(),
            "a cleared conflict forgets the pinned selection"
        );
    });
}

#[test]
fn the_requests_carry_exactly_what_was_read_and_chosen() {
    let sources = sources_of(&BTreeSet::from([Pick::Material {
        handle: 1,
        version: 1,
    }]));
    let create = create_request(
        topic(),
        "Account".into(),
        "A billing party".into(),
        4,
        sources.clone(),
    );
    assert_eq!(create.command_id, Uuid::nil());
    assert_eq!(create.topic_id, topic());
    assert_eq!(
        (
            create.term.as_str(),
            create.text.as_str(),
            create.candidate_snapshot
        ),
        ("Account", "A billing party", 4)
    );
    assert_eq!(create.sources, sources);
    let add = add_request(topic(), 2, "text".into(), 5, vec![]);
    assert_eq!(
        (add.concept, add.candidate_snapshot, add.sources.len()),
        (2, 5, 0),
        "the read's snapshot is sent even without sources"
    );
    let correct = correct_request(
        topic(),
        Target {
            concept: 2,
            meaning: 3,
            version: 4,
        },
        "text".into(),
        "why".into(),
        6,
        sources,
    );
    assert_eq!(
        (
            correct.concept,
            correct.meaning,
            correct.version,
            correct.reason.as_str(),
            correct.candidate_snapshot
        ),
        (2, 3, 4, "why", 6)
    );
    // The wire contract's exact key set: no UUID of a material, only numbers.
    let json = serde_json::to_string(&correct).expect("serializes");
    for key in [
        "command_id",
        "topic_id",
        "concept",
        "meaning",
        "version",
        "text",
        "reason",
        "candidate_snapshot",
        "sources",
    ] {
        assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
    }
    assert!(
        json.contains("\"kind\":\"material\",\"handle\":1,\"version\":1"),
        "{json}"
    );
}

#[test]
fn an_unchanged_request_keeps_its_command_and_any_change_of_it_makes_a_new_one() {
    let mut retry = Retry::<CreateConceptWire>::new();
    let build = |snapshot: u64, term: &str, sources: Vec<ConceptSourceChoiceWire>| {
        create_request(topic(), term.into(), "m".into(), snapshot, sources)
    };
    let first = retry
        .submit(0, |_| build(4, "Account", vec![]))
        .expect("sent");
    retry.failed(&Failure::Conflict);
    let again = retry
        .submit(0, |_| build(4, "Account", vec![]))
        .expect("sent");
    assert_eq!(again, first, "the same input is the same command");
    retry.failed(&Failure::Conflict);
    for changed in [
        build(5, "Account", vec![]),
        build(4, "Accounts", vec![]),
        build(4, "Account", many(1)),
    ] {
        let mut retry = retry.clone();
        let next = retry.submit(0, |_| changed.clone()).expect("sent");
        assert_ne!(next.command_id, first.command_id, "{changed:?}");
        assert_eq!(
            CreateConceptWire {
                command_id: Uuid::nil(),
                ..next.clone()
            },
            changed
        );
    }
}

// ── The retained requests ──────────────────────────────────────────────────

#[test]
fn an_unknown_creation_shows_only_its_recovery_and_live_reads_and_a_reload_keep_the_exact_request()
{
    let data = account_topic();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let create = dom.in_runtime(|| *probe.create.peek()).expect("mounted");
    let sources = sources_of(&BTreeSet::from([Pick::Statement {
        number: 3,
        version: 1,
    }]));
    let sent = dom.in_runtime(|| {
        let mut retry = create.retry;
        let sent = retry.write().submit(0, |_| {
            create_request(
                topic(),
                "Ledger".into(),
                "A book".into(),
                Candidates::of(&data).snapshot,
                sources,
            )
        });
        create.sending();
        assert_eq!(
            create.settle::<ConceptResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        sent
    });
    assert!(sent.is_some());
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let section = between(
        &html,
        "<section id=\"concept-create-section\"",
        "</section>",
    );
    assert_in_order(
        section,
        &[
            "<p id=\"concept-create-error\" role=\"alert\" class=\"mt-4\">Outcome unknown. Retry creating the concept to confirm it before creating another.</p>",
            "<p id=\"concept-create-recovery-reason\">Retry creating the concept to confirm sends your earlier request unchanged; it cannot record a second concept.</p>",
            "<button id=\"concept-create-recovery\" type=\"button\"",
            "aria-describedby=\"concept-create-recovery-reason\"",
            "Retry creating the concept to confirm</button>",
        ],
    );
    for absent in ["<form", "<details", "Create concept</summary>"] {
        assert!(!section.contains(absent), "{absent}: {section}");
    }
    // The lost request was committed: a live read shows more, other numbers
    // and another snapshot, and a reload follows. The request does not move.
    let mut next = account_topic();
    next.topic_version = 7;
    next.candidate_snapshot = 9;
    next.material_candidates = vec![];
    dom.in_runtime(|| {
        let mut live = probe.live;
        live.set(Some(next));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let section = between(
        &html,
        "<section id=\"concept-create-section\"",
        "</section>",
    );
    assert!(
        section.contains("Retry creating the concept to confirm</button>"),
        "{section}"
    );
    assert!(!section.contains("<form"), "{section}");
    dom.in_runtime(|| {
        assert_eq!(
            create.retry.read().request,
            sent,
            "live reads and a reload keep the exact request: same command, sources and snapshot"
        );
        assert!(create.retry.read().unknown);
        assert_eq!(sent.as_ref().expect("sent").candidate_snapshot, 4);
        // While the outcome is unknown no other request can be built.
        let mut retry = create.retry;
        assert_eq!(
            retry.write().submit(0, |_| create_request(
                topic(),
                "Other".into(),
                "m".into(),
                9,
                vec![]
            )),
            None
        );
        assert_eq!(create.recover(), sent, "the exact retained request");
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Confirming the concept…</button>"), "{html}");
}

#[test]
fn lost_access_shows_only_the_creation_recovery_and_never_a_concept() {
    let mut dom = harness_dom(account_topic());
    let probe = probe(&mut dom);
    let create = dom.in_runtime(|| *probe.create.peek()).expect("mounted");
    dom.in_runtime(|| {
        let mut retry = create.retry;
        retry.write().submit(0, |_| {
            create_request(topic(), "t".into(), "m".into(), 4, vec![])
        });
        assert_eq!(
            create.settle::<ConceptResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        let mut denied = probe.denied;
        denied.set(true);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("concept-create-recovery"), "{html}");
    for absent in [
        "Account",
        "Interview notes",
        "<form",
        "concept-1",
        "Statement 3",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The retained request is still the one that was sent.
    dom.in_runtime(|| assert!(create.recover().is_some()));
}

#[test]
fn a_conflict_forgets_the_creation_only_at_an_explicit_reload() {
    let data = account_topic();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let create = dom.in_runtime(|| *probe.create.peek()).expect("mounted");
    let build = || {
        create_request(
            topic(),
            "t".into(),
            "m".into(),
            Candidates::of(&data).snapshot,
            vec![],
        )
    };
    let first = dom.in_runtime(|| {
        let mut retry = create.retry;
        let first = retry.write().submit(0, |_| build()).expect("sent");
        assert_eq!(
            create.settle::<ConceptResultWire>(Err(conflict()), CONFLICT_TEXT),
            None
        );
        let again = retry.write().submit(0, |_| build()).expect("sent");
        assert_eq!(again, first, "an unchanged resubmission keeps its identity");
        assert_eq!(
            create.settle::<ConceptResultWire>(Err(conflict()), CONFLICT_TEXT),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        !html.contains("concept-create-error"),
        "the reload clears the line: {html}"
    );
    dom.in_runtime(|| {
        assert_eq!(create.retry.read().request, None);
        let mut retry = create.retry;
        let second = retry.write().submit(0, |_| build()).expect("sent");
        assert_ne!(second.command_id, first.command_id);
        assert_eq!(
            create.settle::<ConceptResultWire>(Ok(result(1)), CONFLICT_TEXT),
            Some(result(1))
        );
        assert_eq!(create.retry.read().request, None);
    });
}

#[test]
fn the_outcome_lines_use_the_status_and_alert_roles() {
    let mut dom = harness_dom(account_topic());
    let probe = probe(&mut dom);
    let create = dom.in_runtime(|| *probe.create.peek()).expect("mounted");
    let add = dom.in_runtime(|| *probe.add.peek()).expect("mounted");
    dom.in_runtime(|| {
        create.report(true, CREATED.into());
        add.report(false, CONFLICT_TEXT.into());
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(
            "<p id=\"concept-create-result\" role=\"status\" tabindex=\"-1\">Concept recorded.</p>"
        ),
        "{html}"
    );
    assert!(
        html.contains("<p id=\"concept-1-add-error\" role=\"alert\">The concept or source changed. Reload and choose again.</p>"),
        "{html}"
    );
    // The two success lines of the other commands.
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    dom.in_runtime(|| {
        correct.report(true, CORRECTED.into());
        add.report(true, ADDED.into());
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("role=\"status\" tabindex=\"-1\">Meaning corrected.</p>"),
        "{html}"
    );
    assert!(
        html.contains("role=\"status\" tabindex=\"-1\">Meaning added.</p>"),
        "{html}"
    );
}

#[test]
fn a_source_problem_is_shown_as_an_alert_beside_the_sources() {
    let mut dom = harness_dom(account_topic());
    let probe = probe(&mut dom);
    let add = dom.in_runtime(|| *probe.add.peek()).expect("mounted");
    dom.in_runtime(|| {
        let mut errors = add.errors;
        errors.set(fields_of(&[(SOURCES, "Choose at most 10 sources.")]));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(
            "<p id=\"concept-1-add-sources-error\" role=\"alert\">Choose at most 10 sources.</p>"
        ),
        "{html}"
    );
    let add_form = between(&html, "<summary>Add meaning</summary>", "</details>");
    assert_in_order(
        add_form,
        &[
            "<legend>Sources</legend>",
            "concept-1-add-sources-error",
            "concept-1-add-public",
        ],
    );
}

#[test]
fn an_unknown_addition_hides_its_form_and_keeps_its_snapshot_and_sources_through_live_reads() {
    let data = account_topic();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let add = dom.in_runtime(|| *probe.add.peek()).expect("mounted");
    let pick = dom.in_runtime(|| *probe.add_pick.peek()).expect("mounted");
    let candidates = Candidates::of(&data);
    let sent = dom.in_runtime(|| {
        // The member checks the material, which pins the draft.
        let selected = BTreeSet::new();
        pin_draft(add.retry, pick, 0, &candidates, &selected);
        let mut pick = pick;
        pick.set(Some(toggled(
            &selected,
            Pick::Material {
                handle: 1,
                version: 1,
            },
            true,
            candidates.snapshot,
        )));
        let current = pick.peek().clone();
        let picked = selected_of(current.as_ref(), &BTreeSet::new());
        let mut retry = add.retry;
        let sent = retry.write().submit(0, |_| {
            add_request(
                topic(),
                1,
                "Another meaning".into(),
                candidates.snapshot,
                sources_of(&picked),
            )
        });
        add.sending();
        assert_eq!(
            add.settle::<ConceptResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        sent.expect("sent")
    });
    assert_eq!(sent.candidate_snapshot, 4);
    assert_eq!(
        sent.sources,
        [ConceptSourceChoiceWire {
            kind: ConceptSourceKindWire::Material,
            handle: 1,
            version: 1
        }]
    );
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let concept = &html[html.find("<li id=\"concept-1\"").expect("the concept")..];
    assert!(concept.contains("concept-1-add-recovery"), "{concept}");
    assert!(
        concept.contains(
            "Outcome unknown. Retry adding the meaning to confirm it before adding another."
        ),
        "{concept}"
    );
    assert!(
        !concept.contains("<form aria-label=\"Add meaning\""),
        "{concept}"
    );
    // A live read renumbers the materials under another snapshot.
    let mut next = account_topic();
    next.candidate_snapshot = 11;
    next.material_candidates = vec![material(1, "Call log", 2)];
    dom.in_runtime(|| {
        let mut live = probe.live;
        live.set(Some(next));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(add.retry.read().request, Some(sent.clone()));
        assert!(add.retry.read().unknown);
        assert_eq!(
            add.recover(),
            Some(sent.clone()),
            "the exact request, nothing refetched"
        );
    });
}

fn correct_data() -> ConceptsWire {
    account_topic()
}

#[test]
fn a_correction_keeps_the_version_and_sources_it_was_drafted_against() {
    let data = correct_data();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let pick = dom
        .in_runtime(|| *probe.correct_pick.peek())
        .expect("mounted");
    let candidates = Candidates::of(&data);
    let initial = preselected(&data.concepts[0].meanings[0].current, &candidates);
    assert_eq!(initial.len(), 2);
    let sent = dom.in_runtime(|| {
        // The first edit pins the version the draft is for and its sources.
        pin_draft(correct.retry, pick, 2, &candidates, &initial);
        assert_eq!(correct.retry.read().draft, Some(2));
        assert_eq!(
            pick.peek().clone().map(|pick| (pick.snapshot, pick.chosen)),
            Some((4, initial.clone()))
        );
        let current = pick.peek().clone();
        let picked = selected_of(current.as_ref(), &initial);
        let mut retry = correct.retry;
        // A live read moved the meaning to version 3 before the member sent.
        let sent = retry.write().submit(3, |version| {
            correct_request(
                topic(),
                Target {
                    concept: 1,
                    meaning: 1,
                    version,
                },
                "Newer".into(),
                "Why".into(),
                candidates.snapshot,
                sources_of(&picked),
            )
        });
        correct.sending();
        assert_eq!(
            correct.settle::<ConceptResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        sent.expect("sent")
    });
    assert_eq!(
        sent.version, 2,
        "the version the draft was started against, not the newer read"
    );
    assert_eq!(sent.candidate_snapshot, 4);
    assert_eq!(sent.sources.len(), 2);
    // The read now has another snapshot and no material candidate: the
    // pinned selection and the request do not follow it.
    let mut next = account_topic();
    next.candidate_snapshot = 12;
    next.material_candidates = vec![];
    next.concepts[0].meanings[0].current.version = 3;
    dom.in_runtime(|| {
        let mut live = probe.live;
        live.set(Some(next.clone()));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let meaning = &html[html.find("<li id=\"meaning-1\"").expect("the meaning")..];
    assert!(meaning.contains("meaning-1-correct-recovery"), "{meaning}");
    assert!(
        meaning.contains(
            "Outcome unknown. Retry correcting the meaning to confirm it before correcting again."
        ),
        "{meaning}"
    );
    assert!(
        !meaning.contains("<form aria-label=\"Correct meaning\""),
        "{meaning}"
    );
    dom.in_runtime(|| {
        assert_eq!(correct.retry.read().request, Some(sent.clone()));
        assert_eq!(correct.recover(), Some(sent.clone()));
        // A later read (snapshot 12, no material candidate) re-bases nothing:
        // the pinned selection and snapshot stay what the request was built from.
        let now = Candidates::of(&next);
        let current = pick.peek().clone();
        assert_eq!(selected_of(current.as_ref(), &BTreeSet::new()), initial);
        assert_eq!(snapshot_of(current.as_ref(), &now), 4);
        assert_eq!(now.snapshot, 12);
    });
}

#[test]
fn a_confirmed_correction_starts_the_next_form_again_from_the_current_sources() {
    let data = correct_data();
    let mut dom = harness_dom(data.clone());
    let probe = probe(&mut dom);
    let correct = dom.in_runtime(|| *probe.correct.peek()).expect("mounted");
    let pick = dom
        .in_runtime(|| *probe.correct_pick.peek())
        .expect("mounted");
    let candidates = Candidates::of(&data);
    dom.in_runtime(|| {
        let initial = BTreeSet::new();
        pin_draft(correct.retry, pick, 2, &candidates, &initial);
        let mut retry = correct.retry;
        retry.write().submit(2, |version| {
            correct_request(
                topic(),
                Target {
                    concept: 1,
                    meaning: 1,
                    version,
                },
                "t".into(),
                "r".into(),
                candidates.snapshot,
                vec![],
            )
        });
        assert_eq!(
            correct.settle::<ConceptResultWire>(Ok(result(3)), CONFLICT_TEXT),
            Some(result(3))
        );
        // As the send path does after a confirmed result.
        let mut pick = pick;
        pick.set(None);
        assert_eq!(
            correct.retry.read().draft,
            None,
            "the pinned version is forgotten"
        );
        assert_eq!(*pick.peek(), None);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let form = between(&html, "<summary>Correct meaning</summary>", "</details>");
    assert_eq!(form.matches("checked").count(), 2, "{form}");
}

// ── Correction impact ──────────────────────────────────────────────────────

fn draft_part(part: Option<&str>) -> ideapot_wire::ArtifactImpactWire {
    ideapot_wire::ArtifactImpactWire {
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

fn linked_claim(claim: u64, review: ideapot_wire::ImpactClaimReviewWire) -> CorrectionClaimWire {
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
        ..linked_claim(1, ideapot_wire::ImpactClaimReviewWire::ReviewNeeded)
    }
}

/// What correcting v1 to v2 reached: three claims, a decision wording, an
/// official record, a client statement and a dependent meaning; it reached
/// the decision, opened reconsideration 1 and has its row on S-09.
fn reached_impact() -> CorrectionImpactWire {
    CorrectionImpactWire {
        decision: CorrectionDecisionWire::Reached,
        claims: vec![
            conditional_claim(),
            linked_claim(2, ideapot_wire::ImpactClaimReviewWire::ReviewedSince),
            linked_claim(3, ideapot_wire::ImpactClaimReviewWire::NotApplicable),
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
        reconsideration: Some(ideapot_wire::ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true,
        }),
        change_anchor: Some("impact-change-v5".into()),
    }
}

/// What correcting v2 to v3 reached: no recorded link, one dependent
/// meaning; it joined reconsideration 1 and its drafts could not be
/// assessed.
fn unlinked_impact() -> CorrectionImpactWire {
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
        reconsideration: Some(ideapot_wire::ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: false,
        }),
        change_anchor: None,
    }
}

/// Meaning 1 of concept 1 at v3 (impact without links) with v2 (impact that
/// reached the decision) and v1 (no impact) before it.
fn corrected_meaning(current: CorrectionImpactWire, earlier: CorrectionImpactWire) -> MeaningWire {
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

fn impact_topic(meaning: MeaningWire) -> ConceptsWire {
    concepts(
        vec![concept_of(1, "Account", "owner", vec![meaning])],
        vec![],
        vec![],
    )
}

#[test]
fn every_corrected_version_shows_what_its_recorded_links_reached() {
    let html = render_list(impact_topic(corrected_meaning(
        unlinked_impact(),
        reached_impact(),
    )));
    let routes = "/topics/00000000-0000-0000-0000-000000000007";
    // The current version: no link reached anything; the dependent meaning is
    // still listed, and no decision line claims more than the sentence.
    let current = between(&html, "<section id=\"meaning-1-v3-impact\"", "</section>");
    assert_in_order(
        current,
        &[
            "data-correction-decision=\"not_reached\" aria-labelledby=\"meaning-1-v3-impact-heading\"",
            "<p id=\"meaning-1-v3-impact-heading\" class=\"font-semibold\">Correction impact</p>",
            "<p id=\"meaning-1-v3-impact-none\">No recorded links reach claims or decisions; other dependence is not known.</p>",
            "<ul id=\"meaning-1-v3-impact-dependents\" class=\"list-disc pl-5\"><li>Dependent meaning 2.3</li></ul>",
            "<p id=\"meaning-1-v3-impact-reconsideration\">Joined open reconsideration 1</p>",
            "<p id=\"meaning-1-v3-impact-generated-drafts-unavailable\" role=\"status\">Generated artifact drafts could not be assessed.</p>",
        ],
    );
    for absent in [
        "Recorded links at the earlier meaning",
        "Decision impact",
        "Open recorded change (S-09)",
        "-generated-drafts\"",
    ] {
        assert!(!current.contains(absent), "{absent}: {current}");
    }
    // The previous version, in the earlier versions list after its facts.
    assert_in_order(
        &html,
        &[
            "<li id=\"meaning-1-v2\"",
            "<dl id=\"meaning-1-v2-record\"",
            "<section id=\"meaning-1-v2-impact\" data-correction-decision=\"reached\"",
        ],
    );
    let earlier = between(&html, "<section id=\"meaning-1-v2-impact\"", "</section>");
    assert_in_order(
        earlier,
        &[
            "Correction impact</p>",
            "<p id=\"meaning-1-v2-impact-links-label\">Recorded links at the earlier meaning</p>",
            "<li id=\"meaning-1-v2-impact-claim-1\" data-claim-review=\"review_needed\"><p>Linked claim 1 v1</p><p class=\"whitespace-pre-wrap\">Claim 1 excerpt</p><p>Claim state: Conditional assumption</p><p class=\"whitespace-pre-wrap\">Condition: If invoices are monthly</p><p>Review needed</p></li>",
            "<li id=\"meaning-1-v2-impact-claim-2\" data-claim-review=\"reviewed_since\"><p>Linked claim 2 v1</p><p class=\"whitespace-pre-wrap\">Claim 2 excerpt</p><p>Reviewed since</p></li>",
            "<li id=\"meaning-1-v2-impact-claim-3\" data-claim-review=\"not_applicable\"><p>Linked claim 3 v1</p><p class=\"whitespace-pre-wrap\">Claim 3 excerpt</p>",
            "<li>Decision wording v2</li>",
            "<li>Official record v1</li>",
            "<li>Client statement 3 v1</li>",
            "<ul id=\"meaning-1-v2-impact-dependents\" class=\"list-disc pl-5\"><li>Dependent meaning 2.3</li></ul>",
            "<p id=\"meaning-1-v2-impact-decision\">Decision impact: reached</p>",
            "<p id=\"meaning-1-v2-impact-reconsideration\">Opened reconsideration 1</p>",
            &format!("<a id=\"meaning-1-v2-impact-change\" class=\"block underline\" href=\"{routes}/impact#impact-change-v5\">Open recorded change (S-09)</a>"),
            "Generated artifact drafts</p>",
            "<ul id=\"meaning-1-v2-impact-generated-drafts\">",
            "<li id=\"meaning-1-v2-impact-generated-draft-2-premises-and-evidence\" data-impact-part=\"determined\">",
            "Affected part: Premises and evidence",
            &format!("href=\"{routes}/artifacts#artifact-draft-2\""),
            "<li id=\"meaning-1-v2-impact-generated-draft-2-undetermined\" data-impact-part=\"undetermined\">",
            "Affected part: undetermined",
        ],
    );
    let third = between(earlier, "<li id=\"meaning-1-v2-impact-claim-3\"", "</li>");
    assert!(!third.contains("Review"), "{third}");
    assert!(!earlier.contains("No recorded links reach"), "{earlier}");
    assert!(!earlier.contains("could not be assessed"), "{earlier}");
    // The first version corrects nothing and has no impact block.
    let first = between(&html, "<li id=\"meaning-1-v1\"", "</li>");
    assert!(!first.contains("Correction impact"), "{first}");
    assert_eq!(html.matches("Correction impact</p>").count(), 2, "{html}");
    // Only the topic's routes carry an identifier.
    let without_routes = html.replace(&topic().to_string(), "");
    assert!(!has_uuid(&without_routes), "{without_routes}");
}

/// A failed refresh shows no generated draft part a correction reached (the
/// viewer may have lost the draft since); the correction says its drafts
/// could not be assessed instead, and every other impact fact stays.
#[test]
fn a_failed_refresh_shows_no_generated_draft_part_and_says_the_drafts_could_not_be_assessed() {
    // v3 listed two draft parts; v2 listed none and was assessed.
    let mut none = unlinked_impact();
    none.generated_drafts_unavailable = false;
    let read = impact_topic(corrected_meaning(reached_impact(), none));
    let fresh = render_list(read.clone());
    assert!(
        fresh.contains("Affected part: Premises and evidence"),
        "{fresh}"
    );
    let shown = without_sources(&read);
    let meaning = &shown.concepts[0].meanings[0];
    let reached = meaning.current.correction_impact.as_ref().expect("v3");
    assert!(reached.generated_drafts.is_empty());
    assert!(reached.generated_drafts_unavailable);
    // A correction that listed no draft part still lists none.
    let earlier = meaning.previous[0].correction_impact.as_ref().expect("v2");
    assert!(earlier.generated_drafts.is_empty());
    assert!(!earlier.generated_drafts_unavailable);
    let html = render_list(shown);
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
            "<li id=\"meaning-1-v3-impact-claim-1\" data-claim-review=\"review_needed\">",
            "Claim state: Conditional assumption",
            "<p id=\"meaning-1-v3-impact-decision\">Decision impact: reached</p>",
            "<p id=\"meaning-1-v3-impact-generated-drafts-unavailable\" role=\"status\">Generated artifact drafts could not be assessed.</p>",
        ],
    );
    let earlier = between(&html, "<section id=\"meaning-1-v2-impact\"", "</section>");
    assert!(!earlier.contains("could not be assessed"), "{earlier}");
}

#[test]
fn the_decision_line_follows_the_recorded_links() {
    assert_eq!(
        decision_text(CorrectionDecisionWire::Reached),
        "Decision impact: reached"
    );
    assert_eq!(
        decision_text(CorrectionDecisionWire::Undetermined),
        "Decision impact: undetermined"
    );
    assert_eq!(
        decision_text(CorrectionDecisionWire::NotReached),
        "Decision impact: not reached by recorded links; other dependence is not known."
    );
    // Links that do not reach the decision say so, with no reconsideration,
    // recorded change or draft lines.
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
    let html = render_list(impact_topic(corrected_meaning(not_reached, undetermined)));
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
        "Open recorded change (S-09)",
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
    assert!(
        !earlier.contains("Open recorded change (S-09)"),
        "{earlier}"
    );
}

#[test]
fn a_confirmed_correction_says_the_decision_context_changed_only_when_the_read_shows_it() {
    assert_eq!(OPEN_CONCEPT, "Open concept (S-06)");
    assert_eq!(
        concepts_href(topic()),
        crate::Route::Concepts {
            topic_id: topic().to_string()
        }
        .to_string()
    );
    let recorded = |version| Target {
        concept: 1,
        meaning: 1,
        version,
    };
    // The current version v3 reached the decision and has its S-09 row.
    let reached = corrected_meaning(reached_impact(), unlinked_impact());
    assert_eq!(
        corrected_text(&reached, 1, recorded(3)),
        "Meaning corrected. Linked decision context changed."
    );
    // Another version, meaning or concept, or a read that does not show the
    // recorded version yet, keeps the plain status.
    assert_eq!(corrected_text(&reached, 1, recorded(2)), CORRECTED);
    assert_eq!(corrected_text(&reached, 1, recorded(4)), CORRECTED);
    assert_eq!(corrected_text(&reached, 2, recorded(3)), CORRECTED);
    let other_meaning = Target {
        meaning: 2,
        ..recorded(3)
    };
    assert_eq!(corrected_text(&reached, 1, other_meaning), CORRECTED);
    // Reaching the decision without a recorded change on S-09, or a recorded
    // change that does not reach the decision, keeps the plain status.
    let mut no_row = reached_impact();
    no_row.change_anchor = None;
    assert_eq!(
        corrected_text(
            &corrected_meaning(no_row, unlinked_impact()),
            1,
            recorded(3)
        ),
        CORRECTED
    );
    for decision in [
        CorrectionDecisionWire::Undetermined,
        CorrectionDecisionWire::NotReached,
    ] {
        let mut impact = reached_impact();
        impact.decision = decision;
        assert_eq!(
            corrected_text(
                &corrected_meaning(impact, unlinked_impact()),
                1,
                recorded(3)
            ),
            CORRECTED,
            "{decision:?}"
        );
    }
    // A version shown among the earlier ones counts too (a later correction
    // was read before this status settled).
    assert_eq!(
        corrected_text(
            &corrected_meaning(unlinked_impact(), reached_impact()),
            1,
            recorded(2)
        ),
        "Meaning corrected. Linked decision context changed."
    );
    let mut without = corrected_meaning(reached_impact(), reached_impact());
    without.current.correction_impact = None;
    assert_eq!(corrected_text(&without, 1, recorded(3)), CORRECTED);
}
