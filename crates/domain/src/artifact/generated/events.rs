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

/// What a generated draft is. Each kind has its own template and its own
/// draft numbers on the topic's one generated-artifact stream: a draft is
/// identified by `(kind, version)`, never by the number alone. `Ord` is only
/// the order of the declaration, for stable map keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GeneratedArtifactKind {
    Prd,
    Ux,
    Architecture,
    Epic,
    Story,
}

/// Every kind, in declaration order.
pub const GENERATED_ARTIFACT_KINDS: [GeneratedArtifactKind; 5] = [
    GeneratedArtifactKind::Prd,
    GeneratedArtifactKind::Ux,
    GeneratedArtifactKind::Architecture,
    GeneratedArtifactKind::Epic,
    GeneratedArtifactKind::Story,
];

impl CanonicalEncode for GeneratedArtifactKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Prd => "Prd",
            Self::Ux => "Ux",
            Self::Architecture => "Architecture",
            Self::Epic => "Epic",
            Self::Story => "Story",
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

/// Every template section in order.
pub const DRAFT_SECTIONS: [DraftSection; 5] = [
    DraftSection::OfficialDecision,
    DraftSection::ConditionsAndUncertainty,
    DraftSection::PremisesAndEvidence,
    DraftSection::OpenDissent,
    DraftSection::Unconfirmed,
];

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
    DraftPartsRegenerated(DraftPartsRegenerated),
    ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked),
}

impl GeneratedArtifactEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::DraftGenerated(event) => event.topic_id,
            Self::DraftPartsRegenerated(event) => event.topic_id,
            Self::ArtifactVersionOfficialMarked(event) => event.topic_id,
        }
    }
}

impl CanonicalEncode for GeneratedArtifactEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::DraftGenerated(event) => event.encode(enc),
            Self::DraftPartsRegenerated(event) => event.encode(enc),
            Self::ArtifactVersionOfficialMarked(event) => event.encode(enc),
        }
    }
}

/// What one part of a draft was last rendered from. A part keeps its own
/// basis when a later draft copies it unchanged, so a draft can mix parts of
/// different generations and never claims one single basis for the whole
/// document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartBasis {
    /// The draft number whose generation or regeneration rendered the part.
    pub rendered_version: u64,
    /// The topic version of the snapshot the part was judged on.
    pub topic_version: u64,
    /// The header event id of the official record the part is based on.
    pub official_event_id: Uuid,
    pub official_version: u64,
    pub wording_version: u64,
    pub official_topic_version: u64,
}

impl CanonicalEncode for PartBasis {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("official_event_id", &self.official_event_id);
        enc.field("official_topic_version", &self.official_topic_version);
        enc.field("official_version", &self.official_version);
        enc.field("rendered_version", &self.rendered_version);
        enc.field("topic_version", &self.topic_version);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}

/// One template section of a draft with the basis and the lineage it was
/// rendered from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPart {
    pub section: DraftSection,
    pub basis: PartBasis,
    /// The part's own lineage, in the template's input order.
    pub lineage: Vec<LineageEntry>,
}

impl CanonicalEncode for DraftPart {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("basis", &self.basis);
        enc.field("lineage", &self.lineage);
        enc.field("section", &self.section);
        enc.finish_map();
    }
}

/// Why a part was rendered again. Numbers and versions only: no id of a
/// person or a source, no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartCauseKind {
    /// What the part consumes now differs from what it recorded.
    InputsChanged,
    /// An invariant the part listed was revised (`ordinal` is its proposal
    /// order number on the topic).
    InvariantRevised {
        ordinal: u64,
        from_version: u64,
        to_version: u64,
    },
    /// A client statement a claim of the part cited was corrected.
    StatementCorrected {
        number: u64,
        from_version: u64,
        to_version: u64,
    },
    /// A client statement a claim of the part cited was superseded.
    StatementSuperseded { number: u64, replacement: u64 },
    /// A recorded change reached the part while a reconsideration of the
    /// official record it used was recorded.
    ReconsiderationChange { number: u64 },
    /// A concept meaning an active link tied to a claim the part's lineage
    /// names was corrected after the part was rendered (public concept and
    /// meaning numbers and the versions it moved between).
    ConceptCorrected {
        concept: u64,
        meaning: u64,
        from_version: u64,
        to_version: u64,
    },
}

impl CanonicalEncode for PartCauseKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::InputsChanged => enc.field("kind", "InputsChanged"),
            Self::InvariantRevised {
                ordinal,
                from_version,
                to_version,
            } => {
                enc.field("from_version", from_version);
                enc.field("kind", "InvariantRevised");
                enc.field("ordinal", ordinal);
                enc.field("to_version", to_version);
            }
            Self::StatementCorrected {
                number,
                from_version,
                to_version,
            } => {
                enc.field("from_version", from_version);
                enc.field("kind", "StatementCorrected");
                enc.field("number", number);
                enc.field("to_version", to_version);
            }
            Self::StatementSuperseded {
                number,
                replacement,
            } => {
                enc.field("kind", "StatementSuperseded");
                enc.field("number", number);
                enc.field("replacement", replacement);
            }
            Self::ReconsiderationChange { number } => {
                enc.field("kind", "ReconsiderationChange");
                enc.field("number", number);
            }
            Self::ConceptCorrected {
                concept,
                meaning,
                from_version,
                to_version,
            } => {
                enc.field("concept", concept);
                enc.field("from_version", from_version);
                enc.field("kind", "ConceptCorrected");
                enc.field("meaning", meaning);
                enc.field("to_version", to_version);
            }
        }
        enc.finish_map();
    }
}

/// One cause of one regenerated part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartCause {
    pub section: DraftSection,
    /// The header event id of the recorded change; `None` for a difference
    /// found by comparing inputs.
    pub event_id: Option<Uuid>,
    pub kind: PartCauseKind,
}

impl CanonicalEncode for PartCause {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_id", &self.event_id);
        enc.field("kind", &self.kind);
        enc.field("section", &self.section);
        enc.finish_map();
    }
}

/// A topic member rendered again the parts of the latest draft that the
/// topic's current input reaches, and kept the other parts' bytes, lineage
/// and basis. A new draft, never official. The body is a content reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPartsRegenerated {
    pub topic_id: Uuid,
    /// The new draft number, counted with `DraftGenerated` drafts.
    pub version: u64,
    /// The latest draft the new one is based on.
    pub base_version: u64,
    pub kind: GeneratedArtifactKind,
    pub regenerated_by: Uuid,
    /// The topic version of the snapshot the update was judged on.
    pub generated_topic_version: u64,
    pub body: ContentRef,
    /// Every template section in order. A part whose `basis.rendered_version`
    /// is `version` was rendered again; any other is the base's part, copied.
    pub parts: Vec<DraftPart>,
    /// Ordered by section; every rendered-again part has at least one.
    pub causes: Vec<PartCause>,
}

impl CanonicalEncode for DraftPartsRegenerated {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("base_version", &self.base_version);
        enc.field("body", &self.body);
        enc.field("causes", &self.causes);
        enc.field("event_type", "DraftPartsRegenerated");
        enc.field("generated_topic_version", &self.generated_topic_version);
        enc.field("kind", &self.kind);
        enc.field("parts", &self.parts);
        enc.field("regenerated_by", &self.regenerated_by);
        enc.field("topic_id", &self.topic_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A current related member marked one exact draft version as an official
/// artifact after reviewing it. A person's label for that version only: not
/// an official decision, an agreement or a fact verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactVersionOfficialMarked {
    pub topic_id: Uuid,
    pub kind: GeneratedArtifactKind,
    pub version: u64,
    pub marked_by: Uuid,
    /// The topic version of the snapshot the mark was judged on.
    pub marked_topic_version: u64,
}

impl CanonicalEncode for ArtifactVersionOfficialMarked {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event_type", "ArtifactVersionOfficialMarked");
        enc.field("kind", &self.kind);
        enc.field("marked_by", &self.marked_by);
        enc.field("marked_topic_version", &self.marked_topic_version);
        enc.field("topic_id", &self.topic_id);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}
