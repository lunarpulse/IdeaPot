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
}
