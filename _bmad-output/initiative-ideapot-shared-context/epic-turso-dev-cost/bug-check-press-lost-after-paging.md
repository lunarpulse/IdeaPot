---
id: 9
type: bug
title: "A press on Check understanding is sometimes lost right after paging"
parent: epic-turso-dev-cost
covers: [T3]
after: []
refined: true
hitl: false
risk: medium
severity: P2
---

# A press on Check understanding is sometimes lost right after paging

## Description

On the last step of the understanding check, a press on "Check understanding" right after paging and typing the reason sometimes sends nothing, and the test sees no answer. It happened in 3 of 10 full browser runs of 2026-12-24, twice on Turso and once on PostgreSQL. PostgreSQL is the blocking gate, so it can also stop hosted CI.

## Reproduction

1. Run the full browser suite. `understanding-journey.spec.ts:172` or `:268` fails in about one run of three.
2. Actual: the press is reported as done, and no `submit_understanding` request follows within 15 seconds.
3. Expected: the check is sent.

## Cause Hypothesis

Not proven. Each paging step schedules a focus move two animation frames later. The move does not look whether the person has gone on to another field or control since. It can take the focus while the reason is typed, so the reason stays empty and the form refuses, or it can scroll the button away during the press. The test pages back and forth more than a person would, which makes the moment easier to hit. A waiting live read does not block this form, so the cause of 17.8 does not apply.

## Acceptance Criteria

1. **The cause is shown before it is fixed**
   **Given** a test that holds only the last scheduled focus move.
   **When** the reason is typed or the button is pressed, and then the move is released.
   **Then** the loss happens every time, and the record says which of the two forms it takes. If neither happens, that is recorded and the search goes on from the captured events.
2. **A late focus move does not take over**
   **Given** a paging step whose focus move is still waiting.
   **When** the person has already focused another control or pressed one.
   **Then** the move does nothing, and the typed text and the press count.
3. **Paging still moves the focus**
   **Given** a person who pages by keyboard and does nothing else.
   **When** the step changes.
   **Then** the focus lands on the new step's answer, as today.
4. **The spec is stable**
   **Given** both backends.
   **When** `understanding-journey.spec.ts` runs ten times on each.
   **Then** it passes every time.

## References

- known result — README.md, known-results table, the row with `understanding-journey.spec.ts:268`
- finding runs — _bmad-output/initiative-ideapot-shared-context/epic-turso-dev-cost/story-sharded-full-browser-suite-in-parallel-compose-projects-plan.md

## Notes

- Claim-draft review, artifact forms and the shared form opener use the same scheduled focus move. They share the exposure, not a proven failure.
