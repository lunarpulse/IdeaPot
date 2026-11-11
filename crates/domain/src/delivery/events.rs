// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use crate::artifact::generated::GeneratedArtifactKind;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Stable namespace for the one delivery stream of each topic, distinct from
/// the imported-artifact, decision, official, execution, scope objection,
/// client relay, generated-artifact, concept, policy and notification
/// namespaces.
pub const DELIVERY_NAMESPACE: Uuid = Uuid::from_bytes([
    0x5e, 0x2d, 0xb8, 0x41, 0x97, 0x0c, 0x5a, 0x63, 0x8f, 0xd2, 0x64, 0x65, 0x6c, 0x69, 0x76, 0x72,
]);

pub fn delivery_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&DELIVERY_NAMESPACE, topic_id.as_bytes())
}

/// The one bundle layout an export may record (the wire schema version 1).
pub const EXPORT_SCHEMA_VERSION: u32 = 1;
/// Most inputs one export lists.
pub const MAX_EXPORT_INPUTS: usize = 2048;
/// Length of a bundle digest: lower-case hex SHA-256.
pub const BUNDLE_SHA256_LEN: usize = 64;

/// One meaning of an exported concept at the version the bundle carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedMeaning {
    pub meaning: u64,
    pub version: u64,
}

impl CanonicalEncode for ExportedMeaning {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("meaning", &self.meaning);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// One item the bundle carried, by the stable identifiers the earlier stories
/// record (never a snapshot handle), at the version it was carried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportedItem {
    /// The current official record: its official version and the header
    /// event id of the record.
    OfficialRecord {
        official_version: u64,
        official_event_id: Uuid,
    },
    /// A generated draft by kind and per-kind number, with its event id.
    ArtifactDraft {
        kind: GeneratedArtifactKind,
        version: u64,
        draft_event_id: Uuid,
    },
    /// A concept with every meaning the bundle carried.
    Concept {
        concept: u64,
        meanings: Vec<ExportedMeaning>,
    },
    /// An active relation at the version the bundle carried.
    Relation { relation: u64, version: u64 },
}

impl CanonicalEncode for ExportedItem {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::OfficialRecord {
                official_version,
                official_event_id,
            } => {
                enc.field("kind", "OfficialRecord");
                enc.field("official_event_id", official_event_id);
                enc.field("official_version", official_version);
            }
            Self::ArtifactDraft {
                kind,
                version,
                draft_event_id,
            } => {
                enc.field("draft_event_id", draft_event_id);
                enc.field("kind", "ArtifactDraft");
                enc.field("artifact_kind", kind);
                enc.field("version", version);
            }
            Self::Concept { concept, meanings } => {
                enc.field("concept", concept);
                enc.field("kind", "Concept");
                enc.field("meanings", meanings);
            }
            Self::Relation { relation, version } => {
                enc.field("kind", "Relation");
                enc.field("relation", relation);
                enc.field("version", version);
            }
        }
        enc.finish_map();
    }
}

/// One recorded input of the bundle: the event a carried text comes from and
/// the content reference of that text. Ordered by `(event_id, content)`,
/// each once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportInput {
    pub event_id: Uuid,
    pub content: Option<ContentRef>,
}

impl ExportInput {
    /// The order inputs are listed in.
    pub fn sort_key(&self) -> (Uuid, Option<(Uuid, u64)>) {
        (
            self.event_id,
            self.content
                .as_ref()
                .map(|content| (content.content_id, content.version)),
        )
    }
}

impl CanonicalEncode for ExportInput {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("content", &self.content);
        enc.field("event_id", &self.event_id);
        enc.finish_map();
    }
}

/// A member exported one previewed bundle: the target, the purpose and the
/// bundle text are content references (AD-4); the event holds the digest of
/// the exact bytes, the items and versions carried and the recorded inputs
/// (the lineage). It does not say the bundle reached anyone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffExported {
    /// The topic's export number, from 1, in delivery-stream order.
    pub export: u64,
    pub topic_id: Uuid,
    pub exported_by: Uuid,
    /// The topic version the bundle was judged on (its `context_version`).
    pub topic_version: u64,
    /// The bundle's schema version.
    pub schema_version: u32,
    /// Lower-case hex SHA-256 of the exported bytes.
    pub bundle_sha256: String,
    pub bundle: ContentRef,
    pub target: ContentRef,
    pub purpose: ContentRef,
    /// In the bundle's item order.
    pub items: Vec<ExportedItem>,
    pub inputs: Vec<ExportInput>,
}

impl CanonicalEncode for HandoffExported {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("bundle", &self.bundle);
        enc.field("bundle_sha256", &self.bundle_sha256);
        enc.field("event_type", "HandoffExported");
        enc.field("export", &self.export);
        enc.field("exported_by", &self.exported_by);
        enc.field("inputs", &self.inputs);
        enc.field("items", &self.items);
        enc.field("purpose", &self.purpose);
        enc.field("schema_version", &self.schema_version);
        enc.field("target", &self.target);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// A member stated that they gave exactly one exported file to its recipient,
/// on a date. This is the member's statement; nothing in the product sent,
/// tracked or confirmed the delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffDeliveryConfirmed {
    /// The topic's delivery number, from 1, in delivery-stream order.
    pub delivery: u64,
    pub export: u64,
    /// The header event id of the export this confirms.
    pub export_event_id: Uuid,
    pub topic_id: Uuid,
    /// The digest of the confirmed export.
    pub bundle_sha256: String,
    pub confirmed_by: Uuid,
    /// The stated delivery day, as the UTC midnight that starts it.
    pub delivered_on_micros: i64,
    pub topic_version: u64,
}

impl CanonicalEncode for HandoffDeliveryConfirmed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("bundle_sha256", &self.bundle_sha256);
        enc.field("confirmed_by", &self.confirmed_by);
        enc.field("delivered_on_micros", &self.delivered_on_micros);
        enc.field("delivery", &self.delivery);
        enc.field("event_type", "HandoffDeliveryConfirmed");
        enc.field("export", &self.export);
        enc.field("export_event_id", &self.export_event_id);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// A member linked one export to the earlier, delivered export it re-delivers
/// (the same external target). Recorded in the same atomic batch as the
/// export it names and never again: it changes no earlier fact, and which
/// items changed in between is not stored (it is derived on every read from
/// the earlier export's recorded items, versions and inputs). It says nothing
/// about a copy given outside: the earlier delivery stays as stated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRedeliveryLinked {
    pub topic_id: Uuid,
    pub topic_version: u64,
    /// The export this event follows.
    pub export: u64,
    /// The earlier, delivered export it re-delivers.
    pub previous_export: u64,
    /// The digest of the earlier export, repeated so the link names the exact
    /// bytes it follows.
    pub previous_bundle_sha256: String,
    pub linked_by: Uuid,
}

impl CanonicalEncode for HandoffRedeliveryLinked {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "HandoffRedeliveryLinked");
        enc.field("export", &self.export);
        enc.field("linked_by", &self.linked_by);
        enc.field("previous_bundle_sha256", &self.previous_bundle_sha256);
        enc.field("previous_export", &self.previous_export);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeliveryEvent {
    HandoffExported(HandoffExported),
    HandoffDeliveryConfirmed(HandoffDeliveryConfirmed),
    HandoffRedeliveryLinked(HandoffRedeliveryLinked),
}

impl DeliveryEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::HandoffExported(event) => event.topic_id,
            Self::HandoffDeliveryConfirmed(event) => event.topic_id,
            Self::HandoffRedeliveryLinked(event) => event.topic_id,
        }
    }
}

impl CanonicalEncode for DeliveryEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::HandoffExported(event) => event.encode(enc),
            Self::HandoffDeliveryConfirmed(event) => event.encode(enc),
            Self::HandoffRedeliveryLinked(event) => event.encode(enc),
        }
    }
}
