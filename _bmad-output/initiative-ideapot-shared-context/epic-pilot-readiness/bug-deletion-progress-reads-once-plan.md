---
title: '13.23 The deletion row reads its progress again until the removal shows'
type: 'bugfix'
ticket: '23'
created: '2026-12-24'
status: 'draft'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** After a person requests a deletion, the row reads the progress once. A live update can draw the row before the server has finished the removal, so the row says "Removing, not confirmed yet" and stays there although the removal ended a moment later.

**Approach:** While the row shows the removing stage, read the progress again after 0.5, 1, 2, 4 and 8 seconds, then stop. Stop earlier when the stage moves on, when the person presses the check button, or when the row goes away.

## Boundaries & Constraints

**Always:** An automatic read changes only the state line, the note and the reasons. It moves no focus and adds no announcement. The check button stays usable the whole time and its answer wins over a waiting read. A read that fails during the retries keeps the last shown state and counts as one of the five.

**Never:** No change to the server's judgment, the removal, the recovery record or the wording. No reading without an end. No loosened assertion in a spec.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| First read is early | first answer "removing", removal then ends | the row shows the new state without a press | none |
| Removal does not end | every answer "removing" | six reads in total, then none; the check button works | none |
| First answer is later than the removal | first answer "steps remain" or "confirmed" | one read, as today | none |
| Check pressed while waiting | a retry is due | only the check's answer and notice show | none |
| First read fails | error | unreadable message and check button, as today | no automatic read |
| Row leaves the page | person moves to another area | no later read | none |

</frozen-after-approval>

## Code Map

- `crates/web/src/materials.rs`, `PendingDeletionRecord` -- the one read in `use_effect`, the `generation` guard that drops an older answer, and `onretry`. `DeletionProgressView` draws the state and stays unchanged.
- `crates/web/src/live_updates.rs:120`, `crates/web/src/job_progress.rs:151` -- existing `TimeoutFuture` waits to follow.
- `crates/web/src/workbench.rs`, `remove_after_request`, `read_workbench_deletion_progress` -- the answer to the request waits for the removal; the live update does not. Unchanged.
- `e2e/offline-records.spec.ts:254` -- fails alone today: the failing test this fix starts from.
- `e2e/material-deletion.spec.ts` -- the deletion journeys; the home of the two new tests, with `page.route` answering the progress read.
- `README.md`, known-results table, the two `material-deletion` rows -- update after the fix.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/web/src/materials.rs` -- add the bounded repeated read in `PendingDeletionRecord`, guarded by the existing generation.
- [ ] `e2e/material-deletion.spec.ts` -- one test where the first progress answer is the early one and the row corrects itself without a press or a focus change; one where every answer is "removing" and the reads stop after six, with the check button still working.
- [ ] `README.md` -- change the known-results rows this fixes and describe the behavior where the deletion journey is documented.

**Acceptance Criteria:**
- Given `offline-records.spec.ts` run alone, when it runs on PostgreSQL and on Turso, then it passes on both.
- Given an early first answer, when the removal ends, then the row changes without a press and the focus stays.
- Given a removal that never ends, when the row stays open, then no more than six reads are sent.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

The alternative, reading again when the request's own answer arrives, fixes only the page that sent the request. A second member's page, or a page whose answer was lost, would still stay on the early state. The bounded repeat covers those too, and also the outcome record that is written after the commit.

## Verification

**Commands:**
- `cargo clippy -p ideapot-web --all-targets --features server -- -D warnings` and the wasm clippy of the README -- expected: no warnings
- `cargo test -p ideapot-web --features server` -- expected: all pass
- `scripts/verify-browser.sh . <owned evidence dir> both --project=existing --no-deps offline-records.spec.ts material-deletion.spec.ts` -- expected: all pass on both backends
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
