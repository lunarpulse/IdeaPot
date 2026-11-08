// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use crate::claim::EpistemicState;
use crate::claim::ObjectionStatus;
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Stable namespace for the one generated-artifact stream of each topic,
/// distinct from the imported-artifact, decision, official, execution,
/// scope objection, client relay, policy and notification namespaces.
pub const GENERATED_ARTIFACT_NAMESPACE: Uuid = Uuid::from_bytes([
    0x7c, 0x1e, 0x93, 0xa4, 0x2b, 0x58, 0x5d, 0x0f, 0x9a, 0x36, 0x67, 0x65, 0x6e, 0x61, 0x72, 0x74,
]);

pub fn generated_artifact_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&GENERATED_ARTIFACT_NAMESPACE, topic_id.as_bytes())
}

/// What a generated draft is. Entry 1 generates PRDs only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeneratedArtifactKind {
    Prd,
}

impl CanonicalEncode for GeneratedArtifactKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Prd => "Prd",
        });
    }
}

/// The fixed PRD template sections a lineage entry belongs to, in template
/// order (`Ord` follows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DraftSection {
    OfficialDecision,
    ConditionsAndUncertainty,
    PremisesAndEvidence,
    OpenDissent,
    Unconfirmed,
}

impl CanonicalEncode for DraftSection {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::OfficialDecision => "OfficialDecision",
            Self::ConditionsAndUncertainty => "ConditionsAndUncertainty",
            Self::PremisesAndEvidence => "PremisesAndEvidence",
            Self::OpenDissent => "OpenDissent",
            Self::Unconfirmed => "Unconfirmed",
        });
    }
}

/// What kind of input a lineage entry names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineageSource {
    /// The official wording (`content`).
    OfficialWording,
    /// The official conditions (`content`).
    OfficialConditions,
    /// The official uncertainty (`content`).
    OfficialUncertainty,
    /// A member who agreed to the official wording (`member`, `statement`).
    OfficialAgreement,
    /// The member who officialized the record (`member`).
    OfficializedBy,
    /// A claim of the official wording's premise chain (`source_id` the claim,
    /// `content` its body, `state`, `version` its recording/review count).
    PremiseClaim,
    /// The condition text of a claim (`source_id` the claim, `content`).
    ClaimCondition,
    /// A material a chain claim cites (`source_id` the material, `version`
    /// the cited version, `content` its title).
    Evidence,
    /// A claim in a conditional, if or uncertain state outside the chain
    /// (`source_id`, `content`, `state`).
    ConditionalClaim,
    /// An unresolved or under-review objection (`source_id` the objection,
    /// `member` the objector, `content` the objected claim's body, `state`).
    Objection,
    /// A `Disputes` relation between two claims (`source_id` the claim,
    /// `related` the disputed claim, `content` the claim body).
    Dispute,
    /// Common-visible input left out of the draft (`state` carries the kind
    /// and count).
    Omission,
    /// A current-topic invariant the draft lists in `Premises and evidence`
    /// (`source_id` the invariant, `content` its statement, `version` its
    /// version at generation). The event id is the proposal or revision that
    /// set that version. A draft without any entry of this kind or of
    /// `ImpactBasis` predates the impact lineage.
    Invariant,
    /// A client statement a claim of the part interprets (`source_id` the
    /// statement, `related` the claim, `version` the cited wording version).
    /// A citation, never verified evidence; the statement text is not kept.
    ClientCitation,
    /// Present exactly in drafts that record the impact lineage
    /// (invariants and client citations), even when it holds none.
    ImpactBasis,
}

impl CanonicalEncode for LineageSource {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::OfficialWording => "OfficialWording",
            Self::OfficialConditions => "OfficialConditions",
            Self::OfficialUncertainty => "OfficialUncertainty",
            Self::OfficialAgreement => "OfficialAgreement",
            Self::OfficializedBy => "OfficializedBy",
            Self::PremiseClaim => "PremiseClaim",
            Self::ClaimCondition => "ClaimCondition",
            Self::Evidence => "Evidence",
            Self::ConditionalClaim => "ConditionalClaim",
            Self::Objection => "Objection",
            Self::Dispute => "Dispute",
            Self::Omission => "Omission",
            Self::Invariant => "Invariant",
            Self::ClientCitation => "ClientCitation",
            Self::ImpactBasis => "ImpactBasis",
        });
    }
}

/// What was left out of a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmissionKind {
    /// Premise-chain claims beyond the chain limits.
    PremiseChain,
    /// Open points beyond the draft's per-draft listing limit.
    OpenPoints,
    /// Evidence beyond the draft's per-draft lineage limit.
    Evidence,
    /// Invariants beyond the draft's per-draft listing limit.
    Invariants,
    /// Client statement citations beyond the draft's per-draft limit.
    Citations,
}

impl CanonicalEncode for OmissionKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::PremiseChain => "PremiseChain",
            Self::OpenPoints => "OpenPoints",
            Self::Evidence => "Evidence",
            Self::Invariants => "Invariants",
            Self::Citations => "Citations",
        });
    }
}

/// The recorded status of a lineage entry's input at generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineageState {
    Epistemic(EpistemicState),
    /// A premise-chain claim: its state and its `DependsOn` depth from the
    /// nearest premise (0 for a premise).
    Premise {
        state: EpistemicState,
        depth: u64,
    },
    Objection(ObjectionStatus),
    /// A dispute, which is open until a person says otherwise.
    Unresolved,
    /// Input the template needs but the topic does not hold.
    Unconfirmed,
    /// Left out; `count` is the number of common-visible inputs omitted
    /// (`0` when the number cannot be told, such as a truncated chain).
    Omitted {
        kind: OmissionKind,
        count: u64,
    },
}

impl CanonicalEncode for LineageState {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Epistemic(state) => {
                enc.field("kind", "Epistemic");
                enc.field("state", state);
            }
            Self::Premise { state, depth } => {
                enc.field("depth", depth);
                enc.field("kind", "Premise");
                enc.field("state", state);
            }
            Self::Objection(status) => {
                enc.field("kind", "Objection");
                enc.field("status", status);
            }
            Self::Unresolved => enc.field("kind", "Unresolved"),
            Self::Unconfirmed => enc.field("kind", "Unconfirmed"),
            Self::Omitted { kind, count } => {
                enc.field("count", count);
                enc.field("kind", "Omitted");
                enc.field("omission", kind);
            }
        }
        enc.finish_map();
    }
}

/// One input the renderer used, with the event it came from. Every id stays in
/// the application; viewers only read numbers, states and current handles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineageEntry {
    pub section: DraftSection,
    pub source: LineageSource,
    /// The header event id of the recorded event the input was last set by.
    pub event_id: Uuid,
    pub content: Option<ContentRef>,
    pub source_id: Option<Uuid>,
    pub related_id: Option<Uuid>,
    pub version: Option<u64>,
    pub state: Option<LineageState>,
    pub member: Option<Uuid>,
    pub statement: Option<Uuid>,
}

impl CanonicalEncode for LineageEntry {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("content", &self.content);
        enc.field("event_id", &self.event_id);
        enc.field("member", &self.member);
        enc.field("related_id", &self.related_id);
        enc.field("section", &self.section);
        enc.field("source", &self.source);
        enc.field("source_id", &self.source_id);
        enc.field("state", &self.state);
        enc.field("statement", &self.statement);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A topic member generated one draft from the current official content.
/// The body is a content reference (AD-4); the draft is never official.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftGenerated {
    pub topic_id: Uuid,
    /// The topic's draft number, from 1, in generated-stream order.
    pub version: u64,
    pub kind: GeneratedArtifactKind,
    pub generated_by: Uuid,
    /// The topic version of the snapshot the draft was judged on.
    pub generated_topic_version: u64,
    /// The header event id of the official record the draft is based on.
    pub official_event_id: Uuid,
    pub official_version: u64,
    pub wording_version: u64,
    pub official_topic_version: u64,
    pub body: ContentRef,
    /// Ordered by section, then in the template's input order.
    pub lineage: Vec<LineageEntry>,
}

impl CanonicalEncode for DraftGenerated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("body", &self.body);
        enc.field("event_type", "DraftGenerated");
        enc.field("generated_by", &self.generated_by);
        enc.field("generated_topic_version", &self.generated_topic_version);
        enc.field("kind", &self.kind);
        enc.field("lineage", &self.lineage);
        enc.field("official_event_id", &self.official_event_id);
        enc.field("official_topic_version", &self.official_topic_version);
        enc.field("official_version", &self.official_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("version", &self.version);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeneratedArtifactEvent {
    DraftGenerated(DraftGenerated),
}

impl GeneratedArtifactEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::DraftGenerated(event) => event.topic_id,
        }
    }
}

impl CanonicalEncode for GeneratedArtifactEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::DraftGenerated(event) => event.encode(enc),
        }
    }
}
