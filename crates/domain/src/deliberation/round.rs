// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Round-open pin for constitution policy slices.
//!
//! A `RoundOpened` event freezes only the inputs known at open time. The vote
//! tally remains a later decide-time input; this module never freezes a
//! `PolicyContext`.

use crate::constitution::{
    constitution_self_check, constitution_version, extract_policy_slice,
    fold_constitution_from_genesis, ConstitutionAmended, PolicySlice, SelfCheck, VerifiedGenesis,
};
use crate::{DomainError, DomainEvent};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder, Hash};
use ideapot_kernel::{Decimal, Uuid};

/// Open-time policy inputs carried by `RoundOpened`.
///
/// `blast_radius` is reserved for Epic 5 clarification inputs and is carried,
/// not consumed, by Story 2.4. Do not add vote tally fields here; approvals,
/// participants, and elapsed time are decide-time inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenPolicyInputs {
    pub blast_radius: Decimal,
}

/// Deliberation event that freezes the rule bundle and open-time policy inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundOpened {
    pub round_id: Uuid,
    pub policy_slice: PolicySlice,
    pub constitution_version: Hash,
    pub frozen_inputs: FrozenPolicyInputs,
}

impl CanonicalEncode for FrozenPolicyInputs {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("blast_radius", &self.blast_radius);
        enc.finish_map();
    }
}

impl CanonicalEncode for RoundOpened {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("constitution_version", &self.constitution_version);
        enc.field("frozen_inputs", &self.frozen_inputs);
        enc.field("policy_slice", &self.policy_slice);
        enc.field("round_id", &self.round_id);
        enc.finish_map();
    }
}

/// Open a round under a pinned, self-contained policy slice.
///
/// The constitution fold and folded==pinned self-check are pure domain work.
/// `constitution_version` on `RoundOpened` is provenance metadata only; callers
/// and reducers must interpret through `policy_slice`.
/// `genesis` preserves the frozen open-round signature but is not consulted in
/// v1: the fold seeds from `default_constitution_0()` via
/// `fold_constitution_from_genesis(amendments)`. Genesis-provenance validation
/// (honest bootstrap, `verify_descent`) is Story 2.5.
#[allow(unused_variables)]
pub fn open_round(
    genesis: &VerifiedGenesis,
    amendments: &[ConstitutionAmended],
    pinned_hash: Hash,
    frozen_inputs: FrozenPolicyInputs,
    round_id: Uuid,
) -> Result<Vec<DomainEvent>, DomainError> {
    let folded = fold_constitution_from_genesis(amendments);
    match constitution_self_check(&folded, pinned_hash) {
        SelfCheck::Match => {}
        SelfCheck::Poison {
            folded: folded_hash,
            pinned: pinned_hash,
        } => {
            return Err(DomainError::RoundPoison {
                folded: folded_hash,
                pinned: pinned_hash,
            });
        }
    }

    let policy_slice = extract_policy_slice(&folded);
    let extracted = constitution_version(&policy_slice.constitution);
    if extracted != pinned_hash {
        return Err(DomainError::PolicySliceMismatch {
            extracted,
            pinned: pinned_hash,
        });
    }

    Ok(vec![DomainEvent::RoundOpened(RoundOpened {
        round_id,
        policy_slice,
        constitution_version: pinned_hash,
        frozen_inputs,
    })])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    #![allow(clippy::panic)]

    use super::*;
    use crate::constitution::{
        default_constitution_0, interpret, Constitution, ConstitutionGenesis, GroundingFormula,
        PolicyContext, REDUCER_VERSION,
    };
    use ideapot_kernel::Decimal;

    fn genesis_for_seed() -> VerifiedGenesis {
        let seed = default_constitution_0();
        VerifiedGenesis::from_verified(ConstitutionGenesis {
            constitution_hash: constitution_version(&seed),
            public_key: [0x37; 32],
            signature: [0x53; 64],
            min_reducer_version: REDUCER_VERSION,
        })
    }

    fn amended_from_parent(
        parent: &Constitution,
        constitution: Constitution,
    ) -> ConstitutionAmended {
        ConstitutionAmended {
            parent_constitution_hash: constitution_version(parent),
            new_constitution_hash: constitution_version(&constitution),
            constitution,
            min_reducer_version: REDUCER_VERSION,
        }
    }

    fn ctx() -> PolicyContext {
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
    fn open_round_embeds_policy_slice_and_frozen_inputs() {
        let genesis = genesis_for_seed();
        let seed = default_constitution_0();
        let pinned = constitution_version(&seed);
        let round_id = Uuid::from_u128(0x24);
        let frozen_inputs = FrozenPolicyInputs {
            blast_radius: Decimal::new(42, 2),
        };

        let events = open_round(&genesis, &[], pinned, frozen_inputs.clone(), round_id)
            .expect("matching folded hash opens round");

        assert_eq!(events.len(), 1);
        match &events[0] {
            DomainEvent::RoundOpened(round) => {
                assert_eq!(round.round_id, round_id);
                assert_eq!(round.constitution_version, pinned);
                assert_eq!(round.policy_slice.constitution, seed);
                assert_eq!(round.frozen_inputs, frozen_inputs);
                assert_eq!(
                    round.policy_slice.interpret(&ctx()),
                    interpret(&round.policy_slice.constitution, &ctx())
                );
            }
            other => panic!("expected RoundOpened, got {other:?}"),
        }
    }

    #[test]
    fn open_round_halts_on_poisoned_pinned_hash() {
        let genesis = genesis_for_seed();
        let wrong_hash = Hash::from_bytes([0xA5; 32]);
        let result = open_round(
            &genesis,
            &[],
            wrong_hash,
            FrozenPolicyInputs {
                blast_radius: Decimal::ZERO,
            },
            Uuid::from_u128(0x25),
        );

        assert!(matches!(result, Err(DomainError::RoundPoison { .. })));
    }

    #[test]
    fn opened_round_stays_pinned_after_later_amendment_exists() {
        let genesis = genesis_for_seed();
        let seed = default_constitution_0();
        let pinned = constitution_version(&seed);
        let r1 = open_round(
            &genesis,
            &[],
            pinned,
            FrozenPolicyInputs {
                blast_radius: Decimal::new(7, 1),
            },
            Uuid::from_u128(0x26),
        )
        .expect("R1 opens");
        let DomainEvent::RoundOpened(round) = &r1[0] else {
            panic!("expected RoundOpened")
        };

        let mut amended = seed.clone();
        amended.grounding_formula = GroundingFormula::StepV1 {
            required_strength: Decimal::new(9, 1),
        };
        let amendment = amended_from_parent(&seed, amended.clone());
        let r2 = open_round(
            &genesis,
            &[amendment],
            constitution_version(&amended),
            FrozenPolicyInputs {
                blast_radius: Decimal::new(9, 1),
            },
            Uuid::from_u128(0x27),
        )
        .expect("R2 opens under amended constitution");

        let DomainEvent::RoundOpened(round2) = &r2[0] else {
            panic!("expected RoundOpened")
        };
        assert_eq!(round.policy_slice.constitution, seed);
        assert_eq!(round2.policy_slice.constitution, amended);
        assert_eq!(
            round.policy_slice.interpret(&ctx()),
            interpret(&seed, &ctx())
        );
    }
}
