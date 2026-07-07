// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation tests — gate evidence for `ConstitutionFoldedHashPinned`
//! and `ConstitutionInterpreterDeterminism` (Story 2.2).
//!
//! Default-on: no `#[cfg(...)]` gate, no `#[ignore]`. Discoverable by the
//! `TWO_POLE_TEST_SEARCH_PATHS` scanner in `xtask/src/gates/mod.rs`.
//!
//! ## Test names (must match `MutationEvidence::two_pole_test` strings in REGISTRY)
//!
//! - `constitution_folded_pinned_two_pole_rejects_mutant` — `ConstitutionFoldedHashPinned` gate
//! - `constitution_interpreter_two_pole_rejects_mutant` — `ConstitutionInterpreterDeterminism` gate

use ideapot_domain::{
    constitution_self_check, default_constitution_0, fold_constitution_from_genesis, interpret,
    PolicyContext, SelfCheck, WeightFormula,
};
use ideapot_kernel::Decimal;

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

fn reference_ctx() -> PolicyContext {
    PolicyContext {
        evidence: Decimal::new(8, 1),
        intensity: Decimal::new(6, 1),
        relevance: Decimal::new(7, 1),
        expertise: Decimal::new(9, 1),
        grounding_strength: Decimal::new(7, 1),
        approvals: Decimal::new(8, 0),
        participants: Decimal::new(10, 0),
        electorate: Decimal::new(15, 0),
        elapsed_ms: 50_000_000,
    }
}

/// Reference constitution used by the golden vector suite (Story 2.1).
fn reference_constitution_sha256() -> ideapot_kernel::canonical::Hash {
    ideapot_domain::reference_constitution_sha256()
}

// ─────────────────────────────────────────────────────────────────────────────
// Gate: ConstitutionFoldedHashPinned
// ─────────────────────────────────────────────────────────────────────────────

/// Two-pole test for the `ConstitutionFoldedHashPinned` gate.
///
/// **GREEN pole:** `constitution_self_check(&fold_constitution_from_genesis(),
/// reference_constitution_sha256())` is `Match` — the real genesis fold
/// matches the real pinned hash.
///
/// **RED pole:** a one-parameter mutant constitution self-checked against the
/// real pinned hash returns `Poison` — proving the check discriminates real
/// from mutant constitutions (not vacuously passing everything).
#[test]
fn constitution_folded_pinned_two_pole_rejects_mutant() {
    // GREEN: real fold matches real pinned hash.
    let folded = fold_constitution_from_genesis(&[]);
    let pinned = reference_constitution_sha256();
    assert_eq!(
        constitution_self_check(&folded, pinned),
        SelfCheck::Match,
        "GREEN pole: real genesis fold must match pinned hash"
    );

    // RED: mutant constitution ≠ real pinned hash.
    let mut mutant = default_constitution_0();
    mutant.weight_formula = WeightFormula::LinearV1 {
        w_evidence: Decimal::new(26, 2), // 0.25 → 0.26 (one-parameter perturbation)
        w_intensity: Decimal::new(25, 2),
        w_relevance: Decimal::new(25, 2),
        w_expertise: Decimal::new(25, 2),
    };
    match constitution_self_check(&mutant, pinned) {
        SelfCheck::Poison { .. } => (), // expected: mutant is rejected
        SelfCheck::Match => panic!("RED pole: mutant must NOT match real pinned hash"),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Gate: ConstitutionInterpreterDeterminism
// ─────────────────────────────────────────────────────────────────────────────

/// Two-pole test for the `ConstitutionInterpreterDeterminism` gate.
///
/// **GREEN pole:** `interpret(&seed, &ctx)` called twice yields byte-identical
/// `PolicyOutcome` — determinism.
///
/// **RED pole:** a locally-defined mutant constitution with reweighted
/// evidence/expertise coefficients (0.40/0.10 instead of equal 0.25) produces
/// a **different** outcome than the real `interpret`, proving the determinism
/// assertion is not vacuous.
#[test]
fn constitution_interpreter_two_pole_rejects_mutant() {
    let seed = default_constitution_0();
    let ctx = reference_ctx();

    // GREEN: real interpreter is deterministic (same inputs ⇒ same output).
    let first = interpret(&seed, &ctx);
    let second = interpret(&seed, &ctx);
    assert_eq!(
        first, second,
        "GREEN pole: real interpret must be deterministic"
    );

    // RED: mutant computation with reweighted evidence/expertise coefficients
    // (0.40/0.10 vs equal 0.25) produces a different weight.
    //
    // Real LinearV1: w_evidence=0.25, w_expertise=0.25 (all equal → same weight
    // regardless of input order for equal weights). Use UNEQUAL weights to make
    // the mutant distinguishable.
    let mutant_seed = {
        let mut m = default_constitution_0();
        // Mutant: evidence gets extra weight, expertise gets less
        m.weight_formula = WeightFormula::LinearV1 {
            w_evidence: Decimal::new(40, 2), // 0.40 instead of 0.25
            w_intensity: Decimal::new(25, 2),
            w_relevance: Decimal::new(25, 2),
            w_expertise: Decimal::new(10, 2), // 0.10 instead of 0.25
        };
        m
    };
    let mutant_outcome = interpret(&mutant_seed, &ctx);

    // The real outcome must differ from the mutant — proving the interpreter
    // actually reads the formula parameters (not hardcoded).
    assert_ne!(
        first, mutant_outcome,
        "RED pole: mutant weight formula must produce a different outcome"
    );

    // Sanity: verify the specific field that differs.
    assert_ne!(
        first.weight, mutant_outcome.weight,
        "RED pole: weight field must differ between real and mutant"
    );
}
