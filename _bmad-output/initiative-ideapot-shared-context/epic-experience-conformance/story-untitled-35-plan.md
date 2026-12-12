---
title: '12.35 e2e type check, account rule, epic-end seam review and delegated-edit checklist'
type: 'feature'
ticket: '35'
created: '2026-12-12'
status: done
baseline_revision: '3d2fdee'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Retrospective actions A26-A28. (A27, RF-24) `e2e/` has no type check: a spec that uses a name it never imported fails at run time inside a browser run (12.32's missing `run` import broke six tests). (A28, RF-26) the rule that a new spec creating attention items must not use the shared `tracer_owner` and `tracer_observer` exists only as session guidance, and two flakes and the `sharing-defaults` "did not run" chain have no owner or isolation method. (A26, A27, RF-21/23/24) the epic-end seam review and the edit-only agent checklist are not written anywhere.

**Approach:** `e2e/tsconfig.json`, pinned `typescript` and `@types/node`, `typecheck` and `typecheck:self-test` scripts run by both Compose profiles before Playwright, the few type errors the first run found fixed; README: the account rule and a table of known non-deterministic results with isolation and owner; CONVENTIONS: `Epic-end seam review` and `Delegated edits`; ticket 13.8's verify takes the flake classification; the local orchestrator customization (`_bmad/custom`, git-ignored) repeats the three procedure rules.

## Boundaries & Constraints

**Always:** Specs change only where `tsc` proves a typing error (cast or type, no behaviour). No assertion changes. The type check covers `e2e/*.ts`. Pinned exact versions. Product code is untouched.

**Never:** Loosen `strict`. Add a mechanical account rule to `check-helpers.mjs` (the shared accounts are reached through helpers, so no lexical rule can tell attention-creating specs apart; the README rule is the contract). Edit the shared `DEVCONTAINERS.md`.

## Code Map

- `e2e/tsconfig.json`, `e2e/package.json`, `e2e/package-lock.json`, `e2e/typecheck-self-test.mjs`, `docker-compose.yml` (both `npm ci` stages), `e2e/support.ts:2570`, `e2e/concept-relations.spec.ts:106`, `e2e/structural-evidence.spec.ts:121`.
- `README.md` (gate table, command list, account rule, known results table), `CONVENTIONS.md` (two sections), `epic-pilot-readiness/tickets.toml` (13.8 verify).

## Tasks & Acceptance

- [ ] type check, self-test and Compose wiring
- [ ] README account rule and known results table; CONVENTIONS sections; 13.8 verify; local customization

**Acceptance Criteria:**
- Given any current spec or helper, `npm --prefix e2e run typecheck` passes; given a planted unimported name, `typecheck:self-test` shows `tsc` rejecting it with TS2304.
- Given a Compose profile, the type check runs after `npm ci` and before Playwright.

## Implementation Notes

- First `tsc` run (strict, ES2022): 24 errors; with `lib` ES2024 + DOM 8 remained, all typing only: `commandId` (`expect.stringMatching`, an asymmetric matcher) cast to `string` where specs use it in `satisfies` request literals; `expect(confirmed.result as object)`; `(element as Element).remove()`. No runtime behaviour changed.
- `typescript` 5.9.3 and `@types/node` 22 added as exact devDependencies; Compose runs `npm ci` first, so the container has them. `e2e/tsconfig.json` includes `*.ts` (specs, `support.ts`, `structural.ts`, `sharing-policy.ts`, `playwright.config.ts`).

## Plan Change Log

## Review Triage Log

- Self-test used its own config and could pass while the real project stopped including specs: **patch** (plants a uniquely named `.spec.ts` in `e2e/` and runs the package's `typecheck`, requiring TS2304 for that file).
- `work-mode:94` has two recorded signatures (RF-26: seventeen `Mark as read`; 12.28 Turso: empty live-region text): **patch** (two rows; only the first is attributed to account contamination).
- A passing rerun was classified as host load: **patch** (wording: not diagnosed, passed alone on the same backend; 13.13's verdict needed measurements).
- Owner of the contamination row named a rule, not a person: **patch** (e2e gate maintenance; hosted recurrences 13.8).
- Edit-only agent told to run `typecheck` while the orchestrator owns every compiler: **patch** (the agent names changed specs; the orchestrator runs the checks; also in the local customization).
- Self-test left its temp fixture on failure: **patch** (throws, the `finally` removes the planted spec).

## Design Notes

## Verification

- `npm --prefix e2e run typecheck` and `typecheck:self-test`, `check:helpers` and its self-test, `e2e/compose-e2e.sh --self-test`, `cargo xtask verify`, the Compose start stage in a throwaway container.

## Auto Run Result

**Built.** `npm --prefix e2e run typecheck` (tsc, strict) passes on every spec and helper; `typecheck:self-test` plants a spec with an unimported name in `e2e/` and requires the real `typecheck` to reject it with TS2304; both Compose profiles run both after `check:helpers:self-test` and before Playwright. README has the account rule for new attention-creating specs and a table of known non-deterministic results with isolation and owner (including the `sharing-defaults` "did not run" chain); CONVENTIONS has `Epic-end seam review` and `Delegated edits`; ticket 13.8's verify takes the flake classification; the local, git-ignored `_bmad/custom/bmad-build*.toml` repeat A25-A27 as `persistent_facts` (resolved with `resolve_customization.py`).

**Verification (after the last edit):** `npm run check:helpers` (0 violations in 99 specs) and its self-test, `npm run typecheck` (clean), `typecheck:self-test`, `compose-e2e.sh --self-test`, the Compose start stage reproduced on a clean copy (`npm ci`, `check:helpers`, `typecheck`, `typecheck:self-test` all pass), `cargo xtask verify` (all guards). No Rust, no product and no browser behaviour changed, so cargo tests and the full e2e were not rerun; the three spec edits are type-only.

**Residual risks:** the account rule is a README contract, not a mechanical check (the shared accounts are reached through helpers, so no lexical rule separates attention-creating specs). The Playwright container image was not available locally, so the start stage ran on the host Node (24.22) with the same `npm ci`; the container's Node was not exercised. The flake table's causes are as recorded in RF-26 and 13.13; two rows say "not diagnosed".

