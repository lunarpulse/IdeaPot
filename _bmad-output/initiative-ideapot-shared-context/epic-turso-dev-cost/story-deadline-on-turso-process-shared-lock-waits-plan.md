---
title: '17.3 Deadline on Turso process-shared lock waits'
type: 'bugfix'
ticket: '3'
created: '2026-12-23'
status: 'built'
baseline_revision: '8219799a8b6c6a9f0c8d2dfce9aaec6a4eac8c35'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** In the shared development runtime a command guard or dispatch gate is an OS lock on one of 256 hashed files per family. The wait polls `try_lock` every 10 ms with no deadline, so a holder that never releases (a stuck process, or a call chain that meets its own file, as found on 2026-12-23) blocks every later caller of that file forever and shows only as a stalled request.

**Approach:** Bound the wait with a monotonic deadline. On expiry return `PortError::Unavailable` whose text names the family and the lock file, and log a warning with the same fields, because callers map `Unavailable` to a generic answer. A wait that ends before the deadline behaves as today.

## Boundaries & Constraints

**Always:** The two families (`cmd`, `dispatch`) and the 256-file fan-out stay. Dropping the wait or the guard still closes the descriptor and releases the lock. The process-local locking used by the conformance suite and single-process tools is unchanged, so the transcripts do not move. The deadline is far above the longest legitimate hold found: a command guard held across three sequential 60-second model calls.

**Decision (user, 2026-12-23):** the deadline is a constant of 5 minutes in the Turso adapter, with no environment variable.

**Never:** No change to the PostgreSQL adapter or the port contract. No process-wide "already held here" fast-fail: the same process legitimately holds a file for another request, and telling a nested self-hold from that needs call-chain ownership this ticket does not add. No removal of lock files.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Free lock | no holder | guard returned at once | none |
| Held, released in time | holder drops before the deadline | waiter gets the guard | none |
| Held by another process past the deadline | child process keeps the file | `Unavailable("Turso cmd lock cmd-XX.lock timed out after …")` | warning logged with family and file |
| Held by the caller's own chain | same task holds the file, same family | same named error after the deadline, not a hang | as above |
| Dispatch family | gate file held past the deadline | error names `dispatch` and `dispatch-XX.lock` | as above |
| Waiter cancelled | future dropped while waiting | descriptor closed, no lock kept | none |

</frozen-after-approval>

## Code Map

- `crates/adapters/src/turso/commit.rs:168-187` -- `CommandLocking`; `:198-232` `TursoCommit::new`, `new_dev`, `with_cursor_codec` (builder pattern to copy for the deadline); `:277-321` `acquire_command_guard`, `acquire_dispatch_gate`; `:408-450` `file_command_guard`, the unbounded loop.
- `crates/adapters/src/turso/offloaded.rs:25-27,84-96` -- both acquisitions stay on the caller's runtime because they wait on a timer. Keep.
- `crates/application/src/ports/persistence.rs:12-25,342-365` -- `PortError::Unavailable(String)`; its `Display` hides the detail, so the adapter must log it.
- `crates/adapters/tests/turso_tracer.rs:683-740` cancellation fixture, `:845-850` ignored child-process fixture, `:1420-1451` family-collision test. Reuse.
- `crates/adapters/src/pg/topic_store.rs:109-157,351-418` -- PostgreSQL times slot and pool acquisition; the advisory-lock query has no deadline. Do not change.
- `crates/application/src/testkit/conformance/persistence.rs:1326-1375` -- guard scenarios (same key waits, other keys proceed, drop releases); they run on process-local locking for Turso.
- Longest holds: `ai_session.rs:329,681` and `automatic_questions.rs:584-586,805-836,1340-1397` keep `cmd` across up to three model calls (`llm.rs:30-35`, 60 s each); `attachments.rs:181-210` across a blob put; dispatch gates end at the provider's first poll (`model_admission.rs:211-250`).
- Callers turn the error into `Storage`, `CallInterrupted` or HTTP 503 (`ai_session.rs:1774-1779`, `model_admission.rs:195-213`, `crates/server/src/attachments.rs:113-119`).
- `README.md:175-185` -- documents the PostgreSQL guard bound only.

## Tasks & Acceptance

**Execution:**
- [x] `crates/adapters/src/turso/commit.rs` -- add the deadline to the shared-file locking (default constant of 5 minutes, `with_lock_deadline(Duration)` builder for tests); in `file_command_guard` compute the deadline once, sleep the smaller of 10 ms and the time left, and on expiry log a warning and return the named error.
- [x] `crates/adapters/tests/turso_tracer.rs` -- add `dev_runtime_lock_wait_times_out_naming_the_file` (both families, lock held by another descriptor), `dev_runtime_lock_wait_on_the_callers_own_file_times_out`, `dev_runtime_lock_released_before_the_deadline_is_acquired`; each uses a short injected deadline and an outer `tokio::time::timeout` so a regression fails instead of hanging.
- [x] `README.md` -- beside the PostgreSQL guard bound, document the Turso lock directory, the two families and the deadline.

**Acceptance Criteria:**
- Given a lock file held past the deadline, when a command guard or dispatch gate is requested, then the call returns `Unavailable` naming the family and file within the deadline plus one poll interval.
- Given a holder that releases before the deadline, when a waiter is pending, then it acquires the guard.
- Given the change, when `cargo xtask conformance` runs, then all three backends pass with identical transcripts.

## Implementation Notes

- The holder in the timeout tests is a second open descriptor of the same process. The OS lock belongs to the open file, so the waiter meets the same refusal as from another process; the existing cross-process test still covers the child process.
- The cancelled-waiter row of the matrix is covered by `dev_runtime_command_guard_serializes_execution`, which counts open lock descriptors.

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-23).

| Verdict | Route | Finding | Evidence |
|---|---|---|---|
| false | reject | a waiter that wakes after the deadline may still take a lock that was just released | the criterion is about a lock held past the deadline; taking a free lock is a success, and refusing it would fail a command for nothing |
| low | defer | the CLI does not show the family and file | the CLI installs no tracing subscriber; this predates the change and hides every adapter warning (deferred-work, "17.3") |
| low | patch | the timeout test accepted a wrong or missing bucket number | it checked two substrings; it now compares with the lock file that exists on disk |

## Auto Run Result

**Summary.** A wait on a Turso command-guard or dispatch-gate lock file ends after 5 minutes with an error and a server log warning that name the file.

**Verification (2026-12-23, after the review fix; exit status 0 for each).** `cargo fmt --all -- --check`; `cargo clippy -p ideapot-adapters --all-targets --features turso -- -D warnings`; `cargo test -p ideapot-adapters --features turso --test turso_tracer`; `cargo xtask conformance` (616 s): all 3 backends passed, transcripts identical; Turso smoke set: 5 and 1 passed (260 s with the image build); `cargo xtask verify`: `ALL GUARDS PASSED`.

**Residual.** No proven upper bound exists for a legitimate hold; work that keeps a command guard for more than 5 minutes would now make a waiter fail.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features turso --test turso_tracer` -- expected: pass, including the three new tests
- `cargo clippy -p ideapot-adapters --all-targets --features turso -- -D warnings` -- expected: clean
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
