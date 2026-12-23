// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The nine forms of the concepts screen (S-06) on the shared form
//! behaviour: create a concept, add a meaning to a concept, correct a
//! meaning; record, correct and retract a relation between two meaning
//! versions; link a meaning version to a claim, the decision wording, the
//! official record or a client statement, and correct and retract the link.
//! Every problem the input alone decides is shown at once in field order with
//! the server's sentence, the first one takes the focus and nothing is sent.
//! The drafts, problems, status lines, retained requests and open forms are
//! the topic frame's ([`ConceptForms`]): they outlive a move between the
//! topic's screens, the frame sends the requests and sees an explicit read
//! again, and a coded refusal of the topic clears them all.
//!
//! Material sources are chosen by the candidate numbers of one read, so every
//! request carries the `candidate_snapshot` its selection was made under; a
//! link carries the `target_snapshot` and `link_snapshot` its target and link
//! number came from. The first touch pins the draft to what it was drafted
//! against (the version of the record it changes, the snapshots, the
//! starting values and selection); a later read never re-bases it. A pinned
//! choice the read no longer offers stays chosen, named as chosen earlier,
//! and is sent as pinned: the server refuses it as a conflict. Only sending
//! the same input again confirms an unknown outcome, and a correction or
//! retraction stays offered while its outcome is unconfirmed, even once the
//! read shows the record retracted.
//!
//! The forms name records by their public numbers only; the frame keys a
//! form's state by [`number_key`], which is never drawn or sent.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::concept::*;

use crate::command::Command;
use crate::concept::{end_key, end_of, target_key, target_of, type_key, type_of};
use crate::controls::{ActionKind, CheckOption, ChoiceGroup, InputControl, SelectControl};
use crate::form::{
    action_offered, number_key, use_form, use_form_store, use_form_store_with, FormDisclosure,
    FormRequest, FormShell, FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads,
};
use crate::i18n::{use_text, Msg, Text};
use crate::refusal::Rejection;
use crate::relation_list::{
    candidate_label, corrected_text, current_ends, end_label, selectable, type_label, Candidates,
    TYPES,
};
use crate::topic_frame::{ConceptsSnapshot, PanelRead, TopicFrameState};
use crate::workbench::server_field_name;

/// The landing reads of a form of the concepts screen: the concepts read.
pub(crate) fn concept_reads(data: Rc<ConceptsWire>) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: Some(data),
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: None,
        notifications: None,
    }
}

// ── Source selection ───────────────────────────────────────────────────────

/// One chosen source. Materials order before statements, so one selection
/// always makes the same list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Pick {
    Material { handle: u64, version: u64 },
    Statement { number: u64, version: u64 },
}

impl Pick {
    pub(crate) fn choice(self) -> ConceptSourceChoiceWire {
        match self {
            Self::Material { handle, version } => ConceptSourceChoiceWire {
                kind: ConceptSourceKindWire::Material,
                handle,
                version,
            },
            Self::Statement { number, version } => ConceptSourceChoiceWire {
                kind: ConceptSourceKindWire::Statement,
                handle: number,
                version,
            },
        }
    }

    /// Whether the read offers this source.
    fn offered(self, candidates: &Candidates) -> bool {
        match self {
            Self::Material { handle, version } => candidates.has_material(handle, version),
            Self::Statement { number, version } => candidates.has_statement(number, version),
        }
    }
}

/// A selection and the candidate snapshot it was made under.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourcePick {
    pub(crate) snapshot: u64,
    pub(crate) chosen: BTreeSet<Pick>,
}

/// What a correction form starts with: the sources of the version it
/// corrects, only where each is still selectable.
pub(crate) fn preselected(version: &MeaningVersionWire, candidates: &Candidates) -> BTreeSet<Pick> {
    preselected_sources(&version.sources, candidates)
}

/// The cited sources that are still selectable: a statement at the version it
/// was cited; a material when it has not moved on from the version cited and
/// is still a candidate.
pub(crate) fn preselected_sources(
    sources: &[ConceptSourceWire],
    candidates: &Candidates,
) -> BTreeSet<Pick> {
    sources
        .iter()
        .filter_map(|source| match source.kind {
            ConceptSourceKindWire::Material => (source.current_version == source.version
                && candidates.has_material(source.handle, source.version))
            .then_some(Pick::Material {
                handle: source.handle,
                version: source.version,
            }),
            ConceptSourceKindWire::Statement => candidates
                .has_statement(source.handle, source.version)
                .then_some(Pick::Statement {
                    number: source.handle,
                    version: source.version,
                }),
        })
        .collect()
}

pub(crate) fn sources_of(selected: &BTreeSet<Pick>) -> Vec<ConceptSourceChoiceWire> {
    selected.iter().map(|chosen| chosen.choice()).collect()
}

/// The selection after one source was checked or unchecked, under the
/// snapshot it was made under.
pub(crate) fn toggled(
    selected: &BTreeSet<Pick>,
    source: Pick,
    on: bool,
    snapshot: u64,
) -> SourcePick {
    let mut chosen = selected.clone();
    if on {
        chosen.insert(source);
    } else {
        chosen.remove(&source);
    }
    SourcePick { snapshot, chosen }
}

/// At most 10 sources, each (kind, handle) once; the count is judged first.
pub(crate) fn validate_sources(sources: &[ConceptSourceChoiceWire]) -> Result<(), Msg> {
    if sources.len() > CONCEPT_MAX_SOURCES {
        return Err(Msg::TooManySources);
    }
    let mut seen = Vec::with_capacity(sources.len());
    for source in sources {
        let key = (
            source.kind == ConceptSourceKindWire::Material,
            source.handle,
        );
        if seen.contains(&key) {
            return Err(Msg::DuplicateSource);
        }
        seen.push(key);
    }
    Ok(())
}

/// The label of a selectable material: its title and version, never its
/// candidate number.
pub(crate) fn material_label(material: &ConceptMaterialCandidateWire) -> Msg {
    Msg::MaterialChoice {
        title: material.title.clone(),
        version: material.version,
    }
}

/// The label of a selectable statement.
pub(crate) fn statement_label(statement: &ConceptStatementCandidateWire) -> Msg {
    Msg::ConceptStatementChoice {
        number: statement.statement,
        version: statement.version,
    }
}

// ── The requests ───────────────────────────────────────────────────────────

impl Command for CreateConceptWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for CreateConceptWire {
    type Receipt = ConceptResultWire;

    async fn send(self) -> Result<ConceptResultWire, ServerFnError> {
        crate::concept::create_concept(self).await
    }

    fn landing(&self, receipt: &ConceptResultWire) -> Option<Landing> {
        Some(Landing::Concept {
            concept: receipt.concept,
        })
    }
}

impl Command for AddMeaningWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for AddMeaningWire {
    type Receipt = ConceptResultWire;

    async fn send(self) -> Result<ConceptResultWire, ServerFnError> {
        crate::concept::add_meaning(self).await
    }

    fn landing(&self, receipt: &ConceptResultWire) -> Option<Landing> {
        Some(Landing::Meaning {
            meaning: receipt.meaning,
            version: receipt.version,
        })
    }
}

impl Command for CorrectMeaningWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for CorrectMeaningWire {
    type Receipt = ConceptResultWire;

    async fn send(self) -> Result<ConceptResultWire, ServerFnError> {
        crate::concept::correct_meaning(self).await
    }

    fn landing(&self, receipt: &ConceptResultWire) -> Option<Landing> {
        Some(Landing::Meaning {
            meaning: self.meaning,
            version: receipt.version,
        })
    }
}

/// A request with a placeholder command id; the retained request supplies the
/// real one.
pub(crate) fn create_request(
    topic_id: Uuid,
    term: String,
    text: String,
    snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> CreateConceptWire {
    CreateConceptWire {
        command_id: Uuid::nil(),
        topic_id,
        term,
        text,
        candidate_snapshot: snapshot,
        sources,
    }
}

pub(crate) fn add_request(
    topic_id: Uuid,
    concept: u64,
    text: String,
    snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> AddMeaningWire {
    AddMeaningWire {
        command_id: Uuid::nil(),
        topic_id,
        concept,
        text,
        candidate_snapshot: snapshot,
        sources,
    }
}

/// What a form is about: the concept a meaning is added to or corrected in,
/// the meaning a correction is of and the version the member read as current
/// (zero where the form has none).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) concept: u64,
    pub(crate) meaning: u64,
    pub(crate) version: u64,
}

pub(crate) fn correct_request(
    topic_id: Uuid,
    target: Target,
    text: String,
    reason: String,
    snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
) -> CorrectMeaningWire {
    CorrectMeaningWire {
        command_id: Uuid::nil(),
        topic_id,
        concept: target.concept,
        meaning: target.meaning,
        version: target.version,
        text,
        reason,
        candidate_snapshot: snapshot,
        sources,
    }
}

// ── The forms ──────────────────────────────────────────────────────────────

/// The fields of the concept forms; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConceptField {
    Term,
    Meaning,
    Reason,
    Sources,
}

impl ConceptField {
    /// The field the server table names `name` (its English label).
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::CONCEPT_TERM => Some(Self::Term),
            crate::machine_text::CONCEPT_MEANING => Some(Self::Meaning),
            crate::machine_text::CONCEPT_REASON => Some(Self::Reason),
            crate::machine_text::CONCEPT_SOURCES => Some(Self::Sources),
            _ => None,
        }
    }

    fn id(self, base: &str) -> String {
        match self {
            Self::Term => format!("{base}-term"),
            Self::Meaning => format!("{base}-meaning"),
            Self::Reason => format!("{base}-reason"),
            Self::Sources => format!("{base}-sources"),
        }
    }
}

/// A concept form's draft: what it is about, the texts and the source
/// selection with the snapshot it was made under.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConceptDraft {
    pub(crate) target: Target,
    pub(crate) term: String,
    pub(crate) text: String,
    pub(crate) reason: String,
    pub(crate) sources: SourcePick,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConceptEdit {
    Term(String),
    Text(String),
    Reason(String),
    Source(Pick, bool),
}

/// What a concept form reads at each touch: the source candidates of the
/// read, what the form is about and, for a correction, the meaning's current
/// version it starts from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConceptCtx {
    pub(crate) candidates: Candidates,
    pub(crate) target: Target,
    pub(crate) current: Option<Rc<MeaningVersionWire>>,
}

/// The problem of one text, in the server's order: a control character in
/// what was typed (before trimming), then an empty and a too long trimmed
/// text. `wording` is the empty, control and too long sentence.
fn text_issue(raw: &str, max_chars: usize, block: bool, wording: [Msg; 3]) -> Option<Msg> {
    let [empty, control, long] = wording;
    if ideapot_wire::client_text_has_controls(raw, block) {
        return Some(control);
    }
    let text = raw.trim();
    if text.is_empty() {
        Some(empty)
    } else if text.chars().count() > max_chars {
        Some(long)
    } else {
        None
    }
}

/// Every problem of the fields a form draws, none stopping the others.
fn concept_issues(draft: &ConceptDraft, term: bool, reason: bool) -> Issues<ConceptField> {
    let mut found = Vec::new();
    let mut add = |field, problem: Option<Msg>| {
        if let Some(message) = problem {
            found.push(Issue { field, message });
        }
    };
    if term {
        add(
            ConceptField::Term,
            text_issue(
                &draft.term,
                CONCEPT_TERM_MAX_CHARS,
                false,
                [Msg::TermRequired, Msg::TermControl, Msg::TermTooLong],
            ),
        );
    }
    add(
        ConceptField::Meaning,
        text_issue(
            &draft.text,
            CONCEPT_MEANING_MAX_CHARS,
            true,
            [
                Msg::MeaningRequired,
                Msg::MeaningControl,
                Msg::MeaningTooLong,
            ],
        ),
    );
    if reason {
        add(
            ConceptField::Reason,
            text_issue(
                &draft.reason,
                CONCEPT_REASON_MAX_CHARS,
                true,
                [
                    Msg::CorrectionReasonRequired,
                    Msg::CorrectionReasonControl,
                    Msg::CorrectionReasonTooLong,
                ],
            ),
        );
    }
    add(
        ConceptField::Sources,
        validate_sources(&sources_of(&draft.sources.chosen)).err(),
    );
    Issues::new(found)
}

fn apply_edit(draft: &mut ConceptDraft, edit: ConceptEdit) -> ConceptField {
    match edit {
        ConceptEdit::Term(text) => {
            draft.term = text;
            ConceptField::Term
        }
        ConceptEdit::Text(text) => {
            draft.text = text;
            ConceptField::Meaning
        }
        ConceptEdit::Reason(text) => {
            draft.reason = text;
            ConceptField::Reason
        }
        ConceptEdit::Source(source, on) => {
            draft.sources = toggled(&draft.sources.chosen, source, on, draft.sources.snapshot);
            ConceptField::Sources
        }
    }
}

/// The field a server sentence is tied to among `drawn`.
fn concept_server_field(refusal: Rejection, drawn: &[ConceptField]) -> Option<ConceptField> {
    server_field_name(refusal, |name| {
        ConceptField::of_name(name).is_some_and(|field| drawn.contains(&field))
    })
    .and_then(ConceptField::of_name)
}

/// A new concept: its term, its first meaning and the sources, chosen under
/// the read's snapshot the first touch pins.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CreateConceptSpec;

impl FormSpec for CreateConceptSpec {
    type Draft = ConceptDraft;
    type Field = ConceptField;
    type Edit = ConceptEdit;
    type Ctx = ConceptCtx;
    type Request = CreateConceptWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ConceptCtx) -> ConceptDraft {
        ConceptDraft {
            sources: SourcePick {
                snapshot: ctx.candidates.snapshot,
                chosen: BTreeSet::new(),
            },
            ..ConceptDraft::default()
        }
    }

    fn apply(draft: &mut ConceptDraft, edit: ConceptEdit) -> ConceptField {
        apply_edit(draft, edit)
    }

    fn validate(draft: &ConceptDraft) -> Issues<ConceptField> {
        concept_issues(draft, true, false)
    }

    fn revalidates(_: ConceptField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &ConceptDraft) -> CreateConceptWire {
        create_request(
            topic_id,
            draft.term.trim().to_owned(),
            draft.text.trim().to_owned(),
            draft.sources.snapshot,
            sources_of(&draft.sources.chosen),
        )
    }

    fn field_id(field: ConceptField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<ConceptField> {
        concept_server_field(
            refusal,
            &[
                ConceptField::Term,
                ConceptField::Meaning,
                ConceptField::Sources,
            ],
        )
    }
}

/// A new independent meaning of a concept and its sources.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AddMeaningSpec;

impl FormSpec for AddMeaningSpec {
    type Draft = ConceptDraft;
    type Field = ConceptField;
    type Edit = ConceptEdit;
    type Ctx = ConceptCtx;
    type Request = AddMeaningWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ConceptCtx) -> ConceptDraft {
        ConceptDraft {
            target: ctx.target,
            sources: SourcePick {
                snapshot: ctx.candidates.snapshot,
                chosen: BTreeSet::new(),
            },
            ..ConceptDraft::default()
        }
    }

    fn apply(draft: &mut ConceptDraft, edit: ConceptEdit) -> ConceptField {
        apply_edit(draft, edit)
    }

    fn validate(draft: &ConceptDraft) -> Issues<ConceptField> {
        concept_issues(draft, false, false)
    }

    fn revalidates(_: ConceptField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &ConceptDraft) -> AddMeaningWire {
        add_request(
            topic_id,
            draft.target.concept,
            draft.text.trim().to_owned(),
            draft.sources.snapshot,
            sources_of(&draft.sources.chosen),
        )
    }

    fn field_id(field: ConceptField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<ConceptField> {
        concept_server_field(refusal, &[ConceptField::Meaning, ConceptField::Sources])
    }
}

/// A correction of a meaning: it starts from the current version (its text
/// and the sources of it that are still selectable) and is drafted against
/// that version from the first touch.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CorrectMeaningSpec;

impl FormSpec for CorrectMeaningSpec {
    type Draft = ConceptDraft;
    type Field = ConceptField;
    type Edit = ConceptEdit;
    type Ctx = ConceptCtx;
    type Request = CorrectMeaningWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &ConceptCtx) -> ConceptDraft {
        let (text, chosen) = ctx.current.as_deref().map_or_else(
            || (String::new(), BTreeSet::new()),
            |current| (current.text.clone(), preselected(current, &ctx.candidates)),
        );
        ConceptDraft {
            target: ctx.target,
            text,
            sources: SourcePick {
                snapshot: ctx.candidates.snapshot,
                chosen,
            },
            ..ConceptDraft::default()
        }
    }

    fn apply(draft: &mut ConceptDraft, edit: ConceptEdit) -> ConceptField {
        apply_edit(draft, edit)
    }

    fn validate(draft: &ConceptDraft) -> Issues<ConceptField> {
        concept_issues(draft, false, true)
    }

    fn revalidates(_: ConceptField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &ConceptDraft) -> CorrectMeaningWire {
        correct_request(
            topic_id,
            draft.target,
            draft.text.trim().to_owned(),
            draft.reason.trim().to_owned(),
            draft.sources.snapshot,
            sources_of(&draft.sources.chosen),
        )
    }

    fn field_id(field: ConceptField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(refusal: Rejection) -> Option<ConceptField> {
        concept_server_field(
            refusal,
            &[
                ConceptField::Meaning,
                ConceptField::Reason,
                ConceptField::Sources,
            ],
        )
    }
}

// ── Relations and links: what they read and pin ────────────────────────────

/// The snapshots of the read a link form's target and link number came from,
/// and the numbers of the links that read held (a recorded link's landing
/// knows the new one by not being among them); the first touch pins them
/// with the draft.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReadPins {
    pub(crate) target: u64,
    pub(crate) link: u64,
    pub(crate) links: Rc<[u64]>,
}

impl ReadPins {
    pub(crate) fn of(data: &ConceptsWire) -> Self {
        Self {
            target: data.target_snapshot,
            link: data.link_snapshot,
            links: data.links.iter().map(|link| link.link).collect(),
        }
    }
}

/// The relation or link a correction or retraction is of: its number and the
/// version the member read as current (zero for a record form).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) number: u64,
    pub(crate) version: u64,
}

/// What the relation and link forms read: the source candidates, the
/// concepts (their meanings at the current version are the only ends a
/// command may name), the link target candidates and the snapshots the
/// targets and link numbers came from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChangeRead {
    pub(crate) candidates: Candidates,
    pub(crate) concepts: Rc<[ConceptWire]>,
    pub(crate) targets: Rc<[LinkTargetCandidateWire]>,
    pub(crate) pins: ReadPins,
}

impl ChangeRead {
    pub(crate) fn of(data: &ConceptsWire) -> Self {
        Self {
            candidates: Candidates::of(data),
            concepts: data.concepts.iter().cloned().collect(),
            targets: data.target_candidates.iter().cloned().collect(),
            pins: ReadPins::of(data),
        }
    }
}

/// What a relation or link form reads at each touch: the read, the row it is
/// of and, for a correction, the current version it starts from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChangeCtx {
    pub(crate) read: ChangeRead,
    pub(crate) row: Row,
    pub(crate) relation: Option<Rc<RelationVersionWire>>,
    pub(crate) link: Option<Rc<LinkVersionWire>>,
}

impl ChangeCtx {
    /// A record form's: no row, nothing to start from.
    pub(crate) fn record(read: ChangeRead) -> Self {
        Self {
            read,
            row: Row::default(),
            relation: None,
            link: None,
        }
    }
}

/// The fields of the relation and link forms; the declaration order is the
/// screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChangeField {
    From,
    RelationType,
    To,
    Target,
    Condition,
    Reason,
    Sources,
}

impl ChangeField {
    /// The field the server table names `name`.
    fn of_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::CONCEPT_FROM => Some(Self::From),
            crate::machine_text::CONCEPT_RELATION_TYPE => Some(Self::RelationType),
            crate::machine_text::CONCEPT_TO => Some(Self::To),
            crate::machine_text::CONCEPT_LINKED_TARGET => Some(Self::Target),
            crate::machine_text::CONCEPT_CONDITION => Some(Self::Condition),
            crate::machine_text::CONCEPT_CHANGE_REASON => Some(Self::Reason),
            crate::machine_text::CONCEPT_SOURCES => Some(Self::Sources),
            _ => None,
        }
    }

    fn id(self, base: &str) -> String {
        let slug = match self {
            Self::From => "from",
            Self::RelationType => "type",
            Self::To => "to",
            Self::Target => "target",
            Self::Condition => "condition",
            Self::Reason => "reason",
            Self::Sources => "sources",
        };
        format!("{base}-{slug}")
    }
}

/// A relation or link form's draft: the row it is of, the choices (each an
/// exact meaning version or target version of the read, none until chosen),
/// the texts, the source selection with its snapshot and the snapshots the
/// target and link number came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChangeDraft {
    pub(crate) row: Row,
    pub(crate) from: Option<MeaningEndWire>,
    pub(crate) relation_type: Option<RelationTypeWire>,
    pub(crate) to: Option<MeaningEndWire>,
    pub(crate) target: Option<LinkTargetChoiceWire>,
    pub(crate) condition: String,
    pub(crate) reason: String,
    pub(crate) sources: SourcePick,
    pub(crate) pins: ReadPins,
}

/// An edit: a select's option value (a server token; the placeholder and
/// anything else is no choice), a text or one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChangeEdit {
    From(String),
    RelationType(String),
    To(String),
    Target(String),
    Condition(String),
    Reason(String),
    Source(Pick, bool),
}

fn apply_change(draft: &mut ChangeDraft, edit: ChangeEdit) -> ChangeField {
    match edit {
        ChangeEdit::From(key) => {
            draft.from = end_of(&key);
            ChangeField::From
        }
        ChangeEdit::RelationType(key) => {
            draft.relation_type = type_of(&key);
            ChangeField::RelationType
        }
        ChangeEdit::To(key) => {
            draft.to = end_of(&key);
            ChangeField::To
        }
        ChangeEdit::Target(key) => {
            draft.target = target_of(&key);
            ChangeField::Target
        }
        ChangeEdit::Condition(text) => {
            draft.condition = text;
            ChangeField::Condition
        }
        ChangeEdit::Reason(text) => {
            draft.reason = text;
            ChangeField::Reason
        }
        ChangeEdit::Source(source, on) => {
            draft.sources = toggled(&draft.sources.chosen, source, on, draft.sources.snapshot);
            ChangeField::Sources
        }
    }
}

/// What a record form starts from: the read's snapshots, nothing chosen.
fn record_initial(ctx: &ChangeCtx) -> ChangeDraft {
    ChangeDraft {
        row: ctx.row,
        sources: SourcePick {
            snapshot: ctx.read.candidates.snapshot,
            chosen: BTreeSet::new(),
        },
        pins: ctx.read.pins.clone(),
        ..ChangeDraft::default()
    }
}

/// What a relation correction starts with. The ends and the type are the
/// current version's, an end only while that exact meaning version is still
/// selectable; the condition starts as the current condition's editable text
/// (a correction replaces the whole value, so an untouched condition stays);
/// the sources are the current version's still selectable ones; the change
/// reason starts empty.
pub(crate) fn relation_initial(ctx: &ChangeCtx) -> ChangeDraft {
    let mut draft = record_initial(ctx);
    if let Some(version) = ctx.relation.as_deref() {
        let concepts = &ctx.read.concepts;
        draft.from = selectable(&version.from, concepts).then_some(version.from);
        draft.relation_type = Some(version.relation_type);
        draft.to = selectable(&version.to, concepts).then_some(version.to);
        draft.condition = version.condition.clone().unwrap_or_default();
        draft.sources.chosen = preselected_sources(&version.sources, &ctx.read.candidates);
    }
    draft
}

/// What a link correction starts with: the meaning while that exact version
/// is selectable, the target while it is a candidate at the recorded version,
/// the current condition as editable text, the still selectable sources and
/// an empty change reason.
pub(crate) fn link_initial(ctx: &ChangeCtx) -> ChangeDraft {
    let mut draft = record_initial(ctx);
    if let Some(version) = ctx.link.as_deref() {
        let target = &version.target;
        draft.from = selectable(&version.meaning, &ctx.read.concepts).then_some(version.meaning);
        draft.target = ctx
            .read
            .targets
            .iter()
            .any(|candidate| {
                candidate.kind == target.kind
                    && candidate.handle == target.handle
                    && candidate.version == target.recorded_version
            })
            .then_some(LinkTargetChoiceWire {
                kind: target.kind,
                handle: target.handle,
                version: target.recorded_version,
            });
        draft.condition = version.condition.clone().unwrap_or_default();
        draft.sources.chosen = preselected_sources(&version.sources, &ctx.read.candidates);
    }
    draft
}

/// A relation's input as its request carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RelationInput {
    pub(crate) from: MeaningEndWire,
    pub(crate) to: MeaningEndWire,
    pub(crate) relation_type: RelationTypeWire,
    pub(crate) condition: String,
    pub(crate) reason: String,
}

/// A link's input as its request carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkInput {
    pub(crate) meaning: MeaningEndWire,
    pub(crate) target: LinkTargetChoiceWire,
    pub(crate) condition: String,
    pub(crate) reason: String,
}

/// What the request of a draft without a choice would carry: no meaning and
/// no target has the number zero, while a missing relation type would take
/// the first type, a valid one. The form model never builds such a request (a
/// request is made only of a draft that passes the rules, also to compare it
/// with one whose outcome is unknown), so a missing choice is never sent nor
/// taken for the choice that was sent.
const NO_END: MeaningEndWire = MeaningEndWire {
    concept: 0,
    meaning: 0,
    version: 0,
};
const NO_TARGET: LinkTargetChoiceWire = LinkTargetChoiceWire {
    kind: LinkTargetKindWire::Claim,
    handle: 0,
    version: 0,
};

/// The trimmed condition (empty: none) and change reason of a draft.
fn texts_of(draft: &ChangeDraft) -> (String, String) {
    (
        draft.condition.trim().to_owned(),
        draft.reason.trim().to_owned(),
    )
}

pub(crate) fn relation_input(draft: &ChangeDraft) -> RelationInput {
    let (condition, reason) = texts_of(draft);
    RelationInput {
        from: draft.from.unwrap_or(NO_END),
        to: draft.to.unwrap_or(NO_END),
        relation_type: draft.relation_type.unwrap_or(RelationTypeWire::DependsOn),
        condition,
        reason,
    }
}

pub(crate) fn link_input(draft: &ChangeDraft) -> LinkInput {
    let (condition, reason) = texts_of(draft);
    LinkInput {
        meaning: draft.from.unwrap_or(NO_END),
        target: draft.target.unwrap_or(NO_TARGET),
        condition,
        reason,
    }
}

/// A choice the draft has not made is a problem of its field.
fn chosen<T>(
    found: &mut Vec<Issue<ChangeField>>,
    field: ChangeField,
    value: Option<T>,
    message: Msg,
) {
    if value.is_none() {
        found.push(Issue { field, message });
    }
}

/// An optional condition: control characters are refused in what was typed
/// before trimming, an empty one is no condition, otherwise the trimmed text
/// within the limit.
fn checked_condition(raw: &str) -> Option<Msg> {
    if ideapot_wire::client_text_has_controls(raw, true) {
        return Some(Msg::ConditionControl);
    }
    (raw.trim().chars().count() > CONCEPT_CONDITION_MAX_CHARS).then_some(Msg::ConditionTooLong)
}

/// The required change reason of a correction or retraction.
fn checked_reason(raw: &str) -> Option<Msg> {
    text_issue(
        raw,
        CONCEPT_REASON_MAX_CHARS,
        true,
        [
            Msg::ConceptChangeReasonRequired,
            Msg::ChangeReasonControl,
            Msg::ChangeReasonTooLong,
        ],
    )
}

/// The condition, the reason (a correction) and the sources of a relation or
/// link, after its choices.
fn change_issues(
    draft: &ChangeDraft,
    reason: bool,
    mut found: Vec<Issue<ChangeField>>,
) -> Issues<ChangeField> {
    let mut add = |field, problem: Option<Msg>| {
        if let Some(message) = problem {
            found.push(Issue { field, message });
        }
    };
    add(ChangeField::Condition, checked_condition(&draft.condition));
    if reason {
        add(ChangeField::Reason, checked_reason(&draft.reason));
    }
    add(
        ChangeField::Sources,
        validate_sources(&sources_of(&draft.sources.chosen)).err(),
    );
    Issues::new(found)
}

/// Every problem of a relation at once: both ends and the type, a meaning
/// related to itself (the second end's problem, at any version), then the
/// condition, the reason of a correction and the sources.
pub(crate) fn validate_relation(draft: &ChangeDraft, reason: bool) -> Issues<ChangeField> {
    let mut found = Vec::new();
    chosen(
        &mut found,
        ChangeField::From,
        draft.from,
        Msg::ChooseMeaning,
    );
    chosen(
        &mut found,
        ChangeField::RelationType,
        draft.relation_type,
        Msg::ChooseRelationType,
    );
    chosen(&mut found, ChangeField::To, draft.to, Msg::ChooseMeaning);
    if let (Some(from), Some(to)) = (draft.from, draft.to) {
        if from.meaning == to.meaning {
            found.push(Issue {
                field: ChangeField::To,
                message: Msg::MeaningSelfRelation,
            });
        }
    }
    change_issues(draft, reason, found)
}

/// Every problem of a link at once: the meaning and the target, then the
/// condition, the reason of a correction and the sources.
pub(crate) fn validate_link(draft: &ChangeDraft, reason: bool) -> Issues<ChangeField> {
    let mut found = Vec::new();
    chosen(
        &mut found,
        ChangeField::From,
        draft.from,
        Msg::ChooseMeaning,
    );
    chosen(
        &mut found,
        ChangeField::Target,
        draft.target,
        Msg::ChooseTarget,
    );
    change_issues(draft, reason, found)
}

/// A retraction records only its reason.
pub(crate) fn validate_retract(draft: &ChangeDraft) -> Issues<ChangeField> {
    let mut found = Vec::new();
    if let Some(message) = checked_reason(&draft.reason) {
        found.push(Issue {
            field: ChangeField::Reason,
            message,
        });
    }
    Issues::new(found)
}

/// The field a server sentence is tied to among `drawn`.
fn change_server_field(refusal: Rejection, drawn: &[ChangeField]) -> Option<ChangeField> {
    server_field_name(refusal, |name| {
        ChangeField::of_name(name).is_some_and(|field| drawn.contains(&field))
    })
    .and_then(ChangeField::of_name)
}

// ── Relations and links: the requests ──────────────────────────────────────

macro_rules! commands {
    ($($wire:ty),*) => {
        $(
            impl Command for $wire {
                fn command_id(&self) -> Uuid {
                    self.command_id
                }
                fn with_command_id(self, command_id: Uuid) -> Self {
                    Self { command_id, ..self }
                }
            }
        )*
    };
}

commands!(
    RecordRelationWire,
    CorrectRelationWire,
    RetractRelationWire,
    CorrectLinkWire,
    RetractLinkWire
);

/// A link record as it is sent, with what its landing needs besides: the
/// link numbers of the read it was drafted against, pinned with the draft
/// (the receipt names no link; the new one is the row that was not there).
/// Only `wire` goes to the server, the same bytes on a resend.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RecordLinkRequest {
    pub(crate) wire: RecordLinkWire,
    pub(crate) known: Rc<[u64]>,
}

impl Command for RecordLinkRequest {
    fn command_id(&self) -> Uuid {
        self.wire.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self {
            wire: RecordLinkWire {
                command_id,
                ..self.wire
            },
            ..self
        }
    }
}

impl FormRequest for RecordRelationWire {
    type Receipt = RelationResultWire;

    async fn send(self) -> Result<RelationResultWire, ServerFnError> {
        crate::concept::record_relation(self).await
    }

    fn landing(&self, receipt: &RelationResultWire) -> Option<Landing> {
        Some(Landing::ConceptRelation {
            relation: receipt.relation,
            version: receipt.version,
        })
    }
}

impl FormRequest for CorrectRelationWire {
    type Receipt = RelationResultWire;

    async fn send(self) -> Result<RelationResultWire, ServerFnError> {
        crate::concept::correct_relation(self).await
    }

    fn landing(&self, receipt: &RelationResultWire) -> Option<Landing> {
        Some(Landing::ConceptRelation {
            relation: self.relation,
            version: receipt.version,
        })
    }
}

impl FormRequest for RetractRelationWire {
    type Receipt = RelationResultWire;

    async fn send(self) -> Result<RelationResultWire, ServerFnError> {
        crate::concept::retract_relation(self).await
    }

    fn landing(&self, _: &RelationResultWire) -> Option<Landing> {
        Some(Landing::RelationRetracted {
            relation: self.relation,
        })
    }
}

impl FormRequest for RecordLinkRequest {
    type Receipt = LinkResultWire;

    async fn send(self) -> Result<LinkResultWire, ServerFnError> {
        crate::concept::record_link(self.wire).await
    }

    /// The receipt names no link: the row is the new one of this meaning
    /// end and target (see [`Landing::resolve`]).
    fn landing(&self, _: &LinkResultWire) -> Option<Landing> {
        Some(Landing::LinkRecorded {
            meaning: self.wire.meaning,
            target: self.wire.target,
            target_snapshot: self.wire.target_snapshot,
            known: self.known.clone(),
        })
    }
}

impl FormRequest for CorrectLinkWire {
    type Receipt = LinkResultWire;

    async fn send(self) -> Result<LinkResultWire, ServerFnError> {
        crate::concept::correct_link(self).await
    }

    fn landing(&self, receipt: &LinkResultWire) -> Option<Landing> {
        Some(Landing::LinkChanged {
            link: self.link,
            version: receipt.version,
        })
    }
}

impl FormRequest for RetractLinkWire {
    type Receipt = LinkResultWire;

    async fn send(self) -> Result<LinkResultWire, ServerFnError> {
        crate::concept::retract_link(self).await
    }

    fn landing(&self, _: &LinkResultWire) -> Option<Landing> {
        Some(Landing::LinkRetracted { link: self.link })
    }
}

/// The requests of a draft, with a placeholder command id (the retained
/// request supplies the real one): the choices, versions and snapshots
/// exactly as pinned, never a later read's.
pub(crate) fn record_relation_request(topic_id: Uuid, draft: &ChangeDraft) -> RecordRelationWire {
    let input = relation_input(draft);
    RecordRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        from: input.from,
        to: input.to,
        relation_type: input.relation_type,
        condition: input.condition,
        candidate_snapshot: draft.sources.snapshot,
        sources: sources_of(&draft.sources.chosen),
    }
}

pub(crate) fn correct_relation_request(topic_id: Uuid, draft: &ChangeDraft) -> CorrectRelationWire {
    let input = relation_input(draft);
    CorrectRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        relation: draft.row.number,
        version: draft.row.version,
        from: input.from,
        to: input.to,
        relation_type: input.relation_type,
        condition: input.condition,
        reason: input.reason,
        candidate_snapshot: draft.sources.snapshot,
        sources: sources_of(&draft.sources.chosen),
    }
}

pub(crate) fn retract_relation_request(topic_id: Uuid, draft: &ChangeDraft) -> RetractRelationWire {
    RetractRelationWire {
        command_id: Uuid::nil(),
        topic_id,
        relation: draft.row.number,
        version: draft.row.version,
        reason: texts_of(draft).1,
    }
}

pub(crate) fn record_link_request(topic_id: Uuid, draft: &ChangeDraft) -> RecordLinkRequest {
    let input = link_input(draft);
    RecordLinkRequest {
        wire: RecordLinkWire {
            command_id: Uuid::nil(),
            topic_id,
            meaning: input.meaning,
            target: input.target,
            target_snapshot: draft.pins.target,
            condition: input.condition,
            candidate_snapshot: draft.sources.snapshot,
            sources: sources_of(&draft.sources.chosen),
        },
        known: draft.pins.links.clone(),
    }
}

pub(crate) fn correct_link_request(topic_id: Uuid, draft: &ChangeDraft) -> CorrectLinkWire {
    let input = link_input(draft);
    CorrectLinkWire {
        command_id: Uuid::nil(),
        topic_id,
        link: draft.row.number,
        link_snapshot: draft.pins.link,
        version: draft.row.version,
        meaning: input.meaning,
        target: input.target,
        target_snapshot: draft.pins.target,
        condition: input.condition,
        reason: input.reason,
        candidate_snapshot: draft.sources.snapshot,
        sources: sources_of(&draft.sources.chosen),
    }
}

pub(crate) fn retract_link_request(topic_id: Uuid, draft: &ChangeDraft) -> RetractLinkWire {
    RetractLinkWire {
        command_id: Uuid::nil(),
        topic_id,
        link: draft.row.number,
        link_snapshot: draft.pins.link,
        version: draft.row.version,
        reason: texts_of(draft).1,
    }
}

// ── Relations and links: the six kinds ─────────────────────────────────────

/// One relation or link form kind: what its draft starts from, its rules,
/// its request and the fields it draws (a server sentence is tied only to
/// one of those). Every kind follows the read until the first touch pins it.
macro_rules! change_spec {
    (
        $(#[$doc:meta])*
        $spec:ident, $request:ty,
        initial: $initial:expr,
        validate: $validate:ident($($arg:expr),*),
        request: $build:expr,
        drawn: [$($field:ident),*]
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub(crate) struct $spec;

        impl FormSpec for $spec {
            type Draft = ChangeDraft;
            type Field = ChangeField;
            type Edit = ChangeEdit;
            type Ctx = ChangeCtx;
            type Request = $request;
            const FOLLOWS_READ: bool = true;

            fn initial(ctx: &ChangeCtx) -> ChangeDraft {
                $initial(ctx)
            }

            fn apply(draft: &mut ChangeDraft, edit: ChangeEdit) -> ChangeField {
                apply_change(draft, edit)
            }

            fn validate(draft: &ChangeDraft) -> Issues<ChangeField> {
                $validate(draft $(, $arg)*)
            }

            /// Choosing either end decides whether a meaning is related to
            /// itself.
            fn revalidates(field: ChangeField) -> bool {
                matches!(field, ChangeField::From | ChangeField::To)
            }

            fn request(topic_id: Uuid, draft: &ChangeDraft) -> $request {
                $build(topic_id, draft)
            }

            fn field_id(field: ChangeField, base: &str) -> String {
                field.id(base)
            }

            fn server_field(refusal: Rejection) -> Option<ChangeField> {
                change_server_field(refusal, &[$(ChangeField::$field),*])
            }
        }
    };
}

change_spec!(
    /// A new relation from one current meaning version to another.
    RecordRelationSpec, RecordRelationWire,
    initial: record_initial,
    validate: validate_relation(false),
    request: record_relation_request,
    drawn: [From, RelationType, To, Condition, Sources]
);

change_spec!(
    /// A relation corrected as a whole, drafted against the version it was
    /// first touched at.
    CorrectRelationSpec, CorrectRelationWire,
    initial: relation_initial,
    validate: validate_relation(true),
    request: correct_relation_request,
    drawn: [From, RelationType, To, Condition, Reason, Sources]
);

change_spec!(
    /// A relation retracted at the version it was first touched at.
    RetractRelationSpec, RetractRelationWire,
    initial: record_initial,
    validate: validate_retract(),
    request: retract_relation_request,
    drawn: [Reason]
);

change_spec!(
    /// A new link from a current meaning version to a target of the read,
    /// under the target snapshot the first touch pins.
    RecordLinkSpec, RecordLinkRequest,
    initial: record_initial,
    validate: validate_link(false),
    request: record_link_request,
    drawn: [From, Target, Condition, Sources]
);

change_spec!(
    /// A link corrected as a whole, pinned at the first touch to its
    /// version and the link and target snapshots.
    CorrectLinkSpec, CorrectLinkWire,
    initial: link_initial,
    validate: validate_link(true),
    request: correct_link_request,
    drawn: [From, Target, Condition, Reason, Sources]
);

change_spec!(
    /// A link retracted, pinned at the first touch to its version and the
    /// link snapshot its number came from.
    RetractLinkSpec, RetractLinkWire,
    initial: record_initial,
    validate: validate_retract(),
    request: retract_link_request,
    drawn: [Reason]
);

// ── The frame's stores ─────────────────────────────────────────────────────

/// The frame's states of the nine S-06 forms, one store per kind (see
/// [`crate::form::FormStore`]): a creation, a recorded relation and a
/// recorded link by the nil key, an added meaning by its concept's
/// [`number_key`], a meaning's correction by its meaning's, a relation's
/// correction and retraction by its relation's and a link's by its number in
/// the read. `corrected` holds, per meaning, the version its last confirmed
/// correction recorded, so a late confirmation only ever tells its own
/// meaning.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ConceptForms {
    pub(crate) create: FormStore<CreateConceptSpec>,
    pub(crate) add: FormStore<AddMeaningSpec>,
    pub(crate) correct: FormStore<CorrectMeaningSpec>,
    pub(crate) corrected: Signal<BTreeMap<u64, u64>>,
    pub(crate) record_relation: FormStore<RecordRelationSpec>,
    pub(crate) correct_relation: FormStore<CorrectRelationSpec>,
    pub(crate) retract_relation: FormStore<RetractRelationSpec>,
    pub(crate) record_link: FormStore<RecordLinkSpec>,
    pub(crate) correct_link: FormStore<CorrectLinkSpec>,
    pub(crate) retract_link: FormStore<RetractLinkSpec>,
}

/// What a confirmed correction tells the frame: the version it recorded, for
/// the meaning whose form (`key`) it confirmed.
pub(crate) fn record_correction(
    corrected: Signal<BTreeMap<u64, u64>>,
    key: Uuid,
    receipt: &ConceptResultWire,
) {
    let Ok(meaning) = u64::try_from(key.as_u128()) else {
        return;
    };
    let mut corrected = corrected;
    corrected.write().insert(meaning, receipt.version);
}

/// The stores of the concept forms, created once per topic by the topic
/// frame; a confirmed submission starts the concepts read again (`revision`).
pub(crate) fn use_concept_forms(revision: Signal<u64>) -> ConceptForms {
    let corrected = use_signal(BTreeMap::<u64, u64>::new);
    let told = use_callback(move |(key, receipt): (Uuid, ConceptResultWire)| {
        record_correction(corrected, key, &receipt);
    });
    ConceptForms {
        create: use_form_store(revision),
        add: use_form_store(revision),
        correct: use_form_store_with(revision, Some(told)),
        corrected,
        record_relation: use_form_store(revision),
        correct_relation: use_form_store(revision),
        retract_relation: use_form_store(revision),
        record_link: use_form_store(revision),
        correct_link: use_form_store(revision),
        retract_link: use_form_store(revision),
    }
}

impl ConceptForms {
    /// An explicit read again, seen by the frame whether or not the concepts
    /// screen shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.create.observe_reload(generation);
        self.add.observe_reload(generation);
        self.correct.observe_reload(generation);
        self.record_relation.observe_reload(generation);
        self.correct_relation.observe_reload(generation);
        self.retract_relation.observe_reload(generation);
        self.record_link.observe_reload(generation);
        self.correct_link.observe_reload(generation);
        self.retract_link.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.create.reset();
        self.add.reset();
        self.correct.reset();
        self.record_relation.reset();
        self.correct_relation.reset();
        self.retract_relation.reset();
        self.record_link.reset();
        self.correct_link.reset();
        self.retract_link.reset();
        let mut corrected = self.corrected;
        corrected.write().clear();
    }
}

/// The frame's watch on the concepts read: each explicit read again it
/// applies reaches the concept forms, whichever screen is shown.
pub(crate) fn use_concept_reload(forms: ConceptForms, concepts: PanelRead<ConceptsSnapshot>) {
    let reload = concepts.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|reload| {
        if let Some(generation) = reload {
            forms.observe_reload(generation);
        }
    }));
}

/// The success sentence of a meaning's correction form: the long one only
/// when the read shows that the version its last confirmed correction
/// recorded reached the decision with a recorded change.
pub(crate) fn correction_outcome(
    corrected: &BTreeMap<u64, u64>,
    concept: u64,
    meaning: &MeaningWire,
) -> Msg {
    match corrected.get(&meaning.meaning) {
        Some(&version) => corrected_text(
            meaning,
            concept,
            &ConceptResultWire {
                concept,
                meaning: meaning.meaning,
                version,
                cursor: String::new(),
            },
        ),
        None => Msg::OutcomeMeaningCorrected,
    }
}

// ── The forms as drawn ─────────────────────────────────────────────────────

/// Which of the concept forms is drawn: the fields it has and its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConceptKind {
    Create,
    Add,
    Correct,
}

impl ConceptKind {
    fn name(self) -> Msg {
        match self {
            Self::Create => Msg::CreateConceptFormName,
            Self::Add => Msg::AddMeaningFormName,
            Self::Correct => Msg::CorrectMeaningFormName,
        }
    }

    fn submit(self) -> Msg {
        match self {
            Self::Create => Msg::CreateConceptSubmit,
            Self::Add => Msg::AddMeaningSubmit,
            Self::Correct => Msg::CorrectMeaningSubmit,
        }
    }
}

/// The source choices of a form: the read's material and statement
/// candidates as one group showing the selection, then every chosen source
/// the read no longer offers (still chosen, sent as pinned). Nothing is drawn
/// without a candidate, a chosen source or a problem.
#[component]
pub(crate) fn SourcesGroup(
    id: String,
    candidates: Candidates,
    chosen: BTreeSet<Pick>,
    #[props(default)] error: Option<String>,
    #[props(default)] ontoggle: EventHandler<(Pick, bool)>,
) -> Element {
    let t = use_text();
    let earlier: Vec<Pick> = chosen
        .iter()
        .copied()
        .filter(|pick| !pick.offered(&candidates))
        .collect();
    if candidates.is_empty() && earlier.is_empty() && error.is_none() {
        return rsx! {};
    }
    rsx! {
        ChoiceGroup { id: id.clone(), legend: t.get(Msg::SourcesLabel).into_owned(), error,
            if !candidates.materials.is_empty() {
                p { class: "type-label", "{t.get(Msg::MaterialCandidates)}" }
                for material in candidates.materials.iter() {
                    {
                        let pick = Pick::Material { handle: material.handle, version: material.version };
                        rsx! {
                            CheckOption {
                                key: "m{material.handle}",
                                id: "{id}-material-{material.handle}",
                                label: t.get(material_label(material)).into_owned(),
                                checked: chosen.contains(&pick),
                                onchange: move |event: FormEvent| ontoggle.call((pick, event.checked())),
                            }
                        }
                    }
                }
            }
            if !candidates.statements.is_empty() {
                p { class: "type-label", "{t.get(Msg::StatementCandidates)}" }
                for statement in candidates.statements.iter() {
                    {
                        let pick = Pick::Statement { number: statement.statement, version: statement.version };
                        rsx! {
                            CheckOption {
                                key: "s{statement.statement}",
                                id: "{id}-statement-{statement.statement}",
                                label: t.get(statement_label(statement)).into_owned(),
                                checked: chosen.contains(&pick),
                                onchange: move |event: FormEvent| ontoggle.call((pick, event.checked())),
                            }
                        }
                    }
                }
            }
            for (index , pick) in earlier.into_iter().enumerate() {
                CheckOption {
                    key: "e{index}",
                    id: "{id}-earlier-{index}",
                    label: t.get(Msg::ChosenEarlier).into_owned(),
                    checked: true,
                    onchange: move |event: FormEvent| ontoggle.call((pick, event.checked())),
                }
            }
        }
    }
}

/// A concept form as drawn: the term (a creation), the meaning, the reason
/// (a correction) and the sources, then who will see it before the submit.
#[component]
pub(crate) fn ConceptFormView(
    base: String,
    kind: ConceptKind,
    draft: ConceptDraft,
    candidates: Candidates,
    issues: Issues<ConceptField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<ConceptEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: ConceptField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(kind.name()).into_owned(),
            submit: t.get(kind.submit()).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::PublicConcept).into_owned(),
            if kind == ConceptKind::Create {
                InputControl {
                    id: ConceptField::Term.id(&base),
                    label: t.get(Msg::TermLabel).into_owned(),
                    value: Some(draft.term.clone()),
                    error: error(ConceptField::Term),
                    oninput: move |event: FormEvent| onedit.call(ConceptEdit::Term(event.value())),
                }
            }
            InputControl {
                id: ConceptField::Meaning.id(&base),
                label: t.get(Msg::MeaningLabel).into_owned(),
                multiline: true,
                value: Some(draft.text.clone()),
                error: error(ConceptField::Meaning),
                oninput: move |event: FormEvent| onedit.call(ConceptEdit::Text(event.value())),
            }
            if kind == ConceptKind::Correct {
                InputControl {
                    id: ConceptField::Reason.id(&base),
                    label: t.get(Msg::CorrectionReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(ConceptField::Reason),
                    oninput: move |event: FormEvent| onedit.call(ConceptEdit::Reason(event.value())),
                }
            }
            SourcesGroup {
                id: ConceptField::Sources.id(&base),
                candidates,
                chosen: draft.sources.chosen.clone(),
                error: error(ConceptField::Sources),
                ontoggle: move |(source, on): (Pick, bool)| onedit.call(ConceptEdit::Source(source, on)),
            }
        }
    }
}

/// "Create a concept" on the frame's state, in the relation-list's head.
#[component]
pub(crate) fn CreateConceptForm(
    topic_id: Uuid,
    candidates: Candidates,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "create-concept".to_owned();
    let form = use_form(
        frame.concept_forms.create,
        Uuid::nil(),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ConceptCtx {
        candidates: candidates.clone(),
        target: Target::default(),
        current: None,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::CreateConceptOpen,
            outcome: Msg::OutcomeConceptRecorded,
            offered: true,
            on_demand,
            data: reads,
            ConceptFormView {
                base,
                kind: ConceptKind::Create,
                draft,
                candidates,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// "Add a meaning" of one concept on the frame's state, at the end of the
/// concept's record.
#[component]
pub(crate) fn AddMeaningForm(
    topic_id: Uuid,
    concept: u64,
    candidates: Candidates,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = format!("add-meaning-{concept}");
    let form = use_form(
        frame.concept_forms.add,
        number_key(concept),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ConceptCtx {
        candidates: candidates.clone(),
        target: Target {
            concept,
            ..Target::default()
        },
        current: None,
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::AddMeaningOpen,
            outcome: Msg::OutcomeMeaningAdded,
            offered: true,
            on_demand,
            data: reads,
            ConceptFormView {
                base,
                kind: ConceptKind::Add,
                draft,
                candidates,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// "Correct this meaning" on the frame's state, at the end of the meaning's
/// record. Its success sentence says the linked decision context changed once
/// the read shows that the confirmed version reached it; opening the form
/// again forgets it.
#[component]
pub(crate) fn CorrectMeaningForm(
    topic_id: Uuid,
    concept: u64,
    meaning: MeaningWire,
    candidates: Candidates,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let number = meaning.meaning;
    let base = format!("correct-meaning-{number}");
    let form = use_form(
        frame.concept_forms.correct,
        number_key(number),
        topic_id,
        base.clone(),
        reload_generation,
    );
    let ctx = ConceptCtx {
        candidates: candidates.clone(),
        target: Target {
            concept,
            meaning: number,
            version: meaning.current.version,
        },
        current: Some(Rc::new(meaning.current.clone())),
    };
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let corrected = frame.concept_forms.corrected;
    use_effect(move || {
        let mut corrected = corrected;
        if on_demand().open && corrected.peek().contains_key(&number) {
            corrected.write().remove(&number);
        }
    });
    let outcome = correction_outcome(&corrected.read(), concept, &meaning);
    let (editing, submitting) = (form.clone(), form);
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::CorrectMeaningOpen,
            outcome,
            offered: true,
            on_demand,
            data: reads,
            ConceptFormView {
                base,
                kind: ConceptKind::Correct,
                draft,
                candidates,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

// ── The relation and link forms as drawn ───────────────────────────────────

/// Every meaning of the read at its current version, as options.
fn end_options(t: Text, concepts: &[ConceptWire]) -> Vec<(String, String)> {
    current_ends(concepts)
        .iter()
        .map(|end| (end_key(end), end_label(t, end, concepts)))
        .collect()
}

fn type_options(t: Text) -> Vec<(String, String)> {
    TYPES
        .iter()
        .map(|relation_type| {
            (
                type_key(*relation_type).to_owned(),
                t.get(type_label(*relation_type)).into_owned(),
            )
        })
        .collect()
}

/// The link target candidates of the read, as options.
fn target_options(t: Text, candidates: &[LinkTargetCandidateWire]) -> Vec<(String, String)> {
    candidates
        .iter()
        .map(|candidate| {
            (
                target_key(candidate.kind, candidate.handle, candidate.version),
                candidate_label(t, candidate),
            )
        })
        .collect()
}

/// A select of the read's choices that keeps a pinned choice the read no
/// longer offers: it stays selected, first, named as chosen earlier (no
/// number of the read it came from), and is sent as pinned, for the server to
/// refuse as a conflict, instead of silently showing another.
#[component]
pub(crate) fn PinnedSelect(
    id: String,
    label: String,
    options: Vec<(String, String)>,
    value: String,
    #[props(default)] error: Option<String>,
    onchange: EventHandler<FormEvent>,
) -> Element {
    let t = use_text();
    let mut shown = options;
    if !value.is_empty() && !shown.iter().any(|(key, _)| *key == value) {
        shown.insert(0, (value.clone(), t.get(Msg::ChosenEarlier).into_owned()));
    }
    rsx! {
        SelectControl {
            id,
            label,
            options: shown,
            value,
            placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
            error,
            onchange: move |event: FormEvent| onchange.call(event),
        }
    }
}

/// Which of the relation and link forms is drawn: the fields it has and its
/// words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeFormKind {
    RecordRelation,
    CorrectRelation,
    RetractRelation,
    RecordLink,
    CorrectLink,
    RetractLink,
}

impl ChangeFormKind {
    fn open(self) -> Msg {
        match self {
            Self::RecordRelation => Msg::RecordRelationOpen,
            Self::CorrectRelation => Msg::CorrectRelationOpen,
            Self::RetractRelation => Msg::RetractRelationOpen,
            Self::RecordLink => Msg::LinkMeaningOpen,
            Self::CorrectLink => Msg::CorrectLinkOpen,
            Self::RetractLink => Msg::RetractLinkOpen,
        }
    }

    fn name(self) -> Msg {
        match self {
            Self::RecordRelation => Msg::RecordRelationFormName,
            Self::CorrectRelation => Msg::CorrectRelationFormName,
            Self::RetractRelation => Msg::RetractRelationFormName,
            Self::RecordLink => Msg::LinkMeaningFormName,
            Self::CorrectLink => Msg::CorrectLinkFormName,
            Self::RetractLink => Msg::RetractLinkFormName,
        }
    }

    fn submit(self) -> Msg {
        match self {
            Self::RecordRelation => Msg::RecordRelationSubmit,
            Self::CorrectRelation => Msg::CorrectRelationSubmit,
            Self::RetractRelation => Msg::RetractRelationSubmit,
            Self::RecordLink => Msg::LinkMeaningSubmit,
            Self::CorrectLink => Msg::CorrectLinkSubmit,
            Self::RetractLink => Msg::RetractLinkSubmit,
        }
    }

    fn outcome(self) -> Msg {
        match self {
            Self::RecordRelation => Msg::OutcomeRelationRecorded,
            Self::CorrectRelation => Msg::OutcomeRelationCorrected,
            Self::RetractRelation => Msg::OutcomeRelationRetracted,
            Self::RecordLink => Msg::OutcomeLinkRecorded,
            Self::CorrectLink => Msg::OutcomeLinkCorrected,
            Self::RetractLink => Msg::OutcomeLinkRetracted,
        }
    }

    /// A relation form's ends and type.
    fn relation(self) -> bool {
        matches!(self, Self::RecordRelation | Self::CorrectRelation)
    }

    /// A link form's meaning and target.
    fn link(self) -> bool {
        matches!(self, Self::RecordLink | Self::CorrectLink)
    }

    fn retract(self) -> bool {
        matches!(self, Self::RetractRelation | Self::RetractLink)
    }

    fn reason(self) -> bool {
        !matches!(self, Self::RecordRelation | Self::RecordLink)
    }

    /// A retraction records only its reason and cannot be undone.
    fn note(self) -> Msg {
        if self.retract() {
            Msg::PublicRetract
        } else {
            Msg::PublicRelation
        }
    }

    fn action(self) -> ActionKind {
        if self.retract() {
            ActionKind::Danger
        } else {
            ActionKind::Primary
        }
    }
}

/// A relation or link form as drawn: the ends and type of a relation, or the
/// meaning, the target and the chosen target's version of a link, then the
/// condition, the change reason (a correction or retraction) and the sources,
/// then who will see it before the submit. A retraction has only its reason.
#[component]
pub(crate) fn ChangeFormView(
    base: String,
    kind: ChangeFormKind,
    draft: ChangeDraft,
    read: ChangeRead,
    issues: Issues<ChangeField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<ChangeEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: ChangeField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: ChangeField| field.id(&base);
    let picked = |end: Option<MeaningEndWire>| end.map(|end| end_key(&end)).unwrap_or_default();
    let ends = end_options(t, &read.concepts);
    let placeholder = t.get(Msg::FormChooseExplicitly).into_owned();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(kind.name()).into_owned(),
            submit: t.get(kind.submit()).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            kind: kind.action(),
            submit_note: t.get(kind.note()).into_owned(),
            if kind.relation() || kind.link() {
                PinnedSelect {
                    id: id(ChangeField::From),
                    label: t.get(Msg::FromMeaningLabel).into_owned(),
                    options: ends.clone(),
                    value: picked(draft.from),
                    error: error(ChangeField::From),
                    onchange: move |event: FormEvent| onedit.call(ChangeEdit::From(event.value())),
                }
            }
            if kind.relation() {
                SelectControl {
                    id: id(ChangeField::RelationType),
                    label: t.get(Msg::RelationTypeLabel).into_owned(),
                    options: type_options(t),
                    value: draft.relation_type.map(type_key).unwrap_or_default().to_owned(),
                    placeholder,
                    error: error(ChangeField::RelationType),
                    onchange: move |event: FormEvent| onedit.call(ChangeEdit::RelationType(event.value())),
                }
                PinnedSelect {
                    id: id(ChangeField::To),
                    label: t.get(Msg::ToMeaningLabel).into_owned(),
                    options: ends,
                    value: picked(draft.to),
                    error: error(ChangeField::To),
                    onchange: move |event: FormEvent| onedit.call(ChangeEdit::To(event.value())),
                }
            }
            if kind.link() {
                PinnedSelect {
                    id: id(ChangeField::Target),
                    label: t.get(Msg::LinkedTargetLabel).into_owned(),
                    options: target_options(t, &read.targets),
                    value: draft
                        .target
                        .map(|target| target_key(target.kind, target.handle, target.version))
                        .unwrap_or_default(),
                    error: error(ChangeField::Target),
                    onchange: move |event: FormEvent| onedit.call(ChangeEdit::Target(event.value())),
                }
                if let Some(target) = draft.target {
                    dl { id: "{base}-target-version", class: "facts",
                        dt { "{t.get(Msg::TargetVersionLabel)}" }
                        dd { "{target.version}" }
                    }
                }
            }
            if !kind.retract() {
                InputControl {
                    id: id(ChangeField::Condition),
                    label: t.get(Msg::ConditionOptionalLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.condition.clone()),
                    error: error(ChangeField::Condition),
                    oninput: move |event: FormEvent| onedit.call(ChangeEdit::Condition(event.value())),
                }
            }
            if kind.reason() {
                InputControl {
                    id: id(ChangeField::Reason),
                    label: t.get(Msg::ChangeReasonLabel).into_owned(),
                    multiline: true,
                    value: Some(draft.reason.clone()),
                    error: error(ChangeField::Reason),
                    oninput: move |event: FormEvent| onedit.call(ChangeEdit::Reason(event.value())),
                }
            }
            if !kind.retract() {
                SourcesGroup {
                    id: id(ChangeField::Sources),
                    candidates: read.candidates.clone(),
                    chosen: draft.sources.chosen.clone(),
                    error: error(ChangeField::Sources),
                    ontoggle: move |(source, on): (Pick, bool)| onedit.call(ChangeEdit::Source(source, on)),
                }
            }
        }
    }
}

/// Where a relation or link form is opened (`base`), which form it is,
/// whether the read allows it (it stays offered while a request of it is in
/// flight or unconfirmed) and the read it is drafted against.
struct ChangeSlot {
    base: String,
    kind: ChangeFormKind,
    allowed: bool,
    ctx: ChangeCtx,
}

/// One relation or link form on the frame's state for `key`.
fn change_form<S>(
    store: FormStore<S>,
    key: Uuid,
    topic_id: Uuid,
    slot: ChangeSlot,
    reads: LandingReads,
    reload_generation: u64,
) -> Element
where
    S: FormSpec<Draft = ChangeDraft, Field = ChangeField, Edit = ChangeEdit, Ctx = ChangeCtx>,
{
    let ChangeSlot {
        base,
        kind,
        allowed,
        ctx,
    } = slot;
    let form = use_form(store, key, topic_id, base.clone(), reload_generation);
    let (draft, issues, status, busy) = form.shown(&ctx);
    let offered = action_offered(allowed, &form.slot.model.read());
    let on_demand = form.slot.on_demand;
    let read = ctx.read.clone();
    let (editing, submitting) = (form.clone(), form);
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: kind.open(),
            outcome: kind.outcome(),
            offered,
            on_demand,
            data: reads,
            ChangeFormView {
                base,
                kind,
                draft,
                read,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// "Record a relation" on the frame's state, after the relations.
#[component]
pub(crate) fn RecordRelationForm(
    topic_id: Uuid,
    read: ChangeRead,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    change_form(
        frame.concept_forms.record_relation,
        Uuid::nil(),
        topic_id,
        ChangeSlot {
            base: "record-relation".to_owned(),
            kind: ChangeFormKind::RecordRelation,
            allowed: true,
            ctx: ChangeCtx::record(read),
        },
        reads,
        reload_generation,
    )
}

/// "Link a meaning" on the frame's state, after the links.
#[component]
pub(crate) fn RecordLinkForm(
    topic_id: Uuid,
    read: ChangeRead,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    change_form(
        frame.concept_forms.record_link,
        Uuid::nil(),
        topic_id,
        ChangeSlot {
            base: "record-link".to_owned(),
            kind: ChangeFormKind::RecordLink,
            allowed: true,
            ctx: ChangeCtx::record(read),
        },
        reads,
        reload_generation,
    )
}

/// "Correct this relation" and "Retract this relation" on the frame's state,
/// in the relation's row. Neither is offered once the read shows the relation
/// retracted, unless a request of it is in flight or its outcome unknown.
#[component]
pub(crate) fn RelationForms(
    topic_id: Uuid,
    relation: RelationWire,
    read: ChangeRead,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let number = relation.relation;
    let allowed = relation.retracted.is_none();
    let ctx = ChangeCtx {
        read,
        row: Row {
            number,
            version: relation.current.version,
        },
        relation: Some(Rc::new(relation.current)),
        link: None,
    };
    let correct = change_form(
        frame.concept_forms.correct_relation,
        number_key(number),
        topic_id,
        ChangeSlot {
            base: format!("correct-relation-{number}"),
            kind: ChangeFormKind::CorrectRelation,
            allowed,
            ctx: ctx.clone(),
        },
        reads.clone(),
        reload_generation,
    );
    let retract = change_form(
        frame.concept_forms.retract_relation,
        number_key(number),
        topic_id,
        ChangeSlot {
            base: format!("retract-relation-{number}"),
            kind: ChangeFormKind::RetractRelation,
            allowed,
            ctx,
        },
        reads,
        reload_generation,
    );
    rsx! {
        {correct}
        {retract}
    }
}

/// "Correct this link" and "Retract this link" on the frame's state, in the
/// link's row (keyed by the link's number in the read). Neither is offered
/// once the read shows the link retracted, unless a request of it is in
/// flight or its outcome unknown.
#[component]
pub(crate) fn LinkForms(
    topic_id: Uuid,
    link: MeaningLinkWire,
    read: ChangeRead,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let number = link.link;
    let allowed = link.retracted.is_none();
    let ctx = ChangeCtx {
        read,
        row: Row {
            number,
            version: link.current.version,
        },
        relation: None,
        link: Some(Rc::new(link.current)),
    };
    let correct = change_form(
        frame.concept_forms.correct_link,
        number_key(number),
        topic_id,
        ChangeSlot {
            base: format!("correct-link-{number}"),
            kind: ChangeFormKind::CorrectLink,
            allowed,
            ctx: ctx.clone(),
        },
        reads.clone(),
        reload_generation,
    );
    let retract = change_form(
        frame.concept_forms.retract_link,
        number_key(number),
        topic_id,
        ChangeSlot {
            base: format!("retract-link-{number}"),
            kind: ChangeFormKind::RetractLink,
            allowed,
            ctx,
        },
        reads,
        reload_generation,
    );
    rsx! {
        {correct}
        {retract}
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
