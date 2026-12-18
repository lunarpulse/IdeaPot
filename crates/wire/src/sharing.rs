// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Selected, authorized sharing values; never a whole private session.
use crate::AiAnswerWire;
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShareSelectionWire {
    Material { material_id: Uuid },
    Insight { session_id: Uuid, insight_id: Uuid },
    Turn { session_id: Uuid, turn_id: Uuid },
    Summary { session_id: Uuid, summary_id: Uuid },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingPreviewRequestWire {
    pub topic_id: Uuid,
    pub items: Vec<ShareSelectionWire>,
    pub recipients: Vec<Uuid>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingVersionWire {
    /// Opaque server commitment to the complete authorization dependency set.
    /// Neither stream identifiers nor dependency counts cross this boundary.
    pub token: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareItemsWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub items: Vec<ShareSelectionWire>,
    pub recipients: Vec<Uuid>,
    pub expected_versions: Vec<SharingVersionWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopSharingWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub share_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingRecipientWire {
    pub principal_id: Uuid,
    pub handle: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingInputWire {
    pub title: String,
    pub allowed: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingMaterialMetadataWire {
    pub original_location: String,
    pub source_revision: String,
    pub authored_at_micros: Option<i64>,
    /// As `MaterialWire::channel`: `Markdown`, `PDF`, `DOCX`, `Image` or
    /// `Offline record`.
    #[serde(default = "markdown_channel")]
    pub channel: String,
    /// As `MaterialWire::extraction` and `extraction_reason`.
    #[serde(default)]
    pub extraction: Option<String>,
    #[serde(default)]
    pub extraction_reason: Option<String>,
    /// As `MaterialWire::unconfirmed`: never evidence or AI context.
    #[serde(default)]
    pub unconfirmed: bool,
    /// As `MaterialWire::offline`; present only for an offline record.
    #[serde(default)]
    pub offline: Option<crate::workbench::OfflineMaterialWire>,
    /// The source boundary of an online material's stored copy; absent for
    /// every other material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_boundary: Option<SourceBoundaryWire>,
    /// What a conversation copy covers, such as `Thread started 2025-11-10
    /// 09:12 UTC`; present exactly for a conversation material. The screen
    /// adds the fixed agreement notice beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_scope: Option<String>,
}
fn markdown_channel() -> String {
    "Markdown".into()
}
/// The closed boundary label of an online material in a sharing preview or
/// shared copy; screens choose their text from this value, never from a
/// translated string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceBoundaryWire {
    PublicWeb,
    ConnectionInternal,
    /// A conversation in a public channel.
    PublicChannel,
    /// A conversation in a private channel.
    PrivateChannel,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingContentWire {
    pub kind: String,
    pub title: String,
    pub author: String,
    pub body: String,
    pub question: Option<String>,
    pub answer: Option<AiAnswerWire>,
    pub inputs: Vec<SharingInputWire>,
    pub material_metadata: Option<SharingMaterialMetadataWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<crate::AiStaleReasonWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingBlockWire {
    pub recipient_id: Uuid,
    pub recipient_handle: String,
    pub input_title: String,
    pub item_title: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingExcludedWire {
    pub turns: usize,
    pub insights: usize,
    pub summaries: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingPreviewWire {
    pub content: Vec<SharingContentWire>,
    pub candidates: Vec<SharingRecipientWire>,
    pub recipients: Vec<SharingRecipientWire>,
    pub excluded: SharingExcludedWire,
    pub blocks: Vec<SharingBlockWire>,
    pub expected_versions: Vec<SharingVersionWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedItemWire {
    pub share_id: Uuid,
    pub sharer: String,
    pub content: SharingContentWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnShareWire {
    pub share_id: Uuid,
    pub content: SharingContentWire,
    pub recipients: Vec<SharingRecipientWire>,
    /// Why the content is not delivered, when it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<OwnShareUnavailableWire>,
}
/// Why a sent share carries no content. A closed state: the screen picks its
/// own sentence in the reader's language; it is never English copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnShareUnavailableWire {
    /// The original text of the shared material was removed.
    MaterialText,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiInsightWire {
    pub insight_id: String,
    pub body: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSummaryWire {
    pub summary_id: String,
    pub answer: Option<AiAnswerWire>,
    pub inputs: Vec<String>,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<crate::AiStaleReasonWire>,
}
