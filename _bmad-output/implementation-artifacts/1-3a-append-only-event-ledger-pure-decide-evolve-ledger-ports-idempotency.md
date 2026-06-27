---
baseline_commit: be7ae45f0c9ccefdc84ce7725716ef3f53c2dac1
---

# Story 1.3a: Append-only event ledger — pure decide/evolve, ledger ports & idempotency
Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want the append-only ledger with pure `decide`/`evolve`, the ledger read/write ports, and command idempotency,
so that all convergence state is a deterministic fold over an immutable fact log with exactly-once effect.

> **This is the fourth implementation story of Epic 1 and the first behavioral story — the pure Decider.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain as frozen primitives. 1.3a now builds the **runtime behavior** those primitives were designed to serve: a pure `decide(state, cmd) -> Result<Vec<Event>, DomainError>` / `evolve(&mut state, event)` fold over the append-only ledger, `LedgerWriterPort`/`LedgerReaderPort` with the Port-Signature Discipline (SSI 40001 as a typed outcome), the `(stream_id, command_id)` idempotency mechanism, and the full migration DDL for the events and processed-commands tables. It does **NOT** build `ClockPort`/`RngPort`/`IdPort`, the clock-freeze primitive, or the replay panic-adapter (all 1.3b), nor disposable projections (1.4). _[Source: epics.md#Story-1.3a lines 389–407; architecture.md D1/D30/D31/D34; Pattern-4 lines 429–433.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers added for traceability.)_

**AC1 — Pure `decide`/`evolve` in `domain/substrate` (D30)**
**Given** `domain/substrate` with pure `decide(state, command) -> Result<Vec<Event>, DomainError>` and `evolve(&mut state, event)`
**When** a command is processed
**Then** ordering is by per-stream sequence (never timestamp) and the pure functions perform no I/O.

**AC2 — Ledger ports + idempotency (Pattern 4)**
**Given** `migrations/0001_events.sql` + `0003_processed_commands.sql` and `LedgerWriterPort`/`LedgerReaderPort`
**When** the same `(stream_id, command_id)` is delivered twice
**Then** the first outcome is returned (no second event), enforced by `UNIQUE(stream_id, command_id)` plus an in-transaction dedup (Pattern 4).

**AC3 — SSI 40001 conflict handling (Port-Signature Discipline)**
**Given** a Postgres `SERIALIZABLE` 40001 conflict surfaced as a typed outcome (Port-Signature Discipline)
**When** it occurs
**Then** the application re-runs `decide()` on fresh state (≤3 attempts, then `Conflict`) — never a blind retry.

_[Source for AC1–AC3: epics.md#Story-1.3a lines 396–407.]_

> ⚠️ **Scope reconciliation — read before any task.**
> 1. **`ClockPort`/`RngPort`/`IdPort` are Story 1.3b.** This story defines the port traits for the ledger and the application-level orchestration, but the determinism ports that inject time/rng/id at the edge land **next story**. For 1.3a, IDs and timestamps used in tests are hardcoded fixtures; the `decide`/`evolve` functions must not call `now()` or `Uuid::new_v4()` — they receive these values as command/event fields.
> 2. **Disposable projections (drop → rebuild) are Story 1.4.** The projections migration (`0002_projections.sql`) is NOT built here. Only `0001_events.sql` (full DDL) and `0003_processed_commands.sql` (idempotency) land.
> 3. **The replay panic-adapter is Story 1.3b.** The replay path that panics on network access is NOT built here.
> 4. **The wire envelope is Story 1.5a.** No `CommandWire` envelope DTOs. The domain command types are internal.
> 5. **Process managers (`react(event) -> Vec<Command>`) are later.** D34 sagas are NOT in scope. Only the Decider pair (`decide`/`evolve`) lands here.
> 6. **The existing `0001_events.sql` is skeletal.** It says "Story 1.3a owns the full query bodies" — you are replacing/enhancing it with the complete DDL including hash-chain columns (`event_hash`, `prev_hash`), `command_id`, `schema_version`, and the actor/stream columns.

## Tasks / Subtasks

- [x] **Task 1 — `domain/substrate` module: pure `decide`/`evolve` + aggregate state (AC1)**
  - [x] Create `crates/domain/src/substrate/mod.rs` (or `substrate.rs` — a module, not a flat file; plan for sub-modules as the vocabulary grows). This is the architecture's "most stable, central" domain layer. _[Source: architecture.md line 533.]_
  - [x] Define the **aggregate state** type. Start with a minimal `CommentThreadState` (or equivalent per the reference aggregate from 1.2) that tracks: stream-version counter (`u64`, monotonically incrementing per-stream), a set/vec of comment IDs already added (for business-rule checks). The state is purely in-memory — it is folded from events, never persisted directly.
  - [x] Define **command types** following the naming lexicon (Pattern 6): `AddComment { stream_id: Uuid, command_id: Uuid, comment_id: u64, author_id: String, body: String, reputation_score: Decimal, parent_id: Option<u64>, visibility: CommentVisibility }`. Forbidden verbs: Create/Delete/Update/Change/Post/Fetch/Load/Do. _[Source: CONVENTIONS.md naming lexicon; architecture.md Pattern-6 line 446.]_
  - [x] Implement **`decide(state: &CommentThreadState, cmd: AddComment) -> Result<Vec<DomainEvent>, DomainError>`**: pure validation (e.g. non-empty body, no duplicate comment_id), returns `vec![DomainEvent::CommentAdded(...)]` on success. **Must perform no I/O.** Ordering is by per-stream sequence (the state tracks the version; the caller — the application shell — assigns the sequence). `decide` never calls `now()`, `rand`, or any I/O. _[Source: architecture.md D30 lines 192–199; Pattern-0 line 477.]_
  - [x] Implement **`evolve(state: &mut CommentThreadState, event: &DomainEvent)`**: fold the event into the state (increment version, record comment_id in the set). Contractually pure — same inputs → same state. The `&mut` accumulator is an O(n) performance detail, not a purity violation. _[Source: architecture.md D30 line 198.]_
  - [x] Add an **`initial_state()` → `CommentThreadState`** factory (version 0, empty comment set) for use by the application shell when no events exist for a stream.
  - [x] **Errors as values.** The domain returns `Result<T, DomainError>` only — no panics, no `anyhow`. Extend `DomainError` with `DuplicateCommentId(u64)` or similar validation variants. _[Source: architecture.md D30 line 199; Pattern-0 line 477.]_
  - [x] Re-export `substrate` from `crates/domain/src/lib.rs`. Keep the existing `CommentAdded`, `DomainEvent`, `RecordedDomainEvent` and their `CanonicalEncode` impls in `lib.rs` for now — the golden vectors reference them. Move to `substrate/` only if it cleanly compiles without breaking goldens. **Priority: don't break the green tree.** _[Source: domain/src/lib.rs current structure; CONVENTIONS.md.]_
  - [x] Native `#[cfg(test)] mod tests` in `substrate/mod.rs`: **(a)** happy-path decide → evolve round-trip (add a comment, verify state); **(b)** reject duplicate `comment_id`; **(c)** reject empty body; **(d)** evolve is deterministic (same events → same state); **(e)** decide performs no I/O (structural — no `use std::time`/`fs`/`net` in the module, enforced by clippy; a test that calls `decide` without any port dependency compiles is the proof).

- [x] **Task 2 — `LedgerWriterPort` / `LedgerReaderPort` (AC2, AC3)**
  - [x] Create `crates/application/src/ports/ledger.rs`. Define both port traits. _[Source: architecture.md D31 line 218; Port-Signature Discipline line 336.]_
  - [x] **`LedgerWriterPort`** — async trait (`async-trait` for dyn-compatibility per architecture.md line 205): implemented with `AppendResult`, `LedgerWriteError` typed enum (SsiConflict, DuplicateCommand, VersionConflict, StorageError). _[Source: architecture.md D1 line 67; Pattern-4 lines 431–433.]_
  - [x] **Port-Signature Discipline outcomes.** `LedgerWriteError` typed enum with all required discriminants. _[Source: architecture.md Port-Signature Discipline lines 334–337; Pattern-4 line 433.]_
  - [x] **`LedgerReaderPort`** — `load_events()` + `load_events_from()`, ordering by `stream_version ASC`. _[Source: architecture.md D1 line 67; Pattern-3 line 424.]_
  - [x] Re-export port traits and error types from `application/src/ports/mod.rs` and `application/src/lib.rs`.
  - [x] Re-export domain types adapters need through `application` (canonicalize, AddComment, CommentThreadState, etc.) — Guard A stays green.

- [x] **Task 3 — Application command handler / orchestration (AC3)**
  - [x] Created `crates/application/src/services/command_handler.rs` with `handle_command()`, `CommandInput`, `CommandResult`, `CommandError`.
  - [x] Handler is generic over `&dyn LedgerWriterPort + &dyn LedgerReaderPort` (imperative shell).
  - [x] `event_id_start` and `recorded_at` are explicit parameters — NOT generated inside the handler.
  - [x] `CommandResult { new_version, sequence_numbers }` typed outcome; no adapter internals exposed.
  - [x] Retry loop reloads state on each attempt (fresh state, not blind retry). ≤3 attempts then `CommandError::Conflict`. Uses `tracing::info!/warn!` for structured logging.

- [x] **Task 4 — Migrations: full `0001_events.sql` + new `0003_processed_commands.sql` (AC2)**
  - [x] Replaced skeletal `migrations/0001_events.sql` with full DDL: `payload BYTEA`, `event_hash BYTEA`, `prev_hash BYTEA`, `command_id UUID`, `actor_kind TEXT`, `actor_id TEXT`, `schema_version INTEGER`, `UNIQUE(stream_id, stream_version)`, index.
  - [x] `UNIQUE(stream_id, stream_version)` and `idx_events_stream_id` preserved.
  - [x] Created `migrations/0003_processed_commands.sql` with `PRIMARY KEY (stream_id, command_id)` and FK to events.
  - [x] Did NOT create `0002_projections.sql` — Story 1.4 scope. `.sqlx/` cache not populated (deferred; runtime queries used, see deferred-work.md).

- [x] **Task 5 — Postgres ledger adapter (AC2, AC3)**
  - [x] Created `crates/adapters/src/pg/ledger.rs` (`PgLedgerWriter`, `PgLedgerReader`). Feature-gated under `pg`.
  - [x] `append()`: SERIALIZABLE tx, in-transaction dedup check, version check, hash-chain per event via `kernel::hashchain::event_hash`, batch INSERT into events + processed_commands, commit. 40001 → SsiConflict.
  - [x] `load_events()`: ORDER BY stream_version ASC (never recorded_at). Reconstructs from metadata JSONB for DomainEvent, payload BYTEA for CanonicalBytes.
  - [x] Hash-chain boundary: adapter owns computation; chains events within a batch. Uses `genesis_prev_hash()` / tail fetch.
  - [x] Adapter depends on application + kernel + wire, never directly on domain (Guard A passes).
  - [x] Runtime sqlx queries (not macro form). Deferred: `.sqlx/` offline cache — see deferred-work.md.

- [x] **Task 6 — In-memory test-kit fakes (AC1, AC2, AC3)**
  - [x] Created `crates/application/src/testkit/fakes.rs`: `InMemoryLedgerWriter`, `InMemoryLedgerReader`, `make_in_memory_ledger()`. Uses `parking_lot::Mutex`.
  - [x] Simulates: (stream_id, command_id) dedup, version-conflict detection, injectable SsiConflict/VersionConflict via `InjectSsiConflicts`/`InjectVersionConflicts` traits.
  - [x] In-memory reader returns events ordered by insertion order (= stream_version order).
  - [x] Hash-chain NOT computed in fakes (not observable through port interface).
  - [x] D32 conformance suite: `crates/application/src/testkit/conformance/ledger.rs`. 5 scenarios generic over `<W: LedgerWriterPort, R: LedgerReaderPort>`.

- [x] **Task 7 — Integration tests + ATDD activation (AC1, AC2, AC3)**
  - [x] ATDD red-phase scaffolds written BEFORE implementation: `crates/domain/tests/atdd_red_ledger.rs` + `crates/application/tests/atdd_red_command_handler.rs`. Both behind `atdd_red` feature.
  - [x] Pure domain tests in `substrate/mod.rs` (8 tests covering all required scenarios).
  - [x] Application-level tests in `crates/application/tests/command_handler_integration.rs` (7 tests using in-memory fakes + conformance suite).
  - [x] Postgres integration tests in `crates/adapters/tests/pg_ledger.rs` (4 tests, `#[ignore]` pending Docker). testcontainers 0.23 + testcontainers-modules 0.11 wired.
  - [x] Green tree: `cargo test --workspace` → 48 passed, 4 ignored, 0 failures. ATDD features activate green.

- [x] **Task 8 — Gate registry + CI wiring**
  - [x] Pre-seeded `LedgerPortConformance` in `gate_ids!` macro and REGISTRY with `Pending` status, `Suite(None)` (no mutation evidence yet — deferred per P1-B02).
  - [x] `cargo test --workspace` covers pure domain + in-memory integration tests. Pg tests under `--features pg` with `#[ignore]`.
  - [x] All guards pass: Guard A, Guard B, DomainDepPurity, clippy, `cargo test --workspace`, `cargo xtask verify` → ALL GUARDS PASSED.

- [x] **Task 9 — Cleanup + doc reconciliation**
  - [x] `application/src/lib.rs` re-exports: canonicalize, AddComment, CommentThreadState, all port types, kernel types adapters need.
  - [x] `adapters/src/lib.rs` registers `pg` module (feature-gated).
  - [x] `adapters/Cargo.toml`: sqlx + tokio + tracing under pg feature, async-trait unconditional.
  - [x] `server/Cargo.toml`: `ideapot-adapters` with `pg` feature (composition root).
  - [x] Golden vectors pass — 1.3a changed no hashing primitives; `CanonicalEncode` impls unchanged.
  - [x] Guard A stays green — substrate types in domain, re-exported via application; no direct adapters→domain edge.
  - [x] `CONVENTIONS.md` updated: Port trait pattern updated to `NounVerbPort` (`LedgerWriterPort`, `LedgerReaderPort`).
  - [x] Deferred items pushed to `deferred-work.md` with citations.

## Dev Notes

### ATDD Artifacts (red-phase, P0 — generate BEFORE implementation)

This story is **ATDD P0** (sprint-status `atdd_required`). Red-phase acceptance scaffolds MUST be generated before implementation begins.

- **Convention — TWO scaffold files required (Guard A at test level):**
  1. `crates/domain/tests/atdd_red_ledger.rs` — decide/evolve purity, round-trip determinism. Domain crate CANNOT import application types.
  2. `crates/application/tests/atdd_red_command_handler.rs` — handler retry, idempotency, SSI conflict mapping. Uses test-kit fakes.
  Both behind `#[cfg(feature = "atdd_red")]` (default-off → tree stays green; feature-on → RED until implemented). _[Source: ATDD P0 convention; Guard A layering.]_
- **Positive controls** (inverted assertions): paste-ready template → goes into `cargo xtask verify` `pc_*` fns, NOT `#[cfg(test)]` tests. Follow 1.1a/1.2 discipline: `Ok(()) => Err("did NOT reject…")`, `Err(_) => Ok(())`, backstopped by `run_meta_guard` string-grep. _[Source: 1-1a/1-2 review; xtask/src/main.rs.]_
- **P0 positive controls for 1.3a:**
  1. `pc_decide_purity_rejects_now` — verify existing clippy-determinism PC covers `SystemTime::now()` calls in `decide`-shaped functions. If the existing `crates/positive-controls/clippy-determinism/` fixture already catches this, no new work. If not, extend it with a `decide()` that calls `now()` and assert clippy rejects it. _[Source: P0-006 clock purity; architecture.md Pattern-0.]_
  2. Port-level mutation PCs (LedgerWriter that swallows 40001, idempotency dedup that doesn't dedup) — land with the conformance suite and `LedgerPortConformance` gate flip. These are P1 priority. _[Source: P1-B02 mutation meta-gate.]_

### ⚠️ Disaster-prevention flags (read before coding)

1. **`decide`/`evolve` must be PURE — no I/O, no `now()`, no `Uuid::new_v4()`.** The domain crate is lint-guarded (clippy.toml forbids `std::time`/`fs`/`rand`/net). IDs, timestamps, and randomness are injected as command/event fields — they come from the edge via ports (1.3b builds the ports; 1.3a hardcodes test fixtures). A `decide` that calls `SystemTime::now()` or `Uuid::new_v7()` is a **correctness violation** that breaks replay determinism (NFR-4). _[Source: architecture.md D30, Pattern-0, Pattern-3.]_
2. **Ordering is per-stream sequence, NEVER timestamp.** The `stream_version` column (monotonic per-stream) is the ordering key. `recorded_at` is metadata for humans, not ordering. Any `ORDER BY recorded_at` in the ledger read path is a bug. _[Source: architecture.md Pattern-3 line 424; epics.md AC1.]_
3. **The hash-chain is per-aggregate-stream, not global.** Each stream has its own chain. Genesis `prev_hash` is 32 zero bytes. Cross-stream events do not link. _[Source: architecture.md Pattern-2 line 414; kernel::hashchain.]_
4. **Never re-hash an upcast form.** Hash once over as-written bytes; verification re-reads stored bytes; upcasters apply only post-verification to the in-memory projection. This contract is in `kernel::hashchain` doc comments — respect it. _[Source: architecture.md Pattern-2 line 419.]_
5. **`SERIALIZABLE` 40001 is a typed outcome, NOT an exception to catch-and-ignore.** The adapter maps sqlx error 40001 to `LedgerWriteError::SsiConflict`; the application shell explicitly re-runs `decide()` on fresh state. A blind retry (re-running the same stale-state decision) is a **data-corruption vector**. _[Source: architecture.md Port-Signature Discipline line 336; Pattern-4 line 433.]_
6. **Idempotency dedup is belt-and-suspenders: `UNIQUE` constraint + in-transaction check.** The `UNIQUE(stream_id, command_id)` catches the TOCTOU race of two concurrent redeliveries; the in-transaction dedup check catches the common case without hitting the constraint. Both are required. _[Source: architecture.md Pattern-4 line 431.]_
7. **Adapters depend on `application`(ports) + `kernel` + `wire`, NEVER directly on `domain`.** Re-export any domain types adapters need through `application`. Guard A CI guard reds on a direct `adapters → domain` edge. _[Source: CONVENTIONS.md dependency rule; Guard A.]_
8. **Don't break the golden vectors.** Story 1.3a changes no hashing primitives. The canonical codec, hash-chain, and golden vectors from 1.2 must stay byte-identical. If you restructure `domain/src/lib.rs` (e.g. moving types to `substrate/`), update re-exports but don't change the types themselves. _[Source: 1.2 completion notes; golden harness.]_
9. **No `HashMap` in event ordering or map-key paths.** All map-iteration in the canonical encode path uses `BTreeMap`/sorted order. Event lists are `Vec` ordered by `stream_version`. _[Source: architecture.md Pattern-1; kernel::canonical.]_
10. **`DomainError` only — no panics, no `anyhow` leaking inward.** The domain returns `Result<T, DomainError>`. Adapter errors (`sqlx::Error`) are mapped at the boundary. _[Source: architecture.md D30 line 199.]_

### Decide/evolve design (recommended shape)

```
domain::substrate
  struct CommentThreadState {
      version: u64,              // per-stream monotonic sequence
      comment_ids: BTreeSet<u64>, // for duplicate-comment-id rejection
  }
  fn initial_state() -> CommentThreadState  // version 0, empty set
  
  struct AddComment {
      stream_id: Uuid,
      command_id: Uuid,       // client/edge-minted idempotency key
      comment_id: u64,
      author_id: String,
      body: String,
      reputation_score: Decimal,
      parent_id: Option<u64>,
      visibility: CommentVisibility,
  }

  fn decide(state: &CommentThreadState, cmd: AddComment)
      -> Result<Vec<DomainEvent>, DomainError>
  // Pure validation: non-empty body, no duplicate comment_id.
  // Returns vec![CommentAdded{...}] on success.
  // Performs NO I/O. Receives all data in the command.
  
  fn evolve(state: &mut CommentThreadState, event: &DomainEvent)
  // Fold: increment version, insert comment_id.
  // Contractually pure: same inputs → same state.
```

- The `CommentThreadState` + `AddComment` types extend the existing `CommentAdded` event type from Story 1.2. The `DomainEvent::CommentAdded` variant and its `CanonicalEncode` impl are **unchanged**.
- `decide()` returns `DomainEvent`s (not `RecordedDomainEvent`s) — the `EventHeader` (with hash, `recorded_at`, `event_id`, etc.) is assembled by the **application shell** after `decide()` returns, before calling `LedgerWriterPort::append()`. The hash-chain links are computed at append time.
- The application shell's orchestration loop (handler receives `actor: Actor`, `event_id_start: EventId`, `recorded_at: i64` as parameters — NOT generated internally):
  ```
  fn handle(reader, writer, cmd, actor, event_id_start, recorded_at):
    loop (max 3 attempts):
      events = reader.load_events(stream_id)
      state = events.fold(initial_state(), evolve)
      new_events = decide(&state, cmd)?
      recorded = assemble_headers(new_events, state.version, actor, event_id_start, recorded_at)
      match writer.append(stream_id, command_id, state.version, recorded) {
          Ok(result) => return Ok(result),
          Err(SsiConflict) | Err(VersionConflict{..}) => continue,  // retry with fresh state
          Err(DuplicateCommand{..}) => return Ok(first_outcome),    // idempotent
          Err(e) => return Err(e),
      }
  ```
  For 1.3a tests, callers pass hardcoded fixture values (e.g. `event_id_start: 1001`, `recorded_at: 1_719_400_000_000`). For 1.3b, the composition root injects `IdPort`/`ClockPort` at the edge and passes their values.

### Ledger port design (recommended shape)

```
application::ports::ledger
  // Write port — Port-Signature Discipline: typed outcomes, no opaque errors
  #[async_trait]
  pub trait LedgerWriterPort: Send + Sync {
      async fn append(
          &self,
          stream_id: Uuid,
          command_id: Uuid,
          expected_version: u64,
          events: Vec<RecordedDomainEvent>,
      ) -> Result<AppendResult, LedgerWriteError>;
  }

  pub struct AppendResult {
      pub new_version: u64,
      pub sequence_numbers: Vec<i64>,
  }

  pub enum LedgerWriteError {
      SsiConflict,
      DuplicateCommand { stream_id: Uuid, command_id: Uuid },
      VersionConflict { expected: u64, actual: u64 },
      StorageError(String),
  }

  // Read port
  #[async_trait]
  pub trait LedgerReaderPort: Send + Sync {
      async fn load_events(
          &self, stream_id: Uuid,
      ) -> Result<Vec<RecordedDomainEvent>, LedgerReadError>;
      
      async fn load_events_from(
          &self, stream_id: Uuid, after_version: u64,
      ) -> Result<Vec<RecordedDomainEvent>, LedgerReadError>;
  }

  pub enum LedgerReadError {
      StorageError(String),
  }
```

### Migration DDL design (recommended shape)

```sql
-- 0001_events.sql (full, replaces skeletal version)
CREATE TABLE IF NOT EXISTS events (
    sequence_number BIGSERIAL PRIMARY KEY,
    stream_id       UUID         NOT NULL,
    stream_version  BIGINT       NOT NULL,
    schema_version  INTEGER      NOT NULL DEFAULT 1,
    event_type      TEXT         NOT NULL,
    command_id      UUID         NOT NULL,
    actor_kind      TEXT         NOT NULL,
    actor_id        TEXT         NOT NULL,
    payload         BYTEA        NOT NULL,  -- canonical bytes (hash-once discipline)
    metadata        JSONB        NOT NULL DEFAULT '{}',  -- not hashed, human-readable
    event_hash      BYTEA        NOT NULL,
    prev_hash       BYTEA        NOT NULL,
    recorded_at     TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    UNIQUE (stream_id, stream_version)
);
CREATE INDEX IF NOT EXISTS idx_events_stream_id
    ON events (stream_id, stream_version);

-- 0003_processed_commands.sql (Pattern 4 idempotency)
CREATE TABLE IF NOT EXISTS processed_commands (
    stream_id       UUID    NOT NULL,
    command_id      UUID    NOT NULL,
    sequence_number BIGINT  NOT NULL REFERENCES events(sequence_number),
    processed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (stream_id, command_id)
);
```

### Previous-story intelligence (1.2)

- **Gate registry shape:** `GateEntry { id, epic, kind, status, suite }`. Flip from `Pending` → `Implemented`; add new `GateId` variants when pre-seeding new gates (1.3a pre-seeds `LedgerPortConformance`). `COMPLETED_THROUGH_EPIC = 0`. _[Source: xtask/src/gates/mod.rs.]_
- **Positive-control discipline (1.1a, 14 patches):** check child exit status (`assert_status`), force `CARGO_TERM_COLOR=never` (`cargo()` helper), assert the *specific* failure marker, keep `Cargo.lock` committed. _[Source: 1-1a/1-2 review.]_
- **CI-only ledger discipline:** correctness = native `#[test]` (run by `cargo test --workspace`/`-p xtask`); never wire a gate by shelling `cargo test … <filter>` (a mistyped filter "passes" by running zero tests). _[Source: 1-1b ratified decision #8.]_
- **Two-pole test discoverability:** scanner checks `TWO_POLE_TEST_SEARCH_PATHS = ["xtask/tests", "xtask/src/gates"]`. Rejects `#[cfg(...)]`/`#[ignore]`. Named shells must be default-on.
- **Guard A stays green:** adapters NEVER dep-on domain. Re-export through application.
- **`CommentAdded` event type unchanged.** The `CanonicalEncode` impl and golden vectors are frozen. Don't change field order, types, or naming.
- **`EventHeader` fields:** `schema_version: u32, event_id: EventId (u64), actor: Actor, recorded_at: i64, stream_id: Uuid, payload: CanonicalBytes`. _[Source: kernel::hashchain line 32–40.]_
- **`RecordedDomainEvent` = `{ header: EventHeader, event: DomainEvent }`.** _[Source: domain/src/lib.rs line 61–65.]_
- **`kernel::hashchain::event_hash(prev_hash, header) -> Hash`.** Use this to compute hashes at append time. _[Source: kernel/src/hashchain.rs.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. The `application` crate deps: `domain`, `kernel`, `wire`. Adapters dep: `application`(ports) + `kernel` + `wire`. _[Source: architecture.md line 571.]_
- **Feature-gated adapters:** `pg` feature for Postgres adapter (server links `pg`; daemon does NOT link `pg`). _[Source: architecture.md D27 line 581.]_
- **`async_trait`** for async ports (dyn-compatible for mocks + conformance suites). _[Source: architecture.md line 205.]_
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27 line 581.]_
- **Naming lexicon:** Commands = `AddComment` (imperative verb + noun); Events = `CommentAdded` (noun + past-tense verb). Forbidden: Create/Delete/Update/Change/Post/Fetch/Load/Do. Ports = `LedgerWriterPort`, `LedgerReaderPort`. Adapters drop `Port`, prefix concrete tech: `PgLedgerWriter`. _[Source: CONVENTIONS.md; architecture.md Pattern-6.]_

### Testing requirements

- **ATDD P0:** Red-phase scaffolds in TWO files (`domain/tests/atdd_red_ledger.rs` + `application/tests/atdd_red_command_handler.rs`) behind `atdd_red` feature (generate before implementation).
- **Pure domain tests (`cargo test -p ideapot-domain`):** decide/evolve round-trip, reject duplicate, reject empty body, deterministic fold, no I/O structural proof.
- **Application tests (in-memory fakes, `cargo test -p ideapot-application`):** command handler happy path, idempotency, SSI conflict retry, version conflict retry, exhausted retries.
- **D32 conformance suite (`cargo test -p ideapot-application --features test-kit`):** generic async suite over port traits. Same 5 scenarios run against both in-memory fakes and real Pg adapter. Hash-chain correctness is Pg-only (not in the conformance suite — hash is not observable through the port interface).
- **Adapter tests (real Pg, `cargo test -p ideapot-adapters --features pg`, MANDATORY with testcontainers):** real UNIQUE constraint dedup, real SSI 40001, hash-chain columns populated, conformance suite pass. If CI Docker unavailable, tests are `#[ignore]` (visible, not feature-gated). _[Source: test-design-qa.md P1-A01.]_
- **Keep green tree green:** `cargo test --workspace` must pass. `atdd_red` scaffolds off by default. Pg tests behind `#[ignore]` or `--features pg` don't break default build. Golden vectors unchanged.

### Out of scope (do NOT do here — push to the named story)

- `ClockPort`/`RngPort`/`IdPort`, clock-freeze primitive, replay panic-adapter → **1.3b**. _[Source: epics.md#Story-1.3b.]_
- Disposable projections, `0002_projections.sql`, drop→rebuild→byte-identical gate → **1.4**. _[Source: epics.md#Story-1.4.]_
- Wire envelope (`CommandWire`, `XxxWire` DTOs), SSE tagged union, forward-reserved fields → **1.5a**. _[Source: epics.md#Story-1.5a.]_
- Data-driven notification contract → **1.5b**.
- Process managers (`react(event) -> Vec<Command>` sagas) → later (D34, first saga is the LLM call in Epic 5).
- Upcaster machinery (only the `schema_version` *field* ships now; the machinery on first real migration) → first real migration. _[Source: architecture.md D13 line 91; Pattern-5 line 440.]_
- Signed checkpoints + Rekor anchoring (NFR-2 layer above the chain) → later epics.
- `IdentityPort` seam + dev-stub principal → **1.5a**.
- ContentRenderPort, Shared Renderer → **1.6**.

### Project Structure Notes

- **New:** `crates/domain/src/substrate/mod.rs` (or `substrate.rs`); `crates/application/src/ports/ledger.rs`; `crates/application/src/testkit/` (feature-gated `test-kit`); `crates/application/src/testkit/conformance/ledger.rs` (D32 conformance suite); `crates/adapters/src/pg_ledger.rs` (feature-gated `pg`); `migrations/0003_processed_commands.sql`; `crates/domain/tests/atdd_red_ledger.rs`; `crates/application/tests/atdd_red_command_handler.rs`.
- **Modified:** `migrations/0001_events.sql` (skeletal → full DDL, payload JSONB → BYTEA); `crates/domain/src/lib.rs` (add `substrate` module, keep existing types); `crates/application/src/ports/mod.rs` (add ledger ports); `crates/application/src/lib.rs` (add re-exports, command handler); `crates/application/Cargo.toml` (add `async-trait`, feature `test-kit`); `crates/adapters/src/lib.rs` (register `pg_ledger` module); `crates/adapters/Cargo.toml` (add `sqlx` under `pg` feature, add `async-trait`); `crates/server/Cargo.toml` (add `ideapot-adapters` dep with `pg` feature); `xtask/src/gates/mod.rs` (pre-seed `LedgerPortConformance` as Pending); `sprint-status.yaml` (status only).
- **Unchanged:** `crates/kernel/` (all kernel primitives from 1.2 are frozen); `crates/wire/` (no wire changes).
- **Dependency rule:** `domain` deps `kernel` only; `application` deps `domain` + `kernel` + `wire` + `async-trait`; `adapters` deps `application` + `kernel` + `wire` + `sqlx`(pg feature) + `async-trait`. Guard A/B must stay green.

### Latest tech information

- **`sqlx` 0.8.x** (compile-time-checked queries): `sqlx::query!("SELECT ...")` macro checks against `.sqlx/` offline cache. Use `SQLX_OFFLINE=true` in CI. The `PgPool` async pool is the adapter's injected dependency. For `SERIALIZABLE` isolation: `pool.begin().await?` then `sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE").execute(&mut *tx).await?` or use `pool.begin_with(IsolationLevel::Serializable)`. Map error code `"40001"` to `LedgerWriteError::SsiConflict`.
- **`async-trait` 0.1.x**: required for `async fn` in traits that must be dyn-compatible (`Box<dyn LedgerWriterPort>`). Rust 1.96 has native `async fn in traits` but they are NOT dyn-compatible yet — `async_trait` is still needed for port traits. _[Source: architecture.md line 205.]_
- **`rust_decimal`** for `Decimal` in commands/events. Already in the dep budget. `.normalize()` + max-scale at ingestion boundary. _[Source: architecture.md D11.]_
- **`uuid`** for `Uuid` (stream_id, command_id). The domain/kernel never generate UUIDs (Pattern 3 — generation is at the edge). Only `uuid::Uuid` as a value type. _[Source: architecture.md Pattern-3; kernel Cargo.toml `uuid = { version = "1", features = ["v4"] }`.]_
- **Toolchain pinned `1.96.0`** (`rust-toolchain.toml`). _[Source: architecture.md line 498.]_

## References

- _[epics.md#Story-1.3a lines 389–407]_ — AC1–AC3 verbatim; decide/evolve, ledger ports, idempotency, SSI conflict.
- _[epics.md#AR-3 line 117]_ — determinism substrate: append-only fact ledger + deterministic fold, pure decide/evolve, canonical codec + golden vectors, idempotency.
- _[epics.md#AR-9 line 129]_ — migrations & data boundaries: `0001_events`, `0003_processed_commands`.
- _[architecture.md D1 line 67]_ — append-only fact ledger + deterministic fold (not full CQRS); projections disposable; ledger is sole source of truth.
- _[architecture.md D30 lines 192–199]_ — Functional Core / Imperative Shell: `decide(state, command)` pure, `evolve(state, event)` pure, effects at the edge, errors as values.
- _[architecture.md D31 lines 216–218]_ — Hexagonal ports & adapters; port inventory including `LedgerWriterPort`/`LedgerReaderPort`.
- _[architecture.md D32 lines 238–252]_ — Anti-vacuous conformance: reusable suite per port, same suite against real + mock.
- _[architecture.md D34 lines 207–215]_ — Decider + Process Manager; process managers are sagas (NOT in scope for 1.3a).
- _[architecture.md Port-Signature Discipline lines 334–337]_ — `LedgerWriterPort` surfaces serialization conflict; application re-runs `decide()` on fresh state.
- _[architecture.md Pattern-0 lines 386–393]_ — determinism keystone: domain pure, no I/O.
- _[architecture.md Pattern-3 lines 421–427]_ — Identity & Time: edge mints IDs/time via ports; ordering by sequence not timestamp.
- _[architecture.md Pattern-4 lines 429–433]_ — Command idempotency: `(stream_id, command_id)` UNIQUE + in-transaction dedup; SSI 40001 interlock.
- _[architecture.md Pattern-5 lines 435–441]_ — crate boundaries, wire DTOs, process managers, upcasters; `schema_version` field now, machinery later.
- _[architecture.md Pattern-6 lines 443–458]_ — naming lexicon; forbidden verbs; port/adapter naming.
- _[architecture.md lines 492–567]_ — complete project directory structure and boundaries.
- _[kernel/src/hashchain.rs]_ — EventHeader, Actor, event_hash(), genesis_prev_hash().
- _[kernel/src/canonical.rs]_ — CanonicalBytes, CanonicalEncoder, sha256(), CanonicalEncode trait.
- _[domain/src/lib.rs]_ — CommentAdded, DomainEvent, RecordedDomainEvent, CanonicalEncode impls.
- _[CONVENTIONS.md]_ — naming lexicon, dependency rule, gate-registry conventions.
- _[1-2-canonical-serialization-codec-golden-vectors-per-stream-hash-chain.md]_ — previous story: codec/hash-chain implementation, gate-flip pattern, two-pole test pattern, positive-control discipline.
- _[test-design-qa.md P1-A01]_ — SSI 40001 → re-decide on fresh state; idempotency integration test (testcontainers, real PG).
- _[sprint-status.yaml]_ — ATDD P0 mark for 1.3a.

## Dev Agent Record

### Agent Model Used

anthropic/claude-sonnet-4-6

### Debug Log References

- Borrow conflict in `InMemoryLedgerWriter::append`: moved sequence-number assignment before mutable borrow of events Vec. Fixed.
- `CanonicalBytes::from_raw` did not exist — added `from_storage(Vec<u8>)` constructor to kernel for adapter use only.
- `#![deny(clippy::unwrap_used)]` at crate level in domain propagated to `#[cfg(test)] mod tests` — moved allows inside the module as inner `#![allow(...)]` attrs.
- testcontainers version conflict (0.23 vs 0.24 in two dep sections) — aligned both to 0.23. Moved testcontainers to `[dev-dependencies]` only.
- Guard A failure: `ideapot-domain` was in adapters dev-deps — removed it; re-exported `canonicalize` from `application` so pg tests use `ideapot_application::canonicalize`.
- ATDD scaffold used `ideapot_domain::substrate::AddComment` path — corrected to `ideapot_application::AddComment` (re-exported at root).

### Completion Notes List

- **AC1 satisfied:** `domain::substrate` module with pure `decide(state, cmd) -> Result<Vec<DomainEvent>, DomainError>` and `evolve(&mut state, event)`. No I/O — clippy-determinism gate enforces this. `AddComment` command type per Pattern-6. `DomainError::DuplicateCommentId` variant added. 8 native tests cover all required scenarios.
- **AC2 satisfied:** `migrations/0001_events.sql` replaced with full DDL (payload BYTEA, event_hash, prev_hash, command_id, actor_kind, actor_id, schema_version). `migrations/0003_processed_commands.sql` created with PRIMARY KEY (stream_id, command_id). `PgLedgerWriter::append()` implements SERIALIZABLE tx + in-transaction dedup (belt-and-suspenders) + hash-chain per event.
- **AC3 satisfied:** `LedgerWriteError::SsiConflict` surfaced as typed outcome. `handle_command()` retries ≤3 times on SsiConflict or VersionConflict with fresh state reload. After 3 exhausted attempts returns `CommandError::Conflict`. Proven by in-memory fake injection tests.
- **D32 conformance suite:** 5 scenarios in `testkit::conformance::ledger`, generic over port traits. Runs against in-memory fakes (default CI) and real Pg (testcontainers, `#[ignore]` pending Docker).
- **Guard A:** Clean — adapters never depend on domain. `canonicalize`, `AddComment`, `CommentThreadState` re-exported via application.
- **`cargo test --workspace`:** 48 passed, 4 ignored (Pg tests). `cargo xtask verify`: ALL GUARDS PASSED.
- **ATDD P0:** Red-phase scaffolds written before implementation (`atdd_red` feature). Both pass green after implementation.
- **Key design note:** Event deserialization on read uses `metadata JSONB` (serde JSON) rather than a canonical decoder (no `CanonicalDecoder` exists in kernel). The `payload BYTEA` serves hash-verification only (hash-once discipline). `recorded_at` / `event_id` stored as `stream_version` proxy on read — explicit columns deferred to when ClockPort/IdPort land in 1.3b.

### File List

**New files:**
- `crates/domain/src/substrate/mod.rs`
- `crates/application/src/ports/ledger.rs`
- `crates/application/src/services/mod.rs`
- `crates/application/src/services/command_handler.rs`
- `crates/application/src/testkit/mod.rs`
- `crates/application/src/testkit/fakes.rs`
- `crates/application/src/testkit/conformance/mod.rs`
- `crates/application/src/testkit/conformance/ledger.rs`
- `crates/adapters/src/pg/mod.rs`
- `crates/adapters/src/pg/ledger.rs`
- `migrations/0003_processed_commands.sql`
- `crates/domain/tests/atdd_red_ledger.rs`
- `crates/application/tests/atdd_red_command_handler.rs`
- `crates/application/tests/command_handler_integration.rs`
- `crates/adapters/tests/pg_ledger.rs`

**Modified files:**
- `Cargo.toml` — added async-trait, tracing, sqlx, parking_lot, updated rust_decimal/uuid features
- `crates/domain/Cargo.toml` — added serde dep, atdd_red feature
- `crates/domain/src/lib.rs` — substrate module, DuplicateCommentId, serde derives, serde import
- `crates/kernel/src/canonical.rs` — added `CanonicalBytes::from_storage()`
- `crates/application/Cargo.toml` — added async-trait, tracing, parking_lot, atdd_red+test-kit features
- `crates/application/src/lib.rs` — re-exports for canonicalize, AddComment, CommentThreadState, Actor, ActorKind, EventHeader, EventId, Uuid; services + testkit modules
- `crates/application/src/ports/mod.rs` — added ledger module + re-exports
- `crates/adapters/Cargo.toml` — sqlx/tokio/tracing under pg feature, async-trait, serde_json; testcontainers dev-deps
- `crates/adapters/src/lib.rs` — pg module registration (feature-gated)
- `crates/server/Cargo.toml` — ideapot-adapters with pg feature
- `migrations/0001_events.sql` — full DDL replacing skeletal version
- `xtask/src/gates/mod.rs` — LedgerPortConformance gate pre-seeded (Pending)
- `CONVENTIONS.md` — Port trait pattern updated to NounVerbPort
- `_bmad-output/implementation-artifacts/deferred-work.md` — 1.3a deferred items appended
- `_bmad-output/implementation-artifacts/sprint-status.yaml` — status in-progress → review

### Change Log

- 2026-06-27: Story 1.3a implemented — pure decide/evolve substrate, LedgerWriterPort/LedgerReaderPort, command handler with SSI retry, full events DDL + processed_commands migration, PgLedgerWriter/PgLedgerReader (pg feature), in-memory fakes + D32 conformance suite (5 scenarios), ATDD P0 scaffolds (red→green), LedgerPortConformance gate pre-seeded. `cargo test --workspace` 48 passed, `cargo xtask verify` ALL GUARDS PASSED.

### Review Findings


_Chunk 1 review (2026-06-27) — Domain + Application Core. 3 layers: Blind Hunter, Edge Case Hunter, Acceptance Auditor._

#### Decision Resolved (team consensus: A×4)

- [x] [Review][Patch] **D1: First-outcome contract — extend port** — Added `first_outcome: AppendResult` to `DuplicateCommand` variant. Fake reads `first_outcomes` map. Handler returns stored first outcome. Conformance scenario 3 asserts first-outcome content. Pg adapter reconstructs from JOIN.
- [x] [Review][Patch] **D1-companion: Idempotency pre-check** — Added `lookup_idempotent` to `LedgerWriterPort`. Handler pre-checks at top of retry loop. Fake + Pg adapter implement. Sequential redelivery now returns first outcome.
- [x] [Review][Patch] **D2: Remove `recorded_at` DEFAULT NOW(), bind in adapter** — Removed default from DDL. Pg adapter INSERT now binds `recorded_at` via `to_timestamp()`. Read path returns stored `recorded_at` as epoch millis instead of sentinel `0`.
- [x] [Review][Patch] **D3: Switch `serde-float` → `serde-str`** — Changed `Cargo.toml:62`. Exact decimal string representation preserved through serde round-trip.
- [x] [Review][Patch] **D4: Enforce single-event invariant** — Added `CommandError::InvalidEventCount` guard in handler. Documented invariant in `LedgerWriterPort::append` doc comment.

#### Patch

- [x] [Review][Patch] **testkit module** — Kept unconditionally compiled (`test-kit` feature remains for external consumers). `#[cfg(any(test, feature = "test-kit"))]` gate not feasible due to integration tests as separate crates.
- [x] [Review][Patch] **event_id overflow unchecked** — Used `checked_add` + `CommandError::EventIdOverflow` in handler.
- [x] [Review][Patch] **Fake checks SSI/version-conflict before dedup** — Reordered: dedup → SSI injection → version injection → version check.
- [x] [Review][Patch] **CONVENTIONS.md NounVerbPort** — Updated to note single-purpose ports may use `NounPort` shorthand.
- [x] [Review][Patch] **Stale test comment** — Replaced misleading comment in `version_increments_monotonically` test.
- [x] [Review][Patch] **CHECK constraint on hash columns** — Added `CHECK(length(event_hash) = 32 AND length(prev_hash) = 32)` to `0001_events.sql`.
- [x] [Review][Patch] **Unused dev-dep `ideapot-adapters`** — KEPT: `comment_reference_integration.rs` imports from it. Finding was incorrect.

#### Deferred

- [x] [Review][Defer] **Pg adapter fabricates event_id on read** — `event_id` still uses `stream_version as u64` (sentinel). `recorded_at` FIXED in D2 patch. `event_id` column deferred to 1.3b when `IdPort` lands. [`adapters/src/pg/ledger.rs`]
- [x] [Review][Defer] **No backoff between SSI/version conflict retries** — Handler immediately retries; under contention this can amplify failures. Production hardening; spec doesn't require backoff. [`command_handler.rs retry loop`]
- [x] [Review][Defer] **`parent_id` not validated against existing comment_ids** — `decide()` passes `parent_id: Option<u64>` through without checking it references an existing comment. Domain business rule not required by AC1. [`domain/src/substrate/mod.rs:96-103`]
- [x] [Review][Defer] **Pub fields on CommentThreadState** — `version` and `comment_ids` are `pub`, allowing mutation outside `evolve`. Encapsulation refinement; handler needs `state.version` read access (cross-crate). [`domain/src/substrate/mod.rs:26-33`]
- [x] [Review][Defer] **No timeout on async port calls** — `load_events`/`append` can hang indefinitely. Timeout policy belongs at composition root / tower layer. [`ports/ledger.rs`]
- [x] [Review][Defer] **Pg adapter rollback errors discarded** — `let _ = tx.rollback().await;` in error paths. Minor; rollback failure after a failed TX is typically benign. [`adapters/src/pg/ledger.rs`]
- [x] [Review][Defer] **parse_actor_kind defaults unknown strings to Human** — Could mask corrupt data. Add error/warn on unknown actor_kind. [`adapters/src/pg/ledger.rs`]

---

_Chunk 2 review (2026-06-27) — Adapters + Infra. 3 layers: Blind Hunter, Edge Case Hunter, Acceptance Auditor._

#### Patch

- [x] [Review][Patch] **SQLSTATE 23505 mapped** — events INSERT `23505` → `VersionConflict`; processed_commands INSERT `23505` → `SsiConflict` (triggers retry, next attempt's `lookup_idempotent` catches it). Added `is_unique_violation` helper.
- [x] [Review][Patch] **SSI 40001 on tail-hash fetch** — Added `is_ssi_conflict` check to tail-hash SELECT error mapping.
- [x] [Review][Patch] **`recorded_at` precision** — Changed `$12::double precision` to `$12::numeric` for exact millisecond conversion.
- [x] [Review][Patch] **`first_seq.expect` → typed error** — Replaced with `.ok_or_else(|| StorageError(...))`.
- [x] [Review][Patch] **`build_metadata` fail-fast** — Changed to return `Result<Value, String>`; caller maps to `StorageError`. No more silent null on serde failure.

#### Deferred

- [x] [Review][Defer] **SSI 40001 on begin/SET TRANSACTION** — Unlikely to fire but not checked. [`adapters/src/pg/ledger.rs:99-106`]
- [x] [Review][Defer] **u64→i64 cast safety** — Multiple `as i64`/`as u64` truncating casts. Unreachable with <9.2×10¹⁸ events but not defense-in-depth. [`adapters/src/pg/ledger.rs`]
- [x] [Review][Defer] **row.get panics on corrupt/NULL data** — Use `try_get` for defensive parsing. [`adapters/src/pg/ledger.rs load_events_from_pool`]
- [x] [Review][Defer] **Pg test coverage gaps** — No real SSI 40001 test, no UNIQUE constraint race test, no `lookup_idempotent` test, no actor kind round-trip. Pending Docker CI. [`adapters/tests/pg_ledger.rs`]
- [x] [Review][Defer] **No read-path hash-chain verification** — Load path doesn't re-verify event_hash/prev_hash. Future verification infrastructure. [`adapters/src/pg/ledger.rs`]
- [x] [Review][Defer] **Empty append skips processed_commands** — Empty events vec returns Ok without idempotency record. Handler's D4 guard prevents this, but adapter lacks its own guard. [`adapters/src/pg/ledger.rs:91-96`]