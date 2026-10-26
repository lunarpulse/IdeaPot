---
title: "Turso ProjectionStorePort conformance"
ticket: 8
status: built
---

# Plan / findings — Story 2.8

## Suite-shape finding (recorded per ticket)
The shared suite ALREADY contained the projections section: `persistence::run`
(`crates/application/src/testkit/conformance/persistence.rs:1039`) exercises
`ProjectionStorePort` (read/publish_incremental/publish_rebuild: unpublished
reads, CAS conflicts, 8-way concurrent single-winner publications, keyed
subsets, removes, rebuild replacement/isolation, post-rebuild stale
generation, advancing checkpoints) for every backend, with transcripts
compared by `cargo xtask conformance` (N-backend vs memory reference). Turso
was running that section against `MemoryCommitPort` as the 2.5 interim; this
story replaced it with the real adapter — no new suite section was needed and
no new projection kinds were invented. The topic·access·AI projection family
(`TOPIC_PROJECTION_NAME`, `apply_topic_projection`, `decode_rebuild_row`
catch-up) lives in the PG `topic_store` (story 2.7) and is not exercised by
the ProjectionStorePort suite; the turso version store exposes the same
ensure/read/advance helpers so a later turso topic store can ride it.

## Turso projection mechanics
- `migrations-turso/0003_projection_state.sql`: mirrors PG 0011 —
  `projection_state_versions(projection_name PK, generation, checkpoint)` +
  `projection_state_entries(projection_name, state_key, state BLOB)`; the
  reserved `topic_projection` name is just a row in this unified store.
- `crates/adapters/src/turso/projection_state.rs`:
  `TursoProjectionStateStore` implements `ProjectionStorePort` exactly like
  the PG adapter: pre-checks for invalid incremental/rebuild versions →
  `PortError::Conflict`; each publication runs under the commit adapter's
  single-writer barrier inside `BEGIN IMMEDIATE` (ensure version row →
  read-compare-advance CAS → entry writes → commit; any conflict rolls the
  whole publication back). Reads use a deferred transaction so version and
  entries come from one engine snapshot. `ensure_projection_version_row`,
  `read_projection_version`, `advance_projection_version` are shared helpers
  for a future turso topic-projection checkpoint (same shape as PG's
  pub(super) functions).
- `TursoCommit::projections()` constructs the store sharing the commit
  barrier (mirrors `ledger()`).
- Harness (`crates/adapters/tests/turso_persistence_conformance.rs`) now
  wires `commit.projections()` instead of `MemoryCommitPort`.

## Verification
- `cargo test -p ideapot-adapters --features turso --test turso_tracer` → 8 passed.
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` → 2 passed (incl. projections section on the real adapter).
- `cargo xtask conformance` → "conformance: all 3 backends passed; normalized transcripts identical".
- clippy adapters pg,turso --all-targets -D warnings; cargo fmt — see story report.

## Files changed
- migrations-turso/0003_projection_state.sql (new)
- crates/adapters/src/turso/projection_state.rs (new)
- crates/adapters/src/turso/mod.rs (module, export, migration 0003)
- crates/adapters/src/turso/commit.rs (`projections()` accessor)
- crates/adapters/tests/turso_persistence_conformance.rs (real projection store)

## Deviations
None.

## Review Triage Log
- **[Medium] Rollback after a Turso projection entry write never exercised** — accepted, patched. The shared suite only fails publications before any entry mutation, so a regression committing partial state after the version advance would escape the Turso lane. Patch (review 2.8 follow-up, test-only): `crates/adapters/tests/turso_persistence_conformance.rs` gains two Turso-local trigger regressions that abort the real adapter's second entry statement — `projection_publication_failure_rolls_back_version_and_entries` asserts (via a separate connection, before any retry) zero version rows and entries after a faulted first publication, then retries cleanly; `projection_rebuild_failure_rolls_back_deletion_and_entries` seeds a baseline and asserts the exact original version and entries survive a rebuild failing after its deletion phase and first replacement insert, then retries cleanly. Mutation-checked: replacing the adapter's error-branch rollback with commit fails both tests. Evidence: 4/4 in `turso_persistence_conformance`; see Verification for the follow-up reruns.

## Sweep reconciliation (2.11, 2026-10-26)

Entry 10 implemented the previously future Turso topic/access/AI runtime
checkpoint using the shared projection version helpers. The generic port
and runtime replay now share the integrated generation/checkpoint contract;
the entry-8 intent and rollback regression evidence remain historical records.
