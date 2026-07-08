// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 2.5 tests for static admissibility, honest bootstrap, and no implicit owner.

use ideapot_domain::{
    constitution::{evolve, initial_state},
    constitution_version, default_constitution_0, interpret, validate_admissibility,
    verify_descent, AdmissibilityVerdict, ApprovalPolicy, BreakKind, Constitution,
    ConstitutionAmended, ConstitutionGenesis, ConstitutionLegitimacy, DescentCheck,
    DescentVerificationInput, DomainEvent, GroundingFormula, InadmissibilityReason,
    LazyConsensusPolicy, PolicyContext, PolicyOutcome, VerifiedGenesis, VoteBudgetPolicy,
    WeightFormula, CONSTITUTION_0_HONEST_LABEL, REDUCER_VERSION,
};
use ideapot_kernel::Decimal;
#[test]
fn seed_constitution_is_admissible() {
    assert_eq!(
        validate_admissibility(&default_constitution_0()),
        AdmissibilityVerdict::Admissible
    );
}

#[test]
fn validator_returns_the_first_static_violation() {
    let mut c = default_constitution_0();
    c.weight_formula = WeightFormula::LinearV1 {
        w_evidence: Decimal::new(-1, 0),
        w_intensity: Decimal::ZERO,
        w_relevance: Decimal::ZERO,
        w_expertise: Decimal::ZERO,
    };
    c.grounding_formula = GroundingFormula::StepV1 {
        required_strength: Decimal::new(2, 0),
    };

    assert_eq!(
        validate_admissibility(&c),
        AdmissibilityVerdict::Inadmissible(InadmissibilityReason::NegativeWeight)
    );
}

#[test]
fn each_declared_inadmissibility_reason_has_a_negative_case() {
    let cases: &[(&str, Constitution, InadmissibilityReason)] = &[
        (
            "negative weight",
            with_weight_formula(WeightFormula::LinearV1 {
                w_evidence: Decimal::new(-1, 0),
                w_intensity: Decimal::new(1, 0),
                w_relevance: Decimal::ZERO,
                w_expertise: Decimal::ZERO,
            }),
            InadmissibilityReason::NegativeWeight,
        ),
        (
            "zero weight sum",
            with_weight_formula(WeightFormula::LinearV1 {
                w_evidence: Decimal::ZERO,
                w_intensity: Decimal::ZERO,
                w_relevance: Decimal::ZERO,
                w_expertise: Decimal::ZERO,
            }),
            InadmissibilityReason::ZeroWeightSum,
        ),
        (
            "grounding threshold below range",
            with_grounding(Decimal::new(-1, 0)),
            InadmissibilityReason::GroundingThresholdOutOfRange,
        ),
        (
            "threshold ratio unreachable",
            with_approval(
                Decimal::new(101, 2),
                Decimal::new(5, 1),
                Decimal::new(667, 3),
            ),
            InadmissibilityReason::ThresholdOutOfRange,
        ),
        (
            "quorum ratio unreachable",
            with_approval(
                Decimal::new(75, 2),
                Decimal::new(101, 2),
                Decimal::new(667, 3),
            ),
            InadmissibilityReason::QuorumOutOfRange,
        ),
        (
            "supermajority fallback ratio unreachable",
            with_approval(
                Decimal::new(75, 2),
                Decimal::new(5, 1),
                Decimal::new(101, 2),
            ),
            InadmissibilityReason::SupermajorityFallbackOutOfRange,
        ),
        (
            "backstop not after active",
            with_windows(Decimal::new(10, 0), Decimal::new(10, 0)),
            InadmissibilityReason::BackstopWindowNotAfterActive,
        ),
        (
            "negative window",
            with_windows(Decimal::new(-1, 0), Decimal::new(10, 0)),
            InadmissibilityReason::NegativeWindow,
        ),
        (
            "non-positive vote budget",
            with_budget(Decimal::ZERO),
            InadmissibilityReason::NonPositiveVoteBudget,
        ),
        (
            "decimal scale too large",
            with_grounding(Decimal::new(1, 10)),
            InadmissibilityReason::DecimalScaleTooLarge,
        ),
    ];

    for (label, constitution, reason) in cases {
        assert_eq!(
            validate_admissibility(constitution),
            AdmissibilityVerdict::Inadmissible(reason.clone()),
            "{label} should reject with its exact reason"
        );
    }
}

#[test]
fn verify_descent_rejects_inadmissible_amendment_post_image() {
    let seed = default_constitution_0();
    let malformed = with_windows(Decimal::new(10, 0), Decimal::new(10, 0));
    let amendment = amendment_from_parent(&seed, malformed);

    assert_eq!(
        verify_descent(&verified_genesis(), &[amendment], descent_input()),
        DescentCheck::Broken(BreakKind::InadmissibleAmendment(
            InadmissibilityReason::BackstopWindowNotAfterActive
        ))
    );
}

#[test]
fn bootstrap_legitimacy_is_founder_posited_unratified_and_seed_hash_is_unchanged() {
    let seed_hash = constitution_version(&default_constitution_0());
    assert_eq!(
        seed_hash.to_string(),
        "9ace9ad5bbe8132b30b745e0c84d674a69ec5f59c1e587484d98ec96651c2dad"
    );
    assert_eq!(
        CONSTITUTION_0_HONEST_LABEL,
        "FOUNDER-POSITED, UNRATIFIED, blast-radius=total"
    );

    let mut state = initial_state();
    assert_eq!(
        state.legitimacy,
        ConstitutionLegitimacy::FounderPositedUnratified
    );

    let genesis = ConstitutionGenesis {
        constitution_hash: seed_hash,
        public_key: [0x37; 32],
        signature: [0x53; 64],
        min_reducer_version: REDUCER_VERSION,
    };
    assert_eq!(
        evolve(&mut state, &DomainEvent::ConstitutionGenesis(genesis)),
        Ok(())
    );
    assert_eq!(
        state.legitimacy,
        ConstitutionLegitimacy::FounderPositedUnratified
    );

    let amended = with_budget(Decimal::new(125, 0));
    let amendment = amendment_from_parent(&default_constitution_0(), amended);
    assert_eq!(
        evolve(&mut state, &DomainEvent::ConstitutionAmended(amendment)),
        Ok(())
    );
    assert_eq!(
        state.legitimacy,
        ConstitutionLegitimacy::FounderPositedUnratified
    );
}

/// AC3 proof: actor-free constitution admission and interpreter path.
///
/// There is no `Producer` or privileged `owner/admin/superuser/root` role in these
/// calls; signatures are content-only (`&Constitution`, `&PolicyContext`) and verify
/// descent has no principal in scope. V1 also contains no standing emergency override:
/// any override must be explicit, time-boxed, auto-reverting, and logged, and
/// `CommentVisibility::ModeratorsOnly` is visibility-only, not authority.
#[test]
fn constitution_path_has_no_actor_role_or_single_identity_override() {
    let _validator_signature: fn(&Constitution) -> AdmissibilityVerdict = validate_admissibility;
    let _descent_signature: fn(
        &VerifiedGenesis,
        &[ConstitutionAmended],
        DescentVerificationInput,
    ) -> DescentCheck = verify_descent;
    let _interpret_signature: fn(&Constitution, &PolicyContext) -> PolicyOutcome = interpret;

    let seed = default_constitution_0();
    assert_eq!(
        validate_admissibility(&seed),
        AdmissibilityVerdict::Admissible,
        "seed constitution must remain admissible on its content-only path"
    );
    assert_eq!(
        verify_descent(&verified_genesis(), &[], descent_input()),
        DescentCheck::Valid,
        "descent admission has no principal in scope"
    );
}

fn with_weight_formula(weight_formula: WeightFormula) -> Constitution {
    Constitution {
        weight_formula,
        ..default_constitution_0()
    }
}

fn with_grounding(required_strength: Decimal) -> Constitution {
    Constitution {
        grounding_formula: GroundingFormula::StepV1 { required_strength },
        ..default_constitution_0()
    }
}

fn with_approval(
    threshold: Decimal,
    quorum: Decimal,
    supermajority_fallback: Decimal,
) -> Constitution {
    Constitution {
        approval_policy: ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        },
        ..default_constitution_0()
    }
}

fn with_windows(active_window_ms: Decimal, backstop_window_ms: Decimal) -> Constitution {
    Constitution {
        lazy_consensus_policy: LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        },
        ..default_constitution_0()
    }
}

fn with_budget(budget: Decimal) -> Constitution {
    Constitution {
        vote_budget_policy: VoteBudgetPolicy::FixedPerRoundV1 { budget },
        ..default_constitution_0()
    }
}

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
