---
id: 8
type: bug
title: "A Share click is lost when the sharing preview reads again at that moment"
parent: epic-turso-dev-cost
covers: [T3]
after: []
refined: true
hitl: false
risk: medium
severity: P3
---

# A Share click is lost when the sharing preview reads again at that moment

## Description

A live update makes the open sharing preview read again. For a few milliseconds the Share button is blocked. A press in that moment does nothing: nothing is shared and the page says nothing. A person would believe the content was shared until they notice the preview is still open.

## Reproduction

1. Open the sharing preview of a private answer and choose a recipient.
2. Hold the preview's next read, let a live update start it, and press Share.
3. Actual: no `share_selected_items` request is sent and nothing is announced, also after the read returns.
4. Expected: the press has a visible result.

Seen in a sharded Turso run on 2026-12-24 (`deletion-dependents.spec.ts:244`), and 5 times in 43 attempts in the 12.39 investigation.

## Cause Hypothesis

The click handler returns without a word when the preview is not ready. 12.39 traced this exactly and made one spec wait; the page was left as it is.

## Acceptance Criteria

1. **A press during an unchanged read is kept**
   **Given** the preview is reading again and the person presses Share.
   **When** the read returns the same preview the person was looking at.
   **Then** the content is shared once, as if pressed now.
2. **A press never shares something the person did not see**
   **Given** the same press.
   **When** the read returns anything different, is refused, or fails.
   **Then** nothing is shared, and the page says that the preview changed and Share must be pressed again.
3. **The press belongs to its choice**
   **Given** a kept press.
   **When** the person changes a recipient or an item, or closes the preview.
   **Then** the press is dropped and nothing is shared.
4. **The suite is stable**
   **Given** both backends.
   **When** `deletion-dependents.spec.ts` and the sharing specs run.
   **Then** they pass.

## References

- earlier diagnosis — _bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-connector-sharing-wait-for-the-first-share-s-frame-before-th-plan.md, Implementation Notes
- finding run — _bmad-output/initiative-ideapot-shared-context/epic-turso-dev-cost/story-sharded-full-browser-suite-in-parallel-compose-projects-plan.md

## Notes

- Risk medium: sharing is a disclosure. The second criterion is the safety rule: when in doubt, do not share.
