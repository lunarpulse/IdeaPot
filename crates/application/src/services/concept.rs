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
//! The read takes one snapshot (concepts, candidates and the visibility of
//! every cited source come from it) and one light access recheck. A source
//! the viewer cannot use now (a private material of someone else, a
//! withdrawn or lost one) is absent from every viewer's DTO as if it was
//! never listed: no placeholder, no count, no position.
mod commands;
mod digest;
mod read;
mod sources;

pub use commands::{add_meaning, correct_meaning, create_concept};
pub use read::ConceptService;

use super::workbench::WorkbenchError;
use super::{one_line, text_block, LineProblem};
use crate::{DomainEvent, Uuid, WorkbenchSnapshot};
use ideapot_domain::concept::{self, concept_stream_id, ConceptState};
use ideapot_wire::ConceptSourceChoiceWire;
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

/// What the idempotency receipt stores; the cursor comes from the commit.
#[derive(Serialize, Deserialize)]
struct StoredReceipt {
    concept: u64,
    meaning: u64,
    version: u64,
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
fn fold_concepts(snapshot: &WorkbenchSnapshot) -> Result<ConceptState, WorkbenchError> {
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
