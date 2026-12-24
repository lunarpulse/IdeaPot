---
title: '17.9 A late focus move no longer takes over after paging'
type: 'bugfix'
ticket: '9'
created: '2026-12-24'
status: done
baseline_revision: 'f1ce5c7'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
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
- [x] `e2e/understanding-journey.spec.ts` -- a test that holds the last scheduled focus move, types the reason and presses the button, then releases it. Show that it fails, and record whether the reason was empty or the press missed.
- [x] `crates/web/src/section_scroll.rs` (and `machine_text.rs` if needed) -- drop a waiting focus move when the active element or a pointer press changed after it was scheduled.
- [x] same spec -- paging by keyboard alone still lands on the new answer; two quick steps land on the last.
- [x] `README.md` -- the known-results row.

**Acceptance Criteria:**
- Given the held focus move, when the reason is typed and the button pressed, then the test fails before the change and passes after it.
- Given both backends, when `understanding-journey.spec.ts` runs ten times on each, then every run passes.
- Given the other users of the scheduled move, when their specs run, then they pass.

## Implementation Notes

**Reproduction (before the change, Turso, `understanding-journey.spec.ts`):** the test holds the focus move that `Next question` schedules and records focusin, input, pointer, mouse, click and submit events. With the move released after three typed characters of the reason, the move's `focusin` landed on `check-understanding-answer-1`, the remaining characters went into that answer, and the reason ended as `"Late "` instead of the full text. A missed press was **not** reproduced: with the move released right after the button's `pointerdown`, the check was sent once. The cause of the lost check in full runs is still not known.

**Cause proven (hosted CI, 2026-12-24, after the build).** Run 51565323488 at `f1ce5c7`, before this change, failed on PostgreSQL in `alignment-stance.spec.ts:31` with the same sign: the press on Check understanding sent nothing for 90 seconds. Its page snapshot shows the reason's text appended to the second answer, the reason empty, and "Reason is required". So the press was not lost: the late move had put the text in the wrong field and the form refused. The two sentences below and above that call the cause unknown were written before this.

**Change:** `JS_FOCUS_ELEMENT_SCRIPT` (`machine_text.rs`) counts what the person does after the move is scheduled (capture-phase `pointerdown`, non-repeat `keydown`, `input`, `click`) and gives up when the count changed; the work-mode handoff check stays first. Where the focus is does not decide. Every user of `focus_element_when_settled` gets it. Tests: a unit test in `section_scroll.rs`; in `understanding-journey.spec.ts` typing, press (separate pointer down and up), a key held down, keyboard paging, and two quick steps. No spec follows a link to a sent request from another area (the attention list that links to it is drawn on the overview only); `expert-and-checks.spec.ts` already asserts the focus ends on the record after the attention link is followed from the overview, and it passes with the new rule.

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-24). All five findings were routed to `patch` and fixed.

| Verdict | Finding | Fix |
|---|---|---|
| high | the page's own focus on the main area made a request opened from the overview lose its focus | only what the person does cancels a waiting move |
| medium | keyboard and assistive activations that move no focus were not counted | key, input and click events count too |
| medium | the element a move had focused last was exempt for good | the exemption is gone |
| medium | the tests released the outer frame, so an assertion could run before the move | the inner callback is held and released at once |
| low | the README said more than was shown | only the cut reason is claimed |

## Auto Run Result

**Summary.** A focus move that paging scheduled no longer takes over once the person has typed or pressed something. Before, text typed right after paging could be cut and go on in another field. A missed press was not reproduced, so the cause of the lost check in full runs is still not known.

**Verification (2026-12-24, after the review fixes; exit status 0).** The typing test failed before the change. After it: `understanding-journey.spec.ts` ten times on each backend with the first rule and five times on PostgreSQL with the final rule; web tests: 1,595 passed; workspace and wasm clippy; `cargo xtask verify`: `ALL GUARDS PASSED`; full suite in 4 shards: PostgreSQL 388 passed in 866 s, Turso 388 passed in 820 s.

## Design Notes

## Verification

**Commands:**
- `cargo test -p ideapot-web --features server` and both `ideapot-web` clippy runs of the README -- expected: no failures, no warnings
- `scripts/verify-browser.sh . <owned evidence dir> both --project=existing --no-deps understanding-journey.spec.ts --repeat-each=10` -- expected: all pass
- `scripts/verify-browser.sh . <owned evidence dir> both --shards 4` -- expected: all pass
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
