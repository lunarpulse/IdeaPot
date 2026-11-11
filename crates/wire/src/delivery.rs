// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-10 external handoff preview: the items a current topic member chooses and
//! confirms for an external agent, and the deterministic, versioned JSON
//! bundle those items would make. A preview is a read: nothing is exported,
//! sent or recorded.
//!
//! Requests carry the topic UUID only (the one identifier a member already
//! holds); items are named by the public handles and versions the candidate
//! read showed (`official_version`, `(artifact_kind, version)`, `concept` and
//! its `(meaning, version)` list, `(relation, version)`). No member, account,
//! material, claim, event or content id leaves the server, and the bundle
//! carries no UUID, person handle or time at all: the same snapshot and the
//! same request give byte-identical JSON and the same SHA-256, whoever asks.
//! Optional fields always serialize (as `null`), field declaration order is
//! JSON order and every sequence has a fixed order, so the bytes are stable.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// The bundle layout this module defines.
pub const HANDOFF_BUNDLE_SCHEMA_VERSION: u32 = 1;
/// The bundle's `format` text.
pub const HANDOFF_BUNDLE_FORMAT: &str = "ideapot.handoff-bundle";
/// Most items one preview takes.
pub const HANDOFF_MAX_ITEMS: usize = 32;
/// Longest external target, in characters (one line).
pub const HANDOFF_MAX_TARGET_CHARS: usize = 200;
/// Longest purpose, in characters.
pub const HANDOFF_MAX_PURPOSE_CHARS: usize = 2000;
/// Largest bundle JSON, in bytes.
pub const HANDOFF_MAX_BUNDLE_BYTES: usize = 2 * 1024 * 1024;
/// The bundle's scope notice.
pub const HANDOFF_SCOPE_NOTICE: &str = "Read-only context for the stated purpose. It grants no permission to write to or execute anything in IdeaPot, and copies cannot be recalled.";
/// The notice that every item keeps its own recorded state.
pub const HANDOFF_STATES_NOTICE: &str = "Each item keeps its recorded state. Conditional assumptions, if premises and uncertainty are not facts; drafts are not official content; team agreement is not client acceptance.";

/// The refusals of a preview, an export and a delivery statement in the
/// member's words. The server words each refusal with these constants and the
/// browser recognizes the server's text (and words its own pre-check) with the
/// same constants, so the two cannot drift apart.
///
/// The external target's refusals: empty, control characters, too long.
pub const HANDOFF_TARGET_MESSAGES: [&str; 3] = [
    "Enter the external target.",
    "The external target must be one line without control characters.",
    "The external target is too long (200 characters at most).",
];
/// The purpose's refusals: empty, control characters, too long.
pub const HANDOFF_PURPOSE_MESSAGES: [&str; 3] = [
    "Enter the purpose.",
    "The purpose can't contain control characters.",
    "The purpose is too long (2000 characters at most).",
];
/// No item was chosen.
pub const HANDOFF_NO_ITEMS: &str = "Choose at least one item.";
/// More than [`HANDOFF_MAX_ITEMS`] items were chosen.
pub const HANDOFF_TOO_MANY_ITEMS: &str = "Choose at most 32 items.";
/// An item was chosen twice.
pub const HANDOFF_DUPLICATE_ITEM: &str = "Each item can be chosen once.";
/// The selection no longer names what it named when it was chosen.
pub const HANDOFF_SELECTION_CHANGED: &str =
    "The selection changed. Reload the handoff and choose again.";
/// The bundle would exceed [`HANDOFF_MAX_BUNDLE_BYTES`].
pub const HANDOFF_TOO_LARGE: &str = "The bundle is too large. Choose fewer items.";
/// An export was asked without the digest of a preview.
pub const HANDOFF_PREVIEW_AGAIN: &str = "Preview the bundle again before exporting.";
/// An export was asked with an item whose external sharing was not confirmed.
pub const HANDOFF_CONFIRM_EVERY_ITEM: &str =
    "Confirm external sharing of every chosen item before exporting.";
/// Some chosen items can no longer be included.
pub const HANDOFF_NOT_ALL_INCLUDED: &str =
    "Not exported: some chosen items can no longer be included. Preview again to see why.";
/// The bundle built now is not the one the member previewed.
pub const HANDOFF_BUNDLE_CHANGED: &str =
    "Not exported: the bundle changed since your preview. Preview again before exporting.";
/// A delivery statement without a usable date.
pub const HANDOFF_ENTER_DELIVERY_DATE: &str = "Enter the delivery date.";
/// A delivery date after today.
pub const HANDOFF_DELIVERED_IN_FUTURE: &str = "The delivery date cannot be later than today.";
/// A delivery date before the day of the export.
pub const HANDOFF_DELIVERED_BEFORE_EXPORT: &str =
    "The delivery date cannot be earlier than the day of the export.";
/// A delivery statement without the member's confirmation of the file.
pub const HANDOFF_CONFIRM_FILE: &str = "Confirm that you gave exactly this file to the recipient.";
/// The export already has a recorded delivery.
pub const HANDOFF_ALREADY_DELIVERED: &str = "This export is already recorded as delivered.";
/// The export a delivery statement names is not the one the member saw.
pub const HANDOFF_EXPORT_CHANGED: &str = "The export changed. Reload the handoff.";
/// The refusals of a re-delivery that name an export number: the text before
/// and after the number (`Export {n} …`). The one naming two numbers has the
/// text before the first, between the two and after the second.
pub const HANDOFF_REDELIVERY_NOT_DELIVERED: [&str; 2] = [
    "Export ",
    " can't be re-delivered because its delivery was never recorded.",
];
/// A later export of the chain already re-delivered the named export.
pub const HANDOFF_REDELIVERY_NOT_LATEST: [&str; 3] = [
    "Export ",
    " was already re-delivered as Export ",
    ". Start from the latest delivery.",
];
/// A re-delivery goes to the same external target as the named export.
pub const HANDOFF_REDELIVERY_TARGET_DIFFERS: [&str; 2] = [
    "A re-delivery goes to the same external target as Export ",
    ". Start a new handoff for a different target.",
];
/// Another export already re-delivered the named export.
pub const HANDOFF_REDELIVERY_ALREADY: [&str; 2] = [
    "Export ",
    " was already re-delivered by another export. Reload the handoff.",
];

/// One meaning of a chosen concept at the version the member saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffMeaningWire {
    pub meaning: u64,
    pub version: u64,
}

/// What can be handed off, closed to four kinds. `artifact_kind` is one of
/// the five draft kinds (`prd`, `ux`, `architecture`, `epic`, `story`); any
/// other spelling cannot be decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HandoffItemWire {
    OfficialRecord {
        official_version: u64,
    },
    ArtifactDraft {
        artifact_kind: BundleArtifactKindV1,
        version: u64,
    },
    Concept {
        concept: u64,
        meanings: Vec<HandoffMeaningWire>,
    },
    Relation {
        relation: u64,
        version: u64,
    },
}

/// One chosen item with the member's explicit confirmation of external sharing
/// for that item and the lineage listed with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffSelectionWire {
    pub item: HandoffItemWire,
    pub confirmed: bool,
}

/// Preview a bundle. Only the topic UUID and the chosen items travel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffPreviewRequestWire {
    pub topic_id: Uuid,
    pub target: String,
    pub purpose: String,
    pub items: Vec<HandoffSelectionWire>,
    /// The earlier, delivered export this preview is a re-delivery of; the
    /// same target, judged on the same snapshot. Omitted when absent, so a
    /// request without it keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redelivers: Option<u64>,
}

/// One item the member may choose: only items every current member can see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffCandidateWire {
    pub item: HandoffItemWire,
    pub title: String,
    /// The lineage line, counting only inputs every member can see.
    pub lineage: String,
    /// `Review needed` or `Source unavailable` for a draft, a concept or a
    /// relation whose sources changed or can no longer be read; otherwise
    /// `null`.
    pub note: Option<String>,
}

/// The candidate read, the same for every current member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffCandidatesWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub items: Vec<HandoffCandidateWire>,
    /// The newest export records (at most [`HANDOFF_MAX_RECORDS`]), newest
    /// first, the same for every current member. Read on the same snapshot as
    /// the candidates.
    pub records: Vec<HandoffExportRecordWire>,
    /// How many exports the topic holds in all.
    pub records_total: u64,
    /// Set when a recorded target or purpose text can no longer be read: the
    /// records list is then empty and the screen says the records are
    /// unavailable rather than "none"; the candidates still load. Omitted
    /// when false, so a read without it keeps its key set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub records_unavailable: bool,
}

/// An item the bundle includes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffIncludedWire {
    pub title: String,
}

/// An item (or a source only the viewer can see) the bundle does not include,
/// with the exact reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffExcludedWire {
    pub title: String,
    pub reason: String,
}

/// The preview result. `bundle_json` and `bundle_sha256` are present
/// together, and only when something is included; the bundle is exactly the
/// JSON text. The bytes do not depend on the viewer; only `excluded` can, and
/// only for a source the viewer alone may see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffPreviewWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub included: Vec<HandoffIncludedWire>,
    pub excluded: Vec<HandoffExcludedWire>,
    pub bundle_json: Option<String>,
    pub bundle_sha256: Option<String>,
    /// Every chosen item is included and a bundle exists: the one condition
    /// under which the same selection can be exported. It says nothing about
    /// what may change before an export.
    pub exportable: bool,
    /// What a re-delivery preview compares with the earlier export; omitted
    /// for a preview that is not one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redelivery: Option<HandoffRedeliveryPreviewWire>,
}

/// Most export records one read lists.
pub const HANDOFF_MAX_RECORDS: usize = 20;

/// Export a previewed bundle: the same target, purpose, chosen and confirmed
/// items as the preview and its `bundle_sha256`. The export is recorded only
/// when the bundle the server rebuilds now has exactly these bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffExportRequestWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub target: String,
    pub purpose: String,
    pub items: Vec<HandoffSelectionWire>,
    pub bundle_sha256: String,
    /// The earlier, delivered export this export re-delivers. Omitted when
    /// absent, so an export request without it keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redelivers: Option<u64>,
}

/// What an export returned: its number and the digest. `bundle_json` is the
/// exact exported bytes; it is `null` only when a retry of an earlier
/// export finds that the current topic no longer builds those bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffExportReceiptWire {
    pub export: u64,
    pub bundle_sha256: String,
    pub bundle_json: Option<String>,
    pub cursor: String,
}

/// State that the exported file was given to its recipient, on a day (the UTC
/// midnight that starts it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffDeliveryRequestWire {
    pub topic_id: Uuid,
    pub command_id: Uuid,
    pub export: u64,
    pub delivered_on_micros: i64,
    pub acknowledged: bool,
}

/// The recorded delivery statement's number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffDeliveryReceiptWire {
    pub delivery: u64,
    pub cursor: String,
}

/// The one delivery statement about an export, with who stated it (a handle,
/// never an account id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffDeliveryRecordWire {
    pub delivery: u64,
    pub confirmed_by: String,
    pub delivered_on_micros: i64,
}

/// One recorded export as every current member reads it: numbers, the
/// target and the purpose the exporter wrote, item labels (never a text), the
/// digest and who exported when. No bundle text, no member, event or content
/// id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffExportRecordWire {
    pub export: u64,
    pub context_version: u64,
    pub item_count: u64,
    pub exported_by: String,
    pub exported_at_micros: i64,
    pub target: String,
    pub purpose: String,
    pub items: Vec<String>,
    pub bundle_sha256: String,
    pub delivery: Option<HandoffDeliveryRecordWire>,
    /// The stable identifiers of the carried items (numbers only), in the
    /// same order as `items`; only on the delivered export a re-delivery can
    /// start from (the head of its chain), omitted otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_refs: Vec<HandoffItemWire>,
    /// The earlier export this export was linked to as a re-delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redelivers: Option<u64>,
    /// The later exports linked to this one as re-deliveries, in export
    /// order; omitted when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redelivered_as: Vec<HandoffSuccessorWire>,
    /// Delivered version against the current state, derived on this read and
    /// never stored; only for an export with a recorded delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<HandoffComparisonWire>,
}

/// A later export linked as the re-delivery of the export a record shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffSuccessorWire {
    pub export: u64,
    /// Whether that export has a recorded delivery.
    pub delivered: bool,
}

/// One recorded change since delivery: the carried item's label, the
/// sentence, and for a draft that needs review the affected part (a heading
/// or `undetermined`). Numbers, handles and sentences the viewer may read
/// only; never a material title, a bundle text, a member or an event id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffChangeWire {
    pub item_title: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

/// The derived comparison of a delivered export with the current topic. When
/// `unavailable`, it could not be assessed: the screen says so and never
/// reads it as no change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffComparisonWire {
    pub changes: Vec<HandoffChangeWire>,
    /// Some recorded inputs were withdrawn or can no longer be read here.
    pub withdrawn_sources: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unavailable: bool,
}

/// What a re-delivery preview shows against the earlier export: one row per
/// item that was delivered or is carried now, and whether the bundle is
/// byte-identical to the earlier one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRedeliveryPreviewWire {
    pub previous_export: u64,
    pub rows: Vec<String>,
    pub identical: bool,
}

/// The bundle an external agent would receive (schema version 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffBundleV1 {
    pub schema_version: u32,
    pub format: String,
    pub handoff: BundleHandoffV1,
    pub topic: BundleTopicV1,
    pub allowed_scope: BundleScopeV1,
    pub states_notice: String,
    pub official_record: Option<BundleOfficialV1>,
    pub artifacts: Vec<BundleArtifactV1>,
    pub concepts: Vec<BundleConceptV1>,
    pub relations: Vec<BundleRelationV1>,
    pub omissions: Vec<BundleOmissionV1>,
}

impl HandoffBundleV1 {
    /// The one canonical text of the bundle: pretty JSON in declaration order.
    pub fn to_pretty_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleHandoffV1 {
    pub target: String,
    pub purpose: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleTopicV1 {
    pub title: String,
    pub purpose: String,
    /// The topic version the bundle was judged on.
    pub context_version: u64,
}

/// What the bundle includes and what it never grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleScopeV1 {
    /// `official-record-v{n}`, `{kind}-draft-v{n}`, `concept-{n}`,
    /// `relation-{n}`, in bundle order.
    pub included: Vec<String>,
    pub grants_write: bool,
    pub grants_execution: bool,
    pub recallable: bool,
    pub notice: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleAgreementStateV1 {
    Current,
    UnderReconsideration,
    NotCurrent,
}

/// Where the team's agreement on the official record stands: a count of
/// agreeing members, never who.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleAgreementV1 {
    pub state: BundleAgreementStateV1,
    pub agreed_members: u64,
    pub since_topic_version: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleClientReviewStateV1 {
    NotRelayed,
    AwaitingResponse,
    Accepted,
    ConditionallyAccepted,
    NotAccepted,
    ChangeRequested,
}

/// The client's review of the official record, kept apart from the team's
/// agreement. `official_version` is the version a non-current review is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleClientReviewV1 {
    pub state: BundleClientReviewStateV1,
    pub official_version: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleInvariantV1 {
    pub number: u64,
    pub version: u64,
    pub statement: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleClaimStateV1 {
    VerifiedFact,
    ConditionalAssumption,
    IfPremise,
    Uncertainty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleEvidenceV1 {
    pub title: String,
    pub version: u64,
}

/// One claim of the official wording's premise chain, in chain order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundlePremiseV1 {
    pub number: u64,
    pub text: String,
    pub state: BundleClaimStateV1,
    pub depth: u64,
    pub condition: Option<String>,
    pub evidence: Vec<BundleEvidenceV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundlePointKindV1 {
    Objection,
    Dispute,
    ConditionalClaim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundlePointStateV1 {
    Unresolved,
    UnderReview,
    ConditionalAssumption,
    IfPremise,
    Uncertainty,
}

/// An open point: a public objection, dispute or conditional claim.
/// `disputes` is the claim a dispute names; `null` for the other kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundlePointV1 {
    pub kind: BundlePointKindV1,
    pub text: String,
    pub state: BundlePointStateV1,
    pub disputes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleOfficialV1 {
    pub official_version: u64,
    pub wording_version: u64,
    pub agreed_topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub agreement: BundleAgreementV1,
    pub client_review: BundleClientReviewV1,
    pub invariants: Vec<BundleInvariantV1>,
    pub premises: Vec<BundlePremiseV1>,
    pub open_points: Vec<BundlePointV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleArtifactKindV1 {
    Prd,
    Ux,
    Architecture,
    Epic,
    Story,
}

impl BundleArtifactKindV1 {
    /// The kind's request text (`prd`, `ux`, ...), also its key text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prd => "prd",
            Self::Ux => "ux",
            Self::Architecture => "architecture",
            Self::Epic => "epic",
            Self::Story => "story",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleMarkingV1 {
    Draft,
    OfficialMarked,
}

/// One input a draft section records, as the draft's own lineage stored it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleLineageV1 {
    pub section: String,
    pub source: String,
    pub state: Option<String>,
    pub version: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleArtifactV1 {
    pub kind: BundleArtifactKindV1,
    pub version: u64,
    pub marking: BundleMarkingV1,
    pub based_on_official_version: u64,
    pub generated_topic_version: u64,
    pub body: String,
    pub lineage: Vec<BundleLineageV1>,
}

/// A source of one meaning that every member can see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BundleSourceV1 {
    ClientStatement { statement: u64, version: u64 },
    Material { title: String, version: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleMeaningV1 {
    pub meaning: u64,
    pub version: u64,
    pub text: String,
    pub sources: Vec<BundleSourceV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleConceptV1 {
    pub concept: u64,
    pub term: String,
    pub meanings: Vec<BundleMeaningV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleRelationKindV1 {
    DependsOn,
    Disputes,
    RelatedTo,
}

/// One end of a relation: the meaning at the version the relation recorded and
/// the version that meaning has now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleEndV1 {
    pub concept: u64,
    pub meaning: u64,
    pub recorded_meaning_version: u64,
    pub current_meaning_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleRelationV1 {
    pub relation: u64,
    pub version: u64,
    pub kind: BundleRelationKindV1,
    pub from: BundleEndV1,
    pub to: BundleEndV1,
    pub condition: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleOmissionKindV1 {
    Invariants,
    PremiseChain,
    Evidence,
    Citations,
    OpenPoints,
}

/// Something left out of the official content by an existing limit; only the
/// kind and the count of what every member can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleOmissionV1 {
    pub kind: BundleOmissionKindV1,
    pub count: u64,
}
