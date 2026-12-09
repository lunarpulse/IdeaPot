---
title: '12.32 SM-C2 presence matrix and experience-gate blind spots'
type: 'feature'
ticket: 'sm-c2'
created: '2026-12-08'
status: 'built'
baseline_revision: '10f18c5e4d727e5b1c899d6ceb58a0d12df09e8f'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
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

- The A3 inventory check also verifies the README's stated spec count; the README inventory paragraph was completed (10 specs were missing) and its count corrected.
- Korean presence: the server-composed context-summary headings (`Current purpose`, `Next actions`, ...) are English in the Korean locale today (the read composes them; no wire/domain change in scope). They are an allowed, listed known gap, reported under human confirmation pending, never as passed.
- Application read-model tests were appended to `crates/application/tests/workbench.rs` (it holds the shared `Fixture`).

## Review Triage Log

- README cross-references counted as inventory entries: **patch** (entry rule + control).
- testMatch parsing ignores comments and quote kinds: **patch** (comments stripped, three quote kinds, controls).
- Missing-file controls bypass the real directory reader: **patch** (temporary directory control, both surviving registrations named).
- Detail link not tied to its summary row: **patch**.
- Consultant and outsider after the revision unchecked: **patch**.
- Korean uncertainty item satisfied by the dispute paragraph: **patch**.
- Tab order compared only within regions; premature cycle counted as completion: **patch** (inter-region transitions, planted panel/area swap, completion check).
- Handoff screen missing, settings skipped in Korean: **patch**.
- Attention announcement never triggered; echo allowed: **patch**; `aria-live="off"` accepted: **patch**.
- Planted Korean control did not remove an expected sentence: **patch**; known-gap headings required to stay English: **patch** (allowed exceptions).
- README test count stale (294): **patch** after the full run.

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test --locked -p ideapot-web --features server --lib`; `cargo test --locked -p ideapot-application --test workbench`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass

## Auto Run Result

**Built.** (A3) `cargo xtask verify` now runs `E2E spec registration`: the `e2e/*.spec.ts` files, the global `testMatch` (comments stripped, three quote kinds) and the README inventory entries (the stated spec count too) must agree; `PC: e2e spec registration rejects planted omissions` plants omissions per source, a comment-hidden entry, a name only mentioned in another entry's description, and a file removed alone through the real directory reader. Planting a real omission in the README made `verify` fail naming the spec. (A7) `crates/application/tests/workbench.rs` has six `sm_c2_*` read-model tests (open objection with its filtering, `Disputes`, condition, uncertainty, access limit as a count only, state and history after a material revision) per owner, related observer, consultant and an outsider refusal. `e2e/sm-c2-presence.spec.ts` is the committed role x device existence matrix (EN, plus a Korean presence pass); `e2e/structural-evidence.spec.ts` adds blocking structural checks with planted failures for Tab vs visual order at 720-1391px (within and between regions), focus not covered, heading tree (EN/KO, loaded and expanded), live regions (existence, effective aria-live, exactly one transition of the work-mode status) and Korean sentence presence; `experience-report.mjs` lists `human-pending` items under "Human confirmation pending (not passed)".

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy, wasm clippy, `cargo test -p ideapot-web --features server --lib` (1446 passed), `cargo test -p ideapot-application --test workbench sm_c2` (6 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards passed), `node e2e/check-helpers.mjs` (0 violations in 98 spec files), `node e2e/experience-report.mjs --self-test`.
- Full e2e after the last edit: PG 325 passed, Turso 325 passed.

**Human confirmation pending (not passed):** real screen-reader speech of the live regions and of the Tab/reading order (14.10); the meaning of the Korean sentences (13.9/14.10); SM-C2 confirmation by the affected people (the existing waiver is carried forward and not replaced). The agent-reader proxy is recorded as a weak substitute.

**Residual risks:** the server-composed context-summary headings (`Current purpose`, `Next actions`, ...) are English in the Korean locale (known; the check allows and reports them as a gap, not as passed); the real attention announcement is triggered and counted only by `attention-list.spec.ts`/`attention-surfaces.spec.ts` (the structural spec asserts presence, effective polite, initial empty and no echo of the work-mode switch); tab-order region classification relies on real controls and the current layout (a future multi-column grid in an area may need the expected order adjusted); the README inventory entry rule assumes one list line per spec.

