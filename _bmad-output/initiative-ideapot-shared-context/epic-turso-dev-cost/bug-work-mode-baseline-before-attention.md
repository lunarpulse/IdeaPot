---
id: 7
type: bug
title: "The work-mode sweep records its baseline before the home attention list has loaded"
parent: epic-turso-dev-cost
covers: [T3]
after: []
refined: true
hitl: false
risk: low
severity: P3
---

# The work-mode sweep records its baseline before the home attention list has loaded

## Description

`work-mode.spec.ts:94` compares the controls of the home before and after switching to the simple view. It records the first list as soon as one control is there, which can be before the attention list has arrived. When earlier specs left unread items on the shared accounts, the second list holds their `Mark as read` buttons and the first does not. The spec passes alone and fails in every sharded run.

## Reproduction

1. Run `scripts/verify-browser.sh . <evidence> pg --shards 4`.
2. Actual: `work-mode.spec.ts:94` fails in shard 4 with 40 extra controls.
3. Expected: it passes in any order of specs.

## Cause Hypothesis

`roundTrip` waits only for the offered control ("Open a topic") before it reads the full list. The failure output shows the missing controls in the baseline, not in the later list.

## Acceptance Criteria

1. **The baseline waits for the list**
   **Given** the shared accounts hold unread items.
   **When** the sweep runs on the home.
   **Then** the baseline holds those items' controls and the comparison passes.
2. **The check stays as strict**
   **Given** the simple view.
   **When** it is swept.
   **Then** it must still offer no write control, and full work must bring back exactly the same controls.

## References

- finding run — _bmad-output/initiative-ideapot-shared-context/epic-turso-dev-cost/story-sharded-full-browser-suite-in-parallel-compose-projects-plan.md, Implementation Notes
- known result — README.md, known-results table, first `work-mode.spec.ts:94` row

## Notes

- Entry 5 waits on this: its plan forbids changing a spec.
