---
title: '17.9 A late focus move no longer takes over after paging'
type: 'bugfix'
ticket: '9'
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

**Problem:** Right after paging in the understanding check, a press on "Check understanding" is sometimes lost, in about one full browser run of three, on both backends. The likely cause is the focus move that paging schedules for two animation frames later. It is not proven.

**Approach:** First reproduce the loss by holding that one focus move. Then make a scheduled focus move give up when the person has focused or pressed something else since it was scheduled. If the reproduction shows another cause, stop and report it instead of applying this fix.

## Boundaries & Constraints

**Always:** Paging by keyboard or pointer still lands on the new step's answer when the person does nothing else. The existing rule that a work-mode switch cancels a waiting move stays.

**Never:** No longer timeout, no second press and no retry in a test to hide the loss. No loosened assertion. No change to what the check sends or validates.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Page, then nothing | move waiting | focus lands on the new answer | none |
| Page, then type the reason | move still waiting | the move is dropped; the reason keeps every character | none |
| Page, then press Check understanding | move still waiting | the check is sent once | none |
| Page twice quickly | two moves waiting | only the last one lands | none |
| Another cause is found | reproduction negative | stop; captured events in the notes | ask the user |

</frozen-after-approval>

## Code Map

- `crates/web/src/understanding_forms.rs:991-1013` -- each Previous or Next changes the step and schedules the focus; `:887-933` -- the last-page rule and the submit handler.
- `crates/web/src/section_scroll.rs:195-223`, `crates/web/src/machine_text.rs:417-426` -- the scheduled focus: two animation frames, plain `.focus()`, and a counter that only a work-mode switch raises.
- Other users of the same primitive: `claim_drafts.rs:788-793`, `artifact_forms.rs:800-808`, `form.rs:1587-1594,1634`. They get the fix with it: check their focus tests.
- `e2e/support.ts:3525-3580,1774-1789` -- `moveCheckStep`, `answerQuestion`, `fillCheckReason`, `submitForm`.
- `e2e/understanding-journey.spec.ts:172,268` -- the failing tests; the home of the new one.

## Tasks & Acceptance

**Execution:**
- [ ] `e2e/understanding-journey.spec.ts` -- a test that holds the last scheduled focus move, types the reason and presses the button, then releases it. Show that it fails, and record whether the reason was empty or the press missed.
- [ ] `crates/web/src/section_scroll.rs` (and `machine_text.rs` if needed) -- drop a waiting focus move when the active element or a pointer press changed after it was scheduled.
- [ ] same spec -- paging by keyboard alone still lands on the new answer; two quick steps land on the last.
- [ ] `README.md` -- the known-results row.

**Acceptance Criteria:**
- Given the held focus move, when the reason is typed and the button pressed, then the test fails before the change and passes after it.
- Given both backends, when `understanding-journey.spec.ts` runs ten times on each, then every run passes.
- Given the other users of the scheduled move, when their specs run, then they pass.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

## Verification

**Commands:**
- `cargo test -p ideapot-web --features server` and both `ideapot-web` clippy runs of the README -- expected: no failures, no warnings
- `scripts/verify-browser.sh . <owned evidence dir> both --project=existing --no-deps understanding-journey.spec.ts --repeat-each=10` -- expected: all pass
- `scripts/verify-browser.sh . <owned evidence dir> both --shards 4` -- expected: all pass
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
