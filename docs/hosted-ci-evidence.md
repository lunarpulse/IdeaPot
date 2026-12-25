# Hosted CI evidence

Pre-run checklist and result record for ticket 13.8. `CI` and `Determinism Guards` are run on the hosted repository and
their results read. Decision D81 (2026-12-16; public since 2026-12-24): hosted CI is a **public GitHub repository with GitHub Actions**; a result
from any other remote (for example the earlier Gitea runs) is not evidence for it.

This sheet is an **unfilled template**. Nothing here is a pass: a run counts only when its job states below are read from
the hosted run page for the target SHA, and the record is signed by the user once.

## Who runs it

- An agent may run and observe every machine step of this sheet: push, read the Actions runs and job logs, download the
  artifacts and fix a failure that occurs only on the hosted runner. The agent pushes only after the user has approved
  that push and its run; reading an existing run needs no approval. The administrator may do it instead; the record says
  which with `run-by` (`agent` or `operator`).
- The user supplies first: push access and Actions read access to the GitHub repository.
- The user signs the record once: `user-signed` is an ISO date, not in the future. An agent never fills it. A record
  without it is complete as a run and is not a pass.
- The e2e jobs' browser results are read from the job log and artifact of a run in a real browser engine; an HTTP client
  is not a browser check.
- A rehearsal or a result on a throwaway host or other remote does not count for the pilot.

## Rules

- Never write a secret, key, password, token or operations data here or in a CI input. The workflows register no product
  secret and no external model key; if one seems to be needed, stop and report it.
- A local result, or a success at another SHA, never replaces a hosted result for the target SHA.
- Not evidence: `queued` / `waiting`, `cancelled`, `skipped`, a job that failed while installing Rust, Docker or a pinned
  tool, an out-of-space (`ENOSPC`) or runner-lost failure, and an artifact upload that succeeded while the job failed.
  Record each as it is; none of them is a pass or a "did not run" verdict by itself.
- Never skip a test, loosen an assertion or raise a timeout to get a pass; never reduce the backend or OS matrix.

## 1. Remote and permissions (before pushing)

- [ ] Remote (the public GitHub repository): `<administrator>`. The main branch of `git@github.com:lunarpulse/IdeaPot.git`
  already received pushes on 2026-12-16; its existing runs may be checked first, but only a run whose target SHA equals the
  one recorded below counts.
- [ ] Settings → Actions → General allows Actions for the repository and the pinned actions used by the workflows
  (`actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `actions/upload-artifact` and
  `actions/download-artifact` pinned by SHA, and `actions/checkout` pinned by SHA in `gate-images.yml`).
- [ ] The GHCR package `ghcr.io/lunarpulse/ideapot-gate-cache` is linked to this repository and readable without a login
  (a pull request reads it anonymously; until then it builds cold, which costs time and fails nothing). Only the
  `Gate images (main)` job holds `packages: write`; the pull request caller holds `contents: read` only.
- [ ] Both workflows trigger on `push` to `main` or a pull request **targeting** `main` of this remote
  (`.github/workflows/ci.yml`, `.github/workflows/determinism.yml`). Do not depend on a manual start or a push to another
  remote.
- [ ] The workflow files at the target SHA are the ones in this repository (no local edit left unpushed).
- [ ] No repository secret is needed; none is registered for CI.
- [ ] Actions minutes: macOS runners are billed at a higher multiplier than Linux on private repositories; the macOS golden
  replay runs once a day and on manual dispatch, not per push.

## 2. Runner resources (write the observed value, not the expectation)

| Need | Workflow job(s) | Observed / confirmed |
|---|---|---|
| `ubuntu-latest` hosted runner | every job of both workflows | `<administrator>` |
| `macos-latest` hosted runner (not a gate) | `Golden replay (canonical vectors, macos-latest)` in the daily `Golden replay (macOS)` workflow | `<administrator>` |
| Rust 1.99.0 with `wasm32-unknown-unknown`, Clippy, rustfmt (installed by the workflow) and network to fetch them | Rust jobs | `<administrator>` |
| `jq` on `ubuntu-latest` | `Guard A: adapters !→ domain` | `<administrator>` |
| Network to pull `postgres:18.6`, `rustfs/rustfs:1.0.4@sha256:ed9210d6…`, the compose images, crates.io, and the digest-pinned tool downloads in `e2e/compose-e2e.sh` (binaryen, wasm-bindgen, esbuild, tailwindcss; npm registry) | conformance, the e2e jobs | `<administrator>` |
| Linux x86_64 runner with Docker daemon, Docker Compose, Buildx and OpenSSL; the checkout must be readable by the daemon (the e2e script refuses non-x86_64) | `Compose e2e (pg, shard 1/2)`, `Compose e2e (pg, shard 2/2)`, `Compose e2e (turso smoke)`, `Compose e2e (turso full)` | `<administrator>` |
| Linux x86_64 runner with Docker, Buildx (`docker-container` builder), `zstd` and `jq`, and network to `ghcr.io` (a cache failure is not a gate failure) | `Gate images (main)` or `Gate images (read-only)` / `Build gate images` | `<administrator>` |
| Free disk: workspace / temporary directory / Docker storage (`df -h` of each, GiB) | all Rust jobs and the e2e jobs (the 2026-12-01 Gitea runs failed with `ENOSPC` while installing Rust) | workspace `<GiB>`, temp `<GiB>`, Docker `<GiB>` |
| Concurrency: number of jobs the runner pool runs at once (the workflows declare no `concurrency` group) | whole run | `<administrator>` |

Declared limits, so a timeout is read correctly: the three `Compose e2e` jobs declare **300 minutes per job** and `Build gate images`
declares **120 minutes**. No other job declares a time limit, CPU, memory or disk size. A full local e2e run takes about
35–45 minutes per backend; that is not a hosted guarantee. The e2e jobs use different Compose project names
(`ideapot-e2e-<backend>-…`) and only tear down their own project.

## 3. Target and trigger

- Target SHA (40 hex, the commit pushed to the remote's `main` or the PR head): `<sha>`
- Push or PR: `<push|pull request #n>`
- Date (ISO `YYYY-MM-DD`): `<date>`
- `.env`: the e2e jobs start with `--ci-env`; the checkout has no `.env`, so the script fills only the `replace-with-*`
  values and an empty `CURSOR_KEY` with random hex. An existing `.env` is kept as is and never completed.

## 4. Required jobs

`CI` — every job must show `success` for the target SHA.

| Job | Run ID / job URL | State |
|---|---|---|
| Build server | `<url>` | `<state>` |
| Build daemon | `<url>` | `<state>` |
| Build web (wasm32) (build and Clippy) | `<url>` | `<state>` |
| Build cli | `<url>` | `<state>` |
| Clippy (workspace) | `<url>` | `<state>` |
| Tests (workspace) | `<url>` | `<state>` |
| Persistence conformance (memory + Turso + PostgreSQL 18.6 + RustFS 1.0.4) | `<url>` | `<state>` |
| Gate images (main) / Build gate images (push to `main` of the canonical repository; `skipped` on a pull request) | `<url>` | `<state>` |
| Gate images (read-only) / Build gate images (pull request or a fork's push; `skipped` on the canonical push) | `<url>` | `<state>` |
| Compose e2e (pg, shard 1/2) | `<url>` | `<state>` |
| Compose e2e (pg, shard 2/2) | `<url>` | `<state>` |
| Compose e2e (turso smoke) | `<url>` | `<state>` |
| Format check | `<url>` | `<state>` |

The conformance job must have run, in order: the runner reachability check, `cargo xtask conformance` (memory, Turso and
PostgreSQL transcripts identical), the ignored `pg_workbench`, `pg_ledger` + `pg_access_upgrade`, `pg_command_guard`,
`pg_sharing` + `pg_context_change` and `s3_blob_store` suites. Open the log; a step that did not run is not a pass.

Which run gates what: on push and pull request exactly one of the two `Gate images` callers is `success` and the other is
`skipped`; a run where both ran, or neither succeeded, is a failure. Then both `Compose e2e (pg, shard 1/2)` and
`Compose e2e (pg, shard 2/2)` (the full suite in two shards that run at the same time; shard 2 also runs `sharing-defaults`
after `existing` passed in that shard) and `Compose e2e (turso smoke)` (the six-test smoke set,
`e2e/compose-e2e.sh --ci-env --prebuilt --smoke turso`) must be `success`; all three load the images that one producer
built. The `pg` gate is both shard jobs together; one shard `success` alone is not a pass. `Compose e2e (turso full)` runs only on the daily schedule and on
manual dispatch, builds its own images, has no producer and is not a required job: a failed scheduled run is read with
section 6, becomes a bug ticket and blocks no story or push. The scheduled and dispatched runs start only the full Turso job.

`Determinism Guards` — every job must show `success` for the same SHA.

| Job | Run ID / job URL | State |
|---|---|---|
| Guard A: adapters !→ domain | `<url>` | `<state>` |
| Guard B: wasm-clean web | `<url>` | `<state>` |
| License gate (AC5: deny + about + headers) (cargo-deny 0.19.9, cargo-about 0.9.0, NOTICE diff) | `<url>` | `<state>` |
| Positive controls (inverted assertions) | `<url>` | `<state>` |
| Golden replay (canonical vectors, ubuntu-latest) | `<url>` | `<state>` |
| Fail-closed gate registry + conformance mutation meta-gate (Story 1.1b) | `<url>` | `<state>` |
| Required: golden replay (needs the golden replay job) | `<url>` | `<state>` |

The two commented-out jobs in `determinism.yml` (`drop-rebuild`, `panic-adapter`) are stubs and are not part of the check.

`Golden replay (macOS)` (`.github/workflows/golden-replay-macos.yml`) replays the same vectors on `macos-latest` daily and on
manual dispatch. It is not a required job. A run cancelled because no runner was assigned proves nothing: start it again by
hand. A run whose test failed becomes a bug ticket.

## 5. e2e result per backend

A full run (`turso` full) passes only with the whole Playwright suite and the experience gate, read from the job log and the artifact. The `pg` run passes only when both shard jobs passed: add the passed counts of the two shards (the stage rows are `pg-shard-1of2` and `pg-shard-2of2`, not `pg-playwright`) and read the experience report of each. A smoke run (`turso` smoke) passes with five `existing` tests passed, then one `sharing-defaults` test passed (the log shows `5 passed` then `1 passed`); it has no suite-wide experience gate. An upload that
succeeded proves nothing. Download `e2e-pg-results-0`, `e2e-pg-results-1`, `e2e-turso-smoke-results` or `e2e-turso-full-results` (14-day retention; save it before it expires) and read
`summary.tsv` (stage, exit status, seconds, log path) and `experience-report.md`.

| Field | pg shard 1/2 | pg shard 2/2 | pg total (both shards) | turso (smoke) | turso (full, scheduled) |
|---|---|---|---|---|---|
| Run ID / job URL | `<url>` | `<url>` | n/a | `<url>` | `<url>` |
| Stage exit statuses (`<backend>-down`, `pg-shard-<i>of2` for a shard, `<backend>-playwright` for turso full, `<backend>-smoke` for the smoke job, `<backend>-cleanup`; `<backend>-service-logs` on failure) | `<statuses>` | `<statuses>` | n/a | `<statuses>` | `<statuses>` |
| Playwright totals (passed / failed / did not run / skipped) | `<counts>` | `<counts>` | `<counts, passed added>` | `<counts>` | `<counts>` |
| Experience gate / report | `<result>` | `<result>` | n/a | `<result>` | `<result>` |
| First failed stage (if any) | `<stage>` | `<stage>` | n/a | `<stage>` | `<stage>` |

### Image build and handoff (push and pull request runs)

Read from the producer's job log and the `gate-images-<run>-<attempt>` artifact (kept one day; save `manifest.json` and the
`gate-images-build-log-…` artifact, kept 14 days, before they expire). Write the observed value; a field that was not read
stays `<…>`. Queue gaps are listed apart and are not subtracted from any duration.

| Field | Value |
|---|---|
| Producer caller that ran (`main` or `read-only`), run ID and attempt | `<caller, run, attempt>` |
| Producer job start / end, duration (minutes) | `<start>` / `<end>` / `<minutes>` |
| Cache import per target (kit, browser): hit, miss or error | `<kit>` / `<browser>` |
| Cache export (main caller only): done, failed or off | `<result>` |
| Archive bytes, archive SHA-256 | `<bytes>` / `<sha256>` |
| Manifest SHA-256 (producer output) and checkout SHA in the manifest | `<sha256>` / `<sha>` |
| Kit image ID, browser image ID (`sha256:` + 64 hex) | `<id>` / `<id>` |
| Artifact ID that both browser jobs downloaded | `<id>` |
| Load step seconds, `pg` shard 1/2 / `pg` shard 2/2 / `turso (smoke)` job | `<seconds>` / `<seconds>` / `<seconds>` |
| Image IDs and checkout SHA each browser job reported (must equal the two rows above) | `<pg 1/2 ids, sha>` / `<pg 2/2 ids, sha>` / `<turso ids, sha>` |

| Browser job | Job start | Job end | End to end (minutes) | Test-only (minutes) | Queue gap after the producer (minutes) |
|---|---|---|---|---|---|
| `Compose e2e (pg, shard 1/2)` | `<time>` | `<time>` | `<minutes>` | `<minutes>` | `<minutes>` |
| `Compose e2e (pg, shard 2/2)` | `<time>` | `<time>` | `<minutes>` | `<minutes>` | `<minutes>` |
| `Compose e2e (turso smoke)` | `<time>` | `<time>` | `<minutes>` | `<minutes>` | `<minutes>` |

End to end runs from the producer's start to the end of the browser job, so build, cache and artifact transfer, setup,
cleanup and reports are all inside it. Compare each against its target in the ticket 13.27 plan; a number over its ceiling is
recorded as over, not explained away.

## 6. A failed e2e spec: classify, do not excuse

Applies only to a failure listed in README "Known non-deterministic results". Anything else is a real failure: report the
log to the agent.

1. Keep the first full run and its failing spec name, line and symptom (the `work-mode.spec.ts:94` shared-account ordering
   contamination — seventeen `Mark as read` buttons — and the empty live-region text are different symptoms; record which).
2. Rerun **only that spec**, on the same SHA and the same backend, with the same Compose inputs, without `npm ci` side
   effects being a surprise (`scripts/verify-browser.sh` or the compose command with Playwright arguments):
   `--project=existing --no-deps <spec>`.
3. Record both runs side by side. A 15-second request or hydration timeout is not blamed on host load without a measurement
   (see the README trace procedure). If the isolated rerun also fails, it is a real failure; two failing runs are not a flake.
4. If the `sharing-defaults` tests report `did not run`, the project depends on `existing`: after the preceding failure is
   fixed or classified, run `--project=sharing-defaults --no-deps` on that backend and record the result next to the full
   run. An isolated pass never turns a failed full run into a pass.

| Backend | Spec (file:line) | First run (symptom) | Isolated rerun (run / result) | Classification | `sharing-defaults` isolated rerun |
|---|---|---|---|---|---|
| `<backend>` | `<spec>` | `<symptom>` | `<link / result>` | `<known / real>` | `<result or not needed>` |

## 7. Result record (fill after the runs)

- Date: `<date>`
- Run by (`agent` or `operator`): `<operator>`
- Signed by the user on (ISO `YYYY-MM-DD`, filled by the user only, `user-signed`): `<user>`
- Remote: `<remote>`
- Target SHA: `<sha>`
- `CI` run ID and URL: `<id> <url>`
- `Determinism Guards` run ID and URL: `<id> <url>`
- Image build and handoff table (section 5): `<filled | not yet>`
- Outcome per job and backend: the tables in sections 4 and 5; for a remaining failure write only the last failed step and the action
  needed, not a log dump.
- Fix at a hosted-only failure: the fixing SHA and its run IDs (the fixed commit is rerun and its result read; the earlier
  failed run stays recorded).
- Reruns (links): `<links>`
- Verdict: `<both workflows green at the target SHA | not yet>` — "green" only when every job in section 4 is `success` (the one `Gate images` caller that does not apply to the event is `skipped` and is expected) and
  both `pg` shard columns and the `turso (smoke)` column in section 5 passed. The scheduled full Turso result is recorded but does not decide the verdict.

## 8. Where the IDs must be recorded

When both workflows pass, the same SHA and both run IDs go into **both** places (the 13.8 Verify step compares them):

1. `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — the `hosted-CI evidence pending` item (epic 2 entries
   7, 9, 10), next to the 2026-12-01 follow-up.
2. `_bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity-retrospective.md` — F7 and its
   2026-12-01 follow-up record.

The earlier epic 2 conformance pass records (Gitea CI #5 at `3dbcfc47cc1ba0b27fca7337f4fa160711f86ad8`) stay as they are;
they are not replaced by this entry. Until both workflows pass, write a partial result as partial: name the failed or
missing jobs and do not close the pending item.
