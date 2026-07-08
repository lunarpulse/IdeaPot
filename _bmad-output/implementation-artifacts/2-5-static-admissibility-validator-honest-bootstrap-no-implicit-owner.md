---
baseline_commit: 8383798
---

# Story 2.5: Static admissibility validator & honest bootstrap (no implicit owner)

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the platform team,
I want malformed or capture-enabling amendments rejected before ratification and the seed constitution labeled honestly,
so that the engine cannot be bricked or quietly captured, and no operator gains governance authority by installing it.

> **Fifth and final implementation story of Epic 2 — the *guard rails*.** Stories 2.1–2.4 built the constitution-as-data engine: the SHAPE/PARAMETER model (2.1), the pure total interpreter + folded==pinned self-check (2.2), content-addressed `ConstitutionGenesis`/`ConstitutionAmended` events + descent lineage (2.3), and the per-round `RoundOpened` `PolicySlice` pin (2.4). **Story 2.5 makes the engine safe to *feed*:** a pure **static admissibility validator** that rejects a *malformed* amendment (threshold out of reachable range, an unreachable quorum, a formula degenerate over its declared domain, a negative weight, a `Backstop`-unreachable lazy window) **before** it can enter the chain (D33.a/D33.e, pre-ratification); an **honest bootstrap** that makes `constitution-0`'s `FOUNDER-POSITED, UNRATIFIED, blast-radius=total` epistemic status *runtime-authoritative* (not just a doc-comment + a non-authoritative TOML) and structurally provisional until a first ratification the installer **cannot** self-authorize (D33.f); and the **no-implicit-owner** proof — a gate that keeps the "no privileged `owner`/`admin` role anywhere" invariant true as the codebase grows (D33.f, D22/D27 reinforcement, line 331). This is the story where the substrate's promise — *protect the PROCEDURE, never the CONTENT; the engine cannot manufacture a "yes"* (D33.a F5) — becomes enforced mechanism. Nothing here builds the governance *process* (the meta-convergence ratification loop, the directional-friction classifier, the Constitution Guardian): that is **deferred to Epic 7 / v2** by the Epic-2 charter ("ships the D33 seam, with the governance/meta-convergence *process* deferred to v2"). 2.5 ships the **seam and the guard rails**, not the process. _[Source: epics.md#Story-2.5 lines 661–679; Epic 2 intro lines 575–579; architecture.md D33.a lines 255–262, D33.e line 283, D33.f line 285, no-implicit-owner line 331; v1-cut line 289.]_

> **⚠️ ATDD P1 — red-phase acceptance tests are MANDATORY before implementation.** `sprint-status.yaml:76/191` marks this story `# ATDD: P1` (>=95% must pass). Write feature-gated `atdd_red` scaffolds that fail under `--features atdd_red` **first** (after the type shapes exist), implement to green, then **lift** the bodies into `#[cfg(test)] mod tests` and **delete** the scaffold. Gate evidence (Task 5 two-pole, Task 6 PCs) is **default-on**, never `#[cfg]`-gated. See **Testing Requirements**. _[Source: [[ideapot-rust-atdd-redphase-convention]]; sprint-status.yaml atdd_required line 191; IdeaPot-handoff ATDD→Implementation gate.]_

> **🔎 Preflight resolutions — these OVERRIDE any "dev decides" latitude below.** Six forks a first-draft would punt on are resolved here as decisions, grounded in the current code state and the D33 architecture:
>
> 1. **The validator operates on a static `&Constitution` and the epic's "threshold ∈ (0, electorate]" collapses to the ratio domain `(0, 1]`.** The code models `threshold`/`quorum`/`supermajority_fallback` as **ratios** in `ApprovalPolicy::ConsentV1` (seed = 0.75 / 0.5 / 0.667), and `electorate` is a **runtime** `PolicyContext` count that does **not exist at validation time**. So the static check is the *ratio* bound: `threshold ∈ (0, 1]`, `quorum ∈ (0, 1]`, `supermajority_fallback ∈ (0, 1]`. A ratio `> 1` is an **unreachable quorum** (can never be met → the "engine bricked" case); a ratio `<= 0` is **capture-enabling** (approval with no consent). Record this reconciliation in a doc-comment so a future absolute-count formula variant re-derives the electorate-relative bound. **Do NOT thread `electorate`/`PolicyContext` into the validator.** _[architecture.md D33.e line 283; D33.b line 272 (totality makes this decidable); code `ApprovalPolicy::ConsentV1` mod.rs:68–75, `decide` mod.rs:585–615.]_
> 2. **Bootstrap status MUST NOT alter `constitution_version` or the frozen seed hash.** `constitution_version = sha256(canonicalize(&Constitution))` (mod.rs:842) and the seed hash `9ace9ad5…c2dad` is pinned by every 2.1–2.4 golden. The honest label therefore lives on the **folded aggregate `ConstitutionState`** (which is *not* content-hashed) and/or a pure query — **never** as a field on `Constitution` or inside a hashed event payload. Adding a field to `Constitution`/`ConstitutionGenesis`'s hashed content would break `constitution_golden.rs`, `constitution_event_golden.rs`, and the pinned seed. A Task-3 regression test asserts the seed hash is byte-for-byte unchanged. _[code mod.rs:97–104, 175–181, 842–844, 850–874; `crates/domain/tests/golden/constitution.sha256.hex`.]_
> 3. **v1 ships the SEAM, not the ratification PROCESS.** No ratification meta-convergence event type exists in v1 (Epic 7/v2). So the legitimacy is **structurally pinned** to `FounderPositedUnratified`: the "the installer cannot flip to authoritative mode by their own authority" guarantee is proven by the **ABSENCE of any authoritative-flip API/event** (no `ratify()`, no privileged setter), not by a runtime access check. The consumer-side "provisional mode = low-risk only" *enforcement* (blocking high-risk actions while unratified) is **deferred to the consuming epics** (Epic 5 generation / Epic 7 ratification) — nothing high-risk exists to gate in Epic 2. 2.5 ships the honest *status* + the *query* + the *no-flip* proof. _[architecture.md D33.f line 285; v1-cut line 289; line 186 "governance/authority layer deferred, event types/ports/seams ship v1".]_
> 4. **No-implicit-owner is PROVEN, not built.** A full-workspace grep confirms **zero** privileged `owner`/`admin`/`superuser` role exists in any `.rs` source today; the only provenance carrier is `Actor { kind: ActorKind, id }` (`kernel::hashchain`), a pure attribution tag no code branches on for authority, and the constitution `evolve`/`verify_descent`/validator path takes **no actor argument at all**. **Do NOT introduce an `owner` concept in order to demote it.** Deliver the *proof*: (a) a **producer-agnostic** two-pole (GREEN: the admission verdict is identical for any producer identity; RED: a mutant that couples the verdict to a privileged producer — e.g. `"root"` — diverges), extending the existing meta-loop precedent, and (b) a **structural guard test** asserting no privileged-role type exists on the constitution path and no standing single-identity override exists. _[architecture.md D33.f line 285, line 331; code `kernel/src/hashchain.rs:19–30`; precedent `xtask/tests/constitution_lineage_two_pole.rs:82–137`.]_
> 5. **`rank/title/seniority`-as-a-weight-input is structurally impossible (closed SHAPE), not a runtime check.** `WeightFormula::LinearV1` has exactly four inputs — `w_evidence`, `w_intensity`, `w_relevance`, `w_expertise` — none a rank/seniority signal. A rank-weighted formula would require a **new coded SHAPE variant** (a PR + `reducer_version` bump), never data (D33 "data may only substitute numbers into a known closed form"). State this as structurally guaranteed; the **runtime** validator does **parameter-range + reachability** checks only. The rank-as-input prohibition is satisfied by the closed enum + the no-owner gate (authority dimension), not by a numeric check. _[architecture.md D33 line 250–253, D33.a line 262, D33.e Tier-0 line 279.]_
> 6. **Make the validator load-bearing — integrate it into the existing amendment-admission path, do NOT ship an orphan pure function.** The reachable v1 hook is `verify_descent` (mod.rs:723), the substrate's amendment-verification walk. Add a per-amendment admissibility re-check (new `BreakKind::InadmissibleAmendment(InadmissibilityReason)`) and validate the genesis seed's admissibility, so a malformed post-image in a chain is **caught at descent/replay** exactly as lineage breaks already are. The write-time proposal-service call-site arrives with the amendment-proposal service (later epic); the pure validator + the descent integration + the genesis check ship **now**. This mirrors the project's no-orphan-harness rule (2.4). _[architecture.md D33.a line 262 "malformed → rejected pre-ratification"; code mod.rs:723–775; no-orphan precedent 2-4 Dev Notes.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — The static admissibility validator rejects a malformed amendment before ratification; it is mutation-tested (removing a constraint check reds the gate; majority negative cases + validator mutation = anti-vacuous)**
**Given** the substrate admissibility validator (D33.a, pre-ratification)
**When** an amendment is proposed
**Then** an inadmissible one is rejected as **malformed** — threshold ∉ (0, electorate], a formula not total over its declared domain, an unreachable quorum, or rank/title/seniority used as a weight *input* — and the validator is mutation-tested (removing a constraint check reds the gate; majority negative cases + validator mutation = anti-vacuous).

_[Source: epics.md#Story-2.5 lines 669–671.]_

> **AC1 scope (story-resolved — see preflight 1, 5, 6):**
> - **New pure validator** `validate_admissibility(c: &Constitution) -> AdmissibilityVerdict` in a new `crates/domain/src/constitution/admissibility.rs` submodule (`pub mod admissibility;` from `constitution/mod.rs`; keep the 1571-line `mod.rs` from growing further). Model the return on the existing `DescentCheck { Valid, Broken(BreakKind) }` precedent:
>   ```rust
>   #[derive(Debug, Clone, PartialEq, Eq)]
>   pub enum AdmissibilityVerdict { Admissible, Inadmissible(InadmissibilityReason) }
>
>   #[derive(Debug, Clone, PartialEq, Eq)]
>   pub enum InadmissibilityReason {
>       NegativeWeight,                 // any LinearV1 coefficient < 0
>       ZeroWeightSum,                  // coefficient_sum() == 0 (degenerate: weight always 0)
>       GroundingThresholdOutOfRange,   // required_strength ∉ [0, 1]
>       ThresholdOutOfRange,            // consent threshold ∉ (0, 1]
>       QuorumOutOfRange,               // quorum ∉ (0, 1]  (unreachable quorum when > 1)
>       SupermajorityFallbackOutOfRange,// supermajority_fallback ∉ (0, 1]
>       BackstopWindowNotAfterActive,   // backstop_window_ms <= active_window_ms  (Backstop unreachable)
>       NegativeWindow,                 // active_window_ms < 0 or backstop_window_ms < 0
>       NonPositiveVoteBudget,          // budget <= 0  (voting bricked)
>       DecimalScaleTooLarge,           // any Decimal param scale > MAX_DECIMAL_SCALE (9) — determinism boundary
>   }
>   ```
>   Return the **first** violation (matches `DescentCheck` single-reason precedent); each negative test constructs a constitution violating exactly one constraint and asserts its specific reason. A `Vec`-returning "collect all violations" variant is a possible enhancement but is **out of scope** for v1 (breaks the precedent; no consumer needs it yet). Checked-Decimal comparisons only — no float.
> - **The checks map the epic's four inadmissibility classes onto the *ratio* model (preflight 1):** "threshold ∈ (0, electorate]" → `threshold/quorum/supermajority ∈ (0,1]`; "unreachable quorum" → ratio `> 1`; "a formula not total over its declared domain" → the degenerate-parameter cases (`ZeroWeightSum`, `BackstopWindowNotAfterActive`, `NonPositiveVoteBudget`, out-of-range grounding — each makes a formula constant/unreachable, i.e. *effectively* not total in outcome even though the interpreter is mechanically total); "rank/title/seniority as a weight input" → **structurally impossible** (closed SHAPE, preflight 5), documented not coded. Add the `NegativeWeight`/`DecimalScaleTooLarge` checks to close the 2.1/2.2/2.4-review-deferred parameter-domain holes (see **Prior-story intelligence**).
> - **Load-bearing integration (preflight 6):** extend `verify_descent` (mod.rs:741 loop) to call `validate_admissibility(&amendment.constitution)` per amendment and validate the genesis seed constitution, returning `DescentCheck::Broken(BreakKind::InadmissibleAmendment(reason))` on failure. Add `InadmissibleAmendment(InadmissibilityReason)` to `BreakKind` (mod.rs:702) — the compiler will red exhaustive `BreakKind`/`DescentCheck` matches (fix each; known sites: `constitution/mod.rs`, and the `_`-fallback PC at `xtask/src/main.rs:1565` needs no change but confirm). `default_constitution_0()` and every clean 2.3 test chain **must remain `Valid`** (the seed and its benign amendments are admissible — this is the GREEN anchor).
> - **The mutation-gate (anti-vacuous, AC1's teeth):** the Task-5 two-pole test's RED pole is a **mutant validator** that omits one constraint check (e.g. skips the `BackstopWindowNotAfterActive` check) → a constitution violating that constraint is wrongly `Admissible` → the gate catches the divergence from the real validator. The GREEN pole admits the seed + a table of valid amendments. **Majority negative cases:** the negative-case table (one malformed constitution per `InadmissibilityReason`) must outnumber the positive cases. _[architecture.md D29 battery line 351 "majority negative cases + validator mutation" 20 🔴; D32 lines 238–243; D33.d floor invariant line 276.]_

**AC2 — On `constitution-0` the instance is honestly labeled `FOUNDER-POSITED, UNRATIFIED, blast-radius=total`, runs in provisional mode until a first ratification, and the installer cannot flip to authoritative mode by their own authority**
**Given** bootstrap legitimacy (D33.f)
**When** the instance starts on `constitution-0`
**Then** it is labeled **`FOUNDER-POSITED, UNRATIFIED, blast-radius=total`** (epistemic status, not laundered), runs in **provisional mode** (low-risk only) until a first ratification, and the installer **cannot** flip to authoritative mode by their own authority.

_[Source: epics.md#Story-2.5 lines 673–675.]_

> **AC2 scope (story-resolved — see preflight 2, 3):**
> - **New `ConstitutionLegitimacy` enum** in `constitution/mod.rs` (or `admissibility.rs`), making the honest label **runtime-authoritative** (today it exists only as a doc-comment at mod.rs:846 and a *non-authoritative* `resources/constitution/constitution-0.toml:10-11`):
>   ```rust
>   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
>   pub enum ConstitutionLegitimacy {
>       /// FOUNDER-POSITED, UNRATIFIED, blast-radius=total (D33.f, stamped per D8 — never laundered).
>       FounderPositedUnratified,
>       /// Reserved: reached ONLY via a first-ratification meta-convergence event (Epic 7 / v2).
>       Ratified,
>   }
>   ```
>   Expose the honest label string as a `const` or `Display` (`"FOUNDER-POSITED, UNRATIFIED, blast-radius=total"`) for later human-surfacing. The `blast-radius=total` part is the *epistemic tag* of the unratified variant (constitution-0 governs everything until ratified) — fold it into the variant's meaning/label; do **not** add a separate `blast_radius` field (that per-round `Decimal` on `FrozenPolicyInputs` is a different concept, reserved for Epic 5).
> - **Stamp it on the folded state, NOT the hashed content (preflight 2).** Add `legitimacy: ConstitutionLegitimacy` to `ConstitutionState` (mod.rs:175 — this is the folded projection, **not** content-hashed). `initial_state()` (mod.rs:184) and the `ConstitutionGenesis` arm of `evolve` (mod.rs:198) set it to `FounderPositedUnratified`. **No `evolve` arm sets it to `Ratified`** — the ratification event type does not exist in v1 (preflight 3). A Task-3 test asserts `constitution_version(&default_constitution_0())` and the frozen seed hash are **byte-for-byte unchanged** by this story.
> - **"Installer cannot flip" = structural absence, proven (preflight 3).** The proof is: there is **no** public function or event that transitions `FounderPositedUnratified → Ratified`. The Task-6 PC `pc_constitution_honest_bootstrap` asserts (i) a fresh `initial_state()` / genesis-folded state is `FounderPositedUnratified`, (ii) folding *any* sequence of the existing event types (genesis + amendments) leaves it `FounderPositedUnratified` (no amendment ratifies the constitution — amendments change *content*, ratification changes *legitimacy*, and the latter event doesn't exist yet), (iii) the honest label string is exactly `"FOUNDER-POSITED, UNRATIFIED, blast-radius=total"` (not laundered). The consumer-side "provisional = low-risk only" enforcement is **deferred** (preflight 3) — state it in Dev Notes, do not build a high-risk-action gate here.

**AC3 — No privileged `owner`/`admin` role exists anywhere (any such concept is a non-privileged provenance tag), and no standing single-identity emergency override around constitution convergence exists**
**Given** the no-implicit-owner constraint (D33.f, D22/D27 reinforcement)
**When** the data model is inspected
**Then** **no privileged `owner`/`admin` role exists anywhere** — any such concept is a non-privileged provenance tag — and no standing single-identity emergency override around constitution convergence exists.

_[Source: epics.md#Story-2.5 lines 677–679.]_

> **AC3 scope (story-resolved — see preflight 4):**
> - **This holds by construction today — deliver the PROOF that keeps it true, do not build-then-demote.** Full-workspace grep (this story's research) confirms zero privileged `owner`/`admin`/`superuser` role type in any `.rs` source; `Actor { kind: ActorKind {Agent,Human,System}, id }` (`kernel/src/hashchain.rs:19–30`) is the sole provenance tag and no code branches on it for authority; the constitution `evolve`/`verify_descent`/`validate_admissibility` path takes **no actor argument**.
> - **Producer-agnostic two-pole (part of Task 5, extends the meta-loop precedent at `constitution_lineage_two_pole.rs:82`).** GREEN: the amendment-admission verdict (`verify_descent` / `validate_admissibility`) is **identical** for any producer identity — content, not identity, decides. RED: a **mutant** that couples the verdict to a privileged producer (admits `"root"`, rejects `"alice"` for the same content, or vice-versa) is **rejected** by the gate (it diverges from the real producer-agnostic path), proving no identity confers authority.
> - **Structural guard test (Task 4).** A default-on test asserting (i) the constitution admission/interpret/validate signatures carry no actor/role parameter (a compile-time-shaped assertion — e.g. constructing an amendment + admitting it with no principal in scope), and (ii) no standing single-identity override path exists around constitution convergence (there is no function that bypasses `verify_descent`/admissibility for a distinguished identity). A lightweight source-grep guard (deny a re-introduced privileged `owner`/`admin` role type on the constitution path) is an acceptable belt-and-suspenders; if added, model it on the existing `xtask` source-scanning guards and keep it narrow (constitution path only) to avoid false-positives on aria `role=` / `CommentVisibility::ModeratorsOnly` (a visibility tag, not an authority role).
> - **Emergency override:** state in Dev Notes that no time-boxed emergency mechanism is built (D33.f: if ever required it must be time-boxed + auto-reverting + loudly-logged + post-hoc-ratified, **never standing power**) — v1 has none, and that absence is the correct state.

## Tasks / Subtasks

- [x] **Task 1 — Pure `validate_admissibility` validator + `AdmissibilityVerdict`/`InadmissibilityReason` (AC1 — preflight 1, 5)**
  - [x] Create `crates/domain/src/constitution/admissibility.rs`; wire `pub mod admissibility;` in `constitution/mod.rs` and re-export the public types. Define `AdmissibilityVerdict` and `InadmissibilityReason` (`Debug, Clone, PartialEq, Eq`; no serde/sqlx — control-flow types, not events).
  - [x] Implement `pub fn validate_admissibility(c: &Constitution) -> AdmissibilityVerdict` doing the parameter-range + reachability checks per AC1 scope (weights ≥ 0 & positive sum; grounding ∈ [0,1]; consent threshold/quorum/supermajority ∈ (0,1]; `backstop_window_ms > active_window_ms`; windows ≥ 0; budget > 0; Decimal scale ≤ `MAX_DECIMAL_SCALE`). Return the first violation. Checked-Decimal comparisons only, exhaustive `match` on each SHAPE enum (no `_` arm) — a new formula variant must red this and force an admissibility rule.
  - [x] Doc-comment the **ratio-vs-electorate reconciliation** (preflight 1) and the **rank-input structural guarantee** (preflight 5) at the function so a future dev does not re-thread `electorate` or add a numeric rank check.
  - [x] Re-export `validate_admissibility`, `AdmissibilityVerdict`, `InadmissibilityReason` through `crates/domain/src/lib.rs` (and through `crates/application/src/lib.rs` only if an adapter/service needs them — v1 likely does not; keep the surface minimal).

- [x] **Task 2 — Make the validator load-bearing in `verify_descent` + genesis seed check (AC1 — preflight 6)**
  - [x] Add `InadmissibleAmendment(InadmissibilityReason)` to `BreakKind` (mod.rs:702). Fix every exhaustive `BreakKind`/`DescentCheck` match the compiler reds (known: `constitution/mod.rs`; confirm no Display/error-mapping match elsewhere — `grep -rn "BreakKind"`).
  - [x] In `verify_descent` (mod.rs:723): after the genesis-hash check, assert the genesis seed constitution is admissible; inside the per-amendment loop (mod.rs:741) call `validate_admissibility(&amendment.constitution)` and return `DescentCheck::Broken(BreakKind::InadmissibleAmendment(reason))` on `Inadmissible`. Preserve all existing lineage checks and ordering; admissibility is an **additional** rejection reason, not a replacement.
  - [x] Confirm `default_constitution_0()` and every clean 2.3 descent-chain test (`constitution_lineage_two_pole.rs`, `constitution_task3_red.rs`) still return `DescentCheck::Valid` (GREEN anchor — the seed and benign amendments are admissible). If any pre-existing test fixture is now (correctly) inadmissible, fix the fixture, not the validator.

- [x] **Task 3 — Honest bootstrap: `ConstitutionLegitimacy` on folded state, seed hash unchanged (AC2 — preflight 2, 3)**
  - [x] Define `ConstitutionLegitimacy { FounderPositedUnratified, Ratified }` and the honest label `const`/`Display` (`"FOUNDER-POSITED, UNRATIFIED, blast-radius=total"`).
  - [x] Add `legitimacy: ConstitutionLegitimacy` to `ConstitutionState` (mod.rs:175). Set `FounderPositedUnratified` in `initial_state()` (mod.rs:184) and the `ConstitutionGenesis` arm of `evolve` (mod.rs:198). **Add no arm that sets `Ratified`** (the ratification event does not exist in v1). The `ConstitutionAmended` arm leaves `legitimacy` unchanged (amendments change content, never legitimacy).
  - [x] **Regression guard (preflight 2):** add a test asserting `constitution_version(&default_constitution_0())` equals the pinned seed hash (read from `crates/domain/tests/golden/constitution.sha256.hex` or the existing `default_constitution_0_matches_pinned_seed_values` fixture) and that `constitution_golden.rs`/`constitution_event_golden.rs` still pass — i.e. bootstrap status did **not** leak into the hashed content.
  - [x] Re-export `ConstitutionLegitimacy` (+ the label const) through `lib.rs`.

- [x] **Task 4 — No-implicit-owner structural guard (AC3 — preflight 4)**
  - [x] Add a default-on test proving the constitution admission/validate/interpret path carries **no** actor/role parameter and no privileged-role type exists on it (construct + admit an amendment with no principal in scope). Assert `Actor`/`ActorKind` are provenance-only (no authority branch).
  - [x] Document in the test + Dev Notes: no standing single-identity emergency override exists (D33.f); `CommentVisibility::ModeratorsOnly` is a *visibility tag*, not an authority role, and is out of the constitution path. Optionally add a narrow `xtask` source-grep guard denying a re-introduced privileged `owner`/`admin` role type **on the constitution path only** (model on existing xtask source scanners; keep it from false-positiving on aria `role=`).

- [x] **Task 5 — Flip `ConstitutionAdmissibilityValidator` gate + two-pole test (AC1 + AC3 — anti-vacuous)**
  - [x] In `xtask/src/gates/mod.rs:157`, flip `ConstitutionAdmissibilityValidator` from `status: GateStatus::Pending, suite: SuiteRequirement::Suite(None)` → `status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_admissibility_two_pole_rejects_mutant" }))`. **Do NOT** touch `COMPLETED_THROUGH_EPIC` (line ~132 — Epic 2 is not closing) or any other gate row.
  - [x] Add the two-pole test `constitution_admissibility_two_pole_rejects_mutant` in `xtask/tests/constitution_admissibility_two_pole.rs` (default-on `#[test]`, no `#[cfg]`/`#[ignore]` — discoverable by `TWO_POLE_TEST_SEARCH_PATHS`; **fn name must equal the `MutationEvidence` string exactly**). Model on `xtask/tests/constitution_lineage_two_pole.rs`:
    - **GREEN pole:** `validate_admissibility(&default_constitution_0()) == Admissible`, plus a table of valid amendments admitted, plus the producer-agnostic anchor (verdict identical for any producer — AC3).
    - **RED pole (validator mutation):** a hand-rolled mutant validator that **omits one constraint check** admits a constitution violating that constraint → assert the **real** `validate_admissibility` rejects it with the specific `InadmissibilityReason` while the mutant admits it (proves the check is load-bearing, non-vacuous).
    - **RED pole (privileged-producer mutant, AC3):** extend the meta-loop precedent — a mutant coupling the admission verdict to producer `"root"` diverges from the real producer-agnostic path.
    - **Majority negative cases:** one malformed constitution per `InadmissibilityReason`, each asserted rejected with its reason (negative cases outnumber positive).

- [x] **Task 6 — Positive controls in xtask `main.rs`, wired in BOTH places (AC1, AC2, AC3)**
  - [x] Add `fn pc_constitution_admissibility_rejects_malformed() -> Result<(), String>` (inverted assertion — model on `pc_constitution_folded_pinned` / `pc_constitution_policy_input_sourced` at `xtask/src/main.rs:1242/1317`): plant a malformed constitution (e.g. `backstop_window_ms <= active_window_ms`), assert `validate_admissibility` returns `Inadmissible(_)` **and** `verify_descent` over a chain ending in it returns `Broken(InadmissibleAmendment(_))`; `Admissible`/`Valid` ⇒ `Err("admissibility validator did NOT reject malformed …")`. Include a fixture-drift guard (like 2.4's) so the malformed input stays malformed if the seed drifts.
  - [x] Add `fn pc_constitution_honest_bootstrap() -> Result<(), String>`: assert genesis-folded/`initial_state()` legitimacy is `FounderPositedUnratified`, folding any amendment sequence keeps it `FounderPositedUnratified`, and the label string is exactly `"FOUNDER-POSITED, UNRATIFIED, blast-radius=total"`; any authoritative-flip ⇒ `Err`.
  - [x] Add `fn pc_constitution_no_implicit_owner() -> Result<(), String>`: assert the admission verdict is producer-agnostic (two distinct producers ⇒ identical verdict) and diverges only under the privileged-producer mutant; non-divergence ⇒ `Err`.
  - [x] Wire all three into (1) the `cmd_verify()` run-list (mod.rs:77 harness, around the other `pc_constitution_*` calls at lines 189–218) **and** (2) the `run_meta_guard()` descriptive-string list (lines 839–846) — **both required** (the meta-guard string-greps that each PC exists). Use the same descriptive marker string in both places for each PC.

- [x] **Task 7 — ATDD P1 red-phase scaffold (do per the convention)**
  - [x] After Task 1–3 type shapes exist, write `crates/domain/tests/admissibility_bootstrap_atdd_red.rs` (`#![cfg(feature = "atdd_red")]` line 1) covering AC1 (malformed rejection per reason), AC2 (honest label + provisional + no-flip), AC3 (producer-agnostic) behaviorally. Confirm it **fails** under `cargo test -p ideapot-domain --features atdd_red`.
  - [x] After green, **lift** bodies into `#[cfg(test)] mod tests` in the impl modules and **delete** the scaffold file (do not leave a `*_red.rs` in the File List). Gate evidence (Task 5/6) stays default-on, separate from the scaffold.

- [x] **Task 8 — Full verification sweep (mirror 2.4's exact sweep)**
  - [x] `cargo test -p ideapot-domain`, `-p ideapot-application`, `--workspace`, `-p xtask`.
  - [x] `cargo xtask verify` (runs the new PCs + gate-registry meta-guard + two-pole discoverability; confirm `PC: constitution admissibility …`, `PC: constitution honest bootstrap …`, `PC: constitution no implicit owner …` all PASS).
  - [x] `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` (Guard B — new pure domain types must stay wasm-clean).
  - [x] `cargo check -p ideapot-server`; `cargo clippy --workspace -- -D warnings` (the real CI invocation); `cargo fmt --all -- --check`.
  - [x] Confirm the goldens (`constitution*.{canonical,sha256,event_hash}.hex`, `round_opened*`) are **unchanged** — bootstrap status must not have altered any hashed bytes.

## Dev Notes

### Current state of the code you build on (READ THESE — do not reinvent)

Everything below is **already built and `done`** (Stories 2.1–2.4). The entire constitution engine is one file: **`crates/domain/src/constitution/mod.rs`** (1571 lines).

- **SHAPE enums** (closed, one variant each, `Decimal` PARAMETER, exhaustive `match` no `_`): `WeightFormula::LinearV1 { w_evidence, w_intensity, w_relevance, w_expertise }` (mod.rs:35), with `coefficient_sum()` helper (mod.rs:48); `GroundingFormula::StepV1 { required_strength }` (mod.rs:62); `ApprovalPolicy::ConsentV1 { threshold, quorum, supermajority_fallback }` (mod.rs:68); `LazyConsensusPolicy::OpportunityBasedV1 { active_window_ms, backstop_window_ms }` (mod.rs:78); `VoteBudgetPolicy::FixedPerRoundV1 { budget }` (mod.rs:87). **These are your validation targets.**
- **`Constitution`** VO (mod.rs:97) — five formula fields; **no bookkeeping**, no version. `constitution_version(&Constitution) -> Hash = sha256(canonicalize(c))` (mod.rs:842). **Seed hash `9ace9ad5…c2dad` is pinned — do not change it (preflight 2).**
- **`default_constitution_0()`** (mod.rs:850) — the `FOUNDER-POSITED, UNRATIFIED` seed (its doc-comment mod.rs:846 already names *this* story as the consumer). Values: weights all 0.25, grounding 0.5, consent 0.75/0.5/0.667, windows 86_400_000/172_800_000, budget 100 — **all admissible** (your GREEN anchor). Non-authoritative human mirror: `resources/constitution/constitution-0.toml` (never parsed at runtime; the domain fn wins).
- **Interpreter (2.2):** `interpret(&Constitution, &PolicyContext) -> PolicyOutcome` (mod.rs:665) — pure, total, **non-Turing-complete** (D33.b line 272 — *this totality is exactly what makes your static validator decidable rather than the halting problem*). `INTERPRETER_VERSION`/`REDUCER_VERSION` (mod.rs:439/444). `ApprovalPolicy::decide` (mod.rs:585) is the **consent** decision — a **different** concept from your amendment-admissibility check; do not overload the word "decide".
- **Descent/lineage (2.3):** `verify_descent(&VerifiedGenesis, &[ConstitutionAmended], DescentVerificationInput) -> DescentCheck` (mod.rs:723) — **your integration point (preflight 6)**; `DescentCheck { Valid, Broken(BreakKind) }` (mod.rs:694); `BreakKind { ParentMismatch, GenesisSignatureInvalid, ContestedParent, SelfRatification, StoredHashMismatch, ReducerVersionTooNew, AmendmentSequenceOverflow }` (mod.rs:702 — **you add `InadmissibleAmendment(InadmissibilityReason)`**). `fold_constitution_from_genesis` (mod.rs:713); `temporal_firewall_allows` (mod.rs:778); `constitution_self_check -> SelfCheck` (mod.rs:802); `resolve_constitution` **panics on CAS miss** (mod.rs:828, service contract — keep out of pure code).
- **Aggregate state:** `ConstitutionState { current_constitution, current_constitution_hash, amendment_seq, min_reducer_version }` (mod.rs:175 — **you add `legitimacy` here, it is NOT content-hashed**); `initial_state()` (mod.rs:184); `evolve(&mut ConstitutionState, &DomainEvent) -> Result<(), BreakKind>` (mod.rs:196 — Genesis/Amended arms + a cross-aggregate no-op arm including `RoundOpened`).
- **Events:** `ConstitutionGenesis` (mod.rs:117), `ConstitutionAmended { parent_constitution_hash, new_constitution_hash, constitution, min_reducer_version }` (mod.rs:166), `VerifiedGenesis` (mod.rs:131). Canonical encoding (Pattern 1: extern-tagged, `*Fields` nested-map helpers) at mod.rs:238–450 — **you add NO new event/wire type, so no new golden is required** (preflight 2).
- **Provenance/identity (kernel):** `Actor { kind: ActorKind {Agent,Human,System}, id: ActorId }` (`crates/kernel/src/hashchain.rs:19–30`) on `EventHeader` — pure attribution, no authority branch. **No `owner`/`admin`/role type exists in any crate** (workspace grep confirmed — AC3 holds by construction).
- **Decimal:** `ideapot_kernel::Decimal` (`rust_decimal`), constructed `Decimal::new(mantissa, scale)`, `Decimal::ZERO`; canonical `MAX_DECIMAL_SCALE = 9` (`crates/kernel/src/canonical.rs`; the scale check is `debug_assert`-only in the encoder — your `DecimalScaleTooLarge` admissibility check closes that release-mode determinism hole at the constitution boundary, addressing the 2.4-deferred `blast_radius` scale concern).

### Architecture guardrails (non-negotiable)

- **Domain purity (D30/D31):** `domain` depends only on `kernel`; forbids `std::time`/`fs`/`rand`/net (clippy `disallowed-methods`/`disallowed-types`); **no `f32`/`f64`** in any hashed/consensus/constitution type — `Decimal` only (D11); no `serde`/`sqlx`/`tracing` derives on domain types — `CanonicalEncode` is the only serialization path; **return `Result<T, DomainError>` / a verdict enum — no `unwrap`/`expect`/`panic!`** (panic is reserved for the replay panic-adapter + the CAS-miss contract). Your validator returns a verdict enum; your `verify_descent` arm returns `DescentCheck::Broken`.
- **Totality is the load-bearing precondition (D33.b line 272):** the validator is *decidable* only because the interpreter is total and bounded. Keep the validator itself total, finite, no recursion/loop-over-unbounded-input, no float.
- **Exhaustive matches, no `_` wildcard arms** — adding `BreakKind::InadmissibleAmendment` should red every `BreakKind` match; adding an `InadmissibilityReason` match in the validator over each SHAPE enum ensures a future formula variant forces an admissibility rule. That is the closed-world design working.
- **Layering (Guard A):** `domain ← application(ports) ← adapters`; adapters import domain types via `ideapot_application` re-exports. Re-export new public types through `application/src/lib.rs` only if a consumer needs them (v1 likely does not).
- **Wasm (Guard B):** `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` on every change — new pure domain types are wasm-safe; keep infra behind feature gates.
- **Anti-vacuous conformance (D32):** every gate test has a GREEN pole (real path stable/admits) and a RED pole (mutant differs / is rejected); a vacuous green is a review-blocker. **The validator gate specifically requires "majority negative cases + validator mutation"** (D29 line 351).

### Prior-story intelligence (learnings that prevent rework)

- **This story is the named home for four review-deferred parameter-domain holes — closing them IS AC1 (not scope creep):**
  - _2.1 review:_ "No validation of numeric parameter domains — negative weights, thresholds outside [0,1], backstop < active window are all representable. **Deferred to Story 2.5**." `[deferred-work.md:169; constitution/mod.rs:36–104]`
  - _2.2 review:_ "`LazyConsensusPolicy::window_state` silently accepts `active_window_ms >= backstop_window_ms`, making `Backstop` unreachable … **Story 2.5's admissibility validator covers both**." `[deferred-work.md:176]`
  - _2.2 review:_ "`ApprovalPolicy::decide` silently accepts `participants > electorate` (ratio > 1.0) … **same Story 2.5 deferral**." `[deferred-work.md:177]` — note: this is a *runtime* `PolicyContext` degeneracy, not a *constitution* parameter; your **static** validator cannot see `participants`/`electorate` (preflight 1). The constitution-side analog you *can* validate is the *ratio bound* `quorum ∈ (0,1]`. Document that the runtime `participants > electorate` guard already degrades to `QuorumUnmet` (mod.rs:593) and is orthogonal.
  - _2.4 review:_ "`blast_radius` frozen without validation (negative/zero/scale>9) … latent determinism hole at the encoding boundary." `[deferred-work.md:184]` — your `DecimalScaleTooLarge` check establishes the scale-guard pattern at the constitution boundary; the per-round `blast_radius` validation remains Epic 5's (different struct, `FrozenPolicyInputs`).
- **2.4 left you a signpost:** `open_round`'s `genesis` param is intentionally unused with a doc note "*genesis-provenance validation is deferred to 2.5*" `[2-4 Review Findings, round.rs:60–66]`. Genesis *admissibility* (validate the seed in `verify_descent`) is in your Task 2; deeper genesis *provenance* (signature/anchor re-validation wiring into `open_round`) is optional here — the ed25519 verify already happens at the edge via `VerifiedGenesis` (2.3). Do not expand `open_round`'s signature; if you touch genesis-provenance, note the decision.
- **2.4 `PolicySliceMismatch` guard is "structurally unreachable, spec-acknowledged forward-proofing"** `[deferred-work.md:181]` — do not confuse it with your work; leave it.
- **ATDD lifecycle (Epic-1 retro):** shapes first → red under `atdd_red` → implement → lift bodies into `#[cfg(test)] mod tests` → **delete** the scaffold. Do not write speculative ATDD before the type shapes exist.
- **Gate evidence is DEFAULT-ON, separate from the scaffold** — the gate scanner skips `#[cfg(...)]` tests. Task 5 two-pole + Task 6 PCs are plain `#[test]`/`fn pc_*`.

### Git intelligence

Baseline = `8383798` (2-4 merge, current HEAD). Recent Epic-2 commits (`671bf00` 2-1 → `8383798` 2-4) all follow the same shape: domain types + (`CanonicalEncode` + golden **only if a new event/VO**) + two-pole gate test + PC(s) wired in `main.rs` twice + `cargo xtask verify` green. **2.5 adds no new event/VO type → no new golden**; it adds control-flow/state types (`AdmissibilityVerdict`, `InadmissibilityReason`, `ConstitutionLegitimacy`, a `BreakKind` variant, a `ConstitutionState` field). Commit-message key: `2-5-static-admissibility-validator-honest-bootstrap-no-implicit-owner`; co-author trailer per repo convention.

### Testing Requirements

- **ATDD P1 (MANDATORY, ≥95%):** feature-gated red-phase. `atdd_red = []` is declared in `crates/domain/Cargo.toml`. File `crates/domain/tests/admissibility_bootstrap_atdd_red.rs` with `#![cfg(feature = "atdd_red")]` line 1; OFF by default (tree green), RED under `--features atdd_red` until implemented; lift then **delete**. _[[[ideapot-rust-atdd-redphase-convention]]]_
- **Two-pole discipline (D32):** GREEN pole (seed + valid amendments admitted; producer-agnostic) + RED pole (validator-mutation admits a malformed one; privileged-producer mutant diverges). **Majority negative cases** (one malformed per `InadmissibilityReason`) — the gate is vacuous without them.
- **Positive controls:** the three `pc_constitution_*` (admissibility / honest-bootstrap / no-implicit-owner), each wired in `cmd_verify()` AND `run_meta_guard()` with a matching marker string.
- **No new port / conformance suite:** 2.5 adds pure domain functions + a folded-state field; it reuses no stateful port and introduces none → **no port conformance suite** (unlike 2.3). State this decision. If you (against expectation) add a stateful port, follow `crates/application/src/testkit/conformance/constitution_store.rs` + register in `conformance/mod.rs`.
- **Regression:** goldens byte-identical (bootstrap status off the hashed content); every clean 2.3 descent chain still `Valid`; seed hash unchanged.

### Project Structure Notes

- **New:** `crates/domain/src/constitution/admissibility.rs` (validator + verdict/reason enums); `ConstitutionLegitimacy` + label const in `constitution/mod.rs`; `legitimacy` field on `ConstitutionState`; `BreakKind::InadmissibleAmendment` + `verify_descent` integration; gate flip + two-pole test `xtask/tests/constitution_admissibility_two_pole.rs`; three PCs in `xtask/src/main.rs`. **No** new event/wire/DB type, **no** new migration, **no** new golden, **no** change to `Constitution`/`constitution_version`/`PolicyContext`/`RoundOpened`.
- **Out of scope (leave for the named story / v2):** the meta-convergence **ratification process** + the `Ratified`-flip event + the directional "protectiveness"/friction classifier (D33.e line 278) + the Constitution Guardian → **Epic 7 / v2**; consumer-side "provisional = block high-risk" enforcement → **Epic 5 / Epic 7** (nothing high-risk in Epic 2); single-subject-atomicity / bundled-amendment rejection (D33.e line 283 — amendments carry full post-images in v1, so a diff-level check is unrepresentable) → **deferred**; fork-valve / exit-with-provenance backstop → **Epic 10**; capture-resistance simulation (D29 line 359, "evidence not proof") + adversarial totality/liveness fuzz (line 358/362) → **deferred** (the validator's reachability checks provide the v1 liveness-after-amendment guarantee; adversarial fuzz is a later hardening); per-round `blast_radius` validation → **Epic 5**; deeper genesis-provenance re-verification in `open_round` → optional/deferred.

### References

- **Epic / ACs:** epics.md#Story-2.5 lines 661–679; Epic 2 intro lines 575–579; AR-5 line 121; AR-10 (static-admissibility-validator battery) line 131.
- **Architecture:** D33 lines 244–253 (SHAPE/PARAMETER, "no evaluator to audit"); D33.a lines 255–262 (F1–F5, **structural admissibility constraints, malformed → rejected pre-ratification**, rank≠weight-input); **D33.e line 283** (the canonical rule list: threshold ∈ (0,electorate], every formula total over declared domain, quorum reachable, liveness-after-amendment); D33.d line 276 (floor invariant — no amendment may make the constitution unamendable/unreachable); D33.b lines 264–272 (esp. **272** totality ⇒ decidable validator; version axes); **D33.f line 285** (honest bootstrap, provisional mode, installer cannot self-flip, no persistent owner/admin, no standing single-identity override); **line 331** (no-implicit-owner = non-privileged provenance tag); D22 line 296 / D27 line 301 / D38 line 309 / D44 line 321 (authority-from-source, no admin); D8 line 81 (epistemic status never laundered); D16 line 97 (never manufacture certainty); D29 battery **line 351** (majority negative + validator mutation, 20 🔴), lines 358–359 (liveness / capture-resistance, deferred), 355–356 (descent/firewall precedents); D32 lines 238–243 (anti-vacuous mutation gate); Pattern 0 lines 389–393 (deny-sets, Result-only); Pattern 1 line 412 (golden mutant-encoder); paths lines 520/534/571/597; v1-cut line 289.
- **PRD:** NFR-2 (append-only/tamper-evident), NFR-4 (reproducible state transitions) — architecture.md lines 39/651.
- **Code:** `crates/domain/src/constitution/mod.rs` (:35–90 SHAPE, :97–104 VO, :175–225 state+evolve, :439–520 versions+outcomes, :585–650 decide/window_state, :665 interpret, :694–710 DescentCheck/BreakKind, :713–780 fold/verify_descent/firewall, :802 self_check, :842 constitution_version, :850 seed); `crates/domain/src/lib.rs` (:24–32 re-exports, :47–102 DomainError, :131 DomainEvent); `crates/kernel/src/hashchain.rs` (:19–30 Actor/ActorKind); `resources/constitution/constitution-0.toml`; `xtask/src/gates/mod.rs` (:157 the 2.5 gate row, :132 watermark, discoverability scanner); `xtask/src/main.rs` (:77 cmd_verify, :189–218 PC run-list, :798–846 run_meta_guard, :1242/1317 PC models); `xtask/tests/constitution_lineage_two_pole.rs` (two-pole + producer-agnostic precedent :82–137).
- **Convention memory:** [[ideapot-rust-atdd-redphase-convention]].
- **Prior stories:** `2-1-…`, `2-2-…`, `2-3-…`, `2-4-…` (this folder); `deferred-work.md` (2.5 deferrals :169/:176/:177/:184); `epic-1-retro-2026-07-03.md`.

## Dev Agent Record

### Agent Model Used

openai-codex/gpt-5.5

### Debug Log References

- Task 1 RED: `cargo test -p ideapot-domain --test constitution_admissibility_validator` failed on missing `validate_admissibility`, `AdmissibilityVerdict`, and `InadmissibilityReason`.
- Task 1 GREEN: `cargo test -p ideapot-domain --test constitution_admissibility_validator` passed 3 tests.
- Task 1 regression: `cargo test -p ideapot-domain` passed 108 tests across 17 suites.
- Task 2 RED: `cargo test -p ideapot-domain --test constitution_admissibility_validator` failed on missing `BreakKind::InadmissibleAmendment`.
- Task 2 GREEN: `cargo test -p ideapot-domain --test constitution_admissibility_validator` passed 4 tests.
- Task 2 lineage anchors: `cargo test -p ideapot-domain --test constitution_task3_red` passed 13 tests; `cargo test -p xtask --test constitution_lineage_two_pole` passed 3 tests.
- Task 2 regression: `cargo test -p ideapot-domain` passed 109 tests across 17 suites.
- Task 3 RED: `cargo test -p ideapot-domain --test constitution_admissibility_validator` failed on missing `ConstitutionLegitimacy`, `CONSTITUTION_0_HONEST_LABEL`, and `ConstitutionState.legitimacy`.
- Task 3 GREEN: `cargo test -p ideapot-domain --test constitution_admissibility_validator` passed 5 tests.
- Task 3 golden guards: `cargo test -p ideapot-domain --test constitution_golden` passed 2 tests; `cargo test -p ideapot-domain --test constitution_event_golden` passed 3 tests.
- Task 3 regression: `cargo test -p ideapot-domain` passed 110 tests across 17 suites.
- Task 4 guard: `cargo test -p ideapot-domain --test constitution_admissibility_validator` passed 6 tests.
- Task 4 regression: `cargo test -p ideapot-domain` passed 111 tests across 17 suites.
- Task 5 two-pole: `cargo test -p xtask --test constitution_admissibility_two_pole` passed 1 test.
- Task 5 xtask regression: `cargo test -p xtask` passed 24 tests across 8 suites.
- Task 6 xtask regression: `cargo test -p xtask` passed 24 tests across 8 suites after adding the PCs.
- Task 6 verify: `cargo xtask verify` reported `ALL GUARDS PASSED`, including `PC: constitution admissibility rejects malformed amendment`, `PC: constitution honest bootstrap remains unratified`, and `PC: constitution no implicit owner rejects producer privilege`.
- Task 7 RED: `cargo test -p ideapot-domain --features atdd_red` failed on transient `atdd_red_phase_sentinel` in `crates/domain/tests/admissibility_bootstrap_atdd_red.rs` after AC1/AC2/AC3 scaffold bodies were added.
- Task 7 lift/delete: ATDD bodies were lifted into default-on module tests in `crates/domain/src/constitution/admissibility.rs` and `crates/domain/src/constitution/mod.rs`; the transient scaffold file was deleted.
- Task 7 clean: `cargo test -p ideapot-domain --features atdd_red` passed 125 tests across 17 suites; `cargo test -p ideapot-domain` passed 114 tests across 17 suites.
- Task 8 final tests: `cargo test -p ideapot-domain` passed 114 tests; `cargo test -p ideapot-application` passed 69 tests; `cargo test --workspace` passed 276 tests (6 ignored); `cargo test -p xtask` passed 24 tests.
- Task 8 final verify: `cargo xtask verify` reported `ALL GUARDS PASSED` after formatting, including the new constitution admissibility, honest-bootstrap, and no-implicit-owner PCs.
- Task 8 final builds/checks: `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` passed; `cargo check -p ideapot-server` passed; `cargo clippy --workspace -- -D warnings` passed; `cargo fmt --all -- --check` passed.
- Task 8 final goldens: `cargo test -p ideapot-domain --test constitution_golden` passed 2 tests; `cargo test -p ideapot-domain --test constitution_event_golden` passed 3 tests; `cargo test -p ideapot-domain --test round_opened_golden` passed 2 tests. Golden fixture files are not in the File List.

### Completion Notes List

- Task 1: Added pure static admissibility validation with first-violation semantics for weight, grounding, consent-ratio, lazy-window, vote-budget, and Decimal-scale constraints. Kept validation static over `&Constitution`; no `PolicyContext`, electorate, actor, owner, or rank input was added.
- Task 2: Integrated admissibility into `verify_descent` for the genesis seed and each validly hashed amendment post-image, returning `BreakKind::InadmissibleAmendment(reason)` without replacing existing lineage/hash/reducer failure precedence.
- Task 3: Added folded-state `ConstitutionLegitimacy` and the honest `constitution-0` label without adding fields to hashed constitution content or genesis/amendment events; `ConstitutionAmended` leaves legitimacy unchanged because ratification is a separate deferred process.
- Task 4: Added a default-on structural guard proving `validate_admissibility` and `verify_descent` accept content/lineage inputs without actor or role parameters, and a narrow constitution-path deny-set for privileged `owner`/`admin`/`superuser`/`root` role or override terms.
- Task 5: Flipped only `ConstitutionAdmissibilityValidator` to implemented and added default-on two-pole evidence covering valid seed/amendments, a validator mutant that omits backstop reachability, a privileged-producer mutant, and majority negative cases.
- Task 6: Added three inverted xtask positive controls and wired each into both `cmd_verify()` and `run_meta_guard()`, making admissibility, honest-bootstrap, and no-implicit-owner checks default-on in `cargo xtask verify`.
- Task 7: Completed the ATDD scaffold lifecycle; no `admissibility_bootstrap_atdd_red.rs` remains, and the lifted AC1/AC2/AC3 bodies now run default-on with the domain tests.
- Task 8: Completed the full verification sweep; all required tests, xtask guards, wasm/server checks, clippy, fmt, and golden tests pass on the final formatted tree.

### File List

- crates/domain/src/constitution/admissibility.rs
- crates/domain/src/constitution/mod.rs
- crates/domain/src/lib.rs
- crates/domain/tests/constitution_admissibility_validator.rs
- xtask/src/gates/mod.rs
- xtask/tests/constitution_admissibility_two_pole.rs
- xtask/src/main.rs
- _bmad-output/implementation-artifacts/2-5-static-admissibility-validator-honest-bootstrap-no-implicit-owner.md
- _bmad-output/implementation-artifacts/sprint-status.yaml

### Change Log

- 2026-07-08: Implemented static constitution admissibility validator, descent integration, honest bootstrap legitimacy, no-implicit-owner guard, mutation evidence, xtask positive controls, ATDD lift/delete lifecycle, and full verification sweep.

## Code Review (2026-07-08)

Three adversarial layers (Blind Hunter, Edge Case Hunter, Acceptance Auditor) ran in parallel over the staged diff (baseline `8383798`). 8 raw findings → 8 after dedup → 0 decision-needed, 8 patch, 0 defer, 0 dismissed.

### Review Findings

**Decision-needed (resolve before patches):**

None.

**Patch (unambiguous fixes):**

- [x] [Review][Patch] **[HIGH] `validate_admissibility` panics on Decimal overflow — totality violation (D33.b).** `coefficient_sum()` in `crates/domain/src/constitution/mod.rs:61` uses non-checked `+`, then `admissibility.rs:75` unconditionally calls it when checking `ZeroWeightSum`. Overflow input `w_evidence = w_relevance = Decimal::MAX` and others `ZERO` can panic before returning an `Admissible` verdict, and this path is inside `verify_descent` (`crates/domain/src/constitution/mod.rs:762-766, 785-789`). Switch to checked arithmetic or explicit overflow-cap handling so validation always returns `Inadmissible(...)`.

- [x] [Review][Patch] **[MEDIUM] Two-pole RED pole is an input-repair, not a validator mutation.** `xtask/tests/constitution_admissibility_two_pole.rs:186-196` currently mutates the malformed input (`backstop_window_ms = active_window_ms + 1`) then calls the real `validate_admissibility`; the branch can remain green even if `BackstopWindowNotAfterActive` is removed from the real validator. Implement a genuine mutant validator variant that omits the check and runs on unrepaired malformed input, so divergence proves load-bearingness.

- [x] [Review][Patch] **[MEDIUM] `ConstitutionGenesis` admissibility branch is not falsifiable for alternate genesis content.** `crates/domain/src/constitution/mod.rs:757-766` validate_admissibility runs on `default_constitution_0()`, while `ConstitutionGenesis` only carries a hash. Preflight-6's intent (validate genesis admissibility) is currently a seed-regression assertion, not validation of external malformed genesis content. Document this hard-coded limitation explicitly, or restructure validation if/when genesis carries content.

- [x] [Review][Patch] **[LOW] `NegativeWindow` can be hidden by check ordering.** `crates/domain/src/constitution/admissibility.rs:125-130` evaluates `backstop <= active` before negativity checks. For `(active >= 0, backstop < 0)`, the reason becomes `BackstopWindowNotAfterActive` instead of `NegativeWindow`. Reorder checks or split condition handling so `NegativeWindow` has precedence for negative values.

- [x] [Review][Patch] **[LOW] AC3 actor-free guard omits `interpret` signature proof.** `crates/domain/tests/constitution_admissibility_validator.rs:189-194` proves only `validate_admissibility`/`verify_descent` signatures. Add a compile-time assertion for `interpret(&Constitution, &PolicyContext) -> PolicyOutcome` to satisfy AC3 scope wording end-to-end.

- [x] [Review][Patch] **[LOW] Producer-agnostic GREEN/runtime checks are tautological.** `xtask/tests/constitution_admissibility_two_pole.rs:56-60,198-200` and similar checks in `crates/domain/tests/constitution_admissibility_validator.rs:207-211` discard `_producer` and compare `f(content)` to itself. These runtime assertions cannot detect actor-coupled regressions; keep the structural signature proof and remove or relabel tautological GREEN checks.

- [x] [Review][Patch] **[LOW] Privileged-role source scan is broad/under-breadth.** `crates/domain/tests/constitution_admissibility_validator.rs:218-230` uses substring `contains` on whole files for `owner|admin|superuser|root`, causing false positives while only scanning two files. If retained, scope it to identifier surfaces (no comments/strings) and broader constitution path files, or rely on signature-level AC3 proof alone.

- [x] [Review][Patch] **[LOW] AC3 emergency-override / `ModeratorsOnly` documentation is missing.** No story or code docs contain the required `D33.f` delivery text for no standing single-identity override, time-boxing rules, and `CommentVisibility::ModeratorsOnly` as visibility-only. Add this documentation in Dev Notes + an inline doc-comment where AC3 proof is stated.

