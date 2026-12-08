---
title: '12.32 SM-C2 presence matrix and experience-gate blind spots'
type: 'feature'
ticket: 'sm-c2'
created: '2026-12-08'
status: 'in-progress'
baseline_revision: 'PENDING'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The retrospective's actions A3 (an e2e spec can be left out of `playwright.config.ts` or the README without any check noticing) and A7 (the "summary keeps disagreement, uncertainty and access limits" requirement was checked item by item only through agent proxies; there is no server-read test per record kind and no committed per-role existence matrix), and the experience gate's blind spots (Tab order vs visual order at 720-1391px, focus hidden under another element while the content scrolls, heading tree in loaded and expanded states, live-region state, Korean sentence presence) are not blocking checks.

**Approach:** Decision S7=A (user, 2026-12-08). Blocking criteria are automated structural checks only: spec registration, per-record-kind server read tests, a committed role x device SM-C2 existence matrix, and Playwright structural checks with planted-failure controls. Real screen-reader speech and the meaning of Korean sentences are recorded as "human confirmation pending" for the 14.10/13.9 sessions, never as passed. This does NOT replace the existing SM-C1/C2 human waiver, and 12.32 is not HITL.

## Boundaries & Constraints

**Always:** (A3) a static check in `xtask` compares the set of `e2e/*.spec.ts` files, the global `testMatch` of `e2e/playwright.config.ts` and the README spec inventory (root `README.md`), reports missing and extra entries per source, passes on the real tree and has a `PC:` positive control (planted omissions fail, a matching list passes; each source omitted independently); wired into `cargo xtask verify`. (A7) server read-model tests per record kind (open objection with its filtering, `Disputes` relation, condition, uncertainty, access limit with hidden count only, state and history after a material change) with an outsider refusal; the objection is asserted in the read's claim objections (not as a generated `summary` entry). The e2e matrix asserts every viewer's actual permissions, and the access-limit rows assert hidden title/body/identifiers are absent from DOM and accessibility tree. Structural checks are Playwright assertions with a planted failure each (visual reorder, covering element, heading skip, missing/hidden live region, missing Korean sentence). Evidence wording: structural = blocking and automated; real speech and Korean meaning = `human confirmation pending`, listed in the report and never marked passed; the agent-reader proxy is marked a weak substitute. Existing English sentences byte-identical; no wire/domain change.

**Never:** Mark human items as passed, replace or edit the SM-C1/C2 waiver or the participant checklist (`internal-use-1/record-template.md`), substitute `Disputes` for objections, assert one viewer and call it a matrix, call fixture handles authorization classes, make a report-only budget (200px, task counts) blocking. Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Registration complete | spec in directory, `testMatch` and README | check passes | none |
| Registration omission | a spec missing from any one of the three lists (planted) | check fails naming the spec and the list | `PC:` control proves it |
| Extra registration | a `testMatch`/README entry with no file | check fails | same |
| Per role per device | owner, observer (related), consultant (not related), outsider | each sees exactly what its permissions allow for objection, `Disputes`, conditions, uncertainty, access limit; hidden evidence only as a count | outsider refused |
| After a change | material revised | state/history visible per role with next action where it applies | none |
| Tab vs visual order 720-1391px, panel open | real Tab traversal | focus order matches the expected visual reading order of the tested regions | planted reorder fails |
| Focus covered | focused target while `.app-content` scrolls | hit-test shows the target not covered | planted cover fails |
| Heading tree | loaded and expanded browser states, EN/KO | one h1, no upward level skip | planted skip fails |
| Live state | initial empty status then a change | status present initially, text changes once | planted missing/hidden region fails |
| Korean presence | KO render of the SM-C2 surfaces | the expected Korean sentences are present; meaning review listed as pending | planted missing sentence fails |

</intent-contract>

## Code Map

- `xtask/src/experience.rs` (checks ~185-230, `pc_self_test` ~2222-), `xtask/src/main.rs` (guards and `PC:` entries ~195-275): A3 registration check and positive control.
- `crates/application/tests/workbench.rs` (~516-728), `crates/application/src/services/workbench.rs` (~1180-1450): per-kind read-model tests.
- e2e: new `e2e/sm-c2-presence.spec.ts` (matrix; fixtures `support.ts` ~3632-3673 owner/observer/consultant, summary locators ~112-114), new `e2e/structural-evidence.spec.ts` plus helpers in a new `e2e/structural.ts`, `e2e/experience-report.mjs` (a `human-pending` attachment kind listed under "human confirmation pending"), `playwright.config.ts` and root `README.md` registrations (checked by the new A3 check itself).
- Evidence wording in the plan's Implementation Notes and the report output.

## Tasks & Acceptance

**Execution:**
- [ ] xtask A3 registration check with `PC:` control, wired into `cargo xtask verify`
- [ ] application read-model tests per record kind and role (incl. outsider refusal)
- [ ] `e2e/sm-c2-presence.spec.ts` role x device matrix (five devices plus state/history after a change)
- [ ] `e2e/structural-evidence.spec.ts` (+ `structural.ts`): Tab vs visual order, focus not covered, heading tree, live state, Korean presence, each with a planted failure; report lists human-pending items

**Acceptance Criteria:**
- Given a spec left out of one of the three lists, then `cargo xtask verify` fails naming it; given the matching real tree it passes.
- Given each role, then the matrix assertions hold for the five devices, count-only hidden evidence, and state/history after a change.
- Given the structural checks and their planted failures, then each planted failure is caught and the real screens pass on both stacks.
- Given the report, then real screen-reader speech and Korean meaning are listed as human confirmation pending, the waiver is unchanged, and no human item is marked passed.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test --locked -p ideapot-web --features server --lib`; `cargo test --locked -p ideapot-application --test workbench`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass
