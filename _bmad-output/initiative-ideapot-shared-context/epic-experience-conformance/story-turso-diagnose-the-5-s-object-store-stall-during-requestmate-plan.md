---
title: '12.38 Turso: diagnose the 5 s object-store stall during RequestMaterialDeletion'
type: 'bugfix'
ticket: '38'
created: '2026-12-20'
status: done
baseline_revision: 'f13c0bc7c1ad1c115752e9ec221db78b0eb5f9b4'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 1
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: []
deferred:
  - summary: >-
      What the app thread that burns a full core during every record stall is running, and why the call waits for it; no user-space stack was taken.
    evidence: |-
      e8: all 15 store stalls of 1.1-4.9 s coincide with one or more threads named `server` in state R at 100 % CPU (the other threads sleep), the app serves nothing else
      in the longest ones; e7 and e8 packet captures: the request never leaves the app during the stall. Settled by a stack sample of the burning thread
      (gdb or perf sidecar with SYS_PTRACE in the app's PID namespace, triggered when the sampler sees a core burn of 1 s) in one more instrumented full Turso run.
    location: >-
      crates/server (Dioxus serve pool, deletion runtime), crates/adapters/src/turso, crates/adapters/src/recovery_s3.rs
    severity: high (located, unidentified)
  - summary: >-
      The outcome append of a deletion request runs in a task after the commit, so the first progress read after the answer can list
      the request without its RequestAccepted and the page keeps "does not yet durably hold this deletion" until the person presses check.
    evidence: |-
      Reproduced in 5 of 12 runs of material-deletion:326/:330 under --repeat-each=6 (e2, e3); e3 trace shows the read's store calls
      interleaving with the outcome task's; once in a full run (e8, 1 of the 11 full Turso runs of 12.37 and 12.38, a run with 15 record
      stalls of 1 s or more). A fix changes 8.x timing (inline outcome holds the answer for the record's round trips) or the page (read
      again while the only open reason is the record), so it needs its own ticket and a failing test first.
    location: >-
      crates/application/src/recovery_commit.rs (with_detached_outcomes), crates/web deletion progress row
    severity: medium
---

<intent-contract>

## Intent

**Problem:** In full Turso Compose e2e runs a request to the recovery record (object store) stalls for the 5 s request timeout, 1-4 times per run, always in the deletion specs. When it lands on `RequestMaterialDeletion` (or its progress read) `material-deletion.spec.ts:92/:334/:338` fail with an HTTP 500. The cause is recorded as "unresolved" in the 12.37 plan and the README table; PG shows no stall.

**Approach:** Evidence first, before any change: trace the stalled request end to end (app and object-store logs, store-call and transaction timing, runtime scheduling delay, concurrent requests) and test one explanation at a time. Correct only a demonstrated product defect, behind a failing regression test written first; otherwise record exactly what was and was not reproduced, with the real run counts.

## Boundaries & Constraints

**Always:** One Compose stack at a time through `scripts/verify-browser.sh` with a run-owned env file and a `.owned` evidence directory; every explanation ends as supported, contradicted or insufficient, with the observation that says so; epic 8 deletion semantics stay: a store error fails the command closed and never reports a successful deletion; diagnostic instrumentation lives in a run-owned worktree and is not committed.

**Never:** A longer timeout, a retry, a skipped test or a weaker assertion as the fix; a cause claimed from elapsed time alone; a fix claimed from clean runs alone; more than three Turso full runs beyond those the ticket states; a change to `.env`, `/mnt/build/cargo` or `/mnt/build/cargo-ra`.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Store answers | `RequestMaterialDeletion` with the recovery record reachable | the request is committed, the result is returned, the outcome is appended | No error expected |
| Store stalls or fails (a confirmed defect, if any) | the record append does not answer | the command fails closed: no event is committed, no success is reported | the existing retryable `Unavailable` answer, unchanged |
| Independent request during a stalled store call | a stub store call is held open | other requests (reads, other commands) finish while it is held | No error expected |

</intent-contract>

## Code Map

- `crates/application/src/services/material_deletion.rs` -- `handle_material_deletion`: guard, authorize, `commit_workbench_batch`; the command itself.
- `crates/application/src/recovery_commit.rs` -- `RecordingCommitPort`: appends the effect to the record BEFORE the inner commit, outcome after (detached task in the server).
- `crates/adapters/src/recovery_s3.rs` -- `S3RecoveryRecord`: every call bounded by `IDEAPOT_RECOVERY_S3_TIMEOUT_MS` (5000), `with_timeout` on the client too, `max_retries: 2`; `append` = list, get head, put (create-only), get read-back, get.
- `crates/application/src/services/deletion_progress.rs` -- `judge`: `gate(record)` reads the whole record on every progress read.
- `crates/adapters/src/turso/commit.rs` -- `acquire_command_guard` (file locks polled with 10 ms sleeps), `commit` under `barrier`, `begin_immediate`; `crates/adapters/src/turso/mod.rs` `connect` sets a 5 s busy timeout.
- `crates/server/src/main.rs` -- runtime built with `worker_threads(2)`; `with_recovery_record`.
- `crates/application/tests/recovery_commit.rs` -- integration tests of `RecordingCommitPort` with `World`, `Inspecting` (a recorder that notes the ledger length at each append) and `deletion_batch`; the existing tests are the coverage of matrix rows 1 and 2 (`removal_is_recorded_before_it_commits_with_the_committed_event_id`, `a_committed_deletion_request_is_followed_by_the_receipt_of_its_commit`, `recorder_failure_refuses_the_command_and_changes_nothing`).
- `e2e/material-deletion.spec.ts` -- the failing specs; they seed and request deletions through the CLI process (`workbench(..., recoveryEnv())`) that shares the Turso file and the record with the server. Read only.
- `README.md` -- "Known non-deterministic results" (the `material-deletion` row) and "Local verification runner".
- Evidence of 12.37: `/tmp/t1237` (host-local); this ticket's: `/tmp/t1238`.

## Tasks & Acceptance

**Execution:**
- [x] Evidence (no code change): per-stall tables, timestamped app and RustFS logs from an instrumented run-owned worktree, standalone probes (see Implementation Notes).
- [x] Explanations, one variable at a time, each recorded supported, contradicted or insufficient (see Implementation Notes).
- [x] Confirmed product defect: none demonstrated for the stall, so no product change and no regression test; Finding B is a separate class, deferred.
- [x] `crates/application/tests/recovery_commit.rs` -- add one test, `a_deletion_request_waiting_on_the_record_holds_nothing_other_commands_need` (matrix row 3): give `Inspecting` an optional gate (two `tokio::sync::Notify`: `entered`, `release`) consulted at the top of `append` only when armed and only for a batch that holds a deletion effect; arm it, drive `w.commit.commit(batch)` for a `deletion_batch` as a pinned future polled with `tokio::select!` until `entered` fires (no spawn, no sleeps), then with that future still pending assert that an independent command (`w.membership(1, MembershipAction::Admit)`), `w.commit.lookup_idempotent` of another key and `w.commit.acquire_command_guard` of another key all finish (wrap only these three in `tokio::time::timeout(Duration::from_secs(5), ..)` so a retained lock fails the test instead of hanging it), assert the held request has not committed yet (`w.ledger.event_count()` unchanged by it), then `release.notify_one()` and assert the held commit returns `Ok`, its event is in the ledger exactly once, the record holds its effect exactly once and `ledger_len_at_append` shows the append arrived before the event. Do not change any other test and no product code.
- [x] `README.md` -- replace the `material-deletion.spec.ts:92` row of "Known non-deterministic results" with the row named "Row 1" in Design Notes and add the row named "Row 2" directly below it; change nothing else in the file.
- [ ] Closing runs at the committed revision: three consecutive full Turso runs and one full PG run, or the actual counts; the final record states the counts and what remains unresolved and claims no fix.

**Acceptance Criteria:**
- Given the unchanged baseline, when the stalls are traced, then the plan names for each the exact operation, whether and when it reached the store, what else the app served, and whether a command returned 500 or only a progress read timed out.
- Given each explanation, when it is tested, then its verdict and the observation behind it are recorded.
- Given no demonstrated defect, when the plan is closed, then no product code, timeout, retry or assertion changed and the README names what is and is not known.
- Given the final revision, when the closing runs finish, then the counts are recorded; a fix is not claimed from clean runs alone.

## Design Notes

README rows: each row is one Markdown table line `| Result | Cause | Isolation | Owner |`, the four cells below in order. Cell text is verbatim (the backticks are Markdown code spans of the README); the closing runs' counts are added to the cells at the closing commit, not now.

Row 1
- Result: `material-deletion.spec.ts:92` and `:334`/`:338` fail in full Turso runs (3 of 7 completed full Turso runs in 12.37; 2 of the 4 valid full runs of 12.38, `:92` in e5 and e7)
- Cause: **located to the app process, burning code unidentified** (12.38): the `RequestMaterialDeletion` command or a progress read waits 1-5 s on a call to the recovery record (`list recovery/segments` or a segment read; 15 calls of 1 s or more in each of two instrumented full runs) after its request is handed to a pooled connection and before it is written to the socket: packet captures in the app's and RustFS' network namespaces show no request leaving the app during the longest stalls, every one of 6 447 requests that left it reached RustFS in at most 0.14 ms with no retransmission, and RustFS answers in about 5 ms; a thread sampler shows an app thread using a full core during each of the 15 stalls of one run (during the longest the app served nothing else); what that CPU is spent on is not identified. The 5 s is the record's per-call limit, so the command answers 500 and writes nothing (8.x); no product defect is demonstrated. Evidence: 12.38 plan, Implementation Notes
- Isolation: rerun the spec once, without `--repeat-each` (repeating adds the next row's failures); two failing runs are a real failure
- Owner: e2e gate maintenance; the burning code is a deferred item of the 12.38 plan

Row 2
- Result: `material-deletion.spec.ts:326`/`:330` fail when the three deletion specs run with `--repeat-each=6` (5 of the 12 executions of those two tests, 2 tests x 6 repeats, in each of two runs), and once in a full run (e8), 1 of the 11 full Turso runs of 12.37 and 12.38
- Cause: the outcome of a deletion request is appended by a task after the commit, so the first progress read after the answer can see the request without its `RequestAccepted`; the page lists "The recovery record does not yet durably hold this deletion" and does not read again until the person presses check; deferred in 12.38 (Implementation Notes, Finding B)
- Isolation: do not use `--repeat-each` on these specs until this is fixed (it makes a real race likely); a failure at `:326`/`:330` in a single pass is a real failure
- Owner: e2e gate maintenance (12.38 follow-up)

## Implementation Notes

Evidence directories are host-local under `/tmp/t1238` (this ticket) and `/tmp/t1237` (12.37); the facts below are the ones that matter. Baseline `f13c0bc`; every instrumented run used a run-owned worktree (`/tmp/t1238/wt`, uncommitted): store-call timing (`S3RecoveryRecord::call`, appends, reads), deletion-command stage markers, Turso guard/barrier/begin/settle timing, a 20 ms scheduling probe, `RUST_LOG` hyper/object_store debug on the app, RustFS request logs at debug level. Instrumentation is not part of the change.

**Runs (Turso unless noted; "stall" = one recovery-record call of at least 1 s):**

| Run | Revision / tree | Scope | Result | Stalls |
|---|---|---|---|---|
| e1 | `f13c0bc` | `deletion-audit-flow`, `deletion-dependents`, `material-deletion` | 15 passed | 0 (67 progress reads, max 0.03 s) |
| e2 | `f13c0bc` | same, `--repeat-each=6` | 85 passed, 5 failed (`:326` x2, `:330` x3, see Finding B) | 0 (389 progress reads, max 0.24 s, no `object_store` retry line) |
| e3 | instrumented | same as e2 | 85 passed, 5 failed (same specs) | 0 |
| e4 | instrumented | full | 374 passed (49 min) | 6 (two calls reached the 5 s limit, both failed: 1 progress read `get segments/0..0.seg`, 1 progress read `list`) |
| e5 | instrumented | full | 369 passed, `material-deletion:92` failed, 4 `sharing-defaults` did not run | 9 (one reached 5 s: the `RequestMaterialDeletion` command, HTTP 500 after 5.05 s) |
| e6 | instrumented + packet capture | full | **invalid**: my first launch was killed but its Compose stack and test client kept running, so two suites ran on one worktree (123 spurious failures, corrupt capture); the orphan was torn down; the run counts against the budget and is not evidence | - |
| e7 | clean worktree `/mnt/build/wt-ideapot-t1238b` at `ae590d0` plus uncommitted instrumentation (store-call timing, RustFS debug log, `tcpdump` of port 9000 in the app's and RustFS' network namespaces) | full | 369 passed, `material-deletion:92` failed (the command, HTTP 500 after 5.00 s), 4 did not run | 18 calls of 0.3 s or more, 15 of 1 s or more, 1 reached 5 s |
| e8 | the same worktree plus a thread sampler (every 50 ms: state, CPU ticks, wait channel and syscall of every thread of the app; dumped at each call of 1 s or more) and the packet captures | full | 369 passed, `material-deletion:326` failed (Finding B), 4 did not run | 16 calls of 0.3 s or more, 15 of 1 s or more, none reached 5 s (longest 4.90 s) |
| p0-p4 | standalone RustFS 1.0.4 + the real `S3RecoveryRecord` (`recovery_probe` example, instrumented tree) | no app, no suite | see Explanations | no single call over 1.2 s (p1 1.13 s, p2 0.73 s, p3 1.20 s, p4 12 ms) |

**Where the command spends the 5 s (e5, `material-deletion:92`):** the command (`RequestMaterialDeletion`) acquires the per-material guard at 14:36:33.319, starts `append` (the pre-commit recovery-record write) at .341; its first store call, `list recovery/segments`, does not return until the 5001 ms limit (`ok=false`); `append` fails, the inner commit is never called, the command answers HTTP 500 at 14:36:38.343 (5.050 s). No Turso transaction was open: `RecordingCommitPort::commit` appends to the record before `TursoCommit::commit` begins its transaction, the only thing held is the command guard. The blob-reference check is not on this path; it runs in the progress read and `remove`, and its RustFS calls (`?versioning`, `?object-lock`, `?versions`, `GET`) completed in 0-1 ms (max 277 ms of 7385 completed RustFS requests). A progress read never returns 500: when its call hits the limit `gate(...).ok()` is `None` and the stage lists `RecordNotDurable` (200, 5.09 s); in 12.37 the same stalls were `read_workbench_deletion_progress` 5.07-5.19 s.

**The stalled request reaches RustFS only when the stall ends (e5, debug logs, 7385 completed requests):**

| App call (start, duration) | Caller | RustFS saw a request from any client in the window |
|---|---|---|
| 14:36:33.341, 5001 ms, failed | command, `list` (first call of `append`) | none (only its own health probes, 0 ms each) |
| 14:37:03.551, 4221 ms, ok | command, `list` | none; the `list` arrives at 14:37:07.772, answered in 5 ms |
| 14:37:24.618, 4519 ms, ok | progress read, `list` | none; the `list` arrives at 14:37:29.137, answered in 5 ms |
| 14:20:42.993, 2278 ms, ok | progress read, `list` | traffic flowed (288 requests); concurrent progress reads and a CLI process |

In the three long cases the app logged nothing else for 4.2-5.0 s (one log line in each window) and the stalled call was a lone request on a pooled connection ("reuse idle connection", no `connecting to`, no DNS) that had been idle 1.75-2.7 s; 14 of 17 other appends of the same run took 20-60 ms in the same situation. e4 shows the same shape (progress read `get segments/0..0.seg` 5001 ms on a reused connection; command `list` 3919 ms; three concurrent progress-read `list`s of 4.4-5.0 s ending together).

**Every stall of one second or more (instrumented app log, `DIAG s3 slow`; time of the call's start, duration, operation, whether it failed at the 5 s limit):**

| Run | Stalls |
|---|---|
| e4 | 12:47:47.6 5001 ms `get seg 0` failed; 12:48:03.4 3919 ms `list`; 12:48:15.9 1489 ms `get seg 21`; 12:48:17.7 4424 ms `list`; 12:48:17.7 4471 ms `list`; 12:48:17.7 5001 ms `list` failed (the last three end together, 12:48:22.2-22.7) |
| e5 | 14:20:42.9 2278 ms `list`; 14:36:33.3 5001 ms `list` failed (the command's); 14:37:03.6 4221 ms `list`; 14:37:19.8 1349 ms `list`; 14:37:19.9 1295 ms `get seg 0`; 14:37:21.2 1752 ms `get seg 2`; 14:37:21.5 1385 ms `list`; 14:37:21.6 1351 ms `get seg 0`; 14:37:24.6 4519 ms `list` |

**Where the stalls fall:** every stall of 3.9 s or more falls in `material-deletion.spec.ts`, in a window of about 35 s (e4, 12:47:47-12:48:22) or about 70 s (e5, 14:36:33-14:37:29) from the start of its first deletion activity, after an idle gap of 13-15 min; the shorter ones (1.3-1.8 s) are in the same windows; outside them e4 has none and e5 has one (2.3 s, 14:20:42, in a `deletion-*` spec, with traffic flowing); the stalls are 6 (e4) and 9 (e5) calls of 1 s or more per 50-min run, of which 2 and 1 reached the 5 s limit (12.37's logs show 0-4 five-second timeouts per full Turso run: 1, 3, 0, 2, 4, 2); both instrumented runs have 17 deletion commands (4 early, 13 in `material-deletion.spec.ts`); e1-e3 (same specs, fresh stack, 450+ progress reads) never stall.

**Explanations, one variable at a time:**
1. *The command holds a libSQL connection, transaction or write lock while awaiting the store* -- **contradicted.** `acquire_command_guard` is an OS file lock plus an in-process one, no DB transaction; the append precedes `begin_immediate`; no Turso commit was in progress during the 5.0 s of e5 (the instrumented Turso commits over 150 ms, 18 in e5, all fall outside every store stall).
2. *Synchronous work blocks a thread the request needs* -- **supported in kind, the blocking code is not identified (e8).** Earlier evidence (e4, e5) was insufficient: a single 20 ms probe task cannot see one blocked thread. The e8 sampler reads every thread of the app every 50 ms: in each of the 15 stalls of 1.1-4.9 s, one or more of the app's threads named `server` are in state R (33 threads carry that name: the main thread and 32, the container's `available_parallelism`, which is the size of Dioxus' serve `LocalPoolHandle`, whose pinned threads run the server functions and the page rendering; the names alone do not prove it) and use 100 % of a core for the whole stall (for example 18:03:53.4-58.2 against the 4.68 s call of 18:03:53.5, 18:04:13.4-18.4 against the 4.80 s one), starting up to 0.2 s before the call and ending within 0.05 s of the moment the call proceeds; every other thread sleeps in `futex_wait` or `epoll_wait` with no CPU. The app serves nothing in the 4.7 s of the 18:03:53 stall and its other requests run in 10-40 ms immediately before and after, so the burn is not an ordinary request. Not shown: which code burns the CPU (no user-space stack was taken), and why a call needs that thread (the call's connection task is pinned to the thread that created the connection, or its poll is queued behind the burner: both fit; neither was tested).
3. *HTTP client pool, keep-alive, DNS, retry* -- **DNS, connect and a stale idle connection contradicted** (all long stalls reuse a connection that had been idle 1.7-2.7 s; p4: 296 rounds after 0.3-5.5 s gaps, worst 12 ms; p2: 50 bursts after 2-60 s gaps, worst call 0.73 s; the 13-15 min gap before the deletion specs was not probed, p5 was aborted without a result, and the capture makes it moot: the connection was not stale, the app did not write), **the delay is located after the pool checkout and before the socket write**: in e7 the app logs `reuse idle connection` 0.1 ms after the call starts (14 of the 30 stalls of 1 s or more of e7 and e8 have no request packet leaving the app until the call proceeds; the others have concurrent traffic from other calls, so the capture cannot attribute them), and the packet capture in the app's namespace shows no request on any connection for the whole 5.00 s of e7's failed call (25 s without one). The client's per-call limit (5 s) equals its own reqwest timeout, so the first attempt never gets to retry (by design, 13.18). The blob store client (30 s limit, same RustFS) was not compared: its calls are not timed in the app.
4. *Overlapping requests from the suite* -- **contradicted as sufficient**: the three longest stalls were lone requests in an idle system; shorter ones (1.3-2.3 s) overlap several progress reads; p1/p3 (2-3 readers, 1-3 writers, contending appenders on a prefix that grew to 1700+ segments) never stalled a single call.
5. *RustFS' own operation time under matching load* -- **contradicted**: no completed request slower than 277 ms in 7385 (list, get, put, head, versions), scanner cycles 0.1-0.8 s; standalone p0-p4 (65 min, list/get/put create-only on the real client, readers/writers/bursts/idle gaps) never exceeded 1.2 s for a single call; whole `read_all` scans took up to 2.9 s once the record held 1700 segments (growth, not a stall).
7. *Docker bridge, RustFS accept path or RustFS handling* -- **contradicted (e7, e8 captures).** Of 3 171 (e7) and 3 276 (e8) requests that left the app, every one reached RustFS (0 missing), in at most 0.14 ms (median 7 µs); RustFS' request log shows 5 ms for the same request when it arrives; no data segment was retransmitted and no connection reset in either capture of either run (0 of 7 422, 7 564 app segments and 42 397, 41 592 RustFS segments); RustFS' own health probes were answered in 0 ms inside the 5 s window.
6. *Host* -- **contradicted for CPU and IO**: measured from the cumulative PSI totals of `e5-psi.log` (1 Hz samples) over the three long e5 stalls (14:36:33-38, 14:37:03-08, 14:37:24-29): cpu `some` 0.15-0.36 %, io `some` 3.7-9.5 % (0.15-0.38 s of stalled time per 4 s of samples), io `full` 3.5-9.1 %; no scheduler delay.

**Every stall of 1 s or more in the captured runs (start UTC, operation, duration; "first packet" is the first request packet leaving the app at or after the call's start, on any connection):** e7: 16:57:09.9 `list` 2.12 s, first packet +0.00 s; 17:11:40.7 `list` 5.00 s failed, first packet +25.58 s; 17:12:03.0 `list` 3.27 s, +3.27 s; 17:12:10.6 `get` 2.77 s, +2.77 s; 17:12:17.1 `get` 2.01 s, +2.01 s; 17:12:21.6 `list` 3.27 s, +3.27 s; 17:12:26.2 `get` 1.11 s, +0.00 s; 17:12:27.2 `list` 1.30 s, +0.02 s; 17:12:27.4 `get` 1.12 s, +0.00 s; 17:12:28.5 `get` 1.25 s, +0.00 s; 17:12:30.7 `list` 2.27 s, +2.26 s; 17:12:34.3 `get` 1.13 s, +0.00 s; 17:12:35.5 `put` 1.17 s, +0.00 s; 17:12:36.8 `list` 1.35 s, +0.01 s; 17:12:38.4 `get` 1.94 s, +0.00 s. e8: 18:03:31.1 `get` 1.94 s, +1.94 s; 18:03:35.0 `get` 4.90 s, +0.12 s; 18:03:53.5 `get` 4.68 s, +4.68 s; 18:04:01.3 `list` 2.60 s, +2.60 s; 18:04:04.9 `get` 1.12 s, +0.00 s; 18:04:06.1 `get` 1.10 s, +0.00 s; 18:04:07.4 `get` 4.03 s, +0.04 s; 18:04:13.5 `list` 4.80 s, +4.80 s; 18:04:19.5 `list` 1.25 s, +0.11 s; 18:04:21.9 `get` 1.34 s, +0.00 s; 18:04:22.1 `list` 1.12 s, +0.00 s; 18:04:24.6 `list` 2.09 s, +2.09 s; 18:04:26.7 `get` 1.52 s, +1.51 s; 18:04:37.2 `list` 3.58 s, +3.58 s; 18:04:46.9 `get` 2.08 s, +2.08 s. A "+0.00" or small first packet means another call's request left at that moment, so the capture alone cannot attribute the call; the 14 rows whose first packet comes at the end of the call are the clear cases. Every e8 stall of 1.1 s or more overlaps a 100 % CPU interval of an app thread (Explanation 2).

**Finding A (stall, located to the app process, burning code not identified):** the 5 s is the recovery record's per-call limit (`IDEAPOT_RECOVERY_S3_TIMEOUT_MS`, 13.18); the command's failure is the designed fail-closed answer. What is shown: a request on a pooled connection to RustFS is handed to the client's pool and not written for 1.1-5 s (6 and 9 calls of 1 s or more in e4 and e5, 15 in each of e7 and e8, per 45-50 min Turso run); RustFS, the Docker bridge and the network are not involved (Explanations 3 and 7); each stall coincides with an app thread burning a full core (during the longest the app serves nothing else; Explanation 2). Not shown: what that code is (candidates in the app, none tested: synchronous Turso work, server-side rendering, a detached task such as the removal pass), and whether the call is queued on the burning thread itself or on a task pinned to it. No product defect is demonstrated, because the blocking code is not identified, so there is no failing test to write and no fix; the mitigation options in the Auto Run Result are for the owner to choose after the burner is found.

**Finding B (separate class, not changed here):** `material-deletion:326`/`:330` fail in a repeated run (5 of 12 per six-fold run, e2 and e3) with `RecordNotDurable` listed right after the request; and once in a full run (e8, the failing test took 16.8 s, in a run with 15 record stalls of 1 s or more, consistent with a slower detached outcome task, not measured), so 1 of the 11 full Turso runs of 12.37 (7 completed) and 12.38 (e4, e5, e7, e8). The deletion's outcome is appended by a detached task after the inner commit (`RecordingCommitPort::with_detached_outcomes`, so the answer is not held by the record store); the first progress read after the answer overlaps it (e3 trace: the read's store calls start 45 ms after the commit and interleave with the outcome task's), reads the effect without its `RequestAccepted`, and the page does not read again until the person presses the check button. Out of this ticket's scope (not a 5 s stall, changing it alters 8.x timing); recorded in `deferred`.

## Plan Change Log

## Review Triage Log

### 2026-12-20 — Review pass (thorough: blind-hunter, edge-case-hunter, verification-gap, intent-alignment)
- verdicts: 23 findings (blind 9, edge 8, gap 0, intent 6; several restate one claim) -- patch 18, defer 3, reject 2
- lenses: blind-hunter, edge-case-hunter, verification-gap (no gaps), intent-alignment
- findings:
  - `[medium]` `[patch]` Blind/edge: the plan counted more full Turso runs than the "Never" budget allows (e4, e5, e6) and the closing task asked for three more -- the runs table now names every run of this ticket (e4-e8, e6 invalid) and the Auto Run Result states that the closing runs were not started because no fix exists to prove; the budget was not exceeded beyond the two instrumented runs the ticket owner allowed (e7, e8).
  - `[medium]` `[patch]` Blind: the idle-gap explanation was marked contradicted with probes of 0.3-60 s gaps while the only correlate is a 13-15 min gap -- p5 (840 s) was aborted without a result; Explanation 3 now says so and the capture shows the stalled connection was not stale.
  - `[medium]` `[patch]` Blind/edge: "only in the first minute", "about 5 times per run" and "while the system is otherwise quiet" overclaim -- every stall of 1 s or more of e4, e5, e7, e8 is tabulated; the text says 6-15 per run, windows of 35-70 s (e4, e5) and that only the longest ones were lone requests.
  - `[medium]` `[patch]` Blind: a blocked-worker explanation was left insufficient without a follow-up -- the e8 thread sampler settles it for the stalls (a core-burning thread in all 15); the burning code is a deferred item.
  - `[medium]` `[patch]` Blind/edge: the plan pointed at an "Auto Run Result" that did not exist and the next evidence had no owner -- the section exists, the capture was taken (e7, e8) and the residual is a `deferred` entry.
  - `[medium]` `[patch]` Blind/edge: frontmatter contradicted the body (`deferred`, status, review iteration, open task boxes) -- `deferred` lists Finding B and the burning code, the two completed tasks are ticked, the review iteration is 1.
  - `[medium]` `[patch]` Blind: Row 2's "5 of 12" and "0 of 8" had no denominators or run ids -- they name the two runs (e2, e3), 2 tests x 6 repeats, and the 11 full runs (7 completed in 12.37 listed in its run table, e4, e5, e7, e8); Row 1 names its runs.
  - `[low]` `[patch]` Edge: README Row 1 said "while the system is otherwise quiet" for all stalls -- the row now says only the longest were lone requests.
  - `[low]` `[patch]` Edge: the PSI figures were misstated (`5-7 %` of 5 s is not 0.5 s) -- recomputed from the cumulative totals of `e5-psi.log`: cpu 0.15-0.36 %, io some 3.7-9.5 %; e7's: cpu 0.15 %, io some 11-12 %, memory some 7.5-8.7 % over the long stalls (no CPU wait, so not a host CPU cause).
  - `[low]` `[patch]` Edge: Row 1 isolation "rerun alone" would produce Row 2's failures under `--repeat-each` -- Row 1 now says once, without `--repeat-each`; Row 2 forbids `--repeat-each` on those specs until the race is fixed.
  - `[low]` `[patch]` Edge: acceptance criterion 1 (each stall traced) was ticked with four stall rows -- the table now lists every stall of 1 s or more of the four runs with a packet-level attribution for the instrumented ones.
  - `[low]` `[patch]` Intent: the README row said "diagnosed" while the sub-cause was unresolved -- it says "located to the app process, burning code unidentified".
  - `[low]` `[patch]` Intent: no regression for matrix row 3 -- `a_deletion_request_waiting_on_the_record_holds_nothing_other_commands_need` added; it passes on the current code and fails (5 s timeout) under a mutation that holds one lock across the record call in `commit`, `acquire_command_guard` and `lookup_idempotent`.
  - `[low]` `[patch]` Intent/edge: the 12.37 failures were not mapped to this class -- README Row 1 and the plan state that `:92`, `:334`, `:338` of 12.37's closing 2, closing 3 and final 1 are the same class (5 s record timeouts logged in every full Turso run of 12.37, 0-4 per run).
  - `[medium]` `[defer]` Blind: Finding B is a product race filed as a flake; no failing test, ticket or fix plan -- recorded as a `deferred` entry with the e8 full-run occurrence; the fix changes 8.x timing and needs its own ticket and failing test first; the row-2 isolation text no longer hides it.
  - `[low]` `[defer]` Blind: no permanent per-call latency log on `S3RecoveryRecord::call` -- a slow-call warning is a product change without a demonstrated defect; the instrumentation stays in the run-owned worktree (removed) and is described in the plan.
  - `[medium]` `[defer]` Intent: no three consecutive clean Turso runs and no PG run at one revision -- not started: no fix exists to prove and the cause is not fully identified; the plan's deferred entry names the next evidence (a user-space stack of the burning thread).
  - `[low]` `[reject]` Intent: the blob store client and a fast path were not compared -- the delay is before the socket write inside the app and RustFS answered every request in about 5 ms, so a comparison with another client cannot change the verdict.
  - `[false]` `[reject]` Intent: Finding B is a scope addition -- it is recorded, not fixed, which the ticket asks for ("record unrelated failures separately").

### 2026-12-20 — Second pass (instrumented runs e7, e8)
- verdicts: 0 new findings; the thread sampler and captures were reviewed against the run logs by the builder (every stall of e8 matched to an app CPU interval, 0 of 6 447 requests lost on the wire).

## Verification

**Commands:**
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso` (three consecutive) and `pg` -- expected: zero material-deletion failures, or the actual counts recorded.
- `cargo xtask verify`; in `e2e`: `npm run check:helpers`, `npm run typecheck` -- expected: success.
- `cargo test --workspace --no-fail-fast` -- only if product code changed.

## Auto Run Result

**Blocked: stall located to the app process, the code that burns the CPU is not identified, no product defect demonstrated, no fix.**

- Located (e7, e8; Explanations 2, 3, 7): the 1-5 s is spent after the request is handed to a pooled connection and before it is written to the socket, inside the app; each stall of e8 coincides with an app thread named `server` using a full core; RustFS, the Docker bridge and the network are exonerated by captures in both namespaces. The command's HTTP 500 after 5.0 s is the designed fail-closed answer to the record's per-call limit (8.x), unchanged.
- Not identified: what the burning thread runs and how the call depends on it. The only tool left for that is a user-space stack of the burning thread during a stall (a `gdb`/`perf` sidecar with `SYS_PTRACE` in the app's PID namespace, triggered by the sampler); it needs a third instrumented full run, beyond this ticket's budget.
- Mitigation options for the owner, none applied (the ticket forbids a longer timeout, a retry, a skipped test or a weaker assertion, and the code is not identified): (1) find and move the CPU-bound work off the threads that drive store connections (`spawn_blocking`, its own thread); (2) give the recovery-record client its own runtime (a dedicated `reqwest` executor) so its connection tasks never share a thread with request handling; (3) in the gate, none that is not a retry. Fail-closed deletion semantics do not change with any of them.
- Product and tests: no product code changed. One test added (`crates/application/tests/recovery_commit.rs`, matrix row 3): it passes on the current code, which is the valid regression for "an independent request finishes while a store call is held open"; under a mutation that holds one lock across the record call in `RecordingCommitPort::commit`, `acquire_command_guard` and `lookup_idempotent` it fails at the 5 s timeout (observed, the mutation was reverted).
- Review: first-pass 23 findings triaged above (patch 18, defer 3, reject 2). README rows 1 and 2 reworded with the run counts.
- Full Turso runs of this ticket (the ticket's budget counts e4-e6; e7 and e8 were the two instrumented runs allowed to this continuation): e4 clean, e5 `:92`, e6 invalid, e7 `:92`, e8 `:326`; 12.37's 7 completed: 3 with `material-deletion` failures. Closing runs (three consecutive clean Turso runs and one PG run at one revision) were not started: there is no fix to prove, and a clean run proves nothing about a stall that occurs in 1 of 2 runs. No fix is claimed.
- Residuals: the burning code (deferred entry); Finding B (deferred entry, own ticket and failing test first); `/tmp/t1238/wt/e2e/test-results` holds root-owned files from the 12.38 containers and cannot be removed without root (left in place).
- Note added by 12.40 (2026-12-21, plan state unchanged): the burning code is identified in the 12.40 plan (Dioxus serve threads running Turso's scan for `ledger_head`, about 69 % of the burn stack samples of three instrumented full runs); the statement was changed at `23b7bed`, and three consecutive clean full Turso runs and one clean full PG run followed at that commit (12.40 Auto Run Result).
- Close (2026-12-22, by supersession, not as met): the epic's `Assumption (2026-12-22)` decides that 12.41's independence test and latency measurements replace per-stall attribution for 12.38 and 12.40. Acceptance criterion 1 (each stall traced with operation, timing and attribution) and the per-stall owner attribution are superseded by 12.41 (independence tests red on the baseline `04267c1`, green after `5a55b02`, `e3b0312`, `7915c58`; latency before/after numbers in the 12.41 plan; full Turso 374/374 and PG 374/374 at `7915c58`). They were not met here. The closing-runs task stays unticked: the runs that count are 12.41's. Still unexplained: `claim-drafts:235` and the first 12.40 smoke run (4 of 9 failed); the remaining `read_attention_reflected` stalls of 1 s or more (unchanged by 12.41; per-topic loop, deferred); the detached-outcome race on `material-deletion:326`/`:330` (Finding B, a separate finding, deferred; the first progress read can see the request before its `RequestAccepted` is appended, and it showed once more in the 12.41 review runs as a known flake in the README).
- Earlier status note (2026-12-21, then blocked): 12.40 identified the dominant burning code (the `ledger_head` full table scan inside Turso `step` on the Dioxus serve-pool threads, about 69 % of the burn samples), but this ticket's open parts remain: the per-stall attribution of a stalled call to the thread that owns its connection (five fully traced stalls and a production stall matched to its connection owner are open in the 12.40 plan), the structural dependency of the recovery-record client on busy serve threads (unchanged, no held-work independence regression can pass yet), and the detached-outcome race of Finding B (`material-deletion:326`/`:330`, deferred).
