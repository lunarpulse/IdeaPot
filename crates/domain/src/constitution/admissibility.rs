// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Static admissibility checks for constitution SHAPE/PARAMETER data.

use super::{
    ApprovalPolicy, Constitution, GroundingFormula, LazyConsensusPolicy, VoteBudgetPolicy,
    WeightFormula,
};
use ideapot_kernel::canonical::decimal_within_max_scale;
use ideapot_kernel::Decimal;

/// Static admissibility verdict for a constitution post-image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissibilityVerdict {
    Admissible,
    Inadmissible(InadmissibilityReason),
}

/// First static reason a constitution post-image is inadmissible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InadmissibilityReason {
    NegativeWeight,
    ZeroWeightSum,
    GroundingThresholdOutOfRange,
    ThresholdOutOfRange,
    QuorumOutOfRange,
    SupermajorityFallbackOutOfRange,
    BackstopWindowNotAfterActive,
    NegativeWindow,
    NonPositiveVoteBudget,
    DecimalScaleTooLarge,
}

/// Validate a constitution's static parameter domain before it can be admitted.
///
/// The epic's architecture names `threshold ∈ (0, electorate]`, but this v1
/// SHAPE stores consent thresholds as ratios, while electorate is runtime
/// `PolicyContext` input. The static bound is therefore `(0, 1]` for threshold,
/// quorum, and fallback. Do not thread `PolicyContext` into this validator; a
/// future absolute-count SHAPE must derive its own electorate-relative rule.
///
/// Rank/title/seniority cannot be used as weight inputs in v1 because
/// `WeightFormula` is a closed enum with only the four LinearV1 coefficients
/// below. Adding such an input requires a new coded SHAPE variant and a reducer
/// version bump, not a numeric runtime check here.
pub fn validate_admissibility(c: &Constitution) -> AdmissibilityVerdict {
    match validate(c) {
        Ok(()) => AdmissibilityVerdict::Admissible,
        Err(reason) => AdmissibilityVerdict::Inadmissible(reason),
    }
}

fn validate(c: &Constitution) -> Result<(), InadmissibilityReason> {
    validate_weight_formula(&c.weight_formula)?;
    validate_grounding_formula(&c.grounding_formula)?;
    validate_approval_policy(&c.approval_policy)?;
    validate_lazy_consensus_policy(&c.lazy_consensus_policy)?;
    validate_vote_budget_policy(&c.vote_budget_policy)?;
    validate_decimal_scales(c)?;
    Ok(())
}

fn validate_weight_formula(weight_formula: &WeightFormula) -> Result<(), InadmissibilityReason> {
    match weight_formula {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => {
            for coefficient in [w_evidence, w_intensity, w_relevance, w_expertise] {
                if *coefficient < Decimal::ZERO {
                    return Err(InadmissibilityReason::NegativeWeight);
                }
            }

            let coefficient_sum = weight_formula
                .coefficient_sum()
                .ok_or(InadmissibilityReason::ZeroWeightSum)?;
            if coefficient_sum == Decimal::ZERO {
                return Err(InadmissibilityReason::ZeroWeightSum);
            }
        }
    }
    Ok(())
}

fn validate_grounding_formula(
    grounding_formula: &GroundingFormula,
) -> Result<(), InadmissibilityReason> {
    match grounding_formula {
        GroundingFormula::StepV1 { required_strength } => {
            if !is_closed_unit_interval(*required_strength) {
                return Err(InadmissibilityReason::GroundingThresholdOutOfRange);
            }
        }
    }
    Ok(())
}

fn validate_approval_policy(approval_policy: &ApprovalPolicy) -> Result<(), InadmissibilityReason> {
    match approval_policy {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => {
            if !is_positive_unit_ratio(*threshold) {
                return Err(InadmissibilityReason::ThresholdOutOfRange);
            }
            if !is_positive_unit_ratio(*quorum) {
                return Err(InadmissibilityReason::QuorumOutOfRange);
            }
            if !is_positive_unit_ratio(*supermajority_fallback) {
                return Err(InadmissibilityReason::SupermajorityFallbackOutOfRange);
            }
        }
    }
    Ok(())
}

fn validate_lazy_consensus_policy(
    lazy_consensus_policy: &LazyConsensusPolicy,
) -> Result<(), InadmissibilityReason> {
    match lazy_consensus_policy {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => {
            // Negativity dominates backstop ordering to avoid masking an invalid
            // active/backstop sign as unreachable-window for `active < 0`.
            if *active_window_ms < Decimal::ZERO || *backstop_window_ms < Decimal::ZERO {
                return Err(InadmissibilityReason::NegativeWindow);
            }
            if *backstop_window_ms <= *active_window_ms {
                return Err(InadmissibilityReason::BackstopWindowNotAfterActive);
            }
        }
    }
    Ok(())
}

fn validate_vote_budget_policy(
    vote_budget_policy: &VoteBudgetPolicy,
) -> Result<(), InadmissibilityReason> {
    match vote_budget_policy {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => {
            if *budget <= Decimal::ZERO {
                return Err(InadmissibilityReason::NonPositiveVoteBudget);
            }
        }
    }
    Ok(())
}

fn validate_decimal_scales(c: &Constitution) -> Result<(), InadmissibilityReason> {
    match &c.weight_formula {
        WeightFormula::LinearV1 {
            w_evidence,
            w_intensity,
            w_relevance,
            w_expertise,
        } => {
            ensure_decimal_scale(w_evidence)?;
            ensure_decimal_scale(w_intensity)?;
            ensure_decimal_scale(w_relevance)?;
            ensure_decimal_scale(w_expertise)?;
        }
    }
    match &c.grounding_formula {
        GroundingFormula::StepV1 { required_strength } => ensure_decimal_scale(required_strength)?,
    }
    match &c.approval_policy {
        ApprovalPolicy::ConsentV1 {
            threshold,
            quorum,
            supermajority_fallback,
        } => {
            ensure_decimal_scale(threshold)?;
            ensure_decimal_scale(quorum)?;
            ensure_decimal_scale(supermajority_fallback)?;
        }
    }
    match &c.lazy_consensus_policy {
        LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms,
            backstop_window_ms,
        } => {
            ensure_decimal_scale(active_window_ms)?;
            ensure_decimal_scale(backstop_window_ms)?;
        }
    }
    match &c.vote_budget_policy {
        VoteBudgetPolicy::FixedPerRoundV1 { budget } => ensure_decimal_scale(budget)?,
    }
    Ok(())
}

fn ensure_decimal_scale(decimal: &Decimal) -> Result<(), InadmissibilityReason> {
    if decimal_within_max_scale(decimal) {
        Ok(())
    } else {
        Err(InadmissibilityReason::DecimalScaleTooLarge)
    }
}

fn is_closed_unit_interval(value: Decimal) -> bool {
    value >= Decimal::ZERO && value <= Decimal::ONE
}

fn is_positive_unit_ratio(value: Decimal) -> bool {
    value > Decimal::ZERO && value <= Decimal::ONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constitution::{constitution_version, default_constitution_0, ConstitutionAmended};

    #[test]
    fn atdd_ac1_malformed_amendment_post_image_is_rejected() {
        let seed = default_constitution_0();
        let malformed = with_unreachable_backstop(seed.clone());
        let amendment = amendment_from_parent(&seed, malformed.clone());

        assert_eq!(
            validate_admissibility(&malformed),
            AdmissibilityVerdict::Inadmissible(InadmissibilityReason::BackstopWindowNotAfterActive)
        );
        assert_eq!(
            validate_admissibility(&amendment.constitution),
            AdmissibilityVerdict::Inadmissible(InadmissibilityReason::BackstopWindowNotAfterActive)
        );
    }

    #[test]
    fn atdd_ac3_admission_is_content_only_not_producer_based() {
        let seed = default_constitution_0();
        assert_eq!(
            producer_verdict(&seed, "alice"),
            producer_verdict(&seed, "system")
        );
    }

    fn producer_verdict(c: &Constitution, _producer: &str) -> AdmissibilityVerdict {
        validate_admissibility(c)
    }

    fn with_unreachable_backstop(mut c: Constitution) -> Constitution {
        c.lazy_consensus_policy = LazyConsensusPolicy::OpportunityBasedV1 {
            active_window_ms: Decimal::new(10, 0),
            backstop_window_ms: Decimal::new(10, 0),
        };
        c
    }

    fn amendment_from_parent(
        parent: &Constitution,
        constitution: Constitution,
    ) -> ConstitutionAmended {
        ConstitutionAmended {
            parent_constitution_hash: constitution_version(parent),
            new_constitution_hash: constitution_version(&constitution),
            constitution,
            min_reducer_version: crate::constitution::REDUCER_VERSION,
        }
    }
}
