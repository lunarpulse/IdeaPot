---
baseline_commit: 1f790e7
---

# Story 1.4: Disposable projections — drop → rebuild → byte-identical
Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want projections that are a pure fold over the ledger with a drop→rebuild→identical CI gate,
So that read models are disposable cache and the ledger remains the only source of truth.

> **Sixth implementation story of Epic 1 — the first projection story.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain. Story 1.3a built the pure `decide`/`evolve` Decider, the ledger ports, the application command handler (with SSI retry), and the Postgres adapter. Story 1.3b completed the determinism substrate with ClockPort/RngPort/IdPort, the clock-freeze primitive, and the replay panic-adapter. **1.4 now builds the projection infrastructure** — defining the first disposable read-model (comment thread summary), the projection fold machinery, `reducer_version` tracking, the `0002_projections.sql` migration (gap-fill per architecture.md line 507), and the D1/D20 drop→rebuild→byte-identical CI gate. After 1.4, the system has its first concrete proof that projections are disposable cache. _[Source: epics.md#Story-1.4 lines 429–443; architecture.md D1 line 67; D20 line 294; D29 line 341.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers added for traceability.)_

**AC1 — Drop → rebuild → byte-identical (D1/D20 gate)**
**Given** `migrations/0002_projections.sql` and `application/projections` folds, with `schema_version` on every event and `reducer_version` recorded
**When** all projection tables are dropped and rebuilt from the ledger
**Then** the rebuilt projections are byte-identical to the originals (the D1/D20 gate), and the gate reds if any projection diverges from its ledger-derived value.

**AC2 — Projection schema change = code change, never ops migration**
**Given** a projection schema change
**When** it is made
**Then** it is a code change (bump `reducer_version` + rebuild), never an ops data-migration, and the `schema_version` upcaster *field* ships even though the upcaster machinery is deferred to the first real migration.

_[Source for AC1–AC2: epics.md#Story-1.4 lines 437–443.]_

> ⚠️ **Scope reconciliation — read before any task.**
> 1. **The first projection is `comment_thread_summary` — the simplest possible read model from existing events.** It folds `CommentAdded` events into a per-stream summary (comment count, last comment timestamp, list of author IDs). This is the reference projection that proves the machinery works; richer projections (canvas, provenance, cost) come in their feature epics.
> 2. **Projections live in `application/projections/`, NOT in `domain`.** The domain crate is pure and unaware of read models. Projection folds are application-layer concerns that read `RecordedDomainEvent` from the ledger and produce typed view DTOs.
> 3. **D1 TARGET: Pg projections written in the SAME SERIALIZABLE transaction as the event append.** This is the architecture's end state (D1). In 1.4, the Pg projection adapter is deferred — only in-memory fakes exist. The in-memory tests prove the fold is deterministic (same events → same projection). The transactional atomicity guarantee (projection + events in one commit) is deferred to the Pg adapter story. The `LedgerWriterPort::append()` signature may need extension for this — documented as unstable.
> 4. **`reducer_version` is a constant in the projection module, NOT a column in the events table.** It tracks the version of the fold code. When the fold logic changes, bump `reducer_version`, drop projection tables, rebuild. The events table's `schema_version` tracks the event schema; `reducer_version` tracks the projection code — two orthogonal version axes (architecture.md line 266).
> 5. **The drop→rebuild gate is an in-process test (in-memory), NOT a Pg integration test.** Pg integration tests are `#[ignore]`d pending CI Docker. The gate proves the fold is deterministic by running it twice on the same event sequence and asserting byte-identical results. The Pg integration counterpart (drop Pg projection tables, rebuild from events, compare) is a deferred item.
> 6. **No wire DTOs for projections in 1.4.** Wire DTOs (`XxxWire`) come in Story 1.5a. The projection output types are application-internal view DTOs.
> 7. **The `schema_version` upcaster FIELD already ships on every event (from 1.3a).** The upcaster MACHINERY is deferred (D13). This story does NOT build upcasters — it just consumes `schema_version` to prove the field propagates through the fold.

## Tasks / Subtasks

- [x] **Task 1 — Define the projection fold trait and `reducer_version` (AC1, AC2)**
  - [x] Create `crates/application/src/projections/mod.rs`. Define the projection infrastructure:
    ```rust
    /// Current version of projection fold code. Bump on ANY change to fold logic.
    /// When bumped: drop all projection tables, rebuild from events.
    /// Orthogonal to event `schema_version` (D13/architecture.md line 266).
    pub const REDUCER_VERSION: u32 = 1;
    ```
  - [x] Define a `ProjectionFold` trait (or simple function-based approach) that takes a slice of `RecordedDomainEvent`s and returns the projection state. The fold must be a pure function: same input events → same output projection, always.
    ```rust
    pub trait ProjectionFold {
        type View: PartialEq + Eq + core::fmt::Debug + Clone;
        
        /// Fold a sequence of events for a single stream into a projection view.
        /// Must be deterministic: same events → same view.
        ///
        /// Contract: `events` MUST all belong to `stream_id`. The caller partitions
        /// events by stream before calling fold. Cross-stream projections (if needed
        /// later) will use a different trait or method.
        fn fold(stream_id: Uuid, events: &[RecordedDomainEvent]) -> Self::View;
        
        /// The projection's reducer version. Used for drop→rebuild decisions.
        fn reducer_version() -> u32 { REDUCER_VERSION }
    }
    ```
  - [x] Update `crates/application/src/lib.rs` to declare `pub mod projections;`.
  - [x] Re-export `REDUCER_VERSION` from `crates/application/src/lib.rs`.

- [x] **Task 2 — Implement `CommentThreadSummary` projection (AC1)**
  - [x] Create `crates/application/src/projections/comment_thread.rs`. The first concrete projection:
    ```rust
    /// Per-stream projection: summary view of a comment thread.
    ///
    /// Folded from `CommentAdded` events. Disposable — drop and rebuild
    /// from the event ledger produces a byte-identical result (D1/D20).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CommentThreadSummary {
        pub stream_id: Uuid,
        pub comment_count: u64,
        pub last_recorded_at: Option<i64>,
        pub author_ids: BTreeSet<String>,
        pub reducer_version: u32,
    }
    ```
  - [x] Implement `ProjectionFold` (or a standalone `fold` function) for `CommentThreadSummary`:
    - Iterates events in order
    - Counts `CommentAdded` events
    - Tracks `last_recorded_at` from `EventHeader.recorded_at`
    - Collects unique author IDs from `CommentAdded.author_id` into a `BTreeSet` (ordered for determinism)
    - Stamps `reducer_version` from the module constant
    - **CRITICAL: Uses `BTreeSet` not `HashSet` for author_ids — `HashSet` iteration order is nondeterministic and would break byte-identity on rebuild.** Every collection in projection output MUST be ordered deterministically.
  - [x] Add `pub mod comment_thread;` to `crates/application/src/projections/mod.rs`.
  - [x] Re-export `CommentThreadSummary` from `crates/application/src/lib.rs`.

- [x] **Task 3 — Projection port trait (AC1, AC2)**
  - [x] Create `crates/application/src/ports/projection.rs`. Define the projection port:
    ```rust
    #[async_trait]
    pub trait ProjectionWriterPort: Send + Sync {
        /// Write (upsert) a comment thread summary projection.
        /// Called inside the same transaction as the event append (D1).
        async fn upsert_comment_thread_summary(
            &self,
            summary: &CommentThreadSummary,
        ) -> Result<(), ProjectionWriteError>;

        /// Drop all projection data (for rebuild).
        async fn drop_all_projections(&self) -> Result<(), ProjectionWriteError>;
    }

    #[async_trait]
    pub trait ProjectionReaderPort: Send + Sync {
        /// Load the comment thread summary for a given stream.
        async fn load_comment_thread_summary(
            &self,
            stream_id: Uuid,
        ) -> Result<Option<CommentThreadSummary>, ProjectionReadError>;

        /// Load all comment thread summaries (for rebuild verification).
        async fn load_all_comment_thread_summaries(
        ) -> Result<Vec<CommentThreadSummary>, ProjectionReadError>;
    }
    ```
  - [x] Define `ProjectionWriteError` and `ProjectionReadError` with typed variants (Port-Signature Discipline):
    ```rust
    #[derive(Debug)]
    pub enum ProjectionWriteError {
        StorageError(String),
    }

    #[derive(Debug)]
    pub enum ProjectionReadError {
        StorageError(String),
    }
    ```
  - [x] Add `pub mod projection;` to `crates/application/src/ports/mod.rs`.
  - [x] Re-export the projection port traits from `crates/application/src/lib.rs`.

- [x] **Task 4 — In-memory projection fakes (AC1)**
  - [x] Add projection support to `crates/application/src/testkit/fakes.rs` (or a new `projection_fakes.rs` if the file is getting large).
  - [x] **`InMemoryProjectionWriter`** — `impl ProjectionWriterPort`:
    - Internal `Arc<Mutex<ProjectionStorage>>` with `HashMap<Uuid, CommentThreadSummary>`.
    - `upsert_comment_thread_summary`: inserts/replaces by `stream_id`.
    - `drop_all_projections`: clears the hashmap.
  - [x] **`InMemoryProjectionReader`** — `impl ProjectionReaderPort`:
    - Shares storage with the writer.
    - `load_comment_thread_summary`: looks up by `stream_id`.
    - `load_all_comment_thread_summaries`: returns all values, sorted by `stream_id` for determinism.
  - [x] Factory: `make_in_memory_projection() -> (InMemoryProjectionWriter, InMemoryProjectionReader)`.
  - [x] Update `crates/application/src/testkit/mod.rs`.

- [x] **Task 5 — Integration test: drop → rebuild → byte-identical (AC1)**
  - [x] Create `crates/application/tests/projection_drop_rebuild.rs`.
  - [x] **Test: `drop_rebuild_produces_identical_projection`** — the core gate test:
    1. Create a `FakeClock`, `FakeId`, in-memory ledger fakes, in-memory projection fakes.
    2. Execute a sequence of 3+ `AddComment` commands via `handle_command`, each with different authors, timestamps, and comment IDs.
    3. After each command, fold the stream events into a `CommentThreadSummary` and upsert via the projection writer.
    4. Read back all projection summaries (the "original" set).
    5. Call `drop_all_projections()`.
    6. Reload all events from the ledger reader.
    7. Re-fold each stream's events into `CommentThreadSummary`.
    8. Upsert the rebuilt projections.
    9. Read back all projection summaries again (the "rebuilt" set).
    10. Assert `original == rebuilt` (byte-identical — `PartialEq` on `CommentThreadSummary` which uses `BTreeSet` for deterministic ordering).
  - [x] **Test: `empty_stream_produces_empty_projection`** — fold of zero events returns a well-defined empty state.
  - [x] **Test: `reducer_version_propagates_to_projection`** — the projection summary's `reducer_version` field equals the module constant `REDUCER_VERSION`.
  - [x] **Test: `schema_version_propagated_through_fold`** — the fold receives events whose `EventHeader.schema_version` is populated (value = 1 for current events). This proves the field flows from event writing through to projection consumption. The fold does not USE the field yet (upcaster machinery is deferred) but the test proves it's available.
  - [x] **Test: `multiple_streams_rebuild_independently`** — two different `stream_id`s, each with different events. Drop and rebuild. Assert each stream's projection is independently correct.
  - [x] **Test: `fold_correctness_last_recorded_at`** — fold 3+ events, assert `last_recorded_at == events.last().header.recorded_at`. The drop→rebuild gate proves determinism (same input → same output) but NOT correctness (output matches the spec). This test catches a fold that uses the wrong timestamp (e.g., first event instead of last).
  - [x] **Test: `double_rebuild_idempotency`** — fold → upsert → rebuild (re-fold → upsert) WITHOUT dropping first. The second upsert should produce identical projection state. Catches folds that accumulate rather than replace.

- [x] **Task 6 — ATDD red-phase scaffolds (P0 — generate BEFORE implementation)**
  - [x] ATDD red-phase scaffolds MUST be generated before implementation begins. This is ATDD P0 (sprint-status `atdd_required`).
  - [x] **Convention — ONE scaffold file (application crate only):**
    `crates/application/tests/atdd_red_projections.rs` — drop→rebuild byte-identity, reducer_version tracking, projection fold determinism. Application crate scope. No domain-crate scaffold needed — the domain is pure and unaware of projections.
  - [x] Behind `#[cfg(feature = "atdd_red")]` (default-off → tree stays green; feature-on → RED until implemented). _[Source: ATDD P0 convention; memory/ideapot-rust-atdd-redphase-convention.md.]_
  - [x] **Positive controls** (inverted assertions): paste-ready template → goes into `cargo xtask verify` `pc_*` fns, NOT `#[cfg(test)]` tests. Follow 1.1a/1.2/1.3a/1.3b discipline.
  - [x] **P0 positive controls for 1.4:**
    1. `pc_drop_rebuild_identical` — construct in-memory ledger+projection fakes, write events, fold→upsert, drop, re-fold→upsert, assert originals == rebuilt. Inverted form for xtask: returns `Err(...)` if the rebuilt projections differ from the originals. This is the D1/D20 gate positive control.
    2. `pc_reducer_version_nonzero` — assert `REDUCER_VERSION > 0`. Inverted: returns `Err(...)` if `REDUCER_VERSION == 0` (a zero reducer_version means the field was never set). Simple but guards against accidental deletion.
    3. `pc_projection_fold_deterministic` — fold the same events twice (independent calls), assert results are `==`. Inverted: returns `Err(...)` if two folds of the same events produce different results. Proves the fold is a pure function.
    4. `pc_projection_nonempty_after_events` — fold 1+ events, assert the projection is NOT equal to the empty/default state (comment_count > 0, author_ids non-empty). Inverted: returns `Err(...)` if the projection IS non-empty (i.e., checks a vacuous constant-function fold that always returns default regardless of input). Without this PC, a fold that ignores all events and returns `CommentThreadSummary::default()` would pass the other three PCs: drop-rebuild of empty equals empty, version can be hardcoded, and folding nothing twice is deterministic.
  - [x] **Wire all four PCs into `run_meta_guard()` marker list** in `xtask/src/main.rs`. Expected markers:
    ```
    "PC: drop rebuild identical"
    "PC: reducer version nonzero"
    "PC: projection fold deterministic"
    "PC: projection nonempty after events"
    ```

- [x] **Task 7 — Gate registry flip + two-pole test (AC1)**
  - [x] **Flip `DropRebuildIdentical`** in `xtask/src/gates/mod.rs`:
    - `status: GateStatus::Pending` → `status: GateStatus::Implemented`
    - `suite: SuiteRequirement::Suite(None)` → `suite: SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "drop_rebuild_two_pole_rejects_mutant" }))`
  - [x] **Create two-pole test** in `xtask/tests/projection_two_pole.rs` — default-on, not `#[ignore]`, not feature-gated:
    - `drop_rebuild_two_pole_rejects_mutant`:
      - **GREEN pole:** Real projection fold: write events → fold → upsert → drop → re-fold → upsert → assert originals == rebuilt. Passes (fold is deterministic).
      - **RED pole:** Mutant projection fold that reverses event order before folding. This is a deterministic mutant (no randomness, no flakiness) that simulates the exact class of bug D1/D20 catches: a fold whose output depends on event ordering rather than event content. Fold events in forward order → record result. Fold same events in reverse order → record second result. Assert the two results are DIFFERENT (proving the mutant produces a different projection when order changes, which the gate would catch). Comment: `// GREEN: real fold produces identical results on rebuild. RED: reversed-order mutant produces different last_recorded_at — proves the gate catches order-dependent folds.`
      - **Why deterministic mutant, not random:** A `rand::random()` mutant is flaky by definition — it could, with vanishing probability, produce the correct output. A reversed-order mutant reliably produces a different `last_recorded_at` value, never flakes, and represents a realistic bug class (HashMap iteration order, unsorted query results).
  - [x] The test must be discoverable under `TWO_POLE_TEST_SEARCH_PATHS` = `["xtask/tests", "xtask/src/gates"]`.

- [x] **Task 8 — `0002_projections.sql` migration (AC1, AC2)**
  - [x] Create `migrations/0002_projections.sql`:
    ```sql
    -- Disposable projection tables (D20 — drop & rebuild from events, never migrated).
    -- Convention: NNNN_name.sql sequential, never timestamp-prefixed.
    --
    -- Gap-fill note: 0002 was reserved by architecture.md (line 507) for projections.
    -- 0003_processed_commands.sql shipped first (Story 1.3a). This is NOT out-of-order —
    -- the architecture planned 0001 → 0002 → 0003. Since no production database exists,
    -- fresh databases run all migrations in numeric order (0001, 0002, 0003) correctly.
    --
    -- These tables are a CACHE of the event ledger. On a projection schema change:
    --   1. Bump reducer_version in application/projections/mod.rs
    --   2. DROP these tables
    --   3. Rebuild from events
    -- NEVER run a data migration on projection tables.

    CREATE TABLE IF NOT EXISTS comment_thread_summaries (
        stream_id       UUID        PRIMARY KEY,
        comment_count   BIGINT      NOT NULL DEFAULT 0,
        last_recorded_at BIGINT,    -- Unix epoch millis, NULL if no events
        author_ids      TEXT[]      NOT NULL DEFAULT '{}',  -- sorted array for determinism
        reducer_version INTEGER     NOT NULL,
        rebuilt_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
    );
    ```
  - [x] The table uses `TEXT[]` for `author_ids` (sorted array) rather than a join table — projections are disposable cache, not normalized relational data. The array is always sorted alphabetically for byte-identity on rebuild.
  - [x] Note: `rebuilt_at` is metadata only (when the projection was last materialized). It is NOT part of the byte-identity comparison — the comparison uses `comment_count`, `last_recorded_at`, `author_ids`, and `reducer_version`.
  - [x] **Migration numbering rationale:** `0002` is correct — the architecture (line 507) reserved this slot for projections. Story 1.3a created `0003_processed_commands.sql` first because projections were deferred. No production database exists; all databases are created from scratch and run migrations in numeric order (0001 → 0002 → 0003). If a dev has a local DB with only 0001+0003 applied, they must recreate it (`sqlx database drop && sqlx database create && sqlx migrate run`). This is expected during pre-production development.

- [x] **Task 9 — Cleanup + doc reconciliation**
  - [x] Update `crates/application/src/lib.rs` with `pub mod projections;` and re-exports.
  - [x] Update `crates/application/src/ports/mod.rs` with `pub mod projection;`.
  - [x] Update `crates/application/src/testkit/mod.rs` with new fakes module if created separately.
  - [x] Ensure `cargo test --workspace` passes (all existing tests + new tests).
  - [x] Ensure `cargo xtask verify` passes with the gate flipped.
  - [x] No changes to `crates/kernel/` — kernel primitives are frozen from 1.2.
  - [x] No changes to `crates/domain/` — domain is pure and unaware of projections.
  - [x] Push deferred items to `deferred-work.md` with citations:
    - Pg projection adapter (real `PgProjectionWriter`/`PgProjectionReader`) deferred until Pg integration tests available in CI.
    - Projection-in-transaction (writing projections atomically with event appends inside the SERIALIZABLE transaction) deferred until the Pg adapter is extended (likely 1.5a or when the server composition root lands). Note: `LedgerWriterPort::append()` signature is unstable for this extension — the Pg adapter will need to call fold logic from `application/projections/` inside the transaction (Guard A allows adapters → application). Document this instability.
    - Pg round-trip byte-identity test: `INSERT → SELECT → DROP TABLE → re-INSERT → SELECT` on Pg projection table, asserting byte-identical results. Catches Pg type coercion nondeterminism (e.g., JSONB key reordering, TEXT[] normalization) that the in-memory gate cannot detect. Belongs in the adapter layer story when PgProjectionWriter lands.
    - Incremental fold (`apply` method on `ProjectionFold` trait) — O(1) per event append, vs. current O(n) full-replay `fold`. Needed when projection-in-transaction lands (Pg adapter will want incremental apply inside SERIALIZABLE tx). Additive extension — default impl can call `fold`.
    - Additional projections (canvas, provenance, cost) deferred to their respective feature epics.
  - [x] **Verify green tree:** `cargo test --workspace`, `cargo xtask verify`, Guard A, Guard B, DomainDepPurity, clippy all pass.


## Dev Notes

### ATDD Artifacts (red-phase, P0 — generate BEFORE implementation)

This story is **ATDD P0** (sprint-status `atdd_required`). Red-phase acceptance scaffolds MUST be generated before implementation begins.

- **Convention — ONE application-level scaffold file:**
  1. `crates/application/tests/atdd_red_projections.rs` — drop→rebuild byte-identity, reducer_version tracking, fold determinism.
  Behind `#[cfg(feature = "atdd_red")]` (default-off → tree stays green; feature-on → RED until implemented). _[Source: ATDD P0 convention; memory/ideapot-rust-atdd-redphase-convention.md.]_
- **Positive controls** go into `cargo xtask verify` `pc_*` fns. Follow 1.1a/1.2/1.3a/1.3b discipline: `Ok(()) => Err("did NOT reject…")`, `Err(_) => Ok(())`, backstopped by `run_meta_guard` string-grep. _[Source: 1-3b story; xtask/src/main.rs.]_

### Disaster-prevention flags (read before coding)

1. **Projections are in `application`, NOT `domain`.** The domain crate is pure (Pattern-0) and knows nothing about read models. Projection folds live in `crates/application/src/projections/`. The fold consumes `RecordedDomainEvent` (re-exported through `application`), not raw domain types. _[Source: architecture.md D20 line 294; D30 lines 192–199.]_
2. **All collections in projection output MUST be deterministically ordered.** Use `BTreeSet`/`BTreeMap`, NEVER `HashSet`/`HashMap`, for any field that participates in the byte-identity comparison. `HashSet` iteration order varies across runs and Rust versions — it would silently break the drop→rebuild gate. _[Source: D1 line 67; D20 line 294.]_
3. **`reducer_version` is a module constant, NOT a DB column on the events table.** It lives in `crates/application/src/projections/mod.rs` as `pub const REDUCER_VERSION: u32 = 1;`. Events carry `schema_version` (their own schema). `reducer_version` is the projection code version — a different axis. When the fold logic changes, bump the constant, drop projection tables, rebuild. _[Source: architecture.md D13 line 91; line 266; D20 line 294.]_
4. **The D1 contract: projections written in the SAME SERIALIZABLE transaction as the event append.** This is the architecture's consistency model. In 1.4, the in-memory fakes prove the fold machinery works; the Pg adapter extension (atomic projection write inside `append()`) is deferred to when the real Pg path needs it. The gate test uses in-memory fakes. _[Source: architecture.md D1 line 67.]_
5. **`rebuilt_at` / timestamps on projection rows are metadata, NOT part of byte-identity.** The byte-identity comparison covers the domain-meaningful fields only: `stream_id`, `comment_count`, `last_recorded_at`, `author_ids`, `reducer_version`. The `rebuilt_at` column is a DB housekeeping timestamp that changes on every rebuild. _[Source: D20; common sense.]_
6. **No changes to the command handler or ledger ports.** Story 1.4 adds projection infrastructure alongside the existing write path. The `handle_command` function is unchanged. Projections are computed by folding events AFTER they are written, or during a rebuild pass. _[Source: scope reconciliation note above.]_
7. **No Pg integration tests in this story.** Pg integration tests are `#[ignore]`d pending CI Docker availability (deferred from 1.3a). The drop→rebuild gate and two-pole test run entirely in-memory. A Pg counterpart is deferred. _[Source: deferred-work.md.]_
8. **Don't break the golden vectors or hash-chain.** This story adds no new hashing, no changes to `CanonicalEncode` impls, no modifications to the codec. Golden vectors from 1.2 must stay byte-identical. _[Source: 1.2 completion notes.]_
9. **Guard A: adapters depend on application, never domain.** Projection port traits go in `application/ports/projection.rs`. The Pg projection adapter (deferred) will import from `ideapot_application`, not `ideapot_domain`. _[Source: CONVENTIONS.md; Guard A.]_
10. **Two-pole tests must be in `xtask/tests/` or `xtask/src/gates/`, default-on, not `#[ignore]`, not feature-gated.** The `TWO_POLE_TEST_SEARCH_PATHS` scanner enforces this. _[Source: xtask/src/gates/mod.rs line 128; 1.1b/1.2/1.3b convention.]_
11. **The fold must consume `RecordedDomainEvent` (header + event), not just `DomainEvent`.** The projection needs `EventHeader.recorded_at` for `last_recorded_at` and `EventHeader.stream_id` for the projection key. The `schema_version` field is also read from the header (to prove it propagates). _[Source: domain/src/lib.rs line 68.]_
12. **Projection port traits are `async` (like ledger ports).** Even though the in-memory fakes are trivially synchronous, the trait must be async because the Pg adapter will do real I/O. Use `#[async_trait]` consistent with `LedgerWriterPort`/`LedgerReaderPort`. _[Source: application/src/ports/ledger.rs line 9.]_
13. **The fold's `match` on `DomainEvent` MUST have a catch-all arm that skips unknown variants.** When a new event type is added (e.g., `IdeaCreated`), existing projections that only care about `CommentAdded` must gracefully ignore it, not panic. Use `_ => {}` (skip), never `_ => unreachable!()` or `_ => panic!(...)`. This convention must be established in 1.4's `CommentThreadSummary` fold as the reference pattern for all future projections. _[Source: preflight review — Dr. Quinn.]_
14. **`LedgerWriterPort::append()` signature is unstable for projection-in-transaction.** When D1 projection-in-transaction lands, the Pg adapter will need to call fold logic inside the SERIALIZABLE transaction. This may require the adapter to import fold functions from `application/projections/` (allowed by Guard A: adapters → application), or may require extending the `append()` signature to accept pre-computed projection data. The current port shape works for 1.4 but is NOT frozen. Document this instability in deferred-work.md. _[Source: preflight review — Winston, Dr. Quinn.]_

### Projection design rationale

**Why `application/projections/`, not `domain/projections/`?** Projections are read-model concerns. The domain crate is the pure functional core (Pattern-0). Projections read from the event ledger (an I/O source) and write to materialized views (another I/O destination). The fold function itself is pure, but it's an application-layer operation that orchestrates domain events into views. Keeping it in `application` preserves the domain's purity guarantee.

**Why `CommentThreadSummary` as the first projection?** It's the simplest possible projection from the existing event vocabulary (`CommentAdded` is the only event type). It exercises every aspect of the fold machinery (counting, timestamp tracking, set collection) without requiring new domain events. It's also representative — every future projection follows the same pattern: fold events → typed view → upsert.

**Why `BTreeSet` not `HashSet` for author_ids?** The drop→rebuild→byte-identical contract requires that two independent folds of the same events produce identical results. `HashSet` uses a randomized hash function; its iteration order is nondeterministic across runs. `BTreeSet` iterates in sorted order always. The Pg `TEXT[]` column stores a sorted array. Any future projection with a collection field MUST use `BTreeSet`/`BTreeMap` or explicit sorting.

**Why in-memory only for the gate test?** The gate test proves the fold is deterministic — a property of the code, not of Postgres. Running against real Postgres would add Docker requirements, slow CI, and introduce a network-dependent test without testing anything the in-memory test doesn't cover. The Pg integration test (deferred) will separately verify the adapter's SQL correctness and Pg type coercion determinism (e.g., JSONB key reordering, TEXT[] normalization).

**Why `fold(stream_id, events)` and not just `fold(events)`?** The `stream_id` parameter makes the per-stream scoping contract explicit at the type level. The caller must partition events by stream before calling. This prevents a subtle bug where events from multiple streams are accidentally mixed into one fold call. When cross-stream projections arrive later (canvas body, provenance DAG), they will use a different trait or method — not a silent expansion of this one's contract.

**Incremental fold (`apply`) — planned extension, not 1.4 scope.** The `fold` method is a full-replay path: O(n) per rebuild. For the hot path (update projection on each new event append), an incremental `apply(state: &mut View, event: &RecordedDomainEvent)` method is needed. This is additive — a default impl can call `fold` on the full history. The trait shape in 1.4 is designed to accept this extension without breaking changes. Expected to land when projection-in-transaction is implemented (the Pg adapter will want to incrementally apply, not full-replay, inside the SERIALIZABLE transaction).

### Previous-story intelligence (1.3b)

- **Testkit pattern:** `FakeClock`/`FakeId`/`FakeRng` in `testkit/determinism_fakes.rs` and `InMemoryLedgerWriter`/`InMemoryLedgerReader` in `testkit/fakes.rs` share state via `Arc<Mutex<...>>`. Follow the same pattern for `InMemoryProjectionWriter`/`InMemoryProjectionReader`.
- **Gate registry discipline:** Pre-seed as `Pending`, flip to `Implemented` with `MutationEvidence` pointing at a discoverable two-pole test name. `DropRebuildIdentical` is already pre-seeded as `Pending` (xtask/src/gates/mod.rs line 145).
- **PC wiring discipline:** Add PC labels to `run_meta_guard()` marker list and add the `pc_*` functions to `cmd_verify()`.
- **`parking_lot::Mutex`** already in `application/Cargo.toml` dev-deps.
- **`async-trait`** is used for async port traits. Projection ports need `#[async_trait]`.
- **`xtask/Cargo.toml` already depends on `ideapot-application`** (added in 1.3b for two-pole tests + positive controls).
- **Dev agent model used in 1.3b:** anthropic/claude-sonnet-4-6.

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. New projection module in `application/projections/`. New port traits in `application/ports/projection.rs`. _[Source: architecture.md D31 line 216.]_
- **Port naming:** `ProjectionWriterPort`, `ProjectionReaderPort` — follows the `NounVerbPort` pattern. The role-noun `Writer`/`Reader` matches the existing `LedgerWriterPort`/`LedgerReaderPort`. _[Source: CONVENTIONS.md; architecture.md Pattern-6 line 454.]_
- **D20:** Projections are rebuildable, not migrated. `sqlx` migrations manage only append-only events + checkpoint tables (additive). Projection schema change = bump `reducer_version` + drop & rebuild. _[Source: architecture.md D20 line 294.]_
- **D1:** The ledger is the only source of truth. Projections are disposable cache. The drop→rebuild gate proves it. _[Source: architecture.md D1 line 67.]_
- **D29:** CI gate: drop-projections → rebuild → identical. _[Source: architecture.md D29 line 341.]_
- **No `async`:** The fold function itself is synchronous (pure computation). The port traits are async because the adapters do I/O.
- **Feature-gated adapters:** ATDD scaffolds behind `atdd_red` feature. Projection fakes in testkit are unconditionally compiled.
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_

### Testing requirements

- **ATDD P0:** Red-phase scaffold in `application/tests/atdd_red_projections.rs` behind `atdd_red` feature (generate before implementation).
- **Integration tests (`cargo test -p ideapot-application`):** 7 tests — drop→rebuild byte-identity, empty stream, reducer_version propagation, schema_version propagation, multiple-stream independence, fold correctness (last_recorded_at), double-rebuild idempotency.
- **Two-pole test (`cargo xtask verify` + `xtask/tests/`):** mutation-gated gate evidence for `DropRebuildIdentical`. Deterministic reversed-event-order mutant (not random). Must be reliable, never flaky.
- **Positive controls:** Four PCs wired into `cmd_verify()` and `run_meta_guard()`: drop-rebuild-identical, reducer-version-nonzero, projection-fold-deterministic, projection-nonempty-after-events.
- **Keep green tree green:** `cargo test --workspace` must pass. `atdd_red` scaffolds off by default. Golden vectors unchanged.

### Out of scope (do NOT do here — push to the named story)

- Pg projection adapter (`PgProjectionWriter`/`PgProjectionReader`) — deferred to when real Pg integration tests are available.
- Projection-in-transaction (atomic projection write inside the `append()` SERIALIZABLE transaction) — deferred to Pg adapter extension.
- Wire DTOs (`XxxWire` for projections) → **1.5a**. _[Source: epics.md#Story-1.5a.]_
- Wire envelope, SSE tagged union → **1.5a**.
- Notification contract → **1.5b**.
- Additional projections (canvas, provenance, cost) → their respective feature epics.
- Upcaster machinery (only the `schema_version` field exists; machinery deferred to first real migration) _[architecture.md D13]_.
- Shared renderer → **1.6**.
- Composition root wiring → **1.7a or later**.

### Project Structure Notes

- **New files:**
  - `crates/application/src/projections/mod.rs` — `REDUCER_VERSION` constant, `ProjectionFold` trait
  - `crates/application/src/projections/comment_thread.rs` — `CommentThreadSummary` struct + fold impl
  - `crates/application/src/ports/projection.rs` — `ProjectionWriterPort`, `ProjectionReaderPort` traits + error types
  - `crates/application/src/testkit/projection_fakes.rs` (or extend `fakes.rs`) — `InMemoryProjectionWriter`, `InMemoryProjectionReader`
  - `crates/application/tests/projection_drop_rebuild.rs` — integration tests
  - `crates/application/tests/atdd_red_projections.rs` — ATDD P0 red-phase scaffolds
  - `xtask/tests/projection_two_pole.rs` — two-pole test for gate evidence
  - `migrations/0002_projections.sql` — disposable projection table

- **Modified files:**
  - `crates/application/src/lib.rs` — add `pub mod projections;` + re-exports
  - `crates/application/src/ports/mod.rs` — add `pub mod projection;`
  - `crates/application/src/testkit/mod.rs` — add projection fakes module
  - `xtask/src/gates/mod.rs` — flip `DropRebuildIdentical` to Implemented with mutation evidence
  - `xtask/src/main.rs` — wire four new PCs + update `run_meta_guard()` marker list
  - `_bmad-output/implementation-artifacts/deferred-work.md` — append deferred items
  - `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update

- **Unchanged (per scope):**
  - `crates/kernel/` — frozen from 1.2
  - `crates/domain/` — pure domain, unaware of projections
  - `crates/adapters/` — no Pg projection adapter yet
  - `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
  - `crates/wire/` — no wire DTO changes (Story 1.5a)
  - `crates/application/src/services/command_handler.rs` — unchanged

- **Dependency rule:** `application` deps: `domain` + `kernel` + `wire` + `async-trait` (existing). No new external dependencies needed. Guard A/B must stay green.

### Latest tech information

- **Rust 1.96 stable** — `BTreeSet`/`BTreeMap` are stable standard library types. No special features needed.
- **`parking_lot::Mutex`** (already in dev-deps) for projection fakes' interior mutability.
- **`async-trait`** (already in deps) for async projection port traits.
- **`sqlx` 0.9** — TEXT[] type maps to `Vec<String>` via `sqlx::types`. The `TEXT[]` Pg type stores ordered arrays natively. No special driver configuration needed.
- **Postgres TEXT[]** — sorted arrays are compared element-by-element. `'{}'::text[]` is the empty array literal. `author_ids TEXT[] NOT NULL DEFAULT '{}'` ensures no NULL arrays.

## References

- _[epics.md#Story-1.4 lines 429–443]_ — AC1–AC2 verbatim; disposable projections, drop→rebuild→byte-identical, reducer_version, schema change = code change.
- _[architecture.md D1 line 67]_ — Spine: append-only ledger + projection tables in one SERIALIZABLE transaction. Projections are disposable cache.
- _[architecture.md D20 line 294]_ — Projections rebuildable not migrated. Projection schema change = bump `reducer_version` + drop & rebuild.
- _[architecture.md D13 line 91]_ — Event schema versioning + `reducer_version`. Two orthogonal version axes.
- _[architecture.md D29 line 341]_ — CI determinism gates: drop-projections → rebuild → identical.
- _[architecture.md D30 lines 192–199]_ — Functional Core / Imperative Shell: projections are application-layer concerns.
- _[architecture.md line 266]_ — Three orthogonal version axes: `reducer_version` (code), `constitution_version` (data), `schema_version` (payload).
- _[architecture.md line 507]_ — `0002_projections.sql` disposable read-model cache.
- _[architecture.md line 554]_ — `application/projections/` directory.
- _[1-3b story]_ — previous story: determinism ports, testkit patterns, gate discipline.
- _[xtask/src/gates/mod.rs line 145]_ — `DropRebuildIdentical` pre-seeded as Pending.
- _[CONVENTIONS.md]_ — naming lexicon, port naming, dependency rule.
- _[memory/ideapot-rust-atdd-redphase-convention.md]_ — ATDD red-phase convention for Rust.

## Dev Agent Record

### Agent Model Used

openai-codex/gpt-5.5

### Debug Log References

- Red phase: `cargo test -p ideapot-application --test projection_drop_rebuild` failed before implementation with unresolved `projections`, `ports::projection`, and `testkit::projection_fakes` imports.
- Green checks: `cargo test -p ideapot-application --test projection_drop_rebuild` → 7 passed; `cargo test --manifest-path crates/application/Cargo.toml --features atdd_red --test atdd_red_projections` → 3 passed; `cargo test -p xtask --test projection_two_pole` → 1 passed.
- Final validation: `cargo test --workspace && cargo xtask verify && cargo clippy -p ideapot-application --all-targets -- -D warnings && cargo clippy -p xtask --all-targets -- -D warnings` → tests passed, guards passed, touched-crate clippy passed.
- Note: broad `cargo clippy --workspace --all-targets -- -D warnings` surfaces lints in `crates/kernel` tests and `crates/adapters`; those files were explicitly out of story scope and unchanged. [INFERENCE: unrelated to this story because the failing files were not part of the implementation.]

### Completion Notes List

- Implemented application-layer projection infrastructure with `ProjectionFold`, `REDUCER_VERSION`, `CommentThreadSummary`, deterministic `BTreeSet` authors, and async projection ports.
- Added in-memory projection fakes and a drop→rebuild byte-identity integration gate covering empty streams, reducer version propagation, schema_version availability, multiple streams, timestamp correctness, and idempotent rebuild.
- Added default-off ATDD P0 scaffold, four `cargo xtask verify` positive controls, and discoverable two-pole mutation evidence for `DropRebuildIdentical`.
- Added `0002_projections.sql` disposable cache table and deferred Pg adapter / in-transaction / Pg byte-identity follow-ups with citations.

### File List

- `_bmad-output/implementation-artifacts/1-4-disposable-projections-drop-rebuild-byte-identical.md`
- `_bmad-output/implementation-artifacts/deferred-work.md`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `crates/application/src/lib.rs`
- `crates/application/src/ports/mod.rs`
- `crates/application/src/ports/projection.rs`
- `crates/application/src/projections/mod.rs`
- `crates/application/src/projections/comment_thread.rs`
- `crates/application/src/testkit/mod.rs`
- `crates/application/src/testkit/projection_fakes.rs`
- `crates/application/tests/atdd_red_projections.rs`
- `crates/application/tests/projection_drop_rebuild.rs`
- `migrations/0002_projections.sql`
- `xtask/src/gates/mod.rs`
- `xtask/src/main.rs`
- `xtask/tests/projection_two_pole.rs`

### Change Log

- 2026-06-29 (code review): Applied 3 patches. (1) Honored disaster-flag 13 — added `#[allow(unreachable_patterns, clippy::single_match)] _ => {}` catch-all to `CommentThreadSummary::fold` so projections skip unknown event variants (both lints allowed to keep CI `-D warnings` green on the single-variant enum). (2) `pc_drop_rebuild_identical` now folds ledger-read events via `load_events` instead of the local fixture, so the `DropRebuildIdentical` gate exercises the ledger round-trip. (3) Strengthened the two-pole test with an additive code-level mutant (`first_recorded_at_mutant`) that stays divergent under a `max()`-timestamp regression. Verified: projection_drop_rebuild 7/7, atdd_red_projections 3/3, projection_two_pole 1/1, `cargo xtask verify` ALL GUARDS PASSED, clippy on both touched crates under `-D warnings` clean.
- 2026-06-29: Implemented disposable projection fold infrastructure, comment thread summary projection, in-memory projection ports, drop→rebuild gate tests, ATDD scaffold, gate registry mutation evidence, projections migration, and deferred-work reconciliation.

### Review Findings

Code review 2026-06-29 — fresh context, 3 parallel adversarial layers (Blind Hunter, Edge Case Hunter, Acceptance Auditor). Consensus: no data-corruption, determinism-break, build-break, or missed AC. AC1 + AC2 verified met; all 9 tasks trace to implementation; the `DropRebuildIdentical` gate flip, the four PC markers, the migration columns, deferred-work, and sprint-status all match the spec verbatim; scope respected (no kernel/domain/codec changes). The production fold, ports, and in-memory fakes are correct and deterministic as written.

#### Decision needed — resolved & patched (2)

- [x] [Review][Patch] (resolved, applied) **Missing catch-all skip arm in fold match (disaster-flag 13)** — `CommentThreadSummary::fold`'s match on `DomainEvent` has no `_ => {}` arm [`crates/application/src/projections/comment_thread.rs:41-48`]. `DomainEvent` has one variant today so the match is exhaustive and compiles, but flag 13 mandates a catch-all as the reference pattern for future projections. Tension: a bare `_ => {}` trips clippy `unreachable_patterns` (CI runs `-D warnings`), and the existing `evolve()` in domain also omits a catch-all. Options: (a) seed `#[allow(unreachable_patterns)] _ => {}` to honor flag 13 literally; (b) amend flag 13 to "add catch-all when a 2nd variant lands" (match the evolve() pattern + compiler-enforced exhaustive match); (c) accept compiler-forced exhaustive handling as safer than silent skip. Sources: edge + auditor.
- [x] [Review][Patch] (resolved, applied) **Two-pole mutation evidence is narrow for a P0 gate** — the GREEN pole (`assert_eq!(original, rebuilt)`, `xtask/tests/projection_two_pole.rs:149`) folds the same event slice twice (tautologically equal); the RED-pole mutant (`reversed_order_mutant`) reverses input order, differing only in `last_recorded_at`. Follows spec Task 7's prescribed design exactly, but the mutant would silently stop catching anything if the fold ever used `max()` for timestamps. Options: (a) accept the spec design as-is (meets the minimum); (b) strengthen with an additive code-level mutant (e.g. a fold that drops the count increment) asserted to diverge. Source: blind (auditor notes the current design is by-spec).

#### Patches — applied (1)

- [x] [Review][Patch] (applied) **pc_drop_rebuild_identical folds the local fixture, not ledger-read events** [`xtask/src/main.rs:941-989`] — the PC appends fixture events to the ledger then discards the reader (`_ledger_reader`) and folds the local `events` slice both times; `original == rebuilt` is tautologically true and the ledger read path is never exercised, yet it backs the `DropRebuildIdentical` gate flip. Fix: fold `ledger_reader.load_events(stream_id)` like the sibling `rebuild_stream` helper does. Sources: blind + edge + auditor.

#### Deferred (1)

- [x] [Review][Defer] **Signed SQL columns vs unsigned Rust fields width mismatch** [`migrations/0002_projections.sql:18-21`] — `comment_count BIGINT` (i64) backs `u64`; `reducer_version INTEGER` (i32) backs `u32`. Postgres has no unsigned types; values above i64/i32 max would overflow on round-trip through the (deferred) Pg adapter. Unreachable today (version=1, small counts); belongs with the Pg projection adapter story. Source: blind.
