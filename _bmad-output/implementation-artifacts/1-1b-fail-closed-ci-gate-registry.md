---
baseline_commit: e59dd9f732166c837b454b76e0b4135445beccf4
---

# Story 1.1b: Fail-closed CI gate registry
Status: done

> Review findings applied. One manual follow-up remains: configure `conformance-mutation` as a required GitHub status check in branch protection and codify the rule as branch-protection-as-code.
<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want a fail-closed registry that every later determinism/anti-vacuous gate registers against,
so that a missing or deleted gate turns CI red instead of silently passing — the single enforcement spine.

> **This is the second implementation story of the project, and it builds the *meta-enforcement* layer.** Story 1.1a stood up the individual guards (Guard A layering, Guard B wasm-clean, Pattern-0 clippy, domain-purity, `license_header_notice`) and a `cargo xtask verify` harness that runs them with their positive controls. 1.1b does **not** add a new feature gate — it builds the **registry that tracks all gates** so that (a) an epic cannot be declared complete while one of its gates is still unimplemented or un-mutation-evidenced, and (b) a gate that is silently deleted or never registered turns CI red. It also **retroactively enrolls** the `license_header_notice` gate that 1.1a deliberately left un-enrolled. _[Source: epics.md#Story-1.1b lines 352–366; epics.md line 292 "Fail-closed CI gate registry (E1)"; epics.md line 307 "Gate-registry membership (Murat's spine)".]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers are added for task traceability.)_

**AC1 — The fail-closed gate registry (epic-completeness gate)**
**Given** the fail-closed D29 gate registry (`crates/app/src/gates/`; every gate enumerated `REQUIRED` with `pending:<epic>`)
**When** an epic is marked complete while one of its registry entries is still `pending` or lacks a mutation-tested suite
**Then** CI goes red (a positive-control test plants a dummy `pending` entry past its epic and asserts the red).

**AC2 — The registry-membership rule (the meta-gate / spine for all later gates)**
**Given** the registry-membership rule (the spine for all later gates)
**When** any gate-bearing story across Epics 2–11 lands
**Then** its gate is a **non-`pending` registry entry** and the dep-graph guard **reds if the declared gate is absent** — a positive control registers a dummy port with no suite and asserts the meta-gate catches it.

_[Source for both: epics.md#Story-1.1b lines 358–366.]_

> ⚠️ **Location reconciliation (read before Task 1) — the registry lives in `xtask/src/gates/`, NOT `crates/app/` or `crates/application/`.** The AC literal `crates/app/src/gates/` is shorthand: there is **no `app` crate**, and after preflight review (2026-06-24) the registry is **deliberately not placed in the runtime `application` crate** either. The registry is a **CI-only ledger** consulted solely by `cargo xtask verify` and its own tests — it never touches a request path. Folding it into `application` would put a non-runtime concern inside a layer whose entire value is a disciplined dependency rule. `xtask` is already the harness that owns Guards A/B, the clippy deny-set, and the license check; it is excluded from the runtime graph by construction and is permitted I/O. **The epic AC text should be corrected from `crates/app/src/gates/` to `xtask/src/gates/` at the next planning touch** — this story supersedes that path. _[Source: architecture.md final crate tree lines 494–567; preflight roundtable 2026-06-24 (Winston); architecture.md Pattern 7 line 460 "a rule lives where it can be enforced".]_

## Tasks / Subtasks

- [x] **Task 1 — The registry data model in `xtask/src/gates/` (AC1, AC2)**
  - [x] Create `xtask/src/gates/mod.rs` and add `mod gates;` to `xtask/src/main.rs`. The registry **data + check functions are pure and total** (no `unwrap`/`panic` in the check paths; return `Result`). `xtask` is permitted I/O (it already runs `cargo metadata`/`cargo tree` and walks the filesystem) — only the *consistency check* (Task 2) reads a file; everything else is pure data over `const REGISTRY`. _[Source: xtask/src/main.rs; preflight (Winston) — xtask is the right home.]_
  - [x] Define a `GateId` enum — the **single exhaustive source of truth** for every D29 / anti-vacuous gate across the whole project (see Dev Notes "Gate enumeration to seed"). One variant per gate.
  - [x] **Add the compile-time exhaustiveness witness** — a private fn `fn _exhaustiveness_witness(id: GateId) { match id { /* every variant => {}, NO `_` arm */ } }`. This is the load-bearing half of AC2: adding a `GateId` variant without handling it here is `E0004 non-exhaustive patterns` — a **hard build break**, not a silently-stale array. ⚠️ A `const ALL: &[GateId] = &[…]` array alone does **NOT** compile-fail on a forgotten variant; you need the witness `match`. Do **not** reach for `strum`/`enum-iterator` to derive variants — hand-write the witness. _[Source: preflight (Amelia) — `E0004` is the only real compile guarantee.]_
  - [x] Define `GateKind { CiGuard, Port }`. `Port` rows are subject to the mutation-evidence meta-gate (Task 3); `CiGuard` rows (Guard A/B, license, etc.) are not. This `kind` is what lets the meta-gate be a **universal quantifier over Port rows** instead of a single hand-maintained entry. _[Source: preflight (Murat) — coverage must be structural, not a singleton.]_
  - [x] Define `GateStatus { Pending, Implemented }` and model epic ownership as a field `epic: u8` on the entry (the `:<epic>` in `pending:<epic>`). The AC's `REQUIRED` maps to "membership is non-optional"; `pending:<epic>` is `status == Pending` + `epic`. _[Source: epics.md line 360.]_
  - [x] **Define mutation evidence as a typed reference, NOT a bool.** `struct MutationEvidence { two_pole_test: &'static str }` naming a specific test, and `enum SuiteRequirement { None, Suite(Option<MutationEvidence>) }`. A `Port` row may carry `Suite(None)` while `Pending`, but an `Implemented` `Port` row MUST carry `Suite(Some(_))`. The named test must prove **two-pole directionality**: the real adapter → conformance suite GREEN, the mutant adapter → suite RED, over the *same* invocation path, with the mutant differing only in contract-relevant behavior (not constructibility). Make the two-pole shape the only thing the evidence type can express so the first real port (epic 2) copies the right pattern. A bare `bool` is self-attestation — the exact vacuity D32 exists to kill. _[Source: preflight (Murat) P0; architecture.md D32 lines 238–242, line 412.]_
  - [x] Define `GateEntry { id: GateId, epic: u8, kind: GateKind, status: GateStatus, suite: SuiteRequirement }` and `const REGISTRY: &[GateEntry]` enumerating **every** `GateId` variant exactly once. **Keep this file minimal** (enum + witness + const + check fns only) with **one variant per line and one entry per line, epic-ordered**, so the ten epics' worth of concurrent additions are trivial three-way merges, not a contention chokepoint. _[Source: preflight (Winston) — merge-contention warning; architecture.md Pattern 7 "single const registries" line 463.]_
  - [x] Add the membership/exhaustiveness check `check_membership() -> Result<(), Vec<GateViolation>>`: assert `REGISTRY` contains exactly one entry per `GateId` variant (use the witness-backed variant list). A `GateId` the compiler knows but `REGISTRY` omits reds here. _[Source: epics.md line 366.]_

- [x] **Task 2 — The epic-completeness check + watermark consistency (AC1)**
  - [x] Implement pure `check_epic_complete(completed_through: u8) -> Result<(), Vec<GateViolation>>`: for every `entry` where `entry.epic <= completed_through`, the entry MUST be `Implemented`; and if `entry.kind == Port` its `suite` MUST be `Suite(Some(_))`. Collect failures, return `Err`. _[Source: epics.md lines 360–362.]_
  - [x] Define `const COMPLETED_THROUGH_EPIC: u8 = 0` in the registry module — the CI-readable watermark (highest fully-shipped epic). At the end of this story it is `0` (epic 1 is mid-flight).
  - [x] **⚠️ Document that AC1 is dormant until the first bump.** With the watermark at `0`, no entry has `epic <= 0`, so `check_epic_complete` is vacuously green in production until someone bumps the const. The unit test proves the *logic*; the live guarding only activates at the first epic closeout. State this plainly so no one mistakes the green for "currently guarding something." _[Source: preflight (Amelia) — the `=0` time-bomb.]_
  - [x] **Implement the watermark consistency check `check_watermark_consistency() -> Result<(), GateViolation>` (closes the fail-open hole).** Read `_bmad-output/implementation-artifacts/sprint-status.yaml` (xtask is permitted I/O), derive the highest epic `N` whose `epic-<N>:` status is `done`, and assert it **equals** `COMPLETED_THROUGH_EPIC`. If they differ → red; if the file is missing/unparseable → red (fail-closed). This makes "marked epic done in sprint-status but forgot to bump the const" (and vice-versa) turn CI red itself, instead of the gate silently never firing. Use a tolerant line-scan for `epic-<digits>: done` (consistent with the existing filesystem-walking style in xtask) — do **not** add a YAML-parser dependency. _[Source: preflight (John) — fail-open hole + drift; (Winston) — keep source-level const; synthesis ratified 2026-06-24.]_
  - [x] **Positive control (required, AC1):** an inverted check (see Task 5 wiring) that runs `check_epic_complete` against a planted fixture registry containing an entry with `epic <= watermark` and `status: Pending` (and a second fixture: an `Implemented` `Port` with `Suite(None)`), asserting it returns `Err`. The control passes **because** the check reds. A second inverted control feeds `check_watermark_consistency` a fixture sprint-status string whose done-epoch ≠ the const and asserts the red. Keep all fixtures test-only; never mutate the real `REGISTRY`/const. _[Source: epics.md line 362; 1-1a inverted-assertion pattern, xtask `pc_*`.]_

- [x] **Task 3 — The membership + conformance-mutation meta-gate (AC2)**
  - [x] Implement `check_port_mutation_evidence() -> Result<(), Vec<GateViolation>>` as a **universal quantifier over Port rows**: every entry with `kind == Port` AND `status == Implemented` MUST have `suite == Suite(Some(_))` whose `two_pole_test` names a discoverable test. An `Implemented` `Port` with `Suite(None)` — the "dummy port with no suite" the AC names — reds. This iterates the registry, so it automatically covers ports that don't exist yet; nobody has to remember to register a sibling proof. _[Source: epics.md line 366; architecture.md D32 lines 238–242; preflight (Murat) — structural quantifier, not a singleton.]_
  - [x] Verify the named `two_pole_test` for each `Implemented` Port is actually discoverable (a missing/renamed test reds CI — no silent decay of evidence). For 1.1b there are no real Port suites yet, so this check has no live Port rows to satisfy — but the logic + the positive control are built now so epic 2's first real port lands into a working meta-gate. _[Source: preflight (Murat) — bind the evidence to a real test.]_
  - [x] **Positive control (required, AC2):** inverted checks that (a) "register a dummy port with no suite" — a fixture entry `{kind: Port, status: Implemented, suite: Suite(None)}` — and assert `check_port_mutation_evidence` reds; and (b) a fixture `GateId` declared-but-absent from a stripped registry and assert `check_membership` reds. _[Source: epics.md line 366.]_

- [x] **Task 4 — Seed the registry + retroactively enroll the 1.1a gates (AC1, AC2)**
  - [x] Enumerate every gate from Dev Notes "Gate enumeration to seed" as a `REGISTRY` entry. Flip the gates 1.1a already shipped to `Implemented`, `kind: CiGuard`, `suite: None`: `guard_a_layering`, `guard_b_wasm_clean`, `clippy_determinism`, `domain_dep_purity`, `domain_no_float`, and **`license_header_notice`** (the one 1.1a explicitly left for 1.1b to enroll — see Previous-story intelligence). _[Source: epics.md line 350; 1-1a Dev Notes "1.1a / 1.1b Decoupling".]_
  - [x] Mark this story's own meta-gate entry `gate_registry_meta` `Implemented`, `kind: CiGuard` (its evidence is its own positive controls, which run under `cargo xtask verify`).
  - [x] **Add the self-firing bootstrap row `first_real_port_proves_meta_loop`** (`epic: 2`, `kind: Port`, `status: Pending`, `suite: Suite(None)`). Its acceptance, discharged in epic 2: "the conformance-mutation loop has run end-to-end against a non-tracer adapter at least once." Until epic 2 flips it, the registry carries a tracked, self-firing reminder that AC2's end-to-end loop is **not yet** exercised by a real port (epic 1's only port, `PingPort`, is a throwaway tracer with no real contract to violate). This converts an unwritten coverage gap into a registry row that reds the moment epic 2 is marked complete without it. _[Source: preflight (Murat) — name the PingPort coverage gap as a tracked obligation; sprint-status note "per-port conformance + mutation meta-gate (P1-B01/B02)".]_
  - [x] Do **not** alter 1.1a's guard *implementations* — only add registry entries referencing them by id. The registry is bookkeeping; the guards keep living in `xtask`/`determinism.yml`.

- [x] **Task 5 — Wiring: native tests + neuter-resistant positive controls + CI job (AC1, AC2)**
  - [x] Put the **correctness checks as ordinary `#[test]`s in xtask** (`xtask/src/gates/mod.rs` `#[cfg(test)] mod tests`, or `xtask/tests/`). Because `xtask` is a workspace member, these run under the existing `cargo test --workspace` in `ci.yml` with **no** extra shelling. This sidesteps the `cargo test` "zero matched tests exits 0" trap entirely (do NOT wire the registry by having xtask shell `cargo test … gates::` — a mistyped filter would pass by running zero tests). _[Source: preflight (Amelia) — prefer native tests; zero-match exit-0 trap; root Cargo.toml lists `xtask` as a member.]_
  - [x] Put the **positive controls (the inverted assertions) inside `cargo xtask verify`**, following the exact 1.1a pattern (`run("label", pc_fn())` where `pc_fn` returns `Ok(())` only if the check reds on the planted fixture). A binary has no `#[ignore]`, so a positive control here cannot be silently skipped — this is why the controls must NOT be plain `#[cfg(test)]` tests (which a dev could `#[ignore]` or delete to neuter the gate while CI stays green — the precise failure mode 1.1a's `crates/positive-controls/` + `run_meta_guard()` design exists to prevent). _[Source: preflight (Amelia + Winston) — `#[cfg(test)]` controls violate the anti-silent-deletion discipline; xtask/src/main.rs `pc_*` lines 490–569.]_
  - [x] **Extend `run_meta_guard()`** (xtask/src/main.rs lines 464–488) to assert the new positive-control `run(...)` lines are present in the source (string-grep, same spirit as the existing file-existence guard) so the controls can't be silently removed.
  - [x] Add the four new `run(...)` lines to `cmd_verify`: epic-completeness PC, watermark-consistency PC, port-mutation-evidence PC, membership PC.
  - [x] Replace the **commented-out `conformance-mutation` stub** in `.github/workflows/determinism.yml` (lines 118–122) with a real, **required** job: `cargo test -p xtask` (registry correctness) — and confirm the existing `positive-controls` job (`cargo xtask verify`, lines 91–103) now also exercises the new inverted controls. Keep the other deferred stubs (golden-replay 1.2, drop-rebuild 1.4, panic-adapter 1.3b) commented. Ensure the job is a *required* status check, not merely present. _[Source: determinism.yml lines 105–128; preflight (Amelia) — a non-required job is another silent gate.]_

- [x] **Task 6 — Docs & process handoff (AC1, AC2)**
  - [x] Add a "Gate registry" section to `CONVENTIONS.md`: the registry (`xtask/src/gates/`) is the single source of truth for D29/anti-vacuous gates; **every gate-bearing story (Epics 2–11) MUST, in the same PR that lands its gate, add/flip its `GateId` entry to `Implemented` and (for `Port` gates) attach a two-pole `MutationEvidence` test** — this is the per-story Definition-of-Done obligation. _[Source: epics.md line 307; preflight (John) — the flip belongs to each gate-story's DoD.]_
  - [x] Add a module doc-comment in `gates/mod.rs` explaining the fail-closed contract, the watermark + consistency check, the two-pole evidence shape, and a copy-paste enrollment template for the next dev.
  - [x] **Process handoff (not code in this story):** the watermark bump belongs in the **retrospective / epic-closeout workflow** as a named, ownered checklist step ("bump `COMPLETED_THROUGH_EPIC`; the consistency check reds if you mark an epic done in sprint-status without it"). Record this as a recommended follow-up so the closeout ritual is written where it will actually run, not buried in a const comment. _[Source: preflight (John) — the story must hand the closeout obligation to a named owner, not smuggle it.]_

## Dev Notes

### ATDD Artifacts (red-phase, generated 2026-06-25)

TDD red-phase acceptance scaffolds were generated *before* implementation (ATDD P1). Activate them RED→GREEN during dev-story.

- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-1b-fail-closed-ci-gate-registry.md` — AC→test traceability, testability contract, activation guide, positive-control template, CI wiring.
- **Correctness scaffolds:** `xtask/tests/atdd_red_gate_registry.rs` — 11 `#[test]`s behind the `atdd_red` feature (default-off keeps the green tree; `cargo test -p xtask --features atdd_red` is RED until `xtask::gates` lands).
- **Positive controls (NOT compiled):** paste-ready inverted `pc_*` template in the checklist §5 → goes into `cargo xtask verify`, not `#[cfg(test)]` tests (neuter-resistance).
- Verified 2026-06-25: feature-off compiles clean; feature-on is `E0433` RED (intended red phase).

### Preflight review (2026-06-24) — ratified decisions

A BMAD party-mode roundtable (Winston/architect, Amelia/dev, Murat/test-architect, John/PM) pressure-tested this story for long-term correctness. Ratified resolutions, all folded into the tasks above:

1. **Registry home = `xtask`** (not `application`). A CI-only ledger must not enter a runtime layer with a dependency rule. (Winston; user-ratified.)
2. **Epic-completion signal = source-level `COMPLETED_THROUGH_EPIC` const + a `check_watermark_consistency` that reds on drift vs `sprint-status.yaml`.** Keeps the gate input deterministic (a checked-in file read is deterministic) while closing the fail-open "forgot to bump" hole. (Winston + John synthesis; user-ratified.)
3. **Exhaustiveness via a no-`_`-arm `match` witness**, not a data array — only `E0004` is a real compile guarantee. (Amelia.)
4. **Mutation evidence is a typed reference to a two-pole test**, never a bare `mutation_tested: bool`. (Murat, P0.)
5. **The conformance-mutation meta-gate is a universal quantifier over `Port` rows**, not a single enforce-late entry. (Murat, P0.)
6. **`first_real_port_proves_meta_loop`** self-firing pending row names the epic-1 PingPort coverage gap as a tracked obligation. (Murat.)
7. **Positive controls live in `xtask verify` (inverted, neuter-resistant) + `run_meta_guard` coverage**, not `#[cfg(test)]` tests that a dev could `#[ignore]`/delete. (Amelia + Winston.)
8. **AC1 is dormant until the first watermark bump; never shell `cargo test … gates::`** (zero-match exits 0). (Amelia.)

### Critical context — this is the meta-enforcement story, not a feature

1.1b ships **zero production runtime code**. Its deliverable is a **pure-data registry + pure check functions + neuter-resistant positive controls + CI wiring**, all in the `xtask` build tool. If you find yourself writing domain logic, an adapter, or anything that executes in a deployment, that is scope creep. The registry is consulted by CI and tests; never on a request path. _[Source: epics.md line 292; 1-1a "Out of scope — No runtime/production code".]_

The whole point is **fail-closed**: the default for an unknown/missing/incomplete/undetermined gate is RED. A gate that is deleted, renamed-away, never registered, left `pending` past its epic, or whose mutation-evidence test vanished must turn CI red — silence is never a pass. This mirrors the project-wide stance (`unknown freeze-state == FROZEN`, empty roster passes nothing). _[Source: epics.md line 307; line 105 NFR-5 "no silent failure".]_

### ⚠️ Disaster-prevention flags (read before coding)

1. **Registry home is `xtask/src/gates/` — NOT `crates/app/` (no such crate) and NOT `crates/application/`.** See the Location reconciliation note under the ACs. Don't create an `app` crate; don't fold a CI ledger into the runtime `application` layer. _[Preflight (Winston); architecture.md lines 494–567.]_
2. **`xtask` is allowed I/O and may have dev-only deps — but keep it lean.** xtask is excluded from the runtime determinism-purity gates (it already runs cargo/jq and walks the FS). The watermark consistency check may read `sprint-status.yaml`. Still, **add no YAML-parser dep** (tolerant line-scan suffices) and **no `strum`/`enum-iterator`** (hand-write the exhaustiveness witness). _[Preflight (Amelia); xtask/src/main.rs allows `#![allow(clippy::disallowed_*)]`.]_
3. **"Mutation-tested suite" = the hand-authored mutant-adapter pattern bound to a referenced two-pole test — NOT an automated `cargo-mutants` run, and NOT a bare bool.** Keeping `cargo-mutants` out of scope is correct (automated source mutation is a different gate with a different cost curve). But "hand-authored" must not degrade into "hand-asserted": the `mutation_tested:bool` would be self-attestation — the canonical vacuous gate. Use `MutationEvidence{ two_pole_test }` and verify the test is discoverable. _[Preflight (Murat); architecture.md D32 lines 238–242, line 412.]_
4. **Do not pre-implement other epics' gates.** The registry *enumerates* every gate (so absence is a compile/test failure) but only *implements* the ones that exist now (1.1a's guards + this story's meta-gate). Every other entry is `Pending` at its epic. "Capture-early, enforce-late": the slot + the type-level contract exist from day one; the gate flips when its story lands. _[Source: epics.md line 242; line 366.]_
5. **Don't break the green tree.** 1.1a leaves `cargo xtask verify` at 8/8 PASS and ci.yml/determinism.yml green (`cargo build -p server/daemon/cli` ✓, `clippy --workspace -D warnings` ✓, `cargo test --workspace` (3 pass) ✓, `cargo fmt --check` ✓). Your additions must keep every existing guard/control passing — you are *adding* a registry gate, not modifying Guard A/B, clippy, domain-purity, or the license check.

### Registry design (recommended shape — lives in `xtask/src/gates/mod.rs`)

```rust
// xtask/src/gates/mod.rs — CI-only ledger in the build tool (NOT a runtime crate).
// Data + checks are pure & total; only check_watermark_consistency() does I/O.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateId {
    // Epic 1 — implemented (1.1a + 1.1b)
    GuardALayering, GuardBWasmClean, ClippyDeterminism, DomainDepPurity,
    DomainNoFloat, LicenseHeaderNotice, GateRegistryMeta,
    // Epic 1 — pending
    GoldenReplay, DropRebuildIdentical, PortClockRngIdDeterminism, PanicAdapter,
    SanitizerBypassMutant, A11yShellKeyflow,
    // Epic 2 — pending (incl. the bootstrap obligation)
    FirstRealPortProvesMetaLoop, ConstitutionFoldedHashPinned,
    ConstitutionInterpreterDeterminism, ConstitutionAdmissibilityValidator,
    ConstitutionPolicyInputSourced,
    // Epic 3+ … one variant per gate, epic-ordered (see enumeration table) …
}

// Compile-time exhaustiveness: add a variant without an arm here => E0004 (build break).
fn _exhaustiveness_witness(id: GateId) {
    match id {
        GateId::GuardALayering => {}
        // … EVERY variant, NO `_` arm …
        GateId::ConstitutionPolicyInputSourced => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum GateKind { CiGuard, Port }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum GateStatus { Pending, Implemented }

/// Two-pole evidence: real adapter -> suite GREEN, mutant adapter -> suite RED,
/// SAME invocation path, mutant differs only in contract-relevant behavior.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MutationEvidence { pub two_pole_test: &'static str }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SuiteRequirement { None, Suite(Option<MutationEvidence>) }

#[derive(Clone, Copy, Debug)]
pub struct GateEntry {
    pub id: GateId, pub epic: u8, pub kind: GateKind,
    pub status: GateStatus, pub suite: SuiteRequirement,
}

/// CI-readable watermark; bumped by hand at epic closeout. check_watermark_consistency()
/// reds if this disagrees with sprint-status.yaml's highest `epic-N: done`.
pub const COMPLETED_THROUGH_EPIC: u8 = 0;

pub const REGISTRY: &[GateEntry] = &[ /* one row per GateId, one per line, epic-ordered */ ];
```

- **AC1** `check_epic_complete(through)`: `for e in REGISTRY where e.epic <= through { require Implemented; if Port require Suite(Some(_)) }`.
- **AC1 drift** `check_watermark_consistency()`: highest `epic-N: done` in sprint-status.yaml `== COMPLETED_THROUGH_EPIC`, else (or unparseable) → `Err`.
- **AC2a** `check_membership()`: every `GateId` has exactly one `REGISTRY` entry (witness backstops the variant list at compile time).
- **AC2b** `check_port_mutation_evidence()`: no `Implemented` `Port` with `Suite(None)`; named `two_pole_test` discoverable.
- **Positive controls**: inverted `pc_*` fns in `cmd_verify` that build *bad* fixtures and assert each check returns `Err`.

### Gate enumeration to seed (id → epic → kind → seed status)

Enumerate at least these so absence is a compile/test failure. **I** = Implemented now (epic 1); **P** = Pending at the listed epic. _[Sources: architecture.md D29 battery line 341 + Pattern table; epics.md lines 292, 307, 350, 387, 487, 515, 799, 871, 982, 1030, 1062, 1132, 1406, 1456, 1632.]_

| GateId | Epic | Kind | Seed | Source |
|---|---|---|---|---|
| `guard_a_layering` | 1 | CiGuard | **I** | 1.1a / determinism.yml |
| `guard_b_wasm_clean` | 1 | CiGuard | **I** | 1.1a / determinism.yml |
| `clippy_determinism` | 1 | CiGuard | **I** | 1.1a Pattern 0 |
| `domain_dep_purity` | 1 | CiGuard | **I** | 1.1a xtask |
| `domain_no_float` | 1 | CiGuard | **I** | 1.1a f64 grep |
| `license_header_notice` | 1 | CiGuard | **I** | epics.md:350 (enroll here) |
| `gate_registry_meta` (this story) | 1 | CiGuard | **I** | epics.md:366 |
| `golden_replay` | 1 | Port | **P** | epics.md:387; arch:341 (D13) |
| `drop_rebuild_identical` | 1 | Port | **P** | Story 1.4; arch:341 (D1) |
| `port_clock_rng_id_determinism` | 1 | Port | **P** | Story 1.3b; arch table |
| `panic_adapter` | 1 | Port | **P** | Story 1.3b; arch:341 |
| `sanitizer_bypass_mutant` | 1 | Port | **P** | epics.md:487 (Story 1.6) |
| `a11y_shell_keyflow` | 1 | CiGuard | **P** | epics.md:515 (Story 1.7a) |
| `first_real_port_proves_meta_loop` | 2 | Port | **P** | preflight (Murat) — bootstrap obligation |
| `constitution_folded_hash_pinned` | 2 | Port | **P** | arch:341 (Story 2.2) |
| `constitution_interpreter_determinism` | 2 | Port | **P** | arch:341 (Story 2.2) |
| `constitution_admissibility_validator` | 2 | Port | **P** | arch:341 (Story 2.5) |
| `constitution_policy_input_sourced` | 2 | Port | **P** | arch:341 (Story 2.4) |
| `delivery_fault_seam_shared` | 3 | Port | **P** | epics.md:799 (3.5; shared w/ 8.2/11.2) |
| `ws_pact_consumer_contract` | 3 | Port | **P** | arch:341 (Story 3.1) |
| `ledger_scan_no_secret` | 4 | Port | **P** | epics.md:871 (Story 4.2) |
| `redaction_canary` | 5 | Port | **P** | epics.md:982 (5.1a, gate-1 blocker) |
| `modelport_provider_cassette` | 5 | Port | **P** | arch:341 (Story 5.2) |
| `clarification_promotion_edge` (TRACE-FWD[5.6→6.x→9.2]) | 6 | Port | **P** | epics.md:1132 (verified 6.2/9.2) |
| `freeze_before_autonomy` | 8 | CiGuard | **P** | epics.md:1406,1456 (Story 8.2; build-order meta-test) |

> This table is a **seed, not a frozen contract** — later stories add their own `GateId` variants (the witness forces them to). The invariants that matter: a variant with no `REGISTRY` entry fails to compile/test; an entry left `Pending` past its epic reds; an `Implemented` `Port` without two-pole evidence reds. If you find a gate the architecture/epics name that is missing here, add it with a source cite.

### Positive-control conventions (copy 1.1a's discipline exactly)

1.1a established the inverted-assertion discipline: a positive control **passes because the guard reds** on a planted violation (xtask `pc_clippy`/`pc_guard_a`/… lines 490–569: `Ok(()) => Err("did NOT reject…")`, `Err(_) => Ok(())`). For 1.1b the planted violations are *bad in-memory `GateEntry` fixtures* and *a fixture sprint-status string* — but they MUST run as inverted `pc_*` fns inside `cargo xtask verify`, **not** as `#[cfg(test)]` unit tests. Rationale: a unit test can be `#[ignore]`d or deleted to silently neuter the gate while CI stays green — the exact failure mode 1.1a's `crates/positive-controls/` + `run_meta_guard()` design defends against. A binary has no `#[ignore]`; every `run(...)` line executes. Extend `run_meta_guard()` (lines 464–488) to assert the new `pc_*` lines exist in source. The *correctness* checks (membership, exhaustiveness, completeness) may be ordinary `#[test]`s in xtask (run by `cargo test --workspace`); it is specifically the *positive controls* that must resist neutering. _[Source: preflight (Amelia + Winston); xtask/src/main.rs lines 456–569; 1-1a Dev Notes "Positive Control Strategy".]_

### Previous-story intelligence (1.1a — the explicit handoff)

1.1a's Dev Notes "1.1a / 1.1b Decoupling — Registry Enrollment" is the direct contract:

> "Since 1.1b builds the registry mechanism itself, **1.1a must NOT define any registry data structure or stub.** … Formal registry enrollment under the `license_header_notice` key is **deferred to 1.1b**, which will retroactively register this pre-existing gate. No placeholder registry file or struct is created in 1.1a."

So: **there is no existing registry stub — you create it from scratch.** The `license_header_notice` gate exists only as `cargo xtask check-license-headers` (xtask lines 372–453) wired into determinism.yml's `license-gate` job; Task 4 enrolls it. 1.1a's guard CLIs exit with well-defined 0/1 codes and one-line machine-parseable summaries — the contract you rely on. _[Source: 1-1a story Dev Notes; Completion Notes; File List.]_

### Git intelligence

- HEAD = `e59dd9f` ("1-1a-workspace-scaffold…") — the whole 1.1a scaffold landed in one commit; prior history is planning-only. 1.1a IS the pattern to copy (inverted positive controls, the `cmd_verify` `run(...)` harness, `fn() -> Result<(),String>` checks, `run_meta_guard`, determinism.yml job structure).
- Your changes are **additive**: a new `xtask/src/gates/` module, one `mod gates;` line in `xtask/src/main.rs`, new `pc_*`/`run_gate_registry` entries in `cmd_verify`, an extended `run_meta_guard`, the `conformance-mutation` job in `determinism.yml`, and a `CONVENTIONS.md` section. **No change to `crates/application`** (the registry does NOT live there).

### Latest tech / external dependencies

**None introduced.** No runtime crate dep; no `cargo-mutants` (flag #3); no YAML parser (line-scan); no `strum` (hand-written witness). Rust toolchain stays pinned at 1.96. No web/API research applies.

### Out of scope (do NOT do here)

- Implementing any other epic's actual gate (golden vectors → 1.2; drop→rebuild → 1.4; ClockPort/RngPort/IdPort + panic-adapter → 1.3b; sanitizer → 1.6; a11y components → 1.7a; constitution gates → epic 2). Only *enumerate* them as `Pending`.
- Running or depending on `cargo-mutants` (flag #3).
- Placing the registry in `crates/application` or a new `app` crate (flag #1).
- Adding a YAML-parser or enum-reflection dependency (flag #2).
- Touching/"improving" 1.1a's guard implementations — add registry entries referencing them; leave the guards alone.
- Replacing/removing the `Ping` tracer (Story 1.2). It stays.
- Editing `epics.md` to correct the `crates/app/` path — note it as a recommended planning follow-up; this story is the authoritative implementation contract.

## Project Structure Notes

- **New module:** `xtask/src/gates/mod.rs` (+ `mod gates;` in `xtask/src/main.rs`). Data + pure checks + `check_watermark_consistency` (reads `_bmad-output/implementation-artifacts/sprint-status.yaml`) + `#[cfg(test)]` correctness tests. Minimal file, one variant/entry per line, epic-ordered.
- **Modified:** `xtask/src/main.rs` — new `pc_*`/`run_gate_registry` `run(...)` lines in `cmd_verify`; extended `run_meta_guard`. `.github/workflows/determinism.yml` — replace the commented `conformance-mutation` stub (lines 118–122) with a live, **required** job (`cargo test -p xtask`). `CONVENTIONS.md` — "Gate registry" section + per-story DoD.
- **Unchanged:** `crates/application` (registry is NOT here), all 1.1a guards, `crates/positive-controls/` fixtures, `clippy.toml`, the crate tree, `ci.yml` (`cargo test --workspace` already runs xtask's tests since `xtask` is a member).
- **Naming:** the registry is data, so the `XxxPort`/`AddX`/`XAdded` lexicon doesn't apply; use plain descriptive names (`GateId`, `GateEntry`, `check_epic_complete`). No new feature → no kebab-case feature.
- **Process follow-up (not code):** add the watermark-bump step to the retrospective/epic-closeout workflow; recommend correcting the epic AC path text `crates/app/` → `xtask/`.

## References

- [Source: epics.md#Story-1.1b (lines 352–366)] — the two ACs, the `crates/app/src/gates/` location shorthand, `REQUIRED`/`pending:<epic>`, the two positive controls.
- [Source: epics.md line 292] — "Fail-closed CI gate registry (E1): every D29 gate enumerated `REQUIRED`/`pending:<epic>`; CI reds if an epic completes without flipping its entry to implemented + mutation-tested. The conformance mutation meta-gate must red on any port lacking a registered, mutation-tested suite."
- [Source: epics.md line 307] — "Gate-registry membership (Murat's spine)": non-`pending` entry per gate-bearing story; dep-graph guard reds if a declared gate is absent or left `pending` past its epic; the cross-epic gate list.
- [Source: epics.md line 350] — `license_header_notice` "registered REQUIRED in the Story-1.1b fail-closed registry" (the enrollment Task 4 performs).
- [Source: architecture.md D32 (lines 238–242) + line 412] — anti-vacuous conformance: mutation-test the suite itself; vacuous-green is the keystone meta-gate. Defines "mutation-tested suite" and motivates the two-pole `MutationEvidence`.
- [Source: architecture.md D29 (line 341) + risk-scored gate table] — the determinism/chaos battery and named gates seeding the enumeration.
- [Source: architecture.md Pattern 0 (lines 386–393), Pattern 7 (lines 460–467)] — purity; "a rule lives where it can be enforced"; "single const registries"; CONVENTIONS.md scope.
- [Source: architecture.md final crate tree (lines 494–567)] — there is no `app` crate; `application` is a runtime layer (why the registry lives in `xtask`).
- [Source: implementation-artifacts/1-1a-…md — "1.1a / 1.1b Decoupling", "Positive Control Strategy", Completion Notes, File List] — no registry stub exists; the enrollment + inverted positive-control pattern to copy.
- [Source: repo files — Cargo.toml (members incl. `xtask`); xtask/src/main.rs (`cmd_verify` 71–142, `pc_*` 490–569, `run_meta_guard` 464–488, `check-license-headers` 372–453); .github/workflows/determinism.yml (license-gate 66–90, positive-controls 91–103, deferred stubs 105–128); sprint-status.yaml] — exact current state this story extends.
- [Source: Preflight roundtable 2026-06-24 (Winston/Amelia/Murat/John)] — the eight ratified resolutions in "Preflight review" above.
- [Source: sprint-status.yaml — `atdd_required` map] — **1-1b is ATDD P1** (≥95% must-pass): write the positive-control / meta-gate tests red-phase first.

## Dev Agent Record

### Agent Model Used

### Debug Log References

### Completion Notes List
- Implemented `xtask/src/gates/mod.rs` with `GateId`, `GateEntry`, `REGISTRY`, and pure check functions (`check_membership`, `check_epic_complete`, `check_port_mutation_evidence`, `check_watermark_consistency`).
- Added compile-time exhaustiveness witness (`_exhaustiveness_witness`) with no `_` arm so new `GateId` variants build-break with `E0004`.
- Seeded registry with all 1.1a CiGuards marked `Implemented` (including retroactively enrolled `license_header_notice`), added this story's `GateRegistryMeta` as `Implemented`, and seeded all pending gates for Epics 1–8.
- Added `first_real_port_proves_meta_loop` bootstrap pending Port row to track the epic-1 PingPort coverage gap.
- Wired registry checks and four inverted positive controls into `cargo xtask verify` via `run_gate_registry()` and `pc_gate_registry_*` functions.
- Extended `run_meta_guard()` to string-grep `xtask/src/main.rs` for the four new positive-control function names, preventing silent deletion.
- Added 11 native `#[cfg(test)]` tests in `xtask/src/gates/mod.rs` covering AC1/AC2 (lifted from the ATDD red-phase scaffold).
- Activated the `conformance-mutation` job in `.github/workflows/determinism.yml` as a required `cargo test -p xtask` job.
- Added "Gate registry" section to `CONVENTIONS.md` documenting per-story DoD and epic-closeout watermark ritual.
- Validations passed: `cargo test --workspace` (14 pass), `cargo test -p xtask` (11 pass), `cargo xtask verify` (ALL GUARDS PASSED), `cargo clippy --workspace -- -D warnings` (OK), `cargo fmt --check` (clean).

### File List
- `xtask/src/gates/mod.rs` (new)
- `xtask/src/main.rs` (modified: `mod gates;`, `run_gate_registry`, four `pc_gate_registry_*` positive controls, extended `run_meta_guard`)
- `xtask/Cargo.toml` (modified: removed temporary `atdd_red` feature)
- `.github/workflows/determinism.yml` (modified: activated `conformance-mutation` job)
- `CONVENTIONS.md` (modified: added "Gate registry" section)
- `_bmad-output/implementation-artifacts/sprint-status.yaml` (modified: story status `in-progress` → `review`)
- `_bmad-output/implementation-artifacts/1-1b-fail-closed-ci-gate-registry.md` (modified: status, task checkboxes, Dev Agent Record)
- `xtask/tests/atdd_red_gate_registry.rs` (deleted: tests lifted into `xtask/src/gates/mod.rs`)
- `xtask/src/lib.rs` (deleted: temporary scaffold)

+- [x] [Review][Patch] Make the `conformance-mutation` job a required GitHub status check — Team consensus (Winston, Amelia, Murat, John): Option 1. Configure branch protection now so a failing `cargo test -p xtask` blocks merges. Add a follow-up to codify the rule as branch-protection-as-code (repository ruleset / IaC) for long-term correctness and name-coupling safety. If repo-admin access is unavailable, raise it as a blocking dependency immediately rather than deferring. *(Manual GitHub settings step — verify after merge.)*

+- [x] [Review][Patch] Back the membership check with the exhaustiveness witness, not a hand-maintained `ALL_GATE_IDS` array — Replaced the separate enum/witness/ALL_GATE_IDS definitions with a single `gate_ids!` macro in `xtask/src/gates/mod.rs` so the enum, witness, and membership driver share one source of truth.

+- [x] [Review][Patch] Make two-pole evidence discoverability check the real test tree — Replaced `KNOWN_TWO_POLE_TESTS` with `TWO_POLE_TEST_SEARCH_PATHS` and a source scan (`load_two_pole_test_names`) that locates actual `#[test]` functions in `xtask/tests` and `xtask/src/gates`. Renaming or deleting a two-pole test now removes the source match and red CI.

+- [x] [Review][Patch] Remove `.expect()` panic from `check_watermark_consistency` — `check_watermark_consistency()` now uses a `let-else` to map a missing parent directory to `GateViolation::UnparseableSprintStatus`, keeping the check path total and fail-closed.

+- [x] [Review][Patch] Make `run_meta_guard` grep the `run(...)` wiring, not bare function names — `run_meta_guard()` now greps for the literal `PC: gate registry rejects ...` wiring labels instead of the `pc_gate_registry_*` function identifiers, so deleting the `run(...)` invocations is detected even if the function definitions remain.

+- [x] [Review][Patch] Scope the sprint-status watermark scan to the `development_status` block — `check_watermark_consistency_from()` now finds the `development_status:` section header and scans only the lines that follow it, stopping at the next non-indented top-level key. Updated the test fixture to preserve indentation; added a new test verifying `epic-N: done` outside `development_status:` is ignored.

+- [x] [Review][Patch] Remove stray trailing blank lines from `xtask/Cargo.toml` — Cleaned up the two trailing blank lines.
