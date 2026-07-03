mod artifact_golden_support;

#[test]
fn artifact_imported_reference_golden_replays_byte_for_byte() {
    artifact_golden_support::assert_artifact_imported_golden_replays()
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn artifact_version_created_reference_golden_replays_byte_for_byte() {
    artifact_golden_support::assert_artifact_version_created_golden_replays()
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn artifact_imported_mutant_encoder_fails_golden_vectors() {
    artifact_golden_support::assert_artifact_imported_mutant_is_rejected()
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn artifact_version_created_mutant_encoder_fails_golden_vectors() {
    artifact_golden_support::assert_artifact_version_created_mutant_is_rejected()
        .unwrap_or_else(|e| panic!("{e}"));
}
