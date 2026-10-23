---
title: '1.14 KF-2 shortened end-to-end suite'
type: 'feature'
ticket: 14
created: '2026-10-23'
status: in-review
baseline_revision: '5b86090a540605750aec2b315e75520c481f71cb'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context: []
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** The demo has surface-specific browser tests but no persistent three-person test of the whole shortened KF-2 journey. Item 1.14 requires `e2e/kf2-demo.spec.ts` to pass in the Compose e2e profile.

**Approach:** Add a continuous Playwright scenario using jimin, junho and minseo in isolated browser contexts: S-01 → source/claim review → private AI → selected insight sharing → understanding and independent stance → explicit decision consent/preview → evidence revision and Not current. Register it in the existing runner and supply its account environment.

## Boundaries & Constraints

**Always:** Follow existing file-local TypeScript helpers, CLI schema-v4 seed, accessible role/name selectors, hydration and reflected-read waits. Seed only accounts, membership/relatedness and processing approval into a UUID-keyed topic; perform all journey records through UI. Use committed demo material files; jimin owns the topic and plan, minseo registers/revises interview notes. Assert privacy across HTML, accessibility snapshot and title, using unique question/answer markers. Keep conditions, uncertainty and historical version pins visible. Capture actual versions; never hardcode initial Topic versions. Close contexts and remove temporary fixture files in finally.

**Never:** No Rust/product changes, SQL writes, HTTP API shortcuts for journey actions, new dependencies, shared helper framework, sleeps, retries, live OpenAI, actual publication, unrelated ticket work or ticket-file edits. Do not infer agreement from understanding, expose others' private checks, or call native verification a Compose pass.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| Private scope | Minseo asks privately, authors insight, selects only that insight for jimin/junho | Neither peer receives private question or distinguishable answer; insight absent before Share and present afterward; preview names exact content/recipients/scope | Fail on any private leakage, including after sharing |
| Context limit | Relevant uncertainty body exceeds the configured shared input budget | Completed AI response shows Some perspectives are missing and omitted uncertainty count/detail, without presenting complete analysis | Validate matching positive input-budget configuration |
| Independent states | All align; junho records an opposing stance; then people explicitly Agree to conditional wording | Alignment persists independently; no consensus before statements or after owner-only Agree; three explicit statements enable preview containing conditions/uncertainty and non-publication disclaimer | No silent consent or automatic alignment |
| Evidence change | Minseo uploads notes v2 with reason while jimin's unanimous preview is open | Live Not current and invalid preview; each own understanding historical; three old Agree statements retained but not counted; claim stays pinned to notes v1 with review warning; v1 source remains readable | No reload hiding the live transition |

</intent-contract>

## Code Map

- `demo/fixture.json`, `demo/materials/`, `docs/demo-presentation.md:18-29` — canonical people, relatedness, two sources and concrete presentation actions. Retain fixture unchanged; derive unique topic metadata for each run.
- `e2e/sharing.spec.ts:23-155,265-312` — local signIn/ready/form/commit, insight preview, recipients, noLeaks. `e2e/partial-perspective.spec.ts:109-118,253-321` — budget-sized uncertainty, completed answer and omission notice. Prompt-derived fake answer marker distinguishes private answers.
- `e2e/topic-workbench.spec.ts:76-139,420-432` — UI source/claim creation, post-commit reads and evidence checkboxes. `e2e/smoke.spec.ts:18-30` — S-01 exact topic-link entry.
- `e2e/alignment-stance.spec.ts:35-123,267-322`, `e2e/consensus.spec.ts:25-170,319-392` — disclosure helpers, checks, stance, explicit statements/preview. Use role-based combobox queries (1.13 fixed wrapped-label exact matching).
- `e2e/stale.spec.ts:106-190,350-376` — three contexts, UI revision, live stale preview, historical statements/checks/citations. Existing helpers are local, not exported.
- `e2e/playwright.config.ts:5` — explicit testMatch; `docker-compose.yml:118-148` — Playwright service currently forwards only DEMO_JIMIN_PASSWORD. `README.md:342-380` — runner/environment documentation.
- Continuity: predecessor plans 1–13 establish CLI-only seeding, private-by-default insights, versioned state independence and preview-only officialization. Latest processing approval globally wins: generate approval for this run's new topic. Material body paths in temporary seed resolve relative to that fixture; prefer UI upload from resolved committed paths. Version invalidation is snapshot-scoped; sequential journey only. Other members' understanding is intentionally inaccessible.

## Tasks & Acceptance

**Execution:**
- [x] `e2e/kf2-demo.spec.ts` — add the continuous three-person journey and assertions covering every matrix row, using only necessary local helpers and unique fixtures.
- [x] `e2e/playwright.config.ts`, `docker-compose.yml` — register the spec and forward DEMO_JUNHO_PASSWORD/DEMO_MINSEO_PASSWORD to Playwright.
- [x] `README.md` — after smoke proof, update spec count, demo password requirements, native invocation and describe the new journey.

**Acceptance Criteria:**
- Given a fresh unique topic and three demo accounts, when the registered scenario runs, then the complete S-01 → S-08 → Not current journey and all matrix behaviors pass through the hydrated UI.
- Given an unchanged persistent test database, when the target spec repeats, then unique fixture identity prevents reused sessions or prior records affecting the journey.
- Given a Docker-capable environment with the documented secrets, when `docker compose --profile e2e run --rm --build playwright` runs, then the suite includes and passes `kf2-demo.spec.ts`.

## Implementation Notes

Route full: estimated 300–450 TypeScript lines plus runner integration, exceeding 100 lines. No product changes expected.

Environment preflight: Docker executable and standard runtime sockets absent; no Docker connection variables or configured SSH host. k3d PostgreSQL 18.6 is reachable. Finish implementation and native verification; Compose acceptance remains required and blocked unless Docker becomes available. Do not change the acceptance criterion to native.

- Implemented 328-line continuous three-person spec, runner registration and missing Compose demo-password forwarding. No Rust changes or committed fixture changes.
- The first repeated run failed because purpose text appears in both the header and Core summary. Scoped the assertion to Core summary; removed a non-behavioral marker/string assertion. Subsequent repeated run: 2 passed in 17.4s.
- Native verification used Rust 1.99.0, a newly built hydrated release bundle plus current test-kit server/CLI, a disposable k3d PostgreSQL 18.6 DB, fixed-answer model, question limit 10 and shared input budget 1500.
- Full registered native suite: 20 passed in 1.2m across 12 spec files, including the new KF-2 scenario.
- Actual browser inspection of a journey-created topic confirmed Topic v8 versus historical wording/statements at v7, notes v1 → v2 and change reason, preserved conditions/uncertainty and disabled official preview. Captured screenshot; browser reported no errors and was closed.
- README updated only after the successful repeated journey: 12-spec count, all three demo passwords, native invocation and scenario/isolation description.
- Runtime build emitted existing dx 0.7.10 / Dioxus 0.7.9 mismatch, wasm-opt SIGABRT/DWARF diagnostic and unused `epoch` warning. The bundler completed, test-kit executables built, and the resulting hydrated runtime passed browser verification. These pre-existing build diagnostics were not changed by this test-only story.

### Matrix Test Audit

All four rows are exercised in the single KF-2 scenario, which passed twice in the targeted run and again in the full suite:

| Row | Exercised checks |
|---|---|
| Private scope | Before/after selected sharing, private question/answer marker absent from both peers' HTML, accessibility snapshot and title; private understanding answers/reasons also remain isolated |
| Context limit | Budget-exceeding uncertainty causes missing-perspectives notice, uncertainty count and exact claim detail link |
| Independent states | Own alignment survives an opposing stance; zero and owner-only statements cannot enable preview; three explicit agreements expose conditional, uncertain, non-published preview |
| Evidence change | Mounted preview invalidates without document reload; own checks and three statements stay historical; claim citations retain v1 and review warning; both source versions remain readable |

## Plan Change Log

## Review Triage Log

## Verification

- `npm ci --no-audit --no-fund --prefix e2e` — install existing pinned dependencies (already succeeded during planning).
- Build a current hydrated release bundle and test-kit server plus CLI with Rust 1.99.0; launch on a disposable uniquely named database using the k3d test role, shared CURSOR_KEY, fixed-answer model, question limit 10 and input budget 1500. Seed demo then tracer for the full suite, with synthetic test passwords.
- `npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/kf2-demo.spec.ts --repeat-each=2` with native server/CLI/database/account environment — all pass on the same DB.
- `npx --prefix e2e playwright test --config=e2e/playwright.config.ts` with the same environment — all registered specs pass.
- Open actual native app with browser tooling, inspect a journey-created topic surface and capture visual proof; close tab afterward.
- `docker compose --profile e2e run --rm --build playwright` — required Compose acceptance; report unavailable runtime honestly and HALT blocked if it cannot run.

## Auto Run Result

- Status: blocked at step 3 verification; implementation complete, required Compose execution unavailable.
- Branch `feat/1.14` was created from `feat/1.13` at `5b86090a540605750aec2b315e75520c481f71cb`.
- Delivered `e2e/kf2-demo.spec.ts`, Playwright registration, all demo-password forwarding in Compose, and README run instructions.
- Native targeted repetition: 2 passed (17.4s). Full registered native suite: 20 passed (1.2m). All matrix rows exercised; actual browser stale-state inspection and screenshot completed without browser errors.
- Required command `docker compose --profile e2e run --rm --build playwright` failed before execution: `command not found: docker` (exit 127). No runtime socket, Docker connection environment or configured SSH host was available. Native evidence does not complete Compose acceptance.
- Formal workflow review was not reached because step 3 requires HALT on unfixable verification failure. No review selection or lens results are claimed.
- Disposable server stopped, browser closed, newly created verification database dropped, temporary environment script removed. Existing data and committed demo fixtures were preserved.
- Resume on a Docker-capable host with the documented environment; run the required Compose command and then the workflow review. No commit was created.

## Compose Acceptance Retest

- After the devcontainer rebuild, Docker Engine 29.9.2 (client and server) and Compose 5.6.1 were available.
- Compose configuration validation and `docker compose --profile e2e run --rm --build playwright` completed successfully, using a temporary test-only environment and isolated project `ideapot-kf2-114-cuht5d`.
- Image builds, PostgreSQL startup/health, migrations, and seed execution completed. The registered browser suite passed all 20 tests across 12 spec files in 1.0m; `kf2-demo.spec.ts` passed in 6.5s.
- This clears the earlier Docker/Compose verification blocker and completes the Compose acceptance criterion. Status is now `in-review`; formal workflow review has not been run and is not claimed complete.
- Removed only the disposable project's containers, network and `ideapot-kf2-114-cuht5d_pgdata` volume. Existing application data was untouched; built images/cache were retained. Temporary test credentials were removed. No implementation changes or commit were made during this retest.
## Code Review

### 2026-10-23

**Code review complete.** 0 `decision-needed`, 5 `patch`, 0 `defer`, 7 rejected.

- [x] [Review][Patch] Two-of-three Agree never asserted insufficient before consensus [e2e/kf2-demo.spec.ts:198-208]
- [x] [Review][Patch] Own understanding reason never positively asserted visible [e2e/kf2-demo.spec.ts:162-173]
- [x] [Review][Patch] Consensus-table understanding-status column never asserted [e2e/kf2-demo.spec.ts:210-211]
- [x] [Review][Patch] commit()/reloadWorkbench() accept a reflected read uncorrelated with the submitted commit [e2e/kf2-demo.spec.ts:291-310] — fixed in commit() with a request-timing gate (submit responses carry an empty cursor, so equality was impossible); reloadWorkbench reads are click-triggered and masked by the retrying assertions that follow each reload
- [x] [Review][Patch] Context creation and temp dir allocated outside the finally cleanup boundary [e2e/kf2-demo.spec.ts:24-26]

### Rejected

- false — Sharing unselected insights would go undetected (blind-hunter, intent-alignment B): sharing.spec.ts:109-124 saves a second unselected insight, :179 unchecks it, and :184-187 assert the recipient receives exactly one shared article plus noLeaks of the omitted insight — a share-everything regression fails the registered suite.
- false — Auto-alignment on reading the key question would pass (blind-hunter): consensus.spec.ts:60-65 rejects a statement submitted before any understanding check with "Agreeing requires your aligned understanding check"; auto-align-on-read would make that submission succeed and fail the suite.
- false — Claim body and review result are never verified rendered (blind-hunter): the claim body is the card heading (crates/web/src/workbench.rs:307) and is asserted rendered in stale.spec.ts:180 and :339; the review result has no rendered location anywhere (workbench.rs:324-325 renders only state transitions in Review history), so no UI-level regression can reveal it without forbidden product changes, and persistence is covered by Rust tests.
- false — "Without presenting complete analysis" is untested (intent-alignment A): the omission disclosure is asserted end-to-end (notice text, omitted-uncertainty count, exact detail link; kf2-demo.spec.ts:118-121), the completed-answer boundary is asserted in partial-perspective.spec.ts:104-105, and no surface exists where a completeness claim could render (crates/web/src/routes.rs answer rendering).
- false — Input-budget matching holds only via Compose wiring (intent-alignment C): any native budget mismatch fails loudly (missing-perspective assertions time out or the count regex mismatches), and Compose forwards the same interpolated budget to app-e2e and Playwright (README e2e profile section, unchanged).
- false — Context-creation cleanup gap duplicated as divergence (intent-alignment D): folded into the patch finding at e2e/kf2-demo.spec.ts:24-26, not separately actionable.
- false — The diff includes the 123-line plan artifact (intent-alignment E): story plans under _bmad-output are this repo's tracked convention (13 sibling plans exist); recording the run is the workflow's own behavior, not a defect.
