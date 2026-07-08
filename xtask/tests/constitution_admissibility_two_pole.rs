// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation evidence for Story 2.5 constitution admissibility.
//!
//! Default-on: no `#[cfg(...)]` gate, no `#[ignore]`. The test name must match
//! `MutationEvidence::two_pole_test` for `ConstitutionAdmissibilityValidator`.

use ideapot_domain::{
    constitution_version, default_constitution_0, validate_admissibility, verify_descent,
    AdmissibilityVerdict, ApprovalPolicy, Constitution, ConstitutionAmended, ConstitutionGenesis,
    DescentCheck, DescentVerificationInput, GroundingFormula, InadmissibilityReason,
    LazyConsensusPolicy, VerifiedGenesis, VoteBudgetPolicy, WeightFormula, REDUCER_VERSION,
};
use ideapot_kernel::{canonical::decimal_within_max_scale, Decimal};
#[test]
fn constitution_admissibility_two_pole_rejects_mutant() {
    let seed = default_constitution_0();
    assert_eq!(
        validate_admissibility(&seed),
        AdmissibilityVerdict::Admissible,
        "GREEN pole: constitution-0 seed must be admissible"
    );

    let valid_children = [
        with_budget(seed.clone(), Decimal::new(125, 0)),
        with_grounding(seed.clone(), Decimal::new(6, 1)),
        with_approval(
            seed.clone(),
            Decimal::new(8, 1),
            Decimal::new(6, 1),
            Decimal::new(7, 1),
        ),
    ];
    for child in &valid_children {
        assert_eq!(
            validate_admissibility(child),
            AdmissibilityVerdict::Admissible,
            "GREEN pole: valid amendment post-image must be admitted"
        );
    }
    let valid_chain: Vec<_> = valid_children
        .iter()
        .cloned()
        .scan(seed.clone(), |parent, child| {
            let amendment = amendment_from_parent(parent, child.clone());
            *parent = child;
            Some(amendment)
        })
        .collect();
    assert_eq!(
        verify_descent(&verified_genesis(), &valid_chain, descent_input()),
        DescentCheck::Valid,
        "GREEN pole: valid amendments remain admissible in descent"
    );

    let malformed_backstop = with_windows(seed.clone(), Decimal::new(10, 0), Decimal::new(10, 0));
    assert_eq!(
        validate_admissibility(&malformed_backstop),
        AdmissibilityVerdict::Inadmissible(InadmissibilityReason::BackstopWindowNotAfterActive),
        "RED pole: real validator rejects unreachable backstop"
    );
    assert_eq!(
        mutant_omits_backstop_window_check(&malformed_backstop),
        AdmissibilityVerdict::Admissible,
        "RED pole: mutant that omits the backstop reachability check would admit it"
    );

    assert_ne!(
        validate_admissibility(&seed),
        privileged_producer_mutant_verdict(&seed, Producer("alice")),
        "RED pole: privileged-producer mutant diverges for the same content"
    );
    assert_ne!(
        privileged_producer_mutant_verdict(&seed, Producer("alice")),
        privileged_producer_mutant_verdict(&seed, Producer("root")),
        "RED pole: mutant couples verdict to a standing single identity"
    );

    let negative_cases = malformed_cases();
    assert!(
        negative_cases.len() > valid_children.len(),
        "majority negative cases are required for the validator gate"
    );
    for (label, constitution, reason) in negative_cases {
        assert_eq!(
            validate_admissibility(&constitution),
            AdmissibilityVerdict::Inadmissible(reason),
            "negative case {label} should reject with its exact reason"
        );
    }
}

fn malformed_cases() -> Vec<(&'static str, Constitution, InadmissibilityReason)> {
    let seed = default_constitution_0();
    vec![
        (
            "negative weight",
            with_weight_formula(
                seed.clone(),
                WeightFormula::LinearV1 {
                    w_evidence: Decimal::new(-1, 0),
                    w_intensity: Decimal::new(1, 0),
                    w_relevance: Decimal::ZERO,
                    w_expertise: Decimal::ZERO,
                },
            ),
            InadmissibilityReason::NegativeWeight,
        ),
        (
            "zero weight sum",
            with_weight_formula(
                seed.clone(),
                WeightFormula::LinearV1 {
                    w_evidence: Decimal::ZERO,
                    w_intensity: Decimal::ZERO,
                    w_relevance: Decimal::ZERO,
                    w_expertise: Decimal::ZERO,
                },
            ),
            InadmissibilityReason::ZeroWeightSum,
        ),
        (
            "grounding out of range",
            with_grounding(seed.clone(), Decimal::new(-1, 0)),
            InadmissibilityReason::GroundingThresholdOutOfRange,
        ),
        (
            "threshold out of range",
            with_approval(
                seed.clone(),
                Decimal::ZERO,
                Decimal::new(5, 1),
                Decimal::new(667, 3),
            ),
            InadmissibilityReason::ThresholdOutOfRange,
        ),
        (
            "quorum out of range",
            with_approval(
                seed.clone(),
                Decimal::new(75, 2),
                Decimal::new(101, 2),
                Decimal::new(667, 3),
            ),
            InadmissibilityReason::QuorumOutOfRange,
        ),
        (
            "fallback out of range",
            with_approval(
                seed.clone(),
                Decimal::new(75, 2),
                Decimal::new(5, 1),
                Decimal::new(101, 2),
            ),
            InadmissibilityReason::SupermajorityFallbackOutOfRange,
        ),
        (
            "backstop unreachable",
            with_windows(seed.clone(), Decimal::new(10, 0), Decimal::new(10, 0)),
            InadmissibilityReason::BackstopWindowNotAfterActive,
        ),
        (
            "negative window",
            with_windows(seed.clone(), Decimal::new(-1, 0), Decimal::new(10, 0)),
            InadmissibilityReason::NegativeWindow,
        ),
        (
            "non-positive budget",
            with_budget(seed.clone(), Decimal::ZERO),
            InadmissibilityReason::NonPositiveVoteBudget,
        ),
        (
            "decimal scale too large",
            with_grounding(seed, Decimal::new(1, 10)),
            InadmissibilityReason::DecimalScaleTooLarge,
        ),
    ]
}
fn mutant_omits_backstop_window_check(c: &Constitution) -> AdmissibilityVerdict {
    match mutant_omits_backstop_window_violation(c) {
        Some(reason) => AdmissibilityVerdict::Inadmissible(reason),
        None => AdmissibilityVerdict::Admissible,
    }
}

fn mutant_omits_backstop_window_violation(c: &Constitution) -> Option<InadmissibilityReason> {
    let (w_evidence, w_intensity, w_relevance, w_expertise) = match &c.weight_formula {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => (*w_evidence, *w_intensity, *w_relevance, *w_expertise),
    };
    if [w_evidence, w_intensity, w_relevance, w_expertise]
        .iter()
        .any(|coefficient| *coefficient < Decimal::ZERO)
    {
        return Some(InadmissibilityReason::NegativeWeight);
    }
    let Some(coefficient_sum) = w_evidence
        .checked_add(w_intensity)
        .and_then(|sum| sum.checked_add(w_relevance))
        .and_then(|sum| sum.checked_add(w_expertise))
    else {
        return Some(InadmissibilityReason::ZeroWeightSum);
    };
    if coefficient_sum == Decimal::ZERO {
        return Some(InadmissibilityReason::ZeroWeightSum);
    }

    let required_strength = match &c.grounding_formula {
        GroundingFormula::StepV1 { required_strength } => *required_strength,
    };
    if !is_closed_unit_interval(required_strength) {
        return Some(InadmissibilityReason::GroundingThresholdOutOfRange);
    }

    let (threshold, quorum, supermajority_fallback) = match &c.approval_policy {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => (*threshold, *quorum, *supermajority_fallback),
    };
    if !is_positive_unit_ratio(threshold) {
        return Some(InadmissibilityReason::ThresholdOutOfRange);
    }
    if !is_positive_unit_ratio(quorum) {
        return Some(InadmissibilityReason::QuorumOutOfRange);
    }
    if !is_positive_unit_ratio(supermajority_fallback) {
        return Some(InadmissibilityReason::SupermajorityFallbackOutOfRange);
    }

    let (active_window_ms, backstop_window_ms) = match &c.lazy_consensus_policy {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => (*active_window_ms, *backstop_window_ms),
    };
    if active_window_ms < Decimal::ZERO || backstop_window_ms < Decimal::ZERO {
        return Some(InadmissibilityReason::NegativeWindow);
    }
    // Intentionally omit the `backstop <= active` check here; this is the mutant
    // under test for the reachability constraint.

    let budget = match &c.vote_budget_policy {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => *budget,
    };
    if budget <= Decimal::ZERO {
        return Some(InadmissibilityReason::NonPositiveVoteBudget);
    }

    for decimal in [
        w_evidence,
        w_intensity,
        w_relevance,
        w_expertise,
        required_strength,
        threshold,
        quorum,
        supermajority_fallback,
        active_window_ms,
        backstop_window_ms,
        budget,
    ] {
        if !decimal_within_max_scale(&decimal) {
            return Some(InadmissibilityReason::DecimalScaleTooLarge);
        }
    }

    None
}

fn privileged_producer_mutant_verdict(
    c: &Constitution,
    producer: Producer,
) -> AdmissibilityVerdict {
    if producer.0 == "root" {
        AdmissibilityVerdict::Admissible
    } else {
        match validate_admissibility(c) {
            AdmissibilityVerdict::Admissible => {
                AdmissibilityVerdict::Inadmissible(InadmissibilityReason::NonPositiveVoteBudget)
            }
            inadmissible => inadmissible,
        }
    }
}

fn is_closed_unit_interval(value: Decimal) -> bool {
    value >= Decimal::ZERO && value <= Decimal::ONE
}

fn is_positive_unit_ratio(value: Decimal) -> bool {
    value > Decimal::ZERO && value <= Decimal::ONE
}

#[derive(Clone, Copy)]
struct Producer(&'static str);
fn amendment_from_parent(parent: &Constitution, constitution: Constitution) -> ConstitutionAmended {
    ConstitutionAmended {
        parent_constitution_hash: constitution_version(parent),
        new_constitution_hash: constitution_version(&constitution),
        constitution,
        min_reducer_version: REDUCER_VERSION,
    }
}

fn verified_genesis() -> VerifiedGenesis {
    VerifiedGenesis::from_verified(ConstitutionGenesis {
        constitution_hash: constitution_version(&default_constitution_0()),
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    })
}

fn descent_input() -> DescentVerificationInput {
    DescentVerificationInput::new(REDUCER_VERSION, 42, 43)
}

fn with_weight_formula(
    mut constitution: Constitution,
    weight_formula: WeightFormula,
) -> Constitution {
    constitution.weight_formula = weight_formula;
    constitution
}

fn with_grounding(mut constitution: Constitution, required_strength: Decimal) -> Constitution {
    constitution.grounding_formula = GroundingFormula::StepV1 { required_strength };
    constitution
}

fn with_approval(
    mut constitution: Constitution,
    threshold: Decimal,
    quorum: Decimal,
    supermajority_fallback: Decimal,
) -> Constitution {
    constitution.approval_policy = ApprovalPolicy::ConsentV1 {
        threshold,
        quorum,
        supermajority_fallback,
    };
    constitution
}

fn with_windows(
    mut constitution: Constitution,
    active_window_ms: Decimal,
    backstop_window_ms: Decimal,
) -> Constitution {
    constitution.lazy_consensus_policy = LazyConsensusPolicy::OpportunityBasedV1 {
        active_window_ms,
        backstop_window_ms,
    };
    constitution
}

fn with_budget(mut constitution: Constitution, budget: Decimal) -> Constitution {
    constitution.vote_budget_policy = VoteBudgetPolicy::FixedPerRoundV1 { budget };
    constitution
}
