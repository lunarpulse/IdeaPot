---
title: '8.27 예약 업로드가 뒤늦게 첨부를 되살릴 수 없을 때만 삭제를 확인한다'
type: 'bugfix'
ticket: '27'
created: '2026-12-18'
status: 'done'
baseline_revision: '8d09273bf4d9d04be852380883c4fc651650d93c'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-26-plan.md'
warnings: []
deferred:
  - summary: >-
      Turso `ProcessLocal` command locking (in-memory and conformance mode) cannot see an upload write held by another process, so a removal pass in a second process would read the write guard as free.
    evidence: |-
      `turso/commit.rs` `CommandLocking::ProcessLocal` keeps the guard map in the process; the product runtime uses PG advisory locks or the shared-file locking of `TursoCommit::new_dev`, which are cross-process. Only the conformance and in-memory harnesses use `ProcessLocal`, with one process.
    location: >-
      crates/adapters/src/turso/commit.rs:CommandLocking::ProcessLocal
    severity: low
---

<intent-contract>

## Intent

**Problem:** A revision upload reserves its key under the material's deletion guard, releases the guard, and only then puts the bytes (`store_revision_attachment`). Deletion treats `expires_at_micros <= now` as "the write ended" (`RemovalTargets::with_reserved_uploads` -> `ReservedUpload.write_ended`), but expiry only ends the right to commit the revision. With a short valid TTL a paused put can still be outstanding when deletion deletes the key, reads it absent, passes the expiry check and reports `confirmed`; the put then recreates the bytes (S3, DEL-04).

**Approach:** Serialize publication with the deletion check. The revision put holds a per-key upload-write guard for its whole put, only starts while the reservation is still `Reserved`, and after the put re-reads the reservation: a reservation the deletion request (or cleanup) moved to `Reclaiming` or `Reclaimed` makes the writer delete its own bytes and answer `NotRevisable`. An upload is `write_ended` only when its reservation is expired, no longer `Reserved` (so no writer can start) and the key's write guard can be taken (no put is outstanding); a held guard keeps it `RetentionUnverified`.

## Boundaries & Constraints

**Always:**
- Expiry stays a necessary condition of `write_ended`; it is no longer sufficient. A reservation that is still `Reserved` is never `write_ended`.
- The write guard is the existing `CommitPort::acquire_command_guard` (PG advisory lock, Turso process/file lock, memory mutex): it dies with the writing process, so a crashed writer never blocks a deletion forever and a restarted process cannot publish into a reservation that the durable `Reclaiming` state already fences.
- A revision that loses the race is refused with the one answer deletion already gives (`RevisionUploadError::NotRevisable`), its bytes are deleted by the writer, and nothing is committed (the reservation is `Reclaiming`, so the revision commit is refused as before). An unrelated reservation's file and state are untouched.
- A guard wait that cannot be told apart from an outstanding write (timeout, guard error) is "not ended": the upload stays `RetentionUnverified`, never `Removed`.

**Never:**
- No schema, migration, port method or wire change. No change to registration or untargeted uploads (`store_attachment`), the daemon `reclaim_expired`, the ledger events, or the confirm/read-back of ledger blobs.
- Do not start 8.28-8.34. No fix for a finding that does not reproduce: record it refuted with the observed write order and final stored state.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Paused put, TTL passed, deletion requested | revision upload paused inside `put`; request commits; clock beyond expiry; pass | upload `Unconfirmed(RetentionUnverified)`; request not removed | none |
| Put released after the request | the same upload continues | writer deletes its bytes, upload answers `NotRevisable`, key reads `Missing`; next pass `Removed`; revision commit stays refused | delete failure -> `Store(Blob)`, the pass finds and erases the key |
| Writer died with the put outstanding | upload future dropped while paused; clock beyond expiry | guard released with the writer; pass `Removed` | none |
| Unrelated reservation | reserved for another material | bytes and `Reserved` state untouched | none |
| Unexpired / unfenced reservation | expiry not reached or state `Reserved` | `RetentionUnverified` as before | none |

</intent-contract>

## Code Map

- `crates/application/src/services/attachments.rs` -- `store_revision_attachment` (reserves under the deletion guard, then `put_upload`), `store_attachment` (leave as is). Add `pub(crate) fn upload_write_guard_key(BlobKey) -> IdempotencyKey` (nil principal, command type `AttachmentUploadWrite`, key = blob key), and a revision-only publication step: acquire the key guard, require `reservation(&key)` = `Reserved`, put, re-read, delete + `NotRevisable` unless still `Reserved`. `deletion_guard_key` lives in `material_deletion.rs`.
- `crates/application/src/services/deletion_targets.rs` -- `ReservedUpload.write_ended`, `with_reserved_uploads(content, now_micros)` (~line 415): add the `commit: &dyn CommitPort` parameter and the guard probe (bounded `tokio::time::timeout`, guard dropped at once); update docs.
- `crates/application/src/services/blob_erasure.rs` -- module doc and `erase_blobs`/`upload_read_removed` comments on `write_ended`.
- Callers of `with_reserved_uploads`: `services/deletion_progress.rs:225`, `services/deletion_completion.rs:265`, `recovery_erasure.rs:146` (use `ports.replay.commit`), tests `crates/application/tests/{deletion_blobs.rs,revision_upload.rs}` and `crates/adapters/tests/s3_blob_store.rs:1036`.
- Tests: `crates/application/tests/deletion_blobs.rs` (`World`, `Faulty`, `UploadCase`, `erase_blobs`); `revision_upload.rs` shows the real `store_revision_attachment` ports (`AttachmentLifecycle::parse`, `FakeId::new(900, 9000)`).
- Docs/records: grep `docs/` and `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.17 sections) for "만료"/expiry-as-write-end claims; add the 8.27 section to deferred-work.md.
- Do not change: adapters (`pg`, `turso`), `reclaim_expired`, wire, migrations, scripts.

## Tasks & Acceptance

Stage rule: do **Stage 1 only** (tests, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: `crates/application/tests/deletion_blobs.rs` -- tests whose names start `outstanding_put_`: a gated blob store (a `BlobStorePort`+`BlobEraserPort` wrapper over `Faulty` whose `put` for the watched key reports "started" and waits for a release); a real `store_revision_attachment` for a registered text material (TTL 2 s, `FakeClock`), driven together with a controller by `tokio::join!`/`select!`. (1) paused put -> request deletion -> clock beyond TTL -> `with_reserved_uploads` + `erase_blobs`: not removed, upload `RetentionUnverified`; release the put: upload is `NotRevisable`, reservation not `Reserved`, key reads `Missing`; next pass `Removed`; an unrelated material's reservation and file are untouched. (2) writer dropped while paused: the pass after expiry is `Removed`. Only the current `with_reserved_uploads(content, now)` signature.
- [ ] Stage 2: `attachments.rs`, `deletion_targets.rs`, `blob_erasure.rs`, the three callers and the three test call sites -- implement the fence as in the Code Map.
- [ ] Stage 2: docs/`deferred-work.md` -- fix claims that the reservation expiry proves the write ended; add the 8.27 section.

**Acceptance Criteria:**
- Given a revision upload paused inside the blob `put`, a deletion request and a clock beyond the TTL, when the final pass runs, then the upload is not `Removed`, and once the put is released it is refused (`NotRevisable`), its late bytes are removed and proven absent, and the next pass confirms.
- Given the writer is gone (its future dropped), when the reservation has expired, then the pass confirms; an unrelated reservation and file stay.
- Given a finding that does not reproduce, then no production change is made for it and the plan records the write order and final stored state.
- `cargo test -p ideapot-application --test deletion_blobs outstanding_put` passes and fails (1) on the pre-change code; `cargo xtask verify` exits 0.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob). The orchestrator ran `cargo fmt --all`, then the red run (`RUST_LOG=warn`, log `/tmp/b827/red-1.log`, production code unchanged): `cargo test -p ideapot-application --test deletion_blobs outstanding_put` exit 101: 1 passed (the dead-writer guard test), 1 failed at the paused pass: with the real `store_revision_attachment` paused inside `put`, the request committed and the clock past the 2 s TTL, the final pass reports the upload `Removed` (left `[(key, Removed)]`, right `Unconfirmed(RetentionUnverified)`) while the write is still outstanding. S3 and DEL-04 reproduce through the real upload path.

Stage 2 constants: the guard probe waits at most 200 ms (`WRITE_GUARD_WAIT`, in `deletion_targets.rs`).

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 29 findings (blind 10, edge 8, verification-gap 5 incl. 2 other, intent-alignment 6) in 21 rows (a row groups findings of one root cause) — high 0, medium 3 rows, low 13 rows, false 5 rows, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, context-free; prompts verbatim from the step file, outputs `/tmp/b827/rev-*.out`), launched in one message; `/tmp/b827/diff.patch` held the tracked diff (the plan, the claims file, was not in it).
- findings:
  - `[medium]` `[patch]` verification-gap 1: nothing pinned "no put starts once the request committed"; deleting the pre-put `reservation_is_open` still passed every test because the post-put re-read cleaned up — new test `outstanding_put_is_never_started_once_the_request_committed` (the test holds the key guard, the request commits, the guard is released: `NotRevisable`, `puts == 0`, key `Missing`); mutation check (pre-put check skipped) now fails it.
  - `[medium]` `[patch]` verification-gap 2: no test judged an expired reservation that is still `Reserved` — new test `outstanding_put_expired_reservation_that_is_still_reserved_is_not_ended`; mutation check (`state != Reserved` dropped) fails it.
  - `[medium]` `[patch]` blind 1 / edge claim / verification-gap 3 / intent (PG, Turso not exercised): the probe drops a timed-out `acquire_command_guard` and was only run on the memory port — the cancellation of a waiting acquire on PG (the guard session closes on drop, per its own comment) and Turso (`try_lock` polling, file closed on drop) leaves no lock behind by construction; now pinned on all three backends by a conformance scenario in `attachment_lifecycle::run` (`upload_write_guard`: held -> probe false after the 200 ms timeout, dropped -> probe true, twice), part of `persistence_conformance` for memory, Turso and PostgreSQL.
  - `[low]` `[patch]` edge 4 / verification-gap other: a failed reservation re-read after the put left the bytes — `publish_revision_upload` now deletes the key best-effort before returning `Unavailable`.
  - `[low]` `[patch]` blind 10: the new operator sentence let "one hour" qualify both conditions and said nothing of a stuck guard or the dead writer's residual — `docs/pilot-operations.md` reworded.
  - `[low]` `[patch]` blind 9 / intent (recorded results): the 8.27 verification bullet held only the pre-fix run — rewritten with the final commands at finalization.
  - `[low]` `[reject]` blind 2 / edge 1 / edge 2 / gap other (sequential 200 ms waits, configurable, concurrent probe): a material has one registrant's few reservations; a probe that misses 200 ms is "not ended" (safe) and the next pass decides again; concurrency or configuration adds code for a case that is slow, not wrong.
  - `[low]` `[reject]` blind 3 / edge 3 / edge 7 (guard held across the whole put pins a PG guard session or a Turso lock file): the guard limit defaults to four times the main pool and revision uploads are human-paced; the Turso fan-out (256 lock files) only matters for the dev runtime and unrelated commands hold their file for a moment. Bounding it needs a separate guard pool or a port change the ticket excludes. Recorded in `deferred-work.md` as a known cost.
  - `[low]` `[reject]` blind 4: the dead writer's already-sent PUT is not in the operator docs — it is: the 8.27 knowledge bullet (b) and the reworded `pilot-operations.md` paragraph state it.
  - `[low]` `[reject]` blind 5 (other missing tests): the writer's failing cleanup `delete` and a failing guard acquire map to `Store(Blob)` / `Unavailable` with no state change, and the deletion pass finds the key (the reservation is `Reclaiming`); the cases need injected faults for two one-line mappings.
  - `[low]` `[reject]` blind 6 (the HTTP contract is untested): `crates/server/src/attachments.rs:215` maps `RevisionUploadError::NotRevisable` to `not_found()` (404), the contract the docs state and `attachment_access` tests pin for the other `NotRevisable` causes.
  - `[low]` `[reject]` blind 7 (`tokio::time::timeout` vs `ClockPort`): the wait is a real-time bound on a real lock, not a domain time; a try-acquire port method needs three adapters and is out of the ticket's scope (no port change).
  - `[low]` `[reject]` blind 8 (read-only checks take a lock): the probe takes and drops the key guard at once; a held guard only keeps the upload "not ended", the answer a read-only check has to give.
  - `[false]` `[reject]` edge 5: the writer's failed delete leaves bytes nobody names — the reservation is `Reclaiming` (that is why the post-put check fired) so `reserved_uploads` lists the key until `Reclaimed`, and the daemon claims `Reclaiming` rows first and deletes them.
  - `[low]` `[defer]` edge 6 / edge claim (Turso `ProcessLocal` locking is invisible across processes): the product runtime uses PG or the shared-file locking (`new_dev`); `ProcessLocal` is the conformance/in-memory mode with one process. Recorded in `deferred-work.md`.
  - `[false]` `[reject]` blind 8b / `with_reserved_uploads` takes the same store twice: the two ports are different roles (`ContentEraserPort`, `CommitPort`); every production caller passes ports from distinct fields (`replay.commit`, `text`).
  - `[low]` `[reject]` intent A–D (S3/RustFS stalled-PUT surface, durable record, plan entry): the live RustFS test only calls the changed signature on a `Reclaiming`, expired, guard-free upload and its assertions hold; the design choice, the cleanup condition and the restart behavior are recorded in `## Design Notes` (the ticket's item 3 asks for exactly that) and in the 8.27 section of `deferred-work.md`; a durable end record needs a schema change on three backends and still cannot tell a crashed writer from a slow one.
  - `[false]` `[reject]` intent (clock units): `FakeClock::set_time(10_000)` is milliseconds (3 s expiry = 3 000 ms), the red and green runs pass through exactly that assertion.
  - `[low]` `[reject]` intent / gap 1 (revision commit refusal not driven by a real commit): the commit of a `Reclaiming` reservation is refused by the 8.17 conformance (`material_deletion` conformance, three backends); the new test pins that the reservation is `Reclaiming` and no bytes remain, which is what makes it so.
  - `[false]` `[reject]` blind 3b (no test covers the guard-held-while-`Reclaiming` case): `outstanding_put_keeps_an_expired_upload_unconfirmed_and_a_released_put_is_refused` is that case (the request has moved the row to `Reclaiming`, the clock is past expiry, the guard is held).
  - `[false]` `[reject]` blind 5b (stale 8.17 paragraph): the (a) race stays closed by the request guard; the paragraph that follows says so and now has the 8.27 pointer in (b).

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1 tests, Stage 2 fix, one patch round; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** a revision upload now publishes under a per-key write guard (`upload_write_guard_key`, the existing `CommitPort::acquire_command_guard`): it puts only while its reservation is still `Reserved`, re-reads the reservation after the put and, when a deletion request (or cleanup) fenced it (`Reclaiming`/`Reclaimed`), deletes its own bytes and answers `NotRevisable`. A removal pass treats an upload as `write_ended` only when the reservation has expired, is no longer `Reserved` and the key's write guard can be taken within 200 ms (`write_guard_free`, `WRITE_GUARD_WAIT`); a held guard, a timeout or a guard error keeps it `RetentionUnverified`, so a confirmation can no longer precede the writer's settlement. No schema, migration, port method or wire change; registration uploads and `reclaim_expired` are untouched.
- **Files changed:** `crates/application/src/services/{attachments,deletion_targets,blob_erasure,deletion_progress,deletion_completion}.rs`, `crates/application/src/recovery_erasure.rs` (`with_reserved_uploads` takes the commit port), `crates/application/src/testkit/conformance/attachment_lifecycle.rs` (scenario `upload_write_guard`, runs on memory, Turso, PostgreSQL), tests `crates/application/tests/{deletion_blobs,revision_upload}.rs` (four `outstanding_put_*` tests) and `crates/adapters/tests/s3_blob_store.rs` (call site), `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.17 pointers, 8.27 section), this plan.
- **Per finding:** S3 and DEL-04 confirmed and fixed: with a real `store_revision_attachment` paused inside `put`, the request committed and the clock past the TTL, the final pass reported the upload `Removed` (red run, `/tmp/b827/red-1.log`); the released put then recreated its bytes under a key the pass had called absent. After the fix the pass stays `Unconfirmed(RetentionUnverified)` while the put is outstanding, the released put is refused and its late bytes are deleted, the next pass confirms; an unrelated reservation keeps its file and `Reserved` state.
- **Chosen design (ticket item 3):** publication is serialized with the deletion check (per-key write guard plus the fence `Reclaiming` that the request commit writes durably) instead of a durable write-end record, which would need a schema change on three backends and cannot tell a crashed writer from a slow one. Restart: the durable fence survives a restart and every writer checks it before and after its put; the guard dies with the writing process. Abandoned writes are cleaned up when the reservation is expired and `Reclaiming`/`Reclaimed` and the key guard is free (the writer is gone or finished and cannot publish into a fenced reservation); the pass then deletes and re-reads the key as before.
- **Review breakdown:** 29 findings in 21 log rows — patches applied 6 rows (three medium: pre-put check and `Reserved` conjunct pinned by two new tests with mutation checks, cross-backend guard cancel-safety pinned by the `upload_write_guard` conformance scenario; three low: best-effort delete after a failed re-read, doc wording, final verification record), deferred 1 row (low: Turso `ProcessLocal` is invisible across processes), rejected 14 rows with reasons in the log (5 `false`); follow-up review recommended: false (no `high`, three medium root causes patched with tests).
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b827`):** red before the fix: `cargo test -p ideapot-application --test deletion_blobs outstanding_put` exit 101 (1 passed, 1 failed). After the patches: the same command exit 0 (4 tests); `cargo test -p ideapot-application --test deletion_blobs --test revision_upload --test deletion_completion --test deletion_progress --test recovery_deletion --test persistence_conformance` exit 0; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` exit 0 (17 passed); `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --include-ignored` exit 0 (8 passed); `cargo fmt --all -- --check` and `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` exit 0 (after the patches, `/tmp/b827/clippy2.log`); `cargo xtask verify` exit 0 (`ALL GUARDS PASSED`, 178 s, `/tmp/b827/verify.log`); `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` `problems` empty (run at finalization); mutation checks: skipping the pre-put reservation check fails `outstanding_put_is_never_started_once_the_request_committed`, dropping `state != Reserved` fails `outstanding_put_expired_reservation_that_is_still_reserved_is_not_ended`.
- **Residual risks:** a PUT that a dead writer had already sent completely may still be applied by the store after its guard vanished (no product check can see it); the write guard holds a PG guard session or a Turso lock file for the whole put; the removal pass waits up to 200 ms per held upload key; Turso `ProcessLocal` locking (conformance only) is invisible across processes.

## Design Notes

Choice (verify item 3): of "durable write-end record" and "publication serialized with the deletion check", the second is adopted. A durable end record needs a schema change on three backends and still cannot tell a crashed writer from a slow one, while the key guard is released by the OS/DB session when the writer dies. The durable half already exists: the deletion request commit moves the target's `Reserved` rows to `Reclaiming`, which survives restarts and which every writer re-checks before and after its put. Abandoned writes are cleaned up when the reservation is `Reclaiming` and expired and the key guard is free: the writer is gone or has finished and cannot publish into a fenced reservation. Residual: a PUT the dead writer already fully sent may still be applied by the store after the guard vanished.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under run-owned `/tmp/b827`):**
- `cargo test -p ideapot-application --test deletion_blobs outstanding_put` -- red before the fix, green after
- `cargo test -p ideapot-application --test revision_upload`, `--test deletion_blobs`, `--test deletion_completion`, `--test deletion_progress`, `--test recovery_deletion` -- exit 0
- `cargo fmt --all -- --check`, `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` -- exit 0
- `cargo xtask verify` -- exit 0
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty
