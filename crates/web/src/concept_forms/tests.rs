use super::*;
use crate::form::tests::fixtures;
use crate::form::{FormModel, Submission};
use crate::i18n::Text;
use crate::relation_list::tests::{
    assert_in_order, between, concept_of, corrected_meaning, material_source, meaning_of,
    reached_impact, read_of, screen_read, statement_source, unlinked_impact, version_of,
};
use crate::test_support::has_uuid;
use crate::topic_frame::FrameLatch;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn en() -> Text {
    Text::english()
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

fn candidates_of(
    snapshot: u64,
    materials: Vec<ConceptMaterialCandidateWire>,
    statements: Vec<ConceptStatementCandidateWire>,
) -> Candidates {
    Candidates {
        snapshot,
        materials: materials.into(),
        statements: statements.into(),
    }
}

fn plain_ctx(candidates: Candidates, concept: u64) -> ConceptCtx {
    ConceptCtx {
        candidates,
        target: Target {
            concept,
            ..Target::default()
        },
        current: None,
    }
}

/// The correction context of `meaning` of `concept` as `read` has it.
fn correct_ctx(read: &ConceptsWire, concept: u64, meaning: &MeaningWire) -> ConceptCtx {
    ConceptCtx {
        candidates: Candidates::of(read),
        target: Target {
            concept,
            meaning: meaning.meaning,
            version: meaning.current.version,
        },
        current: Some(Rc::new(meaning.current.clone())),
    }
}

fn typed(term: &str, text: &str, reason: &str) -> ConceptDraft {
    ConceptDraft {
        term: term.into(),
        text: text.into(),
        reason: reason.into(),
        ..ConceptDraft::default()
    }
}

fn picking(statements: u64) -> ConceptDraft {
    let mut draft = ConceptDraft::default();
    draft.sources.chosen = (1..=statements)
        .map(|number| Pick::Statement { number, version: 1 })
        .collect();
    draft
}

fn found(issues: Issues<ConceptField>) -> Vec<(ConceptField, Msg)> {
    issues
        .into_vec()
        .into_iter()
        .map(|issue| (issue.field, issue.message))
        .collect()
}

fn message_of(issues: &Issues<ConceptField>, field: ConceptField) -> Option<String> {
    issues
        .message_of(field)
        .map(|message| en().get(message.clone()).into_owned())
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

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn conflict() -> ServerFnError {
    ServerFnError::new(crate::machine_text::CONFLICT)
}

fn receipt(concept: u64, meaning: u64, version: u64) -> ConceptResultWire {
    ConceptResultWire {
        concept,
        meaning,
        version,
        cursor: "c".into(),
    }
}

fn sent<F, R>(submission: Submission<F, R>) -> R {
    match submission {
        Submission::Send(request) => *request,
        _ => panic!("nothing sent"),
    }
}

/// The account read: concept 1 with meaning 1 (corrected to version 2,
/// citing material 1 and statement 3) and meaning 2; material candidates 1
/// and 2, statement candidate 3.
fn account_read() -> ConceptsWire {
    read_of(vec![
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
                    vec![version_of(1, "A billing party", "owner", None, vec![])],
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
            "Ledger",
            "observer",
            vec![meaning_of(
                3,
                version_of(1, "A ledger heading", "observer", None, vec![]),
                vec![],
            )],
        ),
    ])
}

fn settle(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

async fn settled(dom: &mut VirtualDom) -> String {
    // Drives the read's task; `wait_for_work` alone never returns once
    // nothing is left to do.
    for _ in 0..12 {
        tokio::select! {
            biased;
            () = dom.wait_for_work() => {}
            () = tokio::task::yield_now() => {}
        }
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(dom)
}

// ── The rules ──────────────────────────────────────────────────────────────

#[test]
fn a_creation_reports_term_meaning_and_sources_at_once() {
    // Every problem at once, in field order, none stopping the others.
    assert_eq!(
        found(CreateConceptSpec::validate(&picking(11))),
        [
            (ConceptField::Term, Msg::TermRequired),
            (ConceptField::Meaning, Msg::MeaningRequired),
            (ConceptField::Sources, Msg::TooManySources),
        ]
    );
    assert!(CreateConceptSpec::validate(&typed("Account", "A billing party", "")).is_empty());
    // An added meaning has no term; a correction also needs its reason.
    assert_eq!(
        found(AddMeaningSpec::validate(&picking(11))),
        [
            (ConceptField::Meaning, Msg::MeaningRequired),
            (ConceptField::Sources, Msg::TooManySources),
        ]
    );
    assert_eq!(
        found(CorrectMeaningSpec::validate(&ConceptDraft::default())),
        [
            (ConceptField::Meaning, Msg::MeaningRequired),
            (ConceptField::Reason, Msg::CorrectionReasonRequired),
        ]
    );
    // A submit finds them all, counts them, focuses the first and sends
    // nothing.
    let ctx = plain_ctx(Candidates::of(&account_read()), 0);
    let mut model = FormModel::<CreateConceptSpec>::default();
    model.pin(&ctx);
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(ConceptField::Term)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(2)));
    assert_eq!(model.retry.request, None);
    // An edit clears its own field's problem and the count follows.
    model.edit(ConceptEdit::Term("Account".into()));
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(
        found(model.issues.clone()),
        [(ConceptField::Meaning, Msg::MeaningRequired)]
    );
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
        let issues = CreateConceptSpec::validate(&typed(term, "m", ""));
        assert_eq!(
            message_of(&issues, ConceptField::Term).as_deref(),
            Some("Remove control characters and line breaks from the term."),
            "{term:?}"
        );
    }
    // A control character is refused even when trimming would have removed
    // it, and even when it is all the text holds.
    for meaning in ["\u{7}m", "m\u{7}", "m\r\n", "\u{0}", "m\u{1b}[0m"] {
        let issues = CreateConceptSpec::validate(&typed("t", meaning, ""));
        assert_eq!(
            message_of(&issues, ConceptField::Meaning).as_deref(),
            Some("Remove control characters from the meaning."),
            "{meaning:?}"
        );
    }
    // Line breaks (and only they) are allowed in a meaning, also around it.
    assert!(CreateConceptSpec::validate(&typed("t", "\none\ntwo\n", "")).is_empty());
    let issues = CorrectMeaningSpec::validate(&typed("", "m", "\u{8}why"));
    assert_eq!(
        message_of(&issues, ConceptField::Reason).as_deref(),
        Some("Remove control characters from the reason.")
    );
    assert_eq!(message_of(&issues, ConceptField::Meaning), None);
}

#[test]
fn the_length_limits_count_characters_of_the_trimmed_text() {
    let term = |count: usize| typed(&"é".repeat(count), "m", "");
    assert!(CreateConceptSpec::validate(&term(120)).is_empty());
    assert_eq!(
        message_of(&CreateConceptSpec::validate(&term(121)), ConceptField::Term).as_deref(),
        Some("Keep the term to 120 characters or fewer.")
    );
    // The limit counts the trimmed text: padding does not use it up.
    assert!(
        CreateConceptSpec::validate(&typed(&format!("  {}  ", "é".repeat(120)), "m", ""))
            .is_empty()
    );
    let meaning = |count: usize| typed("t", &"漢".repeat(count), "");
    assert!(CreateConceptSpec::validate(&meaning(4000)).is_empty());
    assert_eq!(
        message_of(
            &CreateConceptSpec::validate(&meaning(4001)),
            ConceptField::Meaning
        )
        .as_deref(),
        Some("Keep the meaning to 4000 characters or fewer.")
    );
    let reason = |count: usize| typed("", "m", &"r".repeat(count));
    assert!(CorrectMeaningSpec::validate(&reason(1000)).is_empty());
    assert_eq!(
        message_of(
            &CorrectMeaningSpec::validate(&reason(1001)),
            ConceptField::Reason
        )
        .as_deref(),
        Some("Keep the reason to 1000 characters or fewer.")
    );
    // Whitespace only is empty.
    let blank = CreateConceptSpec::validate(&typed("   ", " \n ", ""));
    assert_eq!(
        message_of(&blank, ConceptField::Term).as_deref(),
        Some("Enter the term.")
    );
    assert_eq!(
        message_of(&blank, ConceptField::Meaning).as_deref(),
        Some("Enter the meaning.")
    );
    // An added meaning needs only the meaning.
    assert!(AddMeaningSpec::validate(&typed("", " m ", "")).is_empty());
}

#[test]
fn at_most_ten_distinct_sources_may_be_chosen() {
    assert_eq!(validate_sources(&[]), Ok(()));
    assert_eq!(validate_sources(&many(10)), Ok(()));
    assert_eq!(validate_sources(&many(11)), Err(Msg::TooManySources));
    // The same source twice, whatever its version, is refused; the same
    // handle of the other kind is another source.
    let twice = [
        choice(ConceptSourceKindWire::Statement, 2),
        ConceptSourceChoiceWire {
            version: 2,
            ..choice(ConceptSourceKindWire::Statement, 2)
        },
    ];
    assert_eq!(validate_sources(&twice), Err(Msg::DuplicateSource));
    let kinds = [
        choice(ConceptSourceKindWire::Statement, 2),
        choice(ConceptSourceKindWire::Material, 2),
    ];
    assert_eq!(validate_sources(&kinds), Ok(()));
    // The count is judged before the duplicates, as the server does.
    let mut many_twice = many(11);
    many_twice[10] = many_twice[0];
    assert_eq!(validate_sources(&many_twice), Err(Msg::TooManySources));
    // A selection can hold one source at two versions: the form says so.
    let mut both = typed("", "m", "");
    both.sources.chosen = BTreeSet::from([
        Pick::Material {
            handle: 1,
            version: 1,
        },
        Pick::Material {
            handle: 1,
            version: 2,
        },
    ]);
    assert_eq!(
        found(AddMeaningSpec::validate(&both)),
        [(ConceptField::Sources, Msg::DuplicateSource)]
    );
    assert_eq!(en().get(Msg::TooManySources), "Choose at most 10 sources.");
    assert_eq!(
        en().get(Msg::DuplicateSource),
        "Choose each source only once."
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
fn selectable_sources_are_labelled_by_title_and_number() {
    assert_eq!(
        en().get(material_label(&material(41, "Call log", 2))),
        "Call log · Source version 2"
    );
    assert!(!en()
        .get(material_label(&material(41, "T", 1)))
        .contains("41"));
    assert_eq!(
        en().get(statement_label(&statement(7, 2))),
        "Statement 7 · Source version 2"
    );
}

// ── What a draft starts from and what pins it ──────────────────────────────

#[derive(Clone, PartialEq)]
struct Shown {
    kind: ConceptKind,
    draft: ConceptDraft,
    candidates: Candidates,
    issues: Vec<Issue<ConceptField>>,
    status: Option<FormStatus>,
    text: Text,
}

#[component]
fn ViewHarness(shown: Shown) -> Element {
    use_context_provider(|| shown.text.locale());
    let base = match shown.kind {
        ConceptKind::Create => "create-concept",
        ConceptKind::Add => "add-meaning-1",
        ConceptKind::Correct => "correct-meaning-1",
    };
    rsx! {
        ConceptFormView {
            base,
            kind: shown.kind,
            draft: shown.draft.clone(),
            candidates: shown.candidates.clone(),
            issues: Issues::new(shown.issues.clone()),
            status: shown.status.clone(),
            busy: false,
        }
    }
}

fn view(shown: Shown) -> String {
    let mut dom = VirtualDom::new_with_props(ViewHarness, ViewHarnessProps { shown });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn shown(kind: ConceptKind, draft: ConceptDraft, candidates: Candidates) -> Shown {
    Shown {
        kind,
        draft,
        candidates,
        issues: Vec::new(),
        status: None,
        text: en(),
    }
}

#[test]
fn the_correction_form_starts_with_the_selectable_sources_of_the_version_it_corrects() {
    let read = account_read();
    let meaning = &read.concepts[0].meanings[0];
    let ctx = correct_ctx(&read, 1, meaning);
    let initial = CorrectMeaningSpec::initial(&ctx);
    // The current text, the version it corrects and the material cited at
    // its current version and the statement cited at its candidate version.
    assert_eq!(initial.text, "A billing party, corrected");
    assert_eq!(
        initial.target,
        Target {
            concept: 1,
            meaning: 1,
            version: 2
        }
    );
    assert_eq!(
        initial.sources,
        SourcePick {
            snapshot: 4,
            chosen: BTreeSet::from([
                Pick::Material {
                    handle: 1,
                    version: 1
                },
                Pick::Statement {
                    number: 3,
                    version: 1
                },
            ]),
        }
    );
    let html = view(shown(ConceptKind::Correct, initial, Candidates::of(&read)));
    assert_eq!(html.matches("checked").count(), 2, "{html}");
    assert_in_order(
        &html,
        &[
            "<form id=\"correct-meaning-1-form-element\" aria-label=\"Correct meaning\"",
            ">Meaning<",
            "A billing party, corrected",
            ">Correction reason<",
            "<fieldset id=\"correct-meaning-1-sources\"",
            "Sources",
            "Material candidates",
            "Interview notes · Source version 1",
            "Call log · Source version 2",
            "Statement candidates",
            "Statement 3 · Source version 1",
            "<p id=\"correct-meaning-1-note\" class=\"form-note\">This term, meaning and correction reason will be visible to all current topic members.</p>",
            "id=\"correct-meaning-1-submit\"",
        ],
    );
    assert!(!html.contains(">Term<"), "{html}");
    // A creation and an added meaning start with nothing chosen.
    let empty = Candidates::of(&read);
    for (kind, initial) in [
        (
            ConceptKind::Create,
            CreateConceptSpec::initial(&plain_ctx(empty.clone(), 0)),
        ),
        (
            ConceptKind::Add,
            AddMeaningSpec::initial(&plain_ctx(empty.clone(), 1)),
        ),
    ] {
        assert!(initial.sources.chosen.is_empty());
        assert_eq!(initial.sources.snapshot, 4);
        let html = view(shown(kind, initial, empty.clone()));
        assert!(!html.contains("checked"), "{kind:?}: {html}");
        assert!(!html.contains(">Correction reason<"), "{kind:?}: {html}");
    }
    // Nothing to choose from: no source group.
    let none = candidates_of(4, vec![], vec![]);
    let html = view(shown(
        ConceptKind::Create,
        CreateConceptSpec::initial(&plain_ctx(none.clone(), 0)),
        none,
    ));
    assert!(html.contains(">Term<"), "{html}");
    assert!(!html.contains("-sources"), "{html}");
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
    // `Moved` is a candidate only at its new version, `Gone` is none;
    // statement 6 is a candidate at version 2 now, 7 is none.
    let candidates = candidates_of(
        9,
        vec![material(1, "Moved", 2), material(3, "Kept", 1)],
        vec![statement(5, 1), statement(6, 2)],
    );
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
    let read = account_read();
    let meaning = read.concepts[0].meanings[0].clone();
    let first = correct_ctx(&read, 1, &meaning);
    let mut model = FormModel::<CorrectMeaningSpec>::default();
    // The first touch pins the version, the snapshot and the starting
    // selection; checking another source keeps that snapshot.
    model.edit_pinned(
        &first,
        ConceptEdit::Source(
            Pick::Material {
                handle: 2,
                version: 2,
            },
            true,
        ),
    );
    let pinned = model.shown(&first);
    assert_eq!(pinned.target.version, 2);
    assert_eq!(pinned.sources.snapshot, 4);
    assert_eq!(pinned.sources.chosen.len(), 3);
    // A later read: another snapshot, no material candidate, statement 3
    // moved on, the meaning at version 3. The draft does not follow it.
    let mut later = read.clone();
    later.candidate_snapshot = 11;
    later.material_candidates = vec![];
    later.statement_candidates = vec![statement(3, 2)];
    later.concepts[0].meanings[0].current.version = 3;
    later.concepts[0].meanings[0].current.text = "Newer".into();
    let next = correct_ctx(&later, 1, &later.concepts[0].meanings[0]);
    assert_eq!(model.shown(&next), pinned);
    model.edit_pinned(&next, ConceptEdit::Reason("Why".into()));
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.version,
            request.candidate_snapshot,
            request.text.as_str(),
            request.sources.len()
        ),
        (2, 4, "A billing party, corrected", 3),
        "the server refuses a stale pin as a conflict; nothing is re-based"
    );
    // The chosen sources the later read no longer offers stay chosen, named
    // as chosen earlier, never by a candidate number.
    let html = view(shown(
        ConceptKind::Correct,
        model.shown(&next),
        next.candidates.clone(),
    ));
    assert_eq!(
        html.matches("Chosen earlier, no longer offered").count(),
        3,
        "{html}"
    );
    assert_eq!(html.matches("checked").count(), 3, "{html}");
    // Toggling keeps the snapshot it is given.
    let on = toggled(
        &BTreeSet::new(),
        Pick::Statement {
            number: 3,
            version: 1,
        },
        true,
        8,
    );
    assert_eq!(on.snapshot, 8);
    let off = toggled(
        &on.chosen,
        Pick::Statement {
            number: 3,
            version: 1,
        },
        false,
        8,
    );
    assert!(off.chosen.is_empty());
}

/// The edit a component makes: the touch pins first.
trait EditPinned<S: FormSpec> {
    fn edit_pinned(&mut self, ctx: &S::Ctx, edit: S::Edit);
}

impl<S: FormSpec> EditPinned<S> for FormModel<S> {
    fn edit_pinned(&mut self, ctx: &S::Ctx, edit: S::Edit) {
        self.pin(ctx);
        self.edit(edit);
    }
}

#[test]
fn a_correction_keeps_the_version_and_sources_it_was_drafted_against() {
    let read = account_read();
    let meaning = read.concepts[0].meanings[0].clone();
    let ctx = correct_ctx(&read, 1, &meaning);
    let mut model = FormModel::<CorrectMeaningSpec>::default();
    model.edit_pinned(&ctx, ConceptEdit::Text("Newer".into()));
    model.edit_pinned(&ctx, ConceptEdit::Reason("Why".into()));
    let first = sent(model.submit(topic()));
    assert_eq!(
        (
            first.concept,
            first.meaning,
            first.version,
            first.candidate_snapshot,
            first.sources.len()
        ),
        (1, 1, 2, 4, 2)
    );
    let generation = model.generation;
    assert!(model.settle(generation, Err(lost())).is_some());
    assert_eq!(model.status, Some(FormStatus::Unknown));
    // A live read moved the meaning to version 3 under another snapshot
    // without material candidates; an explicit read again happened too.
    let mut later = read.clone();
    later.candidate_snapshot = 12;
    later.material_candidates = vec![];
    later.concepts[0].meanings[0].current.version = 3;
    let next = correct_ctx(&later, 1, &later.concepts[0].meanings[0]);
    model.observe_reload(0);
    model.observe_reload(1);
    assert_eq!(model.shown(&next).target.version, 2);
    // The same input confirms it with the very same request.
    model.pin(&next);
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    // A confirmed correction lands on the meaning at the version recorded,
    // and the next draft starts from the read again.
    let generation = model.generation;
    let (settled, _) = model
        .settle(generation, Ok(receipt(1, 1, 3)))
        .expect("this generation");
    let confirmed = settled.expect("confirmed");
    assert_eq!(
        again.landing(&confirmed),
        Some(Landing::Meaning {
            meaning: 1,
            version: 3
        })
    );
    assert!(model.following);
    assert_eq!(model.shown(&next).target.version, 3);
}

#[test]
fn an_unknown_creation_resubmits_the_same_request_and_an_edit_is_not_sent() {
    let ctx = plain_ctx(Candidates::of(&account_read()), 0);
    let mut model = FormModel::<CreateConceptSpec>::default();
    model.edit_pinned(&ctx, ConceptEdit::Term("Account".into()));
    model.edit_pinned(&ctx, ConceptEdit::Text("A billing party".into()));
    model.edit_pinned(
        &ctx,
        ConceptEdit::Source(
            Pick::Statement {
                number: 3,
                version: 1,
            },
            true,
        ),
    );
    let first = sent(model.submit(topic()));
    assert_ne!(first.command_id, Uuid::nil());
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert_eq!(model.status, Some(FormStatus::Unknown));
    // A changed term is not sent: the earlier request is unconfirmed.
    model.edit_pinned(&ctx, ConceptEdit::Term("Accounts".into()));
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    // Changed back, the same request goes again, byte for byte.
    model.edit_pinned(&ctx, ConceptEdit::Term("Account".into()));
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    assert_eq!(
        serde_json::to_string(&again).expect("serializes"),
        serde_json::to_string(&first).expect("serializes")
    );
    // An explicit read again keeps an in-flight request.
    model.observe_reload(4);
    model.observe_reload(5);
    assert_eq!(model.retry.request, Some(first.clone()));
    let generation = model.generation;
    let (settled, _) = model
        .settle(generation, Ok(receipt(3, 4, 1)))
        .expect("this generation");
    assert_eq!(
        first.landing(&settled.expect("confirmed")),
        Some(Landing::Concept { concept: 3 })
    );
    assert_eq!(model.retry.request, None);
}

/// The three concept forms, each sent once with an outcome that was lost:
/// a text edited so that only trimming would tell it from what was sent (a
/// refused tab at its end) or cleared, and a source unchecked, sends nothing
/// and says the input changed; restored, the retained request goes again.
#[test]
fn a_changed_concept_input_after_an_unknown_outcome_is_not_sent_until_restored() {
    fn check<S>(ctx: &ConceptCtx, typed: &[ConceptEdit], changes: &[(ConceptEdit, ConceptEdit)])
    where
        S: FormSpec<Draft = ConceptDraft, Edit = ConceptEdit, Ctx = ConceptCtx>,
    {
        let mut model = FormModel::<S>::default();
        for edit in typed {
            model.edit_pinned(ctx, edit.clone());
        }
        let first = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
        assert_eq!(model.status, Some(FormStatus::Unknown));
        for (change, restore) in changes {
            model.edit_pinned(ctx, change.clone());
            assert_eq!(model.submit(topic()), Submission::Edited, "{change:?}");
            assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
            assert!(!model.retry.pending, "{change:?}: nothing is sent");
            model.edit_pinned(ctx, restore.clone());
            let again = sent(model.submit(topic()));
            assert_eq!(again, first, "{change:?}");
            // Still unconfirmed: the resend's answer is lost too.
            let generation = model.generation;
            let _ = model.settle(generation, Err(lost()));
        }
    }
    let read = account_read();
    let candidates = Candidates::of(&read);
    let statement = Pick::Statement {
        number: 3,
        version: 1,
    };
    let source = |on| ConceptEdit::Source(statement, on);
    let texts = |field: fn(String) -> ConceptEdit, value: &str| {
        [
            (field(format!("{value}\t")), field(value.to_owned())),
            (field(String::new()), field(value.to_owned())),
            (field("   ".into()), field(value.to_owned())),
        ]
    };
    let mut create = texts(ConceptEdit::Term, "Account").to_vec();
    create.extend(texts(ConceptEdit::Text, "A billing party"));
    create.push((source(false), source(true)));
    check::<CreateConceptSpec>(
        &plain_ctx(candidates.clone(), 0),
        &[
            ConceptEdit::Term("Account".into()),
            ConceptEdit::Text("A billing party".into()),
            source(true),
        ],
        &create,
    );
    let mut add = texts(ConceptEdit::Text, "Second").to_vec();
    add.push((source(false), source(true)));
    check::<AddMeaningSpec>(
        &plain_ctx(candidates, 1),
        &[ConceptEdit::Text("Second".into()), source(true)],
        &add,
    );
    let meaning = read.concepts[0].meanings[0].clone();
    let mut correct = texts(ConceptEdit::Text, "Corrected").to_vec();
    correct.extend(texts(ConceptEdit::Reason, "Clearer"));
    check::<CorrectMeaningSpec>(
        &correct_ctx(&read, 1, &meaning),
        &[
            ConceptEdit::Text("Corrected".into()),
            ConceptEdit::Reason("Clearer".into()),
        ],
        &correct,
    );
}

#[test]
fn the_requests_carry_exactly_what_was_read_and_chosen() {
    let ctx = plain_ctx(Candidates::of(&account_read()), 0);
    let mut model = FormModel::<CreateConceptSpec>::default();
    // Trimmed before sending; a meaning keeps its inner line breaks.
    model.edit_pinned(&ctx, ConceptEdit::Term("  Account  ".into()));
    model.edit_pinned(&ctx, ConceptEdit::Text("\n one\n\n two \n".into()));
    model.edit_pinned(
        &ctx,
        ConceptEdit::Source(
            Pick::Material {
                handle: 1,
                version: 1,
            },
            true,
        ),
    );
    let create = sent(model.submit(topic()));
    assert_eq!(create.topic_id, topic());
    assert_eq!(
        (
            create.term.as_str(),
            create.text.as_str(),
            create.candidate_snapshot
        ),
        ("Account", "one\n\n two", 4)
    );
    assert_eq!(
        create.sources,
        [ConceptSourceChoiceWire {
            kind: ConceptSourceKindWire::Material,
            handle: 1,
            version: 1
        }]
    );
    let add = AddMeaningSpec::request(
        topic(),
        &ConceptDraft {
            target: Target {
                concept: 2,
                ..Target::default()
            },
            text: "text".into(),
            sources: SourcePick {
                snapshot: 5,
                chosen: BTreeSet::new(),
            },
            ..ConceptDraft::default()
        },
    );
    assert_eq!(
        (add.concept, add.candidate_snapshot, add.sources.len()),
        (2, 5, 0),
        "the read's snapshot is sent even without sources"
    );
    let correct = CorrectMeaningSpec::request(
        topic(),
        &ConceptDraft {
            target: Target {
                concept: 2,
                meaning: 3,
                version: 4,
            },
            text: "text".into(),
            reason: " why ".into(),
            sources: SourcePick {
                snapshot: 6,
                chosen: BTreeSet::from([Pick::Material {
                    handle: 1,
                    version: 1,
                }]),
            },
            ..ConceptDraft::default()
        },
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

// ── The frame's stores ─────────────────────────────────────────────────────

/// What a frame harness hands the test.
#[derive(Clone, Copy)]
struct FrameProbe {
    reload: Signal<u64>,
    revision: Signal<u64>,
    forms: Signal<Option<ConceptForms>>,
}

/// The frame's concepts read (answering `concepts_read`), the concept
/// stores and the frame's watch on read again; no screen draws a form.
#[component]
fn ReloadHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let active = use_signal(|| true);
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        probe.revision,
        probe.reload,
        latch,
        active,
        |_topic: String, _minimum: Option<String>| async move {
            Ok(ideapot_wire::ReflectedReadWire::Ready {
                value: crate::form::tests::concepts_read(),
                cursor: "c1".into(),
            })
        },
    );
    let forms = use_concept_forms(probe.revision);
    use_concept_reload(forms, concepts);
    use_hook(|| {
        // The correction of meaning 1 and the link record have been opened
        // before.
        forms.correct.slot(number_key(1));
        forms.record_link.slot(Uuid::nil());
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    let reload = concepts.snapshot().map(|snapshot| snapshot.reload);
    rsx! {
        p { "reload={reload:?}" }
    }
}

fn frame_dom<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> (VirtualDom, FrameProbe) {
    let mut dom = VirtualDom::new_with_props(root, props);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    (dom, probe)
}

#[tokio::test(flavor = "current_thread")]
async fn a_conflicted_concept_draft_is_discarded_on_read_again_while_the_screen_is_away() {
    let (mut dom, probe) = frame_dom(ReloadHarness, ());
    let first = settled(&mut dom).await;
    assert!(first.contains("reload=Some(0)"), "{first}");
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let read = crate::form::tests::concepts_read();
    let meaning = read.concepts[0].meanings[0].clone();
    let ctx = correct_ctx(&read, 1, &meaning);
    dom.in_runtime(|| {
        let mut model = forms.correct.slot(number_key(1)).model;
        let mut model = model.write();
        model.edit_pinned(&ctx, ConceptEdit::Reason("Typed".into()));
        let _ = sent(model.submit(topic()));
        let generation = model.generation;
        let _ = model.settle(generation, Err(conflict()));
        assert!(model.retry.conflicted);
        // A link drafted against the same read conflicted too.
        let mut link = forms.record_link.slot(Uuid::nil()).model;
        let mut link = link.write();
        let record = ChangeCtx::record(ChangeRead::of(&read));
        link.edit_pinned(&record, ChangeEdit::Condition("Typed".into()));
        link.edit_pinned(&record, ChangeEdit::From("1-1-1".into()));
        link.edit_pinned(&record, ChangeEdit::Target("decision-0-1".into()));
        let _ = sent(link.submit(topic()));
        let generation = link.generation;
        let _ = link.settle(generation, Err(conflict()));
        assert!(link.retry.conflicted);
    });
    let model = forms.correct.slot(number_key(1)).model;
    let link = forms.record_link.slot(Uuid::nil()).model;
    // Positive control: a refresh after a confirmed command (no read again)
    // keeps the conflicted draft.
    dom.in_runtime(|| {
        let mut revision = probe.revision;
        revision += 1;
    });
    let _ = settled(&mut dom).await;
    dom.in_runtime(|| {
        assert_eq!(model.peek().draft.reason, "Typed");
        assert!(model.peek().retry.conflicted);
        assert_eq!(link.peek().draft.condition, "Typed");
    });
    // The header's read again, with no screen drawing the form: the frame
    // discards the conflicted draft; the next touch starts from the read.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    let after = settled(&mut dom).await;
    assert!(after.contains("reload=Some(1)"), "{after}");
    dom.in_runtime(|| {
        let model = model.peek();
        assert_eq!(model.draft, ConceptDraft::default());
        assert!(model.following);
        assert_eq!(model.status, None);
        assert_eq!(model.retry.request, None);
        let link = link.peek();
        assert_eq!(link.draft, ChangeDraft::default());
        assert!(link.following);
        assert_eq!(link.retry.request, None);
    });
}

/// A read of the frame that never answers (the stores alone are tested).
fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The concept stores among the frame's others and the frame's one reaction
/// to a coded refusal, wired as the frame wires them: the read again that
/// `reload` counts is answered with a coded refusal of the topic. No screen
/// draws a form.
#[component]
fn StoresHarness() -> Element {
    use crate::topic_frame::{use_frame_refusal, use_panel_read, FrameRead, PanelFrame};
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let (understanding_revision, agreement_revision) = (use_signal(|| 0_u64), use_signal(|| 0_u64));
    let understanding = use_panel_read(
        FrameRead::Understanding,
        &[],
        "topic".into(),
        understanding_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let agreement = use_panel_read(
        FrameRead::Agreement,
        &[],
        "topic".into(),
        agreement_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        probe.revision,
        probe.reload,
        latch,
        use_signal(|| false),
        unanswered,
    );
    let impact_triggers = crate::topic_frame::ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| false)),
    };
    let impact = crate::topic_frame::use_impact_read_from(
        "topic".into(),
        impact_triggers,
        latch,
        unanswered,
    );
    let executions = crate::topic_frame::use_executions_read_from(
        "topic".into(),
        impact_triggers,
        latch,
        unanswered,
    );
    let forms = use_concept_forms(probe.revision);
    let assistant = crate::private_facilitator::use_assistant_state();
    let unstarted = crate::topic_frame::use_unstarted_reads(latch);
    let panels = PanelFrame {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        artifacts: crate::topic_frame::use_artifacts_read_from(
            "topic".into(),
            impact_triggers,
            latch,
            unanswered,
        ),
        handoff_read: crate::topic_frame::use_handoff_read_from(
            "topic".into(),
            impact_triggers,
            latch,
            unanswered,
        ),
        client_relay: unstarted.client_relay,
        client_relay_summary: unstarted.client_relay_summary,
        sharing_policy: unstarted.sharing_policy,
        connector_scopes: unstarted.connector_scopes,
        understanding_forms: crate::understanding_forms::use_understanding_forms(
            understanding_revision,
        ),
        agreement_forms: crate::agreement_forms::use_agreement_forms(agreement_revision),
        concept_forms: forms,
        impact_forms: crate::impact_forms::use_impact_forms(probe.revision, agreement_revision),
        artifact_forms: crate::artifact_forms::use_artifact_forms(probe.revision),
        client_relay_forms: crate::client_relay_forms::use_client_relay_forms(probe.revision),
        settings_forms: crate::settings_forms::use_settings_forms(probe.revision),
        handoff: crate::handoff_forms::use_idle_handoff("topic".into()),
        assistant,
        sharing: crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64)),
        expert: crate::expert_records::use_expert_state(assistant.session_revision),
        suggestions: crate::wording_suggestions::use_suggestion_state(assistant.session),
        open: use_signal(|| false),
        attention: crate::attention::use_topic_attention_from(
            "topic".into(),
            probe.reload,
            latch,
            use_signal(|| false),
            crate::attention::fixtures::unanswered_list,
        ),
    };
    let refused = ((probe.reload)() > 0).then_some(crate::refusal::Refusal::TopicUnavailable);
    let purge = use_callback(|_: crate::refusal::Refusal| {});
    let refusal = use_frame_refusal(refused, None, panels, latch, purge);
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    rsx! {
        p { "refusal={refusal:?}" }
    }
}

/// Types a reason into the form of `store` for `key`; what then reads its
/// draft.
fn typed_change<S>(store: FormStore<S>, key: Uuid, ctx: &ChangeCtx) -> Box<dyn Fn() -> ChangeDraft>
where
    S: FormSpec<Draft = ChangeDraft, Edit = ChangeEdit, Ctx = ChangeCtx>,
{
    let mut model = store.slot(key).model;
    model
        .write()
        .edit_pinned(ctx, ChangeEdit::Reason("Typed".into()));
    assert_eq!(model.peek().draft.reason, "Typed");
    Box::new(move || model.peek().draft.clone())
}

#[test]
fn a_coded_refusal_clears_every_concept_draft() {
    let (mut dom, probe) = frame_dom(StoresHarness, ());
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let read = account_read();
    let candidates = Candidates::of(&read);
    let meaning = read.concepts[0].meanings[0].clone();
    let (create, add, correct) = dom.in_runtime(|| {
        (
            forms.create.slot(Uuid::nil()),
            forms.add.slot(number_key(1)),
            forms.correct.slot(number_key(1)),
        )
    });
    let generations = dom.in_runtime(|| {
        // A typed creation whose outcome is unknown, an open meaning form
        // with a draft, a correction in flight, a confirmed correction's
        // sentence; the screen was left.
        let (mut created, mut added, mut corrected) = (create.model, add.model, correct.model);
        created.write().edit_pinned(
            &plain_ctx(candidates.clone(), 0),
            ConceptEdit::Term("Account".into()),
        );
        created.write().edit_pinned(
            &plain_ctx(candidates.clone(), 0),
            ConceptEdit::Text("m".into()),
        );
        let _ = sent(created.write().submit(topic()));
        let generation = created.peek().generation;
        let _ = created.write().settle(generation, Err(lost()));
        added.write().edit_pinned(
            &plain_ctx(candidates.clone(), 1),
            ConceptEdit::Text("Second".into()),
        );
        let mut open = add.on_demand;
        open.write().opened();
        corrected.write().edit_pinned(
            &correct_ctx(&read, 1, &meaning),
            ConceptEdit::Reason("Why".into()),
        );
        let _ = sent(corrected.write().submit(topic()));
        record_correction(forms.corrected, number_key(2), &receipt(1, 2, 2));
        let mut away = correct.on_demand;
        away.write().left();
        let generations = (created.peek().generation, corrected.peek().generation);
        generations
    });
    // Each relation and link form holds a typed reason; the retraction of
    // link 1 was sent and its outcome is unknown.
    let screen = screen_read();
    let record = ChangeCtx::record(ChangeRead::of(&screen));
    let typed = dom.in_runtime(|| {
        [
            typed_change(forms.record_relation, Uuid::nil(), &record),
            typed_change(
                forms.correct_relation,
                number_key(1),
                &relation_ctx(&screen, 0),
            ),
            typed_change(
                forms.retract_relation,
                number_key(1),
                &relation_ctx(&screen, 0),
            ),
            typed_change(forms.record_link, Uuid::nil(), &record),
            typed_change(forms.correct_link, number_key(1), &link_ctx(&screen, 0)),
            typed_change(forms.retract_link, number_key(1), &link_ctx(&screen, 0)),
        ]
    });
    let retraction = dom.in_runtime(|| {
        let mut model = forms.retract_link.slot(number_key(1)).model;
        let _ = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        assert!(model.peek().unsettled());
        model
    });
    // Positive control: nothing is refused yet, the drafts are there.
    assert!(dioxus_ssr::render(&dom).contains("refusal=None"));
    assert_eq!(
        dom.in_runtime(|| create.model.peek().draft.term.clone()),
        "Account"
    );
    // The frame's read again is answered with a coded refusal of the topic:
    // the frame's one reaction clears every concept store.
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle(&mut dom);
    assert!(
        dioxus_ssr::render(&dom).contains("refusal=Some(TopicUnavailable)"),
        "{}",
        dioxus_ssr::render(&dom)
    );
    dom.in_runtime(|| {
        for draft in typed {
            assert_eq!(draft(), ChangeDraft::default());
        }
        assert!(!retraction.peek().unsettled());
    });
    dom.in_runtime(|| {
        let created = create.model.peek().clone();
        let added = add.model.peek().clone();
        for (draft, request, status) in [
            (
                created.draft,
                created.retry.request.is_some(),
                created.status,
            ),
            (added.draft, added.retry.request.is_some(), added.status),
        ] {
            assert_eq!(draft, ConceptDraft::default());
            assert!(!request);
            assert_eq!(status, None);
        }
        assert_eq!(correct.model.peek().draft, ConceptDraft::default());
        assert_eq!(correct.model.peek().retry.request, None);
        assert!(!add.on_demand.peek().open);
        assert!(forms.corrected.peek().is_empty());
        // Leaving the screen is not forgotten by the refusal.
        assert!(correct.on_demand.peek().away);
        // A late answer of a request sent before the refusal settles nothing.
        let mut corrected = correct.model;
        assert!(corrected
            .write()
            .settle(generations.1, Ok(receipt(1, 1, 3)))
            .is_none());
        let mut created = create.model;
        assert!(created
            .write()
            .settle(generations.0, Ok(receipt(3, 4, 1)))
            .is_none());
    });
}

/// Whether the creation form is drawn (the concepts screen is shown).
#[derive(Clone, Copy)]
struct Shows(Signal<bool>);

#[component]
fn LeavingHarness(read: ConceptsWire) -> Element {
    let probe = use_context::<FrameProbe>();
    let frame = crate::test_support::provide_frame_with(
        &fixtures::topic_data(vec![]),
        None,
        None,
        Some(read.clone()),
    );
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(frame.concept_forms));
    });
    let shows = use_context::<Shows>().0;
    let data = Rc::new(read);
    rsx! {
        if shows() {
            CreateConceptForm {
                topic_id: topic(),
                candidates: Candidates::of(&data),
                reads: concept_reads(data.clone()),
                reload_generation: 0,
            }
        }
    }
}

#[test]
fn a_confirmation_after_leaving_the_concepts_screen_lands_nowhere() {
    let mut dom = VirtualDom::new_with_props(
        LeavingHarness,
        LeavingHarnessProps {
            read: account_read(),
        },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let shows = dom.in_scope(ScopeId::ROOT, || Shows(Signal::new(true)));
    dom.provide_root_context(shows);
    dom.rebuild_in_place();
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let on_demand = forms.create.slot(Uuid::nil()).on_demand;
    // A concept the read does not hold yet: the landing waits for it.
    let landing = Landing::Concept { concept: 9 };
    // Positive control: with the screen here, a confirmation schedules the
    // landing.
    dom.in_runtime(|| {
        let mut on_demand = on_demand;
        on_demand.write().settled(Ok(landing.clone()));
    });
    settle(&mut dom);
    assert_eq!(
        dom.in_runtime(|| on_demand.peek().focus_pending.clone()),
        Some(landing.clone())
    );
    // The screen is left; only then does the answer come: the sentence is
    // not told, no landing is scheduled, and coming back pulls no focus.
    dom.in_runtime(|| {
        let mut shown = shows.0;
        shown.set(false);
    });
    settle(&mut dom);
    dom.in_runtime(|| {
        let mut on_demand = on_demand;
        on_demand.write().opened();
        on_demand.write().settled(Ok(landing.clone()));
    });
    dom.in_runtime(|| {
        assert!(!on_demand.peek().recorded);
        assert!(!on_demand.peek().open);
        assert_eq!(on_demand.peek().focus_pending, None);
    });
    dom.in_runtime(|| {
        let mut shown = shows.0;
        shown.set(true);
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("id=\"create-concept-outcome\""), "{html}");
    assert!(!html.contains("Concept recorded."), "{html}");
    assert_eq!(
        dom.in_runtime(|| on_demand.peek().focus_pending.clone()),
        None
    );
}

// ── A correction's sentence ────────────────────────────────────────────────

#[component]
fn CorrectionsHarness(read: ConceptsWire) -> Element {
    let probe = use_context::<FrameProbe>();
    let frame = crate::test_support::provide_frame_with(
        &fixtures::topic_data(vec![]),
        None,
        None,
        Some(read.clone()),
    );
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(frame.concept_forms));
    });
    let data = Rc::new(read);
    let candidates = Candidates::of(&data);
    rsx! {
        for concept in data.concepts.iter() {
            for meaning in concept.meanings.iter() {
                CorrectMeaningForm {
                    key: "{meaning.meaning}",
                    topic_id: topic(),
                    concept: concept.concept,
                    meaning: meaning.clone(),
                    candidates: candidates.clone(),
                    reads: concept_reads(data.clone()),
                    reload_generation: 0,
                }
            }
        }
    }
}

fn corrections_dom(read: ConceptsWire) -> (VirtualDom, ConceptForms) {
    let (mut dom, probe) = frame_dom(CorrectionsHarness, CorrectionsHarnessProps { read });
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    (dom, forms)
}

/// A correction of `meaning` (in `read`) sent from its form and confirmed
/// with `version`, settled the way the frame's store settles a server's
/// answer: through the store `use_concept_forms` configured, its callback
/// included, so the frame records the version only through it.
fn confirm(
    dom: &mut VirtualDom,
    forms: ConceptForms,
    read: &ConceptsWire,
    meaning: u64,
    version: u64,
) {
    dom.in_scope(ScopeId::ROOT, || {
        let concept = read
            .concepts
            .iter()
            .find(|concept| concept.meanings.iter().any(|m| m.meaning == meaning))
            .expect("the meaning's concept");
        let current = concept
            .meanings
            .iter()
            .find(|m| m.meaning == meaning)
            .expect("the meaning")
            .clone();
        let key = number_key(meaning);
        let slot = forms.correct.slot(key);
        let (mut model, mut on_demand) = (slot.model, slot.on_demand);
        on_demand.write().opened();
        model.write().edit_pinned(
            &correct_ctx(read, concept.concept, &current),
            ConceptEdit::Reason("Clearer".into()),
        );
        let request = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        forms.correct.answered(
            key,
            generation,
            &format!("correct-meaning-{meaning}"),
            &request,
            Ok(receipt(concept.concept, meaning, version)),
        );
        // Settled: the form closed, its sentence is shown and the landing
        // is the version the receipt names.
        assert_eq!(model.peek().retry.request, None);
        assert!(!on_demand.peek().open && on_demand.peek().recorded);
        assert_eq!(
            on_demand.peek().focus_pending,
            Some(Landing::Meaning { meaning, version })
        );
    });
    settle(dom);
}

/// The success sentence beside `meaning`'s opening button, if any.
fn sentence_of(html: &str, meaning: u64) -> Option<String> {
    let id = format!("id=\"correct-meaning-{meaning}-outcome\"");
    let at = html.find(&id)?;
    let rest = &html[at..];
    let start = rest.find("Meaning corrected.")?;
    let end = rest[start..].find('<')?;
    Some(rest[start..start + end].to_owned())
}

#[test]
fn a_confirmed_correction_says_the_decision_context_changed_only_when_the_read_shows_it() {
    let recorded = |version| ConceptResultWire {
        concept: 1,
        meaning: 1,
        version,
        cursor: "c".into(),
    };
    let decision = Msg::OutcomeMeaningCorrectedDecision;
    let plain = Msg::OutcomeMeaningCorrected;
    assert_eq!(
        en().get(decision.clone()),
        "Meaning corrected. Linked decision context changed."
    );
    assert_eq!(en().get(plain.clone()), "Meaning corrected.");
    let reached = corrected_meaning(reached_impact(), unlinked_impact());
    assert_eq!(corrected_text(&reached, 1, &recorded(3)), decision);
    // Another version, meaning or concept, or a read that does not show the
    // recorded version yet, keeps the plain status.
    assert_eq!(corrected_text(&reached, 1, &recorded(2)), plain);
    assert_eq!(corrected_text(&reached, 1, &recorded(4)), plain);
    assert_eq!(corrected_text(&reached, 2, &recorded(3)), plain);
    let other_meaning = ConceptResultWire {
        meaning: 2,
        ..recorded(3)
    };
    assert_eq!(corrected_text(&reached, 1, &other_meaning), plain);
    // Reaching the decision without a recorded change on S-09, or a recorded
    // change that does not reach the decision, keeps the plain status.
    let mut no_row = reached_impact();
    no_row.change_anchor = None;
    assert_eq!(
        corrected_text(
            &corrected_meaning(no_row, unlinked_impact()),
            1,
            &recorded(3)
        ),
        plain
    );
    for outcome in [
        CorrectionDecisionWire::Undetermined,
        CorrectionDecisionWire::NotReached,
    ] {
        let mut impact = reached_impact();
        impact.decision = outcome;
        assert_eq!(
            corrected_text(
                &corrected_meaning(impact, unlinked_impact()),
                1,
                &recorded(3)
            ),
            plain,
            "{outcome:?}"
        );
    }
    // A version shown among the earlier ones counts too (a later correction
    // was read before this status settled).
    assert_eq!(
        corrected_text(
            &corrected_meaning(unlinked_impact(), reached_impact()),
            1,
            &recorded(2)
        ),
        decision
    );
    let mut without = corrected_meaning(reached_impact(), reached_impact());
    without.current.correction_impact = None;
    assert_eq!(corrected_text(&without, 1, &recorded(3)), plain);

    // On the screen: the confirmed correction's version is what the frame
    // was told; the read that shows it reaching the decision says so.
    let read = read_of(vec![concept_of(1, "Account", "owner", vec![reached])]);
    let (mut dom, forms) = corrections_dom(read.clone());
    assert_eq!(sentence_of(&dioxus_ssr::render(&dom), 1), None);
    confirm(&mut dom, forms, &read, 1, 3);
    assert_eq!(
        sentence_of(&dioxus_ssr::render(&dom), 1).as_deref(),
        Some("Meaning corrected. Linked decision context changed.")
    );
    // Opening the form again forgets it; the next confirmation tells its own.
    dom.in_runtime(|| {
        let mut on_demand = forms.correct.slot(number_key(1)).on_demand;
        on_demand.write().opened();
    });
    settle(&mut dom);
    assert!(dom.in_runtime(|| forms.corrected.peek().is_empty()));
    confirm(&mut dom, forms, &read, 1, 4);
    assert_eq!(
        sentence_of(&dioxus_ssr::render(&dom), 1).as_deref(),
        Some("Meaning corrected.")
    );
}

#[test]
fn a_confirmed_correction_is_told_only_to_its_own_meaning() {
    // Meaning 1 at v3 (plain) whose earlier v2 reached the decision; meaning
    // 2 at v2, which reached it.
    let first = corrected_meaning(unlinked_impact(), reached_impact());
    let mut reaching = version_of(2, "Second meaning", "owner", Some("Why"), vec![]);
    reaching.correction_impact = Some(reached_impact());
    let second = meaning_of(
        2,
        reaching,
        vec![version_of(1, "First", "owner", None, vec![])],
    );
    let read = read_of(vec![concept_of(1, "Account", "owner", vec![first, second])]);
    let (mut dom, forms) = corrections_dom(read.clone());
    confirm(&mut dom, forms, &read, 2, 2);
    let html = dioxus_ssr::render(&dom);
    assert_eq!(
        sentence_of(&html, 2).as_deref(),
        Some("Meaning corrected. Linked decision context changed.")
    );
    assert_eq!(sentence_of(&html, 1), None);
    // Meaning 2's form is opened again, and meaning 1's correction is
    // confirmed late: it tells meaning 1 only.
    dom.in_runtime(|| {
        let mut on_demand = forms.correct.slot(number_key(2)).on_demand;
        on_demand.write().opened();
    });
    settle(&mut dom);
    confirm(&mut dom, forms, &read, 1, 3);
    let html = dioxus_ssr::render(&dom);
    assert_eq!(sentence_of(&html, 1).as_deref(), Some("Meaning corrected."));
    assert!(dom.in_runtime(|| forms.correct.slot(number_key(2)).on_demand.peek().open));
    assert_eq!(sentence_of(&html, 2), None);
    // And meaning 2's own confirmation then tells meaning 2 only.
    confirm(&mut dom, forms, &read, 2, 2);
    let html = dioxus_ssr::render(&dom);
    assert_eq!(
        sentence_of(&html, 2).as_deref(),
        Some("Meaning corrected. Linked decision context changed.")
    );
    assert_eq!(sentence_of(&html, 1).as_deref(), Some("Meaning corrected."));
}

// ── The screen with its nine forms open ────────────────────────────────────

/// The correction and retraction context of the relation at `index` of `read`.
fn relation_ctx(read: &ConceptsWire, index: usize) -> ChangeCtx {
    let relation = &read.relations[index];
    ChangeCtx {
        read: ChangeRead::of(read),
        row: Row {
            number: relation.relation,
            version: relation.current.version,
        },
        relation: Some(Rc::new(relation.current.clone())),
        link: None,
    }
}

/// The correction and retraction context of the link at `index` of `read`.
fn link_ctx(read: &ConceptsWire, index: usize) -> ChangeCtx {
    let link = &read.links[index];
    ChangeCtx {
        read: ChangeRead::of(read),
        row: Row {
            number: link.link,
            version: link.current.version,
        },
        relation: None,
        link: Some(Rc::new(link.current.clone())),
    }
}

/// Opens the form of `store` for `key` and submits it untouched under `ctx`.
fn open_and_submit<S: FormSpec>(store: FormStore<S>, key: Uuid, ctx: &S::Ctx) {
    let slot = store.slot(key);
    let (mut model, mut on_demand) = (slot.model, slot.on_demand);
    on_demand.write().opened();
    model.write().pin(ctx);
    let _ = model.write().submit(topic());
}

/// Opens the nine forms (the creation, concept 1's added meaning, meaning
/// 1's correction, the relation record, relation 1's correction and
/// retraction, the link record, link 1's correction and retraction) and
/// submits each untouched: every one shows its problems.
fn open_in_error(forms: ConceptForms, read: &ConceptsWire) {
    let candidates = Candidates::of(read);
    let concept = read.concepts[0].concept;
    let meaning = read.concepts[0].meanings[0].clone();
    open_and_submit(forms.create, Uuid::nil(), &plain_ctx(candidates.clone(), 0));
    open_and_submit(
        forms.add,
        number_key(concept),
        &plain_ctx(candidates, concept),
    );
    open_and_submit(
        forms.correct,
        number_key(meaning.meaning),
        &correct_ctx(read, concept, &meaning),
    );
    let record = ChangeCtx::record(ChangeRead::of(read));
    open_and_submit(forms.record_relation, Uuid::nil(), &record);
    open_and_submit(forms.record_link, Uuid::nil(), &record);
    let relation = relation_ctx(read, 0);
    open_and_submit(forms.correct_relation, number_key(1), &relation);
    open_and_submit(forms.retract_relation, number_key(1), &relation);
    let link = link_ctx(read, 0);
    open_and_submit(forms.correct_link, number_key(1), &link);
    open_and_submit(forms.retract_link, number_key(1), &link);
}

#[component]
fn ScreenHarness(read: ConceptsWire, text: Text, open: bool) -> Element {
    use_context_provider(|| text.locale());
    let frame = crate::test_support::provide_frame_with(
        &fixtures::topic_data(vec![]),
        None,
        None,
        Some(read.clone()),
    );
    use_hook(|| {
        if open {
            open_in_error(frame.concept_forms, &read);
        }
    });
    rsx! {
        crate::relation_list::ConceptsArea { topic_id: topic().to_string() }
    }
}

/// The concepts screen in its frame, its nine forms open in their error
/// state (`open`), in the language of `text`.
pub(crate) fn render_screen_in(read: ConceptsWire, text: Text, open: bool) -> String {
    let mut dom =
        VirtualDom::new_with_props(ScreenHarness, ScreenHarnessProps { read, text, open });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    settle(&mut dom);
    dioxus_ssr::render(&dom)
}

#[test]
fn the_screen_never_carries_a_record_identifier() {
    let html = render_screen_in(screen_read(), en(), true);
    // The nine forms are open, in their error state, with their sources and
    // choices.
    for drawn in [
        "id=\"create-concept-toggle\"",
        "id=\"create-concept-form-element\"",
        "id=\"add-meaning-1-form-element\"",
        "id=\"correct-meaning-1-form-element\"",
        "id=\"correct-meaning-1-sources\"",
        "id=\"record-relation-form-element\"",
        "id=\"correct-relation-1-form-element\"",
        "id=\"retract-relation-1-form-element\"",
        "id=\"record-link-form-element\"",
        "id=\"correct-link-1-form-element\"",
        "id=\"retract-link-1-form-element\"",
        "id=\"correct-link-2-target-version\"",
        "Not submitted: 3 fields need attention.",
        "Not submitted: 2 fields need attention.",
        "Not submitted: 1 field needs attention.",
        "Enter the term.",
        "Enter why the meaning is corrected.",
        "Choose a relation type.",
        "Choose a target.",
        "Enter why this is changed.",
        "Interview notes · Source version 1",
        "value=\"1-1-2\"",
        "value=\"depends_on\"",
        "value=\"claim-2-3\"",
    ] {
        assert!(html.contains(drawn), "{drawn}: {html}");
    }
    for opened in [
        "create-concept-toggle",
        "record-relation-toggle",
        "retract-relation-1-toggle",
        "correct-link-1-toggle",
    ] {
        let open = between(&html, &format!("id=\"{opened}\""), ">");
        assert!(open.contains("aria-expanded=\"true\""), "{open}");
    }
    // A retracted relation offers neither of its forms.
    assert!(!html.contains("correct-relation-2"), "{html}");
    // The topic id is the only identifier, in the links to other areas.
    assert!(html.contains(&topic().to_string()), "{html}");
    let without_topic = html.replace(&topic().to_string(), "");
    assert!(!has_uuid(&without_topic), "{without_topic}");
    // Positive controls: the same check finds an identifier planted in what
    // the read gives a form (a source candidate's title, a link target's
    // text in its option).
    let mut planted = screen_read();
    planted.material_candidates[1].title = Uuid::from_u128(0xfeed).to_string();
    let html = render_screen_in(planted, en(), true);
    let without_topic = html.replace(&topic().to_string(), "");
    assert!(has_uuid(&without_topic));
    assert!(
        without_topic.contains("id=\"correct-meaning-1-sources\""),
        "{without_topic}"
    );
    let mut planted = screen_read();
    planted.target_candidates[1].text = Some(Uuid::from_u128(0xbeef).to_string());
    let html = render_screen_in(planted, en(), true);
    let record_link = between(&html, "id=\"record-link-target\"", "</select>");
    assert!(has_uuid(record_link), "{record_link}");
}

// ── The server's sentences ─────────────────────────────────────────────────

/// Whether the control `id` is described by its error line, in `html`.
fn linked(html: &str, id: &str, message: &str) -> bool {
    let Some(at) = html.find(&format!("id=\"{id}\"")) else {
        return false;
    };
    let control = &html[at..];
    let control = &control[..control.find('>').unwrap_or(control.len())];
    control.contains("aria-invalid=\"true\"")
        && control.contains(&format!("{id}-error"))
        && html.contains(&format!("id=\"{id}-error\""))
        && html.contains(message)
}

/// The concept form drawn with the server's `message` on `field`.
fn linked_on(kind: ConceptKind, field: ConceptField, message: &str) -> bool {
    let read = account_read();
    let mut shown = shown(kind, ConceptDraft::default(), Candidates::of(&read));
    shown.issues = vec![Issue {
        field,
        message: Msg::ServerSentence(message.into()),
    }];
    shown.status = Some(FormStatus::Rejected(message.into()));
    let base = match kind {
        ConceptKind::Create => "create-concept",
        ConceptKind::Add => "add-meaning-1",
        ConceptKind::Correct => "correct-meaning-1",
    };
    linked(&view(shown), &field.id(base), message)
}

/// The relation and link forms, in the order the mappings list them, with
/// the id base each is drawn under.
const CHANGE_FORMS: [(ChangeFormKind, &str); 6] = [
    (ChangeFormKind::RecordRelation, "record-relation"),
    (ChangeFormKind::CorrectRelation, "correct-relation-1"),
    (ChangeFormKind::RetractRelation, "retract-relation-1"),
    (ChangeFormKind::RecordLink, "record-link"),
    (ChangeFormKind::CorrectLink, "correct-link-1"),
    (ChangeFormKind::RetractLink, "retract-link-1"),
];

fn base_of(kind: ChangeFormKind) -> &'static str {
    CHANGE_FORMS
        .iter()
        .find(|(form, _)| *form == kind)
        .map(|(_, base)| *base)
        .expect("every kind")
}

#[component]
fn ChangeViewHarness(
    kind: ChangeFormKind,
    draft: ChangeDraft,
    read: ChangeRead,
    issues: Vec<Issue<ChangeField>>,
    status: Option<FormStatus>,
) -> Element {
    rsx! {
        ChangeFormView {
            base: base_of(kind),
            kind,
            draft,
            read,
            issues: Issues::new(issues),
            status,
            busy: false,
        }
    }
}

/// A relation or link form as drawn, in English.
fn change_view(
    kind: ChangeFormKind,
    draft: ChangeDraft,
    read: ChangeRead,
    issues: Vec<Issue<ChangeField>>,
    status: Option<FormStatus>,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        ChangeViewHarness,
        ChangeViewHarnessProps {
            kind,
            draft,
            read,
            issues,
            status,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// The relation or link form drawn with the server's `message` on `field`.
fn linked_on_change(kind: ChangeFormKind, field: ChangeField, message: &str) -> bool {
    let html = change_view(
        kind,
        ChangeDraft::default(),
        ChangeRead::of(&screen_read()),
        vec![Issue {
            field,
            message: Msg::ServerSentence(message.into()),
        }],
        Some(FormStatus::Rejected(message.into())),
    );
    linked(&html, &field.id(base_of(kind)), message)
}

/// The field each relation or link form (in [`CHANGE_FORMS`] order) maps
/// `message` to.
fn change_fields(message: &str) -> [Option<ChangeField>; 6] {
    [
        RecordRelationSpec::server_field(message),
        CorrectRelationSpec::server_field(message),
        RetractRelationSpec::server_field(message),
        RecordLinkSpec::server_field(message),
        CorrectLinkSpec::server_field(message),
        RetractLinkSpec::server_field(message),
    ]
}

/// For each of the nine forms that maps `message` (the concept forms, then
/// the relation and link forms): whether it shows it on the field's control.
/// `None` where the form does not map it.
fn linked_per_form(message: &str) -> [Option<bool>; 9] {
    let concept = [
        CreateConceptSpec::server_field(message)
            .map(|field| linked_on(ConceptKind::Create, field, message)),
        AddMeaningSpec::server_field(message)
            .map(|field| linked_on(ConceptKind::Add, field, message)),
        CorrectMeaningSpec::server_field(message)
            .map(|field| linked_on(ConceptKind::Correct, field, message)),
    ];
    let change = change_fields(message);
    let mut found = [None; 9];
    found[..3].copy_from_slice(&concept);
    for (index, ((kind, _), field)) in CHANGE_FORMS.iter().zip(change).enumerate() {
        found[3 + index] = field.map(|field| linked_on_change(*kind, field, message));
    }
    found
}

/// Whether the server's `message` shows on every S-06 form that maps it, and
/// on at least one.
pub(crate) fn server_message_is_linked(message: &str) -> bool {
    let found = linked_per_form(message);
    found.iter().flatten().any(|linked| *linked) && found.iter().flatten().all(|linked| *linked)
}

/// A server sentence and the field each form puts it on: the concept forms
/// (creation, added meaning, correction) and the relation and link forms (in
/// [`CHANGE_FORMS`] order).
struct Mapping {
    message: &'static str,
    concept: [Option<ConceptField>; 3],
    change: [Option<ChangeField>; 6],
}

/// Every S-06 server sentence a form maps, written out form by form.
fn expected_mappings() -> Vec<Mapping> {
    use ChangeField::{Condition, Reason as ChangeReason, Target, To};
    use ConceptField::{Meaning, Reason, Sources, Term};
    let none = [None; 6];
    let row = |message, concept, change| Mapping {
        message,
        concept,
        change,
    };
    let term = [Some(Term), None, None];
    let meaning = [Some(Meaning), Some(Meaning), Some(Meaning)];
    let correction = [None, None, Some(Reason)];
    // The corrections and retractions draw the change reason, the records
    // and corrections the condition and the sources.
    let change_reason = [
        None,
        Some(ChangeReason),
        Some(ChangeReason),
        None,
        Some(ChangeReason),
        Some(ChangeReason),
    ];
    let condition = [
        Some(Condition),
        Some(Condition),
        None,
        Some(Condition),
        Some(Condition),
        None,
    ];
    let sources = [
        Some(ChangeField::Sources),
        Some(ChangeField::Sources),
        None,
        Some(ChangeField::Sources),
        Some(ChangeField::Sources),
        None,
    ];
    vec![
        row("Enter the term.", term, none),
        row(
            "Remove control characters and line breaks from the term.",
            term,
            none,
        ),
        row("Keep the term to 120 characters or fewer.", term, none),
        row("Enter the meaning.", meaning, none),
        row("Remove control characters from the meaning.", meaning, none),
        row(
            "Keep the meaning to 4000 characters or fewer.",
            meaning,
            none,
        ),
        row("Enter why the meaning is corrected.", correction, none),
        row(
            "Remove control characters from the reason.",
            correction,
            change_reason,
        ),
        row(
            "Keep the reason to 1000 characters or fewer.",
            correction,
            change_reason,
        ),
        row("Enter why this is changed.", [None; 3], change_reason),
        row("Enter the condition.", [None; 3], condition),
        row(
            "Remove control characters from the condition.",
            [None; 3],
            condition,
        ),
        row(
            "Keep the condition to 4000 characters or fewer.",
            [None; 3],
            condition,
        ),
        row(
            "Choose at most 10 sources.",
            [Some(Sources), Some(Sources), Some(Sources)],
            sources,
        ),
        row(
            "Choose each source only once.",
            [Some(Sources), Some(Sources), Some(Sources)],
            sources,
        ),
        row(
            "The selected source is unavailable.",
            [Some(Sources), Some(Sources), Some(Sources)],
            sources,
        ),
        row(
            "The selected target is unavailable.",
            [None; 3],
            [None, None, None, Some(Target), Some(Target), None],
        ),
        row(
            "A meaning cannot be related to itself.",
            [None; 3],
            [Some(To), Some(To), None, None, None, None],
        ),
    ]
}

/// The table's S-06 rows, written out in its order: a reason sentence once
/// for a meaning's correction and once for a relation's or link's change.
fn expected_rows() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Enter the term.", crate::machine_text::CONCEPT_TERM),
        (
            "Remove control characters and line breaks from the term.",
            crate::machine_text::CONCEPT_TERM,
        ),
        (
            "Keep the term to 120 characters or fewer.",
            crate::machine_text::CONCEPT_TERM,
        ),
        ("Enter the meaning.", crate::machine_text::CONCEPT_MEANING),
        (
            "Remove control characters from the meaning.",
            crate::machine_text::CONCEPT_MEANING,
        ),
        (
            "Keep the meaning to 4000 characters or fewer.",
            crate::machine_text::CONCEPT_MEANING,
        ),
        (
            "Enter why the meaning is corrected.",
            crate::machine_text::CONCEPT_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::CONCEPT_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::CONCEPT_REASON,
        ),
        (
            "Enter why this is changed.",
            crate::machine_text::CONCEPT_CHANGE_REASON,
        ),
        (
            "Remove control characters from the reason.",
            crate::machine_text::CONCEPT_CHANGE_REASON,
        ),
        (
            "Keep the reason to 1000 characters or fewer.",
            crate::machine_text::CONCEPT_CHANGE_REASON,
        ),
        (
            "Enter the condition.",
            crate::machine_text::CONCEPT_CONDITION,
        ),
        (
            "Remove control characters from the condition.",
            crate::machine_text::CONCEPT_CONDITION,
        ),
        (
            "Keep the condition to 4000 characters or fewer.",
            crate::machine_text::CONCEPT_CONDITION,
        ),
        (
            "Choose at most 10 sources.",
            crate::machine_text::CONCEPT_SOURCES,
        ),
        (
            "Choose each source only once.",
            crate::machine_text::CONCEPT_SOURCES,
        ),
        (
            "The selected source is unavailable.",
            crate::machine_text::CONCEPT_SOURCES,
        ),
        (
            "The selected target is unavailable.",
            crate::machine_text::CONCEPT_LINKED_TARGET,
        ),
        (
            "A meaning cannot be related to itself.",
            crate::machine_text::CONCEPT_TO,
        ),
    ]
}

#[test]
fn every_s06_server_sentence_has_its_explicit_form_and_field() {
    assert_eq!(
        CONCEPT_SOURCE_UNAVAILABLE,
        "The selected source is unavailable."
    );
    assert_eq!(
        CONCEPT_TARGET_UNAVAILABLE,
        "The selected target is unavailable."
    );
    for Mapping {
        message,
        concept,
        change,
    } in expected_mappings()
    {
        assert_eq!(
            [
                CreateConceptSpec::server_field(message),
                AddMeaningSpec::server_field(message),
                CorrectMeaningSpec::server_field(message),
            ],
            concept,
            "concept forms: {message}"
        );
        assert_eq!(
            change_fields(message),
            change,
            "relation and link forms: {message}"
        );
        // And the drawn control of each mapping form shows it.
        let mut drawn = [None; 9];
        for (index, field) in concept.iter().enumerate() {
            drawn[index] = field.map(|_| true);
        }
        for (index, field) in change.iter().enumerate() {
            drawn[3 + index] = field.map(|_| true);
        }
        assert_eq!(linked_per_form(message), drawn, "{message}");
    }
    // The table's S-06 rows are exactly these, no more and no fewer.
    let names = [
        crate::machine_text::CONCEPT_TERM,
        crate::machine_text::CONCEPT_MEANING,
        crate::machine_text::CONCEPT_REASON,
        crate::machine_text::CONCEPT_SOURCES,
        crate::machine_text::CONCEPT_FROM,
        crate::machine_text::CONCEPT_RELATION_TYPE,
        crate::machine_text::CONCEPT_TO,
        crate::machine_text::CONCEPT_CONDITION,
        crate::machine_text::CONCEPT_LINKED_TARGET,
        crate::machine_text::CONCEPT_CHANGE_REASON,
    ];
    let rows: Vec<(&str, &str)> = crate::machine_text::SERVER_FIELD_ERRORS
        .iter()
        .filter(|(_, name)| names.contains(name))
        .copied()
        .collect();
    assert_eq!(rows, expected_rows());
    // No other sentence of the table is mapped by any of the nine forms (the
    // S-02 change reason among them: its name is not this screen's).
    let mapped: Vec<&str> = expected_mappings().iter().map(|row| row.message).collect();
    for (message, _) in crate::machine_text::SERVER_FIELD_ERRORS {
        if mapped.contains(message) {
            continue;
        }
        assert_eq!(linked_per_form(message), [None; 9], "{message}");
    }
    assert!(crate::machine_text::SERVER_FIELD_ERRORS
        .contains(&("A change reason is required", "Change reason")));
    // Negative controls: sentences that are not exactly the server's are tied
    // to nothing, and the check finds a control without the sentence.
    for near in [
        "Enter the term",
        "Choose at most 11 sources.",
        "The selected target or source is unavailable.",
        "The selected target is unavailable",
        "Enter why this is changed",
        "A meaning cannot be related to itself",
        "A change reason is required",
        "Choose a meaning.",
        "Reason is required",
    ] {
        assert_eq!(linked_per_form(near), [None; 9], "{near}");
        assert!(!server_message_is_linked(near), "{near}");
    }
    let without = view(shown(
        ConceptKind::Create,
        ConceptDraft::default(),
        Candidates::of(&account_read()),
    ));
    assert!(!linked(&without, "create-concept-term", "Enter the term."));
    let without = change_view(
        ChangeFormKind::RecordLink,
        ChangeDraft::default(),
        ChangeRead::of(&screen_read()),
        vec![],
        None,
    );
    assert!(!linked(
        &without,
        "record-link-target",
        "The selected target is unavailable."
    ));
}

// ── The relation and link rules ────────────────────────────────────────────

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn claim(handle: u64, version: u64) -> LinkTargetChoiceWire {
    LinkTargetChoiceWire {
        kind: LinkTargetKindWire::Claim,
        handle,
        version,
    }
}

fn change_found(issues: Issues<ChangeField>) -> Vec<(ChangeField, Msg)> {
    issues
        .into_vec()
        .into_iter()
        .map(|issue| (issue.field, issue.message))
        .collect()
}

/// A relation from meaning 1 (v2) that depends on meaning 3 (v1).
fn relating() -> ChangeDraft {
    ChangeDraft {
        from: Some(end(1, 1, 2)),
        relation_type: Some(RelationTypeWire::DependsOn),
        to: Some(end(2, 3, 1)),
        ..ChangeDraft::default()
    }
}

/// Eleven statements chosen: one too many.
fn too_many() -> SourcePick {
    SourcePick {
        snapshot: 4,
        chosen: picking(11).sources.chosen,
    }
}

#[test]
fn a_relation_reports_its_three_choices_at_once_and_self_relation_on_to() {
    use ChangeField::{Condition, From, Reason, RelationType, Sources, To};
    // Nothing chosen: all three, in screen order, with the server's
    // sentences, none stopping the others.
    assert_eq!(
        change_found(RecordRelationSpec::validate(&ChangeDraft::default())),
        [
            (From, Msg::ChooseMeaning),
            (RelationType, Msg::ChooseRelationType),
            (To, Msg::ChooseMeaning),
        ]
    );
    assert!(RecordRelationSpec::validate(&relating()).is_empty());
    // The same meaning on both ends, at any version, is the second end's
    // problem.
    for to in [end(1, 1, 2), end(1, 1, 1)] {
        let draft = ChangeDraft {
            to: Some(to),
            ..relating()
        };
        assert_eq!(
            change_found(RecordRelationSpec::validate(&draft)),
            [(To, Msg::MeaningSelfRelation)]
        );
    }
    // The condition is checked raw for control characters, then for its
    // length in characters of the trimmed text; an empty one is none.
    for raw in ["\tIf x", "If x\u{7}", "\u{1b}"] {
        let draft = ChangeDraft {
            condition: raw.into(),
            ..relating()
        };
        assert_eq!(
            change_found(RecordRelationSpec::validate(&draft)),
            [(Condition, Msg::ConditionControl)],
            "{raw:?}"
        );
    }
    let condition = |text: String| ChangeDraft {
        condition: text,
        ..relating()
    };
    assert!(RecordRelationSpec::validate(&condition("é".repeat(4000))).is_empty());
    assert!(
        RecordRelationSpec::validate(&condition(format!("  {}\n ", "é".repeat(4000)))).is_empty()
    );
    assert_eq!(
        change_found(RecordRelationSpec::validate(&condition("é".repeat(4001)))),
        [(Condition, Msg::ConditionTooLong)]
    );
    let blank = condition("  \n ".into());
    assert!(RecordRelationSpec::validate(&blank).is_empty());
    assert_eq!(record_relation_request(topic(), &blank).condition, "");
    // Everything a correction can get wrong, at once and in screen order.
    let wrong = ChangeDraft {
        to: Some(end(1, 1, 1)),
        relation_type: None,
        condition: "\u{7}".into(),
        sources: too_many(),
        ..relating()
    };
    assert_eq!(
        change_found(CorrectRelationSpec::validate(&wrong)),
        [
            (RelationType, Msg::ChooseRelationType),
            (To, Msg::MeaningSelfRelation),
            (Condition, Msg::ConditionControl),
            (Reason, Msg::ConceptChangeReasonRequired),
            (Sources, Msg::TooManySources),
        ]
    );
    // A submit finds them all, counts them, focuses the first and sends
    // nothing; choosing the first end again clears what no longer applies.
    let ctx = ChangeCtx::record(ChangeRead::of(&screen_read()));
    let mut model = FormModel::<RecordRelationSpec>::default();
    model.pin(&ctx);
    assert_eq!(model.submit(topic()), Submission::Invalid(From));
    assert_eq!(model.status, Some(FormStatus::Invalid(3)));
    assert_eq!(model.retry.request, None);
    model.edit(ChangeEdit::From("1-1-2".into()));
    model.edit(ChangeEdit::To("1-1-2".into()));
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.submit(topic()), Submission::Invalid(RelationType));
    assert_eq!(
        change_found(model.issues.clone()),
        [
            (RelationType, Msg::ChooseRelationType),
            (To, Msg::MeaningSelfRelation),
        ]
    );
    model.edit(ChangeEdit::To("2-3-1".into()));
    assert_eq!(
        change_found(model.issues.clone()),
        [(RelationType, Msg::ChooseRelationType)]
    );
    // The words are the server's.
    for (msg, sentence) in [
        (Msg::ChooseMeaning, "Choose a meaning."),
        (Msg::ChooseRelationType, "Choose a relation type."),
        (
            Msg::MeaningSelfRelation,
            "A meaning cannot be related to itself.",
        ),
        (
            Msg::ConditionControl,
            "Remove control characters from the condition.",
        ),
        (
            Msg::ConditionTooLong,
            "Keep the condition to 4000 characters or fewer.",
        ),
    ] {
        assert_eq!(en().get(msg), sentence);
    }
}

#[test]
fn a_link_reports_meaning_and_target_at_once() {
    use ChangeField::{Condition, From, Reason, Sources, Target};
    assert_eq!(
        change_found(RecordLinkSpec::validate(&ChangeDraft::default())),
        [(From, Msg::ChooseMeaning), (Target, Msg::ChooseTarget)]
    );
    let linking = ChangeDraft {
        from: Some(end(1, 1, 2)),
        target: Some(claim(2, 3)),
        ..ChangeDraft::default()
    };
    assert!(RecordLinkSpec::validate(&linking).is_empty());
    // A correction also needs its reason; every problem at once.
    let wrong = ChangeDraft {
        condition: "If\u{7}".into(),
        sources: too_many(),
        ..ChangeDraft::default()
    };
    assert_eq!(
        change_found(CorrectLinkSpec::validate(&wrong)),
        [
            (From, Msg::ChooseMeaning),
            (Target, Msg::ChooseTarget),
            (Condition, Msg::ConditionControl),
            (Reason, Msg::ConceptChangeReasonRequired),
            (Sources, Msg::TooManySources),
        ]
    );
    let corrected = ChangeDraft {
        reason: "Clarified".into(),
        ..linking.clone()
    };
    assert!(CorrectLinkSpec::validate(&corrected).is_empty());
    // A link is no relation: the same meaning as a target is not a thing.
    let ctx = ChangeCtx::record(ChangeRead::of(&screen_read()));
    let mut model = FormModel::<RecordLinkSpec>::default();
    model.pin(&ctx);
    assert_eq!(model.submit(topic()), Submission::Invalid(From));
    assert_eq!(model.status, Some(FormStatus::Invalid(2)));
    assert_eq!(model.retry.request, None);
    // A target that is no option of the read is no choice.
    model.edit(ChangeEdit::Target("bogus-1-1".into()));
    assert_eq!(model.shown(&ctx).target, None);
    model.edit(ChangeEdit::Target("claim-2-3".into()));
    assert_eq!(model.shown(&ctx).target, Some(claim(2, 3)));
    assert_eq!(en().get(Msg::ChooseTarget), "Choose a target.");
}

#[test]
fn a_retraction_requires_a_reason() {
    let too_long = "é".repeat(1001);
    for (reason, message, sentence) in [
        (
            "",
            Msg::ConceptChangeReasonRequired,
            "Enter why this is changed.",
        ),
        (
            "   ",
            Msg::ConceptChangeReasonRequired,
            "Enter why this is changed.",
        ),
        (
            "Why\u{7}",
            Msg::ChangeReasonControl,
            "Remove control characters from the reason.",
        ),
        (
            too_long.as_str(),
            Msg::ChangeReasonTooLong,
            "Keep the reason to 1000 characters or fewer.",
        ),
    ] {
        let draft = ChangeDraft {
            reason: reason.into(),
            ..ChangeDraft::default()
        };
        for found in [
            RetractRelationSpec::validate(&draft),
            RetractLinkSpec::validate(&draft),
        ] {
            assert_eq!(
                change_found(found),
                [(ChangeField::Reason, message.clone())],
                "{reason:?}"
            );
        }
        assert_eq!(en().get(message), sentence);
    }
    // A retraction records only its reason: nothing chosen is no problem.
    let draft = ChangeDraft {
        reason: "  Recorded by mistake\n".into(),
        row: Row {
            number: 2,
            version: 1,
        },
        ..ChangeDraft::default()
    };
    assert!(RetractRelationSpec::validate(&draft).is_empty());
    assert!(RetractLinkSpec::validate(&ChangeDraft {
        reason: "é".repeat(1000),
        ..ChangeDraft::default()
    })
    .is_empty());
    let request = retract_relation_request(topic(), &draft);
    assert_eq!(
        (request.relation, request.version, request.reason.as_str()),
        (2, 1, "Recorded by mistake")
    );
    // A submit of an empty reason focuses it and sends nothing.
    let read = screen_read();
    let mut model = FormModel::<RetractRelationSpec>::default();
    model.pin(&relation_ctx(&read, 0));
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(ChangeField::Reason)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(model.retry.request, None);
    let html = change_view(
        ChangeFormKind::RetractRelation,
        model.shown(&relation_ctx(&read, 0)),
        ChangeRead::of(&read),
        model.issues.clone().into_vec(),
        model.status.clone(),
    );
    assert!(
        html.contains("<p id=\"retract-relation-1-reason-error\" class=\"input-control__error\">Enter why this is changed.</p>"),
        "{html}"
    );
    // It draws only its reason and who will see it.
    for absent in [
        "retract-relation-1-from",
        "retract-relation-1-condition",
        "<legend",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert!(
        html.contains("This change reason will be visible to all current topic members."),
        "{html}"
    );
}

// ── What a relation or link form starts from and what pins it ──────────────

#[test]
fn a_correction_starts_from_the_current_relation_and_condition() {
    let read = screen_read();
    let relation = relation_ctx(&read, 0);
    // The current version's ends, type, condition (as editable text) and
    // still selectable sources; an empty reason; the version it corrects.
    assert_eq!(
        relation_initial(&relation),
        ChangeDraft {
            row: Row {
                number: 1,
                version: 2
            },
            from: Some(end(1, 1, 2)),
            relation_type: Some(RelationTypeWire::DependsOn),
            to: Some(end(2, 3, 1)),
            target: None,
            condition: "If invoices are monthly".into(),
            reason: String::new(),
            sources: SourcePick {
                snapshot: 4,
                chosen: BTreeSet::from([
                    Pick::Material {
                        handle: 1,
                        version: 1
                    },
                    Pick::Statement {
                        number: 3,
                        version: 1
                    },
                ]),
            },
            pins: ReadPins {
                target: 12,
                link: 11,
                links: Rc::from([1, 2]),
            },
        }
    );
    // An end at a meaning version that moved on is not offered again; no
    // condition starts empty.
    let earlier = ChangeCtx {
        relation: Some(Rc::new(read.relations[0].previous[0].clone())),
        ..relation.clone()
    };
    let initial = relation_initial(&earlier);
    assert_eq!(
        (
            initial.from,
            initial.relation_type,
            initial.to,
            initial.condition.as_str()
        ),
        (
            None,
            Some(RelationTypeWire::RelatedTo),
            Some(end(1, 2, 1)),
            ""
        )
    );
    // A link's: the meaning, the target while it is a candidate at the
    // version it was linked at (claim 2 moved on; statement 4 did not), the
    // condition and the still selectable sources.
    let claim_link = link_initial(&link_ctx(&read, 0));
    assert_eq!(
        (
            claim_link.from,
            claim_link.target,
            claim_link.condition.as_str(),
            claim_link.sources.chosen.len()
        ),
        (Some(end(1, 1, 2)), None, "If billing stays monthly", 1)
    );
    let statement_link = link_initial(&link_ctx(&read, 1));
    assert_eq!(
        (statement_link.from, statement_link.target),
        (
            Some(end(2, 3, 1)),
            Some(LinkTargetChoiceWire {
                kind: LinkTargetKindWire::Statement,
                handle: 4,
                version: 1
            })
        )
    );
    // As drawn: the starting choices are selected, the chosen target's
    // version shown; a record form starts with nothing chosen and no target
    // version.
    let html = change_view(
        ChangeFormKind::CorrectRelation,
        relation_initial(&relation),
        relation.read.clone(),
        vec![],
        None,
    );
    assert_in_order(
        &html,
        &[
            "From meaning",
            "Relation type",
            "To meaning",
            "Condition (optional)",
            "value=\"If invoices are monthly\"",
            "Change reason",
            "Sources</legend>",
            "This relation, condition and change reason will be visible to all current topic members.",
            "Correct relation</button>",
        ],
    );
    assert_eq!(html.matches("checked").count(), 2, "{html}");
    let link = link_ctx(&read, 1);
    let html = change_view(
        ChangeFormKind::CorrectLink,
        link_initial(&link),
        link.read.clone(),
        vec![],
        None,
    );
    assert_in_order(
        &html,
        &[
            "From meaning",
            "Linked target",
            "<dl id=\"correct-link-1-target-version\" class=\"facts\"><dt>Target version</dt><dd>1</dd></dl>",
            "Condition (optional)",
            "Change reason",
        ],
    );
    let html = change_view(
        ChangeFormKind::RecordLink,
        ChangeDraft::default(),
        link.read.clone(),
        vec![],
        None,
    );
    assert!(!html.contains("Target version"), "{html}");
    assert!(!html.contains("Change reason"), "{html}");
    // The target options name kind, text and version (and a claim's state
    // and condition as the read gives them); the value is the exact choice.
    assert_eq!(
        target_options(en(), &read.target_candidates),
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
                "statement-4-1".to_owned(),
                "Client statement 4: We bill monthly · version 1".to_owned()
            ),
        ]
    );
    assert_eq!(
        end_options(en(), &read.concepts)[0],
        (
            "1-1-2".to_owned(),
            "Concept 1 “Account” · meaning 1 · version 2".to_owned()
        )
    );
}

/// The `select` of the control `id` in `html`.
fn select_of<'a>(html: &'a str, id: &str) -> &'a str {
    between(html, &format!("id=\"{id}\""), "</select>")
}

#[test]
fn a_pinned_choice_a_later_read_drops_stays_selected_and_is_sent_as_pinned() {
    let read = screen_read();
    let first = relation_ctx(&read, 0);
    let mut model = FormModel::<CorrectRelationSpec>::default();
    model.edit_pinned(&first, ChangeEdit::Reason("Clarified".into()));
    let pinned = model.shown(&first);
    // Positive control: under the read it was drafted against, the choice is
    // offered under its own label.
    let html = change_view(
        ChangeFormKind::CorrectRelation,
        pinned.clone(),
        first.read.clone(),
        vec![],
        None,
    );
    let from = select_of(&html, "correct-relation-1-from");
    assert!(
        !from.contains("Chosen earlier, no longer offered"),
        "{from}"
    );
    // A later read: meaning 1 moved on to version 3 under another candidate
    // snapshot. The draft does not follow it.
    let mut later = read.clone();
    later.concepts[0].meanings[0].current.version = 3;
    later.candidate_snapshot = 9;
    let next = relation_ctx(&later, 0);
    assert_eq!(model.shown(&next), pinned);
    let html = change_view(
        ChangeFormKind::CorrectRelation,
        model.shown(&next),
        next.read.clone(),
        vec![],
        None,
    );
    let from = select_of(&html, "correct-relation-1-from");
    assert_in_order(
        from,
        &[
            "<option value=\"\"",
            "<option value=\"1-1-2\" selected",
            ">Chosen earlier, no longer offered</option>",
            "<option value=\"1-1-3\"",
        ],
    );
    assert!(!from.contains("version 2</option>"), "{from}");
    // Sent as pinned: the server refuses a stale pin as a conflict.
    model.pin(&next);
    let request = sent(model.submit(topic()));
    assert_eq!(
        (
            request.from,
            request.version,
            request.candidate_snapshot,
            request.reason.as_str()
        ),
        (end(1, 1, 2), 2, 4, "Clarified")
    );
    // A link's chosen target the later read no longer offers stays chosen
    // the same way, under the target snapshot it was chosen in.
    let mut model = FormModel::<RecordLinkSpec>::default();
    let record = ChangeCtx::record(ChangeRead::of(&read));
    model.edit_pinned(&record, ChangeEdit::From("1-1-2".into()));
    model.edit_pinned(&record, ChangeEdit::Target("claim-2-3".into()));
    let mut gone = read.clone();
    gone.target_candidates.remove(0);
    gone.target_snapshot = 99;
    let next = ChangeCtx::record(ChangeRead::of(&gone));
    let html = change_view(
        ChangeFormKind::RecordLink,
        model.shown(&next),
        next.read.clone(),
        vec![],
        None,
    );
    let target = select_of(&html, "record-link-target");
    assert_in_order(
        target,
        &[
            "<option value=\"claim-2-3\" selected",
            ">Chosen earlier, no longer offered</option>",
            "<option value=\"decision-0-2\"",
        ],
    );
    assert!(!target.contains("Invoices are monthly"), "{target}");
    model.pin(&next);
    let request = sent(model.submit(topic()));
    assert_eq!(
        (request.wire.target, request.wire.target_snapshot),
        (claim(2, 3), 12)
    );
    // And the links the read it was drafted against held, for its landing.
    assert_eq!(&*request.known, &[1, 2]);
}

#[test]
fn link_requests_carry_the_pinned_target_and_link_snapshots() {
    let read = screen_read();
    let ctx = link_ctx(&read, 0);
    let mut model = FormModel::<CorrectLinkSpec>::default();
    model.edit_pinned(&ctx, ChangeEdit::Target("claim-2-3".into()));
    model.edit_pinned(&ctx, ChangeEdit::Condition("  If x \n".into()));
    model.edit_pinned(&ctx, ChangeEdit::Reason("Because".into()));
    // A later read numbers the links and targets under other snapshots.
    let mut later = read.clone();
    later.target_snapshot = 99;
    later.link_snapshot = 98;
    later.links[0].current.version = 2;
    let next = link_ctx(&later, 0);
    model.pin(&next);
    let request = sent(model.submit(topic()));
    assert_eq!(
        request,
        CorrectLinkWire {
            command_id: request.command_id,
            topic_id: topic(),
            link: 1,
            link_snapshot: 11,
            version: 1,
            meaning: end(1, 1, 2),
            target: claim(2, 3),
            target_snapshot: 12,
            condition: "If x".into(),
            reason: "Because".into(),
            candidate_snapshot: 4,
            sources: vec![ConceptSourceChoiceWire {
                kind: ConceptSourceKindWire::Material,
                handle: 1,
                version: 1
            }],
        }
    );
    assert_ne!(request.command_id, Uuid::nil());
    // A record carries the target snapshot, a retraction the link snapshot.
    let drafted = ChangeDraft {
        row: Row {
            number: 2,
            version: 1,
        },
        from: Some(end(2, 3, 1)),
        target: Some(claim(2, 3)),
        reason: "Gone".into(),
        pins: ReadPins {
            target: 12,
            link: 11,
            links: Rc::from([1, 2]),
        },
        ..ChangeDraft::default()
    };
    let record = record_link_request(topic(), &drafted);
    assert_eq!(
        (
            record.wire.meaning,
            record.wire.target,
            record.wire.target_snapshot,
            record.wire.condition.as_str()
        ),
        (end(2, 3, 1), claim(2, 3), 12, "")
    );
    let retract = retract_link_request(topic(), &drafted);
    assert_eq!(
        (
            retract.link,
            retract.link_snapshot,
            retract.version,
            retract.reason.as_str()
        ),
        (2, 11, 1, "Gone")
    );
    // A relation's requests carry its ends exactly as chosen (a stale end
    // goes to the server, which answers with a conflict) and its version.
    let relation = ChangeDraft {
        row: Row {
            number: 1,
            version: 2,
        },
        from: Some(end(1, 1, 1)),
        relation_type: Some(RelationTypeWire::Disputes),
        to: Some(end(2, 3, 1)),
        reason: "Why".into(),
        sources: SourcePick {
            snapshot: 4,
            chosen: BTreeSet::new(),
        },
        ..ChangeDraft::default()
    };
    let stale = record_relation_request(topic(), &relation);
    assert_eq!(
        (stale.from, stale.relation_type, stale.candidate_snapshot),
        (end(1, 1, 1), RelationTypeWire::Disputes, 4)
    );
    let corrected = correct_relation_request(topic(), &relation);
    assert_eq!(
        (
            corrected.relation,
            corrected.version,
            corrected.reason.as_str()
        ),
        (1, 2, "Why")
    );
    // The wire contract's exact key set: numbers and snapshots, no record
    // identifier but the command's and the topic's.
    let json = serde_json::to_string(&request).expect("serializes");
    for key in [
        "command_id",
        "topic_id",
        "link",
        "link_snapshot",
        "version",
        "meaning",
        "target",
        "target_snapshot",
        "condition",
        "reason",
        "candidate_snapshot",
        "sources",
    ] {
        assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
    }
    let without_ids = json
        .replace(&request.command_id.to_string(), "")
        .replace(&topic().to_string(), "");
    assert!(!has_uuid(&without_ids), "{without_ids}");
    // A confirmed request lands on the row it made or changed.
    let receipt = LinkResultWire {
        version: 2,
        cursor: "c".into(),
    };
    assert_eq!(
        request.landing(&receipt),
        Some(Landing::LinkChanged {
            link: 1,
            version: 2
        })
    );
    assert_eq!(
        record.landing(&receipt),
        Some(Landing::LinkRecorded {
            meaning: end(2, 3, 1),
            target: claim(2, 3),
            target_snapshot: 12,
            known: Rc::from([1, 2]),
        })
    );
    assert_eq!(
        retract.landing(&receipt),
        Some(Landing::LinkRetracted { link: 2 })
    );
    let numbered = RelationResultWire {
        relation: 5,
        version: 3,
        cursor: "c".into(),
    };
    assert_eq!(
        stale.landing(&numbered),
        Some(Landing::ConceptRelation {
            relation: 5,
            version: 3
        })
    );
    assert_eq!(
        corrected.landing(&numbered),
        Some(Landing::ConceptRelation {
            relation: 1,
            version: 3
        })
    );
    assert_eq!(
        retract_relation_request(topic(), &relation).landing(&numbered),
        Some(Landing::RelationRetracted { relation: 1 })
    );
}

// ── A changed input while an outcome is unknown ────────────────────────────

/// Sends the relation or link form once with `typed` under `ctx` and loses
/// the answer; then each change sends nothing and says the input changed,
/// and restoring it sends the retained request again, byte for byte.
fn unconfirmed_changes<S>(
    ctx: &ChangeCtx,
    typed: &[ChangeEdit],
    changes: &[(ChangeEdit, ChangeEdit)],
) where
    S: FormSpec<Draft = ChangeDraft, Edit = ChangeEdit, Ctx = ChangeCtx>,
{
    let mut model = FormModel::<S>::default();
    for edit in typed {
        model.edit_pinned(ctx, edit.clone());
    }
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let _ = model.settle(generation, Err(lost()));
    assert_eq!(model.status, Some(FormStatus::Unknown));
    for (change, restore) in changes {
        model.edit_pinned(ctx, change.clone());
        assert_eq!(model.submit(topic()), Submission::Edited, "{change:?}");
        assert_eq!(
            model.status,
            Some(FormStatus::UnconfirmedEdited),
            "{change:?}"
        );
        assert!(!model.retry.pending, "{change:?}: nothing is sent");
        model.edit_pinned(ctx, restore.clone());
        let again = sent(model.submit(topic()));
        assert_eq!(again, first, "{change:?}");
        let generation = model.generation;
        let _ = model.settle(generation, Err(lost()));
    }
}

/// A text changed only by a refused tab at its end (trimming would hide
/// it), and the same text emptied.
fn text_changes(field: fn(String) -> ChangeEdit, value: &str) -> [(ChangeEdit, ChangeEdit); 2] {
    [
        (field(format!("{value}\t")), field(value.to_owned())),
        (field(String::new()), field(value.to_owned())),
    ]
}

#[test]
fn a_cleared_selection_after_an_unknown_outcome_is_not_sent_until_restored() {
    use ChangeEdit::{From, RelationType, Target, To};
    let read = screen_read();
    let record = ChangeCtx::record(ChangeRead::of(&read));
    // The placeholder is no choice: a missing relation type, end or target is
    // never taken for the one that was sent.
    let relation = [
        From("1-1-2".into()),
        RelationType("depends_on".into()),
        To("2-3-1".into()),
    ];
    let cleared_relation = [
        (
            RelationType(String::new()),
            RelationType("depends_on".into()),
        ),
        (From(String::new()), From("1-1-2".into())),
        (To(String::new()), To("2-3-1".into())),
    ];
    unconfirmed_changes::<RecordRelationSpec>(&record, &relation, &cleared_relation);
    let mut correcting = relation.to_vec();
    correcting.push(ChangeEdit::Reason("Clarified".into()));
    unconfirmed_changes::<CorrectRelationSpec>(
        &relation_ctx(&read, 0),
        &correcting,
        &cleared_relation,
    );
    let link = [From("1-1-2".into()), Target("claim-2-3".into())];
    let cleared_link = [
        (Target(String::new()), Target("claim-2-3".into())),
        (From(String::new()), From("1-1-2".into())),
    ];
    unconfirmed_changes::<RecordLinkSpec>(&record, &link, &cleared_link);
    let mut correcting = link.to_vec();
    correcting.push(ChangeEdit::Reason("Clarified".into()));
    unconfirmed_changes::<CorrectLinkSpec>(&link_ctx(&read, 0), &correcting, &cleared_link);
}

#[test]
fn a_changed_condition_reason_or_source_after_an_unknown_outcome_is_not_sent_until_restored() {
    use ChangeEdit::{Condition, From, Reason, RelationType, Source, Target, To};
    let read = screen_read();
    let record = ChangeCtx::record(ChangeRead::of(&read));
    let material = Pick::Material {
        handle: 1,
        version: 1,
    };
    let source = [(Source(material, false), Source(material, true))];
    let relation = [
        From("1-1-2".into()),
        RelationType("depends_on".into()),
        To("2-3-1".into()),
        Condition("If billing stays monthly".into()),
        Source(material, true),
    ];
    let mut changes = text_changes(Condition, "If billing stays monthly").to_vec();
    changes.extend(source.clone());
    unconfirmed_changes::<RecordRelationSpec>(&record, &relation, &changes);
    let link = [
        From("1-1-2".into()),
        Target("claim-2-3".into()),
        Condition("If billing stays monthly".into()),
        Source(material, true),
    ];
    unconfirmed_changes::<RecordLinkSpec>(&record, &link, &changes);
    // A correction's change reason too.
    let mut corrections = changes.clone();
    corrections.extend(text_changes(Reason, "Clarified"));
    let mut correcting = relation.to_vec();
    correcting.push(Reason("Clarified".into()));
    unconfirmed_changes::<CorrectRelationSpec>(&relation_ctx(&read, 0), &correcting, &corrections);
    let mut correcting = link.to_vec();
    correcting.push(Reason("Clarified".into()));
    unconfirmed_changes::<CorrectLinkSpec>(&link_ctx(&read, 0), &correcting, &corrections);
    // A retraction has its reason only.
    let reason = text_changes(Reason, "No longer holds");
    let typed = [Reason("No longer holds".into())];
    unconfirmed_changes::<RetractRelationSpec>(&relation_ctx(&read, 0), &typed, &reason);
    unconfirmed_changes::<RetractLinkSpec>(&link_ctx(&read, 0), &typed, &reason);
}

// ── An unconfirmed retraction ──────────────────────────────────────────────

/// The read the row forms are drawn from.
#[derive(Clone, Copy)]
struct Reading(Signal<ConceptsWire>);

/// Relation 1's and link 1's correction and retraction forms on the frame's
/// state, drawn from the read in [`Reading`].
#[component]
fn RowFormsHarness() -> Element {
    let probe = use_context::<FrameProbe>();
    let reading = use_context::<Reading>().0;
    let frame =
        crate::test_support::provide_frame_with(&fixtures::topic_data(vec![]), None, None, None);
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(frame.concept_forms));
    });
    let data = Rc::new(reading());
    let read = ChangeRead::of(&data);
    rsx! {
        RelationForms {
            topic_id: topic(),
            relation: data.relations[0].clone(),
            read: read.clone(),
            reads: concept_reads(data.clone()),
            reload_generation: 0,
        }
        LinkForms {
            topic_id: topic(),
            link: data.links[0].clone(),
            read,
            reads: concept_reads(data.clone()),
            reload_generation: 0,
        }
    }
}

#[test]
fn an_unconfirmed_retraction_stays_offered_after_the_read_shows_it_retracted() {
    let read = screen_read();
    let mut dom = VirtualDom::new(RowFormsHarness);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    let reading = dom.in_scope(ScopeId::ROOT, || Reading(Signal::new(read.clone())));
    dom.provide_root_context(reading);
    dom.rebuild_in_place();
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let html = dioxus_ssr::render(&dom);
    for offered in [
        "correct-relation-1-toggle",
        "retract-relation-1-toggle",
        "retract-link-1-toggle",
    ] {
        assert!(
            html.contains(&format!("id=\"{offered}\"")),
            "{offered}: {html}"
        );
    }
    // The member retracts relation 1 and link 1; both answers are lost.
    let (relation, link) = dom.in_runtime(|| {
        (
            forms.retract_relation.slot(number_key(1)),
            forms.retract_link.slot(number_key(1)),
        )
    });
    let (first_relation, first_link) = dom.in_runtime(|| {
        let (mut model, mut open) = (relation.model, relation.on_demand);
        open.write().opened();
        model.write().edit_pinned(
            &relation_ctx(&read, 0),
            ChangeEdit::Reason("Mistake".into()),
        );
        let first_relation = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        let (mut model, mut open) = (link.model, link.on_demand);
        open.write().opened();
        model
            .write()
            .edit_pinned(&link_ctx(&read, 0), ChangeEdit::Reason("Mistake".into()));
        let first_link = sent(model.write().submit(topic()));
        let generation = model.peek().generation;
        let _ = model.write().settle(generation, Err(lost()));
        (first_relation, first_link)
    });
    // Both were recorded: the next read shows them retracted.
    let mut retracted = read.clone();
    let retraction = RetractionWire {
        version: 2,
        recorded_by: "owner".into(),
        reason: "Mistake".into(),
    };
    retracted.relations[0].retracted = Some(retraction.clone());
    retracted.links[0].retracted = Some(RetractionWire {
        version: 1,
        ..retraction
    });
    dom.in_runtime(|| {
        let mut reading = reading.0;
        reading.set(retracted.clone());
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    let unknown = en().get(Msg::FormUnknown).into_owned();
    for base in ["retract-relation-1", "retract-link-1"] {
        // The opening button, the open form and its unknown line stay.
        let opener = between(&html, &format!("id=\"{base}-toggle\""), ">");
        assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
        let status = between(&html, &format!("id=\"{base}-status\""), "</p>");
        assert!(status.contains(&unknown), "{status}");
    }
    // Positive control: the settled corrections are no longer offered.
    for gone in ["correct-relation-1-toggle", "correct-link-1-toggle"] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    // The same submit sends the same request; its confirmation removes the
    // opening button and keeps the success sentence.
    dom.in_runtime(|| {
        let mut model = relation.model;
        model.write().pin(&relation_ctx(&retracted, 0));
        assert_eq!(sent(model.write().submit(topic())), first_relation);
        let generation = model.peek().generation;
        let receipt = RelationResultWire {
            relation: 1,
            version: 1,
            cursor: "c".into(),
        };
        let (confirmed, _) = model
            .write()
            .settle(generation, Ok(receipt.clone()))
            .expect("this generation");
        let mut open = relation.on_demand;
        open.write().settled(Ok(first_relation
            .landing(&confirmed.expect("confirmed"))
            .expect("lands")));
        let mut model = link.model;
        model.write().pin(&link_ctx(&retracted, 0));
        assert_eq!(sent(model.write().submit(topic())), first_link);
    });
    settle(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("id=\"retract-relation-1-toggle\""), "{html}");
    assert!(html.contains("Relation retracted."), "{html}");
    // The link's retraction is still in flight: still offered.
    assert!(html.contains("id=\"retract-link-1-toggle\""), "{html}");
}

// ── The submit of a retraction ─────────────────────────────────────────────

/// The opening tag of the element with `id` in `html`.
fn tag_of<'a>(html: &'a str, id: &str) -> &'a str {
    let at = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("{id} missing in {html}"));
    let start = html[..at].rfind('<').expect("a tag");
    let end = at + html[at..].find('>').expect("its end");
    &html[start..end]
}

#[test]
fn retract_submits_are_danger_actions() {
    let read = ChangeRead::of(&screen_read());
    for (kind, base) in CHANGE_FORMS {
        let html = change_view(kind, ChangeDraft::default(), read.clone(), vec![], None);
        let submit = tag_of(&html, &format!("{base}-submit"));
        assert!(submit.contains("type=\"submit\""), "{submit}");
        // The submit is described by who will see what it records.
        assert!(
            submit.contains(&format!("aria-describedby=\"{base}-note\"")),
            "{submit}"
        );
        let danger = submit.contains("action-control--danger");
        assert_eq!(
            danger,
            matches!(
                kind,
                ChangeFormKind::RetractRelation | ChangeFormKind::RetractLink
            ),
            "{kind:?}: {submit}"
        );
        // Positive control: every submit is an action control.
        assert!(submit.contains("action-control"), "{submit}");
    }
    let html = change_view(
        ChangeFormKind::RetractLink,
        ChangeDraft::default(),
        read,
        vec![],
        None,
    );
    assert!(
        html.contains("Retract link</button>") || html.contains(">Retract link<"),
        "{html}"
    );
}
