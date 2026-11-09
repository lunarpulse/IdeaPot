// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::link::{MeaningLinkCorrected, MeaningLinkRecorded, MeaningLinkRetracted};
use super::relation::{RelationCorrected, RelationRecorded, RelationRetracted};
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Stable namespace for the one concept stream of each topic, distinct from
/// the imported-artifact, decision, official, execution, scope objection,
/// client relay, generated-artifact, policy and notification namespaces.
pub const CONCEPT_NAMESPACE: Uuid = Uuid::from_bytes([
    0x3d, 0x9a, 0x51, 0xc7, 0x84, 0x0e, 0x5b, 0x2f, 0xa1, 0x6d, 0x63, 0x6f, 0x6e, 0x63, 0x65, 0x70,
]);

pub fn concept_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&CONCEPT_NAMESPACE, topic_id.as_bytes())
}

/// Most sources one meaning version lists.
pub const MAX_SOURCES: usize = 10;

/// An internal reference a meaning version records as where it comes from.
/// It never copies the source's text and never names a private source to
/// anyone but the owner (the application decides what a viewer sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ConceptSource {
    /// A client statement of the topic's relay, at the wording version the
    /// author saw.
    ClientStatement { statement: u64, version: u64 },
    /// A material of the topic at the version the author saw.
    Material { material_id: Uuid, version: u64 },
}

impl CanonicalEncode for ConceptSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::ClientStatement { statement, version } => {
                enc.field("kind", "ClientStatement");
                enc.field("statement", statement);
                enc.field("version", version);
            }
            Self::Material {
                material_id,
                version,
            } => {
                enc.field("kind", "Material");
                enc.field("material_id", material_id);
                enc.field("version", version);
            }
        }
        enc.finish_map();
    }
}

/// A member created a concept and its first meaning together. `term` and
/// `text` are content references (AD-4); `sources` is the explicit list of
/// the first version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConceptCreated {
    pub topic_id: Uuid,
    /// The topic version of the snapshot the command was judged on.
    pub topic_version: u64,
    pub concept: u64,
    pub meaning: u64,
    /// Always 1.
    pub version: u64,
    pub term: ContentRef,
    pub text: ContentRef,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for ConceptCreated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("concept", &self.concept);
        enc.field("event_type", "ConceptCreated");
        enc.field("meaning", &self.meaning);
        enc.field("sources", &self.sources);
        enc.field("term", &self.term);
        enc.field("text", &self.text);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member added a new, independent meaning under an existing concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningAdded {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub concept: u64,
    pub meaning: u64,
    /// Always 1.
    pub version: u64,
    pub text: ContentRef,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for MeaningAdded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("concept", &self.concept);
        enc.field("event_type", "MeaningAdded");
        enc.field("meaning", &self.meaning);
        enc.field("sources", &self.sources);
        enc.field("text", &self.text);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A member corrected one meaning: its next version, with the version the
/// corrector saw, a reason and a full replacement list of sources. Earlier
/// versions are never changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeaningCorrected {
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub concept: u64,
    pub meaning: u64,
    pub previous_version: u64,
    pub version: u64,
    pub text: ContentRef,
    pub reason: ContentRef,
    pub author: Uuid,
    pub sources: Vec<ConceptSource>,
}

impl CanonicalEncode for MeaningCorrected {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("concept", &self.concept);
        enc.field("event_type", "MeaningCorrected");
        enc.field("meaning", &self.meaning);
        enc.field("previous_version", &self.previous_version);
        enc.field("reason", &self.reason);
        enc.field("sources", &self.sources);
        enc.field("text", &self.text);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConceptEvent {
    ConceptCreated(ConceptCreated),
    MeaningAdded(MeaningAdded),
    MeaningCorrected(MeaningCorrected),
    RelationRecorded(RelationRecorded),
    RelationCorrected(RelationCorrected),
    RelationRetracted(RelationRetracted),
    MeaningLinkRecorded(MeaningLinkRecorded),
    MeaningLinkCorrected(MeaningLinkCorrected),
    MeaningLinkRetracted(MeaningLinkRetracted),
}

impl ConceptEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ConceptCreated(event) => event.topic_id,
            Self::MeaningAdded(event) => event.topic_id,
            Self::MeaningCorrected(event) => event.topic_id,
            Self::RelationRecorded(event) => event.topic_id,
            Self::RelationCorrected(event) => event.topic_id,
            Self::RelationRetracted(event) => event.topic_id,
            Self::MeaningLinkRecorded(event) => event.topic_id,
            Self::MeaningLinkCorrected(event) => event.topic_id,
            Self::MeaningLinkRetracted(event) => event.topic_id,
        }
    }
}

impl CanonicalEncode for ConceptEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ConceptCreated(event) => event.encode(enc),
            Self::MeaningAdded(event) => event.encode(enc),
            Self::MeaningCorrected(event) => event.encode(enc),
            Self::RelationRecorded(event) => event.encode(enc),
            Self::RelationCorrected(event) => event.encode(enc),
            Self::RelationRetracted(event) => event.encode(enc),
            Self::MeaningLinkRecorded(event) => event.encode(enc),
            Self::MeaningLinkCorrected(event) => event.encode(enc),
            Self::MeaningLinkRetracted(event) => event.encode(enc),
        }
    }
}
