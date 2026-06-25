---
stepsCompleted:
  - step-01-preflight-and-context
  - step-02-generation-mode
  - step-03-test-strategy
  - step-04c-aggregate
  - step-05-validate-and-complete
lastStep: step-05-validate-and-complete
lastSaved: '2026-06-25'
storyId: '1.1b'
storyKey: '1-1b-fail-closed-ci-gate-registry'
storyFile: _bmad-output/implementation-artifacts/1-1b-fail-closed-ci-gate-registry.md
atddChecklistPath: _bmad-output/test-artifacts/atdd-checklist-1-1b-fail-closed-ci-gate-registry.md
generatedTestFiles:
  - xtask/tests/atdd_red_gate_registry.rs
inputDocuments:
  - _bmad-output/implementation-artifacts/1-1b-fail-closed-ci-gate-registry.md
  - _bmad-output/implementation-artifacts/sprint-status.yaml
  - _bmad-output/test-artifacts/test-design-qa.md
  - xtask/src/main.rs
  - xtask/Cargo.toml
  - .github/workflows/determinism.yml
detectedStack: backend
generationMode: ai-generation (sequential)
tddPhase: RED
---

# ATDD Checklist: Story 1.1b — Fail-closed CI gate registry

> **Stack:** backend (Rust). No E2E/UI level (per test-strategy backend rule).
> **TDD phase:** 🔴 RED — scaffolds assert expected behavior against the not-yet-built
> `xtask::gates` API. They are feature-gated so the existing green tree is untouched.
> **Priority:** P1 (≥95% must-pass) per `sprint-status.yaml#atdd_required`.

---

## 1. Red-phase artifacts generated

| Artifact | Path | Role |
|---|---|---|
| Correctness scaffolds | `xtask/tests/atdd_red_gate_registry.rs` | 11 `#[test]`s, gated behind `--features atdd_red` |
| Feature flag | `xtask/Cargo.toml` `[features] atdd_red = []` | keeps default `cargo test --workspace` green |
| Positive-control template | *this checklist, §5* | inverted `pc_*` for `cargo xtask verify` (NOT compiled tests) |

**Why the split:** the *correctness* checks may be ordinary `#[test]`s; the *positive
controls* must NOT be — a `#[cfg(test)]` test can be `#[ignore]`d or deleted to silently
neuter a gate. The controls therefore live in `cmd_verify` (a binary has no `#[ignore]`)
and are backstopped by `run_meta_guard` string-grep. _[story Task 5; preflight (Amelia+Winston)]_

### Red-state proof (verified 2026-06-25)
- `cargo test -p xtask --no-run` (feature **off**) → **compiles clean** (empty test binary) → existing tree stays green.
- `cargo test -p xtask --features atdd_red --no-run` (feature **on**) → **`E0433` RED** (`xtask::gates` unresolved) — the intended red phase.

---

## 2. Acceptance-criteria → scenario → test traceability

| Scenario | AC | Level | Test (`atdd_red_gate_registry.rs`) | Red mechanism | TestDesign |
|---|---|---|---|---|---|
| **B-U1** membership: every `GateId` ↔ exactly one `REGISTRY` row | AC2 | Unit | `b_u1_membership_clean_registry_passes` | `check_membership()` Err until seeded + non-empty REGISTRY | P1-B03 |
| **B-U1b** unregistered known variant REDS | AC2 | Unit | `b_u1b_membership_reds_when_a_variant_is_unregistered` | stripped fixture → Err | P1-B03 |
| **B-U2** exhaustiveness witness | AC2 | **Compile** | *(no `#[test]` — `E0004` hard break)* | forgotten variant = build break | — |
| **B-U3** epic-complete DORMANT at watermark 0 | AC1 | Unit | `b_u3_epic_complete_is_dormant_at_watermark_zero` | proves vacuous-green logic | R-14 |
| **B-U4** REDS on `Pending` ≤ watermark | AC1 | Unit | `b_u4_epic_complete_reds_on_pending_within_watermark` | fixture → Err | R-14 |
| **B-U5** REDS on `Implemented` Port w/ `Suite(None)` | AC1 | Unit | `b_u5_epic_complete_reds_on_implemented_port_without_suite` | fixture → Err | P1-B02 |
| **B-U6** dummy port no-suite REDS meta-gate | AC2 | Unit | `b_u6_port_mutation_evidence_reds_on_implemented_port_with_no_suite` | fixture → Err | P1-B02 |
| **B-U7** `Pending` Port no-suite ALLOWED | AC2 | Unit | `b_u7_port_mutation_evidence_allows_pending_port_without_suite` | fixture → Ok | P1-B01 |
| **B-U8** undiscoverable `two_pole_test` REDS | AC2 | Unit | `b_u8_port_mutation_evidence_reds_when_named_test_is_undiscoverable` | fixture → Err | P1-B02 |
| **B-I1** watermark matches real `sprint-status.yaml` | AC1 | Integration | `b_i1_watermark_consistency_matches_real_sprint_status` | real-file smoke | R-14 |
| **B-I2** watermark REDS on drift | AC1 | Unit(pure) | `b_i2_watermark_consistency_reds_on_drift` | fixture string → Err | R-14 |
| **B-I3** watermark REDS on missing/unparseable | AC1 | Unit(pure) | `b_i3_watermark_consistency_reds_on_unparseable_input` | fail-closed → Err | R-14 |
| **B-PC1** epic-completeness inverted control | AC1 | Binary | *§5 template* `pc_epic_complete()` | planted `pending` ≤ watermark | epics:362 |
| **B-PC2** watermark-consistency inverted control | AC1 | Binary | *§5 template* `pc_watermark_consistency()` | planted drift string | epics:362 |
| **B-PC3** port-mutation inverted control | AC2 | Binary | *§5 template* `pc_port_mutation_evidence()` | dummy port, no suite | epics:366 |
| **B-PC4** membership inverted control | AC2 | Binary | *§5 template* `pc_membership()` | declared-but-absent variant | epics:366 |

**Coverage:** AC1 → B-U3/4/5, B-I1/2/3, B-PC1/2 · AC2 → B-U1/1b/2/6/7/8, B-PC3/4. Both ACs fully traced.

---

## 3. Testability contract (build the checks so the scaffolds compile)

The scaffolds assume the registry exposes **both** REGISTRY-bound public checks and
fixture-bound internal variants (so controls/tests plant bad data without mutating the
real `REGISTRY`/const — pure, no I/O):

```text
check_membership()             -> Result<(), Vec<GateViolation>>   // wraps _in(REGISTRY)
check_epic_complete(u8)        -> Result<(), Vec<GateViolation>>   // wraps _in(REGISTRY, u8)
check_port_mutation_evidence() -> Result<(), Vec<GateViolation>>   // wraps _in(REGISTRY)
check_watermark_consistency()  -> Result<(), GateViolation>        // reads sprint-status.yaml, then _from(contents, COMPLETED_THROUGH_EPIC)

check_membership_in(&[GateEntry])              -> Result<(), Vec<GateViolation>>
check_epic_complete_in(&[GateEntry], u8)       -> Result<(), Vec<GateViolation>>
check_port_mutation_evidence_in(&[GateEntry])  -> Result<(), Vec<GateViolation>>
check_watermark_consistency_from(&str, u8)     -> Result<(), GateViolation>   // PURE, no I/O
```

Public types referenced by the scaffolds: `GateId`, `GateKind{CiGuard,Port}`,
`GateStatus{Pending,Implemented}`, `MutationEvidence{two_pole_test:&'static str}`,
`SuiteRequirement{None,Suite(Option<MutationEvidence>)}`, `GateEntry`,
`const COMPLETED_THROUGH_EPIC: u8`, `const REGISTRY: &[GateEntry]`. (Matches the story's
"Registry design (recommended shape)".)

---

## 4. Activation guide (RED → GREEN, task-by-task)

This is the Rust analog of removing `test.skip()`. One-time setup, then per-check loop.

**One-time (enables the scaffolds to compile against the registry):**
1. Add a library target so `tests/` can reach the module. In `xtask/Cargo.toml`:
   ```toml
   [lib]
   name = "xtask"
   path = "src/lib.rs"
   ```
   and `src/lib.rs`: `pub mod gates;` (keep `mod gates;` in `main.rs` or switch to `use xtask::gates;`).
2. Implement `xtask/src/gates/mod.rs` per the testability contract (§3) + the story's recommended shape.
3. Run the loop: `cargo test -p xtask --features atdd_red` → watch each test go RED then GREEN as you implement.

**Per the story's *preferred permanent home*:** once green, **lift the test bodies into
`xtask/src/gates/mod.rs` → `#[cfg(test)] mod tests`** (replace `use xtask::gates::...`
with `use super::*;`), then **delete** `tests/atdd_red_gate_registry.rs` and the `atdd_red`
feature. The permanent suite runs under the existing `cargo test --workspace` in `ci.yml`
with no extra wiring and no zero-match exit-0 trap. _[story Task 5; preflight (Amelia)]_

**Do NOT** wire the registry by having xtask shell `cargo test … gates::` (a mistyped
filter passes by running zero tests).

---

## 5. Positive-control template — paste into `xtask/src/main.rs` (NOT compiled here)

These are the **neuter-resistant inverted controls**. They build *bad in-memory fixtures*
and assert each check REDS. They must run inside `cargo xtask verify` (copy 1.1a's
`pc_*` discipline exactly: `Ok(()) => Err("did NOT reject…")`, `Err(_) => Ok(())`).
Delivered as a template (not a `.rs` file) so committing them can't accidentally create
`#[ignore]`-able tests and can't break the build before `gates` exists.

```rust
// --- in cmd_verify(), add four run(...) lines after the existing positive controls:
run("PC: epic-completeness reds on pending-past-watermark", pc_epic_complete());
run("PC: watermark-consistency reds on drift",              pc_watermark_consistency());
run("PC: port-mutation-evidence reds on suiteless port",    pc_port_mutation_evidence());
run("PC: membership reds on unregistered GateId",           pc_membership());

// --- inverted positive controls (mirror pc_clippy/pc_guard_a shape) -----------
use crate::gates::{
    check_epic_complete_in, check_membership_in, check_port_mutation_evidence_in,
    check_watermark_consistency_from, GateEntry, GateId, GateKind, GateStatus,
    SuiteRequirement,
};

/// AC1: a Pending entry at/under the watermark must RED.
fn pc_epic_complete() -> Result<(), String> {
    let bad = [GateEntry {
        id: GateId::GoldenReplay, epic: 1, kind: GateKind::CiGuard,
        status: GateStatus::Pending, suite: SuiteRequirement::None,
    }];
    match check_epic_complete_in(&bad, 1) {
        Ok(()) => Err("epic-completeness did NOT reject a Pending entry within the watermark".into()),
        Err(_) => Ok(()),
    }
}

/// AC1: a sprint-status whose highest `epic-N: done` disagrees with the const must RED.
fn pc_watermark_consistency() -> Result<(), String> {
    let drifted = "development_status:\n  epic-1: done\n  epic-2: done\n";
    match check_watermark_consistency_from(drifted, 0) {
        Ok(()) => Err("watermark-consistency did NOT reject done-epoch 2 vs const 0".into()),
        Err(_) => Ok(()),
    }
}

/// AC2: a "dummy port with no suite" (Implemented Port, Suite(None)) must RED.
fn pc_port_mutation_evidence() -> Result<(), String> {
    let dummy = [GateEntry {
        id: GateId::FirstRealPortProvesMetaLoop, epic: 2, kind: GateKind::Port,
        status: GateStatus::Implemented, suite: SuiteRequirement::Suite(None),
    }];
    match check_port_mutation_evidence_in(&dummy) {
        Ok(()) => Err("port-mutation meta-gate did NOT reject an Implemented Port with no suite".into()),
        Err(_) => Ok(()),
    }
}

/// AC2: a registry missing a compiler-known GateId must RED.
fn pc_membership() -> Result<(), String> {
    // A one-row registry necessarily omits >= 1 known variant.
    let stripped = [GateEntry {
        id: GateId::GuardALayering, epic: 1, kind: GateKind::CiGuard,
        status: GateStatus::Implemented, suite: SuiteRequirement::None,
    }];
    match check_membership_in(&stripped) {
        Ok(()) => Err("membership did NOT reject a registry missing a known GateId".into()),
        Err(_) => Ok(()),
    }
}
```

**Then extend `run_meta_guard()`** (main.rs lines 464–488) to string-grep that the four
`run("PC: …")` lines above are present in `src/main.rs` source — so the controls can't be
silently deleted (same spirit as the existing positive-control file-existence guard).

---

## 6. CI wiring (story Task 5)

- Replace the **commented `conformance-mutation` stub** in `.github/workflows/determinism.yml`
  (lines 118–122) with a **required** job running `cargo test -p xtask` (registry correctness).
- The existing `positive-controls` job (`cargo xtask verify`, lines 91–103) automatically picks
  up the four new inverted controls — confirm it stays green.
- Ensure both are **required** status checks (a non-required job is another silent gate).
- Keep the other deferred stubs (golden-replay 1.2, drop-rebuild 1.4, panic-adapter 1.3b) commented.

---

## 7. Risks & assumptions

- **A1 — `=0` watermark dormancy.** AC1 is *vacuously green in production* until the first
  `COMPLETED_THROUGH_EPIC` bump (B-U3 proves the logic, not live guarding). The watermark-bump
  belongs in the epic-closeout ritual; `check_watermark_consistency` (B-I1/I2/I3) is what makes
  "marked done but forgot to bump" red.
- **A2 — `xtask` is bin-only today.** The scaffolds need a `[lib]` target to reach `gates` from
  `tests/` (§4 step 1). The story's *preferred* permanent home is inline `#[cfg(test)] mod tests`
  (no lib needed) — recommended once green.
- **A3 — B-I1 path sensitivity.** The real-file smoke depends on CWD/path resolution of
  `sprint-status.yaml`; the deterministic guarantees live in the pure `_from` tests (B-I2/I3).
- **A4 — discoverability (B-U8).** Requires `check_port_mutation_evidence` to verify the named
  `two_pole_test` actually exists. No real Port suites exist in 1.1b, so this has no live rows to
  satisfy — the logic + control are built now for epic 2's first real port.
- **A5 — out of scope (do NOT add to make tests pass):** any other epic's real gate, `cargo-mutants`,
  a YAML parser, `strum`/`enum-iterator`. Use the hand-written witness + tolerant line-scan.

---

## 8. Handoff

- **Story:** `_bmad-output/implementation-artifacts/1-1b-fail-closed-ci-gate-registry.md` (status `ready-for-dev`)
- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-1b-fail-closed-ci-gate-registry.md`
- **Red scaffolds:** `xtask/tests/atdd_red_gate_registry.rs` (+ `atdd_red` feature)
- **Next workflow:** `dev-story` (implement `xtask/src/gates/`, activate scaffolds RED→GREEN per §4,
  paste positive controls per §5, wire CI per §6). `automate` comes *after* implementation.
