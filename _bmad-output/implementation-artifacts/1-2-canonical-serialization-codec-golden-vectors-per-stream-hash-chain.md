---
baseline_commit: 399d7eee28fe4935bbf90bb0ef71986f65b03d5a
---

# Story 1.2: Canonical serialization codec, golden vectors & per-stream hash-chain
Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want the frozen canonical codec, golden vectors, and per-aggregate-stream hash-chain in `kernel`,
so that every hash in the system is computed over one deterministic byte representation that cannot silently drift.

> **This is the third implementation story of Epic 1 and the byte-determinism keystone (Patterns P1 + P2).** Stories 1.1a/1.1b stood up the workspace, the determinism lints, the layering guards, and the fail-closed **gate registry** (`xtask/src/gates/`). 1.2 now builds the *substance* those gates were waiting for: a hand-written **canonical serialization codec** (`CanonicalBytes`, SHA-256) that is the **one** byte representation every hash is computed over, the **per-aggregate-stream hash-chain** (`prev_hash` preimage), and the **golden vectors** that prove byte-identical reproduction across platforms/toolchains. It **flips the pre-seeded `GoldenReplay` gate** from `Pending` to `Implemented` with a non-vacuous two-pole mutation proof, and **activates** the commented-out `golden-replay` CI job. Everything here is a **pure primitive** — no ledger, no Postgres, no `decide`/`evolve` fold (that is 1.3a). _[Source: epics.md#Story-1.2 lines 368–387; architecture.md#Pattern-1 lines 397–412; #Pattern-2 lines 414–419; AR-3 epics.md line 117.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers are added for task traceability.)_

**AC1 — The Pattern-1 canonical codec (`CanonicalBytes`, SHA-256)**
**Given** the Pattern-1 canonical codec (`kernel/canonical.rs`, SHA-256, a `CanonicalBytes` newtype) — distinct from wire JSON and the Postgres row
**When** a value is hashed
**Then** hashing accepts only `CanonicalBytes` produced by the codec (routing `serde_json` into a hash is structurally impossible)
**And** golden vectors (`domain/tests/golden/`) reproduce byte-identically across a platform × serde-version × Rust-release matrix.

**AC2 — The Pattern-2 per-aggregate-stream hash-chain**
**Given** the Pattern-2 per-aggregate-stream hash-chain (`prev_hash` preimage includes the full event header)
**When** the `actor` field alone is changed on an event
**Then** the computed hash changes (header forgery is detectable), and genesis `prev_hash` is 32 zero bytes.

**AC3 — The anti-vacuous golden gate (flips the registry entry)**
**Given** the anti-vacuous golden gate
**When** a mutant encoder that leaves `HashMap` ordering or `skip_serializing_if` enabled is run
**Then** the golden vectors fail (the gate is proven non-vacuous), and this gate's registry entry flips to implemented.

_[Source for AC1–AC3: epics.md#Story-1.2 lines 376–387.]_

> ⚠️ **Two location reconciliations — read before any task.**
> 1. **Codec + hash-chain live in `kernel`, not `domain` or `wire`.** The epic AC and the architecture *directory structure* (architecture.md line 526–527: `kernel/ … src/{ids, canonical, hashchain, …}`, kernel deps = `rust_decimal, uuid, sha2`) are authoritative. The architecture **Pattern-1 prose** (line 397) and the **clippy.toml reason string** were **stale, pre-kernel-restructure text** — **both are now reconciled in the pre-story Commit A** (prose → `crates/kernel/src/canonical.rs`; clippy → "Use kernel canonical codec"), aligned with the step-6 finding (architecture.md line 490: "a `kernel` primitive crate must sit below `domain` so `wire`/`web`/`daemon` don't drag the interpreter into WASM"). Implement the codec + `CanonicalBytes` + hash-chain in **`kernel`**; put the **golden vectors + golden harness** in **`crates/domain/tests/golden/`** (domain is where the real event/value types that get serialized are defined, and `domain` deps `kernel`). _[Source: epics.md line 371, 376; architecture.md lines 490, 526–527 vs stale 397; deferred-work.md "kernel declares sha2 … re-export when hashing lands in Story 1.2".]_
> 2. **The gate registry is in `xtask/src/gates/`, NOT `crates/app/`.** `GoldenReplay` is **already a pre-seeded `Pending` `Port` row** (`xtask/src/gates/mod.rs` line ~141) — you **flip** it, you do **not** add a `GateId` variant. _[Source: 1-1b story "Location reconciliation"; CONVENTIONS.md#Gate-registry.]_

## Tasks / Subtasks

- [x] **Task 1 — `kernel` canonical codec + `CanonicalBytes` newtype (AC1)**
  - [x] Wire `sha2` into `kernel` and re-export it (the dep is declared in `crates/kernel/Cargo.toml` but currently **unused** — only doc-commented). Add `pub use sha2;` or a thin `hash()` wrapper so the dead-dep flag from `deferred-work.md` is resolved by this story. _[Source: deferred-work.md "kernel declares sha2 but does not re-export it … re-export when hashing lands in Story 1.2"; crates/kernel/src/lib.rs.]_
  - [x] Create `crates/kernel/src/canonical.rs` with the **`CanonicalBytes` newtype** whose **only constructor is the codec** (no `pub` inner field; no `From<Vec<u8>>`; construct exclusively via the encoder's `finish()`). This is the load-bearing half of AC1: if ad-hoc bytes can't become `CanonicalBytes`, and hash fns accept only `CanonicalBytes`, then "routing `serde_json` into a hash" is a **compile error**, not a code-review nag. _[Source: architecture.md#Pattern-0 line 391; #Pattern-1 line 397; epics.md line 378.]_
  - [x] Implement the encoder as a **hand-written builder whose API has NO float method** (`encode_str`, `encode_u64`/`encode_i64` minimal big-endian or minimal-decimal, `encode_decimal`, `encode_bool`, `begin_map`/`field`, `begin_array`, `encode_enum_tag`, `finish() -> CanonicalBytes`). Omitting any `encode_f32/f64` makes "a float in a hashed type" **structurally unrepresentable** (stronger than the clippy float-deny). Define a `trait CanonicalEncode { fn encode(&self, enc: &mut CanonicalEncoder); }` implemented **by hand** for each hashed type — do **NOT** derive from `serde` (domain enums/aggregates carry no `serde`/`sqlx` derives by rule). _[Source: architecture.md#Pattern-1 lines 399–410 (float "not representable … hard error, never silent"); line 392 (no serde/sqlx derives on hashed types).]_
  - [x] Enforce the **frozen byte-level rules** exactly (architecture.md#Pattern-1 table, lines 399–410):
    - **Map key order:** Unicode-scalar (Rust `str` `Ord`) ascending, UTF-8 bytewise — never locale/UTF-16/JCS. Use `BTreeMap`/explicit sort, **never** `HashMap` iteration order.
    - **Whitespace:** none.
    - **`Option::None`:** **omit the key entirely** (never `null`); `skip_serializing_if`/`flatten`/`untagged` are **forbidden** in hashed types.
    - **Decimal:** `rust_decimal` `.normalize()` (strip trailing zeros: `1.50`→`1.5`, `-0`→`0`, no exponent) + a declared **max scale**; reject over-scale at ingestion.
    - **Integers:** minimal big-endian / minimal-decimal, no leading zeros; never route `u64 > 2^53` through `f64`; `serde` `arbitrary_precision` must stay out of the dep graph.
    - **Enum tag:** externally-tagged, hand-written (`"Asserted"` / `{"Variant": …}`); variant names are an append-only wire contract.
    - **Strings:** assume **NFC-normalized at the ingestion boundary** (invariant `NFC(s) == s`); the codec emits bytes verbatim — add a debug-assert/validator helper but do **not** re-normalize in the hot path (macOS NFD hazard). _[Source: architecture.md#Pattern-1 lines 401–409.]_
  - [x] Add a **`canonical_version` byte prefix** to the encoded output (the codec spec is frozen and versioned). _[Source: architecture.md#Pattern-1 line 397.]_
  - [x] Add the single hashing entry point: `fn sha256(bytes: &CanonicalBytes) -> Hash` (SHA-256 → `Hash([u8;32])`, lowercase-hex `Display`). The hash fn **must not** accept `&[u8]` or any serde output — only `&CanonicalBytes`. _[Source: architecture.md#Pattern-1 line 410 ("SHA-256 → lowercase hex"); #Pattern-0 line 391.]_
  - [x] Native `#[cfg(test)] mod tests` in `canonical.rs`: round-trip determinism (same input → same bytes across repeated encodes), map-key-order independence (insertion order must not change bytes), `None`-omission, decimal normalization, and **a compile-fail / structural proof that floats and raw bytes cannot reach a hash** (doc-test or trybuild-style note is acceptable; at minimum assert the encoder exposes no float path).

- [x] **Task 2 — `kernel` per-aggregate-stream hash-chain (AC2)**
  - [x] Create `crates/kernel/src/hashchain.rs`. Define the **event header** value type the chain hashes over (fields: `schema_version`, `event_id`, `actor`, `recorded_at`, `payload` — the header **minus its own hash field**). `Actor { kind: ActorKind, id: ActorId }`, `ActorKind = Agent | Human | System`; `recorded_at: i64` (Unix epoch ms, UTC). If `kernel` does not yet have an `Actor`/`ids` module, add the minimal types here (architecture.md line 526 lists `actor` and `ids` as kernel modules). _[Source: architecture.md#Pattern-2 line 416; #Pattern-6 line 458; #Pattern-3 lines 425–427.]_
  - [x] Implement `fn event_hash(prev_hash: &Hash, header: &EventHeader) -> Hash` whose **preimage is exactly**:
    `canonical_version ‖ domain_separation_tag ‖ prev_hash ‖ canonical(schema_version + event_id + actor + recorded_at + payload)`.
    Payload-only hashing is a **security hole** — the preimage MUST include `prev_hash` and the full header. Use **Design B** (opaque `event_id` assigned independently and *included* in the preimage; the hash depends on the id, never the reverse — no circularity). _[Source: architecture.md#Pattern-2 lines 416–417.]_
  - [x] **Genesis `prev_hash` = 32 zero bytes** (`[0u8; 32]`); chain scope is **per-aggregate-stream**, not global. Expose a `genesis_prev_hash()` constant/fn. _[Source: architecture.md#Pattern-2 line 418; epics.md line 383.]_
  - [x] **Hash-once discipline (the single most expensive omission to avoid — Winston):** document on `event_hash` that the hash is computed **once over the as-written bytes**; verification re-reads stored bytes; upcasters (D13) apply only to the in-memory projection **after** verification — **never re-serialize/re-hash an upcast form**. (No upcaster code lands here; this is a doc-contract + a test that the same header always yields the same hash.) _[Source: architecture.md#Pattern-2 line 419; #D13 line 91.]_
  - [x] Native `#[cfg(test)] mod tests` in `hashchain.rs`: **(a) actor-tamper** — changing `actor` alone changes the hash (AC2 forgery detection); **(b)** changing any other header field alone changes the hash; **(c)** genesis `prev_hash` is 32 zeros; **(d)** a two-event chain links (`event2.prev_hash == hash(event1)`) and a re-chained/tampered link is detectable. _[Source: epics.md lines 381–383; architecture.md line 486 "prev_hash preimage tamper".]_

- [x] **Task 3 — Golden vectors + harness in `domain/tests/golden/` (AC1)**
  - [x] Define **at least one real reference event/value type** in `crates/domain/` (replacing the `Ping` tracer's event vocabulary — `DomainEvent::PingPonged` is marked `// TRACER — replaced … in Story 1.2`) that implements `kernel::CanonicalEncode` and carries the full event header. Keep it minimal and real (e.g. a `CommentAdded`-style event per the naming lexicon) — enough to exercise strings, a decimal/int, an enum, and an `Option`. **Do NOT** build the ledger fold / `decide`/`evolve` / ports here (that is 1.3a) — only the *type* + its canonical encoding. _[Source: deferred-work.md "Ping tracer … replaced by the real reference aggregate in Story 1.2"; CONVENTIONS.md naming lexicon; epics.md#Story-1.3a (ledger fold is 1.3a).]_
  - [x] Create `crates/domain/tests/golden/` holding, per reference event/value, a **triple**: `{ input, expected canonical-bytes (hex), expected SHA-256 (hex) }`. Create `crates/domain/tests/canonical_golden.rs` that loads them via `include_bytes!`/`include_str!` and asserts the live codec reproduces each triple **byte-for-byte**. _[Source: architecture.md#Pattern-1 line 412; #Pattern-7 line 464; epics.md line 379.]_
  - [x] Golden vectors are **regenerated only by an explicit command** — add an `xtask` subcommand (e.g. `cargo xtask regen-golden`) that writes the vectors, so CI never silently regenerates them. _[Source: architecture.md#Pattern-1 line 412 ("regenerated only by an explicit command"); line 524 (xtask owns golden regen).]_
  - [x] Add the macOS-relevant NFC note in the harness: goldens must hold NFC strings so a macOS NFD checkout cannot drift the bytes. _[Source: architecture.md#Pattern-1 line 409.]_

- [x] **Task 4 — Anti-vacuous two-pole mutation proof + flip the `GoldenReplay` gate (AC3)**
  - [x] Write the **two-pole mutation test**: a **mutant encoder** that (a) emits map keys in `HashMap` iteration order and/or (b) re-enables `skip_serializing_if`-style `None`-as-`null`. Assert: **real encoder → goldens PASS (green pole); mutant encoder → goldens FAIL (red pole)** over the *same* golden inputs. This is the AC3 non-vacuity proof. _[Source: architecture.md#Pattern-1 line 412 ("a mutant encoder … must fail the golden — otherwise the golden is vacuous"); epics.md lines 385–387.]_
  - [x] **Flip the registry entry** in `xtask/src/gates/mod.rs`: change the `GateId::GoldenReplay` row from `status: GateStatus::Pending` → `Implemented`, and (because `kind == Port`) change `suite: SuiteRequirement::Suite(None)` → `Suite(Some(MutationEvidence { two_pole_test: "<exact #[test] fn name>" }))`. Do **NOT** add a new `GateId` variant — the variant is pre-seeded. _[Source: CONVENTIONS.md#Gate-registry steps 1–3; 1-1b story Task 4; xtask/src/gates/mod.rs line ~141.]_
  - [x] **Make the named two-pole test discoverable — RATIFIED: thin shell in `xtask/tests/`, engine in `domain` (do NOT widen the search path).** `check_port_mutation_evidence` scans `TWO_POLE_TEST_SEARCH_PATHS = ["xtask/tests", "xtask/src/gates"]` for `#[test] fn <name>`. Put the real-vs-mutant **engine** (parametrized over an encoder strategy) in `crates/domain/tests/`; host the **discoverable `#[test]` shell** — the exact symbol named in `MutationEvidence::two_pole_test` — under **`xtask/tests/`**, where it `use`s the domain codec + mutant harness across the crate boundary. **Do NOT add `"crates/domain/tests"` to `TWO_POLE_TEST_SEARCH_PATHS`**: widening the literal-scan surface lets any future domain `#[test]` name collide with an evidence string (a fail-open vector — Murat). Keep the discovery surface narrow and intentional. A renamed/deleted/undiscoverable test **reds CI** the moment the row is `Implemented`. _[Source: party-mode preflight ratified decision (Murat option b); 1-1b "Location reconciliation"; xtask/src/gates/mod.rs `TWO_POLE_TEST_SEARCH_PATHS`, `load_two_pole_test_names`.]_
  - [x] **Harden the discoverability scanner against the `atdd_red` vacuous-green hazard (RATIFIED).** `scan_test_names` (xtask/src/gates/mod.rs) matches a bare `#[test]` line followed by `fn <name>` and is **blind to `#[cfg(...)]` / `#[ignore]`** — it would "discover" a feature-gated-OFF test that never runs by default → a **vacuous green** (acute because this story is ATDD P0). Add one rule: when the scan matches `#[test] fn <name>`, **reject (do not record) the name if the attribute block contains `#[cfg(` or `#[ignore]`**. Add a `#[cfg(test)]` unit test in `mod.rs` proving a `#[cfg(...)]`-gated `#[test]` is NOT discovered (fail-closed), plus an inverted positive control. This closes the single silent fail-open path without building a Rust parser. The evidence-named shell must therefore be **default-on**, disjoint from the `atdd_red` scaffold population. _[Source: party-mode preflight ratified decision (Murat scanner-harden); xtask/src/gates/mod.rs `scan_test_names`, `load_two_pole_test_names`.]_
  - [x] ✅ **CONVENTIONS.md step 4 already fixed** in the pre-story doc-reconciliation commit (party-mode preflight) — it now describes the source-scan over `TWO_POLE_TEST_SEARCH_PATHS` + the default-on requirement, and the dead `KNOWN_TWO_POLE_TESTS` allowlist is gone. **Do not reintroduce an allowlist.** _[Source: party-mode preflight Commit A; CONVENTIONS.md#Gate-registry step 4.]_
  - [x] Flipping `GoldenReplay` to `Implemented` immediately subjects it to `check_port_mutation_evidence` (a universal quantifier over all `Implemented` `Port` rows — runs regardless of the epic watermark). Do **NOT** bump `COMPLETED_THROUGH_EPIC` (epic 1 is mid-flight). _[Source: 1-1b story Task 2/3; xtask/src/gates/mod.rs `check_port_mutation_evidence`, `COMPLETED_THROUGH_EPIC = 0`.]_

- [x] **Task 5 — Positive control (required, AC3) + meta-guard wiring**
  - [x] Add an **inverted positive control** to `cargo xtask verify` (a `pc_*() -> Result<(), String>` fn following the exact 1.1a pattern: `Ok(()) => Err("mutant encoder was NOT rejected by the goldens")`, `Err(_) => Ok(())`). The control runs the **mutant encoder against the real goldens and passes *because* the goldens red**. Assert the *specific* failure marker (a byte/hash mismatch), not just non-success, so an unrelated failure can't green it. Plant the mutant as an **excluded fixture** under `crates/positive-controls/*` if it needs its own crate, mirroring the existing PCs. _[Source: 1-1a inverted-assertion pattern, xtask/src/main.rs `pc_*`; 1-1a review patch "assert the specific failure marker"; root Cargo.toml `exclude = ["crates/positive-controls/*"]`.]_
  - [x] **Extend `run_meta_guard()`** (xtask/src/main.rs) to string-grep that the new `run("PC: golden …")` wiring line is present, so the control can't be silently deleted. Add the `run(...)` line to `cmd_verify`. _[Source: 1-1b story Task 5; xtask/src/main.rs `run_meta_guard()`.]_
  - [x] Keep all subprocess-cargo discipline from 1.1a: use the `cargo()` helper (forces `CARGO_TERM_COLOR=never`) and `assert_status()` (check child exit status, not just output) for any new guard that shells cargo. _[Source: 1-1a review patches 1–3.]_

- [x] **Task 6 — Activate the `golden-replay` CI job (AC1, AC3)**
  - [x] Uncomment/replace the stubbed `golden-replay` job in `.github/workflows/determinism.yml` (lines ~106–110) with a real job that runs the golden harness: `cargo test -p ideapot-domain --test canonical_golden`. Keep the toolchain pin `1.96.0` and `SQLX_OFFLINE: "true"`. _[Source: determinism.yml lines 105–110; epics.md line 379.]_
  - [x] **Make it a platform matrix** to honor AC1's "platform × serde-version × Rust-release" byte-identity claim. At minimum run `ubuntu-latest` **and** `macos-latest` (the NFC/NFD hazard is real and explicitly called out); add `windows-latest` if cheap. The toolchain is pinned (`1.96.0`) so the "Rust-release" axis is fixed by policy; document that serde-version variance is bounded by `Cargo.lock`. **State plainly in the job comment which axes are actually exercised vs policy-fixed** — do not imply a matrix you didn't run. _[Source: epics.md line 379; architecture.md#Pattern-1 line 412; line 409 (macOS NFD); 1-1a "no silent caps" discipline.]_
  - [x] Make the job a **required** status check (codify with the same branch-protection follow-up noted in 1-1b — a non-required job is another silent gate). _[Source: 1-1b open follow-up; determinism.yml.]_
  - [x] Confirm the `conformance-mutation` job (`cargo test -p xtask`) still passes with the flipped `GoldenReplay` row, and that `positive-controls` (`cargo xtask verify`) exercises the new inverted control. Leave the `drop-rebuild` (1.4) and `panic-adapter` (1.3b) stubs commented. _[Source: determinism.yml; 1-1b Task 5.]_

- [x] **Task 7 — Cleanup & doc reconciliation (AC1)**
  - [x] ✅ **`clippy.toml` reason string + `architecture.md` Pattern-1 prose already fixed** in the pre-story doc-reconciliation commit (party-mode preflight): clippy now reads "Use kernel canonical codec" and the Pattern-1 prose points at `crates/kernel/src/canonical.rs`. The `serde_json::Value` ban itself is unchanged. Nothing to do here beyond confirming your impl matches. _[Source: party-mode preflight Commit A; clippy.toml; architecture.md line 397.]_
  - [x] Replace the remaining `Ping` tracer surfaces that the new reference event obsoletes (domain event vocabulary; and any `application`/`adapters` re-exports the new types need) — **but only the type-level vocabulary**, not the ledger/port behaviour reserved for 1.3a. Re-export any new domain types adapters need **through `application`**, never via a direct `adapters → domain` dep (Guard A). Push anything not needed now to `deferred-work.md` with a cite. _[Source: deferred-work.md "Ping tracer … replaced in Story 1.2", "not all domain types re-exported via application"; CONVENTIONS.md dependency rule; 1-1a Guard A.]_
  - [x] Fix `crates/kernel/src/lib.rs` doc comment (currently claims "hashing via `sha2`" while re-exporting only `Decimal`/`Uuid`) to match the now-real `canonical`/`hashchain` modules. _[Source: crates/kernel/src/lib.rs.]_

## Dev Notes

### ATDD Artifacts (red-phase, generated 2026-06-26)

TDD red-phase acceptance scaffolds were generated *before* implementation (ATDD P0). Activate them RED→GREEN during dev-story.

- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md` — AC→test traceability, testability contract, activation guide, positive-control template, CI wiring.
- **Correctness scaffolds:** `crates/domain/tests/atdd_red_canonical.rs` — 8 `#[test]`s behind the `atdd_red` feature (default-off keeps the green tree; `cargo test -p ideapot-domain --features atdd_red` is RED until `kernel::canonical` and `kernel::hashchain` land).
- **Positive controls (NOT compiled):** paste-ready inverted `pc_*` template in the checklist §5 → goes into `cargo xtask verify`, not `#[cfg(test)]` tests (neuter-resistance).
- Verified 2026-06-26: feature-off compiles clean; feature-on is `E0432` RED (intended red phase).

### ⚠️ Disaster-prevention flags (read before coding)

1. **Codec/hash-chain go in `kernel`, NOT `domain`/`wire`.** Authority = epic AC (`kernel/canonical.rs`) + architecture directory tree (line 526–527). The formerly-stale Pattern-1 prose and clippy reason were **already reconciled in pre-story Commit A** (both now say kernel). The layering is load-bearing: `wire` deps `kernel` ONLY (domain-free) and `web = kernel + wire`, so the codec MUST live in `kernel` for `wire`/`web` to reach canonical types without a `domain` dep. Goldens go in `domain/tests/golden/`. _[reconciliation #1; CONVENTIONS.md dependency rule; architecture.md line 530, 571.]_
2. **`GoldenReplay` is pre-seeded `Pending`/`Port` — flip, don't add.** Adding a `GateId` variant needs an exhaustiveness-witness arm or it's an `E0004` build break; you don't need to: the variant exists. Flipping to `Implemented` **without a discoverable two-pole test reds CI immediately** (`check_port_mutation_evidence` is epic-independent). _[Source: 1-1b; xtask/src/gates/mod.rs.]_
3. **The two-pole test must be discoverable AND default-on.** RATIFIED shape: real-vs-mutant **engine in `crates/domain/tests/`**, thin discoverable **`#[test]` shell in `xtask/tests/`** (the symbol named in evidence). **Do NOT widen `TWO_POLE_TEST_SEARCH_PATHS`** to `crates/domain/tests` — that opens a fail-open name-collision surface (Murat). The named shell must **never** be `#[cfg(feature="atdd_red")]`/`#[ignore]`-gated: a discovered-but-non-executing test is a vacuous green. The scanner is hardened **this story** to red on a gated match. CONVENTIONS.md step 4 + clippy reason + architecture prose were fixed in the pre-story Commit A. _[Source: party-mode preflight ratified decisions; CONVENTIONS.md.]_
4. **Never re-hash an upcast form.** Hash once over as-written bytes; verify on raw bytes; upcasters apply post-verification to the in-memory projection only. Re-serializing an upcast event silently breaks the entire ledger chain. No upcaster code lands here, but bake the contract into `event_hash` docs + tests. _[Source: architecture.md line 419.]_
5. **Floats structurally unrepresentable, not just lint-denied.** The encoder API must expose **no** float method; a float in a hashed type is a hard error, never a silent `f64`. Decimal via `rust_decimal::Decimal` + `.normalize()` + max-scale. _[Source: architecture.md lines 399–407.]_
6. **`CanonicalBytes` constructible only by the codec; hash fns accept only `CanonicalBytes`.** No `pub` inner field, no `From<Vec<u8>>`, no `&[u8]` hash overloads. This is what makes "hash `serde_json`" a compile error. _[Source: architecture.md line 391.]_
7. **No `HashMap` in the encode path.** Map keys are emitted in Unicode-scalar ascending order via `BTreeMap`/explicit sort. The whole point of AC3's mutant test is that a `HashMap`-order encoder *reds the goldens*. _[Source: architecture.md line 401, 412.]_
8. **Don't pull 1.3a/1.4 scope in.** No `decide`/`evolve` ledger fold, no `LedgerPort`, no idempotency, no Postgres hash-chain columns, no drop→rebuild. 1.2 is pure primitives + types + goldens + the codec gate. _[Source: epics.md#Story-1.3a, #Story-1.4.]_

### Codec & hash-chain design (recommended shape)

```
kernel::canonical
  struct CanonicalBytes(Vec<u8>);            // no pub field; only CanonicalEncoder::finish() builds it
  struct CanonicalEncoder { /* writer + version prefix */ }   // NO encode_f32/f64 — floats unrepresentable
      .encode_str / encode_u64 / encode_i64 / encode_decimal / encode_bool
      .begin_map / field(key, &impl CanonicalEncode) / begin_array / encode_enum_tag
      .finish() -> CanonicalBytes
  trait CanonicalEncode { fn encode(&self, enc: &mut CanonicalEncoder); }   // hand-written impls only
  struct Hash([u8;32]);  // lowercase-hex Display
  fn sha256(b: &CanonicalBytes) -> Hash;     // ONLY hashing entry point

kernel::hashchain
  struct EventHeader { schema_version, event_id, actor: Actor, recorded_at: i64, payload }
  fn genesis_prev_hash() -> Hash;            // [0u8;32]
  fn event_hash(prev: &Hash, h: &EventHeader) -> Hash;
      // preimage = canonical_version ‖ dst ‖ prev ‖ canonical(schema_version+event_id+actor+recorded_at+payload)
```

- **SHA-256** via `sha2` (already on the dep budget — choosing it avoids a new `deny.toml`/NOTICE-drift gate; CBOR/postcard/bincode/hex/blake3 are net-new and trigger the license + NOTICE jobs). `domain_separation_tag` is a fixed byte string distinguishing event-hash preimages from any future content-hash use. _[Source: source survey — sha2 0.11 declared; deny.toml/NOTICE gates; architecture.md line 410, 416.]_
- **`Actor`/`ids`:** architecture.md line 526 lists `actor`, `ids` as `kernel` modules. Add minimal `Actor { kind: ActorKind, id: ActorId }` (`ActorKind = Agent|Human|System`) here if absent. _[Source: architecture.md#Pattern-6 line 458.]_

### Previous-story intelligence (1.1a / 1.1b)

- **Gate registry shape (verbatim) you'll edit:** `GateEntry { id, epic: u8, kind: GateKind, status: GateStatus, suite: SuiteRequirement }`; `GateStatus { Pending, Implemented }`; `SuiteRequirement { None, Suite(Option<MutationEvidence>) }`; `MutationEvidence { two_pole_test: &'static str }`. Check fns: `check_membership`, `check_epic_complete`, `check_port_mutation_evidence`, `check_watermark_consistency`. Driven by `run_gate_registry()` in `xtask/src/main.rs` (under `cargo xtask verify`) and `#[cfg(test)]` in `mod.rs` (under `cargo test -p xtask`). _[Source: xtask/src/gates/mod.rs; 1-1b Task 1–3.]_
- **Positive-control hardening rules (1.1a, 14 patches):** check child exit status (`assert_status`), force `CARGO_TERM_COLOR=never` (`cargo()` helper), assert the *specific* failure marker, keep `Cargo.lock` committed. _[Source: 1-1a review patches.]_
- **CI-only ledger discipline:** correctness = native `#[test]` (run by `cargo test --workspace`/`-p xtask`); never wire a gate by shelling `cargo test … <filter>` (a mistyped filter "passes" by running zero tests). Inverted controls live in `cargo xtask verify`. _[Source: 1-1b ratified decision #8; atdd-checklist §4.]_
- **Open 1.1b follow-up you inherit:** make new determinism jobs **required** status checks (branch-protection-as-code). _[Source: 1-1b header note.]_

### Testing requirements

- **Native correctness (`cargo test --workspace`):** codec determinism/order-independence/None-omission/decimal-normalize (Task 1); hash-chain actor-tamper + field-tamper + genesis-zero + chain-link (Task 2); golden round-trip (Task 3).
- **Anti-vacuous gate (`cargo test -p xtask` + golden-replay job):** the two-pole mutant-encoder test (Task 4) — real green / mutant red.
- **Inverted positive control (`cargo xtask verify`):** mutant-encoder-vs-real-goldens reds (Task 5).
- **Determinism matrix (CI):** golden harness on ubuntu + macOS (+ windows if cheap) (Task 6).
- All gate-bearing work needs a *real, non-vacuous* control proving the gate reds; keep the green tree green (default `cargo test --workspace` must stay green — the `atdd_red` scaffolds are off by default).

### Out of scope (do NOT do here — push to the named story)

- `decide`/`evolve`, `LedgerPort`/`LedgerReaderPort`, command idempotency `(stream_id, command_id)`, Postgres `events` hash-chain columns → **1.3a**. _[Source: epics.md#Story-1.3a.]_
- `ClockPort`/`RngPort`/`IdPort`, clock-freeze primitive, replay panic-adapter → **1.3b**.
- Disposable projections, drop→rebuild→byte-identical gate → **1.4**.
- Upcaster machinery (only the `schema_version` *field* is hashed now) → first real migration. _[Source: architecture.md line 440.]_
- Signed checkpoints + Rekor anchoring (NFR-2 layer above the chain) → later epics. _[Source: architecture.md line 651.]_

### Project Structure Notes

- **Pre-story Commit A (ALREADY LANDED via party-mode preflight — no longer in this PR's scope):** `clippy.toml` reason string → "Use kernel canonical codec"; `architecture.md` Pattern-1 prose (line 397) → `crates/kernel/src/canonical.rs`; `CONVENTIONS.md` gate-DoD step 4 → source-scan + default-on contract (dead `KNOWN_TWO_POLE_TESTS` removed). Pure docs, zero behavior — verify they match your impl, don't re-edit.
- **New:** `crates/kernel/src/canonical.rs`, `crates/kernel/src/hashchain.rs` (+ minimal `actor`/`ids` if absent); `crates/domain/tests/golden/*`, `crates/domain/tests/canonical_golden.rs`; the real-vs-mutant **engine** in `crates/domain/tests/` + the discoverable **`#[test]` shell** `xtask/tests/golden_two_pole.rs` (RATIFIED option b); possibly `crates/positive-controls/golden-mutant/` (excluded fixture).
- **Modified:** `crates/kernel/src/lib.rs` (export `canonical`/`hashchain`, wire `sha2`, fix doc); `crates/kernel/Cargo.toml` (use `sha2`); `crates/domain/src/lib.rs` (real reference event replacing Ping vocabulary); `xtask/src/gates/mod.rs` (flip `GoldenReplay`; **harden `scan_test_names` to red on `#[cfg(`/`#[ignore]`** — do **NOT** extend `TWO_POLE_TEST_SEARCH_PATHS`); `xtask/src/main.rs` (new `pc_*` + `run(...)` + `run_meta_guard` grep + `regen-golden` subcommand); `.github/workflows/determinism.yml` (activate `golden-replay` matrix job + mark required); `sprint-status.yaml` (status only — do NOT bump `COMPLETED_THROUGH_EPIC`).
- **Dependency rule:** `kernel` may depend only on `rust_decimal`, `uuid`, `sha2` (zero internal deps). `domain` deps `kernel` only. Goldens in `domain/tests/` are fine (test-only). Guard A/B must stay green. _[Source: architecture.md line 526, 571; CONVENTIONS.md.]_

### Latest tech information

- **`sha2 = "0.11"`** (RustCrypto, `digest 0.11`): `use sha2::{Sha256, Digest}; let h = Sha256::digest(bytes);` → 32-byte output. The 0.11 line's `digest` traits differ slightly from 0.10 (both are in `Cargo.lock` transitively) — pin to the workspace `sha2` to stay on 0.11. _[Source: source survey; architecture.md line 526.]_
- **`rust_decimal` `.normalize()`** strips trailing zeros and normalizes `-0`→`0`; combine with a declared max scale and reject over-scale at ingestion (architecture.md line 404). No float anywhere in the hashed path (D11).
- Toolchain pinned `1.96.0` (`rust-toolchain.toml`); on 1.96 clippy cannot deny the `f64` *primitive*, hence the structural encoder-API approach (no float method) is the real guarantee, with the existing domain `f64` grep as backstop. _[Source: clippy.toml `[VERIFY-1.96]` notes; 1-1a.]_

## References

- _[epics.md#Story-1.2 lines 368–387]_ — AC1–AC3 verbatim; `kernel/canonical.rs`, `domain/tests/golden/`, mutant-encoder non-vacuity, gate flip.
- _[epics.md#AR-3 line 117; #AR-10 line 131]_ — determinism substrate (P0–P4) + CI battery grouping.
- _[architecture.md#Pattern-0 lines 388–393]_ — `CanonicalBytes` gating; `serde_json` ban; no float; no serde/sqlx derives on hashed types.
- _[architecture.md#Pattern-1 lines 397–412]_ — canonical codec rules (map order, whitespace, None-omission, decimal, integers, enum tag, NFC), SHA-256, golden vectors, mutant-encoder non-vacuity, explicit-regen.
- _[architecture.md#Pattern-2 lines 414–419]_ — hash-chain preimage, genesis 32 zeros, per-stream scope, Design B opaque id, hash-once / never-re-hash-upcast.
- _[architecture.md#Pattern-3 lines 425–427; #Pattern-6 line 458]_ — `recorded_at` ms UTC; `Actor{kind,id}`, `ActorKind`.
- _[architecture.md lines 490, 526–527, 571]_ — kernel-below-domain restructure; kernel module list + deps; dependency/layering rule + Guard A/B.
- _[architecture.md line 651; #NFR-2/#NFR-4]_ — chain as tamper-evidence floor; reproducible state transitions.
- _[CONVENTIONS.md#Gate-registry, #Dependency-Rule, #Naming-Lexicon]_ — per-story gate DoD (note stale step 4), layering, event/command naming.
- _[xtask/src/gates/mod.rs; xtask/src/main.rs]_ — registry types, `GoldenReplay` row, `TWO_POLE_TEST_SEARCH_PATHS`, `check_port_mutation_evidence`, `pc_*`/`run_meta_guard`.
- _[1-1b-fail-closed-ci-gate-registry.md]_ — registry mechanics, ATDD red-phase convention, positive-control discipline.
- _[1-1a-workspace-scaffold-determinism-lints-the-layering-tracer.md]_ — guard/positive-control hardening patterns; Ping tracer; `cargo()`/`assert_status` helpers.
- _[deferred-work.md]_ — sha2 re-export, Ping replacement, `application` re-export obligations (all assigned to 1.2).
- _[.github/workflows/determinism.yml lines 105–110]_ — stubbed `golden-replay` job to activate.

## Dev Agent Record

### Agent Model Used

openai-codex/gpt-5.5

### Debug Log References

- `cargo test -p ideapot-domain --features atdd_red` — initial RED (`kernel::canonical` / `kernel::hashchain` missing), final GREEN: 11 passed.
- `cargo test -p ideapot-kernel` — 12 passed.
- `cargo test -p ideapot-domain --test canonical_golden` — 2 passed.
- `cargo test -p ideapot-application --test comment_reference_integration` — 3 passed.
- `cargo test -p xtask` — 14 passed.
- `cargo xtask verify` — ALL GUARDS PASSED.
- `cargo test --workspace` — 31 passed.
- `cargo fmt --check` — clean.
- `cargo clippy --workspace -- -D warnings` — OK.

### Completion Notes List

- Implemented the opaque `CanonicalBytes` codec in `kernel` with version prefix, sorted map fields, None omission, decimal normalization, NFC boundary helper, no float API, and `sha256(&CanonicalBytes) -> Hash`.
- Implemented `kernel::hashchain` with full-header event preimage, genesis zero hash, actor/header tamper tests, chain-link tests, and hash-once doc contract.
- Added `CommentAdded`/`RecordedDomainEvent` as the Story 1.2 reference domain event, generated golden triples via `cargo xtask regen-golden`, and added byte-for-byte golden replay tests.
- Added two-pole mutant proof with default-on `xtask/tests/golden_two_pole.rs`, flipped `GoldenReplay` to `Implemented`, and hardened gate test-name scanning against `#[cfg(...)]`/`#[ignore]` vacuous greens.
- Wired `cargo xtask verify` positive control `PC: golden replay rejects mutant encoder` and meta-guard marker.
- Activated the `golden-replay` determinism workflow as an ubuntu/macOS matrix and added a stable aggregate `Required: golden replay` job for branch-protection targeting.
- Removed Ping tracer surfaces from domain/application/adapters/wire smoke path and replaced them with comment-reference vocabulary through `application` re-exports.

### File List

- `.github/workflows/determinism.yml`
- `_bmad-output/implementation-artifacts/1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `crates/adapters/src/comment_reference_stub.rs`
- `crates/adapters/src/lib.rs`
- `crates/application/src/lib.rs`
- `crates/application/src/ports/mod.rs`
- `crates/application/tests/comment_reference_integration.rs`
- `crates/cli/src/main.rs`
- `crates/domain/src/lib.rs`
- `crates/domain/tests/atdd_red_canonical.rs`
- `crates/domain/tests/canonical_golden.rs`
- `crates/domain/tests/golden/comment_added.canonical.hex`
- `crates/domain/tests/golden/comment_added.event_hash.hex`
- `crates/domain/tests/golden/comment_added.input`
- `crates/domain/tests/golden/comment_added.sha256.hex`
- `crates/domain/tests/golden_support.rs`
- `crates/kernel/src/canonical.rs`
- `crates/kernel/src/hashchain.rs`
- `crates/kernel/src/lib.rs`
- `crates/wire/src/lib.rs`
- `xtask/Cargo.toml`
- `xtask/src/gates/mod.rs`
- `xtask/src/main.rs`
- `xtask/tests/golden_two_pole.rs`

### Change Log

- 2026-06-26 — Implemented canonical codec, hash-chain, golden replay, mutation proof, positive control, CI activation, and Ping tracer cleanup for Story 1.2.

### Review Findings


- [x] [Review][Patch] Add `stream_id: Uuid` to `EventHeader` and include it in the canonical preimage — team consensus (architect + developer + test architect): Option 1 satisfies both the spec intent (per-aggregate-stream hash-chain) and long-term correctness by making stream scope a cryptographic invariant. The literal AC2 field list should be updated to include `stream_id`; `architecture.md` Pattern-2 preimage should list `stream_id` in the header; golden vectors and mutant harness must be regenerated/updated. _Evidence: `crates/kernel/src/hashchain.rs:31-38`, `52-66`; `crates/domain/src/lib.rs:142-161`; `crates/domain/tests/golden_support.rs:103-123`._
- [x] [Review][Patch] Remove ATDD red-phase scaffolding — the ATDD checklist GREEN phase instructs lifting tests into `canonical.rs`/`hashchain.rs` and deleting `crates/domain/tests/atdd_red_canonical.rs` plus the `atdd_red` feature once implementation is integrated. _Evidence: `crates/domain/Cargo.toml:10-11`, `crates/domain/tests/atdd_red_canonical.rs`._
- [x] [Review][Patch] Broaden NFC boundary validator — `is_nfc_boundary_safe` only rejects `U+0300..U+036F`; NFD decomposition can produce combining marks outside that range (`U+1AB0+`, `U+1DC0+`, `U+20D0+`), so macOS NFD checkout drift is not fully caught. _Evidence: `crates/kernel/src/canonical.rs:233-237`._
- [x] [Review][Patch] Make `Hash` inner array private — `pub struct Hash(pub [u8; 32])` allows arbitrary digest forgery. Keep `genesis_prev_hash()` as the only zero-hash source and expose a controlled constructor only where strictly needed. _Evidence: `crates/kernel/src/canonical.rs:31`._
- [x] [Review][Patch] Harden `CanonicalEncoder` against API misuse — `finish_map`/`finish_array` pop the wrong container type silently (e.g., calling `finish_map` when an Array is on top discards the Array). Also unhandled: `field` outside a map, `element` outside an array, multiple root values, `finish` with open containers, `finish` with no value. _Evidence: `crates/kernel/src/canonical.rs:137-149`, `151-165`, `171-176`, `178-190`, `192-199`, `209-215`._
- [x] [Review][Patch] Fix mutation-evidence scanner line-grammar edge cases — `scan_test_names` misses one-line `#[test] fn foo() {}`, clears the attribute block across blank/comment lines between `#[test]` and `fn`, and does not reject `#[cfg_attr(...)]` gating. _Evidence: `xtask/src/gates/mod.rs:319-347`._
- [x] [Review][Patch] Verify golden sha256/canonical consistency — `assert_comment_added_golden_replays` compares bytes and hash independently; it should also assert `sha256(decode_hex(canonical_hex)) == sha256_hex`. _Evidence: `crates/domain/tests/golden_support.rs:25-46`._
- [x] [Review][Patch] Make `regen-golden` CWD-independent and single-source-of-truth — it uses a relative path and a hardcoded input string that duplicates `reference_comment_added()`. Resolve the directory via `CARGO_MANIFEST_DIR`/binary location and generate input from the same domain helper. _Evidence: `xtask/src/main.rs:184-200`._
- [x] [Review][Patch] Assert or drop the generated event-hash golden file — `regen_golden` writes `comment_added.event_hash.hex`, but no test loads or checks it. Either add an assertion in the golden harness or stop generating it. _Evidence: `xtask/src/main.rs:212-216`, `crates/domain/tests/golden_support.rs:17-22`._
- [x] [Review][Patch] Clarify or parse the golden `.input` file — `comment_added.input` lists pseudo-fields, but the harness only checks for the NFC note; the reference record is hardcoded in `domain/src/lib.rs`, so the file can mislead maintainers. _Evidence: `crates/domain/tests/golden/comment_added.input`, `crates/domain/tests/golden_support.rs:26-29`._
- [x] [Review][Patch] Derive mutant encoder from the domain type — `golden_support.rs` hardcodes field names, enum tags, and ordering for the mutant encoder. If `CommentAdded` changes, the mutant may no longer test the intended ordering/null mutations. _Evidence: `crates/domain/tests/golden_support.rs:84-122`._
- [x] [Review][Patch] Expand application integration test coverage — `comment_reference_integration.rs` does not exercise `reputation_score` (decimal), `visibility` (enum), or `Some(parent_id)`. _Evidence: `crates/application/tests/comment_reference_integration.rs:12-63`._
- [x] [Review][Patch] Harden mutation-evidence scanner against name collisions — `scan_test_names` collects names globally from the search paths; a same-name test in `xtask/tests` or `xtask/src/gates` could satisfy evidence with the wrong symbol. Consider matching `(file, name)` pairs against the expected file. _Evidence: `xtask/src/gates/mod.rs:319-347`, `check_port_mutation_evidence_in:266-290`._

#### Dismissed

- `debug_assert` for decimal scale / NFC is stripped in release → matches the spec's stated "debug-assert/validator helper" design; ingestion boundary uses the exported `decimal_within_max_scale` / `is_nfc_boundary_safe` helpers.
- `golden-replay` CI job omits `SQLX_OFFLINE` → the workflow has a global `env: SQLX_OFFLINE: "true"` block at `.github/workflows/determinism.yml:11` that applies to all jobs.
- "No floats" runtime proof is weak → the spec explicitly accepts "at minimum assert the encoder exposes no float path" as sufficient.
- Mutant bytes differ but SHA-256 unchanged → SHA-256 collision is computationally infeasible; the concern is theoretical.
