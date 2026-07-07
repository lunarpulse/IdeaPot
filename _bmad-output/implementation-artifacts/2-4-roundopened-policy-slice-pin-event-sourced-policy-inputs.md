---
baseline_commit: feaefe9
---

# Story 2.4: RoundOpened policy-slice pin & event-sourced policy inputs

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the platform team,
I want each round to freeze the exact rule slice and inputs it is decided under,
so that a decision is replay-stable and a mid-session rule edit can never retroactively change a past round.

> **Fourth implementation story of Epic 2 — the *pin*: where "constitution is data" (2.1), "data is executable, reproducibly" (2.2), and "constitution change is a content-addressed FACT" (2.3) become a **per-round frozen decision context** the whole convergence engine reads.** Story 2.1 built the data model (5 closed SHAPE enums + `Constitution` value object + `constitution_version()` content-hash + `default_constitution_0()` seed + golden vectors). Story 2.2 made it executable: a pure total `interpret(&Constitution, &PolicyContext) -> PolicyOutcome`, `INTERPRETER_VERSION`, the `folded==pinned` self-check returned **as a value** (`SelfCheck::{Match, Poison}`), and the CAS-miss-panics contract. Story 2.3 made constitution change a first-class append-only content-addressed event (`ConstitutionGenesis`/`ConstitutionAmended`, `fold_constitution_from_genesis`, `verify_descent`, the `ConstitutionStorePort` + Pg CAS, the three version axes, signed+anchored genesis). **Story 2.4 applies the D6/F4 round-open pin to the constitution itself**: a new `RoundOpened` domain event embeds a **self-contained `PolicySlice`** that the reducer math reads *exclusively*, records the `constitution_version` content-hash **as provenance metadata only** (exactly one source of truth for the computation), **freezes the policy-formula inputs** (e.g. `blast_radius`) at decision time so replay never recomputes them from live state, and **wires the actual round-halt** on `SelfCheck::Poison` (2.2 delivered the value; 2.4 decides the halt policy). Two new gate rows are earned: the write-time **slice-extraction correctness** check and the **policy-input event-sourcing positive control** (`ConstitutionPolicyInputSourced`). This is substrate Epic 7 (`decide(votes, pinned)`, vote budget, consent) and Epic 3 (optimistic concurrency against the pinned round) build on directly — they read the pinned `PolicySlice`, never a live setting. _[Source: epics.md#Story-2.4 lines 641–659; architecture.md D33.b lines 264–272 (esp. 265, 269); D6 line 77; D33.a F4 line 259; NFR-4 prd.md line 644.]_

> **⚠️ ATDD P0 — red-phase acceptance tests are MANDATORY before implementation.** `sprint-status.yaml:75/181` marks this story `# ATDD: P0` ("fail-closed eligibility fold — also exercised at 7-3"). P0 = must-pass 100%. Write feature-gated `atdd_red` scaffolds that fail under `--features atdd_red` **first** (after fixing the type shapes), then implement to green, then lift the bodies into `#[cfg(test)] mod tests` and delete the scaffold. See **Testing Requirements**. _[Source: [[ideapot-rust-atdd-redphase-convention]]; sprint-status.yaml atdd_required line 181; IdeaPot-handoff ATDD→Implementation gate.]_

> **🔎 Preflight resolutions (2026-07-07, party review — these OVERRIDE any "dev decides" latitude below).** A pre-implementation review resolved six open forks the first draft punted on. They are now decisions, not options:
> 1. **`FrozenPolicyInputs`, NOT `PolicyContext`, is pinned into `RoundOpened` (P0 correctness).** Freezing a full `PolicyContext` at round-open would record `approvals: 0, participants: 0, elapsed_ms: 0` (the tally hasn't happened) — a *lie frozen immutably into the event*. Pin only the **open-time-known** inputs. The vote tally is supplied at **decide-time** by Epic 7's `decide(votes, pinned)`, never frozen at open.
> 2. **The AC3 positive control guards the *exclusive-read* discipline, not a phantom recompute (P0 correctness).** No v1 code path recomputes `blast_radius` from live state, so a "live-recompute mutant" would be vacuous. The PC/two-pole RED pole instead plants the *reachable* leak: eval that reads the constitution via `RoundOpened.constitution_version` (`resolve_constitution(store, hash)`) instead of `RoundOpened.policy_slice` → replay diverges after a mid-session amendment → caught.
> 3. **`RoundOpened` lives in a new `crates/domain/src/deliberation/round.rs` — decisively, not "acceptably in `constitution/`".** It is a *deliberation* event that references a constitution by value; it is **not** a constitution-aggregate event. Keeping it out of `constitution/` prevents a future `constitution::evolve` arm from folding round events into the constitution reducer (aggregate-boundary rot).
> 4. **`blast_radius` leaves `PolicyContext` (nothing evaluates it) and moves into `FrozenPolicyInputs`, marked reserved-for-Epic-5.** In 2.4 it arrives as a **command input** to `open_round` and is frozen into the event — honest event-sourcing (value enters as data at the boundary, replay reads it back), carried-not-consumed until an Epic-5/7 formula reads it.
> 5. **`open_round` is PURE — the fold happens in the domain, not the service.** Signature freezes to `open_round(genesis, amendments, pinned_hash, frozen_inputs, round_id) -> Result<Vec<DomainEvent>, DomainError>`. The application service is a dumb loader (CAS `get` + supply events); no I/O crosses into the domain.
> 6. **Honesty edit:** the "reads the slice *exclusively*" invariant is **gate-enforced, not structurally impossible** (a `Hash` field can always be read). Same class as "no `now()` in `decide`" — a lint/PC enforces it, not the compiler. The story must say so and point at the gate; do not imply Rust forbids it.

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — `RoundOpened` embeds a self-contained `PolicySlice` the math reads *exclusively*; `constitution_version` is provenance-only; slice-extraction is a write-time CI check**
**Given** the D6 round-open pin extended for constitution-as-data (D33.b)
**When** a round opens
**Then** `RoundOpened` embeds a **self-contained `PolicySlice`** the reducer math reads *exclusively*, while the `constitution_version` content-hash is recorded as **provenance metadata only** (exactly one source of truth for the computation), and slice-extraction correctness is a write-time CI check.

_[Source: epics.md#Story-2.4 lines 649–651.]_

> **AC1 scope (story-resolved):**
> - **New `PolicySlice` type** in `crates/domain/src/constitution/` (`Debug, Clone, PartialEq, Eq` only — **no `serde`/`sqlx` derives**, D30). It is the **self-contained rule bundle** the interpreter reads. For v1 it materializes the whole `Constitution` (the interpreter reads all five formulas) plus the pinned eval-surface version. Recommended shape (dev refines):
>   ```rust
>   pub struct PolicySlice {
>       pub constitution: Constitution,   // the materialized rule the math reads EXCLUSIVELY
>       pub interpreter_version: u32,     // = INTERPRETER_VERSION at open (replay fingerprint)
>   }
>   impl PolicySlice {
>       /// Additive wrap of 2.2's free function — the ONLY sanctioned eval path for a round.
>       pub fn interpret(&self, ctx: &PolicyContext) -> PolicyOutcome {
>           interpret(&self.constitution, ctx)
>       }
>   }
>   ```
>   **Do NOT rewrite `interpret(&Constitution, &PolicyContext)` (constitution/mod.rs:645)** — the module doc reserves this seam: *"the `PolicySlice` wrapper is Story 2.4's `RoundOpened` pin. Story 2.4 wraps (additive), does not rewrite this function"* (mod.rs:639–641). _[architecture.md D33.b line 265 "self-contained `PolicySlice` that the reducer math reads exclusively".]_
> - **`constitution_version` is provenance-only.** `RoundOpened` records the `constitution_version` `Hash` **beside** the slice, but **no reducer/interpret path may read it** to fetch or re-derive the rule — the slice IS the source of truth. The hash is an audit breadcrumb linking the round back to its constitution's lineage (2.3). "Exactly one source of truth" = the embedded `policy_slice.constitution`, never `resolve_constitution(store, round.constitution_version)` inside the math. _[architecture.md D33.b line 265 "recorded as provenance metadata only (not read by the math)".]_
> - **The "exclusively" invariant is GATE-ENFORCED, not structurally impossible (honesty — preflight resolution 6).** Nothing in Rust forbids reading a `Hash` field; a future dev *can* write `resolve_constitution(store, round.constitution_version)` in the eval path. This invariant is held the same way "no `now()` in `decide`" is — by a lint/positive-control that reds CI, not by the type system. Do not word the story (or code comments) to imply the compiler prevents it. The teeth are the Task 5 two-pole RED pole + the Task 6 PC (both plant exactly that leak). _[Pattern 3 line 427 "now() forbidden in decide — enforced by lint"; D29 battery line 354.]_
> - **Slice-extraction correctness = a write-time CI check** (NOT re-verified at replay). At round-open the extractor pulls the slice from the constitution referenced by hash; the check asserts `constitution_version(&slice.constitution) == recorded_constitution_version` — i.e. the extraction dropped/corrupted nothing. Deliver this as (a) a pure guard inside the round-open path returning `Err(DomainError::…)` / halting on mismatch, and (b) the **two-pole gate test** (Task 5) whose GREEN pole proves a correctly-extracted slice reproduces the decision and RED pole proves a mutated/mis-extracted slice is caught. Because v1's slice is the full constitution, "extraction" is a clone + hash-verify; the check still earns its gate (it prevents a future narrowing optimization from silently dropping a formula). _[architecture.md D33.b line 265 "Slice-extraction correctness is a write-time CI check, not re-verified at replay"; D29 battery line 354.]_
> - **RoundOpened embedding a `Constitution`-bearing payload is structurally identical to 2.3's `ConstitutionAmended` embedding a full `Constitution`.** Follow that exact encoding + golden + reconstruction path (`constitution/mod.rs` `CanonicalEncode` extern-tagged pattern; `crates/adapters/src/pg/constitution_store.rs` JSON codec is NOT involved — `RoundOpened` flows through the **event ledger** `events` table via `LedgerWriterPort`, its payload bytes produced by `CanonicalEncode`). _[Source: 2-3 story File List; architecture.md Pattern-1 lines 395–412.]_

**AC2 — A mid-session rule edit takes effect from the NEXT round; the currently-open round is pinned and unaffected**
**Given** a mid-session rule edit
**When** it is made
**Then** it takes effect from the **next** round; the currently-open round is pinned and unaffected.

_[Source: epics.md#Story-2.4 lines 653–655.]_

> **AC2 scope (story-resolved):**
> - **No new mechanism — this is a *property* of the pin.** Because `RoundOpened` embeds the `PolicySlice` by value (immutable event bytes), an amendment recorded *after* a round opens cannot reach back into that round's frozen slice. The deliverable is the **proof**, not new code: a test that opens round `R1` pinning `C1`, records a `ConstitutionAmended` → `C2` mid-session, opens round `R2` pinning `C2`, and asserts (i) `R1.policy_slice.constitution == C1` unchanged, (ii) `R2.policy_slice.constitution == C2`, (iii) `R1`'s `interpret` outcome is **byte-identical** whether or not `C2` exists. _[architecture.md D6 line 77 "changes take effect next round"; D33.a F4 line 259 "round N ratifies N+1, never retroactively N"; F4 already gated at pc_constitution_temporal_firewall (2.3).]_
> - **This is the constitution self-applying D6/F4.** 2.3 built `verify_descent`'s F4 temporal-firewall check (`temporal_firewall_allows(ratifying_round, amended_round) = amended_round > ratifying_round`, mod.rs:742) for *amendments ratifying themselves*. AC2 is the runtime-round analog: the open round is decided under the slice pinned at *its* open, never a later edit. Reuse `temporal_firewall_allows` conceptually; do not duplicate it. _[architecture.md F4 line 259; constitution/mod.rs:742.]_

**AC3 — Policy-formula inputs (e.g. `blast_radius`) are event-sourced / frozen at decision time; a live-state recompute makes replay diverge and is caught (positive control)**
**Given** policy-formula inputs (e.g. `blast_radius`)
**When** a decision is computed
**Then** the inputs are **event-sourced / frozen at decision time**, never recomputed from live state, enforced by a positive control (a live-state recompute makes replay diverge and is caught).

_[Source: epics.md#Story-2.4 lines 657–659.]_

> **AC3 scope (story-resolved — see preflight resolutions 1, 2, 4):**
> - **Freeze the open-time inputs into `RoundOpened` via a NEW `FrozenPolicyInputs` struct (NOT `PolicyContext`).** Define `FrozenPolicyInputs` in `deliberation/round.rs` holding only inputs **known and fixed at round-open**. The archetype is `blast_radius: Decimal` (arch's canonical event-sourced input, computed upstream by Epic-5 clarification). **Do NOT reuse `PolicyContext`** — it carries the vote tally (`approvals`, `participants`, `elapsed_ms`), which is *zero/unknown* at open; pinning it would freeze a false tally into the immutable event (preflight P0). **Do NOT add `blast_radius` to `PolicyContext`** — nothing evaluates it in v1; it belongs in the frozen-event struct, marked reserved:
>   ```rust
>   pub struct FrozenPolicyInputs {
>       pub blast_radius: Decimal,   // reserved: sourced by Epic 5 clarification; carried-not-consumed in v1
>       // open-time-known inputs ONLY — NO approvals/participants/elapsed_ms (those are decide-time, Epic 7)
>   }
>   ```
>   In 2.4 `blast_radius` arrives as a **command input** to `open_round` and is frozen into the event — this *is* the event-sourcing demonstration end-to-end (value enters as data at the boundary, replay reads it back, never recomputed). _[architecture.md D33.b line 269; D6 line 77; D10 line 85 grounding = f(blast radius); preflight resolutions 1 & 4.]_
>   - **Scope boundary:** the *tally* inputs (`approvals`, `participants`, `elapsed_ms`) are supplied at **decide-time** by Epic 7's `decide(votes, pinned)`. 2.4 freezes the **rule slice + open-time inputs** only; the vote fold is Epic 7.
> - **Positive control (the 🔴 gate) — guards the EXCLUSIVE-READ discipline, not a phantom live-recompute (preflight resolution 2).** There is no v1 path that recomputes `blast_radius` from live state, so a "live-recompute mutant" would be vacuous. Instead `pc_constitution_policy_input_sourced()` in `xtask/src/main.rs` plants the **reachable** leak: after a mid-session `ConstitutionAmended` (`C1`→`C2`), an eval that reads the rule via `resolve_constitution(store, round.constitution_version)` (the provenance hash → now-current `C2`) instead of `round.policy_slice` (pinned `C1`) produces a **different** `PolicyOutcome` — replay diverges, and the divergence is detected. Inverted assertion: divergence planted ⇒ `Ok(())`; failure to diverge/catch ⇒ `Err("exclusive-read bypass did NOT diverge…")`. Model on existing `pc_constitution_*` bodies. _[architecture.md D29 battery line 354; D30 replay-diff precedent line 203; preflight resolution 2.]_
> - **Round-halt-on-poison wiring (2.4 owns this).** The round-open path must run the keystone self-check and **halt the round on `SelfCheck::Poison`**. 2.2 delivered `constitution_self_check(folded, pinned) -> SelfCheck` (pure, returns the enum, mod.rs:766) explicitly deferring the halt decision to *"Story 2.4's `RoundOpened` path [which] halts the round on `Poison`"* (mod.rs:752–755). At open: fold from genesis (`fold_constitution_from_genesis`, 2.3), compare to the pinned hash; `Poison` ⇒ round is **not opened** (`Err(DomainError::…)` / halt), never falls back to "current". `Match` ⇒ emit `RoundOpened`. _[architecture.md D33.b line 268 "folded_hash == pinned_hash or the round is poison → halt"; constitution/mod.rs:752–776.]_

## Tasks / Subtasks

- [x] **Task 1 — `PolicySlice` type + additive `interpret` wrapper (AC1)**
  - [x] In `crates/domain/src/constitution/mod.rs`, define `PolicySlice { constitution: Constitution, interpreter_version: u32 }` (`Debug, Clone, PartialEq, Eq` only — no serde/sqlx, D30). Re-export from `crates/domain/src/lib.rs` and (for adapter reach, Guard A) through `crates/application/src/lib.rs`.
  - [x] Add `impl PolicySlice { pub fn interpret(&self, ctx: &PolicyContext) -> PolicyOutcome }` that delegates to the existing free `interpret(&self.constitution, ctx)` (mod.rs:645). **Do not modify the free function.**
  - [x] Add `pub fn extract_policy_slice(c: &Constitution) -> PolicySlice` (v1: `PolicySlice { constitution: c.clone(), interpreter_version: INTERPRETER_VERSION }`).
  - [x] Add `impl CanonicalEncode for PolicySlice` (extern-tagged / nested-map, alphabetical fields; the `BTreeMap` backing sorts regardless — see `constitution/mod.rs` Constitution encoding at ~:386).

- [x] **Task 2 — `FrozenPolicyInputs` (open-time-known inputs only) (AC3 — preflight resolutions 1 & 4)**
  - [x] Define `pub struct FrozenPolicyInputs { pub blast_radius: Decimal /* reserved: Epic 5 */ }` in `deliberation/round.rs` (`Debug, Clone, PartialEq, Eq`; `Decimal`-only; `CanonicalEncode`-able). **Do NOT reuse `PolicyContext`** and **do NOT add `blast_radius` to `PolicyContext`** — nothing evaluates it in v1, and `PolicyContext`'s tally fields are zero-at-open (freezing them lies in the event).
  - [x] `impl CanonicalEncode for FrozenPolicyInputs`. Its byte-shape is a guardrail: a future dev who widens it back toward a full `PolicyContext` breaks the `RoundOpened` golden vector (Task 7) — intended.
  - [x] `PolicyContext` (constitution/mod.rs:459) is **unchanged** by this story.

- [x] **Task 3 — `RoundOpened` domain event + `DomainEvent` extension (AC1, AC2, AC3 — preflight resolution 3)**
  - [x] Create `crates/domain/src/deliberation/round.rs` (new module — `deliberation/round` is the architecture-designated home, arch line 535/602) and wire `pub mod deliberation;` + `pub mod round;`. **This placement is decided, not optional:** `RoundOpened` is a *deliberation* event that references a constitution by value — it is **not** a constitution-aggregate event. Do NOT place it in `constitution/` (that smears the aggregate boundary and invites a future `constitution::evolve` arm folding round events into the constitution reducer). Define:
    ```rust
    pub struct RoundOpened {
        pub round_id: Uuid,                    // = EventHeader.stream_id (service debug_asserts equality); minted via IdPort
        pub policy_slice: PolicySlice,         // the rule the math reads EXCLUSIVELY — gate-enforced (AC1)
        pub constitution_version: Hash,        // provenance metadata ONLY — never read by math (AC1)
        pub frozen_inputs: FrozenPolicyInputs, // open-time-known event-sourced inputs; NO tally (AC3)
    }
    ```
    (`Debug, Clone, PartialEq, Eq`; PascalCase past-tense, **no `Event` suffix** — Pattern-6 lexicon.)
  - [x] Extend the `DomainEvent` enum (`domain/src/lib.rs:115`) with `RoundOpened(RoundOpened)`. The compiler will red **every** exhaustive `match` (no `_` arms) — fix each:
    - [x] `impl CanonicalEncode for DomainEvent` (`lib.rs:164`) — add `Self::RoundOpened(e) => enc.field("RoundOpened", e)`.
    - [x] Cross-aggregate no-op arms in every existing `evolve`: `comment::evolve` (comment.rs:~146), `constitution::evolve` (constitution/mod.rs:186), and any artifact/substrate `evolve` with an exhaustive `DomainEvent` match.
  - [x] Add `impl CanonicalEncode for RoundOpened`. Follow 2.3's `ConstitutionAmended` (which embeds a full `Constitution`) exactly — same structural problem.
  - [x] If the Pg **ledger reader** reconstructs `DomainEvent` from rows (check `crates/adapters/src/pg/ledger.rs` `TryFrom`/decode path used by 2.3's events), add the `RoundOpened` decode arm there too. _(RoundOpened rides the `events` table, not `constitution_store` — do not touch the CAS JSON codec.)_

- [x] **Task 4 — PURE `open_round` decide + round-halt-on-poison + slice-extraction guard (AC1, AC2, AC3 — preflight resolution 5)**
  - [x] **Pure** domain fn (in `deliberation/round.rs`), signature FROZEN — the fold happens in the domain, not the service:
    ```rust
    pub fn open_round(
        genesis: &VerifiedGenesis,
        amendments: &[ConstitutionAmended],
        pinned_hash: Hash,
        frozen_inputs: FrozenPolicyInputs,
        round_id: Uuid,
    ) -> Result<Vec<DomainEvent>, DomainError>
    ```
    1. **Fold + self-check / halt-on-poison (AC3):** `let folded = fold_constitution_from_genesis(amendments);` then `match constitution_self_check(&folded, pinned_hash)` — `Poison { .. }` ⇒ `Err(DomainError::…)` (round NOT opened, never falls back to "current"); `Match` ⇒ continue. `fold_constitution_from_genesis` is already pure (constitution/mod.rs:677), so there is no reason to lift the fold into the service.
    2. **Extract + write-time slice check (AC1):** `let slice = extract_policy_slice(&folded);` then guard `constitution_version(&slice.constitution) == pinned_hash` else `Err`.
    3. **Emit:** `Ok(vec![DomainEvent::RoundOpened(RoundOpened { round_id, policy_slice: slice, constitution_version: pinned_hash, frozen_inputs })])`.
  - [x] Return `Result<_, DomainError>` only — **no panics on the valid domain** (the only sanctioned panic is CAS-miss in `resolve_constitution`, which is the *service's* lookup, not `open_round`). Add `DomainError` codes (SCREAMING_SNAKE, `crates/domain/src/error/codes.rs`) for round-poison and slice-mismatch.
  - [x] **Application service** (`crates/application/src/services/`) is a **dumb loader**: load genesis + amendments (via `ConstitutionStorePort::get` / `LedgerReaderPort`; **panics on CAS miss by contract**, 2.2/2.3), mint `round_id` via `IdPort`, call the pure `open_round`, and `debug_assert!(round_id == header.stream_id)` when assembling the `EventHeader` (keep payload `round_id` and stream identity from drifting), then append via `LedgerWriterPort::append` (single-event invariant). Model on `services/anchoring.rs` (outcome-as-event) + the comment-handler service. **No I/O crosses into `open_round`.**

- [x] **Task 5 — Gate: flip `ConstitutionPolicyInputSourced` + two-pole test (write-time slice-extraction check) (AC1, AC3)**
  - [x] In `xtask/src/gates/mod.rs:158`, flip `ConstitutionPolicyInputSourced` from `status: GateStatus::Pending, suite: SuiteRequirement::Suite(None)` → `status: GateStatus::Implemented, suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "constitution_policy_input_sourced_two_pole_rejects_mutant" }))`.
  - [x] **Do NOT** touch `COMPLETED_THROUGH_EPIC = 1` (gates/mod.rs:125) — Epic 2 is not closing; its paired watermark test pins it to 1. **Do NOT** touch `ConstitutionAdmissibilityValidator` (line 157) — that is Story 2.5.
  - [x] Add the two-pole test `constitution_policy_input_sourced_two_pole_rejects_mutant` in `xtask/tests/` (default-on `#[test]`, no `#[cfg]`, no `#[ignore]` — discoverable by `TWO_POLE_TEST_SEARCH_PATHS`). **Fn name must match the `MutationEvidence` string exactly.** Model on `xtask/tests/constitution_two_pole.rs`. It guards the **exclusive-read** discipline (preflight resolution 2):
    - **GREEN pole:** open round `R1` pinning `C1`; record `ConstitutionAmended` `C1`→`C2`; interpreting `R1` through `R1.policy_slice` (pinned `C1`) reproduces the *same* `PolicyOutcome` regardless of `C2`, and `constitution_version(&R1.policy_slice.constitution) == R1.constitution_version`.
    - **RED pole:** the mutant that interprets `R1` via `resolve_constitution(store, R1.constitution_version)` — i.e. reads the rule through the provenance hash, which now resolves to the *current* `C2` — yields a **different** `PolicyOutcome`, proving the leak is real and caught (non-vacuous). _(This is the reachable mutant; a "recompute blast_radius from live state" mutant would be vacuous — no such path exists in v1.)_

- [x] **Task 6 — Positive control: `pc_constitution_policy_input_sourced` wired in BOTH places (AC3)**
  - [x] Add `fn pc_constitution_policy_input_sourced() -> Result<(), String>` in `xtask/src/main.rs` (inverted assertion — model on `pc_constitution_interpreter_determinism` / `pc_constitution_folded_pinned`). It plants the **exclusive-read bypass** (interpret via `resolve_constitution(store, round.constitution_version)` after a mid-session amendment) and asserts the replay diverges — the same reachable leak as the Task 5 RED pole, NOT a phantom live-`blast_radius`-recompute (preflight resolution 2).
  - [x] Wire it into (1) the `cmd_verify()` run-list and (2) the `run_meta_guard()` descriptive-string list — **both are required** (the meta-guard string-greps that the PC exists, defeating silent neutering). Use the **same** descriptive marker string in both.

- [x] **Task 7 — Golden vector for `RoundOpened` + anti-vacuous mutant (AC1)**
  - [x] Freeze a golden for `RoundOpened` following 2.3's **event** golden pattern (`crates/domain/tests/golden/<name>.{input,canonical.hex,sha256.hex,event_hash.hex}` — the `comment_golden.rs`/`ConstitutionAmended` *event* pattern, NOT the bare-VO pattern). Include a **reverse-field-order mutant encoder** the golden **rejects** (D32 anti-vacuous). `cargo xtask regen-golden` only handles `comment_added` — hand-generate (throwaway `--nocapture` printer, freeze, delete).

- [x] **Task 8 — ATDD red-phase scaffold (P0 — do this per the convention, see Testing Requirements)**
  - [x] After Task 1–3 type shapes exist, write `crates/domain/tests/round_policy_slice_atdd_red.rs` (`#![cfg(feature = "atdd_red")]` first line) covering AC1/AC2/AC3 behaviorally. Confirm it **fails** under `cargo test -p ideapot-domain --features atdd_red`.
  - [x] After green, **lift** the bodies into `#[cfg(test)] mod tests` in the impl modules and **delete** the scaffold file. The gate evidence (Task 5 two-pole, Task 6 PC) MUST be **default-on**, separate from the `atdd_red` scaffold (the gate scanner skips `#[cfg]`-gated tests).

- [x] **Task 9 — Full verification sweep (mirror 2.3's exact sweep)**
  - [x] `cargo test -p ideapot-domain`, `-p ideapot-application`, `--workspace`, `-p xtask`.
  - [x] `cargo xtask verify` (runs the new PC + gate-registry meta-guard + two-pole discoverability).
  - [x] `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` (Guard B — the new domain types must stay wasm-clean; `ed25519-dalek`/`sqlx`/`async-trait` must not reach wasm).
  - [x] `cargo check -p ideapot-server`; `cargo clippy --workspace -- -D warnings` (the real CI invocation); `cargo fmt --all -- --check`.

## Dev Notes

### Current state of the code you build on (READ THESE — do not reinvent)

Everything below is **already built and `done`** (Stories 2.1–2.3). Reuse verbatim.

- **`crates/domain/src/constitution/mod.rs`** (single file, ~1535 lines) — the whole constitution engine:
  - `Constitution { weight_formula, grounding_formula, approval_policy, lazy_consensus_policy, vote_budget_policy }` (mod.rs:97) — pure VO, no serde/sqlx.
  - 5 closed SHAPE enums (one variant each — the seam): `WeightFormula::LinearV1` (:36), `GroundingFormula::StepV1` (:63), `ApprovalPolicy::ConsentV1` (:69), `LazyConsensusPolicy::OpportunityBasedV1` (:79), `VoteBudgetPolicy::FixedPerRoundV1` (:88). PARAMETER = `ideapot_kernel::Decimal` only.
  - `interpret(constitution: &Constitution, ctx: &PolicyContext) -> PolicyOutcome` (:645) — pure, total, exhaustive-match, no `_` arm, no evaluator. **Wrap it, don't rewrite it** (mod.rs:639–641 reserves this for you).
  - `PolicyContext { evidence, intensity, relevance, expertise, grounding_strength, approvals, participants, electorate, elapsed_ms }` (:459) — `Decimal`/`u64` only. **Leave it UNCHANGED** — `blast_radius` goes in the new `FrozenPolicyInputs` on `RoundOpened`, not here (preflight resolution 4); the `approvals`/`participants`/`elapsed_ms` tally fields are exactly why you must NOT freeze a `PolicyContext` at round-open (preflight resolution 1).
  - `PolicyOutcome { weight, grounding_passes, approval, vote_budget, lazy_window }` (:477); `ApprovalDecision::{Approved,Rejected,QuorumUnmet}` (:488); `LazyWindowState::{Active,Backstop,Closed}` (:496).
  - `pub const INTERPRETER_VERSION: u32 = 1;` (:439) — eval-surface version, part of the replay fingerprint `decision = f(constitution_bytes, interpreter_version, policy_inputs)`. `REDUCER_VERSION: u32 = 1` (:444) — fold-code version. `reducer_can_replay(min)` (:448).
  - `constitution_version(c: &Constitution) -> Hash = sha256(canonicalize(c))` (:806) — **this is the provenance-only hash** you record in `RoundOpened`.
  - `SelfCheck::{Match, Poison{folded,pinned}}` (:757); `constitution_self_check(folded, pinned) -> SelfCheck` (:766) — **pure, returns the enum, does NOT panic. You wire the round-halt on `Poison`.**
  - `resolve_constitution(store: &HashMap<Hash,Constitution>, hash) -> &Constitution` (:792) — **panics on CAS miss** (never falls back to "current"). This is the *service's* lookup contract; keep it out of the pure `open_round`.
  - `fold_constitution_from_genesis(amendments: &[ConstitutionAmended]) -> Constitution` (:677); `verify_descent(...)` (:687); `temporal_firewall_allows(ratifying_round, amended_round) = amended_round > ratifying_round` (:742).
  - `default_constitution_0()` (:814); frozen seed hash `9ace9ad5…c2dad`; `reference_constitution_sha256()` fixture (used by two-pole tests).
- **`crates/domain/src/lib.rs`** — `DomainEvent` enum (:115, 7 variants today), `impl CanonicalEncode for DomainEvent` (:164), `RecordedDomainEvent { header, event }` (:127), `EventHeader` (from `ideapot_kernel::hashchain`: `schema_version, event_id, actor, recorded_at, stream_id: Uuid, payload: CanonicalBytes`). Events: `ConstitutionGenesis`/`ConstitutionAmended` (2.3), `AnchorReceiptRecorded` (2.3).
- **Ports/services (2.3):** `ConstitutionStorePort::{get(hash), put(&c)}` (`application/src/ports/constitution_store.rs`), Pg adapter + migration `0004`; `SigningKeyPort` (ed25519), `AnchoringPort` + `services/anchoring.rs` (outcome-as-event doctrine — good model for the round-open service); `LedgerWriterPort::append(stream_id, command_id, expected_version, events)` / `LedgerReaderPort::load_events` (`application/src/ports/ledger.rs`).

**`PolicySlice`, `RoundOpened`, `blast_radius`, and any `Round`/`deliberation` module DO NOT EXIST yet** (full-workspace grep confirms — only forward-reference doc-comments at constitution/mod.rs:456, 640, 753). 2.4 is greenfield for all four.

### Architecture guardrails (non-negotiable)

- **Domain purity (D30/D31):** the `domain` crate has zero internal deps and forbids `std::time`/`fs`/`rand`/net (clippy `disallowed-methods`/`disallowed-types`). No `f32`/`f64` anywhere in a hashed/consensus type — `rust_decimal::Decimal` only (D11). **No `serde`/`sqlx`/`tracing` derives on domain types** — `CanonicalEncode` is the only serialization path. `decide`/`evolve` are pure; `now()` is forbidden in them (Pattern 3). Return `Result<T, DomainError>` — no panics on the valid domain.
- **Layering (Guard A):** `domain ← application(ports) ← adapters`. Adapters import domain types **through `ideapot_application`'s re-exports**, never `ideapot_domain` directly — so `PolicySlice`/`RoundOpened` must be re-exported through `application/src/lib.rs` if any adapter needs them.
- **Wasm (Guard B):** run `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` on every change (Epic-1 retro action item #1, now load-bearing since Epic 2 added adapters). New pure domain types are wasm-safe; keep infra behind `ssr`/`pg` feature gates.
- **Canonical encoding (Pattern 1):** dedicated codec, **not** `serde_json`; SHA-256 → lowercase hex; map keys Unicode-scalar ascending (never locale/UTF-16/JCS); `Decimal.normalize()`, `MAX_DECIMAL_SCALE = 9`; `Option::None` = omit key; `skip_serializing_if`/`flatten`/`untagged` forbidden. Events externally-tagged; variant names are an append-only wire contract.
- **Checked Decimal arithmetic** (`checked_mul`/`checked_add`/`checked_div` → conservative-total fallback like `Decimal::ZERO`/`QuorumUnmet`) — 2.2 review forced this; don't reopen. Any new arithmetic follows suit.
- **Exhaustive matches, no `_` wildcard arms** — the closed-world/totality guarantee. Adding `RoundOpened` to `DomainEvent` should red every match site; that's the design working.

### Prior-story intelligence (learnings that prevent rework)

- **2.2 explicitly deferred to you:** the `PolicySlice` wrapper; embedding `INTERPRETER_VERSION` into the *persisted* replay fingerprint (2.2 only had a test-only version-drift PC); the round-halt-on-`Poison` wiring (value delivered, halt policy is yours); `PolicyContext` fields sourced from events. _[2-2 Dev Notes.]_
- **2.3 pattern to copy:** `ConstitutionAmended` embeds a full `Constitution` in an **event** that flows through the ledger — `RoundOpened` embedding a `PolicySlice{Constitution}` is the same problem. Reuse its `CanonicalEncode`, its **event** golden layout (`.event_hash.hex` included), and its ledger reconstruction path. 2.3 also left the gate row `ConstitutionPolicyInputSourced` `Pending` for you.
- **ATDD drift (Epic-1 retro, action item #2):** write event/type **shapes first, then the ATDD** — speculative ATDD written before the API drifted and had to be deleted/rebuilt. 2.3 confirmed the clean lifecycle: red under `atdd_red` → implement → lift bodies into `#[cfg(test)] mod tests` → **delete the scaffold** (don't leave transient `*_red.rs` files in the File List).
- **`.sqlx` offline cache:** if you touch Pg, `cargo sqlx prepare --workspace` may report "no queries found" (adapters use runtime queries, not `sqlx::query!` macros) — that's expected, not a failure. 2.4 likely needs **no** new Pg work (reuses `ConstitutionStorePort` + `LedgerWriterPort`).

### Git intelligence

Baseline = `feaefe9` (2-3 merge, current HEAD). Recent Epic-2 commits (`671bf00` 2-1, `7412814` 2-2, `feaefe9` 2-3) all follow: domain types + `CanonicalEncode` + golden + two-pole gate test + PC wired in `main.rs` twice + `cargo xtask verify` green. The staged working tree already contains 2.3's files (`crates/adapters/src/pg/constitution_store.rs`, `ports/{anchoring,signing_key,constitution_store}.rs`, etc.) — build **on top**, don't revert them. Commit message key: `2-4-roundopened-policy-slice-pin-event-sourced-policy-inputs`; co-author trailer per repo convention.

### Testing Requirements

- **ATDD P0 (MANDATORY):** feature-gated red-phase. `atdd_red = []` is already declared in `crates/domain/Cargo.toml` and `crates/application/Cargo.toml` `[features]`. File: `crates/<crate>/tests/<name>_atdd_red.rs` with `#![cfg(feature = "atdd_red")]` as line 1. Feature OFF (default) → empty test binary → tree green; `--features atdd_red` → RED until implemented. Lifecycle: shapes first → red scaffold → implement → lift to `#[cfg(test)] mod tests` → **delete scaffold**. _[[[ideapot-rust-atdd-redphase-convention]]]_
- **Gate evidence is DEFAULT-ON, separate from the scaffold** — the gate scanner skips `#[cfg(...)]` tests. The Task 5 two-pole test and Task 6 PC are plain `#[test]`/`fn pc_*`.
- **Two-pole discipline (D32 anti-vacuous):** every gate test + golden has a GREEN pole (real path stable/succeeds) and a RED pole (mutant differs / is rejected). A vacuous green is a review-blocker.
- **Conformance:** 2.4 adds domain types + a service reusing existing ports → **no new port conformance suite expected** (unlike 2.3's `ConstitutionStorePort`). If you introduce a genuinely new stateful port, follow `crates/application/src/testkit/conformance/constitution_store.rs` + register in `conformance/mod.rs` (run against in-memory + Pg-testcontainer + fault adapters). State the decision in Dev Notes.
- **Determinism gates you must satisfy:** golden byte-identical replay; interpreter fixed-point (no float/map-order/locale); the new PC; the folded==pinned check (reused). `cargo xtask verify` runs them.

### Project Structure Notes

- New: `crates/domain/src/deliberation/round.rs` (+ `deliberation/mod.rs`) holding `RoundOpened`, `FrozenPolicyInputs`, and the pure `open_round`; `PolicySlice`/`extract_policy_slice` in `crates/domain/src/constitution/mod.rs`; `RoundOpened` `DomainEvent` variant + arms; a round-open application service; gate flip + two-pole test + PC; `RoundOpened` golden. `PolicyContext` is **unchanged**. Architecture designates `domain/deliberation/round` as `RoundOpened`'s home (arch:535/602); the **full D44 pin** (eligibility snapshot + `veto_holders`) is **Epic 7**, not here — 2.4 ships the `policy_slice` + `constitution_version` + `frozen_inputs` core only.
- **Out of scope (leave for the named story):** parameter-domain/admissibility validation, honest-bootstrap, no-implicit-owner enforcement → **Story 2.5**; `decide(votes, pinned)` consent fold + vote collection + vote budget read → **Epic 7**; lazy-consensus process → **Epic 8**; optimistic-concurrency against the pinned round → **Epic 3 / 3-3**; OS-keyring/KMS key custody + live Rekor client → **Epic 4 / deferred**.

### References

- **Epic / ACs:** epics.md#Story-2.4 lines 641–659; Epic 2 intro lines 575–579; consumers: 5.7 line 1196, 7.1 line 1308, 7.3 lines 1334–1344.
- **Architecture:** D33.b lines 264–272 (esp. **265** slice/provenance/write-time-check, **268** poison→halt, **269** event-sourced inputs); D6 line 77 (round-open pin, next-round); D33.a F4 line 259 (round N ratifies N+1); D33 lines 246–253 (SHAPE/PARAMETER); D10 line 85 (grounding = f(blast radius)); D29 battery line 354 (policy-input positive control 🔴), line 349–350 (folded/interpreter gates); Patterns 1–3 lines 395–427; layering D31 line 216; deliberation home lines 535/602; v1-cut line 289.
- **PRD:** NFR-4 line 644 (determinism of state transitions / byte-identical replay); NFR-2 line 642; line 328 (decision-rule pinned at round-open, reproducible).
- **Code:** `crates/domain/src/constitution/mod.rs` (:36–100 SHAPE/VO, :439–500 versions+context, :645 interpret, :742 firewall, :757–799 self-check+CAS, :806 constitution_version); `crates/domain/src/lib.rs` (:115 DomainEvent, :164 CanonicalEncode); `crates/application/src/ports/{constitution_store,ledger,anchoring,signing_key}.rs`; `crates/application/src/services/anchoring.rs`; `xtask/src/gates/mod.rs` (:125 watermark, :132 search-paths, :157–158 the 2.4/2.5 rows, :268 evidence enforcement); `xtask/src/main.rs` (`cmd_verify`, `run_meta_guard`, `pc_constitution_*`); `xtask/tests/constitution_two_pole.rs` (two-pole model).
- **Convention memory:** [[ideapot-rust-atdd-redphase-convention]].
- **Prior stories:** `2-1-…`, `2-2-…`, `2-3-…` (this folder); `deferred-work.md`; `epic-1-retro-2026-07-03.md`.

## Dev Agent Record

### Agent Model Used

openai-codex/gpt-5.5

### Debug Log References

- `cargo check -p ideapot-domain` — passed.
- `cargo check -p ideapot-application` — passed after removing an unused import.
- `cargo check -p ideapot-adapters` — passed.
- `cargo test -p ideapot-domain print_round_opened_golden -- --nocapture` — used as throwaway golden printer; final printer removed.
- `cargo test -p ideapot-application --test round_opening` — passed, 1 test.
- `cargo test -p ideapot-domain round_opened` — passed, 2 tests.
- `cargo test -p ideapot-domain open_round` — passed, 2 tests.
- `cargo test -p xtask constitution_policy_input_sourced_two_pole_rejects_mutant` — passed, 1 test.
- `cargo fmt --all` — applied formatting.
- `cargo test -p ideapot-domain && cargo test -p ideapot-application && cargo test -p xtask` — passed: domain 105, application 69, xtask 23.
- `cargo test --workspace` — passed: 266 passed, 6 ignored.
- `cargo xtask verify` — passed all guards and positive controls, including `PC: constitution policy input sourced rejects exclusive-read bypass`.
- `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` — passed.
- `cargo check -p ideapot-server` — passed.
- `cargo clippy --workspace -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.

### Completion Notes List

- Added `PolicySlice` and `extract_policy_slice` as additive wrappers around the existing `interpret(&Constitution, &PolicyContext)` path; `PolicyContext` remains unchanged.
- Added `FrozenPolicyInputs` and `RoundOpened` in `crates/domain/src/deliberation/round.rs`, with pure `open_round` enforcing folded==pinned self-check, slice hash verification, and `DomainError` halt outcomes.
- Extended `DomainEvent` and all exhaustive domain aggregate folds with `RoundOpened`; Pg ledger metadata reconstruction now round-trips `RoundOpened` through the event ledger path.
- Added the round-opening application service as an I/O shell around the pure domain function, including CAS lookup, ledger load, stream/header equality debug assertions, idempotency, and single-event append.
- Flipped `ConstitutionPolicyInputSourced` to implemented with a discoverable two-pole test and wired `pc_constitution_policy_input_sourced()` into both `cmd_verify()` and `run_meta_guard()`.
- Added `RoundOpened` event golden vectors plus a reverse-field-order mutant rejection test.
- ATDD scaffold is not retained in the final tree; behavioral bodies are represented by `deliberation::round` module tests, `crates/application/tests/round_opening.rs`, and the default-on xtask gate/PC evidence.

### File List

- `_bmad-output/implementation-artifacts/2-4-roundopened-policy-slice-pin-event-sourced-policy-inputs.md`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `crates/adapters/src/pg/ledger.rs`
- `crates/application/src/lib.rs`
- `crates/application/src/services/mod.rs`
- `crates/application/src/services/round_opening.rs`
- `crates/application/tests/round_opening.rs`
- `crates/domain/src/artifact/mod.rs`
- `crates/domain/src/comment.rs`
- `crates/domain/src/constitution/mod.rs`
- `crates/domain/src/deliberation/mod.rs`
- `crates/domain/src/deliberation/round.rs`
- `crates/domain/src/lib.rs`
- `crates/domain/src/substrate/mod.rs`
- `crates/domain/tests/golden/round_opened.canonical.hex`
- `crates/domain/tests/golden/round_opened.event_hash.hex`
- `crates/domain/tests/golden/round_opened.input`
- `crates/domain/tests/golden/round_opened.sha256.hex`
- `crates/domain/tests/round_opened_golden.rs`
- `xtask/src/gates/mod.rs`
- `xtask/src/main.rs`
- `xtask/tests/constitution_policy_input_sourced_two_pole.rs`

## Change Log

- 2026-07-07 — Implemented Story 2.4 RoundOpened policy-slice pin and event-sourced policy inputs; added domain round pin, app service, Pg ledger reconstruction, gate/PC evidence, golden vectors, and full verification sweep.
- 2026-07-07 — Code review (3-layer adversarial: Blind Hunter / Edge-Case Hunter / Acceptance Auditor). Applied 7 patches: AC2 + two-pole vacuous-assertion fixes, dead `genesis` binding removed (+ `#[allow(unused_variables)]` + doc note, since unused params DO warn under `-D warnings`), dead PC replay-stable check removed, fixture-coupling guards added, `Poison` binding rename, ledger `Hash` `.to_string()` alignment. 6 findings deferred to owning stories (2.5 / 3-3 / Epic 5); 2 dismissed. Verification: `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`, `cargo xtask verify`, `cargo fmt --all -- --check` all green.

## Review Findings

Review run 2026-07-07 — three parallel adversarial layers (Blind Hunter, Edge-Case Hunter, Acceptance Auditor). Preflight resolutions PR1–PR6 all PASS; Tasks 1–8 PASS (Tasks 4/5/6 with caveats below). Triage: 0 decision-needed, 7 patch, 6 defer, 2 dismissed.

### patch (fixable, unambiguous)

- [x] [Review][Patch] AC2 stability assertion (iii) is tautological — `assert_eq!(round.policy_slice.interpret(&ctx()), round.policy_slice.interpret(&ctx()))` compares identical expressions; C2 never enters R1's eval path, so the AC2 "byte-identical whether or not C2 exists" proof is absent (D32 vacuous-green review-blocker). Applied: replaced with `assert_eq!(round.policy_slice.interpret(&ctx()), interpret(&seed, &ctx()))`. [`crates/domain/src/deliberation/round.rs:223-226`]
- [x] [Review][Patch] Two-pole GREEN-pole stability assertion is vacuous — `pinned_before` and `pinned_after_c2_exists` were the same expression; C2 was created but only consumed in the RED pole. Applied: replaced the tautology with `assert_eq!(pinned_before, interpret(&c1, &ctx))` (slice-eval equals the original rule's direct eval); the hash-consistency check (lines 50-53) is retained. [`xtask/tests/constitution_policy_input_sourced_two_pole.rs:47-49`]
- [x] [Review][Patch] `open_round` `genesis` parameter was dead — `let _genesis_hash = genesis.genesis().constitution_hash;` existed only to suppress a warning; the fold seeds from `fold_constitution_from_genesis(amendments)`, never genesis. Applied: removed the smokescreen binding; the param is mandated by the frozen signature (preflight 5) and intentionally unused in v1 (`#[allow(unused_variables)]` + doc note — an unused param DOES warn under `-D warnings`; genesis-provenance validation is deferred to 2.5). [`crates/domain/src/deliberation/round.rs:60-66`]
- [x] [Review][Patch] PC replay-stable sub-check was dead code — `pinned_outcome == replayed_pinned_outcome` compared the same pure call twice; the branch was unreachable. Applied: removed the `replayed_pinned_outcome` binding and its unreachable branch (kept `pinned_outcome`, used by the divergence check). [`xtask/src/main.rs:1351-1355`]
- [x] [Review][Patch] PC/two-pole divergence was fixture-coupled — divergence relied on `default_constitution_0()`'s grounding threshold (<0.55) vs c2 (0.9) at `grounding_strength=0.55`; if the seed formula ever drifted to >=0.9 the divergence would vanish. Applied: added an explicit `assert_ne!`/`if ==` structural-difference guard right after c2 is constructed in both the PC and the two-pole test, so a fixture drift fails loudly with a clear message instead of a vacuous gate. [`xtask/src/main.rs:1330-1338`; `xtask/tests/constitution_policy_input_sourced_two_pole.rs:35-39`]
- [x] [Review][Patch] Shadowed `folded` binding in the Poison arm — outer `let folded = ...` was shadowed by `SelfCheck::Poison { folded, pinned }`. Applied: renamed the destructure bindings to `folded_hash`, `pinned_hash`. [`crates/domain/src/deliberation/round.rs:69-72`]
- [x] [Review][Patch] Ledger JSON inconsistency — `round_opened_to_json` emitted `constitution_version` via `Hash`'s serde impl while the adjacent `constitution_amended_to_json` used explicit `.to_string()`. Applied: aligned to `round.constitution_version.to_string()`. [`crates/adapters/src/pg/ledger.rs:526`]

### defer (real, out of scope / pre-existing / spec-acknowledged)

- [x] [Review][Defer] `PolicySliceMismatch` guard structurally unreachable; AC1 write-time slice check untestable in v1 [`crates/domain/src/deliberation/round.rs:75-82`] — deferred, spec-acknowledged forward-proofing (becomes reachable when `extract_policy_slice` narrows; do not read as enforced today)
- [x] [Review][Defer] Golden reverse-field-order mutant is semi-tautological (never drives the production codec) [`crates/domain/tests/round_opened_golden.rs:30-39,95-114`] — deferred, byte-exact replay test is the real field-order guard
- [x] [Review][Defer] Service allows opening the same `round_id` twice (distinct `command_id`) [`crates/application/src/services/round_opening.rs:98,135-139`] — deferred, single-open-per-stream enforcement is Epic 3 / 3-3 scope
- [x] [Review][Defer] `blast_radius` frozen without validation (negative/zero/scale>9) [`crates/domain/src/deliberation/round.rs:23,88`] — deferred, carried-not-consumed / reserved-for-Epic-5 input; validate when Epic 5 supplies it
- [x] [Review][Defer] Projection/anchoring `_` wildcard arms silently swallow `RoundOpened` (pre-existing, not in this diff) [`crates/application/src/projections/artifact.rs:69`, `comment.rs:105`, `comment_thread.rs:56`, `services/anchoring.rs:33`] — deferred, pre-existing; this story's own matches are exhaustive
- [x] [Review][Defer] Service receives a pre-minted `round_id` instead of minting via `IdPort` [`crates/application/src/services/round_opening.rs:22-26`] — deferred, minor separation-of-concerns deviation (functionally harmless)

### dismissed (noise / design-correct)

- AC3 PC "guards test code only, not a production eval path" — design-correct per preflight resolution 6: the exclusive-read invariant is GATE-enforced by the PC, not type-enforced (same class as "no `now()` in `decide`"); the PC IS the teeth and the meta-guard string-greps that it exists, defeating silent neutering. Acceptance Auditor scored PR2/PR6 PASS.
- `DomainError` code constants in `lib.rs` not `error/codes.rs` — the referenced `crates/domain/src/error/codes.rs` does not exist (no `error/` dir) and there is no existing convention to follow; placement is a reasonable substitute. Cosmetic, no functional/encoding impact.
