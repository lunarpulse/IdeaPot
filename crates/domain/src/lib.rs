//! IdeaPot domain — pure deterministic logic. Dependencies: `kernel` only.
//!
//! Pattern-0 enforcement: clippy.toml forbids I/O types; crate-level denials below
//! forbid unwrap/expect/panic/todo/unimplemented/unreachable.

#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::todo)]
#![deny(clippy::unimplemented)]
#![deny(clippy::unreachable)]

pub mod access;
pub mod agreement;
pub mod ai_session;
pub mod alignment;
pub mod artifact;
pub mod automatic_questions;
pub mod cause;
pub mod claim;
pub mod client_relay;
pub mod comment;
pub mod concept;
pub mod connector;
pub mod constitution;
pub mod data_processing;
pub mod deliberation;
pub mod delivery;
pub mod execution;
pub mod expert_exchange;
pub mod notification;
pub mod recovery;
pub mod sharing;
pub mod sharing_policy;
pub mod source;
pub mod stance;
pub mod substrate;
pub mod topic;
pub mod value;
pub use crate::artifact::{
    ArtifactImpactRecorded, ArtifactImported, ArtifactLinkedToTopic, ArtifactState,
    ArtifactVersionCreated, BlockType, ImportArtifact, LinkArtifactToTopic, RecordArtifactImpact,
    ReimportArtifact, SourceKind, SourceRef, SpanAnchor,
};
pub use crate::comment::{AnchorComment, CommentAnchored, CommentState};
pub use crate::constitution::{
    constitution_self_check, constitution_version, default_constitution_0, extract_policy_slice,
    fold_constitution_from_genesis, interpret, reducer_can_replay, resolve_constitution,
    temporal_firewall_allows, validate_admissibility, verify_descent, AdmissibilityVerdict,
    ApprovalDecision, ApprovalPolicy, BreakKind, Constitution, ConstitutionAmended,
    ConstitutionGenesis, ConstitutionLegitimacy, ConstitutionState, DescentCheck,
    DescentVerificationInput, GroundingFormula, InadmissibilityReason, LazyConsensusPolicy,
    LazyWindowState, PolicyContext, PolicyOutcome, PolicySlice, SelfCheck, VerifiedGenesis,
    VoteBudgetPolicy, WeightFormula, CONSTITUTION_0_HONEST_LABEL, INTERPRETER_VERSION,
    REDUCER_VERSION,
};
pub use crate::deliberation::round::{open_round, FrozenPolicyInputs, RoundOpened};
pub use crate::sharing_policy::{
    SharingAdminDesignated, SharingAdminRevoked, SharingAudience, SharingDefaultSet,
    SharingPolicyState, SharingScope,
};
pub use crate::value::{Span, TextPositionSelector, TextQuoteSelector};
pub use ideapot_kernel;

use ideapot_kernel::canonical::{sha256, CanonicalBytes, CanonicalEncode, CanonicalEncoder, Hash};
use ideapot_kernel::hashchain::{event_hash, genesis_prev_hash, Actor, ActorKind, EventHeader};

use ideapot_kernel::Decimal;
use ideapot_kernel::Uuid;
/// Fixed v7-shaped reference event id for golden fixture headers.
pub const REFERENCE_EVENT_ID: Uuid = Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_000f_4241);
/// Fixed v7-shaped reference event id for the round-opened golden fixture.
pub const REFERENCE_EVENT_ID_ROUND: Uuid =
    Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_0000_0018);
/// Fixed v7-shaped reference command id filling the AD-7 causation envelope
/// in golden fixture headers (the only emitters today are commands).
pub const REFERENCE_COMMAND_ID: Uuid = Uuid::from_u128(0x018f_1cd1_5f5f_7000_8000_0000_0bad_c0de);
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ERR_ROUND_POISON: &str = "ROUND_POISON";
pub const ERR_POLICY_SLICE_MISMATCH: &str = "POLICY_SLICE_MISMATCH";

/// Domain error — pure, no I/O.
#[derive(Debug)]
pub enum DomainError {
    /// The command is invalid for the current aggregate state.
    InvalidCommand(String),
    /// A comment with this ID already exists in the stream.
    DuplicateCommentId(u64),
    /// A comment with this ID already exists in the stream (production Uuid aggregate).
    DuplicateComment(ideapot_kernel::Uuid),
    /// Re-import of identical content hash was rejected.
    NoChange,
    /// Imported content must not be empty.
    EmptyContent,
    /// Imported content contains no anchorable structural blocks.
    NoRenderableBlocks,
    /// The anchor_id does not exist on the target artifact's span_anchors.
    /// Raised by the comment handler (not by `comment::decide`).
    InvalidAnchor(String),
    /// Folded constitution hash did not match the pinned round hash.
    RoundPoison { folded: Hash, pinned: Hash },
    /// Extracted policy slice hash did not match the pinned round hash.
    PolicySliceMismatch { extracted: Hash, pinned: Hash },
}

impl core::fmt::Display for DomainError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidCommand(msg) => write!(f, "invalid command: {msg}"),
            Self::DuplicateCommentId(id) => {
                write!(f, "duplicate comment id: {id}")
            }
            Self::DuplicateComment(id) => write!(f, "duplicate comment: {id}"),
            Self::NoChange => write!(f, "no change: content hash is identical"),
            Self::EmptyContent => write!(f, "imported content must not be empty"),
            Self::NoRenderableBlocks => {
                write!(f, "no anchorable content found: document contains no structural blocks (headings, paragraphs, lists, etc.)")
            }
            Self::InvalidAnchor(anchor_id) => {
                write!(
                    f,
                    "invalid anchor: {anchor_id} does not exist on the artifact"
                )
            }
            Self::RoundPoison { folded, pinned } => write!(
                f,
                "{ERR_ROUND_POISON}: folded constitution hash {folded} did not match pinned hash {pinned}"
            ),
            Self::PolicySliceMismatch { extracted, pinned } => write!(
                f,
                "{ERR_POLICY_SLICE_MISMATCH}: extracted policy slice hash {extracted} did not match pinned hash {pinned}"
            ),
        }
    }
}

impl std::error::Error for DomainError {}

/// Visibility marker for the Story 1.2 reference comment event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommentVisibility {
    Public,
    ModeratorsOnly,
}

/// Reference event payload for the canonical codec golden vectors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentAdded {
    pub comment_id: u64,
    pub author_id: String,
    pub body: String,
    pub reputation_score: Decimal,
    pub parent_id: Option<u64>,
    pub visibility: CommentVisibility,
}

/// Recorded fact that an external anchor accepted a content hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorReceiptRecorded {
    pub target_hash: Hash,
    pub anchor_kind: String,
    pub receipt: Vec<u8>,
}

/// Domain event vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainEvent {
    AiSession(ai_session::AiSessionEvent),
    AlignmentRecorded(alignment::AlignmentRecorded),
    AlignmentInvalidated(alignment::AlignmentInvalidated),
    AnchorReceiptRecorded(AnchorReceiptRecorded),
    ArtifactImported(ArtifactImported),
    ArtifactVersionCreated(ArtifactVersionCreated),
    ArtifactLinkedToTopic(ArtifactLinkedToTopic),
    ArtifactImpactRecorded(ArtifactImpactRecorded),
    CommentAdded(CommentAdded),
    CommentAnchored(CommentAnchored),
    ConstitutionAmended(ConstitutionAmended),
    ConstitutionGenesis(ConstitutionGenesis),
    DataProcessingApproved(data_processing::DataProcessingApproved),
    DataProcessingApprovalSet(data_processing::DataProcessingApprovalSet),
    DataProcessingApprovalRevoked(data_processing::DataProcessingApprovalRevoked),
    ExpertExchange(expert_exchange::ExpertExchangeEvent),
    Notification(notification::NotificationEvent),
    Execution(execution::ExecutionEvent),
    DecisionProposed(agreement::DecisionProposed),
    DecisionRevised(agreement::DecisionRevised),
    DecisionStatementRecorded(agreement::DecisionStatementRecorded),
    DecisionOfficialized(agreement::DecisionOfficialized),
    Reconsideration(agreement::reconsideration::ReconsiderationEvent),
    RoundOpened(RoundOpened),
    TopicOpened(topic::TopicOpened),
    TopicMemberAdmitted(topic::TopicMemberAdmitted),
    TopicMemberRemoved(topic::TopicMemberRemoved),
    TopicMemberRelated(topic::TopicMemberRelated),
    TopicPurposeRevised(topic::TopicPurposeRevised),
    TopicProfileRevised(topic::TopicProfileRevised),
    TopicInvariantProposed(topic::TopicInvariantProposed),
    TopicInvariantRevised(topic::TopicInvariantRevised),
    TopicKeyQuestionPosed(topic::TopicKeyQuestionPosed),
    TopicContextAdvanced(topic::TopicContextAdvanced),
    ScopeObjection(topic::scope_objection::ScopeObjectionEvent),
    ClientRelay(client_relay::ClientRelayEvent),
    GeneratedArtifact(artifact::generated::GeneratedArtifactEvent),
    Concept(concept::ConceptEvent),
    Delivery(delivery::DeliveryEvent),
    ConnectorScope(connector::ConnectorScopeEvent),
    MaterialRegistered(source::MaterialRegistered),
    MaterialRevised(source::MaterialRevised),
    MaterialWithdrawn(source::MaterialWithdrawn),
    MaterialDeletionRequested(source::MaterialDeletionRequested),
    MaterialAccessLost(source::MaterialAccessLost),
    MaterialUpstreamChanged(source::MaterialUpstreamChanged),
    MaterialAccessRestored(source::MaterialAccessRestored),
    ItemShared(sharing::ItemShared),
    ShareStopped(sharing::ShareStopped),
    SharingAdminDesignated(SharingAdminDesignated),
    SharingAdminRevoked(SharingAdminRevoked),
    SharingDefaultSet(SharingDefaultSet),
    ClaimRecorded(claim::ClaimRecorded),
    ClaimReviewed(claim::ClaimReviewed),
    ClaimRelated(claim::ClaimRelated),
    ObjectionRaised(claim::ObjectionRaised),
    ObjectionPositionMaintained(claim::ObjectionPositionMaintained),
    ObjectionResolved(claim::ObjectionResolved),
    StanceRecorded(stance::StanceRecorded),
}

/// Recorded reference event used only as a canonical/hash-chain golden subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedDomainEvent {
    pub header: EventHeader,
    pub event: DomainEvent,
}

impl CanonicalEncode for CommentVisibility {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::Public => enc.encode_enum_tag("Public"),
            Self::ModeratorsOnly => enc.encode_enum_tag("ModeratorsOnly"),
        }
    }
}

impl CanonicalEncode for CommentAdded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author_id", &self.author_id);
        enc.field("body", &self.body);
        enc.field("comment_id", &self.comment_id);
        enc.field("parent_id", &self.parent_id);
        enc.field("reputation_score", &self.reputation_score);
        enc.field("visibility", &self.visibility);
        enc.finish_map();
    }
}

impl CanonicalEncode for AnchorReceiptRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("anchor_kind", &self.anchor_kind);
        enc.field("receipt", &self.receipt);
        enc.field("target_hash", &self.target_hash);
        enc.finish_map();
    }
}

impl CanonicalEncode for DomainEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::AiSession(event) => enc.field("AiSession", event),
            Self::AlignmentRecorded(event) => enc.field("AlignmentRecorded", event),
            Self::AlignmentInvalidated(event) => enc.field("AlignmentInvalidated", event),
            Self::AnchorReceiptRecorded(event) => enc.field("AnchorReceiptRecorded", event),
            Self::ArtifactImported(event) => enc.field("ArtifactImported", event),
            Self::ArtifactVersionCreated(event) => enc.field("ArtifactVersionCreated", event),
            Self::ArtifactLinkedToTopic(event) => enc.field("ArtifactLinkedToTopic", event),
            Self::ArtifactImpactRecorded(event) => enc.field("ArtifactImpactRecorded", event),
            Self::CommentAdded(event) => enc.field("CommentAdded", event),
            Self::CommentAnchored(event) => enc.field("CommentAnchored", event),
            Self::ConstitutionAmended(event) => enc.field("ConstitutionAmended", event),
            Self::ConstitutionGenesis(event) => enc.field("ConstitutionGenesis", event),
            Self::DataProcessingApproved(event) => enc.field("DataProcessingApproved", event),
            Self::DataProcessingApprovalSet(event) => enc.field("DataProcessingApprovalSet", event),
            Self::DataProcessingApprovalRevoked(event) => {
                enc.field("DataProcessingApprovalRevoked", event)
            }
            Self::ExpertExchange(event) => enc.field("ExpertExchange", event),
            Self::Notification(event) => enc.field("Notification", event),
            Self::Execution(event) => enc.field("Execution", event),
            Self::DecisionProposed(event) => enc.field("DecisionProposed", event),
            Self::DecisionRevised(event) => enc.field("DecisionRevised", event),
            Self::DecisionStatementRecorded(event) => enc.field("DecisionStatementRecorded", event),
            Self::DecisionOfficialized(event) => enc.field("DecisionOfficialized", event),
            Self::Reconsideration(event) => enc.field("Reconsideration", event),
            Self::RoundOpened(event) => enc.field("RoundOpened", event),
            Self::TopicMemberAdmitted(event) => enc.field("TopicMemberAdmitted", event),
            Self::TopicMemberRemoved(event) => enc.field("TopicMemberRemoved", event),
            Self::TopicMemberRelated(event) => enc.field("TopicMemberRelated", event),
            Self::TopicOpened(event) => enc.field("TopicOpened", event),
            Self::TopicPurposeRevised(event) => enc.field("TopicPurposeRevised", event),
            Self::TopicProfileRevised(event) => enc.field("TopicProfileRevised", event),
            Self::TopicInvariantProposed(event) => enc.field("TopicInvariantProposed", event),
            Self::TopicInvariantRevised(event) => enc.field("TopicInvariantRevised", event),
            Self::TopicKeyQuestionPosed(event) => enc.field("TopicKeyQuestionPosed", event),
            Self::TopicContextAdvanced(event) => enc.field("TopicContextAdvanced", event),
            Self::ScopeObjection(event) => enc.field("ScopeObjection", event),
            Self::ClientRelay(event) => enc.field("ClientRelay", event),
            Self::GeneratedArtifact(event) => enc.field("GeneratedArtifact", event),
            Self::Concept(event) => enc.field("Concept", event),
            Self::Delivery(event) => enc.field("Delivery", event),
            Self::ConnectorScope(event) => enc.field("ConnectorScope", event),
            Self::MaterialRegistered(event) => enc.field("MaterialRegistered", event),
            Self::MaterialRevised(event) => enc.field("MaterialRevised", event),
            Self::MaterialWithdrawn(event) => enc.field("MaterialWithdrawn", event),
            Self::MaterialDeletionRequested(event) => enc.field("MaterialDeletionRequested", event),
            Self::MaterialAccessLost(event) => enc.field("MaterialAccessLost", event),
            Self::MaterialUpstreamChanged(event) => enc.field("MaterialUpstreamChanged", event),
            Self::MaterialAccessRestored(event) => enc.field("MaterialAccessRestored", event),
            Self::ItemShared(event) => enc.field("ItemShared", event),
            Self::ShareStopped(event) => enc.field("ShareStopped", event),
            Self::SharingAdminDesignated(event) => enc.field("SharingAdminDesignated", event),
            Self::SharingAdminRevoked(event) => enc.field("SharingAdminRevoked", event),
            Self::SharingDefaultSet(event) => enc.field("SharingDefaultSet", event),
            Self::ClaimRecorded(event) => enc.field("ClaimRecorded", event),
            Self::ClaimReviewed(event) => enc.field("ClaimReviewed", event),
            Self::ClaimRelated(event) => enc.field("ClaimRelated", event),
            Self::ObjectionRaised(event) => enc.field("ObjectionRaised", event),
            Self::ObjectionPositionMaintained(event) => {
                enc.field("ObjectionPositionMaintained", event)
            }
            Self::ObjectionResolved(event) => enc.field("ObjectionResolved", event),
            Self::StanceRecorded(event) => enc.field("StanceRecorded", event),
        }
        enc.finish_map();
    }
}

impl CanonicalEncode for RecordedDomainEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("event", &self.event);
        enc.field("header", &self.header);
        enc.finish_map();
    }
}

pub fn canonicalize<T: CanonicalEncode>(value: &T) -> CanonicalBytes {
    let mut enc = CanonicalEncoder::new();
    value.encode(&mut enc);
    enc.finish()
}

pub fn comment_added_record_from_body(body: &str) -> Result<RecordedDomainEvent, DomainError> {
    if body.is_empty() {
        return Err(DomainError::InvalidCommand(
            "comment body must not be empty".into(),
        ));
    }
    Ok(build_comment_added_record(body.to_owned()))
}

pub fn reference_comment_added_payload() -> DomainEvent {
    DomainEvent::CommentAdded(reference_comment_added())
}

pub fn reference_comment_added() -> CommentAdded {
    CommentAdded {
        comment_id: 42,
        author_id: "human-7".to_owned(),
        body: "NFC café comment".to_owned(),
        reputation_score: Decimal::new(150, 2),
        parent_id: None,
        visibility: CommentVisibility::Public,
    }
}

pub fn reference_recorded_comment_added() -> RecordedDomainEvent {
    build_comment_added_record("NFC café comment".to_owned())
}

fn build_comment_added_record(body: String) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        body,
        ..reference_comment_added()
    });
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: REFERENCE_EVENT_ID,
            causation_id: REFERENCE_COMMAND_ID,
            correlation_id: REFERENCE_COMMAND_ID,
            actor: Actor {
                kind: ActorKind::Human,
                id: "human-7".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
            payload,
        },
        event,
    }
}

pub fn reference_comment_added_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_comment_added())
}

pub fn reference_comment_added_sha256() -> Hash {
    sha256(&reference_comment_added_canonical_bytes())
}

pub fn reference_comment_added_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_comment_added().header,
    )
}

// ── Reference artifact events for golden vectors (Story 1.8) ─────────────────

fn reference_artifact_markdown() -> String {
    "# Reference Artifact\n\nReference body paragraph.".to_owned()
}

fn reference_artifact_source_ref(content_hash: Hash) -> SourceRef {
    SourceRef {
        kind: SourceKind::LocalFile,
        uri: "/reference/path.md".to_owned(),
        content_hash,
    }
}

fn reference_artifact_metadata() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("title".to_owned(), "Reference Artifact".to_owned());
    map
}

pub fn reference_artifact_imported() -> ArtifactImported {
    let markdown = reference_artifact_markdown();
    ArtifactImported {
        artifact_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
        content_hash: Hash::from_bytes([0xAB; 32]),
        markdown_body: markdown.clone(),
        metadata: reference_artifact_metadata(),
        source_ref: reference_artifact_source_ref(Hash::from_bytes([0xAB; 32])),
        span_anchors: crate::artifact::compute_span_anchors(&markdown),
        title: Some("Reference Artifact".to_owned()),
        version_number: 1,
    }
}

pub fn reference_artifact_version_created() -> ArtifactVersionCreated {
    let markdown = "# Reference Artifact\n\nUpdated reference body paragraph.".to_owned();
    let mut metadata = reference_artifact_metadata();
    metadata.insert("status".to_owned(), "draft".to_owned());
    ArtifactVersionCreated {
        artifact_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
        content_hash: Hash::from_bytes([0xCD; 32]),
        markdown_body: markdown.clone(),
        metadata,
        source_ref: reference_artifact_source_ref(Hash::from_bytes([0xCD; 32])),
        span_anchors: crate::artifact::compute_span_anchors(&markdown),
        title: Some("Reference Artifact".to_owned()),
        version_number: 2,
    }
}

fn build_artifact_imported_record() -> RecordedDomainEvent {
    let event = DomainEvent::ArtifactImported(reference_artifact_imported());
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: REFERENCE_EVENT_ID,
            causation_id: REFERENCE_COMMAND_ID,
            correlation_id: REFERENCE_COMMAND_ID,
            actor: Actor {
                kind: ActorKind::Human,
                id: "human-7".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
            payload,
        },
        event,
    }
}

fn build_artifact_version_created_record() -> RecordedDomainEvent {
    let event = DomainEvent::ArtifactVersionCreated(reference_artifact_version_created());
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: REFERENCE_EVENT_ID,
            causation_id: REFERENCE_COMMAND_ID,
            correlation_id: REFERENCE_COMMAND_ID,
            actor: Actor {
                kind: ActorKind::Human,
                id: "human-7".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
            payload,
        },
        event,
    }
}

pub fn reference_recorded_artifact_imported() -> RecordedDomainEvent {
    build_artifact_imported_record()
}

pub fn reference_recorded_artifact_version_created() -> RecordedDomainEvent {
    build_artifact_version_created_record()
}

pub fn reference_artifact_imported_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_artifact_imported())
}

pub fn reference_artifact_version_created_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_artifact_version_created())
}

pub fn reference_artifact_imported_sha256() -> Hash {
    sha256(&reference_artifact_imported_canonical_bytes())
}

pub fn reference_artifact_version_created_sha256() -> Hash {
    sha256(&reference_artifact_version_created_canonical_bytes())
}

pub fn reference_artifact_imported_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_artifact_imported().header,
    )
}

pub fn reference_artifact_version_created_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_artifact_version_created().header,
    )
}

// ── Reference comment events for golden vectors (Story 1.9) ──────────────────

pub fn reference_comment_anchored() -> CommentAnchored {
    CommentAnchored {
        comment_id: Uuid::from_u128(0x2222_0001_0000_0000_0000_0000_0000_0001),
        artifact_id: Uuid::from_u128(0xAAAA_0001_0000_0000_0000_0000_0000_0001),
        author_id: "human-7".to_owned(),
        body: "This paragraph needs clarification.".to_owned(),
        anchor: Span {
            anchor_id: "a1b2c3d4e5f6".to_owned(),
            text_quote: TextQuoteSelector {
                exact: "selected text here".to_owned(),
                prefix: "some prefix context chars ".to_owned(),
                suffix: " some suffix context chars".to_owned(),
            },
            text_position: TextPositionSelector { start: 10, end: 28 },
        },
        parent_id: None,
    }
}

fn build_comment_anchored_record() -> RecordedDomainEvent {
    let event = DomainEvent::CommentAnchored(reference_comment_anchored());
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: REFERENCE_EVENT_ID,
            causation_id: REFERENCE_COMMAND_ID,
            correlation_id: REFERENCE_COMMAND_ID,
            actor: Actor {
                kind: ActorKind::Human,
                id: "human-7".to_owned(),
            },
            recorded_at: 1_719_400_000_000,
            stream_id: ideapot_kernel::hashchain::REFERENCE_STREAM_ID,
            payload,
        },
        event,
    }
}

pub fn reference_recorded_comment_anchored() -> RecordedDomainEvent {
    build_comment_anchored_record()
}

pub fn reference_comment_anchored_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_comment_anchored())
}

pub fn reference_comment_anchored_sha256() -> Hash {
    sha256(&reference_comment_anchored_canonical_bytes())
}

pub fn reference_comment_anchored_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_comment_anchored().header,
    )
}

// ── Reference constitution for golden vectors (Story 2.1) ────────────────────

/// Reference constitution for the golden vector suite — the same
/// `FOUNDER-POSITED, UNRATIFIED` seed used as the real bootstrap default
/// (there is no separate "test-only" constitution; the seed IS the fixture).
pub fn reference_constitution() -> Constitution {
    constitution::default_constitution_0()
}

pub fn reference_constitution_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_constitution())
}

pub fn reference_constitution_sha256() -> Hash {
    sha256(&reference_constitution_canonical_bytes())
}

// ── Reference round-open event for golden vectors (Story 2.4) ───────────────

pub fn reference_round_opened() -> RoundOpened {
    let constitution = reference_constitution();
    RoundOpened {
        round_id: Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0024),
        policy_slice: extract_policy_slice(&constitution),
        constitution_version: constitution_version(&constitution),
        frozen_inputs: FrozenPolicyInputs {
            blast_radius: Decimal::new(125, 2),
        },
    }
}

fn build_round_opened_record() -> RecordedDomainEvent {
    let event = DomainEvent::RoundOpened(reference_round_opened());
    let payload = canonicalize(&event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: REFERENCE_EVENT_ID_ROUND,
            causation_id: REFERENCE_COMMAND_ID,
            correlation_id: REFERENCE_COMMAND_ID,
            actor: Actor {
                kind: ActorKind::System,
                id: "round-open-policy-pin-fixture".to_owned(),
            },
            recorded_at: 1_719_400_000_024,
            stream_id: Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0024),
            payload,
        },
        event,
    }
}

pub fn reference_recorded_round_opened() -> RecordedDomainEvent {
    build_round_opened_record()
}

pub fn reference_round_opened_canonical_bytes() -> CanonicalBytes {
    canonicalize(&reference_recorded_round_opened())
}

pub fn reference_round_opened_sha256() -> Hash {
    sha256(&reference_round_opened_canonical_bytes())
}

pub fn reference_round_opened_event_hash() -> Hash {
    event_hash(
        &genesis_prev_hash(),
        &reference_recorded_round_opened().header,
    )
}
