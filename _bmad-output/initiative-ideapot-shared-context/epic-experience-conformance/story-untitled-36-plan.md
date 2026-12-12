---
title: '12.36 Local verification runner in the repository with a disk and builder-cache start check'
type: 'feature'
ticket: '36'
created: '2026-12-12'
status: done
baseline_revision: 'ca7ea11'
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

**Problem:** Retrospective action A31 (RF-28): the local e2e runner `~/.local/state/ideapot/runners/verify-browser.sh` lives outside the repository, hard-codes the `ideapot-e12` Compose project prefix, skips `typecheck` in its narrow mode and checks neither the disk nor the Docker builder cache before a 35-45 minute run; the disk reached 95% and the builder cache about 78 GB in one session, and clearing the shared cache affects other projects' next builds with no written approval path.

**Approach:** Move the runner to `scripts/verify-browser.sh` (project prefix from the worktree name, `typecheck` in narrow mode), add a start check (file system use of the worktree below `IDEAPOT_VERIFY_MAX_USED_PCT`, default 90, else refuse; report the reclaimable Docker build cache with a warning from 60 GB) with `--preflight` and `--self-test`, and document the runner and the approval path for shared disk and cache in the README. The local runner path becomes a thin wrapper.

## Boundaries & Constraints

**Always:** The script prunes and deletes nothing but its own Compose project. Thresholds are environment variables with the stated defaults. Compose inputs stay those of `e2e/compose-e2e.sh`.

**Never:** Prune the builder cache, touch another project's target or `sccache`, or edit files outside the repository except replacing the local runner by a wrapper. `DEVCONTAINERS.md` (named in `AGENTS.md`) does not exist on this host, so it is not edited.

## Code Map

- `scripts/verify-browser.sh` (new), `README.md` (command list, "Local verification runner"), `epic-experience-conformance/tickets.toml` (entry 36).

## Tasks & Acceptance

- [ ] runner moved, start check, self-test
- [ ] README section and command list

**Acceptance Criteria:**
- Given a file system at or above the limit, the runner refuses to start; below it, it prints the use and the reclaimable cache and runs.
- Given `--self-test`, size conversion, the limit and the refusal are checked.

## Implementation Notes

## Plan Change Log

## Review Triage Log

- Relative evidence path resolved after `cd`: **patch** (worktree and evidence resolved with `pwd -P` before the check).
- Unknown backend word selected Turso, empty one ran nothing: **patch** (`pg|turso|both` validated, argument count checked).
- `docker system df` failure silent: **patch** (explicit message; the run continues, the disk check is the gate).
- Teardown failure hidden by `|| true` and no teardown on abnormal exit: **patch** (`trap` cleanup on EXIT; a failed final `down -v` turns a passing run into status 1).
- Newline in the worktree name could break the project name: **patch** (`tr` allowlist without newline, trimmed).
- `npm ci` and Playwright clear `e2e/node_modules` and `e2e/test-results` (read-write bind of `e2e/`): **no code change** -- unchanged compose behaviour of the former runner; **documented** in the README (copy traces you still need).
- Cached dxtools directory used without digest re-check: **reject** -- the former runner and CI preparation have the same reuse; the check lives in `e2e/compose-e2e.sh`, not here.

## Design Notes

## Verification

- `scripts/verify-browser.sh --self-test` and `--preflight`; one narrow PG run through the repository runner; `cargo xtask verify`.

## Auto Run Result

**Built.** `scripts/verify-browser.sh` is the repository's local e2e runner (the git-ignored copy under `~/.local/state/ideapot/runners/` is now a wrapper that execs the worktree's own script). Start check: refuses to run when the worktree's file system is at or above `IDEAPOT_VERIFY_MAX_USED_PCT` (90) percent used; prints the reclaimable Docker build cache and warns from `IDEAPOT_VERIFY_WARN_CACHE_GB` (60); `--preflight` prints only that, `--self-test` checks size conversion, the limit and the refusal. Compose project name prefix comes from the worktree name; the narrow mode now runs `typecheck`. README documents usage and the approval path for shared disk and builder cache (own target only with the safe-clean helper named in `AGENTS.md`; builder cache, other targets and `sccache` only with the owner's approval after reporting what they hold).

**Verification (after the last edit):** `scripts/verify-browser.sh --self-test` ok; `--preflight` printed 58% used and 46.59GB reclaimable; unknown backend words rejected; one narrow PG run through the repository runner twice (before and after the review patches): `smoke.spec.ts` 1 passed, `check:helpers` and `typecheck` ran in the container, project removed afterwards (`docker compose ls -a` empty); `cargo xtask verify` before the edits of the runner (no Rust or spec changes since).

**Residual risks:** the Docker builder cache stays shared and unmanaged; the runner only reports it. `~/Projects/DEVCONTAINERS.md`, named in `AGENTS.md`, does not exist on this host, so the approval path is written in the README only; if that file exists elsewhere it should point at the README section. `wasm-opt` aborts with SIGABRT in the container image build (the build continues; seen in both runs, not investigated here).

