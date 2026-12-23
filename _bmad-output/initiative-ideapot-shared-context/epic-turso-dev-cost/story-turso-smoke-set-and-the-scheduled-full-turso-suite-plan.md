---
title: '17.1 Turso smoke set and the scheduled full Turso suite'
type: 'feature'
ticket: '1'
created: '2026-12-23'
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

**Problem:** The decision of 2026-12-23 takes the full Turso browser suite off the blocking path, but nothing implements it: CI still runs the full Turso suite on every push and pull request, there is no named smoke set, and `cargo xtask verify` requires the old `backend: [pg, turso]` matrix.

**Approach:** Give the smoke set one name, an npm script in `e2e/`, and reach it through a `--smoke` option of both runners. CI runs PostgreSQL full and Turso smoke on push and pull request, and Turso full on a daily schedule and on manual dispatch. The workflow guard and the documents change in the same commit.

## Boundaries & Constraints

**Always:** The PostgreSQL job keeps its command, logs, artifact upload and cleanup. A full run on either backend keeps today's command and the `existing` → `sharing-defaults` project order. The smoke run keeps `npm ci`, `check:helpers`, `typecheck` and the readiness wait. The guard fails closed: a workflow without the smoke job, or with the full Turso job enabled on push or pull request, is rejected.

**Never:** No change to any spec, to `playwright.config.ts` projects, or to the Compose services' default commands. No retries added to hide a failure. No sharding (entry 5). The smoke set is not a substitute for `cargo xtask conformance`.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Local smoke | `scripts/verify-browser.sh <worktree> <evidence> turso --smoke` | runs the named set only; summary row with status and seconds | first failure fails the run |
| Smoke with extra args | `--smoke` together with Playwright arguments | refused | exit 2 with usage |
| CI smoke | `e2e/compose-e2e.sh --ci-env --smoke turso` | same set, CI logs, cleanup | first failure kept, cleanup still runs |
| Smoke on pg | `--smoke pg` | runs the same set on PostgreSQL | as local smoke |
| Push or pull request | CI event | `pg` full and `turso` smoke run; full Turso job skipped | n/a |
| Schedule or manual dispatch | CI event | full Turso job runs | failure is reported by the run; it gates nothing |
| Guard mutant | workflow missing the smoke job, or full Turso without its event condition | `cargo xtask verify` fails naming the missing line | n/a |

</frozen-after-approval>

## Code Map

- `e2e/package.json` -- scripts; add `test:smoke`.
- `e2e/playwright.config.ts:12-25` -- `existing` and `sharing-defaults` projects; `sharing-defaults` depends on `existing`, so a subset must pass `--no-deps` for it. Do not change.
- `scripts/verify-browser.sh:5-9,90-105` -- passes Playwright arguments to a container shell after `npm ci`, `check:helpers`, `typecheck`, readiness; `self_test` at the top. Reuse that shell for `--smoke`.
- `e2e/compose-e2e.sh:12-31,195-213,338-363` -- `usage`, `select_backend`, `print_commands`, `compose_stages`, `main`, `self_test` (argument table and stubbed docker). Accepts only `pg|turso`.
- `docker-compose.yml:308-340,400-430` -- `playwright` and `playwright-turso` default commands (full run). Keep.
- `.github/workflows/ci.yml:3-7,151-181` -- triggers and the `e2e-compose` matrix job.
- `xtask/src/main.rs:1178-1322` -- `assert_ci_e2e_job` (literal required lines) and `pc_ci_e2e_job_check` (deletes each line of a fixture and expects rejection); registered at `:377-378`, `:1537`.
- `README.md:476-495,1672-1756` -- Compose e2e description, known-results table, Local verification runner.
- `docs/hosted-ci-evidence.md:30-34,45-53,65-78,98-117,132-143` -- rows naming `Compose e2e (turso)`; its "180 minutes" contradicts the workflow's 300.
- Smoke set, one test per path only Turso has (times from the full Turso run of 2026-12-23): `ai-session.spec.ts:26` 6.3 s; `deletion-audit-flow.spec.ts:109` 8.1 s; `attachments.spec.ts:66` 5.7 s; `connector-credentials.spec.ts:100` 3.0 s; `live-updates.spec.ts:27` 4.5 s; `data-processing-approval.spec.ts:38` 6.7 s (`sharing-defaults` project). Rejected as recorded Turso flakes: `material-deletion:92/:334`, `connector-sharing:196`, `data-processing-approval:177`.

## Tasks & Acceptance

**Execution:**
- [ ] `e2e/package.json` -- add `test:smoke`: the five `existing` tests with `--project=existing`, then the approval test with `--project=sharing-defaults --no-deps`, both `--retries=0` -- one authoritative list.
- [ ] `scripts/verify-browser.sh` -- accept `--smoke` as the only argument after the backend, run `npm run test:smoke` in the existing container shell, document it in the header, extend `self_test` -- local command.
- [ ] `e2e/compose-e2e.sh` -- accept `--smoke`, run the service with the same shell and script, extend `--dry-run` output and `self_test` (argument table, stage names `<backend>-smoke`) -- CI command.
- [ ] `.github/workflows/ci.yml` -- add `schedule` (daily) and `workflow_dispatch`; `e2e-compose` becomes `pg` full only on push and pull request; add `e2e-turso-smoke` on push and pull request and `e2e-turso-full` with `if:` on schedule or dispatch; keep log directory, summary and artifact steps in all three; other jobs do not run on the schedule.
- [ ] `xtask/src/main.rs` -- `assert_ci_e2e_job` checks the three jobs, their commands and the event condition; extend the fixture and `pc_ci_e2e_job_check` with the two mutants of the matrix.
- [ ] `README.md`, `docs/hosted-ci-evidence.md` -- state which run gates what, the smoke command, that a failed scheduled Turso run becomes a bug ticket and blocks no story; correct the time limit to the workflow's value.

**Acceptance Criteria:**
- Given built images, when the local smoke command runs on Turso, then all six tests pass and the summary row shows under 600 seconds.
- Given the changed workflow, when `cargo xtask verify` runs, then it passes; given either mutant, then it fails.
- Given `--self-test` of both scripts, then both print their `self-test ok` line.
- Given the documents, then no sentence says the full Turso suite gates a story or a push.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

Two Playwright invocations are needed because selecting a `sharing-defaults` test without `--no-deps` runs the whole `existing` project first. The cron hour is arbitrary; 18:00 UTC is 03:00 in Seoul.

## Verification

**Commands:**
- `e2e/compose-e2e.sh --self-test` and `scripts/verify-browser.sh --self-test` -- expected: `self-test ok`
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
- `scripts/verify-browser.sh . <owned evidence dir> turso --smoke` -- expected: 6 passed, row under 600 s
- `scripts/verify-browser.sh . <owned evidence dir> pg --smoke` -- expected: 6 passed
