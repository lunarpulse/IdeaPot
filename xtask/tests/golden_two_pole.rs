#[path = "../../crates/domain/tests/golden_support.rs"]
mod golden_support;

#[test]
fn golden_replay_two_pole_rejects_mutant_encoder() {
    golden_support::assert_comment_added_golden_replays()
        .unwrap_or_else(|e| panic!("real encoder must replay goldens: {e}"));
    golden_support::assert_comment_added_mutant_is_rejected()
        .unwrap_or_else(|e| panic!("mutant encoder must red goldens: {e}"));
}
