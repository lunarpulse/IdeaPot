---
title: '13.30 The check reason can land in the answer when a test fills it right after paging'
type: 'bugfix'
ticket: '30'
created: '2026-12-24'
status: 'built'
baseline_revision: 'd4d7a923e3c8f1d50d2864dc4208d2ad4655401a'
route: 'one-shot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
---

## Intent

**Problem:** Hosted run 51635891540 (PostgreSQL, a runner about 1.4 times slower than the run before) failed once in `alignment-stance.spec.ts:31`. The press on Check understanding sent nothing for 90 seconds. The page shows the reason's text behind the second answer, an empty reason and "Reason is required".

**Cause:** Paging the check moves the focus to the new answer two animation frames after the press. Playwright's `fill` focuses the field and sends its text in two steps. When the page's move runs between them, the text goes to the answer. The rule of 17.9 drops a waiting move after a key, a press or an input. A script that focuses a field does none of these, so the rule does not see it. A person always does one of them.

**Approach:** The helper `moveCheckStep` waits for the focus on the new step's answer, which is what the page promises after paging. The page does not change.

## Tasks

- [x] `e2e/support.ts`: `moveCheckStep` waits for the focus on the visible answer.
- [x] Reproduce the failure with the old helper and show that the new one passes.
- [x] `README.md`: the known-results row.

## Review Triage Log

Pass 1 (quick, 2026-12-24): no findings. The wait is on a documented behaviour of the page, with the normal limit and no retry; the tests of 17.9 that hold the focus move press the buttons themselves and do not use the helper.

## Auto Run Result

**Verification (2026-12-24).** Reproduction on PostgreSQL: animation frames held back and run at the moment the reason gets the focus. The old helper fails as on the hosted runner, with the text behind the answer and the reason empty; the new one passes. Slowing the frames alone by 60 ms does not reproduce it. `alignment-stance.spec.ts` and `understanding-journey.spec.ts` with `--repeat-each=5`: 55 passed on PostgreSQL and on Turso.
