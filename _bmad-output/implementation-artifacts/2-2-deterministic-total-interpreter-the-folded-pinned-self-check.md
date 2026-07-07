---
baseline_commit: 321ec0a
---

# Story 2.2: Deterministic total interpreter & the folded==pinned self-check

Status: done

## Story

As the platform team,
I want a pure, total interpreter with a genesis-replay self-check,
So that a decision is reproducible from `(constitution_bytes, interpreter_version, inputs)` and the "policy is data" seam is a verifiable invariant, not a liability.

> **Second implementation story of Epic 2 — the total interpreter + the keystone self-check.** Story 2.1 delivered the constitution **data model** (5 closed SHAPE enums + `Constitution` value object + `constitution_version()` content-hash + `default_constitution_0()` seed + canonical golden vectors). Story 2.2 makes that data **executable, reproducibly**: a pure, total, non-Turing-complete `interpret()` in the domain core, an `INTERPRETER_VERSION` pin that enters the replay fingerprint, the D33.b **`folded_hash == pinned_hash` self-check** (poison → halt on drift, with a one-byte perturbation positive control), and the **CAS-miss-panics** discipline (a referenced constitution hash that is absent never silently falls back to "current"). It flips the two Epic-2 gate-registry rows this story owns — `ConstitutionFoldedHashPinned` and `ConstitutionInterpreterDeterminism` — from `Pending` to `Implemented` with discoverable two-pole mutation evidence. Stories 2.3 (Genesis/Amended events + content-addressed Pg store + version axes), 2.4 (`RoundOpened.PolicySlice` pin), and 2.5 (admissibility validator + honest bootstrap) build on this. _[Source: epics.md#Story-2.2 lines 601–619; architecture.md D33.b lines 264–272; architecture.md gate rows lines 349–350.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Total, bounded (non-Turing-complete), deterministic interpreter in the pure core**
**Given** `interpret(policy_slice, ctx) -> PolicyOutcome` in the pure core
**When** it is evaluated
**Then** it is **total and bounded (non-Turing-complete)** over its declared input domain, and the same bytes + same pinned `interpreter_version` always produce the same outcome (fixed-point; no float, map-order, or locale dependence).

_[Source: epics.md#Story-2.2 lines 607–609.]_

> **AC1 scope (story-resolved):**
> - **Interpreter home = `crates/domain/src/constitution/` (pure core).** `interpret()` is a pure Rust function — `match` arms over the SHAPE enums plus `Decimal` arithmetic. No `eval`, no expression tree, no interpreter loop, no DSL parser, no recursion, no unbounded loop (D33.b: "if there is no evaluator, there is no evaluator to audit"). _[architecture.md line 264; D33.b line 272.]_
> - **`policy_slice` input in this story = the `Constitution` value object** (borrowed, `&Constitution`), NOT a `PolicySlice`. The `RoundOpened.PolicySlice` wrapper is **Story 2.4** — it will carry the constitution (or its formulas) and call this same `interpret()`. Introducing the `PolicySlice` type here would front-run 2.4's `RoundOpened` pin; the interpreter signature must stay additive so 2.4 wraps rather than rewrites. _[Story 2.1 out-of-scope → 2.4; architecture.md D33.b line 265.]_
> - **`ctx` = a `PolicyContext` struct of already-computed numeric inputs** (the runtime values the formulas consume, e.g. per-signal evidence scores, grounding strength, a consent tally, elapsed-window millis). The interpreter **does not gather inputs** — later epics (7 weighted/consent fold, 8 lazy-consensus) supply them; 2.2 owns the `PolicyContext` field shape and later epics adapt to it additively. Keep `ctx` fields `Decimal`/`u64`/small enums only — no float, no I/O handles, no time source. _[architecture.md D33.b "policy_inputs" line 264; Story 2.1 Dev Note #6 boundary.]_
> - **`PolicyOutcome`** = a plain value struct bundling each formula's evaluated result (weight `Decimal`, grounding pass/fail `bool`, an `ApprovalDecision` enum, vote budget `Decimal`, a lazy-window state). No `serde`/`sqlx` derives (D30) — `Debug, Clone, PartialEq, Eq` only. `CanonicalEncode` for `PolicyOutcome` is **only** needed if a test hashes it; otherwise defer.
> - **Total over the declared domain** = for every constructible `(&Constitution, PolicyContext)` the function returns a `PolicyOutcome` and never panics, never diverges. Use **checked/explicit** `Decimal` arithmetic; `Decimal` add/mul cannot overflow for the parameter/input ranges, but the total-ness proof is: exhaustive `match` (no `_` arm), no recursion, no loop over unbounded input, no `unwrap`/`expect`/`panic` on the valid domain, no float. Division (if any) guards divide-by-zero by construction or returns a defined outcome variant (never panics). _[architecture.md D33.b line 272 "total and bounded".]_
> - **`INTERPRETER_VERSION`** = a `pub const INTERPRETER_VERSION: u32` in `domain/constitution`. It is **the policy-eval-surface version** — distinct from `reducer_version` (the fold; not yet materialized as a constant) and `schema_version` (payload; already on `EventHeader`). Same bytes + different interpreter rounding/precedence ⇒ different decision, so the version pins the eval surface into the replay fingerprint `decision = f(constitution_bytes, interpreter_version, policy_inputs)`. _[architecture.md D33.b line 266.]_
> - **Determinism proof** = `interpret` is called ≥2× on identical inputs → byte-identical `PolicyOutcome` (and, where hashed, identical hash); no `HashMap` **iteration** feeds the outcome (point lookups only); no locale/`to_lowercase`/format-based branching; no float anywhere. _[architecture.md D33.b line 264 "no float, map-order, or locale dependence".]_

**AC2 — Keystone self-check: folded_hash == pinned_hash or poison → halt (real constitution, perturbation positive control)**
**Given** the keystone self-check (D33.b) — run against a **real constitution instance, not a toy** (Murat's condition)
**When** the system replays from genesis and independently re-folds the constitution
**Then** `folded_hash == pinned_hash` or the round is **poison → halt**, with a perturbation **positive control** (mutate one byte → the check halts).

_[Source: epics.md#Story-2.2 lines 611–614.]_

> **AC2 scope (story-resolved):**
> - **Self-check function = pure `domain/constitution`.** Signature ≈ `fn constitution_self_check(folded: &Constitution, pinned: Hash) -> SelfCheck` where `SelfCheck` is `Match` or `Poison { folded: Hash, pinned: Hash }`. `Match` iff `constitution_version(folded) == pinned`. The **caller halts** the round on `Poison` (2.2 returns the outcome; the round-halt wiring is 2.4's `RoundOpened` path — 2.2 proves the invariant + positive control). Keep the domain function pure (returns an enum; does **not** itself `panic!` — panicking is AC3's CAS-miss discipline, a distinct mechanism). _[architecture.md D33.b line 268 "folded_hash == pinned_hash or the round is poison → halt".]_
> - **"replays from genesis and independently re-folds"** — Story 2.2 has **no `ConstitutionAmended` events yet** (those are Story 2.3), so the fold from genesis is the identity fold: `fold_constitution_from_genesis(&[]) == default_constitution_0()`. Deliver a pure `fold_constitution_from_genesis(amendments: &[...]) -> Constitution` that today folds an **empty** amendment list to the genesis seed; Story 2.3 extends it to fold real `ConstitutionAmended` deltas. The self-check re-folds independently, recomputes `constitution_version`, and compares to the pinned hash. _[architecture.md D33.b line 268 "reusing the D13 replay gate"; Story 2.1 out-of-scope → 2.3.]_
> - **"real constitution instance, not a toy" (Murat's condition)** = the self-check test and the two-pole gate use `default_constitution_0()` / `reference_constitution()` (the real seed) — **never** a hand-fabricated minimal `Constitution`. _[epics.md#Story-2.2 line 611.]_
> - **Perturbation positive control** = flip exactly **one byte** of the canonical bytes (or one `Decimal` parameter) so `folded_hash != pinned_hash` → the self-check returns `Poison` (the "halt"). Delivered as (a) a unit test in the constitution module, (b) a **discoverable two-pole test** `constitution_folded_pinned_two_pole_rejects_mutant` in `xtask/tests/`, and (c) an inverted-assertion `pc_constitution_folded_pinned` in `cargo xtask verify`. _[architecture.md gate row line 349 "perturb → panic"; sprint-status ATDD convention.]_

**AC3 — CAS miss panics; never falls back to "current"**
**Given** the content-addressed constitution store
**When** a referenced constitution hash is missing
**Then** the lookup **panics — it never falls back to "current"** (silent drift is structurally prevented).

_[Source: epics.md#Story-2.2 lines 616–618.]_

> **AC3 scope (story-resolved):**
> - **Story 2.1 assigned the *event-sourced content-addressed store* (Pg-backed, migration 0004) to Story 2.3.** To keep 2.2 a pure-domain story AND satisfy AC3 with a real test, 2.2 delivers only the **fail-closed lookup contract as a pure helper**, not the store infrastructure. Signature ≈ `fn resolve_constitution<'a>(store: &'a impl ConstitutionResolve, hash: Hash) -> &'a Constitution` (or a free fn over a `HashMap<Hash, Constitution>` reference) whose body is `store.get(&hash).unwrap_or_else(|| panic!("constitution CAS miss for {hash}: never fall back to current (D33.b)"))`. **The panic IS the contract.** There is no `.or(current)` branch anywhere. _[architecture.md D33.b line 267 "a CAS miss panics — never fall back to current".]_
> - **`ConstitutionResolve`** = a tiny in-crate trait or a plain `&HashMap<Hash, Constitution>` — **not** an `application` port and **not** an adapter. Story 2.3 introduces the real `ConstitutionStorePort` + Pg adapter + `ConstitutionGenesis`/`ConstitutionAmended` events **around this same panic-on-miss contract**. Do **not** add anything to `crates/application/ports` or `crates/adapters` in this story. _[Story 2.1 out-of-scope → 2.3; architecture.md line 509 migration 0004 is 2.3.]_
> - **Positive control** = `resolve_constitution(&store_without_the_hash, absent_hash)` **panics** (proven via `std::panic::catch_unwind` returning `Err`), while `resolve_constitution(&store_with_the_hash, present_hash)` returns the constitution (`Ok`). Same two-pole shape as `panic_adapter_two_pole_rejects_mutant`. Delivered as unit test + `pc_constitution_cas_miss_panics` in `cargo xtask verify`. _[determinism_two_pole.rs `PanicAdapter` pattern.]_

## Tasks / Subtasks

- [x] **Task 1 — Total, deterministic `interpret()` + `PolicyOutcome` + `INTERPRETER_VERSION` (AC1)**
  - [x] In `crates/domain/src/constitution/mod.rs`, add `pub const INTERPRETER_VERSION: u32 = 1;` with a doc comment stating it is the **policy-eval-surface** version (distinct from `reducer_version`/`schema_version`), and that a bump is required whenever interpreter rounding/precedence/semantics change (SHAPE variant additions bump `reducer_version`, not this). _[architecture.md D33.b line 266.]_
  - [x] Add the `PolicyContext` input struct — already-computed numeric inputs the formulas consume. Suggested fields (all `Decimal`/`u64`/small enum — **no float, no I/O, no time source**):
    ```rust
    pub struct PolicyContext {
        // WeightFormula inputs (per-signal scores in [0,1]-ish Decimal)
        pub evidence: Decimal,
        pub intensity: Decimal,
        pub relevance: Decimal,
        pub expertise: Decimal,
        // GroundingFormula input
        pub grounding_strength: Decimal,
        // ApprovalPolicy inputs (a consent tally)
        pub approvals: Decimal,
        pub participants: Decimal,
        pub electorate: Decimal,
        // LazyConsensusPolicy input
        pub elapsed_ms: u64,
    }
    ```
    Document that later epics (7 consent/weighting, 8 lazy-consensus) **source these fields from events** (Story 2.4) and may extend the struct additively; 2.2 owns the initial shape.
  - [x] Add the `PolicyOutcome` result struct + `ApprovalDecision` + `LazyWindowState` enums (SHAPE-style, closed):
    ```rust
    pub struct PolicyOutcome {
        pub weight: Decimal,
        pub grounding_passes: bool,
        pub approval: ApprovalDecision,
        pub vote_budget: Decimal,
        pub lazy_window: LazyWindowState,
    }
    pub enum ApprovalDecision { Approved, Rejected, QuorumUnmet }
    pub enum LazyWindowState { Active, Backstop, Closed }
    ```
    No `serde`/`sqlx` derives (D30) — `Debug, Clone, PartialEq, Eq` only.
  - [x] Implement the per-formula pure evaluators as **exhaustive `match` methods** (one arm per SHAPE variant, **no `_` arm**) — these are the "no evaluator" match arms, not a generic engine:
    - `WeightFormula::weight(&self, ctx) -> Decimal` → `LinearV1 { w_evidence, w_intensity, w_relevance, w_expertise }` ⇒ `w_evidence*ctx.evidence + w_intensity*ctx.intensity + w_relevance*ctx.relevance + w_expertise*ctx.expertise`.
    - `GroundingFormula::passes(&self, ctx) -> bool` → `StepV1 { required_strength }` ⇒ `ctx.grounding_strength >= required_strength`.
    - `ApprovalPolicy::decide(&self, ctx) -> ApprovalDecision` → `ConsentV1 { threshold, quorum, supermajority_fallback }` ⇒ **quorum first** (`participants/electorate < quorum` ⇒ `QuorumUnmet`), then consent ratio vs `threshold` ⇒ `Approved`/`Rejected`. **Guard divide-by-zero** on `electorate`/`participants == 0` by returning `QuorumUnmet` (never panic). `supermajority_fallback` is carried but the full fallback rule is Epic 7 — document that 2.2 wires the field and Epic 7 (7-3 consent decision-rule) completes the fallback branch; keep the `match` exhaustive and total today.
    - `VoteBudgetPolicy::budget(&self) -> Decimal` → `FixedPerRoundV1 { budget }` ⇒ `budget`.
    - `LazyConsensusPolicy::window_state(&self, ctx) -> LazyWindowState` → `OpportunityBasedV1 { active_window_ms, backstop_window_ms }` ⇒ compare `Decimal::from(ctx.elapsed_ms)` against the two windows ⇒ `Active`/`Backstop`/`Closed`.
  - [x] Implement `pub fn interpret(constitution: &Constitution, ctx: &PolicyContext) -> PolicyOutcome` composing the five evaluators. Pure, total, no float, no recursion, no loop, no `unwrap`/`panic`.
  - [x] Export the new public items from `crates/domain/src/lib.rs` (extend the existing `pub use crate::constitution::{ ... }` re-export block — mirror how `Constitution`/`WeightFormula`/etc. are already re-exported).

- [x] **Task 2 — folded==pinned self-check + genesis fold (AC2)**
  - [x] Add `pub fn fold_constitution_from_genesis(amendments: &[ConstitutionDelta]) -> Constitution`. **In 2.2 the amendment type does not exist yet** — implement the identity fold over an **empty slice type**: use `amendments: &[core::convert::Infallible]` **or** a private empty marker, so the function today only accepts `&[]` and returns `default_constitution_0()`. Simplest concrete form: `pub fn fold_constitution_from_genesis() -> Constitution { default_constitution_0() }` with a doc note that Story 2.3 adds the `amendments: &[ConstitutionAmended]` parameter and the real fold. **Pick the zero-arg form to avoid inventing a placeholder delta type** — 2.3 changes the signature additively. Document the decision inline.
  - [x] Add `pub enum SelfCheck { Match, Poison { folded: Hash, pinned: Hash } }` (`Debug, Clone, PartialEq, Eq`).
  - [x] Add `pub fn constitution_self_check(folded: &Constitution, pinned: Hash) -> SelfCheck` — returns `Match` iff `constitution_version(folded) == pinned`, else `Poison { folded: constitution_version(folded), pinned }`. **Pure** — returns the enum, does not `panic!` (halting is the caller's job; the enum makes "poison" a first-class value).
  - [x] Unit tests in `constitution::tests`:
    - `self_check_matches_when_folded_equals_pinned`: `constitution_self_check(&fold_constitution_from_genesis(), constitution_version(&default_constitution_0()))` ⇒ `Match`. **Uses the real seed (Murat's condition), not a toy.**
    - `self_check_poisons_on_one_byte_perturbation`: take the real pinned hash, perturb one `Decimal` parameter in a cloned constitution (e.g. `w_evidence` 0.25→0.26), self-check the mutant against the original pinned hash ⇒ `Poison`.

- [x] **Task 3 — CAS-miss-panics fail-closed lookup (AC3)**
  - [x] Add the pure fail-closed resolver. Concrete form: `pub fn resolve_constitution(store: &std::collections::HashMap<Hash, Constitution>, hash: Hash) -> &Constitution { store.get(&hash).unwrap_or_else(|| panic!("constitution CAS miss for {hash}: never fall back to current (D33.b)")) }`. **Only point lookups** (no iteration → no map-order leak). There is **no** `.or(current)` fallback anywhere — the panic is the whole point.
    - `HashMap` point-`get` is deterministic and iteration-order never feeds a hash, so it does not violate the determinism lint. Do **not** add a `ConstitutionStorePort` to `application` or an adapter — Story 2.3 owns that.
  - [x] Unit tests in `constitution::tests`:
    - `resolve_constitution_returns_present`: a map containing `constitution_version(&seed) → seed` resolves the hash to `&seed`.
    - `resolve_constitution_panics_on_miss` (`#[should_panic(expected = "CAS miss")]`): resolving an absent hash panics.

- [x] **Task 4 — Gate registry: flip the two Epic-2 rows to Implemented + two-pole evidence (AC1, AC2)**
  - [x] In `xtask/src/gates/mod.rs` `REGISTRY`, change the two rows this story owns from `Pending`/`Suite(None)` to `Implemented`/`Suite(Some(MutationEvidence { two_pole_test: "…" }))`:
    - `ConstitutionFoldedHashPinned` → `two_pole_test: "constitution_folded_pinned_two_pole_rejects_mutant"` (AC2).
    - `ConstitutionInterpreterDeterminism` → `two_pole_test: "constitution_interpreter_two_pole_rejects_mutant"` (AC1).
    - **Leave `FirstRealPortProvesMetaLoop`, `ConstitutionAdmissibilityValidator`, `ConstitutionPolicyInputSourced` as `Pending`** — they belong to Stories 2.3 (meta-loop producer), 2.5 (validator), 2.4 (policy-input sourcing). Only flip the two rows this story delivers.
  - [x] Create `xtask/tests/constitution_two_pole.rs` with **default-on** `#[test]` fns (no `#[cfg]`, no `#[ignore]` — the `TWO_POLE_TEST_SEARCH_PATHS` scanner ignores gated/ignored tests) whose **names exactly match** the `MutationEvidence` strings above. Follow `xtask/tests/determinism_two_pole.rs` structure:
    - `constitution_folded_pinned_two_pole_rejects_mutant`: **GREEN pole** — `constitution_self_check(&fold_constitution_from_genesis(), reference_constitution_sha256())` is `Match`. **RED pole** — a one-byte/one-parameter mutant constitution self-checked against the real pinned hash returns `Poison` (assert the mutant is rejected). Import via `ideapot_domain::...` (xtask already depends on `ideapot-domain`).
    - `constitution_interpreter_two_pole_rejects_mutant`: **GREEN pole** — `interpret(&seed, &ctx)` called twice yields byte-identical `PolicyOutcome` (determinism). **RED pole** — a **mutant** interpretation path that differs in a contract-relevant way (e.g. a locally-defined "float-rounded" or field-swapped weight computation) produces a **different** outcome than the real `interpret`, proving the determinism assertion is not vacuous. Mirror the "real vs mutant produce distinguishable results, real is stable" shape of `clock_rng_id_two_pole_rejects_mutant`.
  - [x] Confirm `cargo xtask verify`'s `Gate registry consistency` step (`check_epic_complete` / `check_port_mutation_evidence`) stays green. **Note:** because `COMPLETED_THROUGH_EPIC = 1`, Epic-2 rows are not yet enforced by `check_epic_complete`; but `check_port_mutation_evidence` **does** check every `Implemented` Port row regardless of epic — so once flipped to `Implemented`, the two two-pole test names **must** be discoverable or CI reds. Verify discoverability (the scanner walks `xtask/tests`).

- [x] **Task 5 — Positive controls in `cargo xtask verify` (AC1, AC2, AC3)**
  - [x] Add inverted-assertion `pc_*` fns in `xtask/src/main.rs` (follow `pc_panic_adapter_panics_on_clock` / `pc_golden_replay_mutant` / `pc_drop_rebuild_identical`), wired into the `verify` run-list under the `// --- positive controls ---` section, and backstopped by `run_meta_guard()`'s string-grep (add the new `pc_` fn names / marker strings to the meta-guard list if it enumerates them):
    - `pc_constitution_folded_pinned`: perturb one byte/parameter → assert `constitution_self_check` returns `Poison` (inverted: `Match` ⇒ `Err("did NOT poison on perturbation")`, `Poison` ⇒ `Ok(())`).
    - `pc_constitution_interpreter_determinism`: assert `interpret` on identical inputs is byte-identical AND a deliberately-divergent mutant computation differs (inverted: identical mutant ⇒ `Err`).
    - `pc_constitution_cas_miss_panics`: `catch_unwind(|| resolve_constitution(&empty_store, absent_hash))` ⇒ `Err` means it panicked ⇒ `Ok(())`; if it returned ⇒ `Err("CAS miss did NOT panic")`.
  - [x] Ensure the meta-guard (`run_meta_guard`, xtask/src/main.rs:765) still passes — it string-greps that the positive-control functions exist with their expected markers (neuter-resistant discipline per the ATDD convention memory).

- [x] **Task 6 — ATDD red-phase scaffold (P1 — sprint-status `atdd_required: 2-2 = P1`)**
  - [x] Per the repo's red-phase convention ([[ideapot-rust-atdd-redphase-convention]]): write `crates/domain/tests/constitution_interpreter_atdd_red.rs` gated by `#![cfg(feature = "atdd_red")]`, with `atdd_red = []` already declared (or add it) in `crates/domain/Cargo.toml [features]`. Feature OFF (default) ⇒ empty test binary ⇒ tree stays green; `cargo test -p ideapot-domain --features atdd_red` ⇒ RED until implemented.
  - [x] Red-phase `#[test]` scaffolds must cover the **P1 scenarios** for this story (the two gate invariants + totality): interpreter determinism (same bytes+version ⇒ same outcome), folded==pinned Match on genesis, folded!=pinned Poison on perturbation, CAS-miss panic, interpreter totality over representative boundary inputs (zero electorate ⇒ `QuorumUnmet` not panic; max windows; equal-to-threshold boundary).
  - [x] Once the impl is green, **lift** the scaffold bodies into `constitution::tests` (`use super::*;`) and delete the `atdd_red` scaffold file + feature per the convention's "preferred permanent home." (Positive controls stay in `xtask` `pc_*`, NOT as `#[cfg(test)]` tests — they are neuter-resistant there.)

- [x] **Task 7 — Golden vectors for the interpreter outcome (AC1 determinism, optional-but-recommended)**
  - [x] If `PolicyOutcome` gets a `CanonicalEncode` impl (only if a test hashes it), freeze a golden vector `domain/tests/golden/policy_outcome.{canonical.hex,sha256.hex,input}` for `interpret(default_constitution_0(), <fixed ctx>)`, plus a mutant-encoder rejection test — same pattern as `constitution_golden.rs`. **If `PolicyOutcome` is NOT hashed**, skip this task and rely on `PartialEq` byte-identity in the determinism tests; document the choice. Do not add speculative golden infrastructure the ACs don't require.

- [x] **Task 8 — Full verification + regression sweep (AC1, AC2, AC3)**
  - [x] `cargo test -p ideapot-domain` — all constitution unit tests + existing 49 pass.
  - [x] `cargo test --workspace` — no regressions (Epic 1 + 2.1 suites stay green; 4 Docker-gated Pg tests remain ignored).
  - [x] `cargo test -p xtask` — the two-pole tests pass; `constitution_two_pole::*` GREEN and RED poles both assert.
  - [x] `cargo test -p ideapot-domain --features atdd_red` — RED before impl, GREEN after (Task 6 lift).
  - [x] `cargo xtask verify` — **all** gates green, including the newly-`Implemented` `ConstitutionFoldedHashPinned` / `ConstitutionInterpreterDeterminism` mutation-evidence checks and the three new `PC:` rows. The watermark gate stays green (`COMPLETED_THROUGH_EPIC = 1` already matches `epic-1: done`; this story does **not** touch the watermark — Epic 2 is not closing out).
  - [x] `cargo build -p ideapot-server --features server`, `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` — both succeed (Guard B: constitution types stay wasm-clean, pure domain).
  - [x] `cargo clippy --workspace -- -D warnings` and `cargo fmt --check` clean on every file this story touches (the pre-existing `while_let_on_iterator` + fmt drift noted in 2.1 were fixed in commit `321ec0a "fix : watermark and clippy"` — confirm the tree is clean; if any residual pre-existing failure appears, reproduce against the pre-story tree via `git stash` before attributing it here).

### Review Findings

_(bmad-code-review — 2026-07-06, staged diff vs `321ec0a`, `review_mode: full`)_

**Decision needed — RESOLVED via team consensus (Winston/Murat/Amelia round-table, 2026-07-06; tie-break: per spec, long-term correctness):**

- Unbounded `Decimal` arithmetic in `WeightFormula::weight`/`ApprovalPolicy::decide` — **patch now, not deferred to 2.5.** Story 2.5's admissibility validator (epics.md:669-671) scopes to proposed *constitution amendments* (weight/threshold/quorum PARAMETER data), not per-round `PolicyContext` runtime tallies — "defer to 2.5" was a category error; the gap would fall between stories, owned by neither.
- `INTERPRETER_VERSION` never embedded in `PolicyOutcome` / never exercised by a version-drift test — **patch now** with a test-only positive control. `PolicyOutcome`'s public shape stays unchanged: embedding the pin into the persisted replay fingerprint remains Story 2.4's `RoundOpened`/`PolicySlice` job per D33.b (architecture.md:264-267).

**Patch:**

- [x] [Review][Patch] `WeightFormula::weight`/`ApprovalPolicy::decide` unchecked `Decimal` arithmetic can panic on extreme-but-constructible `PolicyContext` — use `checked_mul`/`checked_add` in `weight()` mapping overflow to `Decimal::ZERO`, and `checked_div` in `decide()` mapping overflow to `ApprovalDecision::QuorumUnmet` (the same conservative-total precedent the code already applies to `electorate == 0`); no `PolicyOutcome`/`ApprovalDecision` shape change. Add a doc-comment on both overflow branches noting the outcome is "arithmetic-degenerate," indistinguishable by type from a genuine reject/no-weight — flagged per Murat's testability caveat, not solved (would require a new variant, which the team rejected to preserve the 2.4/2.5 additive-boundary promise). [crates/domain/src/constitution/mod.rs:353-367,388-411]
- [x] [Review][Patch] Add a version-drift positive control proving `INTERPRETER_VERSION`/interpreter semantics are load-bearing — fails if rounding/precedence changes without a version bump, or the const bumps without any test noticing; `PolicyOutcome` shape unchanged. [crates/domain/src/constitution/mod.rs; xtask/src/main.rs pc_* list]
- [x] [Review][Patch] Unused imports in `constitution_two_pole.rs` contradict the claimed `clippy -D warnings` clean state [xtask/tests/constitution_two_pole.rs:13-17]
- [x] [Review][Patch] `ApprovalPolicy::decide` untested at the exact `consent_ratio == threshold` boundary [crates/domain/src/constitution/mod.rs:846-871]
- [x] [Review][Patch] `unreachable!()` in `self_check_poisons_on_one_byte_perturbation` gives an unreadable panic on regression instead of a clean assertion [crates/domain/src/constitution/mod.rs:1036-1053]
- [x] [Review][Patch] Test/doc-comment language ("one byte", "swaps … coefficients") doesn't match the actual Decimal-parameter-value mutation used [crates/domain/src/constitution/mod.rs:1036-1053; xtask/tests/constitution_two_pole.rs:90-91,108-124]
- [x] [Review][Patch] Dev Agent Record overstates the `lib.rs` re-export count (13 claimed, 10 actual) [_bmad-output/implementation-artifacts/2-2-deterministic-total-interpreter-the-folded-pinned-self-check.md Completion Notes, Task 1]

**Deferred:**

- [x] [Review][Defer] `LazyConsensusPolicy::window_state` silently accepts `active_window_ms >= backstop_window_ms`, making `Backstop` unreachable [crates/domain/src/constitution/mod.rs:430-446] — deferred, pre-existing (parameter-domain validation is Story 2.5's explicit scope; same root cause already tracked in the 2.1 review's "no validation of numeric parameter domains … backstop < active window" deferral)
- [x] [Review][Defer] `ApprovalPolicy::decide` silently accepts `participants > electorate` (ratio > 1.0) without documenting the precondition [crates/domain/src/constitution/mod.rs:388-411] — deferred, pre-existing (parameter-domain validation is Story 2.5's explicit scope)

**Dismissed as noise (3):** `reference_constitution_sha256` "unexported" risk — false positive, the function is already public at `lib.rs:431` outside this diff's hunk (pre-existing from Story 2.1); `VoteBudgetPolicy::budget(&self)` lacking a `ctx` param — matches the story's own literal spec text verbatim; `PolicyContext` field group comments using `//` not `///` — matches the story's own suggested code sample verbatim.

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **This is a pure domain story — Pattern 0 is non-negotiable, same as 2.1.** Everything lands in `crates/domain/src/constitution/mod.rs` (+ `lib.rs` re-exports) + `xtask/` (gate registry, two-pole tests, positive controls). **Zero** I/O, `std::time`, `rand`, `std::fs`, `serde_json`, or float in the domain code. The interpreter reads only `Decimal`/`u64`/enums. _[Source: domain/src/lib.rs; clippy.toml; architecture.md Pattern 0 line 386; Story 2.1 Dev Note #1.]_

2. **Do NOT build an evaluator.** AC1's "interpreter" is a set of `match` arms + `Decimal` arithmetic — NOT an `eval()`, expression tree, AST, interpreter loop, or DSL. The existing module doc (mod.rs:9–14) already promises "no `eval`, `Expr`, `Ast`, or interpreter-shaped type"; keep that promise. `interpret()` and the per-formula methods are exhaustive `match`es with **no `_` wildcard arm** — adding a SHAPE variant without an arm is a compile error, which is the totality/closed-world guarantee. _[Source: architecture.md D33.b line 264, 272; mod.rs:9–14; Story 2.1 AC3.]_

3. **`policy_slice` in the epic AC = `&Constitution` in this story; `PolicySlice` is Story 2.4.** The epic's `interpret(policy_slice, ctx)` signature names a `PolicySlice` that does not exist until 2.4's `RoundOpened` pin. Building it here front-runs 2.4 and risks a churn/rewrite when the `RoundOpened` embedding lands. **Take `&Constitution`.** Story 2.4 will introduce `PolicySlice` (carrying the constitution/formulas) and call this same `interpret()` — additive, no rewrite. Note this boundary explicitly in the interpreter doc-comment. _[Source: Story 2.1 out-of-scope → 2.4; architecture.md D33.b line 265; epics.md#Story-2.4 lines 641–659.]_

4. **The content-addressed *store* (Pg, migration 0004, Genesis/Amended events) is Story 2.3 — 2.2 delivers only the panic-on-miss *contract*.** AC3 must be testable now, so implement the fail-closed lookup as a **pure helper over an in-memory `HashMap<Hash, Constitution>`** whose miss path `panic!`s. Do **not** add a `ConstitutionStorePort` to `crates/application/ports`, do **not** add an adapter, do **not** create migration `0004`. Story 2.3 wraps the real store around this exact "miss ⇒ panic, never current" contract. _[Source: Story 2.1 out-of-scope → 2.3; architecture.md line 509; D33.b line 267.]_

5. **The genesis fold has nothing to fold yet — keep it the identity, zero-arg.** No `ConstitutionAmended` type exists until 2.3. Implement `fold_constitution_from_genesis() -> Constitution` returning `default_constitution_0()`; **do not invent a placeholder `ConstitutionDelta`/amendment type** to make it take a slice — that would collide with 2.3's real event type. 2.3 changes the signature to `fold_constitution_from_genesis(amendments: &[ConstitutionAmended]) -> Constitution` additively. Document this in the fn doc. _[Source: Story 2.1 out-of-scope → 2.3; architecture.md D33.b line 268.]_

6. **Self-check returns an enum; it does NOT panic. CAS-miss DOES panic. Two distinct fail-closed mechanisms — do not merge them.** AC2's "poison → halt" = a first-class `SelfCheck::Poison` value the *caller* acts on (round-halt wiring is 2.4). AC3's "CAS miss panics" = a hard `panic!` at the lookup site (the D29 replay-panic-adapter philosophy: silent drift is structurally impossible). Keeping the self-check pure (enum, no panic) lets 2.4 decide the halt policy; keeping the CAS-miss a panic makes "fall back to current" unrepresentable. _[Source: architecture.md D33.b lines 267–268; Story 1.3b PanicClock philosophy.]_

7. **Two-pole mutation tests live in `xtask/tests/`, NOT the domain crate.** The gate scanner (`TWO_POLE_TEST_SEARCH_PATHS = ["xtask/tests", "xtask/src/gates", "crates/adapters/tests"]`) only discovers **default-on** `#[test]` fns in those paths — `#[cfg(...)]`-gated or `#[ignore]`d tests are invisible (proven by `b_u8b`/`b_u8c`). The `MutationEvidence::two_pole_test` string must **exactly** match the fn name, or `check_port_mutation_evidence` reds via `UndiscoverableTest`. `xtask/Cargo.toml` already depends on `ideapot-domain`, so import the interpreter/self-check directly. _[Source: xtask/src/gates/mod.rs:132, 267–297, 301–368; xtask/tests/determinism_two_pole.rs.]_

8. **Flipping a gate row to `Implemented` is enforced immediately by `check_port_mutation_evidence`, not just at epic closeout.** `check_epic_complete` only checks rows at/under `COMPLETED_THROUGH_EPIC` (=1), so Epic-2 rows are *not* forced Implemented yet — but `check_port_mutation_evidence` iterates **every** `Implemented` Port row regardless of epic and reds if its named test is undiscoverable. So the moment you set `status: Implemented, suite: Suite(Some(...))`, the two-pole test **must** exist and be discoverable in the same PR. Do the registry flip and the `xtask/tests/constitution_two_pole.rs` file together. _[Source: xtask/src/gates/mod.rs:224–297.]_

9. **Do NOT touch `COMPLETED_THROUGH_EPIC` or the watermark.** Epic 2 is not closing out with this story (2.3/2.4/2.5 remain). Leaving the three other Epic-2 rows `Pending` is correct and CI-green (the watermark is 1). The `b_u3_epic_complete_is_green_at_current_watermark` test pins `COMPLETED_THROUGH_EPIC == 1` — do not disturb it. _[Source: xtask/src/gates/mod.rs:125, 485–498; sprint-status.yaml:71 epic-2 in-progress.]_

10. **`INTERPRETER_VERSION` is a NEW third version axis surface — keep it distinct from `schema_version` and the (future) `reducer_version`.** `schema_version` already exists on `EventHeader` (payload upcasters). `reducer_version` (the fold) is referenced in prose but not yet a constant — do **not** create it here (Story 2.3 owns the version-axes triad on the aggregate). 2.2 introduces **only** `INTERPRETER_VERSION` (policy-eval surface). A future change to interpreter rounding/precedence bumps this; a SHAPE variant addition bumps `reducer_version` (2.3). _[Source: architecture.md D33.b lines 264–271; kernel/src/hashchain.rs:34 schema_version; Story 2.1 Dev Note #7.]_

11. **`ApprovalPolicy::decide` and `LazyConsensusPolicy::window_state` touch Epic 7/8 territory — implement the substrate, not the feature.** 2.2 owns the *pure evaluation* the later folds read; Epic 7 (7-3 consent decision-rule) and Epic 8 (8-2 lazy-consensus) own the *convergence process* that supplies inputs and acts on outcomes. Implement a total, correct pure `decide`/`window_state` now (real, not a stub — Murat's condition), but do **not** build the vote-collection fold, the objection model, or the clock-freeze kill-switch. Note in doc-comments which epic completes each consuming path (`supermajority_fallback` full branch → 7-3). _[Source: epics.md Epic 7/8; architecture.md line 264 "the interpreter … read by later folds"; Story 2.1 project-structure note lines 304–306.]_

12. **Guard B / wasm-clean by construction.** Interpreter + self-check + resolver are pure domain (kernel primitives only), so the web wasm build stays clean — but verify with `--target wasm32-unknown-unknown` (Epic 1 retro: "WASM targets must be compiled on every change"). _[Source: architecture.md Pattern 5 / AR-4; epic-1-retro-2026-07-03.md §4; Story 2.1 Dev Note #12.]_

13. **Commit message pattern:** use the story key `2-2-deterministic-total-interpreter-the-folded-pinned-self-check`. _[Source: Story 2.1 Dev Note #11.]_

14. **`Decimal` comparisons and normalization.** Use `rust_decimal::Decimal` ordering (`>=`, `<`) directly — it is total and exact (no float). For any hashed outcome, `.normalize()` is applied by the canonical encoder (as in 2.1); for `PartialEq`-based determinism checks, construct `PolicyContext`/`PolicyOutcome` from `Decimal::new(m, s)` literals so scale is explicit. `Decimal::from(u64)` for `elapsed_ms`. _[Source: architecture.md Pattern 1 line 405 Decimal normalize; kernel/src/canonical.rs; Story 2.1 Dev Note #4.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. New interpreter code stays in `domain/constitution`, depending only on `kernel` (`Decimal`, `Hash`, `sha256`, `CanonicalEncode`). `xtask` (a build tool, outside the runtime graph) depends on `ideapot-domain` for the two-pole tests. No layering violation. _[Source: architecture.md AR-4; xtask/Cargo.toml.]_
- **Guard A / Guard B:** no adapters→domain edge; web wasm links neither `adapters` nor `application`. Constitution interpreter is wasm-clean (pure). _[Source: architecture.md Pattern 5.]_
- **Pattern-0 (domain purity):** interpreter/self-check/resolver use only `kernel` types + `std::collections::HashMap` (point-lookup only). No I/O, no serde_json, no float, no time, no rand. _[Source: clippy.toml; domain/src/lib.rs deny-set.]_
- **Pattern-1 (canonical serialization):** the self-check reuses `constitution_version()` = `sha256(canonicalize(&Constitution))` from 2.1 unchanged; any new `CanonicalEncode` (only if `PolicyOutcome` is hashed) follows the extern-tagged/alphabetical/Decimal-normalize spec + a mutant-encoder golden test. _[Source: architecture.md Pattern 1; constitution/mod.rs:117–286.]_
- **D11 (deterministic numerics):** `Decimal` only; total exact comparisons; no float rounding surface. _[Source: architecture.md D11 line 87.]_
- **D30 (functional core):** no `serde`/`sqlx`/`tracing` derives on `PolicyOutcome`/`PolicyContext`/`SelfCheck` and the new enums. Pure value types. _[Source: architecture.md D30 line 192; Story 2.1 Dev Note #2.]_
- **D33.b (deterministic interpreter + replay honesty):** total/bounded interpreter, `interpreter_version` pinned into the fingerprint, folded==pinned self-check (poison→halt), CAS-miss panics. This story realizes D33.b's four bullets modulo the parts explicitly deferred to 2.3/2.4. _[Source: architecture.md D33.b lines 264–272.]_
- **D29 / gate registry:** the two owned rows flip to `Implemented` with two-pole mutation evidence + `pc_*` positive controls, keeping the fail-closed registry honest. _[Source: architecture.md line 349–350; xtask/src/gates/mod.rs.]_

### Library / framework requirements

- **`rust_decimal::Decimal`** — re-exported from `kernel`; all interpreter arithmetic and `PolicyContext`/`PolicyOutcome` numerics. No new dep. _[Source: kernel/src/lib.rs; Story 2.1 Dev Note.]_
- **`std::collections::HashMap`** — for the AC3 in-memory resolver only (point lookups). No new dep. Iteration order never feeds a hash. _[Source: AC3 scope.]_
- **`std::panic::catch_unwind`** — in tests/positive-controls to assert the CAS-miss panic and interpreter determinism, exactly as `determinism_two_pole.rs` uses it for `PanicAdapter`. _[Source: xtask/tests/determinism_two_pole.rs.]_
- **No new crate members, no new runtime dependencies.** Everything is a new `mod`-level addition inside existing crates (`domain`, `xtask`). _[Source: architecture.md crate structure lines 490–542.]_

### File structure requirements

**Modified files:**
- `crates/domain/src/constitution/mod.rs` — add `INTERPRETER_VERSION`, `PolicyContext`, `PolicyOutcome` + `ApprovalDecision`/`LazyWindowState`, per-formula `match` evaluators, `interpret()`, `fold_constitution_from_genesis()`, `SelfCheck` + `constitution_self_check()`, `resolve_constitution()`, and their unit tests.
- `crates/domain/src/lib.rs` — extend the `pub use crate::constitution::{ ... }` re-export block with the new public items.
- `xtask/src/gates/mod.rs` — flip `ConstitutionFoldedHashPinned` + `ConstitutionInterpreterDeterminism` to `Implemented` + `Suite(Some(MutationEvidence { .. }))` (the two named tests). **Leave the other three Epic-2 rows Pending.**
- `xtask/src/main.rs` — add `pc_constitution_folded_pinned`, `pc_constitution_interpreter_determinism`, `pc_constitution_cas_miss_panics`; wire them into the `verify` run-list + `run_meta_guard` marker list.
- `crates/domain/Cargo.toml` — add `atdd_red = []` under `[features]` if not already present (Task 6).

**New files:**
- `xtask/tests/constitution_two_pole.rs` — default-on `#[test]` two-pole gate evidence: `constitution_folded_pinned_two_pole_rejects_mutant`, `constitution_interpreter_two_pole_rejects_mutant`.
- `crates/domain/tests/constitution_interpreter_atdd_red.rs` — `#![cfg(feature = "atdd_red")]` red-phase scaffold (deleted after the green lift, per convention).
- _(optional, Task 7)_ `crates/domain/tests/golden/policy_outcome.{canonical.hex,sha256.hex,input}` + a golden test — **only if `PolicyOutcome` is hashed**; otherwise omit.

**Unchanged (per scope — do NOT create/modify):**
- `crates/application/`, `crates/adapters/` — no `ConstitutionStorePort`, no adapter (Story 2.3).
- `crates/wire/` — no wire DTOs for interpreter types (deferred to first consumer).
- `crates/kernel/` — no changes (reuse `Decimal`, `Hash`, `sha256`, `CanonicalEncode`).
- `crates/web/`, `crates/server/`, `crates/daemon/`, `crates/cli/` — no changes (substrate epic, no UI by design).
- `migrations/` — no `0004_constitution.sql` (Story 2.3).
- `resources/constitution/constitution-0.toml` — unchanged (2.1 artifact).

### Testing requirements

**Tier 1 — Unit (ship with this story, in `constitution::tests`):**
- Interpreter determinism: `interpret(&seed, &ctx)` called ≥2× ⇒ identical `PolicyOutcome` (`PartialEq`).
- Interpreter totality/boundaries: zero `electorate`/`participants` ⇒ `ApprovalDecision::QuorumUnmet` (no panic); grounding strength exactly `== required_strength` ⇒ `passes == true`; `elapsed_ms` at/over each window boundary ⇒ correct `LazyWindowState`; weight = exact `Decimal` linear combination.
- Interpreter no-float/no-locale: outcomes constructed from `Decimal::new` literals; assert exact expected `Decimal` values.
- `INTERPRETER_VERSION` is referenced (a test asserting the fingerprint tuple includes it, or a doc-test) so it is not dead.
- Self-check `Match` on genesis (real seed); `Poison` on one-parameter perturbation.
- Resolver returns present hash; `#[should_panic(expected = "CAS miss")]` on absent hash.

**Tier 2 — Gate two-pole (in `xtask/tests/`, default-on, discoverable):**
- `constitution_folded_pinned_two_pole_rejects_mutant` — GREEN self-check `Match`, RED mutant `Poison`.
- `constitution_interpreter_two_pole_rejects_mutant` — GREEN real `interpret` stable, RED mutant computation diverges.

**Tier 3 — Positive controls (in `xtask/src/main.rs`, inverted-assertion `pc_*`, meta-guarded):**
- `pc_constitution_folded_pinned`, `pc_constitution_interpreter_determinism`, `pc_constitution_cas_miss_panics`.

**ATDD red-phase (Task 6, P1):** `constitution_interpreter_atdd_red.rs` gated by `atdd_red` — RED before impl, lifted to `constitution::tests` after green.

**Always-run verifications:**
- `cargo test -p ideapot-domain`, `cargo test --workspace`, `cargo test -p xtask`.
- `cargo xtask verify` (all gates + new PCs green; watermark untouched).
- `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` (Guard B).
- `cargo clippy --workspace -- -D warnings`, `cargo fmt --check` clean on touched files.

### Previous-story intelligence (Story 2.1 + Epic 1 retro)

- **2.1 established the exact substrate this story executes.** Reuse `constitution_version()`, `default_constitution_0()`, `reference_constitution()` / `reference_constitution_canonical_bytes()` / `reference_constitution_sha256()` (lib.rs:418–428) verbatim — the self-check and two-pole tests should call these, not re-derive hashes. _[Source: 2-1 story File List; constitution/mod.rs:293–325; lib.rs:418–428.]_
- **2.1's canonical encoding is field-order-independent (BTreeMap-backed).** So the self-check's hash is stable regardless of struct field order; the perturbation must change a **value**, not field order, to poison. _[Source: constitution/mod.rs:106–116, 412–434.]_
- **2.1's two documented deferrals now partly land here vs later:** "No validation of numeric parameter domains (negative weights, thresholds > 1)" → still **Story 2.5** (admissibility), NOT 2.2 — 2.2's interpreter must be *total even on out-of-domain inputs* (e.g. threshold > 1 just yields `Rejected`/`Approved` deterministically; it does not validate). Do not add validation here. _[Source: 2-1 Review Findings; epics.md#Story-2.5.]_
- **2.1's pre-existing CI failures (watermark mismatch, `while_let_on_iterator`) were FIXED in `321ec0a`.** The tree is clean at baseline; any new failure is attributable to this story (verify via `git stash` if in doubt). _[Source: git log 321ec0a "fix : watermark and clippy"; sprint-status.yaml action_items now `done`.]_
- **Epic 1 retro:** domain-purity lints catch regressions early; always compile wasm; finalize ATDD schemas only after core shapes are stable — so **write the `interpret`/`PolicyOutcome` shapes first, then the ATDD red-phase**, not the reverse. _[Source: epic-1-retro-2026-07-03.md §4–5; 2-1 Dev Note.]_
- **Golden vector + two-pole patterns are established** (`constitution_golden.rs`, `golden_two_pole.rs`, `determinism_two_pole.rs`) — copy their structure exactly. _[Source: 2-1 Task 2; xtask/tests/.]_

### Git intelligence (recent commits)

- `321ec0a fix : watermark and clippy` — **baseline.** Bumped `COMPLETED_THROUGH_EPIC` to 1 + fixed the `artifact/mod.rs` clippy lint + fmt drift. Tree is green; watermark gate passes. Do not re-touch these.
- `671bf00 2-1-constitution-as-data-model-shape-parameter-split` — the data model this story executes: 5 SHAPE enums, `Constitution` VO, `constitution_version()`, `default_constitution_0()`, golden vectors, `reference_constitution*()` fixtures.
- `2eefbae Retro epic 1`, `7447603 fix : dioxus compilation desktop`, `d376834 1-9 …` — Epic 1 closeout + comment anchoring.
- Patterns to reuse: `CanonicalEncode` extern-tagged nested-map impls, golden `include_bytes!`/`reference_*` fixtures, `xtask` two-pole GREEN/RED poles, `pc_*` inverted-assertion positive controls backstopped by `run_meta_guard`, gate-registry `Pending → Implemented` transitions with `MutationEvidence`.

### Out of scope (do NOT do here — push to the named story)

- `ConstitutionGenesis` / `ConstitutionAmended` event types, `DomainEvent` extension, cross-aggregate evolve arms, the **real** `fold_constitution_from_genesis(amendments)` fold → **Story 2.3** _[F3, D7, D33.b]_
- Content-addressed **store** infrastructure: `ConstitutionStorePort` (application), Pg adapter, migration `0004_constitution.sql`, the content-addressed keyed store → **Story 2.3** _[D33.b line 267; architecture.md line 509]_
- Three orthogonal version **axes** on the aggregate (`min_reducer_version`, monotonic amendment counter, `reducer_version` constant) → **Story 2.3** _[D33.b lines 264–271]_
- `PolicySlice` type + `RoundOpened` embedding + event-sourced policy inputs + round-halt-on-poison **wiring** → **Story 2.4** _[D6, D33.b line 265]_
- Static admissibility validator (threshold ∈ (0, electorate], totality-over-domain validation, unreachable-quorum rejection, rank/title/seniority-as-weight rejection) + honest bootstrap / provisional mode / no-implicit-owner → **Story 2.5** _[D33.a, D33.f]_
- Full consent decision-rule (`supermajority_fallback` complete branch, objection model) + vote collection fold → **Epic 7 (7-2/7-3)** _[D33.b consumer]_
- Lazy-consensus process (clock-freeze kill-switch, weighting-fragility) → **Epic 8 (8-2/8-3)**
- `FirstRealPortProvesMetaLoop` gate (meta-convergence as "just another producer") → **Story 2.3** (leave `Pending`)
- Wire DTOs / UI for interpreter or outcome types → **deferred to first consumer / not in Epic 2 by design (substrate)**

### Project structure notes

- **Interpreter lives in `domain/constitution/`** (line 534: "fluid rule-as-data + total interpreter (CONFIRMED seam — own clock, D33)") — the same module 2.1 created, not a new crate/module. The "own clock" note refers to the constitution's independent versioning axis, realized by `INTERPRETER_VERSION` + (2.3) the amendment lineage, not a wall-clock. _[Source: architecture.md line 534.]_
- **The interpreter is the shared substrate later folds read** — `deliberation/consensus` (Epic 7 `decide(votes, pinned)`), `deliberation/round` (2.4 `PolicySlice`), `application/process/session_director` (Epic 11 config). Keep `interpret`/`PolicyOutcome`/`PolicyContext` names clean and their fields minimal-yet-real. _[Source: 2-1 project-structure note lines 304–306; architecture.md line 597.]_
- **Gate two-pole tests belong in `xtask/tests/`**, not `crates/domain/tests/`, because only `TWO_POLE_TEST_SEARCH_PATHS` are scanned for mutation-evidence discoverability. This is a structural constraint, not a preference. _[Source: xtask/src/gates/mod.rs:132.]_

### References

- _[epics.md#Epic-2 overview lines 575–580]_ — Epic objectives: total non-Turing-complete interpreter, `folded==pinned` self-check, D33 seam; substrate by design.
- _[epics.md#Story-2.2 lines 601–619]_ — AC verbatim: total/bounded interpreter, keystone self-check (Murat's real-instance condition), CAS-miss panics.
- _[epics.md#Story-2.1 lines 581–599]_ / _[2-1 story file]_ — the data model + `reference_constitution*` fixtures this story builds on; the out-of-scope table drawing the 2.2/2.3/2.4/2.5 boundaries.
- _[epics.md#Story-2.3 lines 621–639]_ — Genesis/Amended events, content-addressed store, version axes (the deferrals from AC2/AC3 land here).
- _[epics.md#Story-2.4 lines 641–659]_ — `RoundOpened.PolicySlice` pin + event-sourced inputs (where `PolicySlice` + round-halt wiring land).
- _[epics.md#Story-2.5 lines 661–681]_ — admissibility validator + honest bootstrap (where parameter-domain validation lands).
- _[architecture.md D33 lines 246–262]_ — SHAPE=code / PARAMETER=data, no evaluator.
- _[architecture.md D33.b lines 264–272]_ — **the spine of this story:** `interpret(policy_slice, ctx) -> PolicyOutcome` total in the pure core; `decision = f(constitution_bytes, interpreter_version, policy_inputs, fold_inputs)`; `RoundOpened.PolicySlice`; `interpreter_version` pinned; CAS-miss panics; folded==pinned self-check poison→halt; total & bounded (non-Turing-complete).
- _[architecture.md D33.a lines 255–262]_ — substrate fixed point (validator is 2.5, not 2.2).
- _[architecture.md D33.f lines 285–286]_ — bootstrap legitimacy (2.5).
- _[architecture.md gate rows lines 349–350]_ — "Constitution: folded-hash == pinned-hash (perturb → panic)" and "interpreter determinism (fixed-point, no float/map-order/locale)" — the two gate rows this story flips to Implemented.
- _[architecture.md D11 line 87]_ — deterministic numerics (fixed-point Decimal, no float).
- _[architecture.md D30 lines 192–206]_ — functional core: domain purity, no serde derives on domain types.
- _[architecture.md Pattern 0 lines 386–394]_ — determinism keystone / domain purity lint.
- _[architecture.md Pattern 1 lines 395–412]_ — canonical serialization (reused via `constitution_version`).
- _[architecture.md Pattern 5 / AR-4]_ — layering + Guard A/B (wasm-clean domain).
- _[architecture.md line 534, 597, 509]_ — `domain/constitution` interpreter home; requirements→structure mapping; migration 0004 (2.3).
- _[crates/domain/src/constitution/mod.rs]_ — the 2.1 module: SHAPE enums, `Constitution`, `CanonicalEncode` impls, `constitution_version()`, `default_constitution_0()`, closed-match discipline.
- _[crates/domain/src/lib.rs:157, 418–428]_ — `canonicalize()`, `reference_constitution*()` fixtures.
- _[crates/kernel/src/canonical.rs:46–47, 93]_ — `Hash` (Copy/Eq/Hash), `sha256()`, `CanonicalEncode`/`CanonicalEncoder`.
- _[xtask/src/gates/mod.rs]_ — gate registry: `GateId::ConstitutionFoldedHashPinned`/`ConstitutionInterpreterDeterminism` rows (154–155), `MutationEvidence`, `check_port_mutation_evidence`, `TWO_POLE_TEST_SEARCH_PATHS`, `COMPLETED_THROUGH_EPIC = 1`.
- _[xtask/tests/determinism_two_pole.rs]_ — GREEN/RED two-pole pattern (`catch_unwind`, mutant types) to copy.
- _[xtask/tests/golden_two_pole.rs]_ / _[crates/domain/tests/constitution_golden.rs]_ — golden replay + mutant-encoder pattern.
- _[xtask/src/main.rs:120, 765, 979–1074]_ — `verify` run-list, `run_meta_guard`, `pc_*` inverted-assertion positive-control examples.
- _[sprint-status.yaml:73, 189]_ — story status (`backlog`→`ready-for-dev`); `atdd_required: 2-2 = P1`.
- _[memory: ideapot-rust-atdd-redphase-convention]_ — `atdd_red` feature-gated scaffold + `pc_*` positive-control discipline.
- _[epic-1-retro-2026-07-03.md]_ — domain-purity/WASM/ATDD-timing lessons.

## Dev Agent Record

### Agent Model Used

anthropic/claude-opus-4-6

### Debug Log References

No debug issues encountered. All implementations compiled and tests passed on first attempt.

### Completion Notes List

- **Task 1 (AC1):** Implemented `INTERPRETER_VERSION = 1`, `PolicyContext` (10 fields: evidence/intensity/relevance/expertise as Decimal, grounding_strength Decimal, approvals/participants/electorate Decimal, elapsed_ms u64), `PolicyOutcome` + `ApprovalDecision`/`LazyWindowState` enums (Debug/Clone/PartialEq/Eq only — no serde, D30), five per-formula exhaustive match evaluators (no `_` arm), and `interpret()` composing them. Pure, total, no float, no panic, no recursion, no loop. 23 new unit tests in `constitution::tests` covering determinism, boundary values, zero-division guards, exact Decimal arithmetic.
- **Task 2 (AC2):** Implemented `fold_constitution_from_genesis()` (zero-arg identity fold returning `default_constitution_0()`; doc notes Story 2.3 changes signature), `SelfCheck` enum (Match/Poison), `constitution_self_check()` (pure — returns enum, does not panic). Unit tests: Match on real genesis seed (Murat's condition), Poison on one-parameter perturbation (w_evidence 0.25→0.26).
- **Task 3 (AC3):** Implemented `resolve_constitution(&HashMap, Hash) -> &Constitution` with panic-on-miss contract. `#[allow(clippy::panic)]` on the function (domain crate denies clippy::panic). Unit tests: returns present hash, `#[should_panic(expected = "CAS miss")]` on absent hash.
- **Task 4:** Flipped `ConstitutionFoldedHashPinned` and `ConstitutionInterpreterDeterminism` gate rows from `Pending/Suite(None)` to `Implemented/Suite(Some(MutationEvidence { two_pole_test: "..." }))`. Created `xtask/tests/constitution_two_pole.rs` with two default-on `#[test]` fns matching the MutationEvidence strings exactly. Both tests have GREEN (real) and RED (mutant) poles.
- **Task 5:** Added three `pc_*` positive controls to `xtask/src/main.rs`: `pc_constitution_folded_pinned`, `pc_constitution_interpreter_determinism`, `pc_constitution_cas_miss_panics`. Wired into `cmd_verify` run-list and `run_meta_guard` marker list. All 28 verify checks PASS.
- **Task 6:** ATDD red-phase scaffold created, verified GREEN (post-impl), deleted per convention (tests permanently in `constitution::tests`). `atdd_red = []` feature already present in domain Cargo.toml.
- **Task 7:** Skipped — `PolicyOutcome` is not hashed (no `CanonicalEncode` impl). Determinism relies on `PartialEq` byte-identity, which is sufficient per the ACs. No speculative golden infrastructure added.
- **Task 8:** Full verification sweep passed: `cargo test -p ideapot-domain` (72 tests), `cargo test --workspace` (216 tests, 4 ignored Pg), `cargo test -p xtask` (19 tests), `cargo xtask verify` (28/28 PASS), `cargo build -p ideapot-server --features server` ✓, `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` ✓, `cargo clippy --workspace -- -D warnings` clean, `cargo fmt --check` clean on all touched files. Pre-existing fmt drift in untouched crates confirmed as pre-existing (not attributable to this story).

### File List

**Modified:**
- `crates/domain/src/constitution/mod.rs` — INTERPRETER_VERSION, PolicyContext, PolicyOutcome, ApprovalDecision, LazyWindowState, per-formula evaluators, interpret(), fold_constitution_from_genesis(), SelfCheck, constitution_self_check(), resolve_constitution(), 23 unit tests
- `crates/domain/src/lib.rs` — extended constitution re-exports (10 new public items)
- `xtask/src/gates/mod.rs` — flipped ConstitutionFoldedHashPinned + ConstitutionInterpreterDeterminism to Implemented with MutationEvidence
- `xtask/src/main.rs` — added 3 pc_* positive controls, wired into cmd_verify + run_meta_guard

**New:**
- `xtask/tests/constitution_two_pole.rs` — two-pole gate evidence tests (default-on, discoverable)

**Unchanged (confirmed):**
- `crates/application/`, `crates/adapters/`, `crates/kernel/`, `crates/wire/`, `crates/web/`, `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/domain/Cargo.toml`, `migrations/`

## Change Log

- 2026-07-06: Story 2.2 drafted (create-story workflow) — deterministic total interpreter + folded==pinned self-check + CAS-miss-panics. Scope boundaries resolved against Story 2.1's out-of-scope table: interpreter takes `&Constitution` (not `PolicySlice` → 2.4); genesis fold is identity/zero-arg (real fold → 2.3); CAS store is a pure panic-on-miss helper (Pg store + events → 2.3); parameter-domain validation excluded (→ 2.5). Flips gate rows `ConstitutionFoldedHashPinned` + `ConstitutionInterpreterDeterminism` to Implemented with two-pole evidence; watermark untouched. Status → ready-for-dev.
- 2026-07-06: Story 2.2 implemented — all 8 tasks complete. Pure total interpreter (AC1), folded==pinned self-check with perturbation positive control (AC2), CAS-miss-panics fail-closed lookup (AC3). Two gate rows flipped to Implemented with discoverable two-pole tests. Three pc_* positive controls added. ATDD scaffold created/verified/lifted per convention. Task 7 (golden vectors) skipped: PolicyOutcome not hashed. Full regression suite green (216 workspace tests, 28 xtask verify checks). Status → review.
- 2026-07-06: Code review complete (bmad-code-review). Two decision-needed items resolved via Winston/Murat/Amelia roundtable: Decimal overflow patched with checked arithmetic (not deferred to 2.5 — category error), INTERPRETER_VERSION pinned with golden semantic test. 7 patch items applied: checked arithmetic in weight/decide, version-drift golden pin, unused imports removed, threshold boundary test added, unreachable!()→assert, doc language fixes, re-export count corrected (13→10). 2 deferred, 3 dismissed as noise. All 74 domain tests + 19 xtask tests + 28 verify checks green; clippy clean. Status → done.
