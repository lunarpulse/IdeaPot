---
baseline_commit: 2eefbae
---

# Story 2.1: Constitution-as-data model — SHAPE / PARAMETER split

Status: done

## Story

As the platform team,
I want the team's governing rules expressed as closed coded forms with data-substituted numbers,
So that policy is versioned, auditable data — never hand-written authority frozen into the compiler or a runtime DSL.

> **First implementation story of Epic 2 — the constitution data model.** Epic 1 built the determinism spine (canonical codec, hash-chain, pure decide/evolve, ledger, projections, wire envelope, shared renderer, 3-view shell, artifact import, and comment anchoring). **Epic 2 is intentional substrate** (no direct user-facing FR by design) — it realizes architecture D33 and underpins FR-16/FR-35/FR-45 surfaced by later epics. Story 2.1 lays the domain types for the SHAPE/PARAMETER audit boundary: closed tagged enums per formula (code) and `Decimal` coefficients (data), interpreted by `match` with **no evaluator and no DSL**. Stories 2.2–2.5 build on this with the interpreter, genesis/amended events, round-open policy-slice pin, and the admissibility validator. _[Source: epics.md#Epic-2 lines 575–680; architecture.md D33, D33.a, D33.b, D11.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — SHAPE enums and PARAMETER Decimals in the constitution module**
**Given** the audit boundary SHAPE-vs-PARAMETER (D33)
**When** a formula is defined in `domain/constitution`
**Then** SHAPE is a closed `#[serde(tag="kind")]`-style coded enum per formula (`WeightFormula::LinearV1{…}`, `GroundingFormula::StepV1`, `ApprovalPolicy` selector — single-variant allowed), interpreted by a `match` with **no evaluator**, and PARAMETER is `Decimal` coefficients only.

_[Source: epics.md#Story-2.1 AC lines 589–591.]_

> **AC1 scope (story-resolved):**
> - "Closed coded enum per formula" = each formula family is its own Rust enum with `#[serde(tag = "kind")]`-style external tagging in canonical form (Pattern 1: extern-tagged `{"Variant": {...}}`). The enum is **append-only** — new variants are a PR + `reducer_version` bump. Removing or renaming variants is a breaking change.
> - "Single-variant allowed" = v1 ships with single-variant formulas (e.g. `WeightFormula::LinearV1 { ... }`). The enum's existence is the seam; the second variant arrives when a new formula shape is needed.
> - "No evaluator" = interpretation is a Rust `match` arm per variant, inlined in the calling code. There is no `eval()` function, no expression tree, no interpreter loop, no DSL parser. The architecture D33.b states: "if there is no evaluator, there is no evaluator to audit."
> - "PARAMETER is `Decimal` coefficients only" = all numeric policy parameters use `rust_decimal::Decimal` (re-exported from `kernel`). Float is banned by lint (Pattern 0). Parameters are `Decimal` fields on the SHAPE enum variants.
> - The constitution module lives at `crates/domain/src/constitution/mod.rs` (architecture line 534: `constitution/ — fluid rule-as-data + total interpreter`).
> - This story does NOT create `ConstitutionGenesis`/`ConstitutionAmended` events (Story 2.3), the interpreter function (Story 2.2), the `PolicySlice` / `RoundOpened` pin (Story 2.4), or the admissibility validator (Story 2.5). It creates only the data types.

**AC2 — Decimal-only serialization with canonical determinism**
**Given** the determinism rules (D11, Pattern 1)
**When** a constitution instance is serialized
**Then** it is **decimal-only** (float denied by lint), uses canonical deterministic (de)serialization included in the golden master, and `constitution_version` = SHA-256 over the canonical bytes.

_[Source: epics.md#Story-2.1 AC lines 593–595.]_

> **AC2 scope (story-resolved):**
> - "Canonical deterministic (de)serialization" = implement `CanonicalEncode` for all SHAPE enums and the `Constitution` aggregate (following the Pattern 1 spec from Story 1.2: alphabetical field order, `begin_map`/`field`/`finish_map`, no float, Decimal normalized via `.normalize()`). Golden vectors added to `domain/tests/golden/`.
> - "`constitution_version` = SHA-256 over the canonical bytes" = the constitution carries a content-hash computed as `sha256(canonicalize(&constitution))`. This hash is the `constitution_version` referenced by `ConstitutionAmended` events (Story 2.3) and the `folded == pinned` self-check (Story 2.2).
> - "Float denied by lint" = Pattern-0 enforcement is already in place (clippy.toml disallows float in domain). No float types appear anywhere in the constitution module.

**AC3 — No-DSL discipline: data may only substitute numbers**
**Given** the rule "data may only substitute numbers into a known closed form"
**When** an amendment attempts branching / loops / composition / user-authored arithmetic
**Then** it is rejected as requiring a new coded SHAPE — there is no DSL ("if there is no evaluator, there is no evaluator to audit").

_[Source: epics.md#Story-2.1 AC lines 597–599.]_

> **AC3 scope (story-resolved):**
> - This AC is enforced **structurally by the type system**, not by a runtime validator. The SHAPE enums are closed — `match` is exhaustive, and a new branch/loop/composition requires adding a new enum variant (which is a code change, not a data change). Parameters are plain `Decimal` fields — there is no expression type, no AST node, no `eval`. The test for AC3 verifies that `CanonicalEncode` round-trips without any expression/AST/eval infrastructure and that the constitution types are structurally closed.
> - The static admissibility validator (Story 2.5) will later enforce that every formula in a constitution is total over its declared input domain. This story ensures the types make non-total formulas unrepresentable.

## Tasks / Subtasks

- [x] **Task 1 — Constitution domain module with SHAPE enums + PARAMETER Decimals (AC1, AC2, AC3)**
  - [x] Create `crates/domain/src/constitution/mod.rs` with the constitution data model:
    - `WeightFormula` enum (SHAPE):
      ```rust
      pub enum WeightFormula {
          LinearV1 {
              w_evidence: Decimal,
              w_intensity: Decimal,
              w_relevance: Decimal,
              w_expertise: Decimal,
          },
      }
      ```
    - `GroundingFormula` enum (SHAPE):
      ```rust
      pub enum GroundingFormula {
          StepV1 {
              required_strength: Decimal,
          },
      }
      ```
    - `ApprovalPolicy` enum (SHAPE — the consent/decision-rule selector):
      ```rust
      pub enum ApprovalPolicy {
          ConsentV1 {
              threshold: Decimal,
              quorum: Decimal,
              supermajority_fallback: Decimal,
          },
      }
      ```
    - `LazyConsensusPolicy` enum (SHAPE):
      ```rust
      pub enum LazyConsensusPolicy {
          OpportunityBasedV1 {
              active_window_ms: Decimal,
              backstop_window_ms: Decimal,
          },
      }
      ```
    - `VoteBudgetPolicy` enum (SHAPE):
      ```rust
      pub enum VoteBudgetPolicy {
          FixedPerRoundV1 {
              budget: Decimal,
          },
      }
      ```
    - `Constitution` value type (pure policy content — no bookkeeping fields):
      ```rust
      pub struct Constitution {
          pub weight_formula: WeightFormula,
          pub grounding_formula: GroundingFormula,
          pub approval_policy: ApprovalPolicy,
          pub lazy_consensus_policy: LazyConsensusPolicy,
          pub vote_budget_policy: VoteBudgetPolicy,
      }
      ```
    - `constitution_version(c: &Constitution) -> Hash` — SHA-256 of canonical bytes (the content-address)
    - `default_constitution_0() -> Constitution` — the `FOUNDER-POSITED, UNRATIFIED` seed defaults, used by Story 2.5's bootstrap. **Pinned values:**
      - `WeightFormula::LinearV1 { w_evidence: 0.25, w_intensity: 0.25, w_relevance: 0.25, w_expertise: 0.25 }` — equal weights, sum to 1.0
      - `GroundingFormula::StepV1 { required_strength: 0.5 }` — middle-of-range pass/fail threshold
      - `ApprovalPolicy::ConsentV1 { threshold: 0.75, quorum: 0.5, supermajority_fallback: 0.667 }` — 75% consent, 50% quorum, 2/3 override
      - `LazyConsensusPolicy::OpportunityBasedV1 { active_window_ms: 86400000, backstop_window_ms: 172800000 }` — 24h active, 48h backstop
      - `VoteBudgetPolicy::FixedPerRoundV1 { budget: 100 }` — 100 vote-points per round
  - [x] Add `pub mod constitution;` to `crates/domain/src/lib.rs`
  - [x] All SHAPE enums: **no `serde`/`sqlx` derives on the authoritative domain enums** (Pattern 0 / D30 rule). The `CanonicalEncode` impl is the only serialization path. Wire DTOs (if needed later) will have their own types.
  - [x] All `Decimal` fields: use `rust_decimal::Decimal` (re-exported from `kernel`). No float anywhere.

- [x] **Task 2 — CanonicalEncode impls + golden vectors (AC2)**
  - [x] Implement `CanonicalEncode` for all types in the constitution module:
    - `WeightFormula` — extern-tagged enum: `{"LinearV1": { "w_evidence": ..., ... }}`; inner fields alphabetical
    - `GroundingFormula` — extern-tagged enum: `{"StepV1": { "required_strength": ... }}`
    - `ApprovalPolicy` — extern-tagged enum: `{"ConsentV1": { "quorum": ..., "supermajority_fallback": ..., "threshold": ... }}`
    - `LazyConsensusPolicy` — extern-tagged enum: `{"OpportunityBasedV1": { "active_window_ms": ..., "backstop_window_ms": ... }}`
    - `VoteBudgetPolicy` — extern-tagged enum: `{"FixedPerRoundV1": { "budget": ... }}`
    - `Constitution` — map: alphabetical fields (`approval_policy`, `grounding_formula`, `lazy_consensus_policy`, `vote_budget_policy`, `weight_formula`)
  - [x] Add golden vectors in `domain/tests/golden/`:
    - `constitution.canonical.hex` — canonical bytes of `default_constitution_0()`
    - `constitution.sha256.hex` — SHA-256 of canonical bytes
    - `constitution.input` — human-readable input parameters
  - [x] Create `crates/domain/tests/constitution_golden.rs` — golden vector test:
    - Assert canonical bytes match frozen golden file
    - Assert SHA-256 matches frozen golden file
    - Assert `constitution_version()` equals the frozen SHA-256
    - **Anti-vacuous mutant:** reorder fields in a mutant encoder → the golden vectors fail (same pattern as Story 1.2)

- [x] **Task 3 — Constitution seed resource file (AC1)**
  - [x] Create `resources/constitution/constitution-0.toml`:
    - **Non-authoritative human-reference only — never parsed at runtime.** The canonical source is `default_constitution_0()` in the domain module. This file documents provenance and intent for human readers.
    - Documents the same seed values as `default_constitution_0()` for all SHAPE/PARAMETER fields
    - Header: `# This file is non-authoritative reference only. The canonical source is default_constitution_0() in domain.`
    - Labeled with `status = "FOUNDER-POSITED, UNRATIFIED"` and `blast_radius = "total"` (D33.f)

- [x] **Task 4 — Tests + verification (AC1, AC2, AC3)**
  - [x] **Domain unit tests:**
    - `Constitution` construction with valid `Decimal` parameters
    - `constitution_version()` is deterministic (same constitution → same hash)
    - `constitution_version()` changes when any parameter changes (sensitivity check — modify one Decimal → different hash)
    - `CanonicalEncode` alphabetical field order is preserved (manual assertion against golden bytes)
    - All `Decimal` fields survive canonical round-trip at different scales (e.g. `1.5`, `0.75`, `100`)
    - `default_constitution_0()` produces a valid constitution with no float
    - `WeightFormula` coefficients sum check (domain helper if applicable)
  - [x] **Golden vector tests (Task 2 detail):**
    - Canonical bytes match frozen file
    - SHA-256 matches frozen file
    - Mutant encoder fails (field reorder → different bytes → golden fails)
  - [x] **Structural/type-system tests (AC3 no-DSL discipline):**
    - Confirm no `eval`, `Expr`, `Ast`, or interpreter-like type exists in the constitution module
    - Constitution types contain only `Decimal` numeric fields and enum variants — no `Box<dyn>`, no `fn` pointers, no closures
  - [x] **Build verification:**
    - `cargo test --workspace` passes
    - `cargo xtask verify` passes (all existing gates green)
    - `cargo build --features server` and `--features web` and `--target wasm32-unknown-unknown` all succeed
    - Guard A, Guard B, DomainDepPurity, clippy all pass
    - No regressions to existing tests

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **This is a pure domain module — Pattern 0 is non-negotiable.** `crates/domain/src/constitution/` must contain zero I/O, zero `std::time`, zero `rand`, zero `std::fs`, zero `serde_json`, zero float. All existing clippy.toml deny-sets and `#![deny(...)]` lints in `domain/src/lib.rs` apply. _[Source: domain/src/lib.rs:1-12; clippy.toml; architecture.md Pattern 0.]_

2. **No `serde`/`sqlx` derives on constitution domain enums.** The D30 rule (Pattern 0 enforcement, architecture.md line 392) states: "domain enums and aggregate structs carry no `serde`/`sqlx` derives." The only serialization path is `CanonicalEncode`. Wire DTOs for constitution types will be separate types (if needed by later stories). The existing `CommentAdded` has `Serialize`/`Deserialize` because it's a reference type, NOT a production domain type — don't follow that pattern. _[Source: architecture.md Pattern 0 line 392; D30.]_

3. **Extern-tagged enum encoding for SHAPE enums.** Pattern 1 specifies: enum tag = externally-tagged, hand-written (`{"Variant": {...}}`). This means `WeightFormula::LinearV1 { w_evidence, ... }` encodes as `{"LinearV1": {"w_evidence": "1.5", ...}}`. Use `enc.begin_map(); enc.field("LinearV1", &inner); enc.finish_map()` where `inner` is a nested map with the variant's fields. This is the same pattern used for `CommentVisibility::Public` → `"Public"`, but with a nested payload. _[Source: architecture.md Pattern 1 line 408.]_

4. **Decimal normalization is mandatory for canonical encoding.** Pattern 1 specifies: `Decimal` → `.normalize()` (strip trailing zeros: `1.50` → `"1.5"`, `-0` → `"0"`, no exponent). The `CanonicalEncoder` already handles `Decimal` via the `field_decimal` or the existing `CanonicalEncode` impl for `Decimal`. Verify that the existing `Decimal` encoding in `CanonicalEncoder` calls `.normalize()`. _[Source: architecture.md Pattern 1 line 405; kernel/src/canonical.rs.]_

5. **The constitution module is organized under `domain/constitution/` — not `domain/substrate/`.** The architecture organizes domain by rate-of-change (line 490): substrate (most stable) / constitution (fluid rule-as-data) / deliberation / artifact. The constitution is its own subdirectory because it has its own clock (D33 "CONFIRMED seam — own clock"). _[Source: architecture.md line 534.]_

6. **`Constitution` is a pure policy value object — no bookkeeping fields.** The `Constitution` struct contains ONLY the SHAPE/PARAMETER policy formulas. It has NO `version` counter, NO `min_reducer_version`, NO aggregate metadata. The monotonic amendment counter and version-axis fields belong on the aggregate state in Story 2.3 — they are fold-derived bookkeeping, not policy content. The `constitution_version` is `sha256(canonicalize(&constitution))` — a content-hash of pure policy. Two constitutions with identical parameters produce the same `constitution_version` regardless of amendment history. _[Source: architecture.md D33.b line 271; preflight review Issue #2.]_

7. **Three orthogonal version axes — don't confuse them.** `reducer_version` (code; golden master keyed to this), `constitution_version` (data; declares `min_reducer_version`), `schema_version` (payload; upcasters). This story introduces `constitution_version` only. The `min_reducer_version` field and the monotonic amendment counter will live on the aggregate state in Story 2.3, NOT on the `Constitution` VO. _[Source: architecture.md D33.b line 271.]_

8. **Do NOT create the `interpret()` function in this story.** That is Story 2.2. This story creates only the data types and their canonical encoding. The interpreter will be a pure function `interpret(policy_slice, ctx) -> PolicyOutcome` that pattern-matches on the SHAPE enums. _[Source: epics.md#Story-2.2.]_

9. **Golden vectors follow the established pattern.** Freeze canonical bytes from a reference constitution into `domain/tests/golden/constitution.*.hex` files. The mutant test reorders fields and asserts the golden fails. Same pattern as Story 1.2 (`canonical_golden.rs`) and Story 1.9 (`comment_golden.rs`). _[Source: Story 1.2; domain/tests/golden/.]_

10. **The `resources/constitution/constitution-0.toml` file is non-authoritative human-reference only — never parsed at runtime.** The canonical source for the seed constitution in code is `default_constitution_0()` in the domain module. The resource file documents the intended defaults and carries the `FOUNDER-POSITED, UNRATIFIED` label. The domain function hardcodes the same values. They must agree but the domain function is the test oracle. _[Source: architecture.md D33.f; resources/constitution/ line 520.]_

11. **Commit message pattern:** Use the story key: `2-1-constitution-as-data-model-shape-parameter-split`. _[Source: Story 1.9 Dev Note #13.]_

12. **Guard B remains critical.** Constitution types live in `domain` (via `application` under `ssr`); they MUST NOT be reachable from the `wasm32-unknown-unknown` web build outside `#[cfg(feature = "server")]`. Since they're pure domain types with no adapter deps, they should be wasm-clean by construction, but verify. _[Source: architecture.md AR-4; Pattern 5.]_

13. **No ATDD requirement for this story.** The sprint-status.yaml `atdd_required` map does NOT list story 2-1. Stories 2.2 (P1), 2.3 (P1), 2.4 (P0), and 2.5 (P1) do have ATDD requirements. _[Source: sprint-status.yaml:176-213.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. New `constitution` module in `domain` depends only on `kernel` (for `Decimal`, `Hash`, `CanonicalEncode`, `CanonicalEncoder`). No violations. _[Source: architecture.md AR-4.]_
- **Guard B:** `web` built for `wasm32` links neither `adapters` nor `application` (except under `ssr`). Constitution domain types are wasm-clean by construction (no I/O deps). _[Source: architecture.md Pattern 5.]_
- **Pattern-0 (domain purity):** constitution module uses only `kernel` types (`Decimal`, `Hash`, `CanonicalBytes`, `CanonicalEncoder`). No I/O, no serde_json, no float. _[Source: clippy.toml; domain/src/lib.rs.]_
- **Pattern-1 (canonical serialization):** extern-tagged enums, alphabetical fields, Decimal normalized, no float, golden vectors mutation-gated. _[Source: architecture.md Pattern 1.]_
- **D11 (deterministic numerics):** `rust_decimal::Decimal` only. No float. _[Source: architecture.md D11.]_
- **D30 (functional core):** no `serde`/`sqlx` derives on domain enums. No `tracing`. Pure value types. _[Source: architecture.md D30.]_
- **D33 (constitution-as-data):** SHAPE = closed tagged enums, PARAMETER = `Decimal`. No evaluator, no DSL. _[Source: architecture.md D33 lines 246-253.]_
- **D33.a (substrate fixed point):** the constitution module is policy, not substrate. Substrate invariants (F1–F5) live in `kernel`/`domain/substrate`. _[Source: architecture.md D33.a.]_
- **D33.f (bootstrap):** `default_constitution_0()` produces a seed labeled `FOUNDER-POSITED, UNRATIFIED`. _[Source: architecture.md D33.f.]_

### Library / framework requirements

- **`rust_decimal`** — already a dependency of `kernel` (re-exported). Used for all policy parameter fields. _[Source: kernel/Cargo.toml; kernel/src/lib.rs:12.]_
- **No new dependencies in domain.** All types use only `kernel` primitives (`Decimal`, `Hash`, `CanonicalBytes`, `CanonicalEncoder`, `Uuid`). _[Source: Pattern-0.]_
- **No new crate members.** The constitution module is a new `mod` inside the existing `domain` crate. _[Source: architecture.md line 531-542.]_

### File structure requirements

**New files:**
- `crates/domain/src/constitution/mod.rs` — SHAPE enums (`WeightFormula`, `GroundingFormula`, `ApprovalPolicy`, `LazyConsensusPolicy`, `VoteBudgetPolicy`), `Constitution` value type, `constitution_version()`, `default_constitution_0()`, `CanonicalEncode` impls
- `crates/domain/tests/constitution_golden.rs` — golden vector + mutant encoder test
- `crates/domain/tests/golden/constitution.canonical.hex` — frozen canonical bytes
- `crates/domain/tests/golden/constitution.sha256.hex` — frozen SHA-256
- `crates/domain/tests/golden/constitution.input` — human-readable input
- `resources/constitution/constitution-0.toml` — non-authoritative human-reference for seed defaults (FOUNDER-POSITED, UNRATIFIED); never parsed at runtime

**Modified files:**
- `crates/domain/src/lib.rs` — add `pub mod constitution;`, add reference constitution fixture functions for golden vectors

**Unchanged (per scope):**
- `crates/kernel/` — no changes (uses existing `Decimal`, `Hash`, `CanonicalEncode` primitives)
- `crates/wire/` — no changes (wire DTOs for constitution are deferred; domain types are not exposed over the wire)
- `crates/application/` — no changes (no handler/service/projection for constitution in this story; the handler lands in Story 2.2+)
- `crates/adapters/` — no changes
- `crates/web/` — no changes (no UI for constitution in this epic by design)
- `crates/server/`, `crates/daemon/`, `crates/cli/` — no changes
- `migrations/` — no changes (migration `0004_constitution.sql` arrives in Story 2.3 with the content-addressed store)

### Testing requirements

**Tier 1 — Unit + golden (ship with this story):**
- `Constitution` construction with valid `Decimal` parameters
- `constitution_version()` determinism: same constitution → same hash (10+ invocations)
- `constitution_version()` sensitivity: modify one Decimal → different hash (one test per formula field, or representative sample)
- `CanonicalEncode` field ordering preserved (manual hex comparison)
- `Decimal` normalization in canonical output (e.g. `1.50` → `"1.5"`)
- Golden vectors: canonical bytes match frozen file
- Golden vectors: SHA-256 matches frozen file
- Mutant encoder: reordered fields → golden fails (anti-vacuous)
- `default_constitution_0()` returns valid constitution with all fields set and matches pinned seed values
- No `eval`/`Expr`/`Ast` type exists in `constitution/mod.rs`

**Always-run verifications:**
- `cargo test --workspace`, `cargo xtask verify`
- Guard A, Guard B, DomainDepPurity, clippy all pass
- `--target wasm32-unknown-unknown` web crate compiles clean

### Previous-story intelligence (Epic 1 retrospective)

- **Epic 1 completed 13/13 stories with 0 blockers.** All P0/P1 ATDD/golden tests passing. _[Source: epic-1-retro-2026-07-03.md.]_
- **Domain purity via automated lints works well.** Enforcing early saves backend cleanup. _[Source: epic-1-retro-2026-07-03.md §5.]_
- **ATDD test schemas should be finalized only after core decide/evolve schemas are stable.** This story has no ATDD requirement, but keep this in mind for Stories 2.2–2.5. _[Source: epic-1-retro-2026-07-03.md §5.]_
- **WASM targets must be compiled on every change.** Always verify `--target wasm32-unknown-unknown` builds cleanly. _[Source: epic-1-retro-2026-07-03.md §4.]_
- **Cross-aggregate evolve pattern is established (for Story 2.3).** Use no-op wildcard arms for new event variants in all existing aggregates. This story does NOT extend `DomainEvent` — that lands in 2.3. _[Source: Story 1.9 Dev Note #8.]_
- **Golden vector pattern is established.** Follow the `include_bytes!` pattern from `domain/tests/golden/` with reference fixture functions in `lib.rs`. _[Source: Story 1.2; domain/tests/canonical_golden.rs; domain/tests/comment_golden.rs.]_
- **CanonicalEncoder already handles Decimal.** Verify the kernel's `CanonicalEncoder` impl for `Decimal` calls `.normalize()` before encoding. If it does, reuse it. If not, fix it in kernel. _[Source: kernel/src/canonical.rs.]_

### Git intelligence (recent commits)

- `2eefbae Retro epic 1` — epic 1 retrospective document.
- `7447603 fix : dioxus compilation desktop` — Dioxus desktop compilation fix.
- `d376834 1-9-anchor-a-rich-markdown-comment-to-a-span-recorded-immutably` — last feature commit; comment system, `EventWithMeta`, provenance causation.
- `5b1cf44 1-8-import-a-bmad-artifact-as-an-artifact` — artifact aggregate, span anchors, server functions.
- Patterns established: `DomainEvent` enum extension, `CanonicalEncode` impls, golden vector files, cross-aggregate `evolve` no-op arms, `lib.rs` reference fixtures.

### Out of scope (do NOT do here — push to the named story)

- `interpret(policy_slice, ctx) -> PolicyOutcome` function → **Story 2.2** _[D33.b]_
- `folded == pinned` self-check → **Story 2.2** _[D33.b]_
- `ConstitutionGenesis`/`ConstitutionAmended` event types, `DomainEvent` extension, cross-aggregate evolve arms → **Story 2.3** (event structs, golden vectors, and `DomainEvent` variant addition land atomically with lineage fields to avoid golden vector churn) _[F3, D7]_
- Content-addressed constitution store → **Story 2.3** _[D33.b]_
- Three orthogonal version axes (`min_reducer_version` on constitution) → **Story 2.3** _[D33.b]_
- `PolicySlice` extraction and `RoundOpened` pinning → **Story 2.4** _[D6, D33.b]_
- Static admissibility validator → **Story 2.5** _[D33.a]_
- Bootstrap legitimacy (provisional mode) → **Story 2.5** _[D33.f]_
- Wire DTOs for constitution types → **deferred to first consumer**
- Pg adapter for constitution events → **Story 2.3** (migration 0004)
- Any UI surface for constitution → **not in Epic 2 by design** (substrate epic)
- Constitution amendment process/governance → **deferred to v2** _[D33.c–g]_
- Dwell filter, doom-loop governor, anti-capture telemetry → **deferred to v2** _[D33.c–g]_

### Project structure notes

- **Constitution module is at `domain/constitution/`, not `domain/substrate/`.** The architecture explicitly separates these (line 532–534): `substrate/` is the most stable (event vocabulary, decide/evolve fold), while `constitution/` is "fluid rule-as-data + total interpreter (CONFIRMED seam — own clock, D33)."
- **The constitution types are shared VOs for later epics.** `WeightFormula`, `ApprovalPolicy`, etc. will be consumed by `deliberation/round` (Story 2.4's `PolicySlice`), `deliberation/consensus` (Epic 7's `decide(votes, pinned)` fold), and `application/process/session_director` (Epic 11's config edits). Keep them clean and well-named.
- **`Constitution` is a pure value object, NOT an aggregate (yet).** It contains only policy formulas — no version counter, no aggregate metadata. The full aggregate pattern (with `decide`/`evolve`, monotonic version counter, and `ConstitutionAmended` events) arrives in Story 2.3 when the content-addressed store + event lineage is built. The `constitution_version()` hash covers only policy content, making it a true content-address.

### References

- _[epics.md#Epic-2 overview lines 575–580]_ — Epic objectives; substrate by design, realizes D33.
- _[epics.md#Story-2.1 lines 581–599]_ — AC verbatim; SHAPE/PARAMETER split.
- _[epics.md#Epic Design Notes lines 287–313]_ — Cross-cutting decisions, seam discipline, gate registry membership.
- _[architecture.md D33 lines 246–253]_ — Constitution-as-data: SHAPE = closed enums (code), PARAMETER = Decimal (data), no evaluator.
- _[architecture.md D33.a lines 255–262]_ — Substrate fixed point F1–F5.
- _[architecture.md D33.b lines 264–272]_ — Deterministic constitution interpreter, version axes, content-addressed store.
- _[architecture.md D33.f lines 285–286]_ — Bootstrap legitimacy: constitution-0, FOUNDER-POSITED, UNRATIFIED.
- _[architecture.md D11 line 87]_ — Deterministic numerics: fixed-point, no float.
- _[architecture.md D30 lines 192–206]_ — Functional core / imperative shell: domain purity, no serde derives on domain enums.
- _[architecture.md Pattern 0 lines 386–394]_ — Determinism keystone: domain purity lint enforcement.
- _[architecture.md Pattern 1 lines 395–412]_ — Canonical serialization: frozen byte-level spec, extern-tagged enums, Decimal normalize, golden vectors.
- _[architecture.md line 531–542]_ — Domain crate structure: substrate / constitution / deliberation / artifact / access / value.
- _[architecture.md line 520]_ — `resources/constitution/` for seed defaults.
- _[architecture.md line 597]_ — Requirements→Structure: Constitution → `domain/constitution` + `resources/constitution`.
- _[kernel/src/lib.rs]_ — Kernel re-exports: `Decimal`, `Uuid`, `sha2`.
- _[kernel/src/canonical.rs]_ — `CanonicalEncode`, `CanonicalEncoder`, `CanonicalBytes`, `sha256`.
- _[kernel/src/epistemic.rs]_ — `EpistemicTier` (referenced by D33.f for the UNRATIFIED label).
- _[domain/src/lib.rs]_ — Current `DomainEvent` enum, `CanonicalEncode` impls, reference fixtures, `DomainError`.
- _[domain/tests/canonical_golden.rs]_ — Golden vector test pattern (Story 1.2).
- _[domain/tests/comment_golden.rs]_ — Golden vector test pattern (Story 1.9).
- _[epic-1-retro-2026-07-03.md]_ — Epic 1 retrospective: insights on domain purity, ATDD timing, WASM verification.
- _[sprint-status.yaml]_ — Story status tracking, ATDD requirements (2-1 has NO ATDD requirement).

## Dev Agent Record

### Agent Model Used

claude-sonnet-5 (Claude Agent SDK, bmad-dev-story workflow)

### Debug Log References
- Golden vectors (`constitution.canonical.hex`/`.sha256.hex`) were generated from `reference_constitution()` (== `default_constitution_0()`) via a throwaway `#[test]` printer (`_tmp_print_golden.rs`, `cargo test -- --nocapture`), then frozen into the checked-in files and the throwaway test deleted — same pattern as Story 1.9's golden generation, but without `cargo xtask regen-golden` since that command only covers the `comment_added` vector.
- Pre-existing, unrelated failures discovered during verification (NOT caused by this story — confirmed via `git stash` reproduction against the pre-story tree):
  1. `cargo xtask verify` → `Gate registry consistency ... FAIL: WatermarkMismatch { sprint_status: 1, const_watermark: 0 }`. `xtask/src/gates/mod.rs`'s `COMPLETED_THROUGH_EPIC` constant was never bumped from `0` to `1` when Epic 1 closed out (`sprint-status.yaml` already has `epic-1: done`); fixing it also requires updating the paired unit test `b_u3_epic_complete_is_dormant_at_watermark_zero` (which pins the constant's value), so it is out of scope for this domain-only story. Every OTHER gate in `cargo xtask verify` passes, including Guard A, Guard B, Domain dep-graph purity, Domain f64/f32 grep, License headers, A11y shell keyflow, and all "PC:" positive controls (golden replay mutant rejection included).
  2. `cargo clippy --workspace -- -D warnings` (the exact CI invocation) fails on pre-existing code in `crates/domain/src/artifact/mod.rs:244` (`while_let_on_iterator`, Story 1.8) and `cargo fmt --check` shows drift across dozens of pre-existing files workspace-wide — both unrelated to this story's files. `cargo clippy -p ideapot-domain -- -A clippy::while_let_on_iterator -D warnings` (i.e. the real CI lint set with only that one pre-existing violation capped) is clean, and `cargo fmt --check` reports zero diffs for every file this story touches.
  - Recommend a follow-up action item (added to `sprint-status.yaml`) to bump `COMPLETED_THROUGH_EPIC` at Epic 1 closeout and fix the `while_let_on_iterator` lint in `artifact/mod.rs`.

### Completion Notes List
- **Task 1 (domain module):** Added `crates/domain/src/constitution/mod.rs` with the 5 closed SHAPE enums (`WeightFormula::LinearV1`, `GroundingFormula::StepV1`, `ApprovalPolicy::ConsentV1`, `LazyConsensusPolicy::OpportunityBasedV1`, `VoteBudgetPolicy::FixedPerRoundV1`), the `Constitution` value object (no bookkeeping fields), `constitution_version()`, and `default_constitution_0()` with the pinned seed values. No `serde`/`sqlx` derives on any type (D30) — `Debug, Clone, PartialEq, Eq` only. `pub mod constitution;` + crate-root re-exports added to `lib.rs`, following the existing `artifact`/`comment` module wiring pattern.
- **Task 2 (CanonicalEncode + golden vectors):** Each SHAPE enum's variant payload is encoded as a nested map via a private borrowed-fields helper struct (e.g. `LinearV1Fields<'a>`), since the encoder's `field(key, value)` is the only way to nest a map as another map's value — matches Dev Note #3's guidance exactly. `Constitution`'s 5 top-level fields and every nested payload's fields are inserted in alphabetical order (documentation only — the codec's `BTreeMap`-backed map sorts regardless of insertion order, proven by a dedicated unit test). Golden vectors frozen in `domain/tests/golden/constitution.{canonical.hex,sha256.hex,input}` (no `EventHeader`/hash-chain wrapping — `Constitution` is a value object, not an event). `constitution_golden.rs` asserts byte-identical replay, `constitution_version() == frozen sha256`, and rejects a hand-rolled reverse-field-order mutant encoder at every map level (anti-vacuous mutant, same pattern as Stories 1.2/1.9).
- **Task 3 (seed resource file):** Added `resources/constitution/constitution-0.toml`, documenting the same pinned values as `default_constitution_0()`, labeled `status = "FOUNDER-POSITED, UNRATIFIED"` / `blast_radius = "total"`, with an explicit non-authoritative/never-parsed-at-runtime header.
- **Task 4 (tests + verification):** 12 domain unit tests in `constitution::tests` (construction, determinism, one sensitivity test per formula, field-order independence, decimal-scale normalization, pinned-seed assertion, coefficient-sum helper, AC3 exhaustive-match structural proof) + 2 golden/mutant tests in `constitution_golden.rs`. `cargo test -p ideapot-domain`: 49 passed. `cargo test --workspace` (skipping the one pre-existing unrelated failure noted below): 190 passed, 4 ignored (Docker-gated Pg tests), 0 regressions. `cargo build -p ideapot-server --features server`, `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown`: both succeed. `cargo xtask verify`: every gate passes except the pre-existing watermark mismatch (see Debug Log). `cargo clippy`/`cargo fmt --check` scoped to this story's files: clean (see Debug Log for the pre-existing, unrelated exceptions elsewhere in the workspace).

### File List
**New files:**
- `crates/domain/src/constitution/mod.rs` — SHAPE enums, `Constitution` VO, `CanonicalEncode` impls, `constitution_version()`, `default_constitution_0()`, unit tests
- `crates/domain/tests/constitution_golden.rs` — golden vector + anti-vacuous mutant encoder test
- `crates/domain/tests/golden/constitution.canonical.hex` — frozen canonical bytes
- `crates/domain/tests/golden/constitution.sha256.hex` — frozen SHA-256
- `crates/domain/tests/golden/constitution.input` — human-readable input documentation
- `resources/constitution/constitution-0.toml` — non-authoritative human-reference seed constitution

**Modified files:**
- `crates/domain/src/lib.rs` — added `pub mod constitution;`, crate-root re-exports of the constitution types, and `reference_constitution()` / `reference_constitution_canonical_bytes()` / `reference_constitution_sha256()` fixture functions for the golden vector suite

### Review Findings

- [x] [Review][Decision] ~~Unrelated `AGENTS.md` added outside story scope~~ — dismissed: user confirmed intentional inclusion
- [x] [Review][Defer] No validation of numeric parameter domains (negative weights, thresholds > 1, etc.) [mod.rs:36-104] — deferred to Story 2.5 (admissibility validator)
- [x] [Review][Defer] No automated regeneration path for constitution golden vectors — pre-existing tooling gap
- [x] [Review][Defer] Pre-existing CI failures: watermark mismatch + clippy while_let_on_iterator [xtask/gates; artifact/mod.rs:244] — documented as action items
- [x] [Review][Defer] kernel CanonicalEncoder: Decimal scale debug_assert only + no duplicate map key assertion [kernel/canonical.rs] — pre-existing kernel concerns

## Change Log

- 2026-07-03: Implemented Story 2.1 — constitution-as-data SHAPE/PARAMETER split. New `domain/constitution` module (5 closed SHAPE enums + `Constitution` VO + `constitution_version()` + `default_constitution_0()`), `CanonicalEncode` impls with nested-map extern-tagged encoding, frozen golden vectors + anti-vacuous mutant test, non-authoritative `resources/constitution/constitution-0.toml`. Verified: `cargo test -p ideapot-domain` 49 pass, `cargo test --workspace` 190 pass/0 fail/4 ignored (1 pre-existing unrelated xtask failure documented in Dev Agent Record, not caused by this story), `cargo xtask verify` all gates green except the same pre-existing watermark mismatch, `cargo build --features server`/`--features web --target wasm32-unknown-unknown` both succeed, clippy/fmt clean on every file this story touches.
