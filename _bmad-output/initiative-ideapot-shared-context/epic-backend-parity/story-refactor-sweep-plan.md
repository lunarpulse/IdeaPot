---
title: 'Refactor sweep'
type: 'chore'
ticket: 11
created: '2026-10-26'
status: 'built'
baseline_revision: 'b732c5a585969e6bdd9f90c8695b74b22979b6e7'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: false
context: []
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** Epic 2 has completed the five absorbed persistence items, but deferred-work, architecture, conformance documentation and interim plan notes still describe their pre-implementation state. The team-demo viewport flake also remains open.

**Approach:** Reconcile those records against completed implementation and verification. Investigate the viewport flake with controlled scheduling; change only the proven test-completion assumption, preserving product behavior and assertions.

## Boundaries & Constraints

**Always:** User-approved scope is completed epic-2 deferred items, stale backend/guard/conformance documentation, CI pin comments, scaffolding/review cleanup, plus the viewport-flake investigation. Preserve historical frozen intent; add dated resolution notes where needed. Keep the registered 20 tests, both off-screen assertions and their timeouts. Finish stories as `built`; only the user accepts `done`.

**Never:** No new product feature, production Turso guarantee, hosted-CI success claim, platform/security follow-up implementation, S-07 cause UI, attachment/deletion contract, license-policy change or removal of foreign artifacts. Do not infer a product scroll bug from the old natural flake alone.

## I/O & Edge-Case Matrix

| Scenario | Input / state | Expected behavior | Error handling |
| --- | --- | --- | --- |
| Native hash precedes application navigation | Detail read is deliberately held after link navigation | Test does not manually scroll before the matching ready snapshot is rendered and navigation finishes | Existing assertion timeouts remain failures |
| Background invalidation after completed navigation | User scrolls away, then external CLI revision refreshes the workbench | Detail remains off-screen; explicit re-navigation still works | Both original off-screen assertions retained |
| Mixed deferred item | Topic guard implemented, S-07 cause display not implemented | Resolve guard portion only; preserve cause-display follow-up | Do not falsely close the combined item |

</intent-contract>

## Code Map

- `e2e/partial-perspective.spec.ts`: existing detail-navigation loop and viewport assertions.
- `deferred-work.md` under the initiative: absorbed items and retrospective actions.
- Architecture spine, `epic-backend-parity.md`, `README.md`, `.github/workflows/ci.yml`: current backend/guard/runtime boundaries and exact conformance pin.
- Epic plans for 2.5, 2.6 and 2.8: historical temporary projection provider, omitted xtask staging and future runtime checkpoint notes.
- `crates/adapters/tests/turso_tracer.rs`: owned temporary sidecar cleanup and the observed scheduler-only assertion failure.
- Epic 2.3 plan: clarify that its historical diagnostic account does not establish an import-order workaround.

## Tasks & Acceptance

**Execution:**
- [x] Investigate held-read navigation ordering; change only the proven completion wait in the existing spec.
- [x] Reconcile completed deferred items and current backend/guard/conformance/runtime documentation; resolve stale interim plan notes without rewriting frozen intent.
- [x] Remove the proven temporary `-tshm` leak and scheduler-only tracer assertion; retain persistence behavior assertions.
- [x] Independent Sol review, affected guards and final story commit; remove only owned disposable artifacts after verification.

**Acceptance Criteria:**
- Given the five epic-2 assignments are implemented, when their current records are read, then each identifies its completion story while unrelated deferred work remains open.
- Given native fragment scrolling can precede the application detail read, when the controlled read is held, then the fixed test cannot scroll away prematurely; after completion, an external refresh does not scroll the detail back into view.
- Given the final Rust source and browser spec, when regression gates and native/Turso-Compose/PG-Compose suites run, then every gate succeeds and each browser run passes all 20 registered tests without weakened assertions.
- Given story finalization, when reviewed changes are committed, then the story is `built`, no foreign files are staged or deleted, and owned temporary services/databases/scaffolding are removed.

## Implementation Notes

Full route: the viewport slice required controlled browser/network scheduling rather than a speculative timeout increase. Sol agent `InvestigateViewport211` performed that slice; the orchestrator integrates the documentation and final verification. The viewport slice was prepared while 2.10 was being integrated; the pinned review baseline is the resulting 2.10 commit, which contains no spec change.

Baseline repeated scope passed 20/20 in 53.2s, so natural recurrence was not claimed. Holding the detail read proved that native hash scrolling made the target visible before the application's one-time navigation scroll. Scrolling away too early was then overwritten when that legitimate pending read completed. The fix waits for a ready detail-read response body, its exact rendered reflected cursor, then two animation frames. With the fixed sequence, manual scroll begins after navigation completion and external CLI invalidation leaves the target off-screen. Fixed repeated scope: 20/20 in 54.9s. A contended interrupted attempt is not counted as a passing run. No production scroll code changed.

The complete final regression sequence passed on the same Rust source used by 2.10: workspace/all-target tests, ignored PG adapters, ignored CLI seed regressions, three-backend conformance, Clippy `-D warnings`, formatting, web wasm and `xtask verify`. Parent native full suite: 20/20 (55.5s); Turso Compose: 20/20 (51.9s); PostgreSQL Compose: 20/20 (1.1m). All three runs included the final spec wait. Direct Chromium login/private-workbench rendering also passed.

## Verification

- Full gates: `/tmp/ideapot-epic2-resume/gates.sh` exited 0 after the final runtime fix; production Rust code remains unchanged by this sweep.
- Controlled scheduling and repeated viewport proof: `/tmp/ideapot-viewport211-ys1kpmh4/investigation.json`; results and causal limits summarized above before artifact cleanup.
- Native full suite and both Compose profiles: true runner exits 0, all registered 20 tests passed.
- Post-edit gates passed: tracer 11/11 (one ignored child fixture invoked by the passing parent regression), targeted Clippy `-D warnings`, formatting and all repository guards. Independent quick review returned no findings. Hosted GitHub Actions remains unobserved because this checkout has no remote.

## Additional cleanup proof

An isolated `TMPDIR` run of the real child-process duplicate-command test
passed but left an 84 KiB `ideapot-turso-*.db-tshm` file after fixture drop.
The tracer's existing cleanup suffix list now includes `-tshm`; this is
test scaffolding cleanup, not a production storage change. The final tracer
suite passed, and the fresh isolated TMPDIR was empty after fixture drop.
Production Rust source remains unchanged from 2.10.

The 2.3 historical diagnostic note is also clarified: its E0433/import-order
account did not establish a compiler or workstation defect and must not
become a required workaround.

The scoped tracer rerun exposed an existing scheduler-only failure in
`concurrent_commits_and_replay_are_atomic`: all 20 replay probes legitimately
queued behind the writer's held barrier, so `completed_replays > 0` failed.
That counter, increment and assertion are removed. The test still requires
an overlapping pending replay attempt, exactly one of eight conflicting
writes to succeed, complete/gap-free snapshots, and the final 104 events.
No sleep, retry or weakened persistence invariant is introduced.

## Review Triage Log

### 2026-10-26 — Quick review

- verdicts: 0 findings — high 0, medium 0, low 0, false 0, maybe-false 0.
- Independent Sol reviewer `ReviewSweep211` read the pinned delta and
  surrounding source and returned `[]`; no patch, defer or rejection.

## Auto Run Result

- Status: **built**, awaiting user acceptance rather than automatic `done`.
- Files: the spec waits for actual detail-read completion; the tracer cleans
  `-tshm` and no longer requires a read to win an incidental scheduler race.
  README/CI comments, the architecture spine, epic Notes and deferred-work
  reflect completed backend parity. Plans 2.3/2.5/2.6/2.8 clarify historical
  diagnostics and resolved interim work; their frozen intent is preserved.
- Verification: complete runtime gates and all three 20-test browser runs
  passed as recorded above. After the test-only cleanup, tracer 11/11,
  targeted Clippy, formatting and repository guards passed again. The
  sidecar proof directory was empty after the final run.
- Review: no findings; follow-up recommendation **false**.
- Cleanup: removed the isolated Compose containers, volumes, network and
  five project images; stopped the owned PostgreSQL and native services;
  verified ports 8082/8083/55479 closed. Removed the disposable detached
  diagnostic worktree, nine temporary raw review reports, 62 explicitly
  owned scratch paths and the final parent proof directory. The 15 measured
  build/runtime trees accounted for `134G` before removal. Historical raw
  report filenames in earlier plans remain provenance labels; findings and
  triage are retained inline. Shared `/mnt/build` caches and other projects
  were not deleted.
- Residual boundaries: no hosted Actions run or production Turso guarantee;
  S-07 cause display, external signed checkpoints and unrelated deferred
  work remain outside this sweep. Normal builds may still emit the
  documented server-only `epoch` warning and unused auth-helper warnings
  without storage features; the exercised strict Clippy gates pass.
