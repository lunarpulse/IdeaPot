// Wire is the serde boundary — serde_json::Value is legitimate here (not domain).
//
// The `disallowed-types` lint cannot be suppressed per struct/field for
// `serde_json::Value`; the only effective scope is crate-level. This allow is
// intentionally scoped to the serde boundary: any new `Value` (or other
// disallowed-type) usage in this crate must be justified in review.
#![allow(clippy::disallowed_types)]
//!
//! Internal crate dependency: `kernel` only (adapter-free, domain-free).
//! External dependencies: `serde`, `serde_json`, `uuid`, and shared Unicode question normalization.
//!
//! This crate is the serde boundary: wire DTOs serialize with `serde_json`,
//! distinct from the canonical codec in `kernel` which hashes `EventHeader.payload`.
//! Wire→domain translation happens at the server/adapter boundary (not here).
//!
//! # Wire-format notes
//!
//! * `serde_json::Value` map keys are serialized in alphabetical order by
//!   `serde_json`. Golden vectors assume this ordering.
//! * `WireEnvelope<T>` derives `Eq` only when `T: Eq`. Payloads containing
//!   `serde_json::Value` (e.g. `CommandWire`, `RecordedEventWire`) are `PartialEq`
//!   only because `Value: !Eq` (floating-point NaN).

pub use ideapot_kernel;
pub mod agreement;
pub use agreement::*;
pub mod artifact;
pub use artifact::*;
pub mod attention;
pub use attention::*;
pub mod client_relay;
pub use client_relay::*;
pub mod concept;
pub use concept::*;
pub mod connector;
pub use connector::*;
pub mod data_processing;
pub use data_processing::*;
pub mod delivery;
pub use delivery::*;
pub mod execution;
pub use execution::*;
pub mod locale;
pub use locale::*;
pub mod message;
pub use message::*;
pub mod identity;
pub use identity::*;
pub mod impact;
pub use impact::*;
pub mod progress;
pub use progress::*;
pub mod scope_objection;
pub use scope_objection::*;
pub mod workbench;
pub use workbench::*;
pub mod sharing;
pub use sharing::*;
pub mod sharing_policy;
pub use sharing_policy::*;
pub mod understanding;
pub use understanding::*;

use caseless::Caseless;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

// ============================================================================
// Wire envelope
// ============================================================================

/// Current wire envelope schema version.
pub const WIRE_SCHEMA_VERSION: u32 = 1;

/// Versioned wire envelope for all command/event payloads crossing crate boundaries.
///
/// The envelope is the over-the-wire representation, serialized with serde_json.
/// It is DISTINCT from the canonical codec (kernel) — the canonical codec hashes
/// EventHeader.payload; this envelope wraps the full event/command for transport.
///
/// `Eq` is derived conditionally: `WireEnvelope<T>: Eq` only when `T: Eq`.
/// Envelopes carrying `serde_json::Value` payloads are therefore `PartialEq` only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireEnvelope<T> {
    pub schema_version: u32,
    /// Envelope correlation identifier. Omitted from JSON when `None` is
    /// serialized as `null` rather than skipped, to make the optional field
    /// explicit for compact logging while keeping a stable top-level shape.
    #[serde(default)]
    pub command_id: Option<Uuid>,
    pub kind: String,
    pub payload: T,
    /// Forward-reserved: causal chain + provenance metadata.
    /// Initially None/empty. E5/E10 populate with causation event IDs, originating
    /// comment/member references, and DAG node links.
    #[serde(default, skip_serializing_if = "is_empty_provenance")]
    pub provenance_causation: Option<ProvenanceCausation>,
    /// Forward-reserved: cost attribution metadata.
    /// Initially None/empty. E5/E11 populate with token counts, model IDs, prices.
    #[serde(default, skip_serializing_if = "is_empty_cost")]
    pub cost: Option<CostAttribution>,
    /// Forward-reserved: source capability + ACL metadata.
    /// Initially None/empty. E3/E11 populate with source refs and capability flags.
    #[serde(default, skip_serializing_if = "is_empty_source_capability")]
    pub source_capability: Option<SourceCapability>,
}

// ============================================================================
// Forward-reserved field types (additive structs, NO serde(flatten), NO extra map)
// ============================================================================

/// Maximum number of causal predecessor event IDs accepted on the wire.
///
/// This is a defense-in-depth limit: a future producer sending an enormous
/// causal chain could cause memory blow-up during deserialization before
/// application limits apply. Enforcement at the server boundary is the
/// responsibility of the wire→domain translator (Story 1.7a+).
pub const MAX_CAUSE_EVENT_IDS: usize = 1024;

/// Forward-reserved provenance/causation fields.
/// Fields are additive-only after 1.5a. New fields use `#[serde(default)]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ProvenanceCausation {
    /// IDs of causal predecessor events (DAG edges).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cause_event_ids: Vec<Uuid>,
    /// Originating actor (comment author, agent, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originator: Option<ActorWire>,
}

impl ProvenanceCausation {
    /// Construct a `ProvenanceCausation` after enforcing the wire-side length
    /// bound on `cause_event_ids`. Returns `None` if the bound is violated.
    pub fn try_new(cause_event_ids: Vec<Uuid>, originator: Option<ActorWire>) -> Option<Self> {
        if cause_event_ids.len() > MAX_CAUSE_EVENT_IDS {
            return None;
        }
        Some(Self {
            cause_event_ids,
            originator,
        })
    }
}

/// Forward-reserved cost attribution fields.
/// Fields are additive-only after 1.5a. New fields use `#[serde(default)]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CostAttribution {
    /// LLM model identifier used for this event/command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    /// Token count (input + output) for this invocation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_count: Option<u64>,
}

/// Forward-reserved source capability fields.
/// Fields are additive-only after 1.5a. New fields use `#[serde(default)]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SourceCapability {
    /// Source reference (URL, git ref, file path) for access inheritance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
}

fn is_empty_provenance(pc: &Option<ProvenanceCausation>) -> bool {
    pc.as_ref()
        .is_none_or(|p| p.cause_event_ids.is_empty() && p.originator.is_none())
}

fn is_empty_cost(cost: &Option<CostAttribution>) -> bool {
    cost.as_ref()
        .is_none_or(|c| c.model_id.is_none() && c.token_count.is_none())
}

fn is_empty_source_capability(sc: &Option<SourceCapability>) -> bool {
    sc.as_ref().is_none_or(|s| s.source_ref.is_none())
}

// ============================================================================
// Wire DTOs (NounWire naming per CONVENTIONS.md Pattern-6)
// ============================================================================

/// Form fields accepted by the password-login endpoint.
#[derive(Deserialize)]
pub struct LoginRequestWire {
    pub handle: String,
    pub password: String,
}

/// Versioned command body accepted by the topic-opening server function.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenTopicRequestWire {
    pub schema_version: u32,
    pub command_id: Uuid,
    pub title: String,
    pub purpose: String,
}

/// Public versioned reference to topic text stored outside the ledger event.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TopicContentRefWire {
    pub content_id: Uuid,
    pub version: u64,
}

/// Result of a successful OpenTopic command.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TopicOpenResultWire {
    pub topic_id: Uuid,
    pub title: TopicContentRefWire,
    pub purpose: TopicContentRefWire,
    pub version: u64,
    pub cursor: String,
}

/// Owner-scoped item returned from S-01.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TopicListItemWire {
    pub topic_id: Uuid,
    pub title: String,
    /// The topic version, as the context header shows it.
    pub version: u64,
    pub cursor: String,
}

/// Error code used for a rejected request.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum ErrorCodeWire {
    Denied,
    Conflict,
    Unauthenticated,
}

/// Versioned error envelope returned by HTTP endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorEnvelopeWire {
    pub schema_version: u32,
    pub code: ErrorCodeWire,
    pub message: String,
}

/// Wire DTO for a comment event payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentAddedWire {
    pub comment_id: u64,
    pub author_id: String,
    pub body: String,
    /// Decimal as string on the wire (no float — architecture D11).
    pub reputation_score: String,
    pub parent_id: Option<u64>,
    /// Visibility tag as a typed enum; wire values are PascalCase ("Public", ...).
    pub visibility: CommentVisibilityWire,
}

// ── Story 1.9 — anchored-comment wire DTOs ───────────────────────────────────

/// Wire DTO for a W3C Web Annotation `TextQuoteSelector` (Story 1.9, AC1/AC4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextQuoteSelectorWire {
    pub exact: String,
    pub prefix: String,
    pub suffix: String,
}

/// Wire DTO for a W3C Web Annotation `TextPositionSelector` (Story 1.9, AC4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextPositionSelectorWire {
    pub start: u32,
    pub end: u32,
}

/// Wire DTO for the W3C selector composite anchored to an artifact span
/// (Story 1.9). Carries all three selector layers; the anchor identity is
/// stable here — re-anchor/orphan transitions are deferred to Story 3.3.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentAnchorWire {
    /// `SpanAnchorId` (12-hex content-hash) from Story 1.8 — primary anchor.
    pub anchor_id: String,
    pub text_quote: TextQuoteSelectorWire,
    pub text_position: TextPositionSelectorWire,
}

/// Wire DTO for a `CommentAnchored` event payload (Story 1.9, AC1/AC2).
///
/// `parent_id` is the thread seam — recorded on the wire but rendered as a
/// flat list in 1.9 (threaded display is additive, out of scope here).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentAnchoredWire {
    pub comment_id: Uuid,
    pub artifact_id: Uuid,
    pub author_id: String,
    pub body: String,
    pub anchor: CommentAnchorWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Uuid>,
}

/// Wire DTO for an artifact-imported event payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactImportedWire {
    pub artifact_id: Uuid,
    /// Hex-encoded SHA-256 of the raw source content.
    pub content_hash: String,
    pub markdown_body: String,
    /// Frontmatter metadata extracted by the acquisition adapter.
    pub metadata: std::collections::BTreeMap<String, String>,
    pub source_ref: SourceRefWire,
    pub span_anchors: Vec<SpanAnchorWire>,
    pub title: Option<String>,
    pub version_number: u32,
}

/// Wire DTO for an artifact-version-created event payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactVersionCreatedWire {
    pub artifact_id: Uuid,
    /// Hex-encoded SHA-256 of the raw source content.
    pub content_hash: String,
    pub markdown_body: String,
    /// Frontmatter metadata extracted by the acquisition adapter.
    pub metadata: std::collections::BTreeMap<String, String>,
    pub source_ref: SourceRefWire,
    pub span_anchors: Vec<SpanAnchorWire>,
    pub title: Option<String>,
    pub version_number: u32,
}

/// Wire DTO for a source reference.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRefWire {
    pub kind: SourceKindWire,
    pub uri: String,
    /// Hex-encoded SHA-256 of the raw source content.
    pub content_hash: String,
}

/// Source kind on the wire.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum SourceKindWire {
    LocalFile,
}

/// Wire DTO for a span anchor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpanAnchorWire {
    pub anchor_id: String,
    pub block_type: BlockTypeWire,
    pub content_preview: String,
    pub offset: u64,
}

/// Block type on the wire.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "level", rename_all = "PascalCase")]
pub enum BlockTypeWire {
    Heading { level: u8 },
    Paragraph,
    ListItem,
    CodeFence,
    Blockquote,
    Table,
    ThematicBreak,
}

/// Wire DTO for an actor (identity attribution).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActorWire {
    /// Actor kind as a typed enum; wire values are PascalCase ("Human", ...).
    pub kind: ActorKindWire,
    pub id: String,
}
/// Wire DTO for a recorded event (the full over-the-wire event representation).
///
/// `payload` is `serde_json::Value` because the wire layer is format-agnostic
/// over payload types. `Value` does NOT implement `Eq` (f64 NaN), so this type
/// derives `PartialEq` only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecordedEventWire {
    pub event_id: Uuid,
    pub stream_id: Uuid,
    pub schema_version: u32,
    pub actor: ActorWire,
    pub recorded_at: i64,
    pub kind: String,
    pub payload: serde_json::Value,
    #[serde(default, skip_serializing_if = "is_empty_provenance")]
    pub provenance_causation: Option<ProvenanceCausation>,
    #[serde(default, skip_serializing_if = "is_empty_cost")]
    pub cost: Option<CostAttribution>,
    #[serde(default, skip_serializing_if = "is_empty_source_capability")]
    pub source_capability: Option<SourceCapability>,
}

/// Wire DTO for a command submission payload.
///
/// `command_id` lives on [`WireEnvelope`], not here — single ownership
/// prevents disagreement between envelope and payload (preflight consensus).
///
/// `schema_version` and `kind` are duplicated here intentionally: the envelope's
/// values are authoritative for routing/framing, while the inner payload values
/// are authoritative for domain dispatch. Consumers MUST NOT silently merge
/// them; the server-side translator (Story 1.7a+) validates the contract.
///
/// `payload` is `serde_json::Value` — derives `PartialEq` only (no `Eq`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CommandWire {
    pub schema_version: u32,
    pub kind: String,
    pub payload: serde_json::Value,
}

/// Actor kind on the wire.
///
/// Wire values are PascalCase to match the existing `kernel::hashchain::ActorKind`
/// serialization. Unknown variants are rejected at deserialization time.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum ActorKindWire {
    Human,
    Agent,
    System,
}

/// Comment visibility on the wire.
///
/// Wire values are PascalCase ("Public", "Internal", ...).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum CommentVisibilityWire {
    Public,
    Internal,
    Private,
}

/// Presence state on the wire.
///
/// Wire values are snake_case ("viewing", "active", "ai_generating", ...).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenceStateWire {
    Viewing,
    Active,
    AiGenerating,
    Away,
    StaleGone,
}

/// Derive the honest presence state from time since the last heartbeat.
///
/// Callers compute `age` at their own edge. The same total function is linked
/// by server and browser so a silent client cannot retain a fresh-looking chip.
pub fn presence_state(age: core::time::Duration) -> PresenceStateWire {
    match age.as_secs() {
        0 => PresenceStateWire::Viewing,
        1..=29 => PresenceStateWire::Active,
        30..=120 => PresenceStateWire::Away,
        _ => PresenceStateWire::StaleGone,
    }
}

/// Metadata-only invalidation contract. Unknown kinds fail closed at the client.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Resync,
    AccessRecheck,
    Topic,
    Material,
    Claim,
    Share,
    AiSession,
    ExpertRequest,
    Understanding,
    Agreement,
    Execution,
    /// Participation objections of one topic; wakes only S-09 and attention.
    ParticipationScope,
    /// Client relay records of one topic; wakes S-11, the S-02 client relay
    /// summary, the S-02 official view (its client review line), the S-02
    /// workbench (its citable client statements) and attention.
    ClientRelay,
    /// Generated artifact drafts of one topic; wakes S-10, the S-09 impact
    /// review, the S-10 handoff candidates and attention.
    Artifact,
    /// Concepts and meanings of one topic; wakes S-06, the S-09 impact
    /// review, the S-02 workbench, the S-10 handoff candidates and attention.
    Concept,
    /// Export and delivery records of one topic; wakes the S-10 handoff
    /// records and attention.
    Delivery,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChangeNotificationWire {
    pub schema_version: u16,
    pub kind: ChangeKind,
    pub topic_id: Option<Uuid>,
    pub cursor: String,
}

/// A read either reflects its minimum position or returns no protected content.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReflectedReadWire<T> {
    Ready { value: T, cursor: String },
    Pending,
}

/// Wire DTO for a presence update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresenceWire {
    pub actor: ActorWire,
    /// Human-readable identity; presence is never communicated by hue alone.
    pub actor_name: String,
    /// Presence state as a typed enum; wire values are snake_case.
    pub state: PresenceStateWire,
    /// Optional region/context identifier. Omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_id: Option<String>,
}

/// Explicit private-question submission; selection never starts a session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AskTopicAiRequestWire {
    pub session_id: String,
    pub command_id: String,
    pub question: String,
    #[serde(default)]
    pub objection_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
}

/// Private, owner-authorized AI session snapshot. It contains no user or access-control metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiSessionWire {
    pub session_id: String,
    pub topic_id: String,
    pub question_limit: u32,
    pub questions_used: u32,
    pub remaining: u32,
    pub exhausted: bool,
    pub resumed: bool,
    pub turns: Vec<AiSessionTurnWire>,
    pub insights: Vec<AiInsightWire>,
    pub summaries: Vec<AiSummaryWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breadth_depth_checks: Vec<BreadthDepthCheckWire>,
    /// The owner's AI wording suggestions for the topic's decision; never shared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wording_clarifications: Vec<WordingClarificationWire>,
    /// The owner's private AI claim drafts from selected materials; never
    /// shared, and no human claim until the owner adopts one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claim_drafts: Vec<ClaimDraftProposalWire>,
    /// The owner's private automatic question runs; absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automatic_runs: Vec<AutomaticRunWire>,
}

/// Where an automatic question run stands; wire values are snake_case.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AutomaticRunStatusWire {
    Generating,
    WaitingForAnswer,
    Exhausted,
    Stopped,
    Interrupted,
    Completed,
}

/// One fixed step of the automatic pipeline; wire values are snake_case.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStepWire {
    AnswerReview,
    ContextCheck,
    NextQuestion,
}

/// One private automatic question run. Owner and privacy are implicit: only
/// the session owner receives it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomaticRunWire {
    pub run_id: Uuid,
    pub status: AutomaticRunStatusWire,
    pub topic_version: u64,
    pub questions: Vec<AutomaticQuestionWire>,
    /// The step the run could not afford and stopped at; omitted when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_check: Option<CheckStepWire>,
    /// The step this run took over from the exhausted run before it; omitted
    /// when it started from the beginning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued: Option<CheckStepWire>,
}

/// One automatic question; text fields are `None` when not readable.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomaticQuestionWire {
    pub question_id: Uuid,
    pub question: Option<String>,
    pub reason: Option<String>,
    pub answer: Option<String>,
    pub reused: bool,
    /// The existing evidence the question was judged already covered by, as it
    /// still stands: only evidence the owner may rely on now is listed. A
    /// covered question was recorded but not asked; the owner may still answer
    /// it. Omitted when the question was asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered_by: Vec<CoveredByWire>,
    /// This owner may record an answer against the current question.
    pub answerable: bool,
    /// The steps run for this question, in the order they finished; empty (and
    /// omitted) while none ran. The step output stays in the owner's private
    /// record and is never part of this payload.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<CheckStepWire>,
}

/// One piece of existing evidence that covered an automatic question. Identity
/// only: titles come from the owner's own material list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoveredByWire {
    /// An exact material version the owner can read.
    Material { material_id: Uuid, version: u64 },
    /// The owner's own understanding check of the current topic version.
    UnderstandingCheck { topic_version: u64 },
}

/// Explicit start of automatic questions for the owner's session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartAutomaticQuestionsWire {
    pub session_id: Uuid,
    pub command_id: Uuid,
}

/// The owner's answer to one automatic question.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnswerAutomaticQuestionWire {
    pub session_id: Uuid,
    pub run_id: Uuid,
    pub question_id: Uuid,
    pub command_id: Uuid,
    pub answer: String,
}

/// The owner's stop of one automatic question run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StopAutomaticQuestionsWire {
    pub session_id: Uuid,
    pub run_id: Uuid,
    pub command_id: Uuid,
}

/// Explicit request for an AI claim draft from the owner's selected exact
/// material versions. The ids are the owner's own session and command ids.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClaimDraftRequestWire {
    pub session_id: Uuid,
    pub command_id: Uuid,
    pub materials: Vec<MaterialCitationWire>,
}

/// One stored AI claim draft as its owner sees it. `proposal_id` is the
/// owner's own handle for adopting it; no other id crosses this boundary.
/// A revoked draft carries `text: None` and no citations.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClaimDraftProposalWire {
    pub proposal_id: Uuid,
    pub status: ProposalStatusWire,
    pub text: Option<String>,
    pub citations: Vec<ClaimDraftCitationWire>,
    /// How many selected materials the AI was given.
    pub inputs_used: u32,
    /// Visible perspective records the AI was not given, by kind. Absent when
    /// not captured, which says nothing about full coverage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective_omissions: Option<PerspectiveOmissionsWire>,
    /// Whether every material the AI was given is readable by the whole topic,
    /// so the draft may become a shared claim.
    pub topic_recordable: bool,
}

/// One server-verified citation of a claim draft: the exact material version
/// and the UTF-8 byte range of the excerpt within it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClaimDraftCitationWire {
    pub material: MaterialCitationWire,
    pub start_byte: u64,
    pub end_byte: u64,
    pub excerpt: String,
}

/// Explicit request for an AI wording suggestion on the stored decision
/// wording version the requester is looking at. The ids are the owner's own
/// session and command ids.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordingClarificationRequestWire {
    pub session_id: String,
    pub command_id: String,
    pub topic_version: u64,
    pub wording_version: u64,
}

/// Which part of the decision a meaning-change point is about.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClarifiedFieldWire {
    Wording,
    Conditions,
    Uncertainty,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeaningChangePointWire {
    pub field: ClarifiedFieldWire,
    pub point: String,
}

/// One stored AI wording suggestion as its owner sees it. It carries only a
/// ledger-order number, never a content, event, member, decision or claim id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordingClarificationWire {
    pub number: u32,
    pub topic_version: u64,
    pub wording_version: u64,
    pub unchanged: bool,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub change_points: Vec<MeaningChangePointWire>,
    pub premises_used: u32,
    pub premises_omitted: u32,
    /// Visible perspective records the AI was not given, by kind, as captured
    /// when the suggestion was made and checked against what the owner may
    /// see now. Absent for a suggestion made before this was captured, which
    /// says nothing about full coverage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective_omissions: Option<PerspectiveOmissionsWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<AiStaleReasonWire>,
}

/// Counts of omitted perspective records by kind. Never a target, source or
/// record identifier.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerspectiveOmissionsWire {
    pub unresolved_dissent: u32,
    pub condition: u32,
    pub uncertainty: u32,
    pub objection: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiSessionTurnWire {
    pub turn_id: String,
    pub question: String,
    pub answer: AiAnswerWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
}

/// The requester's own choice for one area; the AI never sets it.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AreaImportanceWire {
    #[default]
    Normal,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckAreaRequestWire {
    pub label: String,
    #[serde(default)]
    pub importance: AreaImportanceWire,
}

/// Explicit breadth and depth check request; zero to five areas.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BreadthDepthCheckRequestWire {
    pub session_id: String,
    pub command_id: String,
    #[serde(default)]
    pub areas: Vec<CheckAreaRequestWire>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoverageLevelWire {
    Covered,
    Shallow,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckAreaWire {
    pub label: String,
    pub importance: AreaImportanceWire,
    /// `true` for an area the requester named, `false` for one the AI designated.
    pub requested: bool,
    /// Absent when the AI returned nothing for a requested area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<CoverageLevelWire>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A related member with no contribution in records the viewer can access.
/// The handle is already visible to every member; it also derives the S-02 anchor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingMemberPerspectiveWire {
    pub handle: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecordsUsedWire {
    pub perspective_records: u32,
    pub materials: u32,
    pub related_reasons: u32,
}

/// One stored check as its owner sees it. It carries no event id or content ref.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BreadthDepthCheckWire {
    pub check_id: String,
    pub areas: Vec<CheckAreaWire>,
    pub answer: AiAnswerWire,
    pub missing_members: Vec<MissingMemberPerspectiveWire>,
    pub members_changed: bool,
    pub records_used: RecordsUsedWire,
    /// Present only when the check proposed at least one key question. Visible
    /// to the check's owner alone, like the rest of the check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposals: Option<KeyQuestionProposalsWire>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatusWire {
    Current,
    Stale,
    Revoked,
}

/// The key questions a check proposed to its owner, judged now.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyQuestionProposalsWire {
    pub status: ProposalStatusWire,
    /// Empty once the sources the check used were revoked.
    pub questions: Vec<ProposedKeyQuestionWire>,
    /// Set when the owner's latest private set came from this check and is
    /// still current; the topic version it is bound to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adopted_for_topic_version: Option<u64>,
    /// Adopting would replace another current private set.
    pub replaces_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposedKeyQuestionWire {
    /// 1-based position in the check's proposals.
    pub proposal: u32,
    pub question: String,
    pub misunderstandings: Vec<String>,
}

/// The owner's human decision to add proposed questions to their own
/// understanding check.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdoptKeyQuestionsWire {
    pub session_id: String,
    pub command_id: String,
    pub check_id: String,
    pub questions: Vec<AdoptKeyQuestionInputWire>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdoptKeyQuestionInputWire {
    pub proposal: u32,
    pub question: String,
}

/// Conservative question equivalence shared by the browser lookup guard and
/// application matching: NFKC, full case folding, collapsed whitespace, then
/// trailing sentence punctuation removal. No paraphrase or fuzzy matching.
pub fn normalize_reuse_question(question: &str) -> String {
    let mut normalized = String::with_capacity(question.len());
    let mut pending_space = false;
    for character in question.nfkc().default_case_fold() {
        if character.is_whitespace() {
            pending_space = !normalized.is_empty();
        } else {
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            normalized.push(character);
        }
    }
    let length = normalized
        .trim_end_matches(|character: char| {
            character.is_whitespace() || matches!(character, '.' | '?' | '!' | '。' | '？' | '！')
        })
        .len();
    normalized.truncate(length);
    normalized
}

/// An existing AI turn readable by the asker and every question recipient.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReuseCandidateWire {
    pub session_id: String,
    pub turn_id: String,
    pub source: ReuseSourceWire,
    pub author: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facilitation_mode: Option<String>,
    pub answer: AiAnswerWire,
    pub changed_context: Vec<ReuseContextChangeWire>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReuseSourceWire {
    Own,
    Shared,
}

/// Visible change categories, never identities or counts of hidden facts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ReuseContextChangeWire {
    Claim,
    Invariant,
    Material,
}

/// Viewer-authorized cause categories only; never identifies protected evidence.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AiStaleReasonWire {
    EvidenceRevised,
    /// The source of this output is gone. It is also what a reader who may not
    /// ask about a deletion sees on an output withheld for a deletion request
    /// (see `SourceDeletionRequested`).
    SourceWithdrawn,
    OriginalLocationUnavailable,
    DependsOnStaleAnswer,
    ClaimCorrected,
    InvariantRevised,
    /// The original this output was made from has a pending deletion request:
    /// the output's text is withheld from every reader and never reused. Only
    /// a reader who may ask about that deletion is told this reason; any other
    /// reader of the same output gets `SourceWithdrawn`.
    SourceDeletionRequested,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiAnswerWire {
    pub evidence: Vec<String>,
    pub hypotheses: Vec<String>,
    pub unknowns: Vec<String>,
    pub inaccessible_evidence_count: u32,
    pub follow_up: Option<AiFollowUpWire>,
    #[serde(default)]
    pub partial_perspective: PartialPerspectiveWire,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<AiStaleReasonWire>,
}

impl AiAnswerWire {
    /// What a reader gets of an output whose original has a deletion request:
    /// no text of any kind and the reasons it is withheld.
    pub fn withheld(stale: Vec<AiStaleReasonWire>) -> Self {
        Self {
            evidence: Vec::new(),
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: PartialPerspectiveWire::default(),
            stale,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiFollowUpWire {
    pub question: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartialPerspectiveWire {
    pub input_budget: Option<u32>,
    pub missing: Vec<MissingPerspectiveWire>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingPerspectiveWire {
    pub kind: PerspectiveKindWire,
    pub target: PerspectiveTargetWire,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerspectiveKindWire {
    UnresolvedDissent,
    Condition,
    Uncertainty,
    Objection,
    SourceNotSent,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PerspectiveTargetWire {
    Claim { id: String },
    Invariant { id: String },
    Disputes { from: String, to: String },
    Objection { id: String },
}

/// Owner-confirmed expert clarification request. The question and reason are
/// the human-confirmed text; the source turn is a private lineage reference.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertRequestCreateWire {
    pub session_id: String,
    pub command_id: String,
    pub recipient_id: String,
    pub source_turn_id: String,
    pub question: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExpertRequestStatusWire {
    Unresolved,
    Pending,
}

/// Why an unresolved request cannot be sent now; computed on read.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExpertRequestBlockWire {
    RecipientUnavailable,
    QuestionLimit,
    SessionPaused,
}

/// Owner-only view of one request. It is never sent to the recipient.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertRequestWire {
    pub request_id: String,
    pub session_id: String,
    pub topic_id: String,
    pub recipient_id: String,
    pub question: String,
    pub reason: String,
    pub scope: String,
    pub context_topic_version: u64,
    pub source_turn_id: String,
    pub status: ExpertRequestStatusWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<ExpertRequestBlockWire>,
    pub remaining: u32,
    /// Display handle of the recipient while they are a current topic member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_handle: Option<String>,
    /// Whether the recipient can read it now (dispatched, still a related member).
    #[serde(default)]
    pub recipient_can_see: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at_micros: Option<i64>,
    /// The recipient's response; omitted while the request is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ExpertResponseWire>,
}

/// Where a request's exchange stands once the recipient has acted on it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExpertResponseStateWire {
    Answered,
    Declined,
    AnswerWithdrawn,
    RequestWithdrawn,
}

/// One response as its reader may see it. Bodies are present only while the
/// reader may read them now (`available`); a withdrawn answer never has one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertResponseWire {
    pub state: ExpertResponseStateWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responded_at_micros: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub available: bool,
}

/// The recipient's explicit "Send answer".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertAnswerWire {
    pub topic_id: String,
    pub request_id: String,
    pub command_id: String,
    pub answer: String,
}

/// The recipient's "Cannot answer", with an optional note.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertDeclineWire {
    pub topic_id: String,
    pub request_id: String,
    pub command_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A command about one request that carries no body (withdraw an answer).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertExchangeCommandWire {
    pub topic_id: String,
    pub request_id: String,
    pub command_id: String,
}

/// Which side of an earlier expert answer the viewer is on.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExpertAnswerSourceWire {
    /// An expert answered a request the viewer sent.
    AnswerToYou,
    /// The viewer answered someone's request.
    YourAnswer,
}

/// An earlier expert answer readable by the asker and every chosen recipient.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertAnswerCandidateWire {
    pub request_id: String,
    pub source: ExpertAnswerSourceWire,
    /// Who wrote the answer ("You" when it is the viewer).
    pub author: String,
    /// Who asked ("You" when it is the viewer).
    pub requester: String,
    pub question: String,
    pub answer: String,
    pub context_topic_version: u64,
    pub changed_context: Vec<ReuseContextChangeWire>,
}

/// A related topic member the owner may choose as a request recipient, with
/// the reason they were related. A suggestion, never a ranking.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertCandidateWire {
    pub member_id: String,
    pub handle: String,
    pub reason: String,
}

/// The author's explicit ask for an AI order over the request candidates,
/// after writing the question. `command_id` identifies the one ask: a retry
/// with it is never charged or sent to the provider again.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertSuggestionRequestWire {
    pub session_id: String,
    pub command_id: String,
    pub question: String,
}

/// One candidate in the model's order, with its short reason. Only ids of
/// current candidates appear; nothing is selected by it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuggestedExpertWire {
    pub member_id: String,
    pub handle: String,
    pub reason: String,
}

/// The model's order for the requester only, and the questions left in the
/// private session after the one this ask used.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExpertSuggestionWire {
    pub suggestions: Vec<SuggestedExpertWire>,
    pub remaining: u32,
}

/// What a recipient may read about a request sent to them: no session, turn,
/// command or requester-budget identifier exists on this type.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IncomingExpertRequestWire {
    pub request_id: String,
    pub requester: String,
    pub question: String,
    pub reason: String,
    pub context_topic_version: u64,
    pub sent_at_micros: i64,
    /// The recipient's own response; omitted while the request is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ExpertResponseWire>,
}

/// Generic safe error code; user-supplied private content never enters an error envelope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiSessionErrorWire {
    pub code: String,
}

/// The deployment's automation limit, read-only: how many questions one
/// private AI session may spend. `None` serializes as `null` and means the
/// deployment has no limit configured, so no session can be opened. It is the
/// value the server applies when it opens a session, never a session's own
/// (administrator-raised) limit.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomationLimitPolicyWire {
    pub question_limit: Option<u32>,
}
