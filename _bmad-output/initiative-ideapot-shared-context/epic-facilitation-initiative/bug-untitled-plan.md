---
title: '14.11 A last unit taken by another tab ends the automatic run exhausted, with its next check'
type: 'bugfix'
ticket: '11'
created: '2026-12-23'
status: 'built'
baseline_revision: '7015f44'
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

**Problem:** An automatic step reads the session, then admits its model call against that session version. If another tab commits the last question of the limit in between, the admission fails as a version conflict, not as an exhausted budget. The run then closes as interrupted and nothing says what to check next.

**Approach:** When a step's admission is refused by a conflict before any charge, read the session again. If the question budget now blocks the session, end the run exhausted at that step, exactly as the existing budget refusal does. Otherwise keep today's behavior.

## Boundaries & Constraints

**Always:** The refusal is free: no provider call, no debit, the saved answer stays. The skipped step (answer review, context check or next question) becomes the run's next check, bound to its question. A run that a stop already closed stays as the stop left it.

**Never:** A conflict with budget left is never shown as exhausted, and the step is never retried. No change to charged errors, to the topic-version rule, to the domain events, or to the screen.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Last unit taken before the review, the context check or the next question | another command debits the last unit after the step read the session | run exhausted; next check names that step and question; the command returns the saved state | none |
| Session changed, budget left | another command commits without using the last unit | as today: conflict, run interrupted, no next check | conflict returned |
| Topic changed as well | the topic version moved during the race | as today: run interrupted | conflict returned |
| Run stopped during the race | the owner's stop closed the run | the stop stays, no next check | conflict returned |
| First start | no run exists yet | as today: free refusal, no run | conflict returned |
| Continue after a raised limit | manager raises the limit, owner resumes and starts again | the new run continues at the next check when its answer is readable and current | as other exhausted runs |

</frozen-after-approval>

## Code Map

- `crates/application/src/services/automatic_questions.rs`, `run_step` -- the error branch after `call_model`; only `BudgetExhausted` with an existing run and a subject reaches `end_exhausted`. A lost session version arrives as `Conflict`.
- same file, `end_exhausted` -- requires a generating run and commits against the session and topic versions, so a stop or a topic change during the race already refuses it with `Conflict`. `budget_refused` -- the same end when the budget was gone at the step's first read.
- `crates/application/src/services/model_admission.rs`, `call_model` -- an admission conflict maps to the uncharged `Conflict`; a conflict after the admission is `CallConflict` and stays charged.
- `crates/domain/src/ai_session.rs`, `budget_block` -- the judgment to reuse.
- `crates/application/tests/automatic_questions.rs` -- `Recording` wraps the commit port (the place to run another command just before a chosen admission commit); `assert_exhausted_at`; `with_one_unit_left_the_manual_question_admits_and_the_automatic_step_is_refused` (the neighbouring case, where the budget was already gone at the step's read); `a_new_start_continues_at_the_scope_check_and_then_asks_the_next_question`.

## Tasks & Acceptance

**Execution:**
- [x] `crates/application/tests/automatic_questions.rs` -- let `Recording` run one prepared session commit just before the admission of a chosen step; add failing tests for the race at each of the three steps, then tests for the free refusal, for the conflict with budget left, for a stop during the race, and for continuing after a raised limit. Show that the race tests fail before the fix.
- [x] `crates/application/src/services/automatic_questions.rs` -- in `run_step`, treat an uncharged `Conflict` of an existing run with a subject like the budget refusal when a fresh read shows `budget_block`; share one code path with the `BudgetExhausted` case.

**Acceptance Criteria:**
- Given the race at any of the three steps, when the step's admission conflicts, then the run is exhausted with that step as its next check, the debit count is unchanged and the provider was not called for it.
- Given a conflict with budget left, when the admission fails, then the run ends interrupted without a next check, as before.
- Given an exhausted run from the race, when the limit is raised and the owner starts again, then the new run continues at the recorded step.
- Given the change, when `cargo xtask conformance` runs, then the transcripts of the three stores are identical.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-24).

| Verdict | Route | Finding | Fix |
|---|---|---|---|
| high | patch | a failed re-read replaced the conflict with a storage error, which does not settle the run: it stayed generating | the conflict is kept unless the read shows the limit reached |
| medium | patch | the budget-left test also passed for a stranded run | asserts the run is interrupted |
| medium | patch | no test for a topic change during the race | added |

## Auto Run Result

**Summary.** When another command takes the last unit between a step's read and its admission, the automatic run now ends exhausted with that step as its next check. Conflicts with budget left, stops and topic changes end as before.

**Verification (2026-12-24, after the review fixes; exit status 0 for each).** Before the fix the four race tests failed. After it: `automatic_questions` 59 passed and `ai_session` 54 passed; `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --exclude ideapot-web -- -D warnings`; `cargo xtask conformance`: all 3 backends passed, transcripts identical; `cargo xtask verify`: `ALL GUARDS PASSED`. The plan's narrower clippy command fails without the adapter features that the workspace build turns on; it was replaced by the workspace one.

## Design Notes

The conflict text does not say which stream moved, so the fix judges by the fresh session state, not by the error. Reading again costs one session read, only on the failure path.

## Verification

**Commands:**
- `cargo test -p ideapot-application --test automatic_questions --test ai_session` -- expected: all pass
- `cargo clippy -p ideapot-application --all-targets -- -D warnings` -- expected: no warnings
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
