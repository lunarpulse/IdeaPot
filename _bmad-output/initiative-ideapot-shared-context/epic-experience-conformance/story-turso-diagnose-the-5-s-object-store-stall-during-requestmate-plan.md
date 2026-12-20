---
title: '12.38 Turso: diagnose the 5 s object-store stall during RequestMaterialDeletion'
type: 'bugfix'
ticket: '38'
created: '2026-12-20'
status: blocked
baseline_revision: 'f13c0bc7c1ad1c115752e9ec221db78b0eb5f9b4'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: []
deferred:
  - summary: >-
      The outcome append of a deletion request runs in a task after the commit, so the first progress read after the answer can list
      the request without its RequestAccepted and the page keeps "does not yet durably hold this deletion" until the person presses check.
    evidence: |-
      Reproduced in 5 of 12 runs of material-deletion:326/:330 under --repeat-each=6 (e2, e3); e3 trace shows the read's store calls
      interleaving with the outcome task's. Not seen in 8 full-suite runs. A fix changes 8.x timing (inline outcome holds the answer for
      the record's round trips) or the page (read again while the only open reason is the record), so it needs its own ticket and a
      failing test first.
    location: >-
      crates/application/src/recovery_commit.rs (with_detached_outcomes), crates/web deletion progress row
    severity: medium
  - summary: >-
      A scheduler probe per runtime worker (or tokio per-worker busy time) was not run, so a blocked worker is not excluded for the 1.3-1.7 s
      recovery-record stalls.
    evidence: |-
      The single 20 ms probe task saw a 1.66 s delay once (with a 1.6 s Turso barrier wait) and no delay inside any of the 15 store stalls
      of e4 and e5; one blocked worker would delay only the tasks queued on it. Settled by a probe task per worker or per-worker
      busy-duration metrics in a full Turso run.
    location: >-
      crates/server/src/main.rs, crates/adapters/src/turso/commit.rs
    severity: low (unverified)
  - summary: >-
      Where the 4-5 s delay of a request on a pooled RustFS connection sits (client write, Docker bridge, RustFS connection handling) is
      not established.
    evidence: |-
      The request is absent from RustFS' request log until the stall ends. Settled by a packet capture in the RustFS namespace and
      /proc/net/tcp samples (queues, retransmit timers) of both containers during a full Turso run; the one capture attempt (e6) was
      invalid, the closing run records the second attempt.
    location: >-
      docker-compose.yml rustfs-turso, crates/adapters/src/recovery_s3.rs
    severity: medium (unverified)
blocked_at: "2026-12-20"
blocked_reason: "stopped at request budget: review triage, row-3 test, verification and closing runs not done; stall localized before RustFS, sub-cause unresolved"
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
- [ ] `crates/application/tests/recovery_commit.rs` -- add one test, `a_deletion_request_waiting_on_the_record_holds_nothing_other_commands_need` (matrix row 3): give `Inspecting` an optional gate (two `tokio::sync::Notify`: `entered`, `release`) consulted at the top of `append` only when armed and only for a batch that holds a deletion effect; arm it, drive `w.commit.commit(batch)` for a `deletion_batch` as a pinned future polled with `tokio::select!` until `entered` fires (no spawn, no sleeps), then with that future still pending assert that an independent command (`w.membership(1, MembershipAction::Admit)`), `w.commit.lookup_idempotent` of another key and `w.commit.acquire_command_guard` of another key all finish (wrap only these three in `tokio::time::timeout(Duration::from_secs(5), ..)` so a retained lock fails the test instead of hanging it), assert the held request has not committed yet (`w.ledger.event_count()` unchanged by it), then `release.notify_one()` and assert the held commit returns `Ok`, its event is in the ledger exactly once, the record holds its effect exactly once and `ledger_len_at_append` shows the append arrived before the event. Do not change any other test and no product code.
- [ ] `README.md` -- replace the `material-deletion.spec.ts:92` row of "Known non-deterministic results" with the row named "Row 1" in Design Notes and add the row named "Row 2" directly below it; change nothing else in the file.
- [ ] Closing runs at the committed revision: three consecutive full Turso runs and one full PG run, or the actual counts; the final record states the counts and what remains unresolved and claims no fix.

**Acceptance Criteria:**
- Given the unchanged baseline, when the stalls are traced, then the plan names for each the exact operation, whether and when it reached the store, what else the app served, and whether a command returned 500 or only a progress read timed out.
- Given each explanation, when it is tested, then its verdict and the observation behind it are recorded.
- Given no demonstrated defect, when the plan is closed, then no product code, timeout, retry or assertion changed and the README names what is and is not known.
- Given the final revision, when the closing runs finish, then the counts are recorded; a fix is not claimed from clean runs alone.

## Design Notes

README rows: each row is one Markdown table line `| Result | Cause | Isolation | Owner |`, the four cells below in order. Cell text is verbatim (the backticks are Markdown code spans of the README); the closing runs' counts are added to the cells at the closing commit, not now.

Row 1
- Result: `material-deletion.spec.ts:92` and `:334`/`:338` fail in full Turso runs (3 of 6 in 12.37, 1 of 2 instrumented runs in 12.38)
- Cause: **diagnosed, sub-cause unresolved** (12.38): the `RequestMaterialDeletion` command or a progress read waits 4-5 s on a call to the recovery record (`list recovery/segments` or a segment read) on a reused pooled connection while the system is otherwise quiet; RustFS' request log shows no request from anyone in that window and 5 ms for the same request when it arrives, its handling never exceeded 277 ms in 7385 requests, and the app runtime, the host and the Turso adapter show no matching delay; a standalone probe of the same client against the same RustFS (65 min) never stalled a call over 1.2 s. The 5 s is the record's per-call limit, so the command answers 500 and writes nothing (8.x); no product defect is demonstrated. Evidence: 12.38 plan, Implementation Notes
- Isolation: rerun alone; two failing runs are a real failure
- Owner: e2e gate maintenance (12.38 follow-up)

Row 2
- Result: `material-deletion.spec.ts:326`/`:330` fail when the three deletion specs run with `--repeat-each=6` (5 of 12 each time), not in full runs (0 of 8)
- Cause: the outcome of a deletion request is appended by a task after the commit, so the first progress read after the answer can see the request without its `RequestAccepted`; the page lists "The recovery record does not yet durably hold this deletion" and does not read again until the person presses check; deferred in 12.38 (Implementation Notes, Finding B)
- Isolation: run these specs once per invocation, not with `--repeat-each`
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

**Where the stalls fall:** the calls that reach the 5 s limit (and every stall over 3.9 s) fall in `material-deletion.spec.ts`, 13-45 s after it starts, which is also the first deletion activity after an idle gap of 13-15 min; the `deletion-*` specs 5 min into the run have one 2.3 s stall in e5 and none in e4; both instrumented runs have 17 deletion commands (4 early, 13 in `material-deletion.spec.ts`); e1-e3 (same specs, fresh stack, 450+ progress reads) never stall.

**Explanations, one variable at a time:**
1. *The command holds a libSQL connection, transaction or write lock while awaiting the store* -- **contradicted.** `acquire_command_guard` is an OS file lock plus an in-process one, no DB transaction; the append precedes `begin_immediate`; no Turso commit was in progress during the 5.0 s of e5 (the instrumented Turso commits over 150 ms, 18 in e5, all fall outside every store stall).
2. *Synchronous Turso work blocks a runtime worker* -- **real but not the cause of these stalls.** Turso `begin_immediate`/barrier waits of up to 2.6 s exist (e5: 18 commits over 150 ms), and one coincides with a 1.66 s scheduling-probe delay at 14:30:49 (a worker was blocked), but none of the 9 e5 and 6 e4 store stalls has a probe delay in its window, the app answered other requests during the e4 stalls and was idle during the long e5 ones. The single probe task cannot see one blocked worker: insufficient to exclude it for the short (1.3-1.7 s) stalls.
3. *HTTP client pool, keep-alive, DNS, retry* -- **DNS and connect contradicted** (all long stalls are reused connections), **stale idle connection contradicted for an idle server** (p4: 296 rounds of two concurrent calls after 0.3-5.5 s idle gaps, worst round 12 ms; p2: 50 bursts after 2-60 s gaps, worst single call 0.73 s), **insufficient for the rest**: the request is not visible to RustFS until the end of the stall, so the delay is between pool checkout and RustFS' HTTP layer (client write, connection or network, RustFS accept loop); the client's per-call limit (5 s) equals its own reqwest timeout, so the first attempt never gets to retry. The blob store client (30 s limit, same RustFS) cannot be compared: its calls are not timed in the app.
4. *Overlapping requests from the suite* -- **contradicted as sufficient**: the three longest stalls were lone requests in an idle system; shorter ones (1.3-2.3 s) overlap several progress reads; p1/p3 (2-3 readers, 1-3 writers, contending appenders on a prefix that grew to 1700+ segments) never stalled a single call.
5. *RustFS' own operation time under matching load* -- **contradicted**: no completed request slower than 277 ms in 7385 (list, get, put, head, versions), scanner cycles 0.1-0.8 s; standalone p0-p4 (65 min, list/get/put create-only on the real client, readers/writers/bursts/idle gaps) never exceeded 1.2 s for a single call; whole `read_all` scans took up to 2.9 s once the record held 1700 segments (growth, not a stall).
6. *Host* -- **contradicted for CPU and IO**: PSI cpu `some` 0.00-0.07, io `some` 5-7 % (about 0.5 s per 5 s) across the e5 failing stall; no scheduler delay.

**Finding A (stall, unresolved sub-cause):** the 5 s is the recovery record's per-call limit (`IDEAPOT_RECOVERY_S3_TIMEOUT_MS`, 13.18); the command's failure is the designed fail-closed answer, nothing in the command, the Turso adapter, the commit hook or the progress read is shown to hold or lose the request. What is shown: a pooled connection to RustFS does not deliver a request for 1.3-5 s in a quiet system, about 5 times per 50-min Turso run, only in the first minute of `material-deletion.spec.ts`. Not shown: whether the client, the Docker bridge or RustFS' connection handling delays it (a packet capture of the RustFS namespace and `/proc/net/tcp` samples during the closing run are the next evidence, see Auto Run Result).

**Finding B (separate class, not changed here):** `material-deletion:326`/`:330` fail in a repeated run (5 of 12 per six-fold run, e2 and e3) with `RecordNotDurable` listed right after the request; 0 of 8 runs of the full suite. The deletion's outcome is appended by a detached task after the inner commit (`RecordingCommitPort::with_detached_outcomes`, so the answer is not held by the record store); the first progress read after the answer overlaps it (e3 trace: the read's store calls start 45 ms after the commit and interleave with the outcome task's), reads the effect without its `RequestAccepted`, and the page does not read again until the person presses the check button. Out of this ticket's scope (not a 5 s stall, changing it alters 8.x timing); recorded in `deferred`.

## Plan Change Log

## Review Triage Log

## Verification

**Commands:**
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso` (three consecutive) and `pg` -- expected: zero material-deletion failures, or the actual counts recorded.
- `cargo xtask verify`; in `e2e`: `npm run check:helpers`, `npm run typecheck` -- expected: success.
- `cargo test --workspace --no-fail-fast` -- only if product code changed.

## Auto Run Result

**Blocked: run stopped at its request budget before review triage, the matrix-row-3 test and the closing runs.** Diagnosis done (see Implementation Notes): the 4-5 s is the recovery record's per-call limit; the stalled request is absent from RustFS' request log until the stall ends; no product defect demonstrated; sub-cause (client write, bridge, or RustFS connection handling) unresolved. README rows 1 and 2 are updated. Not done: review-lens triage (first pass: 23 findings, patches listed in the transcript only), the `recovery_commit.rs` row-3 test, `cargo xtask verify`, the e2e helper checks, and the closing runs (3 Turso + 1 PG); extra full Turso runs used: 3 of 3 (e6 invalid). No fix claimed.
