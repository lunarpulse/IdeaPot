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
    pub fn coefficient_sum(&self) -> Decimal {
        match self {
            Self::LinearV1 {
                w_evidence,
                w_intensity,
                w_relevance,
                w_expertise,
            } => *w_evidence + *w_intensity + *w_relevance + *w_expertise,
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

// ── Interpreter version pin (D33.b) ────────────────────────────────────────

/// Policy-eval-surface version. Distinct from `schema_version` (payload upcasters
/// on `EventHeader`) and the future `reducer_version` (fold version, Story 2.3).
/// A change to interpreter rounding, precedence, or semantics bumps THIS version;
/// a SHAPE variant addition bumps `reducer_version` (Story 2.3), not this.
/// Part of the replay fingerprint: `decision = f(constitution_bytes, interpreter_version, policy_inputs)`.
pub const INTERPRETER_VERSION: u32 = 1;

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
            } => {
                w_evidence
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
                    .unwrap_or(Decimal::ZERO)
            }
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

// ── Genesis fold (AC2, identity fold for Story 2.2) ─────────────────────────

/// Fold the constitution from genesis.
///
/// In Story 2.2 there are no `ConstitutionAmended` events yet (Story 2.3), so
/// this is the identity fold: returns `default_constitution_0()`.
///
/// Story 2.3 changes this signature to
/// `fold_constitution_from_genesis(amendments: &[ConstitutionAmended]) -> Constitution`
/// and implements the real fold over amendment deltas. The zero-arg form here
/// avoids inventing a placeholder delta type that would collide with 2.3's real
/// event type.
pub fn fold_constitution_from_genesis() -> Constitution {
    default_constitution_0()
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
        assert_eq!(c.weight_formula.coefficient_sum(), Decimal::new(100, 2));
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
        assert_eq!(c.weight_formula.coefficient_sum(), Decimal::new(100, 2));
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
        assert_eq!(INTERPRETER_VERSION, 1_u32, "INTERPRETER_VERSION changed; update golden pin");
        let seed = default_constitution_0();
        let ctx = reference_ctx();
        let outcome = interpret(&seed, &ctx);
        // Golden weight: 0.25*(0.8 + 0.6 + 0.7 + 0.9) = 0.25*3.0 = 0.75
        assert_eq!(outcome.weight, Decimal::new(75, 2), "weight semantic drift");
        assert!(outcome.grounding_passes, "grounding semantic drift");
        assert_eq!(outcome.approval, ApprovalDecision::Approved, "approval semantic drift");
        assert_eq!(outcome.vote_budget, Decimal::new(100, 0), "vote_budget semantic drift");
        assert_eq!(outcome.lazy_window, LazyWindowState::Active, "lazy_window semantic drift");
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
        let folded = fold_constitution_from_genesis();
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
        assert_eq!(fold_constitution_from_genesis(), default_constitution_0());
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
