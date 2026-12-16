//! Fail-closed CI gate registry.
//!
//! This module is a CI-only ledger inside the `xtask` build tool. It is the single
//! source of truth for every D29 / anti-vacuous gate across the project.
//!
//! Design contract:
//! - Data and check functions are pure and total (no `unwrap`/`panic` in check paths).
//! - Only `check_watermark_consistency()` performs I/O (reading `sprint-status.yaml`).
//! - Exhaustiveness is enforced at compile time by `_exhaustiveness_witness`: adding a
//!   `GateId` variant without an arm there is `E0004`.
//! - The `REGISTRY` enumerates every `GateId` exactly once.
//! - `COMPLETED_THROUGH_EPIC` is the source-level watermark; bump it by hand at epic
//!   closeout. `check_watermark_consistency()` reds if the sprint-status file disagrees.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// Macro that declares the `GateId` enum, a compile-time exhaustiveness witness,
/// and a canonical slice `ALL_GATE_IDS` from a single source of truth.
///
/// Adding a variant here automatically:
/// - creates the enum variant,
/// - adds the required witness arm (so a missing arm is `E0004`),
/// - and appends the variant to `ALL_GATE_IDS`.
///
/// This prevents the fail-open drift where the witness and the membership driver
/// could diverge.
macro_rules! gate_ids {
    ($($variant:ident),+ $(,)?) => {
        /// Single source of truth for every determinism / anti-vacuous gate in the project.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum GateId {
            $( $variant, )+
        }

        /// Compile-time exhaustiveness witness. Add a variant without an arm here and the
        /// build breaks with `E0004 non-exhaustive patterns`.
        #[allow(dead_code)]
        fn _exhaustiveness_witness(id: GateId) {
            match id {
                $( GateId::$variant => {}, )+
            }
        }

        /// Canonical list of every variant, generated from the same source as the enum.
        const ALL_GATE_IDS: &[GateId] = &[ $( GateId::$variant, )+ ];
    };
}

gate_ids! {
    // Epic 1 — implemented in 1.1a / 1.1b
    GuardALayering,
    GuardBWasmClean,
    ClippyDeterminism,
    DomainDepPurity,
    DomainNoFloat,
    LicenseHeaderNotice,
    GateRegistryMeta,
    // Epic 1 — pending / pre-seeded in 1.3a
    // LedgerPortConformance moved to Epic 3 (its two-pole mutant adapter depends on Pg infra that lands in 3.3).
    GoldenReplay,
    DropRebuildIdentical,
    PortClockRngIdDeterminism,
    PanicAdapter,
    SanitizerBypassMutant,
    A11yShellKeyflow,
    // Epic 2 — pending (incl. bootstrap obligation)
    FirstRealPortProvesMetaLoop,
    ConstitutionFoldedHashPinned,
    ConstitutionInterpreterDeterminism,
    ConstitutionAdmissibilityValidator,
    ConstitutionPolicyInputSourced,
    // Epic 3 — pending (incl. LedgerPortConformance, moved from Epic 1)
    DeliveryFaultSeamShared,
    LastEventIdGapFree,
    NotifyMissedRecovery,
    ConvergenceUnderLoss,
    EphemeralLeakCanary,
    EphemeralFrameNoCommit,
    WsPactConsumerContract,
    LedgerPortConformance,
    // Epic 4+
    LedgerScanNoSecret,
    RedactionCanary,
    ModelportProviderCassette,
    ClarificationPromotionEdge,
    FreezeBeforeAutonomy,
    // Epic 8
    StreamCheckpointSignature,
    LedgerVerificationPrefix,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateKind {
    CiGuard,
    Port,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateStatus {
    Pending,
    Implemented,
}

/// Evidence that a port's conformance suite is two-pole: real adapter → GREEN,
/// mutant adapter → RED, same invocation path, mutant differs only in
/// contract-relevant behavior.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MutationEvidence {
    pub two_pole_test: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SuiteRequirement {
    None,
    Suite(Option<MutationEvidence>),
}

#[derive(Clone, Copy, Debug)]
pub struct GateEntry {
    pub id: GateId,
    pub epic: u8,
    pub kind: GateKind,
    pub status: GateStatus,
    pub suite: SuiteRequirement,
}

/// CI-readable watermark: highest fully-shipped epic. Bumped by hand at epic
/// closeout. Epic 1 closed out 2026-07-03 (13/13 stories done);
/// `LedgerPortConformance` was moved to Epic 3 because its two-pole mutant
/// adapter depends on Pg SSI infrastructure that lands in Story 3.3.
pub const COMPLETED_THROUGH_EPIC: u8 = 2;

/// Source paths scanned for discoverable two-pole tests.
///
/// The discoverability check locates a `#[test]` function whose name matches the
/// `MutationEvidence::two_pole_test` string. A test that is renamed or deleted
/// therefore red CI, because the name can no longer be found in the source tree.
pub const TWO_POLE_TEST_SEARCH_PATHS: &[&str] = &[
    "xtask/tests",
    "xtask/src/gates",
    "crates/adapters/tests",
    "crates/application/tests",
    "crates/server/src/sse",
];

/// The single registry. One row per `GateId`, one per line, epic-ordered.
#[rustfmt::skip]
pub const REGISTRY: &[GateEntry] = &[
    // Epic 1 — implemented (1.1a + 1.1b)
    GateEntry { id: GateId::GuardALayering, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::GuardBWasmClean, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::ClippyDeterminism, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::DomainDepPurity, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::DomainNoFloat, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::LicenseHeaderNotice, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    GateEntry { id: GateId::GateRegistryMeta, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    // Epic 1 — pending
    GateEntry { id: GateId::GoldenReplay, epic: 1, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "golden_replay_two_pole_rejects_mutant_encoder" })) },
    GateEntry { id: GateId::DropRebuildIdentical, epic: 1, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "drop_rebuild_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::PortClockRngIdDeterminism, epic: 1, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "clock_rng_id_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::PanicAdapter, epic: 1, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "panic_adapter_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::SanitizerBypassMutant, epic: 1, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "sanitizer_bypass_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::A11yShellKeyflow, epic: 1, kind: GateKind::CiGuard, status: GateStatus::Implemented, suite: SuiteRequirement::None },
    // Epic 2 — pending
    GateEntry { id: GateId::FirstRealPortProvesMetaLoop, epic: 2, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_meta_loop_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::ConstitutionFoldedHashPinned, epic: 2, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_folded_pinned_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::ConstitutionInterpreterDeterminism, epic: 2, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_interpreter_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::ConstitutionAdmissibilityValidator, epic: 2, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_admissibility_two_pole_rejects_mutant" })) },
    GateEntry { id: GateId::ConstitutionPolicyInputSourced, epic: 2, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_policy_input_sourced_two_pole_rejects_mutant" })) },
    // Epic 3+
    GateEntry { id: GateId::DeliveryFaultSeamShared, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "delivery_fault_seam_shared_two_pole_records_real_fault_port_drops" })) },
    GateEntry { id: GateId::LastEventIdGapFree, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "last_event_id_gap_free_two_pole_rejects_skipped_committed_event" })) },
    GateEntry { id: GateId::NotifyMissedRecovery, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "notify_missed_recovery_two_pole_reconciles_store_truth_not_doorbell_cursor" })) },
    GateEntry { id: GateId::ConvergenceUnderLoss, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "convergence_under_loss_two_pole_rejects_an_omitted_replay_event" })) },
    GateEntry { id: GateId::EphemeralLeakCanary, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "ephemeral_leak_canary_rejects_presence_to_domain_event_conversion" })) },
    GateEntry { id: GateId::EphemeralFrameNoCommit, epic: 3, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "ephemeral_frame_no_commit_structural_gate_has_durable_positive_control" })) },
    GateEntry { id: GateId::LedgerPortConformance, epic: 3, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::WsPactConsumerContract, epic: 3, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::LedgerScanNoSecret, epic: 4, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::RedactionCanary, epic: 5, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::ModelportProviderCassette, epic: 5, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::ClarificationPromotionEdge, epic: 6, kind: GateKind::Port, status: GateStatus::Pending, suite: SuiteRequirement::Suite(None) },
    GateEntry { id: GateId::FreezeBeforeAutonomy, epic: 8, kind: GateKind::CiGuard, status: GateStatus::Pending, suite: SuiteRequirement::None },
    GateEntry { id: GateId::StreamCheckpointSignature, epic: 8, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "checkpoint_signature_two_pole_rejects_changed_tail" })) },
    GateEntry { id: GateId::LedgerVerificationPrefix, epic: 8, kind: GateKind::Port, status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "ledger_verification_two_pole_rejects_recomputed_prefix" })) },
];

/// A registry consistency failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateViolation {
    MissingEntry(GateId),
    DuplicateEntry(GateId),
    PendingPastEpic {
        id: GateId,
        epic: u8,
        watermark: u8,
    },
    MissingSuite(GateId),
    UndiscoverableTest {
        id: GateId,
        test: &'static str,
    },
    WatermarkMismatch {
        sprint_status: u8,
        const_watermark: u8,
    },
    UnparseableSprintStatus,
}

/// Check that `REGISTRY` contains exactly one entry per `GateId` variant.
///
/// The variant list is generated from the same `gate_ids!` invocation that
/// defines the enum and its exhaustiveness witness, so a new variant cannot be
/// added to the compiler's type system without also being iterated here.
pub fn check_membership() -> Result<(), Vec<GateViolation>> {
    check_membership_in(REGISTRY)
}

/// Fixture-bound membership check.
pub fn check_membership_in(entries: &[GateEntry]) -> Result<(), Vec<GateViolation>> {
    use std::collections::HashMap;
    let mut counts: HashMap<GateId, usize> = HashMap::new();
    for entry in entries {
        *counts.entry(entry.id).or_insert(0) += 1;
    }
    let mut violations = Vec::new();
    for &id in ALL_GATE_IDS {
        match counts.get(&id).copied().unwrap_or(0) {
            0 => violations.push(GateViolation::MissingEntry(id)),
            1 => {}
            _ => violations.push(GateViolation::DuplicateEntry(id)),
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Check that every epic up to and including `completed_through` is fully
/// implemented and (for ports) carries mutation evidence.
pub fn check_epic_complete(completed_through: u8) -> Result<(), Vec<GateViolation>> {
    check_epic_complete_in(REGISTRY, completed_through)
}

/// Fixture-bound epic-completeness check.
pub fn check_epic_complete_in(
    entries: &[GateEntry],
    completed_through: u8,
) -> Result<(), Vec<GateViolation>> {
    let mut violations = Vec::new();
    for entry in entries {
        if entry.epic > completed_through {
            continue;
        }
        if entry.status != GateStatus::Implemented {
            violations.push(GateViolation::PendingPastEpic {
                id: entry.id,
                epic: entry.epic,
                watermark: completed_through,
            });
            continue;
        }
        if entry.kind == GateKind::Port {
            match entry.suite {
                SuiteRequirement::Suite(Some(_)) => {}
                _ => violations.push(GateViolation::MissingSuite(entry.id)),
            }
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Check that every implemented `Port` row carries discoverable two-pole
/// mutation evidence.
///
/// Discoverability is proven by locating the `two_pole_test` name as a
/// `#[test]` function in the source tree. This binds the evidence to a real
/// test symbol and prevents silent decay: renaming or deleting the test removes
/// the source match and turns CI red.
pub fn check_port_mutation_evidence() -> Result<(), Vec<GateViolation>> {
    check_port_mutation_evidence_in(REGISTRY)
}

/// Fixture-bound mutation-evidence check.
pub fn check_port_mutation_evidence_in(entries: &[GateEntry]) -> Result<(), Vec<GateViolation>> {
    let discoverable = load_two_pole_test_names();
    let mut violations = Vec::new();
    for entry in entries {
        if entry.kind != GateKind::Port || entry.status != GateStatus::Implemented {
            continue;
        }
        match entry.suite {
            SuiteRequirement::Suite(Some(evidence)) => {
                let key = evidence.two_pole_test.to_owned();
                if !discoverable.contains(&key) {
                    violations.push(GateViolation::UndiscoverableTest {
                        id: entry.id,
                        test: evidence.two_pole_test,
                    });
                }
            }
            _ => violations.push(GateViolation::MissingSuite(entry.id)),
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Scan the configured source paths for default-on `#[test] fn <name>()`
/// functions. Attribute blocks containing `#[cfg(...)]` or `#[ignore]` are not discoverable.
fn load_two_pole_test_names() -> HashSet<String> {
    let mut names = HashSet::new();
    for &dir in TWO_POLE_TEST_SEARCH_PATHS {
        let path = Path::new(dir);
        if !path.exists() {
            continue;
        }
        walk_test_files(path, &mut names);
    }
    names
}

fn walk_test_files(path: &Path, names: &mut HashSet<String>) {
    if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("rs") {
        scan_test_names(path, names);
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        walk_test_files(&entry.path(), names);
    }
}

fn scan_test_names(path: &Path, names: &mut HashSet<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut attr_block: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("#[") {
            attr_block.push(trimmed.to_owned());
            continue;
        }
        // One-line `#[test] fn foo() {}` — the attribute and fn share a line.
        if let Some(after_attrs) = trimmed.strip_prefix("#") {
            if after_attrs.contains("#[test]") {
                // Not supported: one-line multi-attribute forms are rare; fall through.
            }
            attr_block.clear();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("fn ") {
            let has_test = attr_block.iter().any(|attr| attr == "#[test]");
            let gated_or_ignored = attr_block.iter().any(|attr| {
                attr.starts_with("#[cfg(")
                    || attr.starts_with("#[cfg_attr(")
                    || attr.contains("ignore")
            });
            if has_test && !gated_or_ignored {
                let name: String = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '(')
                    .collect();
                if !name.is_empty() {
                    names.insert(name);
                }
            }
        }
        // Blank or comment lines between #[test] and fn should *not* clear the
        // attribute block — the attribute still applies to the next fn.
        if !trimmed.is_empty() && !trimmed.starts_with("//") {
            attr_block.clear();
        }
    }
}

/// Check that `COMPLETED_THROUGH_EPIC` agrees with the highest `epic-N: done`
/// entry in `sprint-status.yaml`.
pub fn check_watermark_consistency() -> Result<(), GateViolation> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Some(repo_root) = manifest_dir.parent() else {
        return Err(GateViolation::UnparseableSprintStatus);
    };
    let path = repo_root
        .join("_bmad-output")
        .join("implementation-artifacts")
        .join("sprint-status.yaml");
    let text = fs::read_to_string(&path).map_err(|_| GateViolation::UnparseableSprintStatus)?;
    check_watermark_consistency_from(&text, COMPLETED_THROUGH_EPIC)
}

/// Fixture-bound watermark consistency check.
///
/// Only `epic-N: done` lines that appear after the `development_status:` section
/// header contribute to the watermark. Lines before the section are ignored, so
/// future YAML sections cannot spoof the watermark.
pub fn check_watermark_consistency_from(text: &str, expected: u8) -> Result<(), GateViolation> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.trim_start().starts_with("development_status:"))
    else {
        return Err(GateViolation::UnparseableSprintStatus);
    };
    let mut highest: u8 = 0;
    for line in lines.iter().skip(start + 1) {
        let trimmed = line.trim();
        // End the block on a non-indented top-level key.
        if !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && !line.starts_with(|c: char| c.is_whitespace())
        {
            break;
        }
        let Some(rest) = trimmed.strip_prefix("epic-") else {
            continue;
        };
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        let num = digits
            .parse::<u8>()
            .map_err(|_| GateViolation::UnparseableSprintStatus)?;
        let after_digits = &rest[digits.len()..];
        let after_colon = after_digits
            .strip_prefix(':')
            .unwrap_or(after_digits)
            .trim_start();
        if !after_colon.starts_with("done") {
            continue;
        }
        let tail = &after_colon[4..];
        if tail.is_empty() || tail.starts_with(|c: char| c.is_whitespace()) || tail.starts_with('#')
        {
            highest = highest.max(num);
        }
    }
    if highest == expected {
        Ok(())
    } else {
        Err(GateViolation::WatermarkMismatch {
            sprint_status: highest,
            const_watermark: expected,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A single planted entry as a one-element fixture registry.
    fn fixture(
        epic: u8,
        kind: GateKind,
        status: GateStatus,
        suite: SuiteRequirement,
    ) -> Vec<GateEntry> {
        vec![GateEntry {
            id: GateId::GuardALayering,
            epic,
            kind,
            status,
            suite,
        }]
    }

    #[test]
    fn b_u1_membership_clean_registry_passes() {
        assert!(
            check_membership().is_ok(),
            "every GateId variant must have exactly one REGISTRY entry"
        );
        assert!(!REGISTRY.is_empty(), "REGISTRY must enumerate every gate");
    }

    #[test]
    fn b_u1b_membership_reds_when_a_variant_is_unregistered() {
        let stripped = fixture(
            1,
            GateKind::CiGuard,
            GateStatus::Implemented,
            SuiteRequirement::None,
        );
        assert!(
            check_membership_in(&stripped).is_err(),
            "membership must RED when the compiler knows a GateId that REGISTRY omits"
        );
    }

    #[test]
    fn b_u3_epic_complete_is_green_at_current_watermark() {
        // The watermark pins the highest fully-shipped epic. Each epic closeout
        // is a deliberate ceremony: bump the const, update this pin, and the
        // assertion proves every registry entry at or under the watermark is
        // Implemented with two-pole evidence where required.
        assert_eq!(
            COMPLETED_THROUGH_EPIC, 2,
            "watermark must match the highest fully-shipped epic; bump at closeout"
        );
        assert!(
            check_epic_complete(COMPLETED_THROUGH_EPIC).is_ok(),
            "every registry entry at or under the watermark must be Implemented (Ports need Suite(Some))"
        );
    }

    #[test]
    fn b_u4_epic_complete_reds_on_pending_within_watermark() {
        let bad = fixture(
            1,
            GateKind::CiGuard,
            GateStatus::Pending,
            SuiteRequirement::None,
        );
        assert!(
            check_epic_complete_in(&bad, 1).is_err(),
            "an entry still Pending at/under the watermark must turn CI red"
        );
    }

    #[test]
    fn b_u5_epic_complete_reds_on_implemented_port_without_suite() {
        let bad = fixture(
            1,
            GateKind::Port,
            GateStatus::Implemented,
            SuiteRequirement::Suite(None),
        );
        assert!(
            check_epic_complete_in(&bad, 1).is_err(),
            "an Implemented Port with no suite must RED epic-completeness"
        );
    }

    #[test]
    fn b_u6_port_mutation_evidence_reds_on_implemented_port_with_no_suite() {
        let dummy_port = fixture(
            2,
            GateKind::Port,
            GateStatus::Implemented,
            SuiteRequirement::Suite(None),
        );
        assert!(
            check_port_mutation_evidence_in(&dummy_port).is_err(),
            "Implemented Port with Suite(None) is the canonical vacuous gate — must RED"
        );
    }

    #[test]
    fn b_u7_port_mutation_evidence_allows_pending_port_without_suite() {
        let pending_port = fixture(
            2,
            GateKind::Port,
            GateStatus::Pending,
            SuiteRequirement::Suite(None),
        );
        assert!(
            check_port_mutation_evidence_in(&pending_port).is_ok(),
            "a Pending Port may carry Suite(None); evidence is owed only when Implemented"
        );
    }

    #[test]
    fn b_u8_port_mutation_evidence_reds_when_named_test_is_undiscoverable() {
        let bogus = fixture(
            2,
            GateKind::Port,
            GateStatus::Implemented,
            SuiteRequirement::Suite(Some(MutationEvidence {
                two_pole_test: "this_test_definitely_does_not_exist_anywhere",
            })),
        );
        assert!(
            check_port_mutation_evidence_in(&bogus).is_err(),
            "a named two_pole_test that cannot be discovered must RED"
        );
    }

    #[test]
    fn b_u8b_scan_test_names_ignores_cfg_gated_tests() {
        let path = std::env::temp_dir().join("ideapot-gated-two-pole-test.rs");
        std::fs::write(
            &path,
            "#[cfg(feature = \"atdd_red\")]\n#[test]\nfn gated_two_pole() {}\n#[test]\nfn default_on_two_pole() {}\n",
        )
        .unwrap_or_else(|e| panic!("failed to write scanner fixture: {e}"));
        let mut names = HashSet::new();
        scan_test_names(&path, &mut names);
        assert!(
            !names.contains("gated_two_pole"),
            "feature-gated tests must not satisfy mutation-evidence discoverability"
        );
        assert!(
            names.contains("default_on_two_pole"),
            "default-on tests must remain discoverable"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn b_u8c_scan_test_names_ignores_ignored_tests() {
        let path = std::env::temp_dir().join("ideapot-ignored-two-pole-test.rs");
        std::fs::write(&path, "#[ignore]\n#[test]\nfn ignored_two_pole() {}\n")
            .unwrap_or_else(|e| panic!("failed to write scanner fixture: {e}"));
        let mut names = HashSet::new();
        scan_test_names(&path, &mut names);
        assert!(
            !names.contains("ignored_two_pole"),
            "ignored tests must not satisfy mutation-evidence discoverability"
        );
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn b_i1_watermark_consistency_matches_real_sprint_status() {
        assert!(
            check_watermark_consistency().is_ok(),
            "COMPLETED_THROUGH_EPIC must equal the highest `epic-N: done` in sprint-status.yaml"
        );
    }

    #[test]
    fn b_i2_watermark_consistency_reds_on_drift() {
        let sprint = "development_status:
  epic-1: done
  epic-2: done
  epic-3: in-progress
";
        assert!(
            check_watermark_consistency_from(sprint, 0).is_err(),
            "highest done-epoch (2) != const (0) must RED"
        );
        assert!(
            check_watermark_consistency_from("development_status:\n  epic-1: done\n", 3).is_err(),
            "const (3) ahead of highest done-epoch (1) must RED"
        );
    }

    #[test]
    fn b_i3_watermark_consistency_reds_on_unparseable_input() {
        assert!(
            check_watermark_consistency_from("", 0).is_err(),
            "empty sprint-status must RED (fail-closed)"
        );
        assert!(
            check_watermark_consistency_from("not: valid: structure: %%%", 0).is_err(),
            "unparseable sprint-status must RED (fail-closed)"
        );
    }

    #[test]
    fn b_i4_realtime_invariants_have_distinct_implemented_gate_rows() {
        let realtime_ids = [
            GateId::LastEventIdGapFree,
            GateId::NotifyMissedRecovery,
            GateId::ConvergenceUnderLoss,
        ];
        let distinct: HashSet<GateId> = realtime_ids.into_iter().collect();
        assert_eq!(
            distinct.len(),
            3,
            "realtime invariants must not share a gate row"
        );

        for id in realtime_ids
            .into_iter()
            .chain([GateId::DeliveryFaultSeamShared])
        {
            let entry = REGISTRY
                .iter()
                .find(|entry| entry.id == id)
                .unwrap_or_else(|| panic!("missing realtime gate row: {id:?}"));
            assert_eq!(entry.epic, 3);
            assert_eq!(entry.status, GateStatus::Implemented);
            assert!(matches!(
                entry.suite,
                SuiteRequirement::Suite(Some(MutationEvidence { .. }))
            ));
        }
        assert_eq!(COMPLETED_THROUGH_EPIC, 2);
    }
}
