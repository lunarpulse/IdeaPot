---
title: '17.2 Turso conformance leaves the default test run'
type: 'chore'
ticket: '2'
created: '2026-12-23'
status: 'built'
baseline_revision: '1aa51bd62d37a95bc08950909c46e91d24eccb94'
route: 'oneshot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** The Turso persistence conformance run takes about 169 of the 229 seconds of test time in `cargo test --workspace`. The PostgreSQL run of the same contract is already ignored there and runs only in `cargo xtask conformance`, so the default test run pays for one backend's contract run and not the other's.

**Approach:** Mark the slow Turso contract test ignored with a reason, and make `cargo xtask conformance` run the Turso binary with its ignored tests included, so the three-backend transcript comparison and the CI conformance job are unchanged. Say so in the README where it already says this of PostgreSQL.

</frozen-after-approval>

## Implementation Notes

Oneshot: one attribute, one argument and one README sentence.

- Only `turso_persistence_conformance` is ignored. The other 18 tests of the binary stay in the default run; without the contract run they took 14.5 s together before the change.
- `cargo xtask conformance` passes `--include-ignored`, not `--ignored` as for PostgreSQL: the sibling transcripts (model admission, material deletion, retention tracking) come from tests of the same binary that are not ignored.
- The sum of test-binary times in `cargo test --workspace` was 229 s in an earlier run of the same day and 125 s after the change. The two runs were at different revisions under different machine load.

## Plan Change Log

## Review Triage Log

- Pass 1 (quick lens, 2026-12-23): no findings.

## Auto Run Result

**Summary.** The Turso contract run is ignored in the default test run and still runs in `cargo xtask conformance`.

**Verification (2026-12-23, exit status 0 for each).** `cargo fmt --all -- --check`; the Turso binary alone: 18 passed, 1 ignored; `cargo xtask conformance` (768 s): 7, 11 and 19 passed, `all 3 backends passed; normalized transcripts identical`; `cargo test --workspace --no-fail-fast` (365 s with builds): 5,299 passed, 0 failed, 97 ignored; `cargo xtask verify` (198 s): `ALL GUARDS PASSED`.

**Residual.** `ephemeral_leak_wall` took 50.6 s of the 125 s in this workspace run and was not among the slowest binaries of the earlier run; not investigated.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` -- expected: 18 passed, 1 ignored
- `cargo xtask conformance` -- expected: `conformance: all 3 backends passed; normalized transcripts identical`
- `cargo test --workspace` -- expected: pass, with `turso_persistence_conformance ... ignored`
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
