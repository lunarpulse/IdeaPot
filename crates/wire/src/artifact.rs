// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 artifacts: PRD drafts a topic member generates from the topic's
//! current official content, newest first, each with its per-section lineage.
//!
//! Every current topic member reads the same drafts; there is no per-viewer
//! field. The only identifiers are the request's `command_id` and `topic_id`.
//! Drafts are addressed by their per-topic draft number; people appear as
//! handles (a former member as `a former member`); a source event, content,
//! claim, material, member or statement id never leaves the server. Optional
//! fields always serialize (as `null`) so the key set of every type is fixed.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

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
    /// Exactly `prd`.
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSectionWire {
    /// A template heading such as `Official decision`.
    pub heading: String,
    pub lineage: Vec<ArtifactLineageWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDraftWire {
    /// Always `PRD` in entry 1.
    pub kind: String,
    /// The draft's number among the topic's PRD drafts, from 1.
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
