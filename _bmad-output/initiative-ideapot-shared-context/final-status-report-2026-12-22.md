# IdeaPot shared-context initiative: final status report

First written 2026-12-22. Refreshed 2026-12-23 and again 2026-12-30. This version is a snapshot of commit `98fbfb51` (`Never reuse artifacts of other sources in a Docker build, and update the pilot playbook`, 2026-12-29 23:07). Source: `tickets.py status` and `tickets.py next` on `main` at that commit, plus the checks listed in section 5; the ticket counts also include 13.31, added afterwards (`bfcd287c`). Numbers are counts from those outputs or from the runs cited; nothing is estimated. Stale cross-references were corrected on 2026-12-31; counts and ticket states still describe the snapshot.

The other session that was working on `main` produced no commit, no uncommitted file and no cargo or browser run for at least 55 minutes before this snapshot (the work tree was clean and the last commit was 48 minutes old), so it is treated as finished. That is an inference from inactivity, not a confirmation from the session.

## 1. Summary

| Measure | 2026-12-22 | 2026-12-23 (`7e03d8f`) | 2026-12-30 (`98fbfb51`) |
|---|---|---|---|
| Tickets total | 218 | 239 | 251 (after ticket 13.31) |
| Done | 207 | 218 | 243 |
| In review | 0 | 4 | 0 |
| In progress | 6 | 7 | 3 (13.16, 11.14, 16.2) |
| Planned | 4 | 7 | 4 (13.17, 16.3, 16.4, 16.1) |
| Backlog | 0 | 2 | 0 |
| Dropped | 1 | 1 | 1 (11.10) |
| Order conflicts | none | none | none |
| Problems | none | none | none (the unlinked Docker plan is now ticket 13.31) |

Done is 97% of all tickets (243 of 251). Everything in review or backlog on 2026-12-23 is now done. Ticket 13.31 was created after the fact on 2026-12-30 to link the Docker stale-artifact plan; it records the fix of commit `98fbfb51` and did not add work.

The unlinked Docker plan reported earlier is now ticket 13.31 in epic-pilot-readiness (done). The plan records a successful devcontainer upgrade, not a pilot-host upgrade, and records no `cargo xtask verify` result; it does not establish that the 13.15 release held stale code. This session did not review the fix itself.

## 2. Epics

| Epic | Done / total | Status |
|---|---|---|
| team-demo | 14 / 14 | done |
| observability | 3 / 3 | done |
| platform-hardening | 3 / 3 | done |
| backend-parity | 12 / 12 | done |
| inputs-and-change | 18 / 18 | done |
| facilitation-depth | 14 / 14 | done |
| officialization-and-impact | 12 / 12 | done |
| client-relay | 12 / 12 | done |
| artifacts-and-handoff | 13 / 13 | done |
| experience-conformance | 40 / 40 | done |
| facilitation-initiative | 10 / 10 | done (14.11 done; commit `9001644b` closed epics 14 and 17) |
| locale-completion | 2 / 2 | done |
| audit-and-deletion | 41 / 41 | done |
| turso-dev-cost | 9 / 9 | done (17.1 to 17.9) |
| pilot-readiness | 28 / 30 | in progress (13.16 in progress, 13.17 planned) |
| connector-inputs | 12 / 14 (+1 dropped) | in progress (11.14 in progress) |
| pilot-run | 0 / 4 | in progress (16.2 in progress; 16.1, 16.3, 16.4 planned) |

At the snapshot, the epic files of the three unfinished epics had no `status` field; `status: in-progress` was added to them on 2026-12-31. The table above is computed from ticket states.

## 3. Remaining tickets (7)

The user decision of 2026-12-23 stands (commit `35b404ea`, "Let agents run the pilot runbooks, with the user signing each record"): agents run operator steps once the inputs are supplied, and the user signs each record.

| Ticket | Epic | State | Owner or gate | Waits for | Preparation |
|---|---|---|---|---|---|
| 16.4 Two person items of the real-model checklist | pilot-run | planned, ready to start | a person | 13.20 (done) | `tickets.py next` lists it as ready; commit `d08e3541` prepared one session for 16.2 and 16.4 |
| 13.16 Operating envelope run | pilot-readiness | in progress | operator, user signs | 13.11, 13.15 (both done) | `scripts/measure-pilot-sample.sh`, `docs/pilot-envelope-run.md`, and commit `7e709206` adds monitoring and a 13.16 host playbook |
| 13.17 Backup restore and secret rotation run | pilot-readiness | planned | operator, user signs | 13.16 | form and checker from 13.19 |
| 11.14 Live GitHub and Slack check | connector-inputs | in progress | operator, user signs | 13.17 | `docs/connector-live-check.md`, `scripts/check-connector-override.sh` |
| 16.2 SM-C1 second internal session | pilot-run | in progress | participants, user signs | sessions | agent side done |
| 16.3 Pilot question limit from the exhaustion record | pilot-run | planned | operator, user signs | 16.2, 13.11 (done) | none |
| 16.1 Real-case pilot and party review | pilot-run | planned | product owner and team | 16.2, 16.3, 16.4, 13.16, 13.17, connector-inputs, audit-and-deletion | none |

The "Waits for" column is read from the `after` lists in `tickets.py status`; a bare number in a list means a ticket of the same epic. 13.8 (hosted CI evidence), 13.10, 13.15, 13.20, 13.22 and 11.12 are done since 2026-12-23.

Chain that remains: `13.16 -> 13.17 -> 11.14` and `16.2 -> 16.3`, with `16.4` free, and all of them gate `16.1`.

## 4. Work completed since the first version of this report

By this session on 2026-12-22 and 2026-12-23:
- **audit-and-deletion** grew from 21 to 39 tickets (8.22 to 8.39). The two seam reviews produced: duplicate AI answer storage, export and draft titles, restore order, in-flight uploads, derived-answer fencing, durable-evidence rules, bound blob-store checks, S3 version listing, PG erase races, read-path leaks, pilot backup rehearsal on real images, and claim and dispute exclusion in private questions and shared summaries. 8.40 and 8.41 were added by another session.
- **experience-conformance** grew from 35 to 40 tickets (12.37 to 12.41).
  - 12.37 closed after three consecutive green full Turso runs and one green PG run. The dominant cause of the Turso instability was a full-table scan in `ledger_head` on the serving thread (fixed in `23b7bed`).
  - 12.41 moved Turso port calls to a bounded blocking pool and gave the record client its own runtime. An independent review found one blocker (a cancelled deletion could commit without its result job); it is fixed and tested.
  - 12.40 and 12.38 were closed as superseded by 12.41. Their own acceptance criteria were not met, and the plans say so.
- **Preparation for operator tickets:** forms, scripts and checkers for 11.14, 13.15, 13.16 and 13.20.
- **Build disk and Docker (2026-12-23):** see section 7.

By the other session since `bfe7efbb` (38 commits, read from `git log` and `tickets.py status`; this session did not review them):
- **Closed:** 13.8 (a green hosted CI run is recorded in `a8d1b070`), 13.10, 11.12, 13.15, 13.20, 13.22, 14.11 and all of epic 17 (17.1 to 17.9); epics 14 and 17 closed in `9001644b` and `f1ce5c78`.
- **Defects cut from deferred items and fixed:** 13.23 to 13.26 (deletion-row display, AI output follows the screen language, English AI marker, late-reflection re-read), 13.28 to 13.30 (keyboard focus on self-confirming deletion, sign-in redirect for a signed-out visitor of a topic area, a reason landing in the answer field), 17.7 to 17.9 (a work-mode sweep baseline recorded before the home list loads, a Share click lost while the preview re-reads, a Check-understanding press lost after paging).
- **Real-model run:** `bdb947eb` and `96c8ba1f` record the real-model check of ticket 13.24 and the 13.20 run.
- **CI:** the full browser suite runs in parallel shards, the browser-test images are built once with cached layers, the hosted PostgreSQL suite runs in two shards (13.27), and the macOS golden replay runs daily instead of per push.
- **Pilot host:** a private CA script (`c48d4de0`), host preparation from an SSH login and a host agent playbook (13.15), pilot monitoring and the 13.16 host playbook (`7e709206`).
- **Docker builds never reuse artifacts of other sources** (`98fbfb51`), recorded as ticket 13.31 (section 1).

## 5. Verification

Run by this session at HEAD `98fbfb51` on 2026-12-30, with the work tree clean:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo xtask verify` | pass (`ALL GUARDS PASSED`) |
| `tickets.py status` | no order conflicts, no drift, no unpinned dependencies; one problem at that run, the unlinked Docker plan, since resolved by ticket 13.31 (section 1) |

Run by this session earlier (2026-12-22) at HEAD `0867eed`, not repeated since:

| Check | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` on `e55d407` | 293 targets, 5,232 passed, 0 failed |
| Full e2e on `7915c58` | PG 374 / 374, Turso 374 / 374 |

Not run by this session on `98fbfb51`: the workspace tests and any browser suite. The other session recorded green hosted CI and sharded runs (for example `a8d1b070`, `453cff8c`, `f1ce5c78`); those are its records, not something this session reproduced.

## 6. Known residual risks

- **Operator statements are not verifiable by the product.** Real backups, provider copies, keys, the "original store" statement and the host certificate rest on the operator's word. The 2026-12-23 decision (agents run the steps, the user signs the record) changes who performs them, not what the product can verify.
- **Uploads that name no material** kept the old gap in deletion tracking when 8.19 closed; 8.40 (done) addresses outcomes that cannot be determined. This session did not re-check whether the earlier gap is fully closed.
- **No scheduler** runs the deletion removal pass.
- **Storage-level flip and `reserved_uploads`** cannot tell the registrant from another member and rely on the server path.
- **8.16 per-key listing** is covered by `#[ignore]` live RustFS tests only.
- **Turso stalls:** 12.41 and epic 17 targeted them (17.3 bounds lock waits at five minutes, 17.4 indexes the attention read), and all of that is done. This session did not re-measure stalls, so whether the 1 to 3 second stalls and the 5 second object-store timeout are gone is not established here. Details are in `deferred-work.md`, section 12.41.
- **Unexplained one-offs:** `claim-drafts:235` once; a deletion-progress read that can run before `RequestAccepted` is recorded (`material-deletion:326` and `:330`; 13.23 and 13.26 touch the deletion-row display but were not checked against this).
- **Still on the serving thread:** the attachment store, connectors, the LLM client, and the account and session stores.
- **Worktree `wt-ideapot-p083`** was kept on 2026-12-22 because it had uncommitted changes. A later check found no `/mnt/build/wt-ideapot*` directory and an empty `cargo-ideapot-wt-p083` target. Who removed it, and what happened to its uncommitted changes, is not recorded.
- **`/mnt/build/cargo-ra`**, a retired tripwire that should exist as a file, was missing on 2026-12-22 and 2026-12-23. The cleanup did not remove it (it is not in the prune log or the helper's action log). It was not recreated, per the repository rules, and was not re-checked on 2026-12-30.

## 7. Build disk and Docker

2026-12-22: `build-pressure clean --apply --until-below 60` pruned `auto` candidates only (stale test executables and `debug/incremental` under `/mnt/build/cargo-*`), taking `/mnt/build` from 90.3% to 56.0% used. Other projects' targets were pruned only in those regenerable classes.

| Target | Unlinked |
|---|---|
| cargo-rustain-e26 | ~109 GB |
| cargo-rustain-feat | ~104 GB |
| cargo-maos | ~72 GB |
| cargo-kr-law-mcp-server | ~55 GB |
| cargo-rustain-int | ~53 GB |

By 2026-12-23 other projects' targets had grown again (the disk was at 94% before this session's cleanup). This session then cleaned only this project's resources, each after an explicit request:

| Item | Result |
|---|---|
| `/mnt/build/cargo-magicpot` target (`cargo-clean-safe`) | 79,032 files, 166.5 GiB removed; the target was 4 KB afterwards. Cleaned only after `io full avg10` was at or below 5% for three consecutive 15-second samples; no other deletion or build ran. |
| Docker build cache (this container's dockerd) | 38 entries, 19.88 GB removed; 0 B afterwards. |
| `ideapot-*` Docker images | 672 tags removed. Images went from 700 to 28 and from 28.74 GB to 8.97 GB. The three newest sets were kept (all Turso; 15 tags). The most recent PG image set was removed too, so the next PG e2e rebuilds its images. |
| `/mnt/build/sccache-magicpot` | contents (8.0 GB) removed, directory kept; two `sccache` servers of the other session use it, and they reported zero cache errors afterwards. |
| Four merged git branches | `chore/1.2-stale-doc-fixes`, `epic-3`, `epic-3-critical-path-prep`, `feat/deletion-8-3-dependents` deleted with `git branch -d` after confirming each is an ancestor of `main`. |

On 2026-12-23 `/mnt/build` stood at 85% used with 141 GB free (`df`). On 2026-12-30 it stands at 48% used with 475 GB free (`df`, io full avg10 3.93%). This session did not clean anything between those two readings, and the cause of the drop is not recorded here (other projects share the disk). Not done, because they need the owner or cannot be attributed: whole-target retirement of idle targets of other projects, the 17 anonymous Docker volumes (2.3 GB, not attributable to this project), one unreferenced 425 MB image, two unmerged branches (`ci/pg-replay-confirmation`, `ci/turso-e2e-repair`) and three old stashes. The volume, image and branch counts date from 2026-12-23 and were not re-read.
