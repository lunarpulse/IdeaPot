// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Concepts and meanings (S-06): any current topic member creates a concept
//! with its first meaning, adds a new independent meaning under a concept they
//! choose, and corrects any meaning with a reason. Recording a meaning is not
//! agreement or verification; same spellings are never merged.
//!
//! Every concept of a topic lives on the topic's one concept stream. A
//! command is judged on one `workbench_snapshot` taken after the person check,
//! the raw control-character check (before trimming), the trimmed length check
//! and the member check; only then is an idempotent replay served, so a
//! removed member's retry is `not found` and a current member gets the
//! original receipt whatever changed since. The batch holds the term, meaning
//! and reason bodies (`ContentWrite`: two for a creation, one for an added
//! meaning, two for a correction), one event and the receipt, atomically.
//!
//! A command without sources declares the topic stream (the membership facts)
//! and the concept stream (the numbers and versions) and has no topic-wide
//! guard: a write to the material, relay or any other stream never conflicts
//! with it, while a write to the topic stream (membership) or to the concept
//! stream does. A command
//! that chooses sources also declares the cited source streams and the
//! topic-wide snapshot guard, because the viewer's candidate set (which
//! materials the viewer may cite and their numbers) is fixed by
//! `candidate_snapshot`: a changed set, a stale meaning version, or any
//! topic change between the judgement and the commit is a `Conflict`; a source
//! the viewer cannot use is one fixed `Invalid`.
//!
//! A correction of a meaning that an active link ties to the current decision
//! wording, the current official record or a claim of a premise chain also
//! writes, in the same atomic batch, the `ConceptCorrected` topic context
//! advance and the reconsideration reaction (see [`impact`]); a correction
//! that reaches nothing there writes nothing beyond the concept stream, and
//! the receipt and the request digest are the same either way.
//!
//! The read takes one snapshot (concepts, candidates and the visibility of
//! every cited source come from it) and one light access recheck. A source
//! the viewer cannot use now (a private material of someone else, a
//! withdrawn or lost one) is absent from every viewer's DTO as if it was
//! never listed: no placeholder, no count, no position.
mod commands;
mod digest;
pub(crate) mod impact;
mod links;
mod read;
mod relations;
mod sources;
mod targets;

pub use commands::{add_meaning, correct_meaning, create_concept};
pub use links::{correct_link, record_link, retract_link};
pub use read::ConceptService;
pub use relations::{correct_relation, record_relation, retract_relation};

use super::workbench::WorkbenchError;
use super::{one_line, text_block, LineProblem};
use crate::{DomainEvent, Uuid, WorkbenchSnapshot};
use ideapot_domain::concept::{self, concept_stream_id, ConceptState};
use ideapot_wire::{
    ConceptSourceChoiceWire, LinkTargetChoiceWire, MeaningEndWire, RelationTypeWire,
};
use serde::{Deserialize, Serialize};

const SERVICE: &str = "concept";
const CREATE: &str = "CreateConcept";
const ADD: &str = "AddMeaning";
const CORRECT: &str = "CorrectMeaning";
const NOT_HUMAN: &str = "Only a person can record concepts and meanings.";

const TERM_MESSAGES: [&str; 3] = [
    "Enter the term.",
    "Remove control characters and line breaks from the term.",
    "Keep the term to 120 characters or fewer.",
];
const MEANING_MESSAGES: [&str; 3] = [
    "Enter the meaning.",
    "Remove control characters from the meaning.",
    "Keep the meaning to 4000 characters or fewer.",
];
const REASON_MESSAGES: [&str; 3] = [
    "Enter why the meaning is corrected.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
/// The one sentence for every source that is missing, not the viewer's to
/// use, withdrawn, not at the chosen version or of another topic.
pub(crate) const SOURCE_UNAVAILABLE: &str = "The selected source is unavailable.";
const TOO_MANY_SOURCES: &str = "Choose at most 10 sources.";
const DUPLICATE_SOURCE: &str = "Choose each source only once.";
const CONDITION_MESSAGES: [&str; 3] = [
    "Enter the condition.",
    "Remove control characters from the condition.",
    "Keep the condition to 4000 characters or fewer.",
];
const CHANGE_REASON_MESSAGES: [&str; 3] = [
    "Enter why this is changed.",
    "Remove control characters from the reason.",
    "Keep the reason to 1000 characters or fewer.",
];
/// The one sentence for every link target that is missing, not the viewer's
/// to use, not at the chosen version or of another topic.
pub(crate) const TARGET_UNAVAILABLE: &str = "The selected target is unavailable.";
const SELF_RELATION: &str = "A meaning cannot be related to itself.";
const DUPLICATE_RELATION: &str =
    "That relation is already recorded. Correct the existing relation instead.";
const DUPLICATE_LINK: &str = "That link is already recorded. Correct the existing link instead.";
const RETRACTED: &str = "A retracted relation or link cannot be changed.";
/// A relation or link the topic does not hold (or the viewer does not see).
const NO_RELATION: &str = "That relation or link is not in this topic.";
const RELATION_NOT_HUMAN: &str = "Only a person can record relations and links.";
const RECORD_RELATION: &str = "RecordRelation";
const CORRECT_RELATION: &str = "CorrectRelation";
const RETRACT_RELATION: &str = "RetractRelation";
const RECORD_LINK: &str = "RecordLink";
const CORRECT_LINK: &str = "CorrectLink";
const RETRACT_LINK: &str = "RetractLink";
/// A target the topic does not hold.
const NO_TARGET: &str = "That concept or meaning is not in this topic.";
/// The one sentence for a deterministic domain refusal of an input the
/// current topic state cannot record.
const CANNOT_RECORD: &str = "The concept cannot be recorded from the current topic input.";

/// Creates a concept and its first meaning. `candidate_snapshot` is the
/// `ConceptsWire::candidate_snapshot` the `sources` were chosen from; it is
/// judged only when `sources` is not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateConceptRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub term: String,
    pub text: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Adds a new, independent meaning under concept `concept`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddMeaningRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub concept: u64,
    pub text: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Corrects meaning `meaning` of concept `concept`. `version` is the
/// meaning's current version the member read; `sources` is the whole list of
/// the new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectMeaningRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
    pub text: String,
    pub reason: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Receipt of a concept command: the numbers and version it recorded; the
/// cursor is filled from the commit receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptReceipt {
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
    pub cursor: String,
}

/// Records a directed relation between two meanings at their current
/// versions. `condition` is optional (empty is none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRelationRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub from: MeaningEndWire,
    pub to: MeaningEndWire,
    pub relation_type: RelationTypeWire,
    pub condition: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Corrects relation `relation` at the `version` the member read with a whole
/// new value and a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectRelationRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub relation: u64,
    pub version: u64,
    pub from: MeaningEndWire,
    pub to: MeaningEndWire,
    pub relation_type: RelationTypeWire,
    pub condition: String,
    pub reason: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Retracts relation `relation` at the `version` the member read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetractRelationRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub relation: u64,
    pub version: u64,
    pub reason: String,
}

/// Links a meaning at its current version to a target the member chose from
/// the `target_snapshot` read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLinkRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub meaning: MeaningEndWire,
    pub target: LinkTargetChoiceWire,
    pub target_snapshot: u64,
    pub condition: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Corrects link number `link` of the `link_snapshot` read at the `version`
/// the member read with a whole new value and a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectLinkRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub link: u64,
    pub link_snapshot: u64,
    pub version: u64,
    pub meaning: MeaningEndWire,
    pub target: LinkTargetChoiceWire,
    pub target_snapshot: u64,
    pub condition: String,
    pub reason: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Retracts link number `link` of the `link_snapshot` read at the `version`
/// the member read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetractLinkRequest {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub link: u64,
    pub link_snapshot: u64,
    pub version: u64,
    pub reason: String,
}

/// Receipt of a relation command: the relation number and the version it
/// recorded (a retraction: the version it closed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationReceipt {
    pub relation: u64,
    pub version: u64,
    pub cursor: String,
}

/// Receipt of a link command: the version it recorded (a retraction: the
/// version it closed). A link has no number outside one read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkReceipt {
    pub version: u64,
    pub cursor: String,
}

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    concept: u64,
    meaning: u64,
    version: u64,
}

/// An optional multi-line text: empty after trimming is none; otherwise the
/// same raw control check (before trimming) and length bound as `block`.
fn optional_block(
    text: &str,
    max: usize,
    messages: [&str; 3],
) -> Result<Option<String>, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, true) {
        return Err(super::topic_command::line_problem_error(
            LineProblem::Control,
            messages,
        ));
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    block(text, max, messages).map(Some)
}

fn block(text: &str, max: usize, messages: [&str; 3]) -> Result<String, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, true) {
        return Err(super::topic_command::line_problem_error(
            LineProblem::Control,
            messages,
        ));
    }
    text_block(text, max)
        .map(str::to_owned)
        .map_err(|found| super::topic_command::line_problem_error(found, messages))
}

fn line(text: &str, max: usize, messages: [&str; 3]) -> Result<String, WorkbenchError> {
    if ideapot_wire::client_text_has_controls(text, false) {
        return Err(super::topic_command::line_problem_error(
            LineProblem::Control,
            messages,
        ));
    }
    one_line(text, max)
        .map(str::to_owned)
        .map_err(|found| super::topic_command::line_problem_error(found, messages))
}

/// The topic's concept stream folded in ledger order from the snapshot the
/// caller already took; a stored stream the domain refuses is `Unavailable`.
pub(crate) fn fold_concepts(snapshot: &WorkbenchSnapshot) -> Result<ConceptState, WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let stream_id = concept_stream_id(topic_id);
    let mut state = ConceptState::default();
    for recorded in &snapshot.events {
        if let DomainEvent::Concept(event) = &recorded.event {
            // A concept event of another stream or topic in this topic's
            // snapshot is a storage fault, never an event to skip.
            if recorded.header.stream_id != stream_id || event.topic_id() != topic_id {
                return Err(WorkbenchError::Unavailable);
            }
            concept::evolve(&mut state, recorded.header.event_id, event)
                .map_err(|_| WorkbenchError::Unavailable)?;
        }
    }
    Ok(state)
}
