---
title: '12.39 Connector sharing: wait for the first share''s frame before the second share'
type: 'bugfix'
ticket: '39'
created: '2026-12-20'
status: done
baseline_revision: '1a03a8be5b0622e6db4d5d992122f005cef2313c'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context: ['{project-root}/CONVENTIONS.md', '{project-root}/README.md']
warnings: []
deferred:
  - summary: >-
      No committed deterministic check fails when the `share`-frame wait in `shareCopy` is removed; natural repeats cannot tell the revision from the baseline.
    evidence: |-
      12.37 recorded `:196` passing 20 of 20 alone at its revision, and the lost click needs the frame to be handled inside a window of about 10-30 ms around Playwright's click
      (5 of 43 attempts with a held and released frame). Two paired sweeps on the modified tree without the wait found no loss either: frame delay 60-340 ms
      (0 of 29) and click time 40-280 ms in 4 ms steps (0 of 61). Settled by a helper self-test that holds the frame (the temporary repro's gate) and
      asserts the second `shareCopy` does not open its preview before release.
    location: >-
      e2e/connector-sharing.spec.ts shareCopy, e2e/support.ts appliedShareFrame
    severity: medium
  - summary: >-
      That no `material`, `claim` or other wake-kind frame can still arrive after the first share's `share` frame is argued from stream order, not observed for coalesced reconcile delivery.
    evidence: |-
      In the held-frame attempts the two `material` frames of the CLI commits were held before the `share` frame. A frame of an earlier commit delivered after the
      share frame would still restart the next preview; settled by a read of `crates/server/src/sse/mod.rs` reconcile delivery order or a run that
      records frame order under load.
    location: >-
      crates/server/src/sse/mod.rs, e2e/support.ts appliedShareFrame
    severity: medium (unverified)
---

<intent-contract>

## Intent

**Problem:** `connector-sharing.spec.ts:196` still fails in full Turso runs at the second `Share` click, which sends no request: the first share's commit frame reaches the page when the server's reconcile poll next runs (250 ms polling interval, not a delivery deadline; 250-320 ms after the response in the observed run), wakes the second preview (`PREVIEW_WAKE_KINDS` contains `share`), the preview read restarts, `Share` becomes `aria-disabled` and its handler ignores the click that Playwright had already decided to make. The same ticket also covers the unrun 12.37 edit that moved the `return_to` wait from `shellNamesTopic` to `showKorean`.

**Approach:** Reproduce the order first with a frame held and released around the click (evidence in Implementation Notes). Then make the spec wait for observable proof that the page's own live listener handled the `share` frame of the topic the first share's commit rang, before the second share opens its preview; change no product code, timeout, retry or assertion. Verify with narrow repeats, the recorded final order, and one full Turso run for `private-panel-usability:423`, `work-mode:231`, `work-mode:94`.

## Boundaries & Constraints

**Always:** One Compose stack at a time through `scripts/verify-browser.sh` with a run-owned env file and a `.owned` evidence directory; the proof is the application's own listener (`captureSources`/`applicationNotifications`), a frame of kind `share` for this topic that arrives after the first share began; a failure in a full run is classified as a sync defect or the 12.38 app stall by the server's request timing before anything is changed; at most three full Turso runs for this ticket.

**Never:** A sleep, longer timeout, retry, skipped test or looser assertion as the fix; a wait that an unrelated frame, the first command's response or an applied preview alone can satisfy; a spec change to hide a 12.38 stall; any product change; `.env`, `/mnt/build/cargo` or `/mnt/build/cargo-ra` edits.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Frame already applied | the first share's `share` frame reached the page before the second preview opens | the second preview starts under that frame's minimum; its `Share` click sends exactly one `share_selected_items` request | No error expected |
| Frame arrives late | the frame arrives when the reconcile poll next runs (250-320 ms after the first share's response in the observed run) | the second share waits for it, then opens its preview and clicks once | the wait fails with a message naming the missing frame after the 15 s expect timeout |

</intent-contract>

## Code Map

- `e2e/connector-sharing.spec.ts` -- `open()` (builds the registrant page before sign-in), `shareCopy()` (line ~113: open, choose, confirm, share), second share at line ~216; the other two tests share once.
- `e2e/support.ts` -- `captureSources` (line ~6169) and `applicationNotifications` (line ~5909) record the frames the application's own listener handled; `confirmMaterialShare` (line ~7727) returns after the response and `Shared.` status; the new helper sits next to them. Do not change `confirmMaterialShare`: other specs call it without `captureSources`.
- `crates/web/src/sharing_preview.rs` -- read only: `PREVIEW_WAKE_KINDS`, `PreviewBody` (read restarts when the minimum changes), the `share-confirm` handler that returns when the read is not ready.
- `README.md` -- "Known non-deterministic results" row for `connector-sharing.spec.ts:196` and the 12.37 rows for `private-panel-usability:423` and `work-mode:231`/`:94`.
- `_bmad-output/.../story-compose-e2e-gate-diagnose-intermittent-turso-failures-and-fi-plan.md` and the 12.38 plan -- read only.

## Tasks & Acceptance

**Execution:**
- [x] Evidence: reproduce the lost click with a held and released frame (run-owned `/tmp/t1239`, temporary spec not committed; done, see Implementation Notes).
- [x] `e2e/support.ts` -- add `appliedShareFrame` (or similarly named): takes the page, topic and a command, notes `applicationNotifications(page).length` before the command, runs it, and polls until a frame of kind `share` with that `topic_id` exists after that index.
- [x] `e2e/connector-sharing.spec.ts` -- call `captureSources(registrant)` in `open()` before sign-in; in `shareCopy` wrap the confirm in the helper so the second share opens only after the first share's frame was handled.
- [x] `README.md` -- update the `connector-sharing.spec.ts:196` row with what reproduced, the supported cause and the real verification counts; update the 12.37 rows only with what the full run shows.
- [x] Verification: 20 of 20 isolated Turso passes at `:196`, the recorded final 1 order, `npm run check:helpers`, `npm run typecheck`, `cargo xtask verify`, and one full Turso run (private-panel-usability:423, work-mode:231, work-mode:94).

**Acceptance Criteria:**
- Given the second share, when the first share's frame is held and released around the click, then the unmodified spec can lose the click (evidence) and the modified one cannot reach the click before the frame was handled.
- Given the modified spec, when `:196` runs alone 20 times and in the order connector-refresh, connector-scope, `connector-sharing:125`, `:196`, then every run passes and each second click sends exactly one request.
- Given a full Turso run, when it ends, then `private-panel-usability:423`, `work-mode:231` and `work-mode:94` are recorded as passed, or each failure is named with its cause (sync defect or the 12.38 stall, from the server's request timing).

## Implementation Notes

Route: full, chosen because the ticket requires an implementing subagent (the change itself is about 40 lines in three files).

Evidence (baseline `1a03a8b`, Turso Compose stack, temporary spec `e2e/repro-1239.spec.ts`, not committed; logs `/tmp/t1239/repro1`, `/tmp/t1239/repro2`, host-local). Per attempt the registrant registers two file materials by CLI, shares the first with the page's `EventSource` `change` listener held (a gate in an init script; every frame is queued and released on demand), opens the second share's preview, chooses the recipient (the applied read of that set is awaited), waits until the held queue holds the first share's `share` frame, waits for `Share` not to be `aria-disabled`, and then starts the click and releases the queue after a delay of 0-20 ms. A page-side log records frames, `fetch` of `preview_sharing_reflected`/`share_selected_items` and the click (capture listener on `#share-confirm`, with its `aria-disabled`).

- repro1 (10 attempts, delays 0/3/8/15/30/60 ms): 9 sent one `share_selected_items`; attempt 8 (delay 8 ms) sent none and left the preview open.
- repro2 (33 attempts, delays 0-20 ms in 2 ms steps): 29 sent one request; attempts 18 (14 ms), 25 (6 ms), 27 (10 ms), 28 (12 ms) sent none and left the preview open. 5 of 43 attempts in all.
- The failing order, identical in all 5: the second preview applied its read and `Share` was enabled; Playwright's click began; the held `share` frame was handled by the page's listener; 1.6-2.0 ms later the preview issued a new `preview_sharing_reflected` read (the minimum had changed); then the click reached `#share-confirm` with `aria-disabled="true"` 13-37 ms after the frame, and `PreviewReady`'s `share-confirm` handler returned because the read was not ready (`is_ready`/`share_ready`): no `share_selected_items`, preview still open. In the passing attempts the click reached the button with `aria-disabled=null` before the frame was handled and the request followed 0.3 ms later.
- In the natural run the frame arrives 250-320 ms after the first share's response (held-frame log: share frame 312-390 ms after the click on the first `Share`), after the second preview has applied its first read (the helper's wait ends 100-200 ms after the first share's response): the hypothesis of the ticket is the observed order. The late `material` frames of the CLI commits that precede (two per attempt) are in the same stream, so waiting for the `share` frame also covers them (the stream is ordered).

## Plan Change Log

## Review Triage Log

### 2026-12-20 — Review pass
- verdicts: 25 findings — high 0, medium 5, low 13, false 6, maybe-false 1
- lenses: blind-hunter, edge-case-hunter, verification-gap, intent-alignment
- findings:
  - `[medium]` `[defer]` Blind: 20 of 20 passes cannot show the fix because the failure rate is about 9% and the held-frame repro was not rerun against the modified spec -- two paired sweeps on the modified tree without the wait (frame delay 60-340 ms, 0 of 29; click time 40-280 ms, 0 of 61) found no loss either, so no run discriminates the revisions; same root as the verification-gap finding, deferred with what would settle it.
  - `[low]` `[reject]` Blind: `appliedShareFrame` throws an opaque `TypeError` when `captureSources` is not installed -- its only caller's `open()` installs it and the doc comment names the requirement; a guard adds code for a state no caller reaches.
  - `[low]` `[reject]` Blind: slicing by array length breaks if the page navigates during the command -- `confirmMaterialShare` does not navigate and the other `applicationNotifications` users slice the same way.
  - `[low]` `[reject]` Blind: any `share` frame of the topic can satisfy the wait, not one tied to this commit -- the command's response carries no cursor, no other commit rings `share` for this topic between the snapshot and the poll in these tests (the recipient never shares), and the stream is ordered.
  - `[false]` `[reject]` Blind: the I/O matrix omits error paths -- the missing-frame case is row 2 (the poll names the missing frame after 15 s); a SQLite backend delivers the frame earlier, which is row 1; a reload mid-share is not reachable in the spec.
  - `[false]` `[reject]` Blind: the second scope item (the `showKorean` edit) has no task -- ticket item 4 is a verification (a full Turso run with three named specs), covered by the verification task and acceptance criterion 3; no code change is part of it.
  - `[medium]` `[patch]` Blind: README row and plan record disagree (counts missing, plan status, internal Playwright wording) -- patched at closing: the README row states the actual counts and what is unproven, the plan is finalized with the Auto Run Result.
  - `[low]` `[reject]` Blind: file name truncation, "about 40 lines" estimate, import order, two statements on one line -- cosmetic; the one-line form keeps the declarations of the tests at `:125` and `:196` that the ticket, the README and the plans name; the file name is the ticket tool's.
  - `[false]` `[reject]` Edge: other `PREVIEW_WAKE_KINDS` frames can follow the `share` frame -- the held-frame logs of 43 attempts show only `share` frames after the first share's commit; the `material` frames come from the CLI commits before it.
  - `[low]` `[reject]` Edge: a full document load between snapshot and poll resets the array -- no navigation in `shareCopy`; same as the slicing finding.
  - `[low]` `[reject]` Edge: the frame can arrive as `resync` or `access_recheck` after a reconnect -- not in a run without a connection loss; the wait then fails loudly with its message, it never passes wrongly.
  - `[false]` `[reject]` Edge: the application's listener may throw and skip the recording -- a throwing live listener is a product failure the spec should show.
  - `[low]` `[reject]` Edge: `captureSources` is required -- duplicate of the Blind finding on the missing-capture `TypeError`.
  - `[low]` `[reject]` Edge: the wait is not correlated to the commit -- duplicate of the Blind correlation finding.
  - `[medium]` `[patch]` Edge: "exactly one request" is claimed and not checked -- `appliedShareFrame` now records `share_selected_items` requests while the command runs and asserts exactly one.
  - `[maybe-false]` `[defer]` Edge: waiting for the `share` frame covers earlier `material` frames only by stream order, not observed for coalesced reconcile delivery -- deferred as medium unverified; what would settle it is recorded in `deferred`.
  - `[medium]` `[defer]` Verification gap: no committed check fails when the wait is removed -- see the first row; the held-frame harness is the temporary repro, which does not belong in the suite without a self-test.
  - `[false]` `[reject]` Gap (other): the change is unverified -- the runs are recorded in Auto Run Result.
  - `[low]` `[reject]` Gap (other): latent navigation hazard of the length snapshot -- same as the Blind slicing finding.
  - `[low]` `[reject]` Gap (other): `captureSources` on the registrant page of all three tests -- the order run passed `:125` and `:196`; `:258` runs in the full run recorded below.
  - `[false]` `[reject]` Intent: no executed verification in the diff -- the diff is the code, the runs are in the Auto Run Result.
  - `[low]` `[reject]` Intent: the repro is induced (held frame), not a natural trace -- the ticket allows either, and natural repeats do not hit the window (12.37 recorded 20 of 20 alone; the two paired sweeps found no loss); the induced one names the order.
  - `[low]` `[reject]` Intent: the helper proves "handled", not "applied" -- the listener sets the live signal synchronously and the next preview mounts under its cursor; the observed order shows the restart 1.6-2.0 ms after handling.
  - `[low]` `[reject]` Intent: the wait runs in every `shareCopy`, not only before the second share -- one wait per share costs at most one reconcile interval and leaves no unwaited commit.
  - `[medium]` `[patch]` Intent: no assertion that the click sends exactly one request -- patched with the Edge request-count assertion.

## Auto Run Result

**Built.** The second share now opens only after the page's own live listener handled a `share` frame of the topic that arrived after the first share began, and the helper asserts that Share sent exactly one `share_selected_items` request. No product code, timeout, retry or assertion was weakened.

Files changed: `e2e/support.ts` (`appliedShareFrame`: request count plus frame wait), `e2e/connector-sharing.spec.ts` (`captureSources(registrant)` in `open()`, `shareCopy` waits through the helper; the tests stay at `:125`, `:196`, `:255`), `README.md` (the `connector-sharing:196` row, the shell-names-topic row, the `material-deletion` row), this plan.

Race named: the lost click is the order frame handled, then preview read restarts (new minimum), then the click reaches `#share-confirm` with `aria-disabled="true"` and the handler returns; reproduced 5 times in 43 held-and-released attempts (see Implementation Notes).

| Stage | Command / scope | Revision | Result |
|---|---|---|---|
| Repro | temporary held-frame spec, Turso, 10 attempts (`/tmp/t1239/repro1`) | `1a03a8b` | 9 sent one request, 1 sent none |
| Repro | same, 33 attempts (`/tmp/t1239/repro2`) | `1a03a8b` | 29 sent one request, 4 sent none |
| Sweep (unfixed share order) | frame delay 60-340 ms, 29 pairs (`/tmp/t1239/sweep`) | modified tree, wait removed in the old arm | 0 lost in each arm |
| Sweep | click time 40-280 ms in 4 ms steps, 61 pairs (`/tmp/t1239/sweep2`) | same | 0 lost in each arm |
| Narrow | `connector-sharing.spec.ts:196 --repeat-each=20` (`/tmp/t1239/rep20`, rerun after the request-count patch `/tmp/t1239/rep20b`) | modified tree | 20 passed, 20 passed |
| Narrow, final 1 order | connector-refresh, connector-scope, `:125`, `:196` (`/tmp/t1239/order`, rerun `/tmp/t1239/orderb`) | modified tree | 8 passed, 8 passed |
| Full Turso 1 of 3 allowed (`/tmp/t1239/full1`, 2710 s) | whole suite | final modified tree | 373 passed, 1 failed (`data-processing-approval.spec.ts:177`), 0 did not run |
| `npm run check:helpers`, `npm run typecheck` (in `e2e`) | local | modified tree | exit 0, exit 0 |
| `cargo xtask verify` | local | modified tree | exit 0 (`ALL GUARDS PASSED`) |

Full run 1: `private-panel-usability:423`, `work-mode:231`, `work-mode:94` and the three tests of `connector-sharing` passed; the run was not clean. The one failure, `data-processing-approval.spec.ts:177`, is the 12.38 stall and not a sync defect: `apply_data_processing_change` answered 500 after 5.039 s (`object_store::client::retry` transport Timeout, `t1238 slow store call elapsed_ms=5001 ok=false`), so the spec's wait for the following `read_data_processing_policy` timed out; no frame or preview was involved. Recorded in the README `material-deletion` row. No spec was changed for it.

Review: 25 findings; 3 patched rows in 2 entries (README record, exactly-one request assertion; the latter raised by two lenses), 3 deferred rows in 2 frontmatter entries (no deterministic guard that fails when the wait is removed; frame order after the `share` frame argued, not observed), 19 rejected with the reasons in the Review Triage Log. `followup_review_recommended: true`: two medium entries were patched, and the unverified risk is that no run discriminates the modified spec from the baseline (the lost click needs a 10-30 ms window) and that a late non-`share` wake frame after the `share` frame would still restart the next preview.

Residual risk: the fix rests on the held-frame reproduction and the frame mechanism; no run was shown to fail without it. The full run did not discriminate the two versions: no run fails without the fix (the paired sweeps lost zero clicks in both arms, 0 of 29 and 0 of 61), and the held-frame reproduction lost 5 of 43 on the old order. The full run's `connector-sharing:196` passed; that says nothing about the fix. The ticket is done for its stated scope (a spec wait on observable proof, no product change), not because a run fails without it. The 12.38 5 s stall still fails an unpredictable spec per full Turso run.

## Verification

**Commands:**
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso --project=existing --no-deps connector-sharing.spec.ts:196 --repeat-each=20` -- expected: 20 passed.
- `scripts/verify-browser.sh <worktree> <evidence-dir> turso --project=existing --no-deps connector-refresh.spec.ts connector-scope.spec.ts connector-sharing.spec.ts:125 connector-sharing.spec.ts:196` -- expected: all passed.
- `npm run check:helpers`, `npm run typecheck` (in `e2e`), `cargo xtask verify` -- expected: success.
- one full Turso run via `scripts/verify-browser.sh <worktree> <evidence-dir> turso` -- expected: the three named specs pass.
