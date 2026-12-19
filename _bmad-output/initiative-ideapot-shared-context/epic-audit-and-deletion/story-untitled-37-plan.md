---
title: '8.37 서버와 데몬은 원장에 연결된 저장소에서만 첨부 제거를 확인한다'
type: 'bugfix'
ticket: '37'
created: '2026-12-19'
status: 'done'
baseline_revision: 'd56ff1426548607cff69889d9cb4e700cce29b7a'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-30-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** The server's removal pass (first removal after a request, "check again", progress read; `DeletionRuntime.blobs` in `crates/server/src/main.rs`) and the daemon's reclaim of expired upload reservations (`reclaim_expired`) take "key absent" from whatever blob store they are configured with. 8.30 gates only the operator CLI and the restore. A server pointed at an empty or another installation's store therefore judges `blobs=removed` and shows the requester a completed deletion while the original still sits in the ledger's real store; the daemon marks a reservation `Reclaimed` after an idempotent delete against the wrong store.

**Approach:** Wrap the stores the server's deletion runtime and the daemon use in `BoundBlobEraser`, reading the ledger's binding live on each verdict (a running process sees an operator's later `deletion-store bind`). The daemon additionally proves the key absent (`confirm_key_unretained`) after its delete and finishes the reclaim only when that proof holds. Reads, writes and removals of attachments elsewhere stay on the plain store.

## Boundaries & Constraints

**Always:**
- A verdict of "key absent / no version history" in the server's removal and progress judgment and in the daemon's reclaim counts only when the marker read from that store in the same call equals the ledger's id; unbound ledger, missing/other/unreadable marker is the 8.30 `Storage` (unconfirmed) verdict: the server answers `removing` + `BlobsNotRemoved` (no completion), the daemon leaves the reservation `Reclaiming` (reported failed, retried next pass).
- No marker or binding is created or changed by a judgment, a pass or a start.
- Existing installations: ordinary requests (uploads, reads, text removal) proceed unbound; only file-removal confirmation and reservation reclaim wait until the operator binds with `deletion-store bind --confirm-original-store`; after that the next judgment/pass succeeds without a restart.
- Right store + the other completion conditions met: the server marks completion; the daemon finishes the reclaim.
- No new wire value; existing stage and reasons only.

**Never:**
- No change to `BlobStorePort::put/get/delete` of the attachment API (`AppState.blob_store` stays the plain store), the CLI behavior, the 8.30 bind rules, wire types, migrations.
- Do not start another ticket.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Wrong empty store (server) | ledger bound to A (original in A); server's store B without marker; other conditions met | first removal, check again and progress all say `removing` + `BlobsNotRemoved`; A still has the original; B gains no marker | n/a |
| Foreign marker (server) | B marked with another id | same | n/a |
| Unbound ledger (server) | no binding | same; text removal and other requests still work | n/a |
| Right store (server) | server store is A | removal done, `Confirmed` once other conditions met | n/a |
| Bind after start | server running unbound, operator binds | next check again says confirmed without restart | n/a |
| Daemon wrong store | expired reservation, original in A, daemon store B (empty / foreign marker / unbound) | row stays `Reclaiming`, reported failed, `--once` exits non-zero; A keeps the object | retry next pass |
| Daemon right store | daemon store A, bound | object deleted, row `Reclaimed` | n/a |

</intent-contract>

## Code Map

- `crates/application/src/services/blob_binding.rs` -- `BoundBlobEraser` holds a fixed `Option<Uuid>` (CLI). Add a live source: `BoundBlobEraser::live(inner, Arc<dyn RetentionTrackerPort>)` whose `state()` reads `retention.blob_store_binding()` on each call (a read error counts as no binding, like the CLI's collapse). Keep `new` and every CLI caller unchanged. Export unchanged names from `lib.rs`.
- `crates/application/src/services/attachments.rs` -- `reclaim_expired(content, blobs: &dyn BlobStorePort, ..)`: take `&dyn BlobEraserPort`; after `delete`, `confirm_key_unretained(&key)`; a failure keeps the row `Reclaiming` (`report.failed`). Callers: `crates/daemon/src/main.rs`, `crates/application/src/testkit/conformance/attachment_lifecycle.rs` (+ its backends' harness types) -- migrate them.
- `crates/daemon/src/main.rs` -- `open_content` also yields the retention port (`PgTopicStore` and `TursoCommit` implement both `ContentStorePort` and `RetentionTrackerPort`); the blob store becomes `blob_identity_store_from_env()` wrapped by `BoundBlobEraser::live`; update the module doc and the usage text only if they name the store.
- `crates/server/src/main.rs` (l.~239, ~321) -- build `blob_identity_store_from_env()`; `blob_store` (AppState) stays the plain upcast; `DeletionRuntime.blobs` becomes `BoundBlobEraser::live(identity, composition.retention.clone())`. `crates/adapters/src/blob_backend.rs`: drop `blob_eraser_from_env` and fix its doc comment if nothing else uses it (check with grep).
- Tests (`server_blob_binding` in the name so `cargo test -p ideapot-server -p ideapot-daemon server_blob_binding` runs them): `crates/server/tests/server_blob_binding.rs` (in-process like `material_deletion_progress_access.rs`: real `submit_workbench`/`read_workbench_deletion_progress`/`retry_workbench_deletion`, file material registered with its original in store A via events like `deletion_completion.rs`' `register`/`pdf`, ledger bound to A with `bind_blob_store`, both inventories attested through `attest_inventory` on A, `MemoryRetention` as the tracker; the server's store is B (empty), B with another id's marker, unbound ledger; a switchable store double is allowed so one process, which owns one global `DeletionRuntime`, can run all cases); `crates/daemon/tests/server_blob_binding.rs` (process test of the `--once` binary: Turso ledger, expired reservation, local blob dirs A and B; test names start `server_blob_binding_`); unit scenario in `crates/application/tests/blob_binding.rs` for `live` (binding appears after creation) and for `reclaim_expired`.
- Docs: `docs/pilot-operations.md` (the `Connecting the blob store (8.30)` section l.~806-830 and the `blobs-not-removed` row l.~755: server and daemon now gated; upgrade step before relying on file deletion/reclaim; unbound daemon leaves reservations `Reclaiming`), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (new `8.37` section; fix the 8.30 "알아 둘 것 (a)" and the quoted lines that say the server/daemon are unchanged, 8.19 note if it claims it).
- Do not change: CLI crates, `blob_erasure.rs` flow, wire, migrations.

## Tasks & Acceptance

Stage rule: Stage 1 only (tests, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test.

**Execution:**
- [ ] Stage 1: `crates/server/tests/server_blob_binding.rs`, `crates/daemon/tests/server_blob_binding.rs` -- failing-first reproduction against today's composition (server test composes `DeletionRuntime.blobs` as `main.rs` does today: the configured store plain; daemon test runs the unchanged binary) -- the request completes / the reservation is reclaimed through the wrong store.
- [ ] Stage 2: application (`live`, `reclaim_expired`), daemon, server composition, test helper switch to production composition.
- [ ] Stage 2: right-store and bind-after-start controls, application tests, docs, deferred-work.

**Acceptance Criteria:**
- Given an original in A and a server configured with an empty or foreign store, when the requester's removal, "check again" and progress run, then they report `removing` with `BlobsNotRemoved`, never completion, and A keeps the original.
- Given the same wrong store for the daemon, when an expired reservation is reclaimed, then it stays `Reclaiming` and the pass reports it failed; with the right bound store the same key is reclaimed.
- Given an unbound existing installation, when ordinary requests run, they succeed; after the operator binds, the next judgment confirms removal with no restart.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob; prompt `/tmp/b837/p-stage1.txt`, output `/tmp/b837/stage1.out`): the two `server_blob_binding` test files, composing today's way (the configured store plain). The orchestrator ran `cargo fmt --all` and the red run on the unchanged production code (`RUST_LOG=warn RUST_BACKTRACE=0`, log `/tmp/b837/red.log`): `cargo test --no-fail-fast -p ideapot-server --test server_blob_binding` exit 101, 1 passed / 3 failed; `cargo test --no-fail-fast -p ideapot-daemon --test server_blob_binding` exit 101, 1 passed / 3 failed. The failures are observed behavior, not a missing symbol: for the server the wrong-store and unbound cases read `Remaining [InventoryUnattested]` where `Removing [BlobsNotRemoved, InventoryUnattested]` is expected (the original is only in A, yet blobs are judged removed); for the daemon the pass through the wrong store prints `reclaimed=1 failed=0` and exits 0. The two controls (the ledger's own store) pass on the old code. A first attempt of the same command without `--test` compiled every server test target and hit the 3000 s limit; the later runs name the targets.

Stage 2 was written by one blocking child `omp -p` (prompt `/tmp/b837/p-stage2.txt`): `BoundBlobEraser::live`, `reclaim_expired` taking `&dyn BlobEraserPort` with the post-delete `confirm_key_unretained`, daemon and server composition, removal of `blob_eraser_from_env`, conformance harness types, three application tests, docs, deferred-work. A review patch (prompt `/tmp/b837/p-patch.txt`) moved the server's wiring line into `ideapot_server::deletion_blob_eraser`, which `main.rs` and the server test both call.

Decisions: the binding is read live (a long-running server or daemon sees an operator's bind without a restart); a ledger read error counts as unbound, like the CLI; `AppState.blob_store` and the daemon's `delete` stay ungated (only proofs of absence are gated); an unbound installation keeps ordinary requests and leaves file removal unconfirmed and reservations `Reclaiming` until `deletion-store bind --confirm-original-store`. No e2e spec changed: `deletion-audit-flow.spec.ts` already binds first and no other spec registers a file original.

Pre-existing, not touched: `cargo test -p ideapot-application --test deletion_connectors what_happens_at_the_source_after_the_request_neither_lifts_nor_adds_to_it` fails (`NotFound` at `deletion_connectors.rs:283`) on the unchanged baseline too (checked in a detached worktree at HEAD with a run-owned target dir).

## Plan Change Log

## Review Triage Log

### 2026-12-19 — Review pass
- verdicts: 30 findings — high 0, medium 1, low 20, false 3, maybe-false 0 (the verification-gap lens filed 1 gap and 2 other findings, the intent lens filed 8 divergences, graded here; the edge lens filed 8, the blind lens 11)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob, no skills or rules), diff `/tmp/b837/diff.patch`, outputs `/tmp/b837/rev-*.out`. The first launch read an empty diff (a pathspec error); it was discarded and all four were rerun on the real diff.
- findings:
  - `[medium]` `[patch]` gap 1 / blind 6 / intent R1 divergence (the server's wiring line in `main.rs` is a line no test reaches; the test's `composed_blobs` was a copy, so reverting `main.rs` leaves every test green): `ideapot_server::deletion_blob_eraser` is the one composition; `main.rs` and `composed_blobs` both call it (tests re-run green).
  - `[low]` `[patch]` blind 1 / gap other 1 / edge 8 / intent (the 8.37 `검증 상태` line read `(orchestrator fills)`): filled from this run's commands (see Auto Run Result).
  - `[low]` `[reject]` blind 2 / edge 1 / intent R6 (a ledger read error folds into "unbound" with no log): the same collapse the CLI's `status` and `attest` use; the verdict is the safe one either way (nothing confirmed), and the next judgment re-reads; a log line or a new state adds a public surface for an outage the operator sees elsewhere (the database is the app's own).
  - `[low]` `[reject]` blind 3 / edge 6 (the ledger binding is read on every verdict, once more than needed, and a bind between two reads could mix states): one primary-key row per verdict (the daemon's batch is bounded by `cleanup_batch_size`); the binding never changes once set, so two reads can only differ unbound→bound, and either result is a safe verdict.
  - `[low]` `[reject]` blind 4 / blind 5 (the daemon's failure line does not tell the operator to bind; no monitoring of stuck `Reclaiming` rows): the line carries the 8.30 reason text (`the blob store is not bound to this ledger`) and the runbook names `deletion-store check`/`bind` as the upgrade step; a metric is new product surface outside the ticket.
  - `[low]` `[reject]` blind 7 / gap other 2 / intent (the daemon process test covers Turso only; the PG branch of `open_content` and S3 `confirm_key_unretained` have no process test): the PG branch only upcasts the same `PgTopicStore` that implements both ports (compile-checked); `PgTopicStore::blob_store_binding` is covered by 8.30's PG conformance and `pg_recovery_replay`; the S3 proof is covered by 8.16/8.31 tests.
  - `[low]` `[reject]` blind 8 (the daemon test file shares the server test's name): the ticket fixes the filter `server_blob_binding`; the test functions are named `server_blob_binding_*` / `server_blob_binding_daemon_*` and the files live in different packages.
  - `[low]` `[reject]` blind 9 (no test for a ledger read failing inside the server or daemon pass): the application's `FlakyLedger` case pins the `live` fold; the server and daemon consume the same decorator.
  - `[low]` `[reject]` blind 10 (the daemon's pass-through `delete` is claimed harmless on S3 but not tested): the daemon already deleted from its configured store before this change; the claim in the runbook is that the delete is not the proof, which the application test `reclaim_through_a_store_the_ledger_is_not_bound_to_leaves_the_row_reclaiming` pins.
  - `[low]` `[reject]` blind 11 (the deferred-work lines are long and its 8.37 note on e2e is cut in the viewer): the section follows the neighbouring sections' style; the full text is in the file.
  - `[low]` `[reject]` edge 2 (a daemon started against a Turso ledger without migration 0012 reads the binding as an error and reports every row failed): the server owns the migrations and runs first in the compose order; the failure is the safe side and the next pass re-reads.
  - `[low]` `[reject]` edge 3 (a late upload `put` between the absence proof and `finish_reclaim` could leave an object under a `Reclaimed` row): pre-existing ordering (delete then finish) and the reservation is already claimed `Reclaiming`, so the write guard refuses a put on it; this change adds a read between the two, not a new window.
  - `[low]` `[reject]` edge 4 (the daemon sends `delete` to a store the ledger is not bound to before the proof): the daemon already deleted from its configured store before this change; `delete` is idempotent and keyed by the UUID of an own reservation, and gating writes is excluded by the 8.30 rule and this plan's boundaries.
  - `[low]` `[reject]` edge 5 (an unbound installation lists every expired key as failed on each pass, and `--once` exits 1 forever): the documented, intended state of an unconnected installation (the ticket: the daemon does not treat the reservation as reclaimed); it ends at the one bind command.
  - `[low]` `[reject]` edge 7 (the server's plain `blob_store` and the gated eraser are built independently from one identity store): the plain store is the attachment API's by design; there is one identity Arc and no second source of truth.
  - `[false]` `[reject]` intent divergence 3, red evidence ("before the product change `BoundBlobEraser::live` did not exist, so the test fails to compile instead of showing `blobs=removed`"): Stage 1 composed the runtime as `main.rs` did then (the plain store) and used no new symbol; the red run observed `Remaining [InventoryUnattested]` for a request whose file sat only in A (recorded above, `/tmp/b837/red.log`).
  - `[false]` `[reject]` intent (the `server` feature gate may keep the filter from running the server tests): the default feature is `server`; the filter ran 4 server and 4 daemon tests.
  - `[false]` `[reject]` intent (the application tests are not named `server_blob_binding`): they are the unit scenarios and run under `cargo test -p ideapot-application --test blob_binding` (plan Verification).
  - `[low]` `[reject]` intent R4/R5 readings (scope of "server" and of the daemon's delete): descriptive; the implemented readings (deletion pass gated, attachment API plain; proof after the delete) are the ones the ticket's points 2 and 3 state.
  - `[low]` `[reject]` intent (docs claim of "no restart" is exercised by two `--once` runs and an in-process bind, not a long-running process): the server test binds while one runtime lives and checks the next "check again"; the live read is a function of the decorator, covered by `a_live_binding_counts_from_the_verdict_after_the_ledger_is_bound`.

## Auto Run Result

**Status:** done. **Follow-up review recommended:** false (one medium patched, no high).

**Summary.** The server's deletion runtime and the daemon's reservation reclaim no longer take "key absent" from the store they are configured with. `BoundBlobEraser::live` (new) reads the ledger's binding on every verdict and accepts a proof of absence only when the store's marker, read in the same call, equals it. The server builds `DeletionRuntime.blobs` through `ideapot_server::deletion_blob_eraser` (first removal, "check again" and progress read all go through it; the attachment API keeps the plain store). The daemon wraps its store the same way, and `reclaim_expired` (now taking `&dyn BlobEraserPort`) proves the key absent after `delete` before it finishes the reclaim; a failed proof leaves the row `Reclaiming` and reports it failed. Unbound installations keep ordinary requests; file removal stays unconfirmed and reservations stay `Reclaiming` until the operator binds, and a running process sees the bind on its next verdict.

**Findings.** Reproduced on the unchanged code (red run in Implementation Notes, not refuted). Pre-existing, unrelated failure found and left alone: `deletion_connectors::what_happens_at_the_source_after_the_request_neither_lifts_nor_adds_to_it` fails on the baseline too.

**Files changed.**
- `crates/application/src/services/blob_binding.rs` -- `BoundBlobEraser::live` (live ledger binding).
- `crates/application/src/services/attachments.rs`, `src/testkit/conformance/attachment_lifecycle.rs` -- `reclaim_expired` proves absence after delete; harness types.
- `crates/daemon/src/main.rs` -- retention port from the opened backend, store wrapped live.
- `crates/server/src/lib.rs`, `src/main.rs` -- `deletion_blob_eraser`, composition of the deletion runtime.
- `crates/adapters/src/blob_backend.rs` -- `blob_eraser_from_env` removed (no callers left).
- Tests: `crates/server/tests/server_blob_binding.rs`, `crates/daemon/tests/server_blob_binding.rs`, `crates/application/tests/blob_binding.rs`.
- `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- runbook and the 8.37 record, `정정(8.37)` notes on 8.30.

**Review.** Four lenses, 30 findings: patched 2 (medium: shared server composition function so a test reaches the wiring line; low: verification record), rejected 28 with reasons in the log above (3 false).

**Verification** (`RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` inherited, logs in `/tmp/b837`):
- red on the unchanged code: server exit 101 (1 passed / 3 failed), daemon exit 101 (1 passed / 3 failed).
- `cargo test --no-fail-fast -p ideapot-server --test server_blob_binding` exit 0 (4 passed); `cargo test --no-fail-fast -p ideapot-daemon --test server_blob_binding` exit 0 (4 passed); `cargo test --no-fail-fast -p ideapot-application --test blob_binding` exit 0 (18 passed, 3 new); `cargo test --no-fail-fast -p ideapot-cli --test workbench_deletion_removal blob_binding` exit 0 (16 passed).
- `cargo test --no-fail-fast -p ideapot-application` exit 101 only for the pre-existing `deletion_connectors` failure above (every other target passed).
- `cargo clippy --workspace --all-targets -- -D warnings` exit 0. `cargo xtask conformance` exit 0 (all 3 backends passed; normalized transcripts identical).
- `cargo xtask verify` exit 0 (33 s, log `/tmp/b837/verify2.log`, with the plan record hygiene check passing on this plan); the first run (exit 1, `/tmp/b837/verify.log`) failed only `Plan record hygiene` because this section was still empty. `tickets.py status epic-audit-and-deletion` reports no problems.

**Residual risk.** An existing installation that has not run `deletion-store bind --confirm-original-store` shows file removals as unconfirmed and its expired upload reservations stay `Reclaiming` (storage is not released) until it does; the runbook names the step. A ledger read error is treated as unbound, so a database outage reads as unconfirmed. The server's wiring is one call to `deletion_blob_eraser`, covered in-process; no process test runs the server binary against two stores.

## Design Notes

The binding is read live because a server/daemon is long-lived while the operator binds an existing installation afterwards (8.30's upgrade step). The daemon needs the explicit post-delete absence proof because its delete is idempotent: success of `delete` says nothing about which store held the object.

## Verification

**Commands:**
- `cargo test -p ideapot-server --test server_blob_binding` ; `cargo test -p ideapot-daemon --test server_blob_binding` (what the filter `server_blob_binding` selects; a bare `-p ... server_blob_binding` compiles every server test target) -- expected: pass (counts recorded, red on the unchanged code)
- `cargo test -p ideapot-application --test blob_binding` ; `cargo test -p ideapot-cli --test workbench_deletion_removal blob_binding` -- expected: pass
- `cargo xtask verify` -- expected: exit 0
