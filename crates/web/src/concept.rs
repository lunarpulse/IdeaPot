// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 concepts and meanings: the terms a topic's members use and what each
//! member means by them. Every meaning is independent: a concept never merges
//! with another of the same spelling, and recording a meaning is not
//! agreement or verification. A meaning shows its current version and its
//! earlier versions with who recorded each, why it was corrected and the
//! sources its recorder chose.
//!
//! The term, the meaning and the correction reason are content a member
//! writes and saves on purpose for every current topic member; only the
//! sources of a version depend on the viewer. A source the viewer may not use
//! is absent (never a placeholder or a count), so a block of sources renders
//! only when it has an entry.
//!
//! Material sources are chosen by the candidate numbers of one read, so every
//! command carries the `candidate_snapshot` the selection was pinned under at
//! the first edit. A later read never re-bases it: a selection that no longer
//! names what it named is sent as pinned and the server refuses it as a
//! conflict. A read that fails to refresh shows no material source title and
//! no candidate until one succeeds.
//!
//! The creation command's retained request belongs to the records component,
//! the add-meaning command's to the item of its concept and the correction
//! command's to the item of its meaning. They stay mounted while the
//! reflected read comes and goes (a live update or a reload never drops a
//! request whose outcome is unknown); only sending that exact request again
//! confirms it. Items are dropped with their concept when access is lost, so
//! only the creation recovery survives it (the server would refuse a retry
//! of the others anyway). A correction also keeps the meaning version and the
//! source selection it was drafted against for as long as its request is
//! retained.
//!
//! The relations between meanings and the links from meanings to claims,
//! the decision wording, the official record and client statements live in
//! the `relations` submodule, a section mounted beside the concept records
//! the same way, sharing the source choices and their pins.
use crate::command::{
    check, use_controller, Command, Controller, Outcome, OutcomeLine, Recovery, RecoveryWording,
    Retry, Wording,
};
use crate::impact::read_minimum;
use crate::workbench::{utc, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::concept::*;
use ideapot_wire::ChangeKind;
use std::collections::BTreeSet;

mod relations;
use relations::*;

/// `Topic` renames a removed member and moves the topic version; `Concept`
/// changes the terms, meanings, relations and links; `Material` and `Share`
/// change which materials a viewer may cite and their numbers; `ClientRelay`
/// changes the statements a source or a link cites; `Claim` (a claim's
/// review) and `Agreement` (the decision wording, its officialization and a
/// reconsideration) change the current version a link's target has now.
const WAKE_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Concept,
    ChangeKind::Material,
    ChangeKind::Share,
    ChangeKind::ClientRelay,
    ChangeKind::Claim,
    ChangeKind::Agreement,
];

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ConceptService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ConceptService::new(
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
fn result_of(receipt: ideapot_application::ConceptReceipt) -> ConceptResultWire {
    ConceptResultWire {
        concept: receipt.concept,
        meaning: receipt.meaning,
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn create_concept(
    request: CreateConceptWire,
) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::create_concept(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CreateConceptRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            term: request.term,
            text: request.text,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn add_meaning(request: AddMeaningWire) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::add_meaning(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::AddMeaningRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            concept: request.concept,
            text: request.text,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_meaning(
    request: CorrectMeaningWire,
) -> Result<ConceptResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_meaning(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectMeaningRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            concept: request.concept,
            meaning: request.meaning,
            version: request.version,
            text: request.text,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

#[cfg(feature = "server")]
fn relation_result_of(receipt: ideapot_application::RelationReceipt) -> RelationResultWire {
    RelationResultWire {
        relation: receipt.relation,
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

#[cfg(feature = "server")]
fn link_result_of(receipt: ideapot_application::LinkReceipt) -> LinkResultWire {
    LinkResultWire {
        version: receipt.version,
        cursor: receipt.cursor,
    }
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn record_relation(
    request: RecordRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::record_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            from: request.from,
            to: request.to,
            relation_type: request.relation_type,
            condition: request.condition,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_relation(
    request: CorrectRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            relation: request.relation,
            version: request.version,
            from: request.from,
            to: request.to,
            relation_type: request.relation_type,
            condition: request.condition,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn retract_relation(
    request: RetractRelationWire,
) -> Result<RelationResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::retract_relation(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RetractRelationRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            relation: request.relation,
            version: request.version,
            reason: request.reason,
        },
    )
    .await
    .map(relation_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn record_link(request: RecordLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::record_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RecordLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            meaning: request.meaning,
            target: request.target,
            target_snapshot: request.target_snapshot,
            condition: request.condition,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn correct_link(request: CorrectLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::correct_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::CorrectLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            link: request.link,
            link_snapshot: request.link_snapshot,
            version: request.version,
            meaning: request.meaning,
            target: request.target,
            target_snapshot: request.target_snapshot,
            condition: request.condition,
            reason: request.reason,
            candidate_snapshot: request.candidate_snapshot,
            sources: request.sources,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A missing principal is "not found"; the service's error is passed on in
/// its own wording.
#[server]
pub async fn retract_link(request: RetractLinkWire) -> Result<LinkResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    ideapot_application::retract_link(
        &crate::command::topic_command_ports()?,
        &principal,
        ideapot_application::RetractLinkRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            link: request.link,
            link_snapshot: request.link_snapshot,
            version: request.version,
            reason: request.reason,
        },
    )
    .await
    .map(link_result_of)
    .map_err(|error| ServerFnError::new(error.to_string()))
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_concepts(topic_id: String) -> Result<ConceptsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_concepts_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ConceptsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

// ── Wording ────────────────────────────────────────────────────────────────

const HEADING: &str = "Concepts and relations (S-06)";
const DESCRIPTION: &str =
    "Different meanings remain separate; recording a meaning is not agreement or verification.";
const NO_CONCEPTS: &str = "No concepts in this topic yet.";
const LOADING: &str = "Loading concepts…";
const LOAD_FAILED: &str = "Concepts could not be loaded.";
const CONFLICT_TEXT: &str = "The concept or source changed. Reload and choose again.";
const PUBLIC_WARNING: &str =
    "This term, meaning and correction reason will be visible to all current topic members.";

const CREATE: &str = "Create concept";
const ADD: &str = "Add meaning";
const CORRECT: &str = "Correct meaning";
const CREATED: &str = "Concept recorded.";
const ADDED: &str = "Meaning added.";
const CORRECTED: &str = "Meaning corrected.";
/// The status of a confirmed correction once the re-read shows that its
/// recorded links reach the decision and S-09 has its recorded change.
const CORRECTED_DECISION: &str = "Meaning corrected. Linked decision context changed.";

/// The S-06 screen of a topic; other screens link here.
pub(crate) fn concepts_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/concepts")
}
/// One meaning on S-06 (`li#meaning-{n}`), by its topic-wide public number.
pub(crate) fn meaning_href(topic_id: impl std::fmt::Display, meaning: u64) -> String {
    format!("{}#meaning-{meaning}", concepts_href(topic_id))
}
pub(crate) const OPEN_CONCEPT: &str = "Open concept (S-06)";

const IMPACT_HEADING: &str = "Correction impact";
const IMPACT_NO_LINKS: &str =
    "No recorded links reach claims or decisions; other dependence is not known.";
const IMPACT_LINKS: &str = "Recorded links at the earlier meaning";
const IMPACT_GENERATED: &str = "Generated artifact drafts";
const IMPACT_GENERATED_UNAVAILABLE: &str = "Generated artifact drafts could not be assessed.";
const OPEN_CHANGE: &str = "Open recorded change (S-09)";
/// The labels of a linked claim's state and condition, here and on S-06
/// links: written as read, never as a verified fact.
const CLAIM_STATE: &str = "Claim state";
const CONDITION_FACT: &str = "Condition";

const TERM: &str = "Term";
const MEANING: &str = "Meaning";
const REASON: &str = "Correction reason";
const SOURCES: &str = "Sources";
const SOURCE_VERSION: &str = "Source version";
const VERSION: &str = "Version";
const RECORDED_BY: &str = "Recorded by";
const PREVIOUS: &str = "Previous versions";
const MATERIAL_CANDIDATES: &str = "Material candidates";
const STATEMENT_CANDIDATES: &str = "Statement candidates";

const CREATE_ID: &str = "concept-create";

/// The server's wording for an empty, control-character and too long text.
const TERM_WORDING: Wording = [
    "Enter the term.",
    "Remove control characters and line breaks from the term.",
    "Keep the term to 120 characters or fewer.",
];
const MEANING_WORDING: Wording = [
    "Enter the meaning.",
    "Remove control characters from the meaning.",
    "Keep the meaning to 4000 characters or fewer.",
];
const REASON_WORDING: Wording = [
    "Enter why the meaning is corrected.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
const TOO_MANY_SOURCES: &str = "Choose at most 10 sources.";
const DUPLICATE_SOURCE: &str = "Choose each source only once.";

const CREATE_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry creating the concept to confirm sends your earlier request unchanged; it cannot record a second concept.",
    label: "Retry creating the concept to confirm",
    busy: "Confirming the concept…",
};
const ADD_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry adding the meaning to confirm sends your earlier request unchanged; it cannot record a second meaning.",
    label: "Retry adding the meaning to confirm",
    busy: "Confirming the meaning…",
};
const CORRECT_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Retry correcting the meaning to confirm sends your earlier request unchanged; it cannot record a second correction.",
    label: "Retry correcting the meaning to confirm",
    busy: "Confirming the correction…",
};
const CREATE_UNKNOWN: &str =
    "Outcome unknown. Retry creating the concept to confirm it before creating another.";
const ADD_UNKNOWN: &str =
    "Outcome unknown. Retry adding the meaning to confirm it before adding another.";
const CORRECT_UNKNOWN: &str =
    "Outcome unknown. Retry correcting the meaning to confirm it before correcting again.";

/// One shown source: a statement by its number, a material by its title, both
/// with the version the recorder cited and, when it moved on, the version it
/// has now. A material's candidate number is never shown.
fn source_text(source: &ConceptSourceWire) -> String {
    let what = match (source.kind, source.title.as_deref()) {
        (ConceptSourceKindWire::Statement, _) => format!("Statement {}", source.handle),
        (ConceptSourceKindWire::Material, Some(title)) => format!("Material: {title}"),
        (ConceptSourceKindWire::Material, None) => "Material unavailable".to_owned(),
    };
    if source.current_version == source.version {
        format!("{what} · Version {}", source.version)
    } else {
        format!(
            "{what} · Version {} (now version {})",
            source.version, source.current_version
        )
    }
}

/// The label of a selectable material.
fn material_label(material: &ConceptMaterialCandidateWire) -> String {
    format!("{} · {SOURCE_VERSION} {}", material.title, material.version)
}

/// The label of a selectable statement.
fn statement_label(statement: &ConceptStatementCandidateWire) -> String {
    format!(
        "Statement {} · {SOURCE_VERSION} {}",
        statement.statement, statement.version
    )
}

// ── Client validation: the server's limits, order and wording ──────────────

/// A text checked for control characters in what was typed before it is
/// trimmed, then trimmed and counted in characters, as the server does.
fn check_raw(
    errors: &mut Fields,
    field: &'static str,
    raw: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    if ideapot_wire::client_text_has_controls(raw, block) {
        errors.insert(field.into(), wording[1].into());
        return None;
    }
    check(errors, field, raw, max_chars, block, wording)
}

fn text_of(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}

/// At most 10 sources, each (kind, handle) once; the count is judged first.
fn validate_sources(sources: &[ConceptSourceChoiceWire]) -> Result<(), &'static str> {
    if sources.len() > CONCEPT_MAX_SOURCES {
        return Err(TOO_MANY_SOURCES);
    }
    let mut seen = Vec::with_capacity(sources.len());
    for source in sources {
        let key = (
            source.kind == ConceptSourceKindWire::Material,
            source.handle,
        );
        if seen.contains(&key) {
            return Err(DUPLICATE_SOURCE);
        }
        seen.push(key);
    }
    Ok(())
}

fn source_error(errors: &mut Fields, sources: &[ConceptSourceChoiceWire]) {
    if let Err(message) = validate_sources(sources) {
        errors.insert(SOURCES.into(), message.into());
    }
}

/// A creation's checked term and meaning.
fn validate_create(
    fields: &Fields,
    sources: &[ConceptSourceChoiceWire],
) -> Result<(String, String), Fields> {
    let mut errors = Fields::new();
    let term = check_raw(
        &mut errors,
        TERM,
        &text_of(fields, TERM),
        CONCEPT_TERM_MAX_CHARS,
        false,
        TERM_WORDING,
    );
    let text = check_raw(
        &mut errors,
        MEANING,
        &text_of(fields, MEANING),
        CONCEPT_MEANING_MAX_CHARS,
        true,
        MEANING_WORDING,
    );
    source_error(&mut errors, sources);
    match (term, text) {
        (Some(term), Some(text)) if errors.is_empty() => Ok((term, text)),
        _ => Err(errors),
    }
}

/// An added meaning's checked text.
fn validate_add(fields: &Fields, sources: &[ConceptSourceChoiceWire]) -> Result<String, Fields> {
    let mut errors = Fields::new();
    let text = check_raw(
        &mut errors,
        MEANING,
        &text_of(fields, MEANING),
        CONCEPT_MEANING_MAX_CHARS,
        true,
        MEANING_WORDING,
    );
    source_error(&mut errors, sources);
    match text {
        Some(text) if errors.is_empty() => Ok(text),
        _ => Err(errors),
    }
}

/// A correction's checked text and reason.
fn validate_correct(
    fields: &Fields,
    sources: &[ConceptSourceChoiceWire],
) -> Result<(String, String), Fields> {
    let mut errors = Fields::new();
    let text = check_raw(
        &mut errors,
        MEANING,
        &text_of(fields, MEANING),
        CONCEPT_MEANING_MAX_CHARS,
        true,
        MEANING_WORDING,
    );
    let reason = check_raw(
        &mut errors,
        REASON,
        &text_of(fields, REASON),
        CONCEPT_REASON_MAX_CHARS,
        true,
        REASON_WORDING,
    );
    source_error(&mut errors, sources);
    match (text, reason) {
        (Some(text), Some(reason)) if errors.is_empty() => Ok((text, reason)),
        _ => Err(errors),
    }
}

// ── Source selection ───────────────────────────────────────────────────────

/// The candidates of one read: the snapshot they were numbered under, the
/// materials by candidate number and the statements by number.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidates {
    snapshot: u64,
    materials: Vec<ConceptMaterialCandidateWire>,
    statements: Vec<ConceptStatementCandidateWire>,
}

impl Candidates {
    fn of(data: &ConceptsWire) -> Self {
        Self {
            snapshot: data.candidate_snapshot,
            materials: data.material_candidates.clone(),
            statements: data.statement_candidates.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        self.materials.is_empty() && self.statements.is_empty()
    }

    fn has_material(&self, handle: u64, version: u64) -> bool {
        self.materials
            .iter()
            .any(|material| material.handle == handle && material.version == version)
    }

    fn has_statement(&self, number: u64, version: u64) -> bool {
        self.statements
            .iter()
            .any(|statement| statement.statement == number && statement.version == version)
    }
}

/// One chosen source. Materials order before statements, so one selection
/// always makes the same list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Pick {
    Material { handle: u64, version: u64 },
    Statement { number: u64, version: u64 },
}

impl Pick {
    fn choice(self) -> ConceptSourceChoiceWire {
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
}

/// A member's own selection and the candidate snapshot it was made under.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourcePick {
    snapshot: u64,
    chosen: BTreeSet<Pick>,
}

/// What a read that failed to refresh shows of the sources: no material
/// source title, no candidate, until a read succeeds. Terms, meanings,
/// relations, links, conditions, reasons, the statements' numbers and the
/// shared link target candidates stay; the material sources of every meaning,
/// relation and link version go, and so do the generated draft parts a
/// correction reached (the viewer may have lost those drafts): a correction
/// that listed some says they could not be assessed instead.
fn without_sources(data: &ConceptsWire) -> ConceptsWire {
    let statements_only = |sources: &mut Vec<ConceptSourceWire>| {
        sources.retain(|source| source.kind == ConceptSourceKindWire::Statement)
    };
    let mut shown = data.clone();
    shown.material_candidates.clear();
    shown.statement_candidates.clear();
    for concept in &mut shown.concepts {
        for meaning in &mut concept.meanings {
            for version in std::iter::once(&mut meaning.current).chain(meaning.previous.iter_mut())
            {
                statements_only(&mut version.sources);
                if let Some(impact) = &mut version.correction_impact {
                    if !impact.generated_drafts.is_empty() {
                        impact.generated_drafts.clear();
                        impact.generated_drafts_unavailable = true;
                    }
                }
            }
        }
    }
    for relation in &mut shown.relations {
        for version in std::iter::once(&mut relation.current).chain(relation.previous.iter_mut()) {
            statements_only(&mut version.sources);
        }
    }
    for link in &mut shown.links {
        for version in std::iter::once(&mut link.current).chain(link.previous.iter_mut()) {
            statements_only(&mut version.sources);
        }
    }
    shown
}

/// What a correction form starts with: the sources of the version it
/// corrects, only where each is still selectable.
fn preselected(version: &MeaningVersionWire, candidates: &Candidates) -> BTreeSet<Pick> {
    preselected_sources(&version.sources, candidates)
}

/// The cited sources that are still selectable: a statement at the version it
/// was cited; a material when it has not moved on from the version cited and
/// is still a candidate.
fn preselected_sources(sources: &[ConceptSourceWire], candidates: &Candidates) -> BTreeSet<Pick> {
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

/// The selection on screen and in the request: the member's own, exactly as
/// pinned, once they chose, otherwise the form's starting selection. A later
/// read never re-bases it: a pinned selection that no longer names what it
/// named is refused by the server as a conflict.
fn selected_of(pick: Option<&SourcePick>, initial: &BTreeSet<Pick>) -> BTreeSet<Pick> {
    match pick {
        Some(pick) => pick.chosen.clone(),
        None => initial.clone(),
    }
}

/// The candidate snapshot the selection was made under: the pinned one, or
/// the read's while nothing is pinned.
fn snapshot_of(pick: Option<&SourcePick>, candidates: &Candidates) -> u64 {
    pick.map_or(candidates.snapshot, |pick| pick.snapshot)
}

fn sources_of(selected: &BTreeSet<Pick>) -> Vec<ConceptSourceChoiceWire> {
    selected.iter().map(|chosen| chosen.choice()).collect()
}

/// The selection after one source was checked or unchecked.
fn toggled(selected: &BTreeSet<Pick>, source: Pick, on: bool, snapshot: u64) -> SourcePick {
    let mut chosen = selected.clone();
    if on {
        chosen.insert(source);
    } else {
        chosen.remove(&source);
    }
    SourcePick { snapshot, chosen }
}

/// The first edit pins what the draft is made against: the version the input
/// is drafted for and the selection and snapshot it started from. Later reads
/// move neither while the draft or its retained request exists.
fn pin_draft<T: Command + 'static>(
    retry: Signal<Retry<T>>,
    pick: Signal<Option<SourcePick>>,
    version: u64,
    candidates: &Candidates,
    selected: &BTreeSet<Pick>,
) {
    let mut retry = retry;
    let mut pick = pick;
    if retry.peek().draft.is_none() {
        retry.write().drafting(version);
    }
    if pick.peek().is_none() {
        pick.set(Some(SourcePick {
            snapshot: candidates.snapshot,
            chosen: selected.clone(),
        }));
    }
}

/// A draft's selection lives and dies with its draft: when the retained
/// command forgets its draft (a confirmed command, or an explicit reload that
/// clears a definite conflict) the pinned selection (or any other pin of the
/// draft, such as the snapshots a link form chose under) goes with it. A
/// pending or unknown request keeps both.
fn use_pick_reset<T: Command + 'static, P: 'static>(
    retry: Signal<Retry<T>>,
    pick: Signal<Option<P>>,
) {
    use_effect(move || {
        let forgotten = retry.read().draft.is_none();
        let mut pick = pick;
        if forgotten && pick.peek().is_some() {
            pick.set(None);
        }
    });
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

impl Command for AddMeaningWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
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

/// A request with a placeholder command id; the retained request supplies the
/// real one.
fn create_request(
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

fn add_request(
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

/// The meaning a correction is of: its concept, its number and the version
/// the member read as current.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Target {
    concept: u64,
    meaning: u64,
    version: u64,
}

fn correct_request(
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

// ── Components ─────────────────────────────────────────────────────────────

/// The S-06 route. Mounted only while the route is open, so its live re-reads
/// cost nothing on the topic screen.
#[component]
pub fn Concepts(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), WAKE_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(ConceptsWire, String)>);
    // The cursor of the viewer's last confirmed command, with the live
    // minimum it was confirmed under.
    let mut committed = use_signal(|| None::<(Option<String>, String)>);
    let topic = Uuid::parse_str(&topic_id).ok();
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let (minimum, from_live) = read_minimum(minimum(), committed());
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if from_live {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_concepts_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if from_live {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    if denied {
        // Lost access removes the body at once.
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    rsx! {
        main { class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-4xl px-4 py-8",
                Link { to: crate::Route::Topic { id: topic_id.clone() }, class: "text-ui text-ink-soft underline", "← Topic" }
                section { id: "concepts", "data-component": "concepts", "data-hydrated": "{hydrated}", "aria-labelledby": "concepts-heading", class: "mt-4",
                    h1 { id: "concepts-heading", class: "text-display", "{HEADING}" }
                    p { id: "concepts-description", "{DESCRIPTION}" }
                    if denied {
                        p { role: "alert", "Topic unavailable" }
                    } else if let Some((data, cursor)) = snapshot() {
                        div { "data-reflected-cursor": "{cursor}",
                            p { "Topic v{data.topic_version} · Read at {utc(data.read_at_micros)}" }
                            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2", onclick: move |_| reload += 1, "Reload concepts" }
                        }
                    } else if failed {
                        p { role: "alert", "{LOAD_FAILED}" }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry concepts" }
                    } else {
                        p { role: "status", "{LOADING}" }
                    }
                    // Mounted outside the branches above, so neither a live
                    // read, a reload nor lost access drops a retained request.
                    if let Some(topic) = topic {
                        ConceptRecords { topic_id: topic, data: snapshot().map(|(data, _)| if failed && !denied { without_sources(&data) } else { data }), reload_generation: reload(),
                            oncommitted: move |cursor: String| committed.set(Some((minimum.peek().clone(), cursor)))
                        }
                        // The relations and links section keeps its record
                        // commands mounted the same way; it shows its empty
                        // state only for a read that succeeded.
                        RelationRecords { topic_id: topic, data: snapshot().map(|(data, _)| if failed && !denied { without_sources(&data) } else { data }), fresh: !failed, reload_generation: reload(),
                            oncommitted: move |cursor: String| committed.set(Some((minimum.peek().clone(), cursor)))
                        }
                    }
                    if failed && !denied && snapshot.read().is_some() {
                        p { role: "alert", "{LOAD_FAILED}" }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry concepts" }
                    }
                }
            }
        }
    }
}

/// The creation controller, which stays mounted while the forms come and go,
/// while live reads replace `data` and while access is lost (`data` is then
/// `None`). The form and its recovery share one send path spawned from this
/// stable scope.
#[component]
fn ConceptRecords(
    topic_id: Uuid,
    data: Option<ConceptsWire>,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let create = use_controller::<CreateConceptWire>(reload_generation);
    let pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(create.retry, pick);
    let send = move |request: CreateConceptWire| {
        create.sending();
        spawn(async move {
            if let Some(result) =
                create.settle::<ConceptResultWire>(create_concept(request).await, CONFLICT_TEXT)
            {
                let mut pick = pick;
                pick.set(None);
                create.report(true, CREATED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover = move |_: ()| {
        if let Some(request) = create.recover() {
            send(request);
        }
    };
    let candidates = data.as_ref().map(Candidates::of);
    rsx! {
        CreateCommand { topic_id, candidates, controller: create, pick, oncreate: send, onrecover: recover }
        if let Some(data) = data {
            ConceptList { topic_id, data, reload_generation, oncommitted }
        }
    }
}

/// The closed creation form, or after an unknown outcome, in its place, the
/// action that sends the exact retained request again. Without data (lost
/// access) only the recovery and the last result show.
#[component]
fn CreateCommand(
    topic_id: Uuid,
    candidates: Option<Candidates>,
    controller: Controller<CreateConceptWire>,
    pick: Signal<Option<SourcePick>>,
    oncreate: EventHandler<CreateConceptWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let Controller {
        mut retry,
        fields,
        mut errors,
        outcome,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    rsx! {
        section { id: "concept-create-section", "aria-label": "{CREATE}", class: "mt-5",
            if !unknown {
                if let Some(candidates) = candidates {
                    {
                        let current = pick.read().clone();
                        let selected = selected_of(current.as_ref(), &BTreeSet::new());
                        let snapshot = snapshot_of(current.as_ref(), &candidates);
                        let pinned = candidates.clone();
                        let toggled_candidates = candidates.clone();
                        let pinned_selected = selected.clone();
                        let toggled_selected = selected.clone();
                        rsx! {
                            RecordForm {
                                name: CREATE, scope: CREATE_ID.to_owned(), fields, errors, pending, term: true, reason: false,
                                candidates: candidates.clone(), selected: selected.clone(),
                                onedit: move |_| pin_draft(retry, pick, 0, &pinned, &pinned_selected),
                                ontoggle: move |(source, on): (Pick, bool)| {
                                    let mut pick = pick;
                                    pin_draft(retry, pick, 0, &toggled_candidates, &toggled_selected);
                                    pick.set(Some(toggled(&toggled_selected, source, on, snapshot)));
                                },
                                onsubmit: move |_| {
                                    let sources = sources_of(&selected);
                                    let (term, text) = match validate_create(&fields.read(), &sources) {
                                        Ok(input) => input,
                                        Err(found) => { errors.set(found); return; }
                                    };
                                    errors.write().clear();
                                    let request = retry.write().submit(0, |_| create_request(topic_id, term, text, snapshot, sources));
                                    if let Some(request) = request { oncreate.call(request); }
                                },
                            }
                        }
                    }
                }
            } else {
                Recovery { unknown: CREATE_UNKNOWN, id: CREATE_ID.to_owned(), wording: CREATE_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: CREATE_ID.to_owned(), slot: outcome }
        }
    }
}

/// The concepts in concept-number order. Each item keeps its own controllers.
#[component]
fn ConceptList(
    topic_id: Uuid,
    data: ConceptsWire,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let candidates = Candidates::of(&data);
    rsx! {
        if data.concepts.is_empty() {
            p { id: "concepts-none", class: "mt-5", "{NO_CONCEPTS}" }
        } else {
            ol { id: "concept-list", "aria-label": "Concepts", class: "mt-5 flex flex-col gap-5",
                for concept in data.concepts.iter() {
                    ConceptItem { key: "{concept.concept}", topic_id, concept: concept.clone(), candidates: candidates.clone(), reload_generation, oncommitted }
                }
            }
        }
    }
}

/// The add-meaning controller of one concept, keyed by the concept's number,
/// so a live read never unmounts it. The form and its recovery share this
/// scope's one send path.
#[component]
fn ConceptItem(
    topic_id: Uuid,
    concept: ConceptWire,
    candidates: Candidates,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let controller = use_controller::<AddMeaningWire>(reload_generation);
    let pick = use_signal(|| None::<SourcePick>);
    use_pick_reset(controller.retry, pick);
    let send = move |request: AddMeaningWire| {
        controller.sending();
        spawn(async move {
            if let Some(result) =
                controller.settle::<ConceptResultWire>(add_meaning(request).await, CONFLICT_TEXT)
            {
                let mut pick = pick;
                pick.set(None);
                controller.report(true, ADDED.into());
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover = move |_: ()| {
        if let Some(request) = controller.recover() {
            send(request);
        }
    };
    rsx! {
        ConceptBody { topic_id, concept, candidates, reload_generation, oncommitted, controller, pick, onadd: send, onrecover: recover }
    }
}

/// One concept: its term and recorder, each of its meanings and the closed
/// form that adds a new independent meaning, or after an unknown outcome, in
/// its place, the action that sends the exact retained request again.
#[component]
fn ConceptBody(
    topic_id: Uuid,
    concept: ConceptWire,
    candidates: Candidates,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
    controller: Controller<AddMeaningWire>,
    pick: Signal<Option<SourcePick>>,
    onadd: EventHandler<AddMeaningWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let number = concept.concept;
    let Controller {
        mut retry,
        fields,
        mut errors,
        outcome,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let scope = format!("concept-{number}-add");
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &BTreeSet::new());
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let pinned = candidates.clone();
    let toggled_candidates = candidates.clone();
    let pinned_selected = selected.clone();
    let toggled_selected = selected.clone();
    let submitted_selected = selected.clone();
    rsx! {
        li { id: "concept-{number}", class: "rounded border border-rule p-5",
            h3 { class: "text-doc-h3", "Concept {number}: {concept.term}" }
            p { "{RECORDED_BY} {concept.recorded_by}" }
            ol { id: "concept-{number}-meanings", "aria-label": "Meanings of concept {number}", class: "mt-3 flex flex-col gap-4",
                for meaning in concept.meanings.iter() {
                    MeaningItem { key: "{meaning.meaning}", topic_id, concept: number, meaning: meaning.clone(), candidates: candidates.clone(), reload_generation, oncommitted }
                }
            }
            if !unknown {
                RecordForm {
                    name: ADD, scope: scope.clone(), fields, errors, pending, term: false, reason: false,
                    candidates: candidates.clone(), selected: selected.clone(),
                    onedit: move |_| pin_draft(retry, pick, 0, &pinned, &pinned_selected),
                    ontoggle: move |(source, on): (Pick, bool)| {
                        let mut pick = pick;
                        pin_draft(retry, pick, 0, &toggled_candidates, &toggled_selected);
                        pick.set(Some(toggled(&toggled_selected, source, on, snapshot)));
                    },
                    onsubmit: move |_| {
                        let sources = sources_of(&submitted_selected);
                        let text = match validate_add(&fields.read(), &sources) {
                            Ok(text) => text,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        let request = retry.write().submit(0, |_| add_request(topic_id, number, text, snapshot, sources));
                        if let Some(request) = request { onadd.call(request); }
                    },
                }
            } else {
                Recovery { unknown: ADD_UNKNOWN, id: scope.clone(), wording: ADD_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: scope, slot: outcome }
        }
    }
}

/// The correction controller of one meaning, keyed by the meaning's number.
/// It keeps the version and the source selection its draft started from.
/// After a confirmed correction it keeps the recorded version with the
/// status it reported, so the re-read that shows the version's impact can
/// say that the linked decision context changed.
#[component]
fn MeaningItem(
    topic_id: Uuid,
    concept: u64,
    meaning: MeaningWire,
    candidates: Candidates,
    reload_generation: u64,
    oncommitted: EventHandler<String>,
) -> Element {
    let controller = use_controller::<CorrectMeaningWire>(reload_generation);
    let pick = use_signal(|| None::<SourcePick>);
    // The version the last confirmed correction recorded and the sequence
    // number of the status it reported.
    let recorded = use_signal(|| None::<(Target, u64)>);
    use_pick_reset(controller.retry, pick);
    use_effect(use_reactive!(|meaning| {
        let Some((target, seq)) = recorded() else {
            return;
        };
        let mut outcome = controller.outcome;
        let shown = outcome.peek().clone();
        if let Some(shown) = shown.filter(|shown| shown.success && shown.seq == seq) {
            let text = corrected_text(&meaning, concept, target);
            if shown.text != text {
                outcome.set(Some(Outcome {
                    text: text.to_owned(),
                    ..shown
                }));
            }
        }
    }));
    let send = move |request: CorrectMeaningWire| {
        controller.sending();
        let mut recorded = recorded;
        recorded.set(None);
        spawn(async move {
            if let Some(result) = controller
                .settle::<ConceptResultWire>(correct_meaning(request).await, CONFLICT_TEXT)
            {
                let mut pick = pick;
                pick.set(None);
                controller.report(true, CORRECTED.into());
                let seq = controller.outcome.peek().as_ref().map(|shown| shown.seq);
                recorded.set(seq.map(|seq| {
                    let target = Target {
                        concept: result.concept,
                        meaning: result.meaning,
                        version: result.version,
                    };
                    (target, seq)
                }));
                oncommitted.call(result.cursor);
            }
        });
    };
    let recover = move |_: ()| {
        if let Some(request) = controller.recover() {
            send(request);
        }
    };
    rsx! {
        MeaningBody { topic_id, concept, meaning, candidates, controller, pick, oncorrect: send, onrecover: recover }
    }
}

/// The status of a confirmed correction: it says that the linked decision
/// context changed only when the read shows the exact version the command
/// recorded with an impact that reaches the decision and a recorded change
/// on S-09.
fn corrected_text(meaning: &MeaningWire, concept: u64, recorded: Target) -> &'static str {
    let reached = recorded.concept == concept
        && recorded.meaning == meaning.meaning
        && std::iter::once(&meaning.current)
            .chain(meaning.previous.iter())
            .filter(|version| version.version == recorded.version)
            .filter_map(|version| version.correction_impact.as_ref())
            .any(|impact| {
                impact.decision == CorrectionDecisionWire::Reached && impact.change_anchor.is_some()
            });
    if reached {
        CORRECTED_DECISION
    } else {
        CORRECTED
    }
}

/// One meaning: its current version, its earlier versions newest first and the
/// closed form that corrects it, or after an unknown outcome, in its place,
/// the action that sends the exact retained request again.
#[component]
fn MeaningBody(
    topic_id: Uuid,
    concept: u64,
    meaning: MeaningWire,
    candidates: Candidates,
    controller: Controller<CorrectMeaningWire>,
    pick: Signal<Option<SourcePick>>,
    oncorrect: EventHandler<CorrectMeaningWire>,
    onrecover: EventHandler<()>,
) -> Element {
    let number = meaning.meaning;
    let version = meaning.current.version;
    let Controller {
        mut retry,
        fields,
        mut errors,
        outcome,
        ..
    } = controller;
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let scope = format!("meaning-{number}-correct");
    let initial = preselected(&meaning.current, &candidates);
    let current = pick.read().clone();
    let selected = selected_of(current.as_ref(), &initial);
    let snapshot = snapshot_of(current.as_ref(), &candidates);
    let pinned = candidates.clone();
    let toggled_candidates = candidates.clone();
    let pinned_selected = selected.clone();
    let toggled_selected = selected.clone();
    let submitted_selected = selected.clone();
    rsx! {
        li { id: "meaning-{number}", class: "rounded border border-rule p-4",
            h4 { class: "font-semibold", "Meaning {number}" }
            VersionView { id: format!("meaning-{number}-current"), version: meaning.current.clone() }
            if let Some(impact) = meaning.current.correction_impact.clone() {
                CorrectionImpact { topic_id, id: format!("meaning-{number}-v{version}-impact"), impact }
            }
            if !meaning.previous.is_empty() {
                section { id: "meaning-{number}-previous-section", "aria-labelledby": "meaning-{number}-previous-heading", class: "mt-3",
                    h5 { id: "meaning-{number}-previous-heading", class: "font-semibold", "{PREVIOUS}" }
                    ol { id: "meaning-{number}-previous", "aria-labelledby": "meaning-{number}-previous-heading", class: "mt-2 flex flex-col gap-3",
                        for earlier in meaning.previous.iter() {
                            li { key: "{earlier.version}", id: "meaning-{number}-v{earlier.version}", class: "rounded border border-rule p-3",
                                VersionView { id: format!("meaning-{number}-v{}-record", earlier.version), version: earlier.clone() }
                                if let Some(impact) = earlier.correction_impact.clone() {
                                    CorrectionImpact { topic_id, id: format!("meaning-{number}-v{}-impact", earlier.version), impact }
                                }
                            }
                        }
                    }
                }
            }
            if !unknown {
                RecordForm {
                    name: CORRECT, scope: scope.clone(), fields, errors, pending, term: false, reason: true,
                    candidates: candidates.clone(), selected: selected.clone(),
                    onedit: move |_| pin_draft(retry, pick, version, &pinned, &pinned_selected),
                    ontoggle: move |(source, on): (Pick, bool)| {
                        let mut pick = pick;
                        pin_draft(retry, pick, version, &toggled_candidates, &toggled_selected);
                        pick.set(Some(toggled(&toggled_selected, source, on, snapshot)));
                    },
                    onsubmit: move |_| {
                        let sources = sources_of(&submitted_selected);
                        let (text, reason) = match validate_correct(&fields.read(), &sources) {
                            Ok(input) => input,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        let request = retry.write().submit(version, |version| {
                            let target = Target { concept, meaning: number, version };
                            correct_request(topic_id, target, text, reason, snapshot, sources)
                        });
                        if let Some(request) = request { oncorrect.call(request); }
                    },
                }
            } else {
                Recovery { unknown: CORRECT_UNKNOWN, id: scope.clone(), wording: CORRECT_RECOVERY, pending, onretry: move |_| onrecover.call(()) }
            }
            OutcomeLine { id: scope, slot: outcome }
        }
    }
}

/// Whether a correction's recorded links reached a claim, the decision
/// wording, the official record or a client statement.
fn impact_has_links(impact: &CorrectionImpactWire) -> bool {
    !(impact.claims.is_empty()
        && impact.wordings.is_empty()
        && impact.officials.is_empty()
        && impact.statements.is_empty())
}

fn decision_attr(decision: CorrectionDecisionWire) -> &'static str {
    match decision {
        CorrectionDecisionWire::Reached => "reached",
        CorrectionDecisionWire::Undetermined => "undetermined",
        CorrectionDecisionWire::NotReached => "not_reached",
    }
}

/// The decision line of a correction whose recorded links reached
/// something; a correction without links says so in its own sentence.
fn decision_text(decision: CorrectionDecisionWire) -> &'static str {
    match decision {
        CorrectionDecisionWire::Reached => "Decision impact: reached",
        CorrectionDecisionWire::Undetermined => "Decision impact: undetermined",
        CorrectionDecisionWire::NotReached => {
            "Decision impact: not reached by recorded links; other dependence is not known."
        }
    }
}

fn claim_review_attr(review: ideapot_wire::ImpactClaimReviewWire) -> &'static str {
    match review {
        ideapot_wire::ImpactClaimReviewWire::ReviewNeeded => "review_needed",
        ideapot_wire::ImpactClaimReviewWire::ReviewedSince => "reviewed_since",
        ideapot_wire::ImpactClaimReviewWire::NotApplicable => "not_applicable",
    }
}

fn claim_review_text(review: ideapot_wire::ImpactClaimReviewWire) -> Option<&'static str> {
    match review {
        ideapot_wire::ImpactClaimReviewWire::ReviewNeeded => Some("Review needed"),
        ideapot_wire::ImpactClaimReviewWire::ReviewedSince => Some("Reviewed since"),
        ideapot_wire::ImpactClaimReviewWire::NotApplicable => None,
    }
}

fn impact_reconsideration_text(reconsideration: ideapot_wire::ImpactReconsiderationWire) -> String {
    let number = reconsideration.reconsideration;
    if reconsideration.opened_by_this_change {
        format!("Opened reconsideration {number}")
    } else {
        format!("Joined open reconsideration {number}")
    }
}

/// What the correction that recorded one version reached: the targets of the
/// links that were active just before it (claims by the claim numbers of
/// this read), or the sentence that none did, the meanings that depend on
/// it, whether it reaches the decision, its reconsideration, its recorded
/// change on S-09 and the generated draft parts it reaches. Nothing is named
/// by an id.
#[component]
fn CorrectionImpact(topic_id: Uuid, id: String, impact: CorrectionImpactWire) -> Element {
    let linked = impact_has_links(&impact);
    rsx! {
        section { id: "{id}", "data-correction-decision": decision_attr(impact.decision), "aria-labelledby": "{id}-heading", class: "mt-2 rounded border border-rule p-3",
            p { id: "{id}-heading", class: "font-semibold", "{IMPACT_HEADING}" }
            if linked {
                p { id: "{id}-links-label", "{IMPACT_LINKS}" }
                ul { id: "{id}-links", class: "list-disc pl-5",
                    for claim in impact.claims.iter() {
                        li { key: "claim-{claim.claim}", id: "{id}-claim-{claim.claim}", "data-claim-review": claim_review_attr(claim.review),
                            p { "Linked claim {claim.claim} v{claim.linked_version}" }
                            p { class: "whitespace-pre-wrap", "{claim.text}" }
                            if let Some(state) = &claim.epistemic_state {
                                p { "{CLAIM_STATE}: {state}" }
                            }
                            if let Some(condition) = &claim.condition {
                                p { class: "whitespace-pre-wrap", "{CONDITION_FACT}: {condition}" }
                            }
                            if let Some(text) = claim_review_text(claim.review) {
                                p { "{text}" }
                            }
                        }
                    }
                    for wording in impact.wordings.iter() {
                        li { key: "wording-{wording}", "Decision wording v{wording}" }
                    }
                    for official in impact.officials.iter() {
                        li { key: "official-{official}", "Official record v{official}" }
                    }
                    for statement in impact.statements.iter() {
                        li { key: "statement-{statement.statement}-{statement.version}", "Client statement {statement.statement} v{statement.version}" }
                    }
                }
            } else {
                p { id: "{id}-none", "{IMPACT_NO_LINKS}" }
            }
            if !impact.dependent_meanings.is_empty() {
                ul { id: "{id}-dependents", class: "list-disc pl-5",
                    for dependent in impact.dependent_meanings.iter() {
                        li { key: "{dependent.concept}-{dependent.meaning}", "Dependent meaning {dependent.concept}.{dependent.meaning}" }
                    }
                }
            }
            if linked {
                p { id: "{id}-decision", "{decision_text(impact.decision)}" }
            }
            if let Some(reconsideration) = impact.reconsideration {
                p { id: "{id}-reconsideration", "{impact_reconsideration_text(reconsideration)}" }
            }
            if let Some(anchor) = &impact.change_anchor {
                a { id: "{id}-change", class: "block underline", href: "{crate::impact::impact_href(topic_id)}#{anchor}", "{OPEN_CHANGE}" }
            }
            if !impact.generated_drafts.is_empty() {
                p { class: "mt-2 font-semibold", "{IMPACT_GENERATED}" }
                crate::impact::GeneratedDraftList { topic_id, id: id.clone(), drafts: impact.generated_drafts.clone() }
            }
            if impact.generated_drafts_unavailable {
                p { id: "{id}-generated-drafts-unavailable", role: "status", "{IMPACT_GENERATED_UNAVAILABLE}" }
            }
        }
    }
}

/// One version as labelled facts. The sources block renders only for a
/// version with a source the viewer may use.
#[component]
fn VersionView(id: String, version: MeaningVersionWire) -> Element {
    rsx! {
        dl { id: "{id}", class: "mt-2",
            dt { class: "font-semibold", "{MEANING}" }
            dd { class: "whitespace-pre-wrap", "{version.text}" }
            dt { class: "mt-2 font-semibold", "{VERSION}" }
            dd { "{version.version}" }
            dt { class: "mt-2 font-semibold", "{RECORDED_BY}" }
            dd { "{version.recorded_by}" }
            if let Some(reason) = &version.reason {
                dt { class: "mt-2 font-semibold", "{REASON}" }
                dd { class: "whitespace-pre-wrap", "{reason}" }
            }
            if !version.sources.is_empty() {
                dt { class: "mt-2 font-semibold", "{SOURCES}" }
                dd {
                    ul { class: "list-disc pl-5",
                        for source in version.sources.iter() {
                            li { key: "{source.handle}-{source.version}-{source.title.is_some()}", "{source_text(source)}" }
                        }
                    }
                }
            }
        }
    }
}

/// A closed form: the fields of its command, the source choices, the public
/// warning immediately before the save action. The caller owns what a
/// submission does.
#[component]
fn RecordForm(
    name: &'static str,
    scope: String,
    fields: Signal<Fields>,
    errors: Signal<Fields>,
    pending: bool,
    term: bool,
    reason: bool,
    candidates: Candidates,
    selected: BTreeSet<Pick>,
    ontoggle: EventHandler<(Pick, bool)>,
    onedit: EventHandler<()>,
    onsubmit: EventHandler<()>,
) -> Element {
    let public = format!("{scope}-public");
    rsx! {
        details { class: "mt-4 rounded border border-rule p-4",
            summary { "{name}" }
            form { "aria-label": "{name}",
                oninput: move |_| onedit.call(()),
                onchange: move |_| onedit.call(()),
                onsubmit: move |event| { event.prevent_default(); onsubmit.call(()); },
                fieldset { disabled: pending,
                    if term {
                        TextField { name: TERM, fields, errors, scope: scope.clone() }
                    }
                    TextField { name: MEANING, fields, errors, scope: scope.clone(), multiline: true }
                    if reason {
                        TextField { name: REASON, fields, errors, scope: scope.clone(), multiline: true }
                    }
                    SourceChoices { scope: scope.clone(), errors, candidates, selected, ontoggle }
                    p { id: "{public}", class: "mt-3", "{PUBLIC_WARNING}" }
                    button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", "aria-describedby": "{public}",
                        "{name}"
                    }
                }
            }
        }
    }
}

/// The source choices of one form: the candidates of the read as checkboxes
/// showing the selection (pinned or starting), and the source problem as an
/// alert beside them. Nothing renders for a read without candidates.
#[component]
fn SourceChoices(
    scope: String,
    errors: Signal<Fields>,
    candidates: Candidates,
    selected: BTreeSet<Pick>,
    ontoggle: EventHandler<(Pick, bool)>,
) -> Element {
    let source_error = errors.read().get(SOURCES).cloned();
    rsx! {
        if !candidates.is_empty() {
            fieldset { class: "mt-3", "aria-describedby": source_error.as_ref().map(|_| format!("{scope}-sources-error")),
                legend { "{SOURCES}" }
                if !candidates.materials.is_empty() {
                    p { class: "font-semibold", "{MATERIAL_CANDIDATES}" }
                    ul {
                        for material in candidates.materials.iter() {
                            {
                                let pick = Pick::Material { handle: material.handle, version: material.version };
                                rsx! {
                                    li { key: "m{material.handle}",
                                        label {
                                            input { r#type: "checkbox", checked: selected.contains(&pick),
                                                onchange: move |event: Event<FormData>| ontoggle.call((pick, event.checked()))
                                            }
                                            " {material_label(material)}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !candidates.statements.is_empty() {
                    p { class: "font-semibold", "{STATEMENT_CANDIDATES}" }
                    ul {
                        for statement in candidates.statements.iter() {
                            {
                                let pick = Pick::Statement { number: statement.statement, version: statement.version };
                                rsx! {
                                    li { key: "s{statement.statement}",
                                        label {
                                            input { r#type: "checkbox", checked: selected.contains(&pick),
                                                onchange: move |event: Event<FormData>| ontoggle.call((pick, event.checked()))
                                            }
                                            " {statement_label(statement)}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(text) = source_error {
            p { id: "{scope}-sources-error", role: "alert", "{text}" }
        }
    }
}

#[cfg(test)]
mod tests;
