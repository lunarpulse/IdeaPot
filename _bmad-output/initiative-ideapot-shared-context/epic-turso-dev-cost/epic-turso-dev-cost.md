---
type: epic
title: "Turso development cost: fast gates, full suite off the blocking path"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: medium
status: done
---

# Turso development cost: fast gates, full suite off the blocking path

## Description

Turso stays the development backend and stays equivalent to PostgreSQL, but it stops delaying stories. A story is checked on Turso by the persistence conformance suite and a short browser smoke set. The full Turso browser suite runs on a schedule and at epic close. The default test run, the lock waits and one known slow read are fixed so that a Turso defect fails fast and names its cause.

## Outcome

A developer or agent finishing a story waits minutes, not an hour, for the Turso checks, and a Turso-only defect shows as a named failure instead of a stalled run. The signal is the recorded time of the per-story Turso checks and the pass rate of the scheduled full run.

## Requirements

The source is the initiative decision of 2026-12-23 and the records it cites; no parent capability id applies, so each line cites its source section.

- T1: Each story is checked on Turso by the persistence conformance suite and a Turso browser smoke set. The full Turso browser suite runs on a schedule on `main` and at epic close; a failure there becomes a bug ticket and blocks no story. PostgreSQL keeps the full browser suite as the gate. (initiative Notes, Decision 2026-12-23)
- T2: The default workspace test run does not run the slow Turso persistence conformance test (169 of 229 seconds of test time on 2026-12-23). `cargo xtask conformance` and the CI conformance job still run it and still compare the three transcripts. (initiative Notes, Decision 2026-12-23; architecture AD-12)
- T3: The full browser suite can run as shards in parallel Compose projects, each with its own database and volumes, on both backends. (initiative Notes, Decision 2026-12-23; README, Local verification runner)
- T4: A wait on a Turso process-shared lock ends within a bounded time with an error that names the lock, instead of waiting forever. (epic-platform-hardening entry 3 plan, review finding of 2026-12-23; architecture, Deferred, row "Turso adapter 착수 — 구현 완료")
- T5: A reflected attention read on Turso does not get slower as the database holds more topics; or a measurement shows that topic count is not what slows it, and the cause it finds is recorded and ticketed. (deferred-work, "12.41 Turso serve-thread independence: deferred items (2026-12-22)", first item)

## Done when

1. `cargo test --workspace` passes with the slow Turso persistence conformance test ignored, and `cargo xtask conformance` reports that all three backends passed with identical transcripts.
2. One documented command runs the Turso smoke set and passes in under 10 minutes after the images are built. CI runs it on push and pull request, and runs the full Turso suite on a schedule.
3. A sharded full run passes on PostgreSQL and on Turso with the same number of passed tests as the serial run at the same revision.
4. A test shows that a lock held by another holder, and a lock the caller already holds, both end in an error naming the lock within the deadline.
5. A recorded measurement shows the reflected attention read time at two topic counts, ten times apart. Either it is within the ratio the entry's plan sets, or it shows topic count is not the cause and a ticket exists for the cause it found.
6. The operating backend is unchanged: PostgreSQL conformance and the full PostgreSQL browser suite pass at the last entry's revision.

## Boundaries

The Turso adapter, the test runners, the CI workflow and their documents.

Not: dropping Turso or weakening the conformance comparison; the PostgreSQL adapter; port contracts, domain decisions and events; the other serve-thread items deferred from 12.41 (the attachment store's S3 client, the connector and model HTTP clients, the account and session stores); the detached-outcome race of deletion progress.

- Touch point: hosted CI — the workflow's e2e and conformance jobs; the run evidence stays with epic-pilot-readiness entry 8.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/initiative-ideapot-shared-context.md, Notes, Decision of 2026-12-23
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-12 and Deferred, row "Turso adapter 착수 — 구현 완료"
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "12.41 Turso serve-thread independence: deferred items (2026-12-22)"
- prior — _bmad-output/initiative-ideapot-shared-context/epic-platform-hardening/story-dispatch-after-withdrawal-plan.md, review findings (the lock that waited on itself)
- runbook — README.md, "Local verification runner" and the known-results table above it
- evidence form — docs/hosted-ci-evidence.md, the rows that name the Turso e2e job

## Notes

- Waits on epic-backend-parity because: the Turso adapter and the three-backend conformance comparison (2.9) are what entry 2 changes.
- Waits on epic-experience-conformance because: entry 1 and entry 5 change the CI Compose e2e job (12.12), and entry 4 builds on the blocking pool for Turso port calls (12.41).
- Waits on epic-platform-hardening because: entry 3 bounds the process-shared locks that 9.3 extended with the dispatch gate.
- Decision: the full Turso browser suite leaves the blocking path; items 2 to 5 of the proposal become entries 2 to 5 (user's decision, 2026-12-23).
- Decision: no single entry crosses every layer, so the epic has two lanes and each opens with its thinnest entry. Entry 2 opens the Rust test lane (2, then 3 and 4, which run the conformance command entry 2 changes). Entry 1 opens the runner lane (1, then 5): it runs one smoke selection through the local runner, the CI workflow, the workflow guard in `cargo xtask verify` and the documents. Entry 1 waits on entry 2 because both edit the xtask source file (inception, 2026-12-23).
- Decision: entries are built one at a time, in table order, in one checkout. The workstation rule allows one cargo-running agent per checkout, so no two entries run at once (inception, 2026-12-23).
- Decision: entry 6 carries the epic-close runs of T1 and Done when 6: the full PostgreSQL browser suite must pass at its revision, and the full Turso browser suite runs once there with its result recorded; a Turso failure is filed as a bug ticket and does not block the close (inception, 2026-12-23).
- Decision: entry 1 and entry 6 stay, in addition to the four the user named. The accepted gate has no effect until a smoke set and a scheduled run exist, and the sweep carries the epic-close runs (user's decision, 2026-12-23).
- Decision: entry 4 is done by either outcome: a bounded ratio, or proof that topic count is not the cause with the real cause recorded and a new ticket cut for it (user's decision, 2026-12-23).
- Decision: entry 1 does not wait on epic-pilot-readiness entry 8, and this epic does not gate epic-pilot-run (user's decision, 2026-12-23).
- Open question (entry 1): which specs form the smoke set. Starting rule: one spec for each path only Turso has (the database file shared with the CLI seed, the command guard and dispatch gate, deletion with a recovery record, the attachment store, live updates), under 10 minutes in total.
- Open question (entry 3): the deadline value. A command guard is held across a model call, so the deadline must exceed the longest legitimate hold.
- Open question (entry 4): the cause is inferred from where slow calls cluster in full runs; no call was measured alone. The entry starts with that measurement, and the other valid outcome is proof that topic count is not the cause.
- Open question (entry 5): how many shards the workstation and the hosted runner can hold, and whether specs that depend on suite order (README known-results table) still pass when shards split the order.
- Finding (entry 5, 2026-12-24): four shards take 15 to 17 minutes instead of 42 to 49, but three sharded runs each failed on the same two specs. Both depended on suite order: one test recorded its baseline too early (entry 7), the other relied on an earlier spec to bind the file store (fixed with 13.23). The runs also met a product race in the deletion row (13.23). Entry 5 waits on both tickets; its own code is built and reviewed.
- Result (2026-12-24): entries 1 to 9 are built. At the last entry's code both backends pass the full suite in 4 shards (388 tests each; PostgreSQL 866 s, Turso 820 s), and conformance is identical on the three stores. Serial and sharded totals were equal at 384 before entry 9 added its tests.
- Decision: this epic is closed (user's decision, 2026-12-24). Done when 1 to 6 are met by the closing checks in the entry 6 plan and the result above.
- Observation (2026-12-23): in the full browser runs recorded from 2026-12-20 to 2026-12-23, Turso failed 21 of 34 (mean 49 minutes, 28.0 hours in total) and PostgreSQL 2 of 9 (mean 42 minutes). Many Turso runs were diagnostic repeats for 12.37 to 12.41. In `cargo test --workspace` the Turso conformance binary took 169 of 229 seconds of test time.
