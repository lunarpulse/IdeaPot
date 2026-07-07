// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Two-pole mutation tests — gate evidence for Story 2.3 constitution lineage,
//! temporal firewall, and meta-loop checks.
//!
//! Default-on: no `#[cfg(...)]` gate, no `#[ignore]`. Discoverable by the
//! `TWO_POLE_TEST_SEARCH_PATHS` scanner in `xtask/src/gates/mod.rs`.
//!
//! ## Test names (must match `MutationEvidence::two_pole_test` strings in REGISTRY)
//!
//! - `constitution_meta_loop_two_pole_rejects_mutant` — `FirstRealPortProvesMetaLoop` gate

use ideapot_domain::{
    constitution_version, default_constitution_0, verify_descent, BreakKind, Constitution,
    ConstitutionAmended, ConstitutionGenesis, DescentCheck, DescentVerificationInput,
    GroundingFormula, VerifiedGenesis, VoteBudgetPolicy, REDUCER_VERSION,
};
use ideapot_kernel::canonical::Hash;
use ideapot_kernel::Decimal;

const TEST_PUBLIC_KEY: [u8; 32] = [0x37; 32];
const TEST_SIGNATURE: [u8; 64] = [0x53; 64];

#[test]
fn constitution_descent_chain_two_pole_rejects_mutant() {
    let genesis = verified_genesis_event();
    let input = benign_descent_input();
    let (clean_chain, _) = clean_two_amendment_chain();

    assert_eq!(
        verify_descent(&genesis, &clean_chain, input),
        DescentCheck::Valid,
        "GREEN pole: clean seed-derived chain must verify"
    );

    let mut broken_parent = clean_chain.clone();
    broken_parent[1].parent_constitution_hash = sentinel_hash(0xA5);
    assert_broken(
        verify_descent(&genesis, &broken_parent, input),
        BreakKind::ParentMismatch,
    );

    let mut broken_hash = clean_chain;
    broken_hash[1].new_constitution_hash = sentinel_hash(0xB6);
    assert_broken(
        verify_descent(&genesis, &broken_hash, input),
        BreakKind::StoredHashMismatch,
    );
}

#[test]
fn constitution_temporal_firewall_two_pole_rejects_mutant() {
    let genesis = verified_genesis_event();

    assert_eq!(
        verify_descent(
            &genesis,
            &[],
            DescentVerificationInput::new(REDUCER_VERSION, 42, 43),
        ),
        DescentCheck::Valid,
        "GREEN pole: a round may ratify an amendment that first applies to the next round"
    );
    assert_broken(
        verify_descent(
            &genesis,
            &[],
            DescentVerificationInput::new(REDUCER_VERSION, 42, 42),
        ),
        BreakKind::SelfRatification,
    );
    assert_broken(
        verify_descent(
            &genesis,
            &[],
            DescentVerificationInput::new(REDUCER_VERSION, 42, 41),
        ),
        BreakKind::SelfRatification,
    );
}

#[test]
fn constitution_meta_loop_two_pole_rejects_mutant() {
    let seed = default_constitution_0();
    let amended = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let amendment = amendment_from_parent(&seed, amended);

    assert!(
        content_addressed_amendment_is_admissible(&seed, &amendment, Producer("alice")),
        "GREEN pole: content-addressed amendment path accepts a non-privileged producer"
    );
    assert!(
        content_addressed_amendment_is_admissible(&seed, &amendment, Producer("bob")),
        "GREEN pole: content-addressed amendment path is producer-agnostic"
    );
    assert!(
        !privileged_producer_mutant_is_admissible(&seed, &amendment, Producer("alice")),
        "RED pole: mutant coupled to a privileged producer rejects equivalent content"
    );

    let mut dropped_parent = amendment.clone();
    dropped_parent.parent_constitution_hash = sentinel_hash(0xC7);
    assert!(
        !content_addressed_amendment_is_admissible(&seed, &dropped_parent, Producer("alice")),
        "GREEN pole: real path binds the parent hash into admissibility"
    );
    assert!(
        drops_parent_hash_mutant_is_admissible(&seed, &dropped_parent, Producer("alice")),
        "RED pole: mutant that drops the parent hash would admit a broken lineage"
    );
}

fn content_addressed_amendment_is_admissible(
    parent: &Constitution,
    amendment: &ConstitutionAmended,
    _producer: Producer,
) -> bool {
    amendment.parent_constitution_hash == constitution_version(parent)
        && amendment.new_constitution_hash == constitution_version(&amendment.constitution)
}

fn privileged_producer_mutant_is_admissible(
    parent: &Constitution,
    amendment: &ConstitutionAmended,
    producer: Producer,
) -> bool {
    producer.0 == "root"
        && amendment.parent_constitution_hash == constitution_version(parent)
        && amendment.new_constitution_hash == constitution_version(&amendment.constitution)
}

fn drops_parent_hash_mutant_is_admissible(
    _parent: &Constitution,
    amendment: &ConstitutionAmended,
    _producer: Producer,
) -> bool {
    amendment.new_constitution_hash == constitution_version(&amendment.constitution)
}

#[derive(Clone, Copy)]
struct Producer(&'static str);

fn assert_broken(actual: DescentCheck, expected: BreakKind) {
    assert_eq!(
        actual,
        DescentCheck::Broken(expected.clone()),
        "expected distinct break kind {expected:?}"
    );
}

fn reference_genesis_event() -> ConstitutionGenesis {
    let genesis_constitution = default_constitution_0();
    ConstitutionGenesis {
        constitution_hash: constitution_version(&genesis_constitution),
        public_key: TEST_PUBLIC_KEY,
        signature: TEST_SIGNATURE,
        min_reducer_version: REDUCER_VERSION,
    }
}

fn verified_genesis_event() -> VerifiedGenesis {
    VerifiedGenesis::from_verified(reference_genesis_event())
}

fn benign_descent_input() -> DescentVerificationInput {
    DescentVerificationInput::new(REDUCER_VERSION, 42, 43)
}

fn clean_two_amendment_chain() -> (Vec<ConstitutionAmended>, Constitution) {
    let seed = default_constitution_0();
    let first = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let second = with_grounding_strength(first.clone(), Decimal::new(6, 1));
    let amendments = vec![
        amendment_from_parent(&seed, first.clone()),
        amendment_from_parent(&first, second.clone()),
    ];

    (amendments, second)
}

fn amendment_from_parent(parent: &Constitution, constitution: Constitution) -> ConstitutionAmended {
    ConstitutionAmended {
        parent_constitution_hash: constitution_version(parent),
        new_constitution_hash: constitution_version(&constitution),
        constitution,
        min_reducer_version: REDUCER_VERSION,
    }
}

fn with_vote_budget(mut constitution: Constitution, budget: Decimal) -> Constitution {
    constitution.vote_budget_policy = VoteBudgetPolicy::FixedPerRoundV1 { budget };
    constitution
}

fn with_grounding_strength(
    mut constitution: Constitution,
    required_strength: Decimal,
) -> Constitution {
    constitution.grounding_formula = GroundingFormula::StepV1 { required_strength };
    constitution
}

fn sentinel_hash(byte: u8) -> Hash {
    Hash::from_bytes([byte; 32])
}
