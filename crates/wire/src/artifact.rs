// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 artifacts: PRD, UX, Architecture, Epic and Story drafts a topic member
//! generates from the topic's current official content, newest first, each
//! with its per-section lineage.
//!
//! Every current topic member reads the same drafts; there is no per-viewer
//! field. The only identifiers are the request's `command_id` and `topic_id`.
//! Drafts are addressed by their kind and their per-topic, per-kind draft
//! number (`PRD` v1 and `UX` v1 are two drafts); people appear as
//! handles (a former member as `a former member`); a source event, content,
//! claim, material, member or statement id never leaves the server. Optional
//! fields always serialize (as `null`) so the key set of every type is fixed.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// The draft kinds a member can choose, in screen order: the request text a
/// command carries and the label every draft shows.
pub const ARTIFACT_KINDS: [(&str, &str); 5] = [
    ("prd", "PRD"),
    ("ux", "UX"),
    ("architecture", "Architecture"),
    ("epic", "Epic"),
    ("story", "Story"),
];

/// The request text of the kind a draft's label names (`PRD` is `prd`).
pub fn artifact_kind_value(label: &str) -> Option<&'static str> {
    ARTIFACT_KINDS
        .iter()
        .find(|(_, kind_label)| *kind_label == label)
        .map(|(value, _)| *value)
}

/// The label of the kind a request text names (`prd` is `PRD`).
pub fn artifact_kind_label(value: &str) -> Option<&'static str> {
    ARTIFACT_KINDS
        .iter()
        .find(|(kind_value, _)| *kind_value == value)
        .map(|(_, label)| *label)
}

/// Generate one draft of `kind` from the current official content. The
/// request carries no body: the draft is composed from the topic.
///
/// `topic_version`, `official_version` and `generated_version` are the
/// versions the member read: `ArtifactsWire::topic_version`,
/// `official_stream_version` and `generated_version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerateArtifactWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    /// Exactly one of `prd`, `ux`, `architecture`, `epic` and `story`.
    pub kind: String,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateArtifactResultWire {
    /// The generated draft's number.
    pub version: u64,
    pub cursor: String,
}

/// Update the newest draft of `kind`: render again the parts the topic's
/// current input reaches and keep every other part byte for byte. The request
/// names neither a part nor a cause: the server judges them on its own
/// snapshot.
///
/// `base_version` is the newest draft of `kind` the member read; the three versions are
/// `ArtifactsWire::topic_version`, `official_stream_version` and
/// `generated_version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateArtifactWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    /// The request text of the draft's kind, as a generation names it.
    pub kind: String,
    pub base_version: u64,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateArtifactResultWire {
    /// The new draft's number.
    pub version: u64,
    pub cursor: String,
}

/// Mark one reviewed draft version of `kind` as an official artifact. The
/// member names the exact kind and version; the mark is that member's label, not an official
/// decision, an agreement or a fact verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkArtifactWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    /// The request text of the draft's kind, as a generation names it.
    pub kind: String,
    pub version: u64,
    pub topic_version: u64,
    pub official_version: u64,
    pub generated_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkArtifactResultWire {
    /// The marked draft's number.
    pub version: u64,
    pub cursor: String,
}

/// Whether a member marked the draft version as an official artifact. Not a
/// currency: a marked version can also be superseded or need review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactStatusWire {
    Draft,
    OfficialMarked,
}

/// Where a draft stands when it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStandingWire {
    /// Its sources are as they were when it was generated.
    Current,
    /// A source it used changed since: shown with the review-needed line.
    ReviewNeeded,
    /// A source or the stored text can no longer be read: no body is shown.
    SourceUnavailable,
}

/// One input a section was built from: its kind, its recorded status at
/// generation and version, and the person where one is named. No id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactLineageWire {
    /// A fixed label, such as `Official wording` or `Evidence`.
    pub source: String,
    /// A fixed status label (`Verified fact`, `Unresolved`, `Unconfirmed`,
    /// `Partial perspectives omitted: …`), absent when the source has none.
    pub state: Option<String>,
    pub version: Option<u64>,
    /// The current handle of the person the input names, otherwise absent.
    pub member: Option<String>,
}

/// What one part of a draft was last rendered from. A part copied unchanged
/// into a later draft keeps its own basis, so a draft can mix parts of
/// different drafts and never states one basis for the whole document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPartBasisWire {
    /// The draft number that rendered the part.
    pub rendered_version: u64,
    /// The topic version the part was judged on.
    pub topic_version: u64,
    pub official_version: u64,
    pub wording_version: u64,
    pub official_topic_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSectionWire {
    /// A template heading such as `Official decision`.
    pub heading: String,
    pub basis: ArtifactPartBasisWire,
    pub lineage: Vec<ArtifactLineageWire>,
}

/// A member's official-artifact mark of one draft version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactMarkWire {
    /// The marking member's current handle.
    pub marked_by: String,
    /// The topic version the mark was judged on.
    pub marked_topic_version: u64,
}

/// One template part of an updated draft against its base. Only the parts
/// rendered again carry `before` and `after`, the exact authorized text of
/// the part (heading included) in the base and in this draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPartDiffWire {
    pub heading: String,
    /// The part was rendered again for this draft.
    pub regenerated: bool,
    /// The rendered text differs from the base's (always false for a part
    /// that was not rendered again).
    pub changed: bool,
    /// Why the part was rendered again, as safe sentences; empty otherwise.
    pub causes: Vec<String>,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// How an updated draft differs from the draft it is based on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactUpdateWire {
    pub base_version: u64,
    /// The base text or one of its inputs can no longer be shown, so no part
    /// comparison is: `parts` is then empty.
    pub diff_hidden: bool,
    /// Every template part in order; empty while `diff_hidden`.
    pub parts: Vec<ArtifactPartDiffWire>,
}

/// What the current input still asks of the newest draft: the parts it
/// reaches with their causes, or an undetermined scope. Only the newest
/// readable draft carries it, and only when it is not current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPendingWire {
    pub parts: Vec<ArtifactPendingPartWire>,
    /// A recorded change reaches the draft but names no part
    /// (`Affected part: undetermined`): an update and a mark are refused.
    pub undetermined: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPendingPartWire {
    pub heading: String,
    pub causes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDraftWire {
    /// The kind's label: `PRD`, `UX`, `Architecture`, `Epic` or `Story`.
    pub kind: String,
    /// The draft's number among the topic's drafts of this kind, from 1.
    pub version: u64,
    /// The topic version the draft was judged on.
    pub generated_topic_version: u64,
    pub official_version: u64,
    pub wording_version: u64,
    /// The topic version the official record was agreed at.
    pub official_topic_version: u64,
    /// The generating member's handle.
    pub generated_by: String,
    pub standing: DraftStandingWire,
    /// Whether a member marked this version as an official artifact. Always
    /// `draft` for a version nobody marked.
    pub status: ArtifactStatusWire,
    /// A newer draft exists: this one is not the newest.
    pub superseded: bool,
    /// The recorded mark; omitted for an unmarked version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<ArtifactMarkWire>,
    /// The comparison with the base, for a draft rendered by an update;
    /// omitted for a whole generation and while the standing is
    /// `source_unavailable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<ArtifactUpdateWire>,
    /// What the current input still asks of the draft; omitted when nothing
    /// does, for a draft that is not the newest and while the standing is
    /// `source_unavailable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<ArtifactPendingWire>,
    /// The draft text; absent while the standing is `source_unavailable`.
    pub body: Option<String>,
    /// Empty while the standing is `source_unavailable`.
    pub sections: Vec<ArtifactSectionWire>,
    /// Recorded changes that reach the draft, in ledger order; omitted when
    /// there are none (so a draft with none keeps its earlier bytes) and
    /// always omitted while the standing is `source_unavailable`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impacts: Vec<ArtifactImpactWire>,
    /// Set when the impacts of this draft could not be assessed; the screen
    /// says so rather than "no recorded impacts". Omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub impacts_unavailable: bool,
}

/// Where a recorded reconsideration of the draft's official record stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactImpactReconsiderationStatusWire {
    Open,
    NoChangeNeeded,
    Reofficialized,
}

/// The reconsideration a recorded change belongs to, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactImpactReconsiderationWire {
    pub number: u64,
    pub status: ArtifactImpactReconsiderationStatusWire,
}

/// One recorded change that reaches one part of one generated draft, derived
/// on every read from the draft's generation-time lineage; nothing is
/// stored. `part` is the template heading the lineage proves, or `null`
/// when the recorded change reaches the draft but names no part
/// (`Affected part: undetermined`). The draft is not rewritten and the
/// change is not a review: only people review it. No id: drafts and
/// reconsiderations are addressed by number, the cause by its safe sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactImpactWire {
    /// The draft's kind label; `draft_version` counts per kind.
    pub kind: String,
    pub draft_version: u64,
    /// The official record version the draft was composed from.
    pub official_version: u64,
    pub generated_topic_version: u64,
    pub current_topic_version: u64,
    pub part: Option<String>,
    pub reconsideration: Option<ArtifactImpactReconsiderationWire>,
    pub cause: String,
    /// The topic version that keys the recorded change's S-09 row
    /// (`impact-change-v{n}`); `null` when the change has no S-09 row.
    pub change_topic_version: Option<u64>,
}

/// The current official record, as the draft source the member would use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactOfficialWire {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactsWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    /// `OfficialState.version`: the version a generation declares for the
    /// official stream; 0 without an official record.
    pub official_stream_version: u64,
    /// The generated stream's event count the next generation declares.
    pub generated_version: u64,
    /// The current official record; `null` without one.
    pub official: Option<ArtifactOfficialWire>,
    /// Newest first.
    pub drafts: Vec<ArtifactDraftWire>,
}
