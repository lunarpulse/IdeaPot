---
title: '12.37 Compose e2e gate: diagnose intermittent Turso failures and fix confirmed causes'
type: 'bugfix'
ticket: '37'
created: '2026-12-19'
status: done
baseline_revision: '9553ac5604e0d7faaf0c717955ee29ec2db68527'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The full Compose e2e suite passes on PostgreSQL (371 tests) but no clean full Turso run has been recorded in at least four attempts; each attempt had one or two failures that pass when the spec runs alone. A passing isolated spec classifies the symptom, it does not clear the gate, and the README table "Known non-deterministic results" still lists three classes as "not diagnosed".

**Approach:** Collect three full Turso runs at the unchanged revision with every failure's trace and logs saved, classify each failure by cause with linked evidence, test competing explanations one variable at a time, fix only confirmed causes in the layer that owns them (failing regression test first for product defects, a deterministic readiness wait for synchronization defects, data isolation for shared-state leakage), update the README table, then record the consecutive clean full Turso runs and one clean PG run the ticket requires, or the honest remaining count.

## Boundaries & Constraints

**Always:** One Compose stack at a time through `scripts/verify-browser.sh` with a run-owned env file and a fresh `.owned` evidence directory per invocation; traces and logs of a failure are copied out before the next invocation clears `e2e/test-results`; every hypothesis records the observation that supports or contradicts it; absent classes say `not reproduced in N runs` with the real N.

**Never:** Raise a timeout, weaken an assertion, skip a test, add a retry, or change `.env`; claim a cause that rests on elapsed wall time alone; rerun blindly until green; run `cargo test --workspace` unless product code changed.

</intent-contract>

## Code Map

- `scripts/verify-browser.sh` -- local runner used for every run; unchanged.
- `e2e/playwright.config.ts` -- projects `existing` and `sharing-defaults` (depends on `existing`), `workers: 1`, `expect` 15 s, test timeout 90 s.
- `e2e/support.ts` and spec helpers -- readiness and hydration waits the failing specs use.
- `e2e/support.ts` `followAttentionRequests` (about line 2987) -- attributes every request after `next()` to the new visit, including requests of the document that `next()` is about to replace; a request the navigation aborts never ends, so `visit.live()` keeps it (used by `attention-list.spec.ts` `heldAfter`, `visitHome`, and `attention-surfaces.spec.ts` about line 727).
- `e2e/support.ts` `chooseShareRecipients` (about line 7655) and `appliedAfter` (about line 2524) -- the first waits for the cursor of the first matching preview response, but the page applies a newer read when a live frame arrives; `appliedAfter` already picks the applied read among all remembered ready reads by the surface's `data-reflected-cursor`.
- `e2e/support.ts` `switchToSimpleView` (about line 7098), `contextHeader` (line 248), `workspaceNav`; locale-switch clicks at `private-panel-usability.spec.ts:429`, `overview-decision-usability.spec.ts:450`, `progress-all-jobs.spec.ts:133` (local `switchToKorean`), `progress-tracer.spec.ts:250`, `understanding-journey.spec.ts:336` -- they press a shell control right after the document load. `crates/web/src/app_shell.rs` (about line 130) draws the work-mode control outside the context header and the language form with `return_to` `/` until the browser's own topic-list read names the topic (`crates/web/src/workspace_nav.rs` `nav_model`, `use_topic_list`); read only.
- `README.md` -- "Known non-deterministic results" table and "Local verification runner".
- `epic-experience-conformance/tickets.toml` -- entry 37 (read only).

## Tasks & Acceptance

**Execution:**
- [ ] Evidence: three full Turso runs at the baseline revision, failures preserved, failing specs rerun alone (`--project=existing --no-deps`).
- [ ] Diagnosis: competing explanations tested one variable at a time (server latency vs PG, lock waits, transaction boundaries, busy timeouts, helper readiness signal, shared-account state, workers, Turso container limits).
- [ ] `e2e/support.ts` `followAttentionRequests` -- a visit follows requests from the commit of the document it loads (main-frame navigation request, then `framenavigated`); requests of the replaced document stay with the previous visit. Update the doc comments. No spec assertion changes.
- [ ] `e2e/support.ts` `chooseShareRecipients` and `appliedAfter` -- wait until the preview applies some ready read of exactly the chosen set (the applied cursor picks among every remembered ready read; an optional `accept` on the value selects the set), instead of the first matching response's cursor. No timeout or assertion is weakened.
- [ ] `e2e/support.ts` -- add `shellNamesTopic(page)`: when the address is a topic address (`/topics/…`), wait until the context header is visible and the navigation's `input[name="return_to"]` holds the address path (both follow the shell's topic-list read). Call it first in `switchToSimpleView`, and add `showKorean(page)` (calls `shellNamesTopic`, presses the navigation's `한국어로 보기`, waits for `html[lang="ko"]`) used by the five locale-switch sites above instead of their own click and `lang` wait (`progress-all-jobs.spec.ts` keeps its viewport and private-panel steps, then calls it). No assertion or timeout is changed.
- [ ] `README.md` -- update the "Known non-deterministic results" table.
- [ ] Final evidence: three consecutive clean full Turso runs and one clean full PG run at the final revision, or the actual count.

**Acceptance Criteria:**
- Given the unchanged baseline revision, when three full Turso runs finish, then each outcome, trace and log of every failure and the alone-rerun results are retained under a run-owned evidence directory.
- Given each failure class, when it is classified, then the README table names a supported cause with linked evidence, `not reproduced in N runs`, or `unresolved`.
- Given a fix, when the original assertion runs, then it passes without a longer timeout, weaker assertion, skip or retry.
- Given the final revision, when the closing runs finish, then three consecutive full Turso runs and one full PG run show zero failures, no skipped dependency and no retries, or the actual consecutive count and what remains are recorded.

## Implementation Notes

Diagnosis (baseline `9553ac5`, three full Turso runs, run-owned dirs `/tmp/t1237/base-turso-{1,2,3}`): run 1 clean (374 passed); run 2 one failure `attention-list.spec.ts:330` (+4 `sharing-defaults` did not run); run 3 one failure `connector-sharing.spec.ts:196` (+4 did not run). Alone reruns (`--project=existing --no-deps`) passed; `--project=sharing-defaults --no-deps` passed (4). `attention-list:330` reproduced alone once in 20 repeats with the same signature.

- `attention-list:330` (3 observations, one signature): the extra open request is `POST read_incoming_expert_requests_reflected` that the topic page started 1 ms before the next `visitHome` navigation (`GET /`); the navigation aborts it with no `requestfinished`/`requestfailed`, and `next()` had already made the new visit current, so `visit.live()` lists it for the 15 s poll. The server answered every such request in under 130 ms with no WARN/ERROR/busy lines; a harness attribution defect, not load.
- `connector-sharing:196`: the preview sent seven `preview_sharing_reflected` reads in 380 ms; the second `shareCopy` expected the cursor of the first read for its recipient set while a live frame from the first share's commit made the page apply a newer read. Not reproduced alone in 20 repeats; same shape as the other helpers that pick the applied read by cursor.

Closing runs at `148fd64` (`/tmp/t1237/final-*`): Turso 1 clean (374 passed); Turso 2 three failures (`material-deletion:338`, `private-panel-usability:423`, `work-mode:231`); Turso 3 two failures (`material-deletion:92`, `material-deletion:338`); PG 1 clean (374 passed).

- `private-panel-usability:423` and `work-mode:231` (same root): a fresh topic document is drawn by the server without the viewer's topic list; the browser reads it a moment later, and only then does the shell name the topic (`nav_model`). Until then the language form's `return_to` is `/` and the work-mode control stands outside the context header. The trace of `private-panel-usability:423` shows `POST /api/locale` carrying `return_to=/` with the evidence page as `Referer`, redirected to `/`, so the awaited evidence area never appeared; for `work-mode:231` the switch applied (state `Simple`, note shown) and the announcement was empty, because the control is drawn again inside the context header when the list lands and its announcement signal is local to the old instance. Both specs press a control about 100-300 ms after the document load without waiting for the shell. Harness readiness defect; the visible state to wait for is the context header and the form's `return_to`.
- `material-deletion:338` (twice) and `:92` (once): each failing test's `RequestMaterialDeletion` command (or its progress read) met a 5 s object-store request timeout to the recovery record on the Turso stack (`object_store::client::retry … Timeout`, command answered 500 right after, `read_workbench_deletion_progress` 5.07 s). The same 5 s stall is logged 1-4 times in every full Turso run (base 1-3, closing 1-3: 1, 3, 0, 2, 4, 2 events; 74 progress reads each) and only fails a test when it lands on the command. It did not occur in 74 progress reads of the PG run, in 344 progress reads of `material-deletion.spec.ts` repeated 8 times alone on Turso, nor in 4520 S3 requests a standalone probe sent to the same RustFS image with four parallel clients (head, get, put, delete of shared keys); the other requests of the app were answered in under 0.5 s in the stall window and RustFS used under 10% CPU, so neither a stalled RustFS in isolation nor application starvation explains it.

## Plan Change Log

## Review Triage Log

### 2026-12-20 — Review pass
- verdicts: 16 findings (reviewer findings grouped by shared claim, every lens's claim sits in one row) — high 0, medium 3, low 6, false 7, maybe-false 0
- lenses: blind-hunter, edge-case-hunter, verification-gap, intent-alignment
- findings:
  - `[medium]` `[patch]` Blind/edge/gap/intent: README rows say "Fixed in 12.37" before post-fix evidence is recorded -- the closing runs were still to be done; the README rows and plan are reworded with the actual run counts after the final runs (patch applied at closing, see Auto Run Result).
  - `[medium]` `[patch]` Blind: evidence lives only in `/tmp/t1237` -- the Implementation Notes now name the run-owned directories, the per-failure facts (request, timestamps, server durations) and state that the directories are host-local.
  - `[medium]` `[patch]` Intent-alignment: hypotheses of the ticket (server latency, lock waits, busy timeouts, helper readiness, shared-account state, workers, container limits) were not recorded one by one -- recorded with their supporting or contradicting observation in the Implementation Notes.
  - `[low]` `[patch]` Edge: `chooseShareRecipients` doc said it always waits though an unchanged selection starts no read -- comment corrected.
  - `[low]` `[patch]` Blind: the two new README rows state different isolation policies -- aligned to the rule the other rows use (a recurrence after 12.37 is a real failure; rerun alone and record both runs).
  - `[low]` `[defer]` Blind/gap: no deterministic self-test for the `followAttentionRequests` ownership change or for the late-frame ordering of `chooseShareRecipients` -- the repository has no unit harness for `support.ts` helpers; evidence is `--repeat-each=20` (baseline 1 failure in 20, fixed 0 in 20) and the full runs. Would be settled by a helper self-test that holds an old-page read across `traffic.next()` and `goto`.
  - `[low]` `[reject]` Blind/edge/gap: `navigating`/`upcoming` stuck when the announced navigation never commits, `next()` called twice before a commit, same-document `framenavigated`, a visit announced for a router-only move -- every caller calls `next()` immediately before `goto`, a navigation click or a form post; guards would add state for a case no caller reaches (unlikely, fix adds complexity).
  - `[low]` `[reject]` Edge: requests between the first `next()` and the first commit are dropped, and requests of the new document before `framenavigated` stay with the previous visit -- the first is documented in the helper comment and no caller issues traffic there; CDP emits `Page.frameNavigated` before the new document's own fetches (the trace shows the new document's first read 170 ms after its navigation request).
  - `[low]` `[reject]` Blind/edge: `accept` may throw inside the response listener on an unexpected body -- every ready preview body carries `recipients` (typed wire value); a malformed body would be a product defect that should fail loudly.
  - `[false]` `[reject]` Edge: snapshots keyed by cursor could hide two reads of different sets under one cursor -- a cursor is the position of one read; the helper filters by set before keying.
  - `[false]` `[reject]` Edge/intent: "assertion is looser" -- the old assertion required the first matching response's cursor, which the page legitimately replaces on a live frame; the new one still requires the applied read to be a ready read of exactly the chosen set; no timeout was raised.
  - `[false]` `[reject]` Blind: `readyResponse` is dead after the change -- it has 19 other references (`incomingRead` and others).
  - `[false]` `[reject]` Gap: doc comment "nothing is followed before the first commit" wrong after a later `next()` -- the comment states the first-commit rule only for the first `next()`.
  - `[false]` `[reject]` Intent: R2/R5 (backend latency, cross-spec state) untested -- server latency, WARN/ERROR/busy counts and worker settings are compared in the Implementation Notes; neither reading explains the two reproduced classes.
  - `[false]` `[reject]` Intent: baseline 371 vs 374 passes -- the suite grew by specs added since the ticket was written (`374` is the count of the clean baseline run).
  - `[false]` `[reject]` Blind: README rows for the two `not reproduced` classes do not say what reopens them -- the isolation column keeps the rule (two failing runs are a real failure).

### 2026-12-20 — Second review pass (closing-run findings)
- verdicts: 2 findings — high 0, medium 2, low 0, false 0, maybe-false 0
  - `[medium]` `[patch]` closing run `close2-turso-1`: `work-mode.spec.ts:94` failed inside `shellNamesTopic` because a folded navigation does not draw `input[name="return_to"]` -- the `return_to` wait moved from `shellNamesTopic` to `showKorean` (unverified by a run).
  - `[medium]` `[defer]` `connector-sharing:196` still failed once at the `Share` click (no request sent) and `material-deletion` failed on 5 s object-store stalls -- not fixable from confirmed causes; recorded as unresolved in the README table.

## Auto Run Result

**Blocked: the closing gate is not met.** Revisions: `148fd64` (attention-request attribution, share-preview wait), `8f46c2b` (shell-names-topic waits), then the closing commit moving the `return_to` wait into `showKorean`.

| Backend | Run | Revision | Passed / failed | Failing specs |
|---|---|---|---|---|
| Turso | base 1 | 9553ac5 | 374 / 0 | - |
| Turso | base 2 | 9553ac5 | 369 / 1 (+4 not run) | attention-list:330 |
| Turso | base 3 | 9553ac5 | 369 / 1 (+4 not run) | connector-sharing:196 |
| Turso | closing 1 | 148fd64 | 374 / 0 | - |
| Turso | closing 2 | 148fd64 | 367 / 3 (+4) | material-deletion:338, private-panel-usability:423, work-mode:231 |
| Turso | closing 3 | 148fd64 | 368 / 2 (+4) | material-deletion:92, :338 |
| PG | closing 1 | 148fd64 | 374 / 0 | - |
| Turso | final 1 | 8f46c2b | 365 / 5 (+4) | connector-sharing:196, material-deletion:92, :334, understanding-journey:268, work-mode:94 (helper bug, fixed after) |
| Turso | final 2 | 8f46c2b | aborted on request | - |

Consecutive clean full Turso runs at the final revision: 0. No clean PG run at the final revision (the PG run at `148fd64` was clean; the later changes touch only e2e helpers). Causes with evidence are in Implementation Notes and the README table: harness defects fixed (attention request attribution; share-preview applied read; shell not yet naming the topic), and unresolved classes (object-store 5 s stalls on Turso in deletion specs; `Share` click racing a frame on Turso's 250 ms reconcile delivery; `understanding-journey:268`). Narrow checks: `attention-list:330` 20/20 and `connector-sharing:196` 20/20 alone after the fixes; six affected specs 36 passed + the known narrow-order `work-mode:94`. `followup_review_recommended`: true (unverified `showKorean` follow-up, unresolved classes). Residual risk: Turso full runs still fail about every other run.

Note added by 12.40 (2026-12-21, plan state unchanged): the `material-deletion` 5 s stalls are identified in the 12.40 plan; the Turso `ledger_head` statement was changed at `23b7bed`, and three consecutive clean full Turso runs and one clean full PG run followed at that commit (12.40 Auto Run Result).

**Closing gate met (2026-12-21, recorded from the 12.40 plan; supersedes the "Blocked" verdict above).** At commit `23b7bed6b4993eab7994b6b70b057d49d1fd49c2` (it contains the 12.37 helper fixes, the 12.39 share-frame wait and the 12.40 `ledger_head` seek) three consecutive full Turso runs passed 374 of 374 (c1 3171 s, c2 2721 s, c3 2862 s) and one full PG run passed 374 of 374 (p1 2479 s). That is the gate this ticket named: three consecutive clean full Turso runs and one clean PG run at one revision. The causes are closed as follows: the harness defects were fixed here and in 12.39; the `material-deletion` 5 s stalls are identified in 12.40 (the `ledger_head` table scan on serve-pool threads) and the statement was changed; what is not claimed: that the clean runs prove the stalls gone (stalls of about 1-3 s remain, see the 12.40 plan's open items). Closed on this ticket's own criteria.

## Verification

**Commands:**
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso` (and `pg`) -- expected: zero failures.
- `cargo xtask verify`, `npm run check:helpers`, `npm run typecheck` (in `e2e`) -- expected: success.
- `cargo test --workspace --no-fail-fast` -- only if product code changed.
- `attention-list.spec.ts:330` with `--repeat-each=20` alone on Turso -- expected: 20 passed (baseline 19 passed, 1 failed).
