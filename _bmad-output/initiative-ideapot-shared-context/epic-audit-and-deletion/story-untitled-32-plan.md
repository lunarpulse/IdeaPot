---
title: '8.32 동시 커밋이 지운 본문을 되살리거나 사본 재진술을 건너뛰지 못하게 한다'
type: 'bugfix'
ticket: '32'
created: '2026-12-18'
status: 'done'
baseline_revision: '77611a4bfb4bbe4bb699ad8f2f247ebcf9190ea0'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-31-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** (S5) The PostgreSQL content eraser deletes a body and writes its tombstone without taking the ledger ordering barrier that `commit` takes first. A commit that already passed its tombstone check and inserts the same reference waits only on the row, so once the eraser commits the insert succeeds: a readable body beside its erasure record. (S7/DEL-07) The inventory statement of a kind is judged by comparing timestamps taken before the stores wrote: a registration stamped T1 that pauses, a statement at T2 > T1, then the registration lands. Once that copy is marked gone, the old statement is valid again though the operator never saw the enlarged inventory.

**Approach:** The PG eraser takes the same barrier first, in the same transaction, so an erase and a commit of one reference are serialized and the body is absent whichever finishes first. Every store orders inventory changes itself: the first insertion of a new (request, kind, label) registration deletes that request's statement of that kind in the same atomic step (PG serializes register and attest per request and kind; Turso is already serialized by its barrier and immediate transactions; memory by its mutex); a duplicate label or another request or kind never touches it. The completion judgment reads one consistent view of copies and statements.

## Boundaries & Constraints

**Always:**
- Failing-first: each of S5 and S7/DEL-07 gets a test that fails on the current code before its fix; a finding that does not reproduce on a backend is recorded as refuted there (observed sync point, store order, final read) and that backend is not changed.
- Erase and a commit writing the same content reference, overlapped on independent PG connections: if the erase commits first the commit is `Conflict` and the body is absent; if the commit holds first the erase waits for it, then removes the body. Final read is absent either way. The erase still rewrites inline answer receipts in its transaction.
- A registration that inserts a new (request, kind, label) removes that request's attestation of that kind atomically with the insert; the statement is valid again only after a new `attest`. Registering the same label again, registering another kind or another request, `mark_gone` and a second `attest` leave statements as they were. A statement made before the new registration is never valid after it, whatever the registration's timestamp.
- `load` returns copies and attestations of one request from one consistent view (PG one snapshot, Turso under the write barrier, memory under its mutex).
- The existing timestamp comparison in `assess` stays as a second condition (rows written before this change); the store order is the first.
- Memory, PG and Turso answer the same on the conformance suite.

**Never:**
- No change to `ContentEraserPort`/`RetentionTrackerPort` signatures, to the recovery record, to `register_copy`/`attest_inventory`/`confirm_copy_gone` behavior seen by callers other than the invalidation, to migrations or schema, or to server/daemon/CLI composition.
- Do not start 8.33-8.34.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Erase first (PG) | eraser deleted the row, tombstone uncommitted; commit rewrites the reference meanwhile | commit `Conflict`, body absent | n/a |
| Commit first (PG/all) | commit held mid-write of the reference; erase runs | after both: body absent | n/a |
| Late registration | stamp T1 taken, registration paused, `attest` at T2>T1, registration lands, copy marked gone | kind is unattested until a new `attest`; the other kind stays attested | n/a |
| Duplicate label | attested, same label registered again | still attested | n/a |
| Other request/kind | attested, a copy registered for another kind or request | still attested | n/a |

</intent-contract>

## Code Map

- `crates/adapters/src/pg/topic_store.rs` -- `ContentEraserPort::erase` (S5): begin, `SET TRANSACTION ISOLATION LEVEL READ COMMITTED`, `pg_advisory_xact_lock(PG_ADVISORY_LEDGER_NS, PG_ADVISORY_LEDGER_BARRIER)` (as in `commit`, constants from `pg/ledger.rs`) before `inline_answer_receipts`. `RetentionTrackerPort for PgTopicStore`: `register` (INSERT .. ON CONFLICT DO NOTHING, use `rows_affected()`), `attest` (now a transaction), `load` (REPEATABLE READ snapshot) -- add a per-(request,kind) `pg_advisory_xact_lock(hashtextextended(..))` in register and attest; on `rows_affected()==1` delete the `deletion_inventory_attestation` row of (request, kind).
- `crates/adapters/src/turso/commit.rs` -- `RetentionTrackerPort for TursoCommit` (l.~870-1010): `register` looks the row up first (`select_copy`) and, when absent, inserts and deletes the attestation; `load` takes `self.barrier`. `ContentEraserPort::erase` already holds barrier + immediate transaction (control).
- `crates/application/src/testkit/retention_memory.rs` -- `register`: a new key removes `attestations[(request, kind)]`.
- `crates/application/src/ports/retention.rs` -- add `RetentionRecords::attested(kind) -> bool` (the judgment now inline in `deletion_completion.rs::assess`: an attestation of the kind newer than the latest registration of the kind) and document the store-order invalidation on `register`/`attest`.
- `crates/application/src/services/deletion_completion.rs` -- `assess` uses `records.attested(kind)`; `register_copy` doc.
- `crates/application/src/testkit/conformance/persistence/` -- new `store_order.rs` (S7 pause-after-timestamp suite over `h.retention_tracker()`, S5 held-commit-vs-erase over `h.fresh()`, `h.hold_next_commit_at(ContentWrite)`, `h.content_eraser()`), `persistence.rs` (`run_store_order`, report sibling) -- names contain `store_order`.
- `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/adapters/tests/turso_persistence_conformance.rs` -- `store_order_conformance` test per backend (PG `#[ignore]` like its siblings); PG also `pg_store_order_*` two-connection test for the literal S5 order (a second connection holds an uncommitted `content_erasure` row for the reference so the eraser's tombstone insert waits after its DELETE; wait on `pg_stat_activity`/`pg_locks` instead of sleeping).
- Do not change: `crates/application/src/ports/persistence.rs` signatures, `deletion_progress.rs`, CLI/web composition.

## Tasks & Acceptance

Stage rule: Stage 1 (tests only, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: conformance `store_order.rs` + three backend tests + the PG two-connection test -- fail on current code for S5 (PG) and S7 (memory, PG, Turso).
- [ ] Stage 2: PG eraser barrier; per-backend registration invalidation; `attested` helper and `assess`; `load` snapshot.
- [ ] Docs: `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` new 8.32 section; any doc/comment that says validity is judged by timestamps alone.

**Acceptance Criteria:**
- Given an uncommitted erase and a concurrent commit of the same reference on PG, when both finish, then the commit is `Conflict` (or waited) and the read of the reference is absent; the reverse order also leaves it absent.
- Given a registration whose time was taken before an attestation and that lands after it, when its copy is marked gone, then the kind is `InventoryUnattested` until a new attestation, on memory, PG and Turso; a duplicate or other-kind/request registration keeps the statement.

## Implementation Notes

Stage 1 (tests) and Stage 2 (production) were each written by a blocking child `omp -p` (read/edit/write/grep/glob; prompts `/tmp/b832/p-stage1.txt`, `p-stage2.txt`, outputs `stage1.out`, `stage2.out`). The pure helper `RetentionRecords::attested` (the old `assess` comparison moved, no behavior change) was added by the orchestrator before the red run so the tests compile. The orchestrator ran `cargo fmt --all` and fixed move/clone compile errors in the new test code. Red run on the unchanged stores (`RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited):
- memory: `cargo test --no-fail-fast -p ideapot-application --test persistence_conformance store_order` exit 101 (log `/tmp/b832/red-mem.log`): the S7 late-registration assertion fails ("a statement made before a copy landed is not valid after it").
- PG: `cargo test --no-fail-fast -p ideapot-adapters --features pg --test pg_persistence_conformance store_order -- --include-ignored` exit 101 (`red-pg.log`): `pg_store_order_uncommitted_erase_blocks_rewrite` got `Ok(CommitReceipt ..)` instead of `Conflict` (S5 confirmed: body revived after the eraser's delete committed); `store_order_conformance` failed on S7. With the S5 scenario run first (`red-pg2.log`) its held-commit assertion fails: `get` returned `Some("second")`, expected absent (S5 confirmed in the neutral conformance too).
- Turso: `cargo test --no-fail-fast -p ideapot-adapters --features turso --test turso_persistence_conformance store_order` exit 101 (`red-turso.log`): S7 fails at the same assertion.
- S5 on Turso is refuted: the held-commit-vs-erase scenario (run before S7 in `store_order_conformance` by then) passed on the unchanged Turso store (the run reached the S7 assertion), final read absent; Turso serializes on its barrier plus immediate transaction. On memory the first red run (`red-mem.log`) ran S7 first, so S5 was not reached before the fix; the memory eraser and commit are not touched by this change (the diff changes only memory `register`) and the scenario passes there, so S5 is recorded refuted for memory by the state mutex that both take (`commit_memory.rs` `erase`/`commit`), not by a separate red run. Those backends' erasers are unchanged.
Production (Stage 2): PG `erase` takes the ledger barrier (and READ COMMITTED) first; PG `register`/`attest` take a per-(request, kind) advisory lock, a new label's insert deletes that kind's attestation in the same transaction, `load` reads one REPEATABLE READ snapshot; Turso `register` looks the label up first and deletes the attestation on a new label, `load` holds the barrier; memory `register` removes the attestation on a vacant key. The `assess` comparison stays as the second condition (see Design Notes).

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 23 findings — high 0, medium 1, low 18, false 4, maybe-false 0 (blind 8 + edge 7 + verification-gap 2 + its 2 `Other findings` + intent 4 divergences; the intent lens reports no severity, its rows are graded here)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules, context files or session), launched in one message with the step file's prompts; diff `/tmp/b832/diff.patch` (38 kB, plan excluded), outputs `/tmp/b832/rev-*.out`.
- findings:
  - `[false]` `[reject]` blind 1 (commit path's lock not visible): `commit` takes the same `pg_advisory_xact_lock(PG_ADVISORY_LEDGER_NS, PG_ADVISORY_LEDGER_BARRIER)` first (`topic_store.rs` `commit`, unchanged context), and the PG test pins the pairing (red before, green after).
  - `[low]` `[reject]` blind 2 (explicit READ COMMITTED redundant): it mirrors `commit`, whose comment explains why (statements after the barrier must see the commit waited behind); cost is one statement.
  - `[low]` `[reject]` blind 3 / edge 4 (hashed advisory key could collide): a collision only serializes two unrelated (request, kind) pairs briefly, never changes a result; the two-int form would force a 32-bit hash, which collides more.
  - `[false]` `[reject]` blind 4 (Turso `register` takes no barrier): `register`, `mark_gone` and `attest` all take `self.barrier.lock()` before `begin_immediate` (diff context), so `load` under the barrier does see one state.
  - `[low]` `[reject]` blind 5 / gap 2 (no overlap test for the `load` snapshot/barrier): the gap needs a registration and its `mark_gone` to both finish between the two reads of one `load`; a registration alone leaves `CopyRetained` blocking. Defense in depth, no consumer-visible bug demonstrated, and an overlap test needs a second hold seam; noted in deferred-work (c).
  - `[low]` `[reject]` blind 6 / edge 1 (lock-waiter count is database-wide): the fresh test database has only the two tasks under test; both asserts after the waits (`is_finished`, final state) fail rather than pass if a stray waiter ended the wait early, and the red run showed the test fails on the unfixed code.
  - `[low]` `[reject]` blind 7 / edge 3, 7 / gap other 2 (500 ms probe in the shared scenario is wall-clock): the probe only decides whether to await the erase before or after `release`; the asserted outcome (body absent, record present, commit `Ok` or `Conflict`) does not depend on it, and the order-specific assertions live in the PG two-connection test.
  - `[low]` `[reject]` blind 8 (no backfill, equal-timestamp edge, no release note): stale rows older than a later registration are already rejected by the kept timestamp comparison (deferred-work (a)); equality behavior is unchanged; the operator-facing doc line (`inventory-unattested`: "a copy was registered after the statement") still states the rule; the deferred-work 8.32 section is the note.
  - `[false]` `[reject]` edge 2 (raw connection left open on a panic hangs `finish`): the detached `PgConnection` is dropped on unwind, which closes its session and releases its transaction and locks.
  - `[low]` `[reject]` edge 5 (no lock timeout on the erase's barrier wait): `commit` and the other barrier takers wait the same way; a timeout is new behavior.
  - `[low]` `[reject]` edge 6 (`attested` alone is not the S7 guarantee for a third tracker implementation or old rows): the guarantee is the store's invalidation, documented on `register`; old rows are covered by the kept comparison.
  - `[medium]` `[patch]` gap 1 (PG `register` and `attest` never overlapped; removing `lock_inventory` keeps every test green — verified true): `pg_store_order_registration_blocks_attestation` holds a registration after its delete (statement trigger waiting on a lock held by a second session), starts an attest, requires the attest to wait, then requires its row to stand after both commit. Mutation check: with the lock removed from `attest` the test fails ("2 backend(s) must wait on a lock").
  - `[low]` `[reject]` gap other 1 (PG tests are `#[ignore]`): same pattern as every sibling in the file; the plan's command passes `--include-ignored`.
  - `[low]` `[patch]` intent 1 (item 3 is observed through `RetentionRecords::attested`, not the `InventoryUnattested` blocker `assess` raises): `store_order_a_late_registration_ends_the_statement_it_was_stamped_before` in `deletion_completion.rs` registers a copy stamped before the statement, marks it gone and requires `assess` to list exactly `InventoryUnattested { kind: Backup }`, then none after a new `attest`; mutation check (memory store without the removal) fails it.
  - `[low]` `[reject]` intent 2 (the reverse order is accepted as `Ok | Conflict`, not asserted separately): the shared scenario asserts the final state (absent, record present) for either order and the PG test pins erase-first; the commit-first order is what the red run of the shared scenario fell on.
  - `[low]` `[reject]` intent 3 (the PG literal-order test holds a tombstone row, not an uncommitted rewrite): the eraser's own DELETE is uncommitted while it waits on that row and the rewrite is held behind it, which is the finding's order; the production eraser and commit both run.
  - `[false]` `[reject]` intent 4 (no record of a pre-fix run): `## Implementation Notes` records each red run, its command, exit code and log.

## Design Notes

A timestamp taken before a write cannot order that write against another one; only the store can. Invalidating on insertion makes "statement valid" mean "no new label registered since", which is the property the operator's statement gives. The per-(request,kind) advisory lock closes the PG window where a registration's uncommitted insert is invisible to a concurrent attest.

## Auto Run Result

**Status:** done. **Follow-up review recommended:** false (one medium entry patched, no high). Patched entries by verdict: medium 1, low 1.

**Summary.** PG's content eraser takes the ledger barrier before it deletes, so an erase and a commit of one reference are serialized (erase first: the commit is `Conflict`; commit first: the erase waits, then removes the body). Memory, PG and Turso invalidate a request's inventory statement of a kind in the same atomic step as the first insertion of a new (request, kind, label); duplicates, other kinds/requests, `mark_gone` and a second `attest` leave it. PG serializes `register`/`attest` per (request, kind) with an advisory lock, `load` reads one snapshot (PG REPEATABLE READ, Turso under the barrier). `RetentionRecords::attested` carries the judgment `assess` makes; its time comparison stays for older rows.

**Findings.** S5 confirmed and fixed on PG (red: `Ok` instead of `Conflict`, body readable beside its tombstone); S5 refuted on Turso (the held-commit-vs-erase scenario passed on the unfixed store; barrier plus immediate transaction) and on memory (the scenario passes; the memory eraser and commit both take the state mutex and this change touches neither; no separate red run reached it, see Implementation Notes). S7/DEL-07 confirmed and fixed on memory, PG and Turso (red: late-registered copy leaves the old statement valid).

**Files changed.**
- `crates/adapters/src/pg/topic_store.rs` -- eraser barrier; per-(request, kind) lock, invalidation, attest transaction, snapshot `load`.
- `crates/adapters/src/turso/commit.rs` -- `register` invalidation on a new label, `load` under the barrier.
- `crates/application/src/testkit/retention_memory.rs` -- invalidation on a vacant key.
- `crates/application/src/ports/retention.rs`, `crates/application/src/services/deletion_completion.rs` -- `RetentionRecords::attested`, `assess` uses it, docs.
- Tests: `crates/application/src/testkit/conformance/persistence/store_order.rs` (+ `persistence.rs` registration), `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/pg_persistence_conformance.rs` (conformance, uncommitted-erase, registration-vs-attestation), `crates/adapters/tests/turso_persistence_conformance.rs`, `crates/application/tests/deletion_completion.rs`.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.32 section.

**Review.** Four lenses, 23 findings: patched 2 entries (gap 1 medium: PG register/attest overlap test; intent 1 low: assess-level test), none deferred, 4 false, 17 low rejected with reasons in the log.

**Verification** (orchestrator, `RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited; logs in `/tmp/b832`):
- red (unfixed stores): memory `cargo test --no-fail-fast -p ideapot-application --test persistence_conformance store_order` exit 101; PG `cargo test --no-fail-fast -p ideapot-adapters --features pg --test pg_persistence_conformance store_order -- --include-ignored` exit 101 (twice, incl. S5 first); Turso `cargo test --no-fail-fast -p ideapot-adapters --features turso --test turso_persistence_conformance store_order` exit 101.
- green after the fix and patches: the same three commands (without `--no-fail-fast`) exit 0 (memory 1 passed; PG 3 passed; Turso 1 passed); `cargo test -p ideapot-application --test deletion_completion --test deletion_progress --test blob_binding` exit 0 (15 / 21 / 9 passed); earlier full `pg_persistence_conformance -- --include-ignored` exit 0 (10 passed), full `turso_persistence_conformance` exit 0 (18 passed), `cargo test -p ideapot-cli --test workbench_deletion_removal` exit 0 (23 passed); `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0.
- mutation checks (temporary, reverted): memory store without the removal fails the assess-level test; PG `attest` without the lock fails the registration-vs-attestation test.
- `cargo xtask verify` exit 0 (139 s, log `/tmp/b832/xtask.log`, run on the final tree with this plan `done`; the `panicked` line in its log is the intended constitution self-check). `tickets.py status epic-audit-and-deletion`: no `problems`, ticket 32 `done`.
- Not run: compose e2e (no e2e spec, runtime wiring or composition changed).

**Residual risk.** PG erase now waits unboundedly behind a stalled commit, as commits do behind each other. Statement rows written before this change are not cleaned up (the kept time comparison covers them). The `load` snapshot/barrier has no overlap test. `erase` and `register`/`attest` hold a PG transaction while waiting on advisory locks, so a pool of connections small enough to be exhausted by waiters could delay them.

## Verification

**Commands:**
- `cargo test -p ideapot-application --test persistence_conformance store_order` -- expected: pass
- `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance store_order -- --include-ignored` -- expected: pass
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance store_order` -- expected: pass
- `cargo xtask verify` -- expected: exit 0
