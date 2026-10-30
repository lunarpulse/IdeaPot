// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized topic workbench values. No denied evidence identifiers cross this boundary.
use ideapot_kernel::blob::BlobRef;
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchCommandWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub action: WorkbenchActionWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkbenchActionWire {
    RevisePurpose {
        purpose_version: u64,
        purpose: String,
        reason: String,
    },
    ProposeInvariant {
        statement: String,
        source: String,
        applicability: String,
    },
    ReviseInvariant {
        invariant_id: Uuid,
        version: u64,
        statement: String,
        source: String,
        applicability: String,
        reason: String,
    },
    RegisterMaterial {
        filename: String,
        title: String,
        body: String,
        audience: String,
        original_location: Option<String>,
        source_revision: Option<String>,
        authored_at_micros: Option<i64>,
        /// Uploaded binary original; absent for Markdown materials.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attachment: Option<MaterialAttachmentWire>,
        /// How the contributor reads an image original; required for, and
        /// only for, an image. Never verified.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        /// Where in the image the interpretation applies, as free text (e.g.
        /// "top-right sign"); required for, and only for, an image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<String>,
        /// An offline record (meeting or paper record) instead of a file;
        /// then `filename` and `body` are empty and no attachment is sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offline: Option<OfflineRecordWire>,
    },
    ReviseMaterial {
        material_id: Uuid,
        version: u64,
        filename: String,
        body: String,
        reason: String,
        /// Uploaded original of the new version; required for, and only for,
        /// a non-Markdown material, in the material's own channel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attachment: Option<MaterialAttachmentWire>,
        /// The new image's interpretation; required for, and only for, an image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        /// The new interpretation's position in the image; required for, and
        /// only for, an image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<String>,
    },
    WithdrawMaterial {
        material_id: Uuid,
        reason: String,
    },
    ReportMaterialAccessLost {
        material_id: Uuid,
        reason: String,
    },
    RecordClaim {
        body: String,
        form: String,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        condition: Option<String>,
        scope: Option<String>,
        review_result: Option<String>,
    },
    ReviewClaim {
        claim_id: Uuid,
        version: u64,
        condition: Option<String>,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        result: String,
    },
    RaiseObjection {
        claim_id: Uuid,
        version: u64,
        cited_evidence: Option<MaterialCitationWire>,
        reason: String,
    },
    MaintainObjection {
        objection_id: Uuid,
        version: u64,
        known_reason: Option<String>,
    },
    ResolveObjection {
        objection_id: Uuid,
        version: u64,
        claim_version: u64,
        status: String,
        known_reason: Option<String>,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        condition: Option<String>,
        result: String,
    },
    RelateClaim {
        claim_id: Uuid,
        related_claim_id: Uuid,
        kind: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialCitationWire {
    pub material_id: Uuid,
    pub version: u64,
}
/// A binary original uploaded before registration; only its reference crosses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialAttachmentWire {
    pub blob: BlobRef,
    pub media_type: String,
}
/// An offline record's structured input; the server builds the version body
/// from `[quote]`, `[interpretation]` and `[missing record]` blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineRecordWire {
    /// `Record` (a direct quote, optional interpretation), `Explanation`
    /// (the recorder's interpretation, no quote) or `Missing` (no record,
    /// only its reason).
    pub kind: String,
    /// Who was there in which role, as free text; required for every kind.
    pub participation_context: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    /// Why no record exists; required for, and only for, `Missing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchResultWire {
    pub target_id: Uuid,
    #[serde(default)]
    pub cursor: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicWorkbenchWire {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub title: String,
    pub purpose: String,
    pub purpose_version: u64,
    pub purpose_change: Option<ChangeReasonWire>,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub related_members: Vec<RelatedMemberWire>,
    pub invariants: Vec<InvariantWire>,
    pub materials: Vec<MaterialWire>,
    pub claims: Vec<ClaimWire>,
    pub relations: Vec<ClaimRelationWire>,
    pub summary: Vec<SummarySectionWire>,
    #[serde(default)]
    pub inaccessible_evidence_count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatedMemberWire {
    pub handle: String,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantWire {
    pub invariant_id: Uuid,
    pub version: u64,
    pub statement: String,
    pub source: String,
    pub applicability: String,
    pub status: String,
    pub latest_change: Option<ChangeReasonWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<InvariantHistoryWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeReasonWire {
    pub reason: String,
    pub changed_by: String,
    pub changed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantHistoryWire {
    pub version: u64,
    pub statement: String,
    pub source: String,
    pub applicability: String,
    pub reason: Option<String>,
    pub changed_by: String,
    pub changed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialWire {
    pub material_id: Uuid,
    pub title: String,
    pub contributor: String,
    pub registered_at_micros: i64,
    pub version: u64,
    pub audience: String,
    #[serde(default)]
    pub can_share: bool,
    pub can_revise: bool,
    pub versions: Vec<MaterialVersionWire>,
    pub original_location: String,
    pub source_revision: String,
    pub authored_at_micros: Option<i64>,
    /// `Markdown`, `PDF`, `DOCX`, `Image` or `Offline record`.
    #[serde(default = "markdown_channel")]
    pub channel: String,
    /// Lowercase SHA-256 hex of the current version's original.
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Current version: `Extracted`, or `Extraction unconfirmed` (never
    /// AI context or claim evidence). Absent for Markdown.
    #[serde(default)]
    pub extraction: Option<String>,
    /// Why the current version's extraction stayed unconfirmed.
    #[serde(default)]
    pub extraction_reason: Option<String>,
    #[serde(default)]
    pub has_original: bool,
    /// The current version is never claim evidence, AI context or shared
    /// derivative input: an unconfirmed extraction (every image), a recorder
    /// explanation or a missing record.
    #[serde(default)]
    pub unconfirmed: bool,
    /// Present only for an offline record.
    #[serde(default)]
    pub offline: Option<OfflineMaterialWire>,
    #[serde(default)]
    pub excluded: bool,
    #[serde(default)]
    pub can_withdraw: bool,
    #[serde(default)]
    pub can_report_access_lost: bool,
    #[serde(default)]
    pub withdrawal: Option<ChangeReasonWire>,
    #[serde(default)]
    pub access_losses: Vec<ChangeReasonWire>,
}
/// How S-05 shows an offline record; the recorder is `MaterialWire::contributor`
/// and the known time `MaterialWire::authored_at_micros`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineMaterialWire {
    /// `Direct record`, `Recorder explanation` or `Missing record`.
    pub kind: String,
    pub participation_context: String,
    /// `Recorder explanation — not verified` or `Missing record — not
    /// evidence`; absent for a citable direct record.
    #[serde(default)]
    pub status: Option<String>,
}
fn markdown_channel() -> String {
    "Markdown".into()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialVersionWire {
    pub version: u64,
    pub recorded_by: String,
    pub recorded_at_micros: i64,
    pub reason: Option<String>,
    /// This version's extraction state, as on [`MaterialWire::extraction`].
    #[serde(default)]
    pub extraction: Option<String>,
    #[serde(default)]
    pub extraction_reason: Option<String>,
    /// This version has its own binary original to open.
    #[serde(default)]
    pub has_original: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialDetailWire {
    pub material: MaterialWire,
    pub body: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimWire {
    pub claim_id: Uuid,
    pub version: u64,
    pub body: String,
    pub form: String,
    pub state: String,
    pub contributor: String,
    pub evidence: Vec<MaterialCitationWire>,
    pub inaccessible_evidence_count: u32,
    pub condition: Option<String>,
    pub scope: Option<String>,
    pub review_history: Vec<ClaimReviewWire>,
    #[serde(default)]
    pub evidence_unavailable_count: u32,
    /// Derived from current citations and revision source events, only for
    /// the registrant's Only-me materials. Empty is omitted for other viewers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub private_material_revisions: Vec<PrivateMaterialRevisionWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objections: Vec<ObjectionWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionWire {
    pub objection_id: Uuid,
    pub version: u64,
    pub status: String,
    pub raised_by: String,
    pub raised_at_micros: i64,
    pub cited_evidence: Option<MaterialCitationWire>,
    pub inaccessible_evidence_count: u32,
    pub reason: String,
    pub positions: Vec<ObjectionPositionWire>,
    pub resolutions: Vec<ObjectionResolutionWire>,
    pub correction: Option<ObjectionCorrectionWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionPositionWire {
    pub member: String,
    pub known_reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionResolutionWire {
    pub status: String,
    pub resolved_by: String,
    pub known_reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionCorrectionWire {
    pub previous_state: String,
    pub state: String,
    pub result: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateMaterialRevisionWire {
    pub previous_version: u64,
    pub current_version: u64,
    pub cause: ChangeCauseWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimReviewWire {
    pub previous_state: Option<String>,
    pub state: String,
    pub reviewer: String,
    pub recorded_at_micros: i64,
    pub result: Option<String>,
    pub condition: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRelationWire {
    pub claim_id: Uuid,
    pub related_claim_id: Uuid,
    pub kind: String,
    pub status: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummarySectionWire {
    pub heading: String,
    pub items: Vec<SummaryItemWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryItemWire {
    pub text: String,
    pub claim_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeCauseWire {
    pub kind: String,
    pub target: ChangeTargetWire,
    pub event_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeTargetWire {
    Material { id: Uuid },
    Claim { id: Uuid },
    Invariant { id: Uuid },
}
