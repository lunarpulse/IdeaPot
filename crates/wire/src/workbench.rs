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
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeReasonWire {
    pub reason: String,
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
    /// `Markdown`, `PDF`, `DOCX` or `Image`.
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
