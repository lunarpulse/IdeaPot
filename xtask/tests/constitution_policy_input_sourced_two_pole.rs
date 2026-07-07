// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation test — gate evidence for `ConstitutionPolicyInputSourced`.
//!
//! Default-on: no `#[cfg(...)]` gate, no `#[ignore]`. The function name must
//! match the `MutationEvidence::two_pole_test` string in `xtask/src/gates/mod.rs`.

use ideapot_domain::{
    constitution_version, default_constitution_0, extract_policy_slice, interpret,
    resolve_constitution, FrozenPolicyInputs, GroundingFormula, PolicyContext, RoundOpened,
};
use ideapot_kernel::{Decimal, Uuid};
use std::collections::HashMap;

fn reference_ctx() -> PolicyContext {
    PolicyContext {
        evidence: Decimal::new(8, 1),
        intensity: Decimal::new(6, 1),
        relevance: Decimal::new(7, 1),
        expertise: Decimal::new(9, 1),
        grounding_strength: Decimal::new(55, 2),
        approvals: Decimal::new(8, 0),
        participants: Decimal::new(10, 0),
        electorate: Decimal::new(15, 0),
        elapsed_ms: 50_000_000,
    }
}

#[test]
fn constitution_policy_input_sourced_two_pole_rejects_mutant() {
    let c1 = default_constitution_0();
    let mut c2 = c1.clone();
    c2.grounding_formula = GroundingFormula::StepV1 {
        required_strength: Decimal::new(9, 1),
    };
    // The divergence proven below requires c1 and c2 to differ in the
    // interpreted branch. If `default_constitution_0()` ever drifts to a 0.9
    // grounding threshold, this assert fails loudly instead of the gate
    // silently going vacuous.
    assert_ne!(c1.grounding_formula, c2.grounding_formula);
    let round = RoundOpened {
        round_id: Uuid::from_u128(0x24),
        policy_slice: extract_policy_slice(&c1),
        constitution_version: constitution_version(&c1),
        frozen_inputs: FrozenPolicyInputs {
            blast_radius: Decimal::new(125, 2),
        },
    };
    let ctx = reference_ctx();

    // GREEN pole: the already-open round reads its embedded slice. The later
    // amendment/current constitution is irrelevant to replaying R1.
    let pinned_before = round.policy_slice.interpret(&ctx);
    // The pinned slice reproduces the original rule's outcome exactly; c2 is
    // never consulted on this path, so the result is independent of it.
    assert_eq!(pinned_before, interpret(&c1, &ctx));
    assert_eq!(
        constitution_version(&round.policy_slice.constitution),
        round.constitution_version
    );

    // RED pole: planted exclusive-read bypass. It consults an external live
    // store through the provenance hash instead of `round.policy_slice`, and the
    // contaminated store resolves that provenance to the current rule. The
    // resulting decision diverges, proving the leak is reachable and caught.
    let mut contaminated_live_store = HashMap::new();
    contaminated_live_store.insert(round.constitution_version, c2);
    let leaked_rule = resolve_constitution(&contaminated_live_store, round.constitution_version);
    let leaked_outcome = ideapot_domain::interpret(leaked_rule, &ctx);
    assert_ne!(
        pinned_before, leaked_outcome,
        "exclusive-read bypass must diverge from the pinned policy slice"
    );
}
