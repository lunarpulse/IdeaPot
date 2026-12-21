---
title: '12.40 Turso: identify the code behind the 100% CPU `server` thread during app stalls'
type: 'bugfix'
ticket: '40'
created: '2026-12-21'
status: in-review
baseline_revision: '94f611792547fe824ab0525b0ffa5299014a6e99'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: []
deferred:
  - summary: >-
      Recovery-record calls still share single-thread runtimes with synchronous Turso work: a call waits for the synchronous work of the serve thread that drives its pooled connection (or its caller's thread), whatever that work is.
    evidence: |-
      probe1240b with the real S3RecoveryRecord: 2 800 ms for 3 s of synchronous work on the connection's thread, 2 861 ms with the real ledger_head loop, 3 000 ms when the caller's own thread is busy, 0 ms when the client is driven through a separate multi-thread runtime; e2/e3 connection-owner logs show the store's connections in the epoll sets of serve threads. The 12.40 fix removes the dominant work (about 69 % of the burn), not the dependency.
    location: >-
      crates/adapters/src/recovery_s3.rs (client construction and call), crates/adapters/src/turso (synchronous Statement::step inside async fns), dioxus-server LocalPoolHandle
    severity: high (mitigation untested)
  - summary: >-
      About 31 % of the serve-thread burn remains after the scan is fixed (a new Turso connection per port call, the per-topic loop of read_attention_reflected, other statements), and most of the 3 300-3 600 burned thread-seconds per run are not in completed requests (completed read_attention_reflected calls total about 126 s).
    evidence: |-
      e1-e3 stack shares: ledger_head 69 %, connection open/drop 11-12 %, other statements 9-10 %, other 8 %; whether requests abandoned by the browser keep running on their pinned thread, or the loop is long, is not established.
    location: >-
      crates/application/src/services/attention/mod.rs (read_reflected), crates/adapters/src/turso/topic_store.rs (catch_up_topic_projections), crates/adapters/src/turso/mod.rs (connect)
    severity: medium
  - summary: >-
      The dependency of each individual stalled call on its connection owner is not traced: e2 and e3 carry owner logs but no record-call timing, e1 has timing but no owner logs.
    evidence: |-
      The Docker test-kit-builder cargo cache mount is shared by every checkout under the same path /src, and Cargo's mtime check reused an ideapot-adapters artifact built without the diagnostics. A per-call connection id (a log line from the HTTP connector) in one more instrumented full run would settle it.
    location: >-
      Dockerfile (test-kit-builder cache mount), crates/adapters/src/recovery_s3.rs
    severity: medium (unverified)
  - summary: >-
      The detached-outcome race of 12.38 (Finding B: the first progress read after a deletion request can list it without its RequestAccepted) is not changed here.
    evidence: |-
      Recorded in the 12.38 plan (material-deletion:326/:330 under --repeat-each, once in a full run); a fix changes 8.x timing and needs its own ticket and failing test first.
    location: >-
      crates/application/src/recovery_commit.rs (with_detached_outcomes), crates/web deletion progress row
    severity: medium
  - summary: >-
      claim-drafts.spec.ts:235 failed once in e3 ("Remaining questions: 9", expected 10) and the first instrumented smoke run of material-deletion.spec.ts failed 4 of 9 once; neither is explained.
    evidence: |-
      Neither recurred (smoke2 9 of 9, clean-HEAD control 9 of 9, e1 and e2 clean for claim-drafts); their windows were not analyzed against the serve-thread burn.
    location: >-
      e2e/claim-drafts.spec.ts:235, e2e/material-deletion.spec.ts
    severity: low
---

<intent-contract>

## Intent

**Problem:** In full Turso Compose e2e runs a call to the recovery record waits 1-5 s after its HTTP request was handed to a pooled connection and before it is written to the socket (12.38: 15 such stalls in each of two instrumented runs, none on the wire, RustFS and the bridge exonerated). During all 15 stalls of one run one or more threads named `server` used a full core while the Tokio workers slept. Nobody has seen what that thread runs or why the call depends on it; the stalls fail deletion specs (`material-deletion:92/:334/:338`, `data-processing-approval:177`) and keep 12.37 and 12.38 blocked.

**Approach:** Take symbolized user-space stacks of the busy thread during at least five distinct stalls of 1 s or more (a diagnostic build with an in-process sampler in a clean run-owned worktree, at most three instrumented full Turso runs), establish who owns the thread and what releases the call, and correlate each stack with the stalled call's timing. A product defect gets a failing deterministic regression at the layer that owns the dependency, then a minimal fix, then the 12.37 closing runs; an external cause is recorded with its mechanism and mitigation options.

## Boundaries & Constraints

**Always:** One Compose stack at a time through `scripts/verify-browser.sh` with a run-owned env file and a `.owned` evidence directory; every instrumented build, sampler, debug-symbol setting and compose override lives in the clean worktree `/mnt/build/wt-ideapot-t1240` or run-owned files, never in the committed product code or compose files; a recovery-store error still refuses the deletion without committing or reporting success; every claim ends supported, contradicted or insufficient with the observation behind it.

**Never:** A longer timeout, a retry, a skipped test or a looser assertion as the fix; a cause claimed from elapsed time or task counts alone; a fix claimed from clean runs alone; more than three instrumented full Turso attempts (invalid ones count); an edit of `.env`, `/mnt/build/cargo` or `/mnt/build/cargo-ra`; a change to the state of tickets 12.37 and 12.38.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Store answers | `RequestMaterialDeletion` with the record reachable | committed, result returned, outcome appended | No error expected |
| Store call held in the dependency the stack names (only if a defect is confirmed) | the identified work is held in progress | an unrelated request finishes while it is held; the held store call waits only on what the evidence shows | Not applicable |
| Store fails | the record append errors or times out | the command fails closed: no event committed, no success reported | the existing retryable `Unavailable` answer, unchanged |

</intent-contract>

## Code Map

- `crates/server/src/main.rs` -- builds the startup runtime (`worker_threads(2)`) that runs `compose_turso` and `with_recovery_record`; `dioxus::serve` then builds its own runtime; dioxus-server 0.7.9 `src/server.rs` makes a `tokio_util::task::LocalPoolHandle` of `available_parallelism()` pinned threads (server functions and SSR run there, `src/serverfn.rs:76`, `src/ssr.rs:424`). Their threads are unnamed and so inherit the process name `server`.
- `crates/adapters/src/recovery_s3.rs` -- `S3RecoveryRecord::call` bounds every store call by `IDEAPOT_RECOVERY_S3_TIMEOUT_MS` (5 s); `retry_config`; `connect` builds the `object_store` S3 client (reqwest/hyper pool).
- `crates/application/src/recovery_commit.rs`, `crates/application/src/services/material_deletion.rs`, `deletion_progress.rs` -- the callers (command, progress read); read only unless a defect is confirmed.
- `crates/application/tests/recovery_commit.rs` -- existing coverage of the fail-closed rows and the 12.38 "independent requests finish while a store call is held" test.
- `scripts/verify-browser.sh`, `docker-compose.yml`, `Dockerfile` -- the runner and the stack; unchanged in the repo (instrumentation only in the worktree copy).
- Prior evidence: `/tmp/t1238` (run7.sh/run8.sh, thread sampler, probe.sh, pcap_parse.py, e8 samples), 12.37/12.38/12.39 plans.

## Tasks & Acceptance

**Execution:**
- [ ] Tool check: record which stack-capture tools the host (perf, gdb, eu-stack, ptrace policy) and the app image (debian bookworm-slim, no debugger) support and choose with the evidence.
- [ ] Worktree `/mnt/build/wt-ideapot-t1240` (uncommitted diagnostics): in-process sampler thread (per-thread CPU scan of `/proc/self/task`, `tgkill` of a signal at a thread that burns a core, raw frame capture without allocation, symbolization offline against the unstripped binary), store-call timing in `S3RecoveryRecord::call`, line-table debug info in the Dockerfile build.
- [ ] Up to three instrumented full Turso runs; per stall record operation, app start/end timestamps, thread id, executing functions, and when the busy work ends; at least five stalls of 1 s or more with stacks.
- [ ] Ownership and mechanism: who owns the thread, what the stalled call waits on and what releases it; separate independent work from dependency.
- [ ] Product defect: failing deterministic regression first at the owning layer, minimal fix, `cargo test --workspace --no-fail-fast` once, then three consecutive clean full Turso runs and one full PG run on the uninstrumented revision. External cause or no defect: record the mechanism, evidence and mitigation options, claim no fix.
- [ ] `crates/adapters/src/turso/commit.rs`, `ledger.rs`, `topic_store.rs` -- one shared `ledger_head(connection)` (with its SQL as a `const`) replaces the four copies of `SELECT COALESCE(MAX(sequence_number),0) FROM events`; first with the current SQL and a test that fails on it (the plan of the statement scans the `events` table: `Rewind`/`Next` opcodes; head 0 on an empty ledger and the highest sequence number otherwise), then the minimal fix: `SELECT MAX(sequence_number) FROM events` with a NULL read as 0 in Rust -- the same answer, one seek.
- [ ] README "Known non-deterministic results" rows updated with what is shown; deferred items recorded separately (including the detached-outcome race).

**Acceptance Criteria:**
- Given instrumented full Turso runs, when five stalls of 1 s or more are analyzed, then each has a symbolized stack of the busy thread with operation, timestamps, tid and end of the busy work, or the plan says what prevented it.
- Given the stacks, when the mechanism is stated, then the plan names the code, why the call waits on it and what releases it, each as supported, contradicted or insufficient.
- Given a confirmed defect, when the regression runs on the baseline code, then it fails, and it passes after the minimal fix while a store error still refuses the deletion.
- Given no confirmed defect or an external cause, then no timeout, retry, skip or assertion changed and the options are recorded.
- Given the plan closes, then the closing runs' real results are recorded and a fix is not claimed from clean runs alone.

## Implementation Notes

Diagnostic code, written by edit-only subagents in `/mnt/build/wt-ideapot-t1240` (never committed; the worktree is removed with this run, its sources are described here), compiled and run by the orchestrator; its output is the Evidence section below. Rounds: (1) `diag1240.rs` sampler, record-call timing, Dockerfile symbols; (2) connection-owner logging and `probe1240`; (3) `probe1240b`; the product change was written afterwards in the main checkout. Round 2 and 3 details:
- `crates/server/src/diag1240.rs`: `learn_epoll` records, on every 100 ms scan, the epoll fd (first syscall argument, hex) of each thread whose `/proc/self/task/<tid>/syscall` shows `232`/`281` and prints `DIAG1240 ep <unix_us> <tid> <epoll_fd>` for each new or changed mapping; `report_connections` runs every 500 ms, takes sockets with remote port `2328` from `/proc/self/net/tcp` (and `tcp6`), maps inodes to fds via `/proc/self/fd`, reads `tfd:` lines of every `anon_inode:[eventpoll]` fdinfo, and prints `DIAG1240 conn <unix_us> <fd> <epoll_fd or -> <owner tid or ?>`.
- `crates/adapters/examples/probe1240.rs` (+ `[[example]]` with `required-features = ["turso"]` in the worktree `crates/adapters/Cargo.toml`): refuses an existing path, migrates with `ideapot_adapters::turso::migrate`, inserts `<rows>` `events` rows (stream per 10 rows, 700-byte payload, 32-byte hashes) in transactions of 1000, prints `EXPLAIN` rows of the first query, then min/median/max microseconds of the three latest-sequence queries on fresh `connect` connections, sequentially (20 runs) and from 8 threads with their own current-thread runtimes (20 runs each).
- `crates/adapters/examples/probe1240b.rs` (+ `[[example]]` with `required-features = ["turso", "s3"]`): the real `S3RecoveryRecord` against a local S3 stub, five scenarios printed as `PROBE1240B <name> <ms>` (idle, owner busy, owner busy with the head read, owner idle and caller busy, dedicated driver runtime).

### Evidence (orchestrator; all runs host-local under `/tmp/t1240`, instrumented builds from the clean worktree `/mnt/build/wt-ideapot-t1240` at the baseline `94f6117`, never committed)

**Tool check.** No `perf`, `gdb`, `eu-stack`, `pstack`, `strace` on the host; `perf_event_paranoid=2`, `ptrace_scope=1`, not root; the app image is `debian:bookworm-slim`. Chosen with that evidence: the in-process sampler (`SIGPROF` to the burning thread, glibc `backtrace`, offline `addr2line` against the unstripped binary extracted from the image, line tables via `CARGO_PROFILE_RELEASE_DEBUG`). It works: 66 894, 72 728 and 69 748 stack samples in e1, e2, e3, symbolized to function names (line numbers print as `??`, the inlined chain is intact).

**Runs.**

| Run | Scope | Result |
|---|---|---|
| smoke (narrow, not counted) | instrumented, `material-deletion.spec.ts` alone, first run after the build | 5 passed, 4 failed (`:30`, `:92`, `:150`, `:330`: the row said "Removing, not confirmed yet" for 15 s); no burn of 8 ticks per 100 ms was seen in it; not reproduced: a clean-`HEAD` control of the same spec (`/mnt/build/wt-ideapot-t1240c`) 9 of 9, an instrumented rerun (smoke2) 9 of 9; recorded as an unexplained first-run failure |
| e1 (instrumented, full Turso, 2950 s) | baseline + sampler + record-call timing | 369 passed, 1 failed (`understanding-journey.spec.ts:268`, the known class), 4 `sharing-defaults` did not run; 3 record calls of 1 s or more |
| e2 (instrumented, full Turso, 3326 s) | + connection-owner logging | 374 passed; the record-call timing was missing from this binary (see Instrumentation defect), so its stalls come from the app's request log |
| e3 (instrumented, full Turso, 2974 s) | same binary as e2 | 368 passed, 2 failed (`material-deletion.spec.ts:334`: `RequestMaterialDeletion` answered 500 after 5.057 s; `claim-drafts.spec.ts:235`: "Remaining questions: 9", expected 10, after a reload; its window was not examined), 4 did not run |

Three of the three instrumented full Turso attempts are used. Stack samples per run were taken for every thread that used 8 or more CPU ticks (80 %) in a 100 ms interval, every 50 ms for as long as it burned (e1: 33 449 burn intervals, 3 345 thread-seconds, 848 bursts of 1 s or more, longest 14.3 s; e2: 36 364, 3 636, 1 002, 13.6 s; e3: 34 874, 3 487, 868, 16.0 s).

**Instrumentation defect (e2, e3).** The binaries of e2 and e3 lack the `DIAG1240 s3` timing although the worktree source has it (`strings` finds the format in e1's binary, not in e2's or e3's). Cause, from the build: the Docker `test-kit-builder` stage compiles in a cache mount shared by every checkout (`/src/target-test-kit`, same path), the clean-`HEAD` control build (no diagnostics) ran between e1 and e2 and left an `ideapot-adapters` artifact newer than the unchanged `recovery_s3.rs`, so Cargo reused it. The sampler and connection logging (crate `ideapot-server`, edited after) were compiled. So e2 and e3 carry no record-call timings; their stalls are taken from the app's own request log (`duration_s`) and, for e3, the logged `object_store::client::retry ... Timeout`. The closing builds are checked with `strings | grep -c DIAG1240` (expected 0).

**Stalls with stacks of the busy thread (six requests, three episodes).** "Burning" = thread with 8 or more ticks per 100 ms.

| # | Run, time (UTC) | Operation | Start - end | Caller tid (start/end) | Burning threads in the window and what runs on them | When the busy work ends |
|---|---|---|---|---|---|---|
| 1 | e1 06:02:16.8 | recovery record `get segment` | 16.835 - 18.024 (1 189 ms, ok) | 246/246 | tids 247-255, comm `server`; every sampled stack is `read_attention_reflected` -> `AttentionService::read_topic_once` -> `TursoTopicStore::catch_up_topic_projections` -> `ledger_head` -> `turso::Statement::step` -> `BTreeCursor::next`/`read_page` -> `pread`, or `ShmWalCoordination::find_frame` -> `ensure_mapped_frame_index_blocks` -> `parking_lot::RawRwLock::lock_exclusive_slow` | tids 251, 254 stop at 16.87, 247-250, 253 at 18.07, 252 at 18.77; the call returns at 18.024 |
| 2 | e1 06:02:18.4 | recovery record `list` (progress read; HTTP 200 after 5.097 s) | 18.360 - 23.362 (5 002 ms, err: the 5 s limit) | 255/255 | tids 246-254, 256 burning with the same stacks (tid 255 itself never burns in the window) | 247 stops at 20.27, 249 at 21.37, 248 at 23.37, 250, 253, 254 at 23.47; the call fails at 23.362 |
| 3 | e1 06:02:18.4 | recovery record `get segment` (second progress read; HTTP 200 after 5.132 s) | 18.385 - 23.385 (5 000 ms, err) | 251/251 (tid 251 burns only until 18.27, then idle) | the same threads | the same; the call fails at 23.385 |
| 4 | e2 07:02:06.1 | `RequestMaterialDeletion` (`submit_workbench`, HTTP 200 after 4.468 s) | 06.067 - 10.535 | not recorded | tids 246, 249, 251, 248, same stacks (`read_attention_reflected` -> turso `step`) | not sampled to its end; of the four connections to the object store in that window two belong to tid 246, which burned in 8 of 9 connection samples |
| 5 | e3 07:55:48 | `RequestMaterialDeletion` (HTTP **500** after 5.057 s; `object_store::client::retry ... Timeout`, the spec fails at `:334`) | 48.003 - 53.060 | not recorded | tids 247-252 with the same stacks (e.g. tid 252: 111 samples, 95 under `query`, 10 under dropping a `turso::Connection`) | not checked (sampled to 53.3, burn present throughout) |
| 6 | e3 07:56:15 | `read_workbench_deletion_progress` (HTTP 200 after 6.421 s) | 15.405 - 21.826 | not recorded | tids 247-251 with the same stacks | not checked |

**What runs on the busy thread.** In every sampled window the stack bottom is `tokio_util::task::spawn_pinned::LocalPool::spawn_pinned` -> `dioxus_server::serverfn::ServerFunction::make_handler` -> `ideapot_web::attention::read_attention_reflected` (the home attention list: `AttentionService::read_reflected` with no scope reads every topic the viewer may see, `crates/application/src/services/attention/mod.rs`) -> a port call into `TursoTopicStore` (`workbench_snapshot`, `topic_access_snapshot`, `session_facts`, ...) -> `catch_up_topic_projections` -> `ledger_head` -> `ideapot_adapters::turso::commit::query` -> `turso::Statement::step`. The `server` threads are `tokio-util`'s `LocalPoolHandle` worker threads (dioxus-server builds one per `available_parallelism()`, 32 here), created with `std::thread::spawn` and no name, so they inherit the process name `server`: not Rayon, not the blocking pool, not a Turso-owned thread. Share of the stack samples under `ledger_head`: e1 69.5 % of 66 893, e2 68.6 % of 72 715, e3 69.3 % of 69 746; opening and dropping a `turso::Connection` per call 11-12 %; the rest 19-20 % (`query` of other statements 9-10 %, other 8 %); `verify_reconstructed_event_payload` 0.3 %.

**Why `ledger_head` burns.** `SELECT COALESCE(MAX(sequence_number),0) FROM events` is compiled by Turso 0.8.3 (the version in `Cargo.lock`) to `OpenRead`, `Rewind`, `RowId`, `AggStep`, `Next`: a scan of every row; `SELECT MAX(sequence_number) FROM events` and `ORDER BY sequence_number DESC LIMIT 1` seek the last row. `probe1240` (real schema and migrations, 700-byte payloads, fresh connection per query): 20 000 rows 7.1 ms against 25 µs, 200 000 rows 66.5 ms against 24 µs; eight threads in parallel 9.8 ms (20 000) and 80.7 ms (200 000) median. The failing-first regression (below) shows the same plan on the repository's own statement. `step` is synchronous: it runs inside the poll of the server function, on its pinned thread, and holds that runtime for the whole query. Completed `read_attention_reflected` calls average 0.062-0.068 s (about 1 850 per run, 27-33 of 1 s or more), yet each run burned 3 300-3 600 thread-seconds: most of the burn is in work whose completion the request log does not show (insufficient: whether abandoned requests keep running on their pinned thread, or the per-topic loop is long; not established here, deferred).

**Why the recovery-record call waits, and what releases it.** `object_store` uses `reqwest`/`hyper`: the task that drives a pooled connection (writes the request, reads the response) is spawned on the runtime that created the connection. Connections to the object store are created by calls made inside server functions, so their driver tasks live in the current-thread runtime of one serve thread; a later call from another thread checks the idle connection out of the shared pool and hands the request to that driver. `diag1240` logs which epoll set holds each connection to port 9000: in e2/e3 they sit in the epoll sets of serve threads (e.g. tids 246, 249, 250, 252, 254), and in the e2 window of stall 4 two of the four connections belong to tid 246, burning in 8 of 9 samples. `probe1240b` (the real `S3RecoveryRecord` against a local S3 stub, connection created on thread A's current-thread runtime, a call from thread B): idle 0 ms; thread A holds 3 s of synchronous work, B's call starts 200 ms in: **2 800 ms**; A's work is the real `ledger_head` loop on a 200 000-row database: **2 861 ms**; connection owner idle, caller's own runtime busy: 3 000 ms (the call is not polled); client run through a separate multi-thread runtime while A is busy: **0 ms**. The request therefore waits for the synchronous work of the thread that drives its connection (or its caller's thread) and proceeds when that thread returns to its executor; nothing about RustFS, the bridge or a lock is involved, and the request is not written to the socket while it waits (12.38's packet captures). Stalls 2 and 3 show the owner-busy shape: their caller threads (255, 251) are idle for the whole 5 s while other serve threads burn without a break; the two calls end at the 5 s limit and the burn ends within 0.1-0.2 s of it. Not shown: which connection a given stalled call used (the pool picks one; only e2/e3 log owners, and those runs have no record-call timing), so the dependency of each individual stall on its connection owner rests on the probe and the owner logs, not on a per-call trace.

**Explanations (supported / contradicted / insufficient).**
1. The busy thread is a Dioxus serve thread running a server function: **supported** (stack bottoms above; comm `server`).
2. The work is a long synchronous Turso query, not an independent computation: **supported** (`step` on the stack; the `EXPLAIN` and probe timings; hashing, SSR, blob encryption and replay validation account for 0.3 % or are not on any stack).
3. The recovery request depends on that thread: **supported by the probe and the owner logs, insufficient per stall** (above).
4. RustFS, the Docker bridge, the network: **contradicted** (12.38 captures; here the app's own thread is the delay).
5. A fix of the scan removes the stalls: **insufficient before the closing runs**: the scan is about 69 % of the burn; a fresh connection per port call and the per-topic loop remain.

**Product change.** `ledger_head` read `SELECT COALESCE(MAX(sequence_number),0) FROM events` in four copies (`topic_store.rs`, three in `ledger.rs`). One shared `ledger_head` in `crates/adapters/src/turso/commit.rs`, with `LEDGER_HEAD_SQL`, replaces them. Failing first: step 1 kept the old SQL and `head_statement_does_not_scan_the_events_table` failed with "the head statement scans the events table: [Init, Null, OpenRead, Rewind, RowId, AggStep, Next, AggFinal, Copy, NotNull, Integer, ResultRow, Halt, Transaction, Goto]" (the other two tests, empty ledger head 0 and head = highest sequence number with gaps, passed). Step 2 changed the statement to `SELECT MAX(sequence_number) FROM events` and reads NULL as 0 in Rust: 3 passed. Deletion semantics are untouched (the change only reads the same head value through a seek; a store error still fails the command closed), and no timeout, retry or assertion changed.

## Plan Change Log

### 2026-12-21 — product defect found (after instrumented runs e1, e2 and the probes)
- Trigger: e1's stacks show the busy `server` threads are Dioxus serve pool threads inside `read_attention_reflected` running synchronous Turso `Statement::step`; 69 % of 66 893 burn samples (e1) and 69 % of 72 715 (e2) are under `ledger_head`; `probe1240` shows Turso scans the whole `events` table for `SELECT COALESCE(MAX(sequence_number), 0) FROM events` (`Rewind`/`Next` in `EXPLAIN`, 7 ms at 20 000 rows, 66 ms at 200 000) while `SELECT MAX(sequence_number) FROM events` seeks the last row (24 µs); `probe1240b` shows a store call waits for the whole synchronous work of the thread that owns its pooled connection's task (2 800 ms for 3 s of work) and not at all when the client runs on a separate runtime.
- Amended: Tasks & Acceptance gain the minimal fix of the scan and its failing-first regression (the database head is read by one shared `ledger_head` that seeks), and the closing runs.
- Known-bad state avoided: a fix claimed from clean runs alone. KEEP: the diagnostics stay in `/mnt/build/wt-ideapot-t1240` (never committed); fail-closed deletion semantics unchanged; no timeout, retry or assertion change.

## Review Triage Log

### 2026-12-21 — Review pass (thorough: blind-hunter, edge-case-hunter, verification-gap, intent-alignment)
- verdicts: 28 findings — high 0, medium 16, low 11, false 1, maybe-false 0; routes: patch 18, defer 3, reject 7 (findings that name the same defect share one row, members listed by lens and number)
- lenses: blind-hunter (11), edge-case-hunter (8), verification-gap (3), intent-alignment (6)
- findings:
  - `[low]` `[reject]` Blind 1 / Edge 1 / Edge 2: the shared `ledger_head` indexes `[0]` and `verify_snapshot` lost its `.first().ok_or(Unreadable)` — an aggregate without `GROUP BY` always returns exactly one row (NULL on an empty table, which the empty-ledger test reads as 0); three of the four old copies indexed `[0]` too, so the guard covered a state that cannot occur and adding it is complexity for nothing.
  - `[medium]` `[patch]` Blind 2 / Edge 7 / Gap other 2 / Intent 4: the plan and README speak of the change before the closing runs and the workspace tests are recorded — the Auto Run Result, README row and plan status are written after the runs (`cargo test --workspace --no-fail-fast`, three clean Turso runs and one PG run, or the actual counts); until then the plan stays `in-review`.
  - `[medium]` `[patch]` Blind 3 / Edge 6 / Intent 5: the "five distinct stalls" criterion is not met and the plan did not say so — the Auto Run Result states it: three fully populated stalls from one e1 episode (caller tid, burning threads, end of the busy work), three more request-level stalls (e2, e3 x2) with stacks but without caller tid or end, because e2 and e3 lost the record-call timing and the instrumented budget (3 full runs) is used.
  - `[medium]` `[patch]` Blind 4: "supported" for the ownership claim mixed demonstrated and observed — the Evidence says "supported by the probe and the owner logs, insufficient per stall"; the Auto Run Result says it is demonstrated in isolation with the real client and not traced for any single stalled call.
  - `[medium]` `[patch]` Blind 5 / Edge 3 / Gap 1: the plan test only rejects `Rewind` and `Next`, so a renamed opcode or another scan form would pass — it also asserts the seek `Last` (the plan of the new statement printed `Init, Null, OpenRead, Last, RowId, AggStep, Goto, Prev, AggFinal, Copy, ResultRow, Halt, Transaction, Goto`); rerun: the test passes on the fix and fails on the old statement (first failure recorded above).
  - `[medium]` `[defer]` Blind 6 / Intent 1: no committed test holds the dependency (a record call finishing while a serve thread is busy) — the change fixes the work, not the dependency, and a test of the dependency needs the runtime-isolation change, which is a deferred first entry with its probe numbers and mitigation options.
  - `[medium]` `[patch]` Blind 7: `deferred` was empty although the plan names deferred work — five entries added (shared executor, remaining burn and unexplained burn, per-stall owner trace and the cache-mount defect, the 12.38 detached-outcome race, claim-drafts:235 and the first smoke failure).
  - `[low]` `[patch]` Blind 8: the README missed e1's `understanding-journey:268` and e3's `claim-drafts:235` — both added to the table; the first smoke failure (a narrow instrumented run, not a known class, not reproduced) is recorded in the plan only.
  - `[low]` `[patch]` Blind 9 / Edge 8 / Gap other 1: stale "not compiled or run here" in the Implementation Notes — rewritten as the current state of the diagnostics.
  - `[low]` `[reject]` Blind 10: the evidence cannot be reproduced from the repository (stacks, timings and probes under `/tmp/t1240` and an uncommitted worktree) — it follows the convention of 12.37 and 12.38 (host-local evidence directories; the plan carries the numbers and the probe descriptions); committing probes or instrumentation is excluded by the plan's boundaries.
  - `[low]` `[reject]` Blind 11: other places may read the head — `grep "MAX(sequence_number" crates/adapters/src/turso` found only the four copies (replaced) and the per-stream `MAX(stream_version) ... WHERE stream_id = ?`, which reads one stream through the unique index; PG keeps its own statements and was never scanned by this defect.
  - `[low]` `[reject]` Edge 4: `Fixture::drop` removes only `-wal` and `-shm` sidecars — it follows the other Turso test fixtures of the crate and the engine writes no other files for a local database; a temporary-directory dependency would add a crate for a test helper.
  - `[low]` `[patch]` Edge 5: the doc comment said every adapter read of the head goes through `ledger_head` while PG keeps its own statements — now "Every Turso adapter read".
  - `[medium]` `[patch]` Intent 6: README said "identified" while the plan keeps the per-stall dependency insufficient — the README row now states the mechanism is shown by the probe and the owner logs and not traced per stalled call.
  - `[false]` `[reject]` Intent 2: the fail-closed deletion guard is untested in the diff — the change only reads the same head value and touches no recovery-record path; the existing `crates/application/tests/recovery_commit.rs` tests (`recorder_failure_refuses_the_command_and_changes_nothing`, matrix row 3 of 12.38) run in `cargo test --workspace --no-fail-fast` (result in the Auto Run Result).
  - `[medium]` `[defer]` Intent 3: only about 69 % of the burn is addressed — the plan says so (explanation 5 insufficient until the closing runs); the remaining 31 % and the unexplained burn are the second deferred entry.

## Design Notes

Tool check (host, observed 2026-12-21): no `perf`, `gdb`, `eu-stack`, `pstack` or `strace` on the host PATH (only the `rust-gdb` wrapper), `perf_event_paranoid=2`, `ptrace_scope=1`, user is not root, and the app container's processes are root-owned; the app image is `debian:bookworm-slim` without a debugger. A sidecar debugger would need a package install and `SYS_PTRACE`, and a ptrace stop perturbs the stall it measures. Chosen: an in-process sampler in the diagnostic build (the ticket names it), symbolized offline with the host `addr2line` against the unstripped binary built with line tables.

Diagnostics, worktree `/mnt/build/wt-ideapot-t1240` only, never committed (the implementing agent edits only that worktree, plus the Implementation Notes of this plan):
- `crates/server/src/diag1240.rs` (new, `pub mod diag1240;` in `crates/server/src/lib.rs`, `diag1240::start()` first thing in `main()` under `#[cfg(feature = "server")]`, `libc = "0.2"` added to `crates/server/Cargo.toml`; update `Cargo.lock` with `cargo metadata --offline`): a thread named `t1240-sampler` that every 100 ms reads `/proc/self/task/*/stat` (tid, comm, state, utime+stime ticks). A thread other than the sampler whose ticks grew by 8 or more in the interval is burning: print `DIAG1240 cpu <unix_us> <tid> <comm> <state> <ticks>` to stderr, and sample its stack every 50 ms for as long as it burns: `tgkill` a `SIGPROF` at that tid; the handler (installed with `sigaction`, `SA_SIGINFO | SA_RESTART`) ignores the signal unless `gettid()` equals the requested tid, then calls glibc `backtrace(buf, 64)` into a static buffer and publishes the frame count with a release store, with no allocation and no locking; the sampler waits at most 30 ms and prints `DIAG1240 stk <unix_us> <tid> <comm> <hex ip> <hex ip> ...`. Call `backtrace` once at start so libgcc is loaded before any handler runs. At start print each line of `/proc/self/maps` that maps the executable as `DIAG1240 map <line>` so addresses convert to file offsets.
- `crates/adapters/src/recovery_s3.rs` `S3RecoveryRecord::call`: take a `&'static str` operation label (every caller passes its own: list, get segment, put, head ...), record the unix time and `gettid()` at the start and end of the call, and print `DIAG1240 s3 <start_us> <duration_ms> <ok|err> <op> <tid_start> <tid_end>` to stderr when the call took 300 ms or more.
- `Dockerfile`: `ENV CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_STRIP=none` in the `test-kit-builder` stage only (the `FROM builder AS test-kit-builder` stage, before its `cargo build`), so only the test-kit server that the Compose stack runs keeps its symbols and the wasm bundle is untouched.

Second diagnostics round (after run e1 showed the busy threads running synchronous Turso `Statement::step` calls inside server functions; same worktree rules, plus no touching of files outside the worktree):
- `crates/server/src/diag1240.rs`: every 500 ms also print which runtime thread owns each connection to the object store. Parse `/proc/self/net/tcp` for sockets whose remote port is 9000 (`2328`), map their inodes to fds through `/proc/self/fd` (`socket:[inode]` links), read `/proc/self/fdinfo/<fd>` of every `anon_inode:[eventpoll]` fd for its `tfd:` lines to find which epoll fd registers each connection fd, and map each epoll fd to a thread: remember for every thread whose `/proc/self/task/<tid>/syscall` shows `232` or `281` (`epoll_wait`, `epoll_pwait`) its first argument (the epoll fd, hex in that file) in a map kept across scans (the mapping is stable for a runtime thread). Print one line per connection `DIAG1240 conn <unix_us> <fd> <epoll_fd> <owner_tid or ?>`, and `DIAG1240 ep <unix_us> <tid> <epoll_fd>` once for each new epoll-fd-to-tid mapping.
- `crates/adapters/examples/probe1240.rs` (new, not committed; builds with `cargo run -p ideapot-adapters --features turso --example probe1240 -- <db path> <rows>`): creates a Turso database file with the repository's own migrations (`ideapot_adapters::turso::migrate`, public) on the given path (refuse to run when the file exists), inserts `<rows>` rows into `events` using the real column list of `migrations-turso/0001_commit_ledger.sql` (a unique `stream_id` per 10 rows with increasing `stream_version`, `payload` a 700-byte blob, 32-byte hashes, `recorded_at` an integer) in transactions of 1000, then times, each on a fresh connection from `ideapot_adapters::turso::connect` (microseconds, 20 repetitions, print min, median, max): `SELECT COALESCE(MAX(sequence_number), 0) FROM events`, `SELECT MAX(sequence_number) FROM events`, `SELECT sequence_number FROM events ORDER BY sequence_number DESC LIMIT 1`; print the `EXPLAIN` opcode rows of the first query; then 8 threads each running the first query 20 times on its own fresh connection inside its own `tokio` current-thread runtime, printing the min, median and max per query over all threads. Output plain lines to stdout.

Third diagnostics round (mechanism probe, same worktree rules): `crates/adapters/examples/probe1240b.rs` (new, not committed; `[[example]]` with `required-features = ["turso", "s3"]`, run with `cargo run --release -p ideapot-adapters --features turso,s3 --example probe1240b -- <db path or none> <rows>`), to show why a store call waits on a runtime thread that is busy with synchronous work. A mock S3 endpoint (a `tokio` multi-thread runtime on its own thread, `TcpListener` on `127.0.0.1:0`, HTTP/1.1 keep-alive, every request answered `200` with `Content-Length` and the body of an empty S3 `ListBucketResult` for `delimiter=/` list requests, `<?xml version="1.0" encoding="UTF-8"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>b</Name><Prefix>p/segments/</Prefix><KeyCount>0</KeyCount><MaxKeys>1000</MaxKeys><Delimiter>/</Delimiter><IsTruncated>false</IsTruncated></ListBucketResult>`) and one real `ideapot_adapters::recovery_s3::S3RecoveryRecord` built with `S3RecoveryRecord::connect` (`allow_http`, the mock's endpoint, prefix `p/`, timeout 5 s); the call under test is the port's `head()`. Scenarios, each printing the elapsed time of the measured call in ms: (1) `idle`: the record's connection is created by a first `head()` run on thread A's `current_thread` runtime (as a pool thread of the server would), then thread B, with its own `current_thread` runtime, calls `head()`; (2) `owner busy`: as 1, but before B's call thread A's runtime runs a task that holds the thread with synchronous work for 3 s (`std::thread::sleep`); B's call starts 200 ms into it; (3) `owner busy with the head read`: as 2, but A's synchronous work is a loop of `ideapot_adapters::turso::connect` + the query `SELECT COALESCE(MAX(sequence_number), 0) FROM events` (3 s of repetitions) on the database given as argument (skip this scenario when the argument is `none`); (4) `owner idle, caller busy`: the connection is created on A, A idle, B's runtime holds its own thread with 3 s of synchronous work in a different task while its call waits (the call is polled by B's runtime, so it cannot finish before the work does: print it to separate this case); (5) `dedicated driver`: the record is used through `tokio::runtime::Handle::spawn` of a separate multi-thread runtime for both the first call and the measured call while thread A's pool-like runtime is busy for 3 s. Print one line per scenario `PROBE1240B <name> <ms>`.

Product fix round (written only after the instrumented evidence; edits the main checkout `/home/lunarpulse/dev_ws/IdeaPot`, not the diagnostic worktree): `crates/adapters/src/turso/commit.rs` gets `pub(super) const LEDGER_HEAD_SQL: &str` and `pub(super) async fn ledger_head(connection: &::turso::Connection) -> Result<i64, PortError>` (the SQL, one `query`, `integer(0)`); the copies in `ledger.rs` (`load_events_after_global`, `verify_snapshot`, `checkpoint_rows`; keep each caller's own error mapping) and `topic_store.rs` (`ledger_head`, delete it and import the shared one) call it. A test module in `commit.rs` (reuse how the crate's other turso unit tests open and migrate a temporary database) asserts: an empty ledger's head is 0 and a ledger with rows has its highest sequence number as head (insert rows with the real column list and 32-byte hashes), and `EXPLAIN` of `LEDGER_HEAD_SQL` contains neither `Rewind` nor `Next` opcodes. Step 1 keeps the SQL `SELECT COALESCE(MAX(sequence_number),0) FROM events` so the plan test fails on it; step 2 changes the const to `SELECT MAX(sequence_number) FROM events` and `ledger_head` reads the value with `optional_integer(0)?.unwrap_or(0)`.

Offline analysis (the orchestrator, not the implementing agent): extract the binary from the run's image, resolve addresses with `addr2line -C -f -i -e <binary> <offset>`, align each stall's `DIAG1240 s3` record with the `DIAG1240 stk` samples of the same interval, and read which frames own the busy work.

## Verification

**Commands:**
- `scripts/verify-browser.sh /mnt/build/wt-ideapot-t1240 <evidence-dir> turso` (at most three instrumented) -- expected: stacks of the busy thread for at least five stalls.
- `cargo fmt --all -- --check`, `cargo xtask verify`; `npm run check:helpers`, `npm run typecheck` in `e2e` only if e2e files change -- expected: success.
- `cargo test --workspace --no-fail-fast` -- only if product code changed, once after the fix.

## Auto Run Result

**In progress (written at the fix commit; replaced by the final record after the closing runs).** Identified: the busy `server` threads are Dioxus serve threads running synchronous Turso queries, about 69 % of the burn under `ledger_head`, whose statement Turso scans; changed: one shared seeking `ledger_head` with a failing-first plan test; `cargo test --workspace --no-fail-fast` 5 211 passed, 0 failed, 96 ignored (exit 0, 412 s). Closing runs (three consecutive clean full Turso runs and one full PG run at the uninstrumented commit) are running.
