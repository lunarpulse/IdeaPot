---
title: 'The client relay success message outlives the landing, and a connector test waits for each stream'
type: 'bugfix'
ticket: '32'
created: '2026-12-31'
status: done
baseline_revision: '3cb8ba1e'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'auto'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

## Intent

**Problem:** Two browser tests failed once each on hosted CI, on code that had passed before.

- `client-relay-settings.spec.ts:342`, PostgreSQL shard 1/2, CI run 52907654975 (`581e41f0`): the sentence "The client's later statement is recorded as statement 2; it supersedes statement 1." never appeared.
- `connector-failures.spec.ts:84`, full Turso, scheduled CI run 52176777858 (`debf8938`): the owner's stream held 0 material notifications instead of 1.

**Approach:** Fix the product defect behind the first and the test race behind the second. No timeout is raised and no retry is added.

## Cause

- **Client relay (product).** When the read does not show a statement whose request is unconfirmed, `RelayLandings` holds a wait for it. The wait ended as soon as the focus had landed. The new statement can already be on the screen, so the focus can land before the read that shows the old statement again. Unmounting the wait calls `OnDemand::left`, which ends the success sentence before it is drawn. The test passed whenever the read was faster than the focus.
- **Connector (test).** Each member has an own notification stream. The test polled the observer's stream and then counted the owner's once.

## Change

- `crates/web/src/client_relay_forms.rs`: `waits` also holds while the success sentence is said (`OnDemand::recorded`). Leaving the screen, opening the form again or a refusal of the topic still ends the wait and the sentence; a newer topic version still hides the sentence.
- `crates/web/src/client_relay_forms/tests.rs`: a unit test with the landing before the read.
- `e2e/client-relay-settings.spec.ts`: the read after the confirmation is held until the focus has landed, so the test always takes the order that failed.
- `e2e/connector-failures.spec.ts`: both streams hold no material notification before the fence, and the fence is awaited on each stream before its count is checked.

The other uses of `notified` for an exact count wait for that stream first; they are unchanged.

## Review Triage Log

One light read-only review (2026-12-31), no high finding:

| # | Finding | Verdict | Action |
|---|---|---|---|
| 1 | If the focus never lands, the held read hangs after the 15 s expectation | dismissed: the failed expectation fails the test, as it should | none |
| 2 | One early notification of a failed fetch could be counted as the fence | low, older than this change | both streams are checked for 0 before the fence |
| 3 | The plan said a newer topic version ends the sentence; it only hides it | low | wording corrected |
| 4 | A record missing from the reads for long could show its sentence once when it returns, after other members' changes | low: no real read is known to omit a statement for long | accepted |

## Verification

- `cargo test -p ideapot-web --features server --lib`
- `scripts/verify-browser.sh <worktree> <evidence> pg|turso --project=existing --no-deps client-relay-settings.spec.ts connector-failures.spec.ts --repeat-each=5`
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, the wasm clippy, `cargo xtask verify`

Do not repeat `connector-failures.spec.ts` five times on its own: the test account then exceeds its import limit (60 fetches a minute) and gets `ImportRateLimited`.

## Auto Run Result

2026-12-31, devcontainer:

- Before the fix: the unit test failed, and `client-relay-settings.spec.ts:342` with the held read failed 3 of 3 on PostgreSQL with the hosted error.
- After the fix: both specs five times, 40 passed on PostgreSQL and 40 passed on Turso. After the last edit of the connector test: both specs once, 8 passed on each backend, and `connector-failures.spec.ts:84` 5 of 5 on PostgreSQL and 3 of 3 on Turso.
- One run of `connector-failures.spec.ts` alone, five times on PostgreSQL, had 2 failures from the import limit above. The logs of the two failed hosted runs hold no such refusal.
- Web unit tests 1597 passed; `cargo fmt --check`, both clippy commands and `cargo xtask verify` passed.
- The rerun of the failed hosted job (attempt 2 of run 52907654975, without this fix) passed.
- Hosted CI on `db52dada`, which carries the fix: CI run 52963246817 (attempt 1) and Determinism Guards run 52963246851 passed, including both PostgreSQL browser shards and the Turso smoke set. The full Turso suite does not run on a push and was skipped.
