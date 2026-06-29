---
baseline_commit: 1f790e7
---

# Story 1.3b: Determinism ports (Clock/Rng/Id + freeze primitive) & the replay panic-adapter
Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want time/randomness/identity injected via ports — including a clock-freeze primitive — and a replay path that cannot touch the network,
so that replay is byte-identical and the clock-freeze semantics every later epic needs exist in exactly one place.

> **Fifth implementation story of Epic 1 — the determinism completion story.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain. Story 1.3a built the pure `decide`/`evolve` Decider, the `LedgerWriterPort`/`LedgerReaderPort`, the application command handler (with SSI retry), and the Postgres adapter. **1.3b now completes the determinism substrate** by injecting time, randomness, and identity at the edge via ports, defining the shared clock-freeze primitive that later epics consume, and building the replay panic-adapter that dynamically enforces (via panic) that no network/I/O call can occur on the replay path. After 1.3b, callers obtain `event_id_start`/`recorded_at` from `ClockPort`/`IdPort` before passing them to the command handler (the handler's interface is unchanged; the change is upstream). _[Source: epics.md#Story-1.3b lines 409–427; architecture.md Pattern-3 lines 421–427; D29 replay panic-adapter.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers added for traceability.)_

**AC1 — ClockPort/RngPort/IdPort injection (Pattern 3)**
**Given** `ClockPort`/`RngPort`/`IdPort` (Pattern 3)
**When** a command needs time/rng/id
**Then** they are injected at the edge and recorded as event attributes **before** the fold; `now()` is never called in `decide`/`evolve`.

**AC2 — Shared clock.freeze() / frozen_window() primitive**
**Given** the shared `clock.freeze()` / `frozen_window()` primitive (`crates/application/src/ports/determinism.rs`)
**When** it is defined here
**Then** it is the **single** source of freeze semantics, consumed by 7.3 (`ClockPort=0`), 8.2 (clock-freeze), and 11.2 (frozen-window) — born early, never re-invented per epic.

**AC3 — Replay panic-adapter (NFR-4)**
**Given** the replay path with a panic-adapter on every port (NFR-4)
**When** a test deliberately touches the network on the replay path
**Then** it **panics** (positive control) — a network call on replay is dynamically enforced via panic (D29) — and a non-toy fixture replays byte-identically.

_[Source for AC1–AC3: epics.md#Story-1.3b lines 415–427.]_

> ⚠️ **Scope reconciliation — read before any task.**
> 1. **The command handler (`handle_command`) is NOT refactored to accept port references in this story.** The handler currently takes `event_id_start: EventId` and `recorded_at: i64` as explicit `CommandInput` fields. This story **defines the port traits and their fakes/panic-adapters** and proves they compose. The handler's signature changes when the composition root (server/daemon) wires ports — that happens **when those crates first need the ports** (likely 1.5a or 1.7a when the server composition root exists). For 1.3b, the ports are proven by: (a) application-level integration tests that call ports then pass results to the handler, and (b) the replay-panic positive control.
> 2. **Disposable projections are Story 1.4.** Not built here.
> 3. **Wire envelope is Story 1.5a.** No `CommandWire` or SSE changes.
> 4. **Process managers are later.** Only the Decider pair exists; no `react()` sagas.
> 5. **The port trait file lives in `crates/application/src/ports/determinism.rs`**, NOT `crates/ports/src/clock.rs` (there is no standalone `ports` crate — the architecture settled on ports as a module inside `application`). The epic text's "crates/ports/src/clock.rs" path is a shorthand; the real location follows the existing `ports/ledger.rs` pattern. The file is named `determinism.rs` (not `clock.rs`) because it contains all three D3 determinism port traits (`ClockPort`, `RngPort`, `IdPort`), matching the gate name `PortClockRngIdDeterminism`.
> 6. **The clock-freeze primitive is a trait method + a testkit helper, not a standalone module.** `ClockPort::freeze()` toggles the clock into frozen mode (a boolean flag — it does NOT override `now_millis()`). While frozen, `has_window_elapsed()` unconditionally returns `false` (D16: silence during freeze is never approval). `now_millis()` continues returning the current time (real or test-controlled) regardless of freeze state — this is critical for Story 8.2's auto-resume detection. Both are defined on the trait and have test-kit impls.

## Tasks / Subtasks

- [x] **Task 1 — Define `ClockPort`, `RngPort`, `IdPort` traits + freeze primitives (AC1, AC2)**
  - [x] Create `crates/application/src/ports/determinism.rs`. Define three port traits following the Port-Signature Discipline and naming conventions (`NounPort` shorthand per CONVENTIONS.md). File is named `determinism.rs` because it groups all three D3 determinism port traits, matching the gate name `PortClockRngIdDeterminism`. _[Source: architecture.md D31 line 218; Pattern-3 lines 421–427; CONVENTIONS.md.]_
  - [x] **`ClockPort`** — trait providing wall-clock time at the edge. Methods take `&self` by design — implementors use interior mutability (`Mutex` or atomics). The trait is `Send + Sync` so it can be shared across the composition root via `Arc<dyn ClockPort>`:
    ```rust
    pub trait ClockPort: Send + Sync {
        /// Returns the current time as Unix epoch milliseconds (UTC).
        /// Called by the composition root BEFORE `decide()`, never inside it.
        /// UNAFFECTED by freeze — always returns the real (or test-controlled) time.
        /// This is critical: the session_director (Story 8.2) needs `now_millis()`
        /// to detect when a freeze period expires for auto-resume. If `freeze()`
        /// overrode `now_millis()`, auto-resume would deadlock.
        fn now_millis(&self) -> i64;

        /// Toggle the clock into frozen mode. While frozen:
        /// - `now_millis()` is UNAFFECTED (continues returning current time).
        /// - `is_frozen()` returns true.
        /// - `has_window_elapsed()` unconditionally returns false (D16).
        /// Freeze is a boolean flag, NOT a timestamp override.
        /// Used by: 7.3 (ClockPort=0), 8.2 (clock-freeze), 11.2 (frozen-window).
        fn freeze(&self);

        /// Resume normal clock operation. `has_window_elapsed()` resumes
        /// evaluating based on `now_millis()`.
        fn unfreeze(&self);

        /// Whether the clock is currently frozen.
        fn is_frozen(&self) -> bool;

        /// Check whether a time window `[start, start+duration_ms)` has elapsed.
        /// While frozen: unconditionally returns `false` regardless of arguments
        /// (silence during freeze is never approval — D16). This prevents
        /// lazy-consensus from auto-approving during a pause (D36).
        /// While unfrozen: returns `now_millis() >= start + duration_ms`.
        ///
        /// This method is for CONSENSUS-WINDOW checks only. For general
        /// time-elapsed checks, use `now_millis()` directly.
        ///
        /// This is the SINGLE source of window-expiry logic for all of:
        /// - Lazy-consensus opportunity exhaustion (D9/E8)
        /// - Clock-freeze suppression (D36/E8)
        /// - Frozen-window control surface (E11)
        fn has_window_elapsed(&self, start_millis: i64, duration_ms: i64) -> bool;
    }
    ```
  - [x] **`RngPort`** — trait for deterministic randomness injection:
    ```rust
    pub trait RngPort: Send + Sync {
        /// Generate a random `u64`. Used for redaction salts and any randomness
        /// the domain needs. The value is recorded as an event attribute.
        fn random_u64(&self) -> u64;

        /// Fill a byte slice with random bytes.
        fn fill_bytes(&self, dest: &mut [u8]);
    }
    ```
  - [x] **`IdPort`** — trait for edge-minted ID generation:
    ```rust
    pub trait IdPort: Send + Sync {
        /// Generate the next event ID (monotonic within a session).
        fn next_event_id(&self) -> EventId;

        /// Generate a new UUID (for command_id, stream_id minting at the edge).
        fn next_uuid(&self) -> Uuid;
    }
    ```
  - [x] All three port traits are `Send + Sync` (no `async` needed — these are synchronous edge-minting operations, not I/O). No `async_trait` required — unlike `LedgerWriterPort`/`LedgerReaderPort`, these ports never cross an async boundary.
  - [x] Update `crates/application/src/ports/mod.rs` to declare `pub mod determinism;` and re-export all three trait types + the `Uuid`/`EventId` types they use.
  - [x] Re-export the new port traits from `crates/application/src/lib.rs`.

- [x] **Task 2 — Test-kit fakes for ClockPort/RngPort/IdPort (AC1, AC2)**
  - [x] Create `crates/application/src/testkit/determinism_fakes.rs` (or add to existing `fakes.rs` — follow whichever pattern keeps the file manageable).
  - [x] **`FakeClock`** — `impl ClockPort`:
    - Internal `parking_lot::Mutex<ClockState>` with struct `ClockState { current_millis: i64, frozen: bool }`. Use a single Mutex, NOT dual atomics — `has_window_elapsed` needs to read `frozen` and `current_millis` atomically; two separate atomics can tear.
    - `new(initial_millis: i64)` constructor.
    - `set_time(millis: i64)` for test control (test-fake-specific method, NOT on the trait).
    - `now_millis()` always returns `current_millis` from state — NEVER reads real system time, and is UNAFFECTED by freeze. The `FakeClock` never calls `SystemTime::now()`. A future `SystemClock` adapter (reads real time) is a composition-root concern, not this story's.
    - `freeze()` sets `frozen = true`. `unfreeze()` sets `frozen = false`. No timestamp parameter.
    - `is_frozen()` returns the `frozen` flag.
    - `has_window_elapsed()`: if `frozen`, unconditionally returns `false` regardless of arguments (D16). If not frozen, returns `current_millis >= start + duration`.
  - [x] **`FakeRng`** — `impl RngPort`:
    - Deterministic: use a simple xorshift64 seeded PRNG (4 lines of code, no external dep). Do NOT use a plain counter — a counter produces degenerate byte patterns for `fill_bytes()` that could mask edge cases. Xorshift gives deterministic, seed-reproducible, non-trivial byte patterns.
    - `new(seed: u64)` constructor. Seed must be non-zero (xorshift64 requirement).
    - `random_u64()` returns the next xorshift64 value.
    - `fill_bytes()` fills from the same deterministic xorshift stream (split u64 into bytes).
  - [x] **`FakeId`** — `impl IdPort`:
    - Monotonic counter for `next_event_id()` starting from a configurable base.
    - `next_uuid()` returns deterministic UUIDs (e.g. `Uuid::from_u64_pair(0, counter)`).
    - `new(event_id_start: EventId, uuid_seed: u64)` constructor.
  - [x] Update `crates/application/src/testkit/mod.rs` to include the new fakes module.

- [x] **Task 3 — Panic-adapters for all ports (AC3)**
  - [x] Create `crates/application/src/testkit/panic_adapters.rs`.
  - [x] **`PanicClock`** — `impl ClockPort`: every method panics with a clear message like `"ClockPort called on the replay path — this is a determinism violation (NFR-4)"`.
  - [x] **`PanicRng`** — `impl RngPort`: every method panics with `"RngPort called on the replay path"`.
  - [x] **`PanicId`** — `impl IdPort`: every method panics with `"IdPort called on the replay path"`.
  - [x] **`PanicLedgerWriter`** — `impl LedgerWriterPort`: every method panics with `"LedgerWriterPort called on the replay path"`. **Important:** `LedgerWriterPort` is an `#[async_trait]` trait, so `PanicLedgerWriter`'s impl block MUST use `#[async_trait]` and `async fn` signatures. The panic fires synchronously inside the async fn body (before any `.await`). This is the ONE panic-adapter that needs `async_trait` — `PanicClock`/`PanicRng`/`PanicId` implement sync traits and do NOT use it. (The replay path reads events from the ledger but never writes — a write on replay is a corruption vector.)
  - [x] **`PanicLedgerReader`** is NOT included — replay legitimately reads from the ledger. The replay byte-identity test (Task 4) implicitly proves the read path is permitted on replay by using `InMemoryLedgerReader` successfully.
  - [x] Document in the module that panic-adapters are the D29 mechanism: "a network/I/O call on the replay path is dynamically enforced via panic, proving the boundary exists." (Note: this is dynamic enforcement, not compile-time structural — `catch_unwind` could theoretically catch it, but no legitimate code path would do so.)
  - [x] Update `crates/application/src/testkit/mod.rs` to include the panic adapters module.

- [x] **Task 4 — Integration tests proving port composition + replay (AC1, AC2, AC3)**
  - [x] Create `crates/application/tests/determinism_ports_integration.rs` (or extend `command_handler_integration.rs` — prefer a new file for clarity).
  - [x] **Test: ports inject time/id into command handler flow.** Create a `FakeClock`, `FakeId`, call their methods to get `recorded_at` and `event_id_start`, pass those to `CommandInput`, run `handle_command` with in-memory ledger fakes, verify the recorded event's `EventHeader` contains the port-injected values (not hardcoded).
  - [x] **Test: deterministic RNG produces reproducible sequence.** Create two `FakeRng` with the same seed, verify `random_u64()` returns the same sequence.
  - [x] **Test: clock.freeze() makes has_window_elapsed return false.** Create a `FakeClock`, set time to T, call `has_window_elapsed(T - 1000, 500)` → true (unfrozen, window elapsed). Freeze. Call `has_window_elapsed(T - 1000, 500)` → false (frozen, D16). Unfreeze, verify it returns true again.
  - [x] **Test: frozen clock's now_millis is UNAFFECTED by freeze.** `FakeClock::new(1000)`, freeze, `now_millis()` still returns 1000. `set_time(5000)`, `now_millis()` returns 5000 even while frozen (freeze does NOT override `now_millis`). This is critical for Story 8.2 auto-resume.
  - [x] **Test: freeze edge cases.** (a) Zero-duration window while frozen: `has_window_elapsed(start, 0)` → `false` (D16: frozen overrides all). (b) Re-freeze cycling: freeze → unfreeze → freeze → verify `has_window_elapsed` returns `false` again. (c) Multiple `set_time` calls while frozen: `now_millis()` tracks each one (freeze only suppresses window expiry, not time queries).
  - [x] **Test: IdPort monotonicity.** Call `FakeId::next_event_id()` 10 times, assert each value is strictly greater than the previous. This is cheap insurance that a future refactor doesn't break the monotonicity guarantee.
  - [x] **Test: panic-adapter panics on replay path (positive control, AC3).** Construct `PanicClock`, assert that calling `now_millis()` panics (use `#[should_panic]` or `std::panic::catch_unwind`). Same for `PanicRng::random_u64()`, `PanicId::next_event_id()`, `PanicLedgerWriter::append()`.
  - [x] **Test: non-toy replay is byte-identical (AC3).** Using `FakeClock`/`FakeId`/`FakeRng` (deterministic fakes), execute a command sequence → collect events. Reset state, replay the same command sequence with the same fake seeds → collect events. Assert the two event sequences are byte-identical (compare `CanonicalBytes` payloads and `EventHeader` fields). Note: the replay path reads via `InMemoryLedgerReader` (not a PanicLedgerReader), implicitly proving the read path is permitted on replay.

- [x] **Task 5 — ATDD red-phase scaffolds (P0 — generate BEFORE implementation)**
  - [x] ATDD red-phase scaffolds MUST be generated before implementation begins. This is ATDD P0 (sprint-status `atdd_required`).
  - [x] **Convention — ONE scaffold file (application crate only):**
    `crates/application/tests/atdd_red_determinism_ports.rs` — port injection into handler, freeze semantics, replay byte-identity. Application crate scope. No domain-crate scaffold needed — the domain is pure and never touches ports; the proof is structural (clippy-determinism gate).
  - [x] Behind `#[cfg(feature = "atdd_red")]` (default-off → tree stays green; feature-on → RED until implemented). _[Source: ATDD P0 convention; memory/ideapot-rust-atdd-redphase-convention.md.]_
  - [x] **Positive controls** (inverted assertions): paste-ready template → goes into `cargo xtask verify` `pc_*` fns, NOT `#[cfg(test)]` tests. Follow 1.1a/1.2/1.3a discipline.
  - [x] **P0 positive controls for 1.3b:**
    1. `pc_panic_adapter_panics_on_clock` — construct `PanicClock`, call `now_millis()`, assert it panics (the positive control proves the panic-adapter actually fires; invert: `Ok(())` → `Err("did NOT panic")`, `panic caught` → `Ok(())`).
    2. `pc_frozen_window_never_elapses` — construct `FakeClock`, freeze (no timestamp arg), call `has_window_elapsed` with an elapsed window, assert it returns `false` (the invariant "silence during freeze is never approval"). Inverted form for xtask: returns `Err(...)` if `has_window_elapsed` returns `true` while frozen. Full coverage of freeze edge cases is in the application integration tests; this PC proves the basic invariant only.
    3. `pc_replay_rejects_network_call` — construct `PanicLedgerWriter`, call `append`, assert it panics.
  - [x] **Wire all three PCs into `run_meta_guard()` marker list** in `xtask/src/main.rs`. Each PC label string must appear in the `run_meta_guard()` check so that a future deletion of PC wiring is detected. Expected markers:
    ```
    "PC: panic adapter panics on clock call"
    "PC: frozen window never elapses"
    "PC: replay rejects network call"
    ```
    Follow the exact pattern from 1.2/1.3a: add these strings to the marker list scanned by `run_meta_guard`.

- [x] **Task 6 — Gate registry flips + two-pole tests (AC1, AC2, AC3)**
  - [x] **Flip `PortClockRngIdDeterminism`** in `xtask/src/gates/mod.rs`:
    - `status: GateStatus::Pending` → `status: GateStatus::Implemented`
    - `suite: SuiteRequirement::Suite(None)` → `suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "clock_rng_id_two_pole_rejects_mutant" }))`
  - [x] **Flip `PanicAdapter`** in `xtask/src/gates/mod.rs`:
    - `status: GateStatus::Pending` → `status: GateStatus::Implemented`
    - `suite: SuiteRequirement::Suite(None)` → `suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "panic_adapter_two_pole_rejects_mutant" }))`
  - [x] **Create two-pole tests** in `xtask/tests/` (or `xtask/src/gates/`) — default-on, not `#[ignore]`, not feature-gated:
    1. `clock_rng_id_two_pole_rejects_mutant` — tests composition-level behavior, not just the fake's return value:
       - **GREEN pole:** `FakeClock::now_millis()` → pass as `recorded_at` in `CommandInput` → run `handle_command` with in-memory ledger fakes → verify the recorded event's `EventHeader.recorded_at` equals the port-injected value. Same for `FakeId::next_event_id()` → `event_id_start`.
       - **RED pole:** `MutantClock` that returns a DIFFERENT value → pass to `CommandInput` → run handler → verify the event header reflects the mutant's value (NOT the value a hardcoded implementation would use). This proves the event timestamp is downstream of the port, not hardcoded.
       - **Note:** This is a *partial* gate — full structural proof that the handler cannot bypass ports is blocked on the composition root (1.7a). File a deferred-work item: "full structural two-pole for clock-port wiring blocked on composition root."
    2. `panic_adapter_two_pole_rejects_mutant` — tests that the gate distinguishes panicking from non-panicking adapters:
       - **GREEN pole:** real `PanicClock` → `catch_unwind(|| panic_clock.now_millis())` returns `Err` (panicked as expected).
       - **RED pole:** `MutantSilentClock` that returns a value instead of panicking → `catch_unwind(|| mutant.now_millis())` returns `Ok` → test asserts this IS the violation (the gate catches a non-panicking replay adapter). Comment: `// GREEN: real PanicClock panics (catch_unwind returns Err). RED: MutantSilentClock does NOT panic (catch_unwind returns Ok) — proves the gate distinguishes panicking from non-panicking adapters.`
  - [x] Both tests must be discoverable under `TWO_POLE_TEST_SEARCH_PATHS` = `["xtask/tests", "xtask/src/gates"]`.

- [x] **Task 7 — Cleanup + doc reconciliation**
  - [x] Update `crates/application/src/ports/mod.rs` with `pub mod determinism;` and re-exports.
  - [x] Update `crates/application/src/lib.rs` with re-exports for `ClockPort`, `RngPort`, `IdPort`.
  - [x] Update `crates/application/src/testkit/mod.rs` with new modules.
  - [x] **Add `ideapot-application` to `xtask/Cargo.toml`:** `ideapot-application = { workspace = true }` in `[dependencies]`. Required for two-pole tests and positive controls to access `FakeClock`, `PanicClock`, etc. from the testkit. The testkit module is unconditionally compiled (not feature-gated), so no feature flag needed on this dep.
  - [x] Ensure `cargo test --workspace` passes (all existing tests + new tests).
  - [x] Ensure `cargo xtask verify` passes with both gates flipped.
  - [x] Update `crates/application/Cargo.toml` if any new dependencies are needed (likely none — `parking_lot`/`Mutex` already available; `uuid` re-exported from kernel).
  - [x] No changes to `crates/kernel/` — kernel primitives are frozen from 1.2.
  - [x] No changes to `crates/domain/` — domain is pure and unaware of ports.
  - [x] Push deferred items to `deferred-work.md` with citations. Include: "full structural two-pole for clock-port wiring blocked on composition root (1.7a)."
  - [x] **Verify green tree:** `cargo test --workspace`, `cargo xtask verify`, Guard A, Guard B, DomainDepPurity, clippy all pass.


### Review Findings

- [x] [Review][Patch] Make PanicLedgerWriter positive controls non-vacuous [crates/application/tests/determinism_ports_integration.rs:270; crates/application/tests/atdd_red_determinism_ports.rs:186]
- [x] [Review][Patch] Guard FakeClock window arithmetic against i64 overflow [crates/application/src/testkit/determinism_fakes.rs:95]
- [x] [Review][Patch] Strengthen replay byte-identity fixture beyond single-command re-execution [crates/application/tests/determinism_ports_integration.rs:301]
- [x] [Review][Patch] Remove misplaced PanicClock comments from clock two-pole assertion [xtask/tests/determinism_two_pole.rs:188]
## Dev Notes

### ATDD Artifacts (red-phase, P0 — generate BEFORE implementation)

This story is **ATDD P0** (sprint-status `atdd_required`). Red-phase acceptance scaffolds MUST be generated before implementation begins.

- **Convention — ONE application-level scaffold file:**
  1. `crates/application/tests/atdd_red_determinism_ports.rs` — port injection, freeze invariants, replay byte-identity.
  Behind `#[cfg(feature = "atdd_red")]` (default-off → tree stays green; feature-on → RED until implemented). _[Source: ATDD P0 convention; memory/ideapot-rust-atdd-redphase-convention.md.]_
- **Positive controls** go into `cargo xtask verify` `pc_*` fns. Follow 1.1a/1.2/1.3a discipline: `Ok(()) => Err("did NOT reject…")`, `Err(_) => Ok(())`, backstopped by `run_meta_guard` string-grep. _[Source: 1-1a/1-2/1-3a review; xtask/src/main.rs.]_

### Disaster-prevention flags (read before coding)

1. **Ports are NOT async.** `ClockPort`/`RngPort`/`IdPort` are synchronous traits (`Send + Sync`, no `async_trait`). They are called once at the edge before `decide()`, not during I/O. The `LedgerWriterPort`/`LedgerReaderPort` are async because they do I/O; the determinism ports do NOT. _[Source: architecture.md Pattern-3 line 421; D30 line 192.]_
2. **The command handler signature does NOT change in 1.3b.** `handle_command` keeps its current `CommandInput { event_id_start, recorded_at }` parameters. The integration test proves port composition by calling ports first, then passing results to the handler. The handler refactor to accept port references happens when the composition root exists (server crate). _[Source: scope reconciliation note above.]_
3. **`has_window_elapsed` must return `false` when frozen — this is the D16 invariant.** "Silence during a freeze is never approval." If `has_window_elapsed` returns `true` while the clock is frozen, lazy-consensus could auto-approve during a pause, violating D16/D36. The positive control `pc_frozen_window_never_elapses` enforces this. _[Source: architecture.md D36 line 305; D16 line 98.]_
4. **Panic-adapters must PANIC, not return errors.** The D29 contract is stronger than "return an error" — a panic is dynamically enforced and pragmatically uncatchable in normal code flow (the test must use `catch_unwind` or `#[should_panic]`). An error could be silently swallowed; a panic cannot. Note: this is dynamic enforcement, not compile-time structural — `catch_unwind` could theoretically catch it, but no legitimate code path would do so. _[Source: architecture.md D29 line 341.]_
5. **No changes to kernel or domain crates.** Both are frozen as of 1.2. The determinism ports live in `application/ports/`, and the fakes/panic-adapters live in `application/testkit/`. The domain doesn't know ports exist — that's the D30 Functional Core / Imperative Shell boundary. _[Source: architecture.md D30, D31.]_
6. **`EventId` is `u64` (from `kernel::hashchain`); `Uuid` is from `uuid` crate (re-exported via `kernel`).** Do not introduce new ID types. `IdPort::next_event_id()` returns the existing `EventId` type; `IdPort::next_uuid()` returns the existing `Uuid` type. _[Source: kernel/src/hashchain.rs line 17.]_
7. **Don't break the golden vectors.** This story adds no new hashing, no changes to `CanonicalEncode` impls, no modifications to the codec. Golden vectors from 1.2 must stay byte-identical. _[Source: 1.2 completion notes.]_
8. **Guard A: adapters depend on application, never domain.** Any new types the testkit needs from domain must be re-exported through `application/lib.rs`. _[Source: CONVENTIONS.md; Guard A.]_
9. **Two-pole tests must be in `xtask/tests/` or `xtask/src/gates/`, default-on, not `#[ignore]`, not feature-gated.** The `TWO_POLE_TEST_SEARCH_PATHS` scanner enforces this. _[Source: xtask/src/gates/mod.rs line 128; 1.1b/1.2 convention.]_
10. **`PanicLedgerWriter` is the ONE panic-adapter that needs `#[async_trait]`.** `LedgerWriterPort` is an async trait; its panic-adapter impl MUST use `#[async_trait]` and `async fn` signatures. The other three panic-adapters (`PanicClock`/`PanicRng`/`PanicId`) implement sync traits — do NOT add `async_trait` to them. _[Source: application/src/ports/ledger.rs.]_
11. **`freeze()` does NOT affect `now_millis()` — these are orthogonal concerns.** `freeze()` is a boolean toggle that only suppresses `has_window_elapsed()` (D16). `now_millis()` always returns the current time (real or test-controlled), regardless of freeze state. This separation is critical: Story 8.2's auto-resume needs `now_millis()` to detect when a freeze period expires. If `freeze()` overrode `now_millis()`, auto-resume would deadlock. _[Source: architecture.md D36; preflight Finding 1 (Dr. Quinn).]_
12. **Freeze state in the port is a derived cache, not a source of truth.** The canonical freeze state lives in the ledger as `ConvergenceAutomationPaused`/`Resumed` events (D36). The `ClockPort`'s internal `frozen` flag is updated by the session_director (sole runtime caller of `freeze()`/`unfreeze()`). On restart, freeze state is re-derived from the event stream. _[Source: architecture.md D36; preflight Finding 2 (Dr. Quinn).]_

### Port design rationale

**Why synchronous, not async?** These ports are called exactly once at the edge before the command enters the system. They don't perform I/O — they stamp a value (current time, next ID, random bytes). Making them async would add complexity for zero benefit and would tempt callers to `.await` inside the pure core. The ledger ports are async because they genuinely talk to Postgres; the determinism ports are a value-injection seam, not an I/O seam.

**Why not change `CommandInput` to accept port references?** Principle of least change + composition-root-driven. The handler is a library function that takes values. The composition root (server binary) is the one that knows which adapter to inject. When the server crate exists and needs to wire real system time / real UUID generation, it will call the ports and pass the values. The handler doesn't care where the values came from — that's the D30 imperative shell pattern working correctly.

**Why is `has_window_elapsed` on `ClockPort` rather than a separate function?** Because freeze semantics are inherently coupled to the clock. A standalone `frozen_window(clock, start, duration)` function would duplicate the freeze-state check and invite callers to forget it. Putting it on the trait ensures every consumer of window-expiry automatically gets freeze-correct behavior. Note: `has_window_elapsed` is for **consensus-window checks only**. Any code needing a general-purpose "has N ms passed?" check (HTTP timeout, health probe interval) should call `now_millis()` directly and do its own arithmetic — `has_window_elapsed` would silently suppress those timers during freeze, which is wrong for non-consensus timers.

**Why does `freeze()` NOT affect `now_millis()`?** These are orthogonal concerns. `freeze()` suppresses consensus-window expiry (D16: silence during freeze is never approval). `now_millis()` reports the current time for event timestamping and auto-resume detection. If `freeze()` overrode `now_millis()`, the session_director in Story 8.2 could never detect when the freeze period expires — `now_millis()` would return the frozen value forever, creating an auto-resume deadlock. The `FakeClock` has `set_time()` for test control (a test-fake-specific method, not a trait method); `freeze()` has no timestamp parameter.

### Previous-story intelligence (1.3a)

- **Port-Signature Discipline:** `LedgerWriterPort` established the pattern — typed outcomes (enums), no opaque errors. For the determinism ports, outcomes are trivial (return values, not Results), but the principle holds: the caller sees the full semantics, nothing is hidden.
- **Test-kit pattern:** `InMemoryLedgerWriter`/`InMemoryLedgerReader` in `testkit/fakes.rs` share state via `Arc<Mutex<LedgerStorage>>`. Same pattern applies to `FakeClock`/`FakeRng`/`FakeId` — internal mutable state behind `parking_lot::Mutex<State>`. Use a single Mutex (not dual atomics) to avoid torn reads in `has_window_elapsed`.
- **Conformance suite pattern:** The D32 conformance suite in `testkit/conformance/ledger.rs` is generic over port traits. For the determinism ports, conformance is simpler: the contract is value-correctness + freeze invariants, not concurrency semantics. A dedicated conformance module is optional — the integration tests + two-pole tests provide adequate coverage.
- **Gate registry discipline:** Pre-seed as `Pending`, flip to `Implemented` with `MutationEvidence` pointing at a discoverable two-pole test name. Don't flip until the test exists and passes.
- **`parking_lot::Mutex`** already in `application/Cargo.toml` dev-deps.
- **`async-trait`** is used for async port traits. NOT needed for `ClockPort`/`RngPort`/`IdPort` (sync ports). However, `PanicLedgerWriter` DOES need `#[async_trait]` because `LedgerWriterPort` is an async trait — this is the one exception among the panic-adapters.
- **Deferred from 1.3a:** `event_id` in the Pg adapter is still derived from `stream_version` on read (sentinel). When 1.3b's `IdPort` lands, this is still acceptable — the Pg adapter's read path is unchanged. The explicit `event_id` column is a later migration concern.
- **Dev agent model used in 1.3a:** anthropic/claude-sonnet-4-6. Review found and fixed: first-outcome contract, idempotency pre-check, `recorded_at` DEFAULT NOW() removal, serde-float→serde-str, single-event invariant, SQLSTATE 23505 mapping.

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. New port traits in `application/ports/`. _[Source: architecture.md D31 line 216.]_
- **Port naming:** `ClockPort`, `RngPort`, `IdPort` — `NounPort` shorthand per CONVENTIONS.md for single-purpose ports. _[Source: CONVENTIONS.md; architecture.md Pattern-6 line 454.]_
- **Determinism ports in architecture port inventory:** `ClockPort / RngPort / IdPort (D3 determinism)` — listed at architecture.md D31 line 218.
- **No `async`:** synchronous traits, no `async_trait` crate dependency for these. _[Source: rationale above.]_
- **Feature-gated adapters:** panic-adapters and fakes live in `testkit` (not feature-gated for the fakes; panic-adapters also unconditionally compiled since they're used by xtask tests).
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_

### Testing requirements

- **ATDD P0:** Red-phase scaffold in `application/tests/atdd_red_determinism_ports.rs` behind `atdd_red` feature (generate before implementation).
- **Integration tests (`cargo test -p ideapot-application`):** port injection → handler flow, deterministic RNG, freeze invariants, replay byte-identity.
- **Panic-adapter tests:** `#[should_panic]` or `catch_unwind` tests proving every panic-adapter method panics.
- **Two-pole tests (`cargo xtask verify` + `xtask/tests/`):** mutation-gated gate evidence for both `PortClockRngIdDeterminism` and `PanicAdapter`.
- **Keep green tree green:** `cargo test --workspace` must pass. `atdd_red` scaffolds off by default. Golden vectors unchanged.

### Out of scope (do NOT do here — push to the named story)

- Disposable projections, `0002_projections.sql`, drop→rebuild gate → **1.4**. _[Source: epics.md#Story-1.4.]_
- Wire envelope (`CommandWire`, `XxxWire` DTOs), SSE tagged union, IdentityPort seam → **1.5a**. _[Source: epics.md#Story-1.5a.]_
- Data-driven notification contract → **1.5b**.
- Composition root wiring (server binary injecting real system-clock / real UUID adapters) → **when server composition root first exists (1.7a or later)**.
- Refactoring `handle_command` to accept port trait references → **deferred to composition root story**.
- `LedgerPortConformance` gate flip (still Pending, awaiting mutation evidence for P1-B02) → **separate concern, not blocked by 1.3b**.
- Process managers (`react(event) -> Vec<Command>` sagas) → later (D34, first saga is the LLM call in Epic 5).

### Project Structure Notes

- **New files:**
  - `crates/application/src/ports/determinism.rs` — `ClockPort`, `RngPort`, `IdPort` trait definitions + freeze primitives
  - `crates/application/src/testkit/determinism_fakes.rs` — `FakeClock`, `FakeRng`, `FakeId`
  - `crates/application/src/testkit/panic_adapters.rs` — `PanicClock`, `PanicRng`, `PanicId`, `PanicLedgerWriter`
  - `crates/application/tests/determinism_ports_integration.rs` — integration tests
  - `crates/application/tests/atdd_red_determinism_ports.rs` — ATDD P0 red-phase scaffolds
  - `xtask/tests/determinism_two_pole.rs` (or `xtask/src/gates/determinism_two_pole.rs`) — two-pole tests for gate evidence

- **Modified files:**
  - `crates/application/src/ports/mod.rs` — add `pub mod determinism;` + re-exports
  - `crates/application/src/lib.rs` — re-export `ClockPort`, `RngPort`, `IdPort`
  - `crates/application/src/testkit/mod.rs` — add `pub mod determinism_fakes;` + `pub mod panic_adapters;`
  - `crates/application/Cargo.toml` — add `atdd_red` feature entry if not already present (it is present from 1.3a)
  - `xtask/src/gates/mod.rs` — flip `PortClockRngIdDeterminism` and `PanicAdapter` to Implemented with mutation evidence
  - `xtask/Cargo.toml` — add `ideapot-application = { workspace = true }` dep (needed for two-pole tests + positive controls to access testkit types)
  - `xtask/src/main.rs` — wire three new PCs + update `run_meta_guard()` marker list
  - `_bmad-output/implementation-artifacts/deferred-work.md` — append deferred items
  - `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update

- **Unchanged:**
  - `crates/kernel/` — all kernel primitives frozen from 1.2
  - `crates/wire/` — no wire changes
  - `crates/domain/` — pure domain unaware of ports
  - `crates/adapters/` — no adapter changes (real system-clock adapter comes with the server composition root)
  - `crates/server/`, `crates/daemon/`, `crates/cli/` — no composition root changes yet

- **Dependency rule:** `application` deps: `domain` + `kernel` + `wire` + `async-trait` (existing). No new external dependencies needed for sync port traits. Guard A/B must stay green.

### Latest tech information

- **Rust 1.96 stable** — `Send + Sync` traits are standard. No special features needed for synchronous port traits.
- **`parking_lot`** (already in dev-deps) provides `Mutex` for test-kit fakes. `std::sync::Mutex` is also fine — choose whichever is already in use in the codebase (1.3a used `parking_lot::Mutex`).
- **`parking_lot::Mutex`** preferred over `std::sync::atomic::AtomicI64` for `FakeClock`. Freeze semantics require reading `frozen` flag and `current_millis` atomically in `has_window_elapsed`; two separate atomics can tear. A single `Mutex<ClockState>` is simpler and correct.
- **`uuid::Uuid::from_u64_pair(high, low)`** — available in uuid 1.x for deterministic UUID generation in `FakeId`. Alternatively, `Uuid::from_u128(counter as u128)`.
- **`std::panic::catch_unwind`** — standard library function for testing panic behavior without `#[should_panic]` (allows asserting the panic message content).

## References

- _[epics.md#Story-1.3b lines 409–427]_ — AC1–AC3 verbatim; ClockPort/RngPort/IdPort, freeze primitive, replay panic-adapter.
- _[epics.md#AR-3 line 117]_ — determinism substrate: `ClockPort`/`RngPort`/`IdPort`, edge-minted IDs/time.
- _[architecture.md Pattern-3 lines 421–427]_ — Identity & Time: edge mints IDs/time via ports; ordering by sequence not timestamp; `recorded_at` stamped by appending authority only.
- _[architecture.md D3 lines 71–72]_ — Reducer purity seam: all I/O injected via ports and recorded as events before entering the log.
- _[architecture.md D29 line 341]_ — Replay panic-adapter gate: network calls dynamically enforced via panic on the replay path.
- _[architecture.md D30 lines 192–199]_ — Functional Core / Imperative Shell: effects at the edge, pure `decide`/`evolve`.
- _[architecture.md D31 line 218]_ — Port inventory including `ClockPort / RngPort / IdPort (D3 determinism)`.
- _[architecture.md D36 line 305]_ — Clock-freeze: while paused, no time-driven events; silence during freeze is never approval (D16).
- _[architecture.md D9 lines 83–84]_ — Lazy-consensus: opportunity exhaustion gated on timer events the driver emits.
- _[architecture.md D16 line 98]_ — Epistemic Conservation: the system may lose certainty but never manufacture it.
- _[1-3a-append-only-event-ledger story]_ — previous story: decide/evolve, ledger ports, command handler, testkit fakes pattern.
- _[xtask/src/gates/mod.rs]_ — gate registry with pre-seeded PortClockRngIdDeterminism and PanicAdapter entries.
- _[CONVENTIONS.md]_ — naming lexicon, port naming (`NounPort`), dependency rule.
- _[memory/ideapot-rust-atdd-redphase-convention.md]_ — ATDD red-phase convention for Rust: `#[cfg(feature = "atdd_red")]` scaffolds.

## Dev Agent Record

### Agent Model Used

anthropic/claude-sonnet-4-6

### Debug Log References

_None — clean implementation._

### Completion Notes List

- ✅ Task 5 (ATDD P0 scaffold): `crates/application/tests/atdd_red_determinism_ports.rs` written BEFORE implementation per P0 convention. 7 ATDD tests pass with `--features atdd_red`.
- ✅ Task 1 (Port traits): `crates/application/src/ports/determinism.rs` defines `ClockPort` (with freeze primitives), `RngPort`, `IdPort` — all `Send + Sync`, sync (no `async_trait`). D16 invariant embedded in trait doc: `has_window_elapsed` returns `false` while frozen.
- ✅ Task 2 (Fakes): `FakeClock` uses single `parking_lot::Mutex<ClockState>` (not dual atomics) for atomic `frozen`+`current_millis` read in `has_window_elapsed`. `FakeRng` uses xorshift64 (non-zero seed required). `FakeId` uses `AtomicU64` for independent event_id/uuid counters.
- ✅ Task 3 (Panic-adapters): `PanicClock`, `PanicRng`, `PanicId` implement sync traits (no `async_trait`). `PanicLedgerWriter` is the ONE adapter that uses `#[async_trait]` — panics synchronously in the async body before any `.await`.
- ✅ Task 4 (Integration tests): 14 integration tests cover port injection into handler flow, RNG determinism, freeze invariants (including edge cases), IdPort monotonicity, all panic-adapter methods, and replay byte-identity. All 27 application tests pass.
- ✅ Task 6 (Gate flips + two-pole tests): `PortClockRngIdDeterminism` and `PanicAdapter` flipped to `Implemented` with mutation evidence. `clock_rng_id_two_pole_rejects_mutant` (partial gate — deferred to 1.7a for full structural proof) and `panic_adapter_two_pole_rejects_mutant` both pass.
- ✅ Task 7 (Cleanup): `ports/mod.rs`, `lib.rs`, `testkit/mod.rs` updated. `xtask/Cargo.toml` deps added (`ideapot-application`, `tokio`). 3 PCs wired in `cmd_verify()` and `run_meta_guard()`. Deferred items pushed to `deferred-work.md`. `cargo test --workspace` (66 passed) and `cargo xtask verify` (ALL 23 GUARDS PASSED) green.
- ✅ Deferred: full structural two-pole for clock-port wiring → Story 1.7a. Real `SystemClock`/`UuidId` adapters → server composition root (1.7a). Explicit `event_id`/`recorded_at` Pg columns → schema migration when composition root lands.

### File List

**New files:**
- `crates/application/src/ports/determinism.rs`
- `crates/application/src/testkit/determinism_fakes.rs`
- `crates/application/src/testkit/panic_adapters.rs`
- `crates/application/tests/determinism_ports_integration.rs`
- `crates/application/tests/atdd_red_determinism_ports.rs`
- `xtask/tests/determinism_two_pole.rs`

**Modified files:**
- `crates/application/src/ports/mod.rs`
- `crates/application/src/lib.rs`
- `crates/application/src/testkit/mod.rs`
- `xtask/src/gates/mod.rs`
- `xtask/Cargo.toml`
- `xtask/src/main.rs`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `_bmad-output/implementation-artifacts/deferred-work.md`
- `_bmad-output/implementation-artifacts/1-3b-determinism-ports-clock-rng-id-freeze-primitive-the-replay-panic-adapter.md` (this file)

**Unchanged (per scope):**
- `crates/kernel/` — frozen from 1.2
- `crates/domain/` — pure domain, unaware of ports
- `crates/adapters/`, `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
- `crates/application/Cargo.toml` — no new deps needed (`parking_lot` already present, `async-trait` already present)

### Change Log

- 2026-06-27: Story 1.3b implemented — determinism ports (ClockPort/RngPort/IdPort + freeze primitive) and replay panic-adapter. 66 workspace tests pass, all 23 `cargo xtask verify` guards pass. PortClockRngIdDeterminism and PanicAdapter gates flipped to Implemented with two-pole mutation evidence. ATDD P0 scaffold (7 tests) written and verified green with `--features atdd_red`.
