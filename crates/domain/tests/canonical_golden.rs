mod golden_support;

#[test]
fn comment_added_reference_golden_replays_byte_for_byte() {
    golden_support::assert_comment_added_golden_replays().unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn comment_added_mutant_encoder_fails_golden_vectors() {
    golden_support::assert_comment_added_mutant_is_rejected().unwrap_or_else(|e| panic!("{e}"));
}
