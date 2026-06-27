---
stepsCompleted:
  - step-01-preflight-and-context
  - step-02-generation-mode
  - step-03-test-strategy
  - step-04c-aggregate
  - step-05-validate-and-complete
lastStep: step-05-validate-and-complete
lastSaved: '2026-06-26'
storyId: '1.2'
storyKey: '1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain'
storyFile: _bmad-output/implementation-artifacts/1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md
atddChecklistPath: _bmad-output/test-artifacts/atdd-checklist-1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md
generatedTestFiles:
  - crates/domain/tests/atdd_red_canonical.rs
inputDocuments:
  - _bmad-output/implementation-artifacts/1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md
  - _bmad/tea/config.yaml
  - CONVENTIONS.md
  - architecture.md
detectedStack: backend
generationMode: ai-generation (sequential)
tddPhase: RED
---

# ATDD Checklist - Epic 1, Story 2: Canonical serialization codec, golden vectors & per-stream hash-chain

**Date:** 2026-06-26
**Author:** Lunarpulse
**Primary Test Level:** Unit / Integration (Rust backend)

---

## Story Summary

As a platform engineer,
I want the frozen canonical codec, golden vectors, and per-aggregate-stream hash-chain in `kernel`,
so that every hash in the system is computed over one deterministic byte representation that cannot silently drift.

---

## Acceptance Criteria

1. **AC1 — The Pattern-1 canonical codec (`CanonicalBytes`, SHA-256)**
   - Given the Pattern-1 canonical codec (`kernel/canonical.rs`, SHA-256, a `CanonicalBytes` newtype) — distinct from wire JSON and the Postgres row
   - When a value is hashed
   - Then hashing accepts only `CanonicalBytes` produced by the codec (routing `serde_json` into a hash is structurally impossible)
   - And golden vectors (`domain/tests/golden/`) reproduce byte-identically across a platform × serde-version × Rust-release matrix.

2. **AC2 — The Pattern-2 per-aggregate-stream hash-chain**
   - Given the Pattern-2 per-aggregate-stream hash-chain (`prev_hash` preimage includes the full event header)
   - When the `actor` field alone is changed on an event
   - Then the computed hash changes (header forgery is detectable), and genesis `prev_hash` is 32 zero bytes.

3. **AC3 — The anti-vacuous golden gate (flips the registry entry)**
   - Given the anti-vacuous golden gate
   - When a mutant encoder that leaves `HashMap` ordering or `skip_serializing_if` enabled is run
   - Then the golden vectors fail (the gate is proven non-vacuous), and this gate's registry entry flips to implemented.

---

## Story Integration Metadata

- **Story ID:** `1.2`
- **Story Key:** `1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain`
- **Story File:** `_bmad-output/implementation-artifacts/1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md`
- **Checklist Path:** `_bmad-output/test-artifacts/atdd-checklist-1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md`
- **Generated Test Files:** `crates/domain/tests/atdd_red_canonical.rs`

---

## Red-Phase Test Scaffolds Created

### Unit / Integration Tests (8 tests)

**File:** `crates/domain/tests/atdd_red_canonical.rs` (224 lines)

- 🔴 **Test:** `test_canonical_bytes_opacity`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That `CanonicalBytes` is opaque and can only be instantiated via `CanonicalEncoder::finish()`.
- 🔴 **Test:** `test_encoder_has_no_floats`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That the encoder builder API has no `encode_f32` or `encode_f64` methods, preventing floats from being represented in hashed types.
- 🔴 **Test:** `test_codec_determinism_and_map_ordering`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That map serialization is sorted Unicode-scalar/UTF-8 ascending, meaning insertion order does not change serialized output.
- 🔴 **Test:** `test_none_omission`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That `Option::None` fields are completely omitted from maps (no `null` on wire).
- 🔴 **Test:** `test_decimal_normalization`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That `rust_decimal` inputs normalize trailing zeros (e.g. `1.50` -> `1.5`) before hashing.
- 🔴 **Test:** `test_hashchain_genesis_value`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That `genesis_prev_hash()` returns exactly 32 zero bytes.
- 🔴 **Test:** `test_hashchain_tamper_detection`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That changing the `actor` field in the `EventHeader` changes the computed hash.
- 🔴 **Test:** `test_hashchain_field_tamper_detection`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That changing other header fields (`schema_version`, `event_id`, `recorded_at`) changes the computed hash.
- 🔴 **Test:** `test_two_event_chain_linking`
  - **Status:** RED (Unresolved imports)
  - **Verifies:** That multiple events link correctly (`event2.prev_hash == hash(event1)`) and form a hash chain.

---

## Data Factories Created

*Not Applicable (Backend Rust uses native builders/fixtures).*

---

## Fixtures Created

*Not Applicable (Backend Rust uses Cargo workspace testing).*

---

## Mock Requirements

*Not Applicable (Pure deterministic backend implementation).*

---

## Required data-testid Attributes

*Not Applicable (Backend story, no UI).*

---

## Implementation Checklist

### Test: `test_canonical_bytes_opacity` & `test_encoder_has_no_floats` (Task 1)

**File:** `crates/domain/tests/atdd_red_canonical.rs`

**Tasks to make these tests pass:**
- [ ] Wire `sha2` into `crates/kernel/Cargo.toml` and re-export it in `lib.rs` (Task 1).
- [ ] Create `crates/kernel/src/canonical.rs` and define the opaque `CanonicalBytes` newtype with a builder-style `CanonicalEncoder` (Task 1).
- [ ] Expose `CanonicalEncoder::finish() -> CanonicalBytes` as the only constructor for `CanonicalBytes` (Task 1).
- [ ] Ensure `CanonicalEncoder` does NOT expose any float serialization methods (Task 1).
- [ ] Implement `CanonicalEncode` trait for primitive types (str, u64, i64, bool, Decimal, Option, Uuid) and reference domain types.
- [ ] Define the single entry point `fn sha256(bytes: &CanonicalBytes) -> Hash`.
- [ ] Run test: `cargo test -p ideapot-domain --features atdd_red test_canonical_bytes_opacity`
- [ ] ✅ Test passes (green phase)

**Estimated Effort:** 4 hours

---

### Test: `test_codec_determinism_and_map_ordering` & `test_none_omission` & `test_decimal_normalization` (Task 1)

**File:** `crates/domain/tests/atdd_red_canonical.rs`

**Tasks to make these tests pass:**
- [ ] Implement map key sorting in `CanonicalEncoder` using bytewise ascending ordering (Task 1).
- [ ] Implement `Option::None` omission logic in encoder's `field` method (omitting the key entirely) (Task 1).
- [ ] Implement `rust_decimal` normalization via `.normalize()` during serialization (Task 1).
- [ ] Run test: `cargo test -p ideapot-domain --features atdd_red test_codec_determinism`
- [ ] ✅ Test passes (green phase)

**Estimated Effort:** 3 hours

---

### Test: `test_hashchain_genesis_value` & `test_hashchain_tamper_detection` & `test_two_event_chain_linking` (Task 2)

**File:** `crates/domain/tests/atdd_red_canonical.rs`

**Tasks to make these tests pass:**
- [ ] Create `crates/kernel/src/hashchain.rs` and define `EventHeader` (Task 2).
- [ ] Define `Actor { kind: ActorKind, id: ActorId }` where `ActorKind` is `Agent | Human | System` (Task 2).
- [ ] Implement `genesis_prev_hash()` returning `[0u8; 32]` (Task 2).
- [ ] Implement `event_hash(prev_hash: &Hash, header: &EventHeader) -> Hash` using the preimage: `canonical_version ‖ domain_separation_tag ‖ prev_hash ‖ canonical(schema_version + event_id + actor + recorded_at + payload)` (Task 2).
- [ ] Run test: `cargo test -p ideapot-domain --features atdd_red test_hashchain_genesis_value`
- [ ] ✅ Test passes (green phase)

**Estimated Effort:** 4 hours

---

### Task 4 & 5: Golden Vectors, Mutant Encoder, Gate Registry & PC (Tasks 3, 4, 5)

**Tasks to make these pass:**
- [ ] Create reference event type `CommentAdded` in `crates/domain` implementing `CanonicalEncode` (Task 3).
- [ ] Create `crates/domain/tests/golden/` files for golden vectors (Task 3).
- [ ] Write `crates/domain/tests/canonical_golden.rs` harness (Task 3).
- [ ] Add `cargo xtask regen-golden` subcommand to regenerate golden files (Task 3).
- [ ] Write mutant encoder engine in `crates/domain/tests/` (uses HashMap or skips Option omission) (Task 4).
- [ ] Write discoverable test shell `xtask/tests/golden_two_pole.rs` named in evidence (Task 4).
- [ ] Flip `GoldenReplay` gate status to `Implemented` and fill mutation evidence in `xtask/src/gates/mod.rs` (Task 4).
- [ ] Harden `scan_test_names` in `xtask/src/gates/mod.rs` to reject `#[cfg(` or `#[ignore]` (Task 4).
- [ ] Wire `pc_golden_mutant()` inside `xtask/src/main.rs` (Task 5).
- [ ] Add `run("PC: golden-mutant reds on mutant encoder", pc_golden_mutant())` to `cmd_verify` and assert it in `run_meta_guard()` (Task 5).
- [ ] Run verification: `cargo xtask verify`
- [ ] ✅ Verify passes (green phase)

**Estimated Effort:** 6 hours

---

## Running Tests

```bash
# Run all tests (atdd_red feature off — only existing green tree runs)
cargo test --workspace

# Run all red-phase tests for Story 1.2 (features on — compile errors expected until tasks implemented)
cargo test -p ideapot-domain --features atdd_red

# Run specific red-phase test
cargo test -p ideapot-domain --features atdd_red test_codec_determinism_and_map_ordering

# Run positive controls and verification guards
cargo xtask verify
```

---

## Red-Green-Refactor Workflow

### RED Phase (Complete) ✅

**TEA Agent Responsibilities:**

- ✅ Generated `crates/domain/tests/atdd_red_canonical.rs` behind `atdd_red` feature flag.
- ✅ Verified `cargo test -p ideapot-domain` compiles successfully when `atdd_red` is off.
- ✅ Verified `cargo test -p ideapot-domain --features atdd_red` fails to compile with E0432 (RED phase confirmed).
- ✅ Prepared positive-control template for Task 5.

---

### GREEN Phase (DEV Team - Next Steps)

**DEV Agent Responsibilities:**

1. **Pick one task** (e.g. Task 1 - Primitives and CanonicalEncoder).
2. **Implement the code** in `crates/kernel/src/canonical.rs` until the compiler errors in `atdd_red_canonical.rs` start disappearing.
3. **Verify compile & fail**: compile the specific tests under `atdd_red` and check they fail logically or compile.
4. **Implement logic** to make the tests pass.
5. **Run test**: `cargo test -p ideapot-domain --features atdd_red [test_name]` to verify green.
6. Check off the task in the checklist.
7. **Lift the test bodies** from `crates/domain/tests/atdd_red_canonical.rs` into the actual implementation files under `#[cfg(test)] mod tests` in `canonical.rs` or `hashchain.rs`, and remove them from the scaffold.
8. Delete `crates/domain/tests/atdd_red_canonical.rs` and the `atdd_red` feature once all tasks are implemented and all tests are integrated.

---

### REFACTOR Phase (DEV Team - After All Tests Pass)

**DEV Agent Responsibilities:**

1. Review code against architecture guidelines (Pattern 1 and Pattern 2 in `architecture.md`).
2. Clean up any boilerplate code or unused dependencies.
3. Ensure no floats creep into the hashed structures.
4. Run `cargo test --workspace` and `cargo xtask verify` to ensure the entire tree remains green.

---

## Positive-Control Template

During Task 5, paste the following positive control function into `xtask/src/main.rs` (at the bottom, near the other `pc_*` functions), wire it into `cmd_verify()`, and add it to `run_meta_guard()`.

```rust
// In xtask/src/main.rs

// 1. In cmd_verify(), register the positive control run:
// run("PC: golden-mutant reds on mutant encoder", pc_golden_mutant());

// 2. In run_meta_guard(), add the grep marker check:
// "PC: golden-mutant reds on mutant encoder"

// 3. Positive control implementation:
/// AC3: a mutant encoder that uses HashMap ordering or skip_serializing_if must fail the golden tests.
fn pc_golden_mutant() -> Result<(), String> {
    // Run the mutant test in the positive-controls/golden-mutant workspace member.
    let out = cargo(&[
        "test",
        "-p", "positive-control-golden-mutant",
        "--",
        "test_canonical_golden_with_mutant"
    ])?;
    if out.status.success() {
        return Err("mutant encoder was NOT rejected by the goldens (exit status 0)".into());
    }
    let stderr_or_stdout = String::from_utf8_lossy(&out.stdout) + &String::from_utf8_lossy(&out.stderr);
    // Assert it failed due to mismatched bytes/hash as expected from the golden failure.
    if !stderr_or_stdout.contains("mismatch") && !stderr_or_stdout.contains("assertion failed") {
        return Err(format!(
            "mutant encoder failed but not due to golden mismatch. Output: {stderr_or_stdout}"
        ));
    }
    Ok(())
}
```

---
**Generated by BMad TEA Agent** - 2026-06-26
