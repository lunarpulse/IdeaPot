---
title: '17.6 Refactor sweep'
type: 'chore'
ticket: '6'
created: '2026-12-24'
status: 'draft'
baseline_revision: ''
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

**Decision asked of the user:** the closing full runs use 4 shards on both backends, because entry 5 shows the same tests and totals as the serial run.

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
- [ ] `scripts/verify-browser.sh` -- build the single-spec script from `READY_SHELL`; extend the self-test if it can see the difference.
- [ ] run the closing checks below and record them in the epic's Notes.

**Acceptance Criteria:**
- Given a named spec, when the runner runs it on each backend, then it passes with the same steps as before.
- Given this revision, when the closing checks run, then they pass, and the Turso result is recorded.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

## Verification

**Commands:**
- `e2e/compose-e2e.sh --self-test`, `scripts/verify-browser.sh --self-test` -- expected: ok
- `scripts/verify-browser.sh . <owned evidence dir> both tracer.spec.ts` -- expected: passes on both
- `cargo test --workspace` -- expected: all pass
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
- `scripts/verify-browser.sh . <owned evidence dir> both --shards 4` -- expected: PostgreSQL passes; Turso result recorded
