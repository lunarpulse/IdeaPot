// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 concepts and meanings: the terms a topic's members use and what each
//! member means by them, every meaning independent, each with its versions,
//! who recorded each version, why it was corrected and the sources the
//! recorder chose.
//!
//! Recording a meaning is not agreement or verification: nothing here is
//! merged by spelling, ranked or compared. Every current topic member reads
//! the same terms, meanings, versions and reasons (shared content a member
//! wrote and saved on purpose); only the `sources` of a version and the
//! source candidates depend on the viewer, and a source the viewer may not see
//! is absent, never a placeholder or a count.
//!
//! Concept numbers and meaning numbers are separate, topic-wide public
//! handles; `(concept, meaning, version)` names one exact version. A material
//! is never named by an id: the viewer's candidate numbers are valid only
//! with the `candidate_snapshot` of the read they came from. People appear as
//! handles (a former member as `a former member`); no account, material,
//! event or content id leaves the server. Optional fields always serialize
//! (as `null`) so the key set of every type is fixed.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Longest term, in characters (one line).
pub const CONCEPT_TERM_MAX_CHARS: usize = 120;
/// Longest meaning, in characters.
pub const CONCEPT_MEANING_MAX_CHARS: usize = 4000;
/// Longest correction reason, in characters.
pub const CONCEPT_REASON_MAX_CHARS: usize = 1000;
/// Most sources one meaning version lists.
pub const CONCEPT_MAX_SOURCES: usize = 10;
/// The largest `candidate_snapshot` the server names a candidate set with:
/// 2^53 - 1, the largest integer a client that reads JSON numbers as doubles
/// holds exactly. A read never carries a larger one.
pub const CONCEPT_CANDIDATE_SNAPSHOT_MAX: u64 = (1 << 53) - 1;

/// What a chosen or shown source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConceptSourceKindWire {
    /// A client statement; its handle is its S-11 statement number.
    Statement,
    /// A material; its handle is a candidate number of one read.
    Material,
}

/// One source a recorder chose: a statement number or a material candidate
/// number, with the version the recorder saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptSourceChoiceWire {
    pub kind: ConceptSourceKindWire,
    pub handle: u64,
    pub version: u64,
}

/// Create a concept and its first meaning. `candidate_snapshot` is
/// `ConceptsWire::candidate_snapshot` of the read the `sources` were chosen
/// from; it is only judged when `sources` is not empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateConceptWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub term: String,
    pub text: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Add a new, independent meaning under the chosen concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddMeaningWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub concept: u64,
    pub text: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Correct one meaning, with a reason. `version` is the meaning's current
/// version the member read; `sources` is the whole list of the new version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectMeaningWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
    pub text: String,
    pub reason: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// The receipt of any of the three commands: the numbers and version the
/// command recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptResultWire {
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
    pub cursor: String,
}

/// A source of one version as this viewer sees it. Only a source the viewer
/// may use now is present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptSourceWire {
    pub kind: ConceptSourceKindWire,
    /// The statement number, or the material's candidate number of this read.
    pub handle: u64,
    /// The material's title; `null` for a statement.
    pub title: Option<String>,
    /// The version the recorder cited.
    pub version: u64,
    /// The version the source has now.
    pub current_version: u64,
}

/// One version of a meaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningVersionWire {
    pub version: u64,
    pub text: String,
    /// The handle of who recorded this version, or `a former member`.
    pub recorded_by: String,
    /// Why this version corrected the one before; `null` for version 1.
    pub reason: Option<String>,
    pub sources: Vec<ConceptSourceWire>,
}

/// One meaning: its current version and every earlier one, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningWire {
    pub meaning: u64,
    pub current: MeaningVersionWire,
    pub previous: Vec<MeaningVersionWire>,
}

/// One concept with its meanings in meaning-number order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptWire {
    pub concept: u64,
    pub term: String,
    pub recorded_by: String,
    pub meanings: Vec<MeaningWire>,
}

/// A material the viewer may cite, numbered for this read only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptMaterialCandidateWire {
    pub handle: u64,
    pub title: String,
    pub version: u64,
}

/// A client statement any member may cite, at its current wording version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptStatementCandidateWire {
    pub statement: u64,
    pub version: u64,
}

/// What S-06 shows: every concept of the topic, concepts in number order, and
/// the viewer's source candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptsWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    /// Names the viewer's candidate set of this read (at most
    /// `CONCEPT_CANDIDATE_SNAPSHOT_MAX`); a command that chooses sources
    /// carries it and is refused when the set changed.
    pub candidate_snapshot: u64,
    pub concepts: Vec<ConceptWire>,
    pub material_candidates: Vec<ConceptMaterialCandidateWire>,
    pub statement_candidates: Vec<ConceptStatementCandidateWire>,
}
