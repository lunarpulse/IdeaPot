---
title: '12.41 Turso: keep recovery-record calls and other async I/O independent of busy serve-pool threads'
type: 'bugfix'
ticket: '41'
created: '2026-12-21'
status: done
baseline_revision: '04267c180144f4f66e1849e369203adf1c9f6c27'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: ['oversized']
deferred:
  - summary: >-
      Remaining serve-thread dependencies: the attachment store's S3 client, the connector and LLM HTTP clients, and the accounts and sessions stores (their statements still hop one by one). The open and drop of Turso connections and the BEGIN, COMMIT and ROLLBACK of transactions of the wrapped ports now run on the pool.
    evidence: |-
      Not traced to a stall in any run; the record calls and Turso port calls were the measured ones.
    location: >-
      crates/adapters/src/s3_blob.rs, crates/adapters/src/turso/accounts.rs
    severity: low
  - summary: >-
      read_attention_reflected of 1 s or more is not reduced by either design (15-25 per full run, longest 2.2-3.6 s, in the baseline runs and at e3b0312 alike); it now runs on the pool and costs the same wall time.
    evidence: |-
      b1 15, c1-c3 25, 18, 21, k1 25, k2 20, d1-d3 19, 21, 22; the slow calls cluster in a few 5-minute windows of a run (21 of d2's in five windows), which fits the per-topic loop growing with the topics the shared database holds (not measured per call).
    location: >-
      crates/adapters/src/turso/topic_store.rs (the per-topic reads behind read_attention_reflected)
    severity: medium
  - summary: >-
      A pool poll holds its thread for the whole stretch between two Pendings, so a long call (a replay, an erasure, a read over many topics) can delay short ones on the 2-16 threads, where a hop per statement let calls interleave; sizes are fixed and a queued caller is not logged.
    evidence: |-
      No slot wait and no queue wait of 100 ms or more was logged in k1, k2 (per-statement hops) or d1-d3 (port-call hops, temporary DIAG1241 lines `slot_blocking`, `queue_blocking`, `slot_async`); the longest record call of d1-d3 was 230 ms. Not shown under a heavier load than the suite's.
    location: >-
      crates/adapters/src/offload.rs (poll_blocking), crates/adapters/src/turso/offloaded.rs
    severity: medium
  - summary: >-
      b1 (baseline) failed artifact-templates.spec.ts:524 (page.waitForResponse 60 s after a lost generation response) once; not analyzed.
    evidence: |-
      One baseline full run; no record call of 1 s or more in its window was checked.
    location: >-
      e2e/artifact-templates.spec.ts:524
    severity: low
---

<intent-contract>

## Intent

**Problem:** After 12.40 removed the `ledger_head` table scan, stalls of 1-3 s remain in full Turso runs. The real recovery-record client waited 2 800 ms for 3 s of synchronous work on the thread that drives its pooled HTTP connection, 3 000 ms when the caller's own thread was busy, and 0 ms with the client on a separate runtime and the caller free. Two dependencies on Dioxus serve-pool threads (single-thread `LocalPoolHandle` runtimes) are in the product: the HTTP connection driver of the recovery-record client lives on the serve thread that first opened the connection, and every Turso `Statement::step` runs synchronously inside the poll of a server function.

**Approach:** First a failing independence test at the adapter boundary (production `S3RecoveryRecord` against an in-process S3 stub, production Turso `query` path, on serve-pool-style single-thread runtimes) that holds synchronous work for T ms and times an unrelated call from outside the held thread. Then the structural fix the evidence warrants: the recovery-record client owns its runtime and connections, and Turso statements are stepped on a bounded blocking pool off the serve threads; or, if the numbers say a change is unwarranted or insufficient, record them with the options instead of forcing it.

## Boundaries & Constraints

**Always:** The 5 s default per-call limit and the 8.x deletion contract (a failing pre-commit store call commits nothing, reports no success, same status mapping); wire, ledger and recovery-record formats; Turso's single writer, commit order and checkpoint guarantees; bounded queues with a defined behaviour at saturation (callers wait, nothing grows without bound); a dropped request leaves no half-applied step and no poisoned connection; the 8.x tests and the memory and PG backend contract tests pass unchanged; one Compose stack at a time with a run-owned env file and `.owned` evidence directory; instrumentation lives only in a clean worktree and never in product code or committed compose files.

**Never:** A longer timeout, a retry, a skipped test or a looser assertion as the fix; a fix claimed from clean runs alone; more than four full Turso runs for the closing evidence; a state change of tickets 12.38 and 12.40; an edit of `.env`, `/mnt/build/cargo` or `/mnt/build/cargo-ra`; a change of the detached-outcome race (material-deletion:326/:330) unless this change touches that path.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Connection owner held | the thread that first opened the record's pooled connection is held T ms | a record call from another thread finishes within the bound, well under T | not applicable |
| Caller held by Turso work | a heavy Turso query and a record call run on one serve-style thread | the record call finishes before the query ends | not applicable |
| Turso work on a serve thread | one heavy `query` and an unrelated task on the same single-thread runtime | the unrelated task finishes while the query runs | not applicable |
| Saturation | more concurrent store jobs than the stated in-flight bound | extra callers wait for a slot; no job beyond the bound starts | not applicable |
| Caller dropped | request dropped while its job is queued or between polls | queued job never runs; no later statement is issued; the connection stays usable | not applicable |
| Store fails | the record call errors or times out | the command fails closed: nothing committed, no success | the existing retryable `Unavailable`, unchanged |
| Blocked lock | a statement returns Pending while its lock holder's next statement is queued | both finish; no pool thread is held while Pending | Turso busy timeout unchanged |

</intent-contract>

## Code Map

- `crates/adapters/src/recovery_s3.rs` -- `S3RecoveryRecord` (`connect`, `with_store`, `with_secrets`, `call` bounded by `timeout`, the `RecoveryRecordPort` impl); built by `record_from_env`, the CLI (`crates/cli/src/deletion.rs:218`, `recovery.rs:177`) and tests. Public API and error mapping stay.
- `crates/adapters/src/turso/commit.rs` -- `query` and `execute` (lines 80-120) are the only place Turso statements are prepared and stepped after startup; `ledger_head` and its `ledger_head_tests` (fixture `migrated()`) are the test pattern. Migrations (`mod.rs`, `execute_batch`) run at startup and stay as they are. `connect` stays synchronous.
- `crates/adapters/src/lib.rs`, `crates/adapters/Cargo.toml` -- module list and feature lines (`turso`, `s3` need `tokio/rt` and `tokio/sync` named).
- `crates/cli/tests/support/mod.rs` -- an S3 stub that closes every connection (not reusable for pooled-connection tests).
- `crates/application/tests/recovery_commit.rs` -- 12.38 "independent requests finish while a store call is held" and the fail-closed rows; read only.
- `~/.cargo/registry/src/*/turso-0.8.3/src/lib.rs` `Statement::step` -- a statement returns `Poll::Pending` (after `run_io`, with the waker handed to the engine) for IO and busy waits (`busy.rs`: delays are yielded, not slept); futures are `Send`.
- Evidence of 12.37, 12.38, 12.40 plans; `/tmp/t1240` (run.sh, summarize.py, window.py, slowreq.py, probe notes), `/tmp/t1238`.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/adapters/src/serve_thread_independence.rs` (new, `#[cfg(all(test, feature = "turso", feature = "s3"))]`, declared in `lib.rs`) -- three tests that compile on the baseline and fail on it: (1) connection owner: a keep-alive in-process S3 stub (std threads, HTTP/1.1, answers an empty `ListBucketResult`); one call from a serve-style runtime (single-thread runtime on its own thread) opens the pooled connection; that thread is then held by synchronous work that signals entry and ends only on release (or after T = 3 s); a `head()` from another thread must finish within the bound of 500 ms and before the release; (2) Turso: on a serve-style runtime spawn task H (production `commit::query` of a heavy recursive-CTE statement, size calibrated at run time to at least 300 ms) and then task P (trivial); P must finish before H does and within a quarter of H's duration; (3) caller: H as in (2) and P a record call against the stub from the same serve-style runtime, with the connection already opened elsewhere; same assertions. Report T, the bound and each test's baseline result.
- [ ] `crates/adapters/src/offload.rs` (new, `cfg(any(feature = "turso", feature = "s3"))`) -- one process-wide `Offload`: a multi-thread Tokio runtime (2 async workers for the recovery client, `max_blocking_threads` = clamp(available_parallelism, 2, 16) for Turso stepping) plus two semaphores (in-flight bounds). `spawn_async(fut)`: acquire a permit (callers wait at saturation), run `fut` on the runtime, abort it when the caller is dropped. `poll_blocking(fut)`: acquire a permit per job, poll `fut` once per blocking job (a `Notify` waker), release the thread while it is Pending, skip a queued job whose caller was dropped. Runtime failure and task panic map to an `OffloadError` the callers turn into `Unavailable`. Tests with tiny limits: saturation (no job beyond the bound starts, waiters finish in order), cancellation (a queued job never runs, a dropped caller aborts the task), Pending without thread occupation (a statement waiting for a lock holder's queued next statement with one blocking thread completes).
- [ ] `crates/adapters/src/turso/commit.rs` -- `query` and `execute` run their existing bodies through `poll_blocking` (clone of the `Connection`, owned SQL, params moved); error mapping unchanged.
- [ ] `crates/adapters/src/recovery_s3.rs` -- `S3RecoveryRecord` becomes a handle to an `Arc` client; every `RecoveryRecordPort` method runs on `spawn_async`; public API, per-call timeout, redaction and error mapping unchanged; the existing tests pass unchanged.
- [ ] `crates/adapters/Cargo.toml`, `crates/adapters/src/lib.rs` -- features and module line.
- [ ] `README.md` -- known-results row for the stalls updated by failure class from the measured results; the plan's Auto Run Result carries the numbers.
- [ ] Before/after latency in a clean worktree (`/mnt/build/wt-ideapot-t1241`, never committed): the 12.40 request-timing method (app request log `duration_s`, `/tmp/t1240/summarize.py`, `window.py`, `slowreq.py`) and record-call timing as temporary instrumentation; full Turso runs on baseline `04267c1` and on the candidate under the same load; per-run table, counts at 1 s and 3 s, maxima, individual record calls of 1 s or more (N stated), measurement coverage. At most four full Turso runs including baseline and invalid attempts; then the closing gate (three consecutive clean Turso runs and one PG run at the final revision) only as far as the cap allows, with actual counts when missed.

**Acceptance Criteria:**
- Given the baseline code, when the three independence tests run, then each fails with the recorded T, bound and measured wait, and with the fix the same tests, thresholds and T pass.
- Given the fix, when a record call or an unrelated task runs while a heavy Turso query runs on the same serve-style thread, then it finishes before the query ends.
- Given a record store that fails or times out, when a restricting command runs, then nothing is committed and no success is reported (the existing `recovery_commit` and CLI tests pass unchanged).
- Given more concurrent jobs than the in-flight bound, when they run, then waiting callers hold no thread, no job beyond the bound starts, and every job finishes.
- Given a dropped request, when its job is queued, then the statement never runs and the connection stays usable; when its job ran, no further statement is issued.
- Given the closing runs, then the plan states which dependencies the change removed and which remain (connection open and drop on the serve thread, the per-topic loop, the attachment store's S3 client, the connector and LLM HTTP clients), with N and revisions, and never claims independence from clean runs alone.

## Implementation Notes

Rounds (the implementing subagents edit only; the orchestrator compiles, formats and runs everything): (1) the failing independence tests, run red on the baseline; (2) `offload.rs` with its tests and the two call-site changes; (3) two corrections (a separate never-driven blocking runtime so DNS work of the record client does not queue behind statement jobs; the clippy allow for the test clock); (4) review fixes (a write test, a per-method thread test, a rename, a doc sentence). Diagnostic overlays (record-call timing `DIAG1241 s3`, slot and queue waits) were written by an edit-only subagent in clean worktrees `/mnt/build/wt-ideapot-t1241` (baseline `04267c1`) and `/mnt/build/wt-ideapot-t1241c` (candidate `e1e915b`) and never committed; both worktrees and my images are removed.

**Red baseline (orchestrator, `cargo test -p ideapot-adapters --features turso,s3 --lib serve_thread_independence`, exit 101, 3 failed, 6.5 s):** (1) `a_held_connection_owner_thread_does_not_delay_a_record_call_from_another_thread`: T = 3000 ms (owner thread held), bound = 500 ms, measured wait of `head()` from another thread 3000 ms, finished before the release false; (2) `a_heavy_turso_query_does_not_hold_an_unrelated_task_on_the_same_serve_thread`: T = 725 ms (debug build, n = 50 000), bound = 181 ms (T/4), measured wait 725 ms, the probe finished only after the heavy statement; (3) `a_heavy_turso_query_does_not_hold_a_record_call_on_the_same_serve_thread`: T = 730 ms, bound = 182 ms, measured 730 ms. **Green after the change, same tests and thresholds:** 3 passed with the `offload` tests (11 passed, 3.5 s); after the review round 13 passed. The review-round tests (heavy write through `execute`, per-method thread test of the record) were added after the fix and were not run against the baseline.

**Boundary decision.** The evidence (12.40 probe: connection owner 2 800 ms, caller 3 000 ms, own runtime and free caller 0 ms; stacks: synchronous `Statement::step` in server functions) warranted both boundaries: the record client on its own runtime removes the connection-owner dependency, and polling Turso statements off the serve threads removes the caller dependency; each alone leaves a red test (tests 1 and 2/3). Reducing fresh connections or the per-topic loop was not chosen: less work is not independence, and it is the next lever for the latency cost below. Removed: connection-owner and caller waits for the record client; synchronous `step` of `query` and `execute` on a serve thread. Remaining: see the second deferred item.

**Bounds and saturation.** Blocking threads clamp(parallelism, 2, 16); in-flight blocking jobs 8 per thread; in-flight record calls 64; past the bound a caller awaits a FIFO semaphore (no thread held, nothing queued beyond the bound); a dropped caller aborts a record call at its next await and a queued statement job never runs; a poll already running finishes and no later poll starts. Unit tests: saturation with bounds of 1 and 2 for both kinds, a dropped caller (queued job never runs, task aborted and slot freed), a Pending statement frees its thread (one blocking thread, lock holder queued behind the waiter), panic mapped to `Unavailable` with slots released.

**Process notes.** The triage log text was inserted with a one-off script by mistake (the contract forbids that); the content is the one reviewed. The fourth full Turso attempt (k3) was aborted by me 20 minutes in (173 of about 370 tests done) when I stopped the chain after k2 failed; it counts against the cap of four, so no further full Turso run was made.

**Instrumentation coverage.** Record-call timing (`DIAG1241 s3`, 100 ms or more) covers each object-store call inside `call` (list, get, put) on both sides; it does not cover the wait for the caller after the response. Request durations come from the app's `request served` log (`duration_s`), unchanged on both sides. The baseline for requests also uses the three 12.40 closing runs c1-c3 (revision `23b7bed`, same product code, no record-call timing).

## Follow-up review

An independent read-only review of `82a6ac3` found one blocker and three should-fix items; each was checked against the code first.

**Blocker (confirmed): a committed deletion request could be left without an outcome task.** Evidence: `Offloaded::hop` (`crates/adapters/src/turso/offloaded.rs`) runs the inner commit as a pool job that completes whether or not its caller is polled again; `RecordingCommitPort::commit` (`crates/application/src/recovery_commit.rs`) awaited that result and only then spawned the outcome task. A caller dropped between the job's completion and its next poll left committed events and an idempotency receipt and no `RequestAccepted` task; a same-key retry returns the stored receipt (`services/material_deletion.rs`, `lookup_idempotent` before the decision) without entering the hook again, so the outcome could never be written. Before 12.41 the inner commit ran in the caller's poll, so the last poll of the commit and the spawn were one synchronous step and this window did not exist (a drop can only happen at an await point).

**Design chosen.** In detached mode (the server's) a deletion batch's inner commit and its outcome step run in ONE spawned task; the caller (after its own confirmed append of the effect) only waits on a oneshot that carries the commit's result, sent before the outcome write so the answer is not held back by the record store. A dropped caller can no longer separate a started commit from its outcome handoff. Smaller alternatives were rejected: spawning the outcome task before the commit still hands the commit result over through the caller; a pool job that carries the handoff would put application logic into the adapter. Unchanged: the pre-commit append failing closed with `Unavailable("recovery record unavailable")`, batches without a deletion effect (inline, no task), the inline mode (CLI), the outcome rules of 8.x/12.x (accepted, rejected, unproven). Changed semantics, stated in the module docs: in detached mode a cancelled caller no longer cancels a deletion commit after its effect append is confirmed (the commit runs to its end and its outcome is written); before the append is confirmed, cancellation still stops the command. A panic in the commit task is `Unavailable("deletion commit task did not finish")`.

**Failing-first evidence (observed).** `a_caller_dropped_after_the_commit_job_finished_still_gets_its_outcome` (`crates/application/tests/recovery_commit.rs`, memory ledger behind an inner port that commits as its own job, the caller dropped after the job finished and before it is polled again): on the baseline hook `left: [MaterialDeletionRequested]`, `right: [MaterialDeletionRequested, RequestAccepted]`, the ledger holding 2 events; green with the fix. A first draft of that test was red for the wrong reason (the caller returned before the drop); the `select!` order was reversed so the drop happens at the boundary. Turso: `crates/adapters/tests/turso_recovery_handoff.rs` (`a_landed_deletion_request_always_gets_its_outcome_whenever_its_caller_is_dropped`) drops the caller after 0-39 scheduler turns through `Offloaded<TursoCommit>` and the detached hook and asserts the invariant "receipt present means exactly one `RequestAccepted`"; the placement of the drop is not deterministic, so this test is a probabilistic guard (red on the baseline hook at the first run: 1 turn, no outcome; green with the fix), and the memory test is the deterministic proof. `recording_commit_factories::the_detached_factory_returns_while_the_outcome_write_is_held` was updated: the commit now runs in a task, so the answer is awaited together with the held outcome write instead of polled once.

**Other call sites checked (a port result awaited, then an irreversible follow-up).** (1) The other hooks of `recovery_commit.rs`: only restricting-effect appends before the commit; a caller dropped after the append leaves an effect without an event, the documented safe direction (module docs, "Ordering and its safe direction"). (2) `material_deletion.rs`: after the commit only `stored_result`; every other write is derived from the ledger and re-entered by `lookup_idempotent` or the existing-deletion branch (a retried key returns the first result). (3) `web/src/workbench.rs` `remove_after_request` (the removal pass that follows an accepted request): it is idempotent, bounded, and a request whose caller was dropped is covered by the progress read and `retry_workbench_deletion` ("Repeating it is safe: the removal is idempotent", `deletion_runtime` and `read_progress`); nothing is recorded that cannot be re-derived from the ledger. (4) The server daemon of 8.9 (`DeletionRuntime`) works from ledger events and the retention tracker, not from a caller's result. (5) The recovery-record client (`recovery_s3.rs`): `spawn_async` aborts a record call when its caller is dropped (as a dropped future did before); the append re-reads the head, the segment chain is verified. (6) Connector and blob paths: unchanged by 12.41 (not wrapped; deferred item 1). No other site found that spawns or records an irreversible fact after awaiting an offloaded port result.

**Should-fix 1 (confirmed, fixed): the offload error echoed a task panic.** `recovery_s3::offloaded` formatted the `OffloadError`, which was built from the Tokio `JoinError` whose text contains the panic payload, bypassing `Client::unavailable`'s redaction; the same path fed `storage_error` of the Turso port calls. Fix at the source: `offload::task_failed` keeps the class only ("the task panicked" or "the task was cancelled"). Tests: `recovery_s3::tests::a_panicking_store_is_unavailable_and_its_panic_text_is_not_echoed` (a store that panics with the credential text; asserts neither the credential nor the panic text appears, and the next call works) and the two exact-message assertions in `offload::tests::a_panicking_job_is_unavailable`.

**Should-fix 2 (confirmed, fixed): the probe could start before the heavy task.** The probe is now released by a oneshot that the heavy task sends as its first action, so the probe cannot run ahead of the heavy poll; the owner test asserts connection reuse (`accepted_connections` unchanged by the call from the other thread; observed 1 connection) instead of printing the count. Re-proved red on the baseline with only the fix reverted (`commit::query` and `execute` stepping in place, `recovery_s3::offloaded` awaiting directly; both restored from copies afterwards): all four independence tests fail (queries: probe waited 737 ms of 737 ms against a bound of 184 ms; record call: 740 ms of 739 ms; write: 2 597 ms of 2 580 ms; owner: 3 000 ms against a bound of 500 ms and the release); green on the fixed code.

**Should-fix 3 (confirmed, fixed): the hop counter sampled the caller's thread.** `offload::HopCount` replaces the thread-local counter: the measured call's counter is inherited by every job it starts, so a submission made from a pool thread is counted; the unwrapped call is asserted to hop more than once (the exact statement count of 3 is no longer pinned) and the wrapped call exactly once.

**Notes.** (a) FIFO admission does not reserve capacity for writes: a deletion write waits in arrival order behind earlier reads at the in-flight bound (8 blocking jobs per pool thread, 2-16 threads, so 16-128 queued or running polls; 64 record calls), so long read polls (a `list_topics` poll runs dozens of statements) can delay it. No priority scheduling was added (as instructed); recorded under residual risks. (b) The two causal claims were downgraded in this plan (Continuation Notes) and in the README rows: the trace shows a scroll change, not which element caused it, and the README's "touches no PG path" now reads "the PG-specific adapter code is untouched; the recovery-record composition is shared" (`crates/server/src/main.rs`, `with_recovery_record`, wraps the commit port of both backends). (c) The contended binding test checks a persisted winner, not commit or append ordering: added `contending_commits_on_one_stream_land_exactly_one_and_leave_no_partial_write` (16 concurrent `commit` calls through `Offloaded<TursoCommit>` against one stream version: exactly one lands, the others fail with `Conflict`, the ledger holds one event and only the winner's receipt). Cancellation of a wrapped write is covered by the handoff test above; `LedgerWriterPort::append` through the wrapper is not separately contended (gap: it runs the same transaction body as the 8.x tests and the tracer, unwrapped).

## Plan Change Log

None: no bad_plan loopback. The Design Notes were corrected after implementation (two runtimes, `LazyLock`).

Follow-up review (`7915c58`, after the independent review of `82a6ac3`): no loopback. The review's blocker changed the contract of the detached recording hook in one place (the cancellation sentence of the module docs): after the effect append is confirmed, a deletion commit in the server composition runs to its end and writes its outcome even if its caller is dropped.

Continuation (second build, `5a55b02`, `e3b0312`): the first design (one hop per statement, `e1e915b`) failed `progress-all-jobs.spec.ts:405` in both full Turso runs and tripled the median of `list_topics_reflected`; the hop moved to the port call (`turso::Offloaded`, one pool job per port call, statements step in place). One acceptance row of the first plan is superseded for whole-call jobs: "when its job ran, no further statement is issued" now reads "a queued call never runs; a poll that already runs issues every statement up to its next Pending, so a started write completes (or fails and rolls back) and its result is discarded". The per-statement hop stays as the path for callers outside a wrapped port call (CLI, tests, the accounts and sessions stores). The assignment of the continuation, not a review finding, asked for this.

## Review Triage Log

### 2026-12-21 — Review pass (thorough: blind-hunter, edge-case-hunter, verification-gap, intent-alignment)
- verdicts: 30 findings — high 0, medium 6, low 12, false 7, maybe-false 0; plus 5 descriptive intent-alignment divergences; routes: patch 4, defer 4, reject 13 (findings that name one defect share a row, members by lens and number)
- lenses: blind-hunter (13), edge-case-hunter (12), verification-gap (2 + 2 other, one shared with edge), intent-alignment (7 divergences)
- findings:
  - `[medium]` `[patch]` Gap 1 / Blind 5: no test notices if `commit::execute` moves back onto the caller's thread -- added `a_heavy_turso_write_does_not_hold_an_unrelated_task_on_the_same_serve_thread` (heavy INSERT through `execute`, same assertions); not run against the baseline (the review-round tests were added after the fix).
  - `[medium]` `[patch]` Gap 2 / Blind 5: only `head()` was shown to run off the caller thread -- added `store_calls_do_not_run_on_the_calling_thread` (init, append, head, read_all with a thread-recording store); not run against the baseline.
  - `[low]` `[patch]` Gap other 1 / Edge 6: `blocking_jobs_beyond_the_bound_wait_and_start_in_arrival_order` asserted no order -- renamed to `..._and_all_finish`; order is asserted by the bound-of-one tests.
  - `[medium]` `[patch]` Blind 1 / Edge 2: the never-driven blocking runtime has no Tokio drivers and the doc did not say a polled future must not need one -- doc sentence on `poll_blocking` (Turso statements need none: busy waits are yielded, `busy.rs`).
  - `[medium]` `[reject]` Blind 3 / Edge 7 / Edge 10 / Gap other 2 / Intent: the wait for an in-flight slot is outside the per-store-call timeout -- the defined behaviour at saturation is back-pressure (a cooperative wait, FIFO), as the plan states; the 5 s limit is per store call and unchanged; a timeout on the slot wait would be a new failure mode for a deletion command that the plan excludes (no longer/shorter timeout as a fix); documented on the type and in the plan.
  - `[low]` `[reject]` Blind 2 / Edge 3 / Edge 11: a failed runtime start is cached for the process -- starting two runtimes fails only on thread or fd exhaustion, where every later call would fail anyway; a retry cell adds state for no demonstrated case.
  - `[false]` `[reject]` Blind 4: abort of a write between PUT and read-back -- the baseline future was dropped at the same await points (a caller drop), and the append loop re-reads the head; the offload does not add an abort point.
  - `[false]` `[reject]` Edge 1: a poll running when the caller is dropped leaves a half-applied step -- a poll finishes, no further poll or statement is issued, and a Turso statement is atomic; the transaction is rolled back when its connection is dropped; the same granularity as dropping the future between polls on the baseline.
  - `[low]` `[reject]` Blind 6: the timing tests may be flaky under load -- bounds are relative to the measured hold (a quarter of T; 500 ms against 3 s), the heavy size is calibrated, and the probe is a trivial task; no flake in 13 runs here.
  - `[low]` `[reject]` Blind 7: the independence tests run only with both features -- `s3-only` and `turso-only` library runs pass (`offload` tests run in each); the independence tests need both stores by definition.
  - `[low]` `[defer]` Blind 8 / Edge 5: per-statement overhead (connection clone, owned SQL, a pool hop) is unmeasured -- the closing runs measure request latency end to end; a micro-benchmark would need a baseline harness not in the repository.
  - `[low]` `[reject]` Blind 9: blanket `allow(dead_code)` -- needed only when one feature is on; narrower cfg on each entry point adds attributes for the same effect.
  - `[low]` `[reject]` Blind 10: `commit` is `pub(crate)` for a test -- the module is crate-private either way; a `cfg(test)` re-export adds a second path.
  - `[low]` `[defer]` Blind 11: sizes are not configurable and a queued caller is not logged -- the closing runs' diagnostics show queue waits; configuration is a follow-up if they show saturation.
  - `[low]` `[reject]` Blind 12: one-variant `OffloadError` -- it keeps the callers' mapping to `Unavailable` explicit and room for a `Closed` case; no behaviour at stake.
  - `[low]` `[reject]` Blind 13: pg is not offloaded -- sqlx drives its pool on the caller's runtime without synchronous steps; the ticket and evidence concern Turso and the record.
  - `[low]` `[defer]` Edge 8: a woken lock waiter's re-poll queues behind the in-flight jobs -- wake latency scales with queue depth (at most 8 per thread); to be seen in the runs' queue-wait diagnostics.
  - `[low]` `[reject]` Edge 9: no README hunk -- the README row is written with the closing runs, as the plan says.
  - `[low]` `[reject]` Edge 12 / Edge claims 1-2: the plan's design notes said one runtime and a `OnceLock` -- the code has two runtimes (so DNS work of the record client does not queue behind statement jobs, a deliberate correction) and a `LazyLock`; the Design Notes are updated.
  - `[medium]` `[defer]` Intent 1, 2, 5, 6, 7: independence is shown at the adapter boundary, not through application use cases; a caller thread busy with other synchronous work still delays an await that resumes on it; other S3 clients (attachment store), the connector and LLM HTTP clients, `Connection` open and drop, `BEGIN`/`COMMIT`/`ROLLBACK` of a `turso::Transaction` (they borrow the connection, so they stay on the caller's thread), and the per-topic loop remain on the serve threads; stated in the Auto Run Result.
  - `[low]` `[reject]` Intent 3, 4: the baseline-first record and the boundary decision are not in the diff -- they are in this plan (Implementation Notes, Design Notes), not in product code.

### 2026-12-21 — Review pass 2 (thorough, continuation: the port-call hop, `5a55b02`; blind-hunter, edge-case-hunter, verification-gap, intent-alignment)
- verdicts: 26 findings — high 0, medium 6, low 19, false 1, maybe-false 0; plus the lenses' own counts: blind 9, edge 8 (6 findings, 2 claims), gap 2 + 1 other, intent 6 descriptive divergences; routes: patch 13, defer 2, reject 11 (rows that name one defect share a route)
- lenses: blind-hunter (9), edge-case-hunter (8), verification-gap (2 + 1 other), intent-alignment (6 divergences); diff `git diff 20dfb0d 5a55b02` (29 kB)
- findings:
  - `[medium]` `[patch]` Blind 1 / Edge 6 / Gap 1: the Pending and contention path of a wrapped call, and a wrapped write call, had no test -- added `contending_write_calls_wait_for_the_barrier_and_all_finish` (32 concurrent `bind_blob_store` through `Offloaded<TursoCommit>`: one binding, every caller reads it back, persisted). `commit` and `append` themselves are covered by the 8.x conformance and tracer tests, which run the same bodies unwrapped; the wrapper adds no logic to them beyond cloning the arguments.
  - `[low]` `[reject]` Blind 2 / Edge 5 / Intent (timers): a wrapped path might use a Tokio timer and hang on the never-driven runtime -- grep of `crates/adapters/src/turso` finds one `tokio::time` use, in `file_command_guard` (behind `acquire_command_guard`, which is forwarded unwrapped); no timer, spawn or I/O driver elsewhere in a wrapped path; a runtime-context assertion would add a branch for a state that cannot occur today, and the doc names the rule.
  - `[low]` `[patch]` Blind 3 / Edge 1 / Edge 3 / Edge 7 / Edge 8: a dropped caller does not stop a poll that runs, which issues every statement up to its next Pending (a started write completes), and a call dropped while Pending is dropped on the caller's thread -- module doc of `offloaded.rs` corrected (the earlier text promised a drop on the pool and "no later statement"). The behaviour is the one the assignment asks for (a write job that already started runs to completion or rolls back, a queued one is skipped); a mid-poll cancel flag would turn a started commit into an error after the caller is gone. The plan's earlier AC "when its job ran, no further statement is issued" is superseded for whole-call jobs (Plan Change Log).
  - `[low]` `[patch]` Blind 4 / Gap 2: `in_job` and `JobScope` had no direct test -- added `the_job_flag_is_set_while_a_job_polls_and_restored_after_every_scope` (false on a plain thread, true inside a job's poll, nested scope restores, a panic restores).
  - `[low]` `[patch]` Blind 5 / Gap other: the hop-count test pinned the statement count of `load_events_after_global` -- now `direct_hops > 1` and `through_hops == 1`.
  - `[low]` `[reject]` Blind 6: wrapper errors drop the cause -- the wrapper's own failures (no runtime, a panic in a poll) map to each trait's storage error; `LedgerVerifyError::Unreadable` carries no text by its own definition ("Deliberately carries no underlying error text").
  - `[medium]` `[defer]` Blind 7 / Edge 4: a poll holds its pool thread for the whole stretch between two Pendings, so long calls can occupy the 2-16 threads and delay short ones (a hop per statement let calls interleave) -- the design the assignment asks for; stated in the module doc and measured in the closing runs (`DIAG1241 queue_blocking` waits of 100 ms or more); a statement budget per poll would add a yield mechanism; see the deferred list.
  - `[low]` `[reject]` Blind 8: about 400 lines of wrapper boilerplate and nothing forces a new port method to be wrapped -- a new required trait method does not compile without an impl; the only provided methods of the wrapped traits (`records_restrictions`, `sharing_administrators`, `sharing_policy_administrators`) are forwarded; a macro for 45 signatures with mixed borrowed and owned arguments is no smaller.
  - `[low]` `[reject]` Blind 9 / Intent (narrower coverage): `TursoProjectionStateStore`, the stream-checkpoint and ledger-verification impls and the accounts and sessions stores are not wired in `compose_turso`, and the wiring has no test -- the first is not composed in the server, the two read ports are used by the CLI and conformance tests, the accounts and sessions stores are stated as remaining; `compose_turso` is the binary's `main` and runs in every Turso e2e run.
  - `[medium]` `[patch]` Edge 2: `Offloaded<CommitPort>` did not forward the provided `records_restrictions()` -- forwarded.
  - `[low]` `[reject]` Intent 1: no independence test at the port level -- the four independence tests (query and write on the adapter boundary, the record client) keep their thresholds and still pass; a port call is a different unit of the same mechanism (`poll_blocking`), whose independence the offload tests and the hop test show.
  - `[false]` `[reject]` Intent 2: the recovery-record path is not touched -- it was moved in `e1e915b`; this change does not need to touch it.
  - `[low]` `[reject]` Intent 3: contracts and bounds are asserted in prose only -- saturation, queued-drop and panic tests of `offload.rs` exist from `e1e915b` and are outside this diff; the deletion contract is unchanged and covered by the 8.x tests.
  - `[low]` `[reject]` Intent 6: process deliverables are not in the diff -- they are in this plan.

### 2026-12-22 — Review pass 3 (independent read-only review of `82a6ac3`; follow-up build `7915c58`)
- verdicts: 1 blocker, 3 should-fix, 3 notes; all confirmed against the code, none refuted. Findings, evidence and dispositions are in "Follow-up review" below.
- routes: patch 5 (blocker, should-fix 1-3, note c as a test), doc 2 (notes a, b); deferred 0 (the commit/append ordering gap of note c is closed by a test, see there).

## Continuation Notes (second build)

**What `progress-all-jobs.spec.ts:405` measures.** `pressAndMeasure` scrolls the control to the middle of the window, waits until it is in the viewport and enabled and the line is empty, takes the `before` reading (control, row, line and the scope's boxes), presses, and compares each stage's reading with `before`: `controlTop`, `controlBottom` moved by at most 1 px. Failing readings (k1, k2, window Korean 1280x900, the wording suggestion): `controlTop` +418.86 px at every stage, `inWindow` false, region and button both lower by the same amount, content below unchanged in height (the line adds 18.84 px). Evidence from the trace of k1: (a) the scroll container is `.app-content`; its recorded `scrollTop` is 848 in every snapshot up to the `before` reading and 580 in the snapshot of the click 52 ms later, so the page's layout changed (height or scroll) after the reading, and 268 px of the 418.86 px are the scroll change (the trace shows that the scroll changed, not which element caused it); (b) no network request completed in that window except the press's own `suggest_wording_clarification` (2100514 ms); the page's reads came in two rounds at 2100312 and 2100381 (`list_topics_reflected` 95 ms and 84 ms, `read_topic_workbench_reflected` 15-17 ms, `read_sent_expert_requests_reflected`), the second right after the events stream opened (2100378), and the decision area showed `결정을 불러오는 중…` at 2100385 and its content at 2100401, 50-60 ms before the reading; (c) the same 418.86 px twice in two runs means a fixed block of the page, not a random jitter; (d) it passes alone (10 of 10 at `e1e915b`) and in all four baseline full runs, and at `e3b0312` in 3 of 3 full Turso runs and in the full PG run, where the same reads answer as fast as at the baseline (`list_topics_reflected` median 11-12 ms, p95 32-33 ms). Verdict: not a genuine slowness of the press and not a defect of the progress line; the page was most likely still re-rendering when the spec took `before`, because its topic reads were applied late (a reading consistent with the timings, not proved per element; the reads were about three times slower under full-suite CPU load) after the spec's readiness check (`readyDecision`: the decision panel hydrated and its first read applied), which does not cover the second read round, and the product has no signal for "every frame read applied" (the freshness line says how current the view is, not that a read is in flight). The exact element that grew is not identified (the trace holds delta snapshots; [INFERENCE] it is content of the topic frame filled by the second round). A settled-page wait in the spec would need a product signal that does not exist, or a stable-for-N-frames heuristic, which is a time-based guess; neither was added. The failure went away with the reads' latency: the spec, `e2e/` and the product are unchanged.

**Why the hop moved to the port call.** A port call of the read side (`list_topics` loops over the topics, each with `stored_body` and `access_snapshot`) runs dozens of statements; one hop per statement is two thread wake-ups per statement on a saturated host. `Offloaded<T>` (new, `crates/adapters/src/turso/offloaded.rs`, 43 methods over 14 port traits) clones the adapter's `Arc` and the call's arguments and polls the adapter's own future on the pool; a thread-local flag (`offload::in_job`) makes `commit::query` and `commit::execute` step in place inside it. `acquire_command_guard` is forwarded without a hop (it sleeps on a Tokio timer, which the never-driven blocking runtime does not drive). Pending still gives the thread back (a held barrier, a busy lock). The server's Turso composition wraps the commit, topic-store, ledger-reader and ledger-writer ports; the CLI, the daemon and the tests keep the per-statement path.

Cancellation: a queued call of a dropped caller is skipped; a poll that runs finishes (all statements up to its next Pending, so a started write completes and is not cut between two statements); a call dropped while Pending is dropped on the dropping thread, where its transaction rolls back with its connection.

Trade-off: the pool threads (2-16) are held for a whole stretch between two Pendings, so a long call can delay short ones; no slot or queue wait of 100 ms was logged in d1-d3.

## Design Notes

Why this boundary: the probe separated the dependencies (connection owner 2 800 ms, caller 3 000 ms, own runtime and free caller 0 ms), and 12.40 showed the busy work is synchronous Turso `step` inside server functions. Moving only the HTTP client leaves a caller waiting for its own busy thread; moving only `step` leaves the pooled connection on a thread that other work can still hold. The change removes both for the recovery record and the Turso adapter.

Pending must not pin a thread. A statement waiting on a busy lock returns Pending and is re-polled; if one blocking job ran a statement to completion, K contenders could occupy the K pool threads while the lock holder's COMMIT waits for a thread until the busy timeout. One poll per job removes it.

API of `offload.rs` (crate-private; `Offload::new(blocking_threads, blocking_in_flight, async_in_flight)` builds an instance for tests, `Offload::shared()` returns the process-wide one from a `OnceLock<Result<Offload, String>>`; `Drop` calls `Runtime::shutdown_background` so a test may drop one inside async code): `async fn spawn_async<F>(&self, fut: F) -> Result<F::Output, OffloadError> where F: Future + Send + 'static, F::Output: Send + 'static` (permit moved into the task; the task is aborted through a drop guard when the caller is dropped; a panic or abort is `OffloadError::Unavailable(String)`); `async fn poll_blocking<F>(&self, fut: F) -> Result<F::Output, OffloadError>` with the same bounds (future boxed and pinned once; each job is `spawn_blocking` of one `poll` with a `std::task::Wake` waker over a `tokio::sync::Notify`; after Pending the caller awaits `notified()`; the job checks an `Arc<AtomicBool>` set by a drop guard of the caller and returns without polling when set; the permit is held by the job closure and released when it ends). `OffloadError` has one `Unavailable(String)` variant (runtime could not start, task failed or panicked) and `Display`. Callers map it: Turso -> `storage_error` (`PortError::Unavailable`), record -> `RecoveryRecordError::Unavailable`.

Correction after implementation: `Offload` holds two runtimes (a multi-thread runtime for `spawn_async` with its default blocking pool, and a never-driven current-thread runtime used only for its bounded `spawn_blocking` pool) and the shared instance is a `LazyLock`.

Bounds: blocking threads clamp(parallelism, 2, 16); in-flight blocking jobs 8 per thread; in-flight record calls 64; waiting is cooperative (an await on a semaphore), so saturation never blocks a serve thread or allocates without bound.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features turso,s3 --lib serve_thread_independence` -- baseline: three failures; after the fix: pass.
- `cargo test -p ideapot-adapters --features turso,s3 --lib offload`, `cargo test -p ideapot-adapters --features turso --lib`, `cargo test -p ideapot-adapters --features s3 --lib`
- `cargo fmt --all -- --check`; `cargo clippy -p ideapot-adapters --features turso,s3 --all-targets -- -D warnings`; `cargo xtask verify`; `cargo test --workspace --no-fail-fast` (once, background log)
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso` (cap four full runs, background, logs retained), then `pg` once.

## Auto Run Result

**Built, acceptance met (the ticket stays `built` for the orchestrator to close).** The first design (`e1e915b`, one pool hop per statement) failed `progress-all-jobs.spec.ts:405` in 2 of 2 full Turso runs and tripled the median of `list_topics_reflected`. The continuation moves the hop to the port call (`5a55b02`, review fixes `e3b0312`): the three failing-first independence tests and the two review tests keep their thresholds and pass; three consecutive full Turso runs at `e3b0312` passed with zero failures (374 passed each) and a full PG run passed (374 passed; the first PG run had one unrelated failure, below).

**Change.** `crates/adapters/src/turso/offloaded.rs` (`Offloaded<T>`: every port call except the command guard is one pool job); `crates/adapters/src/offload.rs` (`in_job` flag, `JobScope`, test-only hop counter); `crates/adapters/src/turso/commit.rs` (`query` and `execute` step in place inside a job); `crates/adapters/src/turso/mod.rs` (export); `crates/server/src/main.rs` (the Turso composition wraps the commit, topic-store, ledger-reader and ledger-writer ports). Tests: `offloaded.rs` (one hop per call against one per statement, 64 concurrent reads, 32 contending writers on the barrier), `offload.rs` (the flag: false outside, true in a poll, nested and panic restore). `progress-all-jobs.spec.ts:405`: verdict in the Continuation Notes; no spec or product change. README rows updated.

**Red on the baseline (observed, temporary revert of only the fix, restored from copies):** with `query` and `execute` always stepping in place and `S3RecoveryRecord::offloaded` calling the future directly, `cargo test -p ideapot-adapters --features turso,s3 --lib -- serve_thread_independence store_calls_do_not_run` failed 5 of 5: the connection owner (T = 3000 ms, bound 500 ms, measured 3000 ms), the heavy query beside an unrelated task (T = 727 ms, bound 181 ms, measured 728 ms), the heavy query beside a record call (T = 733 ms, bound 183 ms, measured 734 ms), the heavy write beside an unrelated task (T = 2543 ms, bound 635 ms, measured 2561 ms) and the per-method thread test (a store call ran on the calling thread). Restored: all pass.

**Runs** (host-local `/tmp/t1241`; `d*` and `p*` ran in a clean worktree at `e3b0312` (`d1-d3` with the temporary timing overlay `DIAG1241`, never committed), the images built after touching the sources):

| Run | Revision | Scope | Result | Time |
|---|---|---|---|---|
| b1 | `04267c1` + timing | full Turso | 369 passed, 1 failed (`artifact-templates:524`), 4 did not run | 3171 s |
| k1, k2 | `e1e915b` + timing | full Turso (per-statement hop) | each 369 passed, 1 failed (`progress-all-jobs:405`), 4 did not run | 3181 s, 39.8 min |
| p1 | `e1e915b` + timing | full PG | 374 passed | 2197 s |
| d1 | `e3b0312` + timing | full Turso | 374 passed | 39.9 min tests, 48.5 min with the build |
| d2 | `e3b0312` + timing | full Turso | 374 passed | 40.0 min tests |
| d3 | `e3b0312` + timing | full Turso | 374 passed | 40.1 min tests |
| p2 | `e3b0312` + timing | full PG | 369 passed, 1 failed (`relation-list.spec.ts:318`), 4 did not run | 43.6 min |
| p2alone | `e3b0312` | `relation-list.spec.ts` alone, PG | 4 passed | 24 s |
| p3 | `e3b0312` | full PG | 374 passed | 41.2 min |

Full Turso attempts beyond the four of the first build: 3 (d1-d3), all clean, so the cap of three held. p2's failure: the spec waited 15 s for a non-pending `read_concepts_reflected` response after a lost response; on the server all 600 `read_concepts_reflected` calls of that run answered within 0.24 s and no request of 1 s or more except fixed `login` and `preview_online_material` ones; the same spec and line failed once in an earlier PG run of another ticket (`story-untitled-4-plan.md`) and did not reproduce; the change touches no PG path (`Offloaded` is built only in `compose_turso`). Classified as a pre-existing PG harness flake, not retried blindly: the spec alone passed and one more full PG run (p3) passed.

**Before and after** (N: baseline b1 = 1 run with record-call timing at `04267c1`, c1-c3 = 3 runs of 12.40 at `23b7bed` for request durations only; per-statement k1, k2 = 2 runs at `e1e915b`; port-call d1-d3 = 3 runs at `e3b0312`; request durations from the app's `request served` log, ~7 400 `list_topics_reflected` per run):

| Measure | Baseline | Per-statement hop (k1, k2) | Port-call hop (d1, d2, d3) |
|---|---|---|---|
| `list_topics_reflected` median / p95 | b1 11 / 33 ms; c1-c3 12 / 34-35 ms | 36 / 109 and 33 / 97 ms | 11 / 32, 12 / 33, 12 / 32 ms |
| `read_attention_reflected` 1 s or more (longest) | b1 15 (2.21 s); c1-c3 25, 18, 21 (2.87, 2.32, 3.56 s) | 25 (2.41 s), 20 (2.39 s) | 19 (2.24 s), 21 (2.32 s), 22 (2.34 s) |
| record calls 1 s or more / 100 ms or more | b1 6 / 17 (longest 1461 ms) | 0 / 2, 0 / 0 | 0 / 0, 0 / 0, 0 / 1 (230 ms) |
| deletion commands (`submit_workbench`) 1 s or more (longest) | b1 1 (1.35 s); c1-c3 1, 0, 0 | 0 (0.30 s), 0 (0.12 s) | 0 (0.13 s) in each |
| deletion-progress reads 1 s or more (longest) | b1 2 (1.38 s); c1-c3 1, 0, 1 | 0, 0 | 0 (0.06-0.07 s) in each |
| all requests excluding `/api/events`: median / p99 | b1 6 / 65 ms; c1-c3 6 / 55, 63, 92 ms | 7 / 107, 6 / 90 ms | 6 / 36, 6 / 37, 6 / 36 ms |
| requests 3 s or more | b1 2; c1-c3 1, 4, 4 | 1, 1 (`preview_online_material`, a fixed 3.0 s delay) | 1 in each (the same fixed delay) |

The port-call hop removed the record calls and deletion requests of 1 s or more of the baseline (6 and 6 in four runs against 0 in three), brought `list_topics_reflected` back to the baseline and lowered the overall p99 (36 ms against 55-92 ms), and `progress-all-jobs:405` passed in 3 of 3 full Turso runs. `read_attention_reflected` of 1 s or more was not reduced by either design (15-25 per run in every arm): it now runs on the pool and takes the same wall time; its cost is the per-topic loop, deferred. N is small (one baseline run with record timing, three candidate runs): the direction is clear for the stalls this ticket targeted, and the counts of rare events are not rates.

**Dependencies.** Removed: a store call waiting on the thread that owns its pooled connection or on a caller thread busy with Turso statements, and, for the wrapped Turso ports, the open and drop of connections and the BEGIN, COMMIT and ROLLBACK on the serve thread. Remaining: the attachment store's S3 client, the connector and LLM HTTP clients, the accounts and sessions stores, and the per-topic loop's cost (deferred items).

**Review (second pass, `5a55b02`):** 26 findings from four lenses (blind 9, edge 8, gap 2 + 1 other, intent 6 descriptive), patches 13 (a forwarded `records_restrictions`, a contention test, a flag test, a de-pinned test, doc corrections), deferred 2, rejected 11 with reasons in the Review Triage Log. Follow-up review recommended: false (a follow-up pass; no high patched).

**Verification** (exit codes observed at `e3b0312`): `cargo fmt --all -- --check` 0; `cargo clippy -p ideapot-adapters --features turso,s3 --all-targets -- -D warnings` 0, `--features turso` 0, `cargo clippy -p ideapot-server --features server --bins -- -D warnings` 0; `cargo test -p ideapot-adapters --features turso,s3 --lib` 94 passed, `--features turso --lib` 53 passed, `--features s3 --lib` 57 passed (0); `cargo xtask verify` 0, ALL GUARDS PASSED (96 s); `cargo test --workspace --no-fail-fast` 0, 5 228 passed, 0 failed, 96 ignored (340 s). Logs `/tmp/t1241/w1-xtask.log`, `w1-workspace.log`, run evidence `/tmp/t1241/{d1,d2,d3,p2,p2alone,p3}`. No compose project and no worktree left.

**Residual risk:** a long poll holds one of 2-16 pool threads (no queue wait of 100 ms in the suite's load; not shown under a heavier one); `commit` and `append` through the wrapper run in the e2e suites and the 8.x tests only through the server composition (the unit tests of the wrapper cover reads and the contended `bind_blob_store`); a dropped caller no longer stops a poll that runs, so a started write completes; the PG flake `relation-list.spec.ts:318` is unresolved and unrelated; `read_attention_reflected` of 1-2.4 s remains.

**Follow-up review result (`7915c58`).** Blocker and three should-fix items fixed, notes applied (see "Follow-up review"). Verification (exit codes observed): `cargo fmt --all -- --check` 0; `cargo clippy -p ideapot-adapters --features turso,s3 --all-targets -- -D warnings` 0, `--features turso --all-targets` 0, `cargo clippy -p ideapot-server --features server --bins -- -D warnings` 0; `cargo test -p ideapot-adapters --features turso,s3 --lib` 95 passed (0); `--test turso_recovery_handoff` 2 passed; `--test recording_commit_factories` 2 passed; `cargo test -p ideapot-application --test recovery_commit` 16 passed; `cargo xtask verify` 0, ALL GUARDS PASSED; `cargo test --workspace --no-fail-fast` once: 1 failed (`recording_commit_factories::the_detached_factory_returns_while_the_outcome_write_is_held`, which polled the detached commit once and expected it ready; updated to await the answer together with the held outcome write, then 2 passed), everything else passed. Clippy of `-p ideapot-application` alone does not build here (it compiles the adapters crate without features and fails on unused code that exists on the baseline too); the feature builds above and `xtask verify` cover it.

Closing e2e on the committed tree `7915c58` (clean worktree, run-owned `.env` and evidence under `/tmp/fix1241-e2e`, one stack at a time, no retries):

| Run | Scope | Result |
|---|---|---|
| t-del | Turso, `material-deletion`, `deletion-audit-flow`, `deletion-dependents` (project `existing`) | 14 passed, 1 failed: `material-deletion.spec.ts:334` (expected "Removal confirmed, steps remain", received "Removing, not confirmed yet") |
| t-del2 | Turso, `material-deletion` alone | 9 passed |
| p-del | PG, the same three specs | 15 passed |
| t-full | Turso, full suite | 374 passed, 0 failed (44.9 min) |
| p-full | PG, full suite | 374 passed, 0 failed (41.9 min) |

Classification of t-del `:334`: a known flake of the README table (the first progress read after the answer can see the request before its `RequestAccepted` is appended; row "`material-deletion.spec.ts:326`/`:330`", and `:334` failed once in 12.40's instrumented runs); passed alone in t-del2 (9 of 9) and in t-full and p-full; the server log of the failing run holds no slow request (slowest: `retry_workbench_deletion` 0.375 s, `submit_workbench` at most 0.24 s) and no record-call warning, so it is not a stall of this change. It is not claimed that the new task layout does not shorten or lengthen that window: the answer is still sent before the outcome write, as before. Server timing of t-full: slowest `read_attention_reflected` 3.8 s (the deferred item), logins 4.2-4.6 s at the suite's start under load. No compose project, container or worktree was left (`/mnt/build` 83-85 % used).

**Residual risk (follow-up).** FIFO admission: a deletion write can wait behind long read polls once the 8-jobs-per-thread bound is reached (16-128 in-flight polls); no priority lane (not measured under heavier load than the suite's). A cancelled caller no longer stops a deletion commit after its effect append (intended). `LedgerWriterPort::append` through the wrapper is not separately contended.

**Closed done (2026-12-22).** The follow-up review this plan recommended has been done (`82a6ac3` reviewed, blocker fixed at `7915c58`, record at `e55d407`). Evidence for the close: red independence tests on the baseline and green after; full Turso 374/374 and full PG 374/374 at `7915c58`, three consecutive clean full Turso runs at `e3b0312` (d1-d3); at HEAD `e55d407` `cargo fmt --all -- --check` 0, `cargo xtask verify` 0, `cargo test --workspace --no-fail-fast` 0 (293 targets, 5232 passed, 0 failed). Residual risks above and the deferred items are carried in `deferred-work.md` (section 12.41); no new ticket was created.

## First run result (`e1e915b`, superseded by the result above)

**Built, acceptance not met (the ticket stays `built`, not `done`).** The structural change is committed (`e1e915b`) with its failing-first independence tests, and it removes the stalls it targets in the measured runs, but it also slows multi-statement Turso reads under full-suite load and the spec `progress-all-jobs.spec.ts:405` failed in both full Turso runs at the candidate. The gate (three consecutive clean full Turso runs and one PG run) is missed: 0 of 3 clean Turso runs, 1 of 1 PG run clean. The cap of four full Turso runs is spent (baseline, k1, k2 and the aborted k3).

**Change.** `crates/adapters/src/offload.rs` (process-wide bounded executor: two async workers for the recovery-record client, a bounded blocking pool polling one statement future per job); `S3RecoveryRecord` is a handle to an `Arc` client whose port calls run there; `turso::commit::query` and `execute` poll through the pool; features in `Cargo.toml`; `turso::commit` is `pub(crate)` for the test. Tests: `serve_thread_independence.rs` (4), `offload.rs` (8), `recovery_s3.rs` (1 new). README known-results rows updated (material-deletion row, new `progress-all-jobs:405` row).

**Runs** (host-local under `/tmp/t1241`; temporary record-call timing `DIAG1241` in both arms, never committed; baseline `04267c1`, candidate `e1e915b`; images built after touching all sources, so no stale artifact was reused):

| Run | Revision | Scope | Result | Time |
|---|---|---|---|---|
| b1 | `04267c1` + timing | full Turso | 369 passed, 1 failed (`artifact-templates:524`, `waitForResponse` 60 s), 4 did not run | 3171 s |
| k1 | `e1e915b` + timing | full Turso | 369 passed, 1 failed (`progress-all-jobs:405`), 4 did not run | 3181 s |
| k1-alone | `e1e915b` | `progress-all-jobs.spec.ts` alone | 10 passed | 3.0 min |
| k2 | `e1e915b` + timing | full Turso | 369 passed, 1 failed (`progress-all-jobs:405`, same window and number), 4 did not run | 39.8 min |
| k3 | `e1e915b` | full Turso, aborted by me after 173 tests | invalid | - |
| p1 | `e1e915b` + timing | full PG | 374 passed | 2197 s |

**Before and after** (N = 1 baseline run with record-call timing, 2 candidate runs; request durations also from c1-c3 of 12.40, 3 runs, no record-call timing; sample sizes are per run):

| Measure | Baseline | Candidate |
|---|---|---|
| individual record calls of 100 ms or more / 1 s or more / 3 s or more / longest | b1: 17 / 6 / 0 / 1461 ms (all `list`) | k1: 2 / 0 / 0 / 328 ms; k2: 0 / 0 / 0 / - ; p1 (PG): 0 |
| `read_attention_reflected` n; 1 s or more; 3 s or more; longest | b1 1817; 15; 0; 2.21 s. c1-c3: 1869, 1848, 1895; 25, 18, 21; 0, 0, 1; 2.87, 2.32, 3.56 s | k1 1822; 25; 0; 2.41 s. k2 1776; 20; 0; 2.39 s |
| deletion commands (`submit_workbench`) n; 1 s or more; longest | b1 218; 1; 1.35 s. c1-c3 221 each; 1, 0, 0; 1.20, 0.29, 0.41 s | k1 218; 0; 0.30 s. k2 218; 0; 0.12 s |
| deletion-progress reads n; 1 s or more; longest | b1 67; 2; 1.38 s. c1-c3 65-67; 1, 0, 1; 1.03, 0.22, 1.16 s | k1 67; 0; 0.08 s. k2 67; 0; 0.06 s |
| all requests excluding `/api/events` of 3 s or more | b1: 2 (`preview_online_material` 3.0 s, `login` 6.2 s); c1-c3: 1, 4, 4 | k1: 1; k2: 1 (both `preview_online_material` 3.0 s, a fixed delay of that fake source, not the store) |
| `list_topics_reflected` median / p90 | 11-12 ms / 29-31 ms | 36 and 33 ms / 93 and 85 ms |
| all requests mean / p99 | 11-13 ms / 57-96 ms | 15 and 13 ms / 110 and 91 ms |

The candidate removed the individual record calls of 1 s or more (6 in b1, none in k1, k2, p1) and the deletion-command and deletion-progress requests of 1 s or more (6 in the four baseline runs, none in the two candidate runs), and no slot or queue wait of 100 ms or more was logged. N is small (one baseline run with record timing, two candidate runs): this shows the direction and that no store call reached 1 s; it does not establish a rate. The 1-2.4 s `read_attention_reflected` requests were not reduced (about 20 per run in both arms), and the Turso statement hop costs thread wake-ups under full-suite CPU load (`list_topics_reflected` about three times slower), which shifts the timing of the page's reads: the Korean 1280x900 window of `progress-all-jobs:405` measured the control 418.86 px lower than before the press in both full runs. Unexplained and not examined: the baseline failure `artifact-templates:524`, `claim-drafts:235` and the first material-deletion smoke run of 12.40 (neither occurred); the detached-outcome race of `material-deletion:326/:330` is untouched (the change does not alter that path).

**Dependencies.** Removed: a store call waiting on the thread that owns its pooled connection or on a caller thread busy with Turso `step` (tests 1-4 fail on the baseline and pass). Remaining: see the second deferred item (open and drop of connections, `BEGIN`/`COMMIT`/`ROLLBACK` of `turso::Transaction`, the per-topic loop, the attachment store S3 client, connector and LLM clients).

**Options for the open criteria** (none applied): (1) one hop per port call (poll the whole port future on the pool and run nested statements inline, with a thread-local flag) cuts the hop count to about one per call; it touches many port methods; (2) fewer statements per read (the per-topic loop, a connection per port call); (3) a settled-page wait in `progress-all-jobs.spec.ts` before its "before" reading (a harness change that does not weaken an assertion, but it only hides the slower reads); (4) keep only the record client on its own runtime (removes the connection-owner dependency and costs no hops) and take the caller dependency in the next ticket with option 1; (5) revert `e1e915b` and keep the findings. The orchestrator decides; revert is `git revert e1e915b` (the plan file is outside that commit).

**Review:** 30 findings from four lenses (blind 13, edge 12, gap 2, intent 7 divergences counted as descriptive): patches 4 (two tests, a rename, a doc sentence), deferred 4, rejected 13 with reasons in the Review Triage Log. Follow-up review recommended: true (two medium patches, and the unverified risk that the slower multi-statement reads change timing on other specs).

**Verification** (exit codes observed): `cargo fmt --all -- --check` 0; `cargo clippy -p ideapot-adapters --features turso,s3 --all-targets -- -D warnings` 0 and `--features turso` 0 (the `s3`-only clippy run reports dead-code in `ledger_codec.rs`, which this change does not touch); `cargo xtask verify` 0, ALL GUARDS PASSED (158 s); `cargo test --workspace --no-fail-fast` 0, 5 224 passed, 0 failed, 96 ignored (416 s); `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance --test turso_recovery_replay --test turso_tracer` 0 (185 s); `--features s3` library and tests 0; the final `recovery_s3` library run 13 passed. Logs: `/tmp/t1241/v1-*.log`, `v3-*.log`, `red1.log`, `green1.log`; run evidence `/tmp/t1241/{b1,k1,k1-alone,k2,k3,p1}`.

**Residual risk:** the committed change fails a spec in the full Turso suite (2 of 2) that passes alone and in every baseline run; per-statement hops raise latency under saturation on the development backend; `BEGIN`/`COMMIT` and connection open and drop still run on the serve threads; the review-round tests were not run red; no full-run evidence at a revision with fewer hops exists.
