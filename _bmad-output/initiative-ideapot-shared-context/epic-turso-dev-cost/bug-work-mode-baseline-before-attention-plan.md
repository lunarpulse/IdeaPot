---
title: '17.7 The work-mode sweep waits for the home attention list'
type: 'bugfix'
ticket: '7'
created: '2026-12-24'
status: 'built'
baseline_revision: '7015f44'
route: 'full'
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

**Problem:** `work-mode.spec.ts:94` records the home's controls before the attention list has loaded, so it fails whenever earlier specs left unread items on the shared accounts. That is every sharded run.

**Approach:** On the home, wait until the attention list the page asked for is drawn, then record the baseline.

## Boundaries & Constraints

**Always:** The simple view must still offer no write control, and full work must bring back exactly the recorded controls.

**Never:** No product change, no filtered control names, no longer timeout, no retry, no clearing of the shared accounts' items.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| No unread items | spec run alone | passes as today | none |
| Unread items on the shared accounts | after other specs, or in shard 4 | the baseline holds their controls; passes | none |

</frozen-after-approval>

## Code Map

- `e2e/work-mode.spec.ts:29-39` -- `roundTrip`; `:94-107` -- the home part of the sweep.
- `e2e/support.ts:541-544` -- `openHome` waits only for hydration; around `:2983` and `:1091-1100` -- existing helpers that wait for an applied attention read. Reuse one.
- `README.md` -- known-results table, first `work-mode.spec.ts:94` row, and the account rule above it that cites this spec.

## Tasks & Acceptance

**Execution:**
- [x] `e2e/work-mode.spec.ts` -- wait for the applied home attention list before the home `roundTrip`, using an existing helper.
- [x] `README.md` -- update the known-results row and the sentence that cites it; the account rule itself stays.

**Acceptance Criteria:**
- Given unread items left by `attention-surfaces.spec.ts` or another spec on the shared accounts, when `work-mode.spec.ts` runs after it, then it passes.
- Given the spec alone, when it runs, then all five tests pass.

## Implementation Notes

- `work-mode.spec.ts`: the home sweep starts `attentionRead` (existing helper) before `openHome`, then `expectGateAttentionApplied(page, "home", list)` before the first `roundTrip`. No support.ts change.
- `README.md`: known-results row marked fixed in 17.7; the account-rule sentence now says the spec waits for the list. The rule itself is unchanged.
- Checked: `npm run typecheck` and `npm run check:helpers` in `e2e/` exit 0. Browser run left to the caller.

## Plan Change Log

## Auto Run Result

**Summary.** The home sweep waits for the drawn attention list before it records its baseline, so the spec no longer depends on what earlier specs left behind.

**Verification (2026-12-24; exit status 0).** `npm run typecheck` and `npm run check:helpers`; shard 4 of 4 of `existing` on PostgreSQL: 94 passed; `work-mode.spec.ts` passed in shard 4 of three later sharded runs (PostgreSQL once, Turso twice) and alone.

## Review Triage Log

Pass 1 (light review, 2026-12-24). No patch.

| Verdict | Route | Finding | Reason |
|---|---|---|---|
| low | reject | the wait may take a read the page discards after a live reset | the existing gate helpers share this; a mismatch fails the test, it cannot pass a wrong list of items |
| low | defer | the overview and impact baselines have the same race with their own attention lists | never seen in any run, and the topic is new for each test; recorded in deferred-work |

## Design Notes

Seeding own accounts would also work, but the sweep then never meets a home with items. Waiting keeps that coverage.

## Verification

**Commands:**
- `npm run typecheck` and `npm run check:helpers` in `e2e/` -- expected: exit 0
- `scripts/verify-browser.sh . <owned evidence dir> both --project=existing --shard=4/4` -- expected: `work-mode.spec.ts` passes on both backends
