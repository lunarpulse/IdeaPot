---
title: '13.26 The deletion row reads again while the recovery record lags'
type: 'bugfix'
ticket: '26'
created: '2026-12-24'
status: 'built'
baseline_revision: '3405b8b6'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

## Intent

**Problem:** The outcome of a deletion request reaches the recovery record a moment after the commit. A row read in that moment lists "The recovery record does not yet durably hold this deletion" and kept it, because the repeated read of 13.23 stopped at the "steps remain" stage. `material-deletion.spec.ts:330` failed on it in a full PostgreSQL run on 2026-12-24.

**Approach:** Read again while that reason is listed, on the schedule of 13.23: 0.5, 1, 2, 4 and 8 seconds, then no more. Reasons that wait for a person (a kept copy, an inventory not attested) are not read again.

**Authority:** the user allowed fixes until the hosted PostgreSQL job is green (2026-12-24). The behavior is the one approved for 13.23 with one more condition; the frozen matrix of 13.23 said one read for the "steps remain" stage, which this changes for this one reason.

## Review Triage Log

Pass 1 (quick lens, 2026-12-24).

| Verdict | Route | Finding | Fix or reason |
|---|---|---|---|
| medium | patch | the new test kept the server's stage, so it could pass without the change | the early answers say "steps remain" |
| medium | patch | the reason could go before the test looked | the early answers last until the row was seen |
| low | defer | an automatic read that confirms the deletion removes a focused check button | already in deferred-work under 13.23; needs an operator attestation within the same seconds |
| low | patch | the README's test count and the neighbouring row's advice were out of date | corrected |

## Auto Run Result

**Verification (2026-12-24, after the review fixes; exit status 0).** `material-deletion.spec.ts` with `--repeat-each=6`: 78 of 78 on PostgreSQL and on Turso (before 13.23 and this change two of its tests failed 5 of 12 times); web tests: 1,596 passed; both web clippy runs; `cargo xtask verify`: `ALL GUARDS PASSED`; full browser suite in 4 shards: 389 passed on each backend. The new test was not run against the old code.

## Implementation Notes

A deployment without a configured recovery record lists the reason for good: such a row now sends six reads instead of one and then stops.
