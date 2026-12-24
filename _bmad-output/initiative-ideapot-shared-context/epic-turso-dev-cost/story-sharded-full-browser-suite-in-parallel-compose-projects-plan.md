---
title: '17.5 Sharded full browser suite in parallel Compose projects'
type: 'feature'
ticket: '5'
created: '2026-12-23'
status: 'built'
baseline_revision: '7e03d8f39c4b2a519a60c03b0ba1513535d66a6a'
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

**Problem:** The full browser suite runs 381 tests one after another against one database, about 42 minutes on PostgreSQL and 49 on Turso, so a failure can appear only at the end.

**Approach:** Let the local runner split the full suite into N shards that run at the same time, each in its own Compose project with its own database, volumes and working copy of the test directory. Give the CI script the same one-shard selection. Report each shard, the wall time and the total of passed tests.

## Boundaries & Constraints

**Always:** Without the new option, every command behaves as today. Every test of the serial run runs in exactly one shard. The `sharing-defaults` tests run after the `existing` tests of their shard, in the same project, because they write deployment-wide policy. A failed shard fails the run; the other shards finish and keep their logs. Each shard tears down only its own project.

**Never:** No change to a spec, to `workers`, or to retries. No sharing of a database, volume or `e2e/` working directory between shards. No plain `--shard` on the whole configuration: `existing` is a dependency there and would run in full in every shard.

**Decision (user, 2026-12-23):** hosted CI does not run sharded yet. The CI script accepts one shard of N; the workflow keeps one job per backend until a hosted run shows the image build time.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Sharded local run | `scripts/verify-browser.sh <wt> <ev> turso --shards 4` | 4 projects in parallel; one row per shard, then a total row with wall time and passed count | exit 1 if any shard fails |
| PostgreSQL shards | same with `pg` | no host-port collision between the projects | as above |
| One shard fails | shard 2 red | shards 1, 3, 4 finish; rows show which failed | exit 1; every log kept |
| Counts do not add up | a shard ran zero tests, or its log has no result line | the total row says so | exit 1 |
| Bad value | `--shards 0`, `--shards x`, or combined with other arguments | refused before Compose starts | exit 2 with usage |
| Interrupted | Ctrl-C during a sharded run | every shard's project is torn down | non-zero exit |
| CI script | `e2e/compose-e2e.sh --ci-env --shard 2/4 pg` | runs that shard only, stage named with the shard | as the full CI run |

</frozen-after-approval>

## Code Map

- `scripts/verify-browser.sh` -- one backend loop, `cleanup` trap for one project, `COMPOSE_PROJECT_NAME` with a random suffix, `IDEAPOT_E2E_BIND_ROOT=$PWD`, summary rows, `self_test`; 17.1 adds `--smoke` parsing and the shared `SMOKE_SHELL`.
- `e2e/compose-e2e.sh` -- `main` options, `compose_stages`, `print_commands`, `self_test` with a stubbed docker; the shared container shell from 17.1 is what a shard run also needs (readiness, helpers, typecheck).
- `e2e/compose-gate-override.yml` -- binds `${IDEAPOT_E2E_BIND_ROOT}/{e2e,demo,config}`; a per-shard bind root is enough to separate `node_modules` and `test-results`.
- `docker-compose.yml:44-52` -- `postgres` publishes `127.0.0.1:5432`; two PostgreSQL projects collide. The gate override must drop the port (nothing in the e2e profile uses it from the host).
- `e2e/playwright.config.ts:12-25` -- projects; `sharing-defaults` depends on `existing`.
- Playwright 1.64.1 `buildProjectsClosure` marks a depended-on project as a dependency, and only top-level projects are sharded: hence `--project=existing --shard=i/N`, then `--project=sharing-defaults --no-deps` in one shard.
- Playwright splits by test count per file; the slowest file is `progress-all-jobs.spec.ts` (185 s of 2,916 s), so 4 shards stay roughly even.
- `e2e/experience-report.mjs` -- one report per run, written to `e2e/test-results/`; each shard writes its own.
- Workstation: 32 threads, 48 GB cgroup limit.

## Tasks & Acceptance

**Execution:**
- [x] `e2e/compose-gate-override.yml` -- reset the `postgres` host port for gate runs.
- [x] `e2e/compose-e2e.sh` -- `--shard i/N`: run `existing` with `--project=existing --shard=i/N`, and in shard N also `sharing-defaults --no-deps` after it; reuse the shared readiness shell; extend `--dry-run` and `self_test`.
- [x] `scripts/verify-browser.sh` -- `--shards N`: build the images once, copy `e2e/` (without `node_modules` and `test-results`), `demo/` and `config/` per shard under the evidence directory, run the shards in parallel with their own project names, wait for all, write shard rows and the total row, tear every project down also on interrupt; extend `self_test`.
- [x] `README.md` -- the option, its memory cost, and that a failure is still classified by rerunning the spec alone.

**Acceptance Criteria:**
- Given the same revision, when the suite runs serially and with 4 shards on a backend, then both pass with the same total of passed tests.
- Given a sharded run, when it ends, then the summary shows each shard's seconds and the wall time, and no Compose project, volume or container of the run is left.
- Given no new option, when either script's `--dry-run` or self-test runs, then the full-run commands are unchanged.

## Implementation Notes

Sharded runs of 2026-12-24 with 4 shards. Every run covered 377 `existing` tests; shard 4 skipped the 4 `sharing-defaults` tests because `existing` had failed there (377 + 4 = 381, the serial total).

| Run | Wall time | Passed | Failed |
|---|---|---|---|
| Turso, first (a cargo build ran for 3 minutes of it) | 1,149 s | 372 | `material-deletion:150`, `:338`, `offline-records:254`, `understanding-journey:172`, `work-mode:94` |
| Turso, second (quiet machine) | 1,003 s | 374 | `material-deletion:330`, `offline-records:254`, `work-mode:94` |
| PostgreSQL | 875 s | 374 | `offline-records:254`, `understanding-journey:268`, `work-mode:94` |

- `material-deletion`: the deletion row reads its progress once and too early, a product defect, ticket 13.23.
- `offline-records:254` also fails alone: it relied on an earlier spec to bind the ledger to the file store. The missing setup step was added with 13.23.
- `work-mode:94` passes alone and fails in every shard 4: it depends on suite order, ticket 17.7.
- `understanding-journey` lost one click in two of the three runs; the README lists this class as unresolved.

This ticket waited on 13.23 and 17.7, because the acceptance needs a green sharded run and this plan forbids changing a spec.

Sharded runs after both fixes (2026-12-24; 13.23 added 3 tests, so the total is 384):

| Run | Wall time | Passed | Failed |
|---|---|---|---|
| Turso | 897 s | 383 | `deletion-dependents:244` (a lost click, ticket 17.8; passes alone) |
| PostgreSQL | 907 s | 384 | none |
| Turso, repeated | 940 s | 384 | none |

No container or volume of the runs was left.

## Auto Run Result

**Summary.** The local runner splits the full browser suite into shards that run at the same time. Four shards take 15 to 16 minutes on either backend.

**Serial against sharded (2026-12-24).** The same 384 tests on both backends:

| Backend | Serial | 4 shards |
|---|---|---|
| PostgreSQL | 384 passed in 3,514 s at `02d98f0`, while a second full suite ran | 384 passed in 907 s |
| Turso | 384 passed in 2,637 s on a quiet machine, at the code of 17.8 | 384 passed in 940 s |

An earlier serial Turso run at `02d98f0` failed one test (`progress-all-jobs:731`): one read took 15 s while a second full suite and a cargo build ran. It did not come back in the quiet run.

**Verification (exit status 0).** Both self-tests; `cargo xtask verify`: `ALL GUARDS PASSED`; the runs above.

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-23). All ten findings were routed to `patch` and fixed.

| Verdict | Finding | Fix |
|---|---|---|
| high | Ctrl-C with an inherited project name removed the volumes of a project the script did not create | the name is unset; only registered projects are torn down |
| medium | the prebuild also built the unrelated `app` and `daemon` images | builds the Playwright service and its dependencies only |
| medium | a failed copy still started the shard on incomplete inputs | that shard is recorded as failed at setup |
| medium | shard directories were reused between runs and backends | a fresh directory for each run and backend |
| medium | the last shard's second run overwrote the first one's report | own output directory |
| medium | a shard row showed 0 although its teardown or count check failed | validated status; the total row names the failed shards |
| low | local credential files and old reports could be copied into evidence | excluded |
| low | a huge `--shards` value fell through to the unsharded run | 1 to 99 only |
| low | an empty `--shard` value ran the full suite | refused with usage |
| low | the self-test never ran the sharded branch | a stubbed two-shard case with one failure |

## Verification

**Commands:**
- `e2e/compose-e2e.sh --self-test` and `scripts/verify-browser.sh --self-test` -- expected: `self-test ok`
- `scripts/verify-browser.sh . <owned evidence dir> turso --shards 4` -- expected: all shards pass; total equals the serial total
- `scripts/verify-browser.sh . <owned evidence dir> pg --shards 4` -- expected: as above
- `scripts/verify-browser.sh . <owned evidence dir> both` -- expected: the serial totals at the same revision
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
