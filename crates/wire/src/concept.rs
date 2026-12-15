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
//! A relation is a directed, typed record from one meaning at an exact version
//! to another with an optional human-written condition and chosen sources; a
//! link ties a meaning at an exact version to a claim, the decision wording,
//! the official record or a client statement at the version the member chose.
//! Relations and links have versions, corrections with reasons and
//! retractions with reasons. A claim and a link are named only by numbers of
//! one read (`candidate`/`link_snapshot`, `target_snapshot`), never by an id;
//! a link the viewer may not see is absent with no placeholder or count.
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
/// Longest relation or link condition, in characters (optional; an empty
/// condition is no condition).
pub const CONCEPT_CONDITION_MAX_CHARS: usize = 4000;
/// Most sources one meaning, relation or link version lists.
pub const CONCEPT_MAX_SOURCES: usize = 10;
/// The largest `candidate_snapshot` the server names a candidate set with:
/// 2^53 - 1, the largest integer a client that reads JSON numbers as doubles
/// holds exactly. A read never carries a larger one.
pub const CONCEPT_CANDIDATE_SNAPSHOT_MAX: u64 = (1 << 53) - 1;

/// The one sentence for every source that is missing, not the viewer's to
/// use, withdrawn, not at the chosen version or of another topic.
pub const CONCEPT_SOURCE_UNAVAILABLE: &str = "The selected source is unavailable.";
/// The one sentence for every link target that is missing, not the viewer's
/// to use, not at the chosen version or of another topic.
pub const CONCEPT_TARGET_UNAVAILABLE: &str = "The selected target is unavailable.";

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
    /// The source is an online (connector) material the viewer can use, so
    /// what cites it stays out of AI inputs and hand-offs. Omitted when
    /// false, so the keys of every other source are unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connector: bool,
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
    /// What the correction that recorded this version reached, derived on
    /// every read from the recorded links that were active just before it;
    /// omitted for version 1, which corrects nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction_impact: Option<CorrectionImpactWire>,
}

/// Whether a correction reaches the decision (the current decision wording,
/// the current official record or a premise chain claim of either).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionDecisionWire {
    /// A recorded link reaches the decision; the context change is on S-09.
    Reached,
    /// A linked claim is outside a premise chain that was cut short, so
    /// whether it reaches the decision is not known.
    Undetermined,
    /// No recorded link reaches the decision; other dependence is not known.
    NotReached,
}

/// A claim an active link tied to the corrected meaning's earlier version,
/// named by the claim number of this read's `target_snapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionClaimWire {
    pub claim: u64,
    /// The claim version the link recorded.
    pub linked_version: u64,
    /// An excerpt of the claim's text.
    pub text: String,
    /// The claim's epistemic state at the version the link recorded; `null`
    /// when its history cannot give one. A conditional assumption or an if
    /// premise is never shown as an unqualified statement.
    pub epistemic_state: Option<String>,
    /// The claim's condition at that version, if it had one.
    pub condition: Option<String>,
    pub review: crate::ImpactClaimReviewWire,
}

/// A client statement an active link reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionStatementWire {
    pub statement: u64,
    pub version: u64,
}

/// A meaning that depends on the corrected one (one step, information only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionDependentWire {
    pub concept: u64,
    pub meaning: u64,
}

/// What one meaning correction reached: only the targets of the links (and
/// the one-step `DependsOn` relations) that were active just before it.
/// Nothing is inferred; a correction that reaches no link is shown as such,
/// never as "no impact".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionImpactWire {
    pub decision: CorrectionDecisionWire,
    pub claims: Vec<CorrectionClaimWire>,
    /// Decision wording versions the active links named, ascending.
    pub wordings: Vec<u64>,
    /// Official versions the active links named, ascending.
    pub officials: Vec<u64>,
    pub statements: Vec<CorrectionStatementWire>,
    pub dependent_meanings: Vec<CorrectionDependentWire>,
    /// The generated draft parts this correction reaches; omitted when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generated_drafts: Vec<crate::ArtifactImpactWire>,
    /// The drafts' parts could not be assessed; never read as "none".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generated_drafts_unavailable: bool,
    /// The reconsideration this correction opened or joined (by number).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconsideration: Option<crate::ImpactReconsiderationWire>,
    /// The anchor of this correction's recorded change on S-09
    /// (`impact-change-v{n}`), only when the viewer has that row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_anchor: Option<String>,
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

/// What S-06 shows: every concept of the topic, concepts in number order, the
/// viewer's source candidates, the relations between meanings and the links
/// from meanings to claims, decision wording, the official record and client
/// statements the viewer may see.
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
    /// Every relation of the topic in relation-number order, retracted ones
    /// included. Relations are shared topic content; only their sources
    /// depend on the viewer.
    pub relations: Vec<RelationWire>,
    /// The links the viewer may see, in record order, numbered for this read
    /// only after the ones the viewer may not see were left out.
    pub links: Vec<MeaningLinkWire>,
    /// Names the viewer's visible link set of this read (at most
    /// `CONCEPT_CANDIDATE_SNAPSHOT_MAX`); a link correction or retraction
    /// carries it with the link's number and is refused when the set changed.
    pub link_snapshot: u64,
    /// Names the viewer's link target candidates of this read (at most
    /// `CONCEPT_CANDIDATE_SNAPSHOT_MAX`); recording or correcting a link
    /// carries it and is refused when the set changed.
    pub target_snapshot: u64,
    /// What a new link may choose now: each text is an excerpt (at most 160
    /// characters), claims are numbered for this read, and the official record
    /// is offered only while its standing is `Current`.
    pub target_candidates: Vec<LinkTargetCandidateWire>,
}

/// The closed set of relation types; the direction always runs from the first
/// meaning to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationTypeWire {
    /// The first meaning depends on the second.
    DependsOn,
    /// The first meaning disagrees with the second.
    Disputes,
    /// The first meaning is recorded as related to the second.
    RelatedTo,
}

/// A meaning at an exact version: an end of a relation or the origin of a
/// link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeaningEndWire {
    pub concept: u64,
    pub meaning: u64,
    pub version: u64,
}

/// What a link points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkTargetKindWire {
    /// A claim; its handle is a candidate number of one read and its version
    /// its review version.
    Claim,
    /// The topic's decision wording; its version is the wording version and
    /// its handle is 0.
    Decision,
    /// The topic's official record; its version is the official version and
    /// its handle is 0.
    Official,
    /// A client statement; its handle is its S-11 number and its version its
    /// wording version.
    Statement,
}

/// A target a member chose: its kind, its candidate number or statement
/// number (0 for the decision and the official record) and the version the
/// member saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkTargetChoiceWire {
    pub kind: LinkTargetKindWire,
    pub handle: u64,
    pub version: u64,
}

/// Record a directed relation between two meanings at their current
/// versions. An empty `condition` is no condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordRelationWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub from: MeaningEndWire,
    pub to: MeaningEndWire,
    pub relation_type: RelationTypeWire,
    pub condition: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Correct one relation with a whole new value and a reason. `version` is the
/// relation's current version the member read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectRelationWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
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

/// Retract one relation at the version the member read, with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetractRelationWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub relation: u64,
    pub version: u64,
    pub reason: String,
}

/// Link a meaning at its current version to a target. `target_snapshot` is
/// `ConceptsWire::target_snapshot` of the read the target was chosen from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordLinkWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub meaning: MeaningEndWire,
    pub target: LinkTargetChoiceWire,
    pub target_snapshot: u64,
    pub condition: String,
    pub candidate_snapshot: u64,
    pub sources: Vec<ConceptSourceChoiceWire>,
}

/// Correct one link with a whole new value and a reason. `link` and
/// `link_snapshot` come from the same read; `version` is the link's current
/// version the member read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectLinkWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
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

/// Retract one link at the version the member read, with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetractLinkWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub link: u64,
    pub link_snapshot: u64,
    pub version: u64,
    pub reason: String,
}

/// The receipt of a relation command: its number and the version recorded
/// (a retraction reports the version it closed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationResultWire {
    pub relation: u64,
    pub version: u64,
    pub cursor: String,
}

/// The receipt of a link command. A link has no number outside one read, so
/// the receipt names only the version recorded (a retraction reports the
/// version it closed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkResultWire {
    pub version: u64,
    pub cursor: String,
}

/// One version of a relation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationVersionWire {
    pub version: u64,
    pub from: MeaningEndWire,
    pub to: MeaningEndWire,
    pub relation_type: RelationTypeWire,
    /// The human-written condition; `null` for none. Never a verified fact.
    pub condition: Option<String>,
    pub recorded_by: String,
    /// Why this version corrected the one before; `null` for version 1.
    pub reason: Option<String>,
    pub sources: Vec<ConceptSourceWire>,
}

/// Who retracted a relation or link, why, and the version it closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetractionWire {
    pub version: u64,
    pub recorded_by: String,
    pub reason: String,
}

/// One relation: its current version, every earlier one newest first, who
/// first recorded it and its retraction, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationWire {
    pub relation: u64,
    pub recorded_by: String,
    pub current: RelationVersionWire,
    pub previous: Vec<RelationVersionWire>,
    pub retracted: Option<RetractionWire>,
}

/// The target of a link at the version the member chose, with the version it
/// has now. A text, state, condition or uncertainty is present only when it
/// can be read back from the target's real history at the recorded version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedTargetWire {
    pub kind: LinkTargetKindWire,
    /// The claim's number in this read or the statement's S-11 number; 0 for
    /// the decision and the official record.
    pub handle: u64,
    pub recorded_version: u64,
    pub current_version: u64,
    /// The target moved on since the recorded version.
    pub changed: bool,
    pub text: Option<String>,
    /// A claim's epistemic state at the recorded version.
    pub epistemic_state: Option<String>,
    pub condition: Option<String>,
    pub uncertainty: Option<String>,
    /// The official record's standing now.
    pub standing: Option<String>,
    /// A client statement a later statement superseded; read-only, apart from
    /// the wording versions. Always false for other targets.
    pub superseded: bool,
}

/// One version of a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkVersionWire {
    pub version: u64,
    pub meaning: MeaningEndWire,
    pub target: LinkedTargetWire,
    pub condition: Option<String>,
    pub recorded_by: String,
    pub reason: Option<String>,
    pub sources: Vec<ConceptSourceWire>,
}

/// One link the viewer may see. `link` is a number of this read only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningLinkWire {
    pub link: u64,
    pub recorded_by: String,
    pub current: LinkVersionWire,
    pub previous: Vec<LinkVersionWire>,
    pub retracted: Option<RetractionWire>,
}

/// A target the viewer may link a meaning to now, at its current version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkTargetCandidateWire {
    pub kind: LinkTargetKindWire,
    pub handle: u64,
    pub version: u64,
    pub text: Option<String>,
    pub epistemic_state: Option<String>,
    pub condition: Option<String>,
    pub uncertainty: Option<String>,
    pub standing: Option<String>,
}
