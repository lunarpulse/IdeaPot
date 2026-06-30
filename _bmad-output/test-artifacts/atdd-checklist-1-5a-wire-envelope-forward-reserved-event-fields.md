---
stepsCompleted:
  - step-01-preflight-and-context
  - step-02-generation-mode
  - step-03-test-strategy
  - step-04-generate-tests
  - step-04c-aggregate
  - step-05-validate-and-complete
lastStep: step-05-validate-and-complete
lastSaved: '2026-06-29'
storyId: '1.5a'
storyKey: '1-5a-wire-envelope-forward-reserved-event-fields'
storyFile: _bmad-output/implementation-artifacts/1-5a-wire-envelope-forward-reserved-event-fields.md
atddChecklistPath: _bmad-output/test-artifacts/atdd-checklist-1-5a-wire-envelope-forward-reserved-event-fields.md
generatedTestFiles:
  - crates/wire/tests/atdd_red_wire_envelope.rs
  - crates/application/tests/atdd_red_identity.rs
goldenVectors:
  - crates/wire/tests/golden/wire_envelope.json
  - crates/wire/tests/golden/durable_frame.json
featureGates:
  - crates/wire/Cargo.toml [features] atdd_red = []
  - crates/application/Cargo.toml [features] atdd_red = [] (pre-existing)
inputDocuments:
  - _bmad-output/implementation-artifacts/1-5a-wire-envelope-forward-reserved-event-fields.md
  - _bmad-output/implementation-artifacts/sprint-status.yaml
  - crates/wire/src/lib.rs
  - crates/wire/Cargo.toml
  - crates/application/src/ports/mod.rs
  - crates/application/src/testkit/mod.rs
  - crates/kernel/src/hashchain.rs
  - crates/application/tests/atdd_red_projections.rs (convention mirror)
detectedStack: backend
generationMode: ai-generation (sequential)
tddPhase: RED
---

# ATDD Checklist: Story 1.5a — Wire envelope & forward-reserved event fields

> **Stack:** backend (Rust). No E2E/UI level (per test-strategy backend rule).
> **TDD phase:** 🔴 RED — scaffolds assert the wire-envelope contract against not-yet-built
> `ideapot_wire` / `ideopot_application` types. Feature-gated so the green tree is untouched.
> **Priority note:** Story 1.5a is **NOT** in `sprint-status.yaml#atdd_required` (the story's
> own Dev Note 12 / line 441 say "no ATDD scaffolds"). These scaffolds were generated on
> **explicit user override** of that default — they complement (do not replace) the story's
> Task-5 standard tests; on implementation the scaffold bodies ARE lifted into the always-on
> suite the story prescribes, and the `atdd_red` feature is dropped.

---

## 1. Red-phase artifacts generated

| Artifact | Path | Role |
|---|---|---|
| Wire correctness scaffolds | `crates/wire/tests/atdd_red_wire_envelope.rs` | 15 `#[test]`s, gated behind `--features atdd_red` |
| Identity correctness scaffolds | `crates/application/tests/atdd_red_identity.rs` | 2 `#[test]`s (IdentityPort dev-stub), gated behind `atdd_red` |
| Wire feature gate | `crates/wire/Cargo.toml` `[features] atdd_red = []` | keeps default `cargo test --workspace` green |
| Wire scaffold deps | `crates/wire/Cargo.toml` `[dev-dependencies]` serde/serde_json/uuid | lets the harness call serde directly (Task 7 promotes to `[dependencies]`) |
| Golden vectors | `crates/wire/tests/golden/{wire_envelope,durable_frame}.json` | byte-exact wire-format stability contract |

> **No positive-control template this story.** 1.5a flips no gate, adds no `pc_*` controls
> (story Dev Note 13). The `atdd_red` feature is the only gate; it is removed on lift. The
> Rust red-phase analog of `test.skip()` is the crate-level `#![cfg(feature = "atdd_red")]`.

### Red-state proof (verified 2026-06-29)

- `cargo test --workspace --no-run` (feature **off**, from a clean build) → **exit 0**, both
  scaffolds compile as empty binaries, golden files present, green tree intact. ✅
- `cargo test --manifest-path crates/wire/Cargo.toml --features atdd_red --no-run` (feature **on**)
  → **`E0432` RED** — `unresolved imports ideopot_wire::{ActorWire, CommandWire,
  CommentAddedWire, …WireEnvelope, WIRE_SCHEMA_VERSION}` — the intended red phase. ✅
- `cargo test --manifest-path crates/application/Cargo.toml --features atdd_red --test atdd_red_identity`
  (feature **on**) → **RED** (compilation fails). The clean "unresolved `ports::identity` /
  `DevStubIdentity`" error is currently **masked by a cargo 1.96 defect** for this crate —
  see §7 (R4) before trusting the message. The test is nonetheless definitively RED.

---

## 2. Acceptance-criteria → scenario → test traceability

| ID | Scenario | AC | Level | Test (scaffold) | Red mechanism |
|---|---|---|---|---|---|
| **W1** | versioned `WireEnvelope{schema_version,command_id,kind,payload,+3 reserved}` round-trips losslessly | AC1/AC2 | Unit | `atdd_envelope_round_trip_with_all_reserved_fields` | E0432 `WireEnvelope`/reserved structs unresolved |
| **W2** | reserved fields `None` ⇒ round-trip equal AND omitted from JSON (`skip_serializing_if`) | AC2 | Unit | `atdd_envelope_round_trip_with_no_reserved_fields` | E0432 + absent `provenance_causation`/`cost`/`source_capability` keys |
| **W3** | `CommentAddedWire`/`ActorWire`/`RecordedEventWire` exist & round-trip | AC1 | Unit | `atdd_recorded_event_wire_round_trip` | E0432 (Value payload ⇒ PartialEq-only, see R1) |
| **W4** | `CommandWire` has NO `command_id` (envelope owns it) | AC1 | Unit | `atdd_command_wire_round_trip` | E0432 + asserts serialized JSON lacks `command_id` |
| **W5** | `SseFrame::Durable` round-trips (internally-tagged union) | AC1 | Unit | `atdd_sse_frame_durable_round_trip` | E0432 `SseFrame`/`DurableFrame` unresolved |
| **W6** | every `EphemeralFrame` variant round-trips | AC1 | Unit | `atdd_sse_frame_ephemeral_all_variants` | E0432 `EphemeralFrame`/`PresenceWire`/… unresolved |
| **W7** | `SseFrame` tag pinned to `"durable"`/`"ephemeral"` (not Rust names) | AC1 | Unit | `atdd_sse_frame_tag_values_pinned` | serialization contains literal tag (serde rename drift ⇒ fail) |
| **W8** | `EphemeralFrame` tags pinned (`presence`/`generation_token`/`conflict_notice`) | AC1 | Unit | `atdd_ephemeral_frame_tag_values_pinned` | literal-tag substring assertions |
| **W9** | unknown data keys silently ignored (additive `#[serde(default)]`, NO `deny_unknown_fields`) | AC2 | Unit | `atdd_unknown_fields_silently_ignored` | deser succeeds; defined fields preserved |
| **N1** | malformed JSON → `Err`, never panic | AC2 | Unit | `atdd_malformed_json_returns_error` | `Result::is_err` |
| **N2** | missing required field (`schema_version`/`kind`) → `Err` | AC2 | Unit | `atdd_missing_required_field_returns_error` | `Result::is_err` |
| **N3** | wrong field type (`event_id` as string) → `Err` | AC2 | Unit | `atdd_wrong_field_type_returns_error` | `Result::is_err` |
| **N4** | unknown SSE discriminant → `Err` (tags rejected, not misread) | AC1 | Unit | `atdd_unknown_sse_discriminant_returns_error` | `Result::is_err` |
| **G1** | fully-populated envelope byte-identical to golden | AC2 | Unit | `atdd_golden_wire_envelope` | `include_str!` exact-match |
| **G2** | durable frame byte-identical to golden | AC1 | Unit | `atdd_golden_durable_frame` | `include_str!` exact-match |
| **I1** | `DevStubIdentity` returns its fixed principal | AC1 (epic rule) | Unit | `atdd_dev_stub_returns_fixed_principal` | E0432/43 `IdentityPort`/`DevStubIdentity` unresolved |
| **I2** | `Principal.actor` IS `kernel::hashchain::Actor` (no parallel type) | AC1 (epic rule) | Unit | `atdd_principal_uses_existing_kernel_actor` | structural `==` vs kernel `Actor` |
| **B1** | `web` built for `wasm32` links `wire` but NOT `adapters`/`application` | AC1 | **Build** | *(no `#[test]` — Guard B)* | story Task 8: `cargo check --target wasm32-unknown-unknown -p ideapot-web` |

**Coverage:** AC1 → W1/W3/W4/W5/W6/W7/W8, G2, I1/I2, B1 · AC2 → W1/W2/W9, W3, N1–N4, G1. Both ACs fully traced.

---

## 3. Testability contract (build the types so the scaffolds compile)

The wire scaffolds assume `crates/wire/src/lib.rs` exposes (Task 1–3 of the story):

```text
pub const WIRE_SCHEMA_VERSION: u32 = 1;
WireEnvelope<T> { schema_version:u32, command_id:Option<Uuid>, kind:String, payload:T,
                  provenance_causation:Option<ProvenanceCausation>,
                  cost:Option<CostAttribution>, source_capability:Option<SourceCapability> }
ProvenanceCausation { cause_event_ids:Vec<u64>, originator:Option<ActorWire> }   // +Default
CostAttribution      { model_id:Option<String>, token_count:Option<u64> }         // +Default
SourceCapability     { source_ref:Option<String> }                                // +Default
CommentAddedWire { comment_id:u64, author_id:String, body:String,
                   reputation_score:String, parent_id:Option<u64>, visibility:String }
ActorWire { kind:String, id:String }
RecordedEventWire { event_id:u64, stream_id:Uuid, schema_version:u32, actor:ActorWire,
                    recorded_at:i64, kind:String, payload:serde_json::Value,
                    provenance_causation:Option<_>, cost:Option<_>, source_capability:Option<_> }
CommandWire { schema_version:u32, kind:String, payload:serde_json::Value }   // NO command_id
SseFrame { #[serde(tag="frame_type")] Durable(DurableFrame)|Ephemeral(EphemeralFrame) }
DurableFrame { event_id:u64, event:RecordedEventWire }
EphemeralFrame { #[serde(tag="ephemeral_kind")] Presence|GenerationToken|ConflictNotice }
PresenceWire / GenerationTokenWire / ConflictNoticeWire   // fields per story Task 3
```

Reserved structs use additive `#[serde(default, skip_serializing_if = …)]` — **NO** `#[serde(flatten)]`,
**NO** `extra: Map`, **NO** `deny_unknown_fields` (preflight consensus). serde attrs that the
scaffolds assert against: `skip_serializing_if = "Option::is_none"` on the three reserved
fields; `#[serde(rename = "durable"|"ephemeral"|"presence"|"generation_token"|"conflict_notice")]`.

The identity scaffolds assume `application` exposes `ports::identity::{IdentityPort, Principal}`
and `testkit::identity_stub::DevStubIdentity` (story Task 4); `Principal.actor` reuses
`ideapot_kernel::hashchain::Actor` (already re-exported by `application`).

---

## 4. Activation guide (RED → GREEN, task-by-task)

This is the Rust analog of removing `test.skip()`. Implement the types per the story, then
flip each scaffold RED→GREEN.

```bash
# watch wire tests go RED then GREEN as the types land
cargo test --manifest-path crates/wire/Cargo.toml --features atdd_red

# identity tests (see §7 R4 first — new-target linkage caveat)
cargo test --manifest-path crates/application/Cargo.toml --features atdd_red --test atdd_red_identity
```

**Preferred permanent home (lift on green):** once the types exist and the scaffolds pass,
**lift the bodies into the always-on suite** the story prescribes —
`crates/wire/tests/{envelope_round_trip,envelope_negative,sse_tags}.rs` + `golden/`, and
`crates/application/tests/identity_port.rs` — then **delete** the `atdd_red_*` scaffold files
and the `atdd_red` feature (mirrors 1-1b/1-2/1-3a/1-4 discipline). The permanent suite runs
under the existing `cargo test --workspace` with no extra wiring.

**Do NOT** make the green phase pass by relaxing assertions (e.g. dropping the
`!json.contains("command_id")` or tag-substring checks) — those pin the contract.

---

## 5. Golden-vector contract (byte-exact)

The golden files pin the **deterministic compact** `serde_json::to_string` output. serde emits
struct fields in declaration order and an internally-tagged enum's tag first; `Option::None`
reserved fields are omitted (`skip_serializing_if`). Both files were authored against the
story's exact field/attr spec:

`golden/wire_envelope.json` — `WireEnvelope<CommentAddedWire>` with `command_id = Uuid::nil()`,
all three reserved structs populated (`cause_event_ids=[1,2]`, `originator={Human,u1}`,
`model_id="gpt-x"`, `token_count=42`, `source_ref="https://example.test"`).

`golden/durable_frame.json` — `SseFrame::Durable{event_id:9, event: RecordedEventWire{…reserved
None…}}` with `payload = {"comment_id":7,"body":"hi"}`.

If the green-phase output differs (field rename, attr drift, reordering), **regenerate** the
`.json` the standard golden way — but only after confirming the new bytes are the *intended*
contract, not an accidental drift.

---

## 6. CI wiring

**None required.** 1.5a flips no gate, adds no `pc_*`, touches no GitHub Actions workflow
(story Dev Note 13). The feature-off `cargo test --workspace` step stays the green gate; the
`atdd_red` feature is a local dev affordance, removed on lift.

---

## 7. Risks & assumptions

- **R1 — `RecordedEventWire` / `CommandWire` carry `serde_json::Value`, which is `!Eq` (f64 NaN).**
  The story shows `#[derive(PartialEq, Eq)]` on both — **that will not compile.** These two
  types MUST derive `PartialEq` only (drop `Eq`). All other wire types (no `Value` field) keep
  `Eq`. The scaffolds compare via `assert_eq!` (needs `Debug + PartialEq`, never `Eq`), so they
  are correct under the PartialEq-only derive. AC2's "round-trip lossless (Eq)" is satisfied by
  `==` for the reserved structs (Eq-holding); the Value-bearing DTOs assert losslessness via
  `==`/PartialEq. _[Preflight finding — flag to implementation.]_
- **R2 — nested internally-tagged enums.** `SseFrame::Ephemeral(EphemeralFrame)` nests an
  internally-tagged enum (`frame_type`) inside another (`ephemeral_kind`). serde 1.x supports
  this via `Content` buffering, but it is the most likely spot for a deserialization surprise.
  `atdd_sse_frame_ephemeral_all_variants` is the guard; if it fails to round-trip, the fix is an
  enum representation change (e.g. adjacently-tagged `EphemeralFrame`), not a test change.
- **R3 — golden byte-stability is green-phase-verified, not red-phase.** The golden bytes are
  authored against the spec; they cannot be exercised until the types exist (the test is RED
  via E0432 until then). Regenerate if green output differs (§5).
- **R4 — cargo 1.96 defect: newly-discovered integration tests for `ideapot-application` do not
  link the crate-under-test.** Reproduced post-`cargo clean`: the *existing* `atdd_red_projections`
  compiles green (3 pass) via `--manifest-path … --features atdd_red --test <name>`, while a
  *new* test (`atdd_red_identity`, or a trivial probe `use ideopot_application::Actor;`) fails
  with `E0432/E0433 unresolved ideapot_application`. `-p ideopot-application`, `cargo clean -p
  ideopot-application`, and `--features ideopot-application/atdd_red` **all** fail with
  "package ID spec did not match any packages" (yet `cargo locate-project -p` resolves it).
  Likely cause: the **application↔adapters dev-dependency cycle** (`application` dev-depends on
  `adapters`, which depends on `application`). The application test IS red; the message is just
  masked. **Workarounds for green-phase:** (a) lift the identity tests into an inline
  `#[cfg(test)] mod tests` inside `src/ports/identity.rs` or `src/testkit/identity_stub.rs` (the
  1-1b "preferred permanent home" — inline modules are part of the lib and sidestep the bug); or
  (b) append the identity tests to an *existing* application test file that already links
  correctly. `cargo test --workspace` (the CI command) is unaffected for the feature-off path.
  _[Environment finding — not a scaffold defect.]_
- **R5 — `WIRE_SCHEMA_VERSION` used in the golden/envelope fixtures = `1`.** The golden file
  hardcodes `1`; if the const is changed, regenerate `golden/wire_envelope.json`.
- **R6 — `command_id` has NO `skip_serializing_if` in the story spec**, so `None` serializes as
  `null` (always present). The "omitted" assertion (W2) targets only the three reserved fields,
  not `command_id`. If implementation adds `skip_serializing_if` to `command_id`, W2 still passes
  (it only checks the reserved keys) but the golden may drift — regenerate.
- **A7 — out of scope (do NOT add to make tests pass):** wire→domain translation, SSE transport,
  real OIDC adapter, populating reserved fields (all later epics). The scaffolds assert the
  envelope *shape* and *serde behavior*, nothing about producers.

---

## 8. Handoff

- **Story:** `_bmad-output/implementation-artifacts/1-5a-wire-envelope-forward-reserved-event-fields.md` (status `ready-for-dev`)
- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-5a-wire-envelope-forward-reserved-event-fields.md`
- **Red scaffolds:** `crates/wire/tests/atdd_red_wire_envelope.rs`, `crates/application/tests/atdd_red_identity.rs` (+ `atdd_red` feature + golden vectors)
- **Next workflow:** `dev-story` (implement `wire/src/lib.rs` + `application/ports/identity.rs` + `testkit/identity_stub.rs`, activate scaffolds RED→GREEN per §4, address R1/R4, lift into always-on suite, drop `atdd_red`). `automate` comes *after* implementation.
