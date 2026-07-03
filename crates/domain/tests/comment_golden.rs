mod comment_golden_support;

#[test]
fn comment_anchored_reference_golden_replays_byte_for_byte() {
    comment_golden_support::assert_comment_anchored_golden_replays()
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn comment_anchored_mutant_encoder_fails_golden_vectors() {
    comment_golden_support::assert_comment_anchored_mutant_is_rejected()
        .unwrap_or_else(|e| panic!("{e}"));
}
