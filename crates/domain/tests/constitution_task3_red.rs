use ideapot_domain::{
    constitution_self_check, constitution_version, default_constitution_0,
    fold_constitution_from_genesis, temporal_firewall_allows, verify_descent, BreakKind,
    Constitution, ConstitutionAmended, ConstitutionGenesis, DescentCheck, DescentVerificationInput,
    GroundingFormula, SelfCheck, VerifiedGenesis, VoteBudgetPolicy, WeightFormula, REDUCER_VERSION,
};
use ideapot_kernel::canonical::Hash;
use ideapot_kernel::Decimal;

const TEST_PUBLIC_KEY: [u8; 32] = [0x37; 32];
const TEST_SIGNATURE: [u8; 64] = [0x53; 64];

#[test]
fn story_2_3_task_3_fold_accepts_empty_slice_for_existing_self_check_callers() {
    let folded = fold_constitution_from_genesis(&[]);
    let seed = default_constitution_0();

    assert_eq!(folded, seed);
    assert_eq!(
        constitution_self_check(&folded, constitution_version(&seed)),
        SelfCheck::Match,
        "existing folded==pinned callers must migrate to an explicit empty amendment slice"
    );
}

#[test]
fn story_2_3_task_3_fold_of_seed_derived_chain_returns_last_post_image() {
    let (amendments, expected_last) = clean_three_amendment_chain();

    let folded = fold_constitution_from_genesis(&amendments);

    assert_eq!(folded, expected_last);
    assert_eq!(
        constitution_self_check(&folded, constitution_version(&expected_last)),
        SelfCheck::Match,
        "folded output must hash to the final amendment post-image, not the seed or an intermediate image"
    );
}

#[test]
fn story_2_3_task_3_verify_descent_accepts_clean_seed_derived_chain() {
    let genesis = verified_reference_genesis();
    let (amendments, _) = clean_three_amendment_chain();

    assert_eq!(
        verify_descent(&genesis, &amendments, descent_input()),
        DescentCheck::Valid
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_stored_hash_mismatch_for_wrong_genesis_hash() {
    let mut genesis = reference_genesis_event();
    genesis.constitution_hash = sentinel_hash(0xA5);
    let genesis = VerifiedGenesis::from_verified(genesis);
    let (amendments, _) = clean_two_amendment_chain();

    assert_broken(
        verify_descent(&genesis, &amendments, descent_input()),
        BreakKind::StoredHashMismatch,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_stored_hash_mismatch_for_wrong_amendment_hash() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let amended = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let mut amendment = amendment_from_parent(&seed, amended);
    amendment.new_constitution_hash = sentinel_hash(0xB6);

    assert_broken(
        verify_descent(&genesis, &[amendment], descent_input()),
        BreakKind::StoredHashMismatch,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_parent_mismatch_for_non_descending_parent() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let amended = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let mut amendment = amendment_from_parent(&seed, amended);
    amendment.parent_constitution_hash = sentinel_hash(0xC7);

    assert_broken(
        verify_descent(&genesis, &[amendment], descent_input()),
        BreakKind::ParentMismatch,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_contested_parent_for_two_children_of_same_parent() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let first_child = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let second_child = with_grounding_strength(seed.clone(), Decimal::new(6, 1));
    let amendments = vec![
        amendment_from_parent(&seed, first_child),
        amendment_from_parent(&seed, second_child),
    ];

    assert_broken(
        verify_descent(&genesis, &amendments, descent_input()),
        BreakKind::ContestedParent,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_contested_parent_for_duplicate_reaffirmation() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let child = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let amendment = amendment_from_parent(&seed, child);
    let amendments = vec![amendment.clone(), amendment];

    assert_broken(
        verify_descent(&genesis, &amendments, descent_input()),
        BreakKind::ContestedParent,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_self_ratification_for_parent_equal_new_hash() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let seed_hash = constitution_version(&seed);
    let amendment = ConstitutionAmended {
        parent_constitution_hash: seed_hash,
        new_constitution_hash: seed_hash,
        constitution: seed,
        min_reducer_version: REDUCER_VERSION,
    };

    assert_broken(
        verify_descent(&genesis, &[amendment], descent_input()),
        BreakKind::SelfRatification,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_reports_self_ratification_for_same_or_past_round() {
    let genesis = verified_reference_genesis();
    let (amendments, _) = clean_two_amendment_chain();

    assert_broken(
        verify_descent(
            &genesis,
            &amendments,
            DescentVerificationInput::new(REDUCER_VERSION, 42, 42),
        ),
        BreakKind::SelfRatification,
    );
    assert_broken(
        verify_descent(
            &genesis,
            &amendments,
            DescentVerificationInput::new(REDUCER_VERSION, 42, 41),
        ),
        BreakKind::SelfRatification,
    );
}

#[test]
fn story_2_3_task_3_verify_descent_rejects_future_reducer_running_max() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let amended = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let mut amendment = amendment_from_parent(&seed, amended);
    amendment.min_reducer_version = REDUCER_VERSION + 1;

    assert_broken(
        verify_descent(&genesis, &[amendment], descent_input()),
        BreakKind::ReducerVersionTooNew,
    );
}

#[test]
fn story_2_3_task_3_parent_mismatch_is_not_masked_by_self_ratification() {
    let genesis = verified_reference_genesis();
    let seed = default_constitution_0();
    let amended = with_vote_budget(seed, Decimal::new(125, 0));
    let amended_hash = constitution_version(&amended);
    let amendment = ConstitutionAmended {
        parent_constitution_hash: amended_hash,
        new_constitution_hash: amended_hash,
        constitution: amended,
        min_reducer_version: REDUCER_VERSION,
    };

    assert_broken(
        verify_descent(&genesis, &[amendment], descent_input()),
        BreakKind::ParentMismatch,
    );
}

#[test]
fn story_2_3_task_3_temporal_firewall_rejects_self_deal_and_accepts_next_round() {
    let ratifying_round = 42;

    assert!(
        !temporal_firewall_allows(ratifying_round, ratifying_round),
        "a round must not ratify an amendment that applies to its own round"
    );
    assert!(
        temporal_firewall_allows(ratifying_round, ratifying_round + 1),
        "a round may ratify an amendment that applies to the next round"
    );
}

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

fn verified_reference_genesis() -> VerifiedGenesis {
    VerifiedGenesis::from_verified(reference_genesis_event())
}

fn descent_input() -> DescentVerificationInput {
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

fn clean_three_amendment_chain() -> (Vec<ConstitutionAmended>, Constitution) {
    let seed = default_constitution_0();
    let first = with_vote_budget(seed.clone(), Decimal::new(125, 0));
    let second = with_grounding_strength(first.clone(), Decimal::new(6, 1));
    let third = with_weight_evidence(second.clone(), Decimal::new(26, 2));
    let amendments = vec![
        amendment_from_parent(&seed, first.clone()),
        amendment_from_parent(&first, second.clone()),
        amendment_from_parent(&second, third.clone()),
    ];

    (amendments, third)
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

fn with_weight_evidence(mut constitution: Constitution, evidence_weight: Decimal) -> Constitution {
    let WeightFormula::LinearV1 { w_evidence, .. } = &mut constitution.weight_formula;
    *w_evidence = evidence_weight;
    constitution
}

fn sentinel_hash(byte: u8) -> Hash {
    Hash::from_bytes([byte; 32])
}
