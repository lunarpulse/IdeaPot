// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Constitution-as-data — SHAPE (closed coded enums) + PARAMETER (`Decimal`) split.
//!
//! Architecture D33: policy is versioned, auditable **data**, never hand-written
//! authority frozen into the compiler or a runtime DSL. Every formula family is
//! its own closed, `#[serde(tag = "kind")]`-style externally-tagged enum
//! (**SHAPE**, append-only — a new variant is a PR + `reducer_version` bump);
//! every numeric coefficient is a `Decimal` field on a variant (**PARAMETER**).
//! Interpretation (Story 2.2) is a `match` arm per variant — there is no
//! `eval()`, no expression tree, no interpreter loop, no DSL parser ("if there
//! is no evaluator, there is no evaluator to audit", D33.b). This module
//! contains no `eval`, `Expr`, `Ast`, or interpreter-shaped type; the SHAPE
//! enums below are matched exhaustively everywhere (no wildcard arms), so a
//! new formula shape is a compile-time closed-world change, never new data.
//!
//! Pattern-0 guarantee: this module performs NO I/O, no wall-clock access, no
//! random number generation, no float — `Decimal` only (D11). D30: domain
//! enums and the `Constitution` aggregate carry no `serde`/`sqlx` derives;
//! `CanonicalEncode` (below) is the only serialization path.
//!
//! `Constitution` is a pure policy **value object**, not an aggregate: it has
//! no version counter, no `min_reducer_version`, no amendment bookkeeping.
//! `constitution_version` is a content-hash — two constitutions with identical
//! parameters hash identically regardless of amendment history. Story 2.3
//! adds the aggregate wrapper, the content-addressed store, and the monotonic
//! version axes around this value object.

pub mod admissibility;

pub use admissibility::{validate_admissibility, AdmissibilityVerdict, InadmissibilityReason};

pub const CONSTITUTION_0_HONEST_LABEL: &str = "FOUNDER-POSITED, UNRATIFIED, blast-radius=total";

use ideapot_kernel::canonical::{sha256, CanonicalEncode, CanonicalEncoder, Hash};
use ideapot_kernel::Decimal;

// ── SHAPE enums (closed, one match arm per variant, no evaluator) ───────────

/// Weight formula — combines evidence signals into a single deliberation
/// weight (consumed by later epics' weighted-consensus fold).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeightFormula {
    LinearV1 {
        w_evidence: Decimal,
        w_intensity: Decimal,
        w_relevance: Decimal,
        w_expertise: Decimal,
    },
}

impl WeightFormula {
    /// Sum of the linear coefficients. A pure per-variant helper (not a
    /// generic evaluator) used to sanity-check formula parameters.
    pub fn coefficient_sum(&self) -> Option<Decimal> {
        match self {
            Self::LinearV1 {
                w_evidence,
                w_intensity,
                w_relevance,
                w_expertise,
            } => w_evidence
                .checked_add(*w_intensity)
                .and_then(|sum| sum.checked_add(*w_relevance))
                .and_then(|sum| sum.checked_add(*w_expertise)),
        }
    }
}

/// Grounding formula — pass/fail threshold for source-grounding strength
/// (consumed by Epic 6's grounding-verify predicate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroundingFormula {
    StepV1 { required_strength: Decimal },
}

/// Approval policy — the consent/decision-rule selector (Epic 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalPolicy {
    ConsentV1 {
        threshold: Decimal,
        quorum: Decimal,
        supermajority_fallback: Decimal,
    },
}

/// Lazy-consensus policy — opportunity/backstop window timing (Epic 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LazyConsensusPolicy {
    OpportunityBasedV1 {
        active_window_ms: Decimal,
        backstop_window_ms: Decimal,
    },
}

/// Vote-budget policy — finite vote-points per round (Epic 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoteBudgetPolicy {
    FixedPerRoundV1 { budget: Decimal },
}

// ── Constitution value object ───────────────────────────────────────────────

/// Pure policy content — SHAPE/PARAMETER only, no bookkeeping fields. The
/// monotonic amendment counter and `min_reducer_version` live on the
/// aggregate state introduced in Story 2.3, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constitution {
    pub weight_formula: WeightFormula,
    pub grounding_formula: GroundingFormula,
    pub approval_policy: ApprovalPolicy,
    pub lazy_consensus_policy: LazyConsensusPolicy,
    pub vote_budget_policy: VoteBudgetPolicy,
}

/// Self-contained policy rule bundle pinned into `RoundOpened`.
///
/// The `constitution` field is the only rule source the round math reads.
/// `interpreter_version` pins the evaluator surface into the replay fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicySlice {
    pub constitution: Constitution,
    pub interpreter_version: u32,
}

/// Genesis event for the constitution aggregate stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstitutionGenesis {
    pub constitution_hash: Hash,
    pub public_key: [u8; 32],
    pub signature: [u8; 64],
    pub min_reducer_version: u32,
}

/// Genesis event whose signature was verified by an edge/application verifier.
///
/// `from_verified` must only be called after ed25519 verification has succeeded
/// over the raw canonical bytes that the genesis signature claims to cover.
/// The domain descent walk consumes this explicit newtype so pure domain code
/// never self-authenticates a genesis event from magic constants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedGenesis {
    genesis: ConstitutionGenesis,
}

impl VerifiedGenesis {
    /// Construct a verified genesis witness after prior raw-byte ed25519 verification.
    pub fn from_verified(genesis: ConstitutionGenesis) -> Self {
        Self { genesis }
    }

    pub fn genesis(&self) -> &ConstitutionGenesis {
        &self.genesis
    }
}

/// Inputs that are deliberately outside `ConstitutionAmended` event data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DescentVerificationInput {
    pub reducer_version: u32,
    pub ratifying_round: u64,
    pub amended_round: u64,
}

impl DescentVerificationInput {
    pub const fn new(reducer_version: u32, ratifying_round: u64, amended_round: u64) -> Self {
        Self {
            reducer_version,
            ratifying_round,
            amended_round,
        }
    }
}

/// Amendment event carrying the post-image constitution and lineage link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstitutionAmended {
    pub parent_constitution_hash: Hash,
    pub new_constitution_hash: Hash,
    pub constitution: Constitution,
    pub min_reducer_version: u32,
}

/// Runtime-authoritative legitimacy label for the folded constitution state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstitutionLegitimacy {
    /// FOUNDER-POSITED, UNRATIFIED, blast-radius=total (D33.f, stamped per D8).
    FounderPositedUnratified,
    /// Reserved for a first-ratification meta-convergence event (Epic 7 / v2).
    Ratified,
}

impl core::fmt::Display for ConstitutionLegitimacy {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::FounderPositedUnratified => f.write_str(CONSTITUTION_0_HONEST_LABEL),
            Self::Ratified => f.write_str("RATIFIED"),
        }
    }
}

/// Folded aggregate state for the constitution stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstitutionState {
    pub current_constitution: Constitution,
    pub current_constitution_hash: Hash,
    pub amendment_seq: u64,
    pub min_reducer_version: u32,
    pub legitimacy: ConstitutionLegitimacy,
}

/// Initial folded state before any constitution stream events are applied.
pub fn initial_state() -> ConstitutionState {
    let current_constitution = default_constitution_0();
    let current_constitution_hash = constitution_version(&current_constitution);
    ConstitutionState {
        current_constitution,
        current_constitution_hash,
        amendment_seq: 0,
        min_reducer_version: 0,
        legitimacy: ConstitutionLegitimacy::FounderPositedUnratified,
    }
}

/// Apply one recorded domain event to the constitution aggregate state.
pub fn evolve(state: &mut ConstitutionState, event: &crate::DomainEvent) -> Result<(), BreakKind> {
    match event {
        crate::DomainEvent::ConstitutionGenesis(genesis) => {
            state.current_constitution = default_constitution_0();
            state.current_constitution_hash = genesis.constitution_hash;
            state.amendment_seq = 0;
            state.min_reducer_version = genesis.min_reducer_version;
            state.legitimacy = ConstitutionLegitimacy::FounderPositedUnratified;
            Ok(())
        }
        crate::DomainEvent::ConstitutionAmended(amended) => {
            let Some(next_amendment_seq) = state.amendment_seq.checked_add(1) else {
                return Err(BreakKind::AmendmentSequenceOverflow);
            };
            state.current_constitution = amended.constitution.clone();
            state.current_constitution_hash = amended.new_constitution_hash;
            state.amendment_seq = next_amendment_seq;
            state.min_reducer_version = state.min_reducer_version.max(amended.min_reducer_version);
            Ok(())
        }
        crate::DomainEvent::AiSession(_)
        | crate::DomainEvent::ExpertExchange(_)
        | crate::DomainEvent::Notification(_)
        | crate::DomainEvent::Execution(_)
        | crate::DomainEvent::AlignmentRecorded(_)
        | crate::DomainEvent::StanceRecorded(_)
        | crate::DomainEvent::DecisionProposed(_)
        | crate::DomainEvent::DecisionRevised(_)
        | crate::DomainEvent::DecisionStatementRecorded(_)
        | crate::DomainEvent::DecisionOfficialized(_)
        | crate::DomainEvent::Reconsideration(_)
        | crate::DomainEvent::ScopeObjection(_)
        | crate::DomainEvent::ClientRelay(_)
        | crate::DomainEvent::GeneratedArtifact(_)
        | crate::DomainEvent::Concept(_)
        | crate::DomainEvent::Delivery(_)
        | crate::DomainEvent::ConnectorScope(_)
        | crate::DomainEvent::TopicKeyQuestionPosed(_)
        | crate::DomainEvent::DataProcessingApproved(_)
        | crate::DomainEvent::DataProcessingApprovalSet(_)
        | crate::DomainEvent::DataProcessingApprovalRevoked(_)
        | crate::DomainEvent::AnchorReceiptRecorded(_)
        | crate::DomainEvent::ArtifactImported(_)
        | crate::DomainEvent::ArtifactVersionCreated(_)
        | crate::DomainEvent::ArtifactLinkedToTopic(_)
        | crate::DomainEvent::ArtifactImpactRecorded(_)
        | crate::DomainEvent::CommentAdded(_)
        | crate::DomainEvent::CommentAnchored(_)
        | crate::DomainEvent::RoundOpened(_)
        | crate::DomainEvent::TopicMemberAdmitted(_)
        | crate::DomainEvent::TopicMemberRemoved(_)
        | crate::DomainEvent::TopicMemberRelated(_)
        | crate::DomainEvent::TopicPurposeRevised(_)
        | crate::DomainEvent::TopicProfileRevised(_)
        | crate::DomainEvent::TopicInvariantProposed(_)
        | crate::DomainEvent::TopicInvariantRevised(_)
        | crate::DomainEvent::MaterialRegistered(_)
        | crate::DomainEvent::MaterialRevised(_)
        | crate::DomainEvent::MaterialWithdrawn(_)
        | crate::DomainEvent::MaterialDeletionRequested(_)
        | crate::DomainEvent::MaterialAccessLost(_)
        | crate::DomainEvent::MaterialUpstreamChanged(_)
        | crate::DomainEvent::MaterialAccessRestored(_)
        | crate::DomainEvent::TopicContextAdvanced(_)
        | crate::DomainEvent::AlignmentInvalidated(_)
        | crate::DomainEvent::ClaimRecorded(_)
        | crate::DomainEvent::ClaimReviewed(_)
        | crate::DomainEvent::ClaimRelated(_)
        | crate::DomainEvent::ObjectionRaised(_)
        | crate::DomainEvent::ObjectionPositionMaintained(_)
        | crate::DomainEvent::ObjectionResolved(_)
        | crate::DomainEvent::ItemShared(_)
        | crate::DomainEvent::ShareStopped(_)
        | crate::DomainEvent::SharingAdminDesignated(_)
        | crate::DomainEvent::SharingAdminRevoked(_)
        | crate::DomainEvent::SharingDefaultSet(_)
        | crate::DomainEvent::TopicOpened(_) => {
            // Cross-aggregate event: the constitution stream ignores it.
            Ok(())
        }
    }
}

// ── Canonical encoding (Pattern 1: extern-tagged enums, alphabetical fields) ─
//
// Each SHAPE variant's payload is encoded as a nested map via a private
// borrowed-fields helper type: `enc.field(tag, &Fields { .. })` recurses
// through a fresh sub-encoder (`CanonicalEncoder::field` -> `encode_raw`),
// which is the only way to nest a map as another map's value. The outer
// `BTreeMap`-backed container sorts keys independent of `.field()` call
// order, so the alphabetical ordering below is documentation, not a
// functional requirement (see `kernel::canonical::
// map_key_order_is_independent_of_insertion_order`).

impl CanonicalEncode for WeightFormula {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::LinearV1 {
                w_evidence,
                w_intensity,
                w_relevance,
                w_expertise,
            } => enc.field(
                "LinearV1",
                &LinearV1Fields {
                    w_evidence,
                    w_expertise,
                    w_intensity,
                    w_relevance,
                },
            ),
        }
        enc.finish_map();
    }
}

struct LinearV1Fields<'a> {
    w_evidence: &'a Decimal,
    w_expertise: &'a Decimal,
    w_intensity: &'a Decimal,
    w_relevance: &'a Decimal,
}

impl CanonicalEncode for LinearV1Fields<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("w_evidence", self.w_evidence);
        enc.field("w_expertise", self.w_expertise);
        enc.field("w_intensity", self.w_intensity);
        enc.field("w_relevance", self.w_relevance);
        enc.finish_map();
    }
}

impl CanonicalEncode for GroundingFormula {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::StepV1 { required_strength } => {
                enc.field("StepV1", &StepV1Fields { required_strength });
            }
        }
        enc.finish_map();
    }
}

struct StepV1Fields<'a> {
    required_strength: &'a Decimal,
}

impl CanonicalEncode for StepV1Fields<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("required_strength", self.required_strength);
        enc.finish_map();
    }
}

impl CanonicalEncode for ApprovalPolicy {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::ConsentV1 {
                threshold,
                quorum,
                supermajority_fallback,
            } => enc.field(
                "ConsentV1",
                &ConsentV1Fields {
                    quorum,
                    supermajority_fallback,
                    threshold,
                },
            ),
        }
        enc.finish_map();
    }
}

struct ConsentV1Fields<'a> {
    quorum: &'a Decimal,
    supermajority_fallback: &'a Decimal,
    threshold: &'a Decimal,
}

impl CanonicalEncode for ConsentV1Fields<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("quorum", self.quorum);
        enc.field("supermajority_fallback", self.supermajority_fallback);
        enc.field("threshold", self.threshold);
        enc.finish_map();
    }
}

impl CanonicalEncode for LazyConsensusPolicy {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::OpportunityBasedV1 {
                active_window_ms,
                backstop_window_ms,
            } => enc.field(
                "OpportunityBasedV1",
                &OpportunityBasedV1Fields {
                    active_window_ms,
                    backstop_window_ms,
                },
            ),
        }
        enc.finish_map();
    }
}

struct OpportunityBasedV1Fields<'a> {
    active_window_ms: &'a Decimal,
    backstop_window_ms: &'a Decimal,
}

impl CanonicalEncode for OpportunityBasedV1Fields<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("active_window_ms", self.active_window_ms);
        enc.field("backstop_window_ms", self.backstop_window_ms);
        enc.finish_map();
    }
}

impl CanonicalEncode for VoteBudgetPolicy {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::FixedPerRoundV1 { budget } => {
                enc.field("FixedPerRoundV1", &FixedPerRoundV1Fields { budget });
            }
        }
        enc.finish_map();
    }
}

struct FixedPerRoundV1Fields<'a> {
    budget: &'a Decimal,
}

impl CanonicalEncode for FixedPerRoundV1Fields<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("budget", self.budget);
        enc.finish_map();
    }
}

impl CanonicalEncode for Constitution {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("approval_policy", &self.approval_policy);
        enc.field("grounding_formula", &self.grounding_formula);
        enc.field("lazy_consensus_policy", &self.lazy_consensus_policy);
        enc.field("vote_budget_policy", &self.vote_budget_policy);
        enc.field("weight_formula", &self.weight_formula);
        enc.finish_map();
    }
}

impl CanonicalEncode for PolicySlice {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("constitution", &self.constitution);
        enc.field("interpreter_version", &self.interpreter_version);
        enc.finish_map();
    }
}

impl CanonicalEncode for ConstitutionGenesis {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("constitution_hash", &self.constitution_hash);
        enc.field("min_reducer_version", &self.min_reducer_version);
        enc.field("public_key", &FixedBytes(&self.public_key));
        enc.field("signature", &FixedBytes(&self.signature));
        enc.finish_map();
    }
}

impl CanonicalEncode for ConstitutionAmended {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("constitution", &self.constitution);
        enc.field("min_reducer_version", &self.min_reducer_version);
        enc.field("new_constitution_hash", &self.new_constitution_hash);
        enc.field("parent_constitution_hash", &self.parent_constitution_hash);
        enc.finish_map();
    }
}

struct FixedBytes<'a>(&'a [u8]);

impl CanonicalEncode for FixedBytes<'_> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_array();
        for byte in self.0 {
            enc.element(byte);
        }
        enc.finish_array();
    }
}

// ── Interpreter version pin (D33.b) ────────────────────────────────────────

/// Policy-eval-surface version. Distinct from `schema_version` (payload upcasters
/// on `EventHeader`) and `REDUCER_VERSION` (constitution fold-code version).
/// A change to interpreter rounding, precedence, or semantics bumps THIS version;
/// a SHAPE variant addition bumps `REDUCER_VERSION`, not this.
/// Part of the replay fingerprint: `decision = f(constitution_bytes, interpreter_version, policy_inputs)`.
pub const INTERPRETER_VERSION: u32 = 1;

/// Constitution fold-code version. Monotonic; bumped when the constitution fold
/// or a SHAPE variant changes. Distinct from `INTERPRETER_VERSION` and the
/// payload `schema_version` on `EventHeader`.
pub const REDUCER_VERSION: u32 = 1;

/// Replay subset check: current fold code must satisfy the constitution's
/// declared minimum reducer version. No reducer × constitution × schema matrix.
pub fn reducer_can_replay(min_reducer_version: u32) -> bool {
    REDUCER_VERSION >= min_reducer_version
}

// ── Interpreter inputs & outputs (AC1) ─────────────────────────────────────

/// Already-computed numeric inputs the formulas consume. Later epics
/// (7 consent/weighting, 8 lazy-consensus) source these fields from events via
/// Story 2.4's `PolicySlice`; 2.2 owns the initial shape and later epics extend
/// it additively. All fields are `Decimal`/`u64` — no float, no I/O, no time source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyContext {
    // WeightFormula inputs (per-signal scores, Decimal)
    pub evidence: Decimal,
    pub intensity: Decimal,
    pub relevance: Decimal,
    pub expertise: Decimal,
    // GroundingFormula input
    pub grounding_strength: Decimal,
    // ApprovalPolicy inputs (a consent tally)
    pub approvals: Decimal,
    pub participants: Decimal,
    pub electorate: Decimal,
    // LazyConsensusPolicy input
    pub elapsed_ms: u64,
}

/// Result of evaluating the full constitution against a `PolicyContext`.
/// No `serde`/`sqlx` derives (D30) — `Debug, Clone, PartialEq, Eq` only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyOutcome {
    pub weight: Decimal,
    pub grounding_passes: bool,
    pub approval: ApprovalDecision,
    pub vote_budget: Decimal,
    pub lazy_window: LazyWindowState,
}

/// Consent decision result — closed enum (SHAPE discipline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approved,
    Rejected,
    QuorumUnmet,
}

/// Lazy-consensus window state — closed enum (SHAPE discipline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LazyWindowState {
    Active,
    Backstop,
    Closed,
}

// ── Per-formula evaluators (AC1: exhaustive match, no `_` arm, no evaluator) ─

impl WeightFormula {
    /// Evaluate the weight formula against the policy context.
    /// `LinearV1`: `w_evidence*evidence + w_intensity*intensity + w_relevance*relevance + w_expertise*expertise`.
    /// Pure Decimal arithmetic — total, no float, no panic.
    ///
    /// **Overflow guard (review 2026-07-06):** checked arithmetic maps overflow on
    /// extreme-but-constructible `PolicyContext` values to `Decimal::ZERO` — the
    /// conservative "no weight" total-function outcome.  This is arithmetic-degenerate,
    /// indistinguishable by type from a genuine zero weight (known testability gap;
    /// Murat's caveat).  A new variant was rejected to preserve the 2.4/2.5
    /// additive-boundary promise on `PolicyOutcome`.
    pub fn weight(&self, ctx: &PolicyContext) -> Decimal {
        match self {
            Self::LinearV1 {
                w_evidence,
                w_intensity,
                w_relevance,
                w_expertise,
            } => w_evidence
                .checked_mul(ctx.evidence)
                .and_then(|a| {
                    let b = w_intensity.checked_mul(ctx.intensity)?;
                    a.checked_add(b)
                })
                .and_then(|ab| {
                    let c = w_relevance.checked_mul(ctx.relevance)?;
                    ab.checked_add(c)
                })
                .and_then(|abc| {
                    let d = w_expertise.checked_mul(ctx.expertise)?;
                    abc.checked_add(d)
                })
                .unwrap_or(Decimal::ZERO),
        }
    }
}

impl GroundingFormula {
    /// Evaluate the grounding pass/fail check.
    /// `StepV1`: passes iff `ctx.grounding_strength >= required_strength`.
    /// Pure Decimal comparison — total, exact, no float.
    pub fn passes(&self, ctx: &PolicyContext) -> bool {
        match self {
            Self::StepV1 { required_strength } => ctx.grounding_strength >= *required_strength,
        }
    }
}

impl ApprovalPolicy {
    /// Evaluate the approval decision.
    /// `ConsentV1`: quorum first (`participants/electorate < quorum` ⇒ `QuorumUnmet`),
    /// then consent ratio (`approvals/participants`) vs `threshold`.
    /// Guards divide-by-zero: `electorate == 0` or `participants == 0` ⇒ `QuorumUnmet`.
    /// `supermajority_fallback` is carried but the full fallback rule is Epic 7 (7-3
    /// consent decision-rule) — 2.2 wires the field; Epic 7 completes the fallback branch.
    ///
    /// **Overflow guard (review 2026-07-06):** checked division maps overflow on
    /// extreme-but-constructible `PolicyContext` values to `QuorumUnmet` — the
    /// conservative total-function outcome (same precedent as the `electorate == 0`
    /// guard).  Arithmetic-degenerate, indistinguishable by type from a genuine quorum
    /// miss (known testability gap; Murat's caveat).
    pub fn decide(&self, ctx: &PolicyContext) -> ApprovalDecision {
        match self {
            Self::ConsentV1 {
                threshold,
                quorum,
                supermajority_fallback: _, // wired; full fallback rule is Epic 7 (7-3)
            } => {
                // Guard: zero electorate or participants ⇒ quorum unmet (total, no panic)
                if ctx.electorate == Decimal::ZERO || ctx.participants == Decimal::ZERO {
                    return ApprovalDecision::QuorumUnmet;
                }
                // Checked division: overflow ⇒ QuorumUnmet (arithmetic-degenerate).
                let participation_ratio = match ctx.participants.checked_div(ctx.electorate) {
                    Some(r) => r,
                    None => return ApprovalDecision::QuorumUnmet,
                };
                if participation_ratio < *quorum {
                    return ApprovalDecision::QuorumUnmet;
                }
                let consent_ratio = match ctx.approvals.checked_div(ctx.participants) {
                    Some(r) => r,
                    None => return ApprovalDecision::QuorumUnmet,
                };
                if consent_ratio >= *threshold {
                    ApprovalDecision::Approved
                } else {
                    ApprovalDecision::Rejected
                }
            }
        }
    }
}

impl VoteBudgetPolicy {
    /// Return the per-round vote budget. `FixedPerRoundV1`: returns the configured budget.
    pub fn budget(&self) -> Decimal {
        match self {
            Self::FixedPerRoundV1 { budget } => *budget,
        }
    }
}

impl LazyConsensusPolicy {
    /// Evaluate the lazy-consensus window state.
    /// `OpportunityBasedV1`: compares `elapsed_ms` against `active_window_ms` and
    /// `backstop_window_ms` (which equals `active_window_ms + backstop_duration`).
    /// - `elapsed < active_window` ⇒ `Active`
    /// - `elapsed < backstop_window` ⇒ `Backstop`
    /// - `elapsed >= backstop_window` ⇒ `Closed`
    pub fn window_state(&self, ctx: &PolicyContext) -> LazyWindowState {
        match self {
            Self::OpportunityBasedV1 {
                active_window_ms,
                backstop_window_ms,
            } => {
                let elapsed = Decimal::from(ctx.elapsed_ms);
                if elapsed < *active_window_ms {
                    LazyWindowState::Active
                } else if elapsed < *backstop_window_ms {
                    LazyWindowState::Backstop
                } else {
                    LazyWindowState::Closed
                }
            }
        }
    }
}

// ── Total, deterministic interpreter (AC1, D33.b) ──────────────────────────

/// Pure, total, non-Turing-complete interpreter. Composes the five per-formula
/// evaluators into a single `PolicyOutcome`. No float, no recursion, no loop,
/// no `unwrap`/`panic`, no I/O.
///
/// Signature takes `&Constitution` (the value object from Story 2.1), NOT
/// `PolicySlice` — the `PolicySlice` wrapper is Story 2.4's `RoundOpened` pin.
/// Story 2.4 wraps (additive), does not rewrite this function.
///
/// `INTERPRETER_VERSION` pins the eval surface into the replay fingerprint:
/// `decision = f(constitution_bytes, interpreter_version, policy_inputs)`.
pub fn interpret(constitution: &Constitution, ctx: &PolicyContext) -> PolicyOutcome {
    PolicyOutcome {
        weight: constitution.weight_formula.weight(ctx),
        grounding_passes: constitution.grounding_formula.passes(ctx),
        approval: constitution.approval_policy.decide(ctx),
        vote_budget: constitution.vote_budget_policy.budget(),
        lazy_window: constitution.lazy_consensus_policy.window_state(ctx),
    }
}

impl PolicySlice {
    /// Evaluate this pinned slice. Round math reads this wrapper, not the
    /// provenance hash recorded beside it on `RoundOpened`.
    pub fn interpret(&self, ctx: &PolicyContext) -> PolicyOutcome {
        interpret(&self.constitution, ctx)
    }
}

/// Extract the v1 policy slice from a constitution at round-open.
pub fn extract_policy_slice(constitution: &Constitution) -> PolicySlice {
    PolicySlice {
        constitution: constitution.clone(),
        interpreter_version: INTERPRETER_VERSION,
    }
}

// ── Genesis fold + descent verification (AC1/AC3) ───────────────────────────

/// Descent verification outcome for a constitution lineage chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescentCheck {
    Valid,
    Broken(BreakKind),
}

/// Typed descent-chain break kinds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakKind {
    ParentMismatch,
    GenesisSignatureInvalid,
    ContestedParent,
    SelfRatification,
    StoredHashMismatch,
    ReducerVersionTooNew,
    AmendmentSequenceOverflow,
    InadmissibleAmendment(InadmissibilityReason),
}

/// Fold constitution content from the genesis seed through amendment post-images.
pub fn fold_constitution_from_genesis(amendments: &[ConstitutionAmended]) -> Constitution {
    amendments
        .last()
        .map_or_else(default_constitution_0, |amendment| {
            amendment.constitution.clone()
        })
}

/// Verify verified-genesis descent, parent hash lineage, reducer compatibility,
/// and round temporal firewall for a constitution chain.
pub fn verify_descent(
    genesis: &VerifiedGenesis,
    amendments: &[ConstitutionAmended],
    input: DescentVerificationInput,
) -> DescentCheck {
    let genesis = genesis.genesis();
    // The genesis event carries only a hash today (no constitution body),
    // so we validate the hard-coded seed constant here until a content-bearing
    // genesis event is introduced.
    let genesis_constitution = default_constitution_0();
    let genesis_constitution_hash = constitution_version(&genesis_constitution);
    if genesis.constitution_hash != genesis_constitution_hash {
        return DescentCheck::Broken(BreakKind::StoredHashMismatch);
    }
    if let AdmissibilityVerdict::Inadmissible(reason) =
        validate_admissibility(&genesis_constitution)
    {
        return DescentCheck::Broken(BreakKind::InadmissibleAmendment(reason));
    }

    let mut running_min_reducer_version = genesis.min_reducer_version;
    if !reducer_can_replay_with(input.reducer_version, running_min_reducer_version) {
        return DescentCheck::Broken(BreakKind::ReducerVersionTooNew);
    }

    let mut claimed_parents = Vec::with_capacity(amendments.len());
    let mut prior_hash = genesis_constitution_hash;
    for amendment in amendments {
        running_min_reducer_version =
            running_min_reducer_version.max(amendment.min_reducer_version);
        if !reducer_can_replay_with(input.reducer_version, running_min_reducer_version) {
            return DescentCheck::Broken(BreakKind::ReducerVersionTooNew);
        }

        let computed_new_hash = constitution_version(&amendment.constitution);
        if amendment.new_constitution_hash != computed_new_hash {
            return DescentCheck::Broken(BreakKind::StoredHashMismatch);
        }
        if let AdmissibilityVerdict::Inadmissible(reason) =
            validate_admissibility(&amendment.constitution)
        {
            return DescentCheck::Broken(BreakKind::InadmissibleAmendment(reason));
        }

        if claimed_parents.contains(&amendment.parent_constitution_hash) {
            return DescentCheck::Broken(BreakKind::ContestedParent);
        }
        claimed_parents.push(amendment.parent_constitution_hash);

        if amendment.parent_constitution_hash != prior_hash {
            return DescentCheck::Broken(BreakKind::ParentMismatch);
        }
        if amendment.parent_constitution_hash == amendment.new_constitution_hash {
            return DescentCheck::Broken(BreakKind::SelfRatification);
        }
        prior_hash = amendment.new_constitution_hash;
    }

    if !temporal_firewall_allows(input.ratifying_round, input.amended_round) {
        return DescentCheck::Broken(BreakKind::SelfRatification);
    }

    let folded = fold_constitution_from_genesis(amendments);
    match constitution_self_check(&folded, prior_hash) {
        SelfCheck::Match => DescentCheck::Valid,
        SelfCheck::Poison { .. } => DescentCheck::Broken(BreakKind::StoredHashMismatch),
    }
}

/// F4 temporal firewall: a round may ratify a future round, never itself/past.
pub fn temporal_firewall_allows(ratifying_round: u64, amended_round: u64) -> bool {
    amended_round > ratifying_round
}

fn reducer_can_replay_with(reducer_version: u32, min_reducer_version: u32) -> bool {
    reducer_version >= min_reducer_version
}

// ── Self-check: folded_hash == pinned_hash (AC2, D33.b) ────────────────────

/// Result of the keystone self-check (D33.b). The caller (Story 2.4's
/// `RoundOpened` path) halts the round on `Poison`; this function is pure and
/// returns the enum — it does NOT panic. (Panicking is AC3's CAS-miss
/// discipline, a distinct mechanism.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfCheck {
    Match,
    Poison { folded: Hash, pinned: Hash },
}

/// Keystone self-check: compare the content-hash of a folded constitution
/// against a pinned hash. Returns `Match` iff they are equal, else `Poison`.
/// Pure — returns the enum, does not panic (halting is the caller's job, so
/// that Story 2.4 can decide the halt policy).
pub fn constitution_self_check(folded: &Constitution, pinned: Hash) -> SelfCheck {
    let folded_hash = constitution_version(folded);
    if folded_hash == pinned {
        SelfCheck::Match
    } else {
        SelfCheck::Poison {
            folded: folded_hash,
            pinned,
        }
    }
}

// ── CAS-miss-panics fail-closed lookup (AC3, D33.b) ────────────────────────

/// Fail-closed constitution resolver. A referenced constitution hash that is
/// absent from the store **panics** — it never falls back to "current" (D33.b).
/// The panic IS the contract: silent drift is structurally prevented.
///
/// Only point lookups (`HashMap::get`) — no iteration, so map-order never
/// feeds a hash. Story 2.3 introduces the real `ConstitutionStorePort` + Pg
/// adapter around this same panic-on-miss contract.
///
/// # Panics
///
/// Panics if `hash` is not present in `store`.
#[allow(clippy::panic)]
pub fn resolve_constitution(
    store: &std::collections::HashMap<Hash, Constitution>,
    hash: Hash,
) -> &Constitution {
    store.get(&hash).unwrap_or_else(|| {
        panic!("constitution CAS miss for {hash}: never fall back to current (D33.b)")
    })
}

// ── Content address + bootstrap seed ────────────────────────────────────────

/// Content-address of a constitution's policy content: `sha256(canonicalize(c))`.
/// Two constitutions with identical parameters hash identically, independent
/// of amendment history — this is a content-hash, not a version counter.
pub fn constitution_version(constitution: &Constitution) -> Hash {
    sha256(&crate::canonicalize(constitution))
}

/// The `FOUNDER-POSITED, UNRATIFIED` seed constitution (D33.f). Consumed by
/// Story 2.5's bootstrap; mirrored non-authoritatively in
/// `resources/constitution/constitution-0.toml` for human reference (this
/// function is the test oracle — the two must agree).
pub fn default_constitution_0() -> Constitution {
    Constitution {
        weight_formula: WeightFormula::LinearV1 {
            w_evidence: Decimal::new(25, 2),
            w_intensity: Decimal::new(25, 2),
            w_relevance: Decimal::new(25, 2),
            w_expertise: Decimal::new(25, 2),
        },
        grounding_formula: GroundingFormula::StepV1 {
            required_strength: Decimal::new(5, 1),
        },
        approval_policy: ApprovalPolicy::ConsentV1 {
            threshold: Decimal::new(75, 2),
            quorum: Decimal::new(5, 1),
            supermajority_fallback: Decimal::new(667, 3),
        },
        lazy_consensus_policy: LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms: Decimal::new(86_400_000, 0),
            backstop_window_ms: Decimal::new(172_800_000, 0),
        },
        vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
            budget: Decimal::new(100, 0),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Constitution {
        default_constitution_0()
    }

    #[test]
    fn constitution_constructs_with_valid_decimal_parameters() {
        let c = sample();
        assert_eq!(
            c.weight_formula.coefficient_sum(),
            Some(Decimal::new(100, 2))
        );
        assert_eq!(
            c.vote_budget_policy,
            VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(100, 0)
            }
        );
    }

    #[test]
    fn constitution_version_is_deterministic() {
        let c = sample();
        let first = constitution_version(&c);
        for _ in 0..10 {
            assert_eq!(constitution_version(&c), first);
        }
    }

    #[test]
    fn constitution_version_changes_with_weight_formula_perturbation() {
        let base = sample();
        let mut mutated = base.clone();
        mutated.weight_formula = WeightFormula::LinearV1 {
            w_evidence: Decimal::new(26, 2),
            w_intensity: Decimal::new(25, 2),
            w_relevance: Decimal::new(25, 2),
            w_expertise: Decimal::new(25, 2),
        };
        assert_ne!(constitution_version(&base), constitution_version(&mutated));
    }

    #[test]
    fn constitution_version_changes_with_grounding_formula_perturbation() {
        let base = sample();
        let mut mutated = base.clone();
        mutated.grounding_formula = GroundingFormula::StepV1 {
            required_strength: Decimal::new(6, 1),
        };
        assert_ne!(constitution_version(&base), constitution_version(&mutated));
    }

    #[test]
    fn constitution_version_changes_with_approval_policy_perturbation() {
        let base = sample();
        let mut mutated = base.clone();
        mutated.approval_policy = ApprovalPolicy::ConsentV1 {
            threshold: Decimal::new(80, 2),
            quorum: Decimal::new(5, 1),
            supermajority_fallback: Decimal::new(667, 3),
        };
        assert_ne!(constitution_version(&base), constitution_version(&mutated));
    }

    #[test]
    fn constitution_version_changes_with_lazy_consensus_policy_perturbation() {
        let base = sample();
        let mut mutated = base.clone();
        mutated.lazy_consensus_policy = LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms: Decimal::new(90_000_000, 0),
            backstop_window_ms: Decimal::new(172_800_000, 0),
        };
        assert_ne!(constitution_version(&base), constitution_version(&mutated));
    }

    #[test]
    fn constitution_version_changes_with_vote_budget_policy_perturbation() {
        let base = sample();
        let mut mutated = base.clone();
        mutated.vote_budget_policy = VoteBudgetPolicy::FixedPerRoundV1 {
            budget: Decimal::new(50, 0),
        };
        assert_ne!(constitution_version(&base), constitution_version(&mutated));
    }

    #[test]
    fn canonical_encode_field_order_is_independent_of_call_order() {
        let c = sample();
        let mut in_source_order = CanonicalEncoder::new();
        c.encode(&mut in_source_order);
        let source_order_bytes = in_source_order.finish();

        // Same fields, deliberately inserted in reverse-alphabetical call
        // order — the codec's BTreeMap-backed map sorts keys regardless of
        // insertion order, so this must be byte-identical to `encode()`'s
        // own (alphabetical, per Pattern 1) call order above.
        let mut reverse_order = CanonicalEncoder::new();
        reverse_order.begin_map();
        reverse_order.field("weight_formula", &c.weight_formula);
        reverse_order.field("vote_budget_policy", &c.vote_budget_policy);
        reverse_order.field("lazy_consensus_policy", &c.lazy_consensus_policy);
        reverse_order.field("grounding_formula", &c.grounding_formula);
        reverse_order.field("approval_policy", &c.approval_policy);
        reverse_order.finish_map();
        let reverse_order_bytes = reverse_order.finish();

        assert_eq!(source_order_bytes, reverse_order_bytes);
    }

    #[test]
    fn decimal_fields_normalize_across_equivalent_scales_in_canonical_bytes() {
        let with_trailing_zero = Constitution {
            vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(1500, 3),
            },
            ..sample()
        };
        let normalized = Constitution {
            vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(15, 1),
            },
            ..sample()
        };
        assert_eq!(
            crate::canonicalize(&with_trailing_zero),
            crate::canonicalize(&normalized)
        );
    }

    #[test]
    fn default_constitution_0_matches_pinned_seed_values() {
        let c = default_constitution_0();
        assert_eq!(
            c.weight_formula,
            WeightFormula::LinearV1 {
                w_evidence: Decimal::new(25, 2),
                w_intensity: Decimal::new(25, 2),
                w_relevance: Decimal::new(25, 2),
                w_expertise: Decimal::new(25, 2),
            }
        );
        assert_eq!(
            c.grounding_formula,
            GroundingFormula::StepV1 {
                required_strength: Decimal::new(5, 1)
            }
        );
        assert_eq!(
            c.approval_policy,
            ApprovalPolicy::ConsentV1 {
                threshold: Decimal::new(75, 2),
                quorum: Decimal::new(5, 1),
                supermajority_fallback: Decimal::new(667, 3),
            }
        );
        assert_eq!(
            c.lazy_consensus_policy,
            LazyConsensusPolicy::OpportunityBasedV1 {
                active_window_ms: Decimal::new(86_400_000, 0),
                backstop_window_ms: Decimal::new(172_800_000, 0),
            }
        );
        assert_eq!(
            c.vote_budget_policy,
            VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(100, 0)
            }
        );
    }

    #[test]
    fn weight_formula_linear_v1_coefficients_sum_to_one() {
        let c = default_constitution_0();
        assert_eq!(
            c.weight_formula.coefficient_sum(),
            Some(Decimal::new(100, 2))
        );
    }

    // ── AC3: no-DSL structural discipline ───────────────────────────────────
    //
    // There is no `eval`, `Expr`, `Ast`, or interpreter type anywhere in this
    // module (grep-verifiable absence). The exhaustive `match` below is the
    // compile-time closure proof required by AC3: every SHAPE enum has one
    // arm per variant with NO wildcard (`_`) fallback, so adding a variant
    // without adding a match arm here is a compile error — a new formula
    // shape is a code change (PR + reducer_version bump), never data.
    // `CanonicalEncode` round-trips without any expression/AST/eval
    // infrastructure (proved independently by the golden vector test).
    #[test]
    fn shape_enums_are_closed_and_matched_exhaustively() {
        let c = default_constitution_0();
        match &c.weight_formula {
            WeightFormula::LinearV1 { .. } => (),
        }
        match &c.grounding_formula {
            GroundingFormula::StepV1 { .. } => (),
        }
        match &c.approval_policy {
            ApprovalPolicy::ConsentV1 { .. } => (),
        }
        match &c.lazy_consensus_policy {
            LazyConsensusPolicy::OpportunityBasedV1 { .. } => (),
        }
        match &c.vote_budget_policy {
            VoteBudgetPolicy::FixedPerRoundV1 { .. } => (),
        }
    }

    // ── Story 2.2: Interpreter tests (AC1) ─────────────────────────────────

    fn reference_ctx() -> PolicyContext {
        PolicyContext {
            evidence: Decimal::new(8, 1),           // 0.8
            intensity: Decimal::new(6, 1),          // 0.6
            relevance: Decimal::new(7, 1),          // 0.7
            expertise: Decimal::new(9, 1),          // 0.9
            grounding_strength: Decimal::new(7, 1), // 0.7
            approvals: Decimal::new(8, 0),          // 8
            participants: Decimal::new(10, 0),      // 10
            electorate: Decimal::new(15, 0),        // 15
            elapsed_ms: 50_000_000,                 // 50_000 seconds
        }
    }

    #[test]
    fn interpreter_version_is_set() {
        // INTERPRETER_VERSION must be referenced (not dead code) and equal to 1.
        assert_eq!(INTERPRETER_VERSION, 1);
    }

    /// Version-drift positive control (review 2026-07-06): pins both
    /// `INTERPRETER_VERSION` and a golden `PolicyOutcome` so that a semantic
    /// change (rounding, precedence) without a version bump, or a version bump
    /// without updating this test, is caught.
    #[test]
    fn interpreter_version_and_semantics_golden_pin() {
        assert_eq!(
            INTERPRETER_VERSION, 1_u32,
            "INTERPRETER_VERSION changed; update golden pin"
        );
        let seed = default_constitution_0();
        let ctx = reference_ctx();
        let outcome = interpret(&seed, &ctx);
        // Golden weight: 0.25*(0.8 + 0.6 + 0.7 + 0.9) = 0.25*3.0 = 0.75
        assert_eq!(outcome.weight, Decimal::new(75, 2), "weight semantic drift");
        assert!(outcome.grounding_passes, "grounding semantic drift");
        assert_eq!(
            outcome.approval,
            ApprovalDecision::Approved,
            "approval semantic drift"
        );
        assert_eq!(
            outcome.vote_budget,
            Decimal::new(100, 0),
            "vote_budget semantic drift"
        );
        assert_eq!(
            outcome.lazy_window,
            LazyWindowState::Active,
            "lazy_window semantic drift"
        );
    }

    #[test]
    fn interpret_is_deterministic() {
        let seed = default_constitution_0();
        let ctx = reference_ctx();
        let first = interpret(&seed, &ctx);
        for _ in 0..10 {
            assert_eq!(interpret(&seed, &ctx), first);
        }
    }

    #[test]
    fn weight_formula_linear_v1_evaluates_correctly() {
        let seed = default_constitution_0();
        let ctx = reference_ctx();
        // w_evidence=0.25, w_intensity=0.25, w_relevance=0.25, w_expertise=0.25
        // 0.25*0.8 + 0.25*0.6 + 0.25*0.7 + 0.25*0.9 = 0.20+0.15+0.175+0.225 = 0.75
        let expected = Decimal::new(75, 2);
        assert_eq!(seed.weight_formula.weight(&ctx), expected);
    }

    #[test]
    fn grounding_formula_step_v1_passes_at_threshold() {
        let seed = default_constitution_0();
        // required_strength = 0.5, grounding_strength = 0.5 => passes (>=)
        let ctx = PolicyContext {
            grounding_strength: Decimal::new(5, 1),
            ..reference_ctx()
        };
        assert!(seed.grounding_formula.passes(&ctx));
    }

    #[test]
    fn grounding_formula_step_v1_fails_below_threshold() {
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            grounding_strength: Decimal::new(49, 2), // 0.49
            ..reference_ctx()
        };
        assert!(!seed.grounding_formula.passes(&ctx));
    }

    #[test]
    fn approval_decides_approved_when_quorum_met_and_threshold_met() {
        let seed = default_constitution_0();
        // participants/electorate = 10/15 ≈ 0.667 >= quorum 0.5 ✓
        // approvals/participants = 8/10 = 0.8 >= threshold 0.75 ✓
        let ctx = reference_ctx();
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::Approved
        );
    }

    #[test]
    fn approval_decides_rejected_when_consent_below_threshold() {
        let seed = default_constitution_0();
        // participants/electorate = 10/15 ≈ 0.667 >= quorum 0.5 ✓
        // approvals/participants = 7/10 = 0.7 < threshold 0.75 ✗
        let ctx = PolicyContext {
            approvals: Decimal::new(7, 0),
            ..reference_ctx()
        };
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::Rejected
        );
    }

    #[test]
    fn approval_decides_quorum_unmet_when_participation_low() {
        let seed = default_constitution_0();
        // participants/electorate = 5/15 ≈ 0.333 < quorum 0.5 ✗
        let ctx = PolicyContext {
            participants: Decimal::new(5, 0),
            ..reference_ctx()
        };
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::QuorumUnmet
        );
    }

    #[test]
    fn approval_decides_quorum_unmet_on_zero_electorate() {
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            electorate: Decimal::ZERO,
            ..reference_ctx()
        };
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::QuorumUnmet
        );
    }

    #[test]
    fn approval_decides_quorum_unmet_on_zero_participants() {
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            participants: Decimal::ZERO,
            ..reference_ctx()
        };
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::QuorumUnmet
        );
    }

    #[test]
    fn approval_decides_approved_when_consent_exactly_at_threshold() {
        let seed = default_constitution_0();
        // consent_ratio = approvals/participants = 3/4 = 0.75 == threshold 0.75
        // participation_ratio = participants/electorate = 4/8 = 0.5 >= quorum 0.5 ✓
        let ctx = PolicyContext {
            approvals: Decimal::new(3, 0),
            participants: Decimal::new(4, 0),
            electorate: Decimal::new(8, 0),
            ..reference_ctx()
        };
        assert_eq!(
            seed.approval_policy.decide(&ctx),
            ApprovalDecision::Approved,
            "consent_ratio == threshold must be Approved (>= comparison)"
        );
    }

    #[test]
    fn vote_budget_returns_configured_budget() {
        let seed = default_constitution_0();
        assert_eq!(seed.vote_budget_policy.budget(), Decimal::new(100, 0));
    }

    #[test]
    fn lazy_window_active_before_active_window() {
        let seed = default_constitution_0();
        // active_window_ms = 86_400_000, elapsed_ms < that
        let ctx = PolicyContext {
            elapsed_ms: 50_000_000, // 50M ms < 86.4M ms
            ..reference_ctx()
        };
        assert_eq!(
            seed.lazy_consensus_policy.window_state(&ctx),
            LazyWindowState::Active
        );
    }

    #[test]
    fn lazy_window_backstop_at_active_boundary() {
        let seed = default_constitution_0();
        // elapsed_ms == active_window_ms exactly ⇒ Backstop (not Active)
        let ctx = PolicyContext {
            elapsed_ms: 86_400_000,
            ..reference_ctx()
        };
        assert_eq!(
            seed.lazy_consensus_policy.window_state(&ctx),
            LazyWindowState::Backstop
        );
    }

    #[test]
    fn lazy_window_backstop_between_windows() {
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            elapsed_ms: 100_000_000, // between 86.4M and 172.8M
            ..reference_ctx()
        };
        assert_eq!(
            seed.lazy_consensus_policy.window_state(&ctx),
            LazyWindowState::Backstop
        );
    }

    #[test]
    fn lazy_window_closed_at_backstop_boundary() {
        let seed = default_constitution_0();
        // elapsed_ms == backstop_window_ms exactly ⇒ Closed
        let ctx = PolicyContext {
            elapsed_ms: 172_800_000,
            ..reference_ctx()
        };
        assert_eq!(
            seed.lazy_consensus_policy.window_state(&ctx),
            LazyWindowState::Closed
        );
    }

    #[test]
    fn lazy_window_closed_after_backstop() {
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            elapsed_ms: 200_000_000,
            ..reference_ctx()
        };
        assert_eq!(
            seed.lazy_consensus_policy.window_state(&ctx),
            LazyWindowState::Closed
        );
    }

    #[test]
    fn interpret_composes_all_evaluators() {
        let seed = default_constitution_0();
        let ctx = reference_ctx();
        let outcome = interpret(&seed, &ctx);
        assert_eq!(outcome.weight, Decimal::new(75, 2)); // 0.75
        assert!(outcome.grounding_passes); // 0.7 >= 0.5
        assert_eq!(outcome.approval, ApprovalDecision::Approved); // 8/10 >= 0.75
        assert_eq!(outcome.vote_budget, Decimal::new(100, 0));
        assert_eq!(outcome.lazy_window, LazyWindowState::Active); // 50M < 86.4M
    }

    #[test]
    fn interpret_no_float_no_locale_exact_decimal() {
        // Construct from explicit Decimal::new literals, assert exact expected values
        let seed = default_constitution_0();
        let ctx = PolicyContext {
            evidence: Decimal::new(1, 0),  // 1
            intensity: Decimal::new(1, 0), // 1
            relevance: Decimal::new(1, 0), // 1
            expertise: Decimal::new(1, 0), // 1
            grounding_strength: Decimal::new(1, 0),
            approvals: Decimal::new(1, 0),
            participants: Decimal::new(1, 0),
            electorate: Decimal::new(1, 0),
            elapsed_ms: 0,
        };
        let outcome = interpret(&seed, &ctx);
        // 0.25*1 + 0.25*1 + 0.25*1 + 0.25*1 = 1.00
        assert_eq!(outcome.weight, Decimal::new(100, 2));
        assert!(outcome.grounding_passes);
        // approvals/participants = 1/1 = 1.0 >= 0.75 threshold ✓
        // participants/electorate = 1/1 = 1.0 >= 0.5 quorum ✓
        assert_eq!(outcome.approval, ApprovalDecision::Approved);
        assert_eq!(outcome.vote_budget, Decimal::new(100, 0));
        assert_eq!(outcome.lazy_window, LazyWindowState::Active);
    }

    // ── Story 2.2: Self-check tests (AC2) ──────────────────────────────────

    #[test]
    fn self_check_matches_when_folded_equals_pinned() {
        // Uses the real seed (Murat's condition), not a toy.
        let folded = fold_constitution_from_genesis(&[]);
        let pinned = constitution_version(&default_constitution_0());
        assert_eq!(constitution_self_check(&folded, pinned), SelfCheck::Match);
    }

    #[test]
    fn self_check_poisons_on_one_parameter_perturbation() {
        let real_pinned = constitution_version(&default_constitution_0());
        // Perturb one Decimal parameter (w_evidence 0.25 → 0.26)
        let mut mutant = default_constitution_0();
        mutant.weight_formula = WeightFormula::LinearV1 {
            w_evidence: Decimal::new(26, 2),
            w_intensity: Decimal::new(25, 2),
            w_relevance: Decimal::new(25, 2),
            w_expertise: Decimal::new(25, 2),
        };
        let result = constitution_self_check(&mutant, real_pinned);
        assert!(
            matches!(&result, SelfCheck::Poison { .. }),
            "perturbation must produce Poison, got {result:?}"
        );
        if let SelfCheck::Poison { folded, pinned } = &result {
            assert_ne!(folded, pinned);
            assert_eq!(*pinned, real_pinned);
        }
    }

    #[test]
    fn fold_constitution_from_genesis_returns_default_seed() {
        assert_eq!(
            fold_constitution_from_genesis(&[]),
            default_constitution_0()
        );
    }

    #[test]
    fn atdd_ac2_bootstrap_label_is_honest_and_existing_events_do_not_ratify() {
        let mut state = initial_state();
        assert_eq!(
            CONSTITUTION_0_HONEST_LABEL,
            "FOUNDER-POSITED, UNRATIFIED, blast-radius=total"
        );
        assert_eq!(
            state.legitimacy,
            ConstitutionLegitimacy::FounderPositedUnratified
        );

        let seed = default_constitution_0();
        let seed_hash = constitution_version(&seed);
        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionGenesis(ConstitutionGenesis {
                    constitution_hash: seed_hash,
                    public_key: [0x37; 32],
                    signature: [0x53; 64],
                    min_reducer_version: REDUCER_VERSION,
                }),
            ),
            Ok(())
        );
        let amended = Constitution {
            vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(125, 0),
            },
            ..seed
        };
        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionAmended(ConstitutionAmended {
                    parent_constitution_hash: seed_hash,
                    new_constitution_hash: constitution_version(&amended),
                    constitution: amended,
                    min_reducer_version: REDUCER_VERSION,
                }),
            ),
            Ok(())
        );
        assert_eq!(
            state.legitimacy,
            ConstitutionLegitimacy::FounderPositedUnratified
        );
    }

    // ── Story 2.3 Task 2: aggregate state reducer red tests ────────────────

    #[test]
    fn story_2_3_task_2_reducer_version_accepts_current_and_legacy_but_rejects_future() {
        assert_eq!(REDUCER_VERSION, 1);
        assert!(reducer_can_replay(REDUCER_VERSION));
        assert!(reducer_can_replay(0));
        assert!(!reducer_can_replay(REDUCER_VERSION + 1));
    }

    #[test]
    fn story_2_3_task_2_initial_state_starts_at_seed_without_amendments() {
        let state: ConstitutionState = initial_state();
        let seed = default_constitution_0();

        assert_eq!(state.current_constitution, seed);
        assert_eq!(state.current_constitution_hash, constitution_version(&seed));
        assert_eq!(state.amendment_seq, 0);
        assert_eq!(state.min_reducer_version, 0);
    }

    #[test]
    fn story_2_3_task_2_genesis_seeds_hash_and_min_reducer_version_without_amendment() {
        let mut state = initial_state();
        let seed = default_constitution_0();
        let seed_hash = constitution_version(&seed);
        let genesis = ConstitutionGenesis {
            constitution_hash: seed_hash,
            public_key: [7; 32],
            signature: [11; 64],
            min_reducer_version: REDUCER_VERSION,
        };

        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionGenesis(genesis),
            ),
            Ok(())
        );

        assert_eq!(state.current_constitution, seed);
        assert_eq!(state.current_constitution_hash, seed_hash);
        assert_eq!(state.amendment_seq, 0);
        assert_eq!(state.min_reducer_version, REDUCER_VERSION);
    }

    #[test]
    fn story_2_3_task_2_amended_advances_sequence_and_swaps_materialized_constitution() {
        let mut state = initial_state();
        let seed = default_constitution_0();
        let seed_hash = constitution_version(&seed);
        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionGenesis(ConstitutionGenesis {
                    constitution_hash: seed_hash,
                    public_key: [7; 32],
                    signature: [11; 64],
                    min_reducer_version: 0,
                }),
            ),
            Ok(())
        );
        let amended = amended_real_seed_constitution();
        let amended_hash = constitution_version(&amended);

        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionAmended(ConstitutionAmended {
                    parent_constitution_hash: seed_hash,
                    new_constitution_hash: amended_hash,
                    constitution: amended.clone(),
                    min_reducer_version: REDUCER_VERSION,
                }),
            ),
            Ok(())
        );

        assert_eq!(state.current_constitution, amended);
        assert_eq!(state.current_constitution_hash, amended_hash);
        assert_eq!(state.amendment_seq, 1);
        assert_eq!(state.min_reducer_version, REDUCER_VERSION);
    }

    #[test]
    fn story_2_3_task_2_amended_sequence_overflow_fails_closed() {
        let mut state = initial_state();
        state.amendment_seq = u64::MAX;
        let original_hash = state.current_constitution_hash;
        let amended = amended_real_seed_constitution();
        let amended_hash = constitution_version(&amended);

        assert_eq!(
            evolve(
                &mut state,
                &crate::DomainEvent::ConstitutionAmended(ConstitutionAmended {
                    parent_constitution_hash: original_hash,
                    new_constitution_hash: amended_hash,
                    constitution: amended,
                    min_reducer_version: REDUCER_VERSION,
                }),
            ),
            Err(BreakKind::AmendmentSequenceOverflow)
        );
        assert_eq!(state.amendment_seq, u64::MAX);
        assert_eq!(state.current_constitution_hash, original_hash);
    }

    #[test]
    fn story_2_3_task_2_cross_aggregate_domain_event_is_ignored() {
        let mut state = initial_state();
        let original_constitution = state.current_constitution.clone();
        let original_hash = state.current_constitution_hash;
        let original_amendment_seq = state.amendment_seq;
        let original_min_reducer_version = state.min_reducer_version;

        assert_eq!(
            evolve(&mut state, &crate::reference_comment_added_payload()),
            Ok(())
        );

        assert_eq!(state.current_constitution, original_constitution);
        assert_eq!(state.current_constitution_hash, original_hash);
        assert_eq!(state.amendment_seq, original_amendment_seq);
        assert_eq!(state.min_reducer_version, original_min_reducer_version);
    }

    fn amended_real_seed_constitution() -> Constitution {
        Constitution {
            vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 {
                budget: Decimal::new(125, 0),
            },
            ..default_constitution_0()
        }
    }

    // ── Story 2.2: CAS-miss resolver tests (AC3) ──────────────────────────

    #[test]
    fn resolve_constitution_returns_present() {
        let seed = default_constitution_0();
        let hash = constitution_version(&seed);
        let mut store = std::collections::HashMap::new();
        store.insert(hash, seed.clone());
        assert_eq!(resolve_constitution(&store, hash), &seed);
    }

    #[test]
    #[should_panic(expected = "CAS miss")]
    fn resolve_constitution_panics_on_miss() {
        let store = std::collections::HashMap::<Hash, Constitution>::new();
        let absent_hash = constitution_version(&default_constitution_0());
        let _ = resolve_constitution(&store, absent_hash);
    }
}
