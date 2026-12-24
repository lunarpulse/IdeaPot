---
title: '17.6 Refactor sweep'
type: 'chore'
ticket: '6'
created: '2026-12-24'
status: 'built'
baseline_revision: '96c8ba1'
route: 'full'
route_source: 'auto'
risk: 'low'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** Epic 17 left one piece of duplication: `scripts/verify-browser.sh` still holds its own copy of the readiness steps (install, helper check, typecheck, wait for the app) that `e2e/compose-e2e.sh` now shares with the smoke and shard runs. The epic also needs its closing runs.

**Approach:** Make the single-spec run use the shared text, then run the epic's closing checks at that revision.

## Boundaries & Constraints

**Always:** Every command keeps its behavior, arguments, exit codes, retries and output directory. The closing PostgreSQL run must pass. The closing Turso run is recorded, and a failure becomes a bug ticket.

**Decision (user, 2026-12-24):** the closing full runs use 4 shards on both backends, because entry 5 shows the same tests and totals as the serial run.

**Never:** No deferred product item of entries 1 to 8 is fixed here: each stays in deferred-work.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Single-spec run | `verify-browser.sh <wt> <ev> pg <spec>` | same steps, no retries, traces kept, own output directory | same exit codes |
| Readiness step fails | typecheck error | stops before Playwright | non-zero exit |

</frozen-after-approval>

## Code Map

- `scripts/verify-browser.sh` -- the last branch of the backend loop holds the copy.
- `e2e/compose-e2e.sh:10` -- `READY_SHELL`.

## Tasks & Acceptance

**Execution:**
- [x] `scripts/verify-browser.sh` -- build the single-spec script from `READY_SHELL`; extend the self-test if it can see the difference.
- [x] run the closing checks below and record them in the epic's Notes.

**Acceptance Criteria:**
- Given a named spec, when the runner runs it on each backend, then it passes with the same steps as before.
- Given this revision, when the closing checks run, then they pass, and the Turso result is recorded.

## Implementation Notes

- Execution item 1: the single-spec branch of `scripts/verify-browser.sh` now builds its script as `"$READY_SHELL"` + newline + `exec npx --no-install playwright test "$@" --retries=0 --trace=retain-on-failure --output="test-results/$0"`; `$0` stays the backend and `"$@"` the Playwright arguments. The inline copy of install, helper check, typecheck and app wait is gone. The self-test now fails if a second `npm ci --no-audit` copy appears or the branch stops using `READY_SHELL`.
- Checks run: `e2e/compose-e2e.sh --self-test` and `scripts/verify-browser.sh --self-test`, both ok. The browser stack and the closing runs were not run here.

## Plan Change Log

## Review Triage Log

No separate review: the change replaces a copied text by the shared one, and the single-spec run on both backends exercises it.

## Auto Run Result

**Summary.** The single-spec browser run uses the shared readiness steps. The epic's closing checks ran on the code of 13.24, 17.6 and 17.8.

**Closing checks (2026-12-24; exit status 0 unless said).**

- `cargo test --workspace`: 5,322 passed, 0 failed, 98 ignored
- `cargo xtask conformance`: all 3 backends passed, transcripts identical
- `cargo xtask verify`: `ALL GUARDS PASSED` (it first failed on 13.24's use of the screen locale in the application crate; fixed)
- both runner self-tests; `tracer.spec.ts` alone: 12 passed on each backend
- PostgreSQL full suite, 4 shards: 384 passed in 852 s
- Turso full suite, 4 shards: exit 1, 379 passed, `understanding-journey:268` failed and the 4 `sharing-defaults` tests did not run; filed as ticket 17.9
- Turso full suite, serial: 384 passed in 2,637 s

After the full runs, 13.24 renamed one type without a change of behavior; workspace tests, clippy, guards, conformance and 26 browser tests on each backend passed again.

After ticket 17.9 the full suite passed in 4 shards on both backends: 388 tests each.

**Effect of 17.4.** In the quiet serial Turso run 5 of 1,887 home attention reads took 1 s or more (longest 1.3 s), against 31 of 1,904 (longest 3.4 s) before.

## Design Notes

## Verification

**Commands:**
- `e2e/compose-e2e.sh --self-test`, `scripts/verify-browser.sh --self-test` -- expected: ok
- `scripts/verify-browser.sh . <owned evidence dir> both tracer.spec.ts` -- expected: passes on both
- `cargo test --workspace` -- expected: all pass
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
- `scripts/verify-browser.sh . <owned evidence dir> both --shards 4` -- expected: PostgreSQL passes; Turso result recorded
